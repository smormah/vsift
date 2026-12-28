//! Conformance of the person's terms (ADR 0040): a run prompted with them
//! names them in `local_asr.prompt_terms`; a segment that holds one, or reads
//! like the list, carries `prompt_flags` in both views, in a search hit and in
//! the evidence stream; an answer holding one carries the fixed warning
//! [`PROMPTED_TERMS_IN_RESULT_WARNING`] and stays `complete`. The warning never
//! names a term. A run without terms is presented exactly as before.

use std::{fs, io, num::NonZeroU16, num::NonZeroU32, path::PathBuf};

use jsonschema::{Retrieve, Uri};
use serde_json::Value;
use vsift_application::{
    SearchPageRequest, TranscriptPageRequest, page_search, page_transcript,
    whole_file_source_segment,
};
use vsift_contract::{
    LifecycleResponse, PROMPTED_TERMS_IN_RESULT_WARNING, ResultView, SearchPresentation,
    TranscriptEvidenceStream, TranscriptPresentation, search_response_with_view,
    transcript_get_response,
};
use vsift_domain::{
    AsrChunkOutcome, AsrChunkRecord, AsrDecodingProfile, AsrModel, AsrModelProfile, AsrProvider,
    AsrProviderBuild, AsrRun, AsrRunParts, ChunkPlan, ChunkTime, Confidence, CueText, MediaTime,
    PageLimit, PromptTerms, ProviderEndTrim, SearchQuery, SegmentOrigin, SessionId, Sha256Hex,
    SourceId, TimeAnchors, TimeRange, TranscriptRevision, TranscriptRevisionId,
    TranscriptRevisionParts, TranscriptSegment, TranscriptSegmentId, TranscriptSegmentParts,
    TranscriptWarnings, plan_chunks,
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

/// The person's terms, as `--terms` takes them.
const TERMS: &str = "Lexeme Forms, SQL, watch list";

/// What the recogniser wrote: a line that holds a term, a line clear of
/// them, the list itself as the prompt can make it write over a pause, and a
/// closing line.
const SAID: [(u64, u64, &str); 4] = [
    (1, 3, "We open Lexeme Forms first."),
    (3, 6, "Then we check the totals."),
    (40, 42, "Lexeme Forms, SQL, watch list."),
    (50, 52, "Thank you, good night."),
];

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

/// A local-recognition revision of a `duration_s` second recording, whose run,
/// prompted with `terms` when given, transcribed `covered` chunk by chunk,
/// holding `segments` (`(start_s, end_s, text)`, in start order), each
/// recognised in the first chunk that holds it.
fn recognised(
    duration_s: u64,
    covered: TimeRange,
    segments: &[(u64, u64, String)],
    terms: Option<PromptTerms>,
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
    })?
    .with_prompt_terms(terms);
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

