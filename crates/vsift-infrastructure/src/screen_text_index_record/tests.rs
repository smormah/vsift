use std::num::NonZeroU32;

use vsift_application::{
    SessionStorageError, quick_screen_text_line_id, screen_text_index_id, screen_text_line_id,
};
use vsift_domain::{
    Confidence, ConfidenceOrigin, DEFAULT_READ_PERIOD_MICROS, FrameDimensions, FrameRef,
    LineOrigin, MediaTime, ProviderLabel, ReadTarget, ScreenText, ScreenTextFailure,
    ScreenTextFrame, ScreenTextIndex, ScreenTextIndexParts, ScreenTextLine, ScreenTextOutcome,
    ScreenTextProfile, ScreenTextProvider, ScreenTextReading, ScreenTextScope, SessionId,
    Sha256Hex, SourceId, TextRegion, TimeBase, VisualCandidateId,
};

use super::{decode_screen_text_index_record, encode_screen_text_index_record};

type TestResult = Result<(), Box<dyn std::error::Error>>;
type Built<T> = Result<T, Box<dyn std::error::Error>>;

pub(crate) fn sample_index(session: &SessionId) -> Built<ScreenTextIndex> {
    let digest = |fill: char| Sha256Hex::parse(fill.to_string().repeat(64));
    let scope = ScreenTextScope {
        session_id: session.clone(),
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
    };
    let dimensions = FrameDimensions::new(1280, 720)?;
    let frame = |pts: i64| -> Built<FrameRef> {
        Ok(FrameRef {
            stream_index: 0,
            time_base: TimeBase::new(1, 30)?,
            pts,
            time: MediaTime::from_micros(u64::try_from(pts)? * 1_000_000 / 30),
            dimensions,
        })
    };
    let read = ScreenTextFrame {
        frame: frame(30)?,
        targets: vec![
            ReadTarget {
                time: MediaTime::from_micros(1_000_000),
                candidate: None,
            },
            ReadTarget {
                time: MediaTime::from_micros(1_000_000),
                candidate: Some(VisualCandidateId::parse(format!("vcd_{}", "c".repeat(32)))?),
            },
        ],
        outcome: ScreenTextOutcome::Read {
            lines: vec![
                ScreenTextLine {
                    id: screen_text_line_id(&scope, 30, 1)?,
                    region: TextRegion::new(40, 28, 300, 14, dimensions)?,
                    text: ScreenText::parse("Página principal")?,
                    confidence: Confidence::provider_score(
                        9_912,
                        ConfidenceOrigin::ProviderUncalibrated,
                    )?,
                    origin: LineOrigin::Recognised,
                },
                ScreenTextLine {
                    id: screen_text_line_id(&scope, 30, 2)?,
                    region: TextRegion::new(40, 60, 200, 14, dimensions)?,
                    text: ScreenText::parse("Total \"4,731,145\"")?,
                    confidence: Confidence::provider_score(
                        8_001,
                        ConfidenceOrigin::ProviderUncalibrated,
                    )?,
                    origin: LineOrigin::Recognised,
                },
            ],
            truncated: true,
            reading: ScreenTextReading::Complete,
        },
    };
    let failed = ScreenTextFrame {
        frame: frame(300)?,
        targets: vec![ReadTarget {
            time: MediaTime::from_micros(10_000_000),
            candidate: None,
        }],
        outcome: ScreenTextOutcome::Failed(ScreenTextFailure::ImageRejected),
    };
    let revision = NonZeroU32::new(2).ok_or("revision")?;
    Ok(ScreenTextIndex::new(ScreenTextIndexParts {
        id: screen_text_index_id(&scope, revision)?,
        revision,
        scope,
        period_micros: DEFAULT_READ_PERIOD_MICROS,
        frames: vec![read, failed],
        unresolved: vec![ReadTarget {
            time: MediaTime::from_micros(60_000_000),
            candidate: None,
        }],
    })?)
}

fn session() -> Built<SessionId> {
    Ok(SessionId::parse("ses_0123456789abcdef")?)
}

