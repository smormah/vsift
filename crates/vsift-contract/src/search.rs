//! The data of `search`, its JSON Lines evidence stream, its envelope
//! coverage and the fixed prose for a rejected query.
//!
//! A search returns the matching transcript segments themselves: the same
//! published `transcript_segment` evidence records `transcript get` returns,
//! in rank order, with a parallel `hits` list saying how each one matched. A
//! search therefore creates no new evidence type, and an indexer that
//! consumes the `--events jsonl` stream upserts records it may already hold
//! (ADR 0018).
//!
//! Every result also states its coverage. The `data` member carries the
//! detail (`transcript_coverage`); the envelope's frozen `coverage` member
//! carries the summary a generic consumer reads: `truncated` when part of the
//! searched range has no transcript, the untranscribed gaps and the reasons.
//! Such a result has status `partial` and still exits 0.

use serde::{Serialize, Serializer, ser::SerializeMap};
use vsift_domain::{
    SearchCoverage, SearchMatch, SearchMatchCounts, SearchQuery, SearchQueryRejection, SessionId,
    SpeakerRecord, SpeakerTag, TimeAnchors, TimeRange, TranscriptRevision, TranscriptSegment,
};

use crate::{
    CommandName, CoverageResponse, EvidenceEventResponse, LifecycleResponse, OperationResponse,
    ResultView, ScreenTextSearchData, ScreenTextSearchPresentation, TerminalEventResponse,
    TranscriptRevisionData, TranscriptSegmentData,
    growth::{
        PendingCoverData, ReadGrowth, SinceData, TRANSCRIPTION_PENDING_REASON,
        TRANSCRIPTION_PENDING_WARNING,
    },
    sanitize_untrusted_text,
    speakers::{SpeakersData, with_unlabelled_warning},
    stream::EvidenceStream,
    transcript::{BriefTranscriptSegmentData, RangeData},
    view::BRIEF_VIEW,
};

/// Largest number of ranges in each `transcript_coverage` list and of gaps in
/// the envelope `coverage`; longer lists keep their first ranges in start
/// order and say they were cut.
pub const MAX_COVERAGE_RANGES: usize = 100;

/// Largest presented normalised query word. A query holds at most 256 bytes,
/// and lowercasing grows a character to at most three.
const MAX_PRESENTED_TERM_BYTES: usize = 1_024;

/// What search looks at: transcript text only, never on-screen text.
const SEARCH_SCOPE: &str = "transcript_text";

/// Envelope reason: part of the searched range has no transcript.
pub(crate) const UNTRANSCRIBED_REASON: &str = "untranscribed_range";

/// Envelope reason: more untranscribed gaps exist than the envelope lists.
pub(crate) const GAPS_TRUNCATED_REASON: &str = "gap_list_truncated";

/// Envelope reason (#678): part of the range holds words the recogniser wrote
/// again and again, which may not have been said (`transcript_coverage`'s
/// `repetition_suspected_ranges`). It is not a gap: `truncated` and `gaps` do
/// not change for it.
pub const REPETITION_SUSPECTED_REASON: &str = "repetition_suspected";

/// Fixed warning of a `search` or `transcript get` whose range holds a stretch
/// of suspected repetition (#678). One text for both commands, because one rule
/// ([`SearchCoverage::repetition_suspected`]) decides both.
///
/// Why these words. It says what was seen (the same words again and again),
/// what that often means on noisy audio (invented words), where to find the
/// stretch and the segments, that nothing was hidden (so a reader does not
/// look for a gap), and the one thing to do: listen before quoting, with the
/// command that plays the stretch. It does not say the words are false; a real
/// chant is flagged too.
pub const REPETITION_SUSPECTED_WARNING: &str = "The recogniser wrote the same words again and again in part of this range (transcript_coverage.repetition_suspected_ranges; each such segment has repetition_suspected: true). On noisy audio that often means the words were invented, not said. They are shown and can be found as usual; listen to that stretch (vsift audio with --from and --to) before quoting them.";

