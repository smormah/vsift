//! Engine construction: explicit configuration and injected ports.

use std::{
    env,
    future::Future,
    num::{NonZeroU16, NonZeroUsize},
    path::{Path, PathBuf},
    pin::Pin,
    time::Duration,
};

use vsift_application::{
    Clock, IdentifierSource, LocalAsrVerifier, MAX_WINDOWS_PER_EXTENSION, MediaToolVerification,
    MediaToolVerifier, ScreenTextReader, SpeechRecognizer,
};
use vsift_domain::{
    CapacityOrigin, OperationId, RecognitionShare, RecognizerAllotment, SessionId,
    recognizer_allotment,
};
use vsift_infrastructure::{
    DEFAULT_ADMISSION_CAPACITY, FilesystemSessionStore, PROVISIONING_WAIT, RandomIdentifierSource,
    SessionRootProvisioning, SystemClock, UserDependencyConfigStore, open_session_root_within,
    platform_session_root,
};

use crate::{
    asr::{HostAsr, HostLocalAsrVerifier, HostVerifierRef},
    error::{EngineError, SessionRootError},
    screen_text::{HostScreenTextReader, HostScreenTextRef},
};

/// Where the engine keeps disposable investigation sessions.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum SessionRootLocation {
    /// The platform's per-user cache (for example `%LOCALAPPDATA%\VSift-sessions`
    /// on Windows or `$XDG_CACHE_HOME/vsift-sessions` on Linux).
    PlatformDefault,
    /// A host-selected root. It must be absolute; a relative path is rejected
    /// when a session operation first needs the root.
    Explicit(PathBuf),
}

/// Where the engine reads and writes the user's dependency selections.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum UserConfigurationLocation {
    /// The platform's per-user configuration directory, never a project file.
    PlatformDefault,
    /// A host-selected absolute configuration directory.
    Explicit(PathBuf),
}

/// Where the engine finds the versions `setup install` manages (P13).
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ManagedRootLocation {
    /// The platform's per-user data directory (for example
    /// `$XDG_DATA_HOME/vsift/managed-v1` on Linux). A platform without one
    /// has no managed tier.
    PlatformDefault,
    /// A host-selected absolute root. A relative path has no managed tier.
    Explicit(PathBuf),
}

/// Process isolation the host has established around the engine.
///
/// Hosts report what they provide; the engine never assumes a stronger
/// boundary than the one reported.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HostIsolation {
    /// Only per-process containment; no inherited strict worker boundary.
    ProcessOnly,
    /// A Linux worker host has established and verified the strict R0 boundary.
    #[cfg(target_os = "linux")]
    StrictLinux,
}

impl HostIsolation {
    pub(crate) const fn into_infrastructure(self) -> vsift_infrastructure::HostIsolation {
        match self {
            Self::ProcessOnly => vsift_infrastructure::HostIsolation::ProcessOnly,
            #[cfg(target_os = "linux")]
            Self::StrictLinux => vsift_infrastructure::HostIsolation::StrictLinux,
        }
    }
}

/// Immutable host configuration for one engine.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EngineConfig {
    /// Where disposable sessions live.
    pub session_root: SessionRootLocation,
    /// Where the user's dependency selections live.
    pub user_configuration: UserConfigurationLocation,
    /// Where managed dependency versions live: the tier every tool lookup
    /// consults after a configured path and before the filtered `PATH`.
    pub managed_root: ManagedRootLocation,
    /// Isolation the host has established around provider processes.
    pub host_isolation: HostIsolation,
}

/// Time, identity and verification ports the engine uses for every decision
/// that would otherwise read ambient process state or run the reviewed fixture.
pub struct EnginePorts {
    clock: Box<dyn Clock>,
    identifiers: Box<dyn IdentifierSource>,
    media_tool_verifier: Option<Box<dyn HostMediaToolVerifier>>,
    local_asr_verifier: Option<Box<dyn HostLocalAsrVerifier>>,
    speech_recognizer: Option<HostAsr>,
    screen_text_reader: Option<Box<dyn HostScreenTextReader>>,
    visual_window_budget: NonZeroUsize,
    session_root_wait: Duration,
    failed_open_removal_wait: Duration,
}