#[test]
fn a_record_round_trips_exactly() -> TestResult {
    let session = session()?;
    let index = sample_index(&session)?;
    let bytes = encode_screen_text_index_record(&index)?;
    assert_eq!(decode_screen_text_index_record(&bytes, &session)?, index);
    let text = String::from_utf8(bytes)?;
    assert!(text.contains("\"format\":\"vsift.screen_text_index_record\""));
    assert!(!text.contains("png"), "the record holds no pixels");
    Ok(())
}

#[test]
fn a_record_of_another_session_or_with_an_edited_identity_is_refused() -> TestResult {
    let session = session()?;
    let bytes = encode_screen_text_index_record(&sample_index(&session)?)?;
    let other = SessionId::parse("ses_fedcba9876543210")?;
    assert_eq!(
        decode_screen_text_index_record(&bytes, &other),
        Err(SessionStorageError::IntegrityFailure)
    );
    let text = String::from_utf8(bytes)?;
    let mut value: serde_json::Value = serde_json::from_str(&text)?;
    if let Some(line) = value.pointer_mut("/frames/0/lines/1") {
        line["id"] = serde_json::Value::from("stl_0000000000000000");
    }
    let edited = serde_json::to_vec(&value)?;
    assert_eq!(
        decode_screen_text_index_record(&edited, &session),
        Err(SessionStorageError::IntegrityFailure)
    );
    Ok(())
}

#[test]
fn a_record_that_breaks_a_domain_rule_or_holds_an_unknown_field_is_refused() -> TestResult {
    let session = session()?;
    let text = String::from_utf8(encode_screen_text_index_record(&sample_index(&session)?)?)?;
    let base: serde_json::Value = serde_json::from_str(&text)?;
    let edits: [(&str, serde_json::Value); 6] = [
        ("/frames/0/lines/0/x", serde_json::Value::from(1_270)),
        (
            "/frames/0/lines/0/text",
            serde_json::Value::from("bad\u{7}text"),
        ),
        (
            "/frames/0/lines/0/confidence_bp",
            serde_json::Value::from(10_001),
        ),
        ("/frames/1/pts", serde_json::Value::from(1)),
        ("/period_us", serde_json::Value::from(1)),
        ("/profile", serde_json::Value::from("tesseract")),
    ];
    for (pointer, replacement) in edits {
        let mut value = base.clone();
        if let Some(slot) = value.pointer_mut(pointer) {
            *slot = replacement;
        }
        assert_eq!(
            decode_screen_text_index_record(&serde_json::to_vec(&value)?, &session),
            Err(SessionStorageError::IntegrityFailure),
            "{pointer}"
        );
    }
    let mut extra = base.clone();
    extra["extra"] = serde_json::Value::from(true);
    assert_eq!(
        decode_screen_text_index_record(&serde_json::to_vec(&extra)?, &session),
        Err(SessionStorageError::IntegrityFailure)
    );
    let mut failed_with_lines = base.clone();
    if let Some(frame) = failed_with_lines.pointer_mut("/frames/1") {
        frame["lines"] = serde_json::json!([]);
    }
    assert_eq!(
        decode_screen_text_index_record(&serde_json::to_vec(&failed_with_lines)?, &session),
        Err(SessionStorageError::IntegrityFailure)
    );
    Ok(())
}

#[test]
fn a_newer_record_version_is_unsupported_not_damaged() -> TestResult {
    let session = session()?;
    let text = String::from_utf8(encode_screen_text_index_record(&sample_index(&session)?)?)?;
    let mut value: serde_json::Value = serde_json::from_str(&text)?;
    value["schema_version"] = serde_json::Value::from(3);
    assert_eq!(
        decode_screen_text_index_record(&serde_json::to_vec(&value)?, &session),
        Err(SessionStorageError::UnsupportedVersion)
    );
    Ok(())
}

