//! Literal transcript search: query normalisation, matching, ranking and the
//! honest coverage of what was searched.
//!
//! Search is computed on demand from one immutable transcript revision
//! (ADR 0018); there is no persisted index. Every rule that decides whether a
//! segment matches, and in which order matches are returned, lives here so the
//! engine, the contract and the fuzz harness share one implementation.
//!
//! # Normalisation
//!
//! Query text and segment text are normalised the same way into words, so a
//! different spelling of the same spoken token still matches:
//!
//! - letters are lowercased (Unicode simple and special lowercasing from the
//!   standard library);
//! - a comma after an ASCII digit and followed by exactly three ASCII digits
//!   is a thousands separator and is removed (`2,048` is `2048`);
//! - a hyphen between two letters or digits joins them (`E-409` is `e409`,
//!   `AB-731` is `ab731`);
//! - a colon between two ASCII digits separates two numbers (`10:32` is
//!   `10 32`);
//! - a full stop between two ASCII digits is a decimal point, and a decimal
//!   is compared by value (`125.00` is `125`, `127.50` is `127.5`);
//! - the number words `zero` to `twenty` and the tens `thirty` to `ninety`
//!   are their digits (`twelve` is `12`); compounds such as `thirty-two` are
//!   joined by the hyphen rule and are not converted;
//! - every other character that is not a letter or digit separates words.
//!
//! No Unicode normalisation (NFC/NFKC) or accent folding is applied: it needs
//! Unicode tables the standard library does not provide, so a precomposed and
//! a decomposed spelling of the same accented word are different words. The
//! same text always normalises to the same words, and normalising the words
//! of a normalised text again changes nothing.
//!
//! # Matching and ranking
//!
//! A segment matches in one of six tiers, decided within that one segment.
//! The first three compare whole words:
//!
//! 1. **phrase:** the query words joined without spaces equal a run of
//!    consecutive segment words joined without spaces, so `AB 731` finds
//!    `AB-731` and `dialog r 17` finds `Dialog R-17`;
//! 2. **all terms:** every query word equals some segment word, in any order;
//! 3. **part** (0.4.0, ADR 0018's note of 2026-12-03): neither of those, but
//!    one of them would hold if every hyphen-joined word were also read as its
//!    parts, the words on either side of each joining hyphen. So `zx` finds
//!    `ZX-5`, `409` finds `E-409` and `deploy eu` finds `deploy-eu-west`.
//!
//! The last three find part of a word (ADR 0018's note of 2026-12-15). Each
//! query word must be found in the segment, in any order; the tier is that of
//! the query word found worst:
//!
//! 4. **word start:** every query word is a whole word or part, or begins a
//!    word or a hyphen part (`inves` finds `investigation`, `gate` finds
//!    `API-Gateway`);
//! 5. **inside word:** every query word lies at least inside a word
//!    (`gation` finds `investigation`, `409` finds `E409`);
//! 6. **inside number:** every query word lies at least inside a word, and
//!    one begins or ends strictly inside a run of digits, so `407` finds
//!    `4407` and `127` finds `127.50`, labelled so and ranked last.
//!
//! These tiers compare **written** forms: the lowercased words before a number
//! word becomes its digits or a decimal is trimmed, so `ten` finds `tenant`
//! (whose canonical query word `10` never could). A run of digits holds the
//! decimal point between two of them and ends at a joining hyphen. A query
//! word of one character is matched only as a whole word or part, never as
//! part of a word. Inside a tier there is no scoring: no adjacency, no count.
//!
//! A phrase that continues from one segment into the next is not found; each
//! segment is matched alone. Hits are ranked by tier, then by segment start,
//! then by segment ordinal. A revision's ordinals follow start order, so the
//! rank is exactly (tier, ordinal), which is what a continuation cursor
//! records.

mod bundles;
mod coverage;
mod repetition;
mod screen_text;

#[cfg(test)]
pub(crate) mod tests;

use std::{collections::BTreeSet, error::Error, fmt};

