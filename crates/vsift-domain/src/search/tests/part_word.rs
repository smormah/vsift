//! Part-word matching, tiers 4 to 6 (ADR 0018's note of 2026-12-15): what a
//! person typing part of a word expects, the written-form and digit rules, and
//! the rank and paging across all six tiers. The committed worst-case inputs
//! are the application crate's, beside the paging they are timed through.

use std::collections::BTreeSet;

use proptest::{
    prelude::{Strategy, any, prop_assert, prop_assert_eq, proptest},
    sample::Index,
};

use super::{Built, SECOND, TestResult, imported, query, ranked, text_strategy, words};
use crate::{
    PageLimit, SearchMatch, SearchMatchCounts, SearchPosition, SearchQuery, normalise_search_parts,
    normalise_search_written, normalise_search_written_parts, search_revision,
};

/// The step-1 note's table of how a person expects a query to behave, row by
/// row, with the rows ADR 0018's note of 2026-12-15 adds.
#[test]
fn a_query_finds_the_words_it_begins_or_lies_inside() -> TestResult {
    let rows: [(&str, &str, Option<SearchMatch>); 34] = [
        ("inves", "the investigation", Some(SearchMatch::WordStart)),
        ("inves", "an investor", Some(SearchMatch::WordStart)),
        ("inves", "reinvest it", Some(SearchMatch::InsideWord)),
        ("gation", "the investigation", Some(SearchMatch::InsideWord)),
        ("gation", "an obligation", Some(SearchMatch::InsideWord)),
        ("API", "the API", Some(SearchMatch::Phrase)),
        ("API", "the API-Gateway", Some(SearchMatch::Part)),
        ("API", "an apiary", Some(SearchMatch::WordStart)),
        ("gate", "the API-Gateway", Some(SearchMatch::WordStart)),
        ("pigate", "the API-Gateway", Some(SearchMatch::InsideWord)),
        ("ai", "OpenAI", Some(SearchMatch::InsideWord)),
        ("ux", "DevUX", Some(SearchMatch::InsideWord)),
        ("409", "HTTP E409", Some(SearchMatch::InsideWord)),
        ("zx", "error ZX5", Some(SearchMatch::WordStart)),
        ("407", "invoice 4407", Some(SearchMatch::InsideNumber)),
        ("440", "invoice 4407", Some(SearchMatch::InsideNumber)),
        ("4407", "order 204407", Some(SearchMatch::InsideNumber)),
        ("127", "127.50 ms", Some(SearchMatch::InsideNumber)),
        ("50", "127.50 ms", Some(SearchMatch::InsideNumber)),
        ("7.5", "127.50 ms", Some(SearchMatch::InsideNumber)),
        ("e40", "HTTP E409", Some(SearchMatch::InsideNumber)),
        ("40", "HTTP E-409", Some(SearchMatch::InsideNumber)),
        ("048", "2,048 rows", Some(SearchMatch::InsideNumber)),
        ("407", "batch 407b", Some(SearchMatch::WordStart)),
        ("407", "code x407", Some(SearchMatch::InsideWord)),
        ("twen", "twenty-two rows", Some(SearchMatch::WordStart)),
        ("twenty", "twenty-two rows", Some(SearchMatch::Part)),
        ("straß", "Straße", Some(SearchMatch::WordStart)),
        ("東京", "東京都", Some(SearchMatch::WordStart)),
        ("京都", "東京都", Some(SearchMatch::InsideWord)),
        ("京", "東京都", None),
        ("x", "xylophone", None),
        ("missing", "the investigation", None),
        ("vestigations", "the investigation", None),
    ];
    for (text_query, text, tier) in rows {
        assert_eq!(
            query(text_query)?.classify(text),
            tier,
            "{text_query} in {text}"
        );
    }
    let identifiers: Vec<&str> = SearchMatch::ALL
        .iter()
        .map(|tier| tier.identifier())
        .collect();
    assert_eq!(
        identifiers,
        [
            "phrase",
            "all_terms",
            "part",
            "word_start",
            "inside_word",
            "inside_number"
        ]
    );
    Ok(())
}

