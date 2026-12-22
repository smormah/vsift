//! Conformance of the language flag (story Q23, #539): a segment whose run
//! doubted its language carries `language_suspected: true` and the language it was first heard
//! as (`language_heard`) in both views, in a
//! search hit and in the evidence stream; the read or search is `partial` with
//! the reason [`LANGUAGE_SUSPECTED_REASON`], the stretches in
//! `transcript_coverage.language_suspected_ranges` and one fixed warning,
//! exactly as for suspected repetition: no gap, nothing truncated. The run says
//! which language a person gave and how many chunks were recognised again. A
//! run with no doubt is presented exactly as before.

use std::{fs, io, num::NonZeroU16, num::NonZeroU32, path::PathBuf};

use jsonschema::{Retrieve, Uri};
use serde_json::Value;
use vsift_application::{
    SearchPageRequest, TranscriptPageRequest, page_search, page_transcript,
    whole_file_source_segment,
};
use vsift_contract::{
    LANGUAGE_SUSPECTED_REASON, LANGUAGE_SUSPECTED_WARNING, LifecycleResponse, ResultView,
    SearchPresentation, TranscriptEvidenceStream, TranscriptPresentation,
    search_response_with_view, transcript_get_response,
};
use vsift_domain::{
    AsrChunkOutcome, AsrChunkRecord, AsrDecodingProfile, AsrModel, AsrModelProfile, AsrProvider,
    AsrProviderBuild, AsrRun, AsrRunParts, ChunkLanguage, ChunkPlan, ChunkTime, Confidence,
    CueText, DetectionProbability, GivenLanguage, LanguageReading, LanguageSource, MediaTime,
    PageLimit, ProviderEndTrim, SearchQuery, SegmentOrigin, SessionId, Sha256Hex, SourceId,
    SpokenLanguage, TimeAnchors, TimeRange, TranscriptRevision, TranscriptRevisionId,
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

/// What the recogniser wrote, one line in each of the first four chunks and
/// one in the last: English, a line of a chunk that was recognised again,
/// English, a line kept in the other language, English.
const SAID: [(u64, u64, &str); 5] = [
    (1, 3, "We open the list first."),
    (32, 36, "Then we check the totals together."),
    (60, 63, "The report is on the second page."),
    (85, 88, "Toplantıya hoş geldiniz."),
    (106, 108, "Thank you, good night."),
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

/// What the run made of the language of its chunk at `position`.
fn judged(position: usize) -> Built<ChunkLanguage> {
    let turkish = SpokenLanguage::parse("tr").ok_or("no such language")?;
    let english = SpokenLanguage::ENGLISH;
    let heard = |written, millionths| {
        ChunkLanguage::new(
            written,
            turkish,
            DetectionProbability::from_millionths(millionths),
            LanguageReading::Suspected,
        )
    };
    Ok(match position {
        1 => heard(english, 539_012),
        3 => heard(turkish, 912_345),
        _ => ChunkLanguage::new(english, english, None, LanguageReading::AsWritten),
    })
}

/// The stand-in meeting: 110 s of [`SAID`], recognised in five chunks whose
/// languages are `languages`, for a person who gave `given`.
fn meeting(
    languages: impl Fn(usize) -> Built<Option<ChunkLanguage>>,
    given: Option<GivenLanguage>,
) -> Built<TranscriptRevision> {
    let source_id = SourceId::from_sha256(SOURCE_SHA256)?;
    let source = whole_file_source_segment(&source_id, MediaTime::from_micros(110 * SECOND))?;
    let planned = plan_chunks(source.id(), seconds(0, 110)?, ChunkPlan::R0)?;
    let windows: Vec<TimeRange> = planned
        .iter()
        .map(vsift_domain::PlannedChunk::window)
        .collect();
    let mut chunks = Vec::new();
    for (position, chunk) in planned.into_iter().enumerate() {
        let audio = chunk.window();
        chunks.push(
            AsrChunkRecord::new(chunk, AsrChunkOutcome::Transcribed { audio })
                .with_language(languages(position)?),
        );
    }
    let run = AsrRun::new(AsrRunParts {
        provider: AsrProviderBuild::new(AsrProvider::WhisperCpp, Sha256Hex::parse(WHISPER_SHA256)?),
        model: AsrModel::new(AsrModelProfile::Base, Sha256Hex::parse(BASE_MODEL_SHA256)?),
        decoding: AsrDecodingProfile::CURRENT,
        plan: ChunkPlan::R0,
        threads: NonZeroU16::new(4).ok_or("zero")?,
        audio_stream: 1,
        chunks,
    })?
    .with_given_language(given);
    let mut segments = Vec::new();
    for (ordinal, (start_s, end_s, text)) in (1_u32..).zip(SAID) {
        let range = seconds(start_s, end_s)?;
        let (chunk, window) = (0_u32..)
            .zip(&windows)
            .find(|(_, window)| window.start() <= range.start() && range.end() <= window.end())
            .ok_or("no chunk holds the segment")?;
        let audio_start = window.start().as_micros();
        segments.push(TranscriptSegment::new(TranscriptSegmentParts {
            id: TranscriptSegmentId::parse(format!("tsg_{ordinal:032x}"))?,
            ordinal: NonZeroU32::new(ordinal).ok_or("zero")?,
            range,
            text: CueText::new(text.to_owned(), text.to_owned())?,
            speaker: None,
            confidence: Confidence::unknown(),
            origin: SegmentOrigin::Asr {
                chunk,
                provider_start: ChunkTime::from_micros(range.start().as_micros() - audio_start),
                provider_end: ChunkTime::from_micros(range.end().as_micros() - audio_start),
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
        segments,
        warnings: TranscriptWarnings::default(),
    })?)
}

fn doubted(given: Option<GivenLanguage>) -> Built<TranscriptRevision> {
    meeting(|position| judged(position).map(Some), given)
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

/// Whether each item says that its language is in doubt.
fn flags(response: &Value) -> Built<Vec<bool>> {
    items(response)?
        .iter()
        .map(|item| match item.get("language_suspected") {
            None => Ok(false),
            Some(Value::Bool(true)) => Ok(true),
            Some(other) => Err(format!("published as {other}").into()),
        })
        .collect()
}

/// The language each item says it was first heard as.
fn heard(response: &Value) -> Built<Vec<Option<&str>>> {
    Ok(items(response)?
        .iter()
        .map(|item| item.get("language_heard").and_then(Value::as_str))
        .collect())
}

/// What an answer over a doubted stretch says at its top: `partial`, with the
/// one reason, no gap and nothing truncated.
fn assert_doubted(response: &Value) {
    assert_eq!(response["status"], "partial");
    assert_eq!(
        response["coverage"]["reasons"],
        serde_json::json!([LANGUAGE_SUSPECTED_REASON])
    );
    assert_eq!(response["coverage"]["truncated"], false);
    assert_eq!(response["coverage"]["gaps"], serde_json::json!([]));
    assert_eq!(
        response["warnings"],
        serde_json::json!([LANGUAGE_SUSPECTED_WARNING])
    );
}

/// A read marks the segments of the doubted chunks in both views and lists
/// where they are; the time is still transcribed.
#[test]
fn a_read_over_a_doubted_stretch_is_partial_and_says_where() -> TestResult {
    let revision = doubted(None)?;
    let window = seconds(0, 110)?;
    let full = get(&revision, window, ResultView::Full)?;
    let brief = get(&revision, window, ResultView::Brief)?;
    for response in [&full, &brief] {
        validate("operation-response.schema.json", response)?;
        assert_doubted(response);
        assert_eq!(flags(response)?, [false, true, false, true, false]);
        assert_eq!(heard(response)?, [None, Some("tr"), None, Some("tr"), None]);
        let coverage = &response["data"]["transcript_coverage"];
        assert_eq!(
            coverage["language_suspected_ranges"],
            serde_json::json!([
                {"from_us": 32 * SECOND, "to_us": 36 * SECOND},
                {"from_us": 85 * SECOND, "to_us": 88 * SECOND},
            ])
        );
        assert_eq!(coverage["untranscribed_ranges"], serde_json::json!([]));
    }
    validate("transcript-get-data.schema.json", &full["data"])?;
    validate("transcript-get-brief-data.schema.json", &brief["data"])?;
    let run = &full["data"]["revision"]["local_asr"];
    assert_eq!(run["language_decoded_again_chunks"], 1);
    assert!(run.get("given_language").is_none());
    assert!(run.get("language_source").is_none());
    assert_example("transcript-get.language.json", &full)
}

/// A read clear of the doubted stretches is presented as any other.
#[test]
fn a_read_clear_of_the_doubt_is_complete() -> TestResult {
    let response = get(&doubted(None)?, seconds(0, 30)?, ResultView::Full)?;
    assert_eq!(response["status"], "complete");
    assert_eq!(response["warnings"], serde_json::json!([]));
    assert_eq!(flags(&response)?, [false]);
    assert!(
        response["data"]["transcript_coverage"]
            .get("language_suspected_ranges")
            .is_none()
    );
    Ok(())
}

/// A search follows the range it searched, as it does for a gap: `partial`
/// whether or not a hit lies in a doubted stretch, and the hit says so itself.
#[test]
fn a_search_over_a_doubted_stretch_is_partial() -> TestResult {
    let revision = doubted(None)?;
    let full = search(&revision, "totals", None, ResultView::Full)?;
    validate("operation-response.schema.json", &full)?;
    validate("search-data.schema.json", &full["data"])?;
    assert_doubted(&full);
    assert_eq!(flags(&full)?, [true]);
    assert_example("search.language.json", &full)?;

    let brief = search(&revision, "totals", None, ResultView::Brief)?;
    validate("search-brief-data.schema.json", &brief["data"])?;
    assert_eq!(flags(&brief)?, [true]);

    let elsewhere = search(&revision, "report", None, ResultView::Full)?;
    assert_doubted(&elsewhere);
    assert_eq!(flags(&elsewhere)?, [false]);

    let clear = search(&revision, "list", Some(seconds(0, 30)?), ResultView::Full)?;
    assert_eq!(clear["status"], "complete");
    Ok(())
}

/// `--events jsonl`: each evidence record carries its mark and the terminal
/// event the page's status and warning.
#[test]
fn the_evidence_stream_marks_the_same_records() -> TestResult {
    let revision = doubted(None)?;
    let window = seconds(0, 110)?;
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
    let mut marked = Vec::new();
    for record in stream.records() {
        let record = serde_json::to_value(record)?;
        validate("evidence-event.schema.json", &record)?;
        marked.push(record["record"]["language_suspected"] == true);
    }
    assert_eq!(marked, [false, true, false, true, false]);
    let terminal = serde_json::to_value(stream.terminal())?;
    assert_doubted(&terminal["result"]);
    Ok(())
}

/// The language a person gave is on the revision, with whether they gave it for
/// this run or for the one it supersedes.
#[test]
fn a_given_language_is_named_as_given() -> TestResult {
    for (source, published) in [
        (LanguageSource::Given, "given"),
        (LanguageSource::Inherited, "inherited"),
    ] {
        let revision = doubted(Some(GivenLanguage {
            language: SpokenLanguage::ENGLISH,
            source,
        }))?;
        let response = get(&revision, seconds(0, 110)?, ResultView::Full)?;
        validate("transcript-get-data.schema.json", &response["data"])?;
        let run = &response["data"]["revision"]["local_asr"];
        assert_eq!(run["given_language"], "en");
        assert_eq!(run["language_source"], published);
    }
    Ok(())
}

/// A run with no doubt, and one from before the verdict existed, are presented
/// exactly as before: no member of story Q23 anywhere.
#[test]
fn a_run_without_doubt_is_presented_as_before() -> TestResult {
    let english = ChunkLanguage::new(
        SpokenLanguage::ENGLISH,
        SpokenLanguage::ENGLISH,
        None,
        LanguageReading::AsWritten,
    );
    for language in [None, Some(english)] {
        let revision = meeting(|_| Ok(language), None)?;
        for response in [
            get(&revision, seconds(0, 110)?, ResultView::Full)?,
            search(&revision, "totals", None, ResultView::Full)?,
        ] {
            assert_eq!(response["status"], "complete");
            assert_eq!(response["warnings"], serde_json::json!([]));
            let text = serde_json::to_string(&response)?;
            for member in [
                "language_suspected",
                "language_heard",
                "given_language",
                "language_source",
                "language_decoded_again",
            ] {
                assert!(!text.contains(member), "{member}");
            }
        }
    }
    Ok(())
}
