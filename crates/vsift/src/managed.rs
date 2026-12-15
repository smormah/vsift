//! The managed tier of dependency lookup (P13, ADR 0007 and ADR 0023 §3
//! step 4).
//!
//! Every command that runs a tool resolves it in one order: a path given for
//! this call (only `setup check` takes one), the path the user configured,
//! the version `setup install` selected in the private managed root, then a
//! search of the filtered `PATH`. The model follows the same order without
//! the `PATH` tier; in the managed tier the optional `speech_small` group's
//! model, when it is installed and verifies, comes before the core `base`
//! model (ADR 0017, note of 2026-12-03).
//!
//! A managed version is opened through the store: its selection pointer must
//! name the exact manifest SHA-256, and every file's size and SHA-256 must
//! match that manifest before anything runs, so a managed tool is identified
//! by digest rather than by path (known limit L-006). A version that cannot
//! be opened that way is never run; lookup falls through to `PATH` as though
//! nothing were installed. The opened version is held by the executable
//! resolved from it (see [`ManagedRuntimeHold`]), so its shared use lock
//! stays held for as long as a job keeps the executable.
//!
//! Opening a version hashes all of its files, so one operation resolves
//! through one [`ManagedLookup`], which opens each component at most once
//! (`FFmpeg` and `FFprobe` share the media-tools version).

use std::path::PathBuf;

use vsift_application::ManagedSpeechModel;
use vsift_domain::{ManagedComponent, RuntimeDependency};
use vsift_infrastructure::{
    ManagedArtifactStore, ManagedRuntimeHold, ManagedRuntimeRole, TrustedExecutable,
    managed_executable_name,
};

use crate::engine::{Engine, ManagedRootLocation};

/// The managed component that supplies `dependency`, and its role in it.
const fn managed_source(dependency: RuntimeDependency) -> (ManagedComponent, ManagedRuntimeRole) {
    match dependency {
        RuntimeDependency::Ffmpeg => (ManagedComponent::MediaTools, ManagedRuntimeRole::Ffmpeg),
        RuntimeDependency::Ffprobe => (ManagedComponent::MediaTools, ManagedRuntimeRole::Ffprobe),
        RuntimeDependency::Whisper => {
            (ManagedComponent::WhisperCli, ManagedRuntimeRole::WhisperCli)
        }
    }
}

/// A managed model: its file and the hold that keeps its version in use.
#[derive(Clone, Debug)]
pub(crate) struct ManagedModel {
    /// The model file inside the held version.
    pub(crate) path: PathBuf,
    /// Keeps the version in use while the model may be read.
    pub(crate) hold: ManagedRuntimeHold,
}

/// The managed tier for one operation: each component's selected version is
/// opened, verified and held at most once, on first use.
pub(crate) struct ManagedLookup<'engine> {
    engine: &'engine Engine,
    opened: [Opened; 10],
}

/// What one lookup found for one component.
#[derive(Clone)]
enum Opened {
    /// Not asked for yet.
    NotYet,
    /// No verified version is selected.
    Absent,
    /// The selected version, verified and held.
    Held(ManagedRuntimeHold),
}

const fn slot(component: ManagedComponent) -> usize {
    match component {
        ManagedComponent::MediaTools => 0,
        ManagedComponent::WhisperCli => 1,
        ManagedComponent::WhisperModel => 2,
        ManagedComponent::JsRuntimeDeno => 3,
        ManagedComponent::YtDlp => 4,
        ManagedComponent::OcrRunner => 5,
        ManagedComponent::SpeakerDiarizer => 6,
        ManagedComponent::SpeakerSegmentationModel => 7,
        ManagedComponent::SpeakerEmbeddingModel => 8,
        ManagedComponent::WhisperModelSmall => 9,
    }
}

