//! Positively owned private staging for reviewed, unactivated managed artifacts.

use std::{
    collections::HashSet,
    env,
    error::Error,
    fmt, fs,
    io::{Read, Seek, SeekFrom, Write},
    path::{Component, Path, PathBuf},
};

use cap_fs_ext::{DirExt, FollowSymlinks, MetadataExt, OpenOptionsFollowExt};
use cap_std::fs::{Dir, DirBuilder, OpenOptions};
#[cfg(unix)]
use cap_std::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use sha2::{Digest, Sha256};

use crate::file_lock::HeldFileLock;
use tokio::io::AsyncWriteExt;
use vsift_application::{StageDisposal, StageRetentionReason, StagedManagedComponent};
#[cfg(test)]
use vsift_domain::MAX_MANAGED_KEY_BYTES;
use vsift_domain::{ArtifactIntegrity, ManagedComponent, is_canonical_managed_key};

use crate::{
    ArchiveInventoryBounds, ArtifactTransferError, Bzip2TarInventoryError, GzipTarInventoryError,
    ReviewedArchiveAlias, ReviewedArchiveFile, TarInventoryError, XzTarInventoryError,
    ZipInventoryError,
    archive_inventory::safe_archive_path,
    bounded_tar_inventory::safe_staging_name,
    fault_point::{
        FaultPlan, FaultPoint, ManagedFolder, ManagedStep, ManagedTrace, SharedFaultPlan,
        shared_plan_from_environment,
    },
    private_user_root::{
        PrivateRootError, open_private_root_with_creation, validate_private_root,
        validate_same_held_directory,
    },
    stage_bzip2_tar_selected_files, stage_gzip_tar_selected_files, stage_tar_selected_files,
    stage_xz_tar_selected_files, stage_zip_selected_files, transfer_verified,
    transient_rename::{
        TRANSIENT_RENAME_WAIT, is_transient_rename_refusal, rename_retrying_transient_refusals,
    },
    verified_artifact_transfer::StreamingArtifactVerifier,
};

pub(crate) const ROOT_MARKER: &str = "owner-v1";
pub(crate) const STAGE_MARKER: &str = "stage-v1";
pub(crate) const ARTIFACT: &str = "artifact.pending";
pub(crate) const PAYLOAD: &str = "payload.pending";
pub(crate) const RUNTIME: &str = "runtime.pending";
pub(crate) const SMOKE: &str = "smoke.pending";
pub(crate) const INSTALL_LOCK: &str = "install.lock";
pub(crate) const VERSIONS: &str = "versions-v1";
pub(crate) const CURRENT: &str = "current-v1";
pub(crate) const DIRECTORY_MARKER: &str = "owner-v1";
pub(crate) const VERSION_MANIFEST: &str = "version-v1";
pub(crate) const VERSION_USE_LOCK: &str = "use.lock";
pub(crate) const VERSION_REMOVING: &str = "removing-v1";

const MAX_RUNTIME_FILES: usize = 128;
const MAX_RUNTIME_BYTES: u64 = 1_073_741_824;
pub(crate) const MAX_VERSION_METADATA_BYTES: u64 = 32_768;
const ROOT_IDENTITY: &[u8] = b"VSIFT-MANAGED-ROOT-v1\n";
pub(crate) const STAGE_IDENTITY: &[u8] = b"VSIFT-MANAGED-STAGE-v1\n";
pub(crate) const VERSIONS_IDENTITY: &[u8] = b"VSIFT-MANAGED-VERSIONS-v1\n";
pub(crate) const CURRENT_IDENTITY: &[u8] = b"VSIFT-MANAGED-CURRENT-v1\n";
pub(crate) const USE_LOCK_IDENTITY: &[u8] = b"VSIFT-MANAGED-USE-LOCK-v1\n";
pub(crate) const REMOVING_IDENTITY: &[u8] = b"VSIFT-MANAGED-REMOVING-v1\n";

/// A typed failure to own, stage or discard an unactivated artifact.
#[derive(Debug)]
pub enum ManagedArtifactError {
    /// No absolute per-user storage location is available.
    Unavailable,
    /// The root, marker or staging directory is not positively owned and private.
    UnsafeStorage,
    /// A concurrent creator or installation transaction holds the managed root.
    Busy,
    /// Private storage failed to create, read, write or remove files.
    Io,
    /// Source bytes failed exact reviewed size or SHA-256 verification.
    Transfer(ArtifactTransferError),
}

/// Reviewed archive encoding and limits, without a floating decoder choice.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ReviewedPayloadArchive {
    /// Uncompressed tar stream with a reviewed expanded-stream limit.
    Tar {
        /// Highest reviewed uncompressed tar-stream byte count.
        max_tar_bytes: u64,
    },
    /// Gzip/tar with independent compressed and expanded limits.
    GzipTar {
        /// Highest reviewed gzip input byte count.
        max_compressed_bytes: u64,
        /// Highest reviewed uncompressed tar-stream byte count.
        max_tar_bytes: u64,
    },
    /// XZ/tar with independent compressed and expanded limits.
    XzTar {
        /// Highest reviewed XZ input byte count.
        max_compressed_bytes: u64,
        /// Highest reviewed uncompressed tar-stream byte count.
        max_tar_bytes: u64,
    },
    /// bzip2/tar with independent compressed and expanded limits (ADR 0032).
    Bzip2Tar {
        /// Highest reviewed bzip2 input byte count.
        max_compressed_bytes: u64,
        /// Highest reviewed uncompressed tar-stream byte count.
        max_tar_bytes: u64,
    },
    /// A zip of the exact reviewed size, read by the bounded zip reader
    /// (ADR 0032); its expanded bytes are bounded by the inventory bounds.
    Zip {
        /// The archive's exact reviewed size.
        archive_bytes: u64,
    },
}

/// Typed reason reviewed archive bytes cannot become an unactivated payload.
#[derive(Debug)]
pub enum ManagedPayloadError {
    /// The selected raw-file name or whole-artifact identity is not reviewed.
    InvalidReview,
    /// The artifact or owned private payload boundary failed.
    Storage(ManagedArtifactError),
    /// A raw regular-file copy differed from reviewed bytes or failed I/O.
    RawTransfer(ArtifactTransferError),
    /// Raw tar inventory, selection or staging failed.
    Tar(TarInventoryError),
    /// Gzip/tar inventory, selection or staging failed.
    GzipTar(GzipTarInventoryError),
    /// XZ/tar inventory, selection or staging failed.
    XzTar(XzTarInventoryError),
    /// bzip2/tar inventory, selection or staging failed.
    Bzip2Tar(Bzip2TarInventoryError),
    /// Zip inventory, selection or staging failed.
    Zip(ZipInventoryError),
}

/// One reviewed regular-file alias, flattened to a selected file's exact bytes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ReviewedRuntimeAlias<'a> {
    /// Portable flat runtime filename; never an archive-provided link target.
    pub name: &'a str,
    /// Portable flat name of a previously hash-verified selected regular file.
    pub source_selected: &'a str,
}

/// Reviewed output policy for a private, unactivated runtime copy.
#[derive(Clone, Copy, Debug)]
pub struct ReviewedRuntimeLayout<'a> {
    /// Exact upper byte budget for all selected and alias copies.
    pub max_bytes: u64,
    /// Only aliases separately approved for the eventual runtime layout.
    pub aliases: &'a [ReviewedRuntimeAlias<'a>],
    /// Selected regular files to grant private owner execution on Unix.
    pub executables: &'a [&'a str],
}

/// Typed reason a reviewed runtime layout cannot be prepared.
#[derive(Debug)]
pub enum ManagedRuntimeLayoutError {
    /// The trusted layout is invalid, colliding or exceeds its byte budget.
    InvalidReview,
    /// The owned directory or selected source could not be trusted or written.
    Storage(ManagedArtifactError),
    /// A source copy differed from its selected-file digest or size.
    Transfer(ArtifactTransferError),
}

/// Typed reason a prepared runtime cannot be published and selected.
#[derive(Debug)]
pub enum ManagedRuntimePublicationError {
    /// A component or version key is not a bounded canonical storage key.
    InvalidIdentity,
    /// The managed storage boundary is unavailable, unsafe or failed I/O.
    Storage(ManagedArtifactError),
    /// The requested immutable identity already names different reviewed bytes.
    VersionConflict,
}

/// Outcome of a requested managed-version removal.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ManagedVersionRemovalOutcome {
    /// The managed version is absent after removal or an idempotent retry.
    Removed,
    /// The version remains the component's selected version.
    Selected,
    /// A live published-runtime capability holds the version for use.
    InUse,
}

impl fmt::Display for ManagedRuntimePublicationError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::InvalidIdentity => "managed runtime identity is invalid",
            Self::Storage(_) => "managed runtime publication storage failed",
            Self::VersionConflict => "managed runtime identity already names different bytes",
        })
    }
}

impl Error for ManagedRuntimePublicationError {}

/// Canonical provider-neutral identity for one immutable managed runtime.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ManagedRuntimeIdentity {
    component: String,
    version: String,
}

impl ManagedRuntimeIdentity {
    /// Validates bounded lowercase ASCII keys used only beneath the managed root.
    ///
    /// # Errors
    ///
    /// Rejects empty, oversized, noncanonical or path-like keys.
    pub fn new(
        component: impl Into<String>,
        version: impl Into<String>,
    ) -> Result<Self, ManagedRuntimePublicationError> {
        let component = component.into();
        let version = version.into();
        if !canonical_managed_key(&component) || !canonical_managed_key(&version) {
            return Err(ManagedRuntimePublicationError::InvalidIdentity);
        }
        Ok(Self { component, version })
    }

    /// Stable component key selected by reviewed application policy.
    #[must_use]
    pub fn component(&self) -> &str {
        &self.component
    }

    /// Stable version key selected by reviewed application policy.
    #[must_use]
    pub fn version(&self) -> &str {
        &self.version
    }

    pub(crate) fn version_directory_name(&self) -> String {
        format!("{}--{}", self.component, self.version)
    }

    pub(crate) fn current_name(&self) -> String {
        format!("{}.current", self.component)
    }

    pub(crate) fn pending_name(&self) -> String {
        format!("{}.pending", self.component)
    }
}

impl fmt::Display for ManagedRuntimeLayoutError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::InvalidReview => "reviewed runtime layout is invalid",
            Self::Storage(_) => "private runtime layout storage failed",
            Self::Transfer(_) => "selected runtime copy failed verification or I/O",
        })
    }
}

impl Error for ManagedRuntimeLayoutError {}

impl fmt::Display for ManagedPayloadError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::InvalidReview => "reviewed raw managed payload is invalid",
            Self::Storage(_) => "private managed payload boundary failed",
            Self::RawTransfer(_) => "reviewed raw managed payload copy failed",
            Self::Tar(_) => "reviewed tar payload could not be staged",
            Self::GzipTar(_) => "reviewed gzip/tar payload could not be staged",
            Self::XzTar(_) => "reviewed XZ/tar payload could not be staged",
            Self::Bzip2Tar(_) => "reviewed bzip2/tar payload could not be staged",
            Self::Zip(_) => "reviewed zip payload could not be staged",
        })
    }
}

impl Error for ManagedPayloadError {}

impl fmt::Display for ManagedArtifactError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Unavailable => "per-user managed storage location is unavailable",
            Self::UnsafeStorage => "managed staging storage is not positively owned and private",
            Self::Busy => "managed root or installation transaction is busy",
            Self::Io => "managed staging I/O failed",
            Self::Transfer(_) => "managed artifact differs from reviewed bytes",
        })
    }
}

impl Error for ManagedArtifactError {}

/// The private per-user managed root: owned staging, immutable published
/// versions and the pointer that selects one version per component.
#[derive(Clone, Debug)]
pub struct ManagedArtifactStore {
    root_path: PathBuf,
    /// Development builds only: a stage write fails once this many bytes
    /// are written, as a full disk would (the D-03 disk-full case).
    #[cfg(any(test, feature = "install-test-hooks"))]
    stage_write_limit: Option<u64>,
    /// The managed fault points this handle, its clones and its stages
    /// share (P13 PR 7); empty unless a development build selected one.
    faults: SharedFaultPlan,
}

/// Exclusive root-wide authority for one managed installation transaction.
///
/// Dropping the guard releases the OS lock. It grants serialization only; it
/// does not represent plan acceptance, compatibility success or install authority.
#[derive(Debug)]
pub struct ManagedInstallGuard {
    _lock: HeldFileLock,
    pub(crate) root: Dir,
    pub(crate) root_path: PathBuf,
}

impl ManagedArtifactStore {
    /// Finds the platform's per-user managed-data location.
    ///
    /// # Errors
    ///
    /// Returns `Unavailable` when the host cannot identify an absolute per-user base.
    pub fn default_location() -> Result<Self, ManagedArtifactError> {
        #[cfg(windows)]
        let base = env::var_os("LOCALAPPDATA").map(PathBuf::from);
        #[cfg(target_os = "macos")]
        let base = env::var_os("HOME")
            .map(PathBuf::from)
            .map(|home| home.join("Library/Application Support"));
        #[cfg(all(unix, not(target_os = "macos")))]
        let base = env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .or_else(|| env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share")));
        let base = base.ok_or(ManagedArtifactError::Unavailable)?;
        Self::at(base.join("vsift/managed-v1"))
    }

    /// Selects an absolute root supplied by a trusted host or isolated test.
    ///
    /// # Errors
    ///
    /// Rejects relative, parent-traversing, root and network paths.
    pub fn at(root_path: PathBuf) -> Result<Self, ManagedArtifactError> {
        if !root_path.is_absolute()
            || root_path.file_name().is_none()
            || root_path
                .components()
                .any(|part| part == Component::ParentDir)
        {
            return Err(ManagedArtifactError::Unavailable);
        }
        #[cfg(windows)]
        if matches!(
            root_path.components().next(),
            Some(Component::Prefix(prefix))
                if !matches!(prefix.kind(), std::path::Prefix::Disk(_) | std::path::Prefix::VerbatimDisk(_))
        ) {
            return Err(ManagedArtifactError::Unavailable);
        }
        Ok(Self {
            root_path,
            #[cfg(any(test, feature = "install-test-hooks"))]
            stage_write_limit: None,
            faults: shared_plan_from_environment(),
        })
    }

    /// The absolute root this store manages.
    #[must_use]
    pub fn root_path(&self) -> &Path {
        &self.root_path
    }

    /// The fault plan this handle shares with its clones and stages.
    pub(crate) fn faults(&self) -> &FaultPlan {
        &self.faults
    }

    /// Makes every streamed stage write fail with an I/O error once `bytes`
    /// have been written, as a full disk would.
    ///
    /// Development builds only (`install-test-hooks`): the D-03 disk-full
    /// test uses it to prove that a failed stage leaves the selected version
    /// untouched.
    #[cfg(any(test, feature = "install-test-hooks"))]
    #[must_use]
    pub const fn with_stage_write_failure_after(mut self, bytes: u64) -> Self {
        self.stage_write_limit = Some(bytes);
        self
    }

    /// Tries to serialize one managed installation transaction for this root.
    ///
    /// The lock file lives inside the positively owned private root and must be
    /// a single-link regular file with private Unix permissions. The operation
    /// never waits or retries, so headless callers receive a typed `Busy` result.
    ///
    /// # Errors
    ///
    /// Returns `Busy` when another process holds the installation lock, and
    /// rejects linked, replaced or incorrectly permissioned lock files.
    pub fn try_install_guard(&self) -> Result<ManagedInstallGuard, ManagedArtifactError> {
        let root = self.open_root()?;
        self.install_guard_in(root)
    }

    /// Like [`Self::try_install_guard`], but never creates the managed root:
    /// `None` when this user has none, so a lifecycle command on a machine
    /// where nothing was ever installed changes nothing.
    ///
    /// # Errors
    ///
    /// As [`Self::try_install_guard`].
    pub fn try_existing_install_guard(
        &self,
    ) -> Result<Option<ManagedInstallGuard>, ManagedArtifactError> {
        match self.open_existing_root()? {
            Some(root) => self.install_guard_in(root).map(Some),
            None => Ok(None),
        }
    }

    fn install_guard_in(&self, root: Dir) -> Result<ManagedInstallGuard, ManagedArtifactError> {
        let mut options = OpenOptions::new();
        options
            .read(true)
            .write(true)
            .create(true)
            .follow(FollowSymlinks::No);
        #[cfg(unix)]
        options.mode(0o600);
        let lock = root
            .open_with(INSTALL_LOCK, &options)
            .map_err(|_| ManagedArtifactError::UnsafeStorage)?;
        let metadata = lock.metadata().map_err(|_| ManagedArtifactError::Io)?;
        if !metadata.is_file() || metadata.nlink() != 1 {
            return Err(ManagedArtifactError::UnsafeStorage);
        }
        #[cfg(unix)]
        if metadata.permissions().mode() & 0o777 != 0o600 {
            return Err(ManagedArtifactError::UnsafeStorage);
        }
        let lock = HeldFileLock::try_exclusive(lock.into_std()).map_err(|error| match error {
            fs::TryLockError::WouldBlock => ManagedArtifactError::Busy,
            fs::TryLockError::Error(_) => ManagedArtifactError::Io,
        })?;
        Ok(ManagedInstallGuard {
            _lock: lock,
            root,
            root_path: self.root_path.clone(),
        })
    }

    /// Opens the immutable runtime currently selected for a component.
    ///
    /// # Errors
    ///
    /// Rejects an invalid component key, corrupt pointer, changed manifest or
    /// unsafe published directory. Returns `None` when no version is selected.
    pub fn open_selected_runtime(
        &self,
        component: &str,
    ) -> Result<Option<PublishedManagedRuntime>, ManagedRuntimePublicationError> {
        if !canonical_managed_key(component) {
            return Err(ManagedRuntimePublicationError::InvalidIdentity);
        }
        let Some(root) = self
            .open_existing_root()
            .map_err(ManagedRuntimePublicationError::Storage)?
        else {
            return Ok(None);
        };
        // No selection folder, or one whose creation a killed install left
        // unfinished, selects nothing: the first publication creates
        // `versions-v1` before `current-v1` (P13 PR 7).
        let Some(current) =
            open_readable_managed_directory(&root, &self.root_path, CURRENT, CURRENT_IDENTITY)
                .map_err(ManagedRuntimePublicationError::Storage)?
        else {
            return Ok(None);
        };
        let current_name = format!("{component}.current");
        if !current
            .try_exists(&current_name)
            .map_err(|_| ManagedRuntimePublicationError::Storage(ManagedArtifactError::Io))?
        {
            return Ok(None);
        }
        // A pointer names a published version, so its folder must exist.
        let versions =
            open_readable_managed_directory(&root, &self.root_path, VERSIONS, VERSIONS_IDENTITY)
                .map_err(ManagedRuntimePublicationError::Storage)?
                .ok_or(ManagedRuntimePublicationError::Storage(
                    ManagedArtifactError::UnsafeStorage,
                ))?;
        let pointer = read_current_pointer(&current, &current_name)?;
        if pointer.identity.component() != component {
            return Err(ManagedRuntimePublicationError::Storage(
                ManagedArtifactError::UnsafeStorage,
            ));
        }
        open_published_runtime_from_manifest(
            &self.root_path,
            &versions,
            pointer.identity,
            Some(&pointer.manifest_sha256),
        )
        .map(Some)
    }

    /// Whether a version of `component` is selected, whichever it is and whether
    /// or not it still verifies: nothing is hashed, changed or created.
    ///
    /// # Errors
    ///
    /// The root or its selection folder cannot be proved private and `VSift`'s
    /// own, or cannot be read. A user with no managed root selects nothing.
    pub fn selects(&self, component: ManagedComponent) -> Result<bool, ManagedArtifactError> {
        let Some(root) = self.open_existing_root()? else {
            return Ok(false);
        };
        let Some(current) =
            open_readable_managed_directory(&root, &self.root_path, CURRENT, CURRENT_IDENTITY)?
        else {
            return Ok(false);
        };
        current
            .try_exists(format!("{}.current", component.identifier()))
            .map_err(|_| ManagedArtifactError::Io)
    }

    /// Opens one immutable published runtime without changing selection.
    ///
    /// # Errors
    ///
    /// Rejects a missing, corrupt, changed or unsafe version directory.
    pub fn open_published_runtime(
        &self,
        identity: &ManagedRuntimeIdentity,
    ) -> Result<PublishedManagedRuntime, ManagedRuntimePublicationError> {
        let root = self
            .open_existing_root()
            .map_err(ManagedRuntimePublicationError::Storage)?
            .ok_or(ManagedRuntimePublicationError::Storage(
                ManagedArtifactError::UnsafeStorage,
            ))?;
        let versions = open_managed_directory(&root, &self.root_path, VERSIONS, VERSIONS_IDENTITY)
            .map_err(ManagedRuntimePublicationError::Storage)?;
        open_published_runtime_from_manifest(&self.root_path, &versions, identity.clone(), None)
    }

    /// Atomically selects an already published immutable version for rollback.
    ///
    /// # Errors
    ///
    /// Requires the installation guard for this root and rejects a missing,
    /// removing, changed or unsafe published version.
    pub fn select_published_runtime(
        &self,
        guard: &ManagedInstallGuard,
        identity: &ManagedRuntimeIdentity,
    ) -> Result<PublishedManagedRuntime, ManagedRuntimePublicationError> {
        self.select_verified_runtime(guard, identity, None)
    }

    /// Atomically selects an already published immutable version after
    /// verifying it: its manifest must exist and parse, every file must
    /// match it by size, SHA-256 and mode, and, when
    /// `expected_manifest_sha256` is given (a rollback to the version the
    /// selection pointer recorded as previous), the manifest must be exactly
    /// the one recorded.
    ///
    /// The selection pointer is replaced by one atomic rename, and the
    /// version selected before becomes the new pointer's previous version,
    /// so a rollback can always return. Nothing else changes.
    ///
    /// # Errors
    ///
    /// Requires the installation guard for this root and rejects a missing,
    /// removing, changed, unverified or unsafe published version; the
    /// selection is then unchanged.
    pub fn select_verified_runtime(
        &self,
        guard: &ManagedInstallGuard,
        identity: &ManagedRuntimeIdentity,
        expected_manifest_sha256: Option<&str>,
    ) -> Result<PublishedManagedRuntime, ManagedRuntimePublicationError> {
        self.select_verified_runtime_at_boundary(guard, identity, expected_manifest_sha256, None)
    }

    pub(crate) fn select_verified_runtime_at_boundary(
        &self,
        guard: &ManagedInstallGuard,
        identity: &ManagedRuntimeIdentity,
        expected_manifest_sha256: Option<&str>,
        fault: Option<ManagedPublicationBoundary>,
    ) -> Result<PublishedManagedRuntime, ManagedRuntimePublicationError> {
        let root = self
            .open_existing_root()
            .map_err(ManagedRuntimePublicationError::Storage)?
            .ok_or(ManagedRuntimePublicationError::Storage(
                ManagedArtifactError::UnsafeStorage,
            ))?;
        validate_install_guard(guard, &root, &self.root_path)?;
        let versions = open_managed_directory(&root, &self.root_path, VERSIONS, VERSIONS_IDENTITY)
            .map_err(ManagedRuntimePublicationError::Storage)?;
        let published = open_published_runtime_from_manifest(
            &self.root_path,
            &versions,
            identity.clone(),
            expected_manifest_sha256,
        )?;
        let manifest = read_private_regular_file(
            &published.directory,
            VERSION_MANIFEST,
            MAX_VERSION_METADATA_BYTES,
        )
        .map_err(ManagedRuntimePublicationError::Storage)?;
        // Under the guard a selection may create the selection folder, or
        // finish one a killed first install left without its marker.
        let current = open_or_create_managed_directory(
            &root,
            &self.root_path,
            CURRENT,
            CURRENT_IDENTITY,
            &self.faults,
        )
        .map_err(ManagedRuntimePublicationError::Storage)?;
        write_current_pointer(&current, identity, &manifest, fault, &self.faults)?;
        Ok(published)
    }

    /// Removes one unselected managed version when no live capability uses it.
    ///
    /// A tombstone written while holding the exclusive use lock prevents a new
    /// opener from racing deletion. Only the manifest's exact managed files are
    /// removed; unexpected content fails closed.
    ///
    /// # Errors
    ///
    /// Requires the installation guard for this root and rejects corrupt,
    /// linked or otherwise unsafe managed storage.
    pub fn remove_published_runtime(
        &self,
        guard: &ManagedInstallGuard,
        identity: &ManagedRuntimeIdentity,
    ) -> Result<ManagedVersionRemovalOutcome, ManagedRuntimePublicationError> {
        self.remove_published_runtime_at_boundary(guard, identity, None)
    }

    pub(crate) fn remove_published_runtime_at_boundary(
        &self,
        guard: &ManagedInstallGuard,
        identity: &ManagedRuntimeIdentity,
        fault: Option<ManagedRemovalBoundary>,
    ) -> Result<ManagedVersionRemovalOutcome, ManagedRuntimePublicationError> {
        let root = self
            .open_existing_root()
            .map_err(ManagedRuntimePublicationError::Storage)?
            .ok_or(ManagedRuntimePublicationError::Storage(
                ManagedArtifactError::UnsafeStorage,
            ))?;
        validate_install_guard(guard, &root, &self.root_path)?;
        let versions = open_managed_directory(&root, &self.root_path, VERSIONS, VERSIONS_IDENTITY)
            .map_err(ManagedRuntimePublicationError::Storage)?;
        // No selection folder (or an unfinished one) selects nothing.
        let current =
            open_readable_managed_directory(&root, &self.root_path, CURRENT, CURRENT_IDENTITY)
                .map_err(ManagedRuntimePublicationError::Storage)?;
        let current_name = identity.current_name();
        if let Some(current) = &current
            && current
                .try_exists(&current_name)
                .map_err(|_| ManagedRuntimePublicationError::Storage(ManagedArtifactError::Io))?
            && read_current_pointer(current, &current_name)?.identity == *identity
        {
            return Ok(ManagedVersionRemovalOutcome::Selected);
        }

        let version_name = identity.version_directory_name();
        match versions.symlink_metadata(&version_name) {
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(ManagedVersionRemovalOutcome::Removed);
            }
            Err(_) => {
                return Err(ManagedRuntimePublicationError::Storage(
                    ManagedArtifactError::Io,
                ));
            }
        }
        let directory = versions.open_dir_nofollow(&version_name).map_err(|_| {
            ManagedRuntimePublicationError::Storage(ManagedArtifactError::UnsafeStorage)
        })?;
        validate_private_root(
            &self.root_path.join(VERSIONS).join(&version_name),
            &directory,
        )
        .map_err(map_private_error)
        .map_err(ManagedRuntimePublicationError::Storage)?;
        if finish_manifestless_removal(&directory, &self.faults)
            .map_err(ManagedRuntimePublicationError::Storage)?
        {
            drop(directory);
            return remove_version_folder(&versions, &version_name, &self.faults);
        }
        let manifest =
            read_private_regular_file(&directory, VERSION_MANIFEST, MAX_VERSION_METADATA_BYTES)
                .map_err(ManagedRuntimePublicationError::Storage)?;
        let (observed_identity, files) = parse_version_manifest(&manifest)?;
        if observed_identity != *identity {
            return Err(ManagedRuntimePublicationError::Storage(
                ManagedArtifactError::UnsafeStorage,
            ));
        }
        let removing = directory
            .try_exists(VERSION_REMOVING)
            .map_err(|_| ManagedRuntimePublicationError::Storage(ManagedArtifactError::Io))?;
        if removing {
            finish_partial_tombstone(&directory, &self.faults)?;
        }
        // Ownership, not integrity: every entry must be a name the manifest
        // or the version's metadata gives, a single-link regular file. A
        // file whose bytes or mode changed is still VSift's own file in its
        // private version folder, so a corrupted version can be removed
        // (P13 PR 6); a link, a folder or an unknown name still stops it.
        validate_version_contents(&directory, &files, removing, ContentCheck::Ownership)
            .map_err(ManagedRuntimePublicationError::Storage)?;
        let use_lock = match try_exclusive_version_use(&directory, removing)? {
            ExclusiveVersionUse::Acquired(lock) => lock,
            ExclusiveVersionUse::InUse => return Ok(ManagedVersionRemovalOutcome::InUse),
        };
        if removing {
            check_marker(&directory, VERSION_REMOVING, REMOVING_IDENTITY)
                .map_err(ManagedRuntimePublicationError::Storage)?;
        } else {
            write_tombstone(&directory, &self.faults)?;
        }
        drop(use_lock);
        validate_version_contents(&directory, &files, true, ContentCheck::Ownership)
            .map_err(ManagedRuntimePublicationError::Storage)?;
        remove_managed_version_files(&directory, &files, fault, &self.faults)
            .map_err(ManagedRuntimePublicationError::Storage)?;
        drop(directory);
        remove_version_folder(&versions, &version_name, &self.faults)
    }

