//! Setup operations: dependency checks, the read-only managed plan and its
//! acceptance, and bring-your-own executable and model registration.

use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use vsift_application::{
    CorePartSet, DiagnoseRuntime, LocalAsrModelStatus, LocalAsrSetupStatus,
    ManagedPlanAvailability, ManagedPlanObservation, ManagedSetupPlan, ManagedSpeechModel,
    ManagedUpdate, ModelVerification, ObservedModel, OptionalCapability, OptionalComponent,
    OptionalComponentSet, RegisteredSpeechModel, RuntimeDiagnosis, SetupProfile,
    SetupSelectionState, SpeechModelInUse, UserSuppliedKind, UserSuppliedTool,
    plan_managed_setup_of_parts,
};
use vsift_contract::{DependencyLookup, SavedSetupPlan, SetupPlanResponse};
use vsift_domain::{ManagedComponent, ReviewedAsrModel, RuntimeDependency};
use vsift_infrastructure::{
    ExplicitProbePaths, ProcessCancellation, ProcessDependencyProbe, TrustedExecutable,
    UserDependencyConfigError, UserOnlineTool, accepted_host_catalogue, detect_managed_target,
    identify_user_online_tool, identify_whisper_model_file,
};

use crate::{engine::Engine, error::EngineError, managed::ManagedLookup};

/// The total time the dependency probes of one setup operation share when the
/// host has no reason to choose another: thirty seconds.
///
/// The probes run one after another under this one deadline, so it has to
/// cover a slow first start of every tool (after an install or a restart, a
/// large executable can take seconds to answer `-version`), not just one. A
/// host that passes less gets `timed_out` for healthy tools on such a start
/// (issue #391); a tool that truly hangs holds the operation for this long.
/// `vsift` uses it for `setup check`, `setup plan` and `setup install`.
pub const DEFAULT_PROBE_TIMEOUT: Duration = vsift_infrastructure::DEFAULT_PROBE_TIMEOUT;

/// Executable paths selected for each runtime dependency.
///
/// An absent entry means "not selected here": the engine falls back to the
/// user's configured selection and then to a filtered `PATH` search.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ExecutableSelections {
    /// Absolute path to an `FFmpeg` executable.
    pub ffmpeg: Option<PathBuf>,
    /// Absolute path to an `FFprobe` executable.
    pub ffprobe: Option<PathBuf>,
    /// Absolute path to a whisper.cpp CLI executable.
    pub whisper: Option<PathBuf>,
}

impl ExecutableSelections {
    /// Returns the selection for one dependency.
    #[must_use]
    pub fn for_dependency(&self, dependency: RuntimeDependency) -> Option<&PathBuf> {
        match dependency {
            RuntimeDependency::Ffmpeg => self.ffmpeg.as_ref(),
            RuntimeDependency::Ffprobe => self.ffprobe.as_ref(),
            RuntimeDependency::Whisper => self.whisper.as_ref(),
        }
    }

    fn from_configured(configured: ExplicitProbePaths) -> Self {
        Self {
            ffmpeg: configured.ffmpeg,
            ffprobe: configured.ffprobe,
            whisper: configured.whisper,
        }
    }

    fn select(&mut self, dependency: RuntimeDependency, path: PathBuf) {
        match dependency {
            RuntimeDependency::Ffmpeg => self.ffmpeg = Some(path),
            RuntimeDependency::Ffprobe => self.ffprobe = Some(path),
            RuntimeDependency::Whisper => self.whisper = Some(path),
        }
    }

    fn into_probe_paths(self) -> ExplicitProbePaths {
        ExplicitProbePaths {
            ffmpeg: self.ffmpeg,
            ffprobe: self.ffprobe,
            whisper: self.whisper,
        }
    }
}

/// A read-only dependency check.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SetupCheckRequest {
    /// Total deadline shared by every dependency probe in the check; hosts
    /// normally pass [`DEFAULT_PROBE_TIMEOUT`]. A probe that has no result
    /// when it passes is reported `timed_out` with this figure, whether it
    /// was started or not.
    pub probe_timeout: Duration,
    /// Selections for this call only; they take precedence over configured ones.
    pub per_call: ExecutableSelections,
    /// Time allowed for the local-ASR verification when no pass is recorded,
    /// separate from `probe_timeout`; hosts normally pass
    /// [`crate::DEFAULT_LOCAL_ASR_CHECK_BUDGET`].
    pub local_asr_budget: Duration,
}

/// Result of a dependency check: what responded, and where each probed
/// executable came from.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SetupCheckReport {
    diagnosis: RuntimeDiagnosis,
    /// Whether a per-call path was supplied, indexed by `dependency_index`.
    per_call: [bool; 3],
    /// Whether any path (per-call or configured) was selected.
    selected: [bool; 3],
    /// Whether the managed version was used, when nothing was selected.
    managed: [bool; 3],
    local_asr: LocalAsrSetupStatus,
    speech_model: SpeechModelInUse,
    managed_install: ManagedPlanAvailability,
    managed_install_by_dependency: [ManagedPlanAvailability; 3],
    managed_updates: Vec<ManagedUpdate>,
    optional: Vec<(OptionalComponent, OptionalCapability)>,
}

impl SetupCheckReport {
    /// Whether each optional component of this release is installed, in
    /// plan order (ADR 0032); it never changes the local-video readiness.
    #[must_use]
    pub fn optional_components(&self) -> &[(OptionalComponent, OptionalCapability)] {
        &self.optional
    }

    /// The managed versions this check used that the current catalogue
    /// supersedes, in component order: each names the pin that replaces it
    /// and why, so the user can plan and install it.
    #[must_use]
    pub fn managed_updates(&self) -> &[ManagedUpdate] {
        &self.managed_updates
    }

    /// The registered model and the local-ASR functional verification
    /// (maintainer decision D4).
    #[must_use]
    pub const fn local_asr(&self) -> &LocalAsrSetupStatus {
        &self.local_asr
    }

    /// Which model a transcription started now would use, the tier it
    /// comes from, and the registration that hides the installed larger
    /// model, when one does (0.4.1, Q17).
    #[must_use]
    pub const fn speech_model(&self) -> &SpeechModelInUse {
        &self.speech_model
    }

    /// Probe results and aggregate readiness.
    #[must_use]
    pub const fn diagnosis(&self) -> &RuntimeDiagnosis {
        &self.diagnosis
    }

    /// Where the executable probed for `dependency` came from: a per-call path
    /// wins over a configured user path, which wins over the managed
    /// version, which wins over the filtered `PATH`.
    #[must_use]
    pub const fn lookup(&self, dependency: RuntimeDependency) -> DependencyLookup {
        let index = dependency_index(dependency);
        if self.per_call[index] {
            DependencyLookup::ExplicitPath
        } else if self.selected[index] {
            DependencyLookup::ConfiguredUserPath
        } else if self.managed[index] {
            DependencyLookup::ManagedVersion
        } else {
            DependencyLookup::FilteredPath
        }
    }

