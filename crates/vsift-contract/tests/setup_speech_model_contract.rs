//! Which speech model is in use, and the warning when the larger one is not
//! (0.4.1, story Q17).
//!
//! `setup check` names the tier of the model a transcription would use in
//! the additive `local_asr.model.source`, and both `setup check` and `setup
//! install` carry the additive `larger_model_not_in_use` object when the
//! larger speech model is installed but a registered model comes first. The
//! examples are exactly what the contract emits; nothing is said when the
//! larger model is the one in use; each source is schema-valid and the
//! schema lists exactly the emitted values; and a response of an earlier
//! build, without either member, is still valid v1.

use std::{collections::BTreeSet, fs, io, path::PathBuf};

use serde_json::Value;
use vsift_application::{
    ComponentInstallOutcome, ComponentInstallReport, LocalAsrCheckOutcome, LocalAsrModelStatus,
    LocalAsrSetupStatus, LocalAsrVerificationSource, ManagedInstallReport, ManagedPlanAvailability,
    ManagedSpeechModel, OptionalCapability, OptionalComponent, RegisteredSpeechModel,
    RuntimeDiagnosis, SetupProfile, SpeechModelInUse, SpeechModelSource,
};
use vsift_contract::{
    CommandName, DependencyLookup, InstallSource, LARGER_MODEL_NOT_IN_USE_NEXT_STEP,
    LARGER_MODEL_NOT_IN_USE_WARNING, OperationResponse, SetupCheckResponse, SetupInstallResponse,
};
use vsift_domain::{
    DependencyState, DependencyStatus, ManagedComponent, ReviewedAsrModel, RuntimeDependency,
    RuntimeReadiness,
};

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn schemas() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../schemas/v1")
}

fn load(relative: &str) -> Result<Value, Box<dyn std::error::Error>> {
    Ok(serde_json::from_str(&fs::read_to_string(
        schemas().join(relative),
    )?)?)
}

fn validate(schema: &str, value: &Value) -> TestResult {
    jsonschema::validator_for(&load(schema)?)?
        .validate(value)
        .map_err(|error| io::Error::other(error.to_string()))?;
    Ok(())
}

/// The registration a person made before `0.4.0`: the reviewed `base` file.
fn registered_base() -> RegisteredSpeechModel {
    RegisteredSpeechModel::new(
        "ggml-base.bin",
        LocalAsrModelStatus::KnownPinned(ReviewedAsrModel::Base),
    )
}

/// A ready machine whose model is `model`, with the larger model installed.
fn check(model: LocalAsrModelStatus, in_use: Option<&SpeechModelInUse>) -> SetupCheckResponse {
    let details = [
        "ffmpeg version n9.1-60-g6e8d120833-20261225 Copyright (c) 2000-2026 the FFmpeg developers",
        "ffprobe version n9.1-60-g6e8d120833-20261225 Copyright (c) 2007-2026 the FFmpeg developers",
        "whisper.cpp v1.9.2 (reviewed build)",
    ];
    let diagnosis = RuntimeDiagnosis {
        readiness: RuntimeReadiness::Ready,
        dependencies: RuntimeDependency::ALL
            .into_iter()
            .zip(details)
            .map(|(dependency, detail)| DependencyStatus {
                dependency,
                state: DependencyState::Available {
                    version: detail.to_owned(),
                },
            })
            .collect(),
    };
    let response = SetupCheckResponse::new(
        &diagnosis,
        SetupProfile::Desktop,
        |_| DependencyLookup::ManagedVersion,
        ManagedPlanAvailability::Qualified,
        &LocalAsrSetupStatus {
            model,
            verification: LocalAsrCheckOutcome::Verified(LocalAsrVerificationSource::Recorded),
        },
    )
    .with_optional_components(
        &[(
            OptionalComponent::SpeechSmall,
            OptionalCapability::Installed(vec![(
                ManagedComponent::WhisperModelSmall,
                String::from("whisper-small-multilingual-5359861"),
            )]),
        )],
        SetupProfile::Desktop,
    );
    match in_use {
        Some(in_use) => response.with_speech_model(in_use),
        None => response,
    }
}