pub use bundles::{BundleHitKey, BundleHitKind, BundleHitPosition, rank_bundle_hits};
pub(crate) use coverage::carried_untranscribed_for;
pub use coverage::{CoverageBasis, SearchCoverage, language_doubt_of, prompt_flags_of};
pub(crate) use repetition::flagged_in_order;
pub use screen_text::{
    ScreenTextOccurrence, ScreenTextSlice, screen_text_occurrences, search_screen_text,
};

use crate::{PageLimit, TimeRange, TranscriptRevision, TranscriptSegment, TranscriptSegmentId};

/// Largest accepted query, in UTF-8 bytes, before normalisation.
pub const MAX_SEARCH_QUERY_BYTES: usize = 256;

/// Largest number of words a normalised query may have.
pub const MAX_SEARCH_TERMS: usize = 16;

/// Fewest characters a query word needs to be found as part of a word (tiers 4
/// to 6), counted in `char`s so a two-character CJK word qualifies. One
/// character would find nearly every segment, and a hit that says nothing.
pub const MIN_PART_WORD_CHARS: usize = 2;

/// Single-word number names and the digits they are compared as.
const NUMBER_WORDS: [(&str, &str); 28] = [
    ("zero", "0"),
    ("one", "1"),
    ("two", "2"),
    ("three", "3"),
    ("four", "4"),
    ("five", "5"),
    ("six", "6"),
    ("seven", "7"),
    ("eight", "8"),
    ("nine", "9"),
    ("ten", "10"),
    ("eleven", "11"),
    ("twelve", "12"),
    ("thirteen", "13"),
    ("fourteen", "14"),
    ("fifteen", "15"),
    ("sixteen", "16"),
    ("seventeen", "17"),
    ("eighteen", "18"),
    ("nineteen", "19"),
    ("twenty", "20"),
    ("thirty", "30"),
    ("forty", "40"),
    ("fifty", "50"),
    ("sixty", "60"),
    ("seventy", "70"),
    ("eighty", "80"),
    ("ninety", "90"),
];

/// Returns the normalised words of `text` (see the module documentation).
///
/// Every word is non-empty and holds only letters, digits and, between two
/// ASCII digits, a decimal point.
#[must_use]
pub fn normalise_search_text(text: &str) -> Vec<String> {
    let mut words = Words::default();
    words.fill(text, Hyphen::Join);
    words.iter().map(str::to_owned).collect()
}

/// Returns the normalised words of `text` with every hyphen-joined word read
/// as its parts: the words the [`SearchMatch::Part`] tier matches against
/// (`error ZX-5` is `error`, `zx`, `5`). A text without a joining hyphen has
/// the same words as [`normalise_search_text`] gives.
#[must_use]
pub fn normalise_search_parts(text: &str) -> Vec<String> {
    let mut words = Words::default();
    words.fill(text, Hyphen::Split);
    words.iter().map(str::to_owned).collect()
}

/// Returns the written words of `text`: one per [`normalise_search_text`]
/// word, in the same order, but before a number word becomes its digits or a
/// decimal is trimmed (`Twelve 125.00` is `twelve`, `125.00`). The part-word
/// tiers ([`SearchMatch::WordStart`] and after) compare these, so `ten` finds
/// `tenant`; they are published so a test or the fuzz harness can state the
/// rule independently.
#[must_use]
pub fn normalise_search_written(text: &str) -> Vec<String> {
    let mut words = Words::default();
    words.fill(text, Hyphen::Join);
    words.written().map(str::to_owned).collect()
}

/// Returns the written words of `text` with every hyphen-joined word read as
/// its parts: one per [`normalise_search_parts`] word. The parts of one
/// [`normalise_search_written`] word, joined without spaces, are that word, so
/// each part after the first begins where a joining hyphen was.
#[must_use]
pub fn normalise_search_written_parts(text: &str) -> Vec<String> {
    let mut words = Words::default();
    words.fill(text, Hyphen::Split);
    words.written().map(str::to_owned).collect()
}