    /// Whether managed installation can supply a missing dependency on this
    /// host: the availability `setup plan` reports for this target and the
    /// built-in catalogue (the setup-check remediation's `managed_install`).
    #[must_use]
    pub const fn managed_install(&self) -> ManagedPlanAvailability {
        self.managed_install
    }

    /// Whether managed installation can supply `dependency` on this host:
    /// [`Self::managed_install`], or `unavailable_target` when this target's
    /// catalogue does not offer the component that supplies it (ADR 0032).
    #[must_use]
    pub const fn managed_install_for(
        &self,
        dependency: RuntimeDependency,
    ) -> ManagedPlanAvailability {
        self.managed_install_by_dependency[dependency_index(dependency)]
    }
}

const fn dependency_index(dependency: RuntimeDependency) -> usize {
    match dependency {
        RuntimeDependency::Ffmpeg => 0,
        RuntimeDependency::Ffprobe => 1,
        RuntimeDependency::Whisper => 2,
    }
}

fn presence(selections: &ExecutableSelections) -> [bool; 3] {
    RuntimeDependency::ALL.map(|dependency| selections.for_dependency(dependency).is_some())
}

/// A request for the current read-only managed setup plan.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SetupPlanRequest {
    /// Profile whose dependencies are planned.
    pub profile: SetupProfile,
    /// The optional components to include (`setup plan --include`, #409);
    /// [`OptionalComponentSet::EMPTY`] for the default plan.
    pub include: OptionalComponentSet,
    /// The core parts the plan may install: [`CorePartSet::ALL`] for `setup
    /// plan`, fewer for an unattended setup that names them (ADR 0036
    /// section 6).
    pub parts: CorePartSet,
    /// Total deadline shared by the dependency probes of one look at the
    /// tools; hosts normally pass [`DEFAULT_PROBE_TIMEOUT`]. A probe that
    /// times out causes no managed action, and the plan says so.
    ///
    /// [`Engine::plan_setup`] can look twice, each time under this deadline:
    /// once at the tools outside the managed store, for the plan's intent,
    /// and, when a managed executable is installed, once more with the
    /// managed versions, for the observed state. So it can wait up to twice
    /// this long on tools that never answer, and the two looks can disagree
    /// (known limit L-161).
    pub probe_timeout: Duration,
}

/// The current plan: its authority, bound by digest, and its exact public
/// presentation.
///
/// Both halves come from the same observation, so acceptance compares the
/// plan the user reviewed with the plan that would run now.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EvaluatedSetupPlan {
    authority: ManagedSetupPlan,
    presentation: SetupPlanResponse,
}

impl EvaluatedSetupPlan {
    /// A plan's authority with its presentation beside `observation`.
    fn new(authority: ManagedSetupPlan, observation: &ManagedPlanObservation) -> Self {
        let presentation = SetupPlanResponse::new(&authority, observation);
        Self {
            authority,
            presentation,
        }
    }

    /// The plan's authority: its actions, digest and catalogue revision.
    pub(crate) const fn authority(&self) -> &ManagedSetupPlan {
        &self.authority
    }

    /// The reviewable plan as the v1 contract presents it.
    #[must_use]
    pub const fn presentation(&self) -> &SetupPlanResponse {
        &self.presentation
    }

    /// Consumes the plan, returning its public presentation.
    #[must_use]
    pub fn into_presentation(self) -> SetupPlanResponse {
        self.presentation
    }

    /// Requires the saved public plan, the current observations and the
    /// supplied digest to describe exactly the same authority.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError::SavedPlanRejected`] when the saved plan differs
    /// from the current one, and [`EngineError::PlanAcceptance`] when the digest
    /// does not accept the current plan.
    pub fn validate_acceptance(
        &self,
        saved: &SavedSetupPlan,
        supplied_digest: &str,
    ) -> Result<(), EngineError> {
        saved
            .require_same_plan(&self.presentation)
            .map_err(EngineError::SavedPlanRejected)?;
        self.authority
            .validate_acceptance(supplied_digest)
            .map_err(EngineError::PlanAcceptance)
    }
}

impl Engine {
    /// Probes `FFmpeg`, `FFprobe` and whisper.cpp, identifies the registered
    /// model and reports the local-ASR functional verification.
    ///
    /// Probes only show that executables respond. The local-ASR report says
    /// whether the model is a reviewed pinned profile and whether the selected
    /// tools and model passed the verification: a recorded pass is reported
    /// as is; otherwise, when everything it needs is present, the
    /// verification runs within `local_asr_budget` and a pass is recorded. It
    /// changes nothing else on the machine.
    ///
    /// # Errors
    ///
    /// Fails when the per-user configuration, the clock or the built-in
    /// reviewed policy cannot be read. Missing or unhealthy dependencies and a
    /// failed verification are results, not errors.
    pub async fn check_setup(
        &self,
        request: SetupCheckRequest,
    ) -> Result<SetupCheckReport, EngineError> {
        let store = self.user_configuration()?;
        let configured = ExecutableSelections::from_configured(store.read()?);
        let per_call = request.per_call;
        let mut selections = ExecutableSelections {
            ffmpeg: per_call.ffmpeg.clone().or(configured.ffmpeg),
            ffprobe: per_call.ffprobe.clone().or(configured.ffprobe),
            whisper: per_call.whisper.clone().or(configured.whisper),
        };
        let selected = presence(&selections);
        // The managed tier fills what nothing selected; each managed
        // executable is held (its version cannot be removed) for the check.
        let mut held = Vec::new();
        let mut managed = [false; 3];
        let mut lookup = self.managed_lookup();
        for dependency in RuntimeDependency::ALL {
            if selections.for_dependency(dependency).is_none()
                && let Some(executable) = lookup.executable(dependency)
            {
                selections.select(dependency, executable.path().to_path_buf());
                managed[dependency_index(dependency)] = true;
                held.push(executable);
            }
        }
        let probe = ProcessDependencyProbe::with_explicit_paths(
            request.probe_timeout,
            selections.clone().into_probe_paths(),
        );
        let probes_started = Instant::now();
        let diagnosis = DiagnoseRuntime::new(probe).execute().await;
        // What the tool checks share (`probe_timeout`) is spent once; the
        // registered online tools get what is left of it.
        let time_left = request
            .probe_timeout
            .saturating_sub(probes_started.elapsed());
        let registered = store.read_model()?;
        let managed_model = match &registered {
            Some(configured) => Some((configured.clone(), None)),
            None => lookup.model().map(|model| (model.path, Some(model.hold))),
        };
        let local_asr = self
            .check_local_asr(
                &selections,
                managed_model.as_ref().map(|(path, _)| path.as_path()),
                request.local_asr_budget,
            )
            .await?;
        // With a registration, `local_asr.model` is what the registered file
        // is, so it is not identified twice.
        let speech_model = self.speech_model_in_use(
            registered.as_deref().map(|path| (path, local_asr.model)),
            &mut lookup,
        );
        let managed_install = self.managed_install_availability()?;
        let catalogue =
            accepted_host_catalogue().map_err(|_| EngineError::ReviewedPolicyInvalid)?;
        let ubuntu_catalogue = Some(
            vsift_infrastructure::accepted_ubuntu_catalogue()
                .map_err(|_| EngineError::ReviewedPolicyInvalid)?,
        );
        let mut optional = optional_capabilities(managed_install, catalogue.as_ref(), &mut lookup);
        self.apply_user_supplied_tools(&store, time_left, &mut optional)
            .await?;
        let managed_install_by_dependency =
            availability_by_dependency(managed_install, catalogue.as_ref());
        // Only versions the check already opened (and verified) are compared,
        // so this adds no hashing. A version is reported only when the
        // catalogue lists it as superseded (`update_for`).
        let managed_updates = lookup
            .opened_versions()
            .into_iter()
            .filter_map(|(component, version)| {
                // The host's catalogue first; then the Ubuntu catalogue's
                // supersession list, as before ADR 0032, so a store that
                // holds an Ubuntu version is told about it on every host
                // (its keys name the build, so no other host's store has one).
                catalogue
                    .as_ref()
                    .and_then(|catalogue| catalogue.update_for(component, &version))
                    .or_else(|| {
                        ubuntu_catalogue
                            .as_ref()
                            .and_then(|ubuntu| ubuntu.update_for(component, &version))
                    })
            })
            .collect();
        drop((held, managed_model));
        Ok(SetupCheckReport {
            diagnosis,
            per_call: presence(&per_call),
            selected,
            managed,
            local_asr,
            speech_model,
            managed_install,
            managed_install_by_dependency,
            managed_updates,
            optional,
        })
    }

