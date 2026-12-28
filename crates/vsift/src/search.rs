//! Bounded literal search of a session's transcript.

use vsift_application::{
    ScreenTextPageRequest, SearchPageRequest, SpeakerFilter, page_screen_text,
    page_search_by_speaker, screen_text_plan_coverage,
};
use vsift_contract::{ScreenTextUnavailable, UnreadableIndex, UnreadableReason};
use vsift_domain::{
    CursorError, FrameRef, MediaTime, PageLimit, ScreenTextCoverage, ScreenTextIndex,
    ScreenTextLine, ScreenTextOccurrence, SearchCoverage, SearchMatch, SearchMatchCounts,
    SearchQuery, SessionId, SpeakerRecord, SpeakerTag, TimeRange, TranscriptRevision,
    TranscriptRevisionId, TranscriptSegment, VisualCandidateId, VisualIndex,
    screen_text_occurrences,
};
use vsift_infrastructure::FilesystemSessionStore;

use crate::{
    engine::Engine,
    error::{EngineError, SessionRootError},
    screen_text::OcrError,
    sessions::SessionSnapshot,
};

const MICROS_PER_SECOND: u64 = 1_000_000;

/// A half-open source range to restrict a search to, in microseconds.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SearchRange {
    /// Inclusive start.
    pub from_micros: u64,
    /// Exclusive end.
    pub to_micros: u64,
}

/// A bounded literal search of one session's transcript.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SearchRequest {
    /// Session whose transcript is searched.
    pub session: SessionId,
    /// Literal query text, at most 256 bytes; it is normalised, never
    /// interpreted as a pattern.
    pub query: String,
    /// Revision to search; `None` searches the newest.
    pub revision: Option<TranscriptRevisionId>,
    /// Only segments intersecting this range are searched; `None` searches
    /// the whole revision.
    pub range: Option<SearchRange>,
    /// Page size from 1 to 100; `None` selects the default of 20.
    pub limit: Option<u16>,
    /// Opaque continuation token from the previous page of the same search.
    pub cursor: Option<String>,
    /// A `since` token of an earlier answer (ADR 0033): search only what the
    /// revision it follows published after it, in start order.
    pub since: Option<String>,
    /// Only segments of this speaker are searched (ADR 0031): a label such as `S2`,
    /// or a name the user verified for one. `None` searches every segment.
    pub speaker: Option<String>,
}

/// One segment that matched, and how.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SearchResultHit {
    segment: TranscriptSegment,
    tier: SearchMatch,
}

impl SearchResultHit {
    /// The matching segment, exactly as `transcript get` returns it.
    #[must_use]
    pub const fn segment(&self) -> &TranscriptSegment {
        &self.segment
    }

    /// Whether it matched as a phrase or by all terms.
    #[must_use]
    pub const fn tier(&self) -> SearchMatch {
        self.tier
    }
}

/// One occurrence of the query in on-screen text (ADR 0030): a line read on one
/// or more consecutive read frames, cited by its first frame.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ScreenTextResultHit {
    line: ScreenTextLine,
    frame: FrameRef,
    read_on: FrameRef,
    candidates: Vec<VisualCandidateId>,
    last_time: MediaTime,
    frames: u32,
    frames_similar: u32,
    tier: SearchMatch,
}

impl ScreenTextResultHit {
    /// The line as read on the first frame.
    #[must_use]
    pub const fn line(&self) -> &ScreenTextLine {
        &self.line
    }

    /// The first frame the text was read on.
    #[must_use]
    pub const fn frame(&self) -> &FrameRef {
        &self.frame
    }

    /// The frame whose pixels the line's text was recognised on: [`Self::frame`],
    /// or another one, earlier or later, when its reading was reused.
    #[must_use]
    pub const fn read_on(&self) -> &FrameRef {
        &self.read_on
    }

    /// The visual candidates whose representative frame that is.
    #[must_use]
    pub fn candidates(&self) -> &[VisualCandidateId] {
        &self.candidates
    }

    /// The last consecutive read frame's time that held the same text there.
    #[must_use]
    pub const fn last_time(&self) -> MediaTime {
        self.last_time
    }