/// Why a query was rejected before any transcript was read.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SearchQueryRejection {
    /// The query has no letter or digit, so it has no words to search for.
    Empty,
    /// The query is longer than [`MAX_SEARCH_QUERY_BYTES`].
    TooLong,
    /// The query has more than [`MAX_SEARCH_TERMS`] words once normalised.
    TooManyTerms,
    /// The query contains a control character (including tab and newline).
    ControlCharacter,
}

impl SearchQueryRejection {
    /// Every rejection, in declaration order.
    pub const ALL: [Self; 4] = [
        Self::Empty,
        Self::TooLong,
        Self::TooManyTerms,
        Self::ControlCharacter,
    ];

    /// Stable reason identifier used in public remediation.
    #[must_use]
    pub const fn identifier(self) -> &'static str {
        match self {
            Self::Empty => "empty",
            Self::TooLong => "too_long",
            Self::TooManyTerms => "too_many_terms",
            Self::ControlCharacter => "control_character",
        }
    }
}

impl fmt::Display for SearchQueryRejection {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Empty => "search query has no letters or digits",
            Self::TooLong => "search query exceeds 256 bytes",
            Self::TooManyTerms => "search query has more than 16 words",
            Self::ControlCharacter => "search query contains a control character",
        })
    }
}

impl Error for SearchQueryRejection {}

/// A validated, normalised literal query.
///
/// The query is data only: it is never interpreted as a pattern, regular
/// expression or command, so no input can change what the search executes.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SearchQuery {
    terms: Vec<String>,
    written: Vec<String>,
    phrase: String,
}

impl SearchQuery {
    /// Validates and normalises `text`.
    ///
    /// The byte bound is checked first, so a long input is rejected before
    /// any work proportional to it; control characters are rejected before
    /// normalisation would turn them into separators and hide them.
    ///
    /// # Errors
    ///
    /// Returns the [`SearchQueryRejection`] that applies.
    pub fn parse(text: &str) -> Result<Self, SearchQueryRejection> {
        if text.len() > MAX_SEARCH_QUERY_BYTES {
            return Err(SearchQueryRejection::TooLong);
        }
        if text.chars().any(char::is_control) {
            return Err(SearchQueryRejection::ControlCharacter);
        }
        let mut words = Words::default();
        words.fill(text, Hyphen::Join);
        let terms: Vec<String> = words.iter().map(str::to_owned).collect();
        if terms.is_empty() {
            return Err(SearchQueryRejection::Empty);
        }
        if terms.len() > MAX_SEARCH_TERMS {
            return Err(SearchQueryRejection::TooManyTerms);
        }
        let written: Vec<String> = words.written().map(str::to_owned).collect();
        let phrase = terms.concat();
        Ok(Self {
            terms,
            written,
            phrase,
        })
    }

    /// The normalised query words, in query order.
    #[must_use]
    pub fn terms(&self) -> &[String] {
        &self.terms
    }

    /// The query words as written, in query order: lowercased and with joining
    /// hyphens removed, but before a number word becomes its digits or a
    /// decimal is trimmed (`Ten` is `ten`, `125.00` is `125.00`). The part-word
    /// tiers compare these, so they have one per [`Self::terms`] word.
    #[must_use]
    pub fn written_terms(&self) -> &[String] {
        &self.written
    }

    /// Whether a written word differs from its normalised one: the query holds
    /// a number word or a decimal with trailing zeros. Two such queries with
    /// the same [`Self::terms`] (`ten` and `10`) search differently, so a
    /// cursor digest must tell them apart; every other query is identified by
    /// its terms alone, as before part-word matching.
    #[must_use]
    pub fn written_form_differs(&self) -> bool {
        self.written != self.terms
    }

    /// Classifies `text` against this query, or `None` when it does not match.
    #[must_use]
    pub fn classify(&self, text: &str) -> Option<SearchMatch> {
        Matcher::new(self).classify(text)
    }
}

