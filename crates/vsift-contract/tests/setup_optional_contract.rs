//! Optional components in the setup contract (ADR 0032), shown with the one
//! this release has, `online_links` (#409, ADR 0028 section 4): a desktop
//! plan offers it with one plain sentence, the command that adds it and the
//! instruction to ask the operator; an included one's actions follow the
//! core's; a failure of an optional component leaves `setup install` a
//! `partial` success that says the core is ready; and `setup check` reports
//! each optional component apart from local readiness. Every result
//! validates against its published schema. Set
//! `VSIFT_REGENERATE_CONTRACT_EXAMPLES=1` to rewrite the examples, and review
//! the diff.

use std::{env, fs, io, path::PathBuf};

use serde_json::Value;
use vsift_application::{
    AcceptedManagedArtifact, AcceptedManagedCatalogue, CompatibilitySmokeCheck,
    CompatibilitySmokeFailure, CompatibilitySmokeFailureReason, ComponentInstallFailure,
    ComponentInstallOutcome, ComponentInstallReport, DownloadFailureReason, InstallFailureReason,
    InstallStep, LocalAsrCheckOutcome, LocalAsrModelStatus, LocalAsrNotRunReason,
    LocalAsrSetupStatus, ManagedInstallReport, ManagedPlanAvailability, ManagedPlanObservation,
    ManagedSetupPlan, OptionalCapability, OptionalComponent, OptionalComponentSet,
    ReviewedArchiveLimits, ReviewedArchiveSelection, ReviewedBanner, ReviewedCompatibilityPolicy,
    ReviewedManagedFile, RuntimeDiagnosis, SetupProfile, SetupSelectionState, StageDisposal,
    UserSuppliedKind, UserSuppliedTool, plan_managed_setup_including,
};
use vsift_contract::{
    CommandName, DependencyLookup, InstallSource, OPERATOR_DECISION_INSTRUCTION,
    OPTIONAL_COMPONENT_NOT_INSTALLED_WARNING, OperationResponse, SavedSetupPlan,
    SetupCheckResponse, SetupInstallResponse, SetupPlanResponse, optional_install_failure_summary,
};
use vsift_domain::{
    ArtifactIntegrity, DependencyState, DependencyStatus, FailureCode, ManagedArtifactFormat,
    ManagedComponent, ManagedTarget, RuntimeDependency, RuntimeReadiness,
};

type TestResult = Result<(), Box<dyn std::error::Error>>;

const DENO: ManagedComponent = ManagedComponent::JsRuntimeDeno;
const YT_DLP: ManagedComponent = ManagedComponent::YtDlp;
const INCLUDED: OptionalComponentSet =
    OptionalComponentSet::EMPTY.with(OptionalComponent::OnlineLinks);

fn schema_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../schemas/v1")
}

fn load(relative_path: &str) -> Result<Value, Box<dyn std::error::Error>> {
    Ok(serde_json::from_str(&fs::read_to_string(
        schema_root().join(relative_path),
    )?)?)
}

fn validate(schema_path: &str, instance: &Value) -> TestResult {
    let schema = load(schema_path)?;
    jsonschema::validator_for(&schema)?
        .validate(instance)
        .map_err(|error| io::Error::other(format!("{schema_path}: {error}")))?;
    Ok(())
}

/// Compares `value` with an example, or rewrites the example first when
/// regenerating.
fn matches_example(value: &Value, relative_path: &str) -> TestResult {
    if env::var("VSIFT_REGENERATE_CONTRACT_EXAMPLES").is_ok_and(|setting| setting == "1") {
        fs::write(
            schema_root().join(relative_path),
            format!("{}\n", serde_json::to_string_pretty(value)?),
        )?;
    }
    assert_eq!(value, &load(relative_path)?, "{relative_path}");
    Ok(())
}

fn integrity(bytes: u64, sha256: &str) -> Result<ArtifactIntegrity, Box<dyn std::error::Error>> {
    Ok(ArtifactIntegrity::from_sha256_hex(bytes, sha256)?)
}

fn file(
    name: &str,
    bytes: u64,
    sha256: &str,
) -> Result<ReviewedManagedFile, Box<dyn std::error::Error>> {
    Ok(ReviewedManagedFile {
        name: name.to_owned(),
        integrity: integrity(bytes, sha256)?,
        executable: true,
    })
}

/// A catalogue whose optional part is the reviewed pins (ADR 0028) and
/// whose core is three small fixtures.
fn catalogue() -> Result<AcceptedManagedCatalogue, Box<dyn std::error::Error>> {
    Ok(AcceptedManagedCatalogue {
        revision: String::from("ubuntu-24.04-x86_64-2026-10-21-r4"),
        target: ManagedTarget::Ubuntu2404X86_64,
        stop_new_plans_at: 2_000_000_000,
        stop_new_plans_date: String::from("2033-05-18T03:33:20Z"),
        artifacts: core_fixtures()?,
        optional_artifacts: online_links_pins()?
            .into_iter()
            .chain(ocr_pin()?)
            .chain(speaker_pins()?)
            .chain(speech_small_pin()?)
            .collect(),
        compatibility: ReviewedCompatibilityPolicy {
            fixture: integrity(10, &"f".repeat(64))?,
            expected_ffmpeg_version: String::from("ffmpeg version fixture"),
            expected_ffprobe_version: String::from("ffprobe version fixture"),
            stream_limit_bytes: 64 * 1024,
            audio_file_limit_bytes: 256 * 1024,
            transcript_file_limit_bytes: 64 * 1024,
            media_deadline_seconds: 60,
            inference_deadline_seconds: 180,
            audio_sample_rate_hz: 16_000,
            audio_channels: 1,
            optional_banners: vec![
                ReviewedBanner {
                    component: DENO,
                    first_line_prefix: String::from("deno 2.9.7 "),
                },
                ReviewedBanner {
                    component: YT_DLP,
                    first_line_prefix: String::from("2026.08.19"),
                },
                ReviewedBanner {
                    component: ManagedComponent::OcrRunner,
                    first_line_prefix: String::from("{\"record\":\"describe\""),
                },
                ReviewedBanner {
                    component: ManagedComponent::SpeakerDiarizer,
                    first_line_prefix: String::from("OfflineSpeakerDiarizationConfig("),
                },
            ],
        },
        superseded: Vec::new(),
    })
}