impl ManagedLookup<'_> {
    fn hold(&mut self, component: ManagedComponent) -> Option<ManagedRuntimeHold> {
        let opened = &mut self.opened[slot(component)];
        if matches!(opened, Opened::NotYet) {
            *opened = self
                .engine
                .open_managed(component)
                .map_or(Opened::Absent, Opened::Held);
        }
        match opened {
            Opened::Held(hold) => Some(hold.clone()),
            Opened::NotYet | Opened::Absent => None,
        }
    }

    /// The selected version of `component`, verified and held.
    pub(crate) fn held(&mut self, component: ManagedComponent) -> Option<ManagedRuntimeHold> {
        self.hold(component)
    }

    /// The managed executable for `dependency`, carrying its version's hold.
    pub(crate) fn executable(
        &mut self,
        dependency: RuntimeDependency,
    ) -> Option<TrustedExecutable> {
        let (component, role) = managed_source(dependency);
        let hold = self.hold(component)?;
        TrustedExecutable::managed_in(&hold, &managed_executable_name(role)?).ok()
    }

    /// The managed OCR runner, carrying its version's hold; the runtime
    /// library and the models it finds beside itself are that version's
    /// own verified files (ADR 0032).
    pub(crate) fn ocr_runner(&mut self) -> Option<TrustedExecutable> {
        let hold = self.hold(ManagedComponent::OcrRunner)?;
        TrustedExecutable::managed_in(
            &hold,
            &managed_executable_name(ManagedRuntimeRole::OcrRunner)?,
        )
        .ok()
    }

    /// The managed speaker-diarization tool, carrying its version's hold; the
    /// ONNX Runtime library it loads from beside itself is that version's own
    /// verified file (ADR 0032).
    pub(crate) fn speaker_tool(&mut self) -> Option<TrustedExecutable> {
        let hold = self.hold(ManagedComponent::SpeakerDiarizer)?;
        TrustedExecutable::managed_in(
            &hold,
            &managed_executable_name(ManagedRuntimeRole::SpeakerDiarizer)?,
        )
        .ok()
    }

    /// One managed speaker model's file (`component` is the segmentation or
    /// the embedding model), with its version's hold.
    pub(crate) fn speaker_model(&mut self, component: ManagedComponent) -> Option<ManagedModel> {
        let hold = self.hold(component)?;
        let path = {
            let runtime = hold.runtime();
            let names = runtime.reviewed_names();
            let [name] = names.as_slice() else {
                return None;
            };
            runtime.file_path(name)?
        };
        Some(ManagedModel { path, hold })
    }

    /// The version selected for `component` now, when it is verified.
    pub(crate) fn selected_version(&mut self, component: ManagedComponent) -> Option<String> {
        self.hold(component)
            .map(|hold| hold.runtime().identity().version().to_owned())
    }

    /// The verified versions this lookup has opened so far, in component
    /// order; it opens nothing new, so asking costs no hashing.
    pub(crate) fn opened_versions(&self) -> Vec<(ManagedComponent, String)> {
        ManagedComponent::ALL
            .into_iter()
            .filter_map(|component| match &self.opened[slot(component)] {
                Opened::Held(hold) => {
                    Some((component, hold.runtime().identity().version().to_owned()))
                }
                Opened::NotYet | Opened::Absent => None,
            })
            .collect()
    }

    /// The managed model file, with its version's hold: the optional
    /// `speech_small` group's model when it is installed and verifies, else
    /// the core model. The group's model is the one a person who installed
    /// it asked for; a version that cannot be verified is passed over, as
    /// every managed version is, and the core model is used instead.
    pub(crate) fn model(&mut self) -> Option<ManagedModel> {
        self.model_of(ManagedComponent::WhisperModelSmall)
            .or_else(|| self.model_of(ManagedComponent::WhisperModel))
    }

    /// Which managed model [`Self::model`] supplies, by the same order, so
    /// a report names the tier the model a transcription uses comes from
    /// (Q17). Each version is opened at most once per lookup, so asking
    /// after [`Self::model`] costs no more hashing.
    pub(crate) fn model_tier(&mut self) -> Option<ManagedSpeechModel> {
        if self.model_of(ManagedComponent::WhisperModelSmall).is_some() {
            Some(ManagedSpeechModel::Small)
        } else if self.model_of(ManagedComponent::WhisperModel).is_some() {
            Some(ManagedSpeechModel::Base)
        } else {
            None
        }
    }

    /// Whether the `speech_small` group's model is selected and verifies,
    /// without opening the core model: beside a registration, which comes
    /// first, only whether it hides the larger model matters (Q17).
    pub(crate) fn small_model_verifies(&mut self) -> bool {
        self.model_of(ManagedComponent::WhisperModelSmall).is_some()
    }

    /// The one model file of the selected version of `component`, a
    /// whisper.cpp model component, with its version's hold.
    fn model_of(&mut self, component: ManagedComponent) -> Option<ManagedModel> {
        let hold = self.hold(component)?;
        let path = {
            let runtime = hold.runtime();
            let names = runtime.reviewed_names();
            let [name] = names.as_slice() else {
                return None;
            };
            runtime.file_path(name)?
        };
        Some(ManagedModel { path, hold })
    }
}