    /// Which model a transcription started now would use, and its tier
    /// (0.4.1, Q17): a host's recognizer brings its own model; otherwise
    /// the registration comes first, `registered` being its path and what
    /// the file is, then the managed tier, in the order every transcription
    /// resolves its model.
    ///
    /// With a registration the managed tier is still looked at, so a
    /// registration that hides the installed larger model can be reported;
    /// only the registered file's name is kept, never its folder.
    pub(crate) fn speech_model_in_use(
        &self,
        registered: Option<(&Path, LocalAsrModelStatus)>,
        lookup: &mut ManagedLookup<'_>,
    ) -> SpeechModelInUse {
        if self.host_asr().is_some() {
            return SpeechModelInUse::HOST;
        }
        let registered = registered.map(|(path, model)| {
            let name = path
                .file_name()
                .map(|name| name.to_string_lossy())
                .unwrap_or_default();
            RegisteredSpeechModel::new(&name, model)
        });
        // Beside a registration only the larger model matters, so the core
        // model is not opened (and hashed) for nothing.
        let managed = if registered.is_some() {
            lookup
                .small_model_verifies()
                .then_some(ManagedSpeechModel::Small)
        } else {
            lookup.model_tier()
        };
        SpeechModelInUse::resolve(registered, managed)
    }

    /// Builds the current read-only managed setup plan from fresh observations.
    ///
    /// The plan's intent (and digest) comes from the tools outside the
    /// managed store, which `setup install` never changes; beside it, the
    /// plan shows what commands would use now, managed versions included:
    /// each action's `state`, the dependencies' statuses and readiness.
    ///
    /// # Errors
    ///
    /// Fails when the configuration, clock or built-in reviewed catalogue
    /// cannot be read.
    pub async fn plan_setup(
        &self,
        request: SetupPlanRequest,
    ) -> Result<EvaluatedSetupPlan, EngineError> {
        let (plan, configured) = self.plan_intent(request).await?;
        let observation = self
            .observe_plan(&plan, configured, request.probe_timeout)
            .await;
        Ok(EvaluatedSetupPlan::new(plan, &observation))
    }

    /// The current plan's intent alone, for acceptance, which compares the
    /// intent only: nothing managed is opened or probed.
    pub(crate) async fn plan_setup_intent(
        &self,
        request: SetupPlanRequest,
    ) -> Result<EvaluatedSetupPlan, EngineError> {
        let (plan, _) = self.plan_intent(request).await?;
        let observation = ManagedPlanObservation::without_managed_tier(&plan);
        Ok(EvaluatedSetupPlan::new(plan, &observation))
    }

    /// What commands would use now for `plan`, the managed tier included.
    async fn observe_plan(
        &self,
        plan: &ManagedSetupPlan,
        configured: ExplicitProbePaths,
        probe_timeout: Duration,
    ) -> ManagedPlanObservation {
        let mut observation = ManagedPlanObservation::without_managed_tier(plan);
        let mut lookup = self.managed_lookup();
        let mut paths = configured;
        let mut held = Vec::new();
        for dependency in RuntimeDependency::ALL {
            if paths.for_dependency(dependency).is_none()
                && let Some(executable) = lookup.executable(dependency)
            {
                let path = Some(executable.path().to_path_buf());
                match dependency {
                    RuntimeDependency::Ffmpeg => paths.ffmpeg = path,
                    RuntimeDependency::Ffprobe => paths.ffprobe = path,
                    RuntimeDependency::Whisper => paths.whisper = path,
                }
                held.push(executable);
            }
        }
        if !held.is_empty() {
            let probe = ProcessDependencyProbe::with_explicit_paths(probe_timeout, paths);
            let diagnosis = DiagnoseRuntime::new(probe).execute().await;
            observation.readiness = diagnosis.readiness;
            observation.dependencies = diagnosis.dependencies;
        }
        if observation.model == ObservedModel::Missing && lookup.model().is_some() {
            observation.model = ObservedModel::Managed;
        }
        observation.current = plan
            .actions
            .iter()
            .chain(plan.optional_actions())
            .filter(|action| {
                lookup
                    .selected_version(action.artifact.component)
                    .as_deref()
                    == Some(action.artifact.version.as_str())
            })
            .map(|action| action.artifact.component)
            .collect();
        drop(held);
        observation
    }

    /// The core components with a version selected in the managed store. It
    /// opens no version and creates nothing; a store that is absent or cannot be
    /// read selects none, as for the commands that would use it.
    fn managed_selections(&self) -> Vec<ManagedComponent> {
        self.managed_store().map_or_else(Vec::new, |store| {
            ManagedComponent::ALL
                .into_iter()
                .filter(|component| !component.is_optional())
                .filter(|component| store.selects(*component).unwrap_or(false))
                .collect()
        })
    }

    /// The plan's intent from the configuration, the clock, the catalogue
    /// and the tools outside the managed store, with the configured paths.
    /// Of the managed store it reads only which core components have a version
    /// selected, which an install of the plan does not change for them.
    async fn plan_intent(
        &self,
        request: SetupPlanRequest,
    ) -> Result<(ManagedSetupPlan, ExplicitProbePaths), EngineError> {
        let store = self.user_configuration()?;
        let configured = store.read()?;
        let configured_model = store.read_model()?;
        let now_unix_seconds = self.now_unix_seconds()?;
        let catalogue =
            accepted_host_catalogue().map_err(|_| EngineError::ReviewedPolicyInvalid)?;
        let selections = SetupSelectionState {
            ffmpeg: configured
                .ffmpeg
                .as_ref()
                .map(|path| path.to_string_lossy().into_owned()),
            ffprobe: configured
                .ffprobe
                .as_ref()
                .map(|path| path.to_string_lossy().into_owned()),
            whisper: configured
                .whisper
                .as_ref()
                .map(|path| path.to_string_lossy().into_owned()),
            model: configured_model
                .as_ref()
                .map(|path| path.to_string_lossy().into_owned()),
        };
        let probe =
            ProcessDependencyProbe::with_explicit_paths(request.probe_timeout, configured.clone());
        let plan = plan_managed_setup_of_parts(
            request.profile,
            DiagnoseRuntime::new(probe).execute().await,
            detect_managed_target(),
            selections,
            &self.managed_selections(),
            request.parts,
            request.include,
            now_unix_seconds,
            catalogue,
        );
        Ok((plan, configured))
    }

