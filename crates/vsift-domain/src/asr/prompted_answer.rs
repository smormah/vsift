//! Which answer a chunk keeps in a run with the person's terms (ADR 0040, the
//! note of 2026-12-30; known limit L-328).
//!
//! The terms reach the recogniser as its prompt, and a prompted decoding can
//! leave out speech: on one public recording it dropped up to 21 s at the start
//! of a chunk, and the segment that followed claimed the time of the lost
//! words. So a chunk is recognised without the prompt first. That answer is the
//! **base**, and the prompted answer may only improve it: it takes the base's
//! place whole, or not at all, and only when it lost no speech and replaced
//! none.
//!
//! **Lost speech is judged by words, not by times**, because the times of a
//! prompted answer cover the loss. The question is whether the base's words are
//! still there, in order. A run of [`ANCHOR_WORDS`] or more words that both
//! answers have is an anchor; a shorter match is chance ("we", "you can").
//! The prompted answer passes when some choice of anchors, in the same order in
//! both answers, leaves at most [`MOST_WORDS_WITHOUT_AN_ANCHOR`] of the base's
//! words before the first, between any two, and after the last. **It needs at
//! least one anchor:** an answer that shares no speech with the base never takes
//! its place, however short the base is. Short, quiet chunks are where a prompt
//! is likeliest to bring words that nobody said.
//!
//! **It may not claim new time at a seam.** Where two chunks overlap, the merge
//! ([`crate::merge_chunks`]) lets the segment that claims a time keep it,
//! whatever its words. A prompted answer often writes the same words in fewer,
//! longer segments; one that now ran on into the overlap would push out words
//! that only the neighbour wrote, and neither chunk would lack a word. So in an
//! overlap it may claim at most [`SEAM_COVERAGE_TOLERANCE_MICROS`] in a row that
//! the base does not. The overlaps follow from the chunk and the source alone,
//! not from the run, because a run can take a chunk that another run answered.
//!
//! What the prompted answer has between two anchors does not matter. A count of
//! the difference would let one sentence stand in place of another of the same
//! length, which happened. The price is that a chunk whose words the terms
//! respell at length keeps the base and loses the help of the terms: the safe
//! side.

use crate::{
    TimeRange, ValidatedChunk,
    spans::{Span, SpanSet, merged, span},
};

use super::{
    ChunkLoops, SEAM_COVERAGE_TOLERANCE_MICROS,
    language::{LETTERS_PER_UNSPACED_WORD, is_unspaced},
    normalized_words,
};

/// Fewest consecutive words that both answers must have for the match to count
/// as the same speech.
///
/// Why 3. Pairs such as "you can" turn up in unrelated sentences; the shorter
/// the run, the likelier it splits a real loss into parts too small to refuse.
pub const ANCHOR_WORDS: usize = 3;

/// Most of the base's words in a row that a prompted answer may lack.
///
/// Why 7. A name respelt from the terms, with a word or two around it, stays
/// under it, and the smallest loss on record that a reader would miss (nine
/// words, RM03 at 6:45) is over it.
pub const MOST_WORDS_WITHOUT_AN_ANCHOR: usize = 7;

/// Most words of an answer that are compared; a longer one keeps the base.
///
/// Half a minute of fast speech is under 200 words. The comparison takes a step
/// for every pair of words, so this bounds it at about a million.
pub const MAX_COMPARED_WORDS: usize = 1_024;

/// What one word weighs: a letter of a script written without spaces weighs
/// one, so that [`LETTERS_PER_UNSPACED_WORD`] of them count as a word. Such a
/// chunk is a handful of "words" between white space, and a loss of all of them
/// would otherwise pass.
const WORD: usize = LETTERS_PER_UNSPACED_WORD;

/// A word, or a letter of a script written without spaces.
struct Unit {
    text: String,
    weight: usize,
}

impl ValidatedChunk {
    /// Whether this answer, given without the prompt, can be improved by a
    /// prompted one, so that the chunk is worth decoding again.
    ///
    /// It cannot when it has no words: words that only the prompt brings are
    /// more likely invented than heard. Nor when its words are too few for one
    /// anchor ([`ANCHOR_WORDS`]), because then no prompted answer could take its
    /// place. Nor when it holds a suspected loop or a
    /// recorded gap ([`Self::unplaced`]): a prompted answer in its place would
    /// hide what a reader is told about this one.
    #[must_use]
    pub fn can_be_improved_by_a_prompt(&self) -> bool {
        self.unplaced().is_empty()
            && !ChunkLoops::of(self).calls_for_a_retry()
            && units(self).iter().map(|unit| unit.weight).sum::<usize>() >= ANCHOR_WORDS * WORD
    }