/// The longest [`EnginePorts::with_session_root_wait`] accepts, so no host
/// can make an operation wait unboundedly for a stalled creator.
pub const MAX_SESSION_ROOT_WAIT: Duration = Duration::from_secs(60);

/// How long a failed open waits for a busy root to remove its own registration
/// (#277) unless a host changes it.
const DEFAULT_FAILED_OPEN_REMOVAL_WAIT: Duration = Duration::from_secs(5);

/// The longest [`EnginePorts::with_failed_open_removal_wait`] accepts.
const MAX_FAILED_OPEN_REMOVAL_WAIT: Duration = Duration::from_secs(60);

/// [`MAX_WINDOWS_PER_EXTENSION`] as the default window budget.
const DEFAULT_VISUAL_WINDOW_BUDGET: NonZeroUsize =
    match NonZeroUsize::new(MAX_WINDOWS_PER_EXTENSION) {
        Some(budget) => budget,
        None => NonZeroUsize::MIN,
    };

impl EnginePorts {
    /// Uses the injected clock and identifier source.
    ///
    /// Tests and hosts with their own time or identity authority use this;
    /// see [`EnginePorts::system`] for the production defaults.
    #[must_use]
    pub fn new(clock: impl Clock + 'static, identifiers: impl IdentifierSource + 'static) -> Self {
        Self {
            clock: Box::new(clock),
            identifiers: Box::new(identifiers),
            media_tool_verifier: None,
            local_asr_verifier: None,
            speech_recognizer: None,
            screen_text_reader: None,
            visual_window_budget: DEFAULT_VISUAL_WINDOW_BUDGET,
            session_root_wait: PROVISIONING_WAIT,
            failed_open_removal_wait: DEFAULT_FAILED_OPEN_REMOVAL_WAIT,
        }
    }

    /// Changes how long an `ingest` whose open failed waits for a busy session
    /// root to let it remove the registration it made (#277); the default is
    /// five seconds and the most is one minute.
    ///
    /// The wait only happens on that failure path, after the open has already
    /// failed, and never changes the failure the caller receives: if the
    /// registration still cannot be removed it is left for `session clean`, as
    /// before. A test of that path shortens it. The wait is the sum of the
    /// pauses between tries, not the time on the clock, so a process held up
    /// between two tries does not use it up (#604).
    #[must_use]
    pub fn with_failed_open_removal_wait(mut self, wait: Duration) -> Self {
        self.failed_open_removal_wait = wait.min(MAX_FAILED_OPEN_REMOVAL_WAIT);
        self
    }

    /// Changes how long an operation waits for another process that is
    /// still creating the session root before it answers `BUSY`; the
    /// default is five seconds and the most is [`MAX_SESSION_ROOT_WAIT`].
    ///
    /// Intended for tests that race many engines to create one root on a
    /// machine that may be throttled (issue #144), where the documented
    /// `BUSY` is a correct but unwanted outcome.
    #[must_use]
    pub fn with_session_root_wait(mut self, wait: Duration) -> Self {
        self.session_root_wait = wait.min(MAX_SESSION_ROOT_WAIT);
        self
    }

    /// Lowers how many 60 s windows one [`Engine::candidates`] call analyses
    /// before it answers with the rest reported as `not_analyzed`.
    ///
    /// The default and the maximum is 30 windows (30 minutes of media); a
    /// larger budget is clamped to it, so no host can make one call
    /// unbounded. A host that must answer sooner lowers it; the opt-in
    /// continuation tests lower it to one window to exercise a long video
    /// with a short one.
    #[must_use]
    pub const fn with_visual_window_budget(mut self, budget: NonZeroUsize) -> Self {
        self.visual_window_budget = budget;
        self
    }