    /// Whether managed installation is qualified on this host today: the
    /// built-in catalogue's target, expiry and completeness, before any
    /// observation of the tools.
    pub(crate) fn managed_install_availability(
        &self,
    ) -> Result<ManagedPlanAvailability, EngineError> {
        let catalogue =
            accepted_host_catalogue().map_err(|_| EngineError::ReviewedPolicyInvalid)?;
        let target = detect_managed_target();
        let Some(catalogue) = catalogue.filter(|catalogue| catalogue.target == target) else {
            return Ok(ManagedPlanAvailability::TargetUnavailable);
        };
        Ok(if self.now_unix_seconds()? >= catalogue.stop_new_plans_at {
            ManagedPlanAvailability::CatalogueExpired
        } else {
            ManagedPlanAvailability::Qualified
        })
    }

    /// Saves one user-managed executable selection without running it.
    ///
    /// # Errors
    ///
    /// Fails when the path is not an absolute regular file or the per-user
    /// configuration cannot be written.
    pub fn configure_executable(
        &self,
        dependency: RuntimeDependency,
        executable: &Path,
    ) -> Result<(), EngineError> {
        self.user_configuration()?
            .configure(dependency, executable)
            .map_err(EngineError::from)
    }

    /// Reports what the user registered for the online-links row (ADR 0028
    /// section 4.6): a yt-dlp of theirs is used instead of a managed one on
    /// every host, with the JavaScript runtime they registered or none;
    /// a runtime without a yt-dlp of theirs is unused (a managed yt-dlp
    /// runs with the managed Deno only), and the row says so. Each
    /// registered file is an untrusted program, identified with the fixed
    /// version request; its first version line and its SHA-256 are all that
    /// is reported.
    async fn apply_user_supplied_tools(
        &self,
        store: &vsift_infrastructure::UserDependencyConfigStore,
        time_left: Duration,
        optional: &mut [(OptionalComponent, OptionalCapability)],
    ) -> Result<(), EngineError> {
        let yt_dlp = store.read_yt_dlp()?;
        let runtime = store.read_js_runtime()?;
        if yt_dlp.is_none() && runtime.is_none() {
            return Ok(());
        }
        let workspace_parent = store
            .media_tool_verification_state()?
            .workspace_parent()
            .to_path_buf();
        let isolation = self.config().host_isolation.into_infrastructure();
        let end = Instant::now() + time_left;
        let identify = |kind: UserSuppliedKind, tool: UserOnlineTool, path: PathBuf| {
            let workspace_parent = workspace_parent.clone();
            let time_left = end.saturating_duration_since(Instant::now());
            async move {
                let executable = TrustedExecutable::explicit(&path).map_err(|_| "unreadable")?;
                let facts = identify_user_online_tool(
                    tool,
                    &executable,
                    &workspace_parent,
                    isolation,
                    time_left,
                    ProcessCancellation::new(),
                )
                .await
                .map_err(vsift_infrastructure::UserOnlineToolFault::identifier)?;
                Ok::<UserSuppliedTool, &'static str>(UserSuppliedTool {
                    kind,
                    version_line: facts.version_line,
                    sha256: facts.sha256.as_str().to_owned(),
                })
            }
        };
        let Some(yt_dlp) = yt_dlp else {
            if let Some(path) = runtime {
                let identified =
                    identify(UserSuppliedKind::JsRuntime, UserOnlineTool::JsRuntime, path).await;
                wrap_unused_runtime(optional, &identified);
            }
            return Ok(());
        };
        let mut tools = Vec::new();
        for (kind, tool, path) in [
            (UserSuppliedKind::YtDlp, UserOnlineTool::YtDlp, Some(yt_dlp)),
            (
                UserSuppliedKind::JsRuntime,
                UserOnlineTool::JsRuntime,
                runtime,
            ),
        ] {
            let Some(path) = path else { continue };
            match identify(kind, tool, path).await {
                Ok(identified) => tools.push(identified),
                Err(reason) => {
                    set_online_links(
                        optional,
                        &OptionalCapability::UserSuppliedUnusable { tool: kind, reason },
                    );
                    return Ok(());
                }
            }
        }
        set_online_links(optional, &OptionalCapability::UserSupplied(tools));
        Ok(())
    }

    /// Registers one user-managed local ASR model, only when it is a reviewed
    /// pinned profile, and returns that profile.
    ///
    /// The file is identified as local speech recognition identifies it before
    /// every run (ADR 0017 section 4): a size that matches no reviewed profile is
    /// refused without reading the file, and a matching size is hashed in
    /// bounded chunks (up to the largest reviewed profile, a few seconds) and
    /// refused if it changes size while it is read. An unreviewed model could
    /// never run, so registering one could only replace a working registration
    /// (the Q1 trial of 2026-12-03, ADR 0014 and ADR 0017 notes of that date);
    /// the previous registration is left as it was. A file swapped after it is
    /// registered is still refused at use.
    ///
    /// # Errors
    ///
    /// Fails with [`EngineError::ModelNotReviewed`] when the file is not a
    /// reviewed pinned profile, and with the configuration's own errors when
    /// the path is not an absolute nonempty regular file or the per-user
    /// configuration cannot be written.
    pub fn configure_model(&self, file: &Path) -> Result<ReviewedAsrModel, EngineError> {
        let invalid = || EngineError::from(UserDependencyConfigError::InvalidModel);
        if !file.is_absolute() || std::fs::metadata(file).is_ok_and(|metadata| metadata.len() == 0)
        {
            return Err(invalid());
        }
        let profile = match identify_whisper_model_file(file)
            .map_err(|_| EngineError::ReviewedPolicyInvalid)?
        {
            ModelVerification::KnownPinned(profile) => profile,
            ModelVerification::Unrecognised => return Err(EngineError::ModelNotReviewed),
            ModelVerification::Unreadable => return Err(invalid()),
        };
        self.user_configuration()?
            .configure_model(file)
            .map_err(EngineError::from)?;
        Ok(profile)
    }

    /// Saves the user-supplied yt-dlp for public video pages without running
    /// it (ADR 0028 section 4.6).
    ///
    /// # Errors
    ///
    /// Fails when the path is not an absolute regular file or the per-user
    /// configuration cannot be written.
    pub fn configure_yt_dlp(&self, executable: &Path) -> Result<(), EngineError> {
        self.user_configuration()?
            .configure_yt_dlp(executable)
            .map_err(EngineError::from)
    }

    /// Saves the user-supplied JavaScript runtime that the user's yt-dlp
    /// runs a page's player code with (Deno only in `0.3.0`), without
    /// running it.
    ///
    /// # Errors
    ///
    /// Fails when the path is not an absolute regular file or the per-user
    /// configuration cannot be written.
    pub fn configure_js_runtime(&self, executable: &Path) -> Result<(), EngineError> {
        self.user_configuration()?
            .configure_js_runtime(executable)
            .map_err(EngineError::from)
    }
}

