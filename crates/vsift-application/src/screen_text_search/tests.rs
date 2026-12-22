use std::{collections::BTreeSet, num::NonZeroU32};

use vsift_domain::{
    Confidence, ConfidenceOrigin, CursorError, FrameDimensions, FrameRef, MediaTime, PageLimit,
    ProviderLabel, ReadTarget, ScreenText, ScreenTextFrame, ScreenTextIndex, ScreenTextIndexParts,
    ScreenTextLine, ScreenTextOutcome, ScreenTextProfile, ScreenTextProvider, ScreenTextScope,
    SearchMatch, SearchQuery, SessionId, Sha256Hex, SourceId, TextRegion, TimeBase, TimeRange,
};

use super::{ScreenTextPageRequest, page_screen_text};
use crate::{screen_text_index_id, screen_text_line_id};

type Built<T> = Result<T, Box<dyn std::error::Error>>;
type TestResult = Built<()>;

const SECOND: u64 = 1_000_000;
const EXPIRES: u64 = 2_000_000_000_000_000;
const NOW: u64 = 1_000_000_000_000_000;

fn session() -> Built<SessionId> {
    Ok(SessionId::parse("ses_0123456789abcdef")?)
}

/// The scope every test index is read in.
fn scope() -> Built<ScreenTextScope> {
    let digest = |fill: char| Sha256Hex::parse(fill.to_string().repeat(64));
    Ok(ScreenTextScope {
        session_id: session()?,
        source_id: SourceId::parse(format!("src_sha256_{}", "b".repeat(64)))?,
        stream_index: 0,
        profile: ScreenTextProfile::PpOcrV5LatinV1,
        provider: ScreenTextProvider {
            runner_sha256: digest('1')?,
            runner_version: ProviderLabel::parse("0.1.0")?,
            runtime_version: ProviderLabel::parse("1.31.0")?,
            detector_sha256: digest('2')?,
            recognizer_sha256: digest('3')?,
        },
    })
}

/// An index of `frames` read frames, one a second, each showing `Invoice <n>`
/// at a place of its own, and `Total due` in one place on every frame.
fn index(frames: i64, revision: u32) -> Built<ScreenTextIndex> {
    let scope = scope()?;
    let dimensions = FrameDimensions::new(1280, 720)?;
    let mut read = Vec::new();
    for pts in 0..frames {
        let seconds = u64::try_from(pts)?;
        let line = |ordinal: usize, region: (u32, u32), text: String| -> Built<ScreenTextLine> {
            Ok(ScreenTextLine {
                id: screen_text_line_id(&scope, pts, ordinal)?,
                region: TextRegion::new(region.0, region.1, 200, 20, dimensions)?,
                text: ScreenText::parse(text)?,
                confidence: Confidence::provider_score(
                    9_000,
                    ConfidenceOrigin::ProviderUncalibrated,
                )?,
                origin: vsift_domain::LineOrigin::Recognised,
            })
        };
        read.push(ScreenTextFrame {
            frame: FrameRef {
                stream_index: 0,
                time_base: TimeBase::new(1, 1)?,
                pts,
                time: MediaTime::from_micros(seconds * SECOND),
                dimensions,
            },
            targets: vec![ReadTarget {
                time: MediaTime::from_micros(seconds * SECOND),
                candidate: None,
            }],
            outcome: ScreenTextOutcome::Read {
                lines: vec![
                    line(1, (10, 10), String::from("Total due"))?,
                    line(
                        2,
                        (10, 40 + u32::try_from(pts)? * 25),
                        format!("Invoice {}", 4400 + pts),
                    )?,
                ],
                truncated: false,
                reading: vsift_domain::ScreenTextReading::Complete,
            },
        });
    }
    let number = NonZeroU32::new(revision).ok_or("revision")?;
    Ok(ScreenTextIndex::new(ScreenTextIndexParts {
        id: screen_text_index_id(&scope, number)?,
        revision: number,
        scope,
        period_micros: SECOND,
        frames: read,
        unresolved: Vec::new(),
    })?)
}

