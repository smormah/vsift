//! The further decodings of a chunk whose first answer holds a recogniser loop
//! (decoding profiles `r0-v2`, #678, and `r0-v3`, story Q25).
//!
//! On noisy audio whisper.cpp can write one sentence again and again inside a
//! single decoding pass, a second apart, or one word dozens of times inside a
//! segment. Since `0.4.0` a reader is told (the reading rule of
//! [`crate::SearchCoverage`], L-276). Since `0.4.1` a chunk whose first answer
//! the same rule flags is decoded once more with the recogniser's second
//! setting, and this module decides which of the two answers the run keeps.
//!
//! **Which answer is kept** ([`ChunkLoops::judge`]):
//!
//! - The second answer has **no** flagged words **and no** words over the
//!   stretch the first answer flagged: it replaces the first, and the stretch
//!   is recorded as a gap, words the recogniser wrote that no segment holds
//!   ([`ValidatedChunk::with_dropped_loop`], read as untranscribed like the
//!   stretches of #359). A loop is never replaced by nothing that reads as
//!   complete: the crowd noise under it may hold real speech, and the gap
//!   says the run has no words for it. **The same holds beside the loop**
//!   (since `r0-v3`): where the first answer had unflagged words and the
//!   second has none, those words are lost too, so that stretch is part of the
//!   gap ([`ChunkLoops::stretches_lost_to`]).
//! - Otherwise the first answer stands, still flagged when it is read, and
//!   since `r0-v3` it gets a **second opinion**: one more decoding with the
//!   first setting, told to write nothing where the recogniser is very unsure.
//!   When that answer has no words over the flagged stretch
//!   ([`ChunkLoops::is_unheard_by`]), the flagged segments are dropped, every
//!   other segment of the first answer stays, and the stretch is a gap. Two
//!   signs have to agree, the repetition and the guarded decoding's silence,
//!   because each alone also happens over speech: a crowd does chant, and the
//!   guard drops real speech where only part of a chunk is speech, which is
//!   why it is never asked about a chunk without a loop.
//!
//! A loop therefore becomes a gap or stays flagged, and never becomes text a
//! reader is not warned about. A second answer that put new, unflagged words
//! over the loop is not kept: on RM03 such words were another language's
//! nonsense where English was spoken, and they read as complete (hosted run
//! 47605767769; the planner's ruling of 2026-12-06, ADR 0017 note).
//!
//! The rule is the reading rule itself, applied to the chunk's own segments in
//! provider order, so a chunk retried for a loop is a chunk whose loop a reader
//! would have been told about. A chunk the rule does not flag is decoded once,
//! exactly as before `r0-v2`.

use crate::{
    TimeRange, ValidatedChunk,
    search::flagged_in_order,
    spans::{Span, merged, overlaps_any, span, subtract, to_ranges},
};

use super::{AsrSegmentDraft, normalized_words};

/// Which answer of a retried chunk the run keeps (decoding profile `r0-v2`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LoopRetryVerdict {
    /// The first answer stands, its loop still flagged when it is read.
    KeepFirst,
    /// The second answer replaces the first and has no words over the stretch
    /// the first answer flagged: that stretch, and any other where only the
    /// first answer had words, is recorded as a gap
    /// ([`ChunkLoops::stretches_lost_to`], [`ValidatedChunk::with_dropped_loop`]).
    KeepRetryWithGap,
}

/// The suspected loops of one chunk answer, by the reading rule (#678).
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ChunkLoops {
    flagged_words: usize,
    flagged: Vec<Span>,
    /// Where the answer has words the rule does not flag.
    unflagged: Vec<Span>,
}

impl ChunkLoops {
    /// Applies the reading rule to `answer`'s segments, in provider order.
    #[must_use]
    pub fn of(answer: &ValidatedChunk) -> Self {
        let (words, flagged) = judged(answer);
        let mut loops = Self::default();
        let mut spans = Vec::new();
        let mut beside = Vec::new();
        for ((segment, segment_words), flagged) in
            answer.segments().iter().zip(&words).zip(&flagged)
        {
            if *flagged {
                loops.flagged_words = loops.flagged_words.saturating_add(segment_words.len());
                spans.push(span(segment.range()));
            } else if !segment_words.is_empty() {
                beside.push(span(segment.range()));
            }
        }
        loops.flagged = merged(spans);
        loops.unflagged = merged(beside);
        loops
    }

    /// Whether the answer holds a suspected loop, so that the chunk is decoded
    /// once more.
    #[must_use]
    pub fn calls_for_a_retry(&self) -> bool {
        self.flagged_words > 0
    }

    /// The words of the flagged segments, normalised as the merge compares
    /// them.
    #[must_use]
    pub const fn flagged_words(&self) -> usize {
        self.flagged_words
    }