/// Notes, on the online-links row as it stands, a registered JavaScript
/// runtime that no registered yt-dlp uses.
fn wrap_unused_runtime(
    optional: &mut [(OptionalComponent, OptionalCapability)],
    runtime: &Result<UserSuppliedTool, &'static str>,
) {
    for (component, current) in optional.iter_mut() {
        if *component == OptionalComponent::OnlineLinks {
            *current = OptionalCapability::WithUnusedRuntime {
                base: Box::new(current.clone()),
                runtime: runtime.clone(),
            };
        }
    }
}

fn set_online_links(
    optional: &mut [(OptionalComponent, OptionalCapability)],
    capability: &OptionalCapability,
) {
    for (component, current) in optional.iter_mut() {
        if *component == OptionalComponent::OnlineLinks {
            *current = capability.clone();
        }
    }
}

/// Whether managed installation can supply each dependency here, in
/// [`RuntimeDependency::ALL`] order: the host's availability, or
/// `unavailable_target` when this target's catalogue does not offer the
/// component that supplies it (ADR 0032).
///
/// It was part of [`Engine::check_setup`] until Q17 added the speech model
/// to that function; it moved here unchanged so the check stays within
/// Clippy's pedantic `too_many_lines` limit.
fn availability_by_dependency(
    managed_install: ManagedPlanAvailability,
    catalogue: Option<&vsift_application::AcceptedManagedCatalogue>,
) -> [ManagedPlanAvailability; 3] {
    RuntimeDependency::ALL.map(|dependency| {
        let supplier = match dependency {
            RuntimeDependency::Ffmpeg | RuntimeDependency::Ffprobe => ManagedComponent::MediaTools,
            RuntimeDependency::Whisper => ManagedComponent::WhisperCli,
        };
        let offered = catalogue.is_some_and(|catalogue| {
            catalogue
                .artifacts
                .iter()
                .any(|artifact| artifact.component == supplier)
        });
        if managed_install == ManagedPlanAvailability::Qualified && !offered {
            ManagedPlanAvailability::TargetUnavailable
        } else {
            managed_install
        }
    })
}

/// Whether each optional component is installed: every managed component
/// of it selected and verified (opening them hashes their files, as every
/// managed lookup does). One the catalogue of this host does not complete
/// is unavailable.
fn optional_capabilities(
    managed_install: ManagedPlanAvailability,
    catalogue: Option<&vsift_application::AcceptedManagedCatalogue>,
    lookup: &mut crate::managed::ManagedLookup<'_>,
) -> Vec<(OptionalComponent, OptionalCapability)> {
    OptionalComponent::ALL
        .into_iter()
        .map(|group| {
            let offered = managed_install == ManagedPlanAvailability::Qualified
                && catalogue.is_some_and(|catalogue| {
                    group.components().iter().all(|component| {
                        catalogue
                            .optional_artifacts
                            .iter()
                            .any(|artifact| artifact.component == *component)
                    })
                });
            if !offered {
                return (group, OptionalCapability::Unavailable);
            }
            let installed: Vec<(ManagedComponent, String)> = group
                .components()
                .iter()
                .filter_map(|component| {
                    lookup
                        .selected_version(*component)
                        .map(|version| (*component, version))
                })
                .collect();
            let capability = if installed.len() == group.components().len() {
                OptionalCapability::Installed(installed)
            } else {
                OptionalCapability::NotInstalled
            };
            (group, capability)
        })
        .collect()
}

/// Diagnoses current dependencies and builds plan authority plus its
/// presentation on a machine with no managed tier (the unit tests' plans).
#[cfg(test)]
async fn evaluate_plan<P: vsift_application::DependencyProbe>(
    probe: P,
    profile: SetupProfile,
    target: vsift_domain::ManagedTarget,
    selections: SetupSelectionState,
    now_unix_seconds: u64,
    catalogue: Option<vsift_application::AcceptedManagedCatalogue>,
) -> EvaluatedSetupPlan {
    let plan = vsift_application::plan_managed_setup(
        profile,
        DiagnoseRuntime::new(probe).execute().await,
        target,
        selections,
        now_unix_seconds,
        catalogue,
    );
    let observation = ManagedPlanObservation::without_managed_tier(&plan);
    EvaluatedSetupPlan::new(plan, &observation)
}

#[cfg(test)]
mod tests {
    use std::{future::ready, time::Duration};

    use vsift_application::{
        DependencyProbe, ManagedPlanObservation, ObservedModel, SetupProfile, SetupSelectionState,
    };
    use vsift_contract::{OperationResponse, SavedSetupPlan};
    use vsift_domain::{
        DependencyState, DependencyStatus, FailureCode, ManagedComponent, ManagedTarget,
        ProbeTimeout, ProbeTimeoutKind, RuntimeDependency, RuntimeReadiness,
    };
    use vsift_infrastructure::accepted_ubuntu_catalogue;

    use super::{EvaluatedSetupPlan, evaluate_plan};
    use crate::error::EngineError;

    struct FixedProbe {
        state: DependencyState,
    }

    struct MissingOneProbe {
        missing: RuntimeDependency,
    }

    impl DependencyProbe for FixedProbe {
        fn probe(
            &self,
            dependency: RuntimeDependency,
        ) -> impl Future<Output = DependencyStatus> + Send {
            ready(DependencyStatus {
                dependency,
                state: self.state.clone(),
            })
        }
    }

    impl DependencyProbe for MissingOneProbe {
        fn probe(
            &self,
            dependency: RuntimeDependency,
        ) -> impl Future<Output = DependencyStatus> + Send {
            let state = if dependency == self.missing {
                DependencyState::Missing
            } else {
                DependencyState::Available {
                    version: String::from("fixture 1"),
                }
            };
            ready(DependencyStatus { dependency, state })
        }
    }

    fn plan_json(
        plan: &EvaluatedSetupPlan,
    ) -> Result<serde_json::Value, Box<dyn std::error::Error>> {
        let response = OperationResponse::complete("setup.plan", plan.presentation())?;
        Ok(serde_json::to_value(response)?)
    }

    fn setup_plan_schema() -> Result<serde_json::Value, serde_json::Error> {
        serde_json::from_str(include_str!("../../../schemas/v1/setup-plan.schema.json"))
    }

