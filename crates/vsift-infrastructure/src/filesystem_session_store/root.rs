//! Opening, provisioning and validating the owner-private storage root, and root-wide admission.

use std::{
    fs, io,
    path::{Component, Path, Prefix},
};

use cap_fs_ext::{DirExt, FollowSymlinks, OpenOptionsFollowExt};
use cap_std::fs::{Dir, OpenOptions};
use vsift_application::SessionStorageError;
use vsift_domain::{
    DurabilityRequirement, SessionId, SessionLifetimePolicy, StorageGeneration, WorkspacePolicy,
};

use super::{
    COORDINATION_DIRECTORY, ChainCheck, DEFAULT_ADMISSION_CAPACITY, ExclusiveSessionLifetimeHold,
    FilesystemAdmissionPermit, FilesystemSessionStore, INITIALIZATION_LOCK, MAX_ADMISSION_CAPACITY,
    OWNERSHIP_FILE, OwnershipMarker, PROVISIONING_LOCK, SESSIONS_DIRECTORY, STORAGE_LAYOUT_VERSION,
    STORAGE_SCHEMA_VERSION, SessionReadHold, SessionStoreOpenError, StoredWorkspacePolicy,
    VerifiedHeadCache, chain::read_committed_manifest, create_private_child_directory,
    create_regular_file, map_lock_error, map_open_error, map_storage_io, open_regular_file,
    open_session_lock, read_bounded,
};
use super::{is_storage_failure, map_committed_io};
use crate::{
    durable_profile::storage_capabilities, file_lock::HeldFileLock,
    private_user_root::create_private_child,
};