    /// Imports exact reviewed bytes into a new, private, unactivated directory.
    ///
    /// The caller must supply integrity from reviewed source, not a URL, response,
    /// media file or user-entered digest. On transfer failure, the owned artifact
    /// and staging directory are removed; an unexpected entry is left untouched.
    ///
    /// # Errors
    ///
    /// Returns typed ownership, I/O, short/excess source or digest failures.
    pub fn import_verified<Source: Read>(
        &self,
        source: Source,
        integrity: ArtifactIntegrity,
    ) -> Result<StagedManagedArtifact, ManagedArtifactError> {
        let staged = self.create_stage(integrity)?;
        let result = staged
            .stage
            .open_with(ARTIFACT, &artifact_write_options())
            .map_err(|_| ManagedArtifactError::Io)
            .and_then(|mut file| {
                transfer_verified(source, &mut file, integrity)
                    .map_err(ManagedArtifactError::Transfer)?;
                file.sync_all().map_err(|_| ManagedArtifactError::Io)
            });
        if let Err(error) = result {
            staged.discard()?;
            return Err(error);
        }
        self.faults.reach(FaultPoint::ManagedArtifactWritten);
        Ok(staged)
    }

    pub(crate) fn begin_stream(
        &self,
        integrity: ArtifactIntegrity,
    ) -> Result<StreamingManagedArtifact, ManagedArtifactError> {
        let staged = self.create_stage(integrity)?;
        let Ok(file) = staged.stage.open_with(ARTIFACT, &artifact_write_options()) else {
            staged.discard()?;
            return Err(ManagedArtifactError::Io);
        };
        Ok(StreamingManagedArtifact {
            staged,
            file: tokio::fs::File::from_std(file.into_std()),
            verifier: StreamingArtifactVerifier::new(integrity),
            written: 0,
            #[cfg(any(test, feature = "install-test-hooks"))]
            write_limit: self.stage_write_limit,
        })
    }

    fn create_stage(
        &self,
        integrity: ArtifactIntegrity,
    ) -> Result<StagedManagedArtifact, ManagedArtifactError> {
        let root = self.open_root()?;
        let mut random = [0_u8; 16];
        getrandom::fill(&mut random).map_err(|_| ManagedArtifactError::Io)?;
        let stage_name = format!("stage-{}", hex(&random));
        #[allow(unused_mut, reason = "Unix configures the creation mode")]
        let mut builder = DirBuilder::new();
        #[cfg(unix)]
        builder.mode(0o700);
        root.create_dir_with(Path::new(&stage_name), &builder)
            .map_err(|_| ManagedArtifactError::Io)?;
        self.faults.reach(FaultPoint::ManagedDirectoryCreated);
        let stage = root
            .open_dir_nofollow(&stage_name)
            .map_err(|_| ManagedArtifactError::Io)?;
        if let Err(error) = validate_private_root(&self.root_path.join(&stage_name), &stage) {
            drop(stage);
            root.remove_dir(&stage_name)
                .map_err(|_| ManagedArtifactError::Io)?;
            return Err(map_private_error(error));
        }
        if let Err(error) = write_marker(&stage, STAGE_MARKER, STAGE_IDENTITY, &self.faults) {
            drop(stage);
            // A stage with a partial marker is left for the stale-stage
            // sweep, which recognises exactly that shape.
            return Err(error);
        }
        let stage_path = self.root_path.join(&stage_name);
        let staged = StagedManagedArtifact {
            root,
            stage,
            stage_name,
            stage_path,
            integrity,
            faults: SharedFaultPlan::clone(&self.faults),
        };
        Ok(staged)
    }

    /// Takes the download an earlier run kept for `integrity` (ADR 0036
    /// section 4), verified again: `None` when none is kept, or when the
    /// kept file no longer matches its reviewed size and SHA-256 (it is then
    /// discarded, and the caller downloads it again).
    ///
    /// The kept folder is renamed to a fresh stage name first, so from then
    /// on it is an ordinary stage: used and removed by this run, or found
    /// and removed by the next run's stale-stage sweep if this one is
    /// killed. The bytes are read in full against the review before the
    /// stage is handed out; nothing is extracted or run from it before.
    #[must_use]
    pub fn take_kept_download(
        &self,
        guard: &ManagedInstallGuard,
        integrity: ArtifactIntegrity,
    ) -> Option<StagedManagedArtifact> {
        let root = self.open_root().ok()?;
        validate_install_guard(guard, &root, &self.root_path).ok()?;
        let kept_name = kept_download_name(integrity);
        match root.symlink_metadata(&kept_name) {
            Ok(metadata) if metadata.is_dir() && !metadata.file_type().is_symlink() => {}
            _ => return None,
        }
        let mut random = [0_u8; 16];
        getrandom::fill(&mut random).ok()?;
        let stage_name = format!("stage-{}", hex(&random));
        rename_retrying_transient_refusals(
            TRANSIENT_RENAME_WAIT,
            is_transient_rename_refusal,
            || root.rename(&kept_name, &root, &stage_name),
        )
        .ok()?;
        flush_directory(&root, ManagedFolder::Root, &self.faults).ok()?;
        let stage = root.open_dir_nofollow(&stage_name).ok()?;
        let stage_path = self.root_path.join(&stage_name);
        validate_private_root(&stage_path, &stage).ok()?;
        check_marker(&stage, STAGE_MARKER, STAGE_IDENTITY).ok()?;
        let staged = StagedManagedArtifact {
            root,
            stage,
            stage_name,
            stage_path,
            integrity,
            faults: SharedFaultPlan::clone(&self.faults),
        };
        if staged.only_artifact().is_err() || staged.open_artifact().is_err() {
            let _disposal = staged.dispose();
            return None;
        }
        Some(staged)
    }

    fn open_root(&self) -> Result<Dir, ManagedArtifactError> {
        let (root, created) = open_private_root_with_creation(&self.root_path, true)
            .map_err(map_private_error)?
            .ok_or(ManagedArtifactError::Unavailable)?;
        if created {
            self.faults.reach(FaultPoint::ManagedDirectoryCreated);
            self.faults
                .trace(ManagedTrace::Step(ManagedStep::RootCreated));
            self.flush_root_ancestors()?;
            write_marker(&root, ROOT_MARKER, ROOT_IDENTITY, &self.faults)?;
            flush_directory(&root, ManagedFolder::Root, &self.faults)?;
        } else if check_marker(&root, ROOT_MARKER, ROOT_IDENTITY).is_err() {
            // A first install killed after creating the private root and
            // before its marker was complete left the root empty, or holding
            // only the start of the marker (P13 PR 7). Nothing else creates
            // that shape, so it is finished; any other content stays unowned.
            if !interrupted_creation(&root, ROOT_MARKER, ROOT_IDENTITY)? {
                return Err(ManagedArtifactError::UnsafeStorage);
            }
            finish_interrupted_creation(&root, ROOT_MARKER, ROOT_IDENTITY, &self.faults)?;
            self.flush_root_ancestors()?;
            flush_directory(&root, ManagedFolder::Root, &self.faults)?;
        }
        Ok(root)
    }

    /// Flushes the folder that holds the managed root and the one above it,
    /// the folders a first install creates (`vsift/` and, on a new account,
    /// the data folder), so the new root's entry survives a power loss.
    fn flush_root_ancestors(&self) -> Result<(), ManagedArtifactError> {
        for ancestor in self.root_path.ancestors().skip(1).take(2) {
            let Ok(parent) = Dir::open_ambient_dir(ancestor, cap_std::ambient_authority()) else {
                continue;
            };
            flush_directory(&parent, ManagedFolder::Parent, &self.faults)?;
        }
        Ok(())
    }

    /// The managed root when this user has one; `None` when there is none,
    /// or only a root whose creation was interrupted before its marker was
    /// complete, which holds nothing yet.
    pub(crate) fn open_existing_root(&self) -> Result<Option<Dir>, ManagedArtifactError> {
        let Some((root, created)) =
            open_private_root_with_creation(&self.root_path, false).map_err(map_private_error)?
        else {
            return Ok(None);
        };
        if created {
            return Err(ManagedArtifactError::UnsafeStorage);
        }
        if let Err(error) = check_marker(&root, ROOT_MARKER, ROOT_IDENTITY) {
            return if interrupted_creation(&root, ROOT_MARKER, ROOT_IDENTITY)? {
                Ok(None)
            } else {
                Err(error)
            };
        }
        Ok(Some(root))
    }
}

pub(crate) struct StreamingManagedArtifact {
    staged: StagedManagedArtifact,
    file: tokio::fs::File,
    verifier: StreamingArtifactVerifier,
    written: u64,
    #[cfg(any(test, feature = "install-test-hooks"))]
    write_limit: Option<u64>,
}

impl StreamingManagedArtifact {
    pub(crate) async fn append(&mut self, chunk: &[u8]) -> Result<(), ManagedArtifactError> {
        self.verifier
            .accept(chunk)
            .map_err(ManagedArtifactError::Transfer)?;
        let written = self.written.saturating_add(chunk.len() as u64);
        #[cfg(any(test, feature = "install-test-hooks"))]
        if self.write_limit.is_some_and(|limit| written > limit) {
            return Err(ManagedArtifactError::Io);
        }
        self.file
            .write_all(chunk)
            .await
            .map_err(|_| ManagedArtifactError::Io)?;
        let first = self.written == 0 && written > 0;
        self.written = written;
        if first {
            // The kill of an interrupted download: the bytes so far are
            // handed to the kernel before the process stops.
            self.file
                .flush()
                .await
                .map_err(|_| ManagedArtifactError::Io)?;
            self.staged.faults.reach(FaultPoint::ManagedArtifactPartial);
        }
        Ok(())
    }

    pub(crate) async fn finish(&mut self) -> Result<(), ManagedArtifactError> {
        self.verifier
            .finish()
            .map_err(ManagedArtifactError::Transfer)?;
        self.file
            .sync_all()
            .await
            .map_err(|_| ManagedArtifactError::Io)?;
        self.staged.faults.reach(FaultPoint::ManagedArtifactWritten);
        Ok(())
    }

    pub(crate) fn complete(self) -> StagedManagedArtifact {
        drop(self.file);
        self.staged
    }

    pub(crate) fn abort(self) -> Result<(), ManagedArtifactError> {
        drop(self.file);
        self.staged.discard()
    }
}

fn artifact_write_options() -> OpenOptions {
    let mut options = OpenOptions::new();
    options
        .write(true)
        .create_new(true)
        .follow(FollowSymlinks::No);
    #[cfg(unix)]
    options.mode(0o600);
    options
}

/// Verified artifact bytes awaiting further archive checks and smoke tests.
pub struct StagedManagedArtifact {
    root: Dir,
    stage: Dir,
    stage_name: String,
    stage_path: PathBuf,
    integrity: ArtifactIntegrity,
    /// The fault plan of the store handle that created this stage.
    faults: SharedFaultPlan,
}

impl StagedManagedArtifact {
    /// Reviewed whole-artifact integrity supplied when this owned stage was made.
    #[must_use]
    pub const fn integrity(&self) -> ArtifactIntegrity {
        self.integrity
    }

    /// Rechecks exact bytes and opens the candidate without following links.
    ///
    /// # Errors
    ///
    /// Refuses a missing, replaced or linked artifact.
    pub fn open_artifact(&self) -> Result<fs::File, ManagedArtifactError> {
        check_marker(&self.root, ROOT_MARKER, ROOT_IDENTITY)?;
        check_marker(&self.stage, STAGE_MARKER, STAGE_IDENTITY)?;
        self.validate_stage_at_name()?;
        let mut options = OpenOptions::new();
        options.read(true).follow(FollowSymlinks::No);
        let file = self
            .stage
            .open_with(ARTIFACT, &options)
            .map_err(|_| ManagedArtifactError::UnsafeStorage)?;
        let metadata = file.metadata().map_err(|_| ManagedArtifactError::Io)?;
        if !metadata.is_file() || metadata.nlink() != 1 {
            return Err(ManagedArtifactError::UnsafeStorage);
        }
        let mut file = file.into_std();
        transfer_verified(&mut file, std::io::sink(), self.integrity)
            .map_err(ManagedArtifactError::Transfer)?;
        file.seek(SeekFrom::Start(0))
            .map_err(|_| ManagedArtifactError::Io)?;
        Ok(file)
    }