impl Engine {
    /// The managed root this engine uses, or `None` when the platform has
    /// no per-user location for it (nothing is managed there).
    pub(crate) fn managed_store(&self) -> Option<ManagedArtifactStore> {
        match &self.config().managed_root {
            ManagedRootLocation::PlatformDefault => ManagedArtifactStore::default_location().ok(),
            ManagedRootLocation::Explicit(path) => ManagedArtifactStore::at(path.clone()).ok(),
        }
    }

    /// A lookup of the managed tier for one operation.
    pub(crate) const fn managed_lookup(&self) -> ManagedLookup<'_> {
        ManagedLookup {
            engine: self,
            opened: [
                Opened::NotYet,
                Opened::NotYet,
                Opened::NotYet,
                Opened::NotYet,
                Opened::NotYet,
                Opened::NotYet,
                Opened::NotYet,
                Opened::NotYet,
                Opened::NotYet,
                Opened::NotYet,
            ],
        }
    }

    /// The selected version of `component`, verified and held, or `None`
    /// when none is selected or it cannot be verified.
    fn open_managed(&self, component: ManagedComponent) -> Option<ManagedRuntimeHold> {
        self.managed_store()?
            .open_selected_runtime(component.identifier())
            .ok()
            .flatten()
            .map(ManagedRuntimeHold::new)
    }
}

#[cfg(test)]
mod tests {
    //! ADR 0017's note of 2026-12-03: the managed tier's model is the
    //! optional `speech_small` group's when it is installed and verifies, and
    //! the core model's otherwise.

    use std::{
        env,
        error::Error,
        fmt::Write as _,
        fs,
        path::{Path, PathBuf},
        sync::atomic::{AtomicU64, Ordering},
        time::{SystemTime, UNIX_EPOCH},
    };

    use sha2::{Digest, Sha256};
    use vsift_application::{
        ComponentInstallFailure, ComponentInstallOutcome, ComponentInstallReport,
        InstallFailureReason, InstallStep, LocalAsrModelStatus, ManagedInstallReport,
        ManagedSpeechModel,
    };
    use vsift_domain::{ArtifactIntegrity, ManagedComponent, ReviewedAsrModel};
    use vsift_infrastructure::{
        ManagedArtifactStore, ManagedRuntimeIdentity, ManagedRuntimeRole, StagedManagedCandidate,
        UserDependencyConfigStore,
    };

    use crate::engine::{
        Engine, EngineConfig, EnginePorts, HostIsolation, ManagedRootLocation, SessionRootLocation,
        UserConfigurationLocation,
    };

    type TestResult = Result<(), Box<dyn Error>>;

