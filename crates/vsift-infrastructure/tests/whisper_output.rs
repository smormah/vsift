//! whisper.cpp v1.9.2 `-ojf` output parsing, WAV encoding and argument policy.
//!
//! The fixtures under `tests/fixtures/whisper-1.9.2/` are real outputs of the
//! reviewed Windows build (`whisper-cli.exe`, SHA-256 `95e3c0b0...`) with the
//! pinned multilingual base model, for the committed F01, F05, F08 and F09
//! speech clips decoded to 16 kHz mono. Only `params.model` and `systeminfo`
//! were replaced, because they held a local path and host details; the parser
//! never reads either. The build wrote CRLF line endings, which the repository
//! stores as LF; JSON whitespace does not affect parsing. Mutated variants are
//! derived from them here.

use std::{
    env,
    error::Error,
    fs,
    num::{NonZeroU16, NonZeroU32},
    path::{Path, PathBuf},
};

use proptest::prelude::{prop_assert, proptest};
use vsift_application::{
    AsrRevisionRequest, AsrTranscription, SessionStorageError, build_asr_revision,
    whole_file_source_segment,
};
use vsift_domain::{
    AsrChunkOutcome, AsrChunkRecord, AsrDecodingProfile, AsrModel, AsrModelProfile, AsrProvider,
    AsrProviderBuild, AsrRun, AsrRunParts, ChunkPlan, ConfidenceOrigin, DetectionProbability,
    LanguageChoice, MediaTime, PlannedChunk, PromptTerms, ProviderOutputError, ProviderTokenKind,
    SessionId, Sha256Hex, SourceId, SourceSegmentId, SpokenLanguage, TimeRange,
    TranscriptRejection, merge_chunks, plan_chunks, validate_chunk_output,
};
use vsift_infrastructure::{
    HostIsolation, SECOND_DECODING_ARGUMENTS, TrustedExecutable, WHISPER_PROMPT_FLAG, WhisperCli,
    WhisperDecoding, WhisperOutputError, WhisperOutputLimits, decode_transcript_record,
    encode_speech_wav, encode_transcript_record, parse_language_detection, parse_whisper_full_json,
};

type TestResult = Result<(), Box<dyn Error>>;

fn fixture(id: &str) -> Result<Vec<u8>, Box<dyn Error>> {
    Ok(fs::read(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/whisper-1.9.2")
            .join(format!("{id}.base.json")),
    )?)
}

fn value(id: &str) -> Result<serde_json::Value, Box<dyn Error>> {
    Ok(serde_json::from_slice(&fixture(id)?)?)
}

fn range(start: u64, end: u64) -> Result<TimeRange, Box<dyn Error>> {
    Ok(TimeRange::new(
        MediaTime::from_micros(start),
        MediaTime::from_micros(end),
    )?)
}

fn chunk(window_end: u64) -> Result<PlannedChunk, Box<dyn Error>> {
    Ok(PlannedChunk::new(
        SourceSegmentId::parse("sgm_0123456789abcdef")?,
        0,
        range(0, window_end)?,
    ))
}

fn texts(output: &vsift_domain::ProviderChunkOutput) -> Vec<String> {
    output
        .segments
        .iter()
        .filter_map(|segment| segment.text.as_ref().map(|text| text.text().to_owned()))
        .collect()
}