    /// Copies one exact verified raw artifact into a fresh private payload.
    ///
    /// The model remains unactivated. A failed copy removes only the reviewed
    /// newly created file; unexpected or substituted entries stop cleanup.
    ///
    /// # Errors
    ///
    /// Rejects an unsafe filename, different integrity, changed source bytes
    /// or a private-storage failure.
    pub fn stage_reviewed_raw_file(
        &self,
        name: &str,
        integrity: ArtifactIntegrity,
    ) -> Result<StagedManagedPayload<'_>, ManagedPayloadError> {
        if !portable_runtime_name(name) || integrity != self.integrity {
            return Err(ManagedPayloadError::InvalidReview);
        }
        let mut source = self.open_artifact().map_err(ManagedPayloadError::Storage)?;
        let payload = self
            .create_payload_directory()
            .map_err(ManagedPayloadError::Storage)?;
        let result = (|| {
            let mut output = payload
                .open_with(name, &artifact_write_options())
                .map_err(|_| ManagedPayloadError::Storage(ManagedArtifactError::UnsafeStorage))?;
            transfer_verified(&mut source, &mut output, integrity)
                .map_err(ManagedPayloadError::RawTransfer)?;
            output
                .sync_all()
                .map_err(|_| ManagedPayloadError::Storage(ManagedArtifactError::Io))
        })();
        let selected = StagedManagedPayload {
            artifact: self,
            payload,
            selected: vec![SelectedPayloadFile {
                name: name.to_owned(),
                integrity,
            }],
        };
        if let Err(error) = result {
            selected.discard().map_err(ManagedPayloadError::Storage)?;
            return Err(error);
        }
        self.faults.reach(FaultPoint::ManagedPayloadStaged);
        Ok(selected)
    }

    /// Stages an exact reviewed selection beneath this owned unactivated artifact.
    ///
    /// The archive reader receives a newly created empty private payload directory.
    /// It ignores archive links and modes, while this boundary retains the original
    /// artifact for a later whole-byte recheck. A failed archive read leaves no
    /// selected files; an unexpected payload entry blocks directory cleanup.
    ///
    /// # Errors
    ///
    /// Returns typed storage, decoder, inventory, selection or digest failures.
    pub fn stage_reviewed_payload(
        &self,
        archive: ReviewedPayloadArchive,
        bounds: ArchiveInventoryBounds,
        reviewed_aliases: &[ReviewedArchiveAlias<'_>],
        selected_files: &[ReviewedArchiveFile<'_>],
    ) -> Result<StagedManagedPayload<'_>, ManagedPayloadError> {
        let artifact = self.open_artifact().map_err(ManagedPayloadError::Storage)?;
        let payload = self
            .create_payload_directory()
            .map_err(ManagedPayloadError::Storage)?;
        let result = match archive {
            ReviewedPayloadArchive::Tar { max_tar_bytes } => stage_tar_selected_files(
                artifact,
                max_tar_bytes,
                bounds,
                reviewed_aliases,
                selected_files,
                &payload,
            )
            .map_err(ManagedPayloadError::Tar),
            ReviewedPayloadArchive::GzipTar {
                max_compressed_bytes,
                max_tar_bytes,
            } => stage_gzip_tar_selected_files(
                artifact,
                max_compressed_bytes,
                max_tar_bytes,
                bounds,
                reviewed_aliases,
                selected_files,
                &payload,
            )
            .map_err(ManagedPayloadError::GzipTar),
            ReviewedPayloadArchive::XzTar {
                max_compressed_bytes,
                max_tar_bytes,
            } => stage_xz_tar_selected_files(
                artifact,
                max_compressed_bytes,
                max_tar_bytes,
                bounds,
                reviewed_aliases,
                selected_files,
                &payload,
            )
            .map_err(ManagedPayloadError::XzTar),
            ReviewedPayloadArchive::Bzip2Tar {
                max_compressed_bytes,
                max_tar_bytes,
            } => stage_bzip2_tar_selected_files(
                artifact,
                max_compressed_bytes,
                max_tar_bytes,
                bounds,
                reviewed_aliases,
                selected_files,
                &payload,
            )
            .map_err(ManagedPayloadError::Bzip2Tar),
            ReviewedPayloadArchive::Zip { archive_bytes } if reviewed_aliases.is_empty() => {
                stage_zip_selected_files(artifact, archive_bytes, bounds, selected_files, &payload)
                    .map_err(ManagedPayloadError::Zip)
            }
            // A zip is never reviewed with link headers: the reader refuses
            // every link it meets.
            ReviewedPayloadArchive::Zip { .. } => Err(ManagedPayloadError::InvalidReview),
        };
        if let Err(error) = result {
            self.remove_empty_payload(payload)
                .map_err(ManagedPayloadError::Storage)?;
            return Err(error);
        }
        let mut selected = Vec::with_capacity(selected_files.len());
        for file in selected_files {
            let Some(name) = file.path.rsplit('/').next() else {
                self.remove_empty_payload(payload)
                    .map_err(ManagedPayloadError::Storage)?;
                return Err(ManagedPayloadError::Tar(
                    TarInventoryError::InvalidSelection,
                ));
            };
            selected.push(SelectedPayloadFile {
                name: name.to_owned(),
                integrity: file.integrity,
            });
        }
        self.faults.reach(FaultPoint::ManagedPayloadStaged);
        Ok(StagedManagedPayload {
            artifact: self,
            payload,
            selected,
        })
    }

    fn create_payload_directory(&self) -> Result<Dir, ManagedArtifactError> {
        self.create_private_child(PAYLOAD)
    }

    fn create_runtime_directory(&self) -> Result<Dir, ManagedArtifactError> {
        self.create_private_child(RUNTIME)
    }

    fn create_private_child(&self, name: &str) -> Result<Dir, ManagedArtifactError> {
        check_marker(&self.root, ROOT_MARKER, ROOT_IDENTITY)?;
        check_marker(&self.stage, STAGE_MARKER, STAGE_IDENTITY)?;
        self.validate_stage_at_name()?;
        #[allow(unused_mut, reason = "Unix configures the creation mode")]
        let mut builder = DirBuilder::new();
        #[cfg(unix)]
        builder.mode(0o700);
        self.stage
            .create_dir_with(name, &builder)
            .map_err(|_| ManagedArtifactError::UnsafeStorage)?;
        let payload = self
            .stage
            .open_dir_nofollow(name)
            .map_err(|_| ManagedArtifactError::UnsafeStorage)?;
        if let Err(error) = validate_private_root(&self.stage_path.join(name), &payload) {
            self.remove_empty_child(name, payload)?;
            return Err(map_private_error(error));
        }
        Ok(payload)
    }

    fn remove_empty_payload(&self, payload: Dir) -> Result<(), ManagedArtifactError> {
        self.remove_empty_child(PAYLOAD, payload)
    }

    fn remove_empty_child(&self, name: &str, payload: Dir) -> Result<(), ManagedArtifactError> {
        check_marker(&self.root, ROOT_MARKER, ROOT_IDENTITY)?;
        check_marker(&self.stage, STAGE_MARKER, STAGE_IDENTITY)?;
        self.validate_stage_at_name()?;
        let at_name = self
            .stage
            .open_dir_nofollow(name)
            .map_err(|_| ManagedArtifactError::UnsafeStorage)?;
        validate_same_held_directory(&at_name, &payload).map_err(map_private_error)?;
        drop(at_name);
        if payload
            .entries()
            .map_err(|_| ManagedArtifactError::Io)?
            .next()
            .is_some()
        {
            return Err(ManagedArtifactError::UnsafeStorage);
        }
        drop(payload);
        self.stage
            .remove_dir(name)
            .map_err(|_| ManagedArtifactError::Io)?;
        self.faults.reach(FaultPoint::ManagedStageFolderRemoved);
        Ok(())
    }

    fn remove_reviewed_runtime(
        &self,
        runtime: Dir,
        reviewed_names: &[String],
    ) -> Result<(), ManagedArtifactError> {
        check_marker(&self.root, ROOT_MARKER, ROOT_IDENTITY)?;
        check_marker(&self.stage, STAGE_MARKER, STAGE_IDENTITY)?;
        self.validate_stage_at_name()?;
        let at_name = self
            .stage
            .open_dir_nofollow(RUNTIME)
            .map_err(|_| ManagedArtifactError::UnsafeStorage)?;
        validate_same_held_directory(&at_name, &runtime).map_err(map_private_error)?;
        drop(at_name);
        for entry in runtime.entries().map_err(|_| ManagedArtifactError::Io)? {
            let entry = entry.map_err(|_| ManagedArtifactError::Io)?;
            let name = entry.file_name();
            if !reviewed_names
                .iter()
                .any(|reviewed| name == reviewed.as_str())
            {
                return Err(ManagedArtifactError::UnsafeStorage);
            }
            let metadata = runtime
                .symlink_metadata(&name)
                .map_err(|_| ManagedArtifactError::UnsafeStorage)?;
            if !metadata.is_file() || metadata.nlink() != 1 {
                return Err(ManagedArtifactError::UnsafeStorage);
            }
        }
        for name in reviewed_names {
            match runtime.symlink_metadata(name) {
                Ok(metadata) if metadata.is_file() && metadata.nlink() == 1 => {
                    runtime
                        .remove_file(name)
                        .map_err(|_| ManagedArtifactError::Io)?;
                    self.faults.reach(FaultPoint::ManagedStageFileRemoved);
                }
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                _ => return Err(ManagedArtifactError::UnsafeStorage),
            }
        }
        self.remove_empty_child(RUNTIME, runtime)
    }

    fn validate_stage_at_name(&self) -> Result<(), ManagedArtifactError> {
        let at_name = self
            .root
            .open_dir_nofollow(&self.stage_name)
            .map_err(|_| ManagedArtifactError::UnsafeStorage)?;
        validate_same_held_directory(&at_name, &self.stage).map_err(map_private_error)?;
        validate_private_root(&self.stage_path, &self.stage).map_err(map_private_error)
    }

    /// Discards only the two positively identified files and their owned directory.
    ///
    /// Unexpected entries stop cleanup so a future installer cannot accidentally
    /// erase user material or an active version.
    ///
    /// # Errors
    ///
    /// Fails closed on a replaced marker, unexpected entry or filesystem error.
    pub fn discard(self) -> Result<(), ManagedArtifactError> {
        let Self {
            root,
            stage,
            stage_name,
            stage_path: _,
            integrity: _,
            faults,
        } = self;
        check_marker(&root, ROOT_MARKER, ROOT_IDENTITY)?;
        check_marker(&stage, STAGE_MARKER, STAGE_IDENTITY)?;
        let stage_at_name = root
            .open_dir_nofollow(&stage_name)
            .map_err(|_| ManagedArtifactError::UnsafeStorage)?;
        validate_same_held_directory(&stage_at_name, &stage).map_err(map_private_error)?;
        drop(stage_at_name);
        let mut entries = stage.entries().map_err(|_| ManagedArtifactError::Io)?;
        for entry in entries.by_ref() {
            let entry = entry.map_err(|_| ManagedArtifactError::Io)?;
            let name = entry.file_name();
            if name != STAGE_MARKER && name != ARTIFACT {
                return Err(ManagedArtifactError::UnsafeStorage);
            }
        }
        drop(entries);
        match stage.symlink_metadata(ARTIFACT) {
            Ok(metadata) if metadata.is_file() && metadata.nlink() == 1 => {
                stage
                    .remove_file(ARTIFACT)
                    .map_err(|_| ManagedArtifactError::Io)?;
                faults.reach(FaultPoint::ManagedStageArtifactRemoved);
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            _ => return Err(ManagedArtifactError::UnsafeStorage),
        }
        stage
            .remove_file(STAGE_MARKER)
            .map_err(|_| ManagedArtifactError::Io)?;
        faults.reach(FaultPoint::ManagedStageMarkerRemoved);
        drop(stage);
        root.remove_dir(&stage_name)
            .map_err(|_| ManagedArtifactError::Io)
    }
}

impl StagedManagedArtifact {
    /// Keeps this verified, unextracted download for a later run of the same
    /// plan (ADR 0036 section 4), under a name made of its reviewed
    /// SHA-256. A later run takes it with
    /// [`ManagedArtifactStore::take_kept_download`], which verifies it again.
    ///
    /// # Errors
    ///
    /// The stage cannot be proved `VSift`'s own, holds anything but its
    /// marker and verified artifact (it was already unpacked), a download of
    /// the same bytes is already kept, or the rename fails. The stage is
    /// handed back unchanged, for the caller to discard (boxed: a stage
    /// holds its open folders).
    pub fn keep(self) -> Result<(), Box<(Self, ManagedArtifactError)>> {
        if let Err(error) = self.prove_ownership().and_then(|()| self.only_artifact()) {
            return Err(Box::new((self, error)));
        }
        if let Err(error) = self.open_artifact() {
            return Err(Box::new((self, error)));
        }
        let kept_name = kept_download_name(self.integrity);
        if self.root.symlink_metadata(&kept_name).is_ok() {
            return Err(Box::new((self, ManagedArtifactError::Busy)));
        }
        let Self {
            root,
            stage,
            stage_name,
            stage_path,
            integrity,
            faults,
        } = self;
        // Windows refuses to rename a folder while a handle to it is open.
        drop(stage);
        let renamed = rename_retrying_transient_refusals(
            TRANSIENT_RENAME_WAIT,
            is_transient_rename_refusal,
            || root.rename(&stage_name, &root, &kept_name),
        );
        if renamed.is_err() {
            return match root.open_dir_nofollow(&stage_name) {
                Ok(stage) => Err(Box::new((
                    Self {
                        root,
                        stage,
                        stage_name,
                        stage_path,
                        integrity,
                        faults,
                    },
                    ManagedArtifactError::Io,
                ))),
                // Nothing to hand back: the next run's sweep finds the stage.
                Err(_) => Ok(()),
            };
        }
        // The rename stands even when its flush fails: a kept download lost
        // to a power loss is only downloaded again.
        let _flushed = flush_directory(&root, ManagedFolder::Root, &faults);
        Ok(())
    }

    /// Whether the stage holds only its marker and its verified artifact.
    fn only_artifact(&self) -> Result<(), ManagedArtifactError> {
        for entry in self.stage.entries().map_err(|_| ManagedArtifactError::Io)? {
            let entry = entry.map_err(|_| ManagedArtifactError::Io)?;
            let name = entry.file_name();
            if name != STAGE_MARKER && name != ARTIFACT {
                return Err(ManagedArtifactError::UnsafeStorage);
            }
        }
        Ok(())
    }
}

/// The prefix of a kept download's folder (ADR 0036 section 4); the 64
/// lowercase hexadecimal digits of its reviewed SHA-256 follow it.
pub(crate) const KEPT_DOWNLOAD_PREFIX: &str = "kept-";

/// The folder name a verified download of `integrity` is kept under.
fn kept_download_name(integrity: ArtifactIntegrity) -> String {
    format!("{KEPT_DOWNLOAD_PREFIX}{}", integrity.sha256_hex())
}

struct SelectedPayloadFile {
    name: String,
    integrity: ArtifactIntegrity,
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum RuntimeFileMode {
    PrivateData,
    OwnerExecutable,
}

struct PlannedRuntimeFile {
    name: String,
    source_selected: String,
    integrity: ArtifactIntegrity,
    mode: RuntimeFileMode,
}

fn portable_runtime_name(name: &str) -> bool {
    safe_archive_path(name, false) && !name.contains('/') && safe_staging_name(name)
}

fn review_runtime_layout(
    selected: &[SelectedPayloadFile],
    layout: ReviewedRuntimeLayout<'_>,
) -> Result<Vec<PlannedRuntimeFile>, ManagedRuntimeLayoutError> {
    if layout.max_bytes == 0 || layout.max_bytes > MAX_RUNTIME_BYTES {
        return Err(ManagedRuntimeLayoutError::InvalidReview);
    }
    let mut executable_names = HashSet::new();
    for executable in layout.executables {
        if !portable_runtime_name(executable)
            || !selected.iter().any(|file| file.name == *executable)
            || !executable_names.insert(executable.to_ascii_lowercase())
        {
            return Err(ManagedRuntimeLayoutError::InvalidReview);
        }
    }
    let mut names = HashSet::new();
    let mut bytes = 0_u64;
    let mut planned = Vec::with_capacity(selected.len() + layout.aliases.len());
    for file in selected {
        if !portable_runtime_name(&file.name) || !names.insert(file.name.to_ascii_lowercase()) {
            return Err(ManagedRuntimeLayoutError::InvalidReview);
        }
        bytes = bytes
            .checked_add(file.integrity.bytes())
            .ok_or(ManagedRuntimeLayoutError::InvalidReview)?;
        planned.push(PlannedRuntimeFile {
            name: file.name.clone(),
            source_selected: file.name.clone(),
            integrity: file.integrity,
            mode: if executable_names.contains(&file.name.to_ascii_lowercase()) {
                RuntimeFileMode::OwnerExecutable
            } else {
                RuntimeFileMode::PrivateData
            },
        });
    }
    for alias in layout.aliases {
        let source = selected
            .iter()
            .find(|file| file.name == alias.source_selected)
            .ok_or(ManagedRuntimeLayoutError::InvalidReview)?;
        if !portable_runtime_name(alias.name) || !names.insert(alias.name.to_ascii_lowercase()) {
            return Err(ManagedRuntimeLayoutError::InvalidReview);
        }
        bytes = bytes
            .checked_add(source.integrity.bytes())
            .ok_or(ManagedRuntimeLayoutError::InvalidReview)?;
        planned.push(PlannedRuntimeFile {
            name: alias.name.to_owned(),
            source_selected: source.name.clone(),
            integrity: source.integrity,
            mode: RuntimeFileMode::PrivateData,
        });
    }
    if planned.len() > MAX_RUNTIME_FILES || bytes > layout.max_bytes {
        return Err(ManagedRuntimeLayoutError::InvalidReview);
    }
    Ok(planned)
}

/// An exact reviewed selection in a private unactivated payload directory.
pub struct StagedManagedPayload<'a> {
    artifact: &'a StagedManagedArtifact,
    payload: Dir,
    selected: Vec<SelectedPayloadFile>,
}

impl StagedManagedPayload<'_> {
    /// The flat names recorded by the selected-file archive review.
    #[must_use]
    pub fn selected_names(&self) -> Vec<&str> {
        self.selected
            .iter()
            .map(|file| file.name.as_str())
            .collect()
    }

    /// Integrity recorded for one exactly selected regular payload file.
    #[must_use]
    pub fn selected_integrity(&self, name: &str) -> Option<ArtifactIntegrity> {
        self.selected
            .iter()
            .find(|file| file.name == name)
            .map(|file| file.integrity)
    }

    /// Copies verified selected files and reviewed regular-file aliases into a
    /// fresh private runtime directory; the original payload remains untouched.
    ///
    /// The result remains unactivated. The caller must recheck every runtime
    /// file and perform bounded compatibility smoke before any later promotion.
    ///
    /// # Errors
    ///
    /// Rejects invalid/colliding reviews, changed selected bytes and unsafe
    /// storage. On failure, only positively identified new runtime files are
    /// removed; unexpected entries block cleanup.
    pub fn prepare_reviewed_runtime(
        &self,
        layout: ReviewedRuntimeLayout<'_>,
    ) -> Result<PreparedManagedRuntime<'_, '_>, ManagedRuntimeLayoutError> {
        let planned = review_runtime_layout(&self.selected, layout)?;
        let sources = planned
            .iter()
            .map(|file| {
                self.open_selected_file(&file.source_selected)
                    .map_err(ManagedRuntimeLayoutError::Storage)
            })
            .collect::<Result<Vec<_>, _>>()?;
        let runtime = self
            .artifact
            .create_runtime_directory()
            .map_err(ManagedRuntimeLayoutError::Storage)?;
        let mut created = Vec::with_capacity(planned.len());
        let result = planned
            .iter()
            .zip(sources)
            .try_for_each(|(file, mut source)| {
                let mut output = runtime
                    .open_with(&file.name, &artifact_write_options())
                    .map_err(|_| ManagedRuntimeLayoutError::Storage(ManagedArtifactError::Io))?;
                created.push(file.name.clone());
                transfer_verified(&mut source, &mut output, file.integrity)
                    .map_err(ManagedRuntimeLayoutError::Transfer)?;
                if !managed_negative_control() {
                    output.sync_all().map_err(|_| {
                        ManagedRuntimeLayoutError::Storage(ManagedArtifactError::Io)
                    })?;
                }
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    let mode = match file.mode {
                        RuntimeFileMode::PrivateData => 0o600,
                        RuntimeFileMode::OwnerExecutable => 0o700,
                    };
                    output
                        .into_std()
                        .set_permissions(fs::Permissions::from_mode(mode))
                        .map_err(|_| {
                            ManagedRuntimeLayoutError::Storage(ManagedArtifactError::Io)
                        })?;
                }
                #[cfg(windows)]
                let _ = file.mode;
                Ok::<(), ManagedRuntimeLayoutError>(())
            });
        if let Err(error) = result {
            self.artifact
                .remove_reviewed_runtime(runtime, &created)
                .map_err(ManagedRuntimeLayoutError::Storage)?;
            return Err(error);
        }
        self.artifact
            .faults
            .reach(FaultPoint::ManagedRuntimePrepared);
        Ok(PreparedManagedRuntime {
            payload: self,
            runtime: Some(runtime),
            files: planned,
        })
    }

    /// Rechecks one selected regular file by its reviewed SHA-256 before smoke.
    ///
    /// # Errors
    ///
    /// Rejects an unselected name, replaced directory, linked file or changed bytes.
    pub fn open_selected_file(&self, name: &str) -> Result<fs::File, ManagedArtifactError> {
        check_marker(&self.artifact.root, ROOT_MARKER, ROOT_IDENTITY)?;
        check_marker(&self.artifact.stage, STAGE_MARKER, STAGE_IDENTITY)?;
        self.artifact.validate_stage_at_name()?;
        let selected = self
            .selected
            .iter()
            .find(|file| file.name == name)
            .ok_or(ManagedArtifactError::UnsafeStorage)?;
        let at_name = self
            .artifact
            .stage
            .open_dir_nofollow(PAYLOAD)
            .map_err(|_| ManagedArtifactError::UnsafeStorage)?;
        validate_same_held_directory(&at_name, &self.payload).map_err(map_private_error)?;
        self.validate_exact_contents()?;
        let mut options = OpenOptions::new();
        options.read(true).follow(FollowSymlinks::No);
        let file = self
            .payload
            .open_with(name, &options)
            .map_err(|_| ManagedArtifactError::UnsafeStorage)?;
        let metadata = file.metadata().map_err(|_| ManagedArtifactError::Io)?;
        if !metadata.is_file() || metadata.nlink() != 1 {
            return Err(ManagedArtifactError::UnsafeStorage);
        }
        let mut file = file.into_std();
        transfer_verified(&mut file, std::io::sink(), selected.integrity)
            .map_err(ManagedArtifactError::Transfer)?;
        file.seek(SeekFrom::Start(0))
            .map_err(|_| ManagedArtifactError::Io)?;
        Ok(file)
    }

    fn validate_exact_contents(&self) -> Result<(), ManagedArtifactError> {
        let mut observed = HashSet::with_capacity(self.selected.len());
        for entry in self
            .payload
            .entries()
            .map_err(|_| ManagedArtifactError::Io)?
        {
            let entry = entry.map_err(|_| ManagedArtifactError::Io)?;
            let name = entry.file_name();
            let name = name.to_str().ok_or(ManagedArtifactError::UnsafeStorage)?;
            if !self.selected.iter().any(|file| file.name == name)
                || !observed.insert(name.to_owned())
            {
                return Err(ManagedArtifactError::UnsafeStorage);
            }
            let metadata = self
                .payload
                .symlink_metadata(name)
                .map_err(|_| ManagedArtifactError::UnsafeStorage)?;
            if !metadata.is_file() || metadata.nlink() != 1 {
                return Err(ManagedArtifactError::UnsafeStorage);
            }
        }
        if observed.len() != self.selected.len() {
            return Err(ManagedArtifactError::UnsafeStorage);
        }
        Ok(())
    }

    /// Removes only reviewed selected files and the positively held payload.
    ///
    /// The artifact stage remains available for explicit discard or retry.
    /// Unexpected entries and linked files block deletion rather than expanding
    /// the set of material this operation is allowed to remove.
    ///
    /// # Errors
    ///
    /// Returns typed ownership or I/O failure when cleanup cannot be proven safe.
    pub fn discard(self) -> Result<(), ManagedArtifactError> {
        let Self {
            artifact,
            payload,
            selected,
        } = self;
        check_marker(&artifact.root, ROOT_MARKER, ROOT_IDENTITY)?;
        check_marker(&artifact.stage, STAGE_MARKER, STAGE_IDENTITY)?;
        artifact.validate_stage_at_name()?;
        let at_name = artifact
            .stage
            .open_dir_nofollow(PAYLOAD)
            .map_err(|_| ManagedArtifactError::UnsafeStorage)?;
        validate_same_held_directory(&at_name, &payload).map_err(map_private_error)?;
        drop(at_name);
        for entry in payload.entries().map_err(|_| ManagedArtifactError::Io)? {
            let entry = entry.map_err(|_| ManagedArtifactError::Io)?;
            let name = entry.file_name();
            if !selected.iter().any(|file| name == file.name.as_str()) {
                return Err(ManagedArtifactError::UnsafeStorage);
            }
            let metadata = payload
                .symlink_metadata(&name)
                .map_err(|_| ManagedArtifactError::UnsafeStorage)?;
            if !metadata.is_file() || metadata.nlink() != 1 {
                return Err(ManagedArtifactError::UnsafeStorage);
            }
        }
        for file in &selected {
            match payload.symlink_metadata(&file.name) {
                Ok(metadata) if metadata.is_file() && metadata.nlink() == 1 => {
                    payload
                        .remove_file(&file.name)
                        .map_err(|_| ManagedArtifactError::Io)?;
                    artifact.faults.reach(FaultPoint::ManagedStageFileRemoved);
                }
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                _ => return Err(ManagedArtifactError::UnsafeStorage),
            }
        }
        artifact.remove_empty_payload(payload)
    }
}

/// Private, byte-verified runtime copies and aliases awaiting compatibility smoke.
pub struct PreparedManagedRuntime<'a, 'b> {
    payload: &'b StagedManagedPayload<'a>,
    runtime: Option<Dir>,
    files: Vec<PlannedRuntimeFile>,
}

impl PreparedManagedRuntime<'_, '_> {
    /// Exact flat filenames in the unactivated runtime directory.
    #[must_use]
    pub fn reviewed_names(&self) -> Vec<&str> {
        self.files.iter().map(|file| file.name.as_str()).collect()
    }

    /// Rechecks every regular runtime file and permission before later smoke.
    ///
    /// # Errors
    ///
    /// Rejects substituted directories, linked or extra files, changed bytes
    /// and unexpected Unix modes.
    pub fn recheck_all(&self) -> Result<(), ManagedArtifactError> {
        for file in &self.files {
            self.open_reviewed_file(&file.name)?;
        }
        Ok(())
    }

    /// Opens one reviewed runtime file as a held, rehashed regular-file handle.
    ///
    /// # Errors
    ///
    /// Rejects names outside the review and any changed ownership, content or
    /// permissions before handing the file to a later smoke boundary.
    pub fn open_reviewed_file(&self, name: &str) -> Result<fs::File, ManagedArtifactError> {
        let artifact = self.payload.artifact;
        let runtime = self
            .runtime
            .as_ref()
            .ok_or(ManagedArtifactError::UnsafeStorage)?;
        check_marker(&artifact.root, ROOT_MARKER, ROOT_IDENTITY)?;
        check_marker(&artifact.stage, STAGE_MARKER, STAGE_IDENTITY)?;
        artifact.validate_stage_at_name()?;
        let at_name = artifact
            .stage
            .open_dir_nofollow(RUNTIME)
            .map_err(|_| ManagedArtifactError::UnsafeStorage)?;
        validate_same_held_directory(&at_name, runtime).map_err(map_private_error)?;
        validate_private_root(&artifact.stage_path.join(RUNTIME), runtime)
            .map_err(map_private_error)?;
        let reviewed = self
            .files
            .iter()
            .find(|file| file.name == name)
            .ok_or(ManagedArtifactError::UnsafeStorage)?;
        self.validate_exact_contents()?;
        let mut options = OpenOptions::new();
        options.read(true).follow(FollowSymlinks::No);
        let file = runtime
            .open_with(name, &options)
            .map_err(|_| ManagedArtifactError::UnsafeStorage)?;
        let metadata = file.metadata().map_err(|_| ManagedArtifactError::Io)?;
        validate_runtime_file(&metadata, reviewed.mode)?;
        let mut file = file.into_std();
        transfer_verified(&mut file, std::io::sink(), reviewed.integrity)
            .map_err(ManagedArtifactError::Transfer)?;
        file.seek(SeekFrom::Start(0))
            .map_err(|_| ManagedArtifactError::Io)?;
        Ok(file)
    }

    fn validate_exact_contents(&self) -> Result<(), ManagedArtifactError> {
        let runtime = self
            .runtime
            .as_ref()
            .ok_or(ManagedArtifactError::UnsafeStorage)?;
        let mut observed = HashSet::with_capacity(self.files.len());
        for entry in runtime.entries().map_err(|_| ManagedArtifactError::Io)? {
            let entry = entry.map_err(|_| ManagedArtifactError::Io)?;
            let name = entry.file_name();
            let name = name.to_str().ok_or(ManagedArtifactError::UnsafeStorage)?;
            let reviewed = self
                .files
                .iter()
                .find(|file| file.name == name)
                .ok_or(ManagedArtifactError::UnsafeStorage)?;
            if !observed.insert(name.to_owned()) {
                return Err(ManagedArtifactError::UnsafeStorage);
            }
            let metadata = runtime
                .symlink_metadata(name)
                .map_err(|_| ManagedArtifactError::UnsafeStorage)?;
            validate_runtime_file(&metadata, reviewed.mode)?;
        }
        if observed.len() != self.files.len() {
            return Err(ManagedArtifactError::UnsafeStorage);
        }
        Ok(())
    }

    /// Publishes this rechecked runtime as an immutable version and atomically
    /// selects it for its component.
    ///
    /// The caller must hold the installation guard for the same managed root.
    /// A retry with the same identity and exact manifest is idempotent. A
    /// different manifest under an existing identity fails without changing
    /// the selected version. This operation carries no plan or compatibility
    /// authority; the application layer must establish both before calling it.
    ///
    /// # Errors
    ///
    /// Rejects a guard from another root, changed runtime bytes, conflicting
    /// immutable identity, unsafe storage or pointer publication failure.
    pub fn publish_and_select(
        &mut self,
        guard: &ManagedInstallGuard,
        identity: &ManagedRuntimeIdentity,
    ) -> Result<PublishedManagedRuntime, ManagedRuntimePublicationError> {
        self.publish_and_select_at_boundary(guard, identity, None)
    }

