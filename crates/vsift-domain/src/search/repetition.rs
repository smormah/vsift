//! The reading rule for recogniser loops (#678, L-276): which segments of a
//! revision a reader is told to check against the audio.
//!
//! On noisy audio a speech recogniser can loop: it writes one sentence again
//! and again, a second apart, over crowd noise, or one word dozens of times
//! inside a segment. Each copy is an ordinary segment, final and citable, so a
//! reader cannot tell it from speech. The merge already recognises both shapes
//! (a segment that repeats the one before it, #485, and one that loops on its
//! own words, #539) and only stops them claiming time. This rule tells the
//! reader.
//!
//! **It flags; it never changes.** No segment is removed, shortened or altered,
//! and the flag is not a gap: the words are still read and still found. It
//! means "listen before quoting", not "this is false": a real chant ("four more
//! years" said ten times) is flagged too.
//!
//! **It runs when a transcript is read, and is never stored**, so a revision
//! written before the rule existed is read with it and nothing migrates. It is
//! part of [`crate::SearchCoverage::of`], so `transcript get`, `search` and the
//! library's transcript read cannot disagree.
//!
//! A segment is flagged when it is a **local-recognition** segment and
//!
//! - **(a)** it is one of at least [`MIN_REPEATED_SEGMENTS`] consecutive
//!   segments of the revision, in start order, whose normalised words are the
//!   words of the run's first segment by the merge's repeat comparison (equal,
//!   or, from four words, one inner word different); or
//! - **(b)** it loops on its own words by the merge's rule (a unit of one to
//!   four words said at least eight times in a row, making up at least half the
//!   segment).
//!
//! A sentence said twice stays unflagged (the merge keeps it twice, and so does
//! a person who says it twice). A cue of a supplied transcript is never
//! flagged, because it is the person's own text, and it ends a run.

use std::collections::BTreeSet;

use crate::{
    SegmentOrigin, TranscriptRevision, TranscriptSegmentId,
    asr::{normalized_words, same_seam_words, words_loop},
    spans::{Span, merged, span},
};

/// Fewest consecutive segments with the same words that the rule calls a loop.
///
/// Why three. Two is the line a person crosses by saying a sentence twice, and
/// the merge keeps such a pair on purpose (#485). The loops measured on real
/// recordings are far above three (11 to 19 copies of each of five sentences in
/// one rally recording, A1's finding of 2026-12-05), so three leaves a wide
/// margin while keeping ordinary speech, where three identical recognised
/// sentences in a row are rare, out. Where it errs (a chant) the cost is a
/// reader asked to listen, never a word lost.
pub(crate) const MIN_REPEATED_SEGMENTS: usize = 3;

/// The segments of `revision` the rule flags: their identities, and their time
/// as merged spans in start order.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct SuspectedRepetition {
    pub(crate) segments: BTreeSet<TranscriptSegmentId>,
    pub(crate) spans: Vec<Span>,
}

/// Runs the rule over every segment of `revision`.
///
/// Every segment is looked at, whatever range is read, so a run that crosses
/// the edge of a read still flags the copies inside it. The cost is one pass
/// that normalises each segment's words once: linear in the revision's words.
pub(crate) fn suspected_repetition(revision: &TranscriptRevision) -> SuspectedRepetition {
    let segments = revision.segments();
    // `None` for a supplied cue: never flagged, and it ends a run.
    let words: Vec<Option<Vec<String>>> = segments
        .iter()
        .map(|segment| match segment.origin() {
            SegmentOrigin::Asr { .. } => Some(normalized_words(segment.text().text())),
            SegmentOrigin::ImportedCue { .. } => None,
        })
        .collect();
    let flagged = flagged_in_order(&words);
    let mut suspected = SuspectedRepetition::default();
    let mut spans = Vec::new();
    for (segment, _) in segments
        .iter()
        .zip(&flagged)
        .filter(|(_, flagged)| **flagged)
    {
        suspected.segments.insert(segment.id().clone());
        spans.push(span(segment.range()));
    }
    suspected.spans = merged(spans);
    suspected
}

/// Which of `words` the rule flags, one answer for each: the words of each
/// local-recognition segment in start order, `None` for a supplied cue.
///
/// The one home of rules (a) and (b), so a revision that is read and a chunk
/// whose first answer is judged for a retry (decoding profile `r0-v2`,
/// [`crate::ChunkLoops`]) are judged alike.
pub(crate) fn flagged_in_order(words: &[Option<Vec<String>>]) -> Vec<bool> {
    let mut flagged: Vec<bool> = words
        .iter()
        .map(|segment_words| segment_words.as_deref().is_some_and(words_loop))
        .collect();
    let mut start = 0;
    while start < words.len() {
        let first = words[start]
            .as_deref()
            .filter(|first_words| !first_words.is_empty());
        let Some(first) = first else {
            start += 1;
            continue;
        };
        let end = start
            + 1
            + words[start + 1..]
                .iter()
                .take_while(|later| {
                    later
                        .as_deref()
                        .is_some_and(|later| same_seam_words(first, later))
                })
                .count();
        if end - start >= MIN_REPEATED_SEGMENTS {
            flagged[start..end].fill(true);
        }
        start = end;
    }
    flagged
}
