//! The JSON Lines event stream: evidence record events and their terminal event.
//!
//! ADR 0016 decision 5 makes evidence records available as a JSON Lines stream,
//! so a pipeline or indexer can consume them one line at a time instead of
//! reading a page or a bundle. A stream is a finite sequence of self-describing
//! events. Every line carries the contract version, its event kind, a
//! contiguous `sequence` starting at 0, the command and the operation
//! identity. Evidence events come first, one per record; exactly one terminal
//! event ends the stream and carries the operation result, including the
//! paging cursor and a count of the records that preceded it.
//!
//! The sequencing lives here rather than in a host so every host emits the
//! same stream for the same page.

use serde::Serialize;
use vsift_domain::{
    SearchCoverage, SpeakerRecord, TimeAnchors, TranscriptRevision, TranscriptSegment,
};

use crate::growth::SinceData;
use crate::{
    AudioEvidenceData, CONTRACT_VERSION, CommandName, FrameEvidenceData, LifecycleResponse,
    OperationResponse, ScreenChangeData, TerminalEventResponse, TranscriptRevisionData,
    TranscriptSegmentData, VisualCandidateData,
    search::TranscriptCoverageData,
    speakers::{SpeakersData, with_unlabelled_warning},
    transcript::{RangeData, TranscriptPresentation, finish_transcript_read},
};

/// One published JSON Lines event kind, written to the event's `event` field.
///
/// A reader dispatches on this value. Within major v1 new kinds may be added
/// before the terminal event (P11 added `progress`, `lifecycle` and
/// `result`), so a reader skips a kind it does not know but still counts its
/// `sequence`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EventKind {
    /// One evidence record (`evidence-event.schema.json`).
    Evidence,
    /// The single event that ends a stream (`terminal-event.schema.json`).
    Terminal,
    /// How far a long operation has come (`progress-event.schema.json`, P11).
    Progress,
    /// A worker host's own state: started, a request admitted, waiting or
    /// finished, draining, stopped (`lifecycle-event.schema.json`, P11).
    Lifecycle,
    /// One request's complete result in a `job batch` stream
    /// (`result-event.schema.json`, P11).
    Result,
}

impl EventKind {
    /// Every published event kind, in declaration order.
    ///
    /// Contract tests compare this list with the `event` constants of the
    /// published event schemas, so a kind cannot be added on one side only.
    pub const ALL: [Self; 5] = [
        Self::Evidence,
        Self::Terminal,
        Self::Progress,
        Self::Lifecycle,
        Self::Result,
    ];

    /// Returns the stable identifier written to the `event` field.
    #[must_use]
    pub const fn identifier(self) -> &'static str {
        match self {
            Self::Evidence => "evidence",
            Self::Terminal => "terminal",
            Self::Progress => "progress",
            Self::Lifecycle => "lifecycle",
            Self::Result => "result",
        }
    }

    /// Whether a host may drop an event of this kind when its reader is
    /// slow: only progress is advisory; evidence, lifecycle, result and
    /// terminal events are never dropped.
    #[must_use]
    pub const fn droppable(self) -> bool {
        matches!(self, Self::Progress)
    }

    /// Returns the variant's position in [`EventKind::ALL`]; the exhaustive
    /// match and the constant assertion below keep the list complete.
    const fn ordinal(self) -> usize {
        match self {
            Self::Evidence => 0,
            Self::Terminal => 1,
            Self::Progress => 2,
            Self::Lifecycle => 3,
            Self::Result => 4,
        }
    }
}

const _: () = {
    let mut index = 0;
    while index < EventKind::ALL.len() {
        assert!(EventKind::ALL[index].ordinal() == index);
        index += 1;
    }
};