    fn publish_and_select_at_boundary(
        &mut self,
        guard: &ManagedInstallGuard,
        identity: &ManagedRuntimeIdentity,
        fault: Option<ManagedPublicationBoundary>,
    ) -> Result<PublishedManagedRuntime, ManagedRuntimePublicationError> {
        self.recheck_all()
            .map_err(ManagedRuntimePublicationError::Storage)?;
        let artifact = self.payload.artifact;
        validate_same_held_directory(&guard.root, &artifact.root)
            .map_err(map_private_error)
            .map_err(ManagedRuntimePublicationError::Storage)?;
        let root_path =
            artifact
                .stage_path
                .parent()
                .ok_or(ManagedRuntimePublicationError::Storage(
                    ManagedArtifactError::UnsafeStorage,
                ))?;
        if guard.root_path != root_path {
            return Err(ManagedRuntimePublicationError::Storage(
                ManagedArtifactError::UnsafeStorage,
            ));
        }
        let faults: &FaultPlan = &artifact.faults;
        let versions = open_or_create_managed_directory(
            &artifact.root,
            root_path,
            VERSIONS,
            VERSIONS_IDENTITY,
            faults,
        )
        .map_err(ManagedRuntimePublicationError::Storage)?;
        let current = open_or_create_managed_directory(
            &artifact.root,
            root_path,
            CURRENT,
            CURRENT_IDENTITY,
            faults,
        )
        .map_err(ManagedRuntimePublicationError::Storage)?;
        let manifest = version_manifest(identity, &self.files);
        let runtime = self
            .runtime
            .as_ref()
            .ok_or(ManagedRuntimePublicationError::Storage(
                ManagedArtifactError::UnsafeStorage,
            ))?;
        prepare_version_metadata(runtime, &manifest, faults)?;

        let version_name = identity.version_directory_name();
        let version_exists = versions
            .try_exists(&version_name)
            .map_err(|_| ManagedRuntimePublicationError::Storage(ManagedArtifactError::Io))?;
        if version_exists {
            let existing =
                open_published_runtime(root_path, &versions, identity, &manifest, &self.files);
            remove_version_metadata(runtime)?;
            let existing = existing?;
            let candidate = self
                .runtime
                .take()
                .ok_or(ManagedRuntimePublicationError::Storage(
                    ManagedArtifactError::UnsafeStorage,
                ))?;
            let reviewed_names = self
                .files
                .iter()
                .map(|file| file.name.clone())
                .collect::<Vec<_>>();
            artifact
                .remove_reviewed_runtime(candidate, &reviewed_names)
                .map_err(ManagedRuntimePublicationError::Storage)?;
            // Published by an earlier run: its entry is flushed again
            // before a pointer names it.
            version_published(&versions, faults)?;
            inject_publication_fault(fault, ManagedPublicationBoundary::VersionPublished)?;
            write_current_pointer(&current, identity, &manifest, fault, faults)?;
            return Ok(existing);
        }

        let runtime = self
            .runtime
            .take()
            .ok_or(ManagedRuntimePublicationError::Storage(
                ManagedArtifactError::UnsafeStorage,
            ))?;
        drop(runtime);
        if publish_runtime_folder(&artifact.stage, &versions, &version_name).is_err() {
            self.runtime = artifact.stage.open_dir_nofollow(RUNTIME).ok();
            return Err(ManagedRuntimePublicationError::Storage(
                ManagedArtifactError::Io,
            ));
        }
        let at_name = versions.open_dir_nofollow(&version_name).map_err(|_| {
            ManagedRuntimePublicationError::Storage(ManagedArtifactError::UnsafeStorage)
        })?;
        validate_private_root(&root_path.join(VERSIONS).join(&version_name), &at_name)
            .map_err(map_private_error)
            .map_err(ManagedRuntimePublicationError::Storage)?;
        let published =
            open_published_runtime(root_path, &versions, identity, &manifest, &self.files)?;
        version_published(&versions, faults)?;
        inject_publication_fault(fault, ManagedPublicationBoundary::VersionPublished)?;
        write_current_pointer(&current, identity, &manifest, fault, faults)?;
        Ok(published)
    }

    /// Discards only reviewed runtime copies; original payload remains available.
    ///
    /// # Errors
    ///
    /// Unexpected or linked entries prevent deletion.
    pub fn discard(mut self) -> Result<(), ManagedArtifactError> {
        let Some(runtime) = self.runtime.take() else {
            return Ok(());
        };
        let reviewed_names = self
            .files
            .iter()
            .map(|file| file.name.clone())
            .collect::<Vec<_>>();
        self.payload
            .artifact
            .remove_reviewed_runtime(runtime, &reviewed_names)
    }

    /// Releases the held runtime directory and its review so an owned
    /// candidate can outlive this borrowed view.
    pub(crate) fn into_parts(mut self) -> RuntimeParts {
        RuntimeParts {
            directory: self.runtime.take(),
            files: std::mem::take(&mut self.files),
        }
    }
}

impl StagedManagedPayload<'_> {
    /// Releases the held payload directory and its selection so an owned
    /// candidate can outlive this borrowed view.
    pub(crate) fn into_parts(self) -> PayloadParts {
        PayloadParts {
            directory: self.payload,
            selected: self.selected,
        }
    }
}

impl StagedManagedArtifact {
    /// Discards this stage like [`Self::discard`], but never fails: it reports
    /// whether the stage was removed or kept, and why.
    ///
    /// Ownership is proved first (both markers and the held stage identity);
    /// when it cannot be, nothing is touched.
    #[must_use]
    pub fn dispose(self) -> StageDisposal {
        if self.prove_ownership().is_err() {
            return StageDisposal::Retained(StageRetentionReason::OwnershipUnproved);
        }
        match self.discard() {
            Ok(()) => StageDisposal::Discarded,
            Err(error) => StageDisposal::Retained(retention_reason(&error)),
        }
    }

    fn prove_ownership(&self) -> Result<(), ManagedArtifactError> {
        check_marker(&self.root, ROOT_MARKER, ROOT_IDENTITY)?;
        check_marker(&self.stage, STAGE_MARKER, STAGE_IDENTITY)?;
        self.validate_stage_at_name()
    }

    /// Proves `held` is still the private child `name` of this stage.
    fn prove_child(&self, name: &str, held: &Dir) -> Result<(), ManagedArtifactError> {
        let at_name = self
            .stage
            .open_dir_nofollow(name)
            .map_err(|_| ManagedArtifactError::UnsafeStorage)?;
        validate_same_held_directory(&at_name, held).map_err(map_private_error)?;
        validate_private_root(&self.stage_path.join(name), held).map_err(map_private_error)
    }

    /// Removes the smoke directory when it is an empty private directory.
    fn remove_smoke_directory_if_empty(&self) -> Result<(), ManagedArtifactError> {
        match self.stage.symlink_metadata(SMOKE) {
            Ok(metadata) if metadata.is_dir() => {}
            Ok(_) => return Err(ManagedArtifactError::UnsafeStorage),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(_) => return Err(ManagedArtifactError::Io),
        }
        let smoke = self
            .stage
            .open_dir_nofollow(SMOKE)
            .map_err(|_| ManagedArtifactError::UnsafeStorage)?;
        validate_private_root(&self.stage_path.join(SMOKE), &smoke).map_err(map_private_error)?;
        self.remove_empty_child(SMOKE, smoke)
    }
}

fn retention_reason(error: &ManagedArtifactError) -> StageRetentionReason {
    match error {
        ManagedArtifactError::UnsafeStorage | ManagedArtifactError::Transfer(_) => {
            StageRetentionReason::UnexpectedContent
        }
        ManagedArtifactError::Unavailable
        | ManagedArtifactError::Busy
        | ManagedArtifactError::Io => StageRetentionReason::StorageFailure,
    }
}

/// A payload directory and its selection, released from a borrowed view.
pub(crate) struct PayloadParts {
    directory: Dir,
    selected: Vec<SelectedPayloadFile>,
}

/// A runtime directory and its review, released from a borrowed view.
pub(crate) struct RuntimeParts {
    directory: Option<Dir>,
    files: Vec<PlannedRuntimeFile>,
}

/// The file of a staged runtime that plays one part in the compatibility smoke.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ManagedRuntimeRole {
    /// The `FFmpeg` executable.
    Ffmpeg,
    /// The `FFprobe` executable.
    Ffprobe,
    /// The whisper.cpp command-line executable.
    WhisperCli,
    /// The speech-recognition model file.
    SpeechModel,
    /// The managed Deno executable, the optional yt-dlp's JavaScript runtime.
    Deno,
    /// The optional yt-dlp executable.
    YtDlp,
    /// The optional OCR runner executable (its runtime library and models
    /// stay beside it in the version's flat folder).
    OcrRunner,
    /// The optional speaker-diarization executable (its ONNX Runtime library
    /// stays beside it in the version's flat folder).
    SpeakerDiarizer,
    /// The optional pyannote segmentation 3.0 model file.
    SpeakerSegmentationModel,
    /// The optional `TitaNet` small embedding model file.
    SpeakerEmbeddingModel,
}

/// Why a staged artifact could not become an owned smoke candidate.
#[derive(Debug)]
pub enum ManagedCandidateFailure {
    /// The role list is invalid: a name that is not a flat file name, or a
    /// role given twice.
    InvalidReview,
    /// The staged bytes were verified against a different reviewed artifact.
    IntegrityMismatch,
    /// The reviewed raw-file or archive payload could not be staged.
    Payload(ManagedPayloadError),
    /// The reviewed runtime layout could not be prepared.
    Runtime(ManagedRuntimeLayoutError),
}

/// A staged artifact that could not become a candidate, and what cleanup did
/// with its stage.
#[derive(Debug)]
pub struct ManagedCandidateError {
    /// Why preparation failed.
    pub failure: ManagedCandidateFailure,
    /// Whether the stage was removed or kept, and why.
    pub stage: StageDisposal,
}

impl fmt::Display for ManagedCandidateError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self.failure {
            ManagedCandidateFailure::InvalidReview => "managed smoke roles are invalid",
            ManagedCandidateFailure::IntegrityMismatch => {
                "staged artifact differs from the accepted action"
            }
            ManagedCandidateFailure::Payload(_) => "reviewed managed payload could not be staged",
            ManagedCandidateFailure::Runtime(_) => "reviewed runtime layout could not be prepared",
        })
    }
}

impl Error for ManagedCandidateError {}

/// A staged file fault found when a candidate is inspected or opened.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum RuntimeFault {
    /// Stage or runtime ownership could not be proved.
    Ownership,
    /// The runtime holds an entry the review does not name.
    ExtraEntry,
    /// A reviewed file is absent, linked, re-permissioned or has other bytes.
    Changed,
    /// The requested file is not part of the reviewed runtime, or is absent.
    Missing,
    /// Storage could not be read.
    Io,
}

/// A reviewed runtime file opened for the smoke after a full recheck.
pub(crate) struct RuntimeRoleFile {
    /// Absolute path inside the unactivated runtime directory.
    pub(crate) path: PathBuf,
    /// Held handle at offset zero, rehashed against the review.
    pub(crate) file: fs::File,
    /// Whether the review grants the file owner execution.
    pub(crate) executable: bool,
}

/// One reviewed component staged, prepared and unactivated, owned as a single
/// value so it can be smoked, then published or discarded.
///
/// It holds the staged artifact with its payload and runtime directories.
/// Nothing in it is selected or published; its executables run only from the
/// private stage, and only through the smoke executor.
pub struct StagedManagedCandidate {
    artifact: StagedManagedArtifact,
    component: ManagedComponent,
    roles: Vec<(ManagedRuntimeRole, String)>,
    payload: Option<Dir>,
    selected: Vec<SelectedPayloadFile>,
    runtime: Option<Dir>,
    files: Vec<PlannedRuntimeFile>,
}

impl StagedManagedCandidate {
    /// Stages an exact reviewed archive selection and runtime layout from
    /// verified artifact bytes as one owned candidate.
    ///
    /// `roles` names the runtime file that plays each smoke role; a role
    /// naming a file the runtime lacks is reported by the smoke, not here.
    ///
    /// # Errors
    ///
    /// Returns the typed staging failure together with what cleanup did with
    /// the stage: removed when every entry is positively identified, kept and
    /// reported otherwise.
    #[allow(
        clippy::too_many_arguments,
        reason = "each value is a separately reviewed part of the archive review"
    )]
    pub fn prepare_archive(
        staged: StagedManagedArtifact,
        component: ManagedComponent,
        roles: &[(ManagedRuntimeRole, &str)],
        archive: ReviewedPayloadArchive,
        bounds: ArchiveInventoryBounds,
        reviewed_aliases: &[ReviewedArchiveAlias<'_>],
        selected_files: &[ReviewedArchiveFile<'_>],
        layout: ReviewedRuntimeLayout<'_>,
    ) -> Result<Self, ManagedCandidateError> {
        Self::assemble(staged, component, roles, |artifact| {
            let payload = artifact
                .stage_reviewed_payload(archive, bounds, reviewed_aliases, selected_files)
                .map_err(ManagedCandidateFailure::Payload)?;
            prepare_parts(payload, layout)
        })
    }

    /// Stages one exact reviewed raw file (a model) as an owned candidate.
    ///
    /// # Errors
    ///
    /// As [`Self::prepare_archive`].
    pub fn prepare_raw_file(
        staged: StagedManagedArtifact,
        component: ManagedComponent,
        roles: &[(ManagedRuntimeRole, &str)],
        name: &str,
    ) -> Result<Self, ManagedCandidateError> {
        let integrity = staged.integrity();
        Self::assemble(staged, component, roles, |artifact| {
            let payload = artifact
                .stage_reviewed_raw_file(name, integrity)
                .map_err(ManagedCandidateFailure::Payload)?;
            prepare_parts(
                payload,
                ReviewedRuntimeLayout {
                    max_bytes: integrity.bytes(),
                    aliases: &[],
                    executables: &[],
                },
            )
        })
    }

    /// Builds a candidate from a caller-supplied preparation of `staged`.
    ///
    /// On failure the stage is disposed of and its disposal returned.
    pub(crate) fn assemble(
        staged: StagedManagedArtifact,
        component: ManagedComponent,
        roles: &[(ManagedRuntimeRole, &str)],
        prepare: impl FnOnce(
            &StagedManagedArtifact,
        ) -> Result<(PayloadParts, RuntimeParts), ManagedCandidateFailure>,
    ) -> Result<Self, ManagedCandidateError> {
        let roles = match review_roles(roles) {
            Ok(roles) => roles,
            Err(failure) => {
                return Err(ManagedCandidateError {
                    failure,
                    stage: staged.dispose(),
                });
            }
        };
        match prepare(&staged) {
            Ok((payload, runtime)) => Ok(Self {
                artifact: staged,
                component,
                roles,
                payload: Some(payload.directory),
                selected: payload.selected,
                runtime: runtime.directory,
                files: runtime.files,
            }),
            Err(failure) => Err(ManagedCandidateError {
                failure,
                stage: staged.dispose(),
            }),
        }
    }

    /// The reviewed component this candidate holds.
    #[must_use]
    pub const fn component(&self) -> ManagedComponent {
        self.component
    }

    /// Exact flat filenames in the unactivated runtime directory.
    #[must_use]
    pub fn reviewed_names(&self) -> Vec<&str> {
        self.files.iter().map(|file| file.name.as_str()).collect()
    }

    /// The runtime file named for `role`, if this candidate plays it.
    #[must_use]
    pub fn role_file(&self, role: ManagedRuntimeRole) -> Option<&str> {
        self.roles
            .iter()
            .find(|(candidate, _)| *candidate == role)
            .map(|(_, name)| name.as_str())
    }

    fn prove_ownership(&self) -> Result<(), ManagedArtifactError> {
        self.artifact.prove_ownership()?;
        let runtime = self
            .runtime
            .as_ref()
            .ok_or(ManagedArtifactError::UnsafeStorage)?;
        self.artifact.prove_child(RUNTIME, runtime)?;
        let payload = self
            .payload
            .as_ref()
            .ok_or(ManagedArtifactError::UnsafeStorage)?;
        self.artifact.prove_child(PAYLOAD, payload)
    }

    /// Rechecks the whole runtime: ownership, exactly the reviewed names, no
    /// links, the reviewed modes, and every file's size and SHA-256.
    pub(crate) fn inspect_runtime(&self) -> Result<(), RuntimeFault> {
        self.prove_ownership()
            .map_err(|error| ownership_fault(&error))?;
        let runtime = self.runtime.as_ref().ok_or(RuntimeFault::Ownership)?;
        let mut observed = HashSet::with_capacity(self.files.len());
        for entry in runtime.entries().map_err(|_| RuntimeFault::Io)? {
            let entry = entry.map_err(|_| RuntimeFault::Io)?;
            let name = entry.file_name();
            let Some(name) = name.to_str() else {
                return Err(RuntimeFault::ExtraEntry);
            };
            let Some(reviewed) = self.files.iter().find(|file| file.name == name) else {
                return Err(RuntimeFault::ExtraEntry);
            };
            observed.insert(name.to_owned());
            let metadata = runtime
                .symlink_metadata(name)
                .map_err(|_| RuntimeFault::Changed)?;
            validate_runtime_file(&metadata, reviewed.mode).map_err(|_| RuntimeFault::Changed)?;
        }
        if observed.len() != self.files.len() {
            return Err(RuntimeFault::Changed);
        }
        for reviewed in &self.files {
            open_reviewed_runtime_file(runtime, reviewed)?;
        }
        Ok(())
    }

    /// Opens one reviewed runtime file for the smoke, after proving ownership
    /// and rehashing it.
    pub(crate) fn open_role_file(&self, name: &str) -> Result<RuntimeRoleFile, RuntimeFault> {
        let reviewed = self
            .files
            .iter()
            .find(|file| file.name == name)
            .ok_or(RuntimeFault::Missing)?;
        self.prove_ownership()
            .map_err(|error| ownership_fault(&error))?;
        let runtime = self.runtime.as_ref().ok_or(RuntimeFault::Ownership)?;
        let file = open_reviewed_runtime_file(runtime, reviewed)?;
        Ok(RuntimeRoleFile {
            path: self.artifact.stage_path.join(RUNTIME).join(name),
            file,
            executable: reviewed.mode == RuntimeFileMode::OwnerExecutable,
        })
    }

    /// Creates the private, empty smoke directory inside this stage and
    /// returns it with its absolute path.
    pub(crate) fn create_smoke_directory(&self) -> Result<(Dir, PathBuf), ManagedArtifactError> {
        self.prove_ownership()?;
        let directory = self.artifact.create_private_child(SMOKE)?;
        self.artifact.faults.reach(FaultPoint::ManagedSmokeStarted);
        Ok((directory, self.artifact.stage_path.join(SMOKE)))
    }

    /// Removes the smoke directory; it must be the same held directory and
    /// empty, so anything a provider left behind is kept and reported.
    pub(crate) fn remove_smoke_directory(
        &self,
        directory: Dir,
    ) -> Result<(), ManagedArtifactError> {
        self.artifact.remove_empty_child(SMOKE, directory)
    }

    /// Removes this candidate's stage when its ownership and every entry are
    /// proved; otherwise keeps what cannot be proved and reports why.
    ///
    /// Only the reviewed runtime files, the selected payload files, an empty
    /// smoke directory, the verified artifact and the stage marker are ever
    /// removed, each after checking it is a single-link regular file (or the
    /// same held private directory) with the reviewed name.
    #[must_use]
    pub fn discard(self) -> StageDisposal {
        let Self {
            artifact,
            component: _,
            roles: _,
            payload,
            selected,
            runtime,
            files,
        } = self;
        if artifact.prove_ownership().is_err() {
            return StageDisposal::Retained(StageRetentionReason::OwnershipUnproved);
        }
        if let Some(runtime) = runtime {
            if artifact.prove_child(RUNTIME, &runtime).is_err() {
                return StageDisposal::Retained(StageRetentionReason::OwnershipUnproved);
            }
            let names = files
                .iter()
                .map(|file| file.name.clone())
                .collect::<Vec<_>>();
            if let Err(error) = artifact.remove_reviewed_runtime(runtime, &names) {
                return StageDisposal::Retained(retention_reason(&error));
            }
        }
        if let Err(error) = artifact.remove_smoke_directory_if_empty() {
            return StageDisposal::Retained(retention_reason(&error));
        }
        if let Some(payload) = payload {
            if artifact.prove_child(PAYLOAD, &payload).is_err() {
                return StageDisposal::Retained(StageRetentionReason::OwnershipUnproved);
            }
            let view = StagedManagedPayload {
                artifact: &artifact,
                payload,
                selected,
            };
            if let Err(error) = view.discard() {
                return StageDisposal::Retained(retention_reason(&error));
            }
        }
        artifact.dispose()
    }
}

impl StagedManagedCandidate {
    /// Publishes this candidate's runtime as the immutable version
    /// `identity` and atomically selects it, then removes the rest of the
    /// stage (payload, smoke directory, verified artifact and marker).
    ///
    /// The caller must hold the installation guard for the same root and
    /// must have run the compatibility smoke over this candidate: this
    /// operation carries no plan or compatibility authority. Every runtime
    /// file is rechecked against its review before the rename.
    ///
    /// Returns the publication's result and what cleanup did with the rest
    /// of the stage; a failed publication leaves the selected version as it
    /// was.
    pub fn publish_and_select(
        self,
        guard: &ManagedInstallGuard,
        identity: &ManagedRuntimeIdentity,
    ) -> (
        Result<PublishedManagedRuntime, ManagedRuntimePublicationError>,
        StageDisposal,
    ) {
        // Only a candidate whose smoke passed is published.
        self.artifact.faults.reach(FaultPoint::ManagedSmokePassed);
        let Self {
            artifact,
            component,
            roles,
            payload,
            selected,
            runtime,
            files,
        } = self;
        let Some(payload) = payload else {
            let rest = Self {
                artifact,
                component,
                roles,
                payload: None,
                selected,
                runtime,
                files,
            };
            return (
                Err(ManagedRuntimePublicationError::Storage(
                    ManagedArtifactError::UnsafeStorage,
                )),
                rest.discard(),
            );
        };
        let view = StagedManagedPayload {
            artifact: &artifact,
            payload,
            selected,
        };
        let mut prepared = PreparedManagedRuntime {
            payload: &view,
            runtime,
            files,
        };
        let published = prepared.publish_and_select(guard, identity);
        let RuntimeParts {
            directory: runtime,
            files,
        } = prepared.into_parts();
        let PayloadParts {
            directory: payload,
            selected,
        } = view.into_parts();
        let rest = Self {
            artifact,
            component,
            roles,
            payload: Some(payload),
            selected,
            runtime,
            files,
        };
        (published, rest.discard())
    }
}

impl StagedManagedComponent for StagedManagedCandidate {
    fn component(&self) -> ManagedComponent {
        self.component
    }

    fn discard(self) -> StageDisposal {
        Self::discard(self)
    }
}

fn prepare_parts(
    payload: StagedManagedPayload<'_>,
    layout: ReviewedRuntimeLayout<'_>,
) -> Result<(PayloadParts, RuntimeParts), ManagedCandidateFailure> {
    match payload.prepare_reviewed_runtime(layout) {
        Ok(runtime) => {
            let runtime = runtime.into_parts();
            Ok((payload.into_parts(), runtime))
        }
        Err(error) => {
            // A payload that cannot be cleaned stays for the stage disposal to
            // report; the layout failure is what the caller needs to see.
            let _ = payload.discard();
            Err(ManagedCandidateFailure::Runtime(error))
        }
    }
}

fn review_roles(
    roles: &[(ManagedRuntimeRole, &str)],
) -> Result<Vec<(ManagedRuntimeRole, String)>, ManagedCandidateFailure> {
    let mut reviewed: Vec<(ManagedRuntimeRole, String)> = Vec::with_capacity(roles.len());
    for (role, name) in roles {
        if !portable_runtime_name(name) || reviewed.iter().any(|(seen, _)| seen == role) {
            return Err(ManagedCandidateFailure::InvalidReview);
        }
        reviewed.push((*role, (*name).to_owned()));
    }
    Ok(reviewed)
}

fn open_reviewed_runtime_file(
    runtime: &Dir,
    reviewed: &PlannedRuntimeFile,
) -> Result<fs::File, RuntimeFault> {
    let mut options = OpenOptions::new();
    options.read(true).follow(FollowSymlinks::No);
    let file = runtime
        .open_with(&reviewed.name, &options)
        .map_err(|error| {
            if error.kind() == std::io::ErrorKind::NotFound {
                RuntimeFault::Missing
            } else {
                RuntimeFault::Changed
            }
        })?;
    let metadata = file.metadata().map_err(|_| RuntimeFault::Io)?;
    validate_runtime_file(&metadata, reviewed.mode).map_err(|_| RuntimeFault::Changed)?;
    let mut file = file.into_std();
    transfer_verified(&mut file, std::io::sink(), reviewed.integrity)
        .map_err(|_| RuntimeFault::Changed)?;
    file.seek(SeekFrom::Start(0))
        .map_err(|_| RuntimeFault::Io)?;
    Ok(file)
}

fn ownership_fault(error: &ManagedArtifactError) -> RuntimeFault {
    match error {
        ManagedArtifactError::Io
        | ManagedArtifactError::Busy
        | ManagedArtifactError::Unavailable => RuntimeFault::Io,
        ManagedArtifactError::UnsafeStorage | ManagedArtifactError::Transfer(_) => {
            RuntimeFault::Ownership
        }
    }
}

/// Held, revalidated capability for one immutable published runtime version.
///
/// While it lives, the version's shared use lock is held, so the version
/// cannot be removed; a host keeps it for as long as it runs the version's
/// executables (a job for its whole life).
pub struct PublishedManagedRuntime {
    identity: ManagedRuntimeIdentity,
    directory: Dir,
    directory_path: PathBuf,
    files: Vec<PublishedRuntimeFile>,
    manifest_sha256: String,
    _use_lock: HeldFileLock,
}

impl fmt::Debug for PublishedManagedRuntime {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("PublishedManagedRuntime")
            .field("identity", &self.identity)
            .field("manifest_sha256", &self.manifest_sha256)
            .finish_non_exhaustive()
    }
}