impl FilesystemSessionStore {
    /// How an ordinary read validates the manifest chain: down to the
    /// session's checkpoint or this instance's last verified head (#164).
    pub(super) const fn chain_check(&self) -> ChainCheck<'_> {
        ChainCheck::Incremental(Some(&self.verified_heads))
    }

    /// Provisions a root with the reviewed desktop admission default.
    ///
    /// # Errors
    ///
    /// Preserves the same fail-closed behavior as [`Self::provision`].
    pub fn provision_default(root_path: impl AsRef<Path>) -> Result<Self, SessionStoreOpenError> {
        Self::provision(root_path, DEFAULT_ADMISSION_CAPACITY)
    }

    /// Provisions a new private, explicitly selected VSift-owned root.
    ///
    /// The final path component is created relative to a held canonical parent.
    /// Existing paths are never adopted or overwritten. The new root is made
    /// private before anything is written into it: owner-only mode on Unix,
    /// and on Windows its own protected DACL, so entries the parent would pass
    /// on are never inherited. The finished root is then validated: on Windows
    /// every allow ACE must belong to the current user, `LocalSystem`, or the
    /// local Administrators group.
    ///
    /// The exclusive creation of the final component elects exactly one creator
    /// among concurrent callers; the others receive
    /// [`SessionStoreOpenError::RootAlreadyExists`]. Until its ownership marker is
    /// complete the creator holds a provisioning lock inside the root, which lets
    /// [`crate::open_session_root`] wait for it instead of rejecting a root that
    /// is merely unfinished. The marker is written last, so an unmarked root is
    /// never valid.
    ///
    /// # Errors
    ///
    /// Returns a typed error without adopting an existing or non-private root.
    pub fn provision(
        root_path: impl AsRef<Path>,
        admission_capacity: u16,
    ) -> Result<Self, SessionStoreOpenError> {
        Self::provision_root(root_path.as_ref(), admission_capacity, None)
    }

    /// Provisions a new worker workspace (P11, ADR 0021 D1): a root like
    /// [`Self::provision`] whose marker also records the operator's
    /// immutable `policy`, so its sessions publish with the policy's
    /// durability and live its retention, and its admission capacity is the
    /// policy's.
    ///
    /// A durable policy is accepted only where OS-crash durability is
    /// qualified (Ubuntu 24.04 on local ext4, ADR 0010): the parent
    /// directory's filesystem is checked before anything is created, and
    /// the new root's again before its marker is written, so an unqualified
    /// host gets [`SessionStoreOpenError::DurabilityUnavailable`] and no
    /// directory.
    ///
    /// # Errors
    ///
    /// As [`Self::provision`], and [`SessionStoreOpenError::DurabilityUnavailable`].
    pub fn provision_workspace(
        root_path: impl AsRef<Path>,
        policy: WorkspacePolicy,
    ) -> Result<Self, SessionStoreOpenError> {
        Self::provision_root(
            root_path.as_ref(),
            policy.admission_capacity().get(),
            Some(policy),
        )
    }

    #[allow(
        clippy::too_many_lines,
        reason = "The creation, privacy, qualification and rollback order is the contract"
    )]
    fn provision_root(
        root_path: &Path,
        admission_capacity: u16,
        workspace: Option<WorkspacePolicy>,
    ) -> Result<Self, SessionStoreOpenError> {
        validate_root_selection(root_path)?;
        if !(1..=MAX_ADMISSION_CAPACITY).contains(&admission_capacity) {
            return Err(SessionStoreOpenError::InvalidAdmissionCapacity);
        }
        if fs::symlink_metadata(root_path).is_ok() {
            return Err(SessionStoreOpenError::RootAlreadyExists);
        }
        let durable =
            workspace.is_some_and(|policy| policy.durability() == DurabilityRequirement::Durable);

        let parent_path = root_path
            .parent()
            .ok_or(SessionStoreOpenError::RootUnavailable)?;
        let name = root_path
            .file_name()
            .ok_or(SessionStoreOpenError::RootUnavailable)?;
        let canonical_parent =
            fs::canonicalize(parent_path).map_err(|_| SessionStoreOpenError::RootUnavailable)?;
        let parent = Dir::open_ambient_dir(&canonical_parent, cap_std::ambient_authority())
            .map_err(|_| SessionStoreOpenError::RootUnavailable)?;
        // Checked before anything exists: the new root is a directory on
        // the parent's filesystem.
        if durable && !dir_offers_os_crash_durability(&parent) {
            return Err(SessionStoreOpenError::DurabilityUnavailable);
        }
        // Private from its first instant (ADR 0026): nothing writes the root's
        // permissions after this, so no other creator's write can reach them.
        create_private_child(&parent, &canonical_parent, Path::new(name))
            .map_err(map_provision_create_error)?;
        let root = parent
            .open_dir_nofollow(Path::new(name))
            .map_err(|_| SessionStoreOpenError::RootUnavailable)?;
        // And again on the root itself, which could only differ if the
        // parent's filesystem changed underneath; the empty root is removed.
        if durable && !dir_offers_os_crash_durability(&root) {
            drop(root);
            let _ = parent.remove_dir(Path::new(name));
            return Err(SessionStoreOpenError::DurabilityUnavailable);
        }
        // The exclusive directory creation above makes this process the one
        // creator. Everything else it writes is covered by the provisioning lock,
        // so a concurrent opener can tell this root from an abandoned one.
        let provision_result = begin_provisioning(&root).and_then(|provisioning| {
            let layout = provision_layout(&root, admission_capacity, workspace).and_then(|()| {
                let canonical = fs::canonicalize(root_path)
                    .map_err(|_| SessionStoreOpenError::RootUnavailable)?;
                validate_platform_root_permissions(&canonical, &root)?;
                Ok(canonical)
            });
            match layout {
                Ok(canonical) => Ok((canonical, provisioning)),
                Err(error) => {
                    // Released before rollback so the anchor can be removed.
                    drop(provisioning);
                    Err(error)
                }
            }
        });
        let (canonical, provisioning) = match provision_result {
            Ok(provisioned) => provisioned,
            Err(error) => {
                rollback_unpublished_root(&root, &parent, Path::new(name), admission_capacity);
                return Err(error);
            }
        };
        validate_root_layout(&root)?;
        finish_provisioning(&root, provisioning);
        Ok(Self {
            capabilities: storage_capabilities(&root),
            root,
            root_path: canonical,
            admission_capacity,
            workspace,
            verified_heads: VerifiedHeadCache::default(),
        })
    }

    /// Opens an existing explicitly selected VSift-owned root without modifying it.
    ///
    /// This is the ambient filesystem authority boundary. Every later operation is
    /// relative to the held directory capability.
    ///
    /// # Errors
    ///
    /// Returns a typed error when the path, ownership marker, permissions, or required
    /// layout cannot be validated.
    pub fn open_existing(root_path: impl AsRef<Path>) -> Result<Self, SessionStoreOpenError> {
        let root_path = root_path.as_ref();
        validate_root_selection(root_path)?;

        let metadata =
            fs::symlink_metadata(root_path).map_err(|_| SessionStoreOpenError::RootUnavailable)?;
        if metadata.file_type().is_symlink() {
            return Err(SessionStoreOpenError::RootUnavailable);
        }
        if !metadata.is_dir() {
            return Err(SessionStoreOpenError::RootNotDirectory);
        }
        let opened_path =
            fs::canonicalize(root_path).map_err(|_| unopenable_root_error(root_path))?;
        let root = Dir::open_ambient_dir(&opened_path, cap_std::ambient_authority())
            .map_err(|_| unopenable_root_error(root_path))?;
        validate_same_object(&metadata, &root)?;
        let canonical =
            fs::canonicalize(root_path).map_err(|_| SessionStoreOpenError::RootUnavailable)?;
        if canonical != opened_path {
            return Err(SessionStoreOpenError::RootUnavailable);
        }
        validate_platform_root_permissions(&canonical, &root)?;
        let marker = validate_root_layout(&root)?;

        Ok(Self {
            capabilities: storage_capabilities(&root),
            root,
            root_path: canonical,
            admission_capacity: marker.admission_capacity,
            workspace: marker_workspace(&marker)?,
            verified_heads: VerifiedHeadCache::default(),
        })
    }

    /// This store as a host that cannot claim OS-crash durability would open
    /// it, so the fail-closed tests hold on every host, including a qualified
    /// Ubuntu 24.04 / ext4 one.
    #[cfg(test)]
    pub(super) fn without_durable_profile(mut self) -> Self {
        self.capabilities = vsift_application::StorageCapabilities::new(
            vsift_domain::PublicationGuarantee::ProcessCrashConsistent,
        );
        self
    }

    /// Returns the immutable, root-wide weighted admission capacity.
    #[must_use]
    pub const fn admission_capacity(&self) -> u16 {
        self.admission_capacity
    }

    /// The worker workspace policy of this root, or `None` for an ordinary
    /// desktop root.
    #[must_use]
    pub const fn workspace_policy(&self) -> Option<WorkspacePolicy> {
        self.workspace
    }

    /// Whether this root may acknowledge OS-crash-durable publication on
    /// this host (the qualified profile of ADR 0010), decided when it was
    /// opened.
    #[must_use]
    pub const fn offers_os_crash_durability(&self) -> bool {
        self.capabilities.supports(DurabilityRequirement::Durable)
    }

    /// Requires the root's filesystem to keep [`FREE_SPACE_RESERVE_BYTES`]
    /// free after `incoming_bytes` are written to it (a worker workspace's
    /// source copy, P11 PR 2), so a copy never fills the disk a durable
    /// commit needs. The space available to this process is read on every
    /// platform (`available_bytes` in this module: `fstatvfs` on the held root on
    /// Unix, the root's volume on Windows since #266). The check is made
    /// before the copy, not a quota: a concurrent writer can still use the
    /// space (known limit L-061). A workspace's reserve is a guarantee, so
    /// space that cannot be read is an error here, on Windows too.
    ///
    /// # Errors
    ///
    /// [`SessionStorageError::CapacityExhausted`] when the space is short,
    /// and [`SessionStorageError::Io`] when it cannot be read.
    pub fn ensure_free_space(
        &self,
        incoming_bytes: u64,
    ) -> Result<FreeSpaceCheck, SessionStorageError> {
        decide_room(
            available_bytes(&self.root, &self.root_path),
            incoming_bytes,
            FREE_SPACE_RESERVE_BYTES,
            FreeSpaceStrictness::Guarantee,
        )
    }

    /// Requires the root's filesystem to have room for `incoming_bytes` and a
    /// small margin for the session's own records, **without** the worker
    /// workspace's reserve: the check of a desktop root, so a copy that cannot
    /// fit is refused before it starts instead of failing after it has filled
    /// the disk (#266). Same platform rules and caveats as
    /// [`Self::ensure_free_space`] (every platform; a check, not a quota).
    ///
    /// **Best effort, never a reason to refuse by itself:** a desktop root has
    /// no guarantee to keep, so a filesystem whose free space cannot be read
    /// (the platform's query fails) or that reports no available space at all (some
    /// network and user-space filesystems do, whatever they hold) is reported
    /// as [`FreeSpaceCheck::NotEnforced`], and a copy that really cannot fit
    /// is then found by its failed write, as before. Without this every
    /// ingest on such a filesystem would be refused.
    ///
    /// # Errors
    ///
    /// [`SessionStorageError::CapacityExhausted`] when the space was read
    /// and is short.
    pub fn ensure_room_for_copy(
        &self,
        incoming_bytes: u64,
    ) -> Result<FreeSpaceCheck, SessionStorageError> {
        decide_copy_room(available_bytes(&self.root, &self.root_path), incoming_bytes)
    }

    /// The lifetime rules of sessions opened in this root.
    #[must_use]
    pub const fn lifetime_policy(&self) -> SessionLifetimePolicy {
        match self.workspace {
            Some(policy) => policy.lifetime_policy(),
            None => SessionLifetimePolicy::Desktop,
        }
    }

    /// Requires the root's marker to still hold the policy this store was
    /// opened with: the capacity and any workspace policy are immutable, so
    /// a marker changed underneath (raised, lowered or converted) is
    /// damage, never a new policy to adopt.
    pub(super) fn revalidate_root(&self) -> Result<(), SessionStorageError> {
        validate_platform_root_permissions(&self.root_path, &self.root).map_err(map_open_error)?;
        let marker = validate_root_layout(&self.root).map_err(map_open_error)?;
        if marker.admission_capacity != self.admission_capacity
            || marker_workspace(&marker).map_err(map_open_error)? != self.workspace
        {
            return Err(SessionStorageError::IntegrityFailure);
        }
        Ok(())
    }

    /// Attempts a root-wide weighted reservation without waiting.
    ///
    /// A request can consume but cannot alter the immutable root policy. Requests
    /// larger than the configured capacity fail as capacity errors; contention is
    /// reported as busy.
    ///
    /// # Errors
    ///
    /// Returns a typed capacity, contention, permission, integrity, or I/O error.
    pub fn try_admit(&self, weight: u16) -> Result<FilesystemAdmissionPermit, SessionStorageError> {
        if weight == 0 || weight > self.admission_capacity {
            return Err(SessionStorageError::CapacityExhausted);
        }
        self.revalidate_root()?;
        acquire_admission(&self.root, self.admission_capacity, weight)
            .map(|permit| permit.taken_on(&self.root_path))
    }

    /// Takes `weight` units without waiting even for queued work to yield
    /// them: queued work's own admission.
    pub(super) fn try_admit_without_waiting(
        &self,
        weight: u16,
    ) -> Result<FilesystemAdmissionPermit, SessionStorageError> {
        if weight == 0 || weight > self.admission_capacity {
            return Err(SessionStorageError::CapacityExhausted);
        }
        self.revalidate_root()?;
        acquire_slots(&self.root, self.admission_capacity, weight)
            .map(|permit| permit.taken_on(&self.root_path))
    }

    /// Acquires a shared lifetime hold and returns one verified committed snapshot.
    ///
    /// # Errors
    ///
    /// Returns busy while cleanup owns the lifetime anchor, and fails closed on
    /// malformed, future-version, missing, or checksum-invalid metadata.
    pub fn acquire_read(
        &self,
        session_id: &SessionId,
    ) -> Result<SessionReadHold, SessionStorageError> {
        self.revalidate_root()?;
        let coordination = self
            .root
            .open_dir_nofollow(COORDINATION_DIRECTORY)
            .map_err(map_storage_io)?;
        let lifetime =
            HeldFileLock::try_shared(open_session_lock(&coordination, session_id, "lifetime")?)
                .map_err(map_lock_error)?;
        let sessions = self
            .root
            .open_dir_nofollow(SESSIONS_DIRECTORY)
            .map_err(map_storage_io)?;
        let session = sessions
            .open_dir_nofollow(session_id.as_str())
            .map_err(map_committed_io)?;
        let committed = read_committed_manifest(&session, session_id, self.chain_check())?;
        Ok(SessionReadHold {
            _lifetime_lock: lifetime,
            generation: StorageGeneration::from_value(committed.manifest.generation),
            manifest_sha256: committed.digest,
        })
    }

    /// Attempts exclusive lifetime ownership for a future close/cleanup transaction.
    ///
    /// # Errors
    ///
    /// Returns busy while any reader or writer retains a shared hold.
    pub fn try_acquire_exclusive_lifetime(
        &self,
        session_id: &SessionId,
    ) -> Result<ExclusiveSessionLifetimeHold, SessionStorageError> {
        self.revalidate_root()?;
        let coordination = self
            .root
            .open_dir_nofollow(COORDINATION_DIRECTORY)
            .map_err(map_storage_io)?;
        let lifetime =
            HeldFileLock::try_exclusive(open_session_lock(&coordination, session_id, "lifetime")?)
                .map_err(map_lock_error)?;
        Ok(ExclusiveSessionLifetimeHold {
            _lifetime_lock: lifetime,
        })
    }
}