/// Three small raw-file fixtures for the core.
fn core_fixtures() -> Result<Vec<AcceptedManagedArtifact>, Box<dyn std::error::Error>> {
    [
        ManagedComponent::MediaTools,
        ManagedComponent::WhisperCli,
        ManagedComponent::WhisperModel,
    ]
    .into_iter()
    .enumerate()
    .map(|(index, component)| {
        let digest = char::from(b'a' + u8::try_from(index).unwrap_or(0))
            .to_string()
            .repeat(64);
        Ok(AcceptedManagedArtifact {
            component,
            version: format!("fixture-{}", component.identifier().replace('_', "-")),
            publisher: String::from("fixture publisher"),
            source_url: format!("https://publisher.invalid/{}", component.identifier()),
            integrity: integrity(10, &digest)?,
            format: ManagedArtifactFormat::RawFile,
            archive_limits: None,
            selected_files: Vec::new(),
            archive_links: Vec::new(),
            runtime_copies: Vec::new(),
            licence: String::from("MIT"),
            notice_url: String::from("https://publisher.invalid/notice"),
            source_code_url: String::from("https://publisher.invalid/source"),
            trust_limit: String::from("fixture evidence only"),
            files: vec![file(&format!("file-{index}"), 10, &digest)?],
        })
    })
    .collect::<Result<Vec<_>, Box<dyn std::error::Error>>>()
}

/// The reviewed `online_links` pins (ADR 0028 section 4).
fn online_links_pins() -> Result<Vec<AcceptedManagedArtifact>, Box<dyn std::error::Error>> {
    let deno_sha = "ce6a052beb97c2b92de67077e3f3924ba7c9661ede0d8dc2f66a116a3c841f21";
    let deno = AcceptedManagedArtifact {
        component: DENO,
        version: String::from("deno-2.9.7-x86_64-linux-gnu"),
        publisher: String::from("Deno Land deno"),
        source_url: String::from(
            "https://github.com/denoland/deno/releases/download/v2.9.7/deno-x86_64-unknown-linux-gnu.zip",
        ),
        integrity: integrity(
            41_596_794,
            "c6527f24f4b16031d3ae4fa9f658d5f11534c8d84ce7dc8502420280919c3490",
        )?,
        format: ManagedArtifactFormat::Zip,
        archive_limits: Some(ReviewedArchiveLimits {
            max_stream_bytes: 95_830_104,
            entries: 1,
            expanded_bytes: 95_830_104,
        }),
        selected_files: vec![ReviewedArchiveSelection {
            archive_path: String::from("deno"),
            runtime_name: String::from("deno"),
            integrity: integrity(95_830_104, deno_sha)?,
        }],
        archive_links: Vec::new(),
        runtime_copies: Vec::new(),
        licence: String::from("MIT"),
        notice_url: String::from("https://github.com/denoland/deno/blob/v2.9.7/LICENSE.md"),
        source_code_url: String::from("https://github.com/denoland/deno/tree/v2.9.7"),
        trust_limit: String::from("Publisher release zip with no publisher signature."),
        files: vec![file("deno", 95_830_104, deno_sha)?],
    };
    let yt_dlp_sha = "58162f9bfdc27458ea47bfcb311cf47028f17d8154a8bf7d689861d46399230a";
    let yt_dlp = AcceptedManagedArtifact {
        component: YT_DLP,
        version: String::from("yt-dlp-2026.08.19-linux-x86_64"),
        publisher: String::from("yt-dlp"),
        source_url: String::from(
            "https://github.com/yt-dlp/yt-dlp/releases/download/2026.08.19/yt-dlp_linux",
        ),
        integrity: integrity(40_446_224, yt_dlp_sha)?,
        format: ManagedArtifactFormat::RawFile,
        archive_limits: None,
        selected_files: Vec::new(),
        archive_links: Vec::new(),
        runtime_copies: Vec::new(),
        licence: String::from(
            "GPL-3.0-or-later (the PyInstaller executable is a combined work; yt-dlp's own source is under the Unlicense)",
        ),
        notice_url: String::from("https://github.com/yt-dlp/yt-dlp/blob/2026.08.19/README.md"),
        source_code_url: String::from("https://github.com/yt-dlp/yt-dlp/tree/2026.08.19"),
        trust_limit: String::from("Publisher one-file build whose SHA-256 is in the signed sums."),
        files: vec![file("yt-dlp", 40_446_224, yt_dlp_sha)?],
    };
    Ok(vec![deno, yt_dlp])
}

/// The `ocr` group's one artifact as the Ubuntu catalogue pins it (ADR 0032,
/// W5b): `VSift`'s own OCR runner release, by its archive's size and SHA-256.
/// The fixture keeps the real identity and a one-file review.
fn ocr_pin() -> Result<Vec<AcceptedManagedArtifact>, Box<dyn std::error::Error>> {
    let archive_sha = "f045e7cf297c286813206ce0da858e0c008244e24c7da7fb1de9c327303bb1c8";
    Ok(vec![AcceptedManagedArtifact {
        component: ManagedComponent::OcrRunner,
        version: String::from("ocr-runner-0.2.0-r1-linux-x64"),
        publisher: String::from("VSift engine release"),
        source_url: String::from(
            "https://github.com/smormah/vsift/releases/download/ocr-runner-v0.2.0-r1/ocr-runner-0.2.0-r1-linux-x64.tar.gz",
        ),
        integrity: integrity(23_306_148, archive_sha)?,
        format: ManagedArtifactFormat::RawFile,
        archive_limits: None,
        selected_files: Vec::new(),
        archive_links: Vec::new(),
        runtime_copies: Vec::new(),
        licence: String::from("Runner MIT OR Apache-2.0; ONNX Runtime MIT; models Apache-2.0"),
        notice_url: String::from(
            "https://github.com/smormah/vsift/blob/ocr-runner-v0.2.0-r1/LICENSE-MIT",
        ),
        source_code_url: String::from(
            "https://github.com/smormah/vsift/releases/tag/ocr-runner-v0.2.0-r1",
        ),
        trust_limit: String::from("VSift's own build, pinned by the release inventory."),
        files: vec![file("vsift-ocr-runner", 23_306_148, archive_sha)?],
    }])
}

