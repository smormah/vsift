//! Running one tool's command (ADR 0039 section 2): this same executable, by
//! its own path, with an explicit argument list and no shell; standard output
//! and error captured up to a bound; read until the process has exited *and*
//! both pipes have closed, within a deadline (planner's condition 3).
//!
//! A background runner that `job start` launches never holds these pipes: it
//! starts with null standard streams on every system (on Windows with an
//! explicit inheritance list, ADR 0026). If one ever did, the call would wait
//! for the whole transcription; the deadline turns that into a typed failure
//! and the contract test of section 15 turns it into a failing build.

use std::{
    ffi::OsString,
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};

use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWriteExt},
    process::{Child, Command},
    sync::Semaphore,
};

/// Most bytes of standard output kept: far above any v1 envelope a bounded
/// command prints (pages hold at most 100 items).
pub(crate) const MAX_OUTPUT_BYTES: usize = 8 * 1024 * 1024;

/// Most bytes of standard error kept. Standard error is never forwarded to
/// the client; it is read only so that the child never blocks on a full pipe.
const MAX_ERROR_BYTES: usize = 64 * 1024;

/// How long a child asked to stop (SIGTERM on Unix) has before it is killed.
#[cfg(unix)]
const STOP_GRACE: Duration = Duration::from_secs(5);

/// At most this many commands run at once; further calls wait their turn
/// (ADR 0039 section 2). The engine's own admission still answers `BUSY`.
pub(crate) const MAX_RUNNING: usize = 2;

/// How the server starts commands: which executable, with which operator
/// options, and how many at once.
#[derive(Debug)]
pub(crate) struct Runner {
    executable: PathBuf,
    folder: PathBuf,
    operator: Vec<OsString>,
    slots: Semaphore,
}

/// What a command produced.
#[derive(Debug)]
pub(crate) enum Finished {
    /// It exited and both pipes closed within the bounds. Its exit status
    /// is not kept: a v1 failure exits non-zero and is still the answer, so
    /// the envelope alone decides.
    Exited {
        /// Its standard output.
        output: Vec<u8>,
    },
    /// It could not be started.
    NotStarted,
    /// It printed more than [`MAX_OUTPUT_BYTES`]; it was ended.
    OutputTooLarge,
    /// It ran past its deadline; it was ended.
    DeadlineExceeded,
    /// The client cancelled the call; it was ended.
    Cancelled,
}

impl Runner {
    /// A runner of `executable`, whose commands all receive `operator` (the
    /// caller's `--session-root` and `--host-isolation`).
    pub(crate) fn new(executable: PathBuf, operator: Vec<OsString>) -> Self {
        let folder = executable
            .parent()
            .map_or_else(PathBuf::new, Path::to_path_buf);
        Self {
            executable,
            folder,
            operator,
            slots: Semaphore::new(MAX_RUNNING),
        }
    }

    /// The operator options every command receives.
    pub(crate) fn operator(&self) -> &[OsString] {
        &self.operator
    }

    /// Runs one command, waiting for a free slot first. `cancelled` resolves
    /// when the client cancels the call.
    pub(crate) async fn run(
        &self,
        arguments: Vec<OsString>,
        input: Option<Vec<u8>>,
        deadline: Duration,
        cancelled: impl Future<Output = ()>,
    ) -> Finished {
        tokio::pin!(cancelled);
        let permit = tokio::select! {
            permit = self.slots.acquire() => permit,
            () = &mut cancelled => return Finished::Cancelled,
        };
        let Ok(_permit) = permit else {
            return Finished::NotStarted;
        };
        let Ok(mut child) = self.spawn(&arguments, input.is_some()) else {
            return Finished::NotStarted;
        };
        let finished = tokio::select! {
            finished = tokio::time::timeout(deadline, collect(&mut child, input)) => match finished {
                Ok(finished) => finished,
                Err(_) => Some(Finished::DeadlineExceeded),
            },
            () = &mut cancelled => Some(Finished::Cancelled),
        };
        match finished {
            Some(Finished::Exited { output }) => Finished::Exited { output },
            Some(other) => {
                stop(&mut child).await;
                other
            }
            None => {
                stop(&mut child).await;
                Finished::NotStarted
            }
        }
    }