pub(super) fn validate_root_selection(root_path: &Path) -> Result<(), SessionStoreOpenError> {
    if !root_path.is_absolute() {
        return Err(SessionStoreOpenError::RootMustBeAbsolute);
    }
    let mut components = root_path.components();
    let first = components
        .next()
        .ok_or(SessionStoreOpenError::RootUnavailable)?;
    if matches!(
        first,
        Component::Prefix(prefix)
            if !matches!(prefix.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_))
    ) || components.any(|part| matches!(part, Component::ParentDir))
    {
        return Err(SessionStoreOpenError::RootUnavailable);
    }
    let name = root_path
        .file_name()
        .ok_or(SessionStoreOpenError::RootUnavailable)?
        .to_str()
        .ok_or(SessionStoreOpenError::RootNameNotAllowed)?;
    if !root_name_is_allowed(name) {
        return Err(SessionStoreOpenError::RootNameNotAllowed);
    }
    Ok(())
}

/// The rule for a session root's own final folder name (#232).
///
/// On every platform: not empty, no `:` (an alternate data stream on
/// Windows), no trailing space or dot (which Windows drops) and no reserved
/// Windows device name, so a name means the same folder wherever it is used.
/// On Windows also no control character and none of `< > " | ? *`, which
/// Windows refuses in any name; they used to fail later, when the folder was
/// created, as an unexplained unavailable root. Linux and macOS allow control
/// characters in a name, and so does `VSift` there: a root such as
/// `sessions<ESC>[31m` works, and every human output shows it inert (SEC-T02).
/// What failed on Linux in #232 was the colon in the test's hostile name.
pub(super) fn root_name_is_allowed(name: &str) -> bool {
    let portable = !name.is_empty()
        && !name.contains(':')
        && !name.ends_with(' ')
        && !name.ends_with('.')
        && !is_reserved_windows_name(name);
    portable && !(cfg!(windows) && name.chars().any(is_refused_by_windows))
}

