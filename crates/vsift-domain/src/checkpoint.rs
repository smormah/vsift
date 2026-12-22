//! Chunk checkpoints of a local speech-recognition job (P10, ADR 0020
//! section 4).
//!
//! A checkpoint records what one planned chunk produced so an interrupted
//! retranscription can continue without decoding and recognising the chunk
//! again. It holds the *raw* provider output, not the validated segments: a
//! resumed run passes the stored output through exactly the same validation
//! and merge rules as a fresh one, so the result is the same revision, and a
//! checkpoint can never smuggle in a segment the rules would have rejected.
//!
//! A checkpoint is a private, uncommitted stage file. It is never evidence,
//! never listed in a manifest and never exported in a bundle.

use std::fmt;

use crate::{
    DetectionReading, PlannedChunk, ProviderChunkOutput, ProviderOutputError, Sha256Hex,
    SpokenLanguage, TimeRange,
};

/// Longest decoded audio a checkpoint may claim beyond its chunk's window.
///
/// A decoder may start a little before the window (at a frame boundary) and
/// the speech decode is bounded to about 33 s for a 30 s window; five seconds
/// of slack covers both without accepting audio that cannot be the chunk's.
const MAX_AUDIO_SLACK_MICROS: u64 = 5_000_000;

/// Digest of everything that decides what a recognition run hears and how
/// it is recognised: session, source, audio stream, replaced range, chunk
/// plan, decoding profile, recognizer identity and the local-ASR
/// verification fingerprint.
///
/// It deliberately leaves out the revision the run will supersede, so
/// finished chunks stay usable when only the base revision changes.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RecognitionKey(Sha256Hex);

impl RecognitionKey {
    /// Wraps a canonical digest derived by the application.
    #[must_use]
    pub const fn new(digest: Sha256Hex) -> Self {
        Self(digest)
    }

    /// The lowercase hexadecimal digest.
    #[must_use]
    pub fn as_str(&self) -> &str {
        self.0.as_str()
    }
}

impl fmt::Display for RecognitionKey {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// What one chunk produced.
#[derive(Clone, Debug, PartialEq)]
pub enum CheckpointOutcome {
    /// No audio sample was decoded in the window: the stream holds none there,
    /// or the window is under 100 ms and was not decoded.
    NoAudio,
    /// Audio was decoded and found silent, or shorter than the least a
    /// recognizer is given, so the recognizer was not run
    /// ([`AsrChunkOutcome::Silent`](crate::AsrChunkOutcome::Silent)).
    Silent {
        /// Observed decoded source range.
        audio: TimeRange,
    },
    /// Audio was decoded and recognised.
    Recognised {
        /// Observed decoded source range.
        audio: TimeRange,
        /// The recognizer's raw, unvalidated output.
        output: ProviderChunkOutput,
        /// The stretches where the chunk's first decoding wrote a suspected loop,
        /// or since story Q25 other words beside it, which this output, the
        /// second decoding, left with no words (decoding profile `r0-v2`,
        /// #678): recorded again as unplaced when the
        /// checkpoint is reused ([`crate::ValidatedChunk::with_dropped_loop`]),
        /// so a resumed run keeps the gap the first run recorded. Empty for
        /// every other answer. It is stored and not judged again because the
        /// first answer, from which it was judged, is not stored.
        dropped_loop: Vec<TimeRange>,
        /// The audible parts of the stretch after the chunk's last words
        /// ([`crate::audible_tail`], story Q19), judged from its audio when it
        /// was recognised: each run that reuses the checkpoint picks its
        /// wordless tail from them
        /// ([`crate::ValidatedChunk::with_wordless_tail`]), because a resumed
        /// run does not decode the audio again, and the part only the chunk
        /// hears depends on the run. At most two; empty when the chunk's words
        /// run to the end of its audio, or the rest is silent.
        audible_tail: Vec<TimeRange>,
    },
    /// Audio was decoded and recognised, and the domain's output rules refused
    /// the answer as a whole
    /// ([`AsrChunkOutcome::Unusable`](crate::AsrChunkOutcome::Unusable), #353).
    ///
    /// The verdict is stored, not the output: a resumed run must neither send
    /// the chunk to the recognizer again nor bring a rejected answer back as a
    /// [`Self::Recognised`] one. That kind stays what it was (output that
    /// passed validation when it was stored, so one the rules now reject is a
    /// damaged or forged checkpoint, which is discarded and recognised again).
    /// The reason is kept so that a run that fails for its unusable chunks can
    /// say why the first one was.
    Unusable {
        /// Observed decoded source range.
        audio: TimeRange,
        /// Why the output was refused.
        error: ProviderOutputError,
    },
}

impl CheckpointOutcome {
    /// Stable lowercase identifier of the outcome kind.
    #[must_use]
    pub const fn identifier(&self) -> &'static str {
        match self {
            Self::NoAudio => "no_audio",
            Self::Silent { .. } => "silent",
            Self::Recognised { .. } => "recognised",
            Self::Unusable { .. } => "unusable",
        }
    }
}