/// One published evidence record type, written to an evidence event's
/// `record_type` field.
///
/// The record type names the schema of the event's `record` member and the
/// meaning of its upsert `key`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EvidenceRecordType {
    /// A transcript segment (`transcript-segment.schema.json`); its key is the
    /// segment's `segment_id`.
    TranscriptSegment,
    /// A visual candidate (`visual-candidate.schema.json`, P08); its key is
    /// the candidate's `candidate_id`.
    VisualCandidate,
    /// A frame or a crop of one (`frame-evidence.schema.json`, P09); its key
    /// is the item's `evidence_id`.
    FrameEvidence,
    /// An audio clip (`audio-evidence.schema.json`, P09); its key is the
    /// item's `evidence_id`.
    AudioEvidence,
    /// A change of screen between two frames (`screen-change.schema.json`,
    /// `changes`, ADR 0034); its key is the change's `change_id`.
    ScreenChange,
}

impl EvidenceRecordType {
    /// Every published record type, in declaration order.
    ///
    /// Contract tests compare this list with the `record_type` enum of
    /// `evidence-event.schema.json`.
    pub const ALL: [Self; 5] = [
        Self::TranscriptSegment,
        Self::VisualCandidate,
        Self::FrameEvidence,
        Self::AudioEvidence,
        Self::ScreenChange,
    ];

    /// Returns the stable identifier written to the `record_type` field.
    #[must_use]
    pub const fn identifier(self) -> &'static str {
        match self {
            Self::TranscriptSegment => "transcript_segment",
            Self::VisualCandidate => "visual_candidate",
            Self::FrameEvidence => "frame_evidence",
            Self::AudioEvidence => "audio_evidence",
            Self::ScreenChange => "screen_change",
        }
    }

    /// Returns the variant's position in [`EvidenceRecordType::ALL`]; the
    /// exhaustive match and the constant assertion below keep the list complete.
    const fn ordinal(self) -> usize {
        match self {
            Self::TranscriptSegment => 0,
            Self::VisualCandidate => 1,
            Self::FrameEvidence => 2,
            Self::AudioEvidence => 3,
            Self::ScreenChange => 4,
        }
    }
}

const _: () = {
    let mut index = 0;
    while index < EvidenceRecordType::ALL.len() {
        assert!(EvidenceRecordType::ALL[index].ordinal() == index);
        index += 1;
    }
};

/// The record carried by an evidence event, serialized as the record itself.
///
/// A private enum keeps the event type closed: only published record schemas
/// can be streamed, and a new record type is added here and to
/// [`EvidenceRecordType`] together.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(untagged)]
enum EvidenceRecord {
    TranscriptSegment(Box<TranscriptSegmentData>),
    VisualCandidate(Box<VisualCandidateData>),
    FrameEvidence(Box<FrameEvidenceData>),
    AudioEvidence(Box<AudioEvidenceData>),
    ScreenChange(Box<ScreenChangeData>),
}

/// One evidence record event: a single self-describing JSON Lines record.
///
/// `key` is the record's upsert key. Evidence records are immutable, so the
/// same key always carries the same record and an indexer may upsert by
/// (`record_type`, `key`) idempotently, however often a page is re-read.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct EvidenceEventResponse {
    schema_version: &'static str,
    event: &'static str,
    sequence: u64,
    command: &'static str,
    operation_id: Option<String>,
    record_type: &'static str,
    key: String,
    record: EvidenceRecord,
}

impl EvidenceEventResponse {
    /// A segment's evidence event with its speaker label under `speakers`, the
    /// revision's newest speaker record, when there is one (ADR 0031).
    pub(crate) fn transcript_segment(
        sequence: u64,
        command: CommandName,
        revision: &TranscriptRevision,
        segment: &TranscriptSegment,
        anchors: &TimeAnchors,
        speakers: Option<&SpeakerRecord>,
        coverage: &SearchCoverage,
    ) -> Self {
        Self {
            schema_version: CONTRACT_VERSION,
            event: EventKind::Evidence.identifier(),
            sequence,
            command: command.identifier(),
            operation_id: None,
            record_type: EvidenceRecordType::TranscriptSegment.identifier(),
            key: segment.id().as_str().to_owned(),
            record: EvidenceRecord::TranscriptSegment(Box::new(
                TranscriptSegmentData::labelled(revision, segment, speakers)
                    .with_clock_time(anchors)
                    .with_repetition(coverage, segment)
                    .with_language_doubt(coverage.language_doubt(segment))
                    .with_prompt_flags(coverage.prompt_flags(segment)),
            )),
        }
    }
}