/// A character Windows refuses in a file or folder name (the separators are
/// never part of a final name).
const fn is_refused_by_windows(character: char) -> bool {
    matches!(
        character,
        '\u{0}'..='\u{1f}' | '<' | '>' | '"' | '|' | '?' | '*'
    )
}

pub(super) fn is_reserved_windows_name(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or_default();
    matches!(
        stem.to_ascii_uppercase().as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    )
}

#[allow(
    clippy::needless_pass_by_value,
    reason = "Result::map_err requires ownership of the source error"
)]
pub(super) fn map_provision_create_error(error: io::Error) -> SessionStoreOpenError {
    if error.kind() == io::ErrorKind::AlreadyExists {
        SessionStoreOpenError::RootAlreadyExists
    } else {
        SessionStoreOpenError::RootUnavailable
    }
}

/// Why an existing root that is a directory could not be opened.
///
/// On Windows a root whose DACL grants only trusted principals but has lost
/// the current user's entry (#443) refuses every open; its owner can still
/// read the DACL, which tells that case apart, so it is answered with its own
/// cause and remediation instead of a bare storage failure. It is never
/// repaired here. Anything else stays `RootUnavailable`.
fn unopenable_root_error(root_path: &Path) -> SessionStoreOpenError {
    #[cfg(windows)]
    {
        if crate::private_user_root::own_access(root_path)
            == crate::private_user_root::OwnAccess::OwnEntryMissing
        {
            return SessionStoreOpenError::RootOwnerAccessMissing;
        }
    }
    #[cfg(unix)]
    let _ = root_path;
    SessionStoreOpenError::RootUnavailable
}

/// Creates the coordination directory and takes the provisioning lock in it.
///
/// These are the creator's first two steps, so a concurrent opener that finds
/// the root holding nothing else knows a creator may be about to take the lock.
pub(super) fn begin_provisioning(root: &Dir) -> Result<HeldFileLock, SessionStoreOpenError> {
    create_private_child_directory(root, Path::new(COORDINATION_DIRECTORY))
        .map_err(|_| SessionStoreOpenError::RootUnavailable)?;
    let coordination = root
        .open_dir_nofollow(COORDINATION_DIRECTORY)
        .map_err(|_| SessionStoreOpenError::RootUnavailable)?;
    let mut options = OpenOptions::new();
    options
        .read(true)
        .write(true)
        .create_new(true)
        .follow(FollowSymlinks::No);
    let anchor = coordination
        .open_with(PROVISIONING_LOCK, &options)
        .map_err(|_| SessionStoreOpenError::RootUnavailable)?;
    HeldFileLock::try_exclusive(anchor.into_std())
        .map_err(|_| SessionStoreOpenError::RootUnavailable)
}

/// Releases the provisioning lock of a complete, validated root and removes it.
///
/// Neither step can make the root invalid: the marker is already complete and
/// validation never reads the anchor. A failed release is still followed by the
/// file closing, and an anchor that cannot be removed stays as an inert empty
/// file, so both failures are tolerated rather than failing a usable root.
pub(super) fn finish_provisioning(root: &Dir, provisioning: HeldFileLock) {
    let _ = provisioning.release();
    if let Ok(coordination) = root.open_dir_nofollow(COORDINATION_DIRECTORY) {
        let _ = coordination.remove_file(PROVISIONING_LOCK);
    }
}

/// What a root that failed ownership validation shows about a concurrent creator.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum RootProvisioningState {
    /// Recently created and holding at most the creator's first two steps: the
    /// creator may not have taken the provisioning lock yet.
    Starting,
    /// A creator holds the provisioning lock.
    InProgress,
    /// No creator is at work, so the root's validation result is final.
    Settled,
}

/// Classifies a root that failed ownership or layout validation.
///
/// The answer only decides whether an opener waits and validates again; it never
/// authorizes use of the root, which still requires [`FilesystemSessionStore::open_existing`]
/// to pass in full. The recent-activity check reads the root's modification time,
/// which each of the creator's root-level entries refreshes; an old, empty
/// directory is therefore settled at once rather than waited on.
pub(crate) fn root_provisioning_state(
    root_path: &Path,
    now: std::time::SystemTime,
    recent: std::time::Duration,
) -> RootProvisioningState {
    let (Some(parent), Some(name)) = (root_path.parent(), root_path.file_name()) else {
        return RootProvisioningState::Settled;
    };
    let Ok(parent) = Dir::open_ambient_dir(parent, cap_std::ambient_authority()) else {
        return RootProvisioningState::Settled;
    };
    let Ok(root) = parent.open_dir_nofollow(Path::new(name)) else {
        return RootProvisioningState::Settled;
    };
    // The first steps are checked before the lock: a creator takes the lock
    // before it adds anything beyond them, so a root seen past them with a free
    // lock has a finished (or failed) creator, never one about to start.
    let recently_modified = fs::symlink_metadata(root_path)
        .and_then(|metadata| metadata.modified())
        .is_ok_and(|modified| {
            now.duration_since(modified)
                .map_or(true, |elapsed| elapsed <= recent)
        });
    if recently_modified && holds_only_first_provisioning_steps(&root) {
        return RootProvisioningState::Starting;
    }
    if provisioning_lock_is_held(&root) {
        RootProvisioningState::InProgress
    } else {
        RootProvisioningState::Settled
    }
}

/// Whether the root is empty, or holds only an empty coordination directory or
/// one containing just the provisioning anchor. At most two entries are read.
pub(super) fn holds_only_first_provisioning_steps(root: &Dir) -> bool {
    let Some(names) = bounded_entry_names(root) else {
        return false;
    };
    match names.as_slice() {
        [] => true,
        [only] if only == COORDINATION_DIRECTORY => root
            .open_dir_nofollow(COORDINATION_DIRECTORY)
            .ok()
            .and_then(|coordination| bounded_entry_names(&coordination))
            .is_some_and(|names| names.iter().all(|name| name == PROVISIONING_LOCK)),
        _ => false,
    }
}