/// The `speakers` group as the Ubuntu catalogue pins it (ADR 0031, ADR 0032,
/// W5c): sherpa-onnx's archive by its size and SHA-256 and the two models by
/// theirs. The fixture keeps the real identities and one-file reviews.
fn speaker_pins() -> Result<Vec<AcceptedManagedArtifact>, Box<dyn std::error::Error>> {
    let archive_sha = "c0bdb7907d3a74bba1d55d22bf4d9fa75586cf1530614ebe88a27b9118e015c4";
    let segmentation_sha = "220ad67ca923bef2fa91f2390c786097bf305bceb5e261d4af67b38e938e1079";
    let embedding_sha = "ad4a1802485d8b34c722d2a9d04249662f2ece5d28a7a039063ca22f515a789e";
    let artifact = |component,
                    version: &str,
                    publisher: &str,
                    url: &str,
                    bytes: u64,
                    sha: &str,
                    licence: &str,
                    name: &str|
     -> Result<AcceptedManagedArtifact, Box<dyn std::error::Error>> {
        Ok(AcceptedManagedArtifact {
            component,
            version: version.to_owned(),
            publisher: publisher.to_owned(),
            source_url: url.to_owned(),
            integrity: integrity(bytes, sha)?,
            format: ManagedArtifactFormat::RawFile,
            archive_limits: None,
            selected_files: Vec::new(),
            archive_links: Vec::new(),
            runtime_copies: Vec::new(),
            licence: licence.to_owned(),
            notice_url: String::from("https://github.com/k2-fsa/sherpa-onnx/blob/v1.13.8/LICENSE"),
            source_code_url: String::from("https://github.com/k2-fsa/sherpa-onnx/tree/v1.13.8"),
            trust_limit: String::from("The publisher's own release, pinned by size and SHA-256."),
            files: vec![file(name, bytes, sha)?],
        })
    };
    Ok(vec![
        artifact(
            ManagedComponent::SpeakerDiarizer,
            "sherpa-onnx-1.13.8-linux-x64",
            "k2-fsa sherpa-onnx",
            "https://github.com/k2-fsa/sherpa-onnx/releases/download/v1.13.8/sherpa-onnx-v1.13.8-linux-x64-shared.tar.bz2",
            28_156_791,
            archive_sha,
            "Apache-2.0 (sherpa-onnx); MIT (ONNX Runtime)",
            "sherpa-onnx-offline-speaker-diarization",
        )?,
        artifact(
            ManagedComponent::SpeakerSegmentationModel,
            "pyannote-segmentation-3.0-9403a690",
            "csukuangfj sherpa-onnx pyannote segmentation (Hugging Face)",
            "https://huggingface.co/csukuangfj/sherpa-onnx-pyannote-segmentation-3-0/resolve/9403a6902bb58e3d5ae8c7e77c3422de279db2e0/model.onnx",
            5_992_913,
            segmentation_sha,
            "MIT",
            "pyannote-segmentation-3.0.onnx",
        )?,
        artifact(
            ManagedComponent::SpeakerEmbeddingModel,
            "nemo-en-titanet-small",
            "k2-fsa sherpa-onnx",
            "https://github.com/k2-fsa/sherpa-onnx/releases/download/speaker-recongition-models/nemo_en_titanet_small.onnx",
            40_257_283,
            embedding_sha,
            "Apache-2.0 (NeMo Toolkit); CC-BY-4.0 attribution (TitaNet model card)",
            "nemo_en_titanet_small.onnx",
        )?,
    ])
}

/// The `speech_small` group as every catalogue pins it (ADR 0017 and ADR
/// 0032, notes of 2026-12-03): the reviewed `small` model, one raw file
/// at the pinned Hugging Face revision.
fn speech_small_pin() -> Result<Vec<AcceptedManagedArtifact>, Box<dyn std::error::Error>> {
    let sha = "1be3a9b2063867b937e64e2ec7483364a79917e157fa98c5d94b5c1fffea987b";
    let revision = "5359861c739e955e79d9a303bcbc70fb988958b1";
    let mut model = file("ggml-small.bin", 487_601_967, sha)?;
    model.executable = false;
    Ok(vec![AcceptedManagedArtifact {
        component: ManagedComponent::WhisperModelSmall,
        version: String::from("whisper-small-multilingual-5359861"),
        publisher: String::from("ggerganov whisper.cpp model repository"),
        source_url: format!(
            "https://huggingface.co/ggerganov/whisper.cpp/resolve/{revision}/ggml-small.bin"
        ),
        integrity: integrity(487_601_967, sha)?,
        format: ManagedArtifactFormat::RawFile,
        archive_limits: None,
        selected_files: Vec::new(),
        archive_links: Vec::new(),
        runtime_copies: Vec::new(),
        licence: String::from("MIT (repository model-card disclosure)"),
        notice_url: format!(
            "https://huggingface.co/ggerganov/whisper.cpp/blob/{revision}/README.md"
        ),
        source_code_url: format!("https://huggingface.co/ggerganov/whisper.cpp/tree/{revision}"),
        trust_limit: String::from("Pinned model bytes."),
        files: vec![model],
    }])
}