    #[tokio::test]
    async fn accepted_ubuntu_plan_is_reviewable_and_matches_public_schema()
    -> Result<(), Box<dyn std::error::Error>> {
        let plan = evaluate_plan(
            FixedProbe {
                state: DependencyState::Missing,
            },
            SetupProfile::Desktop,
            ManagedTarget::Ubuntu2404X86_64,
            SetupSelectionState::default(),
            1_800_000_000,
            Some(accepted_ubuntu_catalogue()?),
        )
        .await;
        let value = plan_json(&plan)?;
        jsonschema::validator_for(&setup_plan_schema()?)?
            .validate(&value)
            .map_err(|error| std::io::Error::other(error.to_string()))?;
        let data = &value["data"];
        assert_eq!(data["managed_install"], "catalogue_accepted");
        assert_eq!(data["target"], "ubuntu_24_04_x86_64");
        assert_eq!(data["actions"].as_array().map(Vec::len), Some(3));
        assert_eq!(
            data["actions"][0]["files"].as_array().map(Vec::len),
            Some(3)
        );
        assert_eq!(
            data["actions"][1]["files"].as_array().map(Vec::len),
            Some(25)
        );
        assert_eq!(
            data["actions"][1]["archive_links"].as_array().map(Vec::len),
            Some(8)
        );
        assert_eq!(
            data["actions"][1]["runtime_copies"]
                .as_array()
                .map(Vec::len),
            Some(6)
        );
        assert!(
            data["actions"][2]["source_url"]
                .as_str()
                .is_some_and(|url| url.contains("/resolve/80da2d8b"))
        );
        assert_eq!(data["plan_digest"].as_str().map(str::len), Some(64));
        Ok(())
    }

    #[tokio::test]
    async fn accepted_plan_is_strict_and_revalidated_against_current_state()
    -> Result<(), Box<dyn std::error::Error>> {
        let original = evaluate_plan(
            FixedProbe {
                state: DependencyState::Missing,
            },
            SetupProfile::Desktop,
            ManagedTarget::Ubuntu2404X86_64,
            SetupSelectionState::default(),
            1_800_000_000,
            Some(accepted_ubuntu_catalogue()?),
        )
        .await;
        let digest = original
            .authority
            .digest
            .clone()
            .ok_or_else(|| std::io::Error::other("qualified plan omitted its digest"))?;
        let bytes = serde_json::to_vec(&plan_json(&original)?)?;
        let saved: SavedSetupPlan = serde_json::from_slice(&bytes)?;

        let unchanged = evaluate_plan(
            FixedProbe {
                state: DependencyState::Missing,
            },
            SetupProfile::Desktop,
            ManagedTarget::Ubuntu2404X86_64,
            SetupSelectionState::default(),
            1_800_000_000,
            Some(accepted_ubuntu_catalogue()?),
        )
        .await;
        assert_eq!(unchanged.validate_acceptance(&saved, &digest), Ok(()));
        let wrong_digest = unchanged.validate_acceptance(&saved, &"0".repeat(64));
        assert!(matches!(wrong_digest, Err(EngineError::PlanAcceptance(_))));
        assert_eq!(
            wrong_digest.map_err(|error| error.failure_code()),
            Err(FailureCode::InvalidArgument)
        );

        let changed = evaluate_plan(
            MissingOneProbe {
                missing: RuntimeDependency::Whisper,
            },
            SetupProfile::Desktop,
            ManagedTarget::Ubuntu2404X86_64,
            SetupSelectionState::default(),
            1_800_000_000,
            Some(accepted_ubuntu_catalogue()?),
        )
        .await;
        assert_eq!(
            changed
                .validate_acceptance(&saved, &digest)
                .map_err(|error| error.failure_code()),
            Err(FailureCode::InvalidArgument)
        );

        let mut unknown: serde_json::Value = serde_json::from_slice(&bytes)?;
        unknown["data"]["unreviewed"] = serde_json::json!(true);
        assert!(serde_json::from_value::<SavedSetupPlan>(unknown).is_err());
        Ok(())
    }

    /// The plan an Ubuntu machine with none of the tools makes.
    async fn missing_tools_plan() -> Result<EvaluatedSetupPlan, Box<dyn std::error::Error>> {
        Ok(evaluate_plan(
            FixedProbe {
                state: DependencyState::Missing,
            },
            SetupProfile::Desktop,
            ManagedTarget::Ubuntu2404X86_64,
            SetupSelectionState::default(),
            1_800_000_000,
            Some(accepted_ubuntu_catalogue()?),
        )
        .await)
    }

    fn available(dependency: RuntimeDependency) -> DependencyStatus {
        DependencyStatus {
            dependency,
            state: DependencyState::Available {
                version: String::from("managed fixture 1"),
            },
        }
    }

    /// P13 PR 4 (a) and (b): installing managed components changes the plan's
    /// observed state, never its intent, so the accepted plan stays acceptable
    /// after a partial install and the plan shows what is installed.
    #[tokio::test]
    async fn installed_managed_components_are_observed_without_changing_acceptance()
    -> Result<(), Box<dyn std::error::Error>> {
        let original = missing_tools_plan().await?;
        let digest = original
            .authority
            .digest
            .clone()
            .ok_or_else(|| std::io::Error::other("qualified plan omitted its digest"))?;
        let original_value = plan_json(&original)?;
        assert_eq!(original_value["data"]["install_needed"], true);
        assert_eq!(original_value["data"]["readiness"], "blocked");
        let saved: SavedSetupPlan = serde_json::from_value(original_value)?;
        let schema = setup_plan_schema()?;
        let validator = jsonschema::validator_for(&schema)?;

        // (b) After a partial install (media tools only) the same accepted
        // plan and digest are still accepted, so a rerun continues.
        let partial_authority = missing_tools_plan().await?.authority;
        let partial = EvaluatedSetupPlan::new(
            partial_authority.clone(),
            &ManagedPlanObservation {
                readiness: RuntimeReadiness::Degraded,
                dependencies: vec![
                    available(RuntimeDependency::Ffmpeg),
                    available(RuntimeDependency::Ffprobe),
                    DependencyStatus {
                        dependency: RuntimeDependency::Whisper,
                        state: DependencyState::Missing,
                    },
                ],
                model: ObservedModel::Missing,
                current: vec![ManagedComponent::MediaTools],
            },
        );
        assert_eq!(partial.validate_acceptance(&saved, &digest), Ok(()));
        let value = plan_json(&partial)?;
        validator
            .validate(&value)
            .map_err(|error| std::io::Error::other(error.to_string()))?;
        let data = &value["data"];
        assert_eq!(data["plan_digest"].as_str(), Some(digest.as_str()));
        assert_eq!(data["install_needed"], true);
        assert_eq!(data["readiness"], "degraded");
        assert_eq!(data["actions"][0]["component"], "ffmpeg_ffprobe");
        assert_eq!(data["actions"][0]["state"], "current");
        assert_eq!(data["actions"][1]["state"], "pending");
        assert_eq!(data["actions"][2]["state"], "pending");
        assert_eq!(data["dependencies"][0]["status"], "available");
        assert_eq!(data["dependencies"][2]["status"], "missing");
        assert_eq!(data["local_asr_model"]["status"], "missing");

        // (a) After the complete install the plan reports every managed
        // component current and readiness no longer blocked on them.
        let complete = EvaluatedSetupPlan::new(
            partial_authority,
            &ManagedPlanObservation {
                readiness: RuntimeReadiness::Ready,
                dependencies: RuntimeDependency::ALL.into_iter().map(available).collect(),
                model: ObservedModel::Managed,
                current: vec![
                    ManagedComponent::MediaTools,
                    ManagedComponent::WhisperCli,
                    ManagedComponent::WhisperModel,
                ],
            },
        );
        assert_eq!(complete.validate_acceptance(&saved, &digest), Ok(()));
        let value = plan_json(&complete)?;
        validator
            .validate(&value)
            .map_err(|error| std::io::Error::other(error.to_string()))?;
        let data = &value["data"];
        assert_eq!(data["readiness"], "ready");
        assert_eq!(data["install_needed"], false);
        assert_eq!(data["local_asr_model"]["status"], "managed_current");
        for action in data["actions"].as_array().ok_or("actions missing")? {
            assert_eq!(action["state"], "current", "{action}");
        }
        for dependency in data["dependencies"].as_array().ok_or("deps missing")? {
            assert_eq!(dependency["status"], "available", "{dependency}");
        }
        Ok(())
    }