    /// How many consecutive read frames held it.
    #[must_use]
    pub const fn frames(&self) -> u32 {
        self.frames
    }

    /// On how many of those the line only looked the same, so that its text there
    /// may have changed.
    #[must_use]
    pub const fn frames_similar(&self) -> u32 {
        self.frames_similar
    }

    /// The tier it matched in.
    #[must_use]
    pub const fn tier(&self) -> SearchMatch {
        self.tier
    }
}

/// The on-screen text part of a search: hits and how much of the range was read.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ScreenTextSearch {
    index: Option<ScreenTextIndex>,
    hits: Vec<ScreenTextResultHit>,
    total_hits: usize,
    total_hits_by_match: SearchMatchCounts,
    coverage: ScreenTextCoverage,
    candidates_complete: bool,
    period_micros: Option<u64>,
    unavailable: Option<ScreenTextUnavailable>,
}

impl ScreenTextSearch {
    /// The part of a session `ocr` has not read: nothing about the screen is known.
    const fn not_run(unavailable: Option<ScreenTextUnavailable>) -> Self {
        Self {
            index: None,
            hits: Vec::new(),
            total_hits: 0,
            total_hits_by_match: SearchMatchCounts::none(),
            coverage: ScreenTextCoverage {
                planned: 0,
                read: 0,
                read_quickly: 0,
                failed: 0,
                unresolved: 0,
                pending: 0,
                awaiting_analysis: 0,
            },
            candidates_complete: false,
            period_micros: None,
            unavailable,
        }
    }

    /// The index that could not be read for this part, and why; `None` when
    /// both were read (or there was none). Only `search`'s member sets it.
    #[must_use]
    pub const fn unavailable(&self) -> Option<ScreenTextUnavailable> {
        self.unavailable
    }
    /// The index searched; `None` when `ocr` has not read this session.
    #[must_use]
    pub const fn index(&self) -> Option<&ScreenTextIndex> {
        self.index.as_ref()
    }

    /// Hits in rank order, at most the page size.
    #[must_use]
    pub fn hits(&self) -> &[ScreenTextResultHit] {
        &self.hits
    }

    /// How many hits there are in all; more than [`Self::hits`] when the page cut them.
    #[must_use]
    pub const fn total_hits(&self) -> usize {
        self.total_hits
    }

    /// [`Self::total_hits`] by the tier each hit matched in, so a reader can
    /// count the whole-word hits apart from those found inside longer words.
    #[must_use]
    pub const fn total_hits_by_match(&self) -> SearchMatchCounts {
        self.total_hits_by_match
    }

    /// How much of the searched range's plan (its candidates and one frame a
    /// period) the index has read.
    #[must_use]
    pub const fn coverage(&self) -> ScreenTextCoverage {
        self.coverage
    }

    /// Whether every visual window of the range is analysed, so the plan holds
    /// all of its candidates.
    #[must_use]
    pub const fn candidates_complete(&self) -> bool {
        self.candidates_complete
    }

    /// The period of the index's latest plan.
    #[must_use]
    pub const fn period_micros(&self) -> Option<u64> {
        self.period_micros
    }
}

/// One bounded page of search results.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SearchResults {
    session: SessionSnapshot,
    revision: TranscriptRevision,
    query: SearchQuery,
    range: Option<TimeRange>,
    hits: Vec<SearchResultHit>,
    next_cursor: Option<String>,
    coverage: SearchCoverage,
    screen_text: Option<ScreenTextSearch>,
    growth: crate::growth::ReadGrowth,
    speakers: Option<SpeakerRecord>,
    speaker_filter: Option<SpeakerTag>,
}

impl SearchResults {
    /// The on-screen text part (ADR 0030) of a first page; `None` on a page a
    /// transcript cursor continues, whose first page already held it.
    #[must_use]
    pub const fn screen_text(&self) -> Option<&ScreenTextSearch> {
        self.screen_text.as_ref()
    }

    /// The revision's newest speaker record, with every label derived (ADR 0031);
    /// `None` when the revision has no speaker labels.
    #[must_use]
    pub const fn speakers(&self) -> Option<&SpeakerRecord> {
        self.speakers.as_ref()
    }