fn every_tool_available() -> RuntimeDiagnosis {
    RuntimeDiagnosis {
        readiness: RuntimeReadiness::Ready,
        dependencies: RuntimeDependency::ALL
            .into_iter()
            .map(|dependency| DependencyStatus {
                dependency,
                state: DependencyState::Available {
                    version: String::from("fixture 1"),
                },
            })
            .collect(),
    }
}

fn plan(
    profile: SetupProfile,
    include: OptionalComponentSet,
) -> Result<ManagedSetupPlan, Box<dyn std::error::Error>> {
    Ok(plan_managed_setup_including(
        profile,
        every_tool_available(),
        ManagedTarget::Ubuntu2404X86_64,
        SetupSelectionState {
            model: Some(String::from("configured model")),
            ..SetupSelectionState::default()
        },
        include,
        1_800_000_000,
        Some(catalogue()?),
    ))
}

fn present(plan: &ManagedSetupPlan) -> Result<Value, Box<dyn std::error::Error>> {
    let data = SetupPlanResponse::new(plan, &ManagedPlanObservation::without_managed_tier(plan));
    Ok(serde_json::to_value(OperationResponse::complete(
        CommandName::SetupPlan.identifier(),
        &data,
    )?)?)
}

/// The fourth group of the default desktop plan: the larger speech model
/// (Q2, ADR 0017 and ADR 0032, notes of 2026-12-03), one model file, left
/// out until it is asked for.
fn assert_the_speech_small_offer(speech: &Value) -> TestResult {
    assert_eq!(speech["name"], "speech_small");
    assert_eq!(speech["status"], "not_included");
    assert_eq!(
        speech["installs"],
        serde_json::json!(["whisper_model_small"])
    );
    assert_eq!(speech["download_bytes"], 487_601_967);
    assert_eq!(
        speech["add_command"],
        serde_json::json!({
            "executable": "vsift",
            "arguments": ["setup", "plan", "--profile", "desktop", "--include", "speech_small", "--json"]
        })
    );
    assert!(speech["terms_notice"].is_null());
    let speech_summary = speech["summary"].as_str().ok_or("no speech summary")?;
    // 487,601,967 bytes, rounded up to a whole megabyte.
    for needed in ["about 488 MB", "small model", "MIT"] {
        assert!(
            speech_summary.contains(needed),
            "{needed}: {speech_summary}"
        );
    }
    Ok(())
}

/// The default desktop plan installs nothing optional, offers online links
/// with its sentence, size, licences, the terms notice and the exact
/// command, and tells its reader to ask the operator.
#[test]
fn the_default_desktop_plan_offers_online_links_and_asks_for_the_operator() -> TestResult {
    let plan = plan(SetupProfile::Desktop, OptionalComponentSet::EMPTY)?;
    let response = present(&plan)?;
    validate("setup-plan.schema.json", &response)?;
    let data = &response["data"];
    assert_eq!(data["managed_install"], "not_required");
    assert_eq!(data["actions"], Value::Array(Vec::new()));
    assert_eq!(data["install_needed"], false);
    assert_eq!(
        data["operator_decision_required"],
        OPERATOR_DECISION_INSTRUCTION
    );
    let offer = &data["optional_components"][0];
    assert_eq!(offer["name"], "online_links");
    assert_eq!(offer["status"], "not_included");
    assert_eq!(
        offer["installs"],
        serde_json::json!(["js_runtime_deno", "yt_dlp"])
    );
    assert_eq!(offer["download_bytes"], 82_043_018);
    assert_eq!(
        offer["add_command"],
        serde_json::json!({
            "executable": "vsift",
            "arguments": ["setup", "plan", "--profile", "desktop", "--include", "online_links", "--json"]
        })
    );
    let summary = offer["summary"].as_str().ok_or("no summary")?;
    assert!(offer["terms_notice"].is_string());
    for needed in ["about 83 MB", "GPL-3.0-or-later", "MIT", "YouTube", "terms"] {
        assert!(summary.contains(needed), "{needed}: {summary}");
    }
    assert_eq!(offer["actions"], Value::Array(Vec::new()));
    // The second group the catalogue offers: on-screen text (W5b), one
    // component, left out until it is asked for.
    let ocr = &data["optional_components"][1];
    assert_eq!(ocr["name"], "ocr");
    assert_eq!(ocr["status"], "not_included");
    assert_eq!(ocr["installs"], serde_json::json!(["ocr_runner"]));
    assert_eq!(ocr["download_bytes"], 23_306_148);
    assert_eq!(
        ocr["add_command"],
        serde_json::json!({
            "executable": "vsift",
            "arguments": ["setup", "plan", "--profile", "desktop", "--include", "ocr", "--json"]
        })
    );
    assert!(ocr["terms_notice"].is_null());
    let ocr_summary = ocr["summary"].as_str().ok_or("no OCR summary")?;
    // The size is the archive's 23,268,888 bytes, rounded up to a whole megabyte.
    for needed in ["about 24 MB", "OCR runner", "ONNX Runtime", "Apache-2.0"] {
        assert!(ocr_summary.contains(needed), "{needed}: {ocr_summary}");
    }
    // The third group: speaker labels (W5c), three components, whose offer
    // carries the attribution notice the models' licences require (ADR 0031).
    let speakers = &data["optional_components"][2];
    assert_eq!(speakers["name"], "speakers");
    assert_eq!(speakers["status"], "not_included");
    assert_eq!(
        speakers["installs"],
        serde_json::json!([
            "speaker_diarizer",
            "speaker_segmentation_model",
            "speaker_embedding_model"
        ])
    );
    // 28,156,791 + 5,992,913 + 40,257,283 bytes.
    assert_eq!(speakers["download_bytes"], 74_406_987);
    assert_eq!(
        speakers["add_command"],
        serde_json::json!({
            "executable": "vsift",
            "arguments": ["setup", "plan", "--profile", "desktop", "--include", "speakers", "--json"]
        })
    );
    assert_eq!(
        speakers["terms_notice"],
        vsift_contract::SPEAKER_MODELS_NOTICE
    );
    let notice = speakers["terms_notice"].as_str().ok_or("no notice")?;
    for needed in [
        "pyannote segmentation 3.0",
        "CNRS",
        "TitaNet",
        "Creative Commons Attribution 4.0",
        "sherpa-onnx",
        "ONNX Runtime",
    ] {
        assert!(notice.contains(needed), "{needed}: {notice}");
    }
    let speaker_summary = speakers["summary"].as_str().ok_or("no speaker summary")?;
    // The size is 74,406,987 bytes, rounded up to a whole megabyte.
    for needed in ["about 75 MB", "sherpa-onnx", "TitaNet", "MIT"] {
        assert!(
            speaker_summary.contains(needed),
            "{needed}: {speaker_summary}"
        );
    }
    assert_the_speech_small_offer(&data["optional_components"][3])?;
    matches_example(&response, "examples/setup-plan.optional-offered.json")
}