fn request(query: &str, limit: u16, cursor: Option<String>) -> Built<ScreenTextPageRequest> {
    Ok(ScreenTextPageRequest {
        query: SearchQuery::parse(query)?,
        range: None,
        limit: PageLimit::new(limit)?,
        cursor,
    })
}

#[test]
fn pages_cover_every_occurrence_once_in_rank_order() -> TestResult {
    let index = index(12, 1)?;
    let session = session()?;
    let mut cursor = None;
    let mut seen = Vec::new();
    loop {
        let page = page_screen_text(
            &session,
            &index,
            &request("invoice", 5, cursor)?,
            EXPIRES,
            NOW,
        )?;
        assert_eq!(page.total_hits, 12);
        seen.extend(page.hits.iter().map(|hit| hit.first.frame.pts));
        match page.next_cursor {
            Some(next) => cursor = Some(next.encode()),
            None => break,
        }
    }
    assert_eq!(seen, (0..12).collect::<Vec<_>>());
    assert_eq!(seen.iter().collect::<BTreeSet<_>>().len(), 12);
    Ok(())
}

#[test]
fn a_line_held_in_one_place_is_one_occurrence_over_its_frames() -> TestResult {
    let index = index(12, 1)?;
    let page = page_screen_text(
        &session()?,
        &index,
        &request("total due", 20, None)?,
        EXPIRES,
        NOW,
    )?;
    assert_eq!(page.total_hits, 1);
    let hit = page.hits.first().ok_or("no hit")?;
    assert_eq!((hit.frames, hit.last_time.as_micros()), (12, 11 * SECOND));
    assert!(page.next_cursor.is_none());
    Ok(())
}

#[test]
fn a_cursor_of_another_query_range_revision_or_session_is_rejected() -> TestResult {
    let first = index(12, 1)?;
    let session = session()?;
    let page = page_screen_text(
        &session,
        &first,
        &request("invoice", 5, None)?,
        EXPIRES,
        NOW,
    )?;
    let cursor = page.next_cursor.ok_or("no cursor")?.encode();
    let other_query = page_screen_text(
        &session,
        &first,
        &request("total", 5, Some(cursor.clone()))?,
        EXPIRES,
        NOW,
    );
    assert_eq!(other_query.err(), Some(CursorError::WrongQuery));
    let mut ranged = request("invoice", 5, Some(cursor.clone()))?;
    ranged.range = Some(TimeRange::new(
        MediaTime::from_micros(0),
        MediaTime::from_micros(5 * SECOND),
    )?);
    assert_eq!(
        page_screen_text(&session, &first, &ranged, EXPIRES, NOW).err(),
        Some(CursorError::WrongQuery)
    );
    let second = index(12, 2)?;
    assert_eq!(
        page_screen_text(
            &session,
            &second,
            &request("invoice", 5, Some(cursor.clone()))?,
            EXPIRES,
            NOW
        )
        .err(),
        Some(CursorError::WrongGeneration)
    );
    assert_eq!(
        page_screen_text(
            &session,
            &first,
            &request("invoice", 5, Some(cursor))?,
            EXPIRES,
            EXPIRES
        )
        .err(),
        Some(CursorError::Expired)
    );
    Ok(())
}

#[test]
fn a_range_searches_only_its_frames() -> TestResult {
    let index = index(12, 1)?;
    let mut ranged = request("invoice", 20, None)?;
    ranged.range = Some(TimeRange::new(
        MediaTime::from_micros(3 * SECOND),
        MediaTime::from_micros(6 * SECOND),
    )?);
    let page = page_screen_text(&session()?, &index, &ranged, EXPIRES, NOW)?;
    let frames: Vec<i64> = page.hits.iter().map(|hit| hit.first.frame.pts).collect();
    assert_eq!(frames, vec![3, 4, 5]);
    Ok(())
}