/// Names of a directory holding at most one entry; `None` when it holds more
/// or cannot be read.
pub(super) fn bounded_entry_names(directory: &Dir) -> Option<Vec<String>> {
    let mut names = Vec::with_capacity(1);
    for entry in directory.entries().ok()? {
        if names.len() == 1 {
            return None;
        }
        names.push(entry.ok()?.file_name().into_string().ok()?);
    }
    Some(names)
}

/// Whether another holder has the provisioning lock. Probing takes a shared
/// lock for an instant and releases it explicitly; it never blocks.
pub(super) fn provisioning_lock_is_held(root: &Dir) -> bool {
    let Ok(coordination) = root.open_dir_nofollow(COORDINATION_DIRECTORY) else {
        return false;
    };
    let Ok(anchor) = open_regular_file(&coordination, PROVISIONING_LOCK, false) else {
        return false;
    };
    match HeldFileLock::try_shared(anchor.into_std()) {
        Ok(probe) => {
            let _ = probe.release();
            false
        }
        Err(fs::TryLockError::WouldBlock) => true,
        Err(fs::TryLockError::Error(_)) => false,
    }
}

pub(super) fn provision_layout(
    root: &Dir,
    admission_capacity: u16,
    workspace: Option<WorkspacePolicy>,
) -> Result<(), SessionStoreOpenError> {
    create_private_child_directory(root, Path::new(SESSIONS_DIRECTORY))
        .map_err(|_| SessionStoreOpenError::RootUnavailable)?;
    let coordination = root
        .open_dir_nofollow(COORDINATION_DIRECTORY)
        .map_err(|_| SessionStoreOpenError::RootUnavailable)?;
    create_regular_file(
        &coordination,
        INITIALIZATION_LOCK,
        b"vsift stable lock anchor\n",
    )
    .map_err(|_| SessionStoreOpenError::RootUnavailable)?;
    for index in 0..admission_capacity {
        create_regular_file(
            &coordination,
            &admission_slot_name(index),
            b"vsift stable admission slot\n",
        )
        .map_err(|_| SessionStoreOpenError::RootUnavailable)?;
    }
    let marker = OwnershipMarker {
        schema_version: STORAGE_SCHEMA_VERSION,
        application: String::from("vsift"),
        layout_version: STORAGE_LAYOUT_VERSION,
        admission_capacity,
        workspace: workspace.map(StoredWorkspacePolicy::from_policy),
    };
    let marker_bytes =
        serde_json::to_vec(&marker).map_err(|_| SessionStoreOpenError::RootUnavailable)?;
    create_regular_file(root, OWNERSHIP_FILE, &marker_bytes)
        .map_err(|_| SessionStoreOpenError::RootUnavailable)
}

pub(super) fn rollback_unpublished_root(root: &Dir, parent: &Dir, name: &Path, capacity: u16) {
    let _ = root.remove_file(OWNERSHIP_FILE);
    if let Ok(coordination) = root.open_dir_nofollow(COORDINATION_DIRECTORY) {
        let _ = coordination.remove_file(PROVISIONING_LOCK);
        let _ = coordination.remove_file(INITIALIZATION_LOCK);
        for index in 0..capacity.min(MAX_ADMISSION_CAPACITY) {
            let _ = coordination.remove_file(admission_slot_name(index));
        }
    }
    let _ = root.remove_dir(SESSIONS_DIRECTORY);
    let _ = root.remove_dir(COORDINATION_DIRECTORY);
    let _ = parent.remove_dir(name);
}

/// The free space a workspace keeps after a source copy: 1 GiB, room for
/// the session's metadata generations, records and evidence of a request
/// without filling the disk its commits are made on.
pub const FREE_SPACE_RESERVE_BYTES: u64 = 1024 * 1024 * 1024;

/// Whether [`FilesystemSessionStore::ensure_free_space`] checked anything.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FreeSpaceCheck {
    /// The available space was read and was enough.
    Enforced,
    /// Nothing was checked: only a desktop root's best-effort check answers
    /// this, for a filesystem whose space cannot be read or that reports none
    /// available. A workspace's reserve never does (since #266 not on
    /// Windows either).
    NotEnforced,
}

/// The margin a desktop root keeps beyond a source copy: 16 MiB, room for the
/// session's index entry, manifests and records.
pub const COPY_ROOM_MARGIN_BYTES: u64 = 16 * 1024 * 1024;

/// What a free-space check does when the filesystem's space cannot be read.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum FreeSpaceStrictness {
    /// A worker workspace's reserve is a guarantee: unreadable space is an error.
    Guarantee,
    /// A desktop root's check is a courtesy before a copy: unreadable space is
    /// not checked, and the copy's own write failure stays the backstop.
    BestEffort,
}

/// The decision of [`FilesystemSessionStore::ensure_room_for_copy`] for
/// `available` bytes: best effort, with [`COPY_ROOM_MARGIN_BYTES`] kept free.
/// Shared with the link test route's simulated free space, so a test of a
/// short filesystem is judged by the production rule.
pub(crate) fn decide_copy_room(
    available: Option<u64>,
    incoming_bytes: u64,
) -> Result<FreeSpaceCheck, SessionStorageError> {
    decide_room(
        available,
        incoming_bytes,
        COPY_ROOM_MARGIN_BYTES,
        FreeSpaceStrictness::BestEffort,
    )
}

/// Decides whether `incoming_bytes` and `keep_free` fit in `available`
/// bytes, where `None` is a filesystem whose space could not be read. A pure
/// function, so every branch is tested on every platform; the platforms
/// differ only in how [`available_bytes`] reads the space.
fn decide_room(
    available: Option<u64>,
    incoming_bytes: u64,
    keep_free: u64,
    strictness: FreeSpaceStrictness,
) -> Result<FreeSpaceCheck, SessionStorageError> {
    let Some(available) = available else {
        return match strictness {
            FreeSpaceStrictness::Guarantee => Err(SessionStorageError::Io),
            FreeSpaceStrictness::BestEffort => Ok(FreeSpaceCheck::NotEnforced),
        };
    };
    // Some filesystems report no available blocks whatever they hold; a best
    // effort check cannot tell that from a full one, and the write decides.
    if available == 0 && strictness == FreeSpaceStrictness::BestEffort {
        return Ok(FreeSpaceCheck::NotEnforced);
    }
    if available < incoming_bytes.saturating_add(keep_free) {
        return Err(SessionStorageError::CapacityExhausted);
    }
    Ok(FreeSpaceCheck::Enforced)
}

