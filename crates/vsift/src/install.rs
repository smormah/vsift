//! `setup install`: the guarded managed-install transaction (P13, ADR 0023
//! §3 step 3).
//!
//! The order is fixed. The plan is first rebuilt from the machine as it is
//! now and must equal the saved plan the user reviewed, and the supplied
//! digest must accept it; a refusal changes nothing, not even the managed
//! root (until 0.3.0-rc.2 the guard came first and a refusal left an empty
//! `managed-v1` behind). Only then is the install guard taken, which never
//! waits (a held guard is [`EngineError::ManagedInstallBusy`]), and the
//! acceptance is checked once more under it; only then does the
//! application transaction install the plan's components, video and
//! speech side by side (ADR 0036 section 4), each fetched from its reviewed
//! publisher (or the user's artifact folder, or a download an earlier run
//! kept), verified by exact size and SHA-256, staged, smoked and activated
//! on its own. The compiled catalogue is the only trust anchor: the saved plan and
//! the artifact folder supply no URL, digest or file name.

use std::{path::PathBuf, time::Duration};

use vsift_application::{
    ComponentInstallOutcome, CorePartSet, InstallObserver, LocalAsrModelStatus,
    ManagedInstallReport, ManagedPlanAvailability, ManagedSetupAction, OptionalComponentSet,
    PieceProgress, PlanAcceptanceError, ProgressSink, RegisteredSpeechModel, SetupProfile,
    install_observed_managed_plan,
};
use vsift_contract::{InstallSource, SavedSetupPlan};
use vsift_domain::{FailureCode, ManagedComponent, ProgressUpdate, RuntimeDependency};
use vsift_infrastructure::{
    ActionAuthority, ExecutableResolver, ManagedArtifactError, ManagedArtifactSource,
    ManagedInstallerConfig, MediaProviderConformance, ReviewedFixtureVerifiers,
    ReviewedManagedInstaller, SmokeCompanionSource, SmokeCompanions, accepted_host_catalogue,
    identify_whisper_model_file,
};

use crate::{
    asr::resolve_recognizer,
    engine::Engine,
    error::EngineError,
    lifecycle::{InstallCleanup, clean_up_after_install, sweep_before_install},
    progress::{JobProgress, ProgressObserver},
    setup::{EvaluatedSetupPlan, SetupPlanRequest},
    transcripts::resolve_media_tool,
    verification::Cancellation,
};

/// An accepted plan to install.
#[derive(Clone, Debug)]
pub struct SetupInstallRequest {
    /// The saved `setup plan --json` result the user reviewed.
    pub saved_plan: SavedSetupPlan,
    /// The digest the user accepted it by.
    pub accepted_digest: String,
    /// The core parts the saved plan was built for: [`CorePartSet::ALL`]
    /// for `setup install`, those an unattended setup named for the door
    /// (ADR 0036 section 6). The plan is rebuilt for these parts.
    pub parts: CorePartSet,
    /// An absolute folder holding the plan's artifact files, for an offline
    /// install; `None` downloads each from its reviewed publisher.
    pub artifact_directory: Option<PathBuf>,
    /// Total deadline shared by the dependency probes of one rebuild of the
    /// plan; hosts normally pass [`crate::DEFAULT_PROBE_TIMEOUT`]. The plan
    /// is rebuilt twice, before and under the install guard, so tools that
    /// never answer can hold the install up to twice this long. A tool that
    /// answered when the plan was made and times out now changes the plan,
    /// so the saved one is refused as stale and nothing is installed.
    pub probe_timeout: Duration,
}

/// What one `setup install` did.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SetupInstallOutcome {
    catalogue_revision: Option<String>,
    source: InstallSource,
    report: ManagedInstallReport,
    cleanup: InstallCleanup,
    larger_model_hidden_by: Option<RegisteredSpeechModel>,
}

impl SetupInstallOutcome {
    /// The accepted catalogue revision the plan installs from.
    #[must_use]
    pub fn catalogue_revision(&self) -> Option<&str> {
        self.catalogue_revision.as_deref()
    }

    /// Where the artifacts were read from.
    #[must_use]
    pub const fn source(&self) -> InstallSource {
        self.source
    }

    /// Each component of the plan, in order, and what happened to it.
    #[must_use]
    pub const fn report(&self) -> &ManagedInstallReport {
        &self.report
    }

    /// The stale-stage sweep before the transaction and the bounded version
    /// cleanup after it (P13 PR 6).
    #[must_use]
    pub const fn cleanup(&self) -> &InstallCleanup {
        &self.cleanup
    }

