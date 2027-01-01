//! Opt-in checkpoint: a real managed install made by an earlier release is
//! upgraded to this build's pins on Ubuntu 24.04 x86-64 (the whisper.cpp
//! re-pin of `0.2.3`, L-137, and the `FFmpeg` re-pins, L-132 and L-321).
//!
//! Two earlier releases are known, each with its own expectation
//! ([`EarlierRelease`]), and any other is refused before anything is installed:
//!
//! - **`0.2.2`** pins an older `FFmpeg` and whisper.cpp v1.9.2: both are
//!   replaced, with `setup plan` and `setup install`.
//! - **`0.4.1`** pins the `FFmpeg` this build replaces and this build's
//!   whisper.cpp: only `FFmpeg` is replaced, with the one command the guide gives
//!   a person, `vsift setup --unattended --install video,speech`.
//!
//! From a fresh per-user base with an empty `PATH`:
//!
//! 1. **The earlier release** (the published binary that `VSIFT_E2E_BINARY`
//!    selects, checked by `published_binary`) plans and installs its own
//!    catalogue from the publishers: `FFmpeg`, whisper.cpp and the model. Where
//!    its catalogue pins an address that has since moved (the `FFmpeg` builds
//!    repository, L-254), the workflow hands it the files of its own plan with
//!    `VSIFT_E2E_ARTIFACT_DIR` (`--artifact-dir`).
//! 2. **This build's `setup check`** must use that install and name each
//!    replaced component, and no other, as superseded (`managed_updates`: the
//!    earlier key, the pin, `security_fixes`), in JSON and in text.
//! 3. **This build's upgrade**, by that start's route, must install only the
//!    replaced components and select them. A kept one is `already_current` in the
//!    result, which is reported without a fetch, and `current` in a saved plan.
//! 4. **This build's `setup check`** must then report no update and a verified
//!    local ASR. A recorded pass is for exact tools, and at least `FFmpeg` has
//!    changed, so no pass from before the upgrade counts. After `setup install`
//!    the check runs the verification itself (`ran_now`); the one command has
//!    already run it on the new tools, so there the check finds that pass
//!    (`recorded`). `setup list` names the replaced versions as the previous
//!    ones, and no previous version for a kept component.
//! 5. **A transcription works:** plain `ingest` of F05's speech variant and
//!    `transcript retranscribe` on the managed tools hear its words.
//!
//! A second checkpoint does steps 1 to 4 for the optional web page tools
//! (L-323): `0.4.1` installs yt-dlp 2026.08.19 and Deno 2.9.7 with `--include
//! online_links`, this build names both as superseded for security fixes, and
//! one command, `vsift setup --unattended --install video,speech --include
//! web-videos`, replaces both. It fetches no page.
//!
//! Every download is the publisher's pinned file, verified by size and
//! SHA-256 by the binary that asks for it; the requests carry only `VSift`'s
//! neutral user agent, and nothing is downloaded outside the hosted runner.
//!
//! ```console
//! VSIFT_P13_REAL_UPGRADE=1 VSIFT_E2E_BINARY=<published vsift> \
//! VSIFT_E2E_EXPECTED_VERSION=0.2.2 VSIFT_E2E_EXPECTED_COMMIT=<its tag commit> \
//! cargo test --release --locked -p vsift-cli --test p13_managed_upgrade_real \
//!   an_earlier_releases_managed_install_upgrades_to_the_current_pins \
//!   -- --ignored --exact --nocapture
//! ```
//!
//! A development build reaches no publisher (the P13 network guard), so the
//! checkpoint runs `--release`. The workflow `P13 managed smoke` runs it.

mod published_binary;

use std::{
    env,
    error::Error,
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
    process::Output,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use assert_cmd::Command;
use serde_json::Value;
use vsift_domain::ManagedTarget;
use vsift_infrastructure::detect_managed_target;

type TestResult = Result<(), Box<dyn Error>>;
/// A component, its version, and its state or status.
type Entry = (String, String, String);

const OPT_IN: &str = "VSIFT_P13_REAL_UPGRADE";
/// The downloads, extraction, smoke and local-ASR check of one install.
const DEADLINE: Duration = Duration::from_mins(30);
/// This build's pins.
const PINNED_MEDIA: &str = "n9.1-70-g8012bd6348-20261231";
const PINNED_WHISPER: &str = "whisper.cpp-v1.9.5-ubuntu-x64";
const PINNED_MODEL: &str = "whisper-base-multilingual-80da2d8";

/// What this build's upgrade does with one component of the earlier install.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Change {
    /// The earlier version is superseded for security fixes and replaced.
    Replaced { earlier: &'static str },
    /// The earlier release already pinned this build's version.
    Kept,
}

impl Change {
    /// The state of the component's action in this build's plan.
    const fn plan_state(self) -> &'static str {
        match self {
            Self::Replaced { .. } => "pending",
            Self::Kept => "current",
        }
    }

    /// The component's status in this build's install result.
    const fn install_status(self) -> &'static str {
        match self {
            Self::Replaced { .. } => "activated",
            Self::Kept => "already_current",
        }
    }
}

