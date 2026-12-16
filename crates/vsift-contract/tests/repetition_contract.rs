//! Conformance of the reading rule for recogniser loops (#678, L-276): a read
//! or search over a stretch where the recogniser wrote the same words again
//! and again is `partial` with the reason `repetition_suspected`, lists the
//! stretch in `transcript_coverage.repetition_suspected_ranges`, and marks
//! each flagged segment `repetition_suspected: true`, in both views and in
//! the evidence stream. Nothing is hidden and nothing is a gap; an answer with
//! no such stretch is what it was.

use std::{fs, io, num::NonZeroU16, num::NonZeroU32, path::PathBuf};

use jsonschema::{Retrieve, Uri};
use serde_json::Value;
use vsift_application::{
    SearchPageRequest, TranscriptPageRequest, page_search, page_transcript,
    whole_file_source_segment,
};
use vsift_contract::{
    EvidenceStream as _, LifecycleResponse, MAX_COVERAGE_RANGES, REPETITION_SUSPECTED_REASON,
    REPETITION_SUSPECTED_WARNING, ResultView, SearchEvidenceStream, SearchPresentation,
    TranscriptEvidenceStream, TranscriptPresentation, UNTRANSCRIBED_READ_WARNING,
    UNTRANSCRIBED_SEARCH_WARNING, search_response_with_view, transcript_get_response,
};
use vsift_domain::{
    AsrChunkOutcome, AsrChunkRecord, AsrDecodingProfile, AsrModel, AsrModelProfile, AsrProvider,
    AsrProviderBuild, AsrRun, AsrRunParts, ChunkPlan, ChunkTime, Confidence, CueText, MediaTime,
    PageLimit, ProviderEndTrim, SearchQuery, SegmentOrigin, SessionId, Sha256Hex, SourceId,
    TimeAnchors, TimeRange, TranscriptRevision, TranscriptRevisionId, TranscriptRevisionParts,
    TranscriptSegment, TranscriptSegmentId, TranscriptSegmentParts, TranscriptWarnings,
    plan_chunks,
};

type TestResult = Result<(), Box<dyn std::error::Error>>;
type Built<T> = Result<T, Box<dyn std::error::Error>>;

const SESSION: &str = "ses_0123456789abcdef0123456789abcdef";
const SOURCE_SHA256: &str = "4f5e6d7c8b9a0f1e2d3c4b5a69788796a5b4c3d2e1f00f1e2d3c4b5a69788796";
const WHISPER_SHA256: &str = "95e3c0b0e778ad9499eb0125f97c1dcf437dd9eb4ea77050b043574f93c2631d";
const BASE_MODEL_SHA256: &str = "60ed5bc3dd14eea856493d334349b405782ddcaf0028d4b5df4088345fba2efe";
const EXPIRES_AT: &str = "2026-09-25T00:00:00Z";
const CURSOR_EXPIRES_US: u64 = 1_790_294_400_000_000;
const NOW_US: u64 = 1_790_208_000_000_000;
const SECOND: u64 = 1_000_000;
const SCHEMA_BASE: &str = "https://vsift.dev/schemas/v1/";

/// The sentence of A1's finding on a rally recording, written once a second.
const COPY: &str = "I don't know if it's true.";

fn repository(relative: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(relative)
}

fn load(relative_path: &str) -> Built<Value> {
    Ok(serde_json::from_str(&fs::read_to_string(
        repository("schemas/v1").join(relative_path),
    )?)?)
}

/// Writes `value` over an example when `VSIFT_REGENERATE_CONTRACT_EXAMPLES=1`,
/// then compares it with the committed file.
fn assert_example(name: &str, value: &Value) -> TestResult {
    let path = repository("schemas/v1/examples").join(name);
    if std::env::var("VSIFT_REGENERATE_CONTRACT_EXAMPLES").is_ok_and(|flag| flag == "1") {
        fs::write(&path, format!("{}\n", serde_json::to_string_pretty(value)?))?;
    }
    assert_eq!(*value, load(&format!("examples/{name}"))?, "{name}");
    Ok(())
}

