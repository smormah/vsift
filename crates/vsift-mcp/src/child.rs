//! Running one tool's command (ADR 0039 section 2): this same executable, by
//! its own path, with an explicit argument list and no shell; standard output
//! output read to its end within a bound and the process waited for to its
//! exit, within a deadline (the planner's conditions 3 of the design and 4 of
//! the review of #662).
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
    sync::Arc,
    time::Duration,
};

use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWriteExt},
    process::{Child, ChildStdin, Command},
    sync::{Semaphore, oneshot, watch},
};

/// Most bytes of standard output kept: far above any v1 envelope a bounded
/// command prints (pages hold at most 100 items).
pub(crate) const MAX_OUTPUT_BYTES: usize = 8 * 1024 * 1024;

/// How long a child asked to stop (SIGTERM on Unix) has before it is killed.
#[cfg(unix)]
const STOP_GRACE: Duration = Duration::from_secs(5);

/// How long the server waits, when it ends, for the commands it stops.
const SHUTDOWN_WAIT: Duration = Duration::from_secs(15);

/// At most this many commands run at once; further calls wait their turn
/// (ADR 0039 section 2). The engine's own admission still answers `BUSY`.
pub(crate) const MAX_RUNNING: usize = 2;

/// How the server starts commands: which executable, with which operator
/// options, how many at once, and the signal that the server is ending.
#[derive(Debug)]
pub(crate) struct Runner {
    executable: PathBuf,
    folder: PathBuf,
    operator: Vec<OsString>,
    slots: Semaphore,
    ending: watch::Sender<bool>,
}

/// What a command produced.
#[derive(Debug)]
pub(crate) enum Finished {
    /// It exited and its output closed within the bounds. Its exit status
    /// is not kept: a v1 failure exits non-zero and is still the answer, so
    /// the envelope alone decides.
    Exited {
        /// Its standard output.
        output: Vec<u8>,
    },
    /// It could not be started.
    NotStarted,
    /// It printed more than [`MAX_OUTPUT_BYTES`]; it was ended at once.
    OutputTooLarge,
    /// It ran past its deadline; it was ended.
    DeadlineExceeded,
    /// The client cancelled the call, or the server is ending; it was ended.
    Cancelled,
}

impl Runner {
    /// A runner of `executable`, whose commands all receive `operator` (the
    /// caller's `--session-root` and `--host-isolation`).
    pub(crate) fn new(executable: PathBuf, operator: Vec<OsString>) -> Arc<Self> {
        let folder = executable
            .parent()
            .map_or_else(PathBuf::new, Path::to_path_buf);
        Arc::new(Self {
            executable,
            folder,
            operator,
            slots: Semaphore::new(MAX_RUNNING),
            ending: watch::Sender::new(false),
        })
    }

    /// The operator options every command receives.
    pub(crate) fn operator(&self) -> &[OsString] {
        &self.operator
    }

    /// Runs one command and answers what it produced.
    ///
    /// The command is supervised by a task of its own, so that it is stopped
    /// properly however the call ends: when `cancelled` resolves (the client
    /// cancelled it), when this future is dropped, and when the server ends
    /// ([`Runner::shut_down`]). Stopped properly means asked first, so the
    /// CLI can end its own providers, and killed only after a grace (ADR 0039
    /// section 14; the planner's review of #662, condition 2).
    pub(crate) async fn run(
        self: &Arc<Self>,
        arguments: Vec<OsString>,
        input: Option<Vec<u8>>,
        deadline: Duration,
        cancelled: impl Future<Output = ()>,
    ) -> Finished {
        // Dropping `stop` (the call cancelled, or this future dropped) stops
        // the command.
        let (stop, stopped) = oneshot::channel::<()>();
        let (done, finished) = oneshot::channel::<Finished>();
        let runner = Arc::clone(self);
        tokio::spawn(async move {
            let outcome = runner.supervise(arguments, input, deadline, stopped).await;
            let _ = done.send(outcome);
        });
        tokio::pin!(cancelled);
        tokio::select! {
            outcome = finished => outcome.unwrap_or(Finished::NotStarted),
            () = &mut cancelled => {
                drop(stop);
                Finished::Cancelled
            }
        }
    }

