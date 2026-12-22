//! Search over on-screen text (OCR, ADR 0030).
//!
//! The same query rules as the transcript's apply to every line read off a
//! frame. A label on screen is usually read on many frames in a row, so hits
//! are *occurrences*: the same words at the same place on consecutive read
//! frames are one hit, which names its first frame and says until when, and on
//! how many frames, the text stayed. Hits rank by tier, then by the time they
//! first appear, then by reading order on that frame.

use crate::{
    FrameRef, MediaTime, PageLimit, ScreenTextFrame, ScreenTextIndex, ScreenTextLine,
    ScreenTextOutcome, TextRegion, TimeRange,
};

use super::{Matcher, SearchMatch, SearchPosition, SearchQuery, normalise_search_text};

/// One run of a matching line over consecutive read frames.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ScreenTextOccurrence<'a> {
    /// The first frame the text was read on.
    pub first: &'a ScreenTextFrame,
    /// The line as read on that frame.
    pub line: &'a ScreenTextLine,
    /// The frame whose pixels the line's text was recognised on: the first
    /// frame, or another one when its reading was reused.
    pub read_on: &'a FrameRef,
    /// The time of the last consecutive read frame that held the same text there.
    pub last_time: MediaTime,
    /// How many consecutive read frames held it.
    pub frames: u32,
    /// On how many of those the line only looked the same, so that its text there
    /// may have changed ([`crate::LineOrigin::Similar`]).
    pub frames_similar: u32,
    /// The tier it matched in.
    pub tier: SearchMatch,
    /// Its 1-based rank within its tier.
    pub ordinal: u32,
}

impl ScreenTextOccurrence<'_> {
    /// The hit's rank position, as a cursor records it.
    #[must_use]
    pub const fn position(&self) -> SearchPosition {
        SearchPosition::new(self.tier, self.ordinal)
    }
}

/// One bounded page of screen-text hits.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ScreenTextSlice<'a> {
    /// Hits in rank order.
    pub hits: Vec<ScreenTextOccurrence<'a>>,
    /// Whether a further hit ranks after the last one.
    pub has_more: bool,
}

struct Open<'a> {
    first: &'a ScreenTextFrame,
    line: &'a ScreenTextLine,
    words: Vec<String>,
    region: TextRegion,
    last_time: MediaTime,
    frames: u32,
    frames_similar: u32,
    tier: SearchMatch,
}

/// Returns at most `limit` occurrences of `query` in `index`, after `after`.
///
/// With a `window`, only frames whose time lies in it are searched. Failed
/// frames hold no text and do not break a run.
#[must_use]
pub fn search_screen_text<'a>(
    index: &'a ScreenTextIndex,
    query: &SearchQuery,
    window: Option<TimeRange>,
    after: Option<SearchPosition>,
    limit: PageLimit,
) -> ScreenTextSlice<'a> {
    let limit = usize::from(limit.get());
    let mut hits: Vec<ScreenTextOccurrence<'a>> = screen_text_occurrences(index, query, window)
        .into_iter()
        .filter(|hit| after.is_none_or(|after| hit.position() > after))
        .take(limit.saturating_add(1))
        .collect();
    let has_more = hits.len() > limit;
    hits.truncate(limit);
    ScreenTextSlice { hits, has_more }
}

/// Every occurrence of `query` in `index` (in `window`), in rank order. The
/// index's own bounds bound the work: at most 200,000 lines are classified.
///
/// A line can only continue a run that the previous read frame extended or
/// began, so only those runs (at most one frame's lines) are compared with it.
/// Comparing every run ever opened, or marking each of them on every frame,
/// would cost the frames times the runs: hundreds of millions of steps at the
/// index's bounds, which a broad part-word query reaches easily.
///
/// A run keeps the tier of its first line. Lines join a run by their canonical
/// words, so two lines that differ only in written form (`ten` and `10`, `1.50`
/// and `1.5`) can join one run while matching in different part-word tiers;
/// the run then reports the first line's tier. This is rare, and the run's
/// text is the first line's, so the tier still describes the text shown.
#[must_use]
pub fn screen_text_occurrences<'a>(
    index: &'a ScreenTextIndex,
    query: &SearchQuery,
    window: Option<TimeRange>,
) -> Vec<ScreenTextOccurrence<'a>> {
    let mut matcher = Matcher::new(query);
    let mut runs: Vec<Open<'a>> = Vec::new();
    // The runs the previous read frame extended or began, by ascending index,
    // and whether this frame has already extended each; then this frame's.
    let mut previous: Vec<usize> = Vec::new();
    let mut taken: Vec<bool> = Vec::new();
    let mut current: Vec<usize> = Vec::new();
    let read_frames = index
        .frames()
        .iter()
        .filter(|frame| {
            window.is_none_or(|window| {
                window.start() <= frame.frame.time && frame.frame.time < window.end()
            })
        })
        .filter(|frame| matches!(frame.outcome, ScreenTextOutcome::Read { .. }));
    for frame in read_frames {
        taken.clear();
        taken.resize(previous.len(), false);
        current.clear();
        for line in frame.lines() {
            let Some(tier) = matcher.classify(line.text.as_str()) else {
                continue;
            };
            let words = normalise_search_text(line.text.as_str());
            let similar = u32::from(line.origin.is_similar());
            // The lowest-indexed run that can continue, as before this was
            // bounded: `previous` is in ascending order.
            let continuing = previous.iter().zip(&taken).position(|(&at, &done)| {
                !done
                    && runs
                        .get(at)
                        .is_some_and(|run| run.words == words && run.region.same_place(line.region))
            });
            let extended = continuing.and_then(|slot| {
                let at = *previous.get(slot)?;
                let run = runs.get_mut(at)?;
                run.last_time = frame.frame.time;
                run.region = line.region;
                run.frames = run.frames.saturating_add(1);
                run.frames_similar = run.frames_similar.saturating_add(similar);
                if let Some(mark) = taken.get_mut(slot) {
                    *mark = true;
                }
                Some(at)
            });
            if let Some(at) = extended {
                current.push(at);
            } else {
                current.push(runs.len());
                runs.push(Open {
                    first: frame,
                    line,
                    words,
                    region: line.region,
                    last_time: frame.frame.time,
                    frames: 1,
                    frames_similar: similar,
                    tier,
                });
            }
        }
        current.sort_unstable();
        std::mem::swap(&mut previous, &mut current);
    }
    let mut ranked: Vec<ScreenTextOccurrence<'a>> = Vec::new();
    for tier in SearchMatch::ALL {
        let mut ordinal = 0_u32;
        for run in runs.iter().filter(|run| run.tier == tier) {
            ordinal = ordinal.saturating_add(1);
            ranked.push(ScreenTextOccurrence {
                first: run.first,
                line: run.line,
                read_on: index.read_on(run.first, run.line),
                last_time: run.last_time,
                frames: run.frames,
                frames_similar: run.frames_similar,
                tier,
                ordinal,
            });
        }
    }
    ranked
}
