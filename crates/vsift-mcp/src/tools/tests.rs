//! Unit tests of the tool catalogue and argument building (ADR 0039
//! sections 2 and 3).

use std::ffi::OsString;

use serde_json::{Map, Value, json};

use super::{MAX_DRAFT_BYTES, Refusal, ToolName, invocation};

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn arguments(value: Value) -> Option<Map<String, Value>> {
    match value {
        Value::Object(map) => Some(map),
        _ => None,
    }
}

/// The whole argument list for `tool`, with one operator option.
fn line(tool: ToolName, value: Value) -> Result<Vec<String>, Refusal> {
    let call = invocation(tool, arguments(value))?;
    Ok(call
        .arguments
        .assemble(&[OsString::from("--session-root"), OsString::from("/root")])
        .into_iter()
        .map(|argument| argument.to_string_lossy().into_owned())
        .collect())
}

fn absolute_video() -> &'static str {
    if cfg!(windows) {
        r"C:\Users\example\Videos\a demo vidéo.mp4"
    } else {
        "/home/example/Videos/a demo vidéo.mp4"
    }
}

#[test]
fn every_tool_has_a_unique_name_that_parses_back() {
    for tool in ToolName::ALL {
        assert_eq!(ToolName::parse(tool.identifier()), Some(tool));
    }
    assert_eq!(ToolName::parse("watch"), None);
    assert_eq!(ToolName::parse("setup_install"), None);
}

#[test]
fn every_schema_is_a_closed_object_whose_required_members_are_properties() -> TestResult {
    for tool in ToolName::ALL {
        let schema = tool.input_schema();
        assert_eq!(schema.get("type"), Some(&Value::from("object")));
        assert_eq!(
            schema.get("additionalProperties"),
            Some(&Value::Bool(false))
        );
        let properties = schema
            .get("properties")
            .and_then(Value::as_object)
            .ok_or("no properties")?;
        for required in schema
            .get("required")
            .and_then(Value::as_array)
            .ok_or("no required")?
        {
            let name = required.as_str().ok_or("a required name is not text")?;
            assert!(
                properties.contains_key(name),
                "{} {name}",
                tool.identifier()
            );
        }
    }
    Ok(())
}

#[test]
fn values_are_flags_with_equals_and_positionals_follow_a_double_dash() -> TestResult {
    let built = line(
        ToolName::Search,
        json!({"session": "ses_0123456789abcdef0123456789abcdef", "query": "--help", "limit": 5}),
    )?;
    assert_eq!(
        built,
        [
            "search",
            "--json",
            "--session-root",
            "/root",
            "--query=--help",
            "--limit=5",
            "--view=brief",
            "--",
            "ses_0123456789abcdef0123456789abcdef",
        ]
    );
    // An identifier that looks like an option stays a positional.
    let built = line(ToolName::JobStatus, json!({"job": "--help"}))?;
    assert_eq!(built.last().map(String::as_str), Some("--help"));
    assert_eq!(built.get(built.len() - 2).map(String::as_str), Some("--"));
    Ok(())
}

#[test]
fn start_transcription_is_never_quick_and_takes_a_whole_first_window() -> TestResult {
    let built = line(ToolName::StartTranscription, json!({"session": "ses_x"}))?;
    assert!(built.contains(&"--mode=watched".to_owned()), "{built:?}");
    let built = line(
        ToolName::StartTranscription,
        json!({"session": "ses_x", "mode": "queued", "first_from_us": 1, "first_to_us": 2}),
    )?;
    assert!(built.contains(&"--mode=queued".to_owned()), "{built:?}");
    assert!(built.contains(&"--first=1:2".to_owned()), "{built:?}");
    assert_eq!(
        line(
            ToolName::StartTranscription,
            json!({"session": "ses_x", "mode": "quick"})
        ),
        Err(Refusal::Schema)
    );
    assert_eq!(
        line(
            ToolName::StartTranscription,
            json!({"session": "ses_x", "first_from_us": 1})
        ),
        Err(Refusal::Schema)
    );
    Ok(())
}