/// The tier in which a segment matched; earlier tiers rank first.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum SearchMatch {
    /// Tier 1: the whole query occurs as consecutive words.
    Phrase,
    /// Tier 2: every query word occurs, in any order.
    AllTerms,
    /// Tier 3: the query matches as tier 1 or 2 would only once every
    /// hyphen-joined word is also read as its parts ([`normalise_search_parts`]).
    Part,
    /// Tier 4: every query word is a whole word or part, or begins a word or a
    /// hyphen part, without cutting into a run of digits (`inves` finds
    /// `investigation`).
    WordStart,
    /// Tier 5: every query word is found at least inside a word, without
    /// cutting into a run of digits (`gation` finds `investigation`).
    InsideWord,
    /// Tier 6: every query word is found at least inside a word, and one only
    /// by beginning or ending strictly inside a run of digits (`407` finds
    /// `4407`). The tail of an invoice number is worth finding, but it is not
    /// the number, so it ranks last and says so.
    InsideNumber,
}

impl SearchMatch {
    /// Every tier, in rank order.
    pub const ALL: [Self; 6] = [
        Self::Phrase,
        Self::AllTerms,
        Self::Part,
        Self::WordStart,
        Self::InsideWord,
        Self::InsideNumber,
    ];

    /// The tier that ranks last.
    pub const LAST: Self = Self::InsideNumber;

    /// Stable identifier written to a hit's `match` field.
    #[must_use]
    pub const fn identifier(self) -> &'static str {
        match self {
            Self::Phrase => "phrase",
            Self::AllTerms => "all_terms",
            Self::Part => "part",
            Self::WordStart => "word_start",
            Self::InsideWord => "inside_word",
            Self::InsideNumber => "inside_number",
        }
    }

    /// The 1-based tier number, as a continuation cursor records it.
    #[must_use]
    pub const fn tier(self) -> u8 {
        match self {
            Self::Phrase => 1,
            Self::AllTerms => 2,
            Self::Part => 3,
            Self::WordStart => 4,
            Self::InsideWord => 5,
            Self::InsideNumber => 6,
        }
    }

    /// The tier with number `tier`, if any.
    #[must_use]
    pub const fn from_tier(tier: u8) -> Option<Self> {
        match tier {
            1 => Some(Self::Phrase),
            2 => Some(Self::AllTerms),
            3 => Some(Self::Part),
            4 => Some(Self::WordStart),
            5 => Some(Self::InsideWord),
            6 => Some(Self::InsideNumber),
            _ => None,
        }
    }

    /// The tier a cursor key's `<tier>` text names: one canonical digit of a
    /// known tier, so `01` or `7` is refused rather than read as another tier.
    #[must_use]
    pub fn from_tier_key(key: &str) -> Option<Self> {
        match key.as_bytes() {
            [digit @ b'1'..=b'9'] => Self::from_tier(digit - b'0'),
            _ => None,
        }
    }
}

/// How many hits of a search matched in each tier: the `total_hits_by_match`
/// of an answer that counts its hits.
///
/// An answer's `total_hits` mixes tiers, so a reader that reports "40
/// mentions" when 38 lie inside longer words would overstate what was said;
/// these counts let it report only the whole-word ones. Counting costs nothing
/// more, because every hit is already classified.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub struct SearchMatchCounts {
    counts: [usize; SearchMatch::ALL.len()],
}

impl SearchMatchCounts {
    /// No hits in any tier.
    ///
    /// The same value as `Default`, which the contract's serialisable wrapper
    /// derives; this one is a `const fn`, so an answer that read nothing can be
    /// built in a `const` context.
    #[must_use]
    pub const fn none() -> Self {
        Self {
            counts: [0; SearchMatch::ALL.len()],
        }
    }

    /// Counts one more hit in `tier`.
    pub fn add(&mut self, tier: SearchMatch) {
        if let Some(count) = self.counts.get_mut(usize::from(tier.tier() - 1)) {
            *count = count.saturating_add(1);
        }
    }