/// The recorded outputs parse and pass the domain's chunk rules.
#[test]
fn recorded_outputs_parse_and_validate() -> TestResult {
    let clips = [
        ("F01", 6_000_000, 1),
        ("F05", 20_000_000, 2),
        ("F08", 18_000_000, 2),
        ("F09", 11_250_000, 1),
    ];
    for (id, decoded, segments) in clips {
        let output = parse_whisper_full_json(&fixture(id)?, WhisperOutputLimits::R0)?;
        assert_eq!(output.segments.len(), segments, "{id}");
        assert_eq!(
            output
                .language
                .as_ref()
                .map(vsift_domain::LanguageTag::as_str),
            Some("en"),
            "{id}"
        );
        for segment in &output.segments {
            assert!(
                segment
                    .tokens
                    .iter()
                    .any(|token| token.kind == ProviderTokenKind::Special)
            );
            assert!(
                segment
                    .tokens
                    .iter()
                    .any(|token| token.kind == ProviderTokenKind::Text)
            );
        }
        let planned = chunk(decoded.max(1))?;
        let validated =
            validate_chunk_output(&planned, range(0, decoded)?, range(0, 60_000_000)?, output)?;
        assert_eq!(validated.segments().len(), segments, "{id}");
        for segment in validated.segments() {
            assert_eq!(
                segment.confidence().origin(),
                ConfidenceOrigin::ProviderUncalibrated
            );
        }
    }
    let f01 = parse_whisper_full_json(&fixture("F01")?, WhisperOutputLimits::R0)?;
    let text = texts(&f01).join(" ");
    for expected in ["service status", "healthy", "2048"] {
        assert!(text.contains(expected), "F01 text lacks {expected}");
    }
    // Text is trimmed of whisper's leading space; offsets are milliseconds.
    assert_eq!(
        texts(&f01),
        ["The service status is healthy and the build is 2048."]
    );
    assert_eq!(f01.segments[0].end.as_micros(), 5_260_000);
    Ok(())
}

/// The recorded F08 output, which includes Spanish, is valid UTF-8 end to end.
#[test]
fn the_spanish_bearing_output_is_valid_utf8() -> TestResult {
    let bytes = fixture("F08")?;
    assert!(std::str::from_utf8(&bytes).is_ok());
    let output = parse_whisper_full_json(&bytes, WhisperOutputLimits::R0)?;
    assert!(texts(&output)[1].starts_with("El identificador es"));
    // A multi-byte token split across tokens, as older whisper.cpp builds
    // wrote it, makes the whole document invalid UTF-8 and is rejected.
    let text = String::from_utf8(bytes)?;
    let mut broken = text
        .replacen("identific", "identific\u{e9}", 1)
        .into_bytes();
    let position = broken
        .windows(2)
        .position(|pair| pair == [0xc3, 0xa9])
        .ok_or("no accent")?;
    broken.remove(position + 1);
    assert_eq!(
        parse_whisper_full_json(&broken, WhisperOutputLimits::R0),
        Err(WhisperOutputError::InvalidUtf8)
    );
    Ok(())
}

/// Mutated outputs fail with typed errors, at the parser or in the domain.
#[test]
fn mutated_outputs_are_rejected() -> TestResult {
    let bytes = fixture("F05")?;
    assert_eq!(
        parse_whisper_full_json(&bytes[..bytes.len() / 2], WhisperOutputLimits::R0),
        Err(WhisperOutputError::Unparseable)
    );
    let small = WhisperOutputLimits {
        max_bytes: 1_024,
        ..WhisperOutputLimits::R0
    };
    assert_eq!(
        parse_whisper_full_json(&bytes, small),
        Err(WhisperOutputError::TooLarge)
    );

    let mut many = value("F09")?;
    let segment = many["transcription"][0].clone();
    many["transcription"] = serde_json::Value::Array(vec![segment; 257]);
    assert_eq!(
        parse_whisper_full_json(&serde_json::to_vec(&many)?, WhisperOutputLimits::R0),
        Err(WhisperOutputError::TooManySegments)
    );

    let mut tokens = value("F09")?;
    let token = tokens["transcription"][0]["tokens"][1].clone();
    tokens["transcription"][0]["tokens"] = serde_json::Value::Array(vec![token; 513]);
    assert_eq!(
        parse_whisper_full_json(&serde_json::to_vec(&tokens)?, WhisperOutputLimits::R0),
        Err(WhisperOutputError::TooManyTokens)
    );

    let mut control = value("F09")?;
    control["transcription"][0]["text"] = serde_json::json!(" Marker \u{1b}[31m beta");
    assert_eq!(
        parse_whisper_full_json(&serde_json::to_vec(&control)?, WhisperOutputLimits::R0),
        Err(WhisperOutputError::InvalidText(
            TranscriptRejection::ControlCharacter
        ))
    );

    let mut negative = value("F09")?;
    negative["transcription"][0]["offsets"]["from"] = serde_json::json!(-5);
    assert_eq!(
        parse_whisper_full_json(&serde_json::to_vec(&negative)?, WhisperOutputLimits::R0),
        Err(WhisperOutputError::Unparseable)
    );

    // Structurally valid but wrong for the audio: the domain decides.
    let planned = chunk(11_250_000)?;
    let audio = range(750_000, 12_000_000)?;
    let source = range(0, 12_000_000)?;
    let mut reversed = value("F09")?;
    reversed["transcription"][0]["offsets"] = serde_json::json!({"from": 4980, "to": 1000});
    let parsed = parse_whisper_full_json(&serde_json::to_vec(&reversed)?, WhisperOutputLimits::R0)?;
    assert_eq!(
        validate_chunk_output(&planned, audio, source, parsed),
        Err(ProviderOutputError::TooManyRejectedSegments)
    );
    let mut probability = value("F09")?;
    probability["transcription"][0]["tokens"][2]["p"] = serde_json::json!(1.5);
    let parsed =
        parse_whisper_full_json(&serde_json::to_vec(&probability)?, WhisperOutputLimits::R0)?;
    assert_eq!(
        validate_chunk_output(&planned, audio, source, parsed),
        Err(ProviderOutputError::InvalidTokenProbability)
    );
    Ok(())
}