/// The bytes available to this process on the filesystem that holds the
/// root, or `None` when they cannot be read.
///
/// On Unix: `fstatvfs` on the held root, the blocks available to an
/// unprivileged user (`f_bavail`) times the fragment size.
#[cfg(unix)]
fn available_bytes(root: &Dir, _root_path: &Path) -> Option<u64> {
    rustix::fs::fstatvfs(root)
        .ok()
        .map(|statistics| statistics.f_bavail.saturating_mul(statistics.f_frsize))
}

/// The bytes available to this process on the filesystem that holds the
/// root, or `None` when they cannot be read.
///
/// On Windows (#266): `fs4::available_space` on the root's canonical path,
/// which finds the path's volume (`GetVolumePathNameW`, so a folder mounted
/// from another volume reads that volume) and reads the bytes free to the
/// caller (`GetDiskFreeSpaceExW`'s first answer, which honours a per-user disk
/// quota): the counterpart of `f_bavail`. Why a path and not the held handle:
/// the handle-based query (`NtQueryVolumeInformationFile`) and the
/// `windows` crate's free-space calls are all `unsafe`, which `VSift` crates
/// forbid; and the canonical path is what the root's DACL check already reads
/// on Windows ([`validate_platform_root_permissions`]). A path that names
/// another folder than the held root by the time it is read (only its owner
/// can rename a private root) would give another volume's number, which can
/// only make this check wrong, never a commit.
#[cfg(windows)]
fn available_bytes(_root: &Dir, root_path: &Path) -> Option<u64> {
    fs4::available_space(root_path).ok()
}

/// The validated workspace policy a marker records, if any. A recorded
/// policy that is out of range is damage: the marker is refused whole.
fn marker_workspace(
    marker: &OwnershipMarker,
) -> Result<Option<WorkspacePolicy>, SessionStoreOpenError> {
    marker
        .workspace
        .map(|stored| {
            stored
                .policy(marker.admission_capacity)
                .ok_or(SessionStoreOpenError::InvalidOwnership)
        })
        .transpose()
}

/// Whether a directory's filesystem offers OS-crash durability on this host.
fn dir_offers_os_crash_durability(directory: &Dir) -> bool {
    storage_capabilities(directory).supports(DurabilityRequirement::Durable)
}

pub(super) fn admission_slot_name(index: u16) -> String {
    format!("admission-{index:03}.lock")
}

#[cfg(unix)]
pub(super) fn validate_same_object(
    path_metadata: &fs::Metadata,
    root: &Dir,
) -> Result<(), SessionStoreOpenError> {
    use cap_fs_ext::MetadataExt;
    let held_metadata = root
        .dir_metadata()
        .map_err(|_| SessionStoreOpenError::RootUnavailable)?;
    if path_metadata.dev() != held_metadata.dev() || path_metadata.ino() != held_metadata.ino() {
        return Err(SessionStoreOpenError::RootUnavailable);
    }
    Ok(())
}

#[cfg(windows)]
pub(super) fn validate_same_object(
    _path_metadata: &fs::Metadata,
    root: &Dir,
) -> Result<(), SessionStoreOpenError> {
    let held_metadata = root
        .dir_metadata()
        .map_err(|_| SessionStoreOpenError::RootUnavailable)?;
    if !held_metadata.is_dir() {
        return Err(SessionStoreOpenError::RootUnavailable);
    }
    Ok(())
}

#[cfg(unix)]
pub(super) fn validate_platform_root_permissions(
    _root_path: &Path,
    root: &Dir,
) -> Result<(), SessionStoreOpenError> {
    use cap_std::fs::PermissionsExt;
    let metadata = root
        .dir_metadata()
        .map_err(|_| SessionStoreOpenError::RootUnavailable)?;
    if metadata.permissions().mode() & 0o077 != 0
        || cap_std::fs::MetadataExt::uid(&metadata) != rustix::process::getuid().as_raw()
    {
        return Err(SessionStoreOpenError::RootNotPrivate);
    }
    Ok(())
}

#[cfg(windows)]
pub(super) fn validate_platform_root_permissions(
    root_path: &Path,
    _root: &Dir,
) -> Result<(), SessionStoreOpenError> {
    use windows_acl::{
        acl::{ACL, AceType},
        helper::{current_user, name_to_sid, sid_to_string},
    };

    let username = current_user().ok_or(SessionStoreOpenError::RootNotPrivate)?;
    let user_sid = name_to_sid(&username, None)
        .ok()
        .and_then(|mut sid| sid_to_string(sid.as_mut_ptr().cast()).ok())
        .ok_or(SessionStoreOpenError::RootNotPrivate)?;
    // The extended-length form, read at any length (#469).
    let path = crate::private_user_root::security_read_path(root_path)
        .ok_or(SessionStoreOpenError::RootNotPrivate)?;
    let acl =
        ACL::from_file_path(&path, false).map_err(|_| SessionStoreOpenError::RootNotPrivate)?;
    let entries = acl
        .all()
        .map_err(|_| SessionStoreOpenError::RootNotPrivate)?;
    let trusted = [user_sid.as_str(), "S-1-5-18", "S-1-5-32-544"];
    let current_user_allowed = entries.iter().any(|entry| {
        matches!(
            entry.entry_type,
            AceType::AccessAllow
                | AceType::AccessAllowCallback
                | AceType::AccessAllowObject
                | AceType::AccessAllowCallbackObject
        ) && entry.string_sid == user_sid
    });
    let unsafe_entry = entries.iter().any(|entry| {
        entry.entry_type == AceType::Unknown
            || (matches!(
                entry.entry_type,
                AceType::AccessAllow
                    | AceType::AccessAllowCallback
                    | AceType::AccessAllowObject
                    | AceType::AccessAllowCallbackObject
            ) && !trusted.contains(&entry.string_sid.as_str()))
    });
    if unsafe_entry {
        return Err(SessionStoreOpenError::RootNotPrivate);
    }
    if !current_user_allowed {
        // Opened through another trusted entry (an elevated administrator):
        // the user's own entry is gone, which is #443's broken root, not a
        // root shared with other accounts.
        return Err(SessionStoreOpenError::RootOwnerAccessMissing);
    }
    Ok(())
}

