//! Transcript evidence on the normalized source timeline.
//!
//! A transcript revision is an immutable, identified set of timestamped
//! segments for one source segment (ADR 0016 decision 4). This module owns the
//! business rules that decide which text becomes citable evidence:
//!
//! - cue order and overlap policy for imported sidecars;
//! - the one implementation of offset alignment (C-10);
//! - the rule that nothing outside the probed source timeline is imported, and
//!   nothing is clamped or shifted to make it fit (T-02);
//! - the rule that imported and unscored text never carries a manufactured
//!   confidence or speaker identity;
//! - the rule that every segment's source time is re-derivable from its own
//!   origin: an imported cue's timing plus the offset, or a local-ASR chunk's
//!   decoded start plus the provider's chunk-relative times (an end cut at the
//!   audio's end, and since story Q19 at the source's end, by the one rule of
//!   [`crate::asr`]).
//!
//! Byte parsing belongs to infrastructure adapters; they hand this module
//! validated values and let it decide. The local-ASR rules for chunks,
//! provider output and seams live in [`crate::asr`].

use std::{collections::HashSet, error::Error, fmt, num::NonZeroU32};

use crate::{
    AsrChunkOutcome, AsrRun, ChunkTime, Confidence, ConfidenceOrigin, EarlierTextRule, MediaTime,
    PageLimit, SourceId, SourceSegmentId, SpeakerLabel, TimeRange, TranscriptRevisionId,
    TranscriptSegmentId,
    asr::unplaced_limits,
    spans::{Span, merged, overlaps_any, span},
};

/// Largest supplied transcript file accepted for import.
pub const MAX_SUPPLIED_TRANSCRIPT_BYTES: u64 = 8 * 1024 * 1024;
/// Largest number of timed cues, including skipped empty cues, in one import.
pub const MAX_TRANSCRIPT_CUES: usize = 20_000;
/// Largest cue payload, before or after markup removal, in UTF-8 bytes.
pub const MAX_CUE_TEXT_BYTES: usize = 4_096;
/// Largest magnitude of an explicit transcript offset: twenty-four hours.
pub const MAX_TRANSCRIPT_OFFSET_MICROS: u64 = 86_400_000_000;
const MAX_LANGUAGE_TAG_BYTES: usize = 35;
const SHA256_HEX_LENGTH: usize = 64;

/// Sidecar syntax a supplied transcript was written in.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TranscriptFormat {
    /// `SubRip` (`.srt`) cues.
    Srt,
    /// W3C `WebVTT` (`.vtt`) cues.
    WebVtt,
}

impl TranscriptFormat {
    /// Stable machine-readable format identifier.
    #[must_use]
    pub const fn identifier(self) -> &'static str {
        match self {
            Self::Srt => "srt",
            Self::WebVtt => "webvtt",
        }
    }

    /// Alignment origin of cues imported from this format.
    #[must_use]
    pub const fn alignment_origin(self) -> AlignmentOrigin {
        match self {
            Self::Srt => AlignmentOrigin::ImportedSrt,
            Self::WebVtt => AlignmentOrigin::ImportedWebVtt,
        }
    }
}

/// How a transcript's timestamps were placed on the source timeline.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AlignmentOrigin {
    /// Timestamps written in a supplied `SubRip` file, plus the explicit offset.
    ImportedSrt,
    /// Timestamps written in a supplied `WebVTT` file, plus the explicit offset.
    ImportedWebVtt,
    /// Timestamps reported by a local speech recognizer for one decoded audio
    /// chunk, plus that chunk's observed first decoded timestamp.
    LocalAsr,
}

impl AlignmentOrigin {
    /// Stable machine-readable origin identifier.
    #[must_use]
    pub const fn identifier(self) -> &'static str {
        match self {
            Self::ImportedSrt => "imported_srt",
            Self::ImportedWebVtt => "imported_webvtt",
            Self::LocalAsr => "local_asr",
        }
    }

    /// Whether this origin can carry provider speaker labels.
    ///
    /// Only `WebVTT` has voice syntax; `SubRip` speaker prefixes are ordinary
    /// text and are never guessed into labels.
    #[must_use]
    pub const fn carries_speaker_labels(self) -> bool {
        matches!(self, Self::ImportedWebVtt)
    }
}

/// Explicit signed shift from a supplied file's timeline to the source timeline.
///
/// Supplied files often start their clock at a different point than the video.
/// The caller states the difference; `VSift` never guesses it, and records it
/// with every imported segment.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TranscriptOffset(i64);

impl TranscriptOffset {
    /// No shift: file time equals source time.
    pub const ZERO: Self = Self(0);

    /// Validates a signed offset in microseconds.
    ///
    /// # Errors
    ///
    /// Returns [`TranscriptRejection::OffsetOutOfRange`] beyond twenty-four hours.
    pub const fn from_micros(value: i64) -> Result<Self, TranscriptRejection> {
        if value.unsigned_abs() > MAX_TRANSCRIPT_OFFSET_MICROS {
            return Err(TranscriptRejection::OffsetOutOfRange);
        }
        Ok(Self(value))
    }

    /// Returns the signed offset in microseconds.
    #[must_use]
    pub const fn as_micros(self) -> i64 {
        self.0
    }

    /// The single conversion from file time to signed source time.
    ///
    /// Widening to `i128` makes the sum exact for every `u64` file time and
    /// every accepted offset, so no overflow branch can silently clamp.
    #[must_use]
    pub fn shift(self, file_micros: u64) -> i128 {
        i128::from(file_micros) + i128::from(self.0)
    }
}

/// A positive `[start, end)` interval on a supplied file's own timeline.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CueTiming {
    start: u64,
    end: u64,
}

impl CueTiming {
    /// Creates cue timing written in the sidecar.
    ///
    /// # Errors
    ///
    /// Returns [`TranscriptRejection::NonPositiveDuration`] unless `end > start`.
    pub const fn new(start_micros: u64, end_micros: u64) -> Result<Self, TranscriptRejection> {
        if end_micros <= start_micros {
            return Err(TranscriptRejection::NonPositiveDuration);
        }
        Ok(Self {
            start: start_micros,
            end: end_micros,
        })
    }

    /// Inclusive start on the file timeline, in microseconds.
    #[must_use]
    pub const fn start_micros(self) -> u64 {
        self.start
    }

    /// Exclusive end on the file timeline, in microseconds.
    #[must_use]
    pub const fn end_micros(self) -> u64 {
        self.end
    }
}

/// Whether cue text differed from its original payload after markup removal.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CueMarkup {
    /// The payload contained no recognised markup; text is the original.
    None,
    /// Recognised tags or character references were removed or decoded.
    Removed,
}

impl CueMarkup {
    /// Stable machine-readable identifier.
    #[must_use]
    pub const fn identifier(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Removed => "removed",
        }
    }
}

/// Plain cue text plus, when it differs, the payload exactly as supplied.
///
/// Lines are joined with `\n`. Both forms are bounded and free of control
/// characters other than the line separator (and tab in the original), so
/// neither can forge records or drive a terminal once presented.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CueText {
    text: String,
    original: Option<String>,
}

impl CueText {
    /// Validates plain text and the original payload it was derived from.
    ///
    /// # Errors
    ///
    /// Rejects empty text, oversized forms and control characters.
    pub fn new(text: String, original: String) -> Result<Self, TranscriptRejection> {
        if text.trim().is_empty() {
            return Err(TranscriptRejection::UntimedText);
        }
        if text.len() > MAX_CUE_TEXT_BYTES || original.len() > MAX_CUE_TEXT_BYTES {
            return Err(TranscriptRejection::CueTextTooLong);
        }
        if text
            .chars()
            .any(|character| character.is_control() && character != '\n')
            || original
                .chars()
                .any(|character| character.is_control() && !matches!(character, '\n' | '\t'))
        {
            return Err(TranscriptRejection::ControlCharacter);
        }
        let original = (original != text).then_some(original);
        Ok(Self { text, original })
    }

    /// Plain text with recognised markup removed.
    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }

    /// The payload as supplied, present only when it differs from [`Self::text`].
    #[must_use]
    pub fn original(&self) -> Option<&str> {
        self.original.as_deref()
    }

    /// Whether markup was removed.
    #[must_use]
    pub const fn markup(&self) -> CueMarkup {
        if self.original.is_some() {
            CueMarkup::Removed
        } else {
            CueMarkup::None
        }
    }
}

/// Where a cue was written in the supplied file.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CueSource {
    ordinal: NonZeroU32,
    line: NonZeroU32,
}

impl CueSource {
    /// Records a 1-based timed-cue ordinal and the 1-based line of its timing.
    #[must_use]
    pub const fn new(ordinal: NonZeroU32, line: NonZeroU32) -> Self {
        Self { ordinal, line }
    }

    /// 1-based position among every timed cue in the file, skipped ones included.
    #[must_use]
    pub const fn ordinal(self) -> u32 {
        self.ordinal.get()
    }

    /// 1-based line number of the cue's timing line.
    #[must_use]
    pub const fn line(self) -> u32 {
        self.line.get()
    }
}

/// One syntactically valid timed cue read from a supplied file.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ImportedCue {
    /// Where the cue was written.
    pub source: CueSource,
    /// Timing as written, before the offset.
    pub timing: CueTiming,
    /// Validated text.
    pub text: CueText,
    /// Provider voice label, only from formats that have voice syntax.
    pub speaker: Option<SpeakerLabel>,
}

/// A bounded BCP 47-shaped language tag declared by a transcript.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LanguageTag(String);

impl LanguageTag {
    /// Accepts letters, digits and single inner hyphens, starting with a letter.
    ///
    /// # Errors
    ///
    /// Returns [`LanguageTagError`] for any other shape.
    pub fn parse(value: impl Into<String>) -> Result<Self, LanguageTagError> {
        let value = value.into();
        let bytes = value.as_bytes();
        let shaped = !bytes.is_empty()
            && bytes.len() <= MAX_LANGUAGE_TAG_BYTES
            && bytes[0].is_ascii_alphabetic()
            && bytes
                .iter()
                .all(|byte| byte.is_ascii_alphanumeric() || *byte == b'-')
            && !value.ends_with('-')
            && !value.contains("--");
        if !shaped {
            return Err(LanguageTagError);
        }
        Ok(Self(value))
    }

    /// Returns the tag as declared.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// A declared language tag was not a bounded BCP 47-shaped value.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LanguageTagError;

impl fmt::Display for LanguageTagError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("language tag is not a bounded BCP 47-shaped value")
    }
}

impl Error for LanguageTagError {}

/// A condition that did not stop an import but changed what was imported.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TranscriptWarningKind {
    /// Timed cues with no text were not imported.
    EmptyCuesSkipped,
    /// Recognised markup was removed from cue text; the original is kept.
    MarkupRemoved,
    /// A voice label was invalid or ambiguous and was not attached.
    SpeakerLabelDiscarded,
    /// Cues overlap in time; each keeps its own timing.
    OverlappingCues,
    /// Cues lie entirely outside the source timeline and were not imported.
    CuesOutsideSource,
    /// Cues cross the start or end of the source and were not imported.
    CuesCrossingSourceBoundary,
    /// Local ASR: provider segments with an empty or reversed range, a start
    /// at or after their chunk's decoded audio end, an end beyond the bound, or
    /// a start outside the source, were not used. Since story Q19 each is also
    /// recorded by kind and chunk ([`TranscriptWarnings::rejected_segments`]).
    ProviderSegmentsRejected,
    /// Local ASR: provider segments ending past their chunk's decoded audio
    /// (as far as the recogniser's padded 30 s window: its end timestamps are
    /// not bounded by the audio) were cut at the audio end; raw times are kept.
    /// The cut end is the audio's end, not evidence that speech continued there.
    ProviderEndTrimmed,
    /// Local ASR: whole-segment non-speech markers such as `[BLANK_AUDIO]`, or
    /// segments with no text, were removed.
    NonSpeechMarkersRemoved,
    /// Local ASR: text repeated by both chunks of an overlap was kept once.
    SeamDuplicatesRemoved,
    /// Local ASR: chunks with nothing to recognise were not given to the
    /// recognizer and are recorded as gaps: no audible signal, no audio at
    /// all, or (since 0.2.0-rc.3) less than 100 ms of audio, whatever its level (a
    /// window that short is not even decoded).
    ///
    /// The identifier says "silent" and counts all three. It is not split:
    /// a new warning kind is stored in the revision, where the releases before
    /// it read an unknown kind as damage.
    SilentChunksSkipped,
    /// Local ASR: the run recognised no speech at all in the range it covered,
    /// so the revision holds no new segment there. The attempt is still
    /// recorded, with every chunk's outcome, rather than discarded.
    NoSpeechRecognised,
    /// Local ASR: the recognizer's answer for some chunks could not be used as
    /// a whole (every segment of the chunk was rejected, more than a quarter of
    /// at least four, or the output broke a structural rule), so those chunks
    /// have no transcript from the recognizer and are recorded as unusable
    /// gaps, not as silence (#353). The count is of chunks and the first
    /// affected ordinal is a chunk's, as for the other chunk-level kinds.
    ///
    /// It is its own kind because the other chunk-level one, `silent_chunks_
    /// skipped`, says that nothing was there to recognise, which would be false
    /// of speech the recognizer could not place. A revision that holds it is
    /// unreadable by the releases before it (they decode an unknown kind as
    /// damage); only a revision with an unusable chunk holds it.
    ProviderChunksRejected,
}