struct PublishedSchemas;

impl Retrieve for PublishedSchemas {
    fn retrieve(
        &self,
        uri: &Uri<String>,
    ) -> Result<Value, Box<dyn std::error::Error + Send + Sync>> {
        let name = uri
            .as_str()
            .strip_prefix(SCHEMA_BASE)
            .filter(|name| !name.contains(['/', '\\']))
            .ok_or_else(|| format!("unpublished schema reference: {uri}"))?;
        Ok(serde_json::from_str(&fs::read_to_string(
            repository("schemas/v1").join(name),
        )?)?)
    }
}

fn validate(schema_path: &str, instance: &Value) -> TestResult {
    let schema = load(schema_path)?;
    jsonschema::options()
        .with_retriever(PublishedSchemas)
        .build(&schema)?
        .validate(instance)
        .map_err(|error| io::Error::other(format!("{schema_path}: {error}")))?;
    Ok(())
}

fn range(from: u64, to: u64) -> Built<TimeRange> {
    Ok(TimeRange::new(
        MediaTime::from_micros(from),
        MediaTime::from_micros(to),
    )?)
}

fn seconds(from: u64, to: u64) -> Built<TimeRange> {
    range(from * SECOND, to * SECOND)
}

/// A local-recognition revision of a `duration_s` second recording, whose run
/// transcribed `covered` chunk by chunk, holding `segments` (`(start_s, end_s,
/// text)`, in start order), each recognised in the first chunk that holds it.
fn recognised(
    duration_s: u64,
    covered: TimeRange,
    segments: &[(u64, u64, String)],
) -> Built<TranscriptRevision> {
    let source_id = SourceId::from_sha256(SOURCE_SHA256)?;
    let source =
        whole_file_source_segment(&source_id, MediaTime::from_micros(duration_s * SECOND))?;
    let planned = plan_chunks(source.id(), covered, ChunkPlan::R0)?;
    let windows: Vec<TimeRange> = planned
        .iter()
        .map(vsift_domain::PlannedChunk::window)
        .collect();
    let run = AsrRun::new(AsrRunParts {
        provider: AsrProviderBuild::new(AsrProvider::WhisperCpp, Sha256Hex::parse(WHISPER_SHA256)?),
        model: AsrModel::new(AsrModelProfile::Base, Sha256Hex::parse(BASE_MODEL_SHA256)?),
        decoding: AsrDecodingProfile::CURRENT,
        plan: ChunkPlan::R0,
        threads: NonZeroU16::new(4).ok_or("zero")?,
        audio_stream: 1,
        chunks: planned
            .into_iter()
            .map(|chunk| {
                let audio = chunk.window();
                AsrChunkRecord::new(chunk, AsrChunkOutcome::Transcribed { audio })
            })
            .collect(),
    })?;
    let mut built = Vec::new();
    for (ordinal, (start_s, end_s, text)) in (1_u32..).zip(segments) {
        let segment_range = seconds(*start_s, *end_s)?;
        let (chunk, window) = (0_u32..)
            .zip(&windows)
            .find(|(_, window)| {
                window.start() <= segment_range.start() && segment_range.end() <= window.end()
            })
            .ok_or("no chunk holds the segment")?;
        let audio_start = window.start().as_micros();
        built.push(TranscriptSegment::new(TranscriptSegmentParts {
            id: TranscriptSegmentId::parse(format!("tsg_{ordinal:032x}"))?,
            ordinal: NonZeroU32::new(ordinal).ok_or("zero")?,
            range: segment_range,
            text: CueText::new(text.clone(), text.clone())?,
            speaker: None,
            confidence: Confidence::unknown(),
            origin: SegmentOrigin::Asr {
                chunk,
                provider_start: ChunkTime::from_micros(
                    segment_range.start().as_micros() - audio_start,
                ),
                provider_end: ChunkTime::from_micros(segment_range.end().as_micros() - audio_start),
                trimmed: ProviderEndTrim::Unchanged,
            },
        }));
    }
    Ok(TranscriptRevision::new(TranscriptRevisionParts {
        id: TranscriptRevisionId::parse("trv_6c2f0e4d8a1b3c5e7f9061728394a5b6")?,
        number: NonZeroU32::MIN,
        source_id,
        source_segment: source,
        provenance: vsift_domain::TranscriptProvenance::LocalAsr(run),
        supersedes: None,
        replaced_range: None,
        inherited: Vec::new(),
        carried_untranscribed: Vec::new(),
        unplaced: Vec::new(),
        wordless: Vec::new(),
        language: None,
        segments: built,
        warnings: TranscriptWarnings::default(),
    })?)
}

