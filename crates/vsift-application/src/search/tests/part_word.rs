//! Part-word search through the paging use case (ADR 0018's note of
//! 2026-12-15): which queries changed their cursor digest, the committed
//! worst-case inputs, and the opt-in measurement that times them.
//!
//! The measurement is not run on a developer machine: it runs on a hosted
//! runner or the lab machine, in an optimised build, and is compared with the
//! same cases on the commit before part-word matching:
//!
//! `cargo test --release -p vsift-application --locked --lib -- --ignored --nocapture q18_`

use std::time::{Duration, Instant};

use vsift_domain::{CursorError, CursorToken, PageLimit, SearchMatch, SearchQuery};

use super::{Built, EXPIRES, NOW, TestResult, all_pages, request, revision, s11_texts, session};
use crate::{
    TranscriptQueryError, page_since, search::page_search, search_query_digest,
    transcript::sha256_hex,
};

/// The digest material every query had before part-word matching: revision,
/// unbounded range and normalised words.
fn digest_before_part_words(revision: &str, query: &SearchQuery) -> String {
    let mut material = format!("vsift.search.v1\n{revision}\n-\n-");
    for term in query.terms() {
        material.push('\n');
        material.push_str(term);
    }
    sha256_hex(material.as_bytes())
}

/// Only a query whose written words differ from its normalised ones (a number
/// word, a decimal with trailing zeros) gets a new digest, so `ten` and `10`
/// no longer share cursors; every other query keeps its digest, so a cursor
/// issued before the upgrade still continues.
#[test]
fn only_a_query_whose_written_form_differs_gets_a_new_digest() -> TestResult {
    let revision = revision(&["ten tenants", "10 rows"], 1)?;
    let id = revision.id();
    for kept in ["inves", "AB-731", "r 17", "127.5", "API gateway"] {
        let query = SearchQuery::parse(kept)?;
        assert!(!query.written_form_differs(), "{kept}");
        assert_eq!(
            search_query_digest(id, None, &query)?.as_str(),
            digest_before_part_words(id.as_str(), &query),
            "{kept} keeps its digest"
        );
    }
    let ten = SearchQuery::parse("ten")?;
    let digits = SearchQuery::parse("10")?;
    assert_eq!(ten.terms(), digits.terms());
    assert_ne!(
        search_query_digest(id, None, &ten)?,
        search_query_digest(id, None, &digits)?
    );
    assert_ne!(
        search_query_digest(id, None, &ten)?.as_str(),
        digest_before_part_words(id.as_str(), &ten)
    );
    let decimal = SearchQuery::parse("125.00")?;
    assert_ne!(
        search_query_digest(id, None, &decimal)?,
        search_query_digest(id, None, &SearchQuery::parse("125")?)?
    );
    // A cursor of `10` is another search's for `ten`, and is refused with the
    // existing typed error rather than continuing a different search.
    let session_id = session("0123456789abcdef")?;
    let token = CursorToken::new(
        session_id.clone(),
        1,
        search_query_digest(id, None, &digits)?,
        "1-1",
        EXPIRES,
    )?;
    assert_eq!(
        page_search(
            &session_id,
            &revision,
            &request("ten", 1, Some(token.encode()))?,
            EXPIRES,
            NOW,
        )
        .map(|page| page.hits.len()),
        Err(TranscriptQueryError::Cursor(CursorError::WrongQuery))
    );
    // `ten` finds `tenants` inside a word; `10` finds only the number.
    let found = |text: &str| -> Built<Vec<(SearchMatch, u32)>> {
        all_pages(&session_id, &revision, request(text, 20, None)?)
    };
    assert_eq!(
        found("ten")?,
        [(SearchMatch::Phrase, 1), (SearchMatch::Phrase, 2)]
    );
    assert_eq!(found("tenant")?, [(SearchMatch::WordStart, 1)]);
    assert_eq!(
        found("10")?,
        [(SearchMatch::Phrase, 1), (SearchMatch::Phrase, 2)]
    );
    Ok(())
}