impl TranscriptWarningKind {
    /// Every kind, in declaration order: the order of the published schemas'
    /// `code` enumerations, which a test holds to this list.
    pub const ALL: [Self; 13] = [
        Self::EmptyCuesSkipped,
        Self::MarkupRemoved,
        Self::SpeakerLabelDiscarded,
        Self::OverlappingCues,
        Self::CuesOutsideSource,
        Self::CuesCrossingSourceBoundary,
        Self::ProviderSegmentsRejected,
        Self::ProviderEndTrimmed,
        Self::NonSpeechMarkersRemoved,
        Self::SeamDuplicatesRemoved,
        Self::SilentChunksSkipped,
        Self::NoSpeechRecognised,
        Self::ProviderChunksRejected,
    ];

    /// Stable machine-readable identifier.
    #[must_use]
    pub const fn identifier(self) -> &'static str {
        match self {
            Self::EmptyCuesSkipped => "empty_cues_skipped",
            Self::MarkupRemoved => "markup_removed",
            Self::SpeakerLabelDiscarded => "speaker_label_discarded",
            Self::OverlappingCues => "overlapping_cues",
            Self::CuesOutsideSource => "cues_outside_source",
            Self::CuesCrossingSourceBoundary => "cues_crossing_source_boundary",
            Self::ProviderSegmentsRejected => "provider_segments_rejected",
            Self::ProviderEndTrimmed => "provider_end_trimmed",
            Self::NonSpeechMarkersRemoved => "non_speech_markers_removed",
            Self::SeamDuplicatesRemoved => "seam_duplicates_removed",
            Self::SilentChunksSkipped => "silent_chunks_skipped",
            Self::NoSpeechRecognised => "no_speech_recognised",
            Self::ProviderChunksRejected => "provider_chunks_rejected",
        }
    }

    /// Whether cues or provider segments of this kind were left out of the revision.
    #[must_use]
    pub const fn excludes_cues(self) -> bool {
        matches!(
            self,
            Self::EmptyCuesSkipped
                | Self::CuesOutsideSource
                | Self::CuesCrossingSourceBoundary
                | Self::ProviderSegmentsRejected
                | Self::NonSpeechMarkersRemoved
                | Self::SeamDuplicatesRemoved
                | Self::SilentChunksSkipped
                | Self::ProviderChunksRejected
        )
    }

    /// Whether this kind can only arise from local ASR.
    ///
    /// Imported revisions never carry these kinds, which is what keeps their
    /// stored record and public presentation unchanged.
    #[must_use]
    pub const fn is_local_asr(self) -> bool {
        matches!(
            self,
            Self::ProviderSegmentsRejected
                | Self::ProviderEndTrimmed
                | Self::NonSpeechMarkersRemoved
                | Self::SeamDuplicatesRemoved
                | Self::SilentChunksSkipped
                | Self::NoSpeechRecognised
                | Self::ProviderChunksRejected
        )
    }
}

/// How often one warning occurred and where it first occurred.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TranscriptWarning {
    kind: TranscriptWarningKind,
    count: u32,
    first_cue: u32,
}

impl TranscriptWarning {
    /// Reconstructs a stored warning.
    ///
    /// # Errors
    ///
    /// Returns [`TranscriptRevisionError::InvalidWarning`] for a zero count or cue.
    pub const fn new(
        kind: TranscriptWarningKind,
        count: u32,
        first_cue: u32,
    ) -> Result<Self, TranscriptRevisionError> {
        if count == 0 || first_cue == 0 {
            return Err(TranscriptRevisionError::InvalidWarning);
        }
        Ok(Self {
            kind,
            count,
            first_cue,
        })
    }

    /// What happened.
    #[must_use]
    pub const fn kind(self) -> TranscriptWarningKind {
        self.kind
    }

    /// How many cues it affected.
    #[must_use]
    pub const fn count(self) -> u32 {
        self.count
    }

    /// Ordinal of the first affected cue; for local-ASR kinds, the 1-based
    /// ordinal of the first affected chunk.
    #[must_use]
    pub const fn first_cue(self) -> u32 {
        self.first_cue
    }
}

/// Why a local recogniser's segment could not be placed in its chunk's audio
/// and was rejected ([`TranscriptWarningKind::ProviderSegmentsRejected`]).
///
/// The count alone could not tell the causes of lost words apart (#359, story
/// Q19): a tail the recogniser ran on past the bound, an empty range, a start
/// in the padding and a range outside the video each call for a different fix.
/// So every rejection is recorded with its kind and its chunk
/// ([`SegmentRejectionCount`]). The kinds are checked in declaration order, and
/// a segment is recorded under the first that applies.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum SegmentRejectionKind {
    /// The segment's end is at or before its start: an empty or reversed range.
    EmptyRange,
    /// The segment starts at or after the end of its chunk's decoded audio, in
    /// the padding of the 30 s window the recogniser works in.
    StartsAfterAudio,
    /// The segment starts inside the audio and ends past the sanity bound: the
    /// padded 30 s window, or two seconds past audio that fills it (one second
    /// until story Q19's second change).
    EndPastBound,
    /// The segment starts before the start of the video, or at or after its
    /// end. (A segment that starts inside the video and ends past its end is
    /// kept, cut at the video's end, since story Q19.)
    OutsideSource,
}

impl SegmentRejectionKind {
    /// Every kind, in declaration order: the order of the published schemas'
    /// `kind` enumerations, which a test holds to this list.
    pub const ALL: [Self; 4] = [
        Self::EmptyRange,
        Self::StartsAfterAudio,
        Self::EndPastBound,
        Self::OutsideSource,
    ];

    /// Stable machine-readable identifier.
    #[must_use]
    pub const fn identifier(self) -> &'static str {
        match self {
            Self::EmptyRange => "empty_range",
            Self::StartsAfterAudio => "starts_after_audio",
            Self::EndPastBound => "end_past_bound",
            Self::OutsideSource => "outside_source",
        }
    }
}

/// How many segments of one chunk were rejected for one reason.
///
/// A run's rejections are kept as such counts, one per chunk and kind, rather
/// than one entry per segment: the list is then bounded by the run's chunks and
/// the four kinds, whatever a recogniser answers, and still says the kind and
/// the chunk of every rejected segment.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SegmentRejectionCount {
    chunk_ordinal: NonZeroU32,
    kind: SegmentRejectionKind,
    count: NonZeroU32,
}

impl SegmentRejectionCount {
    /// One chunk's count of one kind.
    #[must_use]
    pub const fn new(
        chunk_ordinal: NonZeroU32,
        kind: SegmentRejectionKind,
        count: NonZeroU32,
    ) -> Self {
        Self {
            chunk_ordinal,
            kind,
            count,
        }
    }

    /// 1-based ordinal of the chunk in its run, as a local-ASR warning's
    /// first affected position is.
    #[must_use]
    pub const fn chunk_ordinal(self) -> NonZeroU32 {
        self.chunk_ordinal
    }

    /// Why the segments were rejected.
    #[must_use]
    pub const fn kind(self) -> SegmentRejectionKind {
        self.kind
    }

    /// How many segments of the chunk were rejected for this reason.
    #[must_use]
    pub const fn count(self) -> NonZeroU32 {
        self.count
    }

    const fn key(self) -> (NonZeroU32, SegmentRejectionKind) {
        (self.chunk_ordinal, self.kind)
    }
}

/// Ordered, de-duplicated warnings: one entry per kind, in first-seen order,
/// and, for local ASR, the kind and chunk of every rejected segment.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct TranscriptWarnings {
    entries: Vec<TranscriptWarning>,
    /// The breakdown of [`TranscriptWarningKind::ProviderSegmentsRejected`] by
    /// chunk and kind, in chunk order and then kind order (story Q19). Empty
    /// when nothing was rejected, and for a revision recorded before the
    /// breakdown existed, whose count stands alone.
    rejections: Vec<SegmentRejectionCount>,
}

impl TranscriptWarnings {
    /// Counts one occurrence of `kind` at cue `ordinal`.
    pub fn record(&mut self, kind: TranscriptWarningKind, ordinal: CueSource) {
        self.add(kind, 1, ordinal.ordinal);
    }

    /// Counts one rejected recogniser segment of the chunk at `chunk_ordinal`,
    /// under [`TranscriptWarningKind::ProviderSegmentsRejected`] and in the
    /// breakdown by chunk and kind, so the two always agree.
    pub fn record_rejection(&mut self, kind: SegmentRejectionKind, chunk_ordinal: NonZeroU32) {
        self.add(
            TranscriptWarningKind::ProviderSegmentsRejected,
            1,
            chunk_ordinal,
        );
        self.add_rejections(SegmentRejectionCount::new(
            chunk_ordinal,
            kind,
            NonZeroU32::MIN,
        ));
    }

    /// The breakdown of the rejected recogniser segments by chunk and kind, in
    /// chunk order and then kind order; empty when none was rejected or the
    /// revision was recorded before the breakdown existed (story Q19).
    #[must_use]
    pub fn rejected_segments(&self) -> &[SegmentRejectionCount] {
        &self.rejections
    }

    /// These stored warnings with the stored breakdown of their rejected
    /// segments.
    ///
    /// The breakdown must be in strict chunk and kind order, and its counts
    /// must add up to the count of
    /// [`TranscriptWarningKind::ProviderSegmentsRejected`]: it explains that
    /// count, so a record whose two disagree has been changed.
    ///
    /// # Errors
    ///
    /// Returns [`TranscriptRevisionError::InvalidWarning`] when the order or
    /// the total is wrong, or when the warnings already hold a breakdown.
    pub fn with_rejected_segments(
        mut self,
        rejections: Vec<SegmentRejectionCount>,
    ) -> Result<Self, TranscriptRevisionError> {
        if rejections.is_empty() {
            return Ok(self);
        }
        let invalid = TranscriptRevisionError::InvalidWarning;
        if !self.rejections.is_empty()
            || rejections
                .windows(2)
                .any(|pair| matches!(pair, [before, after] if before.key() >= after.key()))
        {
            return Err(invalid);
        }
        let total: u64 = rejections
            .iter()
            .map(|entry| u64::from(entry.count.get()))
            .sum();
        let counted = self
            .entries
            .iter()
            .find(|warning| warning.kind == TranscriptWarningKind::ProviderSegmentsRejected)
            .map(|warning| u64::from(warning.count));
        if counted != Some(total) {
            return Err(invalid);
        }
        self.rejections = rejections;
        Ok(self)
    }

    /// Adds one entry to the breakdown, keeping its order.
    fn add_rejections(&mut self, entry: SegmentRejectionCount) {
        match self
            .rejections
            .binary_search_by(|existing| existing.key().cmp(&entry.key()))
        {
            Ok(position) => {
                if let Some(existing) = self.rejections.get_mut(position) {
                    existing.count = existing.count.saturating_add(entry.count.get());
                }
            }
            Err(position) => self.rejections.insert(position, entry),
        }
    }

    /// Counts `count` occurrences of `kind`, first seen at 1-based position
    /// `first` (a cue ordinal, or a chunk ordinal for local-ASR kinds).
    ///
    /// A zero count records nothing, so callers can add tallies unconditionally.
    pub fn add(&mut self, kind: TranscriptWarningKind, count: u32, first: NonZeroU32) {
        if count == 0 {
            return;
        }
        if let Some(existing) = self.entries.iter_mut().find(|warning| warning.kind == kind) {
            existing.count = existing.count.saturating_add(count);
        } else {
            self.entries.push(TranscriptWarning {
                kind,
                count,
                first_cue: first.get(),
            });
        }
    }

    /// Adds every warning of `other`, keeping this set's first-seen order, and
    /// its breakdown of rejected segments.
    pub fn extend(&mut self, other: &Self) {
        for warning in &other.entries {
            if let Some(first) = NonZeroU32::new(warning.first_cue) {
                self.add(warning.kind, warning.count, first);
            }
        }
        for entry in &other.rejections {
            self.add_rejections(*entry);
        }
    }

    /// Rebuilds stored warnings, rejecting a repeated kind.
    ///
    /// # Errors
    ///
    /// Returns [`TranscriptRevisionError::InvalidWarning`] for a repeated kind.
    pub fn from_stored(
        warnings: impl IntoIterator<Item = TranscriptWarning>,
    ) -> Result<Self, TranscriptRevisionError> {
        let mut collected: Vec<TranscriptWarning> = Vec::new();
        for warning in warnings {
            if collected
                .iter()
                .any(|existing| existing.kind == warning.kind)
            {
                return Err(TranscriptRevisionError::InvalidWarning);
            }
            collected.push(warning);
        }
        Ok(Self {
            entries: collected,
            rejections: Vec::new(),
        })
    }