/// The stand-in rally recording: 60 s, a greeting, four one-second copies of
/// one sentence at 2-6 s, a closing line, and a line clear of them at 40 s.
fn rally() -> Built<TranscriptRevision> {
    let mut segments = vec![(1, 2, "Thank you all for coming.".to_owned())];
    segments.extend((2..6).map(|start| (start, start + 1, COPY.to_owned())));
    segments.push((6, 7, "We will build it together.".to_owned()));
    segments.push((40, 42, "Thank you again, and good night.".to_owned()));
    recognised(60, seconds(0, 60)?, &segments)
}

/// `transcript get` of `window` of `revision` in `view`, as the CLI presents it.
fn get(revision: &TranscriptRevision, window: TimeRange, view: ResultView) -> Built<Value> {
    let session = SessionId::parse(SESSION)?;
    let page = page_transcript(
        &session,
        revision,
        &TranscriptPageRequest {
            range: window,
            limit: PageLimit::new(100)?,
            cursor: None,
        },
        CURSOR_EXPIRES_US,
        NOW_US,
    )?;
    let segments: Vec<TranscriptSegment> = page.segments.into_iter().cloned().collect();
    Ok(serde_json::to_value(transcript_get_response(
        &TranscriptPresentation {
            session_id: &session,
            revision,
            range: window,
            segments: &segments,
            next_cursor: None,
            coverage: &page.coverage,
            growth: vsift_contract::ReadGrowth::default(),
            time_anchors: &TimeAnchors::none(),
        },
        LifecycleResponse::ephemeral(EXPIRES_AT.to_owned()),
        view,
    )?)?)
}

/// The `search` page for `query` over `window` of `revision`, in `view`.
fn search(
    revision: &TranscriptRevision,
    query: &str,
    window: Option<TimeRange>,
    view: ResultView,
) -> Built<Value> {
    let session = SessionId::parse(SESSION)?;
    let query = SearchQuery::parse(query)?;
    let page = page_search(
        &session,
        revision,
        &SearchPageRequest {
            query: query.clone(),
            range: window,
            limit: PageLimit::new(20)?,
            cursor: None,
        },
        CURSOR_EXPIRES_US,
        NOW_US,
    )?;
    Ok(serde_json::to_value(search_response_with_view(
        &SearchPresentation {
            session_id: &session,
            revision,
            query: &query,
            range: window,
            hits: page
                .hits
                .iter()
                .map(|hit| (hit.segment(), hit.tier()))
                .collect(),
            next_cursor: None,
            coverage: &page.coverage,
            screen_text: None,
            growth: vsift_contract::ReadGrowth::default(),
            time_anchors: &TimeAnchors::none(),
        },
        LifecycleResponse::ephemeral(EXPIRES_AT.to_owned()),
        view,
    )?)?)
}

fn items(response: &Value) -> Built<&Vec<Value>> {
    Ok(response["data"]["items"].as_array().ok_or("items")?)
}

/// The text of each item the answer flags.
fn flagged_texts(response: &Value) -> Built<Vec<String>> {
    Ok(items(response)?
        .iter()
        .filter(|item| item["repetition_suspected"] == Value::Bool(true))
        .map(|item| item["display_text"].as_str().unwrap_or_default().to_owned())
        .collect())
}