/// The letters the worst-case text is written in; `z` is left out, so a query
/// word holding it is never found.
const SHORT_LETTERS: &[u8] = b"abcdefghijklmnopqrstuvwxy";

/// Sixteen query words, the most a query may have: the worst-case segment
/// holds the first fifteen only at its end, each inside a longer word, and
/// never the last.
const WORST_CASE_QUERY: &str = "qab qac qad qae qaf qag qah qai qaj qak qal qam qan qao qap zq";

/// The hit-heavy query: two letters, found in every worst-case segment, in
/// several tiers.
const HIT_HEAVY_QUERY: &str = "qa";

/// The committed worst case of ADR 0018's note of 2026-12-15: a segment of at
/// most `bytes` bytes of one- to three-letter words (deterministic in `seed`),
/// ending with the first fifteen words of [`WORST_CASE_QUERY`], each inside a
/// longer word. The query's last word is absent, so a search classifies every
/// segment through all six tiers and scans the whole text for each of the
/// sixteen query words before it misses: the most a segment can cost.
fn worst_case_text(seed: u32, bytes: usize) -> String {
    let tail = WORST_CASE_QUERY
        .split(' ')
        .take(15)
        .fold(String::new(), |mut tail, word| {
            tail.push_str(" x");
            tail.push_str(word);
            tail
        });
    let mut state = u64::from(seed).wrapping_mul(6_364_136_223_846_793_005) | 1;
    let mut text = String::with_capacity(bytes);
    while text.len() + tail.len() + 4 <= bytes {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        let length = 1 + usize::try_from((state >> 33) % 3).unwrap_or(0);
        if !text.is_empty() {
            text.push(' ');
        }
        for offset in 0..length {
            let pick = usize::try_from((state >> (40 + 6 * offset)) % 25).unwrap_or(0);
            text.push(char::from(SHORT_LETTERS.get(pick).copied().unwrap_or(b'a')));
        }
    }
    text.push_str(&tail);
    text
}

/// `segments` worst-case segments at the 4,096-byte cue bound.
fn worst_case_texts(segments: u32) -> Vec<String> {
    (1..=segments)
        .map(|seed| worst_case_text(seed, 4_096))
        .collect()
}

/// The worst case at a small scale, so the default suite checks what the
/// timing run measures: the sixteen-word miss finds nothing, the same query
/// without its absent word finds every segment, and the hit-heavy two-letter
/// query finds every segment, paged completely.
#[test]
fn the_committed_worst_case_misses_everywhere_and_the_two_letter_query_hits_everywhere()
-> TestResult {
    let texts = worst_case_texts(40);
    for text in &texts {
        assert!(text.len() <= 4_096 && text.len() > 4_000, "{}", text.len());
    }
    let borrowed: Vec<&str> = texts.iter().map(String::as_str).collect();
    let revision = revision(&borrowed, 1)?;
    let session_id = session("0123456789abcdef")?;
    let miss = SearchQuery::parse(WORST_CASE_QUERY)?;
    assert_eq!(miss.terms().len(), vsift_domain::MAX_SEARCH_TERMS);
    assert_eq!(
        all_pages(&session_id, &revision, request(WORST_CASE_QUERY, 20, None)?)?,
        []
    );
    let without_last = WORST_CASE_QUERY.trim_end_matches(" zq");
    assert_eq!(
        all_pages(&session_id, &revision, request(without_last, 100, None)?)?.len(),
        texts.len()
    );
    let heavy = all_pages(&session_id, &revision, request(HIT_HEAVY_QUERY, 7, None)?)?;
    assert_eq!(heavy.len(), texts.len());
    let mut sorted = heavy.clone();
    sorted.sort_unstable();
    assert_eq!(sorted, heavy, "rank order");
    Ok(())
}

/// The p95 of `durations`, by nearest rank.
fn p95(durations: &[Duration]) -> Duration {
    let mut sorted = durations.to_vec();
    sorted.sort_unstable();
    let rank = (sorted.len() * 95).div_ceil(100).saturating_sub(1);
    sorted.get(rank).copied().unwrap_or_default()
}