    /// Which answer the run keeps, `self` being the first answer's loops and
    /// `retry` the second answer (the module lists the two rules).
    ///
    /// [`LoopRetryVerdict::KeepRetryWithGap`] when `retry` has no flagged word
    /// and no segment with words over the stretch the first answer flagged;
    /// otherwise [`LoopRetryVerdict::KeepFirst`].
    #[must_use]
    pub fn judge(&self, retry: &ValidatedChunk) -> LoopRetryVerdict {
        if !self.calls_for_a_retry() {
            return LoopRetryVerdict::KeepFirst;
        }
        let (words, flagged) = judged(retry);
        let mut flagged_words = 0_usize;
        let mut words_over_the_loop = false;
        for ((segment, segment_words), flagged) in retry.segments().iter().zip(&words).zip(&flagged)
        {
            if *flagged {
                flagged_words = flagged_words.saturating_add(segment_words.len());
            }
            if !segment_words.is_empty() && overlaps_any(&self.flagged, span(segment.range())) {
                words_over_the_loop = true;
            }
        }
        if flagged_words == 0 && !words_over_the_loop {
            LoopRetryVerdict::KeepRetryWithGap
        } else {
            LoopRetryVerdict::KeepFirst
        }
    }

    /// The gap that `retry`, kept in place of the first answer
    /// ([`LoopRetryVerdict::KeepRetryWithGap`]), leaves behind, in start order
    /// and merged: the stretch the first answer flagged, and every stretch
    /// where the first answer had unflagged words and `retry` has none.
    ///
    /// The second kind was not reported under `r0-v2`: the chunk's window
    /// counted as transcribed there, so words the first answer had written
    /// beside its loop were gone and nothing said so.
    #[must_use]
    pub fn stretches_lost_to(&self, retry: &ValidatedChunk) -> Vec<TimeRange> {
        let (words, _) = judged(retry);
        let written = merged(
            retry
                .segments()
                .iter()
                .zip(&words)
                .filter(|(_, segment_words)| !segment_words.is_empty())
                .map(|(segment, _)| span(segment.range()))
                .collect(),
        );
        let mut lost = subtract(&self.unflagged, &written);
        lost.extend(self.flagged.iter().copied());
        to_ranges(&merged(lost))
    }

    /// Whether `guarded`, the first setting's decoding told to write nothing
    /// where the recogniser is very unsure (decoding profile `r0-v3`), has no
    /// words over the stretch this answer flagged, so that the flagged
    /// segments are dropped. False for an answer without a loop.
    ///
    /// Words the rules rejected count as words: where one may lie over the
    /// stretch ([`ValidatedChunk::unplaced`]), the recogniser did write there.
    #[must_use]
    pub fn is_unheard_by(&self, guarded: &ValidatedChunk) -> bool {
        if !self.calls_for_a_retry() {
            return false;
        }
        let (words, _) = judged(guarded);
        let written_over = guarded
            .segments()
            .iter()
            .zip(&words)
            .any(|(segment, words)| {
                !words.is_empty() && overlaps_any(&self.flagged, span(segment.range()))
            });
        let rejected_over = guarded
            .unplaced()
            .iter()
            .any(|stretch| overlaps_any(&self.flagged, span(*stretch)));
        !written_over && !rejected_over
    }

    /// The stretch the first answer flagged, in start order and merged: the
    /// time of its flagged segments. It is the gap when they are dropped from
    /// the first answer ([`Self::is_unheard_by`]).
    #[must_use]
    pub fn flagged_stretches(&self) -> Vec<TimeRange> {
        to_ranges(&self.flagged)
    }
}

/// `segments` without those the reading rule flags among them.
pub(super) fn without_flagged(segments: Vec<AsrSegmentDraft>) -> Vec<AsrSegmentDraft> {
    let (_, flagged) = judged_segments(&segments);
    segments
        .into_iter()
        .zip(flagged)
        .filter(|(_, flagged)| !flagged)
        .map(|(segment, _)| segment)
        .collect()
}

/// Each segment's normalised words and whether the reading rule flags it.
fn judged(answer: &ValidatedChunk) -> (Vec<Vec<String>>, Vec<bool>) {
    judged_segments(answer.segments())
}

fn judged_segments(segments: &[AsrSegmentDraft]) -> (Vec<Vec<String>>, Vec<bool>) {
    let words: Vec<Vec<String>> = segments
        .iter()
        .map(|segment| normalized_words(segment.text().text()))
        .collect();
    let as_recognised: Vec<Option<Vec<String>>> = words.iter().cloned().map(Some).collect();
    let flagged = flagged_in_order(&as_recognised);
    (words, flagged)
}