    /// The speaker label the search was filtered by, if any.
    #[must_use]
    pub const fn speaker_filter(&self) -> Option<SpeakerTag> {
        self.speaker_filter
    }

    /// Session state observed when the search ran.
    #[must_use]
    pub const fn session(&self) -> &SessionSnapshot {
        &self.session
    }

    /// The revision that was searched.
    #[must_use]
    pub const fn revision(&self) -> &TranscriptRevision {
        &self.revision
    }

    /// The query as it was normalised.
    #[must_use]
    pub const fn query(&self) -> &SearchQuery {
        &self.query
    }

    /// The requested range, if the search was restricted to one.
    #[must_use]
    pub const fn range(&self) -> Option<TimeRange> {
        self.range
    }

    /// Hits in rank order: phrase before all-terms, then by start.
    #[must_use]
    pub fn hits(&self) -> &[SearchResultHit] {
        &self.hits
    }

    /// Opaque token for the next page, absent on the last page.
    #[must_use]
    pub fn next_cursor(&self) -> Option<&str> {
        self.next_cursor.as_deref()
    }

    /// What the searched range's transcript covers, and what it does not.
    #[must_use]
    pub const fn coverage(&self) -> &SearchCoverage {
        &self.coverage
    }

    /// What the search of a growing transcript adds (ADR 0033).
    #[must_use]
    pub const fn growth(&self) -> &crate::growth::ReadGrowth {
        &self.growth
    }
}

impl Engine {
    /// Searches a session's newest transcript revision, or the revision
    /// `request.revision` names, for a literal query.
    ///
    /// The query is validated before anything is read, then matched against
    /// every segment of the revision (or those intersecting `request.range`)
    /// and ranked (ADR 0018). Search is computed from the immutable revision on
    /// each call; it never runs a provider and writes nothing. The result
    /// states which parts of the searched range no transcript covers, because
    /// words said there cannot be found.
    ///
    /// # Errors
    ///
    /// Fails for a rejected query, an invalid range, page size or cursor, a
    /// missing root or session, a closed or expired session, a session without
    /// a transcript, a revision the session does not hold, or a stored record
    /// that fails its integrity checks.
    pub fn search(&self, request: SearchRequest) -> Result<SearchResults, EngineError> {
        let query = SearchQuery::parse(&request.query).map_err(EngineError::SearchQueryRejected)?;
        let range = request
            .range
            .map(|range| {
                TimeRange::new(
                    MediaTime::from_micros(range.from_micros),
                    MediaTime::from_micros(range.to_micros),
                )
            })
            .transpose()
            .map_err(|_| EngineError::InvalidTimeRange)?;
        let limit = request
            .limit
            .map_or(Ok(PageLimit::DEFAULT), PageLimit::new)
            .map_err(|_| EngineError::InvalidPageLimit)?;
        let (store, now) = self.existing_store()?;
        let store = store.ok_or(EngineError::SessionRoot(SessionRootError::Missing))?;
        let first_page = request.cursor.is_none();
        if let Some(since) = &request.since {
            return search_since(&store, &request, query, range, limit, since, now);
        }
        let (revision, status) = match &request.revision {
            None => store
                .read_transcript(&request.session, now)?
                .ok_or_else(|| self.no_transcript_error(&request.session))?,
            Some(revision) => store
                .read_transcript_revision(&request.session, revision, now)?
                .ok_or(EngineError::TranscriptRevisionNotFound)?,
        };
        let expires_at = status
            .lifetime()
            .expires_at_unix_seconds()
            .saturating_mul(MICROS_PER_SECOND);
        let speakers = crate::speakers::newest_record(&store, &request.session, &revision, now)?;
        let speaker_filter = match &request.speaker {
            None => None,
            Some(wanted) => Some(crate::speakers::resolve_speaker(speakers.as_ref(), wanted)?),
        };
        let page = page_search_by_speaker(
            &request.session,
            &revision,
            &SearchPageRequest {
                query: query.clone(),
                range,
                limit,
                cursor: request.cursor,
            },
            speakers
                .as_ref()
                .zip(speaker_filter)
                .map(|(record, tag)| SpeakerFilter { record, tag }),
            expires_at,
            now.saturating_mul(MICROS_PER_SECOND),
        )
        .map_err(EngineError::TranscriptQuery)?;
        let hits = page
            .hits
            .iter()
            .map(|hit| SearchResultHit {
                segment: hit.segment().clone(),
                tier: hit.tier(),
            })
            .collect();
        let next_cursor = page.next_cursor.map(|cursor| cursor.encode());
        let coverage = page.coverage;
        let screen_text = if first_page {
            Some(search_screen_text_part(
                &store,
                &request.session,
                &query,
                range,
                limit,
                now,
            ))
        } else {
            None
        };
        let growth = crate::growth::read_growth(
            &store,
            &request.session,
            &revision,
            &coverage,
            crate::growth::ReadEnd::of_page(next_cursor.as_ref()),
            expires_at,
            now,
        )?;
        Ok(SearchResults {
            session: SessionSnapshot::observe(&status, now),
            revision,
            query,
            range,
            hits,
            next_cursor,
            coverage,
            screen_text,
            growth,
            speakers,
            speaker_filter,
        })
    }
}

