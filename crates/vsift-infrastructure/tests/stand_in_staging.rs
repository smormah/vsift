//! #651: a program a test copies and then starts must start, however many
//! other threads of the test binary start processes at the same moment.
//!
//! Linux only: `ETXTBSY` ("text file busy") is how it refuses to start a file
//! that a process still holds open for writing. A test binary's tests are
//! threads of one process; a thread that forks while another thread's copy is
//! being written hands the child that write handle, and the child keeps it
//! until it calls exec. A copy started in that window fails to start, and the
//! process supervisor reports a failed start (`OnlineStepFailed` in
//! `page_acquisition`).
//!
//! The first test pins the helper the other tests stage their programs with.
//! The second is a diagnostic that is not run by default: it makes the same
//! copies with `fs::copy` and prints how many of them met the race, which shows
//! the cause and that the first test is able to see it.

#![cfg(target_os = "linux")]

#[path = "support/stage_program.rs"]
mod stage_program;

use std::{
    error::Error,
    fs, io,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    thread,
};

type TestResult<T = ()> = Result<T, Box<dyn Error>>;

/// A program that starts and ends at once (without a scenario file it reports
/// that and exits).
const PROGRAM: &str = env!("CARGO_BIN_EXE_vsift-yt-dlp-stand-in");
const PREFIX: &str = "vsift-stand-in-staging-test-";
/// Copies made and started in each run.
const ROUNDS: u32 = 300;
/// Threads that start processes all the while, as the other tests of a binary do.
const FORKERS: usize = 3;

static NEXT_FOLDER: AtomicU64 = AtomicU64::new(0);

/// A folder this test made, removed when it drops.
struct Folder(PathBuf);

impl Folder {
    fn new() -> TestResult<Self> {
        let sequence = NEXT_FOLDER.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("{PREFIX}{}-{sequence}", std::process::id()));
        fs::create_dir(&path)?;
        Ok(Self(path))
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn start(program: &Path) -> io::Result<()> {
    Command::new(program)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|_| ())
}

/// Stages and starts `ROUNDS` copies with `stage` while `FORKERS` other threads
/// start processes, and returns how many copies failed to start because the
/// file was busy. Any other failure is an error.
fn busy_starts(stage: fn(&Path, &Path) -> io::Result<()>) -> TestResult<u32> {
    let folder = Folder::new()?;
    let stop = Arc::new(AtomicBool::new(false));
    let forkers: Vec<_> = (0..FORKERS)
        .map(|_| {
            let stop = Arc::clone(&stop);
            thread::spawn(move || {
                while !stop.load(Ordering::Relaxed) {
                    let _ = start(Path::new(PROGRAM));
                }
            })
        })
        .collect();

    let mut busy = 0;
    let mut outcome = Ok(());
    for round in 0..ROUNDS {
        let target = folder.0.join(format!("staged-{round}"));
        let result = stage(Path::new(PROGRAM), &target).and_then(|()| start(&target));
        match result {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::ExecutableFileBusy => busy += 1,
            Err(error) => {
                outcome = Err(error);
                break;
            }
        }
        let _ = fs::remove_file(&target);
    }

    stop.store(true, Ordering::Relaxed);
    for forker in forkers {
        forker
            .join()
            .map_err(|_| io::Error::other("a forker thread ended abnormally"))?;
    }
    outcome?;
    Ok(busy)
}

#[test]
fn a_program_staged_by_the_helper_always_starts_while_other_threads_start_processes() -> TestResult
{
    let busy = busy_starts(|source, target| stage_program::stage_program(source, target))?;

    assert_eq!(
        busy, 0,
        "{busy} of {ROUNDS} staged copies were busy when started"
    );
    Ok(())
}

/// Diagnostic for #651, not part of the gate: stages and starts `ROUNDS`
/// copies of the program with a plain `fs::copy`, while `FORKERS` other
/// threads start processes, and prints how many of the starts failed with
/// `ETXTBSY`. It asserts nothing, because the count is not deterministic: it
/// depends on scheduling and on the machine.
///
/// Run it on Linux with
/// `cargo test -p vsift-infrastructure --test stand_in_staging -- --ignored --nocapture`
/// and compare the count with the first test's, which must be zero.
#[test]
#[ignore = "diagnostic for #651: prints how often a plain copy meets the race; asserts nothing"]
fn a_plain_copy_can_be_busy_when_other_threads_start_processes() -> TestResult {
    let busy = busy_starts(|source, target| fs::copy(source, target).map(|_| ()))?;

    println!("plain fs::copy: {busy} of {ROUNDS} copies were busy when started (ETXTBSY)");
    Ok(())
}