/// The part-word tiers compare the words as written: a number word is not
/// turned into its digits first, or `ten` could never find `tenant`.
#[test]
fn the_written_form_is_compared_so_number_words_are_found_in_longer_words() -> TestResult {
    let rows: [(&str, &str, Option<SearchMatch>); 10] = [
        ("ten", "the tenant", Some(SearchMatch::WordStart)),
        ("ten", "how often", Some(SearchMatch::InsideWord)),
        ("ten", "pay attention", Some(SearchMatch::InsideWord)),
        ("one", "someone said", Some(SearchMatch::InsideWord)),
        ("four", "the fourth", Some(SearchMatch::WordStart)),
        ("seven", "seventeen rows", Some(SearchMatch::WordStart)),
        ("twel", "twelve rows", Some(SearchMatch::WordStart)),
        // The whole-word tiers still compare canonical words.
        ("ten", "10 rows", Some(SearchMatch::Phrase)),
        ("10", "ten rows", Some(SearchMatch::Phrase)),
        // `10` is written as digits, which no letter word holds.
        ("10", "the tenant", None),
    ];
    for (text_query, text, tier) in rows {
        assert_eq!(
            query(text_query)?.classify(text),
            tier,
            "{text_query} in {text}"
        );
    }
    let ten = query("Ten")?;
    assert_eq!(ten.terms(), ["10"]);
    assert_eq!(ten.written_terms(), ["ten"]);
    assert!(ten.written_form_differs());
    let decimal = query("125.00 E-409")?;
    assert_eq!(decimal.terms(), ["125", "e409"]);
    assert_eq!(decimal.written_terms(), ["125.00", "e409"]);
    assert!(decimal.written_form_differs());
    assert!(!query("inves 127.5 E-409")?.written_form_differs());
    assert_eq!(
        normalise_search_written("Twelve, 125.00 and API-Gateway; 2,048"),
        ["twelve", "125.00", "and", "apigateway", "2048"]
    );
    assert_eq!(
        normalise_search_written_parts("Twelve, 125.00 and API-Gateway; 2,048"),
        ["twelve", "125.00", "and", "api", "gateway", "2048"]
    );
    Ok(())
}

/// A match may not begin or end strictly inside a run of digits in tiers 4
/// and 5; one that does is tier 6. Every occurrence counts, overlapping ones
/// too, so a cut one does not hide a clean one after it.
#[test]
fn the_digit_rule_reads_every_occurrence_and_a_hyphen_ends_a_run() -> TestResult {
    let rows: [(&str, &str, Option<SearchMatch>); 9] = [
        // `1x1` at byte 1 of `21x1x1` cuts `21`; at byte 3 it does not.
        ("1x1", "id 21x1x1", Some(SearchMatch::InsideWord)),
        ("1x1", "id 21x1", Some(SearchMatch::InsideNumber)),
        // The decimal point belongs to the run: `127` in `127.5` is cut.
        ("27", "127.5", Some(SearchMatch::InsideNumber)),
        // A later occurrence at a word start wins over an earlier cut one.
        ("40", "4407 and 40x", Some(SearchMatch::WordStart)),
        // A joining hyphen ends a run: `07` is a whole part of `44-07`.
        ("07", "order 44-07", Some(SearchMatch::Part)),
        ("40", "order 4-407", Some(SearchMatch::InsideNumber)),
        ("4407", "order 4-407", Some(SearchMatch::Phrase)),
        // A letter ends a run.
        ("409", "E409b", Some(SearchMatch::InsideWord)),
        ("b4", "ab45", Some(SearchMatch::InsideNumber)),
    ];
    for (text_query, text, tier) in rows {
        assert_eq!(
            query(text_query)?.classify(text),
            tier,
            "{text_query} in {text}"
        );
    }
    Ok(())
}

/// Each query word must be found; the hit takes the tier of the word found
/// worst. Word order is ignored and two query words may lie in one text word,
/// as `all_terms` already allows.
#[test]
fn a_query_of_several_words_takes_the_tier_of_the_word_found_worst() -> TestResult {
    let rows: [(&str, &str, Option<SearchMatch>); 8] = [
        (
            "inves report",
            "investigation report",
            Some(SearchMatch::WordStart),
        ),
        (
            "report inves",
            "investigation report",
            Some(SearchMatch::WordStart),
        ),
        (
            "inves tig",
            "the investigation",
            Some(SearchMatch::InsideWord),
        ),
        (
            "gation 407",
            "obligation 4407",
            Some(SearchMatch::InsideNumber),
        ),
        ("inves missing", "investigation report", None),
        // A one-character word is found only as a whole word or part.
        ("x inves", "x investigation", Some(SearchMatch::WordStart)),
        ("q inves", "quick investigation", None),
        (
            "5 inves",
            "ZX-5 investigation",
            Some(SearchMatch::WordStart),
        ),
    ];
    for (text_query, text, tier) in rows {
        assert_eq!(
            query(text_query)?.classify(text),
            tier,
            "{text_query} in {text}"
        );
    }
    Ok(())
}