/// The on-screen text part of a first page: hits of the session's newest
/// screen-text index, and the coverage of the range's plan, from the indexes as
/// they are (no tool runs and nothing is written).
///
/// It never fails the search (ADR 0030 decision 10, RV-2 finding 2): an index
/// that cannot be read is named in the part, with why, and the transcript's
/// page is returned as it would be without OCR. The screen-text index is read
/// first, and the visual index only when there is one to plan coverage for, so
/// a session `ocr` never read costs no visual-index read.
fn search_screen_text_part(
    store: &FilesystemSessionStore,
    session: &SessionId,
    query: &SearchQuery,
    range: Option<TimeRange>,
    limit: PageLimit,
    now: u64,
) -> ScreenTextSearch {
    let index = match store.read_screen_text_index(session, now) {
        Ok((index, _)) => index,
        Err(error) => {
            return ScreenTextSearch::not_run(Some(ScreenTextUnavailable {
                index: UnreadableIndex::ScreenText,
                reason: UnreadableReason::of(&error),
            }));
        }
    };
    let Some(index) = index else {
        return ScreenTextSearch::not_run(None);
    };
    let (visual, unavailable) = match store.read_visual_index(session, now) {
        Ok(visual) => (visual.map(|(visual, _)| visual), None),
        Err(error) => (
            None,
            Some(ScreenTextUnavailable {
                index: UnreadableIndex::Visual,
                reason: UnreadableReason::of(&error),
            }),
        ),
    };
    let occurrences = screen_text_occurrences(&index, query, range);
    let total_hits = occurrences.len();
    let total_hits_by_match = SearchMatchCounts::of(occurrences.iter().map(|hit| hit.tier));
    let hits = occurrences
        .iter()
        .take(usize::from(limit.get()))
        .map(result_hit)
        .collect();
    // Without a usable visual index nothing is planned and the candidates are
    // not known: the part is partial, never complete.
    let (coverage, candidates_complete) = plan_coverage(visual.as_ref(), &index, range)
        .unwrap_or_else(|_| (ScreenTextCoverage::of(&[], Some(&index)), false));
    ScreenTextSearch {
        period_micros: Some(index.period_micros()),
        index: Some(index),
        hits,
        total_hits,
        total_hits_by_match,
        coverage,
        candidates_complete,
        unavailable,
    }
}

/// One occurrence as the engine's result hit.
fn result_hit(hit: &ScreenTextOccurrence<'_>) -> ScreenTextResultHit {
    ScreenTextResultHit {
        line: hit.line.clone(),
        frame: hit.first.frame,
        read_on: *hit.read_on,
        candidates: hit
            .first
            .targets
            .iter()
            .filter_map(|target| target.candidate.clone())
            .collect(),
        last_time: hit.last_time,
        frames: hit.frames,
        frames_similar: hit.frames_similar,
        tier: hit.tier,
    }
}