    /// The counts of `tiers`, one hit each.
    #[must_use]
    pub fn of(tiers: impl IntoIterator<Item = SearchMatch>) -> Self {
        let mut counts = Self::none();
        for tier in tiers {
            counts.add(tier);
        }
        counts
    }

    /// How many hits matched in `tier`.
    #[must_use]
    pub fn get(&self, tier: SearchMatch) -> usize {
        self.counts
            .get(usize::from(tier.tier() - 1))
            .copied()
            .unwrap_or(0)
    }

    /// Every tier and its count, in rank order, zeros included.
    pub fn iter(&self) -> impl Iterator<Item = (SearchMatch, usize)> + '_ {
        SearchMatch::ALL
            .into_iter()
            .map(|tier| (tier, self.get(tier)))
    }

    /// The hits of every tier together.
    #[must_use]
    pub fn total(&self) -> usize {
        self.counts.iter().copied().fold(0, usize::saturating_add)
    }
}

/// The rank of one hit: its tier, then its segment ordinal.
///
/// Ordering positions orders hits exactly as a search returns them, so the
/// position of the last hit on a page is all a cursor needs to continue.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct SearchPosition {
    tier: SearchMatch,
    ordinal: u32,
}

impl SearchPosition {
    /// The position of the segment at `ordinal` matched in `tier`.
    #[must_use]
    pub const fn new(tier: SearchMatch, ordinal: u32) -> Self {
        Self { tier, ordinal }
    }

    /// The tier of the hit.
    #[must_use]
    pub const fn tier(self) -> SearchMatch {
        self.tier
    }

    /// The 1-based ordinal of the hit's segment in its revision.
    #[must_use]
    pub const fn ordinal(self) -> u32 {
        self.ordinal
    }
}

/// One matching segment and the tier it matched in.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SearchHit<'a> {
    segment: &'a TranscriptSegment,
    tier: SearchMatch,
}

impl<'a> SearchHit<'a> {
    /// The matching segment, unchanged from its revision.
    #[must_use]
    pub const fn segment(&self) -> &'a TranscriptSegment {
        self.segment
    }

    /// The tier in which it matched.
    #[must_use]
    pub const fn tier(&self) -> SearchMatch {
        self.tier
    }

    /// The hit's rank position.
    #[must_use]
    pub const fn position(&self) -> SearchPosition {
        SearchPosition::new(self.tier, self.segment.ordinal())
    }
}

/// One bounded page of hits.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SearchSlice<'a> {
    /// Hits in rank order.
    pub hits: Vec<SearchHit<'a>>,
    /// Whether a further hit ranks after the last one.
    pub has_more: bool,
}

/// Returns at most `limit` hits of `query` in `revision`, ranked by tier and
/// ordinal, after position `after` when continuing a previous page.
///
/// With a `window`, only segments intersecting it (starting before its end
/// and ending after its start) are searched. The scan stops as soon as the
/// page and the "more" flag are decided, so early pages of a common query do
/// not read the whole revision.
#[must_use]
pub fn search_revision<'a>(
    revision: &'a TranscriptRevision,
    query: &SearchQuery,
    window: Option<TimeRange>,
    after: Option<SearchPosition>,
    limit: PageLimit,
) -> SearchSlice<'a> {
    search_revision_among(revision, query, window, after, limit, None)
}