    /// The registration that transcriptions use in place of the larger
    /// speech model this install installed or found current, when one does
    /// (0.4.1, Q17): a model registered with `setup configure-model` comes
    /// first, so without this the install would end with the larger model
    /// unused and nothing said.
    #[must_use]
    pub const fn larger_model_hidden_by(&self) -> Option<&RegisteredSpeechModel> {
        self.larger_model_hidden_by.as_ref()
    }

    /// The public failure code of the transaction, or `None` when every
    /// component is installed.
    #[must_use]
    pub fn failure_code(&self) -> Option<FailureCode> {
        self.report.failure_code()
    }
}

impl Engine {
    /// Installs an accepted managed setup plan.
    ///
    /// # Errors
    ///
    /// Fails before any change when the artifact folder is not absolute, the
    /// host has no managed installation, or the saved plan or digest does not
    /// accept the current plan; none of these creates the managed root. Fails
    /// next, having created at most the empty marked root and its lock file,
    /// when the managed root cannot be used or is held by another
    /// installation, or when the plan no longer accepts under the guard. A
    /// component that fails during the transaction is not an error: it is
    /// reported in the outcome, with every component activated before it
    /// still active.
    pub async fn install_setup(
        &self,
        request: SetupInstallRequest,
        cancellation: &Cancellation,
        progress: ProgressObserver,
    ) -> Result<SetupInstallOutcome, EngineError> {
        let profile = request
            .saved_plan
            .profile()
            .map_err(EngineError::SavedPlanRejected)?;
        let include = request
            .saved_plan
            .included_optional()
            .map_err(EngineError::SavedPlanRejected)?;
        let source = match &request.artifact_directory {
            Some(directory) if directory.is_absolute() => {
                ManagedArtifactSource::Directory(directory.clone())
            }
            Some(_) => return Err(EngineError::ArtifactDirectoryNotAbsolute),
            None => ManagedArtifactSource::Publisher,
        };
        // Nothing is created on a host that has nothing to install.
        if self.managed_install_availability()? != ManagedPlanAvailability::Qualified {
            return Err(EngineError::PlanAcceptance(
                PlanAcceptanceError::ManagedUnavailable,
            ));
        }
        let store = self
            .managed_store()
            .ok_or(EngineError::ManagedStorageUnavailable)?;
        // Taking the guard creates the managed root, its marker and its lock
        // file, so a plan that is refused is refused before it: rebuilding
        // the intent opens nothing managed and writes nothing.
        self.accepted_plan(&request, profile, include).await?;
        let guard = store.try_install_guard().map_err(|error| match error {
            ManagedArtifactError::Busy => EngineError::ManagedInstallBusy,
            ManagedArtifactError::Unavailable
            | ManagedArtifactError::UnsafeStorage
            | ManagedArtifactError::Io
            | ManagedArtifactError::Transfer(_) => EngineError::ManagedStorageUnavailable,
        })?;
        // The machine can change between the first look and the guard (a
        // tool replaced, a selection configured), so the plan the
        // transaction acts on is the one rebuilt under the guard.
        let current = self.accepted_plan(&request, profile, include).await?;
        let plan = current.authority();
        // The plan was accepted for this host, so its target has a catalogue.
        let catalogue = accepted_host_catalogue()
            .map_err(|_| EngineError::ReviewedPolicyInvalid)?
            .ok_or(EngineError::ReviewedPolicyInvalid)?;
        // No stage can be live while the guard is held, and nothing is staged
        // yet: every stage found now was abandoned by an earlier run.
        let stages = sweep_before_install(&store, &guard);
        // A download kept by an earlier run (ADR 0036 section 4) stays only
        // while this plan still installs exactly those bytes.
        let wanted: Vec<_> = plan
            .actions
            .iter()
            .chain(plan.optional_actions())
            .map(|action| action.artifact.integrity)
            .collect();
        let _removed = store.sweep_kept_downloads(&guard, &wanted);
        let install_source = match source {
            ManagedArtifactSource::Publisher => InstallSource::Publisher,
            ManagedArtifactSource::Directory(_) => InstallSource::ArtifactDirectory,
        };
        let sink = OperationProgress(&progress);
        let installer = ReviewedManagedInstaller::new(
            ManagedInstallerConfig {
                store: store.clone(),
                source,
                authority: ActionAuthority::ReviewedCatalogue,
                policy: catalogue.compatibility,
                host_isolation: self.config().host_isolation.into_infrastructure(),
                verifiers: ReviewedFixtureVerifiers,
                companions: SelectedCompanions { engine: self },
                cancellation: cancellation.0.clone(),
            },
            &guard,
        );
        let optional: Vec<ManagedSetupAction> = plan.optional_actions().cloned().collect();
        // Boxed: the transaction's state is most of this future, which every
        // host awaits inside its own (clippy's `large_futures`).
        let report = Box::pin(install_observed_managed_plan(
            &installer,
            &plan.actions,
            &optional,
            &sink,
            &OperationPieces(&progress),
        ))
        .await;
        drop(installer);
        let versions = clean_up_after_install(&store, &guard);
        drop(guard);
        let larger_model_hidden_by = self.larger_model_hidden_after(&report);
        Ok(SetupInstallOutcome {
            catalogue_revision: plan.catalogue_revision.clone(),
            source: install_source,
            report,
            cleanup: InstallCleanup { stages, versions },
            larger_model_hidden_by,
        })
    }