    fn spawn(&self, arguments: &[OsString], with_input: bool) -> std::io::Result<Child> {
        let mut command = Command::new(&self.executable);
        command
            .args(arguments)
            .current_dir(&self.folder)
            .stdin(if with_input {
                Stdio::piped()
            } else {
                Stdio::null()
            })
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            // A call the client abandons never leaves its command running.
            .kill_on_drop(true);
        #[cfg(windows)]
        {
            // No console window for a server started without one. The child
            // is not put in a job object of ours: `job start`'s runner must
            // leave it as it leaves an IDE's, and the CLI already ends its
            // own providers with a kill-on-close job when it is ended.
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            command.creation_flags(CREATE_NO_WINDOW);
        }
        command.spawn()
    }
}

/// Feeds the child its input, then reads both pipes to their end and waits
/// for its exit. `None` when a pipe could not be taken or read.
async fn collect(child: &mut Child, input: Option<Vec<u8>>) -> Option<Finished> {
    let stdin = child.stdin.take();
    let stdout = child.stdout.take()?;
    let stderr = child.stderr.take()?;
    let feed = async move {
        if let (Some(mut stdin), Some(input)) = (stdin, input) {
            // A child that stops reading early is answered by its own exit.
            let _ = stdin.write_all(&input).await;
            let _ = stdin.shutdown().await;
        }
    };
    let (output, _error, (), status) = tokio::join!(
        bounded(stdout, MAX_OUTPUT_BYTES),
        bounded(stderr, MAX_ERROR_BYTES),
        feed,
        child.wait(),
    );
    status.ok()?;
    match output {
        Bounded::Within(output) => Some(Finished::Exited { output }),
        Bounded::Over => Some(Finished::OutputTooLarge),
        Bounded::Failed => None,
    }
}

/// What a bounded read of one pipe found.
enum Bounded {
    Within(Vec<u8>),
    Over,
    Failed,
}

/// Reads `pipe` to its end, keeping at most `limit` bytes; a longer stream is
/// read on (and dropped) so that the child never blocks writing it.
async fn bounded(mut pipe: impl AsyncRead + Unpin, limit: usize) -> Bounded {
    let mut kept = Vec::new();
    let mut over = false;
    let mut buffer = vec![0_u8; 64 * 1024];
    loop {
        match pipe.read(&mut buffer).await {
            Ok(0) => break,
            Ok(read) => {
                let chunk = buffer.get(..read).unwrap_or_default();
                if kept.len() + chunk.len() > limit {
                    over = true;
                } else if !over {
                    kept.extend_from_slice(chunk);
                }
            }
            Err(_) => return Bounded::Failed,
        }
    }
    if over {
        Bounded::Over
    } else {
        Bounded::Within(kept)
    }
}

/// Ends a child that must not run on. On Unix it is first asked to stop
/// (SIGTERM, which the CLI turns into a clean cancellation that also ends its
/// providers) and killed after a grace; on Windows it is ended at once, and
/// its kill-on-close job ends its providers.
async fn stop(child: &mut Child) {
    #[cfg(unix)]
    {
        let asked = child
            .id()
            .and_then(|id| i32::try_from(id).ok())
            .and_then(rustix::process::Pid::from_raw)
            .is_some_and(|pid| {
                rustix::process::kill_process(pid, rustix::process::Signal::TERM).is_ok()
            });
        if asked && tokio::time::timeout(STOP_GRACE, child.wait()).await.is_ok() {
            return;
        }
    }
    let _ = child.start_kill();
    let _ = child.wait().await;
}

#[cfg(test)]
mod tests;