/// Makes a read or search over a stretch of suspected repetition `partial`,
/// with the reason [`REPETITION_SUSPECTED_REASON`] and
/// [`REPETITION_SUSPECTED_WARNING`] after any gap reason and warning; returns
/// every other response unchanged, so an answer with no such stretch is byte
/// for byte what it was.
pub(crate) fn with_repetition_suspected(
    response: OperationResponse<serde_json::Value>,
    coverage: &SearchCoverage,
) -> OperationResponse<serde_json::Value> {
    if coverage.repetition_suspected().is_empty() {
        response
    } else {
        response.with_uncertain_reason(REPETITION_SUSPECTED_REASON, REPETITION_SUSPECTED_WARNING)
    }
}

/// Envelope coverage reason of a read or search over text that may be in the
/// wrong language (story Q23, `transcript_coverage.language_suspected_ranges`).
/// It is not a gap: `truncated` and `gaps` do not change for it.
pub const LANGUAGE_SUSPECTED_REASON: &str = "language_suspected";

/// Fixed warning of a `search` or `transcript get` whose range holds text that
/// may not be in the language that was spoken (story Q23).
///
/// Why these words. It says what happened (the speech was heard as another
/// language than the recording's, or its words read as another), what the words then
/// often are (a fluent translation, or invented, which reads as well as real
/// speech), where the marks are, that nothing was hidden, and the two things
/// to do: listen before quoting, and name the language when the recording has
/// only one. It names no language, because it is one text: each segment names
/// the one it was first heard as. A recording that really changes language is
/// marked too.
pub const LANGUAGE_SUSPECTED_WARNING: &str = "Part of this range may not be in the language that was spoken (transcript_coverage.language_suspected_ranges; each such segment has language_suspected: true, and language_heard names the language it was first heard as): the recogniser heard it as another language than the rest of the recording, or its words do not read as the language it was written in. They may be a translation of what was said, or invented. They are shown and can be found as usual; listen to that stretch (vsift audio with --from and --to) before quoting them. If the whole recording is in one language, vsift transcript retranscribe with --language and its code tells the recogniser so.";

/// Makes a read or search over text that may be in the wrong language
/// `partial`, with [`LANGUAGE_SUSPECTED_REASON`] and
/// [`LANGUAGE_SUSPECTED_WARNING`] after any other; returns every other response
/// unchanged.
pub(crate) fn with_language_suspected(
    response: OperationResponse<serde_json::Value>,
    coverage: &SearchCoverage,
) -> OperationResponse<serde_json::Value> {
    if coverage.language_suspected().is_empty() {
        response
    } else {
        response.with_uncertain_reason(LANGUAGE_SUSPECTED_REASON, LANGUAGE_SUSPECTED_WARNING)
    }
}

/// Fixed warning `PROMPTED_TERMS_IN_RESULT` of a read or search that holds a
/// segment flagged under ADR 0040: a segment of a run prompted with the
/// person's terms that holds one of them, or reads like the list itself.
///
/// Why these words. It says where the marks are, what the prompt can do (write
/// a term nobody said, most of all over noise, as measured), that nothing was
/// hidden, and the one thing to do before quoting. It never names a term: the
/// terms are the person's data, shown only in `local_asr.prompt_terms`. Unlike
/// the repetition warning it does not make the response `partial`: the
/// transcript is complete, and the mark says how to weigh a segment.
pub const PROMPTED_TERMS_IN_RESULT_WARNING: &str = "Part of this result was transcribed with your terms as a prompt, and some segments hold one of the terms or read like the list itself (prompt_flags on each such segment). The prompt helps spell the terms, but it can also make the recogniser write a term nobody said, most of all over noise or silence. Listen to a marked segment (vsift audio with --from and --to) before quoting it.";

/// Adds [`PROMPTED_TERMS_IN_RESULT_WARNING`] when `flagged`, that is when the
/// response holds a segment with `prompt_flags`; returns every other response
/// unchanged, so an answer without one is byte for byte what it was.
pub(crate) fn with_prompted_terms_warning(
    response: OperationResponse<serde_json::Value>,
    flagged: bool,
) -> OperationResponse<serde_json::Value> {
    if flagged {
        response.with_warnings(&[PROMPTED_TERMS_IN_RESULT_WARNING])
    } else {
        response
    }
}

/// Whether a hit of `page` lies in a segment flagged under ADR 0040.
fn hits_hold_prompt_flags(page: &SearchPresentation<'_>) -> bool {
    page.hits
        .iter()
        .any(|(segment, _)| page.coverage.prompt_flags(segment).any())
}

