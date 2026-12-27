//! `setup plan` through the binary where a tool that works is on `PATH` beside
//! one `VSift` installed (ADR 0023, note of 2026-12-27).
//!
//! Commands use the managed version ahead of `PATH`, so a newer reviewed
//! version must be planned although `PATH` has a tool that works. What must
//! hold, on every host with a catalogue:
//!
//! - an earlier managed `FFmpeg` and whisper.cpp are each planned as pending;
//! - the plan and its digest stay the same after a partial and after a complete
//!   install, and the saved plan is still accepted;
//! - with no managed version nothing is planned for either and nothing is
//!   created;
//! - a registered path, used ahead of the managed version, leaves nothing to
//!   plan for that tool.
//!
//! The target has no libtest harness (`harness = false` in `Cargo.toml`): the
//! tools on `PATH` are copies of this executable, started with a probe's own
//! argument list, which libtest would reject, and told apart by file name.
//! Nothing is downloaded: a debug build refuses the network.

use std::{
    env,
    error::Error,
    ffi::{OsStr, OsString},
    fmt::Write as _,
    fs, io,
    path::{Path, PathBuf},
    process::ExitCode,
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use assert_cmd::Command;
use serde_json::Value;
use sha2::{Digest, Sha256};
use vsift_domain::{ArtifactIntegrity, ManagedComponent};
use vsift_infrastructure::{
    ManagedArtifactStore, ManagedRuntimeIdentity, ManagedRuntimeRole, StagedManagedCandidate,
};

type TestResult<T = ()> = Result<T, Box<dyn Error>>;

const OWNED_PREFIX: &str = "vsift-plan-beside-path-";
const TOOLS: [&str; 3] = ["ffmpeg", "ffprobe", "whisper-cli"];
const CLI_DEADLINE: Duration = Duration::from_secs(120);
const FFMPEG: &str = "ffmpeg_ffprobe";
const WHISPER: &str = "whisper_cli";
const MODEL: &str = "whisper_model";
const EARLIER: &str = "earlier-1";
static SEQUENCE: AtomicU64 = AtomicU64::new(0);

type Test = (&'static str, fn() -> TestResult);

const TESTS: [Test; 3] = [
    (
        "an_earlier_managed_tool_is_planned_beside_one_on_path",
        an_earlier_managed_tool_is_planned_beside_one_on_path,
    ),
    (
        "without_a_managed_version_a_tool_on_path_is_enough",
        without_a_managed_version_a_tool_on_path_is_enough,
    ),
    (
        "a_registered_tool_leaves_nothing_to_plan_for_it",
        a_registered_tool_leaves_nothing_to_plan_for_it,
    ),
];

fn main() -> ExitCode {
    if let Some(code) = run_as_tool() {
        return code;
    }
    let arguments: Vec<OsString> = env::args_os().skip(1).collect();
    let has = |flag: &str| arguments.iter().any(|argument| argument == flag);
    if has("--list") {
        for (name, _) in TESTS {
            println!("{name}: test");
        }
        println!("\n{} tests, 0 benchmarks", TESTS.len());
        return ExitCode::SUCCESS;
    }
    if has("--ignored") && !has("--include-ignored") {
        println!("p13_plan_beside_path_cli: no ignored test; nothing run");
        return ExitCode::SUCCESS;
    }
    let offered =
        vsift_infrastructure::accepted_host_catalogue().is_ok_and(|catalogue| catalogue.is_some());
    if !offered {
        println!("skipped: this host has no reviewed catalogue");
        return ExitCode::SUCCESS;
    }
    let mut code = ExitCode::SUCCESS;
    for (name, test) in TESTS {
        match test() {
            Ok(()) => println!("test {name} ... ok"),
            Err(error) => {
                eprintln!("test {name} ... FAILED\n{error}");
                code = ExitCode::FAILURE;
            }
        }
    }
    code
}

/// The stand-in's side: under a tool's name this executable answers as that
/// tool's probe expects.
fn run_as_tool() -> Option<ExitCode> {
    let executable = env::current_exe().ok()?;
    let name = executable.file_stem()?.to_str()?;
    if !TOOLS.contains(&name) {
        return None;
    }
    if name == "whisper-cli" {
        println!("usage: whisper-cli [options] file0 file1 ...");
    } else {
        println!("{name} version 9.0-stand-in Copyright (c) the FFmpeg developers");
    }
    Some(ExitCode::SUCCESS)
}

/// A fresh per-user base with the three tools in its own `PATH` folder.
struct Base(PathBuf);

impl Base {
    fn new() -> TestResult<Self> {
        let stamp = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        let path = env::temp_dir().join(format!(
            "{OWNED_PREFIX}{}-{stamp}-{}",
            std::process::id(),
            SEQUENCE.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path)?;
        let base = Self(path);
        fs::create_dir(base.tools())?;
        let source = env::current_exe()?;
        for tool in TOOLS {
            fs::copy(&source, base.tool(tool))?;
        }
        Ok(base)
    }

    fn tools(&self) -> PathBuf {
        self.0.join("tools")
    }

    fn tool(&self, name: &str) -> PathBuf {
        self.tools()
            .join(format!("{name}{}", env::consts::EXE_SUFFIX))
    }

    /// Where the binary puts its managed root under this base.
    fn managed_root(&self) -> PathBuf {
        #[cfg(windows)]
        let base = self.0.join("local");
        #[cfg(target_os = "macos")]
        let base = self.0.join("Library/Application Support");
        #[cfg(all(unix, not(target_os = "macos")))]
        let base = self.0.join("data");
        base.join("vsift/managed-v1")
    }

    fn vsift(&self, arguments: &[&str]) -> TestResult<(Option<i32>, Value)> {
        let output = Command::cargo_bin("vsift")?
            .args(arguments)
            .arg("--json")
            .env("PATH", self.tools())
            .env("HOME", &self.0)
            .env("XDG_CONFIG_HOME", self.0.join("config"))
            .env("XDG_DATA_HOME", self.0.join("data"))
            .env("XDG_CACHE_HOME", self.0.join("cache"))
            .env("LOCALAPPDATA", self.0.join("local"))
            .env("APPDATA", self.0.join("roaming"))
            .timeout(CLI_DEADLINE)
            .write_stdin("")
            .output()?;
        Ok((
            output.status.code(),
            serde_json::from_slice(&output.stdout)?,
        ))
    }

    /// `setup plan`, saved as `name`.
    fn plan(&self, name: &str) -> TestResult<Plan> {
        let (code, value) = self.vsift(&["setup", "plan", "--profile", "desktop"])?;
        ensure(code == Some(0), || format!("setup plan: {value}"))?;
        let path = self.0.join(name);
        fs::write(&path, serde_json::to_vec(&value)?)?;
        Ok(Plan { path, value })
    }

    /// Registers the tool on `PATH` by its path, as a person would.
    fn register(&self, dependency: &str, tool: &str) -> TestResult {
        let path = fs::canonicalize(self.tool(tool))?;
        let path = path.to_str().ok_or("a test path is not UTF-8")?;
        let (code, value) =
            self.vsift(&["setup", "configure", dependency, "--executable", path])?;
        ensure(code == Some(0), || format!("setup configure: {value}"))
    }

    /// Publishes and selects a stand-in `version`, as an install does.
    fn install(&self, component: &str, version: &str) -> TestResult {
        let (component, role, name) = match component {
            FFMPEG => (
                ManagedComponent::MediaTools,
                ManagedRuntimeRole::Ffmpeg,
                "ffmpeg",
            ),
            WHISPER => (
                ManagedComponent::WhisperCli,
                ManagedRuntimeRole::WhisperCli,
                "whisper-cli",
            ),
            _ => return Err("no stand-in for this component".into()),
        };
        let bytes = format!("stand-in {name} {version}").into_bytes();
        let mut digest = String::with_capacity(64);
        for byte in Sha256::digest(&bytes) {
            write!(digest, "{byte:02x}")?;
        }
        let integrity = ArtifactIntegrity::from_sha256_hex(u64::try_from(bytes.len())?, &digest)?;
        // The store creates the missing folders itself, private to this user, as
        // an install does. On macOS and Windows one of them is also the
        // configuration folder, which `VSift` refuses when it is not private.
        let store = ManagedArtifactStore::at(self.managed_root())?;
        let staged = store.import_verified(&bytes[..], integrity)?;
        let candidate =
            StagedManagedCandidate::prepare_raw_file(staged, component, &[(role, name)], name)?;
        let guard = store.try_install_guard()?;
        let identity = ManagedRuntimeIdentity::new(component.identifier(), version)?;
        let (published, _) = candidate.publish_and_select(&guard, &identity);
        published?;
        Ok(())
    }
}

impl Drop for Base {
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

struct Plan {
    path: PathBuf,
    value: Value,
}

impl Plan {
    fn action(&self, component: &str) -> Option<&Value> {
        self.value["data"]["actions"]
            .as_array()?
            .iter()
            .find(|action| action["component"] == component)
    }

    fn state(&self, component: &str) -> Option<&str> {
        self.action(component)?["state"].as_str()
    }

    fn digest(&self) -> TestResult<&str> {
        self.value["data"]["plan_digest"]
            .as_str()
            .ok_or_else(|| "the plan has no digest".into())
    }
}

fn ensure(condition: bool, expectation: impl FnOnce() -> String) -> TestResult {
    if condition {
        Ok(())
    } else {
        Err(io::Error::other(expectation()).into())
    }
}

fn path_text(path: &Path) -> TestResult<&str> {
    path.to_str()
        .ok_or_else(|| "a test path is not UTF-8".into())
}

/// The accepted `first` plan is still the plan of this machine and still
/// accepted. The debug build then refuses the download, which is after the
/// acceptance; a release build would download, so it is not asked.
fn ensure_still_accepted(base: &Base, first: &Plan, now: &Plan) -> TestResult {
    ensure(first.digest()? == now.digest()?, || {
        format!("the digest changed: {}", now.value)
    })?;
    if !cfg!(debug_assertions) {
        return Ok(());
    }
    let (_, value) = base.vsift(&[
        "setup",
        "install",
        "--plan",
        path_text(&first.path)?,
        "--accept-plan",
        first.digest()?,
    ])?;
    ensure(value["error"]["code"] == "DOWNLOAD_FAILED", || {
        format!("the saved plan did not reach its download: {value}")
    })
}

fn an_earlier_managed_tool_is_planned_beside_one_on_path() -> TestResult {
    let base = Base::new()?;
    base.install(FFMPEG, EARLIER)?;
    base.install(WHISPER, EARLIER)?;
    let first = base.plan("first.json")?;
    for component in [FFMPEG, WHISPER] {
        ensure(first.state(component) == Some("pending"), || {
            format!("{component} is not planned: {}", first.value)
        })?;
    }
    ensure_still_accepted(&base, &first, &first)?;

    for (component, other) in [(FFMPEG, Some(WHISPER)), (WHISPER, None)] {
        let pinned = first
            .action(component)
            .and_then(|action| action["version"].as_str())
            .ok_or("the action has no version")?;
        base.install(component, pinned)?;
        let now = base.plan("now.json")?;
        ensure(now.state(component) == Some("current"), || {
            format!("{component} is not current: {}", now.value)
        })?;
        if let Some(other) = other {
            ensure(now.state(other) == Some("pending"), || {
                format!("{other} is not pending: {}", now.value)
            })?;
        }
        // The model is still to install, so the run always has a download.
        ensure(now.state(MODEL) == Some("pending"), || {
            format!("the model is not pending: {}", now.value)
        })?;
        ensure_still_accepted(&base, &first, &now)?;
    }
    Ok(())
}

fn without_a_managed_version_a_tool_on_path_is_enough() -> TestResult {
    let base = Base::new()?;
    let plan = base.plan("plan.json")?;
    for component in [FFMPEG, WHISPER] {
        ensure(plan.action(component).is_none(), || {
            format!("{component} is planned: {}", plan.value)
        })?;
    }
    ensure(!base.managed_root().exists(), || {
        "setup plan created the managed root".to_owned()
    })
}

fn a_registered_tool_leaves_nothing_to_plan_for_it() -> TestResult {
    let base = Base::new()?;
    base.install(FFMPEG, EARLIER)?;
    base.install(WHISPER, EARLIER)?;
    // `FFprobe` still comes from the managed version, so its update matters.
    base.register("ffmpeg", "ffmpeg")?;
    let one = base.plan("one.json")?;
    ensure(one.state(FFMPEG) == Some("pending"), || {
        format!("FFprobe's managed version is not planned: {}", one.value)
    })?;
    base.register("ffprobe", "ffprobe")?;
    base.register("whisper", "whisper-cli")?;
    let all = base.plan("all.json")?;
    for component in [FFMPEG, WHISPER] {
        ensure(all.action(component).is_none(), || {
            format!("{component} is planned: {}", all.value)
        })?;
    }
    Ok(())
}