/// [`search_revision`] over only the segments `among` names (a speaker filter, ADR
/// 0031); `None` searches every segment, exactly as [`search_revision`].
///
/// The rank order is unchanged: a filter removes segments, never reorders them, so a
/// hit's rank position (tier, ordinal) is the same with and without it.
#[must_use]
pub fn search_revision_among<'a>(
    revision: &'a TranscriptRevision,
    query: &SearchQuery,
    window: Option<TimeRange>,
    after: Option<SearchPosition>,
    limit: PageLimit,
    among: Option<&BTreeSet<TranscriptSegmentId>>,
) -> SearchSlice<'a> {
    let limit = usize::from(limit.get());
    let wanted = limit.saturating_add(1);
    let mut matcher = Matcher::new(query);
    // Hits rank by (tier, ordinal) and a revision's ordinals follow start
    // order, so a continuation in the last tier skips every segment up to its
    // own (in any earlier tier a later segment may still rank after it), and
    // the page is decided once the tier the page starts in holds `wanted`
    // hits: every later segment ranks after them.
    let first_tier = after.map_or(SearchMatch::Phrase, SearchPosition::tier);
    let skip = match after {
        Some(position) if position.tier() == SearchMatch::LAST => {
            usize::try_from(position.ordinal()).unwrap_or(usize::MAX)
        }
        _ => 0,
    };
    let mut tiers: [Vec<SearchHit<'a>>; SearchMatch::ALL.len()] = Default::default();
    for segment in in_window(revision.segments().iter().skip(skip), window, among) {
        let Some(tier) = matcher.classify(segment.text().text()) else {
            continue;
        };
        if after.is_some_and(|after| SearchPosition::new(tier, segment.ordinal()) <= after) {
            continue;
        }
        let Some(found) = tiers.get_mut(usize::from(tier.tier() - 1)) else {
            continue;
        };
        if found.len() < wanted {
            found.push(SearchHit { segment, tier });
        }
        if tier == first_tier && found.len() == wanted {
            break;
        }
    }
    let mut hits: Vec<SearchHit<'a>> = tiers.into_iter().flatten().collect();
    let has_more = hits.len() > limit;
    hits.truncate(limit);
    SearchSlice { hits, has_more }
}

/// Every hit of `query` in `revision`, in rank order. Unlike [`search_revision`]
/// it has no page: a search across bundles ranks the hits of every bundle
/// together (ADR 0035). The revision's own bounds bound the work.
#[must_use]
pub fn search_hits<'a>(
    revision: &'a TranscriptRevision,
    query: &SearchQuery,
) -> Vec<SearchHit<'a>> {
    let mut matcher = Matcher::new(query);
    let mut hits: Vec<SearchHit<'a>> = revision
        .segments()
        .iter()
        .filter_map(|segment| {
            matcher
                .classify(segment.text().text())
                .map(|tier| SearchHit { segment, tier })
        })
        .collect();
    // A stable sort: inside a tier the hits stay in ordinal order.
    hits.sort_by_key(SearchHit::tier);
    hits
}

/// Segments of `segments` (in start order) that intersect `window`, or all of
/// them without a window.
fn in_window<'a>(
    segments: impl Iterator<Item = &'a TranscriptSegment>,
    window: Option<TimeRange>,
    among: Option<&BTreeSet<TranscriptSegmentId>>,
) -> impl Iterator<Item = &'a TranscriptSegment> {
    segments
        .take_while(move |segment| {
            window.is_none_or(|window| segment.range().start() < window.end())
        })
        .filter(move |segment| window.is_none_or(|window| segment.intersects(window)))
        .filter(move |segment| among.is_none_or(|among| among.contains(segment.id())))
}

/// Classifies texts against one query, reusing its word buffers.
pub(crate) struct Matcher<'q> {
    query: &'q SearchQuery,
    words: Words,
    parts: Words,
}

impl<'q> Matcher<'q> {
    pub(crate) fn new(query: &'q SearchQuery) -> Self {
        Self {
            query,
            words: Words::default(),
            parts: Words::default(),
        }
    }

    pub(crate) fn classify(&mut self, text: &str) -> Option<SearchMatch> {
        let joined = self.words.fill(text, Hyphen::Join);
        if contains_phrase(&self.words, &self.query.phrase) {
            return Some(SearchMatch::Phrase);
        }
        let terms = &self.query.terms;
        if terms
            .iter()
            .all(|term| self.words.iter().any(|word| word == term))
        {
            return Some(SearchMatch::AllTerms);
        }
        // Without a joining hyphen the parts are the words: no third tier, and
        // the parts buffer still holds an earlier text, so it is not read.
        if joined {
            self.parts.fill(text, Hyphen::Split);
            let part = contains_phrase(&self.parts, &self.query.phrase)
                || terms.iter().all(|term| self.is_whole(term, joined));
            if part {
                return Some(SearchMatch::Part);
            }
        }
        self.classify_part_word(joined)
    }