    /// Replaces the reviewed speech-fixture verifier that the automatic
    /// local-ASR preflight runs for the selected whisper.cpp and model.
    ///
    /// whisper.cpp and the model are still resolved, identified and
    /// fingerprinted as usual, but a pass is recorded under a separate
    /// identity, as for [`EnginePorts::with_media_tool_verifier`]. Intended for
    /// tests and hosts with their own verification authority.
    #[must_use]
    pub fn with_local_asr_verifier(mut self, verifier: impl LocalAsrVerifier + 'static) -> Self {
        self.local_asr_verifier = Some(Box::new(verifier));
        self
    }

    /// Replaces whisper.cpp with the host's own speech recognizer, verified by
    /// the host's own verifier.
    ///
    /// A retranscription then resolves no whisper.cpp executable or model and
    /// takes the recognizer's reported identity as the run's provenance. The
    /// recognizer still runs only if its model identifies as a reviewed
    /// pinned profile, and only after `verifier` passes (recorded under a
    /// host-supplied identity). `FFmpeg` and `FFprobe` still decode the audio.
    /// Intended for tests and hosts that embed their own engine.
    #[must_use]
    pub fn with_speech_recognizer(
        mut self,
        recognizer: impl SpeechRecognizer + 'static,
        verifier: impl LocalAsrVerifier + 'static,
    ) -> Self {
        self.speech_recognizer = Some(HostAsr::new(recognizer, verifier));
        self
    }

    /// Replaces the OCR runner with the host's own screen-text reader (ADR 0030).
    ///
    /// `ocr` then resolves no runner and takes the reader's reported identity
    /// as the index's engine. `FFmpeg` and `FFprobe` still extract the frames.
    /// Intended for tests and hosts that embed their own engine.
    #[must_use]
    pub fn with_screen_text_reader(mut self, reader: impl ScreenTextReader + 'static) -> Self {
        self.screen_text_reader = Some(Box::new(reader));
        self
    }

    /// Replaces the reviewed fixture verifier that the automatic media-tool
    /// preflight runs.
    ///
    /// The tools are still resolved and fingerprinted as usual, but a pass from
    /// a host-supplied verifier is recorded under a separate identity, so it
    /// never stands in for the reviewed fixture check of an engine built
    /// without one. Intended for tests and for hosts with their own
    /// verification authority; a verifier that always passes disables the
    /// protection the preflight gives.
    #[must_use]
    pub fn with_media_tool_verifier(mut self, verifier: impl MediaToolVerifier + 'static) -> Self {
        self.media_tool_verifier = Some(Box::new(verifier));
        self
    }

    /// Uses the operating-system clock and unguessable random identifiers.
    #[must_use]
    pub fn system() -> Self {
        Self::new(SystemClock, RandomIdentifierSource)
    }
}

/// The embeddable `VSift` engine.
///
/// One engine serves any number of sequential or concurrent operations; it
/// holds configuration and ports only, and opens storage per operation so no
/// lock or handle outlives the call that needed it.
pub struct Engine {
    config: EngineConfig,
    ports: EnginePorts,
}

impl Engine {
    /// Creates an engine from explicit configuration and ports.
    ///
    /// Construction performs no I/O. Locations are resolved and validated when
    /// an operation first needs them, so a host can build one engine up front
    /// and still receive each location's failure from the operation that used it.
    #[must_use]
    pub fn new(config: EngineConfig, ports: EnginePorts) -> Self {
        Self { config, ports }
    }

    /// Returns the configuration this engine was built with.
    #[must_use]
    pub const fn config(&self) -> &EngineConfig {
        &self.config
    }

    pub(crate) fn now_unix_seconds(&self) -> Result<u64, EngineError> {
        Ok(self.ports.clock.now_unix_seconds()?)
    }

    /// The injected clock, for a use case that reads the time as it goes.
    pub(crate) fn clock(&self) -> &dyn vsift_application::Clock {
        self.ports.clock.as_ref()
    }

    /// How long a failed open waits for a busy root to remove its registration.
    pub(crate) const fn failed_open_removal_wait(&self) -> Duration {
        self.ports.failed_open_removal_wait
    }

