//! Versioned storage record of one transcript revision.
//!
//! A committed revision is stored as one immutable, content-addressed session
//! artifact of kind `transcript_record` and travels unchanged into retained
//! bundles. Decoding is strict (unknown fields, versions and values are
//! rejected) and rebuilds the revision through the domain constructors, so a
//! modified record cannot bypass the rules that produced it.
//!
//! Two versions exist. Version 1 records an imported revision and is still
//! the only version an import writes, byte for byte as before, so published
//! bundles and the v1 bundle schema stay valid. Version 2 records a revision
//! produced by local speech recognition: its run provenance, chunk outcomes
//! and each segment's provider times. Readers accept both. Imported revisions
//! carry no stored confidence: the domain fixes it to unknown.
//!
//! A version-2 revision spliced from the revision it supersedes (ADR 0017)
//! also stores `inherited`, the provenance of every revision whose segments it
//! carries, and each carried segment stores the revision and segment it came
//! from and its original origin. Both are omitted when empty, so a revision
//! that carries nothing is written exactly as increment 3a wrote it.
//!
//! A version-2 run prompted with the person's terms (ADR 0040) stores them as
//! `prompt_terms`, in the order given; a run without terms omits the field, so
//! its record is unchanged.

use std::num::{NonZeroU16, NonZeroU32};

use serde::{Deserialize, Serialize};
use vsift_application::SessionStorageError;
use vsift_domain::{
    AsrChunkOutcome, AsrChunkRecord, AsrDecodingProfile, AsrModel, AsrModelProfile, AsrProvider,
    AsrProviderBuild, AsrRun, AsrRunParts, CarriedFrom, ChunkLanguage, ChunkPlan, ChunkTime,
    Confidence, ConfidenceOrigin, CueSource, CueText, CueTiming, DetectionProbability,
    GivenLanguage, InheritedRevision, LanguageReading, LanguageSource, LanguageTag,
    LanguageTagError, MediaTime, PlannedChunk, PromptTerms, ProviderEndTrim, SegmentOrigin,
    SegmentRejectionCount, SegmentRejectionKind, Sha256Hex, SidecarIdentity, SourceId,
    SourceSegment, SourceSegmentId, SourceSegmentState, SpeakerLabel, SpokenLanguage, TimeRange,
    TranscriptFormat, TranscriptOffset, TranscriptProvenance, TranscriptRevision,
    TranscriptRevisionId, TranscriptRevisionParts, TranscriptSegment, TranscriptSegmentId,
    TranscriptSegmentParts, TranscriptWarning, TranscriptWarningKind, TranscriptWarnings,
};

/// Largest encoded transcript record a session will store or read.
///
/// Three times the supplied-file limit leaves room for the original text kept
/// beside marked-up cues; an import whose record would be larger is rejected
/// with a resource limit rather than stored partially.
pub const MAX_TRANSCRIPT_RECORD_BYTES: usize = 24 * 1024 * 1024;
const IMPORTED_RECORD_VERSION: u16 = 1;
const LOCAL_ASR_RECORD_VERSION: u16 = 2;
const NEWEST_RECORD_VERSION: u16 = LOCAL_ASR_RECORD_VERSION;
const RECORD_FORMAT: &str = "vsift.transcript_record";

pub mod part;

/// Encodes a revision as its bounded storage record.
///
/// An imported revision is written as version 1, exactly as before local ASR
/// existed; a local-ASR revision is written as version 2.
///
/// # Errors
///
/// Returns [`SessionStorageError::CapacityExhausted`] when the record would
/// exceed [`MAX_TRANSCRIPT_RECORD_BYTES`].
pub fn encode_transcript_record(
    revision: &TranscriptRevision,
) -> Result<Vec<u8>, SessionStorageError> {
    let bytes = match revision.provenance() {
        TranscriptProvenance::Imported {
            format,
            sidecar,
            offset,
        } => serde_json::to_vec(&StoredTranscript::from_revision(
            revision, *format, sidecar, *offset,
        )),
        TranscriptProvenance::LocalAsr(run) => {
            serde_json::to_vec(&StoredAsrTranscript::from_revision(revision, run))
        }
    }
    .map_err(|_| SessionStorageError::Io)?;
    if bytes.len() > MAX_TRANSCRIPT_RECORD_BYTES {
        return Err(SessionStorageError::CapacityExhausted);
    }
    Ok(bytes)
}