    /// Whether `term` (a normalised query word) is a whole word of the text,
    /// or one of its parts when a hyphen joined two words.
    fn is_whole(&self, term: &str, joined: bool) -> bool {
        self.words.iter().any(|word| word == term)
            || (joined && self.parts.iter().any(|part| part == term))
    }

    /// Tiers 4 to 6, once the whole-word tiers have failed: the tier of the
    /// query word found worst, or `None` when one is not found at all.
    ///
    /// The query words are tried in order and the first one not found ends
    /// the work, so a miss costs at most one scan of the text per query word.
    fn classify_part_word(&self, joined: bool) -> Option<SearchMatch> {
        let mut worst = SearchMatch::WordStart;
        for (term, written) in self.query.terms.iter().zip(&self.query.written) {
            let found = if self.is_whole(term, joined) {
                SearchMatch::WordStart
            } else if written.chars().nth(MIN_PART_WORD_CHARS - 1).is_none() {
                return None;
            } else {
                self.words.find_in_written(written)?
            };
            worst = worst.max(found);
        }
        Some(worst)
    }
}

/// Whether `phrase` (query words joined without spaces) equals a run of
/// consecutive `words` joined without spaces. Words are never empty, so every
/// step consumes part of the phrase and the scan is bounded by the number of
/// words times the phrase length.
fn contains_phrase(words: &Words, phrase: &str) -> bool {
    (0..words.len()).any(|start| {
        let mut rest = phrase;
        for word in words.iter().skip(start) {
            match rest.strip_prefix(word) {
                Some("") => return true,
                Some(remaining) => rest = remaining,
                None => return false,
            }
        }
        false
    })
}

/// What a hyphen between two letters or digits does to the words around it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Hyphen {
    /// It joins them into one word (`ZX-5` is `zx5`): normalisation as the
    /// module documentation states it, used by tiers 1 and 2.
    Join,
    /// It separates them (`ZX-5` is `zx` `5`): the parts the third tier reads.
    Split,
}

/// Reusable buffers holding the normalised words of one text.
///
/// Searching normalises every segment of a revision on each request, so the
/// buffers are kept across segments instead of allocating one string per word.
#[derive(Debug, Default)]
struct Words {
    lowered: Vec<char>,
    /// The written text: lowercased, every separator a space, joining hyphens
    /// and thousands commas removed, number words and decimals as written.
    spaced: String,
    /// Byte offsets in `spaced` where a joining hyphen was removed, ascending:
    /// each begins a hyphen part.
    joins: Vec<usize>,
    text: String,
    bounds: Vec<(usize, usize)>,
}

impl Words {
    /// Normalises `source` into the buffers, and says whether a hyphen joined
    /// two letters or digits (with [`Hyphen::Join`]; always false with
    /// [`Hyphen::Split`]).
    fn fill(&mut self, source: &str, hyphen: Hyphen) -> bool {
        let mut joined = false;
        self.lowered.clear();
        self.lowered
            .extend(source.chars().flat_map(char::to_lowercase));
        self.spaced.clear();
        self.joins.clear();
        for (index, &character) in self.lowered.iter().enumerate() {
            let before = index.checked_sub(1).and_then(|at| self.lowered.get(at));
            let after = self.lowered.get(index + 1);
            let digit = |neighbour: Option<&char>| neighbour.is_some_and(char::is_ascii_digit);
            let alphanumeric =
                |neighbour: Option<&char>| neighbour.is_some_and(|value| value.is_alphanumeric());
            match character {
                ',' if digit(before) && thousands_group_follows(&self.lowered, index) => {}
                '-' if hyphen == Hyphen::Join && alphanumeric(before) && alphanumeric(after) => {
                    joined = true;
                    self.joins.push(self.spaced.len());
                }
                '.' if digit(before) && digit(after) => self.spaced.push('.'),
                other if other.is_alphanumeric() => self.spaced.push(other),
                _ => self.spaced.push(' '),
            }
        }
        self.text.clear();
        self.bounds.clear();
        for word in self.spaced.split_whitespace() {
            let start = self.text.len();
            self.text.push_str(canonical_word(word));
            self.bounds.push((start, self.text.len()));
        }
        joined
    }