/// Fixed warning of a search whose range is not fully transcribed.
pub const UNTRANSCRIBED_SEARCH_WARNING: &str = "Part of the searched range has no transcript, so words said there cannot be found; coverage lists the gaps. Run transcript retranscribe to transcribe them.";

/// Fixed warning of a search whose untranscribed gaps include a stretch where
/// the recogniser wrote words that no segment holds (the revision's
/// `local_asr.unplaced_ranges`; #359, #384), in place of
/// [`UNTRANSCRIBED_SEARCH_WARNING`].
///
/// Why a text of its own. The plain warning's advice, to retranscribe, does not
/// fit this cause: transcribing the range again cuts the audio at other points
/// and may cover it, but the recogniser may write the same words with the same
/// fault and give the same stretch back. So this one says that the stretch is
/// an upper bound (a search can call more time untranscribed than was lost),
/// that a retry may give it back, and what fills it for certain: a transcript
/// file supplied with `ingest --transcript`. It claims neither that such a file
/// exists nor that it covers the range. The plain text stays, word for word,
/// for every search whose gaps are all of other causes, so a client that reads
/// it is answered as before.
pub const UNPLACED_WORDS_SEARCH_WARNING: &str = "Part of the searched range has no transcript, so words said there cannot be found; coverage lists the gaps. Some of them are stretches where the recogniser wrote words VSift could not place in time, or words dropped with a suspected loop when the audio was decoded again (the revision's local_asr.unplaced_ranges); each is an upper bound, because the words took only part of it. Transcribing just that range again (transcript retranscribe with --from and --to) cuts the audio at other points and may fill it, but it may give the same stretch back; a transcript file you already have is the sure way: open the video with ingest --transcript.";

/// The warning of a search that is not complete: the one for unplaced words
/// when a gap overlaps a stretch the revision lists as unplaced, else the plain
/// one.
fn untranscribed_search_warning(
    revision: &TranscriptRevision,
    coverage: &SearchCoverage,
) -> &'static str {
    let unplaced = revision.unplaced();
    let overlaps = coverage.untranscribed().iter().any(|gap| {
        unplaced
            .iter()
            .any(|stretch| stretch.start() < gap.end() && gap.start() < stretch.end())
    });
    if overlaps {
        UNPLACED_WORDS_SEARCH_WARNING
    } else {
        UNTRANSCRIBED_SEARCH_WARNING
    }
}

/// Everything a host presents about one page of search results.
///
/// The fields borrow the engine's typed result, so every host presents the
/// same page identically.
#[derive(Clone, Debug)]
pub struct SearchPresentation<'a> {
    /// Session that was searched.
    pub session_id: &'a SessionId,
    /// The revision that was searched.
    pub revision: &'a TranscriptRevision,
    /// The normalised query.
    pub query: &'a SearchQuery,
    /// The requested range, if any.
    pub range: Option<TimeRange>,
    /// Hits in rank order, each segment with the tier it matched in.
    pub hits: Vec<(&'a TranscriptSegment, SearchMatch)>,
    /// Token for the next page, absent on the last page.
    pub next_cursor: Option<&'a str>,
    /// Coverage of the searched range.
    pub coverage: &'a SearchCoverage,
    /// The on-screen text part of a first page (ADR 0030); `None` on a page a
    /// cursor continues, which leaves the member out.
    pub screen_text: Option<ScreenTextSearchPresentation<'a>>,
    /// What a search of a growing transcript adds (ADR 0033); [`Default`] for
    /// a sealed revision searched without `--since`.
    pub growth: ReadGrowth<'a>,
    /// The session's clock-time anchors, from which every item's
    /// `clock_time` is derived (ADR 0029).
    pub time_anchors: &'a TimeAnchors,
}

/// How the query was read: its normalised words, in query order, and the speaker
/// label it was filtered by, if any (ADR 0031).
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub(crate) struct SearchQueryData {
    terms: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    speaker: Option<String>,
}

impl SearchQueryData {
    pub(crate) fn new(query: &SearchQuery) -> Self {
        Self {
            terms: query
                .terms()
                .iter()
                .map(|term| sanitize_untrusted_text(term, MAX_PRESENTED_TERM_BYTES))
                .collect(),
            speaker: None,
        }
    }
}