    /// Warnings in first-seen order.
    #[must_use]
    pub fn as_slice(&self) -> &[TranscriptWarning] {
        &self.entries
    }
}

/// A complete, ordered, syntactically valid supplied transcript.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ParsedTranscript {
    format: TranscriptFormat,
    language: Option<LanguageTag>,
    cues: Vec<ImportedCue>,
    warnings: TranscriptWarnings,
}

impl ParsedTranscript {
    /// Applies the order and overlap policy to cues produced by a parser.
    ///
    /// Cues must be in non-decreasing start order, as `WebVTT` requires; a cue
    /// starting before its predecessor rejects the file rather than being
    /// re-sorted, because a re-ordered file is more likely damaged than
    /// intentional. Overlapping cues are legitimate (several voices) and are
    /// kept with a warning.
    ///
    /// # Errors
    ///
    /// Rejects an import with no text cues, too many cues, or out-of-order cues.
    pub fn new(
        format: TranscriptFormat,
        language: Option<LanguageTag>,
        cues: Vec<ImportedCue>,
        parse_warnings: TranscriptWarnings,
    ) -> Result<Self, TranscriptImportError> {
        if cues.is_empty() {
            return Err(TranscriptImportError::new(TranscriptRejection::NoCues));
        }
        if cues.len() > MAX_TRANSCRIPT_CUES {
            return Err(TranscriptImportError::new(TranscriptRejection::TooManyCues));
        }
        let mut warnings = parse_warnings;
        let mut previous_start = 0_u64;
        let mut latest_end = 0_u64;
        for cue in &cues {
            if cue.timing.start_micros() < previous_start {
                return Err(TranscriptImportError::at_line(
                    TranscriptRejection::OutOfOrder,
                    cue.source.line(),
                ));
            }
            if cue.timing.start_micros() < latest_end {
                warnings.record(TranscriptWarningKind::OverlappingCues, cue.source);
            }
            previous_start = cue.timing.start_micros();
            latest_end = latest_end.max(cue.timing.end_micros());
        }
        Ok(Self {
            format,
            language,
            cues,
            warnings,
        })
    }

    /// Sidecar syntax.
    #[must_use]
    pub const fn format(&self) -> TranscriptFormat {
        self.format
    }

    /// Declared language, if any.
    #[must_use]
    pub const fn language(&self) -> Option<&LanguageTag> {
        self.language.as_ref()
    }

    /// Imported cues in file order.
    #[must_use]
    pub fn cues(&self) -> &[ImportedCue] {
        &self.cues
    }

    /// Parse and order warnings.
    #[must_use]
    pub const fn warnings(&self) -> &TranscriptWarnings {
        &self.warnings
    }
}

/// Lifecycle of one source segment.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SourceSegmentState {
    /// Complete and immutable; a finite file is one closed segment.
    Closed,
}

impl SourceSegmentState {
    /// Stable machine-readable identifier.
    #[must_use]
    pub const fn identifier(self) -> &'static str {
        match self {
            Self::Closed => "closed",
        }
    }
}

/// One ordered, identified segment of a source stream (ADR 0016 decision 4).
///
/// A finite file is a single closed segment covering its probed duration.
/// Live capture will add further segments without changing this contract.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SourceSegment {
    id: SourceSegmentId,
    index: u32,
    range: TimeRange,
    state: SourceSegmentState,
}

impl SourceSegment {
    /// Describes a finite file as its only, closed segment `[0, duration)`.
    ///
    /// # Errors
    ///
    /// Returns [`TranscriptRevisionError::EmptySourceSegment`] for a zero duration.
    pub fn whole_file(
        id: SourceSegmentId,
        duration: MediaTime,
    ) -> Result<Self, TranscriptRevisionError> {
        let range = TimeRange::new(MediaTime::from_micros(0), duration)
            .map_err(|_| TranscriptRevisionError::EmptySourceSegment)?;
        Ok(Self {
            id,
            index: 0,
            range,
            state: SourceSegmentState::Closed,
        })
    }

    /// Segment identity.
    #[must_use]
    pub const fn id(&self) -> &SourceSegmentId {
        &self.id
    }

    /// Zero-based position in the source stream.
    #[must_use]
    pub const fn index(&self) -> u32 {
        self.index
    }

    /// Covered source time.
    #[must_use]
    pub const fn range(&self) -> TimeRange {
        self.range
    }

    /// Lifecycle state.
    #[must_use]
    pub const fn state(&self) -> SourceSegmentState {
        self.state
    }
}

/// An imported cue placed on the source timeline.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AlignedCue {
    /// The cue as supplied.
    pub cue: ImportedCue,
    /// Its source-timeline range after the offset.
    pub range: TimeRange,
}

/// Places supplied cues on one source segment's timeline (T-02 policy).
///
/// Only cues that lie wholly inside the segment after the explicit offset are
/// imported. A cue entirely outside it, or crossing its start or end, is left
/// out and counted in a warning; it is never clamped, trimmed or shifted,
/// because any of those would cite text at a time it was not written for.
///
/// # Errors
///
/// Returns [`TranscriptRejection::NoCuesWithinSource`] when nothing remains,
/// which usually means the offset or the source is wrong.
pub fn align_imported_cues(
    parsed: &ParsedTranscript,
    offset: TranscriptOffset,
    source: &SourceSegment,
) -> Result<(Vec<AlignedCue>, TranscriptWarnings), TranscriptImportError> {
    let mut warnings = parsed.warnings.clone();
    let segment_start = i128::from(source.range.start().as_micros());
    let segment_end = i128::from(source.range.end().as_micros());
    let mut aligned = Vec::with_capacity(parsed.cues.len());
    for cue in &parsed.cues {
        let start = offset.shift(cue.timing.start_micros());
        let end = offset.shift(cue.timing.end_micros());
        if end <= segment_start || start >= segment_end {
            warnings.record(TranscriptWarningKind::CuesOutsideSource, cue.source);
            continue;
        }
        if start < segment_start || end > segment_end {
            warnings.record(
                TranscriptWarningKind::CuesCrossingSourceBoundary,
                cue.source,
            );
            continue;
        }
        let range = source_range(start, end).ok_or_else(|| {
            TranscriptImportError::at_line(TranscriptRejection::InvalidTimestamp, cue.source.line())
        })?;
        aligned.push(AlignedCue {
            cue: cue.clone(),
            range,
        });
    }
    if aligned.is_empty() {
        return Err(TranscriptImportError::new(
            TranscriptRejection::NoCuesWithinSource,
        ));
    }
    Ok((aligned, warnings))
}

fn source_range(start: i128, end: i128) -> Option<TimeRange> {
    let start = MediaTime::from_micros(u64::try_from(start).ok()?);
    let end = MediaTime::from_micros(u64::try_from(end).ok()?);
    TimeRange::new(start, end).ok()
}

/// Identity of the supplied file a revision was imported from.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SidecarIdentity {
    sha256: String,
    bytes: u64,
}

impl SidecarIdentity {
    /// Records the exact bytes that were parsed.
    ///
    /// # Errors
    ///
    /// Returns [`TranscriptRevisionError::InvalidSidecar`] for a non-canonical
    /// digest or an empty or oversized file.
    pub fn new(sha256: impl Into<String>, bytes: u64) -> Result<Self, TranscriptRevisionError> {
        let sha256 = sha256.into();
        if sha256.len() != SHA256_HEX_LENGTH
            || !sha256
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
            || bytes == 0
            || bytes > MAX_SUPPLIED_TRANSCRIPT_BYTES
        {
            return Err(TranscriptRevisionError::InvalidSidecar);
        }
        Ok(Self { sha256, bytes })
    }

    /// Lowercase SHA-256 of the supplied bytes.
    #[must_use]
    pub fn sha256(&self) -> &str {
        &self.sha256
    }

    /// Size of the supplied file.
    #[must_use]
    pub const fn bytes(&self) -> u64 {
        self.bytes
    }
}

/// Whether a local-ASR segment's end was cut at its chunk's decoded audio end.
///
/// It says nothing about the source's end. Since story Q19 a segment whose end
/// (as reported, or cut at the audio's end) lies past the source's end is cut
/// there too, with either value: the audio a chunk decoded can run a little
/// past the source. Such a segment's range ends exactly at the source's end.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ProviderEndTrim {
    /// The source range ends exactly at the provider's reported end, or at
    /// the source's end when that comes first (story Q19).
    Unchanged,
    /// The provider reported an end past the decoded audio, within the padded
    /// 30 s window it works in, or two seconds past audio that fills it (before
    /// P14 PR 7 only up to one second past the audio, and a longer overrun
    /// rejected the segment; one second past audio that fills the window until
    /// story Q19); the source range ends
    /// at the audio end and the raw provider end is kept beside it.
    TrimmedToAudioEnd,
}

/// Where one segment's text and timing came from.
///
/// Each variant carries what is needed to re-derive the segment's source range,
/// so a stored segment can be checked against the rule that produced it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SegmentOrigin {
    /// A cue written in a supplied sidecar.
    ImportedCue {
        /// Where the cue was written in the supplied file.
        cue: CueSource,
        /// Timing as written, before the offset.
        timing: CueTiming,
    },
    /// A segment reported by a local speech recognizer for one audio chunk.
    Asr {
        /// Zero-based index of the chunk in the revision's ASR run.
        chunk: u32,
        /// Provider start, relative to the chunk's first decoded sample.
        provider_start: ChunkTime,
        /// Provider end as reported, relative to the chunk's first decoded sample.
        provider_end: ChunkTime,
        /// Whether the end was cut at the chunk's decoded audio end.
        trimmed: ProviderEndTrim,
    },
}

/// Provenance of a whole revision: a supplied file, or one local ASR run.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum TranscriptProvenance {
    /// Cues imported from a supplied sidecar.
    Imported {
        /// Sidecar syntax.
        format: TranscriptFormat,
        /// Identity of the exact supplied bytes.
        sidecar: SidecarIdentity,
        /// Explicit offset applied to every cue.
        offset: TranscriptOffset,
    },
    /// Segments recognised locally from the source's own audio.
    LocalAsr(AsrRun),
}

impl TranscriptProvenance {
    /// Whether a local-ASR run holds a pending chunk, and whether it holds a
    /// chunk a stopped run never reached (ADR 0033); `(false, false)` for an
    /// import.
    #[must_use]
    pub fn growth(&self) -> (bool, bool) {
        match self {
            Self::LocalAsr(run) => (
                run.chunks()
                    .iter()
                    .any(|record| record.outcome() == AsrChunkOutcome::Pending),
                run.chunks()
                    .iter()
                    .any(|record| record.outcome() == AsrChunkOutcome::NotReached),
            ),
            Self::Imported { .. } => (false, false),
        }
    }

    /// How the revision's timestamps were placed on the source timeline.
    #[must_use]
    pub const fn alignment_origin(&self) -> AlignmentOrigin {
        match self {
            Self::Imported { format, .. } => format.alignment_origin(),
            Self::LocalAsr(_) => AlignmentOrigin::LocalAsr,
        }
    }
}

/// The revision and segment a carried segment's text was first produced in.
///
/// A bounded retranscription copies the segments of the revision it
/// supersedes that lie outside the replaced range, and those wholly inside a
/// part of it that the run could not read ([`AsrRun::unusable_gaps`], ADR
/// 0017). The copy gets a
/// new identity in the new revision, so evidence already indexed under the
/// older revision is never overwritten, and names the segment it came from so
/// a citation can be followed back. It always names the revision that
/// *originally* produced the text, never an intermediate copy, so chains of
/// retranscriptions stay one hop deep.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CarriedFrom {
    revision: TranscriptRevisionId,
    segment: TranscriptSegmentId,
}

impl CarriedFrom {
    /// Names the originating revision and segment.
    #[must_use]
    pub const fn new(revision: TranscriptRevisionId, segment: TranscriptSegmentId) -> Self {
        Self { revision, segment }
    }

    /// The revision that first produced the text.
    #[must_use]
    pub const fn revision(&self) -> &TranscriptRevisionId {
        &self.revision
    }

    /// The segment's identity in that revision.
    #[must_use]
    pub const fn segment(&self) -> &TranscriptSegmentId {
        &self.segment
    }
}

/// The provenance of an earlier revision whose segments a spliced revision
/// carries, kept so every carried segment can still be checked against the
/// rule that produced it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct InheritedRevision {
    id: TranscriptRevisionId,
    provenance: TranscriptProvenance,
    language: Option<LanguageTag>,
}

impl InheritedRevision {
    /// Records the identity, provenance and language of an originating revision.
    #[must_use]
    pub const fn new(
        id: TranscriptRevisionId,
        provenance: TranscriptProvenance,
        language: Option<LanguageTag>,
    ) -> Self {
        Self {
            id,
            provenance,
            language,
        }
    }