proptest! {
    /// Arbitrary bytes never panic the parser, and any accepted output is bounded.
    #[test]
    fn arbitrary_bytes_are_parsed_safely(bytes in proptest::collection::vec(0_u8..=255, 0..2_048)) {
        if let Ok(output) = parse_whisper_full_json(&bytes, WhisperOutputLimits::R0) {
            prop_assert!(output.segments.len() <= WhisperOutputLimits::R0.max_segments);
        }
    }

    /// Near-miss documents built from the real structure never panic either.
    #[test]
    fn near_miss_documents_are_parsed_safely(
        from in 0_u64..u64::MAX,
        to in 0_u64..u64::MAX,
        p in proptest::num::f64::ANY,
        text in ".{0,64}",
    ) {
        let document = serde_json::json!({
            "result": {"language": text.clone()},
            "transcription": [{
                "offsets": {"from": from, "to": to},
                "text": text,
                "tokens": [{"text": "[_BEG_]", "p": if p.is_finite() { p } else { 0.5 }}]
            }]
        });
        let bytes = serde_json::to_vec(&document).unwrap_or_default();
        if let Ok(output) = parse_whisper_full_json(&bytes, WhisperOutputLimits::R0) {
            prop_assert!(output.segments.len() == 1);
        }
    }
}

/// A local-ASR revision is stored as record version 2 and rebuilt exactly;
/// a changed provider time or chunk outcome fails closed.
#[test]
fn a_local_asr_revision_round_trips_through_record_version_2() -> TestResult {
    let source_id =
        SourceId::from_sha256("0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef")?;
    let source = whole_file_source_segment(&source_id, MediaTime::from_micros(6_000_000))?;
    let planned = plan_chunks(source.id(), source.range(), ChunkPlan::R0)?;
    let audio = range(0, 6_000_000)?;
    let output = parse_whisper_full_json(&fixture("F01")?, WhisperOutputLimits::R0)?;
    let validated = validate_chunk_output(&planned[0], audio, source.range(), output)?;
    let (segments, language, warnings) = validated.into_parts();
    let merged = merge_chunks(&[segments]);
    let digest =
        Sha256Hex::parse("95e3c0b0e778ad9499eb0125f97c1dcf437dd9eb4ea77050b043574f93c2631d")?;
    let run = AsrRun::new(AsrRunParts {
        provider: AsrProviderBuild::new(AsrProvider::WhisperCpp, digest.clone()),
        model: AsrModel::new(AsrModelProfile::Base, digest),
        decoding: AsrDecodingProfile::R0V1,
        plan: ChunkPlan::R0,
        threads: NonZeroU16::new(4).ok_or("zero")?,
        audio_stream: 1,
        chunks: vec![AsrChunkRecord::new(
            planned[0].clone(),
            AsrChunkOutcome::Transcribed { audio },
        )],
    })?;
    let revision = build_asr_revision(AsrRevisionRequest {
        session_id: &SessionId::parse("ses_0123456789abcdef")?,
        source_id: &source_id,
        source_segment: &source,
        number: NonZeroU32::MIN,
        transcription: AsrTranscription {
            run,
            language,
            segments: merged.segments,
            unplaced: merged.unplaced,
            wordless: merged.wordless,
            warnings,
        },
        splice: None,
    })?;
    let encoded = encode_transcript_record(&revision)?;
    let record: serde_json::Value = serde_json::from_slice(&encoded)?;
    assert_eq!(record["schema_version"], 2);
    assert_eq!(record["origin"], "local_asr");
    assert_eq!(decode_transcript_record(&encoded)?, revision);
    // The stored record carries no path of any kind.
    let text = String::from_utf8(encoded)?;
    assert!(!text.contains(":\\") && !text.contains("ggml-base"));

    let mut shifted = record.clone();
    shifted["segments"][0]["provider_start_us"] = serde_json::json!(1);
    let mut silenced = record.clone();
    silenced["run"]["chunks"][0]["outcome"] = serde_json::json!("silent");
    let mut calibrated = record.clone();
    calibrated["segments"][0]["confidence_origin"] = serde_json::json!("provider_calibrated");
    let mut future = record;
    future["schema_version"] = serde_json::json!(3);
    for (label, changed, expected) in [
        ("shifted", shifted, SessionStorageError::IntegrityFailure),
        ("silenced", silenced, SessionStorageError::IntegrityFailure),
        (
            "unknown field",
            calibrated,
            SessionStorageError::IntegrityFailure,
        ),
        ("future", future, SessionStorageError::UnsupportedVersion),
    ] {
        assert_eq!(
            decode_transcript_record(&serde_json::to_vec(&changed)?),
            Err(expected),
            "{label}"
        );
    }
    Ok(())
}

