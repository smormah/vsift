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
//! **The second answer is kept only when it is better on both counts:** it has
//! fewer flagged words, and it puts words that are not flagged over the stretch
//! the first answer flagged. Otherwise the first answer stands, still flagged
//! when it is read. A loop may be replaced by text, never by nothing: an
//! answer that only dropped the loop would read as complete coverage of a
//! stretch of crowd noise that may hold real speech, and no gap would say so.
//!
//! The rule is the reading rule itself, applied to the chunk's own segments in
//! provider order, so a chunk retried for a loop is a chunk whose loop a reader
//! would have been told about. A chunk the rule does not flag is decoded once,
//! exactly as before `r0-v2`.

use crate::{
    ValidatedChunk,
    search::flagged_in_order,
    spans::{Span, merged, overlaps_any, span},
};

use super::normalized_words;

/// Which answer of a retried chunk the run keeps (decoding profile `r0-v2`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LoopRetryVerdict {
    /// The first answer stands, its loop still flagged when it is read.
    KeepFirst,
    /// The second answer replaces the first.
    KeepRetry,
}

/// The suspected loops of one chunk answer, by the reading rule (#678).
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ChunkLoops {
    flagged_words: usize,
    flagged: Vec<Span>,
}

impl ChunkLoops {
    /// Applies the reading rule to `answer`'s segments, in provider order.
    #[must_use]
    pub fn of(answer: &ValidatedChunk) -> Self {
        let (words, flagged) = judged(answer);
        let mut loops = Self::default();
        let mut spans = Vec::new();
        for ((segment, segment_words), _) in answer
            .segments()
            .iter()
            .zip(&words)
            .zip(&flagged)
            .filter(|(_, flagged)| **flagged)
        {
            loops.flagged_words = loops.flagged_words.saturating_add(segment_words.len());
            spans.push(span(segment.range()));
        }
        loops.flagged = merged(spans);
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
    /// `retry` the second answer.
    ///
    /// [`LoopRetryVerdict::KeepRetry`] only when `retry` has fewer flagged
    /// words **and** at least one segment that is not flagged, has words, and
    /// overlaps the stretch the first answer flagged (the module says why).
    #[must_use]
    pub fn judge(&self, retry: &ValidatedChunk) -> LoopRetryVerdict {
        if !self.calls_for_a_retry() {
            return LoopRetryVerdict::KeepFirst;
        }
        let (words, flagged) = judged(retry);
        let flagged_words: usize = words
            .iter()
            .zip(&flagged)
            .filter(|(_, flagged)| **flagged)
            .map(|(segment_words, _)| segment_words.len())
            .sum();
        let text_over_the_loop = retry.segments().iter().zip(&words).zip(&flagged).any(
            |((segment, segment_words), flagged)| {
                !flagged
                    && !segment_words.is_empty()
                    && overlaps_any(&self.flagged, span(segment.range()))
            },
        );
        if flagged_words < self.flagged_words && text_over_the_loop {
            LoopRetryVerdict::KeepRetry
        } else {
            LoopRetryVerdict::KeepFirst
        }
    }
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
