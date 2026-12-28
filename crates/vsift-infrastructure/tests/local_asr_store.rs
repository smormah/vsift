//! Local-ASR revisions in session storage (P07 increment 3b): version-2
//! records with carried segments, reading any revision by identity, retained
//! bundles, the private work directory a run holds, and reopening the
//! committed source copy.

use std::{
    env,
    error::Error,
    fs,
    num::{NonZeroU16, NonZeroU32},
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

use vsift_application::{
    AsrRevisionRequest, AsrTranscription, ForegroundSessionPort, ImportedRevisionRequest,
    InitializeSessionStorage, InitializeSessionStorageRequest, RevisionSplice, SessionStorageError,
    build_asr_revision, build_imported_revision, whole_file_source_segment,
};
use vsift_domain::{
    AsrChunkOutcome, AsrChunkRecord, AsrDecodingProfile, AsrModel, AsrModelProfile, AsrProvider,
    AsrProviderBuild, AsrRun, AsrRunParts, ChunkLanguage, ChunkPlan, ChunkTime, CueText,
    DetectionProbability, DurabilityRequirement, GivenLanguage, LanguageReading, LanguageSource,
    LanguageTag, MediaTime, OperationId, PromptTerms, ProviderChunkOutput, ProviderSegment,
    ProviderToken, ProviderTokenKind, SessionArtifactKind, SessionId, Sha256Hex, SourceId,
    SourceSegment, SpokenLanguage, StorageGeneration, TimeRange, TranscriptOffset,
    TranscriptProvenance, TranscriptRevision, TranscriptRevisionId, TranscriptWarningKind,
    TranscriptWarnings, merge_chunks, plan_chunks, validate_chunk_output,
};
use vsift_infrastructure::{
    BundleSourcePolicy, FilesystemSessionStore, SourceError, SourceSnapshot, WhisperOutputLimits,
    decode_transcript_record, encode_transcript_record, parse_whisper_full_json,
    read_supplied_transcript,
};

type TestResult = Result<(), Box<dyn Error>>;
type Built<T> = Result<T, Box<dyn Error>>;

const OWNED_PREFIX: &str = "vsift-local-asr-store-test-";
const OPENED_AT: u64 = 1_000;
const SECOND: u64 = 1_000_000;
const EXAMPLE_SESSION: &str = "ses_0123456789abcdef0123456789abcdef";
const F01_SPEECH_SOURCE: &str =
    "src_sha256_f8222a928243160c8dbf5b1a9bc24277e49ac47c11fe5526826462877678e881";
const WHISPER_SHA256: &str = "95e3c0b0e778ad9499eb0125f97c1dcf437dd9eb4ea77050b043574f93c2631d";
const BASE_MODEL_SHA256: &str = "60ed5bc3dd14eea856493d334349b405782ddcaf0028d4b5df4088345fba2efe";
const Q5_1_MODEL_SHA256: &str = "422f1ae452ade6f30a004d7e5c6a43195e4433bc370bf23fac9cc591f01a8898";
const SMALL_MODEL_SHA256: &str = "1be3a9b2063867b937e64e2ec7483364a79917e157fa98c5d94b5c1fffea987b";
const SMALL_Q5_1_MODEL_SHA256: &str =
    "ae85e4a935d7a567bd102fe55afc16bb595bdb618e11b2fc7591bc08120411bb";

static NEXT_ROOT: AtomicU64 = AtomicU64::new(0);

struct OwnedRoot(PathBuf);

impl OwnedRoot {
    fn new() -> Built<Self> {
        let stamp = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        let sequence = NEXT_ROOT.fetch_add(1, Ordering::Relaxed);
        let path = env::temp_dir().join(format!(
            "{OWNED_PREFIX}{}-{stamp}-{sequence}",
            std::process::id()
        ));
        fs::create_dir(&path)?;
        Ok(Self(path))
    }
}

impl Drop for OwnedRoot {
    fn drop(&mut self) {
        if self
            .0
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.starts_with(OWNED_PREFIX))
        {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
}

fn repository(relative: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(relative)
}

fn load_json(relative: &str) -> Built<serde_json::Value> {
    Ok(serde_json::from_slice(&fs::read(repository(relative))?)?)
}

fn conforms_to_record_schema(instance: &serde_json::Value) -> Built<bool> {
    let schema = load_json("schemas/v1/bundle-transcript-record.schema.json")?;
    Ok(jsonschema::validator_for(&schema)?.is_valid(instance))
}

fn range(from: u64, to: u64) -> Built<TimeRange> {
    Ok(TimeRange::new(
        MediaTime::from_micros(from),
        MediaTime::from_micros(to),
    )?)
}

fn run(source: &SourceSegment, covered: TimeRange, outcome: AsrChunkOutcome) -> Built<AsrRun> {
    run_as(
        AsrModel::new(AsrModelProfile::Base, Sha256Hex::parse(BASE_MODEL_SHA256)?),
        source,
        covered,
        outcome,
    )
}

fn run_as(
    model: AsrModel,
    source: &SourceSegment,
    covered: TimeRange,
    outcome: AsrChunkOutcome,
) -> Built<AsrRun> {
    let planned = plan_chunks(source.id(), covered, ChunkPlan::R0)?;
    Ok(AsrRun::new(AsrRunParts {
        provider: AsrProviderBuild::new(AsrProvider::WhisperCpp, Sha256Hex::parse(WHISPER_SHA256)?),
        model,
        decoding: AsrDecodingProfile::R0V1,
        plan: ChunkPlan::R0,
        threads: NonZeroU16::new(4).ok_or("zero")?,
        audio_stream: 1,
        chunks: planned
            .into_iter()
            .map(|chunk| AsrChunkRecord::new(chunk, outcome))
            .collect(),
    })?)
}

/// A transcription of `covered` whose one chunk heard `output`.
fn heard(
    source: &SourceSegment,
    covered: TimeRange,
    output: ProviderChunkOutput,
) -> Built<AsrTranscription> {
    heard_over(source, covered, covered, output)
}

/// [`heard`] with the chunk's audio decoded over `audio`, which may run a
/// little past `covered` as a real decode can (L-141).
fn heard_over(
    source: &SourceSegment,
    covered: TimeRange,
    audio: TimeRange,
    output: ProviderChunkOutput,
) -> Built<AsrTranscription> {
    let run = run(source, covered, AsrChunkOutcome::Transcribed { audio })?;
    let chunk = run.chunks().first().ok_or("no chunk")?.chunk().clone();
    let (segments, language, warnings) =
        validate_chunk_output(&chunk, audio, source.range(), output)?.into_parts();
    let merged = merge_chunks(&[segments]);
    Ok(AsrTranscription {
        run,
        language,
        segments: merged.segments,
        unplaced: merged.unplaced,
        wordless: merged.wordless,
        warnings,
    })
}

fn recorded_f01() -> Built<ProviderChunkOutput> {
    Ok(parse_whisper_full_json(
        &fs::read(repository(
            "crates/vsift-infrastructure/tests/fixtures/whisper-1.9.2/F01.base.json",
        ))?,
        WhisperOutputLimits::R0,
    )?)
}

/// The F01 speech revisions of the frozen examples: the whole clip from the
/// recorded whisper output, then 5.5-6 s retranscribed as silence.
fn f01_revisions() -> Built<(TranscriptRevision, TranscriptRevision)> {
    let session = SessionId::parse(EXAMPLE_SESSION)?;
    let source_id = SourceId::parse(F01_SPEECH_SOURCE)?;
    let source = whole_file_source_segment(&source_id, MediaTime::from_micros(6 * SECOND))?;
    let first = build_asr_revision(AsrRevisionRequest {
        session_id: &session,
        source_id: &source_id,
        source_segment: &source,
        number: NonZeroU32::MIN,
        transcription: heard(&source, source.range(), recorded_f01()?)?,
        splice: None,
    })?;
    let replaced = first.snap_to_segments(range(5_500_000, 6 * SECOND)?);
    let mut warnings = TranscriptWarnings::default();
    warnings.add(
        TranscriptWarningKind::SilentChunksSkipped,
        1,
        NonZeroU32::MIN,
    );
    let second = build_asr_revision(AsrRevisionRequest {
        session_id: &session,
        source_id: &source_id,
        source_segment: &source,
        number: NonZeroU32::new(2).ok_or("zero")?,
        transcription: AsrTranscription {
            run: run(
                &source,
                replaced,
                AsrChunkOutcome::Silent { audio: replaced },
            )?,
            language: None,
            segments: Vec::new(),
            unplaced: Vec::new(),
            wordless: Vec::new(),
            warnings,
        },
        splice: Some(RevisionSplice {
            base: &first,
            replaced_range: replaced,
        }),
    })?;
    Ok((first, second))
}

#[test]
fn the_frozen_local_asr_record_example_is_the_encoded_spliced_revision() -> TestResult {
    let (_, second) = f01_revisions()?;
    let encoded: serde_json::Value = serde_json::from_slice(&encode_transcript_record(&second)?)?;
    let example = load_json("schemas/v1/examples/bundle-transcript-record.asr.json")?;
    assert!(
        encoded == example,
        "the encoded record differs from the frozen example"
    );
    assert!(conforms_to_record_schema(&example)?);
    assert_eq!(example["schema_version"], 2);
    assert_eq!(
        example["inherited"][0]["provenance"]["local_asr"]["threads"],
        4
    );
    assert!(
        decode_transcript_record(&serde_json::to_vec(&example)?)? == second,
        "the frozen example does not decode to the revision"
    );
    // A revision that carries nothing is written without `inherited`, as in 3a.
    let (first, _) = f01_revisions()?;
    let plain: serde_json::Value = serde_json::from_slice(&encode_transcript_record(&first)?)?;
    assert!(plain.get("inherited").is_none());
    assert!(conforms_to_record_schema(&plain)?);
    Ok(())
}

/// D6: a run with the quantized profile is recorded as `base_q5_1`, conforms
/// to the published record schema and decodes to the same revision. The two
/// `small` profiles (ADR 0017, note of 2026-12-03) do the same under their
/// own identifiers.
#[test]
fn a_quantized_profile_run_round_trips_as_base_q5_1() -> TestResult {
    for (profile, sha256, identifier) in [
        (AsrModelProfile::BaseQ5_1, Q5_1_MODEL_SHA256, "base_q5_1"),
        (AsrModelProfile::Small, SMALL_MODEL_SHA256, "small"),
        (
            AsrModelProfile::SmallQ5_1,
            SMALL_Q5_1_MODEL_SHA256,
            "small_q5_1",
        ),
    ] {
        a_profile_run_round_trips(profile, sha256, identifier)?;
    }
    Ok(())
}

fn a_profile_run_round_trips(
    profile: AsrModelProfile,
    sha256: &str,
    identifier: &str,
) -> TestResult {
    let session = SessionId::parse(EXAMPLE_SESSION)?;
    let source_id = SourceId::parse(F01_SPEECH_SOURCE)?;
    let source = whole_file_source_segment(&source_id, MediaTime::from_micros(6 * SECOND))?;
    let silent = AsrChunkOutcome::Silent {
        audio: source.range(),
    };
    let revision = build_asr_revision(AsrRevisionRequest {
        session_id: &session,
        source_id: &source_id,
        source_segment: &source,
        number: NonZeroU32::MIN,
        transcription: AsrTranscription {
            run: run_as(
                AsrModel::new(profile, Sha256Hex::parse(sha256)?),
                &source,
                source.range(),
                silent,
            )?,
            language: None,
            segments: Vec::new(),
            unplaced: Vec::new(),
            wordless: Vec::new(),
            warnings: TranscriptWarnings::default(),
        },
        splice: None,
    })?;
    let encoded = encode_transcript_record(&revision)?;
    let value: serde_json::Value = serde_json::from_slice(&encoded)?;
    assert_eq!(value["run"]["model_profile"], identifier);
    assert!(conforms_to_record_schema(&value)?);
    assert_eq!(decode_transcript_record(&encoded)?, revision);
    Ok(())
}

/// `0.4.1` (#678, Q7): a run decoded with either profile is stored under its
/// own identifier, conforms to the published record schema and decodes to
/// the same revision. A profile the reader does not know is damage
/// (`INTEGRITY_FAILURE`), which is how a release before `0.4.1` reads an
/// `r0-v2` record (L-044).
#[test]
fn each_decoding_profile_round_trips_and_an_unknown_one_is_damage() -> TestResult {
    let session = SessionId::parse(EXAMPLE_SESSION)?;
    let source_id = SourceId::parse(F01_SPEECH_SOURCE)?;
    let source = whole_file_source_segment(&source_id, MediaTime::from_micros(30 * SECOND))?;
    for decoding in [
        AsrDecodingProfile::R0V1,
        AsrDecodingProfile::R0V2,
        AsrDecodingProfile::R0V3,
    ] {
        let planned = plan_chunks(source.id(), source.range(), ChunkPlan::R0)?;
        let run = AsrRun::new(AsrRunParts {
            provider: AsrProviderBuild::new(
                AsrProvider::WhisperCpp,
                Sha256Hex::parse(WHISPER_SHA256)?,
            ),
            model: AsrModel::new(AsrModelProfile::Base, Sha256Hex::parse(BASE_MODEL_SHA256)?),
            decoding,
            plan: ChunkPlan::R0,
            threads: NonZeroU16::new(4).ok_or("zero")?,
            audio_stream: 1,
            chunks: planned
                .into_iter()
                .map(|chunk| {
                    let audio = chunk.window();
                    AsrChunkRecord::new(chunk, AsrChunkOutcome::Silent { audio })
                })
                .collect(),
        })?;
        let mut warnings = TranscriptWarnings::default();
        warnings.add(
            TranscriptWarningKind::SilentChunksSkipped,
            1,
            NonZeroU32::MIN,
        );
        let revision = build_asr_revision(AsrRevisionRequest {
            session_id: &session,
            source_id: &source_id,
            source_segment: &source,
            number: NonZeroU32::MIN,
            transcription: AsrTranscription {
                run,
                language: None,
                segments: Vec::new(),
                unplaced: Vec::new(),
                wordless: Vec::new(),
                warnings,
            },
            splice: None,
        })?;
        let encoded = encode_transcript_record(&revision)?;
        let value: serde_json::Value = serde_json::from_slice(&encoded)?;
        assert_eq!(value["run"]["decoding_profile"], decoding.identifier());
        assert!(conforms_to_record_schema(&value)?);
        assert_eq!(decode_transcript_record(&encoded)?, revision);

        let mut unknown = value.clone();
        unknown["run"]["decoding_profile"] = serde_json::Value::from("r0-v4");
        assert_eq!(
            decode_transcript_record(&serde_json::to_vec(&unknown)?),
            Err(SessionStorageError::IntegrityFailure)
        );
    }
    Ok(())
}

/// Story Q23: a run stores the language it was given and what it made of each
/// chunk's, conforms to the published record schema and decodes to the same
/// revision; a run with neither writes neither member. Anything no run writes
/// is damage.
#[test]
fn languages_round_trip_and_ones_no_run_wrote_are_damage() -> TestResult {
    let session = SessionId::parse(EXAMPLE_SESSION)?;
    let source_id = SourceId::parse(F01_SPEECH_SOURCE)?;
    let source = whole_file_source_segment(&source_id, MediaTime::from_micros(6 * SECOND))?;
    let plain = heard(&source, source.range(), recorded_f01()?)?;
    let revision_of = |transcription: AsrTranscription| -> Built<TranscriptRevision> {
        Ok(build_asr_revision(AsrRevisionRequest {
            session_id: &session,
            source_id: &source_id,
            source_segment: &source,
            number: NonZeroU32::MIN,
            transcription,
            splice: None,
        })?)
    };
    let judged = |language: Option<ChunkLanguage>, given: Option<GivenLanguage>| {
        let mut transcription = plain.clone();
        let run = &plain.run;
        transcription.run = AsrRun::new(AsrRunParts {
            provider: run.provider().clone(),
            model: run.model().clone(),
            decoding: AsrDecodingProfile::R0V3,
            plan: run.plan(),
            threads: run.threads(),
            audio_stream: run.audio_stream(),
            chunks: run
                .chunks()
                .iter()
                .map(|record| record.clone().with_language(language))
                .collect(),
        })?
        .with_given_language(given);
        revision_of(transcription)
    };
    let without: serde_json::Value =
        serde_json::from_slice(&encode_transcript_record(&judged(None, None)?)?)?;
    assert!(without["run"].get("given_language").is_none());
    assert!(without["run"]["chunks"][0].get("language").is_none());

    let turkish = SpokenLanguage::parse("tr").ok_or("no such language")?;
    let revision = judged(
        Some(ChunkLanguage::new(
            SpokenLanguage::ENGLISH,
            turkish,
            DetectionProbability::from_millionths(539_012),
            LanguageReading::Suspected,
        )),
        Some(GivenLanguage {
            language: SpokenLanguage::ENGLISH,
            source: LanguageSource::Inherited,
        }),
    )?;
    let encoded = encode_transcript_record(&revision)?;
    let value: serde_json::Value = serde_json::from_slice(&encoded)?;
    assert_eq!(
        value["run"]["given_language"],
        serde_json::json!({"language": "en", "source": "inherited"})
    );
    assert_eq!(
        value["run"]["chunks"][0]["language"],
        serde_json::json!({
            "written": "en",
            "heard": "tr",
            "probability_millionths": 539_012,
            "suspected": true
        })
    );
    assert!(conforms_to_record_schema(&value)?);
    assert_eq!(decode_transcript_record(&encoded)?, revision);

    for (pointer, damaged) in [
        ("/run/given_language/language", serde_json::json!("auto")),
        ("/run/given_language/source", serde_json::json!("heard")),
        ("/run/chunks/0/language/written", serde_json::json!("EN")),
        ("/run/chunks/0/language/heard", serde_json::json!("")),
        (
            "/run/chunks/0/language/probability_millionths",
            serde_json::json!(1_000_001),
        ),
    ] {
        let mut changed = value.clone();
        *changed.pointer_mut(pointer).ok_or("no such member")? = damaged;
        assert_eq!(
            decode_transcript_record(&serde_json::to_vec(&changed)?),
            Err(SessionStorageError::IntegrityFailure),
            "{pointer}"
        );
        assert!(!conforms_to_record_schema(&changed)?, "{pointer}");
    }
    Ok(())
}

/// ADR 0040: a run prompted with the person's terms stores them in the order
/// given, conforms to the published record schema and decodes to the same
/// revision; a run without terms writes no `prompt_terms` member. A stored
/// list the domain would refuse, trim or merge is damage.
#[test]
fn prompted_terms_round_trip_and_a_list_no_run_wrote_is_damage() -> TestResult {
    let session = SessionId::parse(EXAMPLE_SESSION)?;
    let source_id = SourceId::parse(F01_SPEECH_SOURCE)?;
    let source = whole_file_source_segment(&source_id, MediaTime::from_micros(6 * SECOND))?;
    let revision_with = |terms: Option<PromptTerms>| -> Built<TranscriptRevision> {
        let mut transcription = heard(&source, source.range(), recorded_f01()?)?;
        transcription.run = transcription.run.with_prompt_terms(terms);
        Ok(build_asr_revision(AsrRevisionRequest {
            session_id: &session,
            source_id: &source_id,
            source_segment: &source,
            number: NonZeroU32::MIN,
            transcription,
            splice: None,
        })?)
    };

    let plain = encode_transcript_record(&revision_with(None)?)?;
    let plain_value: serde_json::Value = serde_json::from_slice(&plain)?;
    assert!(plain_value["run"].get("prompt_terms").is_none());

    let prompted = revision_with(Some(PromptTerms::parse_list("Lexeme Forms, SQL")?))?;
    let encoded = encode_transcript_record(&prompted)?;
    let value: serde_json::Value = serde_json::from_slice(&encoded)?;
    assert_eq!(
        value["run"]["prompt_terms"],
        serde_json::json!(["Lexeme Forms", "SQL"])
    );
    assert!(conforms_to_record_schema(&value)?);
    assert_eq!(decode_transcript_record(&encoded)?, prompted);

    for damaged in [
        serde_json::json!([]),
        serde_json::json!(["Lexeme Forms", "sql", "SQL"]),
        serde_json::json!([" SQL"]),
        serde_json::json!(["a, b"]),
        serde_json::json!(["--"]),
    ] {
        let mut changed = value.clone();
        changed["run"]["prompt_terms"] = damaged;
        assert_eq!(
            decode_transcript_record(&serde_json::to_vec(&changed)?),
            Err(SessionStorageError::IntegrityFailure)
        );
    }
    Ok(())
}

/// #353: a revision with a chunk whose recognised output was unusable stores
/// the outcome `unusable` with its decoded range and the warning
/// `provider_chunks_rejected`, conforms to the published record schema and
/// decodes to the same revision. Every other record is written as before, so
/// only a session that holds such a chunk is unreadable by an earlier release
/// (which reads an unknown outcome as damage), as the record's schema says.
#[test]
fn an_unusable_chunk_round_trips_and_conforms_to_the_record_schema() -> TestResult {
    let session = SessionId::parse(EXAMPLE_SESSION)?;
    let source_id = SourceId::parse(F01_SPEECH_SOURCE)?;
    let source = whole_file_source_segment(&source_id, MediaTime::from_micros(55 * SECOND))?;
    let planned = plan_chunks(source.id(), source.range(), ChunkPlan::R0)?;
    let outcomes = [
        AsrChunkOutcome::Silent {
            audio: planned[0].window(),
        },
        AsrChunkOutcome::Unusable {
            audio: planned[1].window(),
        },
    ];
    let run = AsrRun::new(AsrRunParts {
        provider: AsrProviderBuild::new(AsrProvider::WhisperCpp, Sha256Hex::parse(WHISPER_SHA256)?),
        model: AsrModel::new(AsrModelProfile::Base, Sha256Hex::parse(BASE_MODEL_SHA256)?),
        decoding: AsrDecodingProfile::R0V1,
        plan: ChunkPlan::R0,
        threads: NonZeroU16::new(4).ok_or("zero")?,
        audio_stream: 1,
        chunks: planned
            .into_iter()
            .zip(outcomes)
            .map(|(chunk, outcome)| AsrChunkRecord::new(chunk, outcome))
            .collect(),
    })?;
    let mut warnings = TranscriptWarnings::default();
    warnings.add(
        TranscriptWarningKind::SilentChunksSkipped,
        1,
        NonZeroU32::MIN,
    );
    warnings.add(
        TranscriptWarningKind::ProviderChunksRejected,
        1,
        NonZeroU32::new(2).ok_or("zero")?,
    );
    let revision = build_asr_revision(AsrRevisionRequest {
        session_id: &session,
        source_id: &source_id,
        source_segment: &source,
        number: NonZeroU32::MIN,
        transcription: AsrTranscription {
            run,
            language: None,
            segments: Vec::new(),
            unplaced: Vec::new(),
            wordless: Vec::new(),
            warnings,
        },
        splice: None,
    })?;
    let encoded = encode_transcript_record(&revision)?;
    let value: serde_json::Value = serde_json::from_slice(&encoded)?;
    assert_eq!(value["run"]["chunks"][0]["outcome"], "silent");
    assert_eq!(value["run"]["chunks"][1]["outcome"], "unusable");
    assert_eq!(
        value["run"]["chunks"][1]["audio"],
        serde_json::json!({"start_us": 25_000_000, "end_us": 55_000_000})
    );
    assert!(
        value["warnings"]
            .as_array()
            .ok_or("no warnings")?
            .iter()
            .any(|warning| warning["kind"] == "provider_chunks_rejected" && warning["count"] == 1)
    );
    assert!(conforms_to_record_schema(&value)?);
    assert_eq!(decode_transcript_record(&encoded)?, revision);

    // An unusable chunk is a decoded chunk: without its decoded range, or with
    // one that is not in the chunk's window, the record is damaged.
    let mut without_audio = value.clone();
    without_audio["run"]["chunks"][1]["audio"] = serde_json::Value::Null;
    assert_eq!(
        decode_transcript_record(&serde_json::to_vec(&without_audio)?),
        Err(SessionStorageError::IntegrityFailure)
    );
    Ok(())
}

/// #353: text the earlier revision had inside a part of the replaced range
/// that the run could not read is carried into the new revision, and the
/// stored record reads back. The rule is checked again on reading: a record
/// whose chunk is changed to one that was read leaves the carried segment
/// inside a range the run replaced, which is damage, not a different revision.
#[test]
fn text_kept_in_an_unreadable_part_round_trips_and_is_checked_on_reading() -> TestResult {
    let (first, _) = f01_revisions()?;
    let source = first.source_segment().clone();
    // 1-2 s cuts the first revision's 0-5.26 s segment, so the range widens to
    // all of it; the run could not read it, so the segment is kept.
    let replaced = first.snap_to_segments(range(SECOND, 2 * SECOND)?);
    assert_eq!(replaced, range(0, 5_260_000)?);
    let mut warnings = TranscriptWarnings::default();
    warnings.add(
        TranscriptWarningKind::ProviderChunksRejected,
        1,
        NonZeroU32::MIN,
    );
    let kept = build_asr_revision(AsrRevisionRequest {
        session_id: &SessionId::parse(EXAMPLE_SESSION)?,
        source_id: &SourceId::parse(F01_SPEECH_SOURCE)?,
        source_segment: &source,
        number: NonZeroU32::new(2).ok_or("zero")?,
        transcription: AsrTranscription {
            run: run(
                &source,
                replaced,
                AsrChunkOutcome::Unusable { audio: replaced },
            )?,
            language: None,
            segments: Vec::new(),
            unplaced: Vec::new(),
            wordless: Vec::new(),
            warnings,
        },
        splice: Some(RevisionSplice {
            base: &first,
            replaced_range: replaced,
        }),
    })?;
    assert_eq!(kept.segments().len(), 1);
    assert!(kept.segments()[0].carried_from().is_some());
    assert_eq!(kept.replaced_range(), Some(replaced));

    let encoded = encode_transcript_record(&kept)?;
    let value: serde_json::Value = serde_json::from_slice(&encoded)?;
    assert!(conforms_to_record_schema(&value)?);
    assert_eq!(decode_transcript_record(&encoded)?, kept);
    // The record is committed as a fuzz seed, so the fuzzer starts from a
    // valid record of this kind.
    assert!(
        fs::read(
            repository("crates/vsift-infrastructure/tests/data/transcript_records")
                .join("F01-kept-in-an-unreadable-part.json")
        )? == encoded,
        "regenerate the committed record: the encoder no longer writes its bytes"
    );

    for read_instead in ["transcribed", "silent"] {
        let mut changed = value.clone();
        changed["run"]["chunks"][0]["outcome"] = serde_json::Value::from(read_instead);
        assert_eq!(
            decode_transcript_record(&serde_json::to_vec(&changed)?),
            Err(SessionStorageError::IntegrityFailure),
            "{read_instead}"
        );
    }
    Ok(())
}

/// #353: a revision spliced from one that left a part untranscribed records the
/// part (`carried_untranscribed`), because it keeps the provenance only of the
/// runs whose text it carries and the first run's window would otherwise be
/// counted over it. The record round trips, conforms to the published schema
/// and is checked on reading: the parts are in order, merged, inside the source
/// and outside the replaced range.
#[test]
fn what_an_earlier_revision_left_untranscribed_is_recorded_and_checked_on_reading() -> TestResult {
    let (first, _) = f01_revisions()?;
    let source = first.source_segment().clone();
    let session = SessionId::parse(EXAMPLE_SESSION)?;
    let source_id = SourceId::parse(F01_SPEECH_SOURCE)?;
    let splice = |base: &TranscriptRevision,
                  number: u32,
                  replaced: TimeRange,
                  outcome: AsrChunkOutcome|
     -> Built<TranscriptRevision> {
        Ok(build_asr_revision(AsrRevisionRequest {
            session_id: &session,
            source_id: &source_id,
            source_segment: &source,
            number: NonZeroU32::new(number).ok_or("zero")?,
            transcription: AsrTranscription {
                run: run(&source, replaced, outcome)?,
                language: None,
                segments: Vec::new(),
                unplaced: Vec::new(),
                wordless: Vec::new(),
                warnings: TranscriptWarnings::default(),
            },
            splice: Some(RevisionSplice {
                base,
                replaced_range: replaced,
            }),
        })?)
    };
    // 5.5-6 s could not be read, and there was no text there to keep.
    let unread = range(5_500_000, 6 * SECOND)?;
    let second = splice(
        &first,
        2,
        unread,
        AsrChunkOutcome::Unusable { audio: unread },
    )?;
    assert_eq!(second.carried_untranscribed(), []);
    // A later run over 5.3-5.4 s, far from it, silent.
    let quiet = range(5_300_000, 5_400_000)?;
    let third = splice(&second, 3, quiet, AsrChunkOutcome::Silent { audio: quiet })?;
    assert_eq!(third.carried_untranscribed(), [unread]);

    let encoded = encode_transcript_record(&third)?;
    let value: serde_json::Value = serde_json::from_slice(&encoded)?;
    assert_eq!(
        value["carried_untranscribed"],
        serde_json::json!([{"start_us": 5_500_000, "end_us": 6_000_000}])
    );
    assert!(conforms_to_record_schema(&value)?);
    assert_eq!(decode_transcript_record(&encoded)?, third);
    // A revision that records nothing is written without the member, as before.
    let before: serde_json::Value = serde_json::from_slice(&encode_transcript_record(&second)?)?;
    assert!(before.get("carried_untranscribed").is_none());
    // The record is committed as a fuzz seed.
    assert!(
        fs::read(
            repository("crates/vsift-infrastructure/tests/data/transcript_records")
                .join("F01-untranscribed-carried.json")
        )? == encoded,
        "regenerate the committed record: the encoder no longer writes its bytes"
    );

    for (label, listed) in [
        (
            "into the replaced range",
            serde_json::json!([{"start_us": 5_350_000, "end_us": 6_000_000}]),
        ),
        (
            "beyond the source",
            serde_json::json!([{"start_us": 5_500_000, "end_us": 7_000_000}]),
        ),
        (
            "out of order",
            serde_json::json!([
                {"start_us": 5_500_000, "end_us": 5_700_000},
                {"start_us": 1_000_000, "end_us": 2_000_000}
            ]),
        ),
        (
            "touching",
            serde_json::json!([
                {"start_us": 5_500_000, "end_us": 5_700_000},
                {"start_us": 5_700_000, "end_us": 6_000_000}
            ]),
        ),
    ] {
        let mut changed = value.clone();
        changed["carried_untranscribed"] = listed;
        assert_eq!(
            decode_transcript_record(&serde_json::to_vec(&changed)?),
            Err(SessionStorageError::IntegrityFailure),
            "{label}"
        );
    }
    // A record of a revision that is not spliced carries none.
    let mut plain: serde_json::Value = serde_json::from_slice(&encode_transcript_record(&first)?)?;
    plain["carried_untranscribed"] = serde_json::json!([{"start_us": 1, "end_us": 2}]);
    assert_eq!(
        decode_transcript_record(&serde_json::to_vec(&plain)?),
        Err(SessionStorageError::IntegrityFailure)
    );
    Ok(())
}

/// The revision of the F01 clip of #359's record: two segments kept, at 0.6 and
/// 3.0 s, and between them one rejected for a reversed range at 1.0 s, whose words
/// may lie from there to 3.0 s.
fn revision_with_words_that_no_segment_holds() -> Built<TranscriptRevision> {
    unplaced_words_decoded_as(AsrDecodingProfile::R0V1)
}

/// [`revision_with_words_that_no_segment_holds`] under `decoding`.
fn unplaced_words_decoded_as(decoding: AsrDecodingProfile) -> Built<TranscriptRevision> {
    let session = SessionId::parse(EXAMPLE_SESSION)?;
    let source_id = SourceId::parse(F01_SPEECH_SOURCE)?;
    let source = whole_file_source_segment(&source_id, MediaTime::from_micros(6 * SECOND))?;
    let word = |from_ms: u64, to_ms: u64, words: &str| -> Built<ProviderSegment> {
        Ok(ProviderSegment {
            start: ChunkTime::from_millis(from_ms).ok_or("time")?,
            end: ChunkTime::from_millis(to_ms).ok_or("time")?,
            text: Some(CueText::new(words.to_owned(), words.to_owned())?),
            tokens: Vec::new(),
        })
    };
    let output = ProviderChunkOutput {
        language: LanguageTag::parse("en").ok(),
        segments: vec![
            word(600, 900, "the build is healthy")?,
            word(1_000, 900, "error code E-409")?,
            word(3_000, 3_500, "and the queue is empty")?,
        ],
    };
    let mut transcription = heard(&source, source.range(), output)?;
    transcription.run = AsrRun::new(AsrRunParts {
        provider: transcription.run.provider().clone(),
        model: transcription.run.model().clone(),
        decoding,
        plan: transcription.run.plan(),
        threads: transcription.run.threads(),
        audio_stream: transcription.run.audio_stream(),
        chunks: transcription.run.chunks().to_vec(),
    })?;
    let revision = build_asr_revision(AsrRevisionRequest {
        session_id: &session,
        source_id: &source_id,
        source_segment: &source,
        number: NonZeroU32::MIN,
        transcription,
        splice: None,
    })?;
    assert_eq!(revision.unplaced(), [range(SECOND, 3 * SECOND)?]);
    Ok(revision)
}

/// Story Q23: a record of decoding profile `r0-v2`, the one before languages
/// were decided, reads back with the identity and segments it had, says
/// nothing of a language, and is written again byte for byte.
#[test]
fn a_record_of_the_previous_decoding_profile_reads_back_unchanged() -> TestResult {
    let committed = fs::read(repository(
        "crates/vsift-infrastructure/tests/data/transcript_records/F01-decoding-r0-v2.json",
    ))?;
    let revision = decode_transcript_record(&committed)?;
    assert_eq!(
        revision,
        unplaced_words_decoded_as(AsrDecodingProfile::R0V2)?
    );
    assert_eq!(encode_transcript_record(&revision)?, committed);
    let TranscriptProvenance::LocalAsr(run) = revision.provenance() else {
        return Err("not a run".into());
    };
    assert_eq!(run.given_language(), None);
    assert!(run.chunks().iter().all(|chunk| chunk.language().is_none()));
    Ok(())
}

/// #359: a revision whose run wrote words that no segment holds records where
/// they may lie (`unplaced_ranges`), written only then, so every other record
/// is as it was. The record round trips and conforms to the published schema.
#[test]
fn words_that_no_segment_holds_are_recorded() -> TestResult {
    let revision = revision_with_words_that_no_segment_holds()?;
    let encoded = encode_transcript_record(&revision)?;
    let value: serde_json::Value = serde_json::from_slice(&encoded)?;
    assert_eq!(
        value["unplaced_ranges"],
        serde_json::json!([{"start_us": 1_000_000, "end_us": 3_000_000}])
    );
    // Story Q19: the rejection is recorded with its kind and chunk.
    assert_eq!(
        value["rejected_segments"],
        serde_json::json!([{"chunk_ordinal": 1, "kind": "empty_range", "count": 1}])
    );
    assert!(conforms_to_record_schema(&value)?);
    assert_eq!(decode_transcript_record(&encoded)?, revision);
    // A revision whose run left nothing of the kind is written without the
    // members, byte for byte as before.
    let (first, second) = f01_revisions()?;
    for plain in [&first, &second] {
        let before: serde_json::Value = serde_json::from_slice(&encode_transcript_record(plain)?)?;
        assert!(before.get("unplaced_ranges").is_none());
        assert!(before.get("rejected_segments").is_none());
    }
    // The record is committed as a fuzz seed.
    let committed = repository(
        "crates/vsift-infrastructure/tests/data/transcript_records/F01-words-no-segment-holds.json",
    );
    assert!(
        fs::read(&committed)? == encoded,
        "regenerate the committed record: the encoder no longer writes its bytes"
    );
    Ok(())
}

/// #359: what a record lists as unplaced is checked on reading: the stretches
/// are in order, merged, inside the source and inside what the run covered, and
/// an import has none.
#[test]
fn what_a_record_lists_as_unplaced_is_checked_on_reading() -> TestResult {
    let revision = revision_with_words_that_no_segment_holds()?;
    let value: serde_json::Value = serde_json::from_slice(&encode_transcript_record(&revision)?)?;
    let (_, second) = f01_revisions()?;
    for (label, listed) in [
        (
            "beyond the source",
            serde_json::json!([{"start_us": 5_000_000, "end_us": 7_000_000}]),
        ),
        (
            "out of order",
            serde_json::json!([
                {"start_us": 4_000_000, "end_us": 5_000_000},
                {"start_us": 1_000_000, "end_us": 3_000_000}
            ]),
        ),
        (
            "overlapping",
            serde_json::json!([
                {"start_us": 1_000_000, "end_us": 3_000_000},
                {"start_us": 2_000_000, "end_us": 4_000_000}
            ]),
        ),
        (
            "touching",
            serde_json::json!([
                {"start_us": 1_000_000, "end_us": 3_000_000},
                {"start_us": 3_000_000, "end_us": 4_000_000}
            ]),
        ),
        (
            "empty",
            serde_json::json!([{"start_us": 2_000_000, "end_us": 2_000_000}]),
        ),
        (
            "backwards",
            serde_json::json!([{"start_us": 3_000_000, "end_us": 2_000_000}]),
        ),
    ] {
        let mut changed = value.clone();
        changed["unplaced_ranges"] = listed;
        assert_eq!(
            decode_transcript_record(&serde_json::to_vec(&changed)?),
            Err(SessionStorageError::IntegrityFailure),
            "{label}"
        );
    }
    // Outside the range the record's own run covered: the run of the second
    // revision covers only 5.5 to 6 s.
    let mut outside: serde_json::Value =
        serde_json::from_slice(&encode_transcript_record(&second)?)?;
    outside["unplaced_ranges"] = serde_json::json!([{"start_us": 1_000_000, "end_us": 2_000_000}]);
    assert_eq!(
        decode_transcript_record(&serde_json::to_vec(&outside)?),
        Err(SessionStorageError::IntegrityFailure)
    );
    // Not an empty list: the member is omitted, never written empty. The schema
    // refuses an empty list and the decoder reads it as no stretch, on purpose
    // (as for `carried_untranscribed`): a reader does not refuse a record whose
    // only fault is a list that says nothing.
    let mut empty = value.clone();
    empty["unplaced_ranges"] = serde_json::json!([]);
    assert!(!conforms_to_record_schema(&empty)?);
    assert_eq!(
        decode_transcript_record(&serde_json::to_vec(&empty)?)?.unplaced(),
        []
    );
    // An import is not a run: its record has no such member.
    let mut import: serde_json::Value = serde_json::from_slice(&fs::read(repository(
        "schemas/v1/examples/bundle-transcript-record.json",
    ))?)?;
    import["unplaced_ranges"] = serde_json::json!([{"start_us": 1, "end_us": 2}]);
    assert_eq!(
        decode_transcript_record(&serde_json::to_vec(&import)?),
        Err(SessionStorageError::IntegrityFailure)
    );
    Ok(())
}

/// Story Q19 (S6): a record's breakdown of rejected segments is checked on
/// reading. Its counts add up to the `provider_segments_rejected` warning's,
/// it is in chunk and kind order, it names a chunk of the record's own run that
/// was transcribed, and its kinds are the published ones. A record written
/// before the member existed, with the count alone, still reads.
#[test]
fn a_records_breakdown_of_rejections_is_checked_on_reading() -> TestResult {
    let revision = revision_with_words_that_no_segment_holds()?;
    let value: serde_json::Value = serde_json::from_slice(&encode_transcript_record(&revision)?)?;
    let entry = |chunk: u64, kind: &str, count: u64| serde_json::json!({"chunk_ordinal": chunk, "kind": kind, "count": count});
    for (label, listed) in [
        (
            "more than the count",
            serde_json::json!([entry(1, "empty_range", 2)]),
        ),
        (
            "two entries for one count",
            serde_json::json!([entry(1, "empty_range", 1), entry(1, "end_past_bound", 1)]),
        ),
        (
            "a chunk the run has not",
            serde_json::json!([entry(2, "empty_range", 1)]),
        ),
        ("no chunk", serde_json::json!([entry(0, "empty_range", 1)])),
        (
            "no segment",
            serde_json::json!([entry(1, "empty_range", 0)]),
        ),
        (
            "an unknown kind",
            serde_json::json!([entry(1, "too_quiet", 1)]),
        ),
    ] {
        let mut changed = value.clone();
        changed["rejected_segments"] = listed;
        assert_eq!(
            decode_transcript_record(&serde_json::to_vec(&changed)?),
            Err(SessionStorageError::IntegrityFailure),
            "{label}"
        );
    }
    // Out of order, with a count to match.
    let mut reordered = value.clone();
    reordered["warnings"][0]["count"] = serde_json::json!(2);
    reordered["rejected_segments"] =
        serde_json::json!([entry(1, "end_past_bound", 1), entry(1, "empty_range", 1)]);
    assert_eq!(
        decode_transcript_record(&serde_json::to_vec(&reordered)?),
        Err(SessionStorageError::IntegrityFailure)
    );
    // Written before the breakdown existed: the count alone reads.
    let mut older = value.clone();
    older
        .as_object_mut()
        .ok_or("not an object")?
        .remove("rejected_segments");
    let read = decode_transcript_record(&serde_json::to_vec(&older)?)?;
    assert_eq!(read.warnings().rejected_segments(), []);
    assert_eq!(read.unplaced(), revision.unplaced());
    // An empty list says nothing: the schema refuses it, the decoder reads it
    // as no breakdown, as for `unplaced_ranges`.
    let mut empty = value.clone();
    empty["rejected_segments"] = serde_json::json!([]);
    assert!(!conforms_to_record_schema(&empty)?);
    assert_eq!(
        decode_transcript_record(&serde_json::to_vec(&empty)?)?
            .warnings()
            .rejected_segments(),
        []
    );
    Ok(())
}

/// Story Q19 (E1): the F01 clip of 6 s whose chunk decoded 9 µs more than the
/// clip, and whose last segment ran on past the audio. The segment is kept, cut
/// at the clip's end, not rejected; its record round trips, conforms to the
/// schema, and a record that moves its end anywhere else is refused.
#[test]
fn a_segment_cut_at_the_source_end_round_trips_and_nothing_else_does() -> TestResult {
    let session = SessionId::parse(EXAMPLE_SESSION)?;
    let source_id = SourceId::parse(F01_SPEECH_SOURCE)?;
    let source = whole_file_source_segment(&source_id, MediaTime::from_micros(6 * SECOND))?;
    let word = |from_ms: u64, to_ms: u64, words: &str| -> Built<ProviderSegment> {
        Ok(ProviderSegment {
            start: ChunkTime::from_millis(from_ms).ok_or("time")?,
            end: ChunkTime::from_millis(to_ms).ok_or("time")?,
            text: Some(CueText::new(words.to_owned(), words.to_owned())?),
            tokens: Vec::new(),
        })
    };
    let output = ProviderChunkOutput {
        language: LanguageTag::parse("en").ok(),
        segments: vec![
            word(600, 900, "the build is healthy")?,
            word(3_000, 6_500, "and these are the last words")?,
        ],
    };
    let revision = build_asr_revision(AsrRevisionRequest {
        session_id: &session,
        source_id: &source_id,
        source_segment: &source,
        number: NonZeroU32::MIN,
        transcription: heard_over(&source, source.range(), range(0, 6 * SECOND + 9)?, output)?,
        splice: None,
    })?;
    assert_eq!(revision.segments().len(), 2);
    assert_eq!(revision.unplaced(), []);
    let encoded = encode_transcript_record(&revision)?;
    let value: serde_json::Value = serde_json::from_slice(&encoded)?;
    assert!(conforms_to_record_schema(&value)?);
    assert_eq!(value["segments"][1]["start_us"], 3_000_000);
    assert_eq!(value["segments"][1]["end_us"], 6_000_000);
    assert_eq!(value["segments"][1]["provider_end_us"], 6_500_000);
    assert_eq!(value["segments"][1]["end_trim"], "trimmed_to_audio_end");
    assert!(value.get("rejected_segments").is_none());
    assert_eq!(decode_transcript_record(&encoded)?, revision);
    for (label, end) in [
        ("the audio's end", 6_000_009_u64),
        ("short of the clip's end", 5_999_999),
    ] {
        let mut moved = value.clone();
        moved["segments"][1]["end_us"] = serde_json::json!(end);
        assert_eq!(
            decode_transcript_record(&serde_json::to_vec(&moved)?),
            Err(SessionStorageError::IntegrityFailure),
            "{label}"
        );
    }
    Ok(())
}

/// Strict decoding re-checks every carried segment against its inherited
/// provenance and the replaced range.
#[test]
fn modified_spliced_records_are_integrity_failures() -> TestResult {
    let (_, second) = f01_revisions()?;
    let original: serde_json::Value = serde_json::from_slice(&encode_transcript_record(&second)?)?;
    let mut into_range = original.clone();
    into_range["replaced_range"] = serde_json::json!({"start_us": 0, "end_us": 6_000_000});
    let mut shifted = original.clone();
    shifted["segments"][0]["start_us"] = serde_json::json!(1);
    let mut orphaned = original.clone();
    orphaned["inherited"] = serde_json::json!([]);
    let mut foreign = original.clone();
    foreign["segments"][0]["carried_from"]["revision_id"] =
        serde_json::Value::from("trv_2222222222222222");
    let mut extra = original.clone();
    extra["segments"][0]["unreviewed"] = serde_json::Value::Bool(true);
    for (label, record) in [
        ("carried segment inside the replaced range", into_range),
        ("shifted carried segment", shifted),
        ("empty inherited", orphaned),
        ("unknown originating revision", foreign),
        ("unknown field", extra),
    ] {
        assert_eq!(
            decode_transcript_record(&serde_json::to_vec(&record)?),
            Err(SessionStorageError::IntegrityFailure),
            "{label}"
        );
    }
    Ok(())
}

/// An initialized session with an activated F10 import (revision 1).
struct Imported {
    workspace: PathBuf,
    store: FilesystemSessionStore,
    session_id: SessionId,
    import: TranscriptRevision,
    // Last: fields drop in order, and on Windows a folder something still
    // holds open cannot be removed (#423).
    root: OwnedRoot,
}

async fn imported_session() -> Built<Imported> {
    let root = OwnedRoot::new()?;
    let source = root.0.join("source.mp4");
    fs::write(&source, b"\0\0\0\x18ftypisomlocal-asr-store")?;
    let workspace = root.0.join("workspace");
    let store = FilesystemSessionStore::provision_default(&workspace)?;
    let session_id = SessionId::parse("ses_0123456789abcdef")?;
    let registration = store.register_session(
        &session_id,
        &OperationId::parse("op_0123456789abcdef")?,
        OPENED_AT,
    )?;
    InitializeSessionStorage::new(store)
        .execute(InitializeSessionStorageRequest::new(
            session_id.clone(),
            OperationId::parse("op_0123456789abcdef")?,
            DurabilityRequirement::Ephemeral,
        ))
        .await?;
    drop(registration);
    let store = FilesystemSessionStore::open_existing(&workspace)?;
    let snapshot = SourceSnapshot::stage(
        &store,
        &session_id,
        &OperationId::parse("op_1111111111111111")?,
        &source,
    )?;
    let supplied = read_supplied_transcript(&repository("fixtures/corpus/transcripts/F10.srt"))?;
    let import = build_imported_revision(ImportedRevisionRequest {
        session_id: &session_id,
        source_id: snapshot.id(),
        source_duration: MediaTime::from_micros(12 * SECOND),
        supplied: &supplied,
        offset: TranscriptOffset::from_micros(500_000)?,
        number: NonZeroU32::MIN,
    })?;
    store.activate_with_transcript(
        &snapshot,
        &OperationId::parse("op_2222222222222222")?,
        StorageGeneration::INITIAL,
        OPENED_AT,
        &vsift_domain::TimeAnchors::none(),
        &import,
    )?;
    drop(snapshot);
    Ok(Imported {
        workspace,
        store,
        session_id,
        import,
        root,
    })
}

/// One recognised segment at `[start_ms, end_ms)` of its chunk.
fn spoken(words: &str, start_ms: u64, end_ms: u64) -> Built<ProviderChunkOutput> {
    Ok(ProviderChunkOutput {
        language: LanguageTag::parse("en").ok(),
        segments: vec![ProviderSegment {
            start: ChunkTime::from_millis(start_ms).ok_or("time")?,
            end: ChunkTime::from_millis(end_ms).ok_or("time")?,
            text: Some(CueText::new(words.to_owned(), words.to_owned())?),
            tokens: vec![ProviderToken {
                kind: ProviderTokenKind::Text,
                probability: 0.875,
            }],
        }],
    })
}

/// Revision 2: the import's 5-9 s dialog cue retranscribed.
fn spliced_over_import(session: &Imported) -> Built<TranscriptRevision> {
    let replaced = session
        .import
        .snap_to_segments(range(6 * SECOND, 7 * SECOND)?);
    assert_eq!(replaced, range(5 * SECOND, 9 * SECOND)?);
    let source = session.import.source_segment().clone();
    Ok(build_asr_revision(AsrRevisionRequest {
        session_id: &session.session_id,
        source_id: session.import.source_id(),
        source_segment: &source,
        number: NonZeroU32::new(2).ok_or("zero")?,
        transcription: heard(
            &source,
            replaced,
            spoken("Dialog R-17 is displayed now.", 250, 3_400)?,
        )?,
        splice: Some(RevisionSplice {
            base: &session.import,
            replaced_range: replaced,
        }),
    })?)
}

/// T-06/D3: the new revision is the default read, the import stays readable
/// by identity, both records travel into the bundle, and the bundle validates.
#[tokio::test]
async fn spliced_revisions_are_committed_read_by_identity_and_retained() -> TestResult {
    let session = imported_session().await?;
    let second = spliced_over_import(&session)?;
    let carried: Vec<_> = second
        .segments()
        .iter()
        .filter_map(|segment| segment.carried_from().map(|from| from.segment().clone()))
        .collect();
    assert_eq!(
        carried,
        [
            session.import.segments()[0].id().clone(),
            session.import.segments()[2].id().clone()
        ]
    );
    session.store.publish_artifact(
        &session.session_id,
        &OperationId::parse("op_3333333333333333")?,
        StorageGeneration::from_value(1),
        SessionArtifactKind::TranscriptRecord,
        &encode_transcript_record(&second)?,
        OPENED_AT + 1,
    )?;
    let store = FilesystemSessionStore::open_existing(&session.workspace)?;
    let (newest, _) = store
        .read_transcript(&session.session_id, OPENED_AT + 2)?
        .ok_or("no transcript")?;
    assert_eq!(newest, second);
    let (older, _) = store
        .read_transcript_revision(&session.session_id, session.import.id(), OPENED_AT + 2)?
        .ok_or("import unreadable")?;
    assert_eq!(older, session.import);
    assert_eq!(
        store
            .read_transcript_revision(
                &session.session_id,
                &TranscriptRevisionId::parse("trv_2222222222222222")?,
                OPENED_AT + 2
            )?
            .map(|(revision, _)| revision.number()),
        None
    );
    // A stale generation cannot commit a racing revision.
    assert_eq!(
        store.publish_artifact(
            &session.session_id,
            &OperationId::parse("op_4444444444444444")?,
            StorageGeneration::from_value(1),
            SessionArtifactKind::TranscriptRecord,
            &encode_transcript_record(&second)?,
            OPENED_AT + 2,
        ),
        Err(SessionStorageError::StateConflict)
    );

    let bundle = session.root.0.join("bundle");
    store.retain_bundle(
        &session.session_id,
        &bundle,
        BundleSourcePolicy::EvidenceOnly,
    )?;
    let validated = FilesystemSessionStore::validate_bundle(&bundle)?;
    assert_eq!(validated.artifact_count(), 2);
    let manifest: serde_json::Value =
        serde_json::from_slice(&fs::read(bundle.join("bundle.json"))?)?;
    for artifact in manifest["artifacts"].as_array().ok_or("no artifacts")? {
        let name = artifact["name"].as_str().ok_or("no name")?;
        let record: serde_json::Value = serde_json::from_slice(&fs::read(bundle.join(name))?)?;
        assert!(conforms_to_record_schema(&record)?, "{name}");
    }
    Ok(())
}

/// The private work directory holds the session: close is busy while it
/// exists, it is removed on drop, and a leftover from a killed run is swept
/// by the next one while look-alikes are never touched.
#[tokio::test]
async fn work_directories_hold_the_session_and_are_removed() -> TestResult {
    let session = imported_session().await?;
    let work = session
        .store
        .session_work_directory(&session.session_id, OPENED_AT + 1)?;
    let path = work.path().to_path_buf();
    assert!(path.is_dir());
    assert!(path.starts_with(fs::canonicalize(&session.workspace)?));
    let generation = session
        .store
        .session_status(&session.session_id)?
        .generation();
    assert_eq!(
        session.store.close_session(
            &session.session_id,
            &OperationId::parse("op_5555555555555555")?,
            generation
        ),
        Err(SessionStorageError::Busy)
    );
    drop(work);
    assert!(!path.exists());

    let area = path.parent().ok_or("no work area")?.to_path_buf();
    let leftover = area.join("asr-0123456789abcdef");
    fs::create_dir(&leftover)?;
    fs::write(leftover.join("work.lock"), b"")?;
    fs::write(leftover.join("chunk-00000.wav"), b"RIFF")?;
    let look_alike = area.join("asr-not-a-work-directory");
    fs::create_dir(&look_alike)?;
    let next = session
        .store
        .session_work_directory(&session.session_id, OPENED_AT + 1)?;
    assert!(!leftover.exists());
    assert!(look_alike.is_dir());
    drop(next);

    // A closed session has no work directory.
    session.store.close_session(
        &session.session_id,
        &OperationId::parse("op_6666666666666666")?,
        generation,
    )?;
    assert_eq!(
        session
            .store
            .session_work_directory(&session.session_id, OPENED_AT + 1)
            .err(),
        Some(SessionStorageError::StateConflict)
    );
    Ok(())
}

/// Later operations reopen the committed private copy, never the original,
/// and refuse a copy that no longer matches its identity.
#[tokio::test]
async fn the_committed_source_copy_is_reopened_and_rechecked() -> TestResult {
    let session = imported_session().await?;
    let reopened = SourceSnapshot::open_committed(&session.store, &session.session_id, OPENED_AT)?;
    assert_eq!(reopened.id(), session.import.source_id());
    let copy = reopened.provider_path();
    drop(reopened);
    let mut bytes = fs::read(&copy)?;
    bytes.push(0);
    fs::write(&copy, &bytes)?;
    assert!(matches!(
        SourceSnapshot::open_committed(&session.store, &session.session_id, OPENED_AT),
        Err(SourceError::SnapshotChanged)
    ));
    Ok(())
}