    pub(crate) fn new_session_id(&self) -> Result<SessionId, EngineError> {
        Ok(self.ports.identifiers.session_id()?)
    }

    pub(crate) fn new_operation_id(&self) -> Result<OperationId, EngineError> {
        Ok(self.ports.identifiers.operation_id()?)
    }

    /// Windows one `candidates` call may analyse.
    pub(crate) const fn visual_window_budget(&self) -> NonZeroUsize {
        self.ports.visual_window_budget
    }

    /// The host-supplied media-tool verifier, when one replaced the fixture.
    pub(crate) fn host_media_tool_verifier(&self) -> Option<HostVerifier<'_>> {
        self.ports.media_tool_verifier.as_deref().map(HostVerifier)
    }

    /// The host-supplied screen-text reader, when one replaced the OCR runner.
    pub(crate) fn host_screen_text_reader(&self) -> Option<HostScreenTextRef<'_>> {
        self.ports
            .screen_text_reader
            .as_deref()
            .map(HostScreenTextRef)
    }

    /// The host-supplied local-ASR verifier, when one replaced the fixture.
    pub(crate) fn host_local_asr_verifier(&self) -> Option<HostVerifierRef<'_>> {
        self.ports
            .local_asr_verifier
            .as_deref()
            .map(HostVerifierRef)
    }

    /// The host-supplied speech recognizer and its verifier, if any.
    pub(crate) const fn host_asr(&self) -> Option<&HostAsr> {
        self.ports.speech_recognizer.as_ref()
    }

    pub(crate) fn session_root_path(&self) -> Result<PathBuf, EngineError> {
        match &self.config.session_root {
            SessionRootLocation::Explicit(path) if path.is_absolute() => Ok(path.clone()),
            SessionRootLocation::Explicit(_) => Err(SessionRootError::NotAbsolute.into()),
            SessionRootLocation::PlatformDefault => platform_session_root()
                .ok_or_else(|| SessionRootError::PlatformDefaultUnavailable.into()),
        }
    }

    pub(crate) fn open_session_store(
        &self,
        root: &Path,
        provisioning: SessionRootProvisioning,
    ) -> Result<Option<FilesystemSessionStore>, EngineError> {
        open_session_root_within(root, provisioning, self.ports.session_root_wait)
            .map_err(|error| EngineError::SessionRoot(SessionRootError::from(error)))
    }

    /// The admission capacity of the session root as it stands, for sizing
    /// work (a recognizer's threads) before the root is otherwise needed:
    /// the root's own capacity when it opens, else the capacity a new
    /// desktop root gets. It never fails and never creates the root, so the
    /// operation that needs the root still reports its failures in their
    /// documented order.
    pub(crate) fn admission_capacity_hint(&self) -> NonZeroU16 {
        self.admission_root_hint().0
    }

    /// The admission capacity of the session root as it stands, as
    /// [`Self::admission_capacity_hint`], and who set it: a worker workspace's
    /// operator, or the fixed default of a desktop root (also for a root not
    /// yet created).
    fn admission_root_hint(&self) -> (NonZeroU16, CapacityOrigin) {
        let opened = self.session_root_path().ok().and_then(|root| {
            self.open_session_store(&root, SessionRootProvisioning::ExistingOnly)
                .ok()
                .flatten()
        });
        let origin = match opened
            .as_ref()
            .map(FilesystemSessionStore::workspace_policy)
        {
            Some(Some(_)) => CapacityOrigin::OperatorSlots,
            Some(None) | None => CapacityOrigin::DesktopDefault,
        };
        let capacity = opened
            .and_then(|store| NonZeroU16::new(store.admission_capacity()))
            .or_else(|| NonZeroU16::new(DEFAULT_ADMISSION_CAPACITY))
            .unwrap_or(NonZeroU16::MIN);
        (capacity, origin)
    }

    /// The threads and admission weight of a whisper.cpp recognition taking
    /// `share` of the session root as it stands ([`recognizer_allotment`]).
    pub(crate) fn recognizer_allotment(&self, share: RecognitionShare) -> RecognizerAllotment {
        let (capacity, origin) = self.admission_root_hint();
        recognizer_allotment(
            std::thread::available_parallelism().ok(),
            capacity,
            share,
            origin,
        )
    }

    pub(crate) fn user_configuration(&self) -> Result<UserDependencyConfigStore, EngineError> {
        let store = match &self.config.user_configuration {
            UserConfigurationLocation::PlatformDefault => {
                UserDependencyConfigStore::default_location()
            }
            UserConfigurationLocation::Explicit(path) => {
                UserDependencyConfigStore::at(path.clone())
            }
        };
        Ok(store?)
    }
}