    /// Identity of the originating revision.
    #[must_use]
    pub const fn id(&self) -> &TranscriptRevisionId {
        &self.id
    }

    /// Where the originating revision's segments came from.
    #[must_use]
    pub const fn provenance(&self) -> &TranscriptProvenance {
        &self.provenance
    }

    /// The originating revision's declared or detected language.
    #[must_use]
    pub const fn language(&self) -> Option<&LanguageTag> {
        self.language.as_ref()
    }
}

/// One citable, timestamped transcript segment.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TranscriptSegment {
    id: TranscriptSegmentId,
    ordinal: NonZeroU32,
    range: TimeRange,
    text: CueText,
    speaker: Option<SpeakerLabel>,
    confidence: Confidence,
    origin: SegmentOrigin,
    carried_from: Option<CarriedFrom>,
}

/// Every field of a [`TranscriptSegment`], validated together by its revision.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TranscriptSegmentParts {
    /// Segment identity.
    pub id: TranscriptSegmentId,
    /// 1-based position in the revision.
    pub ordinal: NonZeroU32,
    /// Source-timeline range.
    pub range: TimeRange,
    /// Text.
    pub text: CueText,
    /// Provider speaker label.
    pub speaker: Option<SpeakerLabel>,
    /// Provider confidence; unknown for imported text.
    pub confidence: Confidence,
    /// Where the text and timing came from.
    pub origin: SegmentOrigin,
}

impl TranscriptSegment {
    /// Assembles a segment; [`TranscriptRevision::new`] validates it in context.
    #[must_use]
    pub fn new(parts: TranscriptSegmentParts) -> Self {
        Self {
            id: parts.id,
            ordinal: parts.ordinal,
            range: parts.range,
            text: parts.text,
            speaker: parts.speaker,
            confidence: parts.confidence,
            origin: parts.origin,
            carried_from: None,
        }
    }

    /// Marks the segment as carried unchanged from an earlier revision; its
    /// origin then refers to that revision's provenance.
    #[must_use]
    pub fn with_carried_from(mut self, carried_from: CarriedFrom) -> Self {
        self.carried_from = Some(carried_from);
        self
    }

    /// The originating revision and segment when this segment was carried
    /// into its revision by a bounded retranscription; `None` for text the
    /// revision produced itself.
    #[must_use]
    pub const fn carried_from(&self) -> Option<&CarriedFrom> {
        self.carried_from.as_ref()
    }

    /// Segment identity.
    #[must_use]
    pub const fn id(&self) -> &TranscriptSegmentId {
        &self.id
    }

    /// 1-based position in its revision, in start order.
    #[must_use]
    pub const fn ordinal(&self) -> u32 {
        self.ordinal.get()
    }

    /// Source-timeline range, half-open.
    #[must_use]
    pub const fn range(&self) -> TimeRange {
        self.range
    }

    /// Text.
    #[must_use]
    pub const fn text(&self) -> &CueText {
        &self.text
    }

    /// Provider speaker label; never a verified identity.
    #[must_use]
    pub const fn speaker(&self) -> Option<&SpeakerLabel> {
        self.speaker.as_ref()
    }

    /// Provider confidence with its origin.
    #[must_use]
    pub const fn confidence(&self) -> Confidence {
        self.confidence
    }

    /// Where the text and timing came from.
    #[must_use]
    pub const fn origin(&self) -> SegmentOrigin {
        self.origin
    }

    /// Whether the segment overlaps the half-open `window`: it starts before
    /// the window ends and ends after it starts.
    #[must_use]
    pub fn intersects(&self, window: TimeRange) -> bool {
        self.range.start() < window.end() && self.range.end() > window.start()
    }
}

/// Every field of a [`TranscriptRevision`], validated together.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TranscriptRevisionParts {
    /// Revision identity.
    pub id: TranscriptRevisionId,
    /// 1-based revision number within the session.
    pub number: NonZeroU32,
    /// Source the revision describes.
    pub source_id: SourceId,
    /// Source segment the revision covers.
    pub source_segment: SourceSegment,
    /// Where the revision's segments came from.
    pub provenance: TranscriptProvenance,
    /// The revision this one replaces, if any; imports never supersede.
    pub supersedes: Option<TranscriptRevisionId>,
    /// The source range whose text this revision replaced in the superseded
    /// revision; present only with `supersedes`.
    pub replaced_range: Option<TimeRange>,
    /// Provenance of every revision whose segments this one carries; empty
    /// unless the revision is spliced from the one it supersedes.
    pub inherited: Vec<InheritedRevision>,
    /// The parts outside `replaced_range` that the superseded revision did not
    /// cover and that a window or file this revision carries would otherwise be
    /// counted over (#353), in start order and merged; empty unless the
    /// revision is spliced from one that left such a part untranscribed. See
    /// [`TranscriptRevision::carried_untranscribed`].
    pub carried_untranscribed: Vec<TimeRange>,
    /// The stretches of the revision's own run where the recogniser wrote words
    /// that no segment holds (#359), in start order and merged; empty for an
    /// import and for a run that rejected nothing it could not account for. See
    /// [`TranscriptRevision::unplaced`].
    pub unplaced: Vec<TimeRange>,
    /// The stretches of the revision's own run where a chunk wrote no words
    /// over audio that is not silent (story Q19), in start order and merged;
    /// empty for an import and for a run with none. See
    /// [`TranscriptRevision::wordless`].
    pub wordless: Vec<TimeRange>,
    /// Declared or detected language, if known.
    pub language: Option<LanguageTag>,
    /// Segments in start order.
    pub segments: Vec<TranscriptSegment>,
    /// Import or recognition warnings.
    pub warnings: TranscriptWarnings,
}

/// The most ranges a revision records as carried untranscribed.
///
/// A run plans at most [`crate::MAX_PLANNED_CHUNKS`] chunks, so a run leaves at most
/// 512 gaps; the parts of earlier runs add to those. The list is bounded so a
/// stored record is, and where it would be longer the nearest ranges are joined
/// ([`TranscriptRevision::carried_untranscribed_for`]): joining marks more of the
/// source untranscribed, never less.
pub const MAX_CARRIED_UNTRANSCRIBED: usize = 1_024;

/// The most stretches a revision records as unplaced (#359).
///
/// A run plans at most [`crate::MAX_PLANNED_CHUNKS`] chunks, and a chunk is
/// usable only while at most a quarter of its text segments are rejected, so a
/// real run has a handful; the bound is for a recogniser that answers with
/// something else. Where there would be more, the nearest are joined
/// ([`crate::MergedTranscript::unplaced`] does it), which marks more of the run
/// as holding words nobody placed and never less.
pub const MAX_UNPLACED_STRETCHES: usize = 1_024;

/// One immutable transcript revision for one source segment.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TranscriptRevision {
    id: TranscriptRevisionId,
    number: NonZeroU32,
    source_id: SourceId,
    source_segment: SourceSegment,
    provenance: TranscriptProvenance,
    supersedes: Option<TranscriptRevisionId>,
    replaced_range: Option<TimeRange>,
    inherited: Vec<InheritedRevision>,
    carried_untranscribed: Vec<TimeRange>,
    unplaced: Vec<TimeRange>,
    wordless: Vec<TimeRange>,
    language: Option<LanguageTag>,
    segments: Vec<TranscriptSegment>,
    warnings: TranscriptWarnings,
    published_until: Option<MediaTime>,
}

/// Whether a revision is still growing, and how it ended (ADR 0033).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RevisionState {
    /// The run that makes the revision is publishing it as it goes: its
    /// segments are final, and more may follow after
    /// [`TranscriptRevision::published_until`].
    Open,
    /// Complete: every chunk of its run finished. Every revision made before
    /// 0.3.0, and every import, is sealed.
    Sealed,
    /// Sealed early: the run stopped (it was cancelled, or failed in a way it
    /// could not resume from) after it had published part of the revision. The
    /// chunks it did not reach are [`AsrChunkOutcome::NotReached`].
    Stopped,
}

impl RevisionState {
    /// Stable lowercase identifier used in contracts.
    #[must_use]
    pub const fn identifier(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Sealed => "sealed",
            Self::Stopped => "stopped",
        }
    }
}

impl TranscriptRevision {
    /// Validates every cross-segment invariant of a revision.
    ///
    /// Each segment is checked against its own origin: an imported cue's range
    /// must be its written timing plus the offset of the import it came from,
    /// and a local-ASR segment's range must be its chunk's decoded start plus
    /// the provider's times (or the audio end when trimmed), ending at the
    /// source segment's end at the latest (story Q19). A segment carried
    /// from an earlier revision is checked against that revision's inherited
    /// provenance and must lie where [`EarlierTextRule::carries`] says: outside
    /// the replaced range, or inside it where the revision's own run could not
    /// read and wrote no text over it. Stored revisions are rebuilt through
    /// this constructor too, so a modified record cannot bypass the rules that
    /// produced it.
    ///
    /// A local-ASR revision may hold no segment at all: a run that heard no
    /// speech is still recorded, with every chunk's outcome. An import must
    /// hold at least one.
    ///
    /// # Errors
    ///
    /// Returns the first violated [`TranscriptRevisionError`].
    pub fn new(parts: TranscriptRevisionParts) -> Result<Self, TranscriptRevisionError> {
        if parts.provenance.growth() != (false, false) {
            return Err(TranscriptRevisionError::InvalidGrowth);
        }
        Self::validated(parts, None)
    }

    /// Validates an **open** local-ASR revision (ADR 0033): the part of a
    /// revision that its run has published so far, which every later
    /// publication and the sealed revision extend and never change.
    ///
    /// Every rule of [`Self::new`] applies, and more: the run holds at least
    /// one [`AsrChunkOutcome::Pending`] chunk (what it has not published yet)
    /// and no [`AsrChunkOutcome::NotReached`] one; no segment starts after
    /// `published_until` and no unplaced stretch ends after it. Coverage counts
    /// nothing of the run's own reading from `published_until` on
    /// ([`crate::SearchCoverage::of`]).
    ///
    /// # Errors
    ///
    /// Returns the first violated [`TranscriptRevisionError`];
    /// [`TranscriptRevisionError::InvalidGrowth`] for the rules above and for
    /// an import, which never grows.
    pub fn new_open(
        parts: TranscriptRevisionParts,
        published_until: MediaTime,
    ) -> Result<Self, TranscriptRevisionError> {
        if parts.provenance.growth() != (true, false) {
            return Err(TranscriptRevisionError::InvalidGrowth);
        }
        validate_growth(&parts, published_until, false)?;
        Self::validated(parts, Some(published_until))
    }

    /// Validates a **stopped** local-ASR revision (ADR 0033, D1): the open
    /// revision a run had published until `stopped_at` when it was cancelled,
    /// or failed in a way it could not resume from, sealed with the earlier
    /// text it did not reach.
    ///
    /// The run holds at least one [`AsrChunkOutcome::NotReached`] chunk and no
    /// pending one; none of its own segments starts after `stopped_at`; and the
    /// earlier text it keeps is what [`EarlierTextRule::stopped_at`] keeps.
    /// Coverage counts nothing of the run's own reading from `stopped_at` on;
    /// the text kept there covers itself.
    ///
    /// # Errors
    ///
    /// As [`Self::new_open`].
    pub fn new_stopped(
        parts: TranscriptRevisionParts,
        stopped_at: MediaTime,
    ) -> Result<Self, TranscriptRevisionError> {
        if parts.provenance.growth() != (false, true) {
            return Err(TranscriptRevisionError::InvalidGrowth);
        }
        validate_growth(&parts, stopped_at, true)?;
        Self::validated(parts, Some(stopped_at))
    }