impl PublishedManagedRuntime {
    /// Immutable component/version identity selected by reviewed policy.
    #[must_use]
    pub fn identity(&self) -> &ManagedRuntimeIdentity {
        &self.identity
    }

    /// Exact flat filenames in this immutable runtime version.
    #[must_use]
    pub fn reviewed_names(&self) -> Vec<&str> {
        self.files.iter().map(|file| file.name.as_str()).collect()
    }

    /// The absolute path of one reviewed file of this version, for running
    /// it by explicit path; `None` for a name outside the version.
    ///
    /// Every file's size and SHA-256 matched the version manifest when this
    /// capability was opened, and the manifest's own SHA-256 matched the
    /// selection pointer, so the version is identified by digest, not by
    /// path (known limit L-006).
    #[must_use]
    pub fn file_path(&self, name: &str) -> Option<PathBuf> {
        self.files
            .iter()
            .any(|file| file.name == name)
            .then(|| self.directory_path.join(name))
    }

    /// The SHA-256 of the version manifest, which names every file's size,
    /// SHA-256 and mode: the version's content identity.
    #[must_use]
    pub fn manifest_sha256(&self) -> &str {
        &self.manifest_sha256
    }

    /// Opens and rehashes one reviewed runtime file without following links.
    ///
    /// # Errors
    ///
    /// Rejects unknown, changed, linked or permission-altered files.
    pub fn open_reviewed_file(&self, name: &str) -> Result<fs::File, ManagedArtifactError> {
        let reviewed = self
            .files
            .iter()
            .find(|file| file.name == name)
            .ok_or(ManagedArtifactError::UnsafeStorage)?;
        validate_published_contents(&self.directory, &self.files)?;
        let mut options = OpenOptions::new();
        options.read(true).follow(FollowSymlinks::No);
        let file = self
            .directory
            .open_with(name, &options)
            .map_err(|_| ManagedArtifactError::UnsafeStorage)?;
        let metadata = file.metadata().map_err(|_| ManagedArtifactError::Io)?;
        validate_runtime_file(&metadata, reviewed.mode)?;
        let mut file = file.into_std();
        transfer_verified(&mut file, std::io::sink(), reviewed.integrity)
            .map_err(ManagedArtifactError::Transfer)?;
        file.seek(SeekFrom::Start(0))
            .map_err(|_| ManagedArtifactError::Io)?;
        Ok(file)
    }
}

pub(crate) struct PublishedRuntimeFile {
    pub(crate) name: String,
    integrity: ArtifactIntegrity,
    mode: RuntimeFileMode,
}

#[derive(Clone, Copy, Eq, PartialEq)]
pub(crate) enum ManagedPublicationBoundary {
    VersionPublished,
    PointerPrepared,
    PointerReplaced,
}

#[derive(Clone, Copy, Eq, PartialEq)]
pub(crate) enum ManagedRemovalBoundary {
    PayloadFiles,
    UseLock,
    VersionManifest,
}

enum ExclusiveVersionUse {
    Acquired(Option<HeldFileLock>),
    InUse,
}

/// A component's selection pointer: the selected version, the SHA-256 of
/// its manifest, and the version selected immediately before it, which a
/// rollback returns to.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct CurrentPointer {
    pub(crate) identity: ManagedRuntimeIdentity,
    pub(crate) manifest_sha256: String,
    pub(crate) previous: Option<PreviousPointer>,
}

/// The version a selection pointer records as selected before it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct PreviousPointer {
    pub(crate) identity: ManagedRuntimeIdentity,
    pub(crate) manifest_sha256: String,
}

/// The domain's canonical key rule: a safe single path segment.
pub(crate) fn canonical_managed_key(value: &str) -> bool {
    is_canonical_managed_key(value)
}

pub(crate) fn validate_install_guard(
    guard: &ManagedInstallGuard,
    root: &Dir,
    root_path: &Path,
) -> Result<(), ManagedRuntimePublicationError> {
    if guard.root_path != root_path {
        return Err(ManagedRuntimePublicationError::Storage(
            ManagedArtifactError::UnsafeStorage,
        ));
    }
    validate_same_held_directory(&guard.root, root)
        .map_err(map_private_error)
        .map_err(ManagedRuntimePublicationError::Storage)
}

/// Opens one of the store's own folders (`versions-v1`, `current-v1`) under
/// the install guard, creating it when it is absent and finishing it when a
/// killed install left it without a complete marker (P13 PR 7).
fn open_or_create_managed_directory(
    root: &Dir,
    root_path: &Path,
    name: &str,
    identity: &[u8],
    faults: &FaultPlan,
) -> Result<Dir, ManagedArtifactError> {
    let folder = if name == VERSIONS {
        ManagedFolder::Versions
    } else {
        ManagedFolder::Current
    };
    let exists = root
        .try_exists(name)
        .map_err(|_| ManagedArtifactError::Io)?;
    if !exists {
        #[allow(unused_mut, reason = "Unix configures the creation mode")]
        let mut builder = DirBuilder::new();
        #[cfg(unix)]
        builder.mode(0o700);
        root.create_dir_with(name, &builder)
            .map_err(|_| ManagedArtifactError::Io)?;
        faults.reach(FaultPoint::ManagedDirectoryCreated);
        faults.trace(ManagedTrace::Step(ManagedStep::FolderCreated(folder)));
        flush_directory(root, ManagedFolder::Root, faults)?;
    }
    let directory = root
        .open_dir_nofollow(name)
        .map_err(|_| ManagedArtifactError::UnsafeStorage)?;
    validate_private_root(&root_path.join(name), &directory).map_err(map_private_error)?;
    if !exists {
        write_marker(&directory, DIRECTORY_MARKER, identity, faults)?;
        flush_directory(&directory, folder, faults)?;
    } else if check_marker(&directory, DIRECTORY_MARKER, identity).is_err()
        && interrupted_creation(&directory, DIRECTORY_MARKER, identity)?
    {
        finish_interrupted_creation(&directory, DIRECTORY_MARKER, identity, faults)?;
        flush_directory(&directory, folder, faults)?;
    }
    drop(directory);
    open_managed_directory(root, root_path, name, identity)
}

/// Opens one of the store's own folders for reading: `None` when it is
/// absent, or when its creation was interrupted before its marker was
/// complete (it holds nothing yet); otherwise it must be the private folder
/// its marker proves.
pub(crate) fn open_readable_managed_directory(
    root: &Dir,
    root_path: &Path,
    name: &str,
    identity: &[u8],
) -> Result<Option<Dir>, ManagedArtifactError> {
    if !root
        .try_exists(name)
        .map_err(|_| ManagedArtifactError::Io)?
    {
        return Ok(None);
    }
    match open_managed_directory(root, root_path, name, identity) {
        Ok(directory) => Ok(Some(directory)),
        Err(error) => {
            let Ok(directory) = root.open_dir_nofollow(name) else {
                return Err(error);
            };
            if validate_private_root(&root_path.join(name), &directory).is_ok()
                && interrupted_creation(&directory, DIRECTORY_MARKER, identity)?
            {
                Ok(None)
            } else {
                Err(error)
            }
        }
    }
}

/// Whether `directory` is exactly what a creation killed before its marker
/// was complete leaves: no entry at all, or only `marker`, a single-link
/// regular file holding a strict prefix of `identity` (possibly nothing).
///
/// Every store folder is created, then its marker is created and written
/// and flushed, before anything else goes into it; so this shape proves the
/// folder is `VSift`'s own and empty, and nothing else is ever treated so.
pub(crate) fn interrupted_creation(
    directory: &Dir,
    marker: &str,
    identity: &[u8],
) -> Result<bool, ManagedArtifactError> {
    let mut entries = directory.entries().map_err(|_| ManagedArtifactError::Io)?;
    let Some(entry) = entries.next() else {
        return Ok(true);
    };
    let entry = entry.map_err(|_| ManagedArtifactError::Io)?;
    if entry.file_name() != marker || entries.next().is_some() {
        return Ok(false);
    }
    drop(entries);
    Ok(partial_marker(directory, marker, identity))
}

/// Whether `name` in `directory` is a single-link regular file holding a
/// strict prefix of `identity` (possibly nothing): a marker whose writing
/// was interrupted.
pub(crate) fn partial_marker(directory: &Dir, name: &str, identity: &[u8]) -> bool {
    let Ok(metadata) = directory.symlink_metadata(name) else {
        return false;
    };
    if !metadata.is_file() || metadata.nlink() != 1 || metadata.len() >= identity.len() as u64 {
        return false;
    }
    let mut options = OpenOptions::new();
    options.read(true).follow(FollowSymlinks::No);
    let Ok(file) = directory.open_with(name, &options) else {
        return false;
    };
    let mut bytes = Vec::with_capacity(identity.len());
    if file
        .take(identity.len() as u64)
        .read_to_end(&mut bytes)
        .is_err()
    {
        return false;
    }
    bytes.len() < identity.len() && identity.starts_with(&bytes)
}

/// Finishes a folder whose creation was interrupted: removes its partial
/// marker, if any, and writes the whole marker.
fn finish_interrupted_creation(
    directory: &Dir,
    marker: &str,
    identity: &[u8],
    faults: &FaultPlan,
) -> Result<(), ManagedArtifactError> {
    match directory.symlink_metadata(marker) {
        Ok(metadata) => {
            validate_owned_regular_file(&metadata)?;
            directory
                .remove_file(marker)
                .map_err(|_| ManagedArtifactError::Io)?;
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(_) => return Err(ManagedArtifactError::UnsafeStorage),
    }
    write_marker(directory, marker, identity, faults)
}

/// Whether the crash campaign's negative control is on: a
/// `durability-campaign` build with `VSIFT_CAMPAIGN_NEGATIVE_CONTROL=1`
/// skips every folder flush and the flush of each runtime file before
/// publication, so a power loss can undo a reported command and leave a
/// published version with missing bytes, which the campaign must see (P13
/// PR 7). Never true in any other build.
fn managed_negative_control() -> bool {
    #[cfg(feature = "durability-campaign")]
    {
        std::env::var_os(MANAGED_NEGATIVE_CONTROL_VARIABLE).is_some_and(|value| value == "1")
    }
    #[cfg(not(feature = "durability-campaign"))]
    {
        false
    }
}

/// The session store's negative-control switch, read here too so one
/// campaign variable controls both stores.
#[cfg(feature = "durability-campaign")]
const MANAGED_NEGATIVE_CONTROL_VARIABLE: &str = "VSIFT_CAMPAIGN_NEGATIVE_CONTROL";

pub(crate) fn open_managed_directory(
    root: &Dir,
    root_path: &Path,
    name: &str,
    identity: &[u8],
) -> Result<Dir, ManagedArtifactError> {
    let directory = root
        .open_dir_nofollow(name)
        .map_err(|_| ManagedArtifactError::UnsafeStorage)?;
    validate_private_root(&root_path.join(name), &directory).map_err(map_private_error)?;
    check_marker(&directory, DIRECTORY_MARKER, identity)?;
    Ok(directory)
}

fn version_manifest(identity: &ManagedRuntimeIdentity, files: &[PlannedRuntimeFile]) -> Vec<u8> {
    let mut manifest = format!(
        "VSIFT-MANAGED-VERSION-v1\ncomponent={}\nversion={}\nfiles={}\n",
        identity.component(),
        identity.version(),
        files.len()
    );
    for file in files {
        let mode = match file.mode {
            RuntimeFileMode::PrivateData => "data",
            RuntimeFileMode::OwnerExecutable => "executable",
        };
        manifest.push_str("file=");
        manifest.push_str(&file.name);
        manifest.push('\t');
        manifest.push_str(&file.integrity.bytes().to_string());
        manifest.push('\t');
        manifest.push_str(&hex(&file.integrity.sha256()));
        manifest.push('\t');
        manifest.push_str(mode);
        manifest.push('\n');
    }
    manifest.into_bytes()
}

/// After a version is renamed into `versions-v1` (or found there): flushes
/// `versions-v1`, so the version survives a power loss before a pointer
/// names it.
fn version_published(
    versions: &Dir,
    faults: &FaultPlan,
) -> Result<(), ManagedRuntimePublicationError> {
    faults.reach(FaultPoint::ManagedVersionPublished);
    faults.trace(ManagedTrace::Step(ManagedStep::VersionPublished));
    flush_directory(versions, ManagedFolder::Versions, faults)
        .map_err(ManagedRuntimePublicationError::Storage)
}

/// Writes a runtime's manifest and use lock, then flushes the runtime
/// folder, so every entry of the version is durable before it is published.
fn prepare_version_metadata(
    runtime: &Dir,
    manifest: &[u8],
    faults: &FaultPlan,
) -> Result<(), ManagedRuntimePublicationError> {
    write_marker(runtime, VERSION_MANIFEST, manifest, faults)
        .map_err(ManagedRuntimePublicationError::Storage)?;
    if let Err(error) = write_marker(runtime, VERSION_USE_LOCK, USE_LOCK_IDENTITY, faults) {
        runtime
            .remove_file(VERSION_MANIFEST)
            .map_err(|_| ManagedRuntimePublicationError::Storage(ManagedArtifactError::Io))?;
        return Err(ManagedRuntimePublicationError::Storage(error));
    }
    flush_directory(runtime, ManagedFolder::Runtime, faults)
        .map_err(ManagedRuntimePublicationError::Storage)
}

fn remove_version_metadata(runtime: &Dir) -> Result<(), ManagedRuntimePublicationError> {
    for name in [VERSION_MANIFEST, VERSION_USE_LOCK] {
        runtime
            .remove_file(name)
            .map_err(|_| ManagedRuntimePublicationError::Storage(ManagedArtifactError::Io))?;
    }
    Ok(())
}

pub(crate) fn parse_version_manifest(
    bytes: &[u8],
) -> Result<(ManagedRuntimeIdentity, Vec<PublishedRuntimeFile>), ManagedRuntimePublicationError> {
    let text = std::str::from_utf8(bytes).map_err(|_| {
        ManagedRuntimePublicationError::Storage(ManagedArtifactError::UnsafeStorage)
    })?;
    let mut lines = text.lines();
    if lines.next() != Some("VSIFT-MANAGED-VERSION-v1") {
        return Err(ManagedRuntimePublicationError::Storage(
            ManagedArtifactError::UnsafeStorage,
        ));
    }
    let component = required_metadata_value(lines.next(), "component=")?;
    let version = required_metadata_value(lines.next(), "version=")?;
    let identity = ManagedRuntimeIdentity::new(component, version).map_err(|_| {
        ManagedRuntimePublicationError::Storage(ManagedArtifactError::UnsafeStorage)
    })?;
    let count = required_metadata_value(lines.next(), "files=")?
        .parse::<usize>()
        .map_err(|_| {
            ManagedRuntimePublicationError::Storage(ManagedArtifactError::UnsafeStorage)
        })?;
    if count == 0 || count > MAX_RUNTIME_FILES {
        return Err(ManagedRuntimePublicationError::Storage(
            ManagedArtifactError::UnsafeStorage,
        ));
    }
    let mut names = HashSet::with_capacity(count);
    let mut files = Vec::with_capacity(count);
    for line in lines {
        let Some(value) = line.strip_prefix("file=") else {
            return Err(ManagedRuntimePublicationError::Storage(
                ManagedArtifactError::UnsafeStorage,
            ));
        };
        let mut fields = value.split('\t');
        let (Some(name), Some(bytes), Some(sha256), Some(mode), None) = (
            fields.next(),
            fields.next(),
            fields.next(),
            fields.next(),
            fields.next(),
        ) else {
            return Err(ManagedRuntimePublicationError::Storage(
                ManagedArtifactError::UnsafeStorage,
            ));
        };
        if !portable_runtime_name(name) || !names.insert(name.to_ascii_lowercase()) {
            return Err(ManagedRuntimePublicationError::Storage(
                ManagedArtifactError::UnsafeStorage,
            ));
        }
        let bytes = bytes.parse::<u64>().map_err(|_| {
            ManagedRuntimePublicationError::Storage(ManagedArtifactError::UnsafeStorage)
        })?;
        let integrity = ArtifactIntegrity::from_sha256_hex(bytes, sha256).map_err(|_| {
            ManagedRuntimePublicationError::Storage(ManagedArtifactError::UnsafeStorage)
        })?;
        let mode = match mode {
            "data" => RuntimeFileMode::PrivateData,
            "executable" => RuntimeFileMode::OwnerExecutable,
            _ => {
                return Err(ManagedRuntimePublicationError::Storage(
                    ManagedArtifactError::UnsafeStorage,
                ));
            }
        };
        files.push(PublishedRuntimeFile {
            name: name.to_owned(),
            integrity,
            mode,
        });
    }
    if files.len() != count || !text.ends_with('\n') {
        return Err(ManagedRuntimePublicationError::Storage(
            ManagedArtifactError::UnsafeStorage,
        ));
    }
    Ok((identity, files))
}

fn required_metadata_value<'a>(
    line: Option<&'a str>,
    prefix: &str,
) -> Result<&'a str, ManagedRuntimePublicationError> {
    line.and_then(|value| value.strip_prefix(prefix)).ok_or(
        ManagedRuntimePublicationError::Storage(ManagedArtifactError::UnsafeStorage),
    )
}

fn open_published_runtime(
    root_path: &Path,
    versions: &Dir,
    identity: &ManagedRuntimeIdentity,
    expected_manifest: &[u8],
    planned: &[PlannedRuntimeFile],
) -> Result<PublishedManagedRuntime, ManagedRuntimePublicationError> {
    let published =
        open_published_runtime_from_manifest(root_path, versions, identity.clone(), None)?;
    let observed = read_private_regular_file(
        &published.directory,
        VERSION_MANIFEST,
        MAX_VERSION_METADATA_BYTES,
    )
    .map_err(ManagedRuntimePublicationError::Storage)?;
    if observed != expected_manifest {
        return Err(ManagedRuntimePublicationError::VersionConflict);
    }
    if published.files.len() != planned.len()
        || !published.files.iter().zip(planned).all(|(left, right)| {
            left.name == right.name && left.integrity == right.integrity && left.mode == right.mode
        })
    {
        return Err(ManagedRuntimePublicationError::VersionConflict);
    }
    Ok(published)
}

fn open_published_runtime_from_manifest(
    root_path: &Path,
    versions: &Dir,
    identity: ManagedRuntimeIdentity,
    expected_manifest_sha256: Option<&str>,
) -> Result<PublishedManagedRuntime, ManagedRuntimePublicationError> {
    let version_name = identity.version_directory_name();
    let directory = versions.open_dir_nofollow(&version_name).map_err(|_| {
        ManagedRuntimePublicationError::Storage(ManagedArtifactError::UnsafeStorage)
    })?;
    let directory_path = root_path.join(VERSIONS).join(&version_name);
    validate_private_root(&directory_path, &directory)
        .map_err(map_private_error)
        .map_err(ManagedRuntimePublicationError::Storage)?;
    let manifest =
        read_private_regular_file(&directory, VERSION_MANIFEST, MAX_VERSION_METADATA_BYTES)
            .map_err(ManagedRuntimePublicationError::Storage)?;
    let manifest_sha256 = sha256_hex(&manifest);
    if expected_manifest_sha256.is_some_and(|expected| manifest_sha256 != expected) {
        return Err(ManagedRuntimePublicationError::Storage(
            ManagedArtifactError::UnsafeStorage,
        ));
    }
    let (observed_identity, files) = parse_version_manifest(&manifest)?;
    if observed_identity != identity {
        return Err(ManagedRuntimePublicationError::Storage(
            ManagedArtifactError::UnsafeStorage,
        ));
    }
    // The names, kinds and modes first; the bytes are hashed once, after
    // the use lock is held, so a version is never hashed twice per open.
    validate_version_contents(&directory, &files, false, ContentCheck::Layout)
        .map_err(ManagedRuntimePublicationError::Storage)?;
    let use_lock =
        open_version_use_lock(&directory).map_err(ManagedRuntimePublicationError::Storage)?;
    let use_lock = HeldFileLock::try_shared(use_lock).map_err(|error| match error {
        fs::TryLockError::WouldBlock => {
            ManagedRuntimePublicationError::Storage(ManagedArtifactError::Busy)
        }
        fs::TryLockError::Error(_) => {
            ManagedRuntimePublicationError::Storage(ManagedArtifactError::Io)
        }
    })?;
    validate_published_contents(&directory, &files)
        .map_err(ManagedRuntimePublicationError::Storage)?;
    Ok(PublishedManagedRuntime {
        identity,
        directory,
        directory_path,
        files,
        manifest_sha256,
        _use_lock: use_lock,
    })
}

fn validate_published_contents(
    directory: &Dir,
    files: &[PublishedRuntimeFile],
) -> Result<(), ManagedArtifactError> {
    validate_version_contents(directory, files, false, ContentCheck::LayoutAndBytes)
}

/// How much of a published version a check reads.
#[derive(Clone, Copy, Eq, PartialEq)]
pub(crate) enum ContentCheck {
    /// Ownership only, for removal: every entry is a reviewed or metadata
    /// name and a single-link regular file, and the markers are intact. A
    /// reviewed file may be missing and its mode or bytes may differ.
    Ownership,
    /// Names, kinds, link counts, modes and markers, every reviewed file
    /// present.
    Layout,
    /// The layout and every file's size and SHA-256.
    LayoutAndBytes,
}

pub(crate) fn validate_version_contents(
    directory: &Dir,
    files: &[PublishedRuntimeFile],
    allow_removing: bool,
    check: ContentCheck,
) -> Result<(), ManagedArtifactError> {
    let mut observed = HashSet::with_capacity(files.len() + 3);
    for entry in directory.entries().map_err(|_| ManagedArtifactError::Io)? {
        let entry = entry.map_err(|_| ManagedArtifactError::Io)?;
        let name = entry.file_name();
        let name = name.to_str().ok_or(ManagedArtifactError::UnsafeStorage)?;
        if name != VERSION_MANIFEST
            && name != VERSION_USE_LOCK
            && !(allow_removing && name == VERSION_REMOVING)
            && !files.iter().any(|file| file.name == name)
        {
            return Err(ManagedArtifactError::UnsafeStorage);
        }
        if !observed.insert(name.to_owned()) {
            return Err(ManagedArtifactError::UnsafeStorage);
        }
        let metadata = directory
            .symlink_metadata(name)
            .map_err(|_| ManagedArtifactError::UnsafeStorage)?;
        if name == VERSION_MANIFEST || name == VERSION_USE_LOCK || name == VERSION_REMOVING {
            validate_private_regular_metadata(&metadata)?;
        } else {
            let reviewed = files
                .iter()
                .find(|file| file.name == name)
                .ok_or(ManagedArtifactError::UnsafeStorage)?;
            if check == ContentCheck::Ownership {
                validate_owned_regular_file(&metadata)?;
            } else {
                validate_runtime_file(&metadata, reviewed.mode)?;
            }
        }
    }
    let complete = check == ContentCheck::Ownership || allow_removing;
    if (!complete && observed.len() != files.len() + 2)
        || (allow_removing && observed.len() < 2)
        || !observed.contains(VERSION_MANIFEST)
        || (!allow_removing && !observed.contains(VERSION_USE_LOCK))
        || (allow_removing && !observed.contains(VERSION_REMOVING))
    {
        return Err(ManagedArtifactError::UnsafeStorage);
    }
    if observed.contains(VERSION_USE_LOCK) {
        check_marker(directory, VERSION_USE_LOCK, USE_LOCK_IDENTITY)?;
    }
    if allow_removing {
        check_marker(directory, VERSION_REMOVING, REMOVING_IDENTITY)?;
    }
    if check != ContentCheck::LayoutAndBytes {
        return Ok(());
    }
    for reviewed in files {
        if allow_removing
            && !directory
                .try_exists(&reviewed.name)
                .map_err(|_| ManagedArtifactError::Io)?
        {
            continue;
        }
        let mut options = OpenOptions::new();
        options.read(true).follow(FollowSymlinks::No);
        let file = directory
            .open_with(&reviewed.name, &options)
            .map_err(|_| ManagedArtifactError::UnsafeStorage)?;
        let metadata = file.metadata().map_err(|_| ManagedArtifactError::Io)?;
        validate_runtime_file(&metadata, reviewed.mode)?;
        transfer_verified(file.into_std(), std::io::sink(), reviewed.integrity)
            .map_err(ManagedArtifactError::Transfer)?;
    }
    Ok(())
}