/// What the run asked the recognizer about a recognised chunk's language after
/// its first answer (decoding profile `r0-v3`, story Q23).
///
/// The outcome beside it is always the **first** answer, because the run's
/// language is judged from first answers only: a resumed run reads them back
/// and reaches the same verdicts, and what is here saves it asking again. That
/// matters for more than time: a chunk asked again might be answered
/// differently than the text already published.
#[derive(Clone, Debug, PartialEq)]
pub struct LanguageCheck {
    /// How sure the recognizer was of the language it named.
    pub reading: DetectionReading,
    /// The chunk decoded again in the run's language, if it was.
    pub again: Option<DecodedAgain>,
}

/// A chunk decoded again in the run's language.
#[derive(Clone, Debug, PartialEq)]
pub struct DecodedAgain {
    /// The language it was decoded in.
    pub language: SpokenLanguage,
    /// The answer that replaced the first one; `None` when there was none that
    /// could, and the first one stood.
    pub answer: Option<ReplacingAnswer>,
}

/// An answer that replaced a chunk's first one, as
/// [`CheckpointOutcome::Recognised`] holds the first.
#[derive(Clone, Debug, PartialEq)]
pub struct ReplacingAnswer {
    /// The recognizer's raw, unvalidated output.
    pub output: ProviderChunkOutput,
    /// The stretches of a loop that this answer's own second decoding dropped.
    /// What only the first answer had is worked out again from the two.
    pub dropped_loop: Vec<TimeRange>,
    /// The audible parts of the stretch after this answer's last words.
    pub audible_tail: Vec<TimeRange>,
}

/// One chunk's stored result, bound to the run it belongs to.
#[derive(Clone, Debug, PartialEq)]
pub struct ChunkCheckpoint {
    key: RecognitionKey,
    index: u32,
    window: TimeRange,
    outcome: CheckpointOutcome,
    language_check: Option<LanguageCheck>,
}

impl ChunkCheckpoint {
    /// Records `outcome` for `chunk` of the run identified by `key`.
    #[must_use]
    pub fn new(key: RecognitionKey, chunk: &PlannedChunk, outcome: CheckpointOutcome) -> Self {
        Self {
            key,
            index: chunk.index(),
            window: chunk.window(),
            outcome,
            language_check: None,
        }
    }

    /// The checkpoint with what was asked about the chunk's language. It is
    /// kept only beside a recognised outcome: no other has a language.
    #[must_use]
    pub fn with_language_check(mut self, check: Option<LanguageCheck>) -> Self {
        self.language_check =
            check.filter(|_| matches!(self.outcome, CheckpointOutcome::Recognised { .. }));
        self
    }

    /// What was asked about the chunk's language, if anything was.
    #[must_use]
    pub const fn language_check(&self) -> Option<&LanguageCheck> {
        self.language_check.as_ref()
    }

    /// Rebuilds a checkpoint read from storage; [`Self::belongs_to`] decides
    /// whether it may be used.
    #[must_use]
    pub const fn from_parts(
        key: RecognitionKey,
        index: u32,
        window: TimeRange,
        outcome: CheckpointOutcome,
    ) -> Self {
        Self {
            key,
            index,
            window,
            outcome,
            language_check: None,
        }
    }

    /// The run the checkpoint belongs to.
    #[must_use]
    pub const fn key(&self) -> &RecognitionKey {
        &self.key
    }

    /// Zero-based chunk index.
    #[must_use]
    pub const fn index(&self) -> u32 {
        self.index
    }

    /// The planned window the chunk decoded.
    #[must_use]
    pub const fn window(&self) -> TimeRange {
        self.window
    }

    /// What the chunk produced.
    #[must_use]
    pub const fn outcome(&self) -> &CheckpointOutcome {
        &self.outcome
    }

    /// Consumes the checkpoint, returning its outcome and what was asked about
    /// the chunk's language.
    #[must_use]
    pub fn into_parts(self) -> (CheckpointOutcome, Option<LanguageCheck>) {
        (self.outcome, self.language_check)
    }

    /// Whether this checkpoint was written for exactly `chunk` of the run
    /// `key` identifies (the same key, index and planned window) and claims
    /// decoded audio that can be the chunk's: overlapping its window and no
    /// longer than it plus a little decoder slack. Anything else is a
    /// checkpoint of another run, or a damaged or forged one.
    #[must_use]
    pub fn belongs_to(&self, key: &RecognitionKey, chunk: &PlannedChunk) -> bool {
        let window = chunk.window();
        let plausible = match &self.outcome {
            CheckpointOutcome::NoAudio => true,
            CheckpointOutcome::Silent { audio }
            | CheckpointOutcome::Recognised { audio, .. }
            | CheckpointOutcome::Unusable { audio, .. } => {
                audio.start() < window.end()
                    && audio.end() > window.start()
                    && audio.duration_micros()
                        <= window
                            .duration_micros()
                            .saturating_add(MAX_AUDIO_SLACK_MICROS)
            }
        };
        self.key == *key && self.index == chunk.index() && self.window == window && plausible
    }
}