    fn validated(
        parts: TranscriptRevisionParts,
        published_until: Option<MediaTime>,
    ) -> Result<Self, TranscriptRevisionError> {
        if parts.segments.is_empty()
            && !matches!(parts.provenance, TranscriptProvenance::LocalAsr(_))
        {
            return Err(TranscriptRevisionError::Empty);
        }
        if parts.segments.len() > MAX_TRANSCRIPT_CUES {
            return Err(TranscriptRevisionError::TooManySegments);
        }
        let bounds = parts.source_segment.range();
        validate_supersession(&parts, bounds)?;
        if let TranscriptProvenance::LocalAsr(run) = &parts.provenance {
            run.validate_within(&parts.source_segment)?;
        }
        validate_inherited(&parts)?;
        validate_recorded_gaps(&parts, bounds)?;
        // What the run could not read and wrote nothing over keeps the text the
        // superseded revision had there, so a carried segment may lie in the
        // replaced range (#353).
        let stopped = parts.provenance.growth().1;
        let rule = match (&parts.provenance, parts.replaced_range) {
            (TranscriptProvenance::LocalAsr(run), Some(replaced)) => {
                let rule = EarlierTextRule::new(
                    replaced,
                    run,
                    parts
                        .segments
                        .iter()
                        .filter(|segment| segment.carried_from.is_none())
                        .map(|segment| segment.range),
                );
                Some(match published_until {
                    Some(stopped_at) if stopped => rule.stopped_at(stopped_at),
                    _ => rule,
                })
            }
            _ => None,
        };
        let mut identities = HashSet::with_capacity(parts.segments.len());
        let mut carried_identities = HashSet::new();
        let mut previous_start = bounds.start();
        for (index, segment) in parts.segments.iter().enumerate() {
            let expected =
                u32::try_from(index + 1).map_err(|_| TranscriptRevisionError::TooManySegments)?;
            if segment.ordinal() != expected {
                return Err(TranscriptRevisionError::OrdinalGap);
            }
            if segment.range.start() < previous_start {
                return Err(TranscriptRevisionError::OutOfOrder);
            }
            previous_start = segment.range.start();
            if segment.range.start() < bounds.start() || segment.range.end() > bounds.end() {
                return Err(TranscriptRevisionError::OutsideSourceSegment);
            }
            let provenance = match &segment.carried_from {
                None => &parts.provenance,
                Some(carried) => {
                    if !carried_identities.insert(carried.segment.clone())
                        || !rule
                            .as_ref()
                            .is_some_and(|rule| rule.carries(segment.range))
                    {
                        return Err(TranscriptRevisionError::InvalidCarriedSegment);
                    }
                    &inherited_by_id(&parts.inherited, &carried.revision)?.provenance
                }
            };
            validate_segment_origin(segment, provenance, bounds)?;
            if segment.speaker.is_some() && !provenance.alignment_origin().carries_speaker_labels()
            {
                return Err(TranscriptRevisionError::UnsupportedSpeaker);
            }
            if !identities.insert(segment.id.clone()) {
                return Err(TranscriptRevisionError::DuplicateSegment);
            }
        }
        if parts.inherited.iter().any(|inherited| {
            !parts.segments.iter().any(|segment| {
                segment
                    .carried_from
                    .as_ref()
                    .is_some_and(|carried| carried.revision == inherited.id)
            })
        }) {
            return Err(TranscriptRevisionError::InvalidCarriedSegment);
        }
        Ok(Self {
            id: parts.id,
            number: parts.number,
            source_id: parts.source_id,
            source_segment: parts.source_segment,
            provenance: parts.provenance,
            supersedes: parts.supersedes,
            replaced_range: parts.replaced_range,
            inherited: parts.inherited,
            carried_untranscribed: parts.carried_untranscribed,
            unplaced: parts.unplaced,
            wordless: parts.wordless,
            language: parts.language,
            segments: parts.segments,
            warnings: parts.warnings,
            published_until,
        })
    }

    /// Whether the revision is still growing, sealed, or sealed early.
    #[must_use]
    pub fn state(&self) -> RevisionState {
        match self.provenance.growth() {
            (true, _) => RevisionState::Open,
            (false, true) => RevisionState::Stopped,
            (false, false) => RevisionState::Sealed,
        }
    }

    /// For an open revision, the time before which it is final: no segment
    /// that its run will still publish starts before it. For a stopped one, the
    /// time its run had published until when it stopped: its own reading counts
    /// only before it. `None` for a sealed revision.
    #[must_use]
    pub const fn published_until(&self) -> Option<MediaTime> {
        self.published_until
    }

    /// Revision identity.
    #[must_use]
    pub const fn id(&self) -> &TranscriptRevisionId {
        &self.id
    }

    /// 1-based revision number within the session.
    #[must_use]
    pub const fn number(&self) -> u32 {
        self.number.get()
    }

    /// Source the revision describes.
    #[must_use]
    pub const fn source_id(&self) -> &SourceId {
        &self.source_id
    }

    /// Source segment the revision covers.
    #[must_use]
    pub const fn source_segment(&self) -> &SourceSegment {
        &self.source_segment
    }

    /// How timestamps were placed.
    #[must_use]
    pub const fn origin(&self) -> AlignmentOrigin {
        self.provenance.alignment_origin()
    }

    /// Where the revision's segments came from.
    #[must_use]
    pub const fn provenance(&self) -> &TranscriptProvenance {
        &self.provenance
    }

    /// The revision this one replaces, if any.
    #[must_use]
    pub const fn supersedes(&self) -> Option<&TranscriptRevisionId> {
        self.supersedes.as_ref()
    }

    /// The source range whose text this revision replaced, if any.
    #[must_use]
    pub const fn replaced_range(&self) -> Option<TimeRange> {
        self.replaced_range
    }

    /// Provenance of every earlier revision whose segments this one carries.
    #[must_use]
    pub fn inherited(&self) -> &[InheritedRevision] {
        &self.inherited
    }

    /// The parts outside the replaced range that the superseded revision did
    /// not cover and that an inherited run or file would otherwise be counted
    /// over, in start order and merged (#353). Empty for a revision that is not
    /// spliced, for one whose superseded revision covered all of its source,
    /// and for any chain in which no run left a part unread: only a part that
    /// some run read but could not use, or a stretch where it wrote words that no
    /// segment holds ([`TranscriptRevision::unplaced`], #359), under a window or
    /// file this revision still carries, needs it.
    ///
    /// This is what lets coverage stay true along a chain. A revision keeps the
    /// provenance only of the runs whose text it carries, so the run of an
    /// intermediate revision that could not read a part is not in a later
    /// revision at all, and the earlier runs' windows would be counted over the
    /// part (an imported file covers the whole source). Such a revision
    /// therefore records those parts, and coverage never counts an earlier
    /// window over them. A part this revision's own run reads is covered by
    /// that run, and text it keeps is covered by the text.
    #[must_use]
    pub fn carried_untranscribed(&self) -> &[TimeRange] {
        &self.carried_untranscribed
    }

    /// The stretches of this revision's own run where the recogniser wrote
    /// words that no segment holds, in start order and merged (#359): what
    /// [`crate::MergedTranscript::unplaced`] found, kept so that a search can say
    /// so. Empty for an import, for a revision whose run rejected no segment
    /// with words that left such a stretch, and for every revision written
    /// before the member existed.
    ///
    /// A rejected segment names a time its audio cannot hold, so its words are
    /// in no segment; the count of such segments is the warning
    /// `provider_segments_rejected`, which carries no time. Each stretch here is
    /// where those words may lie (an upper bound: from where the rejected
    /// segment says they start, never before, to where the next segment the
    /// recogniser wrote begins), less everything a kept segment covers, and
    /// longer than the tolerance ([`crate::SEAM_COVERAGE_TOLERANCE_MICROS`]). A
    /// rejected segment whose range is empty, one with no word, one that starts
    /// at or after the end of its audio and one that nothing follows in the
    /// audio have none: they stay counted. Since decoding profile `r0-v2`
    /// (#678) a stretch can also be where a chunk's first decoding wrote a
    /// suspected loop and its kept second decoding wrote no words, or since the
    /// release after `0.4.1` where other words went with the loop
    /// ([`crate::ValidatedChunk::with_dropped_loop`]); only the time is
    /// recorded, never the words. Coverage does not count a stretch as
    /// transcribed unless a segment of the revision or a window the run found
    /// silent covers it: words said there cannot be found.
    #[must_use]
    pub fn unplaced(&self) -> &[TimeRange] {
        &self.unplaced
    }

    /// The stretches of this revision's own run where a chunk wrote no words
    /// over audio that is not silent, in start order and merged (story Q19):
    /// what [`crate::MergedTranscript::wordless`] found. Empty for an import,
    /// for a run whose chunks wrote words to the end of what only they heard
    /// (or fell silent there), and for every revision written before the
    /// member existed.
    ///
    /// Each stretch runs from a chunk's last written words to the end of the
    /// part of the recording only that chunk hears, is longer than
    /// [`crate::WORDLESS_TAIL_MIN_MICROS`] there, and is not silent by the
    /// -50 dBFS test ([`crate::is_silent_pcm`]), less what a kept segment or an
    /// unplaced stretch covers. **It may be a pause**: room noise passes the
    /// silence test. Coverage never counts it as transcribed, but unlike an
    /// unplaced stretch it does not on its own make an answer incomplete.
    #[must_use]
    pub fn wordless(&self) -> &[TimeRange] {
        &self.wordless
    }

    /// What a revision that supersedes this one over `replaced`, carrying text
    /// from `inherited`, must record as
    /// [`carried_untranscribed`](Self::carried_untranscribed): the parts outside
    /// `replaced` that a search of this revision lists as untranscribed and that
    /// the claims of `inherited` (a file the whole source, a run the windows it
    /// read) would otherwise cover, at most [`MAX_CARRIED_UNTRANSCRIBED`] of
    /// them. Parts nothing inherited claims are not recorded, because they
    /// change nothing a search says. Where there would be more than the bound,
    /// the nearest on each side of `replaced` are joined, never across it, which
    /// marks more of the source untranscribed and never less.
    #[must_use]
    pub fn carried_untranscribed_for(
        &self,
        replaced: TimeRange,
        inherited: &[InheritedRevision],
    ) -> Vec<TimeRange> {
        crate::search::carried_untranscribed_for(
            self,
            replaced,
            inherited,
            MAX_CARRIED_UNTRANSCRIBED,
        )
    }

    /// The provenance that produced `segment`'s text and timing: the
    /// revision's own, or, for a carried segment, its originating revision's.
    ///
    /// The constructor guarantees every carried segment of this revision
    /// names an inherited revision, so the fallback to the revision's own
    /// provenance is taken only for its own segments.
    #[must_use]
    pub fn segment_provenance(&self, segment: &TranscriptSegment) -> &TranscriptProvenance {
        self.segment_source(segment)
            .map_or(&self.provenance, |inherited| &inherited.provenance)
    }

    /// The language of `segment`'s text: its originating revision's for a
    /// carried segment, otherwise this revision's.
    #[must_use]
    pub fn segment_language(&self, segment: &TranscriptSegment) -> Option<&LanguageTag> {
        self.segment_source(segment)
            .map_or(self.language.as_ref(), InheritedRevision::language)
    }

    fn segment_source(&self, segment: &TranscriptSegment) -> Option<&InheritedRevision> {
        let carried = segment.carried_from.as_ref()?;
        self.inherited
            .iter()
            .find(|inherited| inherited.id == carried.revision)
    }

    /// Widens `requested` to whole segments of this revision (ADR 0017).
    ///
    /// A bounded retranscription never cuts a segment in two: every segment
    /// the range intersects, and every segment overlapping one of those in
    /// turn, is replaced whole. Segments are in start order, so one pass
    /// builds the chains of mutually overlapping segments and the result is
    /// `requested` joined with each chain it intersects. A range that
    /// intersects nothing is returned unchanged.
    #[must_use]
    pub fn snap_to_segments(&self, requested: TimeRange) -> TimeRange {
        let (mut start, mut end) = (requested.start(), requested.end());
        let mut absorb = |chain: (MediaTime, MediaTime)| {
            if chain.0 < requested.end() && chain.1 > requested.start() {
                start = start.min(chain.0);
                end = end.max(chain.1);
            }
        };
        let mut chain: Option<(MediaTime, MediaTime)> = None;
        for segment in &self.segments {
            let (segment_start, segment_end) = (segment.range.start(), segment.range.end());
            chain = match chain {
                Some((chain_start, chain_end)) if segment_start < chain_end => {
                    Some((chain_start, chain_end.max(segment_end)))
                }
                Some(finished) => {
                    absorb(finished);
                    Some((segment_start, segment_end))
                }
                None => Some((segment_start, segment_end)),
            };
        }
        if let Some(finished) = chain {
            absorb(finished);
        }
        TimeRange::new(start, end).unwrap_or(requested)
    }

    /// Declared or detected language, if known.
    #[must_use]
    pub const fn language(&self) -> Option<&LanguageTag> {
        self.language.as_ref()
    }

    /// Segments in start order.
    #[must_use]
    pub fn segments(&self) -> &[TranscriptSegment] {
        &self.segments
    }

    /// Import warnings.
    #[must_use]
    pub const fn warnings(&self) -> &TranscriptWarnings {
        &self.warnings
    }

    /// Returns at most `limit` segments intersecting `window`, after segment
    /// ordinal `after` when continuing a previous page.
    ///
    /// A segment intersects `[from, to)` when it starts before `to` and ends
    /// after `from`, so a long segment that began earlier is still returned.
    /// Ordering is by ordinal (start order), which is fixed for the revision,
    /// so pages never skip or repeat a segment.
    #[must_use]
    pub fn page(
        &self,
        window: TimeRange,
        after: Option<u32>,
        limit: PageLimit,
    ) -> TranscriptSlice<'_> {
        let skip = after.map_or(0, |ordinal| usize::try_from(ordinal).unwrap_or(usize::MAX));
        let mut segments = Vec::new();
        let mut has_more = false;
        for segment in self.segments.iter().skip(skip) {
            if segment.range.start() >= window.end() {
                break;
            }
            if !segment.intersects(window) {
                continue;
            }
            if segments.len() == usize::from(limit.get()) {
                has_more = true;
                break;
            }
            segments.push(segment);
        }
        TranscriptSlice { segments, has_more }
    }
}