    fn len(&self) -> usize {
        self.bounds.len()
    }

    fn iter(&self) -> impl Iterator<Item = &str> {
        self.bounds
            .iter()
            .filter_map(|&(start, end)| self.text.get(start..end))
    }

    /// The written words, one per normalised word and in the same order.
    fn written(&self) -> impl Iterator<Item = &str> {
        self.spaced.split_whitespace()
    }

    /// The best part-word tier in which the written query word `word` occurs
    /// in the written text, or `None` when it does not occur.
    ///
    /// Every occurrence is tried, overlapping ones too, until one begins a
    /// word: an occurrence that cuts into a run of digits does not hide a
    /// later one that does not (`1x1` in `21x1x1`). A written word holds no
    /// space, so an occurrence never spans two words. The work is bounded by
    /// the text's bytes times the occurrences tried, each a substring search.
    fn find_in_written(&self, word: &str) -> Option<SearchMatch> {
        let step = word.chars().next().map_or(1, char::len_utf8);
        let mut best: Option<SearchMatch> = None;
        let mut from = 0;
        while let Some(found) = self.spaced.get(from..).and_then(|rest| rest.find(word)) {
            let start = from + found;
            let tier = self.occurrence_tier(start, start + word.len());
            best = Some(best.map_or(tier, |best| best.min(tier)));
            if tier == SearchMatch::WordStart {
                break;
            }
            from = start + step;
        }
        best
    }

    /// The tier of one occurrence at bytes `start..end` of the written text.
    ///
    /// A run of digits is ASCII digits and the decimal points between them (a
    /// point is kept in the written text only there); a joining hyphen ends
    /// it, so `409` in `E-409` begins a part and `4` in `4-407` is whole.
    fn occurrence_tier(&self, start: usize, end: usize) -> SearchMatch {
        let text = self.spaced.as_bytes();
        let begins_part = |at: usize| self.joins.binary_search(&at).is_ok();
        let in_run = |at: usize| {
            text.get(at)
                .is_some_and(|byte| byte.is_ascii_digit() || *byte == b'.')
        };
        let cuts_run = |at: usize| {
            at.checked_sub(1)
                .is_some_and(|before| in_run(before) && in_run(at) && !begins_part(at))
        };
        if cuts_run(start) || cuts_run(end) {
            SearchMatch::InsideNumber
        } else if start == 0 || text.get(start - 1) == Some(&b' ') || begins_part(start) {
            SearchMatch::WordStart
        } else {
            SearchMatch::InsideWord
        }
    }
}

/// Whether exactly three ASCII digits follow the comma at `index`, then a
/// character that is not an ASCII digit, or the end.
fn thousands_group_follows(characters: &[char], index: usize) -> bool {
    let group = characters.get(index + 1..index + 4);
    group.is_some_and(|digits| digits.iter().all(char::is_ascii_digit))
        && !characters.get(index + 4).is_some_and(char::is_ascii_digit)
}

/// The comparable form of one word: a number word's digits, a decimal by
/// value, or the word itself.
fn canonical_word(word: &str) -> &str {
    if let Some((_, digits)) = NUMBER_WORDS.iter().find(|(name, _)| *name == word) {
        return digits;
    }
    let is_decimal = word.split_once('.').is_some_and(|(whole, fraction)| {
        !whole.is_empty()
            && whole.bytes().all(|byte| byte.is_ascii_digit())
            && !fraction.is_empty()
            && fraction.bytes().all(|byte| byte.is_ascii_digit())
    });
    if is_decimal {
        word.trim_end_matches('0').trim_end_matches('.')
    } else {
        word
    }
}