#[test]
fn speech_wav_has_a_canonical_header() -> TestResult {
    let wav = encode_speech_wav(&[0, 1, -1, i16::MAX])?;
    assert_eq!(wav.len(), 44 + 8);
    assert_eq!(&wav[0..4], b"RIFF");
    assert_eq!(u32::from_le_bytes(wav[4..8].try_into()?), 36 + 8);
    assert_eq!(&wav[8..16], b"WAVEfmt ");
    assert_eq!(u16::from_le_bytes(wav[20..22].try_into()?), 1);
    assert_eq!(u16::from_le_bytes(wav[22..24].try_into()?), 1);
    assert_eq!(u32::from_le_bytes(wav[24..28].try_into()?), 16_000);
    assert_eq!(u32::from_le_bytes(wav[28..32].try_into()?), 32_000);
    assert_eq!(u16::from_le_bytes(wav[34..36].try_into()?), 16);
    assert_eq!(&wav[36..40], b"data");
    assert_eq!(u32::from_le_bytes(wav[40..44].try_into()?), 8);
    assert_eq!(&wav[44..], [0, 0, 1, 0, 0xff, 0xff, 0xff, 0x7f]);
    Ok(())
}

/// The argument list is closed: exact flags, one argument per value, no translation.
#[test]
fn whisper_arguments_are_the_reviewed_closed_list() -> TestResult {
    let executable = TrustedExecutable::explicit(env::current_exe()?)?;
    let model = env::temp_dir().join(format!("vsift-whisper-argv-{}.bin", std::process::id()));
    fs::write(&model, b"model")?;
    let cli = WhisperCli::new(
        executable,
        &model,
        NonZeroU16::new(4).ok_or("zero")?,
        HostIsolation::ProcessOnly,
    );
    let canonical_model = fs::canonicalize(&model)?;
    fs::remove_file(&model)?;
    let cli = cli?;
    let work = Path::new("/work");
    let argv_of = |decoding| -> Vec<String> {
        cli.argv(
            decoding,
            &work.join("chunk-00003.wav"),
            &work.join("chunk-00003"),
        )
        .into_iter()
        .map(|argument| argument.to_string_lossy().into_owned())
        .collect()
    };
    let argv = argv_of(WhisperDecoding::First);
    // The first decoding is `r0-v1`'s list, unchanged (decoding profile
    // `r0-v2`, #678): a chunk that is not flagged decodes as before.
    let expected = [
        "-m".to_owned(),
        canonical_model.to_string_lossy().into_owned(),
        "-f".to_owned(),
        work.join("chunk-00003.wav").to_string_lossy().into_owned(),
        "-of".to_owned(),
        work.join("chunk-00003").to_string_lossy().into_owned(),
    ]
    .into_iter()
    .chain(
        [
            "-ojf", "-np", "-l", "auto", "-t", "4", "-p", "1", "-bs", "5", "-bo", "5", "-sns",
            "-ng",
        ]
        .map(str::to_owned),
    )
    .collect::<Vec<_>>();
    assert_eq!(argv, expected);
    // The second decoding of a flagged chunk adds only the reviewed arguments.
    let second = argv_of(WhisperDecoding::AfterALoop);
    let expected_second = expected
        .iter()
        .cloned()
        .chain(SECOND_DECODING_ARGUMENTS.map(str::to_owned))
        .collect::<Vec<_>>();
    assert_eq!(second, expected_second);
    assert_eq!(SECOND_DECODING_ARGUMENTS, ["-et", "2.80", "-bs", "1"]);
    assert!(
        !second
            .iter()
            .any(|argument| argument == "-tr" || argument == "-mc")
    );
    assert!(!argv.iter().any(|argument| argument == "-tr"));
    assert!(
        WhisperCli::new(
            TrustedExecutable::explicit(env::current_exe()?)?,
            Path::new("relative.bin"),
            NonZeroU16::MIN,
            HostIsolation::ProcessOnly,
        )
        .is_err()
    );
    Ok(())
}