/// Part of a number is found on screen too, in the last tier, counted by tier
/// on every page, and its `6-<n>` cursor keys page on (ADR 0018's note of
/// 2026-12-15).
#[test]
fn part_word_occurrences_are_counted_by_tier_and_page_on() -> TestResult {
    let index = index(12, 1)?;
    let session = session()?;
    let mut cursor = None;
    let mut seen = Vec::new();
    loop {
        let page = page_screen_text(&session, &index, &request("440", 3, cursor)?, EXPIRES, NOW)?;
        // `Invoice 4400` to `Invoice 4409`; never `4410` or `4411`.
        assert_eq!(page.total_hits, 10);
        assert_eq!(page.total_hits_by_match.get(SearchMatch::InsideNumber), 10);
        assert_eq!(page.total_hits_by_match.total(), 10);
        seen.extend(page.hits.iter().map(|hit| (hit.tier, hit.first.frame.pts)));
        match page.next_cursor {
            Some(next) => {
                assert!(next.last_item_key().starts_with("6-"));
                cursor = Some(next.encode());
            }
            None => break,
        }
    }
    let expected: Vec<(SearchMatch, i64)> = (0..10)
        .map(|pts| (SearchMatch::InsideNumber, pts))
        .collect();
    assert_eq!(seen, expected);
    let mixed = page_screen_text(&session, &index, &request("due", 20, None)?, EXPIRES, NOW)?;
    assert_eq!(mixed.total_hits_by_match.get(SearchMatch::Phrase), 1);
    let voice = page_screen_text(&session, &index, &request("voice", 20, None)?, EXPIRES, NOW)?;
    assert_eq!(voice.total_hits_by_match.get(SearchMatch::InsideWord), 12);
    Ok(())
}

/// A query whose written form equals its normalised one keeps the digest it
/// had before part-word matching, so its cursors continue across the upgrade.
#[test]
fn a_plain_query_keeps_its_digest() -> TestResult {
    let index = index(2, 1)?;
    for kept in ["invoice", "total due", "4407"] {
        let query = SearchQuery::parse(kept)?;
        let mut material = format!("vsift.ocr-search.v1\n{}\n-\n-", index.id().as_str());
        for term in query.terms() {
            material.push('\n');
            material.push_str(term);
        }
        assert_eq!(
            super::screen_text_query_digest(index.id(), None, &query)?.as_str(),
            crate::transcript::sha256_hex(material.as_bytes()),
            "{kept}"
        );
    }
    assert_ne!(
        super::screen_text_query_digest(index.id(), None, &SearchQuery::parse("ten")?)?,
        super::screen_text_query_digest(index.id(), None, &SearchQuery::parse("10")?)?
    );
    Ok(())
}

/// Lines per frame of the crowded index: the per-frame bound.
const CROWDED_LINES: usize = vsift_domain::MAX_SCREEN_TEXT_LINES_PER_FRAME;