/// `total_hits_by_match`: how many of an answer's `total_hits` matched in each
/// tier, keyed by the `match` identifier, every tier in rank order, zeros
/// included, so a reader can count whole-word hits apart from part-word ones.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct MatchCountsData(pub(crate) SearchMatchCounts);

impl Serialize for MatchCountsData {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(Some(SearchMatch::ALL.len()))?;
        for (tier, count) in self.0.iter() {
            map.serialize_entry(tier.identifier(), &count)?;
        }
        map.end()
    }
}

/// One hit: the segment's identity and how it matched.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
struct SearchHitData {
    segment_id: String,
    #[serde(rename = "match")]
    tier: &'static str,
}

/// The detailed coverage of the searched range, clipped to the source.
///
/// `search` and `transcript get` both present it, from the one domain rule
/// ([`SearchCoverage::of`]), so a range has the same gaps whichever command
/// reads it.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub(crate) struct TranscriptCoverageData {
    basis: &'static str,
    scope: &'static str,
    searched_range: Option<RangeData>,
    transcribed_ranges: Vec<RangeData>,
    untranscribed_ranges: Vec<RangeData>,
    no_speech_ranges: Vec<RangeData>,
    /// Where no words were written over audio that is not silent (story Q19,
    /// the coverage rule): a chunk stopped writing before the end of the part
    /// only it heard. It may be a pause, so it does not make an answer
    /// `partial`; words known to be lost are `untranscribed_ranges`. Since
    /// this member, `transcribed_ranges`, `untranscribed_ranges` and this list
    /// split the searched range exactly (`no_speech_ranges` lies inside
    /// `transcribed_ranges`). Absent when empty, so every other answer is
    /// presented as before.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    wordless_ranges: Vec<RangeData>,
    ranges_truncated: bool,
    /// What an open revision will still publish (ADR 0033); absent when
    /// nothing is pending, so every other answer is presented as before.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pending_ranges: Vec<RangeData>,
    /// The earlier revision that holds text over part of the pending ranges.
    #[serde(skip_serializing_if = "Option::is_none")]
    pending_covered_by: Option<PendingCoverData>,
    /// Where the recogniser wrote the same words again and again (#678);
    /// absent when there is no such stretch, so every other answer is
    /// presented as before.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    repetition_suspected_ranges: Vec<RangeData>,
    /// Where the words may be in the wrong language (story Q23); absent when
    /// there is no such stretch, so every other answer is presented as before.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    language_suspected_ranges: Vec<RangeData>,
}

impl TranscriptCoverageData {
    /// The coverage of a read, with what a growing transcript adds.
    pub(crate) fn with_growth(coverage: &SearchCoverage, growth: ReadGrowth<'_>) -> Self {
        let mut data = Self::new(coverage);
        data.pending_ranges = bounded(coverage.pending());
        data.pending_covered_by = growth.pending_covered_by.and_then(PendingCoverData::new);
        data
    }

    pub(crate) fn new(coverage: &SearchCoverage) -> Self {
        let lists = [
            coverage.transcribed(),
            coverage.untranscribed(),
            coverage.no_speech(),
            coverage.wordless(),
            coverage.repetition_suspected(),
            coverage.language_suspected(),
        ];
        let ranges_truncated = lists.iter().any(|list| list.len() > MAX_COVERAGE_RANGES);
        Self {
            basis: coverage.basis().identifier(),
            scope: SEARCH_SCOPE,
            searched_range: coverage.searched().map(RangeData::new),
            transcribed_ranges: bounded(coverage.transcribed()),
            untranscribed_ranges: bounded(coverage.untranscribed()),
            no_speech_ranges: bounded(coverage.no_speech()),
            wordless_ranges: bounded(coverage.wordless()),
            ranges_truncated,
            pending_ranges: Vec::new(),
            pending_covered_by: None,
            repetition_suspected_ranges: bounded(coverage.repetition_suspected()),
            language_suspected_ranges: bounded(coverage.language_suspected()),
        }
    }
}