/// ADR 0040: `terms` becomes one `--terms` value joined by a comma and a
/// space; a term holding a comma, which the list could not carry, is refused
/// before any command runs. The CLI checks the rest.
#[test]
fn start_transcription_takes_the_persons_terms_as_one_flag() -> TestResult {
    let built = line(
        ToolName::StartTranscription,
        json!({"session": "ses_x", "terms": ["Lexeme Forms", "-dev", "SQL"]}),
    )?;
    assert!(
        built.contains(&"--terms=Lexeme Forms, -dev, SQL".to_owned()),
        "{built:?}"
    );
    let without = line(ToolName::StartTranscription, json!({"session": "ses_x"}))?;
    assert!(
        without
            .iter()
            .all(|argument| !argument.starts_with("--terms")),
        "{without:?}"
    );
    assert_eq!(
        line(
            ToolName::StartTranscription,
            json!({"session": "ses_x", "terms": ["Lexeme, Forms"]})
        ),
        Err(Refusal::CommaInTerm)
    );
    for refused in [json!([]), json!("SQL"), json!([1])] {
        assert_eq!(
            line(
                ToolName::StartTranscription,
                json!({"session": "ses_x", "terms": refused})
            ),
            Err(Refusal::Schema)
        );
    }
    Ok(())
}

/// The recording's language and the quick reading are the CLI's flags, and
/// neither is there unless the caller gave it. A language is checked by the
/// command; a reading is one of two words here.
#[test]
fn language_and_reading_are_flags_only_when_given() -> TestResult {
    let started = line(
        ToolName::StartTranscription,
        json!({"session": "ses_x", "language": "de"}),
    )?;
    assert!(started.contains(&"--language=de".to_owned()), "{started:?}");
    let plain = line(ToolName::StartTranscription, json!({"session": "ses_x"}))?;
    assert!(
        plain
            .iter()
            .all(|argument| !argument.starts_with("--language")),
        "{plain:?}"
    );
    for reading in ["complete", "quick"] {
        let read = line(
            ToolName::Ocr,
            json!({"session": "ses_x", "reading": reading}),
        )?;
        assert!(read.contains(&format!("--reading={reading}")), "{read:?}");
    }
    let plain = line(ToolName::Ocr, json!({"session": "ses_x"}))?;
    assert!(
        plain
            .iter()
            .all(|argument| !argument.starts_with("--reading")),
        "{plain:?}"
    );
    for refused in [json!("fast"), json!(true)] {
        assert_eq!(
            line(
                ToolName::Ocr,
                json!({"session": "ses_x", "reading": refused})
            ),
            Err(Refusal::Schema)
        );
    }
    assert_eq!(
        line(
            ToolName::StartTranscription,
            json!({"session": "ses_x", "language": 7})
        ),
        Err(Refusal::Schema)
    );
    Ok(())
}

#[test]
fn reads_default_to_the_brief_view_and_keep_full_on_request() -> TestResult {
    let built = line(
        ToolName::TranscriptGet,
        json!({"session": "ses_x", "since": "t"}),
    )?;
    assert!(built.contains(&"--view=brief".to_owned()), "{built:?}");
    let built = line(
        ToolName::TranscriptGet,
        json!({"session": "ses_x", "from_us": 0, "to_us": 1, "view": "full"}),
    )?;
    assert!(built.contains(&"--view=full".to_owned()), "{built:?}");
    Ok(())
}

#[test]
fn paths_must_be_absolute_and_keep_spaces_and_non_ascii_characters() -> TestResult {
    let built = line(ToolName::OpenRecording, json!({"path": absolute_video()}))?;
    assert_eq!(built.last().map(String::as_str), Some(absolute_video()));
    assert_eq!(
        line(ToolName::OpenRecording, json!({"path": "videos/demo.mp4"})),
        Err(Refusal::RelativePath)
    );
    assert_eq!(
        line(
            ToolName::OpenRecording,
            json!({"path": absolute_video(), "transcript": "demo.srt"})
        ),
        Err(Refusal::RelativePath)
    );
    Ok(())
}