/// A read over the copies is `partial`, says why in the envelope (a reason
/// that is not a gap), lists the stretch, and flags each copy, in both views;
/// every word is still there.
#[test]
fn a_read_over_a_loop_is_partial_and_flags_each_copy() -> TestResult {
    let revision = rally()?;
    let window = seconds(0, 12)?;
    let full = get(&revision, window, ResultView::Full)?;
    let brief = get(&revision, window, ResultView::Brief)?;
    for response in [&full, &brief] {
        validate("operation-response.schema.json", response)?;
        assert_eq!(response["status"], "partial");
        assert!(response["error"].is_null());
        assert_eq!(
            response["coverage"],
            serde_json::json!({
                "truncated": false,
                "gaps": [],
                "reasons": [REPETITION_SUSPECTED_REASON],
            })
        );
        assert_eq!(
            response["warnings"],
            serde_json::json!([REPETITION_SUSPECTED_WARNING])
        );
        let coverage = &response["data"]["transcript_coverage"];
        assert_eq!(
            coverage["repetition_suspected_ranges"],
            serde_json::json!([{"from_us": 2_000_000, "to_us": 6_000_000}])
        );
        assert_eq!(coverage["untranscribed_ranges"], serde_json::json!([]));
        assert_eq!(
            coverage["transcribed_ranges"],
            serde_json::json!([{"from_us": 0, "to_us": 12_000_000}])
        );
        assert_eq!(items(response)?.len(), 6, "nothing is hidden");
        assert_eq!(flagged_texts(response)?, vec![COPY.to_owned(); 4]);
        // An unflagged item carries no member at all.
        assert!(
            items(response)?
                .iter()
                .filter(|item| item["display_text"] != COPY)
                .all(|item| item.get("repetition_suspected").is_none())
        );
    }
    validate("transcript-get-data.schema.json", &full["data"])?;
    validate("transcript-get-brief-data.schema.json", &brief["data"])?;
    assert_example("transcript-get.repetition.json", &full)?;
    for member in ["status", "warnings", "error", "coverage", "lifecycle"] {
        assert_eq!(brief[member], full[member], "{member}");
    }
    Ok(())
}

/// A read that holds one copy of a run is still told: the rule sees the run
/// whole, and lists only the part of it inside the read.
#[test]
fn a_read_of_one_copy_is_still_told_about_the_run() -> TestResult {
    let revision = rally()?;
    let response = get(
        &revision,
        range(4 * SECOND + SECOND / 2, 5 * SECOND)?,
        ResultView::Brief,
    )?;
    assert_eq!(response["status"], "partial");
    assert_eq!(
        response["data"]["transcript_coverage"]["repetition_suspected_ranges"],
        serde_json::json!([{"from_us": 4_500_000, "to_us": 5_000_000}])
    );
    assert_eq!(flagged_texts(&response)?, [COPY]);
    Ok(())
}

/// A read with no flagged stretch is what it was: `complete`, envelope
/// coverage `null`, no new member and no flag anywhere.
#[test]
fn a_read_clear_of_any_loop_is_unchanged() -> TestResult {
    let revision = rally()?;
    for view in [ResultView::Full, ResultView::Brief] {
        let response = get(&revision, seconds(30, 60)?, view)?;
        assert_eq!(response["status"], "complete");
        assert!(response["coverage"].is_null());
        assert_eq!(response["warnings"], serde_json::json!([]));
        assert!(
            !serde_json::to_string(&response)?.contains("repetition_suspected"),
            "an unflagged answer names nothing new"
        );
    }
    Ok(())
}