#[test]
fn a_registration_that_hides_the_larger_model_matches_the_check_example() -> TestResult {
    let in_use =
        SpeechModelInUse::resolve(Some(registered_base()), Some(ManagedSpeechModel::Small));
    let value = serde_json::to_value(check(
        LocalAsrModelStatus::KnownPinned(ReviewedAsrModel::Base),
        Some(&in_use),
    ))?;
    validate("setup-check-response.schema.json", &value)?;
    assert_eq!(
        value,
        load("examples/setup-check.larger-model-not-in-use.json")?
    );
    let local = &value["local_asr"];
    assert_eq!(local["model"]["source"], "registered");
    let warning = &local["larger_model_not_in_use"];
    assert_eq!(warning["registered_file_name"], "ggml-base.bin");
    assert_eq!(warning["registered_status"], "known_pinned");
    assert_eq!(warning["registered_profile"], "base");
    assert_eq!(warning["reason"], "registered_model_first");
    assert_eq!(warning["next_step"], LARGER_MODEL_NOT_IN_USE_NEXT_STEP);
    Ok(())
}

/// Every tier is schema-valid and named; the warning appears only for a
/// registration that is not the small model while the larger one verifies.
#[test]
fn every_tier_is_named_and_only_a_hiding_registration_warns() -> TestResult {
    let small = RegisteredSpeechModel::new(
        "ggml-small.bin",
        LocalAsrModelStatus::KnownPinned(ReviewedAsrModel::Small),
    );
    let unknown = RegisteredSpeechModel::new("medium.bin", LocalAsrModelStatus::Unrecognised);
    let cases = [
        (
            SpeechModelInUse::resolve(None, Some(ManagedSpeechModel::Small)),
            LocalAsrModelStatus::KnownPinned(ReviewedAsrModel::Small),
            "managed_small",
            false,
        ),
        (
            SpeechModelInUse::resolve(None, Some(ManagedSpeechModel::Base)),
            LocalAsrModelStatus::KnownPinned(ReviewedAsrModel::Base),
            "managed_base",
            false,
        ),
        (
            SpeechModelInUse::resolve(Some(registered_base()), Some(ManagedSpeechModel::Base)),
            LocalAsrModelStatus::KnownPinned(ReviewedAsrModel::Base),
            "registered",
            false,
        ),
        (
            SpeechModelInUse::resolve(Some(small), Some(ManagedSpeechModel::Small)),
            LocalAsrModelStatus::KnownPinned(ReviewedAsrModel::Small),
            "registered",
            false,
        ),
        (
            SpeechModelInUse::resolve(Some(unknown), Some(ManagedSpeechModel::Small)),
            LocalAsrModelStatus::Unrecognised,
            "registered",
            true,
        ),
        (
            SpeechModelInUse::HOST,
            LocalAsrModelStatus::KnownPinned(ReviewedAsrModel::Base),
            "host",
            false,
        ),
        (
            SpeechModelInUse::NOT_FOUND,
            LocalAsrModelStatus::NotSelected,
            "none",
            false,
        ),
    ];
    let mut emitted = BTreeSet::new();
    for (in_use, model, source, warns) in cases {
        let value = serde_json::to_value(check(model, Some(&in_use)))?;
        validate("setup-check-response.schema.json", &value)?;
        assert_eq!(value["local_asr"]["model"]["source"], source);
        assert_eq!(
            value["local_asr"].get("larger_model_not_in_use").is_some(),
            warns,
            "{source}"
        );
        emitted.insert(source.to_owned());
    }
    let schema = load("setup-check-response.schema.json")?;
    let published: BTreeSet<String> = schema
        .pointer("/properties/local_asr/properties/model/properties/source/enum")
        .and_then(Value::as_array)
        .ok_or("no source enum")?
        .iter()
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect();
    assert_eq!(published, emitted);
    assert_eq!(
        emitted,
        [
            SpeechModelSource::Registered,
            SpeechModelSource::ManagedSmall,
            SpeechModelSource::ManagedBase,
            SpeechModelSource::Host,
            SpeechModelSource::NotFound,
        ]
        .map(|source| source.identifier().to_owned())
        .into_iter()
        .collect()
    );
    Ok(())
}