/// The stand-in meeting: 60 s of [`SAID`], recognised with the terms or
/// without them.
fn meeting(terms: Option<&str>) -> Built<TranscriptRevision> {
    let segments: Vec<(u64, u64, String)> = SAID
        .iter()
        .map(|(start, end, text)| (*start, *end, (*text).to_owned()))
        .collect();
    let terms = terms.map(PromptTerms::parse_list).transpose()?;
    recognised(60, seconds(0, 60)?, &segments, terms)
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

/// Each item's text and its `prompt_flags` (an empty list where absent).
fn flags(response: &Value) -> Built<Vec<(String, Value)>> {
    Ok(items(response)?
        .iter()
        .map(|item| {
            (
                item["display_text"].as_str().unwrap_or_default().to_owned(),
                item.get("prompt_flags")
                    .cloned()
                    .unwrap_or_else(|| serde_json::json!([])),
            )
        })
        .collect())
}

/// The flags of [`SAID`] in order, as a prompted run's read gives them.
fn said_flags() -> Vec<(String, Value)> {
    vec![
        (
            SAID[0].2.to_owned(),
            serde_json::json!(["holds_prompted_term"]),
        ),
        (SAID[1].2.to_owned(), serde_json::json!([])),
        (
            SAID[2].2.to_owned(),
            serde_json::json!(["holds_prompted_term", "prompt_echo"]),
        ),
        (SAID[3].2.to_owned(), serde_json::json!([])),
    ]
}

/// A read of a prompted run names the terms once, in the run, flags the
/// segments the rule picks in both views, and warns without naming a term;
/// the transcript is complete, so the status is too.
#[test]
fn a_read_of_a_prompted_run_flags_its_segments_and_stays_complete() -> TestResult {
    let revision = meeting(Some(TERMS))?;
    let window = seconds(0, 60)?;
    let full = get(&revision, window, ResultView::Full)?;
    let brief = get(&revision, window, ResultView::Brief)?;
    for response in [&full, &brief] {
        validate("operation-response.schema.json", response)?;
        assert_eq!(response["status"], "complete");
        assert!(response["coverage"].is_null());
        assert_eq!(
            response["warnings"],
            serde_json::json!([PROMPTED_TERMS_IN_RESULT_WARNING])
        );
        assert_eq!(flags(response)?, said_flags());
    }
    assert_eq!(
        full["data"]["revision"]["local_asr"]["prompt_terms"],
        serde_json::json!(["Lexeme Forms", "SQL", "watch list"])
    );
    validate("transcript-get-data.schema.json", &full["data"])?;
    validate("transcript-get-brief-data.schema.json", &brief["data"])?;
    assert_example("transcript-get.prompted.json", &full)?;
    for term in ["Lexeme", "SQL", "watch list"] {
        assert!(
            !PROMPTED_TERMS_IN_RESULT_WARNING.contains(term),
            "the warning never names a term"
        );
    }
    Ok(())
}

/// A read whose segments carry no flag has no warning, though its run was
/// prompted: the warning follows what the answer holds.
#[test]
fn a_read_with_no_flagged_segment_has_no_warning() -> TestResult {
    let revision = meeting(Some(TERMS))?;
    let response = get(&revision, seconds(3, 30)?, ResultView::Full)?;
    assert_eq!(response["status"], "complete");
    assert_eq!(response["warnings"], serde_json::json!([]));
    assert!(
        items(&response)?
            .iter()
            .all(|item| item.get("prompt_flags").is_none())
    );
    Ok(())
}

/// A hit inside a flagged segment says so in the hit itself, in both views; a
/// search whose hits carry no flag is unchanged.
#[test]
fn a_search_hit_in_a_flagged_segment_says_so() -> TestResult {
    let revision = meeting(Some(TERMS))?;
    let full = search(&revision, "SQL", None, ResultView::Full)?;
    validate("operation-response.schema.json", &full)?;
    validate("search-data.schema.json", &full["data"])?;
    assert_eq!(full["status"], "complete");
    assert_eq!(
        full["warnings"],
        serde_json::json!([PROMPTED_TERMS_IN_RESULT_WARNING])
    );
    assert_eq!(
        flags(&full)?,
        vec![(
            SAID[2].2.to_owned(),
            serde_json::json!(["holds_prompted_term", "prompt_echo"])
        )]
    );
    assert_example("search.prompted.json", &full)?;

    let brief = search(&revision, "SQL", None, ResultView::Brief)?;
    validate("search-brief-data.schema.json", &brief["data"])?;
    assert_eq!(flags(&brief)?, flags(&full)?);

    let clear = search(&revision, "totals", None, ResultView::Full)?;
    assert_eq!(clear["status"], "complete");
    assert_eq!(clear["warnings"], serde_json::json!([]));
    assert!(!serde_json::to_string(&clear["data"]["items"])?.contains("prompt_flags"));
    Ok(())
}

/// `--events jsonl`: each evidence record of a flagged segment carries its
/// flags, and the terminal event carries the page's warning.
#[test]
fn the_evidence_stream_flags_the_same_records() -> TestResult {
    let revision = meeting(Some(TERMS))?;
    let window = seconds(0, 60)?;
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
    let records: Vec<Value> = stream
        .records()
        .iter()
        .map(serde_json::to_value)
        .collect::<Result<Vec<_>, _>>()?;
    for record in &records {
        validate("evidence-event.schema.json", record)?;
    }
    let streamed: Vec<Value> = records
        .iter()
        .map(|record| {
            record["record"]
                .get("prompt_flags")
                .cloned()
                .unwrap_or_else(|| serde_json::json!([]))
        })
        .collect();
    let expected: Vec<Value> = said_flags().into_iter().map(|(_, flags)| flags).collect();
    assert_eq!(streamed, expected);
    let terminal = serde_json::to_value(stream.terminal())?;
    assert_eq!(terminal["result"]["status"], "complete");
    assert_eq!(
        terminal["result"]["warnings"],
        serde_json::json!([PROMPTED_TERMS_IN_RESULT_WARNING])
    );
    Ok(())
}

/// The same words recognised without terms are presented exactly as before:
/// no member of ADR 0040 anywhere, no warning, even where a line reads like a
/// list of product names.
#[test]
fn an_unprompted_run_is_presented_as_before() -> TestResult {
    let revision = meeting(None)?;
    let read = get(&revision, seconds(0, 60)?, ResultView::Full)?;
    let hit = search(&revision, "SQL", None, ResultView::Full)?;
    for response in [&read, &hit] {
        assert_eq!(response["status"], "complete");
        assert_eq!(response["warnings"], serde_json::json!([]));
        let text = serde_json::to_string(response)?;
        assert!(!text.contains("prompt_flags"), "no flag");
        assert!(!text.contains("prompt_terms"), "no terms");
    }
    Ok(())
}