/// Web page videos are a preview, and the plan says what is known about the
/// security of the two tools: in all three states, within the schema's 512
/// characters, and for no other extra (L-326, L-327).
#[test]
fn the_web_video_summary_carries_its_security_note_in_every_state() -> TestResult {
    const NOTE: &str = "Security: as of December 2026, the newest releases of both are still waiting for security updates to libraries inside them. Open only links you trust. Details: https://github.com/smormah/vsift/blob/main/docs/guide/online-videos.md#security";
    let offered = present(&plan(SetupProfile::Desktop, OptionalComponentSet::EMPTY)?)?;
    let included = present(&plan(SetupProfile::Desktop, INCLUDED)?)?;
    let unavailable = load("examples/setup-plan.unavailable.json")?;
    for (response, status, lead) in [
        (
            &offered,
            "not_included",
            "Not included (optional, about 83 MB to download): Preview: yt-dlp ",
        ),
        (
            &included,
            "included",
            "Included (optional, about 83 MB to download): Preview: yt-dlp ",
        ),
        (
            &unavailable,
            "unavailable",
            "Not available here: Preview: yt-dlp ",
        ),
    ] {
        validate("setup-plan.schema.json", response)?;
        let extras = response["data"]["optional_components"]
            .as_array()
            .ok_or("no extras")?;
        let (web_videos, others) = extras.split_first().ok_or("no web videos")?;
        assert_eq!(web_videos["name"], "online_links");
        assert_eq!(web_videos["status"], status);
        let summary = web_videos["summary"].as_str().ok_or("no summary")?;
        assert!(summary.starts_with(lead), "{summary}");
        assert!(summary.ends_with(NOTE), "{summary}");
        assert!(summary.chars().count() <= 512, "{status}: {summary}");
        assert_eq!(others.len(), 3);
        for other in others {
            let other = other["summary"].as_str().ok_or("no summary")?;
            assert!(
                !other.contains("Preview") && !other.contains("Security:"),
                "{other}"
            );
        }
    }
    Ok(())
}

/// `--include online_links`: the runtime's and yt-dlp's exact actions are
/// part of the plan after the core's, the plan still asks for the operator
/// (who must have said yes), and the saved plan names what it includes.
#[test]
fn included_online_links_carry_their_actions_and_the_saved_plan_names_them() -> TestResult {
    let included = plan(SetupProfile::Desktop, INCLUDED)?;
    let response = present(&included)?;
    validate("setup-plan.schema.json", &response)?;
    let data = &response["data"];
    assert_eq!(data["managed_install"], "catalogue_accepted");
    assert_eq!(data["install_needed"], true);
    let optional = &data["optional_components"][0];
    assert_eq!(optional["status"], "included");
    assert_eq!(optional["add_command"], Value::Null);
    let actions = optional["actions"].as_array().ok_or("no actions")?;
    let ids: Vec<&str> = actions
        .iter()
        .filter_map(|action| action["id"].as_str())
        .collect();
    assert_eq!(ids, ["install-js_runtime_deno", "install-yt_dlp"]);
    assert_eq!(actions[0]["format"], "zip");
    assert!(data["operator_decision_required"].is_string());

    let saved: SavedSetupPlan = serde_json::from_value(response.clone())?;
    saved.validate_envelope().map_err(FailureCode::identifier)?;
    assert_eq!(saved.included_optional(), Ok(INCLUDED));
    let presented = SetupPlanResponse::new(
        &included,
        &ManagedPlanObservation::without_managed_tier(&included),
    );
    assert_eq!(saved.require_same_plan(&presented), Ok(()));

    // Flipping the saved status is a different plan, whatever digest is
    // given with it.
    let mut flipped = response.clone();
    flipped["data"]["optional_components"][0]["status"] = Value::from("not_included");
    let flipped: SavedSetupPlan = serde_json::from_value(flipped)?;
    assert_eq!(flipped.included_optional(), Ok(OptionalComponentSet::EMPTY));
    assert_eq!(
        flipped.require_same_plan(&presented),
        Err(FailureCode::InvalidArgument)
    );
    let mut unknown = response;
    unknown["data"]["optional_components"][0]["name"] = Value::from("aria2c");
    let unknown: SavedSetupPlan = serde_json::from_value(unknown)?;
    assert_eq!(
        unknown.included_optional(),
        Err(FailureCode::InvalidArgument)
    );
    Ok(())
}

/// A saved plan from before `0.3.0` has neither member; it still decodes,
/// and includes nothing.
#[test]
fn a_saved_plan_without_the_optional_members_still_decodes() -> TestResult {
    let mut earlier = present(&plan(SetupProfile::Desktop, OptionalComponentSet::EMPTY)?)?;
    let data = earlier["data"].as_object_mut().ok_or("no data")?;
    data.remove("optional_components");
    data.remove("operator_decision_required");
    let saved: SavedSetupPlan = serde_json::from_value(earlier)?;
    assert_eq!(saved.included_optional(), Ok(OptionalComponentSet::EMPTY));
    Ok(())
}

