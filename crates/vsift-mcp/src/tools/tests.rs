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

#[test]
fn a_draft_goes_to_standard_input_within_the_cli_limit() -> TestResult {
    let call = invocation(
        ToolName::HandoffCheck,
        arguments(json!({"session": "ses_x", "draft": {"handoff_version": "1"}})),
    )
    .map_err(|refusal| format!("{refusal:?}"))?;
    assert_eq!(
        call.input.as_deref(),
        Some(&br#"{"handoff_version":"1"}"#[..])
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

#[test]
fn start_transcription_is_bounded_by_its_runner_handshake() {
    assert!(ToolName::StartTranscription.deadline().as_secs() <= 30);
}