/// One component of the core install: its pin in this build, and its change.
#[derive(Clone, Copy, Debug)]
struct ComponentUpgrade {
    component: &'static str,
    pinned: &'static str,
    change: Change,
}

/// How this build is asked to upgrade the earlier install. Each start takes one
/// route, so the two starts show both.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum UpgradeRoute {
    /// `setup plan`, then `setup install` of exactly that plan.
    SavedPlan,
    /// `vsift setup --unattended --install video,speech`: the one command the
    /// guide gives a person, without the question (ADR 0036).
    OneCommand,
}

impl UpgradeRoute {
    /// Where the first `setup check` after the upgrade gets its local-ASR pass.
    const fn verification_source(self) -> &'static str {
        match self {
            Self::SavedPlan => "ran_now",
            Self::OneCommand => "recorded",
        }
    }
}

/// What an upgrade from one earlier release must do.
#[derive(Clone, Copy, Debug)]
struct EarlierRelease {
    route: UpgradeRoute,
    /// How `setup check` describes that release's whisper.cpp.
    whisper_detail: &'static str,
    /// The core components, in the plan's order.
    components: [ComponentUpgrade; 3],
}

impl EarlierRelease {
    /// The expectation for `version`, or why there is none.
    fn for_version(version: &str) -> Result<Self, String> {
        let (route, whisper_detail, media, whisper) = match version {
            "0.2.2" => (
                UpgradeRoute::SavedPlan,
                "whisper.cpp v1.9.2 (reviewed build)",
                Change::Replaced {
                    earlier: "n9.0.1-11-ge47273f4d9-20260831",
                },
                Change::Replaced {
                    earlier: "whisper.cpp-v1.9.2-ubuntu-x64",
                },
            ),
            "0.4.1" => (
                UpgradeRoute::OneCommand,
                "whisper.cpp v1.9.5 (reviewed build)",
                Change::Replaced {
                    earlier: "n9.1-7-gb19b76de55-20261130",
                },
                Change::Kept,
            ),
            other => {
                return Err(format!(
                    "no upgrade expectation for the earlier release {other:?}: this checkpoint \
                     knows 0.2.2 and 0.4.1; add what {other:?} pins to EarlierRelease::for_version"
                ));
            }
        };
        Ok(Self {
            route,
            whisper_detail,
            components: [
                ComponentUpgrade {
                    component: "ffmpeg_ffprobe",
                    pinned: PINNED_MEDIA,
                    change: media,
                },
                ComponentUpgrade {
                    component: "whisper_cli",
                    pinned: PINNED_WHISPER,
                    change: whisper,
                },
                ComponentUpgrade {
                    component: "whisper_model",
                    pinned: PINNED_MODEL,
                    change: Change::Kept,
                },
            ],
        })
    }

    /// Every component at this build's pin, as [`entries`], with what `state`
    /// says of its change.
    fn expected(&self, state: fn(Change) -> &'static str) -> Vec<Entry> {
        self.components
            .iter()
            .map(|expected| {
                (
                    expected.component.to_owned(),
                    expected.pinned.to_owned(),
                    state(expected.change).to_owned(),
                )
            })
            .collect()
    }

    /// The expectation for the published binary under test, by the version it printed.
    fn under_test() -> Result<Self, Box<dyn Error>> {
        let report = published_binary::report()?;
        println!("earlier release: {report}");
        let line = report["version_line"]
            .as_str()
            .ok_or("the binary under test is not a published release")?;
        let version = published_binary::parse_version_output(line)?.version;
        Ok(Self::for_version(&version)?)
    }
}

struct Base(PathBuf);