/// The worker plan neither lists nor asks unless the component is included.
#[test]
fn the_worker_plan_lists_only_what_it_includes() -> TestResult {
    let worker = present(&plan(SetupProfile::Worker, OptionalComponentSet::EMPTY)?)?;
    validate("setup-plan.schema.json", &worker)?;
    assert_eq!(
        worker["data"]["optional_components"],
        Value::Array(Vec::new())
    );
    assert_eq!(worker["data"]["operator_decision_required"], Value::Null);
    let included = present(&plan(SetupProfile::Worker, INCLUDED)?)?;
    validate("setup-plan.schema.json", &included)?;
    assert_eq!(
        included["data"]["optional_components"][0]["status"],
        "included"
    );
    Ok(())
}

fn report(
    component: ManagedComponent,
    version: &str,
    outcome: ComponentInstallOutcome,
) -> ComponentInstallReport {
    ComponentInstallReport {
        component,
        version: version.to_owned(),
        outcome,
        stage: match outcome {
            ComponentInstallOutcome::Activated => Some(StageDisposal::Discarded),
            ComponentInstallOutcome::AlreadyCurrent | ComponentInstallOutcome::Failed(_) => None,
        },
    }
}

fn core_current() -> Vec<ComponentInstallReport> {
    [
        (ManagedComponent::MediaTools, "fixture-ffmpeg-ffprobe"),
        (ManagedComponent::WhisperCli, "fixture-whisper-cli"),
        (ManagedComponent::WhisperModel, "fixture-whisper-model"),
    ]
    .into_iter()
    .map(|(component, version)| report(component, version, ComponentInstallOutcome::AlreadyCurrent))
    .collect()
}

fn blocked() -> ComponentInstallOutcome {
    ComponentInstallOutcome::Failed(ComponentInstallFailure {
        step: None,
        reason: InstallFailureReason::Blocked,
    })
}

/// A proxy that asks for credentials stops the runtime's download. The
/// core is ready, the result is `partial` (a success, exit 0) with the
/// warning, and the optional component's summary names the step's typed
/// reason and says local investigation is not affected (ADR 0032).
#[test]
fn an_optional_failure_is_a_partial_success_that_says_the_core_is_ready() -> TestResult {
    let failure = ComponentInstallFailure::at(
        InstallStep::Download,
        InstallFailureReason::Download(DownloadFailureReason::ProxyAuth),
    );
    let data = SetupInstallResponse::new(
        Some(String::from("ubuntu-24.04-x86_64-2026-10-21-r4")),
        InstallSource::Publisher,
        &ManagedInstallReport {
            components: core_current(),
            optional: vec![
                report(
                    DENO,
                    "deno-2.9.7-x86_64-linux-gnu",
                    ComponentInstallOutcome::Failed(failure),
                ),
                report(YT_DLP, "yt-dlp-2026.08.19-linux-x86_64", blocked()),
            ],
        },
    );
    let warning = data.optional_warning().ok_or("no warning")?;
    assert_eq!(warning, OPTIONAL_COMPONENT_NOT_INSTALLED_WARNING);
    let response = serde_json::to_value(OperationResponse::partial(
        CommandName::SetupInstall.identifier(),
        &data,
        warning,
    )?)?;
    validate("operation-response.schema.json", &response)?;
    validate("setup-install.schema.json", &response["data"])?;
    assert_eq!(response["status"], "partial");
    assert_eq!(response["error"], Value::Null);
    let data = &response["data"];
    assert_eq!(data["core"], "ready");
    let group = &data["optional_groups"][0];
    assert_eq!(group["name"], "online_links");
    assert_eq!(group["status"], "not_installed");
    assert_eq!(group["component"], "js_runtime_deno");
    assert_eq!(group["reason"], "proxy_auth");
    assert_eq!(group["failure_code"], "DOWNLOAD_FAILED");
    let advice = group["next_step"].as_str().ok_or("no advice")?;
    assert!(advice.contains("ready for local videos") && advice.contains("--artifact-dir"));
    assert!(
        data["next_step"]
            .as_str()
            .is_some_and(|step| step.starts_with("VSift is ready for local videos"))
    );
    matches_example(
        &response,
        "examples/setup-install.optional-not-installed.json",
    )
}

/// Installed, the optional part says so; a core failure is a failure as
/// before, with the optional part blocked and `core` failed.
#[test]
fn the_optional_part_reports_installed_or_blocked() -> TestResult {
    let installed = SetupInstallResponse::new(
        None,
        InstallSource::Publisher,
        &ManagedInstallReport {
            components: core_current(),
            optional: vec![
                report(
                    DENO,
                    "deno-2.9.7-x86_64-linux-gnu",
                    ComponentInstallOutcome::Activated,
                ),
                report(
                    YT_DLP,
                    "yt-dlp-2026.08.19-linux-x86_64",
                    ComponentInstallOutcome::Activated,
                ),
            ],
        },
    );
    assert_eq!(installed.optional_warning(), None);
    let value = serde_json::to_value(&installed)?;
    validate("setup-install.schema.json", &value)?;
    assert_eq!(value["optional_groups"][0]["status"], "installed");
    assert_eq!(value["core"], "ready");

    let mut core = core_current();
    core[0].outcome = ComponentInstallOutcome::Failed(ComponentInstallFailure::at(
        InstallStep::Download,
        InstallFailureReason::Download(DownloadFailureReason::Offline),
    ));
    let failed = SetupInstallResponse::new(
        None,
        InstallSource::Publisher,
        &ManagedInstallReport {
            components: core,
            optional: vec![
                report(DENO, "deno-2.9.7-x86_64-linux-gnu", blocked()),
                report(YT_DLP, "yt-dlp-2026.08.19-linux-x86_64", blocked()),
            ],
        },
    );
    assert_eq!(failed.optional_warning(), None);
    let value = serde_json::to_value(&failed)?;
    validate("setup-install.schema.json", &value)?;
    assert_eq!(value["core"], "failed");
    assert_eq!(value["optional_groups"][0]["reason"], "blocked");

    // A plan without optional components keeps its earlier shape exactly.
    let core_only = serde_json::to_value(SetupInstallResponse::new(
        None,
        InstallSource::Publisher,
        &ManagedInstallReport {
            components: core_current(),
            optional: Vec::new(),
        },
    ))?;
    for member in ["core", "optional_components", "optional_groups"] {
        assert!(core_only.get(member).is_none(), "{member}");
    }
    Ok(())
}