#[test]
fn a_check_of_an_earlier_build_has_neither_member_and_is_still_valid() -> TestResult {
    let value = serde_json::to_value(check(
        LocalAsrModelStatus::KnownPinned(ReviewedAsrModel::Base),
        None,
    ))?;
    validate("setup-check-response.schema.json", &value)?;
    assert!(value["local_asr"]["model"].get("source").is_none());
    assert!(value["local_asr"].get("larger_model_not_in_use").is_none());

    let mut wrong = load("examples/setup-check.larger-model-not-in-use.json")?;
    wrong["local_asr"]["larger_model_not_in_use"]["registered_profile"] = Value::Null;
    assert!(
        !jsonschema::validator_for(&load("setup-check-response.schema.json")?)?.is_valid(&wrong),
        "a reviewed registration names its profile"
    );
    Ok(())
}

fn component(
    component: ManagedComponent,
    version: &str,
    outcome: ComponentInstallOutcome,
) -> ComponentInstallReport {
    ComponentInstallReport {
        component,
        version: version.to_owned(),
        outcome,
        stage: None,
    }
}

/// An install of the larger model onto a current core.
fn larger_model_install() -> ManagedInstallReport {
    ManagedInstallReport {
        components: vec![
            component(
                ManagedComponent::MediaTools,
                "n9.1-60-g6e8d120833-20261225",
                ComponentInstallOutcome::AlreadyCurrent,
            ),
            component(
                ManagedComponent::WhisperCli,
                "whisper.cpp-v1.9.2-ubuntu-x64",
                ComponentInstallOutcome::AlreadyCurrent,
            ),
            component(
                ManagedComponent::WhisperModel,
                "whisper-base-multilingual-80da2d8",
                ComponentInstallOutcome::AlreadyCurrent,
            ),
        ],
        optional: vec![component(
            ManagedComponent::WhisperModelSmall,
            "whisper-small-multilingual-5359861",
            ComponentInstallOutcome::Activated,
        )],
    }
}

fn install_envelope(data: &SetupInstallResponse) -> Result<Value, Box<dyn std::error::Error>> {
    let response = OperationResponse::complete(CommandName::SetupInstall.identifier(), data)?;
    let response = match data.larger_model_warning() {
        Some(warning) => response.with_warnings(&[warning]),
        None => response,
    };
    Ok(serde_json::to_value(response)?)
}

#[test]
fn an_install_whose_larger_model_is_hidden_says_so_and_stays_complete() -> TestResult {
    let registered = registered_base();
    let data = SetupInstallResponse::new(
        Some(String::from("ubuntu-24.04-x86_64-2026-12-03-r1")),
        InstallSource::Publisher,
        &larger_model_install(),
    )
    .with_larger_model_hidden_by(Some(&registered));
    assert_eq!(
        data.larger_model_warning(),
        Some(LARGER_MODEL_NOT_IN_USE_WARNING)
    );
    let value = install_envelope(&data)?;
    validate("operation-response.schema.json", &value)?;
    validate("setup-install.schema.json", &value["data"])?;
    assert_eq!(
        value,
        load("examples/setup-install.larger-model-not-in-use.json")?
    );
    assert_eq!(value["status"], "complete");
    assert_eq!(value["warnings"][0], LARGER_MODEL_NOT_IN_USE_WARNING);
    assert_eq!(
        value["data"]["larger_model_not_in_use"]["registered_file_name"],
        "ggml-base.bin"
    );

    let unhidden = SetupInstallResponse::new(
        Some(String::from("ubuntu-24.04-x86_64-2026-12-03-r1")),
        InstallSource::Publisher,
        &larger_model_install(),
    )
    .with_larger_model_hidden_by(None);
    assert_eq!(unhidden.larger_model_warning(), None);
    let value = install_envelope(&unhidden)?;
    validate("setup-install.schema.json", &value["data"])?;
    assert!(value["data"].get("larger_model_not_in_use").is_none());
    assert_eq!(value["warnings"], Value::Array(Vec::new()));
    Ok(())
}