/// Takes `weight` of the root's `capacity` units. When they are taken and
/// queued work holds them (ADR 0033 section 6), the caller demands them and
/// waits up to [`vsift_domain::QUEUED_YIELD_WAIT`] for the queued work to give
/// them back at its next chunk boundary; otherwise it is refused at once, as
/// before.
pub(super) fn acquire_admission(
    root: &Dir,
    capacity: u16,
    weight: u16,
) -> Result<FilesystemAdmissionPermit, SessionStorageError> {
    acquire_admission_observed(root, capacity, weight, &mut || {})
}

/// [`acquire_admission`] with `after_busy` called each time the slots have
/// just been found taken, before the queued work's marker is read. Production
/// passes a no-op; a test passes what makes queued work yield at exactly that
/// instant, which is the window the race needs (see [`wait_for_queued_work`]).
pub(super) fn acquire_admission_observed(
    root: &Dir,
    capacity: u16,
    weight: u16,
    after_busy: &mut dyn FnMut(),
) -> Result<FilesystemAdmissionPermit, SessionStorageError> {
    match acquire_slots(root, capacity, weight) {
        Err(SessionStorageError::Busy) => wait_for_queued_work(root, capacity, weight, after_busy),
        other => other,
    }
}

/// Waits, demanding capacity, for queued work to give back the slots it holds.
/// The wait sleeps the calling thread: it happens only while queued work holds
/// the root's capacity, and is bounded. It serves the session's own writes
/// (a generation, an artifact) and the media adapter's admission; a
/// recognition waits in the application instead, where it is announced
/// (`RevisionStore::demand_capacity`).
///
/// **The wait is made off the runtime** (`off_the_runtime`, once around the
/// whole wait), because most callers are async code on a runtime's worker:
/// the media adapter's frames, probes and visual windows, on-screen text,
/// speakers, an ingest copy and the evidence and artifact commits. Sleeping
/// there held up the worker's other tasks, and the queued run among them
/// could then never reach the boundary where it gives way (#707).
///
/// **The window.** The slots are found taken, and only afterwards is the queued
/// work's marker read. Queued work can give both back between the two: reading
/// the marker as gone then says nothing about the slots, which are free, and
/// refusing the caller there would be refusing it with nothing in its way.
/// Queued work releases its slots before its marker (the marker is the last
/// lock of the permit's list, and a list drops in order), so a marker read as
/// gone means the slots are free, and one more attempt takes them. Whatever it
/// returns is the answer: it is not repeated, because by now someone else
/// taking the slots is ordinary contention.
///
/// **The demand is asked for again until it is recorded.** Queued work looks
/// for demands by taking the demand lock exclusively for an instant, and a
/// demand made at that instant is not recorded. Asked for only once, it left
/// the caller waiting for queued work that never learned of it, until the
/// caller was refused.
fn wait_for_queued_work(
    root: &Dir,
    capacity: u16,
    weight: u16,
    after_busy: &mut dyn FnMut(),
) -> Result<FilesystemAdmissionPermit, SessionStorageError> {
    let coordination = root
        .open_dir_nofollow(COORDINATION_DIRECTORY)
        .map_err(map_storage_io)?;
    after_busy();
    if !super::queue::queued_work_holds(&coordination) {
        // The marker is gone, and the permit drops its slots before its
        // marker (`FilesystemAdmissionPermit` keeps the marker last), so the
        // slots are free now: one more attempt, answered as it answers.
        return acquire_slots(root, capacity, weight);
    }
    super::off_the_runtime(|| {
        let mut demand = super::queue::demand_capacity(&coordination);
        let started = std::time::Instant::now();
        loop {
            std::thread::sleep(vsift_domain::QUEUED_YIELD_POLL);
            match acquire_slots(root, capacity, weight) {
                Err(SessionStorageError::Busy) => {}
                other => return other,
            }
            after_busy();
            if !super::queue::queued_work_holds(&coordination) {
                // Given back between the attempt and the look: the same reading.
                return acquire_slots(root, capacity, weight);
            }
            if demand.is_none() {
                demand = super::queue::demand_capacity(&coordination);
            }
            // The wait is over: the caller is refused, as for any contention.
            if started.elapsed() >= vsift_domain::QUEUED_YIELD_WAIT {
                return Err(SessionStorageError::Busy);
            }
        }
    })
}

/// Takes `weight` free slots of the root's `capacity`, or none.
fn acquire_slots(
    root: &Dir,
    capacity: u16,
    weight: u16,
) -> Result<FilesystemAdmissionPermit, SessionStorageError> {
    let coordination = root
        .open_dir_nofollow(COORDINATION_DIRECTORY)
        .map_err(map_storage_io)?;
    let mut slots = Vec::with_capacity(usize::from(weight));
    for index in 0..capacity {
        let slot = open_regular_file(&coordination, &admission_slot_name(index), true)
            .map_err(map_storage_io)?
            .into_std();
        match HeldFileLock::try_exclusive(slot) {
            Ok(held) => slots.push(held),
            Err(fs::TryLockError::WouldBlock) => {}
            Err(fs::TryLockError::Error(error)) => return Err(map_storage_io(error)),
        }
        if slots.len() == usize::from(weight) {
            return Ok(FilesystemAdmissionPermit::of_slots(slots));
        }
    }
    Err(SessionStorageError::Busy)
}

/// A failure to open or read the root's layout: `damage` for an unexpected
/// entry, but [`SessionStoreOpenError::RootUnavailable`] (`STORAGE_IO`) when the
/// storage itself failed (see [`super::map_committed_io`]), so a failing or
/// shut-down filesystem is never reported as a tampered root.
fn layout_error(error: &io::Error, damage: SessionStoreOpenError) -> SessionStoreOpenError {
    if is_storage_failure(error) {
        SessionStoreOpenError::RootUnavailable
    } else {
        damage
    }
}