    /// Ends every command still running, and waits (a bounded time) until
    /// each has been stopped: called once the client has closed the
    /// connection, so that nothing the server started outlives it, except
    /// `job start`'s background runner, which leaves by design.
    pub(crate) async fn shut_down(&self) {
        self.ending.send_replace(true);
        let all = u32::try_from(MAX_RUNNING).unwrap_or(u32::MAX);
        let _ = tokio::time::timeout(SHUTDOWN_WAIT, self.slots.acquire_many(all)).await;
    }

    async fn supervise(
        &self,
        arguments: Vec<OsString>,
        input: Option<Vec<u8>>,
        deadline: Duration,
        mut stopped: oneshot::Receiver<()>,
    ) -> Finished {
        let mut ending = self.ending.subscribe();
        let end = async move {
            tokio::select! {
                _ = &mut stopped => {}
                _ = ending.wait_for(|ending| *ending) => {}
            }
        };
        tokio::pin!(end);
        let permit = tokio::select! {
            permit = self.slots.acquire() => permit,
            () = &mut end => return Finished::Cancelled,
        };
        let Ok(_permit) = permit else {
            return Finished::NotStarted;
        };
        if *self.ending.borrow() {
            return Finished::Cancelled;
        }
        let Ok(mut child) = self.spawn(&arguments, input.is_some()) else {
            return Finished::NotStarted;
        };
        let finished = tokio::select! {
            finished = tokio::time::timeout(deadline, collect(&mut child, input)) => match finished {
                Ok(finished) => finished,
                Err(_) => Some(Finished::DeadlineExceeded),
            },
            () = &mut end => Some(Finished::Cancelled),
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
            // A last resort: a command whose supervisor is dropped without
            // stopping it is killed rather than left running.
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

/// Feeds the child its input, reads its output to the end (or to the cap)
/// and waits for its exit. Standard error is read and dropped on its own, so
/// that a full pipe never blocks the child; it is never forwarded. `None`
/// when a pipe could not be taken or read.
async fn collect(child: &mut Child, input: Option<Vec<u8>>) -> Option<Finished> {
    let stdin = child.stdin.take();
    let stdout = child.stdout.take()?;
    let stderr = child.stderr.take()?;
    tokio::spawn(feed(stdin, input));
    tokio::spawn(discard(stderr));
    let output = match capped(stdout, MAX_OUTPUT_BYTES).await {
        Capped::Within(output) => output,
        // Ended at once by the caller, not read on (condition 4).
        Capped::Over => return Some(Finished::OutputTooLarge),
        Capped::Failed => return None,
    };
    child.wait().await.ok()?;
    Some(Finished::Exited { output })
}

async fn feed(stdin: Option<ChildStdin>, input: Option<Vec<u8>>) {
    if let (Some(mut stdin), Some(input)) = (stdin, input) {
        // A child that stops reading early is answered by its own exit.
        let _ = stdin.write_all(&input).await;
        let _ = stdin.shutdown().await;
    }
}

async fn discard(mut pipe: impl AsyncRead + Unpin) {
    let mut buffer = vec![0_u8; 16 * 1024];
    while matches!(pipe.read(&mut buffer).await, Ok(read) if read > 0) {}
}

/// What a capped read of the output found.
enum Capped {
    Within(Vec<u8>),
    Over,
    Failed,
}

/// Reads `pipe` to its end, or until it has given more than `limit` bytes.
async fn capped(mut pipe: impl AsyncRead + Unpin, limit: usize) -> Capped {
    let mut kept = Vec::new();
    let mut buffer = vec![0_u8; 64 * 1024];
    loop {
        match pipe.read(&mut buffer).await {
            Ok(0) => return Capped::Within(kept),
            Ok(read) => {
                if kept.len() + read > limit {
                    return Capped::Over;
                }
                kept.extend_from_slice(buffer.get(..read).unwrap_or_default());
            }
            Err(_) => return Capped::Failed,
        }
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