/// How much of the plan of `range` `index` has read
/// ([`screen_text_plan_coverage`]).
fn plan_coverage(
    visual: Option<&VisualIndex>,
    index: &ScreenTextIndex,
    range: Option<TimeRange>,
) -> Result<(ScreenTextCoverage, bool), EngineError> {
    screen_text_plan_coverage(visual, index, range).ok_or(EngineError::InvalidTimeRange)
}

/// A bounded literal search of one session's on-screen text (`ocr search`,
/// ADR 0030 decision 13): with or without a transcript.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ScreenTextSearchRequest {
    /// Session whose screen-text index is searched.
    pub session: SessionId,
    /// Literal query text, at most 256 bytes, normalised as `search` does.
    pub query: String,
    /// Only frames whose time lies in this range are searched; `None`, the whole index.
    pub range: Option<SearchRange>,
    /// Page size from 1 to 100; `None` selects the default of 20.
    pub limit: Option<u16>,
    /// Opaque continuation token from the previous page of the same search.
    pub cursor: Option<String>,
}

/// One bounded page of on-screen hits.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ScreenTextSearchResults {
    session: SessionSnapshot,
    query: SearchQuery,
    range: Option<TimeRange>,
    part: ScreenTextSearch,
    next_cursor: Option<String>,
}

impl ScreenTextSearchResults {
    /// Session state observed when the search ran.
    #[must_use]
    pub const fn session(&self) -> &SessionSnapshot {
        &self.session
    }

    /// The query as it was normalised.
    #[must_use]
    pub const fn query(&self) -> &SearchQuery {
        &self.query
    }

    /// The requested range, if the search was restricted to one.
    #[must_use]
    pub const fn range(&self) -> Option<TimeRange> {
        self.range
    }

    /// The page's hits, the total, the index and the coverage of the searched range.
    #[must_use]
    pub const fn screen_text(&self) -> &ScreenTextSearch {
        &self.part
    }

    /// Opaque token for the next page, absent on the last page.
    #[must_use]
    pub fn next_cursor(&self) -> Option<&str> {
        self.next_cursor.as_deref()
    }
}

impl Engine {
    /// Searches a session's screen-text index for a literal query and pages
    /// every occurrence (ADR 0030 decision 13).
    ///
    /// It needs no transcript. The query is validated before anything is
    /// read; the result is computed from the immutable index on each call, runs
    /// no tool and writes nothing, and states how much of the searched range's
    /// plan has been read, because text on an unread frame cannot be found. A
    /// session `ocr` has not read answers no hits and says so.
    ///
    /// # Errors
    ///
    /// Fails for a rejected query, an invalid range, page size or cursor (also
    /// a cursor once `ocr` has committed a new revision), a missing root or
    /// session, a closed or expired session, or a stored record that fails its
    /// integrity checks.
    pub fn search_screen_text(
        &self,
        request: ScreenTextSearchRequest,
    ) -> Result<ScreenTextSearchResults, EngineError> {
        let query = SearchQuery::parse(&request.query).map_err(EngineError::SearchQueryRejected)?;
        let range = request
            .range
            .map(|range| {
                TimeRange::new(
                    MediaTime::from_micros(range.from_micros),
                    MediaTime::from_micros(range.to_micros),
                )
            })
            .transpose()
            .map_err(|_| EngineError::InvalidTimeRange)?;
        let limit = request
            .limit
            .map_or(Ok(PageLimit::DEFAULT), PageLimit::new)
            .map_err(|_| EngineError::InvalidPageLimit)?;
        let (store, now) = self.existing_store()?;
        let store = store.ok_or(EngineError::SessionRoot(SessionRootError::Missing))?;
        let (index, status) = store.read_screen_text_index(&request.session, now)?;
        let session = SessionSnapshot::observe(&status, now);
        let Some(index) = index else {
            if request.cursor.is_some() {
                return Err(EngineError::Ocr(OcrError::Cursor(
                    CursorError::WrongGeneration,
                )));
            }
            return Ok(ScreenTextSearchResults {
                session,
                query,
                range,
                part: ScreenTextSearch::not_run(None),
                next_cursor: None,
            });
        };
        let expires_at = status
            .lifetime()
            .expires_at_unix_seconds()
            .saturating_mul(MICROS_PER_SECOND);
        let page = page_screen_text(
            &request.session,
            &index,
            &ScreenTextPageRequest {
                query: query.clone(),
                range,
                limit,
                cursor: request.cursor,
            },
            expires_at,
            now.saturating_mul(MICROS_PER_SECOND),
        )
        .map_err(|error| EngineError::Ocr(OcrError::Cursor(error)))?;
        let hits = page.hits.iter().map(result_hit).collect();
        let total_hits = page.total_hits;
        let total_hits_by_match = page.total_hits_by_match;
        let next_cursor = page.next_cursor.map(|cursor| cursor.encode());
        let visual = store
            .read_visual_index(&request.session, now)?
            .map(|(visual, _)| visual);
        let (coverage, candidates_complete) = plan_coverage(visual.as_ref(), &index, range)?;
        Ok(ScreenTextSearchResults {
            session,
            query,
            range,
            part: ScreenTextSearch {
                period_micros: Some(index.period_micros()),
                index: Some(index),
                hits,
                total_hits,
                total_hits_by_match,
                coverage,
                candidates_complete,
                unavailable: None,
            },
            next_cursor,
        })
    }
}