/// Decodes and revalidates a stored revision of either version.
///
/// # Errors
///
/// Returns [`SessionStorageError::UnsupportedVersion`] for a newer record and
/// [`SessionStorageError::IntegrityFailure`] for anything malformed, oversized
/// or violating a domain invariant.
pub fn decode_transcript_record(bytes: &[u8]) -> Result<TranscriptRevision, SessionStorageError> {
    #[derive(Deserialize)]
    struct VersionProbe {
        schema_version: u16,
    }
    if bytes.len() > MAX_TRANSCRIPT_RECORD_BYTES {
        return Err(SessionStorageError::IntegrityFailure);
    }
    let probe: VersionProbe =
        serde_json::from_slice(bytes).map_err(|_| SessionStorageError::IntegrityFailure)?;
    let revision = match probe.schema_version {
        IMPORTED_RECORD_VERSION => serde_json::from_slice::<StoredTranscript>(bytes)
            .ok()
            .and_then(StoredTranscript::into_revision),
        LOCAL_ASR_RECORD_VERSION => serde_json::from_slice::<StoredAsrTranscript>(bytes)
            .ok()
            .and_then(StoredAsrTranscript::into_revision),
        newer if newer > NEWEST_RECORD_VERSION => {
            return Err(SessionStorageError::UnsupportedVersion);
        }
        _ => None,
    };
    revision.ok_or(SessionStorageError::IntegrityFailure)
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct StoredTranscript {
    schema_version: u16,
    format: String,
    revision_id: String,
    revision: u32,
    source_id: String,
    source_segment: StoredSourceSegment,
    origin: StoredOrigin,
    offset_us: i64,
    sidecar: StoredSidecar,
    language: Option<String>,
    warnings: Vec<StoredWarning>,
    segments: Vec<StoredSegment>,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct StoredSourceSegment {
    id: String,
    index: u32,
    start_us: u64,
    end_us: u64,
    state: StoredSegmentState,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum StoredSegmentState {
    Closed,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum StoredOrigin {
    ImportedSrt,
    ImportedWebvtt,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct StoredSidecar {
    sha256: String,
    bytes: u64,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct StoredWarning {
    kind: StoredWarningKind,
    count: u32,
    first_cue: u32,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum StoredWarningKind {
    EmptyCuesSkipped,
    MarkupRemoved,
    SpeakerLabelDiscarded,
    OverlappingCues,
    CuesOutsideSource,
    CuesCrossingSourceBoundary,
    ProviderSegmentsRejected,
    ProviderEndTrimmed,
    NonSpeechMarkersRemoved,
    SeamDuplicatesRemoved,
    SilentChunksSkipped,
    NoSpeechRecognised,
    /// Written only by a revision with an unusable chunk (#353): the releases
    /// before it read the kind as damage, as they read the outcome.
    ProviderChunksRejected,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct StoredSegment {
    id: String,
    ordinal: u32,
    start_us: u64,
    end_us: u64,
    text: String,
    original_text: Option<String>,
    speaker: Option<String>,
    cue_ordinal: u32,
    cue_line: u32,
    cue_start_us: u64,
    cue_end_us: u64,
}

impl StoredTranscript {
    fn from_revision(
        revision: &TranscriptRevision,
        format: TranscriptFormat,
        sidecar: &SidecarIdentity,
        offset: TranscriptOffset,
    ) -> Self {
        Self {
            schema_version: IMPORTED_RECORD_VERSION,
            format: RECORD_FORMAT.to_owned(),
            revision_id: revision.id().as_str().to_owned(),
            revision: revision.number(),
            source_id: revision.source_id().as_str().to_owned(),
            source_segment: StoredSourceSegment::from_domain(revision.source_segment()),
            origin: match format {
                TranscriptFormat::Srt => StoredOrigin::ImportedSrt,
                TranscriptFormat::WebVtt => StoredOrigin::ImportedWebvtt,
            },
            offset_us: offset.as_micros(),
            sidecar: StoredSidecar {
                sha256: sidecar.sha256().to_owned(),
                bytes: sidecar.bytes(),
            },
            language: revision.language().map(|tag| tag.as_str().to_owned()),
            warnings: stored_warnings(revision.warnings()),
            segments: revision
                .segments()
                .iter()
                .filter_map(|segment| {
                    let SegmentOrigin::ImportedCue { cue, timing } = segment.origin() else {
                        // The domain guarantees an imported revision holds only cues.
                        return None;
                    };
                    Some(StoredSegment {
                        id: segment.id().as_str().to_owned(),
                        ordinal: segment.ordinal(),
                        start_us: segment.range().start().as_micros(),
                        end_us: segment.range().end().as_micros(),
                        text: segment.text().text().to_owned(),
                        original_text: segment.text().original().map(str::to_owned),
                        speaker: segment.speaker().map(|label| label.as_str().to_owned()),
                        cue_ordinal: cue.ordinal(),
                        cue_line: cue.line(),
                        cue_start_us: timing.start_micros(),
                        cue_end_us: timing.end_micros(),
                    })
                })
                .collect(),
        }
    }

    fn into_revision(self) -> Option<TranscriptRevision> {
        if self.schema_version != IMPORTED_RECORD_VERSION || self.format != RECORD_FORMAT {
            return None;
        }
        let source_segment = self.source_segment.into_domain()?;
        let revision_id = TranscriptRevisionId::parse(self.revision_id).ok()?;
        let mut segments = Vec::with_capacity(self.segments.len());
        for segment in self.segments {
            segments.push(segment.into_domain()?);
        }
        let warnings = domain_warnings(self.warnings)?;
        // Version 1 is the import record: local-ASR warning kinds cannot occur in it.
        if warnings
            .as_slice()
            .iter()
            .any(|warning| warning.kind().is_local_asr())
        {
            return None;
        }
        TranscriptRevision::new(TranscriptRevisionParts {
            id: revision_id,
            number: NonZeroU32::new(self.revision)?,
            source_id: SourceId::parse(self.source_id).ok()?,
            source_segment,
            provenance: TranscriptProvenance::Imported {
                format: match self.origin {
                    StoredOrigin::ImportedSrt => TranscriptFormat::Srt,
                    StoredOrigin::ImportedWebvtt => TranscriptFormat::WebVtt,
                },
                sidecar: SidecarIdentity::new(self.sidecar.sha256, self.sidecar.bytes).ok()?,
                offset: TranscriptOffset::from_micros(self.offset_us).ok()?,
            },
            supersedes: None,
            replaced_range: None,
            inherited: Vec::new(),
            carried_untranscribed: Vec::new(),
            unplaced: Vec::new(),
            wordless: Vec::new(),
            language: optional_language(self.language).ok()?,
            segments,
            warnings,
        })
        .ok()
    }
}

impl StoredSourceSegment {
    fn from_domain(segment: &SourceSegment) -> Self {
        Self {
            id: segment.id().as_str().to_owned(),
            index: segment.index(),
            start_us: segment.range().start().as_micros(),
            end_us: segment.range().end().as_micros(),
            state: match segment.state() {
                SourceSegmentState::Closed => StoredSegmentState::Closed,
            },
        }
    }

    fn into_domain(self) -> Option<SourceSegment> {
        let StoredSegmentState::Closed = self.state;
        if self.index != 0 || self.start_us != 0 {
            return None;
        }
        let id = SourceSegmentId::parse(self.id).ok()?;
        SourceSegment::whole_file(id, MediaTime::from_micros(self.end_us)).ok()
    }
}

impl StoredSegment {
    fn into_domain(self) -> Option<TranscriptSegment> {
        let text = stored_text(self.text, self.original_text)?;
        let speaker = match self.speaker {
            Some(label) => Some(SpeakerLabel::parse(label).ok()?),
            None => None,
        };
        Some(TranscriptSegment::new(TranscriptSegmentParts {
            id: TranscriptSegmentId::parse(self.id).ok()?,
            ordinal: NonZeroU32::new(self.ordinal)?,
            range: stored_range(self.start_us, self.end_us)?,
            text,
            speaker,
            confidence: Confidence::unknown(),
            origin: SegmentOrigin::ImportedCue {
                cue: CueSource::new(
                    NonZeroU32::new(self.cue_ordinal)?,
                    NonZeroU32::new(self.cue_line)?,
                ),
                timing: CueTiming::new(self.cue_start_us, self.cue_end_us).ok()?,
            },
        }))
    }
}

/// Version 2: a revision recognised locally from the source's own audio.
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct StoredAsrTranscript {
    schema_version: u16,
    format: String,
    revision_id: String,
    revision: u32,
    source_id: String,
    source_segment: StoredSourceSegment,
    origin: StoredAsrOrigin,
    run: StoredAsrRun,
    supersedes: Option<String>,
    replaced_range: Option<StoredRange>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    inherited: Vec<StoredInherited>,
    /// What the superseded revision did not cover outside `replaced_range` and
    /// that a window or file this revision carries would otherwise be counted
    /// over (#353). It is written only when there is any, so every other
    /// record is written exactly as before. A release before it reads the
    /// member as damage, as it reads an `unusable` chunk. Only a part that some
    /// run read and cannot vouch for is ever under such a window or file: a part
    /// a run could not use (an `unusable` chunk) or, since #359, a stretch where
    /// a run wrote words that no segment holds (`unplaced_ranges`). So only a
    /// session whose chain holds one of the two has such a record; a test checks
    /// it for every chain of a grid, and a chain that began with a range, or
    /// whose runs are apart, records nothing.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    carried_untranscribed: Vec<StoredRange>,
    /// The stretches of this record's own run where the recogniser wrote words
    /// that were rejected and that no segment holds (#359), in start order and
    /// merged. Written only when there is any, so every other record is written
    /// exactly as before; a release before it reads the member as damage. Only
    /// a run that rejected a segment with words and kept nothing over the
    /// stretch where they may lie has it, and a record of a chain whose
    /// base had one may also carry `carried_untranscribed`. **This decoder is
    /// more lenient than the schema, on purpose**: the schema asks for at least
    /// one stretch, and an empty list is read here as no stretch, as it is for
    /// `carried_untranscribed`, because a reader should not refuse a record whose
    /// only fault is a list that says nothing. What a list may hold (order,
    /// merging, bounds, count) is the revision's own validation on reading, not
    /// the decoder's.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    unplaced_ranges: Vec<StoredRange>,
    /// The stretches of this record's own run where a chunk wrote no words
    /// over audio that is not silent (story Q19), in start order and merged.
    /// Written only when there is any, so every other record is written
    /// exactly as before; a release before it reads the member as damage. An
    /// empty list is read as no stretch, as for `unplaced_ranges`, and what a
    /// list may hold is the revision's own validation on reading.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    wordless_ranges: Vec<StoredRange>,
    /// For a stopped revision (ADR 0033, D1), the time its run had published
    /// until when it stopped; for an open revision's part, the time it is
    /// published until. Written only then, so every sealed record is written
    /// exactly as before.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    published_until_us: Option<u64>,
    language: Option<String>,
    warnings: Vec<StoredWarning>,
    /// The breakdown of the `provider_segments_rejected` warning: how many of
    /// each chunk's segments were rejected for each reason (story Q19), in
    /// chunk order and then kind order. Written only when there is any, so
    /// every other record is written exactly as before; a release before it
    /// reads the member as damage. Its counts must add up to the warning's,
    /// which the domain checks on reading. A record written before the member
    /// existed keeps its count alone.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    rejected_segments: Vec<StoredRejectedSegments>,
    segments: Vec<StoredAsrEntry>,
}

/// One chunk's count of segments rejected for one reason.
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct StoredRejectedSegments {
    chunk_ordinal: u32,
    kind: StoredRejectionKind,
    count: u32,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum StoredRejectionKind {
    EmptyRange,
    StartsAfterAudio,
    EndPastBound,
    OutsideSource,
}

impl StoredRejectedSegments {
    const fn from_domain(entry: SegmentRejectionCount) -> Self {
        Self {
            chunk_ordinal: entry.chunk_ordinal().get(),
            kind: match entry.kind() {
                SegmentRejectionKind::EmptyRange => StoredRejectionKind::EmptyRange,
                SegmentRejectionKind::StartsAfterAudio => StoredRejectionKind::StartsAfterAudio,
                SegmentRejectionKind::EndPastBound => StoredRejectionKind::EndPastBound,
                SegmentRejectionKind::OutsideSource => StoredRejectionKind::OutsideSource,
            },
            count: entry.count().get(),
        }
    }

    fn into_domain(self) -> Option<SegmentRejectionCount> {
        Some(SegmentRejectionCount::new(
            NonZeroU32::new(self.chunk_ordinal)?,
            match self.kind {
                StoredRejectionKind::EmptyRange => SegmentRejectionKind::EmptyRange,
                StoredRejectionKind::StartsAfterAudio => SegmentRejectionKind::StartsAfterAudio,
                StoredRejectionKind::EndPastBound => SegmentRejectionKind::EndPastBound,
                StoredRejectionKind::OutsideSource => SegmentRejectionKind::OutsideSource,
            },
            NonZeroU32::new(self.count)?,
        ))
    }
}

/// One segment of a version-2 record: recognised by the record's own run, or
/// carried from an earlier revision. The two shapes share no distinguishing
/// tag because a recognised segment keeps exactly the fields increment 3a
/// wrote; each shape rejects the other's fields, so exactly one decodes.
#[derive(Debug, Deserialize, Serialize)]
#[serde(untagged)]
enum StoredAsrEntry {
    Recognised(StoredAsrSegment),
    Carried(StoredCarriedSegment),
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct StoredCarriedSegment {
    id: String,
    ordinal: u32,
    start_us: u64,
    end_us: u64,
    text: String,
    original_text: Option<String>,
    speaker: Option<String>,
    confidence_basis_points: Option<u16>,
    carried_from: StoredCarriedFrom,
    origin: StoredCarriedOrigin,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct StoredCarriedFrom {
    revision_id: String,
    segment_id: String,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
enum StoredCarriedOrigin {
    ImportedCue {
        cue_ordinal: u32,
        cue_line: u32,
        cue_start_us: u64,
        cue_end_us: u64,
    },
    LocalAsr {
        chunk: u32,
        provider_start_us: u64,
        provider_end_us: u64,
        end_trim: StoredEndTrim,
    },
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct StoredInherited {
    revision_id: String,
    language: Option<String>,
    provenance: StoredInheritedProvenance,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
enum StoredInheritedProvenance {
    Imported {
        origin: StoredOrigin,
        offset_us: i64,
        sidecar: StoredSidecar,
    },
    LocalAsr(StoredAsrRun),
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum StoredAsrOrigin {
    LocalAsr,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct StoredRange {
    start_us: u64,
    end_us: u64,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct StoredAsrRun {
    provider: StoredAsrProvider,
    executable_sha256: String,
    model_profile: StoredModelProfile,
    model_sha256: String,
    decoding_profile: StoredDecodingProfile,
    window_us: u64,
    overlap_us: u64,
    threads: u16,
    audio_stream: u32,
    chunks: Vec<StoredChunk>,
    /// The person's terms the run was prompted with (ADR 0040); omitted when
    /// there were none, so a run without terms is written as before.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    prompt_terms: Option<Vec<String>>,
    /// The language a person gave for the run (story Q23); omitted when the
    /// run found its own, so such a run is written as before.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    given_language: Option<StoredGivenLanguage>,
}

/// The language a person gave, and whether for this run or for the one it
/// supersedes.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct StoredGivenLanguage {
    language: String,
    source: String,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum StoredAsrProvider {
    WhisperCpp,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum StoredModelProfile {
    Base,
    #[serde(rename = "base_q5_1")]
    BaseQ5_1,
    Small,
    #[serde(rename = "small_q5_1")]
    SmallQ5_1,
    Unreviewed,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
enum StoredDecodingProfile {
    #[serde(rename = "r0-v1")]
    R0V1,
    #[serde(rename = "r0-v2")]
    R0V2,
    #[serde(rename = "r0-v3")]
    R0V3,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct StoredChunk {
    index: u32,
    start_us: u64,
    end_us: u64,
    outcome: StoredChunkOutcome,
    audio: Option<StoredRange>,
    /// What the run made of the chunk's language (decoding profile `r0-v3`,
    /// story Q23); omitted when it made nothing of it, as every earlier run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    language: Option<StoredChunkLanguage>,
}

/// A transcribed chunk's language, judged once and never worked out again.
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct StoredChunkLanguage {
    /// The language its text is written in.
    written: String,
    /// The language it was first heard as.
    heard: String,
    /// How sure the recogniser was of `heard`, in millionths; omitted when it
    /// did not matter or could not be read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    probability_millionths: Option<u32>,
    /// Whether a reader is told to check it against the audio.
    suspected: bool,
}

impl StoredChunkLanguage {
    fn from_domain(language: &ChunkLanguage) -> Self {
        Self {
            written: language.written().code().to_owned(),
            heard: language.heard().code().to_owned(),
            probability_millionths: language.probability().map(DetectionProbability::millionths),
            suspected: match language.reading() {
                LanguageReading::Suspected => true,
                LanguageReading::AsWritten => false,
            },
        }
    }

    fn into_domain(self) -> Option<ChunkLanguage> {
        Some(ChunkLanguage::new(
            SpokenLanguage::parse(&self.written)?,
            SpokenLanguage::parse(&self.heard)?,
            match self.probability_millionths {
                Some(value) => Some(DetectionProbability::from_millionths(value)?),
                None => None,
            },
            if self.suspected {
                LanguageReading::Suspected
            } else {
                LanguageReading::AsWritten
            },
        ))
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum StoredChunkOutcome {
    Transcribed,
    Silent,
    NoAudio,
    /// The recognizer's answer for the chunk could not be used (#353). It
    /// carries its decoded range, like `silent`. A release before this one
    /// reads the name as damage, so a revision stores it only when the run had
    /// such a chunk, and every other revision is written exactly as before.
    Unusable,
    /// A chunk an open revision has not published yet (ADR 0033). Only the
    /// parts of an open revision hold it; a sealed record never does.
    Pending,
    /// A chunk a stopped run never reached (ADR 0033, D1). Only a stopped
    /// revision holds it, so every other record is written exactly as before;
    /// a release before 0.3.0 reads the name as damage (L-221).
    NotReached,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct StoredAsrSegment {
    id: String,
    ordinal: u32,
    start_us: u64,
    end_us: u64,
    text: String,
    confidence_basis_points: Option<u16>,
    chunk: u32,
    provider_start_us: u64,
    provider_end_us: u64,
    end_trim: StoredEndTrim,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum StoredEndTrim {
    Unchanged,
    TrimmedToAudioEnd,
}

impl StoredAsrTranscript {
    fn from_revision(revision: &TranscriptRevision, run: &AsrRun) -> Self {
        Self::from_revision_from(revision, run, 0)
    }

    /// The record of `revision` with only its segments from position `first`
    /// on: what one part of an open revision stores (ADR 0033).
    pub(crate) fn from_revision_from(
        revision: &TranscriptRevision,
        run: &AsrRun,
        first: usize,
    ) -> Self {
        Self {
            published_until_us: revision.published_until().map(MediaTime::as_micros),
            schema_version: LOCAL_ASR_RECORD_VERSION,
            format: RECORD_FORMAT.to_owned(),
            revision_id: revision.id().as_str().to_owned(),
            revision: revision.number(),
            source_id: revision.source_id().as_str().to_owned(),
            source_segment: StoredSourceSegment::from_domain(revision.source_segment()),
            origin: StoredAsrOrigin::LocalAsr,
            run: StoredAsrRun::from_domain(run),
            supersedes: revision.supersedes().map(|id| id.as_str().to_owned()),
            replaced_range: revision.replaced_range().map(StoredRange::from_domain),
            inherited: revision
                .inherited()
                .iter()
                .map(StoredInherited::from_domain)
                .collect(),
            carried_untranscribed: revision
                .carried_untranscribed()
                .iter()
                .copied()
                .map(StoredRange::from_domain)
                .collect(),
            unplaced_ranges: revision
                .unplaced()
                .iter()
                .copied()
                .map(StoredRange::from_domain)
                .collect(),
            wordless_ranges: revision
                .wordless()
                .iter()
                .copied()
                .map(StoredRange::from_domain)
                .collect(),
            language: revision.language().map(|tag| tag.as_str().to_owned()),
            warnings: stored_warnings(revision.warnings()),
            rejected_segments: revision
                .warnings()
                .rejected_segments()
                .iter()
                .copied()
                .map(StoredRejectedSegments::from_domain)
                .collect(),
            segments: revision
                .segments()
                .iter()
                .skip(first)
                .filter_map(StoredAsrEntry::from_domain)
                .collect(),
        }
    }

    /// A sealed or stopped revision. An open one is never a record of its own:
    /// it is read from its parts ([`part`]).
    fn into_revision(self) -> Option<TranscriptRevision> {
        let (parts, published_until) = self.into_parts()?;
        match published_until {
            None => TranscriptRevision::new(parts).ok(),
            Some(stopped_at) => TranscriptRevision::new_stopped(parts, stopped_at).ok(),
        }
    }

    /// Every part of the revision the record holds, and the time it is
    /// published until, if it names one.
    pub(crate) fn into_parts(self) -> Option<(TranscriptRevisionParts, Option<MediaTime>)> {
        if self.schema_version != LOCAL_ASR_RECORD_VERSION || self.format != RECORD_FORMAT {
            return None;
        }
        let published_until = self.published_until_us.map(MediaTime::from_micros);
        let StoredAsrOrigin::LocalAsr = self.origin;
        let source_segment = self.source_segment.into_domain()?;
        let run = self.run.into_domain(source_segment.id())?;
        let mut inherited = Vec::with_capacity(self.inherited.len());
        for entry in self.inherited {
            inherited.push(entry.into_domain(source_segment.id())?);
        }
        let mut segments = Vec::with_capacity(self.segments.len());
        for segment in self.segments {
            segments.push(segment.into_domain()?);
        }
        let supersedes = match self.supersedes {
            Some(id) => Some(TranscriptRevisionId::parse(id).ok()?),
            None => None,
        };
        let replaced_range = match self.replaced_range {
            Some(range) => Some(stored_range(range.start_us, range.end_us)?),
            None => None,
        };
        let mut carried_untranscribed = Vec::with_capacity(self.carried_untranscribed.len());
        for range in self.carried_untranscribed {
            carried_untranscribed.push(stored_range(range.start_us, range.end_us)?);
        }
        let mut unplaced = Vec::with_capacity(self.unplaced_ranges.len());
        for range in self.unplaced_ranges {
            unplaced.push(stored_range(range.start_us, range.end_us)?);
        }
        let mut wordless = Vec::with_capacity(self.wordless_ranges.len());
        for range in self.wordless_ranges {
            wordless.push(stored_range(range.start_us, range.end_us)?);
        }
        let mut rejected = Vec::with_capacity(self.rejected_segments.len());
        for entry in self.rejected_segments {
            rejected.push(entry.into_domain()?);
        }
        let warnings = domain_warnings(self.warnings)?
            .with_rejected_segments(rejected)
            .ok()?;
        Some((
            TranscriptRevisionParts {
                id: TranscriptRevisionId::parse(self.revision_id).ok()?,
                number: NonZeroU32::new(self.revision)?,
                source_id: SourceId::parse(self.source_id).ok()?,
                source_segment,
                provenance: TranscriptProvenance::LocalAsr(run),
                supersedes,
                replaced_range,
                inherited,
                carried_untranscribed,
                unplaced,
                wordless,
                language: optional_language(self.language).ok()?,
                segments,
                warnings,
            },
            published_until,
        ))
    }
}

impl StoredRange {
    const fn from_domain(range: TimeRange) -> Self {
        Self {
            start_us: range.start().as_micros(),
            end_us: range.end().as_micros(),
        }
    }
}

impl StoredAsrRun {
    fn from_domain(run: &AsrRun) -> Self {
        Self {
            provider: match run.provider().provider() {
                AsrProvider::WhisperCpp => StoredAsrProvider::WhisperCpp,
            },
            executable_sha256: run.provider().executable_sha256().as_str().to_owned(),
            model_profile: match run.model().profile() {
                AsrModelProfile::Base => StoredModelProfile::Base,
                AsrModelProfile::BaseQ5_1 => StoredModelProfile::BaseQ5_1,
                AsrModelProfile::Small => StoredModelProfile::Small,
                AsrModelProfile::SmallQ5_1 => StoredModelProfile::SmallQ5_1,
                AsrModelProfile::Unreviewed => StoredModelProfile::Unreviewed,
            },
            model_sha256: run.model().sha256().as_str().to_owned(),
            decoding_profile: match run.decoding() {
                AsrDecodingProfile::R0V1 => StoredDecodingProfile::R0V1,
                AsrDecodingProfile::R0V2 => StoredDecodingProfile::R0V2,
                AsrDecodingProfile::R0V3 => StoredDecodingProfile::R0V3,
            },
            window_us: run.plan().window_us(),
            overlap_us: run.plan().overlap_us(),
            threads: run.threads().get(),
            audio_stream: run.audio_stream(),
            chunks: run
                .chunks()
                .iter()
                .map(|record| {
                    let (outcome, audio) = match record.outcome() {
                        AsrChunkOutcome::Transcribed { audio } => {
                            (StoredChunkOutcome::Transcribed, Some(audio))
                        }
                        AsrChunkOutcome::Silent { audio } => {
                            (StoredChunkOutcome::Silent, Some(audio))
                        }
                        AsrChunkOutcome::NoAudio => (StoredChunkOutcome::NoAudio, None),
                        AsrChunkOutcome::Unusable { audio } => {
                            (StoredChunkOutcome::Unusable, Some(audio))
                        }
                        AsrChunkOutcome::Pending => (StoredChunkOutcome::Pending, None),
                        AsrChunkOutcome::NotReached => (StoredChunkOutcome::NotReached, None),
                    };
                    StoredChunk {
                        index: record.chunk().index(),
                        start_us: record.chunk().window().start().as_micros(),
                        end_us: record.chunk().window().end().as_micros(),
                        outcome,
                        audio: audio.map(StoredRange::from_domain),
                        language: record.language().map(StoredChunkLanguage::from_domain),
                    }
                })
                .collect(),
            prompt_terms: run.prompt_terms().map(|terms| terms.terms().to_vec()),
            given_language: run.given_language().map(|given| StoredGivenLanguage {
                language: given.code().to_owned(),
                source: given.source.identifier().to_owned(),
            }),
        }
    }

    fn into_domain(self, source_segment: &SourceSegmentId) -> Option<AsrRun> {
        // Stored terms are held to the rules they were accepted under: a list
        // that would be refused, trimmed or merged today is not one a run
        // wrote, so the record is refused.
        let prompt_terms = match self.prompt_terms {
            Some(stored) => {
                let terms = PromptTerms::from_terms(stored.iter().map(String::as_str)).ok()?;
                if terms.terms() != stored.as_slice() {
                    return None;
                }
                Some(terms)
            }
            None => None,
        };
        let given_language = match self.given_language {
            Some(stored) => Some(GivenLanguage {
                language: SpokenLanguage::parse(&stored.language)?,
                source: LanguageSource::parse(&stored.source)?,
            }),
            None => None,
        };
        let mut chunks = Vec::with_capacity(self.chunks.len());
        for chunk in self.chunks {
            let audio = match chunk.audio {
                Some(range) => Some(stored_range(range.start_us, range.end_us)?),
                None => None,
            };
            let outcome = match (chunk.outcome, audio) {
                (StoredChunkOutcome::Transcribed, Some(audio)) => {
                    AsrChunkOutcome::Transcribed { audio }
                }
                (StoredChunkOutcome::Silent, Some(audio)) => AsrChunkOutcome::Silent { audio },
                (StoredChunkOutcome::NoAudio, None) => AsrChunkOutcome::NoAudio,
                (StoredChunkOutcome::Unusable, Some(audio)) => AsrChunkOutcome::Unusable { audio },
                (StoredChunkOutcome::Pending, None) => AsrChunkOutcome::Pending,
                (StoredChunkOutcome::NotReached, None) => AsrChunkOutcome::NotReached,
                _ => return None,
            };
            let language = match chunk.language {
                // Only text has a language.
                Some(language) if matches!(outcome, AsrChunkOutcome::Transcribed { .. }) => {
                    Some(language.into_domain()?)
                }
                Some(_) => return None,
                None => None,
            };
            chunks.push(
                AsrChunkRecord::new(
                    PlannedChunk::new(
                        source_segment.clone(),
                        chunk.index,
                        stored_range(chunk.start_us, chunk.end_us)?,
                    ),
                    outcome,
                )
                .with_language(language),
            );
        }
        AsrRun::new(AsrRunParts {
            provider: AsrProviderBuild::new(
                match self.provider {
                    StoredAsrProvider::WhisperCpp => AsrProvider::WhisperCpp,
                },
                Sha256Hex::parse(self.executable_sha256).ok()?,
            ),
            model: AsrModel::new(
                match self.model_profile {
                    StoredModelProfile::Base => AsrModelProfile::Base,
                    StoredModelProfile::BaseQ5_1 => AsrModelProfile::BaseQ5_1,
                    StoredModelProfile::Small => AsrModelProfile::Small,
                    StoredModelProfile::SmallQ5_1 => AsrModelProfile::SmallQ5_1,
                    StoredModelProfile::Unreviewed => AsrModelProfile::Unreviewed,
                },
                Sha256Hex::parse(self.model_sha256).ok()?,
            ),
            decoding: match self.decoding_profile {
                StoredDecodingProfile::R0V1 => AsrDecodingProfile::R0V1,
                StoredDecodingProfile::R0V2 => AsrDecodingProfile::R0V2,
                StoredDecodingProfile::R0V3 => AsrDecodingProfile::R0V3,
            },
            plan: ChunkPlan::new(self.window_us, self.overlap_us).ok()?,
            threads: NonZeroU16::new(self.threads)?,
            audio_stream: self.audio_stream,
            chunks,
        })
        .ok()
        .map(|run| {
            run.with_prompt_terms(prompt_terms)
                .with_given_language(given_language)
        })
    }
}

impl StoredAsrSegment {
    fn into_domain(self) -> Option<TranscriptSegment> {
        Some(TranscriptSegment::new(TranscriptSegmentParts {
            id: TranscriptSegmentId::parse(self.id).ok()?,
            ordinal: NonZeroU32::new(self.ordinal)?,
            range: stored_range(self.start_us, self.end_us)?,
            text: CueText::new(self.text.clone(), self.text).ok()?,
            speaker: None,
            confidence: stored_confidence(self.confidence_basis_points)?,
            origin: SegmentOrigin::Asr {
                chunk: self.chunk,
                provider_start: ChunkTime::from_micros(self.provider_start_us),
                provider_end: ChunkTime::from_micros(self.provider_end_us),
                trimmed: self.end_trim.into_domain(),
            },
        }))
    }
}

impl StoredEndTrim {
    const fn from_domain(trimmed: ProviderEndTrim) -> Self {
        match trimmed {
            ProviderEndTrim::Unchanged => Self::Unchanged,
            ProviderEndTrim::TrimmedToAudioEnd => Self::TrimmedToAudioEnd,
        }
    }

    const fn into_domain(self) -> ProviderEndTrim {
        match self {
            Self::Unchanged => ProviderEndTrim::Unchanged,
            Self::TrimmedToAudioEnd => ProviderEndTrim::TrimmedToAudioEnd,
        }
    }
}

/// Stored basis points are always an uncalibrated provider score: imports
/// store none, and the domain rejects a calibrated local-ASR score.
fn stored_confidence(basis_points: Option<u16>) -> Option<Confidence> {
    match basis_points {
        Some(points) => {
            Confidence::provider_score(points, ConfidenceOrigin::ProviderUncalibrated).ok()
        }
        None => Some(Confidence::unknown()),
    }
}

impl StoredAsrEntry {
    fn from_domain(segment: &TranscriptSegment) -> Option<Self> {
        let common = |segment: &TranscriptSegment| {
            (
                segment.id().as_str().to_owned(),
                segment.ordinal(),
                segment.range().start().as_micros(),
                segment.range().end().as_micros(),
                segment.text().text().to_owned(),
            )
        };
        match (segment.carried_from(), segment.origin()) {
            (
                None,
                SegmentOrigin::Asr {
                    chunk,
                    provider_start,
                    provider_end,
                    trimmed,
                },
            ) => {
                let (id, ordinal, start_us, end_us, text) = common(segment);
                Some(Self::Recognised(StoredAsrSegment {
                    id,
                    ordinal,
                    start_us,
                    end_us,
                    text,
                    confidence_basis_points: segment.confidence().basis_points(),
                    chunk,
                    provider_start_us: provider_start.as_micros(),
                    provider_end_us: provider_end.as_micros(),
                    end_trim: StoredEndTrim::from_domain(trimmed),
                }))
            }
            (Some(carried_from), origin) => {
                let (id, ordinal, start_us, end_us, text) = common(segment);
                Some(Self::Carried(StoredCarriedSegment {
                    id,
                    ordinal,
                    start_us,
                    end_us,
                    text,
                    original_text: segment.text().original().map(str::to_owned),
                    speaker: segment.speaker().map(|label| label.as_str().to_owned()),
                    confidence_basis_points: segment.confidence().basis_points(),
                    carried_from: StoredCarriedFrom {
                        revision_id: carried_from.revision().as_str().to_owned(),
                        segment_id: carried_from.segment().as_str().to_owned(),
                    },
                    origin: StoredCarriedOrigin::from_domain(origin),
                }))
            }
            // The domain guarantees a local-ASR revision's own segments are ASR segments.
            (None, SegmentOrigin::ImportedCue { .. }) => None,
        }
    }

    fn into_domain(self) -> Option<TranscriptSegment> {
        match self {
            Self::Recognised(segment) => segment.into_domain(),
            Self::Carried(segment) => segment.into_domain(),
        }
    }
}

impl StoredCarriedOrigin {
    const fn from_domain(origin: SegmentOrigin) -> Self {
        match origin {
            SegmentOrigin::ImportedCue { cue, timing } => Self::ImportedCue {
                cue_ordinal: cue.ordinal(),
                cue_line: cue.line(),
                cue_start_us: timing.start_micros(),
                cue_end_us: timing.end_micros(),
            },
            SegmentOrigin::Asr {
                chunk,
                provider_start,
                provider_end,
                trimmed,
            } => Self::LocalAsr {
                chunk,
                provider_start_us: provider_start.as_micros(),
                provider_end_us: provider_end.as_micros(),
                end_trim: StoredEndTrim::from_domain(trimmed),
            },
        }
    }

    fn into_domain(self) -> Option<SegmentOrigin> {
        Some(match self {
            Self::ImportedCue {
                cue_ordinal,
                cue_line,
                cue_start_us,
                cue_end_us,
            } => SegmentOrigin::ImportedCue {
                cue: CueSource::new(NonZeroU32::new(cue_ordinal)?, NonZeroU32::new(cue_line)?),
                timing: CueTiming::new(cue_start_us, cue_end_us).ok()?,
            },
            Self::LocalAsr {
                chunk,
                provider_start_us,
                provider_end_us,
                end_trim,
            } => SegmentOrigin::Asr {
                chunk,
                provider_start: ChunkTime::from_micros(provider_start_us),
                provider_end: ChunkTime::from_micros(provider_end_us),
                trimmed: end_trim.into_domain(),
            },
        })
    }
}

impl StoredCarriedSegment {
    fn into_domain(self) -> Option<TranscriptSegment> {
        let speaker = match self.speaker {
            Some(label) => Some(SpeakerLabel::parse(label).ok()?),
            None => None,
        };
        Some(
            TranscriptSegment::new(TranscriptSegmentParts {
                id: TranscriptSegmentId::parse(self.id).ok()?,
                ordinal: NonZeroU32::new(self.ordinal)?,
                range: stored_range(self.start_us, self.end_us)?,
                text: stored_text(self.text, self.original_text)?,
                speaker,
                confidence: stored_confidence(self.confidence_basis_points)?,
                origin: self.origin.into_domain()?,
            })
            .with_carried_from(CarriedFrom::new(
                TranscriptRevisionId::parse(self.carried_from.revision_id).ok()?,
                TranscriptSegmentId::parse(self.carried_from.segment_id).ok()?,
            )),
        )
    }
}

impl StoredInherited {
    fn from_domain(inherited: &InheritedRevision) -> Self {
        Self {
            revision_id: inherited.id().as_str().to_owned(),
            language: inherited.language().map(|tag| tag.as_str().to_owned()),
            provenance: match inherited.provenance() {
                TranscriptProvenance::Imported {
                    format,
                    sidecar,
                    offset,
                } => StoredInheritedProvenance::Imported {
                    origin: match format {
                        TranscriptFormat::Srt => StoredOrigin::ImportedSrt,
                        TranscriptFormat::WebVtt => StoredOrigin::ImportedWebvtt,
                    },
                    offset_us: offset.as_micros(),
                    sidecar: StoredSidecar {
                        sha256: sidecar.sha256().to_owned(),
                        bytes: sidecar.bytes(),
                    },
                },
                TranscriptProvenance::LocalAsr(run) => {
                    StoredInheritedProvenance::LocalAsr(StoredAsrRun::from_domain(run))
                }
            },
        }
    }

    fn into_domain(self, source_segment: &SourceSegmentId) -> Option<InheritedRevision> {
        let provenance = match self.provenance {
            StoredInheritedProvenance::Imported {
                origin,
                offset_us,
                sidecar,
            } => TranscriptProvenance::Imported {
                format: match origin {
                    StoredOrigin::ImportedSrt => TranscriptFormat::Srt,
                    StoredOrigin::ImportedWebvtt => TranscriptFormat::WebVtt,
                },
                sidecar: SidecarIdentity::new(sidecar.sha256, sidecar.bytes).ok()?,
                offset: TranscriptOffset::from_micros(offset_us).ok()?,
            },
            StoredInheritedProvenance::LocalAsr(run) => {
                TranscriptProvenance::LocalAsr(run.into_domain(source_segment)?)
            }
        };
        Some(InheritedRevision::new(
            TranscriptRevisionId::parse(self.revision_id).ok()?,
            provenance,
            optional_language(self.language).ok()?,
        ))
    }
}

fn stored_text(text: String, original: Option<String>) -> Option<CueText> {
    match original {
        Some(original) if original != text => CueText::new(text, original).ok(),
        Some(_) => None,
        None => CueText::new(text.clone(), text).ok(),
    }
}

fn stored_range(start_us: u64, end_us: u64) -> Option<TimeRange> {
    TimeRange::new(
        MediaTime::from_micros(start_us),
        MediaTime::from_micros(end_us),
    )
    .ok()
}

fn optional_language(language: Option<String>) -> Result<Option<LanguageTag>, LanguageTagError> {
    language.map(LanguageTag::parse).transpose()
}

fn stored_warnings(warnings: &TranscriptWarnings) -> Vec<StoredWarning> {
    warnings
        .as_slice()
        .iter()
        .map(|warning| StoredWarning {
            kind: StoredWarningKind::from_domain(warning.kind()),
            count: warning.count(),
            first_cue: warning.first_cue(),
        })
        .collect()
}

fn domain_warnings(warnings: Vec<StoredWarning>) -> Option<TranscriptWarnings> {
    TranscriptWarnings::from_stored(
        warnings
            .into_iter()
            .map(|warning| {
                TranscriptWarning::new(warning.kind.into_domain(), warning.count, warning.first_cue)
            })
            .collect::<Result<Vec<_>, _>>()
            .ok()?,
    )
    .ok()
}

impl StoredWarningKind {
    const fn from_domain(kind: TranscriptWarningKind) -> Self {
        match kind {
            TranscriptWarningKind::EmptyCuesSkipped => Self::EmptyCuesSkipped,
            TranscriptWarningKind::MarkupRemoved => Self::MarkupRemoved,
            TranscriptWarningKind::SpeakerLabelDiscarded => Self::SpeakerLabelDiscarded,
            TranscriptWarningKind::OverlappingCues => Self::OverlappingCues,
            TranscriptWarningKind::CuesOutsideSource => Self::CuesOutsideSource,
            TranscriptWarningKind::CuesCrossingSourceBoundary => Self::CuesCrossingSourceBoundary,
            TranscriptWarningKind::ProviderSegmentsRejected => Self::ProviderSegmentsRejected,
            TranscriptWarningKind::ProviderEndTrimmed => Self::ProviderEndTrimmed,
            TranscriptWarningKind::NonSpeechMarkersRemoved => Self::NonSpeechMarkersRemoved,
            TranscriptWarningKind::SeamDuplicatesRemoved => Self::SeamDuplicatesRemoved,
            TranscriptWarningKind::SilentChunksSkipped => Self::SilentChunksSkipped,
            TranscriptWarningKind::NoSpeechRecognised => Self::NoSpeechRecognised,
            TranscriptWarningKind::ProviderChunksRejected => Self::ProviderChunksRejected,
        }
    }

    const fn into_domain(self) -> TranscriptWarningKind {
        match self {
            Self::EmptyCuesSkipped => TranscriptWarningKind::EmptyCuesSkipped,
            Self::MarkupRemoved => TranscriptWarningKind::MarkupRemoved,
            Self::SpeakerLabelDiscarded => TranscriptWarningKind::SpeakerLabelDiscarded,
            Self::OverlappingCues => TranscriptWarningKind::OverlappingCues,
            Self::CuesOutsideSource => TranscriptWarningKind::CuesOutsideSource,
            Self::CuesCrossingSourceBoundary => TranscriptWarningKind::CuesCrossingSourceBoundary,
            Self::ProviderSegmentsRejected => TranscriptWarningKind::ProviderSegmentsRejected,
            Self::ProviderEndTrimmed => TranscriptWarningKind::ProviderEndTrimmed,
            Self::NonSpeechMarkersRemoved => TranscriptWarningKind::NonSpeechMarkersRemoved,
            Self::SeamDuplicatesRemoved => TranscriptWarningKind::SeamDuplicatesRemoved,
            Self::SilentChunksSkipped => TranscriptWarningKind::SilentChunksSkipped,
            Self::NoSpeechRecognised => TranscriptWarningKind::NoSpeechRecognised,
            Self::ProviderChunksRejected => TranscriptWarningKind::ProviderChunksRejected,
        }
    }
}