    /// After an install whose plan included the larger speech model and
    /// left it installed, the registration that transcriptions use in its
    /// place, if any (Q17).
    ///
    /// The registered file is identified (hashed) only in that case. The
    /// install has already happened, so a configuration that cannot be read
    /// now reports nothing here rather than turning a finished install into
    /// a failure; `setup check` reports the configuration's own error.
    pub(crate) fn larger_model_hidden_after(
        &self,
        report: &ManagedInstallReport,
    ) -> Option<RegisteredSpeechModel> {
        let larger_installed = report.optional.iter().any(|component| {
            component.component == ManagedComponent::WhisperModelSmall
                && matches!(
                    component.outcome,
                    ComponentInstallOutcome::Activated | ComponentInstallOutcome::AlreadyCurrent
                )
        });
        if !larger_installed {
            return None;
        }
        let registered = self.user_configuration().ok()?.read_model().ok()??;
        // Only malformed built-in pins fail identification, and then no
        // transcription would run either.
        let model = LocalAsrModelStatus::from(identify_whisper_model_file(&registered).ok()?);
        self.speech_model_in_use(Some((&registered, model)), &mut self.managed_lookup())
            .larger_model_hidden_by()
            .cloned()
    }

    /// The plan rebuilt from the machine as it is now, when it equals the
    /// saved plan and the supplied digest accepts it.
    async fn accepted_plan(
        &self,
        request: &SetupInstallRequest,
        profile: SetupProfile,
        include: OptionalComponentSet,
    ) -> Result<EvaluatedSetupPlan, EngineError> {
        let current = self
            .plan_setup_intent(SetupPlanRequest {
                profile,
                include,
                parts: request.parts,
                probe_timeout: request.probe_timeout,
            })
            .await?;
        current.validate_acceptance(&request.saved_plan, &request.accepted_digest)?;
        Ok(current)
    }
}

/// The observer of one operation as the application's progress port.
struct OperationProgress<'observer>(&'observer ProgressObserver);

impl ProgressSink for OperationProgress<'_> {
    fn report(&self, update: ProgressUpdate) {
        self.0.report(&JobProgress { job: None, update });
    }
}

/// The observer of one operation as the transaction's piece observer.
struct OperationPieces<'observer>(&'observer ProgressObserver);

impl InstallObserver for OperationPieces<'_> {
    fn piece(&self, progress: PieceProgress) {
        self.0.install_piece(&progress);
    }
}

/// Smoke companions resolved in the order every command uses: configured,
/// then managed, then the filtered `PATH` (the model: configured, then
/// managed). The install guard is held throughout, so no managed version a
/// companion names can be removed during the smoke.
struct SelectedCompanions<'engine> {
    engine: &'engine Engine,
}

impl SmokeCompanionSource for SelectedCompanions<'_> {
    fn companions(&self) -> SmokeCompanions {
        let Ok(store) = self.engine.user_configuration() else {
            return SmokeCompanions::default();
        };
        let configured = store.read().unwrap_or_default();
        let resolver = ExecutableResolver::from_current_path();
        let mut managed = self.engine.managed_lookup();
        let ffmpeg = resolve_media_tool(
            &resolver,
            &mut managed,
            configured.ffmpeg,
            RuntimeDependency::Ffmpeg,
        );
        let ffprobe = resolve_media_tool(
            &resolver,
            &mut managed,
            configured.ffprobe,
            RuntimeDependency::Ffprobe,
        );
        let media = ffmpeg
            .ok()
            .zip(ffprobe.ok())
            .map(|(ffmpeg, ffprobe)| MediaProviderConformance::r0(ffmpeg, ffprobe));
        let whisper = resolve_recognizer(&mut managed, configured.whisper).ok();
        let model = match store.read_model() {
            Ok(Some(model)) => Some(model),
            Ok(None) | Err(_) => managed.model().map(|model| model.path),
        };
        let segmentation = managed.speaker_model(ManagedComponent::SpeakerSegmentationModel);
        let embedding = managed.speaker_model(ManagedComponent::SpeakerEmbeddingModel);
        SmokeCompanions {
            media,
            whisper,
            model,
            speaker_models: segmentation
                .zip(embedding)
                .map(|(segmentation, embedding)| (segmentation.path, embedding.path)),
            diarizer: managed.speaker_tool(),
        }
    }
}
