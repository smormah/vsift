//! A probe whose `FFprobe` refuses decoders (L-227; ADR 0012, note of
//! 2026-12-24).
//!
//! Every input `VSift` opens carries a closed list of decoders, and a person's
//! own `FFmpeg` can have ones the list has never heard of. The adapter then adds
//! what the failed run named and runs once more, never adding `libaribb24`.
//! The standard-library stand-in `vsift-smoke-fixture` plays the `FFprobe` and
//! counts its runs, so these tests need no media tool.

use std::{
    env,
    error::Error,
    ffi::OsStr,
    fs,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

use vsift_application::{InitializeSessionStorage, InitializeSessionStorageRequest};
use vsift_domain::{DurabilityRequirement, MediaDescription, OperationId, SessionId};
use vsift_infrastructure::{
    FfmpegMedia, FilesystemSessionStore, HostIsolation, MediaError, MediaProviderConformance,
    ProcessCancellation, SourceSnapshot, TrustedExecutable,
};

#[path = "support/stage_program.rs"]
mod stage_program;

type TestResult = Result<(), Box<dyn Error>>;

const STAND_IN: &str = env!("CARGO_BIN_EXE_vsift-smoke-fixture");
const OWNED_PREFIX: &str = "vsift-decoder-list-";
/// The file the stand-in adds one line to for each run.
const RUNS_FILE: &str = "vsift-smoke-runs";
static NEXT_ROOT: AtomicU64 = AtomicU64::new(0);

struct OwnedRoot(PathBuf);

impl Drop for OwnedRoot {
    fn drop(&mut self) {
        if self
            .0
            .file_name()
            .and_then(OsStr::to_str)
            .is_some_and(|name| name.starts_with(OWNED_PREFIX))
        {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
}

/// Probes F01 with the stand-in under `behaviour`: the answer, and how often
/// the stand-in ran.
async fn probe_with(
    behaviour: &str,
) -> Result<(Result<MediaDescription, MediaError>, usize), Box<dyn Error>> {
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
    let path = env::temp_dir().join(format!(
        "{OWNED_PREFIX}{}-{stamp}-{}",
        std::process::id(),
        NEXT_ROOT.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir(&path)?;
    let root = OwnedRoot(fs::canonicalize(&path)?);
    let program = root
        .0
        .join(format!("ffprobe-{behaviour}{}", env::consts::EXE_SUFFIX));
    stage_program::stage_program(STAND_IN, &program)?;
    let stand_in = TrustedExecutable::explicit(&program)?;

    let sessions = root.0.join("sessions");
    let session_id = SessionId::parse("ses_0123456789abcdef")?;
    InitializeSessionStorage::new(FilesystemSessionStore::provision_default(&sessions)?)
        .execute(InitializeSessionStorageRequest::new(
            session_id.clone(),
            OperationId::parse("op_0123456789abcdef")?,
            DurabilityRequirement::Ephemeral,
        ))
        .await?;
    let store = FilesystemSessionStore::open_existing(&sessions)?;
    let snapshot = SourceSnapshot::stage(
        &store,
        &session_id,
        &OperationId::parse("op_1111111111111111")?,
        &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/corpus/generated/F01.mp4"),
    )?;
    let media = FfmpegMedia::new(
        MediaProviderConformance::r0(stand_in.clone(), stand_in),
        HostIsolation::ProcessOnly,
        &store,
    );
    let probed = media.probe(&snapshot, ProcessCancellation::new()).await;
    drop(snapshot);
    let runs = fs::read_to_string(root.0.join(RUNS_FILE))?.lines().count();
    Ok((probed, runs))
}

/// Two streams need decoders the list does not know: the first run names both,
/// so one more run reads the file.
#[tokio::test]
async fn unknown_decoders_are_added_together_for_one_more_run() -> TestResult {
    let (probed, runs) = probe_with("newdecoders").await?;
    assert_eq!(probed?.streams.len(), 1);
    assert_eq!(runs, 2);
    Ok(())
}

/// The blocked library is refused for good: the file is not read, and nothing
/// runs again for it.
#[tokio::test]
async fn the_blocked_decoder_is_refused_without_another_run() -> TestResult {
    let (probed, runs) = probe_with("blockeddecoder").await?;
    assert!(
        matches!(probed, Err(MediaError::ProviderRejected)),
        "{probed:?}"
    );
    assert_eq!(runs, 1);
    Ok(())
}

/// Each refusal logs about 1 KiB, the list included. Enough of them pass the
/// diagnostics bound, which is an error and never an answer.
#[tokio::test]
async fn more_refusals_than_the_log_may_hold_are_a_typed_error() -> TestResult {
    let (probed, runs) = probe_with("manydecoders").await?;
    assert!(matches!(probed, Err(MediaError::OutputLimit)), "{probed:?}");
    assert_eq!(runs, 1);
    Ok(())
}