fn inherited_by_id<'a>(
    inherited: &'a [InheritedRevision],
    id: &TranscriptRevisionId,
) -> Result<&'a InheritedRevision, TranscriptRevisionError> {
    inherited
        .iter()
        .find(|entry| entry.id == *id)
        .ok_or(TranscriptRevisionError::InvalidCarriedSegment)
}

/// Inherited provenance belongs only to a spliced local-ASR revision; each
/// entry is distinct, is not the revision itself, and any run it records lies
/// in the same source segment.
fn validate_inherited(parts: &TranscriptRevisionParts) -> Result<(), TranscriptRevisionError> {
    if parts.inherited.is_empty() {
        return Ok(());
    }
    let invalid = TranscriptRevisionError::InvalidCarriedSegment;
    if parts.supersedes.is_none() || !matches!(parts.provenance, TranscriptProvenance::LocalAsr(_))
    {
        return Err(invalid);
    }
    let mut seen = HashSet::with_capacity(parts.inherited.len());
    for entry in &parts.inherited {
        if entry.id == parts.id || !seen.insert(entry.id.clone()) {
            return Err(invalid);
        }
        if let TranscriptProvenance::LocalAsr(run) = &entry.provenance {
            run.validate_within(&parts.source_segment)
                .map_err(|_| invalid)?;
        }
    }
    Ok(())
}

/// What a spliced revision records as untranscribed outside its replaced range
/// is in order, merged, inside the source, outside the replaced range and no
/// longer than [`MAX_CARRIED_UNTRANSCRIBED`]; only a spliced revision has any.
/// The rules an open (`stopped` false) or stopped revision adds: none of the
/// run's own segments starts after `until`, no unplaced stretch ends after it,
/// and it lies in the source segment; an open revision carries nothing that
/// starts after it either.
fn validate_growth(
    parts: &TranscriptRevisionParts,
    until: MediaTime,
    stopped: bool,
) -> Result<(), TranscriptRevisionError> {
    if until > parts.source_segment.range().end()
        || parts
            .segments
            .iter()
            .filter(|segment| !stopped || segment.carried_from.is_none())
            .any(|segment| segment.range.start() > until)
        || parts
            .unplaced
            .iter()
            .chain(&parts.wordless)
            .any(|stretch| stretch.end() > until)
    {
        return Err(TranscriptRevisionError::InvalidGrowth);
    }
    Ok(())
}

fn validate_carried_untranscribed(
    parts: &TranscriptRevisionParts,
    bounds: TimeRange,
) -> Result<(), TranscriptRevisionError> {
    if parts.carried_untranscribed.is_empty() {
        return Ok(());
    }
    let invalid = TranscriptRevisionError::InvalidSupersession;
    let Some(replaced) = parts.replaced_range else {
        return Err(invalid);
    };
    if parts.carried_untranscribed.len() > MAX_CARRIED_UNTRANSCRIBED {
        return Err(invalid);
    }
    let listed: Vec<Span> = parts
        .carried_untranscribed
        .iter()
        .copied()
        .map(span)
        .collect();
    if merged(listed.clone()) != listed
        || parts
            .carried_untranscribed
            .iter()
            .any(|range| range.start() < bounds.start() || range.end() > bounds.end())
        || listed
            .iter()
            .any(|&entry| overlaps_any(&[span(replaced)], entry))
    {
        return Err(invalid);
    }
    Ok(())
}

/// What a revision records about the parts it does not transcribe: the parts
/// it carries as untranscribed, its run's unplaced and wordless stretches,
/// and the breakdown of its rejected segments, each by its own rule.
fn validate_recorded_gaps(
    parts: &TranscriptRevisionParts,
    bounds: TimeRange,
) -> Result<(), TranscriptRevisionError> {
    validate_carried_untranscribed(parts, bounds)?;
    validate_run_stretches(parts, &parts.unplaced, bounds)?;
    validate_run_stretches(parts, &parts.wordless, bounds)?;
    validate_rejected_segments(parts)
}

/// What a local-ASR revision records as unplaced ([`TranscriptRevision::unplaced`])
/// or as wordless ([`TranscriptRevision::wordless`]) is, list by list, in
/// order, merged (no two stretches overlap or touch), inside the source and
/// inside the range its own run covered, and no longer than
/// [`MAX_UNPLACED_STRETCHES`]; an import has none. "Inside" is
/// [`crate::asr::unplaced_limits`], the definition the run's own validation of
/// a chunk applies with the chunk's window, so a stretch that a run makes is
/// one that this accepts.
///
/// It is not checked against the segments, nor one list against the other: a
/// stretch is what the run's kept segments left, but a list bounded by joining
/// the nearest stretches may run over a segment or the other list's stretch,
/// and coverage already counts a segment as covering whatever is under it.
fn validate_run_stretches(
    parts: &TranscriptRevisionParts,
    stretches: &[TimeRange],
    bounds: TimeRange,
) -> Result<(), TranscriptRevisionError> {
    if stretches.is_empty() {
        return Ok(());
    }
    let invalid = TranscriptRevisionError::InvalidAsrRun;
    let TranscriptProvenance::LocalAsr(run) = &parts.provenance else {
        return Err(invalid);
    };
    let Some(covered) = run.covered_range() else {
        return Err(invalid);
    };
    if stretches.len() > MAX_UNPLACED_STRETCHES {
        return Err(invalid);
    }
    let Some(limits) = unplaced_limits(covered, bounds) else {
        return Err(invalid);
    };
    let listed: Vec<Span> = stretches.iter().copied().map(span).collect();
    if merged(listed.clone()) != listed
        || stretches
            .iter()
            .any(|stretch| stretch.start() < limits.start() || stretch.end() > limits.end())
    {
        return Err(invalid);
    }
    Ok(())
}

/// The breakdown of rejected segments ([`TranscriptWarnings::rejected_segments`])
/// names only chunks of the revision's own run that the recogniser answered
/// and whose answer was used: only such a chunk has segments that were judged
/// one by one. An import has none. (The breakdown's order and total are the
/// warnings' own rule, [`TranscriptWarnings::with_rejected_segments`].)
fn validate_rejected_segments(
    parts: &TranscriptRevisionParts,
) -> Result<(), TranscriptRevisionError> {
    let rejections = parts.warnings.rejected_segments();
    if rejections.is_empty() {
        return Ok(());
    }
    let invalid = TranscriptRevisionError::InvalidWarning;
    let TranscriptProvenance::LocalAsr(run) = &parts.provenance else {
        return Err(invalid);
    };
    let answered = |entry: &SegmentRejectionCount| {
        usize::try_from(entry.chunk_ordinal().get() - 1)
            .ok()
            .and_then(|index| run.chunks().get(index))
            .is_some_and(|record| matches!(record.outcome(), AsrChunkOutcome::Transcribed { .. }))
    };
    if !rejections.iter().all(answered) {
        return Err(invalid);
    }
    Ok(())
}

/// A superseding revision names what it replaces; imports replace nothing.
fn validate_supersession(
    parts: &TranscriptRevisionParts,
    bounds: TimeRange,
) -> Result<(), TranscriptRevisionError> {
    let invalid = match (&parts.supersedes, parts.replaced_range, &parts.provenance) {
        (Some(_), _, TranscriptProvenance::Imported { .. }) | (None, Some(_), _) => true,
        (Some(previous), replaced, TranscriptProvenance::LocalAsr(_)) => {
            *previous == parts.id
                || replaced.is_some_and(|range| {
                    range.start() < bounds.start() || range.end() > bounds.end()
                })
        }
        (None, None, _) => false,
    };
    if invalid {
        return Err(TranscriptRevisionError::InvalidSupersession);
    }
    Ok(())
}

/// Re-derives a segment's source range from its own origin.
///
/// A local-ASR segment is placed by the same rule that placed it when its run
/// validated it ([`crate::asr::asr_source_range`]), with the same source
/// (`source`, the source segment's range): since story Q19 a segment whose end
/// runs past the source's end is kept, cut there, and only the source says
/// where that is.
fn validate_segment_origin(
    segment: &TranscriptSegment,
    provenance: &TranscriptProvenance,
    source: TimeRange,
) -> Result<(), TranscriptRevisionError> {
    match (segment.origin, provenance) {
        (
            SegmentOrigin::ImportedCue { timing, .. },
            TranscriptProvenance::Imported { offset, .. },
        ) => {
            if offset.shift(timing.start_micros()) != i128::from(segment.range.start().as_micros())
                || offset.shift(timing.end_micros()) != i128::from(segment.range.end().as_micros())
            {
                return Err(TranscriptRevisionError::AlignmentMismatch);
            }
            // A supplied file states no score, so any number would be invented.
            if segment.confidence != Confidence::unknown() {
                return Err(TranscriptRevisionError::ManufacturedConfidence);
            }
            Ok(())
        }
        (
            SegmentOrigin::Asr {
                chunk,
                provider_start,
                provider_end,
                trimmed,
            },
            TranscriptProvenance::LocalAsr(run),
        ) => {
            let record = run
                .chunks()
                .get(usize::try_from(chunk).map_err(|_| TranscriptRevisionError::OriginMismatch)?)
                .ok_or(TranscriptRevisionError::OriginMismatch)?;
            let AsrChunkOutcome::Transcribed { audio } = record.outcome() else {
                return Err(TranscriptRevisionError::OriginMismatch);
            };
            let expected =
                crate::asr::asr_source_range(audio, source, provider_start, provider_end, trimmed)
                    .ok_or(TranscriptRevisionError::AlignmentMismatch)?;
            if expected != segment.range {
                return Err(TranscriptRevisionError::AlignmentMismatch);
            }
            // whisper.cpp token probabilities are not calibrated; claiming
            // calibration would overstate what the provider measured.
            if segment.confidence.origin() == ConfidenceOrigin::ProviderCalibrated {
                return Err(TranscriptRevisionError::ManufacturedConfidence);
            }
            Ok(())
        }
        (SegmentOrigin::ImportedCue { .. }, TranscriptProvenance::LocalAsr(_))
        | (SegmentOrigin::Asr { .. }, TranscriptProvenance::Imported { .. }) => {
            Err(TranscriptRevisionError::OriginMismatch)
        }
    }
}

/// One bounded page of a revision.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TranscriptSlice<'a> {
    /// Segments on the page, in ordinal order.
    pub segments: Vec<&'a TranscriptSegment>,
    /// Whether a further intersecting segment exists after the last one.
    pub has_more: bool,
}

/// Why a supplied transcript was rejected before anything was imported.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TranscriptRejection {
    /// The file exceeds the supplied-transcript byte limit.
    TooLarge,
    /// The file is UTF-16 or UTF-32; only UTF-8 is accepted.
    UnsupportedEncoding,
    /// The file is not valid UTF-8.
    InvalidUtf8,
    /// A line contains a control character other than tab.
    ControlCharacter,
    /// A line exceeds the line-length limit.
    LineTooLong,
    /// The file has more timed cues than the cue limit.
    TooManyCues,
    /// A cue's text exceeds the cue-text limit.
    CueTextTooLong,
    /// A `WebVTT` signature line is malformed.
    InvalidHeader,
    /// A `SubRip` block does not start with a positive cue number.
    InvalidCueNumber,
    /// A timing line is not `start --> end` in the format's syntax.
    InvalidTimingLine,
    /// A timestamp component is malformed or out of range.
    InvalidTimestamp,
    /// A cue ends at or before its start.
    NonPositiveDuration,
    /// A cue starts before the cue preceding it.
    OutOfOrder,
    /// Text appears without timing, so it cannot support a citation.
    UntimedText,
    /// The file contains no timed cue with text.
    NoCues,
    /// The explicit offset exceeds twenty-four hours.
    OffsetOutOfRange,
    /// No cue lies wholly inside the source timeline after the offset.
    NoCuesWithinSource,
}

impl TranscriptRejection {
    /// Stable machine-readable identifier.
    #[must_use]
    pub const fn identifier(self) -> &'static str {
        match self {
            Self::TooLarge => "too_large",
            Self::UnsupportedEncoding => "unsupported_encoding",
            Self::InvalidUtf8 => "invalid_utf8",
            Self::ControlCharacter => "control_character",
            Self::LineTooLong => "line_too_long",
            Self::TooManyCues => "too_many_cues",
            Self::CueTextTooLong => "cue_text_too_long",
            Self::InvalidHeader => "invalid_header",
            Self::InvalidCueNumber => "invalid_cue_number",
            Self::InvalidTimingLine => "invalid_timing_line",
            Self::InvalidTimestamp => "invalid_timestamp",
            Self::NonPositiveDuration => "non_positive_duration",
            Self::OutOfOrder => "out_of_order",
            Self::UntimedText => "untimed_text",
            Self::NoCues => "no_cues",
            Self::OffsetOutOfRange => "offset_out_of_range",
            Self::NoCuesWithinSource => "no_cues_within_source",
        }
    }

    /// Whether a size or count budget, rather than malformed data, stopped the import.
    #[must_use]
    pub const fn is_resource_limit(self) -> bool {
        matches!(
            self,
            Self::TooLarge | Self::LineTooLong | Self::TooManyCues | Self::CueTextTooLong
        )
    }

    /// Whether the caller's alignment request, rather than the file, is at fault.
    #[must_use]
    pub const fn is_alignment(self) -> bool {
        matches!(self, Self::OffsetOutOfRange | Self::NoCuesWithinSource)
    }
}

