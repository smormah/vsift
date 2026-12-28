//! One more decoding of a chunk whose first answer holds a recogniser loop
//! (decoding profile `r0-v2`, #678).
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
//!   (story Q25): where the first answer had unflagged words and the second
//!   has none, those words are lost too, so that time is part of the gap
//!   ([`ChunkLoops::stretches_lost_to`]). If any part of the gap cannot be
//!   recorded, the first answer stands instead.
//! - Otherwise the first answer stands, still flagged when it is read.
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

use super::normalized_words;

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
    /// `0.4.1-rc.1` recorded only the first kind: the chunk's window counted
    /// as transcribed beside the loop, so words the first answer had written
    /// there were gone and nothing said so (story Q25). It is judged by time,
    /// not by words: where `retry` wrote the same words with an earlier end,
    /// the difference is listed, which errs on the safe side.
    ///
    /// The second kind is cut to the chunk's window: a chunk's audio may reach a
    /// little outside it, where the chunk's coverage claims nothing and its
    /// neighbour's does. Uncut, such a sliver would be a stretch that cannot be
    /// recorded, and would bring a dropped loop back.
    #[must_use]
    pub fn stretches_lost_to(&self, retry: &ValidatedChunk) -> Vec<TimeRange> {
        let mut lost = only_in_the_first(&self.unflagged, retry);
        lost.extend(self.flagged.iter().copied());
        to_ranges(&merged(lost))
    }
}

/// Where `answer` has words, merged.
pub(super) fn spoken_spans(answer: &ValidatedChunk) -> Vec<Span> {
    merged(
        answer
            .segments()
            .iter()
            .filter(|segment| !normalized_words(segment.text().text()).is_empty())
            .map(|segment| span(segment.range()))
            .collect(),
    )
}

/// The parts of `first`, a first answer's words, where `second` has none, cut
/// to the chunk's window ([`ChunkLoops::stretches_lost_to`] says why).
pub(super) fn only_in_the_first(first: &[Span], second: &ValidatedChunk) -> Vec<Span> {
    let (from, until) = span(second.chunk.window());
    subtract(first, &spoken_spans(second))
        .into_iter()
        .map(|(start, end)| (start.max(from), end.min(until)))
        .collect()
}

/// Each segment's normalised words and whether the reading rule flags it.
fn judged(answer: &ValidatedChunk) -> (Vec<Vec<String>>, Vec<bool>) {
    let words: Vec<Vec<String>> = answer
        .segments()
        .iter()
        .map(|segment| normalized_words(segment.text().text()))
        .collect();
    let as_recognised: Vec<Option<Vec<String>>> = words.iter().cloned().map(Some).collect();
    let flagged = flagged_in_order(&as_recognised);
    (words, flagged)
}