/// The review of #662, condition 1: network shares, verbatim and device
/// paths are refused before any command runs, on every system, for the
/// recording and for a subtitle file.
#[test]
fn network_verbatim_and_device_paths_are_refused() {
    for path in [
        r"\\host\share\demo.mp4",
        r"\\?\UNC\host\share\demo.mp4",
        r"\\.\pipe\demo",
        r"\\?\C:\Videos\demo.mp4",
        "//host/share/demo.mp4",
        r"/\host\share\demo.mp4",
    ] {
        assert_eq!(
            line(ToolName::OpenRecording, json!({"path": path})),
            Err(Refusal::NotLocalPath),
            "{path}"
        );
        assert_eq!(
            line(
                ToolName::OpenRecording,
                json!({"path": absolute_video(), "transcript": path})
            ),
            Err(Refusal::NotLocalPath),
            "{path}"
        );
    }
}

#[test]
fn unknown_members_wrong_types_and_nul_characters_are_refused() {
    assert_eq!(
        line(
            ToolName::SessionStatus,
            json!({"session": "ses_x", "extra": 1})
        ),
        Err(Refusal::Schema)
    );
    assert_eq!(
        line(ToolName::SessionStatus, json!({"session": 7})),
        Err(Refusal::Schema)
    );
    assert_eq!(
        line(ToolName::SessionStatus, json!({})),
        Err(Refusal::Schema)
    );
    assert_eq!(
        line(
            ToolName::Search,
            json!({"session": "ses_x", "query": "a\u{0}b"})
        ),
        Err(Refusal::NulCharacter)
    );
}

/// #703: `handoff check` reads a report, so the draft goes to it as the one
/// `vsift-handoff` block of a report, within the CLI's limit.
#[test]
fn a_draft_goes_to_standard_input_within_the_cli_limit() -> TestResult {
    let call = invocation(
        ToolName::HandoffCheck,
        arguments(json!({"session": "ses_x", "draft": {"handoff_version": "1"}})),
    )
    .map_err(|refusal| format!("{refusal:?}"))?;
    assert_eq!(
        call.input.as_deref(),
        Some(&b"```vsift-handoff\n{\"handoff_version\":\"1\"}\n```\n"[..])
    );
    let large = "x".repeat(MAX_DRAFT_BYTES);
    assert!(matches!(
        invocation(
            ToolName::HandoffCheck,
            arguments(json!({"session": "ses_x", "draft": {"text": large}})),
        ),
        Err(Refusal::DraftTooLarge)
    ));
    Ok(())
}

#[test]
fn only_session_close_deletes_and_the_readers_say_so() {
    for tool in ToolName::ALL {
        assert_eq!(tool.destructive(), tool == ToolName::SessionClose);
        assert!(!(tool.read_only() && tool.destructive()));
    }
}

/// The maintainer's decision of 2026-12-22, as the skill has it: a session
/// stays open unless the person asks. The tool that closes it says so before
/// it says how, and finishing the work is never given as a reason.
#[test]
fn session_close_is_only_for_a_person_who_asks() {
    let description = ToolName::SessionClose.description();
    let asked = description.find("only when the person asks you to; otherwise leave it open");
    let order = description.find("after handoff_check found your report valid");
    assert!(asked.is_some() && asked < order, "{description}");
    assert!(
        !description.contains("when the investigation is done"),
        "{description}"
    );
}

#[test]
fn start_transcription_is_bounded_by_its_runner_handshake() {
    assert!(ToolName::StartTranscription.deadline().as_secs() <= 30);
}