/// The sample with a third frame at 12 s that reuses the first line of the frame at 1 s.
fn reusing_index(session: &SessionId) -> Built<ScreenTextIndex> {
    let sample = sample_index(session)?;
    let scope = sample.scope().clone();
    let mut frames = sample.frames().to_vec();
    let first = frames.first().ok_or("no frame")?.clone();
    let mut line = first.lines().first().ok_or("no line")?.clone();
    line.id = screen_text_line_id(&scope, 360, 1)?;
    line.origin = LineOrigin::Identical { pts: 30 };
    frames.push(ScreenTextFrame {
        frame: FrameRef {
            pts: 360,
            time: MediaTime::from_micros(12_000_000),
            ..first.frame
        },
        targets: vec![ReadTarget {
            time: MediaTime::from_micros(12_000_000),
            candidate: None,
        }],
        outcome: ScreenTextOutcome::Read {
            lines: vec![line],
            truncated: false,
            reading: ScreenTextReading::Complete,
        },
    });
    Ok(ScreenTextIndex::new(ScreenTextIndexParts {
        id: sample.id().clone(),
        revision: sample.revision(),
        scope,
        period_micros: DEFAULT_READ_PERIOD_MICROS,
        frames,
        unresolved: Vec::new(),
    })?)
}

/// Story Q22: only a revision with a reused line is written as version 2, so an
/// older `VSift` still reads every other one.
#[test]
fn a_reused_line_makes_the_record_version_two() -> TestResult {
    let session = session()?;
    let plain: serde_json::Value =
        serde_json::from_slice(&encode_screen_text_index_record(&sample_index(&session)?)?)?;
    assert_eq!(plain["schema_version"], 1);
    assert!(!plain.to_string().contains("read_on_pts"));

    let index = reusing_index(&session)?;
    let bytes = encode_screen_text_index_record(&index)?;
    assert_eq!(decode_screen_text_index_record(&bytes, &session)?, index);
    let record: serde_json::Value = serde_json::from_slice(&bytes)?;
    assert_eq!(record["schema_version"], 2);
    assert_eq!(record["frames"][2]["lines"][0]["read_on_pts"], 30);
    assert_eq!(record["frames"][0]["lines"][0].get("read_on_pts"), None);
    Ok(())
}

/// A version that does not match its lines, and an origin that is the line's own
/// frame, a frame the record does not hold or one that failed, are refused.
#[test]
fn an_edited_origin_or_a_wrong_version_is_refused() -> TestResult {
    let session = session()?;
    let refused = |value: &serde_json::Value| -> Built<bool> {
        Ok(
            decode_screen_text_index_record(&serde_json::to_vec(value)?, &session)
                == Err(SessionStorageError::IntegrityFailure),
        )
    };
    let mut plain: serde_json::Value =
        serde_json::from_slice(&encode_screen_text_index_record(&sample_index(&session)?)?)?;
    plain["schema_version"] = 2.into();
    assert!(refused(&plain)?, "version 2 without a reused line");
    let record: serde_json::Value =
        serde_json::from_slice(&encode_screen_text_index_record(&reusing_index(&session)?)?)?;
    let mut old = record.clone();
    old["schema_version"] = 1.into();
    assert!(refused(&old)?, "version 1 with a reused line");
    for (pts, what) in [(360, "own"), (31, "unknown"), (300, "failed")] {
        let mut edited = record.clone();
        edited["frames"][2]["lines"][0]["read_on_pts"] = pts.into();
        assert!(refused(&edited)?, "{what}");
    }
    let mut emptied = record;
    emptied["frames"][0]["lines"] = serde_json::json!([]);
    assert!(refused(&emptied)?, "a frame without text");
    Ok(())
}