/// Resolves a caller-selected path against the process working directory.
///
/// A command-line host passes paths exactly as the user typed them, so a
/// relative path means "relative to where the command ran". Library hosts
/// should pass absolute paths, which are returned unchanged.
pub(crate) fn absolute_selection(path: &Path) -> Result<PathBuf, EngineError> {
    if path.is_absolute() {
        Ok(path.to_path_buf())
    } else {
        env::current_dir()
            .map(|working_directory| working_directory.join(path))
            .map_err(|_| EngineError::WorkingDirectoryUnavailable)
    }
}

/// A future returned by a type-erased host verifier.
type VerificationFuture<'a> = Pin<Box<dyn Future<Output = MediaToolVerification> + Send + 'a>>;

/// Object-safe form of [`MediaToolVerifier`].
///
/// The application port returns `impl Future`, which cannot sit behind `dyn`,
/// and `EnginePorts` must stay non-generic so hosts keep one engine type.
/// Every verifier implements this through the blanket implementation.
trait HostMediaToolVerifier: Send + Sync {
    fn verify_boxed(&self) -> VerificationFuture<'_>;
}

impl<Verifier: MediaToolVerifier> HostMediaToolVerifier for Verifier {
    fn verify_boxed(&self) -> VerificationFuture<'_> {
        Box::pin(self.verify())
    }
}

/// A borrowed host verifier presented through the application port again.
pub(crate) struct HostVerifier<'a>(&'a dyn HostMediaToolVerifier);

impl MediaToolVerifier for HostVerifier<'_> {
    fn verify(&self) -> impl Future<Output = MediaToolVerification> + Send {
        self.0.verify_boxed()
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use vsift_infrastructure::PROVISIONING_WAIT;

    use super::{EnginePorts, MAX_SESSION_ROOT_WAIT};

    /// Issue #144: the wait for another creator of the session root is the
    /// production five seconds unless a host changes it, and never more
    /// than the maximum, so no host can make an operation wait unboundedly.
    #[test]
    fn the_session_root_wait_is_injectable_and_bounded() {
        assert_eq!(EnginePorts::system().session_root_wait, PROVISIONING_WAIT);
        let longer = EnginePorts::system().with_session_root_wait(Duration::from_secs(30));
        assert_eq!(longer.session_root_wait, Duration::from_secs(30));
        let clamped = EnginePorts::system().with_session_root_wait(Duration::from_secs(3_600));
        assert_eq!(clamped.session_root_wait, MAX_SESSION_ROOT_WAIT);
    }

    /// #277: the wait for a busy root to let a failed open remove its own
    /// registration is five seconds unless a host changes it, and never more
    /// than a minute.
    #[test]
    fn the_failed_open_removal_wait_is_injectable_and_bounded() {
        assert_eq!(
            EnginePorts::system().failed_open_removal_wait,
            Duration::from_secs(5)
        );
        let shorter =
            EnginePorts::system().with_failed_open_removal_wait(Duration::from_millis(50));
        assert_eq!(shorter.failed_open_removal_wait, Duration::from_millis(50));
        let clamped =
            EnginePorts::system().with_failed_open_removal_wait(Duration::from_secs(3_600));
        assert_eq!(clamped.failed_open_removal_wait, Duration::from_secs(60));
    }
}