#[test]
fn speakers_takes_at_most_sixty_minutes_and_no_engine_path() -> TestResult {
    let built = line(
        ToolName::Speakers,
        json!({"session": "ses_x", "from_us": 0, "to_us": 3_600_000_000_u64, "speakers": 2, "revision": "trv_y"}),
    )?;
    assert_eq!(
        built,
        [
            "transcript",
            "speakers",
            "--json",
            "--session-root",
            "/root",
            "--from=0",
            "--to=3600000000",
            "--speakers=2",
            "--revision=trv_y",
            "--",
            "ses_x",
        ]
    );
    assert_eq!(
        line(
            ToolName::Speakers,
            json!({"session": "ses_x", "from_us": 1, "to_us": 3_600_000_002_u64})
        ),
        Err(Refusal::SpeakerRangeTooLong)
    );
    // A reversed range and a count outside 1 to 16 are the CLI's to refuse,
    // as it refuses a person's (section 2: the child validates every value).
    for passed in [
        json!({"session": "ses_x", "from_us": 5, "to_us": 1}),
        json!({"session": "ses_x", "from_us": 0, "to_us": 1, "speakers": 17}),
    ] {
        assert!(line(ToolName::Speakers, passed).is_ok());
    }
    for refused in [
        json!({"session": "ses_x"}),
        json!({"session": "ses_x", "from_us": 0}),
        json!({"session": "ses_x", "from_us": 0, "to_us": 1, "speakers": 300}),
        json!({"session": "ses_x", "from_us": 0, "to_us": 1, "diarizer": "/tmp/x"}),
    ] {
        assert_eq!(line(ToolName::Speakers, refused), Err(Refusal::Schema));
    }
    Ok(())
}

#[test]
fn name_speaker_takes_a_name_or_clear_but_never_both() -> TestResult {
    let named = line(
        ToolName::NameSpeaker,
        json!({"session": "ses_x", "label": "S2", "name": "--Alice Example"}),
    )?;
    assert!(named.contains(&"--label=S2".to_owned()), "{named:?}");
    assert!(
        named.contains(&"--name=--Alice Example".to_owned()),
        "{named:?}"
    );
    assert!(!named.contains(&"--clear".to_owned()), "{named:?}");
    let cleared = line(
        ToolName::NameSpeaker,
        json!({"session": "ses_x", "label": "S2", "clear": true}),
    )?;
    assert!(cleared.contains(&"--clear".to_owned()), "{cleared:?}");
    assert!(
        !cleared
            .iter()
            .any(|argument| argument.starts_with("--name")),
        "{cleared:?}"
    );
    for refused in [
        json!({"session": "ses_x", "label": "S2"}),
        json!({"session": "ses_x", "label": "S2", "clear": false}),
        json!({"session": "ses_x", "label": "S2", "name": "Alice", "clear": true}),
    ] {
        assert_eq!(line(ToolName::NameSpeaker, refused), Err(Refusal::Schema));
    }
    Ok(())
}

#[test]
fn speakers_ends_after_the_cli_s_own_deadline_for_its_longest_range() {
    // The CLI's diarization deadline: 10 minutes plus twice the range.
    let cli = 10 * 60 + 2 * (super::MAX_SPEAKER_RANGE_MICROS / 1_000_000);
    assert!(ToolName::Speakers.deadline().as_secs() > cli);
    // Both write a speaker record inside the session, and delete nothing.
    for tool in [ToolName::Speakers, ToolName::NameSpeaker] {
        assert!(!tool.read_only() && !tool.destructive());
    }
}

/// #703: the report's one block reads back as the draft itself, even when a
/// string of the draft holds a line break and a fence of its own: compact JSON
/// keeps the whole draft on one line, so nothing in it closes the block.
#[test]
fn a_draft_stays_inside_its_block_whatever_its_strings_hold() -> TestResult {
    let draft = json!({
        "handoff_version": "1",
        "question": "Line one\n```\n```vsift-handoff\n{}\n```\nafter the fence",
        "items": ["```", "\r\n```\r\n"]
    });
    let call = invocation(
        ToolName::HandoffCheck,
        arguments(json!({"session": "ses_x", "draft": draft.clone()})),
    )
    .map_err(|refusal| format!("{refusal:?}"))?;
    let input = call.input.ok_or("no standard input")?;
    let report = String::from_utf8(input)?;
    assert_eq!(report.lines().count(), 3, "{report}");
    let block =
        vsift_contract::extract_handoff_block(&report).map_err(|finding| format!("{finding:?}"))?;
    assert_eq!(block, draft);
    Ok(())
}