    /// P13 PR 4: observed state is ignored by acceptance, but any change to
    /// the plan's intent in the saved file is still refused.
    #[tokio::test]
    async fn acceptance_still_refuses_a_changed_intent_beside_observed_state()
    -> Result<(), Box<dyn std::error::Error>> {
        let original = missing_tools_plan().await?;
        let digest = original
            .authority
            .digest
            .clone()
            .ok_or_else(|| std::io::Error::other("qualified plan omitted its digest"))?;
        let value = plan_json(&original)?;

        // A saved plan whose observed members differ is still the same plan.
        let mut observed = value.clone();
        observed["data"]["readiness"] = serde_json::json!("ready");
        observed["data"]["install_needed"] = serde_json::json!(false);
        observed["data"]["actions"][0]["state"] = serde_json::json!("current");
        let saved: SavedSetupPlan = serde_json::from_value(observed)?;
        assert_eq!(original.validate_acceptance(&saved, &digest), Ok(()));

        // A saved plan whose reviewed artifact differs is refused.
        let mut tampered = value;
        tampered["data"]["actions"][0]["version"] = serde_json::json!("n0.0.0-unreviewed");
        let saved: SavedSetupPlan = serde_json::from_value(tampered)?;
        assert_eq!(
            original
                .validate_acceptance(&saved, &digest)
                .map_err(|error| error.failure_code()),
            Err(FailureCode::InvalidArgument)
        );
        Ok(())
    }

    /// Issue #391, on the one target where `VSift` can install the tools, with
    /// the reviewed catalogue: tools whose probes only timed out are not
    /// planned for a download as missing ones are. The plan says what
    /// happened and to look again, and proposes nothing for them; what it
    /// proposes for the model does not depend on the tools and is unchanged.
    #[tokio::test]
    async fn tools_whose_probes_timed_out_are_not_planned_for_managed_installation()
    -> Result<(), Box<dyn std::error::Error>> {
        let timed_out = || FixedProbe {
            state: DependencyState::TimedOut(ProbeTimeout {
                kind: ProbeTimeoutKind::NoAnswer,
                shared_deadline: Duration::from_secs(30),
            }),
        };
        let schema = setup_plan_schema()?;
        let validator = jsonschema::validator_for(&schema)?;

        let plan = evaluate_plan(
            timed_out(),
            SetupProfile::Desktop,
            ManagedTarget::Ubuntu2404X86_64,
            SetupSelectionState::default(),
            1_800_000_000,
            Some(accepted_ubuntu_catalogue()?),
        )
        .await;
        let value = plan_json(&plan)?;
        validator
            .validate(&value)
            .map_err(|error| std::io::Error::other(error.to_string()))?;
        let data = &value["data"];
        assert_eq!(data["readiness"], "blocked");
        assert_eq!(data["managed_install"], "catalogue_accepted");
        let actions: Vec<&serde_json::Value> = data["actions"]
            .as_array()
            .ok_or("actions missing")?
            .iter()
            .map(|action| &action["component"])
            .collect();
        assert_eq!(actions, ["whisper_model"], "only the model is planned");
        for dependency in data["dependencies"].as_array().ok_or("deps missing")? {
            assert_eq!(dependency["status"], "timed_out", "{dependency}");
            assert_eq!(dependency["disposition"], "manual_selection_required");
            let step = dependency["next_step"].as_str().ok_or("no next step")?;
            assert!(step.contains("proposes no install because of it"), "{step}");
            assert!(step.ends_with("then run setup plan again."), "{step}");
            assert!(!step.contains("setup install"), "{step}");
            assert!(!step.contains("nstall or locate"), "{step}");
            assert!(!step.contains("No need to search folders"), "{step}");
        }

        // With a model of the user's own nothing at all is proposed, and the
        // plan's availability is the published value for that.
        let nothing = evaluate_plan(
            timed_out(),
            SetupProfile::Desktop,
            ManagedTarget::Ubuntu2404X86_64,
            SetupSelectionState {
                model: Some(String::from("/fixture/model")),
                ..SetupSelectionState::default()
            },
            1_800_000_000,
            Some(accepted_ubuntu_catalogue()?),
        )
        .await;
        let value = plan_json(&nothing)?;
        validator
            .validate(&value)
            .map_err(|error| std::io::Error::other(error.to_string()))?;
        assert_eq!(value["data"]["actions"], serde_json::json!([]));
        assert_eq!(value["data"]["install_needed"], false);
        assert_eq!(value["data"]["managed_install"], "not_required");

        // A plan saved while the probes timed out is not the plan of the same
        // machine once they answer: accepting it then is refused as stale.
        let digest = plan
            .authority
            .digest
            .clone()
            .ok_or_else(|| std::io::Error::other("qualified plan omitted its digest"))?;
        let saved: SavedSetupPlan = serde_json::from_value(plan_json(&plan)?)?;
        let unchanged = evaluate_plan(
            timed_out(),
            SetupProfile::Desktop,
            ManagedTarget::Ubuntu2404X86_64,
            SetupSelectionState::default(),
            1_800_000_000,
            Some(accepted_ubuntu_catalogue()?),
        )
        .await;
        assert_eq!(unchanged.validate_acceptance(&saved, &digest), Ok(()));
        let answered = evaluate_plan(
            FixedProbe {
                state: DependencyState::Available {
                    version: String::from("fixture 1"),
                },
            },
            SetupProfile::Desktop,
            ManagedTarget::Ubuntu2404X86_64,
            SetupSelectionState::default(),
            1_800_000_000,
            Some(accepted_ubuntu_catalogue()?),
        )
        .await;
        assert_eq!(
            answered
                .validate_acceptance(&saved, &digest)
                .map_err(|error| error.failure_code()),
            Err(FailureCode::InvalidArgument)
        );
        Ok(())
    }

    /// A probe that answers with one fixed state for each dependency, in the
    /// stable dependency order.
    struct StatesProbe {
        states: [DependencyState; 3],
    }