impl fmt::Display for TranscriptRejection {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.identifier())
    }
}

impl Error for TranscriptRejection {}

/// A rejected import and, when known, the 1-based line that caused it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TranscriptImportError {
    rejection: TranscriptRejection,
    line: Option<u32>,
}

impl TranscriptImportError {
    /// A rejection that concerns the file or request as a whole.
    #[must_use]
    pub const fn new(rejection: TranscriptRejection) -> Self {
        Self {
            rejection,
            line: None,
        }
    }

    /// A rejection located at one line.
    #[must_use]
    pub const fn at_line(rejection: TranscriptRejection, line: u32) -> Self {
        Self {
            rejection,
            line: Some(line),
        }
    }

    /// Why the import was rejected.
    #[must_use]
    pub const fn rejection(self) -> TranscriptRejection {
        self.rejection
    }

    /// 1-based line, when the rejection has one.
    #[must_use]
    pub const fn line(self) -> Option<u32> {
        self.line
    }
}

impl From<TranscriptRejection> for TranscriptImportError {
    fn from(value: TranscriptRejection) -> Self {
        Self::new(value)
    }
}

impl fmt::Display for TranscriptImportError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.line {
            Some(line) => write!(
                formatter,
                "supplied transcript rejected ({}) at line {line}",
                self.rejection
            ),
            None => write!(
                formatter,
                "supplied transcript rejected ({})",
                self.rejection
            ),
        }
    }
}

impl Error for TranscriptImportError {}

/// Why a transcript revision violated its invariants.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TranscriptRevisionError {
    /// A revision must contain at least one segment.
    Empty,
    /// The revision exceeds the segment limit.
    TooManySegments,
    /// Segment ordinals are not `1..=n` in order.
    OrdinalGap,
    /// Segments are not in start order.
    OutOfOrder,
    /// A segment lies outside its source segment.
    OutsideSourceSegment,
    /// A segment's range is not the one its origin determines: cue timing plus
    /// the revision offset, or chunk decoded start plus provider times.
    AlignmentMismatch,
    /// An imported segment carries a numeric confidence it was never given, or
    /// a local-ASR segment claims a calibrated one.
    ManufacturedConfidence,
    /// A speaker label is attached to an origin without voice syntax.
    UnsupportedSpeaker,
    /// Two segments share an identity.
    DuplicateSegment,
    /// A source segment has no duration.
    EmptySourceSegment,
    /// The supplied-file identity is malformed.
    InvalidSidecar,
    /// A warning has a zero count or cue, or repeats a kind.
    InvalidWarning,
    /// A derived revision, segment or source-segment identity is not canonical.
    InvalidIdentity,
    /// A segment's origin does not belong to the revision's provenance, or
    /// names a chunk that was not transcribed.
    OriginMismatch,
    /// Superseding metadata is inconsistent: a replaced range without a
    /// superseded revision, a revision superseding itself, a range outside
    /// the source segment, or an import that claims to supersede.
    InvalidSupersession,
    /// A local-ASR run's chunk records do not follow its chunk plan.
    InvalidAsrRun,
    /// A carried segment names no inherited revision, is carried twice, or
    /// lies in the replaced range; or inherited provenance is repeated,
    /// unreferenced, or present on a revision that is not a spliced local-ASR
    /// revision.
    InvalidCarriedSegment,
    /// A sealed revision holds a pending or not-reached chunk; an open revision
    /// holds no pending chunk or a not-reached one, a stopped revision no
    /// not-reached chunk or a pending one; or an open or stopped revision is an
    /// import, or has a segment of its own run that starts, or an unplaced
    /// stretch that ends, after the time it is published until (ADR 0033).
    InvalidGrowth,
}

impl fmt::Display for TranscriptRevisionError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Empty => "transcript revision has no segments",
            Self::TooManySegments => "transcript revision exceeds the segment limit",
            Self::OrdinalGap => "transcript segment ordinals are not contiguous",
            Self::OutOfOrder => "transcript segments are not in start order",
            Self::OutsideSourceSegment => "transcript segment lies outside its source segment",
            Self::AlignmentMismatch => "transcript segment does not match its origin's timing",
            Self::ManufacturedConfidence => {
                "transcript segment claims a confidence its origin cannot give"
            }
            Self::UnsupportedSpeaker => "transcript origin cannot carry speaker labels",
            Self::DuplicateSegment => "transcript segment identity is repeated",
            Self::EmptySourceSegment => "source segment has no duration",
            Self::InvalidSidecar => "supplied transcript identity is invalid",
            Self::InvalidWarning => "transcript warning is invalid",
            Self::InvalidIdentity => "transcript identity is not canonical",
            Self::OriginMismatch => "transcript segment origin does not match its revision",
            Self::InvalidSupersession => "transcript supersession metadata is inconsistent",
            Self::InvalidAsrRun => "local ASR run does not follow its chunk plan",
            Self::InvalidCarriedSegment => {
                "carried transcript segment does not match its inherited provenance"
            }
            Self::InvalidGrowth => "transcript revision's growth state is inconsistent",
        })
    }
}

impl Error for TranscriptRevisionError {}

#[cfg(test)]
mod tests {
    use std::num::NonZeroU32;

    use proptest::prelude::{prop_assert, prop_assert_eq, proptest};

    use super::{
        CueMarkup, CueSource, CueText, CueTiming, ImportedCue, LanguageTag,
        MAX_TRANSCRIPT_OFFSET_MICROS, ParsedTranscript, SegmentOrigin, SidecarIdentity,
        SourceSegment, TranscriptFormat, TranscriptImportError, TranscriptOffset,
        TranscriptProvenance, TranscriptRejection, TranscriptRevision, TranscriptRevisionError,
        TranscriptRevisionParts, TranscriptSegment, TranscriptSegmentParts, TranscriptWarningKind,
        TranscriptWarnings, align_imported_cues,
    };
    use crate::{
        Confidence, ConfidenceOrigin, MediaTime, PageLimit, SourceId, SourceSegmentId,
        SpeakerLabel, TimeRange, TranscriptRevisionId, TranscriptSegmentId,
    };

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    const DIGEST: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

    fn position(ordinal: u32, line: u32) -> Result<CueSource, Box<dyn std::error::Error>> {
        Ok(CueSource::new(
            NonZeroU32::new(ordinal).ok_or("zero ordinal")?,
            NonZeroU32::new(line).ok_or("zero line")?,
        ))
    }

    fn cue(ordinal: u32, start: u64, end: u64) -> Result<ImportedCue, Box<dyn std::error::Error>> {
        Ok(ImportedCue {
            source: position(ordinal, ordinal * 4)?,
            timing: CueTiming::new(start, end)?,
            text: CueText::new(format!("cue {ordinal}"), format!("cue {ordinal}"))?,
            speaker: None,
        })
    }

    fn parsed(cues: Vec<ImportedCue>) -> Result<ParsedTranscript, TranscriptImportError> {
        ParsedTranscript::new(
            TranscriptFormat::Srt,
            None,
            cues,
            TranscriptWarnings::default(),
        )
    }

    fn twelve_second_source() -> Result<SourceSegment, Box<dyn std::error::Error>> {
        Ok(SourceSegment::whole_file(
            SourceSegmentId::parse("sgm_0123456789abcdef")?,
            MediaTime::from_micros(12_000_000),
        )?)
    }

    fn revision(
        offset: TranscriptOffset,
        ranges: &[(u64, u64)],
    ) -> Result<TranscriptRevision, Box<dyn std::error::Error>> {
        let mut segments = Vec::new();
        for (index, (start, end)) in ranges.iter().enumerate() {
            let ordinal = u32::try_from(index + 1)?;
            let shift = u64::try_from(offset.as_micros())?;
            segments.push(TranscriptSegment::new(TranscriptSegmentParts {
                id: TranscriptSegmentId::parse(format!("tsg_{ordinal:016x}"))?,
                ordinal: NonZeroU32::new(ordinal).ok_or("zero")?,
                range: TimeRange::new(
                    MediaTime::from_micros(*start),
                    MediaTime::from_micros(*end),
                )?,
                text: CueText::new(format!("segment {ordinal}"), format!("segment {ordinal}"))?,
                speaker: None,
                confidence: Confidence::unknown(),
                origin: SegmentOrigin::ImportedCue {
                    cue: position(ordinal, ordinal)?,
                    timing: CueTiming::new(start - shift, end - shift)?,
                },
            }));
        }
        Ok(TranscriptRevision::new(TranscriptRevisionParts {
            id: TranscriptRevisionId::parse("trv_0123456789abcdef")?,
            number: NonZeroU32::MIN,
            source_id: SourceId::from_sha256(DIGEST)?,
            source_segment: twelve_second_source()?,
            provenance: imported(TranscriptFormat::Srt, offset)?,
            supersedes: None,
            replaced_range: None,
            inherited: Vec::new(),
            carried_untranscribed: Vec::new(),
            unplaced: Vec::new(),
            wordless: Vec::new(),
            language: None,
            segments,
            warnings: TranscriptWarnings::default(),
        })?)
    }

    fn imported(
        format: TranscriptFormat,
        offset: TranscriptOffset,
    ) -> Result<TranscriptProvenance, Box<dyn std::error::Error>> {
        Ok(TranscriptProvenance::Imported {
            format,
            sidecar: SidecarIdentity::new(DIGEST, 10)?,
            offset,
        })
    }

    fn parts_of(revision: &TranscriptRevision) -> TranscriptRevisionParts {
        TranscriptRevisionParts {
            id: revision.id().clone(),
            number: NonZeroU32::MIN,
            source_id: revision.source_id().clone(),
            source_segment: revision.source_segment().clone(),
            provenance: revision.provenance().clone(),
            supersedes: None,
            replaced_range: None,
            inherited: Vec::new(),
            carried_untranscribed: Vec::new(),
            unplaced: Vec::new(),
            wordless: Vec::new(),
            language: None,
            segments: revision.segments().to_vec(),
            warnings: TranscriptWarnings::default(),
        }
    }

    fn with_segment(
        original: &TranscriptSegment,
        speaker: Option<SpeakerLabel>,
        confidence: Confidence,
        range: TimeRange,
    ) -> TranscriptSegment {
        TranscriptSegment::new(TranscriptSegmentParts {
            id: original.id().clone(),
            ordinal: NonZeroU32::MIN,
            range,
            text: original.text().clone(),
            speaker,
            confidence,
            origin: original.origin(),
        })
    }

    /// D3: a bounded range is widened to whole segments, following chains of
    /// overlapping segments, and never cuts one in two.
    #[test]
    fn retranscription_ranges_snap_outward_to_whole_segments() -> TestResult {
        const SECOND: u64 = 1_000_000;
        let base = revision(
            TranscriptOffset::ZERO,
            &[
                (SECOND, 3 * SECOND),
                (2 * SECOND, 5 * SECOND),
                (6 * SECOND, 8 * SECOND),
                (8 * SECOND, 9 * SECOND),
            ],
        )?;
        let span = |start: u64, end: u64| {
            TimeRange::new(MediaTime::from_micros(start), MediaTime::from_micros(end))
        };
        // Inside the second segment: the overlapping chain [1 s, 5 s) is replaced.
        assert_eq!(
            base.snap_to_segments(span(4 * SECOND, 4_500_000)?),
            span(SECOND, 5 * SECOND)?
        );
        // Partly in a gap: only the intersected segment is added.
        assert_eq!(
            base.snap_to_segments(span(5_500_000, 6_500_000)?),
            span(5_500_000, 8 * SECOND)?
        );
        // Touching segments are separate chains; a range across both takes both.
        assert_eq!(
            base.snap_to_segments(span(7_900_000, 8_100_000)?),
            span(6 * SECOND, 9 * SECOND)?
        );
        assert_eq!(
            base.snap_to_segments(span(7 * SECOND, 8 * SECOND)?),
            span(6 * SECOND, 8 * SECOND)?
        );
        // Nothing intersected: unchanged.
        assert_eq!(
            base.snap_to_segments(span(9_500_000, 11 * SECOND)?),
            span(9_500_000, 11 * SECOND)?
        );
        // Whole source: unchanged.
        assert_eq!(
            base.snap_to_segments(span(0, 12 * SECOND)?),
            span(0, 12 * SECOND)?
        );
        Ok(())
    }