/// Data of a complete `search` result: one bounded page of hits.
///
/// `items` are the matching segments as published transcript evidence
/// records, in rank order; `hits` names each item's segment and how it
/// matched, in the same order.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct SearchData {
    session_id: String,
    revision: TranscriptRevisionData,
    query: SearchQueryData,
    range: Option<RangeData>,
    items: Vec<TranscriptSegmentData>,
    hits: Vec<SearchHitData>,
    next_cursor: Option<String>,
    transcript_coverage: TranscriptCoverageData,
    #[serde(skip_serializing_if = "Option::is_none")]
    screen_text: Option<ScreenTextSearchData>,
    /// What to search on from (ADR 0033): present for a `--since` search, and
    /// over an open revision on the page that ends the search (no
    /// `next_cursor`).
    #[serde(skip_serializing_if = "Option::is_none")]
    since: Option<SinceData>,
    /// The revision's newest speaker record (ADR 0031); absent when it has none.
    #[serde(skip_serializing_if = "Option::is_none")]
    speakers: Option<SpeakersData>,
}

impl SearchData {
    /// Presents one page of search results.
    #[must_use]
    pub fn new(page: &SearchPresentation<'_>) -> Self {
        Self::with_speakers(page, None, None)
    }

    /// Presents one page of search results with the revision's speaker labels, when
    /// `speakers` (its newest speaker record) is given, and the speaker label the
    /// search was filtered by.
    #[must_use]
    pub fn with_speakers(
        page: &SearchPresentation<'_>,
        speakers: Option<&SpeakerRecord>,
        filter: Option<SpeakerTag>,
    ) -> Self {
        let mut query = SearchQueryData::new(page.query);
        query.speaker = filter.map(|tag| tag.to_string());
        Self {
            session_id: page.session_id.as_str().to_owned(),
            revision: TranscriptRevisionData::new(page.revision),
            query,
            range: page.range.map(RangeData::new),
            items: page
                .hits
                .iter()
                .map(|(segment, _)| {
                    TranscriptSegmentData::labelled(page.revision, segment, speakers)
                        .with_clock_time(page.time_anchors)
                        .with_repetition(page.coverage, segment)
                        .with_language_doubt(page.coverage.language_doubt(segment))
                        .with_prompt_flags(page.coverage.prompt_flags(segment))
                })
                .collect(),
            hits: hit_data(page),
            next_cursor: page.next_cursor.map(str::to_owned),
            transcript_coverage: TranscriptCoverageData::with_growth(page.coverage, page.growth),
            screen_text: page.screen_text.as_ref().map(ScreenTextSearchData::new),
            since: page.growth.since.map(SinceData::new),
            speakers: speakers.map(SpeakersData::new),
        }
    }
}

/// Data of a complete `search` result in the brief view (`--view brief`,
/// #365): [`SearchData`] with each item reduced to what a reader cites and
/// places (`BriefTranscriptSegmentData`), and a `view` member saying so.
///
/// Everything else is the full page's own, made by the same code: the
/// revision block that holds what every item repeats, the parallel `hits`,
/// the cursor and the coverage. A brief page never leaves out the coverage:
/// a gap is never taken as absence, in either view.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct SearchBriefData {
    session_id: String,
    view: &'static str,
    revision: TranscriptRevisionData,
    query: SearchQueryData,
    range: Option<RangeData>,
    items: Vec<BriefTranscriptSegmentData>,
    hits: Vec<SearchHitData>,
    next_cursor: Option<String>,
    transcript_coverage: TranscriptCoverageData,
    #[serde(skip_serializing_if = "Option::is_none")]
    screen_text: Option<ScreenTextSearchData>,
    #[serde(skip_serializing_if = "Option::is_none")]
    since: Option<SinceData>,
    #[serde(skip_serializing_if = "Option::is_none")]
    speakers: Option<SpeakersData>,
}

impl SearchBriefData {
    /// Presents one page of search results in the brief view.
    #[must_use]
    pub fn new(page: &SearchPresentation<'_>) -> Self {
        Self::from(&SearchData::new(page))
    }
}

impl From<&SearchData> for SearchBriefData {
    /// Projects the full page, so a brief member can only be a full member.
    fn from(full: &SearchData) -> Self {
        Self {
            session_id: full.session_id.clone(),
            view: BRIEF_VIEW,
            revision: full.revision.clone(),
            query: full.query.clone(),
            range: full.range,
            items: full
                .items
                .iter()
                .map(BriefTranscriptSegmentData::from)
                .collect(),
            hits: full.hits.clone(),
            next_cursor: full.next_cursor.clone(),
            transcript_coverage: full.transcript_coverage.clone(),
            screen_text: full.screen_text.clone(),
            since: full.since.clone(),
            speakers: full.speakers.clone(),
        }
    }
}