/// With the person's terms the prompted decoding ends its list with `--prompt`
/// and the prompt as one argument (ADR 0040), and is the first decoding's
/// otherwise. The other two are the reviewed lists above, terms or not: the
/// answer they give is the one a prompted answer is judged against (L-328). A
/// term that starts with `-` stays inside the one argument: whisper-cli reads
/// the argument after `--prompt` as its value whatever it starts with.
#[test]
fn the_persons_terms_are_one_prompt_argument_on_the_prompted_decoding_alone() -> TestResult {
    let model = env::temp_dir().join(format!("vsift-whisper-prompt-{}.bin", std::process::id()));
    fs::write(&model, b"model")?;
    let cli = WhisperCli::new(
        TrustedExecutable::explicit(env::current_exe()?)?,
        &model,
        NonZeroU16::new(4).ok_or("zero")?,
        HostIsolation::ProcessOnly,
    );
    fs::remove_file(&model)?;
    let plain = cli?;
    let terms = PromptTerms::parse_list("-dev, Lexeme Forms, SQL")?;
    let prompted = plain.clone().with_prompt_terms(Some(terms));
    let work = Path::new("/work");
    let argv_of = |cli: &WhisperCli, decoding| -> Vec<String> {
        cli.argv(
            decoding,
            &work.join("chunk-00001.wav"),
            &work.join("chunk-00001"),
        )
        .into_iter()
        .map(|argument| argument.to_string_lossy().into_owned())
        .collect()
    };
    let first = argv_of(&plain, WhisperDecoding::First);
    assert!(!first.iter().any(|argument| argument == WHISPER_PROMPT_FLAG));
    let prompt = ["--prompt".to_owned(), "-dev, Lexeme Forms, SQL".to_owned()];
    assert_eq!(WHISPER_PROMPT_FLAG, "--prompt");
    let prompted_args = argv_of(&prompted, WhisperDecoding::Prompted);
    assert_eq!(
        prompted_args,
        first.iter().cloned().chain(prompt).collect::<Vec<_>>()
    );
    for decoding in [WhisperDecoding::First, WhisperDecoding::AfterALoop] {
        assert_eq!(argv_of(&prompted, decoding), argv_of(&plain, decoding));
    }
    assert!(
        !prompted_args
            .iter()
            .any(|argument| argument == "--carry-initial-prompt")
    );
    assert_eq!(
        argv_of(&prompted.with_prompt_terms(None), WhisperDecoding::Prompted),
        first
    );
    Ok(())
}