/// Segments matching `407` in each tier a one-word query can reach, out of
/// rank order on purpose.
const TIERED: [&str; 9] = [
    "invoice 4407",
    "code x407",
    "batch 407b",
    "error E-407",
    "order 407",
    "nothing here",
    "again 14407",
    "407 once more",
    "ref 407b2",
];

/// Hits rank by tier, then ordinal; every limit pages the same ranking, and a
/// continuation from any tier but the last reaches lower ordinals of the
/// tiers after it (the "skip to the ordinal" shortcut is the last tier's).
#[test]
fn part_word_hits_rank_after_every_whole_word_hit_and_page_on() -> TestResult {
    let revision = imported(20 * SECOND, &TIERED)?;
    let search = query("407")?;
    let full = ranked(&revision, &search, None);
    assert_eq!(
        full,
        [
            (SearchMatch::Phrase, 5),
            (SearchMatch::Phrase, 8),
            (SearchMatch::Part, 4),
            (SearchMatch::WordStart, 3),
            (SearchMatch::WordStart, 9),
            (SearchMatch::InsideWord, 2),
            (SearchMatch::InsideNumber, 1),
            (SearchMatch::InsideNumber, 7),
        ]
    );
    for limit in 1..=9 {
        let mut after: Option<SearchPosition> = None;
        let mut seen = Vec::new();
        loop {
            let slice = search_revision(&revision, &search, None, after, PageLimit::new(limit)?);
            assert!(slice.hits.len() <= usize::from(limit));
            seen.extend(
                slice
                    .hits
                    .iter()
                    .map(|hit| (hit.tier(), hit.segment().ordinal())),
            );
            match (slice.has_more, slice.hits.last()) {
                (true, Some(last)) => after = Some(last.position()),
                (false, _) => break,
                (true, None) => return Err("more hits but an empty page".into()),
            }
        }
        assert_eq!(seen, full, "limit {limit}");
    }
    let rest = |after: SearchPosition| -> Vec<(SearchMatch, u32)> {
        search_revision(&revision, &search, None, Some(after), PageLimit::DEFAULT)
            .hits
            .iter()
            .map(|hit| (hit.tier(), hit.segment().ordinal()))
            .collect()
    };
    // After the part hit at ordinal 4, the word-start hit at ordinal 3 follows.
    assert_eq!(
        rest(SearchPosition::new(SearchMatch::Part, 4)).first(),
        Some(&(SearchMatch::WordStart, 3))
    );
    assert_eq!(
        rest(SearchPosition::new(SearchMatch::InsideWord, 2)),
        [
            (SearchMatch::InsideNumber, 1),
            (SearchMatch::InsideNumber, 7)
        ]
    );
    assert_eq!(
        rest(SearchPosition::new(SearchMatch::InsideNumber, 1)),
        [(SearchMatch::InsideNumber, 7)]
    );
    assert_eq!(rest(SearchPosition::new(SearchMatch::InsideNumber, 7)), []);
    Ok(())
}

#[test]
fn match_counts_count_each_tier_and_list_every_tier_in_rank_order() {
    let counts = SearchMatchCounts::of([
        SearchMatch::InsideWord,
        SearchMatch::Phrase,
        SearchMatch::InsideWord,
        SearchMatch::InsideNumber,
    ]);
    assert_eq!(counts.get(SearchMatch::Phrase), 1);
    assert_eq!(counts.get(SearchMatch::InsideWord), 2);
    assert_eq!(counts.get(SearchMatch::Part), 0);
    assert_eq!(counts.total(), 4);
    let listed: Vec<(SearchMatch, usize)> = counts.iter().collect();
    assert_eq!(
        listed,
        [
            (SearchMatch::Phrase, 1),
            (SearchMatch::AllTerms, 0),
            (SearchMatch::Part, 0),
            (SearchMatch::WordStart, 0),
            (SearchMatch::InsideWord, 2),
            (SearchMatch::InsideNumber, 1),
        ]
    );
    assert_eq!(SearchMatchCounts::none(), SearchMatchCounts::default());
    assert_eq!(SearchMatchCounts::none().total(), 0);
}