impl EvidenceEventResponse {
    pub(crate) fn visual_candidate(
        sequence: u64,
        command: CommandName,
        candidate: VisualCandidateData,
    ) -> Self {
        Self {
            schema_version: CONTRACT_VERSION,
            event: EventKind::Evidence.identifier(),
            sequence,
            command: command.identifier(),
            operation_id: None,
            record_type: EvidenceRecordType::VisualCandidate.identifier(),
            key: candidate.candidate_id().to_owned(),
            record: EvidenceRecord::VisualCandidate(Box::new(candidate)),
        }
    }
}

impl EvidenceEventResponse {
    pub(crate) fn frame_evidence(
        sequence: u64,
        command: CommandName,
        item: FrameEvidenceData,
    ) -> Self {
        Self {
            schema_version: CONTRACT_VERSION,
            event: EventKind::Evidence.identifier(),
            sequence,
            command: command.identifier(),
            operation_id: None,
            record_type: EvidenceRecordType::FrameEvidence.identifier(),
            key: item.evidence_id().to_owned(),
            record: EvidenceRecord::FrameEvidence(Box::new(item)),
        }
    }
}

impl EvidenceEventResponse {
    pub(crate) fn audio_evidence(
        sequence: u64,
        command: CommandName,
        item: AudioEvidenceData,
    ) -> Self {
        Self {
            schema_version: CONTRACT_VERSION,
            event: EventKind::Evidence.identifier(),
            sequence,
            command: command.identifier(),
            operation_id: None,
            record_type: EvidenceRecordType::AudioEvidence.identifier(),
            key: item.evidence_id().to_owned(),
            record: EvidenceRecord::AudioEvidence(Box::new(item)),
        }
    }
}

impl EvidenceEventResponse {
    pub(crate) fn screen_change(
        sequence: u64,
        command: CommandName,
        change: ScreenChangeData,
    ) -> Self {
        Self {
            schema_version: CONTRACT_VERSION,
            event: EventKind::Evidence.identifier(),
            sequence,
            command: command.identifier(),
            operation_id: None,
            record_type: EvidenceRecordType::ScreenChange.identifier(),
            key: change.change_id().to_owned(),
            record: EvidenceRecord::ScreenChange(Box::new(change)),
        }
    }
}

/// A finite JSON Lines evidence stream: its evidence events, then the one
/// terminal event that ends it.
///
/// Hosts write any stream through this one view, so every command that
/// streams evidence (`transcript get`, `search`, `candidates`, `changes`,
/// the frame commands, `crop` and `audio`) is written identically.
pub trait EvidenceStream {
    /// The evidence events, in stream order.
    fn records(&self) -> &[EvidenceEventResponse];

    /// The terminal event that ends the stream.
    fn terminal(&self) -> &TerminalEventResponse;
}

/// Data of the terminal event that ends a `transcript.get` evidence stream.
///
/// It is the page's metadata without its items: the items were the preceding
/// evidence events, and `record_count` says how many there were so a reader
/// can prove it received all of them. `transcript_coverage` is the coverage of
/// the whole requested range, not of the page (#373): a stream that read over a
/// gap ends `partial`, as the `--json` result does.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct TranscriptStreamData {
    session_id: String,
    revision: TranscriptRevisionData,
    range: RangeData,
    record_count: usize,
    next_cursor: Option<String>,
    transcript_coverage: TranscriptCoverageData,
    #[serde(skip_serializing_if = "Option::is_none")]
    since: Option<SinceData>,
    /// The revision's newest speaker record (ADR 0031); absent when it has none.
    #[serde(skip_serializing_if = "Option::is_none")]
    speakers: Option<SpeakersData>,
}