/// Data of the terminal event that ends a `search` evidence stream: the page
/// without its items, which were the preceding evidence events, and
/// `record_count` saying how many there were.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct SearchStreamData {
    session_id: String,
    revision: TranscriptRevisionData,
    query: SearchQueryData,
    range: Option<RangeData>,
    hits: Vec<SearchHitData>,
    record_count: usize,
    next_cursor: Option<String>,
    transcript_coverage: TranscriptCoverageData,
    #[serde(skip_serializing_if = "Option::is_none")]
    screen_text: Option<ScreenTextSearchData>,
    #[serde(skip_serializing_if = "Option::is_none")]
    since: Option<SinceData>,
    /// The revision's newest speaker record (ADR 0031); absent when it has none.
    #[serde(skip_serializing_if = "Option::is_none")]
    speakers: Option<SpeakersData>,
}

fn hit_data(page: &SearchPresentation<'_>) -> Vec<SearchHitData> {
    page.hits
        .iter()
        .map(|(segment, tier)| SearchHitData {
            segment_id: segment.id().as_str().to_owned(),
            tier: tier.identifier(),
        })
        .collect()
}

/// The first [`MAX_COVERAGE_RANGES`] of `ranges`, in start order.
pub(crate) fn bounded(ranges: &[TimeRange]) -> Vec<RangeData> {
    ranges
        .iter()
        .take(MAX_COVERAGE_RANGES)
        .map(|range| RangeData::new(*range))
        .collect()
}

/// The envelope coverage of a search: truncated when part of the searched
/// range has no transcript (`gaps`, merged and in start order), with the
/// gaps as `<from_us>-<to_us>`.
pub(crate) fn envelope_coverage(gaps: &[TimeRange]) -> CoverageResponse {
    envelope_coverage_with(gaps, &[])
}

/// [`envelope_coverage`] of a read of an open revision (ADR 0033): the reason
/// `transcription_pending` follows `untranscribed_range`.
pub(crate) fn envelope_coverage_pending(gaps: &[TimeRange]) -> CoverageResponse {
    envelope_coverage_with(gaps, &[TRANSCRIPTION_PENDING_REASON])
}

fn envelope_coverage_with(gaps: &[TimeRange], more: &[&str]) -> CoverageResponse {
    let mut reasons = Vec::new();
    if !gaps.is_empty() {
        reasons.push(UNTRANSCRIBED_REASON.to_owned());
        reasons.extend(more.iter().map(|&reason| reason.to_owned()));
    }
    if gaps.len() > MAX_COVERAGE_RANGES {
        reasons.push(GAPS_TRUNCATED_REASON.to_owned());
    }
    CoverageResponse::new(
        !gaps.is_empty(),
        gaps.iter()
            .take(MAX_COVERAGE_RANGES)
            .map(|gap| format!("{}-{}", gap.start().as_micros(), gap.end().as_micros()))
            .collect(),
        reasons,
    )
}

/// Completes a search response with its lifecycle, coverage and, when the
/// searched range is not fully transcribed, the `partial` status and warning.
fn finish(
    response: OperationResponse<serde_json::Value>,
    revision: &TranscriptRevision,
    coverage: &SearchCoverage,
    lifecycle: LifecycleResponse,
) -> OperationResponse<serde_json::Value> {
    let pending = !coverage.pending().is_empty();
    let response = response
        .with_lifecycle(lifecycle)
        .with_coverage(if pending {
            envelope_coverage_pending(coverage.untranscribed())
        } else {
            envelope_coverage(coverage.untranscribed())
        });
    let response = if coverage.is_complete() {
        response
    } else if !pending {
        response.with_warnings(&[untranscribed_search_warning(revision, coverage)])
    } else if coverage.untranscribed() == coverage.pending() {
        // An open revision (ADR 0033) whose only gap is what is pending.
        response.with_warnings(&[TRANSCRIPTION_PENDING_WARNING])
    } else {
        response.with_warnings(&[
            untranscribed_search_warning(revision, coverage),
            TRANSCRIPTION_PENDING_WARNING,
        ])
    };
    // A search follows its coverage, not its hits (#678): a range that holds
    // a stretch of suspected repetition is `partial` even when no hit lies in
    // it, as it is for a gap.
    with_language_suspected(with_repetition_suspected(response, coverage), coverage)
}

