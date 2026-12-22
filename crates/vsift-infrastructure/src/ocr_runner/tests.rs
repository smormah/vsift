use vsift_application::EngineReading;

use vsift_domain::{LineOrigin, ProviderLabel, ScreenTextProvider, Sha256Hex};

use super::{
    CarriedLine, MAX_RUNNER_OUTPUT_BYTES, RunnerImage, RunnerOutputError,
    parse_quick_runner_output, parse_runner_description, parse_runner_output,
    parse_runner_output_carried,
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
/// Four images of one size, whose frames' timestamps are 100, 200, 300 and 400.
const IMAGES: [RunnerImage; 4] = [image_at(100), image_at(200), image_at(300), image_at(400)];
/// The frames two carried lines were recognised on.
const CARRIED: [i64; 2] = [7, 9];

const fn image_at(pts: i64) -> RunnerImage {
    RunnerImage {
        width: 1280,
        height: 720,
        pts,
    }
}

fn images(count: usize) -> Vec<RunnerImage> {
    IMAGES.into_iter().take(count).collect()
}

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
    let readings = parse_runner_output(&output, &IMAGES)?.readings;
    let Some(EngineReading::Lines {
        lines,
        truncated: false,
        same_as_previous: false,
        lines_similar: 0,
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
            truncated: true,
            same_as_previous: false,
            lines_similar: 0,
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
    for (bytes, count, expected) in cases {
        assert_eq!(
            parse_runner_output(&bytes, &images(count)),
            Err(expected),
            "{}",
            String::from_utf8_lossy(bytes.get(..bytes.len().min(160)).unwrap_or_default())
        );
    }
}

#[test]
fn a_line_cut_by_the_runner_marks_its_reading_truncated() -> TestResult {
    let cut = LINE.replace("\"text_cut\":false", "\"text_cut\":true");
    let readings = parse_runner_output(&stream(&[&cut, IMAGE_ONE]), &images(1))?.readings;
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
        parse_runner_output(&stream(&records), &images(1)),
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
    let run = parse_runner_output_carried(&bytes, &IMAGES, &[7])?;
    assert_eq!(run.protocol, 2);
    assert_eq!(run.readings.get(2), Some(&EngineReading::Rejected));
    let carried: Vec<(&str, i64)> = run
        .carry
        .iter()
        .map(|line| (line.text.as_str(), line.recognised_on))
        .collect();
    assert_eq!(carried, vec![("Página principal", 400), ("Total", 7)]);
    // The second image repeats the first, so none of its lines was recognised on it.
    assert!(matches!(
        run.readings.get(1),
        Some(EngineReading::Lines { lines, same_as_previous: true, .. })
            if lines.iter().map(|line| line.origin).eq([
                LineOrigin::Identical { pts: 7 },
                LineOrigin::Identical { pts: 100 },
            ])
    ));
    assert_eq!(
        parse_runner_output(&bytes, &IMAGES).map(|run| run.readings),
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
    let run = parse_runner_output(&std::fs::read(data.join("four-images.jsonl"))?, &IMAGES)?;
    assert_eq!(run.greeting.runtime_version.as_str(), "1.31.0");
    let readings = run.readings;
    assert_eq!(readings.len(), 4);
    assert!(matches!(
        readings.first(),
        Some(EngineReading::Lines { lines, truncated: false, .. }) if lines.len() == 2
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
    let greeting = parse_runner_output(&stream(&[LINE, IMAGE_ONE]), &images(1))?.greeting;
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
        r#"{{"record":"image","image":{image},"width":1280,"height":720,"lines":{lines},"truncated":false,"reused_from":{reused_from},"lines_similar":0}}"#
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
    let run = parse_runner_output_carried(&stream_two(&borrowed), &IMAGES, &CARRIED)?;
    assert_eq!(run.protocol, 2);
    assert_eq!(run.readings.len(), 4);
    let read = |image: usize| match run.readings.get(image) {
        Some(EngineReading::Lines {
            lines,
            same_as_previous,
            ..
        }) => (
            lines
                .iter()
                .map(|line| (line.text.as_str(), line.origin))
                .collect(),
            *same_as_previous,
        ),
        _ => (Vec::new(), false),
    };
    // A line reused twice still names the frame it was recognised on, and a
    // carried one the frame of an earlier run.
    let total = ("Total", LineOrigin::Identical { pts: 100 });
    let sum = ("Sum", LineOrigin::Identical { pts: 9 });
    assert_eq!(read(0), (vec![("Total", LineOrigin::Recognised)], false));
    assert_eq!(read(1), (vec![total, sum], false));
    assert_eq!(read(2), (vec![total, sum], true));
    // The last image read is the third: the fourth was refused.
    assert_eq!(
        run.carry,
        vec![
            CarriedLine {
                crop_sha256: Sha256Hex::parse("a".repeat(64))?,
                text: String::from("Total"),
                text_cut: false,
                confidence_basis_points: 9_877,
                recognised_on: 100,
            },
            CarriedLine {
                crop_sha256: Sha256Hex::parse("b".repeat(64))?,
                text: String::from("Sum"),
                text_cut: false,
                confidence_basis_points: 9_877,
                recognised_on: 9,
            },
        ]
    );
    let old = parse_runner_output(&stream(&[LINE, IMAGE_ONE]), &images(1))?;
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
        // An image that repeats another holds no line recognised on it.
        (
            stream_two(&[
                &line_two(0, "x", 'a', "null"),
                &image_two(0, 1, "null"),
                &line_two(1, "x", 'a', "null"),
                &image_two(1, 1, "0"),
            ]),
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
    for (bytes, count, expected) in cases {
        assert_eq!(
            parse_runner_output_carried(&bytes, &images(count), &CARRIED).map(|run| run.readings),
            Err(expected)
        );
    }
    let other_size = stream_two(&[
        &image_two(0, 0, "null"),
        r#"{"record":"image","image":1,"width":640,"height":360,"lines":0,"truncated":false,"reused_from":0,"lines_similar":0}"#,
    ]);
    let smaller = RunnerImage {
        width: 640,
        height: 360,
        pts: 200,
    };
    assert_eq!(
        parse_runner_output_carried(&other_size, &[image_at(100), smaller], &[])
            .map(|run| run.readings),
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
    for (bytes, count, expected) in cases {
        assert_eq!(
            parse_runner_output_carried(&bytes, &images(count), &CARRIED).map(|run| run.readings),
            Err(expected)
        );
    }
}

/// A line can take a similar reading and be dropped without a record, so the
/// `image` record's count is what tells of it: required under protocol 2,
/// refused under protocol 1, and 0 while `VSift` asks only for identical reuse.
#[test]
fn an_image_that_counts_similar_lines_is_refused() -> TestResult {
    let image = image_two(0, 0, "null");
    let accepted = parse_runner_output(&stream_two(&[&image]), &images(1))?;
    assert_eq!(accepted.readings.len(), 1);
    let without = image.replace(r#","lines_similar":0"#, "");
    assert_ne!(without, image);
    let one = image.replace(r#""lines_similar":0"#, r#""lines_similar":1"#);
    let under_protocol_one = IMAGE_ONE.replace(r#""lines":1"#, r#""lines":0"#).replace(
        r#""truncated":false"#,
        r#""truncated":false,"lines_similar":0"#,
    );
    for bytes in [
        stream_two(&[&without]),
        stream_two(&[&one]),
        stream(&[&under_protocol_one]),
    ] {
        assert_eq!(
            parse_runner_output(&bytes, &images(1)).map(|run| run.readings),
            Err(RunnerOutputError::Inconsistent)
        );
    }
    Ok(())
}

#[test]
fn a_carried_line_is_written_back_as_the_runner_wrote_it() -> TestResult {
    let line = CarriedLine {
        crop_sha256: Sha256Hex::parse("a".repeat(64))?,
        text: String::from("Total \"4,731\""),
        text_cut: true,
        confidence_basis_points: 9_877,
        recognised_on: 50,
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

/// Runner 0.2.0 asked for `--reuse similar`: a quick run takes its lines, says
/// so, and never carries them, since a carried line passes for exact.
#[test]
fn only_a_quick_run_takes_a_similar_line_and_it_is_not_carried() -> TestResult {
    let similar = line_two(1, "Total 1", 'b', r#"{"image":0}"#)
        .replace(r#""reuse":"identical""#, r#""reuse":"similar""#);
    let records = [
        line_two(0, "Total 1", 'a', "null"),
        image_two(0, 1, "null"),
        similar,
        line_two(1, "Sum", 'c', "null"),
        with_similar(&image_two(1, 2, "null"), 1),
    ];
    let borrowed: Vec<&str> = records.iter().map(String::as_str).collect();
    let output = stream_two(&borrowed);
    assert_eq!(
        parse_runner_output_carried(&output, &images(2), &[]),
        Err(RunnerOutputError::Inconsistent),
        "a complete run did not ask for it"
    );
    let run = parse_quick_runner_output(&output, &images(2), &[])?;
    let Some(EngineReading::Lines {
        lines,
        lines_similar: 1,
        ..
    }) = run.readings.get(1)
    else {
        return Err("no reading, or not marked".into());
    };
    let origins: Vec<LineOrigin> = lines.iter().map(|line| line.origin).collect();
    assert_eq!(
        origins,
        vec![LineOrigin::Similar { pts: 100 }, LineOrigin::Recognised]
    );
    let carried: Vec<&str> = run.carry.iter().map(|line| line.text.as_str()).collect();
    assert_eq!(carried, vec!["Sum"]);
    let unnamed = line_two(0, "x", 'a', "null").replace(r#""reuse":null"#, r#""reuse":"similar""#);
    assert_eq!(
        parse_quick_runner_output(
            &stream_two(&[&unnamed, &image_two(0, 1, "null")]),
            &images(1),
            &[]
        ),
        Err(RunnerOutputError::Inconsistent),
        "a rule without a frame"
    );
    Ok(())
}

/// The count of an `image` record, which is 0 as `image_two` writes it.
fn with_similar(image: &str, count: usize) -> String {
    image.replace(
        r#""lines_similar":0"#,
        &format!(r#""lines_similar":{count}"#),
    )
}

/// A quick run's counts: a line taken by similarity may have been dropped, so an
/// image can count more than it writes, and none less. The first image has
/// nothing to look like, and an image that repeats another has its count.
#[test]
fn a_quick_run_counts_the_similar_lines_it_dropped() {
    let first = image_two(0, 0, "null");
    let second = with_similar(&image_two(1, 0, "null"), 2);
    let counts = |records: &[&str], quick: bool| {
        let output = stream_two(records);
        let images = images(records.len());
        let run = if quick {
            parse_quick_runner_output(&output, &images, &[])
        } else {
            parse_runner_output_carried(&output, &images, &[])
        }?;
        Ok(run
            .readings
            .iter()
            .map(|reading| match reading {
                EngineReading::Lines { lines_similar, .. } => *lines_similar,
                EngineReading::Rejected | EngineReading::Failed => 0,
            })
            .collect::<Vec<_>>())
    };
    let repeated = with_similar(&image_two(2, 0, "1"), 2);
    assert_eq!(
        counts(&[&first, &second, &repeated], true),
        Ok(vec![0, 2, 2])
    );
    for (records, quick, what) in [
        (
            vec![first.as_str(), second.as_str()],
            false,
            "not asked for",
        ),
        (vec![&with_similar(&first, 1)], true, "the first image"),
        (
            vec![&first, &second, &image_two(2, 0, "1")],
            true,
            "a repeated image with another count",
        ),
    ] {
        assert_eq!(
            counts(&records, quick),
            Err(RunnerOutputError::Inconsistent),
            "{what}"
        );
    }
    let similar = line_two(1, "x", 'b', r#"{"image":0}"#)
        .replace(r#""reuse":"identical""#, r#""reuse":"similar""#);
    let uncounted = stream_two(&[
        &line_two(0, "x", 'a', "null"),
        &image_two(0, 1, "null"),
        &similar,
        &image_two(1, 1, "null"),
    ]);
    assert_eq!(
        parse_quick_runner_output(&uncounted, &images(2), &[]),
        Err(RunnerOutputError::Inconsistent),
        "a similar line that is not counted"
    );
}