    const OWNED_PREFIX: &str = "vsift-managed-model-preference-test-";
    static NEXT_ROOT: AtomicU64 = AtomicU64::new(0);

    /// A temporary folder this test made, removed when dropped.
    struct OwnedRoot(PathBuf);

    impl OwnedRoot {
        fn new() -> Result<Self, Box<dyn Error>> {
            let stamp = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
            let sequence = NEXT_ROOT.fetch_add(1, Ordering::Relaxed);
            let path = env::temp_dir().join(format!(
                "{OWNED_PREFIX}{}-{stamp}-{sequence}",
                std::process::id()
            ));
            fs::create_dir(&path)?;
            Ok(Self(path))
        }

        fn engine(&self) -> Engine {
            Engine::new(
                EngineConfig {
                    session_root: SessionRootLocation::Explicit(self.0.join("sessions")),
                    user_configuration: UserConfigurationLocation::Explicit(self.0.join("config")),
                    managed_root: ManagedRootLocation::Explicit(self.0.join("managed")),
                    host_isolation: HostIsolation::ProcessOnly,
                },
                EnginePorts::system(),
            )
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

    fn integrity_of(bytes: &[u8]) -> Result<ArtifactIntegrity, Box<dyn Error>> {
        let mut hex = String::with_capacity(64);
        for byte in Sha256::digest(bytes) {
            write!(hex, "{byte:02x}")?;
        }
        Ok(ArtifactIntegrity::from_sha256_hex(
            u64::try_from(bytes.len())?,
            &hex,
        )?)
    }

    /// Publishes and selects a stand-in model file named `name` as
    /// `component` (the stand-in never runs: lookup is under test).
    fn publish_model(root: &Path, component: ManagedComponent, name: &str) -> TestResult {
        let store = ManagedArtifactStore::at(root.to_path_buf())?;
        let bytes = format!("stand-in {name}").into_bytes();
        let staged = store.import_verified(&bytes[..], integrity_of(&bytes)?)?;
        let candidate = StagedManagedCandidate::prepare_raw_file(
            staged,
            component,
            &[(ManagedRuntimeRole::SpeechModel, name)],
            name,
        )?;
        let guard = store.try_install_guard()?;
        let identity = ManagedRuntimeIdentity::new(component.identifier(), "fixture-1")?;
        let (published, _) = candidate.publish_and_select(&guard, &identity);
        published?;
        Ok(())
    }

    fn chosen_model(engine: &Engine) -> Option<String> {
        engine.managed_lookup().model().and_then(|model| {
            model
                .path
                .file_name()
                .and_then(|name| name.to_str())
                .map(String::from)
        })
    }

    #[test]
    fn the_small_group_model_is_preferred_and_a_changed_one_is_passed_over() -> TestResult {
        let root = OwnedRoot::new()?;
        let managed = root.0.join("managed");
        let engine = root.engine();
        assert_eq!(chosen_model(&engine), None);
        assert_eq!(engine.managed_lookup().model_tier(), None);

        publish_model(&managed, ManagedComponent::WhisperModel, "ggml-base.bin")?;
        assert_eq!(chosen_model(&engine).as_deref(), Some("ggml-base.bin"));
        assert_eq!(
            engine.managed_lookup().model_tier(),
            Some(ManagedSpeechModel::Base)
        );

        publish_model(
            &managed,
            ManagedComponent::WhisperModelSmall,
            "ggml-small.bin",
        )?;
        assert_eq!(chosen_model(&engine).as_deref(), Some("ggml-small.bin"));
        assert_eq!(
            engine.managed_lookup().model_tier(),
            Some(ManagedSpeechModel::Small)
        );

        // A group model whose bytes changed is never used: the core model is.
        let version = managed
            .join("versions-v1")
            .join("whisper_model_small--fixture-1")
            .join("ggml-small.bin");
        let mut altered = fs::read(&version)?;
        if let Some(byte) = altered.first_mut() {
            *byte ^= 0xff;
        }
        fs::write(&version, &altered)?;
        assert_eq!(chosen_model(&engine).as_deref(), Some("ggml-base.bin"));
        assert_eq!(
            engine.managed_lookup().model_tier(),
            Some(ManagedSpeechModel::Base)
        );
        Ok(())
    }

    /// An install whose plan included the larger model, which ended
    /// `outcome`, onto a current core.
    fn larger_model_install(outcome: ComponentInstallOutcome) -> ManagedInstallReport {
        ManagedInstallReport {
            components: vec![ComponentInstallReport {
                component: ManagedComponent::WhisperModel,
                version: String::from("fixture-1"),
                outcome: ComponentInstallOutcome::AlreadyCurrent,
                stage: None,
            }],
            optional: vec![ComponentInstallReport {
                component: ManagedComponent::WhisperModelSmall,
                version: String::from("fixture-1"),
                outcome,
                stage: None,
            }],
        }
    }

    /// Q17, the case the maintainer met: `setup install` leaves the larger
    /// model installed while a registration made by an earlier release comes
    /// first. What the install reports is decided on the engine's own
    /// lookups and the registration as that release wrote it: a newly
    /// activated or already current larger model is named as hidden; a
    /// failed one, a plan without it and a machine with no registration
    /// say nothing.
    #[test]
    fn an_install_that_leaves_the_larger_model_hidden_names_the_registration() -> TestResult {
        let root = OwnedRoot::new()?;
        let managed = root.0.join("managed");
        let engine = root.engine();
        publish_model(&managed, ManagedComponent::WhisperModel, "ggml-base.bin")?;
        publish_model(
            &managed,
            ManagedComponent::WhisperModelSmall,
            "ggml-small.bin",
        )?;
        assert_eq!(
            engine.larger_model_hidden_after(&larger_model_install(
                ComponentInstallOutcome::Activated
            )),
            None,
            "with nothing registered the larger model is the one in use"
        );

        let folder = root.0.join("private-models");
        fs::create_dir(&folder)?;
        let registered = folder.join("ggml-base.bin");
        fs::write(&registered, b"stand-in registered model")?;
        UserDependencyConfigStore::at(root.0.join("config"))?.configure_model(&registered)?;

        for outcome in [
            ComponentInstallOutcome::Activated,
            ComponentInstallOutcome::AlreadyCurrent,
        ] {
            let hidden_by = engine
                .larger_model_hidden_after(&larger_model_install(outcome))
                .ok_or("the registration hides the larger model")?;
            assert_eq!(hidden_by.file_name(), "ggml-base.bin");
            assert_eq!(hidden_by.model(), LocalAsrModelStatus::Unrecognised);
        }
        let failed = ComponentInstallOutcome::Failed(ComponentInstallFailure::at(
            InstallStep::Import,
            InstallFailureReason::ArtifactMissing,
        ));
        assert_eq!(
            engine.larger_model_hidden_after(&larger_model_install(failed)),
            None,
            "a larger model this install did not leave installed is not reported"
        );
        let without_larger_model = ManagedInstallReport {
            optional: Vec::new(),
            ..larger_model_install(ComponentInstallOutcome::Activated)
        };
        assert_eq!(
            engine.larger_model_hidden_after(&without_larger_model),
            None
        );

        // A registration of the small model itself is the larger model in
        // use. The reviewed small file (487,601,967 bytes) cannot be staged
        // in a unit test, so the same lookup is asked with the registration
        // identified as `small`, as identification would report it.
        let registered_small = engine.speech_model_in_use(
            Some((
                &registered,
                LocalAsrModelStatus::KnownPinned(ReviewedAsrModel::Small),
            )),
            &mut engine.managed_lookup(),
        );
        assert_eq!(registered_small.larger_model_hidden_by(), None);
        Ok(())
    }
}