/// The complete `search` result for one page, in the full view.
///
/// # Errors
///
/// Returns the serialization error when the data cannot be represented as JSON.
pub fn search_response(
    page: &SearchPresentation<'_>,
    lifecycle: LifecycleResponse,
) -> Result<OperationResponse<serde_json::Value>, serde_json::Error> {
    search_response_with_view(page, lifecycle, ResultView::Full)
}

/// The complete `search` result for one page in `view`.
///
/// The view changes only the items and the `view` member: the coverage, the
/// `partial` status and the warning are the same in both, from the one
/// `finish`.
///
/// # Errors
///
/// Returns the serialization error when the data cannot be represented as JSON.
pub fn search_response_with_view(
    page: &SearchPresentation<'_>,
    lifecycle: LifecycleResponse,
    view: ResultView,
) -> Result<OperationResponse<serde_json::Value>, serde_json::Error> {
    search_response_with_speakers(page, None, None, lifecycle, view)
}

/// [`search_response_with_view`] with the revision's speaker labels (ADR 0031): each
/// item's `speaker_label`, the page's `speakers` block and, for a search filtered by
/// `filter`, the label in `query.speaker`. When some segment of the revision has no
/// label the answer also carries [`crate::UNLABELLED_SEGMENTS_WARNING`], because a
/// filtered search cannot find those segments.
///
/// # Errors
///
/// Returns the serialization error when the data cannot be represented as JSON.
pub fn search_response_with_speakers(
    page: &SearchPresentation<'_>,
    speakers: Option<&SpeakerRecord>,
    filter: Option<SpeakerTag>,
    lifecycle: LifecycleResponse,
    view: ResultView,
) -> Result<OperationResponse<serde_json::Value>, serde_json::Error> {
    let command = CommandName::Search.identifier();
    let full = SearchData::with_speakers(page, speakers, filter);
    let response = match view {
        ResultView::Full => OperationResponse::complete(command, &full)?,
        ResultView::Brief => OperationResponse::complete(command, &SearchBriefData::from(&full))?,
    };
    Ok(with_prompted_terms_warning(
        with_unlabelled_warning(
            finish(response, page.revision, page.coverage, lifecycle),
            speakers,
        ),
        hits_hold_prompt_flags(page),
    ))
}

/// One `search` page as a JSON Lines evidence stream.
///
/// The records are the matching segments, in rank order, as
/// `transcript_segment` evidence events numbered from 0; the terminal event
/// follows with the next sequence number and carries the hit list, coverage
/// and cursor. The stream holds at most the page limit of evidence events and
/// exactly one terminal event.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SearchEvidenceStream {
    records: Vec<EvidenceEventResponse>,
    terminal: TerminalEventResponse,
}

impl SearchEvidenceStream {
    /// Presents one page of search results as an evidence stream.
    ///
    /// # Errors
    ///
    /// Returns the serialization error when the terminal data cannot be
    /// represented as JSON.
    pub fn new(
        page: &SearchPresentation<'_>,
        lifecycle: LifecycleResponse,
    ) -> Result<Self, serde_json::Error> {
        Self::with_speakers(page, None, None, lifecycle)
    }

