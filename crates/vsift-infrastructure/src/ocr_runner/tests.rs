use vsift_application::EngineReading;

use vsift_domain::{ProviderLabel, ScreenTextProvider, Sha256Hex};

use super::{
    CarriedLine, MAX_RUNNER_OUTPUT_BYTES, RunnerOutputError, parse_runner_description,
    parse_runner_output, parse_runner_output_carried,
};

type TestResult = Result<(), Box<dyn std::error::Error>>;

const HELLO: &str = r#"{"record":"runner","protocol":1,"runner_version":"0.1.0","runtime_version":"1.31.0","runtime_sha256":"ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff","detector_sha256":"dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd","recognizer_sha256":"eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee"}"#;

fn stream(records: &[&str]) -> Vec<u8> {
    let mut text = String::from(HELLO);
    for record in records {
        text.push('\n');
        text.push_str(record);
    }
    text.push('\n');
    text.into_bytes()
}

const LINE: &str = r#"{"record":"line","image":0,"x":4,"y":5,"width":60,"height":12,"text":"Total","text_cut":false,"confidence":0.9877}"#;
const SIZE: (u32, u32) = (1280, 720);
const IMAGE_ONE: &str =
    r#"{"record":"image","image":0,"width":1280,"height":720,"lines":1,"truncated":false}"#;

#[test]
fn a_run_gives_each_image_its_lines_or_its_refusal() -> TestResult {
    let output = stream(&[
        LINE,
        IMAGE_ONE,
        r#"{"record":"error","image":1,"code":"image_invalid"}"#,
        r#"{"record":"image","image":2,"width":1280,"height":720,"lines":0,"truncated":true}"#,
        r#"{"record":"error","image":3,"code":"inference_failed"}"#,
    ]);
    let readings = parse_runner_output(&output, &[SIZE; 4])?.readings;
    let Some(EngineReading::Lines {
        lines,
        truncated: false,
    }) = readings.first()
    else {
        return Err("the first image's lines".into());
    };
    assert_eq!(
        lines
            .first()
            .map(|line| (line.text.as_str(), line.confidence_basis_points)),
        Some(("Total", 9_877))
    );
    assert_eq!(readings.get(1), Some(&EngineReading::Rejected));
    assert_eq!(
        readings.get(2),
        Some(&EngineReading::Lines {
            lines: Vec::new(),
            truncated: true
        })
    );
    assert_eq!(readings.get(3), Some(&EngineReading::Failed));
    Ok(())
}