/// Times the first page of each query over `texts`, five times each, and
/// prints the p95 and the slowest: the classifier's cost, without the
/// record read the engine's S-11 test adds.
fn time_first_pages(case: &str, texts: &[String], queries: &[&str]) -> TestResult {
    let borrowed: Vec<&str> = texts.iter().map(String::as_str).collect();
    let revision = revision(&borrowed, 1)?;
    let session_id = session("0123456789abcdef")?;
    for query in queries {
        let mut durations = Vec::new();
        let mut hits = 0;
        for _ in 0..5 {
            let started = Instant::now();
            let page = page_search(
                &session_id,
                &revision,
                &request(query, 20, None)?,
                EXPIRES,
                NOW,
            )?;
            durations.push(started.elapsed());
            hits = page.hits.len();
        }
        println!(
            "Q18 {case}, query {query:?}: first page of {hits} hits, p95 {} ms, max {} ms ({})",
            p95(&durations).as_millis(),
            durations
                .iter()
                .max()
                .copied()
                .unwrap_or_default()
                .as_millis(),
            if cfg!(debug_assertions) {
                "unoptimised build"
            } else {
                "optimised build"
            }
        );
    }
    Ok(())
}

/// S-11 extended (ADR 0018's note of 2026-12-15): the 20,000-segment S-11
/// revision with a query of every kind (`r 17` is the baseline the commit
/// before part-word matching also runs), then the worst case at the import
/// bound: 20,000 segments of 4,096 bytes, the sixteen-word miss and the
/// hit-heavy two-letter query.
#[test]
#[ignore = "opt-in Q18 measurement; run with --release --ignored --nocapture"]
fn q18_part_word_search_cost_at_the_import_bound() -> TestResult {
    time_first_pages(
        "S-11, 20000 segments",
        &s11_texts(),
        &["r 17", "segm", "ynth", "inves"],
    )?;
    time_first_pages(
        "worst case, 20000 segments of 4096 bytes",
        &worst_case_texts(20_000),
        &[WORST_CASE_QUERY, HIT_HEAVY_QUERY],
    )
}

/// A `--since` read walks the segments in start order (ADR 0033), not rank
/// order, so part-word hits come between whole-word ones with their tier, and
/// a page cut by its limit can hold part-word hits only: a reader that wants
/// whole words reads `match` (ADR 0018's note of 2026-12-15).
#[test]
fn a_since_read_gives_part_word_hits_in_start_order_with_their_tier() -> TestResult {
    let revision = revision(
        &[
            "the investigation began",
            "invest now",
            "nothing here",
            "we reinvest",
            "invest again",
        ],
        1,
    )?;
    let session = session("0123456789abcdef")?;
    let query = SearchQuery::parse("invest")?;
    let page = page_since(
        &session,
        &revision,
        0,
        None,
        Some(&query),
        PageLimit::new(100)?,
        EXPIRES,
    )?;
    let tiers: Vec<_> = page
        .segments
        .iter()
        .map(|(segment, tier)| (segment.text().text().to_owned(), *tier))
        .collect();
    assert_eq!(
        tiers,
        [
            (
                "the investigation began".to_owned(),
                Some(SearchMatch::WordStart)
            ),
            ("invest now".to_owned(), Some(SearchMatch::Phrase)),
            ("we reinvest".to_owned(), Some(SearchMatch::InsideWord)),
            ("invest again".to_owned(), Some(SearchMatch::Phrase)),
        ]
    );
    let first = page_since(
        &session,
        &revision,
        0,
        None,
        Some(&query),
        PageLimit::new(1)?,
        EXPIRES,
    )?;
    assert_eq!(first.segments.len(), 1);
    assert!(first.more);
    assert!(
        first
            .segments
            .iter()
            .all(|(_, tier)| *tier == Some(SearchMatch::WordStart))
    );
    Ok(())
}