/// A search follows its coverage, not its hits: a search over a range that
/// holds a loop is `partial` even when no hit lies in it, exactly as for a
/// gap. A hit inside the loop is flagged; the words are still found.
#[test]
fn a_search_over_a_loop_is_partial_whether_or_not_a_hit_lies_in_it() -> TestResult {
    let revision = rally()?;
    let copies = search(&revision, "if it's true", None, ResultView::Full)?;
    validate("operation-response.schema.json", &copies)?;
    validate("search-data.schema.json", &copies["data"])?;
    assert_eq!(copies["status"], "partial");
    assert_eq!(
        copies["coverage"],
        serde_json::json!({
            "truncated": false,
            "gaps": [],
            "reasons": [REPETITION_SUSPECTED_REASON],
        })
    );
    assert_eq!(
        copies["warnings"],
        serde_json::json!([REPETITION_SUSPECTED_WARNING])
    );
    assert_eq!(flagged_texts(&copies)?, vec![COPY.to_owned(); 4]);
    assert_example("search.repetition.json", &copies)?;

    let brief = search(&revision, "if it's true", None, ResultView::Brief)?;
    validate("search-brief-data.schema.json", &brief["data"])?;
    assert_eq!(flagged_texts(&brief)?, vec![COPY.to_owned(); 4]);

    let elsewhere = search(&revision, "together", None, ResultView::Full)?;
    assert_eq!(elsewhere["status"], "partial");
    assert_eq!(items(&elsewhere)?.len(), 1);
    assert_eq!(flagged_texts(&elsewhere)?, [] as [String; 0]);

    // The same rule as a read: one range, one coverage.
    let read = get(&revision, seconds(0, 60)?, ResultView::Full)?;
    assert_eq!(
        elsewhere["data"]["transcript_coverage"],
        read["data"]["transcript_coverage"]
    );
    assert_eq!(elsewhere["coverage"], read["coverage"]);

    let clear = search(
        &revision,
        "good night",
        Some(seconds(30, 60)?),
        ResultView::Full,
    )?;
    assert_eq!(clear["status"], "complete");
    assert_eq!(
        clear["coverage"],
        serde_json::json!({"truncated": false, "gaps": [], "reasons": []})
    );
    assert!(!serde_json::to_string(&clear)?.contains("repetition_suspected"));
    Ok(())
}

/// `--events jsonl`: each evidence record of a flagged segment carries the
/// flag, and the terminal event states the same status, coverage and member
/// as the page.
#[test]
fn the_evidence_stream_flags_the_same_records() -> TestResult {
    let revision = rally()?;
    let window = seconds(0, 12)?;
    let session = SessionId::parse(SESSION)?;
    let page = page_transcript(
        &session,
        &revision,
        &TranscriptPageRequest {
            range: window,
            limit: PageLimit::new(100)?,
            cursor: None,
        },
        CURSOR_EXPIRES_US,
        NOW_US,
    )?;
    let segments: Vec<TranscriptSegment> = page.segments.iter().copied().cloned().collect();
    let stream = TranscriptEvidenceStream::new(
        &TranscriptPresentation {
            session_id: &session,
            revision: &revision,
            range: window,
            segments: &segments,
            next_cursor: None,
            coverage: &page.coverage,
            growth: vsift_contract::ReadGrowth::default(),
            time_anchors: &TimeAnchors::none(),
        },
        LifecycleResponse::ephemeral(EXPIRES_AT.to_owned()),
    )?;
    let flagged: Vec<Value> = stream
        .records()
        .iter()
        .map(serde_json::to_value)
        .collect::<Result<Vec<_>, _>>()?
        .into_iter()
        .filter(|event| event["record"]["repetition_suspected"] == Value::Bool(true))
        .collect();
    assert_eq!(flagged.len(), 4);
    for event in &flagged {
        validate("evidence-event.schema.json", event)?;
    }
    let terminal = serde_json::to_value(stream.terminal())?;
    let page_response = get(&revision, window, ResultView::Full)?;
    assert_eq!(terminal["result"]["status"], "partial");
    assert_eq!(terminal["result"]["coverage"], page_response["coverage"]);
    assert_eq!(terminal["result"]["warnings"], page_response["warnings"]);
    assert_eq!(
        terminal["result"]["data"]["transcript_coverage"],
        page_response["data"]["transcript_coverage"]
    );

    let query = SearchQuery::parse("true")?;
    let searched = page_search(
        &session,
        &revision,
        &SearchPageRequest {
            query: query.clone(),
            range: None,
            limit: PageLimit::new(20)?,
            cursor: None,
        },
        CURSOR_EXPIRES_US,
        NOW_US,
    )?;
    let search_stream = SearchEvidenceStream::new(
        &SearchPresentation {
            session_id: &session,
            revision: &revision,
            query: &query,
            range: None,
            hits: searched
                .hits
                .iter()
                .map(|hit| (hit.segment(), hit.tier()))
                .collect(),
            next_cursor: None,
            coverage: &searched.coverage,
            screen_text: None,
            growth: vsift_contract::ReadGrowth::default(),
            time_anchors: &TimeAnchors::none(),
        },
        LifecycleResponse::ephemeral(EXPIRES_AT.to_owned()),
    )?;
    assert_eq!(search_stream.records().len(), 4);
    for record in search_stream.records() {
        assert_eq!(
            serde_json::to_value(record)?["record"]["repetition_suspected"],
            true
        );
    }
    let search_terminal = serde_json::to_value(search_stream.terminal())?;
    assert_eq!(search_terminal["result"]["status"], "partial");
    assert_eq!(
        search_terminal["result"]["coverage"]["reasons"],
        serde_json::json!([REPETITION_SUSPECTED_REASON])
    );
    Ok(())
}