/// Every optional failure's advice is fixed prose that names the component
/// and the reason, says the core is ready, and stays within the schema.
#[test]
fn every_optional_failure_has_bounded_fixed_advice() {
    let mut reasons: Vec<InstallFailureReason> = DownloadFailureReason::ALL
        .into_iter()
        .map(InstallFailureReason::Download)
        .collect();
    reasons.extend([
        InstallFailureReason::ArtifactMissing,
        InstallFailureReason::ArtifactNotRegularFile,
        InstallFailureReason::DigestMismatch,
        InstallFailureReason::SizeMismatch,
        InstallFailureReason::ReviewMismatch,
        InstallFailureReason::Storage,
        InstallFailureReason::Cancelled,
    ]);
    for reason in reasons {
        for component in [DENO, YT_DLP] {
            let advice = optional_install_failure_summary(
                OptionalComponent::OnlineLinks,
                component,
                ComponentInstallFailure::at(InstallStep::Download, reason),
            );
            assert!(advice.len() <= 640, "{advice}");
            assert!(advice.contains(component.identifier()), "{advice}");
            assert!(advice.contains(reason.identifier()), "{advice}");
            assert!(advice.contains("ready for local videos"), "{advice}");
            assert!(advice.contains("online links"), "{advice}");
            assert_eq!(
                advice.contains("--artifact-dir"),
                matches!(reason, InstallFailureReason::Download(_)),
                "{advice}"
            );
        }
    }
}

const NOTHING_REGISTERED: LocalAsrSetupStatus = LocalAsrSetupStatus {
    model: LocalAsrModelStatus::NotSelected,
    verification: LocalAsrCheckOutcome::NotRun(LocalAsrNotRunReason::ModelNotSelected),
};

/// `setup check` reports each optional component apart from local
/// readiness: not installed with the add command, installed with the
/// versions, or unavailable off the managed target; the worker profile
/// suggests nothing.
#[test]
fn setup_check_reports_optional_components_apart_from_local_readiness() -> TestResult {
    let check = |capability: &OptionalCapability,
                 profile: SetupProfile,
                 availability: ManagedPlanAvailability|
     -> Result<Value, Box<dyn std::error::Error>> {
        let value = serde_json::to_value(
            SetupCheckResponse::new(
                &every_tool_available(),
                profile,
                |_| DependencyLookup::ManagedVersion,
                availability,
                &NOTHING_REGISTERED,
            )
            .with_optional_components(
                &[(OptionalComponent::OnlineLinks, capability.clone())],
                profile,
            ),
        )?;
        validate("setup-check-response.schema.json", &value)?;
        Ok(value)
    };
    let installed = check(
        &OptionalCapability::Installed(vec![
            (DENO, String::from("deno-2.9.7-x86_64-linux-gnu")),
            (YT_DLP, String::from("yt-dlp-2026.08.19-linux-x86_64")),
        ]),
        SetupProfile::Desktop,
        ManagedPlanAvailability::Qualified,
    )?;
    assert_eq!(installed["status"], "ready");
    assert_eq!(installed["optional_components"][0]["name"], "online_links");
    assert_eq!(installed["optional_components"][0]["status"], "installed");
    assert_eq!(
        installed["optional_components"][0]["add_command"],
        Value::Null
    );
    matches_example(&installed, "examples/setup-check.optional-installed.json")?;

    let missing = check(
        &OptionalCapability::NotInstalled,
        SetupProfile::Desktop,
        ManagedPlanAvailability::Qualified,
    )?;
    assert_eq!(missing["status"], "ready");
    assert_eq!(missing["optional_components"][0]["status"], "not_installed");
    assert_eq!(
        missing["optional_components"][0]["add_command"]["arguments"][5],
        "online_links"
    );
    let worker = check(
        &OptionalCapability::NotInstalled,
        SetupProfile::Worker,
        ManagedPlanAvailability::Qualified,
    )?;
    assert_eq!(worker["optional_components"][0]["add_command"], Value::Null);
    let elsewhere = check(
        &OptionalCapability::Unavailable,
        SetupProfile::Desktop,
        ManagedPlanAvailability::TargetUnavailable,
    )?;
    assert_eq!(elsewhere["optional_components"][0]["status"], "unavailable");
    Ok(())
}

const DIGEST: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

fn user_tool(kind: UserSuppliedKind, line: &str) -> UserSuppliedTool {
    UserSuppliedTool {
        kind,
        version_line: String::from(line),
        sha256: String::from(DIGEST),
    }
}