    /// [`Self::new`] with the revision's speaker labels (ADR 0031): each record's
    /// `speaker_label`, the terminal data's `speakers` and, for a search filtered by
    /// `filter`, the label in `query.speaker`.
    ///
    /// # Errors
    ///
    /// Returns the serialization error when the terminal data cannot be
    /// represented as JSON.
    pub fn with_speakers(
        page: &SearchPresentation<'_>,
        speakers: Option<&SpeakerRecord>,
        filter: Option<SpeakerTag>,
        lifecycle: LifecycleResponse,
    ) -> Result<Self, serde_json::Error> {
        let command = CommandName::Search;
        let records: Vec<_> = (0_u64..)
            .zip(&page.hits)
            .map(|(sequence, (segment, _))| {
                EvidenceEventResponse::transcript_segment(
                    sequence,
                    command,
                    page.revision,
                    segment,
                    page.time_anchors,
                    speakers,
                    page.coverage,
                )
            })
            .collect();
        let mut query = SearchQueryData::new(page.query);
        query.speaker = filter.map(|tag| tag.to_string());
        let data = SearchStreamData {
            session_id: page.session_id.as_str().to_owned(),
            revision: TranscriptRevisionData::new(page.revision),
            query,
            range: page.range.map(RangeData::new),
            hits: hit_data(page),
            record_count: records.len(),
            next_cursor: page.next_cursor.map(str::to_owned),
            transcript_coverage: TranscriptCoverageData::with_growth(page.coverage, page.growth),
            screen_text: page.screen_text.as_ref().map(ScreenTextSearchData::new),
            since: page.growth.since.map(SinceData::new),
            speakers: speakers.map(SpeakersData::new),
        };
        let result = with_prompted_terms_warning(
            with_unlabelled_warning(
                finish(
                    OperationResponse::complete(command.identifier(), &data)?,
                    page.revision,
                    page.coverage,
                    lifecycle,
                ),
                speakers,
            ),
            hits_hold_prompt_flags(page),
        );
        let terminal_sequence = u64::try_from(records.len()).unwrap_or(u64::MAX);
        Ok(Self {
            records,
            terminal: TerminalEventResponse::at_sequence(result, terminal_sequence),
        })
    }
}

impl EvidenceStream for SearchEvidenceStream {
    fn records(&self) -> &[EvidenceEventResponse] {
        &self.records
    }

    fn terminal(&self) -> &TerminalEventResponse {
        &self.terminal
    }
}

/// Structured remediation for a rejected search query.
///
/// The summary is fixed prose chosen by the typed reason; it never repeats
/// the query.
#[must_use]
pub fn search_query_rejection_summary(rejection: SearchQueryRejection) -> String {
    let advice = match rejection {
        SearchQueryRejection::Empty => "Give --query at least one letter or digit to search for.",
        SearchQueryRejection::TooLong => "Shorten --query to at most 256 bytes.",
        SearchQueryRejection::TooManyTerms => {
            "Use at most 16 words in --query; search for the most distinctive words."
        }
        SearchQueryRejection::ControlCharacter => {
            "Remove control characters, including tabs and line breaks, from --query."
        }
    };
    format!(
        "The search query was rejected ({}). {advice}",
        rejection.identifier()
    )
}

#[cfg(test)]
mod tests {
    use vsift_domain::{MediaTime, TimeRange};

    use super::{MAX_COVERAGE_RANGES, bounded, envelope_coverage};

    fn gaps(count: u64) -> Result<Vec<TimeRange>, Box<dyn std::error::Error>> {
        (0..count)
            .map(|index| {
                Ok(TimeRange::new(
                    MediaTime::from_micros(index * 10),
                    MediaTime::from_micros(index * 10 + 5),
                )?)
            })
            .collect()
    }

    #[test]
    fn complete_coverage_is_not_truncated() -> Result<(), Box<dyn std::error::Error>> {
        let value = serde_json::to_value(envelope_coverage(&[]))?;
        assert_eq!(
            value,
            serde_json::json!({"truncated": false, "gaps": [], "reasons": []})
        );
        Ok(())
    }

    /// More gaps than the envelope lists keep the first 100 in start order
    /// and say so with a distinct reason.
    #[test]
    fn gap_lists_are_bounded_and_say_when_they_are_cut() -> Result<(), Box<dyn std::error::Error>> {
        let exact = serde_json::to_value(envelope_coverage(&gaps(100)?))?;
        assert_eq!(exact["gaps"].as_array().map(Vec::len), Some(100));
        assert_eq!(exact["reasons"], serde_json::json!(["untranscribed_range"]));

        let many = gaps(150)?;
        let value = serde_json::to_value(envelope_coverage(&many))?;
        assert_eq!(value["truncated"], true);
        assert_eq!(
            value["gaps"].as_array().map(Vec::len),
            Some(MAX_COVERAGE_RANGES)
        );
        assert_eq!(value["gaps"][0], "0-5");
        assert_eq!(value["gaps"][99], "990-995");
        assert_eq!(
            value["reasons"],
            serde_json::json!(["untranscribed_range", "gap_list_truncated"])
        );
        assert_eq!(bounded(&many).len(), MAX_COVERAGE_RANGES);
        Ok(())
    }
}