#[test]
fn every_departure_from_the_protocol_is_refused() {
    let wrong_protocol = HELLO
        .replace("\"protocol\":1", "\"protocol\":3")
        .into_bytes();
    let older_greeting =
        String::from(r#"{"record":"runner","protocol":1,"runner_version":"0.1.0"}"#).into_bytes();
    let unnamed_model = HELLO.replace(&"d".repeat(64), "D").into_bytes();
    let cases: Vec<(Vec<u8>, usize, RunnerOutputError)> = vec![
        (
            stream(&[
                r#"{"record":"image","image":0,"width":640,"height":720,"lines":0,"truncated":false}"#,
            ]),
            1,
            RunnerOutputError::Inconsistent,
        ),
        (Vec::new(), 1, RunnerOutputError::Protocol),
        (wrong_protocol, 0, RunnerOutputError::Protocol),
        (older_greeting, 0, RunnerOutputError::Malformed),
        (unnamed_model, 0, RunnerOutputError::Malformed),
        (stream(&[IMAGE_ONE]), 1, RunnerOutputError::Inconsistent),
        (stream(&[LINE]), 1, RunnerOutputError::Inconsistent),
        (
            stream(&[LINE, IMAGE_ONE]),
            2,
            RunnerOutputError::Inconsistent,
        ),
        (
            stream(&[LINE, IMAGE_ONE, IMAGE_ONE]),
            1,
            RunnerOutputError::Inconsistent,
        ),
        (
            stream(&[
                r#"{"record":"line","image":0,"x":4,"y":5,"width":60,"height":12,"text":"x","text_cut":false,"confidence":1.5}"#,
            ]),
            1,
            RunnerOutputError::OverBound,
        ),
        (
            stream(&[
                r#"{"record":"line","image":0,"x":4,"y":5,"width":60,"height":12,"text":"x","text_cut":false,"confidence":0.5,"extra":1}"#,
            ]),
            1,
            RunnerOutputError::Malformed,
        ),
        (
            stream(&[r#"{"record":"error","image":null,"code":"model_unavailable"}"#]),
            1,
            RunnerOutputError::Inconsistent,
        ),
        (
            stream(&[r#"{"record":"error","image":0,"code":"something"}"#]),
            1,
            RunnerOutputError::Malformed,
        ),
        (stream(&["not json"]), 1, RunnerOutputError::Malformed),
        (vec![0xff, 0xfe], 1, RunnerOutputError::Malformed),
        (
            vec![b' '; MAX_RUNNER_OUTPUT_BYTES + 1],
            1,
            RunnerOutputError::TooLarge,
        ),
    ];
    for (bytes, images, expected) in cases {
        assert_eq!(
            parse_runner_output(&bytes, &vec![SIZE; images]),
            Err(expected),
            "{}",
            String::from_utf8_lossy(bytes.get(..bytes.len().min(160)).unwrap_or_default())
        );
    }
}

#[test]
fn a_line_cut_by_the_runner_marks_its_reading_truncated() -> TestResult {
    let cut = LINE.replace("\"text_cut\":false", "\"text_cut\":true");
    let readings = parse_runner_output(&stream(&[&cut, IMAGE_ONE]), &[SIZE])?.readings;
    assert!(matches!(
        readings.first(),
        Some(EngineReading::Lines {
            truncated: true,
            ..
        })
    ));
    Ok(())
}

#[test]
fn more_lines_than_a_frame_holds_are_refused() {
    let line = r#"{"record":"line","image":0,"x":1,"y":1,"width":2,"height":2,"text":"a","text_cut":false,"confidence":0.9}"#;
    let records: Vec<&str> =
        std::iter::repeat_n(line, vsift_domain::MAX_SCREEN_TEXT_LINES_PER_FRAME + 1).collect();
    assert_eq!(
        parse_runner_output(&stream(&records), &[SIZE]),
        Err(RunnerOutputError::OverBound)
    );
}

#[test]
fn the_description_names_the_runtime_profile_and_models() -> TestResult {
    let good = format!(
        r#"{{"record":"describe","protocol":1,"runner_version":"0.1.0","runtime_version":"1.31.0","runtime_sha256":"{}","profile":"ppocrv5-latin-v1","detector_sha256":"{}","recognizer_sha256":"{}"}}"#,
        "c".repeat(64),
        "a".repeat(64),
        "b".repeat(64)
    );
    let description = parse_runner_description(good.as_bytes())?;
    assert_eq!(description.runtime_version.as_str(), "1.31.0");
    assert_eq!(description.runtime_sha256.as_str(), "c".repeat(64));
    assert!(
        parse_runner_description(good.replace("ppocrv5-latin-v1", "other").as_bytes()).is_err()
    );
    assert!(
        parse_runner_description(good.replace("\"protocol\":1", "\"protocol\":9").as_bytes())
            .is_err()
    );
    assert!(parse_runner_description(good.replace(&"a".repeat(64), "A").as_bytes()).is_err());
    Ok(())
}

/// The recorded protocol 2 run (also a fuzz seed of `ocr_runner_output`),
/// handed one carried line: reused lines and a reused image parse, and the
/// last image read is the one whose lines are carried on.
#[test]
fn the_recorded_protocol_two_run_parses() -> TestResult {
    let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/ocr_runner");
    let bytes = std::fs::read(data.join("four-images-protocol-2.jsonl"))?;
    let run = parse_runner_output_carried(&bytes, &[SIZE; 4], 1)?;
    assert_eq!(run.protocol, 2);
    assert_eq!(run.readings.get(2), Some(&EngineReading::Rejected));
    let carried: Vec<&str> = run.carry.iter().map(|line| line.text.as_str()).collect();
    assert_eq!(carried, vec!["Página principal", "Total"]);
    assert_eq!(
        parse_runner_output(&bytes, &[SIZE; 4]).map(|run| run.readings),
        Err(RunnerOutputError::Inconsistent),
        "a carried line is named, so a run handed none refuses it"
    );
    Ok(())
}

/// The recorded runs under `tests/data/ocr_runner/` (also the fuzz seeds of
/// `ocr_runner_output`) parse: four images, the third's line cut by the runner.
#[test]
fn the_recorded_runs_parse() -> TestResult {
    let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/ocr_runner");
    let run = parse_runner_output(&std::fs::read(data.join("four-images.jsonl"))?, &[SIZE; 4])?;
    assert_eq!(run.greeting.runtime_version.as_str(), "1.31.0");
    let readings = run.readings;
    assert_eq!(readings.len(), 4);
    assert!(matches!(
        readings.first(),
        Some(EngineReading::Lines { lines, truncated: false }) if lines.len() == 2
    ));
    assert_eq!(readings.get(1), Some(&EngineReading::Rejected));
    assert!(matches!(
        readings.get(2),
        Some(EngineReading::Lines {
            truncated: true,
            ..
        })
    ));
    assert_eq!(readings.get(3), Some(&EngineReading::Failed));
    let description = parse_runner_description(&std::fs::read(data.join("describe.json"))?)?;
    assert_eq!(description.runtime_version.as_str(), "1.31.0");
    Ok(())
}

/// RV-2 finding 3: a greeting is the build `describe` reported only when the
/// runner version, the runtime and both models agree.
#[test]
fn a_greeting_names_one_build_exactly() -> TestResult {
    let greeting = parse_runner_output(&stream(&[LINE, IMAGE_ONE]), &[SIZE])?.greeting;
    let digest = |fill: char| Sha256Hex::parse(fill.to_string().repeat(64));
    let build = ScreenTextProvider {
        runner_sha256: digest('1')?,
        runner_version: ProviderLabel::parse("0.1.0")?,
        runtime_version: ProviderLabel::parse("1.31.0")?,
        detector_sha256: digest('d')?,
        recognizer_sha256: digest('e')?,
    };
    assert!(greeting.is_build(&build));
    let others = [
        ScreenTextProvider {
            runner_version: ProviderLabel::parse("0.1.1")?,
            ..build.clone()
        },
        ScreenTextProvider {
            runtime_version: ProviderLabel::parse("sha256-0123456789abcdef")?,
            ..build.clone()
        },
        ScreenTextProvider {
            detector_sha256: digest('0')?,
            ..build.clone()
        },
        ScreenTextProvider {
            recognizer_sha256: digest('0')?,
            ..build.clone()
        },
    ];
    for other in &others {
        assert!(!greeting.is_build(other), "{other:?}");
    }
    Ok(())
}

/// Protocol 2's greeting, from runner 0.2.0.
fn stream_two(records: &[&str]) -> Vec<u8> {
    let mut text = HELLO.replace("\"protocol\":1", "\"protocol\":2").replace(
        "\"runner_version\":\"0.1.0\"",
        "\"runner_version\":\"0.2.0\"",
    );
    for record in records {
        text.push('\n');
        text.push_str(record);
    }
    text.push('\n');
    text.into_bytes()
}

fn line_two(image: usize, text: &str, digest: char, reused_from: &str) -> String {
    let reuse = if reused_from == "null" {
        "null"
    } else {
        r#""identical""#
    };
    format!(
        r#"{{"record":"line","image":{image},"x":4,"y":5,"width":60,"height":12,"text":"{text}","text_cut":false,"confidence":0.9877,"crop_sha256":"{}","reused_from":{reused_from},"reuse":{reuse}}}"#,
        digest.to_string().repeat(64)
    )
}

fn image_two(image: usize, lines: usize, reused_from: &str) -> String {
    format!(
        r#"{{"record":"image","image":{image},"width":1280,"height":720,"lines":{lines},"truncated":false,"reused_from":{reused_from}}}"#
    )
}

#[test]
fn a_protocol_two_run_reads_as_protocol_one_and_names_the_lines_to_carry() -> TestResult {
    let records = [
        line_two(0, "Total", 'a', "null"),
        image_two(0, 1, "null"),
        line_two(1, "Total", 'a', r#"{"image":0}"#),
        line_two(1, "Sum", 'b', r#"{"carry":1}"#),
        image_two(1, 2, "null"),
        line_two(2, "Total", 'a', r#"{"image":0}"#),
        line_two(2, "Sum", 'b', r#"{"carry":1}"#),
        image_two(2, 2, "1"),
        String::from(r#"{"record":"error","image":3,"code":"image_invalid"}"#),
    ];
    let borrowed: Vec<&str> = records.iter().map(String::as_str).collect();
    let run = parse_runner_output_carried(&stream_two(&borrowed), &[SIZE; 4], 2)?;
    assert_eq!(run.protocol, 2);
    assert_eq!(run.readings.len(), 4);
    let texts: Vec<&str> = match run.readings.get(2) {
        Some(EngineReading::Lines { lines, .. }) => {
            lines.iter().map(|line| line.text.as_str()).collect()
        }
        _ => Vec::new(),
    };
    assert_eq!(texts, vec!["Total", "Sum"]);
    // The last image read is the third: the fourth was refused.
    assert_eq!(
        run.carry,
        vec![
            CarriedLine {
                crop_sha256: Sha256Hex::parse("a".repeat(64))?,
                text: String::from("Total"),
                text_cut: false,
                confidence_basis_points: 9_877,
            },
            CarriedLine {
                crop_sha256: Sha256Hex::parse("b".repeat(64))?,
                text: String::from("Sum"),
                text_cut: false,
                confidence_basis_points: 9_877,
            },
        ]
    );
    let old = parse_runner_output(&stream(&[LINE, IMAGE_ONE]), &[SIZE])?;
    assert_eq!((old.protocol, old.carry.len()), (1, 0));
    Ok(())
}

#[test]
fn a_reuse_must_name_an_earlier_image_or_a_carried_line() {
    let line_without_digest = r#"{"record":"line","image":0,"x":4,"y":5,"width":60,"height":12,"text":"x","text_cut":false,"confidence":0.9,"reused_from":null}"#;
    let line_one_with_digest = format!(
        r#"{{"record":"line","image":0,"x":4,"y":5,"width":60,"height":12,"text":"x","text_cut":false,"confidence":0.9,"crop_sha256":"{}"}}"#,
        "a".repeat(64)
    );
    let cases: Vec<(Vec<u8>, usize, RunnerOutputError)> = vec![
        (
            stream_two(&[line_without_digest, &image_two(0, 1, "null")]),
            1,
            RunnerOutputError::Malformed,
        ),
        (
            stream_two(&[&line_two(0, "x", 'A', "null"), &image_two(0, 1, "null")]),
            1,
            RunnerOutputError::Malformed,
        ),
        (
            stream(&[&line_one_with_digest, IMAGE_ONE]),
            1,
            RunnerOutputError::Inconsistent,
        ),
        (
            stream(&[
                r#"{"record":"image","image":0,"width":1280,"height":720,"lines":0,"truncated":false,"reused_from":0}"#,
            ]),
            1,
            RunnerOutputError::Inconsistent,
        ),
        (
            stream_two(&[
                &line_two(0, "x", 'a', r#"{"image":0}"#),
                &image_two(0, 1, "null"),
            ]),
            1,
            RunnerOutputError::Inconsistent,
        ),
        (
            stream_two(&[
                &line_two(0, "x", 'a', r#"{"carry":2}"#),
                &image_two(0, 1, "null"),
            ]),
            1,
            RunnerOutputError::Inconsistent,
        ),
        (
            stream_two(&[&image_two(0, 0, "null"), &image_two(1, 0, "1")]),
            2,
            RunnerOutputError::Inconsistent,
        ),
        (
            stream_two(&[
                &line_two(0, "x", 'a', r#"{"elsewhere":0}"#),
                &image_two(0, 1, "null"),
            ]),
            1,
            RunnerOutputError::Malformed,
        ),
    ];
    for (bytes, images, expected) in cases {
        assert_eq!(
            parse_runner_output_carried(&bytes, &vec![SIZE; images], 2).map(|run| run.readings),
            Err(expected)
        );
    }
    let other_size = stream_two(&[
        &image_two(0, 0, "null"),
        r#"{"record":"image","image":1,"width":640,"height":360,"lines":0,"truncated":false,"reused_from":0}"#,
    ]);
    assert_eq!(
        parse_runner_output_carried(&other_size, &[SIZE, (640, 360)], 0).map(|run| run.readings),
        Err(RunnerOutputError::Inconsistent)
    );
}

/// `VSift` asks only for identical reuse, so a similar one is refused, and the
/// rule and the source come together or not at all.
#[test]
fn a_reuse_names_its_rule_and_only_identical_is_taken() {
    let cases: Vec<(Vec<u8>, usize, RunnerOutputError)> = vec![
        (
            stream_two(&[
                &image_two(0, 0, "null"),
                &line_two(1, "x", 'a', r#"{"image":0}"#).replace(r#""identical""#, r#""similar""#),
                &image_two(1, 1, "null"),
            ]),
            2,
            RunnerOutputError::Inconsistent,
        ),
        (
            stream_two(&[
                &line_two(0, "x", 'a', "null").replace(r#""reuse":null"#, r#""reuse":"identical""#),
                &image_two(0, 1, "null"),
            ]),
            1,
            RunnerOutputError::Inconsistent,
        ),
        (
            stream_two(&[
                &image_two(0, 0, "null"),
                &line_two(1, "x", 'a', r#"{"image":0}"#).replace(r#","reuse":"identical""#, ""),
                &image_two(1, 1, "null"),
            ]),
            2,
            RunnerOutputError::Inconsistent,
        ),
        (
            stream_two(&[
                &line_two(0, "x", 'a', "null").replace(r#""reuse":null"#, r#""reuse":"close""#),
                &image_two(0, 1, "null"),
            ]),
            1,
            RunnerOutputError::Malformed,
        ),
    ];
    for (bytes, images, expected) in cases {
        assert_eq!(
            parse_runner_output_carried(&bytes, &vec![SIZE; images], 2).map(|run| run.readings),
            Err(expected)
        );
    }
}

#[test]
fn a_carried_line_is_written_back_as_the_runner_wrote_it() -> TestResult {
    let line = CarriedLine {
        crop_sha256: Sha256Hex::parse("a".repeat(64))?,
        text: String::from("Total \"4,731\""),
        text_cut: true,
        confidence_basis_points: 9_877,
    };
    let written: serde_json::Value = serde_json::from_str(&line.record())?;
    assert_eq!(
        written,
        serde_json::json!({
            "crop_sha256": "a".repeat(64),
            "text": "Total \"4,731\"",
            "text_cut": true,
            "confidence": 0.9877,
        })
    );
    Ok(())
}
