//! JSON Schema and compatibility fixtures for the public v1 contract.

use std::{fmt::Write as _, fs, io, path::PathBuf};

use assert_cmd::Command;
use serde::Deserialize;
use serde_json::Value;

/// A folder the test creates under the temporary folder and removes when it
/// drops, also when the test fails (#423). The configuration base the binary
/// is given is a child that does not exist until something creates it; the
/// guard removes only the folder it made (`create_dir` fails on one that
/// already exists).
struct Scratch(PathBuf);

impl Scratch {
    fn new(prefix: &str) -> Result<Self, Box<dyn std::error::Error>> {
        let mut random = [0_u8; 16];
        getrandom::fill(&mut random).map_err(|_| io::Error::other("random source failed"))?;
        let mut name = format!("{prefix}-");
        for byte in random {
            write!(&mut name, "{byte:02x}")?;
        }
        let path = std::env::temp_dir().join(name);
        fs::create_dir(&path)?;
        Ok(Self(path))
    }

    fn base(&self) -> PathBuf {
        self.0.join("base")
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn schema_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../schemas/v1")
}

fn load(relative_path: &str) -> Result<Value, Box<dyn std::error::Error>> {
    Ok(serde_json::from_str(&fs::read_to_string(
        schema_root().join(relative_path),
    )?)?)
}

fn validate(schema: &Value, instance: &Value) -> Result<(), Box<dyn std::error::Error>> {
    let validator = jsonschema::validator_for(schema)?;
    validator
        .validate(instance)
        .map_err(|error| io::Error::other(error.to_string()))?;
    Ok(())
}

#[test]
fn every_published_example_validates_against_its_schema() -> Result<(), Box<dyn std::error::Error>>
{
    for (schema_path, example_path) in [
        (
            "setup-check-response.schema.json",
            "examples/setup-check.blocked.json",
        ),
        (
            "setup-check-response.schema.json",
            "examples/setup-check.local-asr.json",
        ),
        (
            "setup-check-response.schema.json",
            "examples/setup-check.timed-out.json",
        ),
        (
            "setup-check-response.schema.json",
            "examples/setup-check.managed-update.json",
        ),
        (
            "setup-check-response.schema.json",
            "examples/setup-check.larger-model-not-in-use.json",
        ),
        (
            "operation-response.schema.json",
            "examples/operation-error.json",
        ),
        (
            "operation-response.schema.json",
            "examples/parse-failure.json",
        ),
        (
            "setup-plan-unqualified.schema.json",
            "examples/setup-plan.unqualified.json",
        ),
        (
            "setup-plan.schema.json",
            "examples/setup-plan.unavailable.json",
        ),
        (
            "setup-plan.schema.json",
            "examples/setup-plan.timed-out.json",
        ),
        ("terminal-event.schema.json", "examples/terminal-event.json"),
        ("config.schema.json", "examples/config.json"),
    ] {
        validate(&load(schema_path)?, &load(example_path)?)?;
    }
    Ok(())
}

#[test]
fn strict_schemas_reject_unknown_fields() -> Result<(), Box<dyn std::error::Error>> {
    for (schema_path, example_path) in [
        (
            "setup-check-response.schema.json",
            "examples/setup-check.blocked.json",
        ),
        (
            "setup-check-response.schema.json",
            "examples/setup-check.local-asr.json",
        ),
        (
            "setup-check-response.schema.json",
            "examples/setup-check.timed-out.json",
        ),
        (
            "setup-check-response.schema.json",
            "examples/setup-check.managed-update.json",
        ),
        (
            "operation-response.schema.json",
            "examples/operation-error.json",
        ),
        (
            "operation-response.schema.json",
            "examples/parse-failure.json",
        ),
        (
            "setup-plan-unqualified.schema.json",
            "examples/setup-plan.unqualified.json",
        ),
        (
            "setup-plan.schema.json",
            "examples/setup-plan.unavailable.json",
        ),
        (
            "setup-plan.schema.json",
            "examples/setup-plan.timed-out.json",
        ),
        ("terminal-event.schema.json", "examples/terminal-event.json"),
        ("config.schema.json", "examples/config.json"),
    ] {
        let schema = load(schema_path)?;
        let mut instance = load(example_path)?;
        let object = instance
            .as_object_mut()
            .ok_or_else(|| io::Error::other("contract example is not an object"))?;
        object.insert(String::from("unknown"), Value::Bool(true));
        assert!(!jsonschema::validator_for(&schema)?.is_valid(&instance));
    }
    Ok(())
}

#[test]
fn terminal_event_embeds_a_valid_operation_response() -> Result<(), Box<dyn std::error::Error>> {
    let event = load("examples/terminal-event.json")?;
    validate(&load("operation-response.schema.json")?, &event["result"])?;
    Ok(())
}

/// The frozen blocked `setup check` is the Ubuntu 24.04 x86-64 answer; this
/// turns it into this host's (ADR 0032: a catalogue may offer only some
/// components, and the optional online links are Ubuntu's alone).
fn adjust_for_host(blocked: &mut Value) -> Result<(), Box<dyn std::error::Error>> {
    // ADR 0032: a host's catalogue may offer only some components (Windows
    // offers FFmpeg and FFprobe, not whisper.cpp yet).
    let host = vsift_infrastructure::accepted_host_catalogue()?;
    for dependency in blocked["dependencies"]
        .as_array_mut()
        .ok_or_else(|| io::Error::other("example has no dependencies"))?
    {
        let supplier = if dependency["dependency"] == "whisper" {
            vsift_domain::ManagedComponent::WhisperCli
        } else {
            vsift_domain::ManagedComponent::MediaTools
        };
        let offered = host.as_ref().is_some_and(|catalogue| {
            catalogue
                .artifacts
                .iter()
                .any(|artifact| artifact.component == supplier)
        });
        if !offered {
            dependency["remediation"]["managed_install"] = Value::from("unavailable_target");
        }
    }
    if vsift_infrastructure::detect_managed_target()
        != vsift_domain::ManagedTarget::Ubuntu2404X86_64
    {
        // Nor is the optional online-links component offered there.
        let unavailable = |component: vsift_application::OptionalComponent| {
            serde_json::json!({
                "name": component.identifier(),
                "status": "unavailable",
                "components": [],
                "next_step": vsift_contract::optional_check_step(
                    component,
                    &vsift_application::OptionalCapability::Unavailable,
                    vsift_application::SetupProfile::Desktop,
                ),
                "add_command": null,
            })
        };
        // The optional OCR runner, the speaker group and the larger speech
        // model are offered on every system with a catalogue (Ubuntu, Windows
        // and macOS), so their frozen entries stand there; a host with no
        // catalogue has none of these groups.
        let mut groups = vec![unavailable(
            vsift_application::OptionalComponent::OnlineLinks,
        )];
        for (name, group) in [
            ("ocr", vsift_application::OptionalComponent::Ocr),
            ("speakers", vsift_application::OptionalComponent::Speakers),
            (
                "speech_small",
                vsift_application::OptionalComponent::SpeechSmall,
            ),
        ] {
            match blocked["optional_components"]
                .as_array()
                .and_then(|groups| groups.iter().find(|group| group["name"] == name))
            {
                Some(frozen) if host.is_some() => groups.push(frozen.clone()),
                _ => groups.push(unavailable(group)),
            }
        }
        blocked["optional_components"] = Value::Array(groups);
    }
    Ok(())
}

#[test]
fn emitted_json_matches_frozen_examples() -> Result<(), Box<dyn std::error::Error>> {
    let scratch = Scratch::new("vsift-schema-test")?;
    let base = scratch.base();
    let setup = Command::cargo_bin("vsift")?
        .args(["setup", "check", "--json", "--timeout-seconds", "1"])
        .env("PATH", "")
        .env("LOCALAPPDATA", &base)
        .env("XDG_CONFIG_HOME", &base)
        .env("HOME", &base)
        .output()?;
    // Whether managed installation could supply a missing tool depends on
    // the host: the frozen example is the Ubuntu 24.04 x86-64 answer.
    let mut blocked = load("examples/setup-check.blocked.json")?;
    adjust_for_host(&mut blocked)?;
    assert_eq!(serde_json::from_slice::<Value>(&setup.stdout)?, blocked);

    // No command answers COMMAND_NOT_IMPLEMENTED since P13 PR 6; the
    // reserved-command examples stay as frozen v1 envelopes, built by the
    // contract crate's tests. `setup repair` now reads the (absent) managed
    // folder of this fresh base and changes nothing.
    let operation = Command::cargo_bin("vsift")?
        .args(["setup", "repair", "--json"])
        .env("LOCALAPPDATA", &base)
        .env("XDG_DATA_HOME", &base)
        .env("HOME", &base)
        .output()?;
    let repair = serde_json::from_slice::<Value>(&operation.stdout)?;
    validate(&load("operation-response.schema.json")?, &repair)?;
    validate(&load("setup-repair.schema.json")?, &repair["data"])?;
    assert_eq!(repair["data"]["status"], "nothing_installed");

    let event = Command::cargo_bin("vsift")?
        .args(["setup", "repair", "--events", "jsonl"])
        .env("LOCALAPPDATA", &base)
        .env("XDG_DATA_HOME", &base)
        .env("HOME", &base)
        .output()?;
    let terminal = serde_json::from_slice::<Value>(&event.stdout)?;
    validate(&load("terminal-event.schema.json")?, &terminal)?;
    assert_eq!(terminal["result"], repair);
    let plan = Command::cargo_bin("vsift")?
        .args(["setup", "plan", "--profile", "desktop", "--json"])
        .env("PATH", "")
        .env("LOCALAPPDATA", &base)
        .env("XDG_CONFIG_HOME", &base)
        .env("HOME", &base)
        .output()?;
    let plan_value = serde_json::from_slice::<Value>(&plan.stdout)?;
    validate(&load("setup-plan.schema.json")?, &plan_value)?;
    assert_eq!(
        plan_value["data"]["verification_scope"],
        "executable_probe_and_reviewed_catalogue"
    );
    assert_eq!(plan_value["data"]["readiness"], "blocked");
    // Every catalogue (ADR 0032: Ubuntu 24.04 x86-64, Windows x86-64 and
    // macOS arm64) installs all three core components.
    let expected_actions = match plan_value["data"]["target"].as_str() {
        Some("ubuntu_24_04_x86_64" | "windows_x86_64" | "macos_arm64") => Some(3),
        _ => None,
    };
    if let Some(expected_actions) = expected_actions {
        assert_eq!(plan_value["data"]["managed_install"], "catalogue_accepted");
        assert_eq!(
            plan_value["data"]["actions"].as_array().map(Vec::len),
            Some(expected_actions)
        );
        assert_eq!(
            plan_value["data"]["plan_digest"].as_str().map(str::len),
            Some(64)
        );
    } else {
        assert_eq!(plan_value["data"]["managed_install"], "unavailable_target");
        assert!(
            plan_value["data"]["actions"]
                .as_array()
                .is_some_and(Vec::is_empty)
        );
        assert!(plan_value["data"]["plan_digest"].is_null());
    }
    Ok(())
}

/// L-071 (P13 PR 1): a rejected command line in JSON mode carries its
/// typed remediation and the help of the command it reached, exactly as the
/// frozen example shows.
#[test]
fn emitted_parse_failure_matches_its_frozen_example() -> Result<(), Box<dyn std::error::Error>> {
    let parse = Command::cargo_bin("vsift")?
        .args([
            "crop",
            "ses_0123456789abcdef0123456789abcdef",
            "evd_0123456789abcdef0123456789abcdef",
            "--rect",
            "10",
            "--json",
        ])
        .output()?;
    assert_eq!(parse.status.code(), Some(2));
    assert_eq!(parse.stderr, [] as [u8; 0]);
    assert_eq!(
        serde_json::from_slice::<Value>(&parse.stdout)?,
        load("examples/parse-failure.json")?
    );
    Ok(())
}

/// Regression for issue #125: the binary emitted `setup.configure-model`
/// envelopes that the published `command` pattern rejected. Since 0.4.0 (Q1)
/// a stand-in model is refused, so the envelopes checked are the refusal's.
#[test]
fn configure_model_json_and_jsonl_output_validate_against_the_schemas()
-> Result<(), Box<dyn std::error::Error>> {
    let scratch = Scratch::new("vsift-schema-model-test")?;
    let base = scratch.base();
    fs::create_dir_all(&base)?;
    let model = base.join("selected-model.bin");
    fs::write(&model, b"fixture only; no model parser runs")?;
    let register = |output_mode: &[&str]| -> Result<Value, Box<dyn std::error::Error>> {
        let output = Command::cargo_bin("vsift")?
            .args(["setup", "configure-model", "--file"])
            .arg(&model)
            .args(output_mode)
            .env("LOCALAPPDATA", &base)
            .env("XDG_CONFIG_HOME", &base)
            .env("HOME", &base)
            .output()?;
        assert_eq!(output.status.code(), Some(2));
        Ok(serde_json::from_slice::<Value>(&output.stdout)?)
    };
    let operation_schema = load("operation-response.schema.json")?;

    let json = register(&["--json"])?;
    validate(&operation_schema, &json)?;
    assert_eq!(json["command"], "setup.configure-model");
    assert_eq!(json["error"]["code"], "INVALID_ARGUMENT");

    let event = register(&["--events", "jsonl"])?;
    validate(&load("terminal-event.schema.json")?, &event)?;
    validate(&operation_schema, &event["result"])?;
    assert_eq!(event["command"], "setup.configure-model");
    Ok(())
}

#[derive(Deserialize)]
struct SetupV1OldReader {
    schema_version: String,
    command: String,
    status: String,
    dependencies: Vec<Value>,
}

#[test]
fn old_setup_reader_accepts_additive_v1_fields() -> Result<(), Box<dyn std::error::Error>> {
    let mut future = load("examples/setup-check.blocked.json")?;
    let object = future
        .as_object_mut()
        .ok_or_else(|| io::Error::other("setup example is not an object"))?;
    object.insert(String::from("future_additive_field"), Value::Bool(true));

    let old: SetupV1OldReader = serde_json::from_value(future)?;

    assert_eq!(old.schema_version, "1");
    assert_eq!(old.command, "setup.check");
    assert_eq!(old.status, "blocked");
    assert_eq!(old.dependencies.len(), 3);
    Ok(())
}

#[test]
fn additive_setup_fields_do_not_invalidate_the_original_v1_payload()
-> Result<(), Box<dyn std::error::Error>> {
    let mut old = load("examples/setup-check.blocked.json")?;
    let object = old
        .as_object_mut()
        .ok_or_else(|| io::Error::other("setup example is not an object"))?;
    object.remove("verification_scope");
    object.remove("local_asr_model");
    object.remove("local_asr");
    let dependencies = object
        .get_mut("dependencies")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| io::Error::other("dependencies are missing"))?;
    for dependency in dependencies {
        let item = dependency
            .as_object_mut()
            .ok_or_else(|| io::Error::other("dependency is not an object"))?;
        item.remove("lookup");
        item.remove("validation");
        item.remove("remediation");
    }

    validate(&load("setup-check-response.schema.json")?, &old)?;
    Ok(())
}
