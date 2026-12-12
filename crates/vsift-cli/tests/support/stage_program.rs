//! Staging a program that a test then starts (#651).
//!
//! Included by the test files that copy a stand-in and run the copy, with
//! `#[path = "support/stage_program.rs"] mod stage_program;`. The
//! `vsift-infrastructure` crate keeps its own copy of this file, with the same
//! text: tests do not share code across crates.

use std::{fs, io, path::Path};

/// The explicit executable that copies the program on Linux.
#[cfg(target_os = "linux")]
const COPY_TOOL: &str = "/bin/cp";

/// Puts a copy of the program at `source` at `target`, so that the copy can be
/// started at once.
///
/// A test binary runs its tests as threads of one process, and each starts
/// processes. If a thread copies with `fs::copy` while another thread forks,
/// the child inherits the copy's write handle and keeps it until it calls
/// exec. Starting the copy in that window fails on Linux with `ETXTBSY` ("text
/// file busy"), which the process supervisor reports as a failed start (#651).
///
/// On Linux the copy is therefore made by `cp` in a process of its own: the
/// only process that ever holds a write handle on `target` is `cp`, which has
/// ended when the copy is done, so no child of the test binary can hold one.
/// `cp` is preferred to a hard link, which shares one inode with the built
/// program: a test that changes the staged file's mode or content would then
/// change the built program too, and a link fails across volumes. Windows and
/// macOS copy in process, as before.
///
/// # Errors
///
/// Fails when `source` cannot be read, `target` cannot be written, or `cp`
/// ends unsuccessfully.
pub(crate) fn stage_program(source: impl AsRef<Path>, target: impl AsRef<Path>) -> io::Result<()> {
    let (source, target) = (source.as_ref(), target.as_ref());
    #[cfg(target_os = "linux")]
    {
        use std::process::{Command, Stdio};

        match Command::new(COPY_TOOL)
            .arg("--")
            .arg(source)
            .arg(target)
            .stdin(Stdio::null())
            .status()
        {
            Ok(status) if status.success() => Ok(()),
            Ok(status) => Err(io::Error::other(format!("{COPY_TOOL} ended with {status}"))),
            // A machine without `cp` at that path still stages, with the race.
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                fs::copy(source, target).map(|_| ())
            }
            Err(error) => Err(error),
        }
    }
    #[cfg(not(target_os = "linux"))]
    {
        fs::copy(source, target).map(|_| ())
    }
}