pub(super) fn validate_root_layout(root: &Dir) -> Result<OwnershipMarker, SessionStoreOpenError> {
    // A marker that is not there at all is a directory `VSift` did not create
    // (the creator writes the marker last), which a person must be able to tell
    // from a marker that is there and wrong: only the second is damage.
    let ownership = open_regular_file(root, OWNERSHIP_FILE, false).map_err(|error| {
        let damage = if error.kind() == io::ErrorKind::NotFound {
            SessionStoreOpenError::OwnershipMarkerMissing
        } else {
            SessionStoreOpenError::InvalidOwnership
        };
        layout_error(&error, damage)
    })?;
    let bytes = read_bounded(ownership)
        .map_err(|error| layout_error(&error, SessionStoreOpenError::InvalidOwnership))?;
    let marker: OwnershipMarker =
        serde_json::from_slice(&bytes).map_err(|_| SessionStoreOpenError::InvalidOwnership)?;
    if marker.schema_version != STORAGE_SCHEMA_VERSION
        || marker.application != "vsift"
        || marker.layout_version != STORAGE_LAYOUT_VERSION
        || !(1..=MAX_ADMISSION_CAPACITY).contains(&marker.admission_capacity)
    {
        return Err(SessionStoreOpenError::InvalidOwnership);
    }
    marker_workspace(&marker)?;

    root.open_dir_nofollow(SESSIONS_DIRECTORY)
        .map_err(|error| layout_error(&error, SessionStoreOpenError::InvalidLayout))?;
    let coordination = root
        .open_dir_nofollow(COORDINATION_DIRECTORY)
        .map_err(|error| layout_error(&error, SessionStoreOpenError::InvalidLayout))?;
    open_regular_file(&coordination, INITIALIZATION_LOCK, true)
        .map_err(|error| layout_error(&error, SessionStoreOpenError::InvalidLayout))?;
    for index in 0..marker.admission_capacity {
        open_regular_file(&coordination, &admission_slot_name(index), true)
            .map_err(|error| layout_error(&error, SessionStoreOpenError::InvalidLayout))?;
    }
    Ok(marker)
}

#[cfg(test)]
mod root_name_tests {
    use std::path::Path;

    use super::{SessionStoreOpenError, root_name_is_allowed, validate_root_selection};

    /// The hostile name the SEC-T02 tests put in a parent folder because the
    /// root refused it on Linux (#232): it holds `:` twice, which is why.
    const SEC_T02_NAME: &str =
        "roo\u{202e}ts\u{200b}\u{1b}]8;;https:example.invalid\u{7}x\u{1b}[31m\nForged: line\u{85}";
    /// The same controls without the colons.
    const CONTROLS: &str =
        "roo\u{202e}ts\u{200b}\u{1b}]8;;https//example.invalid\u{7}x\u{1b}[31m\nForged line\u{85}";

    /// #232: what refused the hostile root name on Linux was the colon, which
    /// every platform refuses on purpose (an alternate data stream on
    /// Windows), and the refusal now has a cause of its own. The control
    /// characters themselves are allowed where the system allows them, and
    /// refused up front on Windows, which never allows them.
    #[test]
    fn the_root_name_rule_refuses_the_colon_and_allows_controls_where_the_system_does() {
        for refused in [
            "",
            "a:b",
            "sessions ",
            "sessions.",
            "CON",
            "nul.txt",
            "LPT9",
            SEC_T02_NAME,
        ] {
            assert!(!root_name_is_allowed(refused), "{refused:?}");
        }
        for allowed in [
            "sessions",
            "private sessions",
            "VSift-sessions",
            "con-tent",
            ".hidden",
        ] {
            assert!(root_name_is_allowed(allowed), "{allowed:?}");
        }
        assert_eq!(root_name_is_allowed(CONTROLS), cfg!(not(windows)));
        for windows_only in ["a<b", "a>b", "a\"b", "a|b", "a?b", "a*b", "a\u{7}b", "a\nb"] {
            assert_eq!(
                root_name_is_allowed(windows_only),
                cfg!(not(windows)),
                "{windows_only:?}"
            );
        }
    }

    /// The refusal is the typed `RootNameNotAllowed`, not the generic
    /// `RootUnavailable` it used to be, and it comes before anything is made.
    #[test]
    fn a_refused_root_name_is_its_own_cause() {
        let base = std::env::temp_dir();
        assert_eq!(
            validate_root_selection(&base.join(SEC_T02_NAME)),
            Err(SessionStoreOpenError::RootNameNotAllowed)
        );
        assert_eq!(
            validate_root_selection(&base.join("vsift-root:stream")),
            Err(SessionStoreOpenError::RootNameNotAllowed)
        );
        assert_eq!(validate_root_selection(&base.join("sessions")), Ok(()));
        assert_eq!(
            validate_root_selection(Path::new("relative")),
            Err(SessionStoreOpenError::RootMustBeAbsolute)
        );
    }
}

#[cfg(test)]
mod room_tests {
    use super::{FreeSpaceCheck, FreeSpaceStrictness, SessionStorageError, decide_room};

    const GIB: u64 = 1024 * 1024 * 1024;
    const BOTH: [FreeSpaceStrictness; 2] = [
        FreeSpaceStrictness::Guarantee,
        FreeSpaceStrictness::BestEffort,
    ];

    #[test]
    fn enough_room_is_enforced_and_too_little_is_exhausted_for_both() {
        for strictness in BOTH {
            assert_eq!(
                decide_room(Some(10 * GIB), GIB, GIB, strictness),
                Ok(FreeSpaceCheck::Enforced)
            );
            assert_eq!(
                decide_room(Some(2 * GIB), GIB, GIB, strictness),
                Ok(FreeSpaceCheck::Enforced),
                "exactly enough"
            );
            assert_eq!(
                decide_room(Some(2 * GIB - 1), GIB, GIB, strictness),
                Err(SessionStorageError::CapacityExhausted)
            );
        }
    }

    /// A workspace's reserve is a guarantee: space that cannot be read is an
    /// error, as it always was.
    #[test]
    fn a_guarantee_refuses_space_it_cannot_read_and_a_full_filesystem() {
        assert_eq!(
            decide_room(None, 0, GIB, FreeSpaceStrictness::Guarantee),
            Err(SessionStorageError::Io)
        );
        assert_eq!(
            decide_room(Some(0), 0, GIB, FreeSpaceStrictness::Guarantee),
            Err(SessionStorageError::CapacityExhausted)
        );
    }

    /// A desktop root's check never refuses an ingest because the filesystem
    /// is unreadable or reports nothing available: the copy's write decides.
    #[test]
    fn a_best_effort_check_does_not_refuse_what_it_cannot_measure() {
        assert_eq!(
            decide_room(None, GIB, 16 * 1024 * 1024, FreeSpaceStrictness::BestEffort),
            Ok(FreeSpaceCheck::NotEnforced)
        );
        assert_eq!(
            decide_room(
                Some(0),
                GIB,
                16 * 1024 * 1024,
                FreeSpaceStrictness::BestEffort
            ),
            Ok(FreeSpaceCheck::NotEnforced)
        );
    }
}