    /// This prompted answer in place of `base`, the chunk's answer without the
    /// prompt; `None` when the base must stand. The module says when.
    ///
    /// `source` is the whole recording and `overlap_us` the time two chunks
    /// share: every edge of the chunk that is not an edge of the recording has
    /// a neighbour, in this run or in the text the run is spliced into.
    #[must_use]
    pub fn prompted_in_place_of(
        self,
        base: &Self,
        source: TimeRange,
        overlap_us: u64,
    ) -> Option<Self> {
        let overlaps = overlaps_with_neighbours(self.chunk.window(), source, overlap_us);
        let improves = base.can_be_improved_by_a_prompt()
            && self.language() == base.language()
            && !ChunkLoops::of(&self).calls_for_a_retry()
            && !claims_new_time(&self, base, &overlaps)
            && holds_the_words_of(&units(&self), &units(base));
        improves.then_some(self)
    }
}

/// The parts of `window` that a neighbouring chunk hears too.
fn overlaps_with_neighbours(window: TimeRange, source: TimeRange, overlap_us: u64) -> Vec<Span> {
    let ((start, end), (first, last)) = (span(window), span(source));
    let before = (start > first).then(|| (start, end.min(start.saturating_add(overlap_us))));
    let after = (end < last).then(|| (start.max(end.saturating_sub(overlap_us)), end));
    before.into_iter().chain(after).collect()
}

/// Whether `prompted` claims, inside one of `overlaps`, a stretch longer than
/// the merge's own tolerance that `base` does not claim.
fn claims_new_time(prompted: &ValidatedChunk, base: &ValidatedChunk, overlaps: &[Span]) -> bool {
    let mut claimed = SpanSet::default();
    for segment in base.segments() {
        claimed.insert(span(segment.range()));
    }
    let claims = merged(
        prompted
            .segments()
            .iter()
            .map(|segment| span(segment.range()))
            .collect(),
    );
    overlaps.iter().any(|&(from, until)| {
        claims
            .iter()
            .map(|&(start, end)| (start.max(from), end.min(until)))
            .filter(|(start, end)| start < end)
            .flat_map(|claim| claimed.gaps_within(claim))
            .any(|(start, end)| end - start > SEAM_COVERAGE_TOLERANCE_MICROS)
    })
}

/// The words of `answer`, in provider order.
fn units(answer: &ValidatedChunk) -> Vec<Unit> {
    let mut units = Vec::new();
    for segment in answer.segments() {
        for word in normalized_words(segment.text().text()) {
            let mut spaced = String::new();
            for letter in word.chars() {
                if is_unspaced(letter) {
                    push_word(&mut units, &mut spaced);
                    units.push(Unit {
                        text: letter.to_string(),
                        weight: 1,
                    });
                } else {
                    spaced.push(letter);
                }
            }
            push_word(&mut units, &mut spaced);
        }
    }
    units
}

fn push_word(units: &mut Vec<Unit>, word: &mut String) {
    if !word.is_empty() {
        units.push(Unit {
            text: std::mem::take(word),
            weight: WORD,
        });
    }
}

/// Whether `prompted` still has the words of `base`, by the module's rule.
///
/// It goes through the base's words once. For each it keeps the anchor in
/// progress at every word of `prompted`, and the earliest word of `prompted` at
/// which an anchor can have ended there: ending earlier never rules out an
/// anchor that ending later allows, so one number is enough. The answer is
/// exact and the same every time, for `base` times `prompted` steps and memory
/// for one row.
fn holds_the_words_of(prompted: &[Unit], base: &[Unit]) -> bool {
    if prompted.len() > MAX_COMPARED_WORDS || base.len() > MAX_COMPARED_WORDS {
        return false;
    }
    let most_without = MOST_WORDS_WITHOUT_AN_ANCHOR * WORD;
    // The weight of the base's words before each position.
    let mut before = vec![0_usize];
    for unit in base {
        before.push(before.last().copied().unwrap_or(0) + unit.weight);
    }
    // Where in `prompted` an anchor can end that ends at each position of the
    // base; the start of the chunk counts as one.
    let mut ends: Vec<Option<usize>> = vec![Some(0)];
    let within_reach = |ends: &[Option<usize>], at: usize| {
        (0..=at)
            .rev()
            .take_while(|&end| before[at] - before[end] <= most_without)
            .filter_map(|end| ends[end])
            .min()
    };
    // The weight of the anchor in progress after each word of `prompted`.
    let mut anchors = vec![0_usize; prompted.len() + 1];
    for (at, unit) in base.iter().enumerate() {
        let may_start_from = within_reach(&ends, at);
        let mut extended = vec![0_usize; prompted.len() + 1];
        let mut end = None;
        for (other, candidate) in prompted.iter().enumerate() {
            if candidate.text != unit.text {
                continue;
            }
            let weight = if anchors[other] > 0 {
                anchors[other] + unit.weight
            } else if may_start_from.is_some_and(|start| other >= start) {
                unit.weight
            } else {
                continue;
            };
            extended[other + 1] = weight;
            if weight >= ANCHOR_WORDS * WORD {
                end = end.or(Some(other + 1));
            }
        }
        ends.push(end);
        anchors = extended;
    }
    // The last anchor must be one: the start of the chunk does not count here.
    ends[0] = None;
    within_reach(&ends, base.len()).is_some()
}