/// A line taken by similarity keeps its rule, so no later reading takes it for
/// an exact one. A rule that is unknown or names no frame is refused.
#[test]
fn a_similar_line_keeps_its_rule_in_the_record() -> TestResult {
    let session = session()?;
    let exact = reusing_index(&session)?;
    let mut frames = exact.frames().to_vec();
    let frame = frames.last_mut().ok_or("no frame")?;
    if let ScreenTextOutcome::Read { lines, reading, .. } = &mut frame.outcome {
        *reading = ScreenTextReading::Quick;
        for line in lines {
            line.id = quick_screen_text_line_id(exact.scope(), 360, 1)?;
            line.origin = LineOrigin::Similar { pts: 30 };
        }
    }
    let index = ScreenTextIndex::new(ScreenTextIndexParts {
        id: exact.id().clone(),
        revision: exact.revision(),
        scope: exact.scope().clone(),
        period_micros: DEFAULT_READ_PERIOD_MICROS,
        frames,
        unresolved: Vec::new(),
    })?;
    let bytes = encode_screen_text_index_record(&index)?;
    assert_eq!(decode_screen_text_index_record(&bytes, &session)?, index);
    let record: serde_json::Value = serde_json::from_slice(&bytes)?;
    assert_eq!(record["schema_version"], 2);
    assert_eq!(record["frames"][2]["lines"][0]["reuse"], "similar");
    assert_eq!(record["frames"][2]["reading"], "quick");
    assert_eq!(record["frames"][0].get("reading"), None);
    let exact: serde_json::Value =
        serde_json::from_slice(&encode_screen_text_index_record(&exact)?)?;
    assert_eq!(exact["frames"][2]["lines"][0].get("reuse"), None);

    let refused = |value: &serde_json::Value| -> Built<bool> {
        Ok(
            decode_screen_text_index_record(&serde_json::to_vec(value)?, &session)
                == Err(SessionStorageError::IntegrityFailure),
        )
    };
    // A frame read quickly may hold exact lines too, so the rule alone can go
    // unnoticed; the frame passed off as read completely cannot, by its line ids.
    let mut hidden = record.clone();
    hidden["frames"][2]["lines"][0]
        .as_object_mut()
        .ok_or("no line")?
        .remove("reuse");
    hidden["frames"][2]
        .as_object_mut()
        .ok_or("no frame")?
        .remove("reading");
    assert!(refused(&hidden)?, "a quick frame passed off as complete");
    let mut unmarked = record.clone();
    unmarked["frames"][2]
        .as_object_mut()
        .ok_or("no frame")?
        .remove("reading");
    assert!(refused(&unmarked)?, "a similar line on an unmarked frame");
    let mut unknown = record.clone();
    unknown["frames"][2]["lines"][0]["reuse"] = "identical".into();
    assert!(refused(&unknown)?, "a rule the record never names");
    let mut unnamed = record;
    unnamed["frames"][0]["lines"][0]["reuse"] = "similar".into();
    assert!(refused(&unnamed)?, "a rule without a frame");
    Ok(())
}

/// A frame read quickly whose similar line was dropped has no reused line, and
/// its mark alone makes the record version 2, so no reader takes it for a frame
/// read completely. Only a read frame has the mark, and its one value is `quick`.
#[test]
fn a_frame_read_quickly_keeps_its_mark_without_a_similar_line() -> TestResult {
    let session = session()?;
    let mut parts = sample_index(&session)?.into_parts();
    let frame = parts.frames.first_mut().ok_or("no frame")?;
    let pts = frame.frame.pts;
    if let ScreenTextOutcome::Read { lines, reading, .. } = &mut frame.outcome {
        *reading = ScreenTextReading::Quick;
        for (ordinal, line) in (1..).zip(lines) {
            line.id = quick_screen_text_line_id(&parts.scope, pts, ordinal)?;
        }
    }
    let index = ScreenTextIndex::new(parts)?;
    let bytes = encode_screen_text_index_record(&index)?;
    assert_eq!(decode_screen_text_index_record(&bytes, &session)?, index);
    let record: serde_json::Value = serde_json::from_slice(&bytes)?;
    assert_eq!(record["schema_version"], 2);
    assert_eq!(record["frames"][0]["reading"], "quick");
    assert!(!record.to_string().contains("read_on_pts"));

    let refused = |value: &serde_json::Value| -> Built<bool> {
        Ok(
            decode_screen_text_index_record(&serde_json::to_vec(value)?, &session)
                == Err(SessionStorageError::IntegrityFailure),
        )
    };
    let mut old = record.clone();
    old["schema_version"] = 1.into();
    assert!(refused(&old)?, "version 1 with a marked frame");
    let mut complete = record.clone();
    complete["frames"][0]["reading"] = "complete".into();
    assert!(refused(&complete)?, "a value the record never writes");
    let mut failed = record;
    failed["frames"][1]["reading"] = "quick".into();
    assert!(refused(&failed)?, "a frame that was not read");
    Ok(())
}