    impl DependencyProbe for StatesProbe {
        fn probe(
            &self,
            dependency: RuntimeDependency,
        ) -> impl Future<Output = DependencyStatus> + Send {
            let state = RuntimeDependency::ALL
                .iter()
                .zip(&self.states)
                .find(|(candidate, _)| **candidate == dependency)
                .map_or(DependencyState::Missing, |(_, state)| state.clone());
            ready(DependencyStatus { dependency, state })
        }
    }

    /// Issue #391, the case a reviewer found: `FFmpeg` and `FFprobe` come in
    /// one managed build. When one of them is missing the plan installs that
    /// build, and a managed version is used ahead of a tool found on `PATH`,
    /// so the other one is replaced too, even if its own probe only timed
    /// out. Its step said "this plan ... decides nothing for it and proposes
    /// no install because of it" while the same plan installed its
    /// replacement. Now the step says what the plan does to it and that the
    /// timeout is not the reason; the tool that is missing is planned as it
    /// always was. Both ways round.
    #[tokio::test]
    async fn a_timed_out_tool_beside_its_missing_pair_is_told_the_plan_replaces_it()
    -> Result<(), Box<dyn std::error::Error>> {
        let timed_out = || {
            DependencyState::TimedOut(ProbeTimeout {
                kind: ProbeTimeoutKind::NoAnswer,
                shared_deadline: Duration::from_secs(30),
            })
        };
        let available = || DependencyState::Available {
            version: String::from("fixture 1"),
        };
        let schema = setup_plan_schema()?;
        let validator = jsonschema::validator_for(&schema)?;
        // (the states probed, the index of the missing tool, of the timed-out
        // one, and the timed-out one's step)
        let cases = [
            (
                [DependencyState::Missing, timed_out(), available()],
                0,
                1,
                "FFprobe was found, but its check did not finish before the deadline the tool checks share: it did not answer in time, or it was not started because the time had run out. This plan cannot tell whether it works. It proposes installing the paired FFmpeg and FFprobe build because FFmpeg is missing or failed its check, not because of this timeout; that build includes FFprobe, and VSift then uses it instead of this one unless you registered this one with setup configure. Review that action before you accept.",
            ),
            (
                [timed_out(), DependencyState::Missing, available()],
                1,
                0,
                "FFmpeg was found, but its check did not finish before the deadline the tool checks share: it did not answer in time, or it was not started because the time had run out. This plan cannot tell whether it works. It proposes installing the paired FFmpeg and FFprobe build because FFprobe is missing or failed its check, not because of this timeout; that build includes FFmpeg, and VSift then uses it instead of this one unless you registered this one with setup configure. Review that action before you accept.",
            ),
        ];
        for (states, missing_index, slow_index, step) in cases {
            let plan = evaluate_plan(
                StatesProbe { states },
                SetupProfile::Desktop,
                ManagedTarget::Ubuntu2404X86_64,
                SetupSelectionState {
                    model: Some(String::from("/fixture/model")),
                    ..SetupSelectionState::default()
                },
                1_800_000_000,
                Some(accepted_ubuntu_catalogue()?),
            )
            .await;
            let value = plan_json(&plan)?;
            validator
                .validate(&value)
                .map_err(|error| std::io::Error::other(error.to_string()))?;
            let data = &value["data"];
            let actions: Vec<&serde_json::Value> = data["actions"]
                .as_array()
                .ok_or("actions missing")?
                .iter()
                .map(|action| &action["id"])
                .collect();
            assert_eq!(actions, ["install-ffmpeg_ffprobe"], "the pair's build");

            let missing = &data["dependencies"][missing_index];
            assert_eq!(missing["status"], "missing");
            assert_eq!(missing["disposition"], "managed_install");
            let slow = &data["dependencies"][slow_index];
            assert_eq!(slow["status"], "timed_out");
            assert_eq!(slow["disposition"], "manual_selection_required");
            assert_eq!(slow["next_step"], step);
            for untrue in [
                "decides nothing for it",
                "proposes no install",
                "nstall or locate",
                "No need to search folders",
            ] {
                assert!(!step.contains(untrue), "{untrue}: {step}");
            }
            assert_eq!(
                data["dependencies"][2]["disposition"],
                "existing_executable_probe_only"
            );
        }
        Ok(())
    }

    /// D-07: every target without a usable reviewed artifact gives typed manual
    /// guidance for each missing tool and the model, and nothing to accept.
    #[tokio::test]
    async fn unavailable_managed_targets_give_typed_manual_guidance()
    -> Result<(), Box<dyn std::error::Error>> {
        // 2030-11, after the reviewed catalogue's 2028-10-01 stop-new-plans boundary.
        const AFTER_CATALOGUE_EXPIRY: u64 = 1_920_000_000;
        let schema = setup_plan_schema()?;
        let validator = jsonschema::validator_for(&schema)?;
        for (target, now, catalogue, expected) in [
            (
                ManagedTarget::WindowsX86_64,
                1_800_000_000,
                Some(accepted_ubuntu_catalogue()?),
                "unavailable_target",
            ),
            (
                ManagedTarget::MacOsArm64,
                1_800_000_000,
                Some(accepted_ubuntu_catalogue()?),
                "unavailable_target",
            ),
            (
                ManagedTarget::Unsupported,
                1_800_000_000,
                Some(accepted_ubuntu_catalogue()?),
                "unavailable_target",
            ),
            (
                ManagedTarget::Ubuntu2404X86_64,
                1_800_000_000,
                None,
                "unavailable_target",
            ),
            (
                ManagedTarget::Ubuntu2404X86_64,
                AFTER_CATALOGUE_EXPIRY,
                Some(accepted_ubuntu_catalogue()?),
                "unavailable_catalogue_expired",
            ),
        ] {
            let plan = evaluate_plan(
                FixedProbe {
                    state: DependencyState::Missing,
                },
                SetupProfile::Worker,
                target,
                SetupSelectionState::default(),
                now,
                catalogue,
            )
            .await;
            let value = plan_json(&plan)?;
            validator
                .validate(&value)
                .map_err(|error| std::io::Error::other(error.to_string()))?;
            let data = &value["data"];
            assert_eq!(data["managed_install"], expected, "{target:?}");
            assert_eq!(data["actions"], serde_json::json!([]), "{target:?}");
            assert!(data["plan_digest"].is_null(), "{target:?}");
            let dependencies = data["dependencies"]
                .as_array()
                .ok_or("dependencies missing")?;
            assert_eq!(dependencies.len(), 3);
            for dependency in dependencies {
                assert_eq!(dependency["disposition"], "manual_selection_required");
                assert_eq!(dependency["required_authority"], "user");
                assert!(
                    dependency["next_step"]
                        .as_str()
                        .is_some_and(|step| step.contains("setup configure")),
                    "{dependency}"
                );
            }
            let model = &data["local_asr_model"];
            assert_eq!(model["disposition"], "manual_selection_required");
            assert_eq!(model["required_authority"], "user");
            assert!(
                model["next_step"]
                    .as_str()
                    .is_some_and(|step| step.contains("setup configure-model")
                        && step.contains("supplied transcript")),
                "{model}"
            );
        }
        Ok(())
    }
}