#[cfg(test)]
mod tests {
    use super::{CheckpointOutcome, ChunkCheckpoint, RecognitionKey};
    use crate::{
        MediaTime, PlannedChunk, ProviderOutputError, Sha256Hex, SourceSegmentId, TimeRange,
    };

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    fn key(digit: char) -> Result<RecognitionKey, Box<dyn std::error::Error>> {
        Ok(RecognitionKey::new(Sha256Hex::parse(
            digit.to_string().repeat(64),
        )?))
    }

    fn window(start: u64, end: u64) -> Result<TimeRange, Box<dyn std::error::Error>> {
        Ok(TimeRange::new(
            MediaTime::from_micros(start),
            MediaTime::from_micros(end),
        )?)
    }

    #[test]
    fn a_checkpoint_belongs_only_to_its_own_run_index_and_window() -> TestResult {
        let segment = SourceSegmentId::parse("sgm_0123456789abcdef")?;
        let chunk = PlannedChunk::new(segment.clone(), 1, window(25, 55)?);
        let checkpoint = ChunkCheckpoint::new(key('a')?, &chunk, CheckpointOutcome::NoAudio);
        assert!(checkpoint.belongs_to(&key('a')?, &chunk));
        assert!(!checkpoint.belongs_to(&key('b')?, &chunk));
        assert!(!checkpoint.belongs_to(
            &key('a')?,
            &PlannedChunk::new(segment.clone(), 2, window(25, 55)?)
        ));
        assert!(
            !checkpoint.belongs_to(&key('a')?, &PlannedChunk::new(segment, 1, window(25, 54)?))
        );
        assert_eq!(checkpoint.outcome().identifier(), "no_audio");
        let silent = CheckpointOutcome::Silent {
            audio: window(25, 55)?,
        };
        assert_eq!(silent.identifier(), "silent");
        Ok(())
    }

    /// #353: the verdict "the answer was unusable" is a checkpoint of its own
    /// kind, bound to its run, chunk and plausible audio like the others, and
    /// every reason it can hold has an identifier that parses back.
    #[test]
    fn an_unusable_chunk_is_a_checkpoint_of_its_own_kind() -> TestResult {
        let second = 1_000_000;
        let chunk = PlannedChunk::new(
            SourceSegmentId::parse("sgm_0123456789abcdef")?,
            3,
            window(75 * second, 105 * second)?,
        );
        for error in ProviderOutputError::ALL {
            let checkpoint = ChunkCheckpoint::new(
                key('a')?,
                &chunk,
                CheckpointOutcome::Unusable {
                    audio: window(75 * second, 105 * second)?,
                    error,
                },
            );
            assert_eq!(checkpoint.outcome().identifier(), "unusable");
            assert!(checkpoint.belongs_to(&key('a')?, &chunk));
            assert!(!checkpoint.belongs_to(&key('b')?, &chunk));
            assert_eq!(ProviderOutputError::parse(error.identifier()), Some(error));
        }
        assert_eq!(ProviderOutputError::parse("malformed_output"), None);
        let implausible = ChunkCheckpoint::new(
            key('a')?,
            &chunk,
            CheckpointOutcome::Unusable {
                audio: window(0, 30 * second)?,
                error: ProviderOutputError::TooManyRejectedSegments,
            },
        );
        assert!(!implausible.belongs_to(&key('a')?, &chunk));
        Ok(())
    }

    /// Decoded audio that cannot be the chunk's makes the checkpoint unusable.
    #[test]
    fn implausible_decoded_audio_is_not_the_chunks() -> TestResult {
        let second = 1_000_000;
        let chunk = PlannedChunk::new(
            SourceSegmentId::parse("sgm_0123456789abcdef")?,
            0,
            window(0, 30 * second)?,
        );
        for (audio, usable) in [
            (window(0, 30 * second)?, true),
            (window(0, 35 * second)?, true),
            (window(0, 35 * second + 1)?, false),
            (window(30 * second, 31 * second)?, false),
            (window(90 * second, 95 * second)?, false),
        ] {
            let checkpoint =
                ChunkCheckpoint::new(key('a')?, &chunk, CheckpointOutcome::Silent { audio });
            assert_eq!(
                checkpoint.belongs_to(&key('a')?, &chunk),
                usable,
                "{audio:?}"
            );
        }
        Ok(())
    }
}