/// A `search --since` (ADR 0033): the hits among what the token's revision
/// published after it, in start order, at most `limit`.
fn search_since(
    store: &vsift_infrastructure::FilesystemSessionStore,
    request: &SearchRequest,
    query: SearchQuery,
    range: Option<TimeRange>,
    limit: PageLimit,
    since: &str,
    now: u64,
) -> Result<SearchResults, EngineError> {
    let (revision, status, watermark) =
        crate::growth::since_target(store, &request.session, since, now)?;
    if request
        .revision
        .as_ref()
        .is_some_and(|wanted| wanted != revision.id())
    {
        return Err(EngineError::TranscriptQuery(
            vsift_application::TranscriptQueryError::Cursor(vsift_domain::CursorError::WrongQuery),
        ));
    }
    let expires_at = status
        .lifetime()
        .expires_at_unix_seconds()
        .saturating_mul(MICROS_PER_SECOND);
    let page = vsift_application::page_since(
        &request.session,
        &revision,
        watermark,
        range,
        Some(&query),
        limit,
        expires_at,
    )
    .map_err(crate::growth::cursor_error)?;
    // Only a sealed or stopped revision can hold speaker labels (ADR 0031 note of
    // 2026-11-18); a since read of an open one finds none. With `--speaker`, the
    // page's hits are kept to that label's segments, as a first page's are.
    let speakers = crate::speakers::newest_record(store, &request.session, &revision, now)?;
    let speaker_filter = match &request.speaker {
        None => None,
        Some(wanted) => Some(crate::speakers::resolve_speaker(speakers.as_ref(), wanted)?),
    };
    let among: Option<std::collections::BTreeSet<&vsift_domain::TranscriptSegmentId>> =
        speakers.as_ref().zip(speaker_filter).map(|(record, tag)| {
            record
                .attributions()
                .iter()
                .filter(|attribution| attribution.speaker().tag() == Some(tag))
                .map(vsift_domain::SegmentAttribution::segment)
                .collect()
        });
    let hits = page
        .segments
        .iter()
        .filter(|(segment, _)| {
            among
                .as_ref()
                .is_none_or(|among| among.contains(segment.id()))
        })
        .filter_map(|(segment, tier)| {
            tier.map(|tier| SearchResultHit {
                segment: (*segment).clone(),
                tier,
            })
        })
        .collect();
    let coverage = SearchCoverage::of(&revision, range);
    let growth = crate::growth::read_growth(
        store,
        &request.session,
        &revision,
        &coverage,
        crate::growth::ReadEnd::Since(page.next.encode(), page.more),
        expires_at,
        now,
    )?;
    Ok(SearchResults {
        session: SessionSnapshot::observe(&status, now),
        revision,
        query,
        range,
        hits,
        next_cursor: None,
        coverage,
        // A since read follows the transcript only; the on-screen part is a
        // first page's (ADR 0030).
        screen_text: None,
        growth,
        speakers,
        speaker_filter,
    })
}