/// An index of `frames` read frames, each holding [`CROWDED_LINES`] lines on
/// a 16 by 16 grid, line `n` of frame `pts` reading `text(pts, n)`.
fn crowded_index(frames: i64, text: impl Fn(i64, usize) -> String) -> Built<ScreenTextIndex> {
    let scope = scope()?;
    let dimensions = FrameDimensions::new(1280, 720)?;
    let mut read = Vec::new();
    for pts in 0..frames {
        let seconds = u64::try_from(pts)?;
        let mut lines = Vec::with_capacity(CROWDED_LINES);
        for ordinal in 1..=CROWDED_LINES {
            let cell = u32::try_from(ordinal - 1)?;
            lines.push(ScreenTextLine {
                id: screen_text_line_id(&scope, pts, ordinal)?,
                region: TextRegion::new((cell % 16) * 80, (cell / 16) * 45, 70, 20, dimensions)?,
                text: ScreenText::parse(text(pts, ordinal))?,
                confidence: Confidence::provider_score(
                    9_000,
                    ConfidenceOrigin::ProviderUncalibrated,
                )?,
                origin: vsift_domain::LineOrigin::Recognised,
            });
        }
        read.push(ScreenTextFrame {
            frame: FrameRef {
                stream_index: 0,
                time_base: TimeBase::new(1, 1)?,
                pts,
                time: MediaTime::from_micros(seconds * SECOND),
                dimensions,
            },
            targets: vec![ReadTarget {
                time: MediaTime::from_micros(seconds * SECOND),
                candidate: None,
            }],
            outcome: ScreenTextOutcome::Read {
                lines,
                truncated: false,
                reading: vsift_domain::ScreenTextReading::Complete,
            },
        });
    }
    let number = NonZeroU32::MIN;
    Ok(ScreenTextIndex::new(ScreenTextIndexParts {
        id: screen_text_index_id(&scope, number)?,
        revision: number,
        scope,
        period_micros: SECOND,
        frames: read,
        unresolved: Vec::new(),
    })?)
}

/// Lines that change on every frame never continue a run, so every line is an
/// occurrence of its own; lines that stay put are one occurrence each, over
/// every frame. Both are what the bounded comparison of runs must keep.
#[test]
fn a_crowded_index_keeps_every_occurrence_and_every_run() -> TestResult {
    let session = session()?;
    let changing = crowded_index(8, |pts, line| format!("Row {line} invoice {pts}"))?;
    let page = page_screen_text(
        &session,
        &changing,
        &request("voice", 5, None)?,
        EXPIRES,
        NOW,
    )?;
    assert_eq!(page.total_hits, 8 * CROWDED_LINES);
    assert_eq!(
        page.total_hits_by_match.get(SearchMatch::InsideWord),
        8 * CROWDED_LINES
    );
    let steady = crowded_index(8, |_, line| format!("Row {line} invoice"))?;
    let page = page_screen_text(
        &session,
        &steady,
        &request("voice", 100, None)?,
        EXPIRES,
        NOW,
    )?;
    assert_eq!(page.total_hits, CROWDED_LINES);
    assert!(page.hits.iter().all(|hit| hit.frames == 8));
    Ok(())
}

/// The screen-text case of the Q18 measurement: an index at the 200,000-line
/// bound whose lines change on every frame, searched with a broad part-word
/// query that every line matches. Before the bounded comparison of runs, each
/// line was compared with every run opened before it. Run with
/// `cargo test --release -p vsift-application --locked --lib -- --ignored --nocapture q18_`
/// on a hosted runner or the lab machine, never on a developer machine.
#[test]
#[ignore = "opt-in Q18 measurement; run with --release --ignored --nocapture"]
fn q18_screen_text_search_cost_at_the_line_bound() -> TestResult {
    let frames = i64::try_from(vsift_domain::MAX_SCREEN_TEXT_LINES / CROWDED_LINES)?;
    let index = crowded_index(frames, |pts, line| format!("Row {line} invoice {pts}"))?;
    let session = session()?;
    for query in ["voice", "invoice", "row"] {
        let mut slowest = std::time::Duration::ZERO;
        let mut total = 0;
        for _ in 0..3 {
            let started = std::time::Instant::now();
            let page =
                page_screen_text(&session, &index, &request(query, 20, None)?, EXPIRES, NOW)?;
            slowest = slowest.max(started.elapsed());
            total = page.total_hits;
        }
        println!(
            "Q18 screen text, {frames} frames of {CROWDED_LINES} lines, query {query:?}: \
             {total} occurrences, slowest of 3 {} ms ({})",
            slowest.as_millis(),
            if cfg!(debug_assertions) {
                "unoptimised build"
            } else {
                "optimised build"
            }
        );
    }
    Ok(())
}