/// A read over a gap and a loop says both: the gap keeps `truncated`, its
/// gaps, reason and warning, and the loop's reason and warning follow them.
#[test]
fn a_gap_and_a_loop_are_both_said_and_kept_apart() -> TestResult {
    let mut segments = vec![(1, 2, "Thank you all for coming.".to_owned())];
    segments.extend((2..6).map(|start| (start, start + 1, COPY.to_owned())));
    // The run read only the first 30 s of a 60 s recording.
    let revision = recognised(60, seconds(0, 30)?, &segments)?;
    let read = get(&revision, seconds(0, 60)?, ResultView::Full)?;
    validate("operation-response.schema.json", &read)?;
    assert_eq!(read["status"], "partial");
    assert_eq!(
        read["coverage"],
        serde_json::json!({
            "truncated": true,
            "gaps": ["30000000-60000000"],
            "reasons": ["untranscribed_range", REPETITION_SUSPECTED_REASON],
        })
    );
    assert_eq!(
        read["warnings"],
        serde_json::json!([UNTRANSCRIBED_READ_WARNING, REPETITION_SUSPECTED_WARNING])
    );
    let searched = search(&revision, "coming", None, ResultView::Brief)?;
    assert_eq!(searched["coverage"], read["coverage"]);
    assert_eq!(
        searched["warnings"],
        serde_json::json!([UNTRANSCRIBED_SEARCH_WARNING, REPETITION_SUSPECTED_WARNING])
    );
    Ok(())
}

/// The list is cut at 100 like every coverage list, and `ranges_truncated`
/// says so. Its size bounds what the member adds to the largest page.
#[test]
fn the_list_of_loops_is_cut_at_one_hundred() -> TestResult {
    let mut segments = Vec::new();
    for run in 0..101_u64 {
        let start = run * 4;
        for copy in 0..3 {
            segments.push((
                start + copy,
                start + copy + 1,
                format!("loop number {run} again"),
            ));
        }
        segments.push((start + 3, start + 4, format!("something else {run}")));
    }
    let revision = recognised(600, seconds(0, 600)?, &segments)?;
    let read = get(&revision, seconds(0, 600)?, ResultView::Brief)?;
    let coverage = &read["data"]["transcript_coverage"];
    let listed = coverage["repetition_suspected_ranges"]
        .as_array()
        .ok_or("ranges")?;
    assert_eq!(listed.len(), MAX_COVERAGE_RANGES);
    assert_eq!(coverage["ranges_truncated"], true);
    assert_eq!(
        listed.last(),
        Some(&serde_json::json!({"from_us": 396_000_000, "to_us": 399_000_000}))
    );
    // The envelope names the reason once; it lists no gap for a loop.
    assert_eq!(
        read["coverage"],
        serde_json::json!({
            "truncated": false,
            "gaps": [],
            "reasons": [REPETITION_SUSPECTED_REASON],
        })
    );
    let member = serde_json::to_string(&coverage["repetition_suspected_ranges"])?.len();
    assert!(
        (3_500..=4_500).contains(&member),
        "the member at its bound is {member} characters"
    );
    Ok(())
}