/// A registered name with an escape sequence, a bell, a bidirectional
/// override and a line break, as a Linux file name may hold and as
/// `setup configure-model` accepted up to `0.3.0`.
const HOSTILE_FILE_NAME: &str = "evil\u{1b}]8;;x\u{7}\u{202e}nib.\nggml.bin";

/// What both commands report for [`HOSTILE_FILE_NAME`]: every control
/// character as U+FFFD and the override as notation, so a consumer that
/// prints the value can neither drive a terminal nor reorder the line.
const RENDERED_HOSTILE_FILE_NAME: &str = "evil\u{fffd}]8;;x\u{fffd}<U+202E>nib.\u{fffd}ggml.bin";

fn hostile_registration() -> RegisteredSpeechModel {
    RegisteredSpeechModel::new(HOSTILE_FILE_NAME, LocalAsrModelStatus::Unrecognised)
}

fn assert_rendered(name: &Value) {
    let name = name.as_str().unwrap_or_default();
    assert_eq!(name, RENDERED_HOSTILE_FILE_NAME);
    assert!(!name.chars().any(char::is_control), "{name:?}");
    assert!(
        !name.chars().any(vsift_contract::is_hidden_character),
        "{name:?}"
    );
}

#[test]
fn a_hostile_registered_name_is_rendered_in_the_check() -> TestResult {
    let in_use = SpeechModelInUse::resolve(
        Some(hostile_registration()),
        Some(ManagedSpeechModel::Small),
    );
    let value = serde_json::to_value(check(LocalAsrModelStatus::Unrecognised, Some(&in_use)))?;
    validate("setup-check-response.schema.json", &value)?;
    assert_rendered(&value["local_asr"]["larger_model_not_in_use"]["registered_file_name"]);
    Ok(())
}

#[test]
fn a_hostile_registered_name_is_rendered_in_the_install() -> TestResult {
    let registered = hostile_registration();
    let data = SetupInstallResponse::new(
        Some(String::from("ubuntu-24.04-x86_64-2026-12-03-r1")),
        InstallSource::Publisher,
        &larger_model_install(),
    )
    .with_larger_model_hidden_by(Some(&registered));
    let value = install_envelope(&data)?;
    validate("operation-response.schema.json", &value)?;
    validate("setup-install.schema.json", &value["data"])?;
    assert_rendered(&value["data"]["larger_model_not_in_use"]["registered_file_name"]);
    Ok(())
}

/// The schema's 255-character bound holds after rendering, even when every
/// character of the longest name grows into notation.
#[test]
fn a_rendered_name_stays_within_the_schema_bound() -> TestResult {
    let longest = "\u{202e}".repeat(vsift_application::MAX_REPORTED_MODEL_FILE_NAME_CHARS);
    let registered = RegisteredSpeechModel::new(&longest, LocalAsrModelStatus::Unrecognised);
    let in_use = SpeechModelInUse::resolve(Some(registered), Some(ManagedSpeechModel::Small));
    let value = serde_json::to_value(check(LocalAsrModelStatus::Unrecognised, Some(&in_use)))?;
    validate("setup-check-response.schema.json", &value)?;
    let name = value["local_asr"]["larger_model_not_in_use"]["registered_file_name"]
        .as_str()
        .ok_or("no name")?;
    assert!(name.chars().count() <= 255);
    assert!(name.ends_with("<U+202E>"));
    Ok(())
}