fn remove_managed_version_files(
    directory: &Dir,
    files: &[PublishedRuntimeFile],
    fault: Option<ManagedRemovalBoundary>,
    faults: &FaultPlan,
) -> Result<(), ManagedArtifactError> {
    for file in files {
        match directory.symlink_metadata(&file.name) {
            Ok(metadata) => {
                validate_owned_regular_file(&metadata)?;
                directory
                    .remove_file(&file.name)
                    .map_err(|_| ManagedArtifactError::Io)?;
                faults.reach(FaultPoint::ManagedVersionFileRemoved);
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => return Err(ManagedArtifactError::UnsafeStorage),
        }
    }
    if fault == Some(ManagedRemovalBoundary::PayloadFiles) {
        return Err(ManagedArtifactError::Io);
    }
    remove_known_regular_file_if_present(directory, VERSION_USE_LOCK)?;
    faults.reach(FaultPoint::ManagedUseLockRemoved);
    if fault == Some(ManagedRemovalBoundary::UseLock) {
        return Err(ManagedArtifactError::Io);
    }
    remove_known_regular_file_if_present(directory, VERSION_MANIFEST)?;
    faults.reach(FaultPoint::ManagedManifestRemoved);
    if fault == Some(ManagedRemovalBoundary::VersionManifest) {
        return Err(ManagedArtifactError::Io);
    }
    remove_known_regular_file_if_present(directory, VERSION_REMOVING)?;
    faults.reach(FaultPoint::ManagedTombstoneRemoved);
    if directory
        .entries()
        .map_err(|_| ManagedArtifactError::Io)?
        .next()
        .is_some()
    {
        return Err(ManagedArtifactError::UnsafeStorage);
    }
    Ok(())
}

pub(crate) fn remove_known_regular_file_if_present(
    directory: &Dir,
    name: &str,
) -> Result<(), ManagedArtifactError> {
    match directory.symlink_metadata(name) {
        Ok(metadata) => {
            validate_private_regular_metadata(&metadata)?;
            directory
                .remove_file(name)
                .map_err(|_| ManagedArtifactError::Io)
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(_) => Err(ManagedArtifactError::UnsafeStorage),
    }
}

/// Finishes a tombstone a removal killed between creating it and writing it
/// left holding only the start of its bytes (P13 PR 7). It was created
/// under the exclusive use lock, and since then every opener has refused the
/// version, so nothing can hold it; a whole tombstone is left as it is.
fn finish_partial_tombstone(
    directory: &Dir,
    faults: &FaultPlan,
) -> Result<(), ManagedRuntimePublicationError> {
    if !partial_marker(directory, VERSION_REMOVING, REMOVING_IDENTITY) {
        return Ok(());
    }
    directory
        .remove_file(VERSION_REMOVING)
        .map_err(|_| ManagedRuntimePublicationError::Storage(ManagedArtifactError::Io))?;
    write_tombstone(directory, faults)
}

/// Writes a version's removal tombstone and flushes the version's folder,
/// so the tombstone is durable before any of its files is removed.
fn write_tombstone(
    directory: &Dir,
    faults: &FaultPlan,
) -> Result<(), ManagedRuntimePublicationError> {
    write_marker(directory, VERSION_REMOVING, REMOVING_IDENTITY, faults)
        .map_err(ManagedRuntimePublicationError::Storage)?;
    faults.reach(FaultPoint::ManagedTombstoneWritten);
    faults.trace(ManagedTrace::Step(ManagedStep::TombstoneWritten));
    flush_directory(directory, ManagedFolder::Version, faults)
        .map_err(ManagedRuntimePublicationError::Storage)
}

/// Removes an emptied version folder and flushes `versions-v1`, so a
/// reported removal survives a power loss.
fn remove_version_folder(
    versions: &Dir,
    version_name: &str,
    faults: &FaultPlan,
) -> Result<ManagedVersionRemovalOutcome, ManagedRuntimePublicationError> {
    versions
        .remove_dir(version_name)
        .map_err(|_| ManagedRuntimePublicationError::Storage(ManagedArtifactError::Io))?;
    faults.reach(FaultPoint::ManagedVersionRemoved);
    faults.trace(ManagedTrace::Step(ManagedStep::VersionRemoved));
    flush_directory(versions, ManagedFolder::Versions, faults)
        .map_err(ManagedRuntimePublicationError::Storage)?;
    Ok(ManagedVersionRemovalOutcome::Removed)
}

/// Flushes a store folder's entries, so a rename, creation or removal in it
/// survives a power loss once the command reports success (P13 PR 7).
///
/// On Unix the folder is reopened relative to its capability handle (on
/// Linux that handle can be an `O_PATH` descriptor, which cannot be flushed)
/// and `fsync`ed, the session store's durable-commit discipline (ADR 0020).
/// Windows offers no directory flush through a safe standard handle: NTFS
/// journals the change but gives no flush point here, and managed
/// installation is not available there (ADR 0023 decision E), so this is a
/// no-op. The durability claim is qualified on Ubuntu 24.04 with ext4 only.
/// The crash campaign's negative control skips every flush.
#[cfg_attr(
    not(unix),
    allow(
        clippy::unnecessary_wraps,
        reason = "only Unix can fail to flush a folder"
    )
)]
pub(crate) fn flush_directory(
    directory: &Dir,
    folder: ManagedFolder,
    faults: &FaultPlan,
) -> Result<(), ManagedArtifactError> {
    faults.trace(ManagedTrace::Flushed(folder));
    if managed_negative_control() {
        return Ok(());
    }
    #[cfg(unix)]
    {
        directory
            .open(".")
            .and_then(|handle| handle.sync_all())
            .map_err(|_| ManagedArtifactError::Io)
    }
    #[cfg(not(unix))]
    {
        let _ = directory;
        Ok(())
    }
}

fn finish_manifestless_removal(
    directory: &Dir,
    faults: &FaultPlan,
) -> Result<bool, ManagedArtifactError> {
    if directory
        .try_exists(VERSION_MANIFEST)
        .map_err(|_| ManagedArtifactError::Io)?
    {
        return Ok(false);
    }
    let mut entries = directory.entries().map_err(|_| ManagedArtifactError::Io)?;
    let Some(entry) = entries.next() else {
        return Ok(true);
    };
    let entry = entry.map_err(|_| ManagedArtifactError::Io)?;
    let name = entry
        .file_name()
        .to_str()
        .ok_or(ManagedArtifactError::UnsafeStorage)?
        .to_owned();
    if name != VERSION_REMOVING || entries.next().is_some() {
        return Err(ManagedArtifactError::UnsafeStorage);
    }
    check_marker(directory, VERSION_REMOVING, REMOVING_IDENTITY)?;
    directory
        .remove_file(VERSION_REMOVING)
        .map_err(|_| ManagedArtifactError::Io)?;
    faults.reach(FaultPoint::ManagedTombstoneRemoved);
    Ok(true)
}

fn try_exclusive_version_use(
    directory: &Dir,
    removing: bool,
) -> Result<ExclusiveVersionUse, ManagedRuntimePublicationError> {
    if removing
        && !directory
            .try_exists(VERSION_USE_LOCK)
            .map_err(|_| ManagedRuntimePublicationError::Storage(ManagedArtifactError::Io))?
    {
        return Ok(ExclusiveVersionUse::Acquired(None));
    }
    let lock = open_version_use_lock(directory).map_err(ManagedRuntimePublicationError::Storage)?;
    match HeldFileLock::try_exclusive(lock) {
        Ok(held) => Ok(ExclusiveVersionUse::Acquired(Some(held))),
        Err(fs::TryLockError::WouldBlock) => Ok(ExclusiveVersionUse::InUse),
        Err(fs::TryLockError::Error(_)) => Err(ManagedRuntimePublicationError::Storage(
            ManagedArtifactError::Io,
        )),
    }
}

pub(crate) fn open_version_use_lock(directory: &Dir) -> Result<fs::File, ManagedArtifactError> {
    let mut options = OpenOptions::new();
    options.read(true).write(true).follow(FollowSymlinks::No);
    let lock = directory
        .open_with(VERSION_USE_LOCK, &options)
        .map_err(|_| ManagedArtifactError::UnsafeStorage)?;
    let metadata = lock.metadata().map_err(|_| ManagedArtifactError::Io)?;
    validate_private_regular_metadata(&metadata)?;
    check_marker(directory, VERSION_USE_LOCK, USE_LOCK_IDENTITY)?;
    Ok(lock.into_std())
}

fn write_current_pointer(
    current: &Dir,
    identity: &ManagedRuntimeIdentity,
    manifest: &[u8],
    fault: Option<ManagedPublicationBoundary>,
    faults: &FaultPlan,
) -> Result<(), ManagedRuntimePublicationError> {
    let pending_name = identity.pending_name();
    if current
        .try_exists(&pending_name)
        .map_err(|_| ManagedRuntimePublicationError::Storage(ManagedArtifactError::Io))?
    {
        let metadata = current.symlink_metadata(&pending_name).map_err(|_| {
            ManagedRuntimePublicationError::Storage(ManagedArtifactError::UnsafeStorage)
        })?;
        validate_private_regular_metadata(&metadata)
            .map_err(ManagedRuntimePublicationError::Storage)?;
        current
            .remove_file(&pending_name)
            .map_err(|_| ManagedRuntimePublicationError::Storage(ManagedArtifactError::Io))?;
    }
    let previous = previous_selection(current, identity);
    let mut pointer = format!(
        "{POINTER_HEADER_V2}\ncomponent={}\nversion={}\nmanifest_sha256={}\n",
        identity.component(),
        identity.version(),
        sha256_hex(manifest)
    );
    if let Some(previous) = previous {
        pointer.push_str("previous_version=");
        pointer.push_str(previous.identity.version());
        pointer.push_str("\nprevious_manifest_sha256=");
        pointer.push_str(&previous.manifest_sha256);
        pointer.push('\n');
    }
    write_marker(current, &pending_name, pointer.as_bytes(), faults)
        .map_err(ManagedRuntimePublicationError::Storage)?;
    faults.reach(FaultPoint::ManagedPointerPrepared);
    inject_publication_fault(fault, ManagedPublicationBoundary::PointerPrepared)?;
    // Replacing the pointer is refused while another handle holds the old one
    // without delete sharing, as a scanner can (#439): tried again within a
    // bound.
    rename_retrying_transient_refusals(TRANSIENT_RENAME_WAIT, is_transient_rename_refusal, || {
        current.rename(&pending_name, current, identity.current_name())
    })
    .map_err(|_| ManagedRuntimePublicationError::Storage(ManagedArtifactError::Io))?;
    faults.reach(FaultPoint::ManagedPointerReplaced);
    faults.trace(ManagedTrace::Step(ManagedStep::PointerReplaced));
    flush_directory(current, ManagedFolder::Current, faults)
        .map_err(ManagedRuntimePublicationError::Storage)?;
    inject_publication_fault(fault, ManagedPublicationBoundary::PointerReplaced)
}

/// Renames a stage's runtime copy into `versions-v1` as `version_name`.
///
/// Windows refuses the folder's rename while anything holds a file in it open,
/// as a scanner can a moment after the smoke ran the files (#439); that refusal
/// is tried again within a bound.
fn publish_runtime_folder(stage: &Dir, versions: &Dir, version_name: &str) -> std::io::Result<()> {
    rename_retrying_transient_refusals(TRANSIENT_RENAME_WAIT, is_transient_rename_refusal, || {
        stage.rename(RUNTIME, versions, version_name)
    })
}

/// The first line of a selection pointer written before P13 PR 6: the
/// selection only.
const POINTER_HEADER_V1: &str = "VSIFT-MANAGED-POINTER-v1";
/// The first line of a selection pointer since P13 PR 6: the selection and,
/// optionally, the version selected before it.
const POINTER_HEADER_V2: &str = "VSIFT-MANAGED-POINTER-v2";

/// The version a new pointer for `identity` records as previous: the one
/// selected now when it differs, or the one the current pointer already
/// records when `identity` is selected again. A pointer that cannot be read
/// records nothing, because nothing in it can be trusted.
fn previous_selection(current: &Dir, identity: &ManagedRuntimeIdentity) -> Option<PreviousPointer> {
    let existing = read_current_pointer(current, &identity.current_name()).ok()?;
    if existing.identity == *identity {
        existing.previous
    } else {
        Some(PreviousPointer {
            identity: existing.identity,
            manifest_sha256: existing.manifest_sha256,
        })
    }
}

fn is_sha256_hex(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

pub(crate) fn read_current_pointer(
    current: &Dir,
    name: &str,
) -> Result<CurrentPointer, ManagedRuntimePublicationError> {
    let unsafe_pointer =
        || ManagedRuntimePublicationError::Storage(ManagedArtifactError::UnsafeStorage);
    let bytes = read_private_regular_file(current, name, MAX_VERSION_METADATA_BYTES)
        .map_err(ManagedRuntimePublicationError::Storage)?;
    let text = std::str::from_utf8(&bytes).map_err(|_| unsafe_pointer())?;
    let mut lines = text.lines();
    let with_previous = match lines.next() {
        Some(POINTER_HEADER_V1) => false,
        Some(POINTER_HEADER_V2) => true,
        _ => return Err(unsafe_pointer()),
    };
    let component = required_metadata_value(lines.next(), "component=")?;
    let version = required_metadata_value(lines.next(), "version=")?;
    let manifest_sha256 = required_metadata_value(lines.next(), "manifest_sha256=")?;
    let identity = ManagedRuntimeIdentity::new(component, version).map_err(|_| unsafe_pointer())?;
    let previous = match (with_previous, lines.next()) {
        (_, None) => None,
        (false, Some(_)) => return Err(unsafe_pointer()),
        (true, Some(line)) => {
            let previous_version = required_metadata_value(Some(line), "previous_version=")?;
            let previous_sha256 =
                required_metadata_value(lines.next(), "previous_manifest_sha256=")?;
            let previous_identity = ManagedRuntimeIdentity::new(component, previous_version)
                .map_err(|_| unsafe_pointer())?;
            if previous_identity == identity || !is_sha256_hex(previous_sha256) {
                return Err(unsafe_pointer());
            }
            Some(PreviousPointer {
                identity: previous_identity,
                manifest_sha256: previous_sha256.to_owned(),
            })
        }
    };
    if lines.next().is_some() || !text.ends_with('\n') || !is_sha256_hex(manifest_sha256) {
        return Err(unsafe_pointer());
    }
    Ok(CurrentPointer {
        identity,
        manifest_sha256: manifest_sha256.to_owned(),
        previous,
    })
}

pub(crate) fn read_private_regular_file(
    directory: &Dir,
    name: &str,
    max_bytes: u64,
) -> Result<Vec<u8>, ManagedArtifactError> {
    let mut options = OpenOptions::new();
    options.read(true).follow(FollowSymlinks::No);
    let file = directory
        .open_with(name, &options)
        .map_err(|_| ManagedArtifactError::UnsafeStorage)?;
    let metadata = file.metadata().map_err(|_| ManagedArtifactError::Io)?;
    validate_private_regular_metadata(&metadata)?;
    if metadata.len() == 0 || metadata.len() > max_bytes {
        return Err(ManagedArtifactError::UnsafeStorage);
    }
    let capacity = usize::try_from(metadata.len()).map_err(|_| ManagedArtifactError::Io)?;
    let mut bytes = Vec::with_capacity(capacity);
    file.take(max_bytes + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| ManagedArtifactError::Io)?;
    if bytes.len() as u64 != metadata.len() {
        return Err(ManagedArtifactError::UnsafeStorage);
    }
    Ok(bytes)
}

pub(crate) fn validate_private_regular_metadata(
    metadata: &cap_std::fs::Metadata,
) -> Result<(), ManagedArtifactError> {
    if !metadata.is_file() || metadata.nlink() != 1 {
        return Err(ManagedArtifactError::UnsafeStorage);
    }
    #[cfg(unix)]
    if metadata.permissions().mode() & 0o777 != 0o600 {
        return Err(ManagedArtifactError::UnsafeStorage);
    }
    Ok(())
}

pub(crate) fn sha256_hex(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

fn inject_publication_fault(
    configured: Option<ManagedPublicationBoundary>,
    reached: ManagedPublicationBoundary,
) -> Result<(), ManagedRuntimePublicationError> {
    if configured == Some(reached) {
        Err(ManagedRuntimePublicationError::Storage(
            ManagedArtifactError::Io,
        ))
    } else {
        Ok(())
    }
}

/// A single-link regular file, whatever its mode: what proves a reviewed
/// name inside a positively owned version folder is `VSift`'s own file.
pub(crate) fn validate_owned_regular_file(
    metadata: &cap_std::fs::Metadata,
) -> Result<(), ManagedArtifactError> {
    if metadata.is_file() && metadata.nlink() == 1 {
        Ok(())
    } else {
        Err(ManagedArtifactError::UnsafeStorage)
    }
}

fn validate_runtime_file(
    metadata: &cap_std::fs::Metadata,
    mode: RuntimeFileMode,
) -> Result<(), ManagedArtifactError> {
    if !metadata.is_file() || metadata.nlink() != 1 {
        return Err(ManagedArtifactError::UnsafeStorage);
    }
    #[cfg(unix)]
    {
        let expected = match mode {
            RuntimeFileMode::PrivateData => 0o600,
            RuntimeFileMode::OwnerExecutable => 0o700,
        };
        if metadata.permissions().mode() & 0o777 != expected {
            return Err(ManagedArtifactError::UnsafeStorage);
        }
    }
    #[cfg(windows)]
    let _ = mode;
    Ok(())
}

/// Creates `name` and writes and flushes `expected` into it. A kill between
/// the creation and the write leaves an empty file, which every reader of a
/// marker treats as an interrupted creation (P13 PR 7).
fn write_marker(
    directory: &Dir,
    name: &str,
    expected: &[u8],
    faults: &FaultPlan,
) -> Result<(), ManagedArtifactError> {
    let mut options = OpenOptions::new();
    options
        .write(true)
        .create_new(true)
        .follow(FollowSymlinks::No);
    #[cfg(unix)]
    options.mode(0o600);
    let mut file = directory
        .open_with(name, &options)
        .map_err(|_| ManagedArtifactError::Io)?;
    faults.reach(FaultPoint::ManagedMarkerCreated);
    file.write_all(expected)
        .and_then(|()| file.sync_all())
        .map_err(|_| ManagedArtifactError::Io)
}

pub(crate) fn check_marker(
    directory: &Dir,
    name: &str,
    expected: &[u8],
) -> Result<(), ManagedArtifactError> {
    let mut options = OpenOptions::new();
    options.read(true).follow(FollowSymlinks::No);
    let mut file = directory
        .open_with(name, &options)
        .map_err(|_| ManagedArtifactError::UnsafeStorage)?;
    let metadata = file.metadata().map_err(|_| ManagedArtifactError::Io)?;
    if !metadata.is_file() || metadata.nlink() != 1 || metadata.len() != expected.len() as u64 {
        return Err(ManagedArtifactError::UnsafeStorage);
    }
    let mut bytes = vec![0_u8; expected.len()];
    file.read_exact(&mut bytes)
        .map_err(|_| ManagedArtifactError::UnsafeStorage)?;
    if bytes != expected {
        return Err(ManagedArtifactError::UnsafeStorage);
    }
    Ok(())
}

pub(crate) fn map_private_error(error: PrivateRootError) -> ManagedArtifactError {
    match error {
        PrivateRootError::Unavailable => ManagedArtifactError::Unavailable,
        // The managed store is not yet reachable from a host, so a
        // non-private root keeps the store's existing single unsafe-storage
        // outcome rather than growing a public variant no caller can see.
        PrivateRootError::UnsafeStorage | PrivateRootError::NotPrivate => {
            ManagedArtifactError::UnsafeStorage
        }
        PrivateRootError::Busy => ManagedArtifactError::Busy,
        PrivateRootError::Io => ManagedArtifactError::Io,
    }
}

fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut result = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        result.push(char::from(DIGITS[usize::from(byte >> 4)]));
        result.push(char::from(DIGITS[usize::from(byte & 0x0f)]));
    }
    result
}

#[cfg(test)]
mod tests {
    use std::{
        error::Error,
        fs,
        io::{Cursor, Read},
    };

    use sha2::{Digest, Sha256};
    use tar::{Builder, Header};
    use vsift_domain::ArtifactIntegrity;

    use super::{
        ArtifactTransferError, INSTALL_LOCK, MAX_MANAGED_KEY_BYTES, ManagedArtifactError,
        ManagedArtifactStore, ManagedInstallGuard, ManagedPayloadError, ManagedPublicationBoundary,
        ManagedRemovalBoundary, ManagedRuntimeIdentity, ManagedRuntimeLayoutError,
        ManagedRuntimePublicationError, ManagedVersionRemovalOutcome, PAYLOAD,
        PublishedManagedRuntime, RUNTIME, ReviewedArchiveFile, ReviewedPayloadArchive,
        ReviewedRuntimeAlias, ReviewedRuntimeLayout, TarInventoryError, VERSION_MANIFEST, VERSIONS,
        hex,
    };
    use crate::{ArchiveInventoryBounds, test_folder::TestFolder};

    /// Removed when it drops, also when a test fails before its own
    /// removal (#423).
    fn fixture_root() -> Result<TestFolder, Box<dyn Error>> {
        TestFolder::new("vsift-managed-test")
    }

    fn abc_integrity() -> Result<ArtifactIntegrity, Box<dyn Error>> {
        Ok(ArtifactIntegrity::from_sha256_hex(
            3,
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
        )?)
    }

    fn reviewed_tar() -> Result<(Vec<u8>, ArtifactIntegrity), Box<dyn Error>> {
        let mut archive = Builder::new(Vec::new());
        let mut header = Header::new_gnu();
        header.set_path("root/tool")?;
        header.set_size(3);
        header.set_mode(0o777);
        header.set_cksum();
        archive.append(&header, Cursor::new(b"abc"))?;
        let bytes = archive.into_inner()?;
        let digest = Sha256::digest(&bytes);
        let integrity = ArtifactIntegrity::from_sha256_hex(bytes.len() as u64, &hex(&digest))?;
        Ok((bytes, integrity))
    }