    #[test]
    fn cue_timing_requires_a_positive_duration() {
        assert_eq!(
            CueTiming::new(5, 5),
            Err(TranscriptRejection::NonPositiveDuration)
        );
        assert_eq!(
            CueTiming::new(6, 5),
            Err(TranscriptRejection::NonPositiveDuration)
        );
        assert!(CueTiming::new(5, 6).is_ok());
    }

    #[test]
    fn offsets_are_bounded_and_shift_exactly() -> TestResult {
        let limit = i64::try_from(MAX_TRANSCRIPT_OFFSET_MICROS)?;
        assert!(TranscriptOffset::from_micros(limit).is_ok());
        assert!(TranscriptOffset::from_micros(-limit).is_ok());
        assert_eq!(
            TranscriptOffset::from_micros(limit + 1),
            Err(TranscriptRejection::OffsetOutOfRange)
        );
        assert_eq!(
            TranscriptOffset::from_micros(i64::MIN),
            Err(TranscriptRejection::OffsetOutOfRange)
        );
        let offset = TranscriptOffset::from_micros(-500_000)?;
        assert_eq!(offset.shift(4_500_000), 4_000_000);
        assert_eq!(offset.shift(0), -500_000);
        assert_eq!(
            TranscriptOffset::from_micros(limit)?.shift(u64::MAX),
            i128::from(u64::MAX) + i128::from(limit)
        );
        Ok(())
    }

    #[test]
    fn cue_text_keeps_the_original_only_when_markup_changed_it() -> TestResult {
        let plain = CueText::new("Dialog R-17".to_owned(), "Dialog R-17".to_owned())?;
        assert_eq!(plain.markup(), CueMarkup::None);
        assert_eq!(plain.original(), None);

        let marked = CueText::new("Dialog R-17".to_owned(), "<i>Dialog</i> R-17".to_owned())?;
        assert_eq!(marked.markup(), CueMarkup::Removed);
        assert_eq!(marked.original(), Some("<i>Dialog</i> R-17"));

        assert_eq!(
            CueText::new(" \n ".to_owned(), " ".to_owned()),
            Err(TranscriptRejection::UntimedText)
        );
        assert_eq!(
            CueText::new("a\u{1b}[31m".to_owned(), "a".to_owned()),
            Err(TranscriptRejection::ControlCharacter)
        );
        assert_eq!(
            CueText::new("a\u{9b}".to_owned(), "a".to_owned()),
            Err(TranscriptRejection::ControlCharacter)
        );
        assert_eq!(
            CueText::new("a".repeat(4_097), "a".to_owned()),
            Err(TranscriptRejection::CueTextTooLong)
        );
        Ok(())
    }

    #[test]
    fn language_tags_are_bounded_and_shaped() {
        assert!(LanguageTag::parse("en").is_ok());
        assert!(LanguageTag::parse("en-GB").is_ok());
        for invalid in [
            "",
            "1en",
            "en--gb",
            "en-",
            "en gb",
            "e\u{301}",
            &"a".repeat(36),
        ] {
            assert!(LanguageTag::parse(invalid).is_err(), "accepted {invalid:?}");
        }
    }

    #[test]
    fn out_of_order_cues_are_rejected_and_overlaps_are_warned() -> TestResult {
        let rejected = parsed(vec![cue(1, 2_000, 3_000)?, cue(2, 1_000, 4_000)?]);
        assert_eq!(
            rejected,
            Err(TranscriptImportError::at_line(
                TranscriptRejection::OutOfOrder,
                8
            ))
        );

        let overlapping = parsed(vec![
            cue(1, 0, 5_000)?,
            cue(2, 1_000, 2_000)?,
            cue(3, 4_000, 6_000)?,
            cue(4, 6_000, 7_000)?,
        ])?;
        let warnings = overlapping.warnings().as_slice();
        assert_eq!(warnings.len(), 1);
        assert_eq!(warnings[0].kind(), TranscriptWarningKind::OverlappingCues);
        assert_eq!(warnings[0].count(), 2);
        assert_eq!(warnings[0].first_cue(), 2);

        assert_eq!(
            parsed(Vec::new()),
            Err(TranscriptImportError::new(TranscriptRejection::NoCues))
        );
        Ok(())
    }

    /// T-02: a positive offset places cues; nothing is clamped at either end.
    #[test]
    fn alignment_applies_the_offset_and_never_clamps() -> TestResult {
        let source = twelve_second_source()?;
        let transcript = parsed(vec![
            cue(1, 0, 400_000)?,
            cue(2, 300_000, 1_000_000)?,
            cue(3, 4_500_000, 8_500_000)?,
            cue(4, 11_000_000, 12_000_000)?,
            cue(5, 11_600_000, 13_000_000)?,
        ])?;

        let (aligned, warnings) = align_imported_cues(
            &transcript,
            TranscriptOffset::from_micros(-500_000)?,
            &source,
        )?;

        let ranges: Vec<(u64, u64)> = aligned
            .iter()
            .map(|cue| (cue.range.start().as_micros(), cue.range.end().as_micros()))
            .collect();
        // Cue 1 ends before zero, cue 2 crosses zero and cue 5 crosses the end:
        // all three are left out rather than clamped.
        assert_eq!(ranges, [(4_000_000, 8_000_000), (10_500_000, 11_500_000)]);
        let kinds: Vec<_> = warnings
            .as_slice()
            .iter()
            .map(|warning| (warning.kind(), warning.count(), warning.first_cue()))
            .collect();
        assert_eq!(
            kinds,
            [
                (TranscriptWarningKind::OverlappingCues, 2, 2),
                (TranscriptWarningKind::CuesOutsideSource, 1, 1),
                (TranscriptWarningKind::CuesCrossingSourceBoundary, 2, 2),
            ]
        );
        Ok(())
    }

    /// T-02: a transcript for a different recording aligns nothing and is rejected.
    #[test]
    fn a_transcript_that_misses_the_source_entirely_is_rejected() -> TestResult {
        let source = twelve_second_source()?;
        let transcript = parsed(vec![cue(1, 20_000_000, 21_000_000)?])?;

        assert_eq!(
            align_imported_cues(&transcript, TranscriptOffset::ZERO, &source),
            Err(TranscriptImportError::new(
                TranscriptRejection::NoCuesWithinSource
            ))
        );
        assert_eq!(
            align_imported_cues(
                &parsed(vec![cue(1, 0, 1_000_000)?])?,
                TranscriptOffset::from_micros(-1_000_000)?,
                &source
            ),
            Err(TranscriptImportError::new(
                TranscriptRejection::NoCuesWithinSource
            ))
        );
        Ok(())
    }

    /// C-10: imported segments never claim confidence, and SRT never claims a speaker.
    #[test]
    fn revisions_refuse_manufactured_certainty_and_identity() -> TestResult {
        let valid = revision(TranscriptOffset::ZERO, &[(0, 1_000), (500, 2_000)])?;
        assert_eq!(valid.segments()[0].confidence(), Confidence::unknown());
        assert_eq!(
            valid.segments()[0].confidence().origin(),
            ConfidenceOrigin::Unavailable
        );

        let mut parts = parts_of(&valid);
        let original = parts.segments[0].clone();
        for confidence in [
            Confidence::provider_score(10_000, ConfidenceOrigin::ProviderCalibrated)?,
            Confidence::provider_score(9_000, ConfidenceOrigin::ProviderUncalibrated)?,
        ] {
            parts.segments[0] = with_segment(&original, None, confidence, original.range());
            assert_eq!(
                TranscriptRevision::new(parts.clone()),
                Err(TranscriptRevisionError::ManufacturedConfidence)
            );
        }

        parts.segments[0] = with_segment(
            &original,
            Some(SpeakerLabel::parse("Narrator")?),
            Confidence::unknown(),
            original.range(),
        );
        assert_eq!(
            TranscriptRevision::new(parts.clone()),
            Err(TranscriptRevisionError::UnsupportedSpeaker)
        );
        parts.provenance = imported(TranscriptFormat::WebVtt, TranscriptOffset::ZERO)?;
        assert!(TranscriptRevision::new(parts).is_ok());
        Ok(())
    }

    /// C-10: a stored segment whose range is not its cue timing plus the offset is rejected.
    #[test]
    fn revisions_verify_the_single_offset_conversion() -> TestResult {
        let offset = TranscriptOffset::from_micros(500_000)?;
        let valid = revision(offset, &[(1_000_000, 2_000_000)])?;
        let segment = &valid.segments()[0];
        let SegmentOrigin::ImportedCue { timing, .. } = segment.origin() else {
            return Err("imported segment has another origin".into());
        };
        assert_eq!(timing.start_micros(), 500_000);

        let mut parts = parts_of(&valid);
        parts.segments = vec![with_segment(
            segment,
            None,
            Confidence::unknown(),
            TimeRange::new(
                MediaTime::from_micros(1_000_001),
                MediaTime::from_micros(2_000_000),
            )?,
        )];
        assert_eq!(
            TranscriptRevision::new(parts),
            Err(TranscriptRevisionError::AlignmentMismatch)
        );
        Ok(())
    }

    /// Imports never supersede, and a replaced range needs a superseded revision.
    #[test]
    fn imports_carry_no_supersession() -> TestResult {
        let valid = revision(TranscriptOffset::ZERO, &[(0, 1_000)])?;
        assert_eq!(valid.supersedes(), None);
        assert_eq!(valid.replaced_range(), None);
        let mut parts = parts_of(&valid);
        parts.supersedes = Some(TranscriptRevisionId::parse("trv_fedcba9876543210")?);
        assert_eq!(
            TranscriptRevision::new(parts.clone()),
            Err(TranscriptRevisionError::InvalidSupersession)
        );
        parts.supersedes = None;
        parts.replaced_range = Some(TimeRange::new(
            MediaTime::from_micros(0),
            MediaTime::from_micros(1_000),
        )?);
        assert_eq!(
            TranscriptRevision::new(parts),
            Err(TranscriptRevisionError::InvalidSupersession)
        );
        Ok(())
    }

    #[test]
    fn pages_return_intersecting_segments_without_gaps_or_repeats() -> TestResult {
        let revision = revision(
            TranscriptOffset::ZERO,
            &[
                (0, 10_000_000),
                (1_000_000, 2_000_000),
                (3_000_000, 4_000_000),
                (5_000_000, 6_000_000),
                (8_000_000, 9_000_000),
            ],
        )?;
        let window = TimeRange::new(
            MediaTime::from_micros(3_500_000),
            MediaTime::from_micros(8_000_000),
        )?;

        let first = revision.page(window, None, PageLimit::new(2)?);
        let ordinals: Vec<u32> = first
            .segments
            .iter()
            .map(|segment| segment.ordinal())
            .collect();
        assert_eq!(ordinals, [1, 3]);
        assert!(first.has_more);

        let second = revision.page(window, Some(3), PageLimit::new(2)?);
        let ordinals: Vec<u32> = second
            .segments
            .iter()
            .map(|segment| segment.ordinal())
            .collect();
        assert_eq!(ordinals, [4]);
        assert!(!second.has_more);

        let exact = revision.page(window, None, PageLimit::new(3)?);
        assert_eq!(exact.segments.len(), 3);
        assert!(!exact.has_more);
        Ok(())
    }

    proptest! {
        /// Aligned cues always satisfy the source bounds and the offset.
        #[test]
        fn aligned_cues_stay_inside_the_source(
            starts in proptest::collection::vec(0_u64..20_000_000, 1..40),
            length in 1_u64..3_000_000,
            offset in -15_000_000_i64..15_000_000,
        ) {
            let mut sorted = starts;
            sorted.sort_unstable();
            let mut cues = Vec::new();
            for (index, start) in sorted.iter().enumerate() {
                let ordinal = u32::try_from(index + 1).unwrap_or(u32::MAX);
                let built = cue(ordinal, *start, start + length);
                prop_assert!(built.is_ok());
                if let Ok(built) = built {
                    cues.push(built);
                }
            }
            let transcript = parsed(cues);
            prop_assert!(transcript.is_ok());
            let (Ok(transcript), Ok(source), Ok(offset)) = (
                transcript,
                twelve_second_source(),
                TranscriptOffset::from_micros(offset),
            ) else {
                return Ok(());
            };
            match align_imported_cues(&transcript, offset, &source) {
                Ok((aligned, warnings)) => {
                    let excluded: u32 = warnings
                        .as_slice()
                        .iter()
                        .filter(|warning| warning.kind().excludes_cues())
                        .map(|warning| warning.count())
                        .sum();
                    prop_assert_eq!(
                        aligned.len() + usize::try_from(excluded).unwrap_or(0),
                        transcript.cues().len()
                    );
                    for cue in aligned {
                        prop_assert!(cue.range.end().as_micros() <= 12_000_000);
                        prop_assert!(cue.range.start() < cue.range.end());
                        prop_assert_eq!(
                            i128::from(cue.range.start().as_micros()),
                            offset.shift(cue.cue.timing.start_micros())
                        );
                    }
                }
                Err(error) => prop_assert_eq!(
                    error.rejection(),
                    TranscriptRejection::NoCuesWithinSource
                ),
            }
        }
    }
}