impl Base {
    fn prepare(&self, mut command: Command) -> Command {
        command
            .env("PATH", "")
            .env("HOME", &self.0)
            .env("XDG_CONFIG_HOME", self.0.join("config"))
            .env("XDG_DATA_HOME", self.0.join("data"))
            .env("XDG_CACHE_HOME", self.0.join("cache"))
            .timeout(DEADLINE)
            .write_stdin("");
        command
    }

    /// The earlier release, which the override names.
    fn earlier(&self) -> Result<Command, Box<dyn Error>> {
        Ok(self.prepare(published_binary::command()?))
    }

    /// This build.
    fn current(&self) -> Result<Command, Box<dyn Error>> {
        Ok(self.prepare(Command::cargo_bin("vsift")?))
    }
}

impl Drop for Base {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn path_text(path: &Path) -> Result<&str, Box<dyn Error>> {
    path.to_str().ok_or_else(|| "non-UTF-8 test path".into())
}

fn json(output: &Output) -> Result<Value, Box<dyn Error>> {
    Ok(serde_json::from_slice(&output.stdout)?)
}

/// `(component, version, <field>)` of every entry of a plan's or a result's list.
fn entries(list: &Value, field: &str) -> Vec<Entry> {
    let text = |entry: &Value, name: &str| entry[name].as_str().unwrap_or_default().to_owned();
    list.as_array()
        .map(|entries| {
            entries
                .iter()
                .map(|entry| {
                    (
                        text(entry, "component"),
                        text(entry, "version"),
                        text(entry, field),
                    )
                })
                .collect()
        })
        .unwrap_or_default()
}

/// What one binary planned and then did, as [`entries`].
struct Installed {
    planned: Vec<Entry>,
    installed: Vec<Entry>,
}

/// `setup plan`, then `setup install` of exactly that plan, by one binary.
fn plan_and_install(
    base: &Base,
    mut binary: impl FnMut() -> Result<Command, Box<dyn Error>>,
    name: &str,
    plan_arguments: &[&str],
    install_arguments: &[OsString],
) -> Result<Installed, Box<dyn Error>> {
    let plan = binary()?
        .args(["setup", "plan", "--profile", "desktop", "--json"])
        .args(plan_arguments)
        .output()?;
    assert!(plan.status.success(), "{name}: setup plan failed");
    let plan_value = json(&plan)?;
    let planned = entries(&plan_value["data"]["actions"], "state");
    println!(
        "{name} plan: catalogue {}, actions {planned:?}",
        plan_value["data"]["catalogue_revision"],
    );
    let digest = plan_value["data"]["plan_digest"]
        .as_str()
        .ok_or("the plan has no digest")?
        .to_owned();
    let plan_path = base.0.join(format!("plan-{name}.json"));
    fs::write(&plan_path, &plan.stdout)?;
    let install = binary()?
        .args(["setup", "install", "--plan", path_text(&plan_path)?])
        .args(["--accept-plan", &digest, "--json"])
        .args(install_arguments)
        .output()?;
    let install_value = json(&install)?;
    println!(
        "{name} install: {}",
        serde_json::to_string_pretty(&install_value["data"])?
    );
    assert_eq!(
        install.status.code(),
        Some(0),
        "{name}: {}",
        install_value["error"]
    );
    Ok(Installed {
        planned,
        installed: entries(&install_value["data"]["components"], "status"),
    })
}

/// Step 3: this build upgrades by the release's route; what it did to each
/// component, as [`entries`].
fn upgrade(base: &Base, release: &EarlierRelease) -> Result<Vec<Entry>, Box<dyn Error>> {
    match release.route {
        UpgradeRoute::SavedPlan => {
            let upgrade = plan_and_install(base, || base.current(), "current", &[], &[])?;
            assert_eq!(upgrade.planned, release.expected(Change::plan_state));
            Ok(upgrade.installed)
        }
        UpgradeRoute::OneCommand => {
            let output = base
                .current()?
                .args(["setup", "--unattended", "--install", "video,speech"])
                .arg("--json")
                .output()?;
            let value = json(&output)?;
            println!("one command: {}", serde_json::to_string_pretty(&value)?);
            assert_eq!(output.status.code(), Some(0), "{}", value["error"]);
            assert_eq!(value["data"]["outcome"], "pass");
            let parts = value["data"]["parts"].as_array().ok_or("no parts")?;
            assert_eq!(parts.len(), 2, "{parts:?}");
            for part in parts {
                assert_eq!(part["requested"], true, "{part}");
                assert_eq!(part["status"], "ready", "{part}");
            }
            Ok(entries(&value["data"]["install"]["components"], "status"))
        }
    }
}

fn whisper_entry(check: &Value) -> Result<&Value, Box<dyn Error>> {
    check["dependencies"]
        .as_array()
        .ok_or("no dependencies")?
        .iter()
        .find(|dependency| dependency["dependency"] == "whisper")
        .ok_or_else(|| "no whisper entry".into())
}

fn data(base: &Base, arguments: &[&str]) -> Result<Value, Box<dyn Error>> {
    let output = base.current()?.args(arguments).arg("--json").output()?;
    let value = json(&output)?;
    assert_eq!(
        output.status.code(),
        Some(0),
        "{arguments:?}: {}",
        value["error"]
    );
    Ok(value["data"].clone())
}

fn repository() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The optional web page tools: each component, the version `0.4.1` installs
/// and this build's pin.
const WEB_PAGE_TOOLS: [(&str, &str, &str); 2] = [
    (
        "js_runtime_deno",
        "deno-2.9.7-x86_64-linux-gnu",
        "deno-2.9.10-x86_64-linux-gnu",
    ),
    (
        "yt_dlp",
        "yt-dlp-2026.08.19-linux-x86_64",
        "yt-dlp-2026.12.12-linux-x86_64",
    ),
];

/// The updates `setup check` reports for the web page tools, by component.
fn web_page_updates(base: &Base) -> Result<Vec<Value>, Box<dyn Error>> {
    let check = json(
        &base
            .current()?
            .args(["setup", "check", "--json"])
            .output()?,
    )?;
    Ok(check["managed_updates"]
        .as_array()
        .ok_or("no managed_updates")?
        .iter()
        .filter(|update| {
            WEB_PAGE_TOOLS
                .iter()
                .any(|(component, _, _)| update["component"] == *component)
        })
        .cloned()
        .collect())
}

/// L-323: the web page tools of `0.4.1` are named as superseded for security
/// fixes and replaced by this build's pins, which start on this machine (the
/// install's smoke runs each).
#[test]
#[ignore = "opt-in real managed upgrade; set VSIFT_P13_REAL_UPGRADE=1 and VSIFT_E2E_BINARY (the earlier release) on Ubuntu 24.04 x86-64 and run --release"]
fn an_earlier_releases_web_page_tools_upgrade_to_the_current_pins() -> TestResult {
    const INCLUDE: [&str; 2] = ["--include", "online_links"];
    if env::var_os(OPT_IN).is_none() || env::var_os(published_binary::BINARY_VARIABLE).is_none() {
        return Err(format!(
            "set {OPT_IN}=1 and {} to the earlier release's executable",
            published_binary::BINARY_VARIABLE
        )
        .into());
    }
    if detect_managed_target() != ManagedTarget::Ubuntu2404X86_64 {
        return Err("the real managed upgrade runs only on Ubuntu 24.04 x86-64".into());
    }
    println!("earlier release: {}", published_binary::report()?);
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
    let base = Base(env::temp_dir().join(format!("vsift-p13-real-web-upgrade-{stamp}")));
    fs::create_dir(&base.0)?;

    plan_and_install(&base, || base.earlier(), "earlier", &INCLUDE, &[])?;
    let updates = web_page_updates(&base)?;
    assert_eq!(updates.len(), WEB_PAGE_TOOLS.len(), "{updates:?}");
    for (component, earlier, pinned) in WEB_PAGE_TOOLS {
        let update = updates
            .iter()
            .find(|update| update["component"] == component)
            .ok_or_else(|| format!("no update for {component}: {updates:?}"))?;
        assert_eq!(update["selected_version"], earlier);
        assert_eq!(update["reviewed_version"], pinned);
        assert_eq!(update["reason"], "security_fixes");
    }

    // The one command the guide gives a person, without the question.
    let output = base
        .current()?
        .args(["setup", "--unattended", "--install", "video,speech"])
        .args(["--include", "web-videos", "--json"])
        .output()?;
    let upgrade = json(&output)?;
    println!("upgrade: {}", serde_json::to_string_pretty(&upgrade)?);
    assert_eq!(output.status.code(), Some(0), "{}", upgrade["error"]);
    assert_eq!(upgrade["data"]["outcome"], "pass");
    let optional = upgrade["data"]["install"]["optional_components"]
        .as_array()
        .ok_or("no optional components")?;
    assert_eq!(optional.len(), WEB_PAGE_TOOLS.len(), "{optional:?}");
    assert!(
        optional
            .iter()
            .all(|component| component["status"] == "activated"),
        "{optional:?}"
    );
    assert_eq!(web_page_updates(&base)?, Vec::<Value>::new());
    let list = data(&base, &["setup", "list"])?;
    let components = list["components"].as_array().ok_or("no components")?;
    for (name, earlier, pinned) in WEB_PAGE_TOOLS {
        let component = components
            .iter()
            .find(|component| component["component"] == name)
            .ok_or_else(|| format!("no {name} in setup list"))?;
        assert_eq!(component["selected_version"], pinned);
        assert_eq!(component["previous_version"], earlier);
    }
    Ok(())
}

#[test]
#[ignore = "opt-in real managed upgrade; set VSIFT_P13_REAL_UPGRADE=1 and VSIFT_E2E_BINARY (the earlier release) on Ubuntu 24.04 x86-64 and run --release"]
fn an_earlier_releases_managed_install_upgrades_to_the_current_pins() -> TestResult {
    if env::var_os(OPT_IN).is_none() {
        return Err(format!("set {OPT_IN}=1 to run the real managed upgrade").into());
    }
    if env::var_os(published_binary::BINARY_VARIABLE).is_none() {
        return Err(format!(
            "set {} to the earlier release's executable; this checkpoint upgrades its install",
            published_binary::BINARY_VARIABLE
        )
        .into());
    }
    if detect_managed_target() != ManagedTarget::Ubuntu2404X86_64 {
        return Err("the real managed upgrade runs only on Ubuntu 24.04 x86-64".into());
    }
    let release = EarlierRelease::under_test()?;
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
    let base = Base(env::temp_dir().join(format!("vsift-p13-real-upgrade-{stamp}")));
    fs::create_dir(&base.0)?;

    // 1. The earlier release installs its own catalogue.
    // L-254: a release from before the FFmpeg builds repository moved pins an
    // address that cannot be changed, so the job hands it its own plan's files.
    let earlier_files = published_binary::artifact_dir_arguments()?;
    let earlier = plan_and_install(&base, || base.earlier(), "earlier", &[], &earlier_files)?;
    let expected_earlier = release.components.map(|expected| {
        let version = match expected.change {
            Change::Replaced { earlier } => earlier,
            Change::Kept => expected.pinned,
        };
        (
            expected.component.to_owned(),
            version.to_owned(),
            String::from("activated"),
        )
    });
    assert_eq!(earlier.installed, expected_earlier);

    assert_superseded_before_the_upgrade(&base, &release)?;

    // 3. This build installs only what it replaces.
    let upgraded = upgrade(&base, &release)?;
    assert_eq!(upgraded, release.expected(Change::install_status));

    assert_upgraded(&base, &release)?;
    assert_transcription_works(&base)
}

/// Step 2: this build names what it replaces as superseded, and nothing else.
fn assert_superseded_before_the_upgrade(base: &Base, release: &EarlierRelease) -> TestResult {
    let before = json(
        &base
            .current()?
            .args(["setup", "check", "--json"])
            .output()?,
    )?;
    println!("check before: {}", serde_json::to_string_pretty(&before)?);
    let whisper = whisper_entry(&before)?;
    assert_eq!(whisper["lookup"], "managed_version");
    assert_eq!(whisper["detail"], release.whisper_detail);
    let updates = before["managed_updates"]
        .as_array()
        .ok_or("no managed_updates")?;
    let replaced = release
        .components
        .iter()
        .filter(|expected| expected.change != Change::Kept)
        .count();
    assert_eq!(updates.len(), replaced, "{updates:?}");
    let text = String::from_utf8(base.current()?.args(["setup", "check"]).output()?.stdout)?;
    println!("{text}");
    for ComponentUpgrade {
        component,
        pinned,
        change,
    } in release.components
    {
        let update = updates
            .iter()
            .find(|update| update["component"] == component);
        let Change::Replaced { earlier } = change else {
            assert_eq!(update, None, "{component} is kept");
            assert!(
                !text.contains(&format!("{component} is on")),
                "{component} is kept: {text}"
            );
            continue;
        };
        let update = update.ok_or_else(|| format!("no update for {component}: {updates:?}"))?;
        assert_eq!(update["selected_version"], earlier);
        assert_eq!(update["reviewed_version"], pinned);
        assert_eq!(update["reason"], "security_fixes");
        assert!(
            text.contains(&format!(
                "Update available (security fixes): {component} is on {earlier}"
            )),
            "{text}"
        );
    }

    Ok(())
}

/// Step 4: every pin is selected and verified, and nothing is superseded. The
/// one command checks the setup again after its install and records that pass,
/// so this check finds it; `setup install` records none, so it runs here.
fn assert_upgraded(base: &Base, release: &EarlierRelease) -> TestResult {
    let after = json(
        &base
            .current()?
            .args(["setup", "check", "--json"])
            .output()?,
    )?;
    println!("check after: {}", serde_json::to_string_pretty(&after)?);
    assert_eq!(after["status"], "ready");
    let whisper = whisper_entry(&after)?;
    assert_eq!(whisper["lookup"], "managed_version");
    assert_eq!(whisper["detail"], "whisper.cpp v1.9.5 (reviewed build)");
    assert_eq!(after["managed_updates"], serde_json::json!([]));
    assert_eq!(after["local_asr"]["verification"]["status"], "verified");
    assert_eq!(
        after["local_asr"]["verification"]["source"],
        release.route.verification_source()
    );
    let list = data(base, &["setup", "list"])?;
    let components = list["components"].as_array().ok_or("no components")?;
    for expected in release.components {
        let name = expected.component;
        let component = components
            .iter()
            .find(|component| component["component"] == name)
            .ok_or_else(|| format!("no {name} in setup list"))?;
        println!(
            "setup list: {name} selected {}, previous {}",
            component["selected_version"], component["previous_version"]
        );
        assert_eq!(component["selected_version"], expected.pinned);
        let previous = match expected.change {
            Change::Replaced { earlier } => Value::from(earlier),
            Change::Kept => Value::Null,
        };
        assert_eq!(component["previous_version"], previous, "{name}");
    }

    Ok(())
}

/// Step 5: a transcription on the upgraded tools.
fn assert_transcription_works(base: &Base) -> TestResult {
    let video = repository()
        .join("fixtures/corpus/generated/F05-speech.mp4")
        .canonicalize()?;
    let opened = data(base, &["ingest", path_text(&video)?])?;
    let session = opened["session_id"]
        .as_str()
        .ok_or("ingest returned no session")?
        .to_owned();
    let retranscribed = data(base, &["transcript", "retranscribe", &session])?;
    println!(
        "retranscribe: {}",
        serde_json::to_string_pretty(&retranscribed["revision"]["local_asr"])?
    );
    let page = data(
        base,
        &[
            "transcript",
            "get",
            &session,
            "--from",
            "0",
            "--to",
            "20000000",
            "--limit",
            "100",
        ],
    )?;
    let heard = page["items"]
        .as_array()
        .ok_or("no transcript items")?
        .iter()
        .filter_map(|item| item["text"].as_str())
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .map(|character| {
            if character.is_alphanumeric() {
                character.to_ascii_lowercase()
            } else {
                ' '
            }
        })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    println!("heard: {heard}");
    for word in ["success banner", "submit"] {
        assert!(
            heard.contains(word),
            "the transcript lacks {word:?}: {heard}"
        );
    }
    Ok(())
}

/// Runs in every test run: which release replaces what, without an install.
#[test]
fn each_known_release_has_its_expectation_and_any_other_is_refused() -> TestResult {
    let replaced = |version: &str| -> Result<Vec<&'static str>, String> {
        Ok(EarlierRelease::for_version(version)?
            .components
            .iter()
            .filter(|expected| expected.change != Change::Kept)
            .map(|expected| expected.component)
            .collect())
    };
    assert_eq!(replaced("0.2.2")?, ["ffmpeg_ffprobe", "whisper_cli"]);
    assert_eq!(replaced("0.4.1")?, ["ffmpeg_ffprobe"]);
    // Between them the two starts show both routes.
    assert_eq!(
        EarlierRelease::for_version("0.2.2")?.route,
        UpgradeRoute::SavedPlan
    );
    assert_eq!(
        EarlierRelease::for_version("0.4.1")?.route,
        UpgradeRoute::OneCommand
    );
    for unknown in ["0.4.0", "0.4.1-rc.2", ""] {
        let Err(refusal) = EarlierRelease::for_version(unknown) else {
            return Err(format!("{unknown:?} was accepted").into());
        };
        assert!(refusal.contains(&format!("{unknown:?}")), "{refusal}");
        assert!(refusal.contains("knows 0.2.2 and 0.4.1"), "{refusal}");
    }
    Ok(())
}