/// A chunk decoded again in the run's language (story Q23) differs from its
/// first decoding in the value after `-l` alone, and the probe that asks how
/// sure whisper.cpp was is a closed list too: no output file, no transcript,
/// and no `-np`, which would silence the line that is read.
#[test]
fn a_named_language_changes_one_argument_and_the_probe_is_a_closed_list() -> TestResult {
    let model = env::temp_dir().join(format!("vsift-whisper-language-{}.bin", std::process::id()));
    fs::write(&model, b"model")?;
    let cli = WhisperCli::new(
        TrustedExecutable::explicit(env::current_exe()?)?,
        &model,
        NonZeroU16::new(4).ok_or("zero")?,
        HostIsolation::ProcessOnly,
    );
    let canonical_model = fs::canonicalize(&model)?;
    fs::remove_file(&model)?;
    let cli = cli?.with_prompt_terms(Some(PromptTerms::parse_list("SQL")?));
    let work = Path::new("/work");
    let (wav, base) = (work.join("chunk-00001.wav"), work.join("chunk-00001"));
    let turkish = SpokenLanguage::parse("tr").ok_or("no such language")?;
    for decoding in [
        WhisperDecoding::First,
        WhisperDecoding::AfterALoop,
        WhisperDecoding::Prompted,
    ] {
        let found = cli.argv(decoding, &wav, &base);
        let named = cli.argv_in(Some(turkish), decoding, &wav, &base);
        assert_eq!(found.len(), named.len());
        let changed: Vec<usize> = (0..found.len())
            .filter(|index| found[*index] != named[*index])
            .collect();
        assert_eq!(changed.len(), 1);
        assert_eq!(found[changed[0] - 1], "-l");
        assert_eq!(found[changed[0]], "auto");
        assert_eq!(named[changed[0]], "tr");
        // The language a person gave changes no argument by itself: a chunk is
        // heard first.
        assert_eq!(
            cli.clone()
                .with_given_language(
                    LanguageChoice::Given(turkish).over(None, range(0, 6_000_000)?)
                )
                .argv(decoding, &wav, &base),
            found
        );
    }
    let probe: Vec<String> = cli
        .argv_for_detection(&wav)
        .into_iter()
        .map(|argument| argument.to_string_lossy().into_owned())
        .collect();
    assert_eq!(
        probe,
        [
            "-m",
            &canonical_model.to_string_lossy(),
            "-f",
            &wav.to_string_lossy(),
            "-dl",
            "-t",
            "4",
            "-p",
            "1",
            "-ng",
        ]
    );
    Ok(())
}

/// Only the one pinned line is read from whisper.cpp's stderr, and anything
/// that departs from it says nothing.
#[test]
fn the_probability_is_read_from_exactly_one_pinned_line() -> TestResult {
    let turkish = SpokenLanguage::parse("tr").ok_or("no such language")?;
    let line = "whisper_full_with_state: auto-detected language: tr (p = 0.539012)";
    let noise =
        "whisper_init_from_file_with_params_no_state: loading model from '/home/someone/model.bin'";
    let read = |stderr: &str| {
        parse_language_detection(stderr.as_bytes(), turkish).map(DetectionProbability::millionths)
    };
    assert_eq!(read(&format!("{noise}\n{line}\nmore\n")), Some(539_012));
    assert_eq!(read(&format!("{noise}\r\n{line}\r\n")), Some(539_012));
    assert_eq!(read(line), Some(539_012));
    assert_eq!(read(&line.replace("0.539012", "1.000000")), Some(1_000_000));
    assert_eq!(read(&line.replace("0.539012", "0.000000")), Some(0));

    for (label, stderr) in [
        ("nothing", String::new()),
        ("no such line", noise.to_owned()),
        ("twice", format!("{line}\n{line}\n")),
        (
            "a second one that cannot be read",
            format!("{line}\nwhisper_full_with_state: auto-detected language: ?\n"),
        ),
        ("another language", line.replace(": tr", ": az")),
        ("no language of the table", line.replace(": tr", ": xx")),
        ("above one", line.replace("0.539012", "1.000001")),
        ("negative", line.replace("0.539012", "-0.539012")),
        ("not a number", line.replace("0.539012", "nan")),
        ("infinite", line.replace("0.539012", "inf")),
        ("an exponent", line.replace("0.539012", "5.39e-01")),
        ("fewer decimals", line.replace("0.539012", "0.53901")),
        ("a decimal comma", line.replace("0.539012", "0,539012")),
        ("cut short", line.trim_end_matches(')').to_owned()),
        ("more after it", format!("{line} ")),
        ("not at the start of a line", format!("x{line}")),
    ] {
        assert_eq!(read(&stderr), None, "{label}");
    }
    let mut not_text = line.as_bytes().to_vec();
    not_text.push(0xff);
    assert_eq!(parse_language_detection(&not_text, turkish), None);
    Ok(())
}