/// One `transcript.get` page as a JSON Lines evidence stream.
///
/// The records are the page's segments in start order, numbered from 0; the
/// terminal event follows with the next sequence number. The stream is
/// bounded by the page limit: it holds at most that many evidence events and
/// exactly one terminal event.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TranscriptEvidenceStream {
    records: Vec<EvidenceEventResponse>,
    terminal: TerminalEventResponse,
}

impl TranscriptEvidenceStream {
    /// Presents one page of a revision as an evidence stream.
    ///
    /// The coverage of the requested range, and so whether the terminal result
    /// is `partial`, is that of the whole requested range, not of the page
    /// ([`TranscriptPresentation::coverage`]), as for the `--json` result.
    ///
    /// # Errors
    ///
    /// Returns the serialization error when the terminal data cannot be
    /// represented as JSON.
    pub fn new(
        page: &TranscriptPresentation<'_>,
        lifecycle: LifecycleResponse,
    ) -> Result<Self, serde_json::Error> {
        Self::with_speakers(page, None, lifecycle)
    }

    /// [`Self::new`] with the revision's speaker labels (ADR 0031): each record's
    /// `speaker_label` and the terminal data's `speakers`, from `speakers`, the
    /// revision's newest speaker record.
    ///
    /// # Errors
    ///
    /// Returns the serialization error when the terminal data cannot be
    /// represented as JSON.
    pub fn with_speakers(
        page: &TranscriptPresentation<'_>,
        speakers: Option<&SpeakerRecord>,
        lifecycle: LifecycleResponse,
    ) -> Result<Self, serde_json::Error> {
        let command = CommandName::TranscriptGet;
        let records: Vec<_> = (0_u64..)
            .zip(page.segments)
            .map(|(sequence, segment)| {
                EvidenceEventResponse::transcript_segment(
                    sequence,
                    command,
                    page.revision,
                    segment,
                    page.time_anchors,
                    speakers,
                    page.coverage,
                )
            })
            .collect();
        let data = TranscriptStreamData {
            session_id: page.session_id.as_str().to_owned(),
            revision: TranscriptRevisionData::new(page.revision),
            range: RangeData::new(page.range),
            record_count: records.len(),
            next_cursor: page.next_cursor.map(str::to_owned),
            transcript_coverage: TranscriptCoverageData::with_growth(page.coverage, page.growth),
            since: page.growth.since.map(SinceData::new),
            speakers: speakers.map(SpeakersData::new),
        };
        let result = crate::search::with_prompted_terms_warning(
            with_unlabelled_warning(
                finish_transcript_read(
                    OperationResponse::complete(command.identifier(), &data)?
                        .with_lifecycle(lifecycle),
                    page.coverage,
                ),
                speakers,
            ),
            page.segments
                .iter()
                .any(|segment| page.coverage.prompt_flags(segment).any()),
        );
        let terminal_sequence = u64::try_from(records.len()).unwrap_or(u64::MAX);
        Ok(Self {
            records,
            terminal: TerminalEventResponse::at_sequence(result, terminal_sequence),
        })
    }

    /// The evidence events, in stream order.
    #[must_use]
    pub fn records(&self) -> &[EvidenceEventResponse] {
        &self.records
    }

    /// The terminal event that ends the stream.
    #[must_use]
    pub const fn terminal(&self) -> &TerminalEventResponse {
        &self.terminal
    }
}

impl EvidenceStream for TranscriptEvidenceStream {
    fn records(&self) -> &[EvidenceEventResponse] {
        &self.records
    }

    fn terminal(&self) -> &TerminalEventResponse {
        &self.terminal
    }
}

#[cfg(test)]
mod tests {
    use super::{EventKind, EvidenceRecordType};

    #[test]
    fn event_kind_identifiers_are_distinct() {
        assert_ne!(
            EventKind::Evidence.identifier(),
            EventKind::Terminal.identifier()
        );
    }

    #[test]
    fn record_type_identifiers_are_snake_case() {
        for record_type in EvidenceRecordType::ALL {
            assert!(
                record_type
                    .identifier()
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte == b'_')
            );
        }
    }
}