    fn selected_tool() -> Result<ReviewedArchiveFile<'static>, Box<dyn Error>> {
        Ok(ReviewedArchiveFile {
            path: "root/tool",
            integrity: abc_integrity()?,
        })
    }

    fn reviewed_bounds() -> Result<ArchiveInventoryBounds, Box<dyn Error>> {
        Ok(ArchiveInventoryBounds::new(2, 100)?)
    }

    #[test]
    fn installation_guard_is_exclusive_and_releases_without_retry() -> Result<(), Box<dyn Error>> {
        let parent = fixture_root()?;
        let result = (|| {
            let root = parent.join("managed");
            let first = ManagedArtifactStore::at(root.clone())?;
            let second = ManagedArtifactStore::at(root)?;
            let guard = first.try_install_guard()?;
            assert!(matches!(
                second.try_install_guard(),
                Err(ManagedArtifactError::Busy)
            ));
            drop(guard);
            let next = second.try_install_guard()?;
            drop(next);
            Ok::<(), Box<dyn Error>>(())
        })();
        fs::remove_dir_all(parent)?;
        result
    }

    #[test]
    fn linked_installation_lock_is_rejected_and_external_file_is_preserved()
    -> Result<(), Box<dyn Error>> {
        let parent = fixture_root()?;
        let result = (|| {
            let root = parent.join("managed");
            let store = ManagedArtifactStore::at(root.clone())?;
            drop(store.try_install_guard()?);
            let external = parent.join("external-lock-link");
            fs::hard_link(root.join(INSTALL_LOCK), &external)?;
            assert!(matches!(
                store.try_install_guard(),
                Err(ManagedArtifactError::UnsafeStorage)
            ));
            assert!(external.is_file());
            Ok::<(), Box<dyn Error>>(())
        })();
        fs::remove_dir_all(parent)?;
        result
    }

    #[cfg(unix)]
    #[test]
    fn non_private_installation_lock_mode_is_rejected() -> Result<(), Box<dyn Error>> {
        use std::os::unix::fs::PermissionsExt;

        let parent = fixture_root()?;
        let result = (|| {
            let root = parent.join("managed");
            let store = ManagedArtifactStore::at(root.clone())?;
            drop(store.try_install_guard()?);
            fs::set_permissions(root.join(INSTALL_LOCK), fs::Permissions::from_mode(0o644))?;
            assert!(matches!(
                store.try_install_guard(),
                Err(ManagedArtifactError::UnsafeStorage)
            ));
            Ok::<(), Box<dyn Error>>(())
        })();
        fs::remove_dir_all(parent)?;
        result
    }

    #[test]
    fn owned_payload_assembly_rechecks_selected_bytes_and_discards_only_selection()
    -> Result<(), Box<dyn Error>> {
        let parent = fixture_root()?;
        let result = (|| {
            let root = parent.join("managed");
            let store = ManagedArtifactStore::at(root.clone())?;
            let (bytes, integrity) = reviewed_tar()?;
            let artifact = store.import_verified(&bytes[..], integrity)?;
            let selected = [selected_tool()?];
            let payload = artifact.stage_reviewed_payload(
                ReviewedPayloadArchive::Tar {
                    max_tar_bytes: 10_000,
                },
                reviewed_bounds()?,
                &[],
                &selected,
            )?;
            assert_eq!(payload.selected_names(), ["tool"]);
            let mut observed = Vec::new();
            payload
                .open_selected_file("tool")?
                .read_to_end(&mut observed)?;
            assert_eq!(observed, b"abc");
            assert!(matches!(
                payload.open_selected_file("other"),
                Err(ManagedArtifactError::UnsafeStorage)
            ));
            fs::write(artifact.stage_path.join(PAYLOAD).join("tool"), b"abd")?;
            assert!(matches!(
                payload.open_selected_file("tool"),
                Err(ManagedArtifactError::Transfer(_))
            ));
            payload.discard()?;
            artifact.discard()?;
            assert_eq!(fs::read_dir(root)?.count(), 1);
            Ok::<(), Box<dyn Error>>(())
        })();
        fs::remove_dir_all(parent)?;
        result
    }

    #[test]
    fn reviewed_runtime_copies_selected_bytes_and_regular_alias_without_activation()
    -> Result<(), Box<dyn Error>> {
        let parent = fixture_root()?;
        let result = (|| {
            let store = ManagedArtifactStore::at(parent.join("managed"))?;
            let (archive, integrity) = reviewed_tar()?;
            let artifact = store.import_verified(&archive[..], integrity)?;
            let selected = [selected_tool()?];
            let payload = artifact.stage_reviewed_payload(
                ReviewedPayloadArchive::Tar {
                    max_tar_bytes: 10_000,
                },
                reviewed_bounds()?,
                &[],
                &selected,
            )?;
            let aliases = [ReviewedRuntimeAlias {
                name: "tool-alias",
                source_selected: "tool",
            }];
            let runtime = payload.prepare_reviewed_runtime(ReviewedRuntimeLayout {
                max_bytes: 6,
                aliases: &aliases,
                executables: &["tool"],
            })?;
            assert_eq!(runtime.reviewed_names(), ["tool", "tool-alias"]);
            runtime.recheck_all()?;
            let mut observed = Vec::new();
            runtime
                .open_reviewed_file("tool-alias")?
                .read_to_end(&mut observed)?;
            assert_eq!(observed, b"abc");
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                assert_eq!(
                    fs::metadata(artifact.stage_path.join(RUNTIME).join("tool"))?
                        .permissions()
                        .mode()
                        & 0o777,
                    0o700
                );
                assert_eq!(
                    fs::metadata(artifact.stage_path.join(RUNTIME).join("tool-alias"))?
                        .permissions()
                        .mode()
                        & 0o777,
                    0o600
                );
                fs::set_permissions(
                    artifact.stage_path.join(RUNTIME).join("tool"),
                    fs::Permissions::from_mode(0o600),
                )?;
                assert!(matches!(
                    runtime.open_reviewed_file("tool"),
                    Err(ManagedArtifactError::UnsafeStorage)
                ));
                fs::set_permissions(
                    artifact.stage_path.join(RUNTIME).join("tool"),
                    fs::Permissions::from_mode(0o700),
                )?;
            }
            fs::write(artifact.stage_path.join(RUNTIME).join("tool-alias"), b"abd")?;
            assert!(matches!(
                runtime.open_reviewed_file("tool-alias"),
                Err(ManagedArtifactError::Transfer(_))
            ));
            runtime.discard()?;
            assert!(!artifact.stage_path.join(RUNTIME).exists());
            payload.open_selected_file("tool")?;
            payload.discard()?;
            artifact.discard()?;
            Ok::<(), Box<dyn Error>>(())
        })();
        fs::remove_dir_all(parent)?;
        result
    }

    #[test]
    fn publication_selects_immutable_version_and_preserves_previous_version()
    -> Result<(), Box<dyn Error>> {
        let parent = fixture_root()?;
        let result = (|| {
            let store = ManagedArtifactStore::at(parent.join("managed"))?;
            let guard = store.try_install_guard()?;
            let (archive, integrity) = reviewed_tar()?;
            let first_identity = ManagedRuntimeIdentity::new("whisper-cli", "1.9.2-linux-x64")?;
            let first_artifact = store.import_verified(&archive[..], integrity)?;
            let selected = [selected_tool()?];
            let first_payload = first_artifact.stage_reviewed_payload(
                ReviewedPayloadArchive::Tar {
                    max_tar_bytes: 10_000,
                },
                reviewed_bounds()?,
                &[],
                &selected,
            )?;
            let mut first_runtime =
                first_payload.prepare_reviewed_runtime(ReviewedRuntimeLayout {
                    max_bytes: 3,
                    aliases: &[],
                    executables: &["tool"],
                })?;
            let published = first_runtime
                .publish_and_select(&guard, &first_identity)
                .map_err(|error| std::io::Error::other(format!("publish first: {error:?}")))?;
            assert_eq!(published.identity(), &first_identity);
            assert_eq!(published.reviewed_names(), ["tool"]);
            let mut observed = Vec::new();
            published
                .open_reviewed_file("tool")?
                .read_to_end(&mut observed)?;
            assert_eq!(observed, b"abc");
            first_runtime.discard()?;
            first_payload.discard()?;
            first_artifact.discard()?;

            let second_identity = ManagedRuntimeIdentity::new("whisper-cli", "1.9.3-linux-x64")?;
            let second_artifact = store.import_verified(&archive[..], integrity)?;
            let second_payload = second_artifact.stage_reviewed_payload(
                ReviewedPayloadArchive::Tar {
                    max_tar_bytes: 10_000,
                },
                reviewed_bounds()?,
                &[],
                &selected,
            )?;
            let mut second_runtime =
                second_payload.prepare_reviewed_runtime(ReviewedRuntimeLayout {
                    max_bytes: 3,
                    aliases: &[],
                    executables: &["tool"],
                })?;
            second_runtime
                .publish_and_select(&guard, &second_identity)
                .map_err(|error| std::io::Error::other(format!("publish second: {error:?}")))?;
            second_runtime.discard()?;
            second_payload.discard()?;
            second_artifact.discard()?;

            let current = store
                .open_selected_runtime("whisper-cli")?
                .ok_or("selected runtime missing")?;
            assert_eq!(current.identity(), &second_identity);
            published.open_reviewed_file("tool")?;
            let previous = store.open_published_runtime(&first_identity)?;
            assert_eq!(previous.identity(), &first_identity);
            previous.open_reviewed_file("tool")?;
            Ok::<(), Box<dyn Error>>(())
        })();
        fs::remove_dir_all(parent)?;
        result
    }

    #[test]
    fn interrupted_pointer_publication_preserves_selection_and_retry_is_idempotent()
    -> Result<(), Box<dyn Error>> {
        let parent = fixture_root()?;
        let result = (|| {
            let store = ManagedArtifactStore::at(parent.join("managed"))?;
            let guard = store.try_install_guard()?;
            let (archive, integrity) = reviewed_tar()?;
            let selected = [selected_tool()?];

            let publish = |identity: &ManagedRuntimeIdentity,
                           fault: Option<ManagedPublicationBoundary>|
             -> Result<(), Box<dyn Error>> {
                let artifact = store.import_verified(&archive[..], integrity)?;
                let payload = artifact.stage_reviewed_payload(
                    ReviewedPayloadArchive::Tar {
                        max_tar_bytes: 10_000,
                    },
                    reviewed_bounds()?,
                    &[],
                    &selected,
                )?;
                let mut runtime = payload.prepare_reviewed_runtime(ReviewedRuntimeLayout {
                    max_bytes: 3,
                    aliases: &[],
                    executables: &["tool"],
                })?;
                let outcome = runtime.publish_and_select_at_boundary(&guard, identity, fault);
                runtime.discard()?;
                payload.discard()?;
                artifact.discard()?;
                outcome.map(drop).map_err(Into::into)
            };

            let first = ManagedRuntimeIdentity::new("whisper-cli", "1.9.2-linux-x64")?;
            publish(&first, None)?;
            let second = ManagedRuntimeIdentity::new("whisper-cli", "1.9.3-linux-x64")?;
            let interrupted = publish(&second, Some(ManagedPublicationBoundary::PointerPrepared));
            assert!(matches!(
                interrupted,
                Err(error)
                    if error.downcast_ref::<ManagedRuntimePublicationError>().is_some()
            ));
            assert_eq!(
                store
                    .open_selected_runtime("whisper-cli")?
                    .ok_or("selected runtime missing")?
                    .identity(),
                &first
            );
            store.open_published_runtime(&second)?;

            publish(&second, None)?;
            assert_eq!(
                store
                    .open_selected_runtime("whisper-cli")?
                    .ok_or("selected runtime missing")?
                    .identity(),
                &second
            );

            let third = ManagedRuntimeIdentity::new("whisper-cli", "1.9.4-linux-x64")?;
            let committed_but_unreported =
                publish(&third, Some(ManagedPublicationBoundary::PointerReplaced));
            assert!(committed_but_unreported.is_err());
            assert_eq!(
                store
                    .open_selected_runtime("whisper-cli")?
                    .ok_or("selected runtime missing")?
                    .identity(),
                &third
            );
            publish(&third, None)?;
            Ok::<(), Box<dyn Error>>(())
        })();
        fs::remove_dir_all(parent)?;
        result
    }

    /// What another handle on a file lets others do while it is open.
    #[cfg(windows)]
    #[derive(Clone, Copy)]
    enum Sharing {
        /// Read, write and delete (the sharing `std` opens with).
        ReadWriteDelete,
        /// Read and write, not delete.
        ReadWrite,
    }

    /// Holds `path` open on another thread for `hold`, as a scanner does a
    /// moment after a file is written, and returns once it is held.
    #[cfg(windows)]
    fn hold_open_for(
        path: std::path::PathBuf,
        sharing: Sharing,
        hold: std::time::Duration,
    ) -> Result<std::thread::JoinHandle<()>, Box<dyn Error>> {
        use std::os::windows::fs::OpenOptionsExt as _;
        /// `FILE_SHARE_READ | FILE_SHARE_WRITE`.
        const READ_WRITE: u32 = 0x1 | 0x2;
        /// `FILE_SHARE_DELETE`.
        const DELETE: u32 = 0x4;
        let share_mode = match sharing {
            Sharing::ReadWriteDelete => READ_WRITE | DELETE,
            Sharing::ReadWrite => READ_WRITE,
        };
        let (opened, was_opened) = std::sync::mpsc::channel();
        let holder = std::thread::spawn(move || {
            let file = fs::OpenOptions::new()
                .read(true)
                .share_mode(share_mode)
                .open(&path);
            let _ = opened.send(file.is_ok());
            std::thread::sleep(hold);
            drop(file);
        });
        if was_opened.recv()? {
            Ok(holder)
        } else {
            Err("the file could not be held open".into())
        }
    }

    /// Windows refuses the runtime folder's rename while a file in it is open,
    /// whatever sharing the handle allows, and the pointer's replacement while
    /// the old pointer is held without delete sharing; a scanner does either for
    /// a moment just after the files are written (#439). Before the bounded
    /// retry each refusal failed the activation with a storage failure.
    #[cfg(windows)]
    #[test]
    fn a_publication_outlasts_a_file_held_open_for_a_moment() -> Result<(), Box<dyn Error>> {
        let hold = std::time::Duration::from_millis(300);
        let parent = fixture_root()?;
        let store = ManagedArtifactStore::at(parent.join("managed"))?;
        let guard = store.try_install_guard()?;
        let (archive, integrity) = reviewed_tar()?;
        let selected = [selected_tool()?];
        let publish = |identity: &ManagedRuntimeIdentity,
                       held: &dyn Fn(&std::path::Path) -> std::path::PathBuf,
                       sharing: Sharing|
         -> Result<(), Box<dyn Error>> {
            let artifact = store.import_verified(&archive[..], integrity)?;
            let payload = artifact.stage_reviewed_payload(
                ReviewedPayloadArchive::Tar {
                    max_tar_bytes: 10_000,
                },
                reviewed_bounds()?,
                &[],
                &selected,
            )?;
            let mut runtime = payload.prepare_reviewed_runtime(ReviewedRuntimeLayout {
                max_bytes: 3,
                aliases: &[],
                executables: &["tool"],
            })?;
            let holder = hold_open_for(held(&artifact.stage_path), sharing, hold)?;
            let published = runtime.publish_and_select(&guard, identity);
            holder.join().map_err(|_| "the holder thread failed")?;
            // The publication's own failure is the one reported; the fixture
            // folder removes what it leaves.
            published?;
            runtime.discard()?;
            payload.discard()?;
            artifact.discard()?;
            Ok(())
        };

        let first = ManagedRuntimeIdentity::new("whisper-cli", "1.9.2-windows-x64")?;
        publish(
            &first,
            &|stage: &std::path::Path| stage.join(RUNTIME).join("tool"),
            Sharing::ReadWriteDelete,
        )?;
        let second = ManagedRuntimeIdentity::new("whisper-cli", "1.9.3-windows-x64")?;
        let pointer = parent
            .join("managed")
            .join(super::CURRENT)
            .join(first.current_name());
        publish(
            &second,
            &|_: &std::path::Path| pointer.clone(),
            Sharing::ReadWrite,
        )?;

        assert_eq!(
            store
                .open_selected_runtime("whisper-cli")?
                .ok_or("selected runtime missing")?
                .identity(),
            &second
        );
        store.open_published_runtime(&first)?;
        drop(guard);
        drop(store);
        Ok(())
    }

    #[test]
    fn publication_rejects_guard_from_another_root_and_linked_version_manifest()
    -> Result<(), Box<dyn Error>> {
        let parent = fixture_root()?;
        let result = (|| {
            let root = parent.join("managed");
            let store = ManagedArtifactStore::at(root.clone())?;
            let other = ManagedArtifactStore::at(parent.join("other-managed"))?;
            let wrong_guard = other.try_install_guard()?;
            let (archive, integrity) = reviewed_tar()?;
            let selected = [selected_tool()?];
            let artifact = store.import_verified(&archive[..], integrity)?;
            let payload = artifact.stage_reviewed_payload(
                ReviewedPayloadArchive::Tar {
                    max_tar_bytes: 10_000,
                },
                reviewed_bounds()?,
                &[],
                &selected,
            )?;
            let mut runtime = payload.prepare_reviewed_runtime(ReviewedRuntimeLayout {
                max_bytes: 3,
                aliases: &[],
                executables: &["tool"],
            })?;
            let identity = ManagedRuntimeIdentity::new("whisper-cli", "1.9.2-linux-x64")?;
            assert!(matches!(
                runtime.publish_and_select(&wrong_guard, &identity),
                Err(ManagedRuntimePublicationError::Storage(
                    ManagedArtifactError::UnsafeStorage
                ))
            ));
            drop(wrong_guard);
            let guard = store.try_install_guard()?;
            runtime.publish_and_select(&guard, &identity)?;
            runtime.discard()?;
            payload.discard()?;
            artifact.discard()?;

            let manifest = root
                .join("versions-v1")
                .join("whisper-cli--1.9.2-linux-x64")
                .join(VERSION_MANIFEST);
            let external = parent.join("external-version-marker");
            fs::hard_link(&manifest, &external)?;
            assert!(matches!(
                store.open_published_runtime(&identity),
                Err(ManagedRuntimePublicationError::Storage(
                    ManagedArtifactError::UnsafeStorage
                ))
            ));
            assert!(external.is_file());
            Ok::<(), Box<dyn Error>>(())
        })();
        fs::remove_dir_all(parent)?;
        result
    }

    #[test]
    fn conflicting_version_identity_preserves_selected_runtime_and_candidate_cleanup()
    -> Result<(), Box<dyn Error>> {
        let parent = fixture_root()?;
        let result = (|| {
            let store = ManagedArtifactStore::at(parent.join("managed"))?;
            let guard = store.try_install_guard()?;
            let identity = ManagedRuntimeIdentity::new("whisper-cli", "1.9.2-linux-x64")?;
            let (archive, integrity) = reviewed_tar()?;
            let selected = [selected_tool()?];

            let first_artifact = store.import_verified(&archive[..], integrity)?;
            let first_payload = first_artifact.stage_reviewed_payload(
                ReviewedPayloadArchive::Tar {
                    max_tar_bytes: 10_000,
                },
                reviewed_bounds()?,
                &[],
                &selected,
            )?;
            let mut first_runtime =
                first_payload.prepare_reviewed_runtime(ReviewedRuntimeLayout {
                    max_bytes: 3,
                    aliases: &[],
                    executables: &["tool"],
                })?;
            first_runtime.publish_and_select(&guard, &identity)?;
            first_runtime.discard()?;
            first_payload.discard()?;
            first_artifact.discard()?;

            let candidate_artifact = store.import_verified(&archive[..], integrity)?;
            let candidate_payload = candidate_artifact.stage_reviewed_payload(
                ReviewedPayloadArchive::Tar {
                    max_tar_bytes: 10_000,
                },
                reviewed_bounds()?,
                &[],
                &selected,
            )?;
            let aliases = [ReviewedRuntimeAlias {
                name: "tool-copy",
                source_selected: "tool",
            }];
            let mut candidate_runtime =
                candidate_payload.prepare_reviewed_runtime(ReviewedRuntimeLayout {
                    max_bytes: 6,
                    aliases: &aliases,
                    executables: &["tool"],
                })?;
            assert!(matches!(
                candidate_runtime.publish_and_select(&guard, &identity),
                Err(ManagedRuntimePublicationError::VersionConflict)
            ));
            candidate_runtime.discard()?;
            candidate_payload.discard()?;
            candidate_artifact.discard()?;
            let current = store
                .open_selected_runtime("whisper-cli")?
                .ok_or("selected runtime missing")?;
            assert_eq!(current.identity(), &identity);
            assert_eq!(current.reviewed_names(), ["tool"]);
            Ok::<(), Box<dyn Error>>(())
        })();
        fs::remove_dir_all(parent)?;
        result
    }

    #[test]
    fn managed_runtime_identity_rejects_path_and_noncanonical_keys() {
        for (component, version) in [
            ("", "1"),
            ("Whisper", "1"),
            ("whisper/cli", "1"),
            ("whisper", "../1"),
            ("whisper", "1."),
        ] {
            assert!(matches!(
                ManagedRuntimeIdentity::new(component, version),
                Err(ManagedRuntimePublicationError::InvalidIdentity)
            ));
        }
        assert!(matches!(
            ManagedRuntimeIdentity::new("whisper", "a".repeat(MAX_MANAGED_KEY_BYTES + 1)),
            Err(ManagedRuntimePublicationError::InvalidIdentity)
        ));
    }

    #[test]
    fn selected_runtime_lookup_does_not_create_managed_storage() -> Result<(), Box<dyn Error>> {
        let parent = fixture_root()?;
        let root = parent.join("managed");
        let store = ManagedArtifactStore::at(root.clone())?;
        assert!(store.open_selected_runtime("whisper-cli")?.is_none());
        assert!(!root.exists());
        fs::remove_dir_all(parent)?;
        Ok(())
    }

    fn assert_removal_fault(
        store: &ManagedArtifactStore,
        guard: &ManagedInstallGuard,
        identity: &ManagedRuntimeIdentity,
        boundary: ManagedRemovalBoundary,
    ) {
        assert!(matches!(
            store.remove_published_runtime_at_boundary(guard, identity, Some(boundary)),
            Err(ManagedRuntimePublicationError::Storage(
                ManagedArtifactError::Io
            ))
        ));
    }

    #[test]
    fn rollback_and_removal_respect_selection_and_live_version_holds() -> Result<(), Box<dyn Error>>
    {
        let parent = fixture_root()?;
        let result = (|| {
            let store = ManagedArtifactStore::at(parent.join("managed"))?;
            let guard = store.try_install_guard()?;
            let (archive, integrity) = reviewed_tar()?;
            let selected = [selected_tool()?];
            let publish = |identity: &ManagedRuntimeIdentity|
             -> Result<PublishedManagedRuntime, Box<dyn Error>> {
                let artifact = store.import_verified(&archive[..], integrity)?;
                let payload = artifact.stage_reviewed_payload(
                    ReviewedPayloadArchive::Tar {
                        max_tar_bytes: 10_000,
                    },
                    reviewed_bounds()?,
                    &[],
                    &selected,
                )?;
                let mut runtime = payload.prepare_reviewed_runtime(ReviewedRuntimeLayout {
                    max_bytes: 3,
                    aliases: &[],
                    executables: &["tool"],
                })?;
                let published = runtime.publish_and_select(&guard, identity)?;
                runtime.discard()?;
                payload.discard()?;
                artifact.discard()?;
                Ok(published)
            };

            let first = ManagedRuntimeIdentity::new("whisper-cli", "1.9.2-linux-x64")?;
            let active_first = publish(&first)?;
            let second = ManagedRuntimeIdentity::new("whisper-cli", "1.9.3-linux-x64")?;
            let active_second = publish(&second)?;
            assert_eq!(
                store.remove_published_runtime(&guard, &second)?,
                ManagedVersionRemovalOutcome::Selected
            );
            assert_eq!(
                store.remove_published_runtime(&guard, &first)?,
                ManagedVersionRemovalOutcome::InUse
            );

            drop(active_first);
            let rollback = store.select_published_runtime(&guard, &first)?;
            assert_eq!(
                store
                    .open_selected_runtime("whisper-cli")?
                    .ok_or("selected runtime missing")?
                    .identity(),
                &first
            );
            assert_eq!(
                store.remove_published_runtime(&guard, &second)?,
                ManagedVersionRemovalOutcome::InUse
            );
            drop(active_second);
            assert_removal_fault(
                &store,
                &guard,
                &second,
                ManagedRemovalBoundary::PayloadFiles,
            );
            assert_removal_fault(&store, &guard, &second, ManagedRemovalBoundary::UseLock);
            assert_removal_fault(
                &store,
                &guard,
                &second,
                ManagedRemovalBoundary::VersionManifest,
            );
            assert_eq!(
                store.remove_published_runtime(&guard, &second)?,
                ManagedVersionRemovalOutcome::Removed
            );
            assert_eq!(
                store.remove_published_runtime(&guard, &second)?,
                ManagedVersionRemovalOutcome::Removed
            );
            let versions = parent.join("managed").join(VERSIONS);
            let substituted = versions.join(second.version_directory_name());
            fs::write(&substituted, b"keep")?;
            assert!(matches!(
                store.remove_published_runtime(&guard, &second),
                Err(ManagedRuntimePublicationError::Storage(
                    ManagedArtifactError::UnsafeStorage
                ))
            ));
            assert_eq!(fs::read(substituted)?, b"keep");
            assert!(matches!(
                store.open_published_runtime(&second),
                Err(ManagedRuntimePublicationError::Storage(
                    ManagedArtifactError::UnsafeStorage
                ))
            ));
            drop(rollback);
            assert_eq!(
                store.remove_published_runtime(&guard, &first)?,
                ManagedVersionRemovalOutcome::Selected
            );
            Ok::<(), Box<dyn Error>>(())
        })();
        fs::remove_dir_all(parent)?;
        result
    }

    #[test]
    fn invalid_runtime_review_has_no_filesystem_effect() -> Result<(), Box<dyn Error>> {
        let parent = fixture_root()?;
        let result = (|| {
            let store = ManagedArtifactStore::at(parent.join("managed"))?;
            let (archive, integrity) = reviewed_tar()?;
            let artifact = store.import_verified(&archive[..], integrity)?;
            let selected = [selected_tool()?];
            let payload = artifact.stage_reviewed_payload(
                ReviewedPayloadArchive::Tar {
                    max_tar_bytes: 10_000,
                },
                reviewed_bounds()?,
                &[],
                &selected,
            )?;
            for (max_bytes, alias) in [
                (
                    2,
                    ReviewedRuntimeAlias {
                        name: "alias",
                        source_selected: "tool",
                    },
                ),
                (
                    6,
                    ReviewedRuntimeAlias {
                        name: "../escape",
                        source_selected: "tool",
                    },
                ),
                (
                    6,
                    ReviewedRuntimeAlias {
                        name: "alias",
                        source_selected: "missing",
                    },
                ),
                (
                    6,
                    ReviewedRuntimeAlias {
                        name: "TOOL",
                        source_selected: "tool",
                    },
                ),
            ] {
                assert!(matches!(
                    payload.prepare_reviewed_runtime(ReviewedRuntimeLayout {
                        max_bytes,
                        aliases: &[alias],
                        executables: &["tool"],
                    }),
                    Err(ManagedRuntimeLayoutError::InvalidReview)
                ));
                assert!(!artifact.stage_path.join(RUNTIME).exists());
            }
            assert!(matches!(
                payload.prepare_reviewed_runtime(ReviewedRuntimeLayout {
                    max_bytes: 3,
                    aliases: &[],
                    executables: &["missing"],
                }),
                Err(ManagedRuntimeLayoutError::InvalidReview)
            ));
            assert!(!artifact.stage_path.join(RUNTIME).exists());
            payload.open_selected_file("tool")?;
            payload.discard()?;
            artifact.discard()?;
            Ok::<(), Box<dyn Error>>(())
        })();
        fs::remove_dir_all(parent)?;
        result
    }

    #[test]
    fn unexpected_runtime_entry_blocks_open_and_cleanup() -> Result<(), Box<dyn Error>> {
        let parent = fixture_root()?;
        let result = (|| {
            let store = ManagedArtifactStore::at(parent.join("managed"))?;
            let (archive, integrity) = reviewed_tar()?;
            let artifact = store.import_verified(&archive[..], integrity)?;
            let selected = [selected_tool()?];
            let payload = artifact.stage_reviewed_payload(
                ReviewedPayloadArchive::Tar {
                    max_tar_bytes: 10_000,
                },
                reviewed_bounds()?,
                &[],
                &selected,
            )?;
            let runtime = payload.prepare_reviewed_runtime(ReviewedRuntimeLayout {
                max_bytes: 3,
                aliases: &[],
                executables: &["tool"],
            })?;
            let unexpected = artifact.stage_path.join(RUNTIME).join("unexpected");
            fs::write(&unexpected, b"keep")?;
            assert!(matches!(
                runtime.open_reviewed_file("tool"),
                Err(ManagedArtifactError::UnsafeStorage)
            ));
            assert!(matches!(
                runtime.discard(),
                Err(ManagedArtifactError::UnsafeStorage)
            ));
            assert_eq!(fs::read(unexpected)?, b"keep");
            Ok::<(), Box<dyn Error>>(())
        })();
        fs::remove_dir_all(parent)?;
        result
    }

    #[cfg(unix)]
    #[test]
    fn substituted_runtime_directory_cannot_redirect_open_or_cleanup() -> Result<(), Box<dyn Error>>
    {
        let parent = fixture_root()?;
        let result = (|| {
            let store = ManagedArtifactStore::at(parent.join("managed"))?;
            let (archive, integrity) = reviewed_tar()?;
            let artifact = store.import_verified(&archive[..], integrity)?;
            let selected = [selected_tool()?];
            let payload = artifact.stage_reviewed_payload(
                ReviewedPayloadArchive::Tar {
                    max_tar_bytes: 10_000,
                },
                reviewed_bounds()?,
                &[],
                &selected,
            )?;
            let runtime = payload.prepare_reviewed_runtime(ReviewedRuntimeLayout {
                max_bytes: 3,
                aliases: &[],
                executables: &["tool"],
            })?;
            let at_name = artifact.stage_path.join(RUNTIME);
            let held_name = artifact.stage_path.join("runtime-held");
            fs::rename(&at_name, &held_name)?;
            fs::create_dir(&at_name)?;
            fs::write(at_name.join("attacker"), b"keep")?;
            assert!(matches!(
                runtime.open_reviewed_file("tool"),
                Err(ManagedArtifactError::UnsafeStorage)
            ));
            assert!(matches!(
                runtime.discard(),
                Err(ManagedArtifactError::UnsafeStorage)
            ));
            assert_eq!(fs::read(at_name.join("attacker"))?, b"keep");
            assert_eq!(fs::read(held_name.join("tool"))?, b"abc");
            Ok::<(), Box<dyn Error>>(())
        })();
        fs::remove_dir_all(parent)?;
        result
    }

    #[cfg(unix)]
    #[test]
    fn hard_linked_runtime_file_is_neither_opened_nor_deleted() -> Result<(), Box<dyn Error>> {
        let parent = fixture_root()?;
        let result = (|| {
            let store = ManagedArtifactStore::at(parent.join("managed"))?;
            let (archive, integrity) = reviewed_tar()?;
            let artifact = store.import_verified(&archive[..], integrity)?;
            let selected = [selected_tool()?];
            let payload = artifact.stage_reviewed_payload(
                ReviewedPayloadArchive::Tar {
                    max_tar_bytes: 10_000,
                },
                reviewed_bounds()?,
                &[],
                &selected,
            )?;
            let runtime = payload.prepare_reviewed_runtime(ReviewedRuntimeLayout {
                max_bytes: 3,
                aliases: &[],
                executables: &["tool"],
            })?;
            let outside = parent.join("outside");
            fs::hard_link(artifact.stage_path.join(RUNTIME).join("tool"), &outside)?;
            assert!(matches!(
                runtime.open_reviewed_file("tool"),
                Err(ManagedArtifactError::UnsafeStorage)
            ));
            assert!(matches!(
                runtime.discard(),
                Err(ManagedArtifactError::UnsafeStorage)
            ));
            assert_eq!(fs::read(outside)?, b"abc");
            Ok::<(), Box<dyn Error>>(())
        })();
        fs::remove_dir_all(parent)?;
        result
    }

    #[test]
    fn failed_owned_payload_assembly_removes_only_created_directory() -> Result<(), Box<dyn Error>>
    {
        let parent = fixture_root()?;
        let result = (|| {
            let store = ManagedArtifactStore::at(parent.join("managed"))?;
            let (bytes, integrity) = reviewed_tar()?;
            let artifact = store.import_verified(&bytes[..], integrity)?;
            let wrong = [ReviewedArchiveFile {
                path: "root/tool",
                integrity: ArtifactIntegrity::from_sha256_hex(
                    3,
                    "a52d159f262b2c6ddb724a61840befc36eb30c88877a4030b65cbe86298449c9",
                )?,
            }];
            assert!(matches!(
                artifact.stage_reviewed_payload(
                    ReviewedPayloadArchive::Tar {
                        max_tar_bytes: 10_000
                    },
                    reviewed_bounds()?,
                    &[],
                    &wrong,
                ),
                Err(ManagedPayloadError::Tar(
                    TarInventoryError::SelectedFileMismatch
                ))
            ));
            assert!(!artifact.stage_path.join(PAYLOAD).exists());
            artifact.discard()?;
            Ok::<(), Box<dyn Error>>(())
        })();
        fs::remove_dir_all(parent)?;
        result
    }

    #[test]
    fn unexpected_payload_content_blocks_discard_and_is_preserved() -> Result<(), Box<dyn Error>> {
        let parent = fixture_root()?;
        let result = (|| {
            let store = ManagedArtifactStore::at(parent.join("managed"))?;
            let (bytes, integrity) = reviewed_tar()?;
            let artifact = store.import_verified(&bytes[..], integrity)?;
            let selected = [selected_tool()?];
            let payload = artifact.stage_reviewed_payload(
                ReviewedPayloadArchive::Tar {
                    max_tar_bytes: 10_000,
                },
                reviewed_bounds()?,
                &[],
                &selected,
            )?;
            let unexpected = artifact.stage_path.join(PAYLOAD).join("unexpected");
            fs::write(&unexpected, b"keep")?;
            assert!(matches!(
                payload.open_selected_file("tool"),
                Err(ManagedArtifactError::UnsafeStorage)
            ));
            assert!(matches!(
                payload.discard(),
                Err(ManagedArtifactError::UnsafeStorage)
            ));
            assert_eq!(fs::read(unexpected)?, b"keep");
            Ok::<(), Box<dyn Error>>(())
        })();
        fs::remove_dir_all(parent)?;
        result
    }

    #[cfg(unix)]
    #[test]
    fn replaced_payload_name_cannot_redirect_cleanup() -> Result<(), Box<dyn Error>> {
        let parent = fixture_root()?;
        let result = (|| {
            let store = ManagedArtifactStore::at(parent.join("managed"))?;
            let (bytes, integrity) = reviewed_tar()?;
            let artifact = store.import_verified(&bytes[..], integrity)?;
            let selected = [selected_tool()?];
            let payload = artifact.stage_reviewed_payload(
                ReviewedPayloadArchive::Tar {
                    max_tar_bytes: 10_000,
                },
                reviewed_bounds()?,
                &[],
                &selected,
            )?;
            let at_name = artifact.stage_path.join(PAYLOAD);
            fs::rename(&at_name, artifact.stage_path.join("payload-held"))?;
            fs::create_dir(&at_name)?;
            fs::write(at_name.join("attacker"), b"keep")?;
            assert!(matches!(
                payload.discard(),
                Err(ManagedArtifactError::UnsafeStorage)
            ));
            assert_eq!(fs::read(at_name.join("attacker"))?, b"keep");
            assert_eq!(
                fs::read(artifact.stage_path.join("payload-held/tool"))?,
                b"abc"
            );
            Ok::<(), Box<dyn Error>>(())
        })();
        fs::remove_dir_all(parent)?;
        result
    }

    #[cfg(unix)]
    #[test]
    fn linked_selected_payload_is_not_opened_or_deleted() -> Result<(), Box<dyn Error>> {
        let parent = fixture_root()?;
        let result = (|| {
            let store = ManagedArtifactStore::at(parent.join("managed"))?;
            let (bytes, integrity) = reviewed_tar()?;
            let artifact = store.import_verified(&bytes[..], integrity)?;
            let selected = [selected_tool()?];
            let payload = artifact.stage_reviewed_payload(
                ReviewedPayloadArchive::Tar {
                    max_tar_bytes: 10_000,
                },
                reviewed_bounds()?,
                &[],
                &selected,
            )?;
            let outside = parent.join("outside");
            fs::hard_link(artifact.stage_path.join(PAYLOAD).join("tool"), &outside)?;
            assert!(matches!(
                payload.open_selected_file("tool"),
                Err(ManagedArtifactError::UnsafeStorage)
            ));
            assert!(matches!(
                payload.discard(),
                Err(ManagedArtifactError::UnsafeStorage)
            ));
            assert_eq!(fs::read(outside)?, b"abc");
            Ok::<(), Box<dyn Error>>(())
        })();
        fs::remove_dir_all(parent)?;
        result
    }

    #[test]
    fn imports_rechecks_and_discards_only_owned_staging() -> Result<(), Box<dyn Error>> {
        let parent = fixture_root()?;
        let result = (|| {
            let root = parent.join("managed");
            let store = ManagedArtifactStore::at(root.clone())?;
            let staged = store.import_verified(&b"abc"[..], abc_integrity()?)?;
            let mut bytes = Vec::new();
            staged.open_artifact()?.read_to_end(&mut bytes)?;
            assert_eq!(bytes, b"abc");
            staged.discard()?;
            assert_eq!(fs::read(root.join("owner-v1"))?, b"VSIFT-MANAGED-ROOT-v1\n");
            assert_eq!(fs::read_dir(&root)?.count(), 1);
            Ok::<(), Box<dyn Error>>(())
        })();
        fs::remove_dir_all(parent)?;
        result
    }

    #[test]
    fn changed_source_cleans_artifact_and_stage() -> Result<(), Box<dyn Error>> {
        let parent = fixture_root()?;
        let result = (|| {
            let root = parent.join("managed");
            let store = ManagedArtifactStore::at(root.clone())?;
            assert!(matches!(
                store.import_verified(&b"abd"[..], abc_integrity()?),
                Err(ManagedArtifactError::Transfer(_))
            ));
            assert_eq!(fs::read_dir(root)?.count(), 1);
            Ok::<(), Box<dyn Error>>(())
        })();
        fs::remove_dir_all(parent)?;
        result
    }

    #[tokio::test]
    async fn streaming_import_enforces_exact_bytes_and_discards_failed_stages()
    -> Result<(), Box<dyn Error>> {
        let parent = fixture_root()?;
        let result = async {
            let root = parent.join("managed");
            let store = ManagedArtifactStore::at(root.clone())?;
            for (bytes, expected) in [
                (&b"ab"[..], ArtifactTransferError::Truncated),
                (&b"abd"[..], ArtifactTransferError::DigestMismatch),
                (&b"abcd"[..], ArtifactTransferError::Oversized),
            ] {
                let mut stream = store.begin_stream(abc_integrity()?)?;
                let failure = match stream.append(bytes).await {
                    Ok(()) => stream.finish().await.err(),
                    Err(error) => Some(error),
                };
                assert!(matches!(failure, Some(ManagedArtifactError::Transfer(error)) if error == expected));
                stream.abort()?;
                assert_eq!(fs::read_dir(&root)?.count(), 1);
            }
            let mut stream = store.begin_stream(abc_integrity()?)?;
            stream.append(b"a").await?;
            stream.append(b"bc").await?;
            stream.finish().await?;
            let staged = stream.complete();
            assert_eq!(staged.open_artifact()?.metadata()?.len(), 3);
            staged.discard()?;
            assert_eq!(fs::read_dir(root)?.count(), 1);
            Ok::<(), Box<dyn Error>>(())
        }.await;
        fs::remove_dir_all(parent)?;
        result
    }

    #[test]
    fn existing_unowned_root_is_not_claimed_or_cleaned() -> Result<(), Box<dyn Error>> {
        let parent = fixture_root()?;
        let result = (|| {
            let root = parent.join("managed");
            fs::create_dir(&root)?;
            fs::write(root.join("user-file"), b"keep")?;
            let store = ManagedArtifactStore::at(root.clone())?;
            assert!(matches!(
                store.import_verified(&b"abc"[..], abc_integrity()?),
                Err(ManagedArtifactError::UnsafeStorage)
            ));
            assert_eq!(fs::read(root.join("user-file"))?, b"keep");
            Ok::<(), Box<dyn Error>>(())
        })();
        fs::remove_dir_all(parent)?;
        result
    }

    #[test]
    fn unexpected_staging_content_blocks_discard() -> Result<(), Box<dyn Error>> {
        let parent = fixture_root()?;
        let result = (|| {
            let root = parent.join("managed");
            let store = ManagedArtifactStore::at(root.clone())?;
            let staged = store.import_verified(&b"abc"[..], abc_integrity()?)?;
            let stage_path = fs::read_dir(&root)?
                .filter_map(Result::ok)
                .find(|entry| entry.file_name().to_string_lossy().starts_with("stage-"))
                .ok_or("owned staging directory missing")?
                .path();
            fs::write(stage_path.join("unexpected"), b"keep")?;
            assert!(matches!(
                staged.discard(),
                Err(ManagedArtifactError::UnsafeStorage)
            ));
            assert_eq!(fs::read(stage_path.join("unexpected"))?, b"keep");
            Ok::<(), Box<dyn Error>>(())
        })();
        fs::remove_dir_all(parent)?;
        result
    }

    #[test]
    fn changed_staged_file_fails_recheck_before_archive_use() -> Result<(), Box<dyn Error>> {
        let parent = fixture_root()?;
        let result = (|| {
            let root = parent.join("managed");
            let store = ManagedArtifactStore::at(root.clone())?;
            let staged = store.import_verified(&b"abc"[..], abc_integrity()?)?;
            let stage_path = fs::read_dir(&root)?
                .filter_map(Result::ok)
                .find(|entry| entry.file_name().to_string_lossy().starts_with("stage-"))
                .ok_or("owned staging directory missing")?
                .path();
            fs::write(stage_path.join("artifact.pending"), b"abd")?;
            assert!(matches!(
                staged.open_artifact(),
                Err(ManagedArtifactError::Transfer(_))
            ));
            staged.discard()?;
            Ok::<(), Box<dyn Error>>(())
        })();
        fs::remove_dir_all(parent)?;
        result
    }

    #[test]
    fn raw_model_staging_requires_exact_review_and_remains_unactivated()
    -> Result<(), Box<dyn Error>> {
        let parent = fixture_root()?;
        let result = (|| {
            let store = ManagedArtifactStore::at(parent.join("managed"))?;
            let integrity = abc_integrity()?;
            let staged = store.import_verified(&b"abc"[..], integrity)?;
            let different = ArtifactIntegrity::from_sha256_hex(3, &"0".repeat(64))?;
            assert!(matches!(
                staged.stage_reviewed_raw_file("ggml-base.bin", different),
                Err(ManagedPayloadError::InvalidReview)
            ));
            assert!(matches!(
                staged.stage_reviewed_raw_file("../outside", integrity),
                Err(ManagedPayloadError::InvalidReview)
            ));
            let payload = staged.stage_reviewed_raw_file("ggml-base.bin", integrity)?;
            let mut file = payload.open_selected_file("ggml-base.bin")?;
            let mut bytes = Vec::new();
            file.read_to_end(&mut bytes)?;
            assert_eq!(bytes, b"abc");
            let runtime = payload.prepare_reviewed_runtime(ReviewedRuntimeLayout {
                max_bytes: 3,
                aliases: &[],
                executables: &[],
            })?;
            assert_eq!(runtime.reviewed_names(), ["ggml-base.bin"]);
            runtime.recheck_all()?;
            runtime.discard()?;
            payload.discard()?;
            staged.discard()?;
            assert!(store.open_selected_runtime("whisper_model")?.is_none());
            Ok::<(), Box<dyn Error>>(())
        })();
        fs::remove_dir_all(parent)?;
        result
    }

    #[cfg(unix)]
    #[test]
    fn replaced_stage_name_cannot_redirect_discard() -> Result<(), Box<dyn Error>> {
        let parent = fixture_root()?;
        let result = (|| {
            let root = parent.join("managed");
            let store = ManagedArtifactStore::at(root.clone())?;
            let staged = store.import_verified(&b"abc"[..], abc_integrity()?)?;
            let stage_path = fs::read_dir(&root)?
                .filter_map(Result::ok)
                .find(|entry| entry.file_name().to_string_lossy().starts_with("stage-"))
                .ok_or("owned staging directory missing")?
                .path();
            let moved = root.join("moved-stage");
            fs::rename(&stage_path, &moved)?;
            fs::create_dir(&stage_path)?;
            assert!(matches!(
                staged.discard(),
                Err(ManagedArtifactError::UnsafeStorage)
            ));
            assert_eq!(fs::read(moved.join("artifact.pending"))?, b"abc");
            assert!(stage_path.is_dir());
            Ok::<(), Box<dyn Error>>(())
        })();
        fs::remove_dir_all(parent)?;
        result
    }

    /// ADR 0036 section 4: a verified download kept by one run is taken by
    /// the next only after it verifies again, and leaves no kept folder.
    #[test]
    fn a_kept_download_is_verified_again_before_it_is_taken() -> Result<(), Box<dyn Error>> {
        let parent = fixture_root()?;
        let store = ManagedArtifactStore::at(parent.join("managed"))?;
        let guard = store.try_install_guard()?;
        let integrity = abc_integrity()?;
        let staged = store.import_verified(Cursor::new(b"abc"), integrity)?;
        staged.keep().map_err(|refused| refused.1)?;
        let kept = parent
            .join("managed")
            .join(format!("kept-{}", integrity.sha256_hex()));
        assert!(kept.is_dir());

        let taken = store
            .take_kept_download(&guard, integrity)
            .ok_or("the kept download was taken")?;
        let mut bytes = Vec::new();
        taken.open_artifact()?.read_to_end(&mut bytes)?;
        assert_eq!(bytes, b"abc");
        assert!(!kept.exists());
        assert!(store.take_kept_download(&guard, integrity).is_none());
        taken.discard()?;
        Ok(())
    }

    /// A kept file that no longer matches its reviewed bytes is discarded,
    /// never handed out, so the caller downloads it again.
    #[test]
    fn a_changed_kept_download_is_discarded() -> Result<(), Box<dyn Error>> {
        let parent = fixture_root()?;
        let store = ManagedArtifactStore::at(parent.join("managed"))?;
        let guard = store.try_install_guard()?;
        let integrity = abc_integrity()?;
        let staged = store.import_verified(Cursor::new(b"abc"), integrity)?;
        staged.keep().map_err(|refused| refused.1)?;
        let kept = parent
            .join("managed")
            .join(format!("kept-{}", integrity.sha256_hex()));
        fs::write(kept.join(super::ARTIFACT), b"abd")?;

        assert!(store.take_kept_download(&guard, integrity).is_none());
        assert!(!kept.exists());
        let leftovers = fs::read_dir(parent.join("managed"))?
            .filter_map(Result::ok)
            .filter(|entry| entry.file_name().to_string_lossy().starts_with("stage-"))
            .count();
        assert_eq!(leftovers, 0);
        Ok(())
    }

    /// Only a download whose bytes a plan still installs survives the sweep
    /// of kept downloads; inspection reports neither as unexpected.
    #[test]
    fn kept_downloads_a_plan_no_longer_needs_are_swept() -> Result<(), Box<dyn Error>> {
        let parent = fixture_root()?;
        let store = ManagedArtifactStore::at(parent.join("managed"))?;
        let guard = store.try_install_guard()?;
        let abc = abc_integrity()?;
        let (tar, tar_integrity) = reviewed_tar()?;
        store
            .import_verified(Cursor::new(b"abc"), abc)?
            .keep()
            .map_err(|refused| refused.1)?;
        store
            .import_verified(Cursor::new(tar), tar_integrity)?
            .keep()
            .map_err(|refused| refused.1)?;
        let inventory = store.inspect()?.ok_or("the store exists")?;
        assert_eq!(inventory.unexpected_entries, 0);
        assert_eq!(
            inventory.retained_stages,
            [] as [vsift_application::StageRetentionReason; 0]
        );

        assert_eq!(store.sweep_kept_downloads(&guard, &[abc]), 1);
        let managed = parent.join("managed");
        assert!(managed.join(format!("kept-{}", abc.sha256_hex())).is_dir());
        assert!(
            !managed
                .join(format!("kept-{}", tar_integrity.sha256_hex()))
                .exists()
        );
        Ok(())
    }

    /// An unpacked stage is never kept: only verified, unextracted bytes are.
    #[test]
    fn a_stage_with_more_than_its_artifact_is_not_kept() -> Result<(), Box<dyn Error>> {
        let parent = fixture_root()?;
        let store = ManagedArtifactStore::at(parent.join("managed"))?;
        let _guard = store.try_install_guard()?;
        let staged = store.import_verified(Cursor::new(b"abc"), abc_integrity()?)?;
        fs::write(staged.stage_path.join("extra"), b"x")?;
        let Err(refused) = staged.keep() else {
            return Err("an unpacked stage was kept".into());
        };
        let (staged, error) = *refused;
        assert!(matches!(error, ManagedArtifactError::UnsafeStorage));
        fs::remove_file(staged.stage_path.join("extra"))?;
        staged.discard()?;
        Ok(())
    }
}