/// A yt-dlp and a runtime the user registered are reported as user-managed,
/// with the version line and the digest; a registered yt-dlp with no runtime
/// says so; one that could not be used makes the group not installed and
/// carries only a fixed reason in words.
#[test]
fn setup_check_reports_user_supplied_tools_with_their_lower_trust() -> TestResult {
    let check = |capability: &OptionalCapability| -> Result<Value, Box<dyn std::error::Error>> {
        let value = serde_json::to_value(
            SetupCheckResponse::new(
                &every_tool_available(),
                SetupProfile::Desktop,
                |_| DependencyLookup::ManagedVersion,
                ManagedPlanAvailability::TargetUnavailable,
                &NOTHING_REGISTERED,
            )
            .with_optional_components(
                &[(OptionalComponent::OnlineLinks, capability.clone())],
                SetupProfile::Desktop,
            ),
        )?;
        validate("setup-check-response.schema.json", &value)?;
        Ok(value["optional_components"][0].clone())
    };
    let both = check(&OptionalCapability::UserSupplied(vec![
        user_tool(UserSuppliedKind::YtDlp, "2026.08.19"),
        user_tool(UserSuppliedKind::JsRuntime, "deno 2.9.7 (stable, release)"),
    ]))?;
    assert_eq!(both["status"], "installed");
    assert_eq!(both["components"][0]["component"], "yt_dlp");
    assert_eq!(both["components"][0]["source"], "user_managed");
    assert_eq!(both["components"][0]["sha256"], DIGEST);
    assert_eq!(both["components"][1]["component"], "js_runtime");
    assert_eq!(both["add_command"], Value::Null);
    assert!(both.get("unused_components").is_none());
    let no_runtime = check(&OptionalCapability::UserSupplied(vec![user_tool(
        UserSuppliedKind::YtDlp,
        "2026.08.19",
    )]))?;
    let step = no_runtime["next_step"].as_str().ok_or("no step")?;
    assert!(
        step.contains("No JavaScript runtime is registered"),
        "{step}"
    );
    assert!(step.contains("setup configure js-runtime"), "{step}");

    let unusable = check(&OptionalCapability::UserSuppliedUnusable {
        tool: UserSuppliedKind::JsRuntime,
        reason: "unexpected_output",
    })?;
    assert_eq!(unusable["status"], "not_installed");
    assert_eq!(unusable["components"], serde_json::json!([]));
    assert_eq!(unusable["add_command"], Value::Null);
    let step = unusable["next_step"].as_str().ok_or("no step")?;
    assert!(step.contains("setup configure js-runtime"), "{step}");
    assert!(step.contains("version line expected"), "{step}");
    Ok(())
}

/// A runtime registered without a yt-dlp is reported as unused, beside the
/// state the component is in without it, and never as in use; a Deno that
/// answered is listed apart from `components`, one that did not is named in
/// words only.
#[test]
fn setup_check_reports_a_registered_runtime_with_no_ytdlp_as_unused() -> TestResult {
    let check = |capability: &OptionalCapability| -> Result<Value, Box<dyn std::error::Error>> {
        let value = serde_json::to_value(
            SetupCheckResponse::new(
                &every_tool_available(),
                SetupProfile::Desktop,
                |_| DependencyLookup::ManagedVersion,
                ManagedPlanAvailability::Qualified,
                &NOTHING_REGISTERED,
            )
            .with_optional_components(
                &[(OptionalComponent::OnlineLinks, capability.clone())],
                SetupProfile::Desktop,
            ),
        )?;
        validate("setup-check-response.schema.json", &value)?;
        Ok(value["optional_components"][0].clone())
    };
    let managed = OptionalCapability::Installed(vec![
        (DENO, String::from("deno-2.9.7-x86_64-linux-gnu")),
        (YT_DLP, String::from("yt-dlp-2026.08.19-linux-x86_64")),
    ]);
    let healthy = check(&OptionalCapability::WithUnusedRuntime {
        base: Box::new(managed.clone()),
        runtime: Ok(user_tool(
            UserSuppliedKind::JsRuntime,
            "deno 2.9.7 (stable)",
        )),
    })?;
    // The managed pair is what is in use; the user's runtime is not.
    assert_eq!(healthy["status"], "installed");
    assert_eq!(healthy["components"][0]["source"], "managed");
    assert_eq!(healthy["components"][1]["source"], "managed");
    assert_eq!(healthy["unused_components"][0]["component"], "js_runtime");
    assert_eq!(healthy["unused_components"][0]["sha256"], DIGEST);
    let step = healthy["next_step"].as_str().ok_or("no step")?;
    assert!(step.contains("is not used"), "{step}");
    assert!(step.contains("setup configure yt-dlp"), "{step}");

    let not_deno = check(&OptionalCapability::WithUnusedRuntime {
        base: Box::new(OptionalCapability::NotInstalled),
        runtime: Err("unexpected_output"),
    })?;
    assert_eq!(not_deno["status"], "not_installed");
    assert!(not_deno.get("unused_components").is_none());
    assert_eq!(not_deno["add_command"]["arguments"][5], "online_links");
    let step = not_deno["next_step"].as_str().ok_or("no step")?;
    assert!(step.contains("is not used"), "{step}");
    assert!(step.contains("Only Deno is accepted"), "{step}");
    Ok(())
}

/// L-225: a failed OCR smoke names the Visual C++ Redistributable on Windows
/// (where ONNX Runtime imports its runtime) and keeps the ordinary advice
/// elsewhere, within the same bound as every optional advice.
#[test]
fn a_failed_ocr_smoke_names_the_visual_cpp_runtime_on_windows() {
    let advice = optional_install_failure_summary(
        OptionalComponent::Ocr,
        ManagedComponent::OcrRunner,
        ComponentInstallFailure::at(
            InstallStep::Smoke,
            InstallFailureReason::Smoke(CompatibilitySmokeFailure {
                check: CompatibilitySmokeCheck::Banner,
                reason: CompatibilitySmokeFailureReason::ProviderFailed,
            }),
        ),
    );
    assert!(advice.len() <= 640, "{} bytes: {advice}", advice.len());
    assert!(advice.contains("on-screen text"), "{advice}");
    assert_eq!(
        advice.contains("Visual C++ Redistributable"),
        cfg!(windows),
        "{advice}"
    );
    assert!(advice.contains("ready for local videos"), "{advice}");
}