/// An independent statement of tiers 4 to 6 over the published written words
/// (as the fuzz harness states it): try every position of every written word,
/// where the parts of a word begin at the hyphens that joined it.
fn expected_part_word(search: &SearchQuery, text: &str) -> Option<SearchMatch> {
    let whole = words(text);
    let parts = normalise_search_parts(text);
    let written = normalise_search_written(text);
    let mut pieces = normalise_search_written_parts(text).into_iter();
    let located: Vec<(String, BTreeSet<usize>)> = written
        .into_iter()
        .map(|word| {
            let mut starts = BTreeSet::new();
            let mut at = 0;
            while at < word.len() {
                let Some(piece) = pieces.next() else {
                    break;
                };
                starts.insert(at);
                at += piece.len();
            }
            (word, starts)
        })
        .collect();
    let mut worst = SearchMatch::WordStart;
    for (term, written_term) in search.terms().iter().zip(search.written_terms()) {
        let found = if whole.contains(term) || parts.contains(term) {
            SearchMatch::WordStart
        } else if written_term.chars().count() < crate::MIN_PART_WORD_CHARS {
            return None;
        } else {
            located
                .iter()
                .flat_map(|(word, starts)| occurrences(word, starts, written_term))
                .min()?
        };
        worst = worst.max(found);
    }
    Some(worst)
}

fn occurrences(word: &str, starts: &BTreeSet<usize>, wanted: &str) -> Vec<SearchMatch> {
    let bytes = word.as_bytes();
    let run = |at: usize| {
        bytes
            .get(at)
            .is_some_and(|byte| byte.is_ascii_digit() || *byte == b'.')
    };
    let cut =
        |at: usize| at > 0 && at < word.len() && run(at - 1) && run(at) && !starts.contains(&at);
    word.char_indices()
        .map(|(start, _)| start)
        .filter(|&start| {
            word.get(start..)
                .is_some_and(|rest| rest.starts_with(wanted))
        })
        .map(|start| {
            let end = start + wanted.len();
            if cut(start) || cut(end) {
                SearchMatch::InsideNumber
            } else if starts.contains(&start) {
                SearchMatch::WordStart
            } else {
                SearchMatch::InsideWord
            }
        })
        .collect()
}

/// A query cut from the text itself, so part-word hits are common.
fn text_and_query() -> impl Strategy<Value = (String, String)> {
    (text_strategy(), any::<Index>(), 1_usize..10).prop_map(|(text, start, length)| {
        let characters: Vec<char> = text.chars().collect();
        let first = if characters.is_empty() {
            0
        } else {
            start.index(characters.len())
        };
        let cut: String = characters.iter().skip(first).take(length).collect();
        (text, cut)
    })
}

proptest! {
    /// When the whole-word tiers fail, the tier is exactly what the
    /// independent statement of tiers 4 to 6 says.
    #[test]
    fn the_part_word_tiers_are_what_the_written_words_say((text, query_text) in text_and_query()) {
        let Ok(search) = SearchQuery::parse(&query_text) else {
            return Ok(());
        };
        match search.classify(&text) {
            Some(SearchMatch::Phrase | SearchMatch::AllTerms | SearchMatch::Part) => {}
            other => prop_assert_eq!(other, expected_part_word(&search, &text)),
        }
    }

    /// Any piece of two or more characters of a letters-only word is found:
    /// a piece that begins the word no worse than `word_start`, any other no
    /// worse than `inside_word`, and never as part of a number.
    #[test]
    fn every_piece_of_a_word_is_found(
        word in "[a-z]{2,12}",
        start in 0_usize..12,
        length in 2_usize..12,
    ) {
        let end = (start + length).min(word.len());
        let Some(piece) = word.get(start..end).filter(|piece| piece.len() >= 2) else {
            return Ok(());
        };
        let text = format!("before {word} after");
        let Ok(search) = SearchQuery::parse(piece) else {
            return Ok(());
        };
        let found = search.classify(&text);
        prop_assert!(found.is_some(), "{} in {}", piece, text);
        let worst = if start == 0 { SearchMatch::WordStart } else { SearchMatch::InsideWord };
        prop_assert!(found <= Some(worst), "{} in {}: {:?}", piece, text, found);
    }
}

/// The page shortcut is valid only in the last tier: built from rank order,
/// the hits of every tier but the last may lie before a continuation's
/// ordinal. A check that the shortcut did not move with the new tiers.
#[test]
fn the_last_tier_is_the_only_one_a_continuation_skips_in() -> Built<()> {
    assert_eq!(SearchMatch::LAST, SearchMatch::InsideNumber);
    let revision = imported(20 * SECOND, &["x4407", "inves 4407", "4407 again"])?;
    let search = query("407")?;
    let after = SearchPosition::new(SearchMatch::InsideNumber, 1);
    let slice = search_revision(&revision, &search, None, Some(after), PageLimit::DEFAULT);
    let rest: Vec<u32> = slice
        .hits
        .iter()
        .map(|hit| hit.segment().ordinal())
        .collect();
    assert_eq!(rest, [2, 3]);
    Ok(())
}
