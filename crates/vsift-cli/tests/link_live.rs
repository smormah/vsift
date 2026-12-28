//! Opt-in, live: `ingest --url` against public-domain NASA video on the
//! internet (ADR 0028, #407). Never part of the ordinary tests; run by the
//! manual hosted workflow `Online links live` only, in a release build (a
//! development build resolves no name). The items are the real-media set's
//! RM09 (`images-assets.nasa.gov`, direct) and RM06 (the Internet Archive,
//! through its redirects to a storage node), each pinned by size and SHA-256
//! in `tools/p14-campaigns/real-media/manifest.json`, so the session's source
//! identity must be the pinned digest; RM09's NASA page, which is a web page
//! and must be refused as one with no yt-dlp set up; and RM06's Internet Archive
//! page, fetched through a real managed yt-dlp and Deno (ADR 0028 section 4.9,
//! #409), which this test installs into its own folder. A dispatch does that on
//! Windows and macOS too, and there also sends the page through a yt-dlp the
//! workflow fetches and registers, as a person with their own does. One NASA
//! video on a video site is a separate, dispatch-only check, skipped below. The
//! opt-in platform qualification (#409) is another: it reads the named list of
//! `docs/operations/online-video-qualification.md` on all three systems and
//! keeps a record of each.
//!
//! ```console
//! cargo test --release --locked -p vsift-cli --test link_live -- --ignored --skip a_nasa_youtube_page --skip the_listed_videos --nocapture
//! ```

use std::{
    env,
    error::Error,
    fs,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering},
        mpsc::{self, RecvTimeoutError},
    },
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use assert_cmd::Command;
use serde_json::Value;

type TestResult = Result<(), Box<dyn Error>>;

const OWNED_PREFIX: &str = "vsift-link-live-";

/// `VSift`'s own time limit for a fetch here, below its default of 30 minutes,
/// so that a slow site ends in `VSift`'s typed answer and not in this test's.
const FETCH_SECONDS: u32 = 900;
/// The same for the fetch that a page's `deadline` is compared with.
const COMPARED_SECONDS: u32 = 60;
/// The size of the video on [`RM06_PAGE`] on 28 December 2026.
#[cfg(any(windows, target_os = "macos"))]
const RM06_PAGE_BYTES: u64 = 831_074_170;
/// How long this test waits for `VSift`'s answer beyond the fetch's own limit:
/// `VSift`'s limit for reading the finished file once (10 minutes), and 2
/// minutes for the tools' check, the first request and the stop.
const WAIT_BEYOND_LIMIT: Duration = Duration::from_mins(12);
/// The same for every other command.
const COMMAND_WAIT: Duration = Duration::from_mins(20);
/// How often a running fetch says how far it is.
const REPORT_EVERY: Duration = Duration::from_secs(15);

/// A pinned public-domain file: its link, size and SHA-256, and the host
/// its bytes come from.
struct Pinned {
    id: &'static str,
    link: &'static str,
    bytes: u64,
    sha256: &'static str,
    final_host_suffix: &'static str,
}

const RM09: Pinned = Pinned {
    id: "RM09",
    link: "https://images-assets.nasa.gov/video/KSC-20240225-MH-JBS01-0001-CCP_SpaceX_Crew_8_Arrival_KSC-M4585/KSC-20240225-MH-JBS01-0001-CCP_SpaceX_Crew_8_Arrival_KSC-M4585~mobile.mp4",
    bytes: 72_873_726,
    sha256: "ee5501f1e25c8240a8e2dae61eebabf9446615d4c3558c3efbb098a1cc4bf41a",
    final_host_suffix: "images-assets.nasa.gov",
};

const RM06: Pinned = Pinned {
    id: "RM06",
    link: "https://archive.org/download/jsc2023m000168_NTV_VF_Astronauts_Discuss_Record_Breaking_Mission_230912-MP4.mp4/jsc2023m000168_NTV_VF_Astronauts_Discuss_Record_Breaking_Mission_230912-MP4.ia.mp4",
    bytes: 60_378_293,
    sha256: "a48781d5ce3496f908429ae3006a090b8fb6159cafaee94a985d6dd2f64933ca",
    final_host_suffix: "archive.org",
};

const RM09_PAGE: &str = "https://images.nasa.gov/details/KSC-20240225-MH-JBS01-0001-CCP_SpaceX_Crew_8_Arrival_KSC-M4585";

const RM06_PAGE: &str = "https://archive.org/details/jsc2023m000168_NTV_VF_Astronauts_Discuss_Record_Breaking_Mission_230912-MP4.mp4";

/// The file that yt-dlp takes from [`RM06_PAGE`], by its own link.
const RM06_PAGE_FILE: &str = "https://archive.org/download/jsc2023m000168_NTV_VF_Astronauts_Discuss_Record_Breaking_Mission_230912-MP4.mp4/jsc2023m000168_NTV_VF_Astronauts_Discuss_Record_Breaking_Mission_230912-MP4.mp4";

/// NASA's own upload of Perseverance's landing, on its official channel.
const NASA_YOUTUBE_PAGE: &str = "https://www.youtube.com/watch?v=4czjS9h4Fpg";

/// The publisher's file of yt-dlp 2026.12.12 for this system (ADR 0028's second
/// amendment, 2026-12-27), the same as the catalogue's.
#[cfg(windows)]
const PINNED_USER_YT_DLP_SHA256: &str =
    "4ecf269cf8d492df9a1e5c8b52658a2b531bb18cb7739045229707fa3d8c76b6";
#[cfg(target_os = "macos")]
const PINNED_USER_YT_DLP_SHA256: &str =
    "1f5896e8d8f6a29c97ce1b9831923284cbe852d086a52b9d7286065e5bbed619";

/// One page of the qualification: the named list's id, its link (public, with
/// no token, so naming it is safe), its licence as the page states it, and,
/// for a refusal case, the one reason it must give.
struct Listed {
    id: &'static str,
    link: &'static str,
    licence: &'static str,
    must_be_refused_as: Option<&'static str>,
}

/// `docs/operations/online-video-qualification.md`, Q1 to Q6 and R1. The
/// pages are not asserted to succeed: a bot wall, a login wall or a site
/// change is a result to record. Only a pair joined counts as the real pair.
const LISTED: [Listed; 7] = [
    Listed {
        id: "Q1",
        link: "https://www.facebook.com/NASA/videos/438313177583525/",
        licence: "public domain (US government work); the site's terms apply",
        must_be_refused_as: None,
    },
    Listed {
        id: "Q2",
        link: "https://www.facebook.com/NASA/videos/645832639583660/",
        licence: "public domain (US government work); the site's terms apply",
        must_be_refused_as: None,
    },
    Listed {
        id: "Q3",
        link: "https://video.blender.org/videos/watch/ac71efff-5e26-440b-8c38-dd1f5b598e02",
        licence: "Attribution (CC BY), as the instance states",
        must_be_refused_as: None,
    },
    Listed {
        id: "Q4",
        link: "https://media.ccc.de/v/matrix-conference-2026-99063-a-year-and-a-half-of-continuwuity",
        licence: "CC BY-SA 4.0, as the site states",
        must_be_refused_as: None,
    },
    Listed {
        id: "Q5",
        link: "https://commons.wikimedia.org/wiki/File:Editing_basics_-_watchlists.webm",
        licence: "CC BY-SA 3.0, as the file's page states",
        must_be_refused_as: None,
    },
    Listed {
        id: "Q6",
        link: "https://www.nasa.gov/video-detail/nhq20230118armd01",
        licence: "public domain (US government work)",
        must_be_refused_as: None,
    },
    Listed {
        id: "R1",
        link: "https://video.blender.org/w/p/cQ4v4uoPbLdnhFrqsEx69m",
        licence: "Attribution (CC BY), as the instance states; a playlist page",
        must_be_refused_as: Some("playlist"),
    },
];

static NEXT_ROOT: AtomicU64 = AtomicU64::new(0);

struct OwnedRoot(PathBuf);

impl OwnedRoot {
    fn new() -> Result<Self, Box<dyn Error>> {
        let stamp = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        let sequence = NEXT_ROOT.fetch_add(1, Ordering::Relaxed);
        let path = env::temp_dir().join(format!(
            "{OWNED_PREFIX}{}-{stamp}-{sequence}",
            std::process::id()
        ));
        fs::create_dir(&path)?;
        Ok(Self(path))
    }
}

impl Drop for OwnedRoot {
    fn drop(&mut self) {
        if self
            .0
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.starts_with(OWNED_PREFIX))
        {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
}

fn vsift(root: &OwnedRoot, arguments: &[&str]) -> Result<(Option<i32>, Value), Box<dyn Error>> {
    let (code, stdout) = vsift_bytes(root, arguments, COMMAND_WAIT)?;
    Ok((code, serde_json::from_slice(&stdout)?))
}

/// `VSift`'s answer to one fetch.
struct Fetched {
    code: Option<i32>,
    answer: Value,
    /// Bytes a second: of the whole source when it was fetched, else up to the
    /// last look at the disk. `None` when there was neither.
    rate: Option<u128>,
}

/// [`fetch_within`] the usual limit, where only the answer matters.
fn fetch(root: &OwnedRoot, id: &str, link: &str) -> Result<(Option<i32>, Value), Box<dyn Error>> {
    let fetched = fetch_within(root, id, link, FETCH_SECONDS)?;
    Ok((fetched.code, fetched.answer))
}

/// Fetches one link and prints how long the answer took. While it runs, the
/// elapsed seconds and the bytes on disk are printed: numbers only, never a
/// name or a link. They tell a slow download from one that stands still, which
/// a run without an answer could not (dispatch 52321213784).
fn fetch_within(
    root: &OwnedRoot,
    id: &str,
    link: &str,
    limit: u32,
) -> Result<Fetched, Box<dyn Error>> {
    let sessions = root.0.join("sessions");
    let seconds = limit.to_string();
    let started = Instant::now();
    let (answer, last) = thread::scope(|scope| {
        let (finished, running) = mpsc::channel::<()>();
        let looks = scope.spawn(move || {
            let mut last = None;
            while running.recv_timeout(REPORT_EVERY) == Err(RecvTimeoutError::Timeout) {
                let bytes = OnDisk::under(&sessions);
                let elapsed = started.elapsed();
                println!(
                    "{id}: {} s, {} bytes of the video, {} bytes in all",
                    elapsed.as_secs(),
                    bytes.video,
                    bytes.all
                );
                // A look after VSift has removed a stopped download finds none.
                if bytes.video > 0 {
                    last = Some((bytes.video, elapsed));
                }
            }
            last
        });
        let answer = vsift_bytes(
            root,
            &["ingest", "--url", link, "--max-download-seconds", &seconds],
            Duration::from_secs(limit.into()) + WAIT_BEYOND_LIMIT,
        );
        drop(finished);
        (answer, looks.join().ok().flatten())
    });
    let elapsed = started.elapsed();
    let (code, stdout) = answer?;
    if stdout.is_empty() {
        return Err(format!(
            "{id}: VSift gave no answer in {:.1} s",
            elapsed.as_secs_f64()
        )
        .into());
    }
    println!("{id}: VSift answered after {:.1} s", elapsed.as_secs_f64());
    let answer: Value = serde_json::from_slice(&stdout)?;
    let rate = answer["data"]["source_bytes"]
        .as_u64()
        .map(|bytes| (bytes, elapsed))
        .or(last)
        .map(|(bytes, elapsed)| u128::from(bytes) * 1_000 / elapsed.as_millis().max(1));
    Ok(Fetched { code, answer, rate })
}

/// Fetches [`RM06_PAGE`] and returns `VSift`'s answer. A `deadline` still fails
/// the test, but first the page's own file is fetched without yt-dlp for a
/// minute, so that the message says whether the site served that file slowly or
/// only the fetch through yt-dlp was slow. [`RM06`] cannot tell: it is another
/// file of the same item, and came fast while the page's was slow (run
/// 52340427919).
fn fetch_rm06_page(root: &OwnedRoot) -> Result<Value, Box<dyn Error>> {
    let page = fetch_within(root, "RM06 page", RM06_PAGE, FETCH_SECONDS)?;
    println!(
        "RM06 page: {}",
        page.answer["data"]
            .get("origin")
            .unwrap_or(&page.answer["error"])
    );
    if page.answer["error"]["reason"] == "deadline" {
        // Anything left means that a tool may still be running and using the
        // connection, and then the comparison proves nothing.
        println!(
            "RM06 page: {} bytes of the video are left after the stop",
            OnDisk::under(&root.0.join("sessions")).video
        );
        // A folder of its own, so that nothing the page left counts as this
        // fetch's bytes.
        let direct = fetch_within(
            &OwnedRoot::new()?,
            "the page's file without yt-dlp",
            RM06_PAGE_FILE,
            COMPARED_SECONDS,
        )?;
        return Err(compared(&page, &direct).into());
    }
    assert_eq!(page.code, Some(0), "{}", page.answer);
    Ok(page.answer)
}

/// What a page's `deadline` means beside the same file fetched directly. One
/// download's rate varied from 0.31 to 0.49 MB a second by itself (run
/// 52340427919), so only twice the page's rate counts as faster.
fn compared(page: &Fetched, direct: &Fetched) -> String {
    let reason = &direct.answer["error"]["reason"];
    match (page.rate, direct.rate) {
        (Some(page), Some(direct)) if direct >= page.saturating_mul(2) => format!(
            "the page's download ran out of time, and the same file came faster without yt-dlp: {direct} bytes a second against {page}"
        ),
        (Some(page), Some(direct)) => format!(
            "the page's download ran out of time, and the site served this file slowly without yt-dlp too: {direct} bytes a second against {page}"
        ),
        (page, direct) => format!(
            "the page's download ran out of time, and there is nothing to compare: {page:?} bytes a second for the page, {direct:?} without yt-dlp ({reason})"
        ),
    }
}

/// The bytes a running fetch has on disk, in this test's own folder.
#[derive(Default)]
struct OnDisk {
    /// The files yt-dlp writes, and the session's own copy of a source.
    video: u64,
    /// Every file, what the one-file yt-dlp unpacks included.
    all: u64,
}

impl OnDisk {
    /// Adds up `folder` without following a link. Each file is asked by its
    /// path, because a folder's listing on Windows keeps the old size of a
    /// file that is still being written. What goes away meanwhile counts as 0.
    fn under(folder: &Path) -> Self {
        let mut total = Self::default();
        let Ok(entries) = fs::read_dir(folder) else {
            return total;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(metadata) = fs::symlink_metadata(&path) else {
                continue;
            };
            if metadata.is_dir() {
                let inner = Self::under(&path);
                total.video = total.video.saturating_add(inner.video);
                total.all = total.all.saturating_add(inner.all);
            } else if metadata.is_file() {
                total.all = total.all.saturating_add(metadata.len());
                let name = entry.file_name();
                let name = name.to_string_lossy();
                if name.starts_with("vsift-page.") || name.starts_with("source-") {
                    total.video = total.video.saturating_add(metadata.len());
                }
            }
        }
        total
    }
}

fn vsift_bytes(
    root: &OwnedRoot,
    arguments: &[&str],
    wait: Duration,
) -> Result<(Option<i32>, Vec<u8>), Box<dyn Error>> {
    let base = root.0.join("user");
    let output = Command::cargo_bin("vsift")?
        .env("LOCALAPPDATA", &base)
        .env("XDG_CONFIG_HOME", &base)
        .env("XDG_CACHE_HOME", &base)
        .env("HOME", &base)
        .arg("--session-root")
        .arg(root.0.join("sessions"))
        .args(arguments)
        .arg("--json")
        .timeout(wait)
        .output()?;
    Ok((output.status.code(), output.stdout))
}

/// Installs the core and the `online_links` group into this root's own
/// folder, as a person does after saying yes.
fn install_online_links(root: &OwnedRoot) -> TestResult {
    let plan_path = root.0.join("plan.json");
    let (code, plan) = vsift_bytes(
        root,
        &[
            "setup",
            "plan",
            "--profile",
            "desktop",
            "--include",
            "online_links",
        ],
        COMMAND_WAIT,
    )?;
    assert_eq!(code, Some(0), "setup plan failed");
    let digest = serde_json::from_slice::<Value>(&plan)?["data"]["plan_digest"]
        .as_str()
        .ok_or("the plan has no digest")?
        .to_owned();
    fs::write(&plan_path, &plan)?;
    let (code, installed) = vsift(
        root,
        &[
            "setup",
            "install",
            "--plan",
            plan_path.to_str().ok_or("plan path")?,
            "--accept-plan",
            &digest,
        ],
    )?;
    assert_eq!(code, Some(0), "{installed}");
    Ok(())
}

fn fetch_pinned(item: &Pinned) -> TestResult {
    let root = OwnedRoot::new()?;
    let (code, opened) = fetch(&root, item.id, item.link)?;
    println!(
        "{}: {}",
        item.id,
        opened["data"].get("origin").unwrap_or(&opened["error"])
    );
    assert_eq!(code, Some(0), "{}: {opened}", item.id);
    let data = &opened["data"];
    assert_eq!(
        data["source_id"],
        format!("src_sha256_{}", item.sha256),
        "{}",
        item.id
    );
    assert_eq!(data["source_bytes"], item.bytes);
    let origin = &data["origin"];
    assert_eq!(origin["kind"], "direct_https");
    assert_eq!(origin["bytes"], item.bytes);
    assert_eq!(origin["address_check"], "direct");
    assert!(
        origin["final_host"]
            .as_str()
            .is_some_and(|host| host.ends_with(item.final_host_suffix)),
        "{}: {origin}",
        item.id
    );
    let text = opened.to_string();
    assert!(
        !text.contains("/download/") && !text.contains("/video/"),
        "the link's path was printed"
    );
    let session = data["session_id"].as_str().ok_or("no session id")?;
    let (code, _) = vsift(&root, &["session", "close", session])?;
    assert_eq!(code, Some(0));
    Ok(())
}

#[test]
#[ignore = "opt-in live check; fetches public-domain NASA video from the internet; the manual hosted workflow runs it"]
fn pinned_public_domain_videos_are_fetched_into_sessions_as_their_pinned_bytes() -> TestResult {
    fetch_pinned(&RM09)?;
    fetch_pinned(&RM06)?;
    Ok(())
}

/// The page's own site without yt-dlp, from this machine. It fails when the
/// page's video could not arrive in time at this file's speed: a slow run is not
/// a pass. A fast file here does not show that the page's own, larger file is
/// served fast; [`fetch_rm06_page`] compares that one. Ubuntu's run fetches this
/// file in
/// `pinned_public_domain_videos_are_fetched_into_sessions_as_their_pinned_bytes`.
#[cfg(any(windows, target_os = "macos"))]
#[test]
#[ignore = "opt-in live check; fetches one public-domain NASA video from the Internet Archive; the manual hosted workflow runs it"]
fn the_site_of_that_page_serves_a_pinned_file_directly() -> TestResult {
    let root = OwnedRoot::new()?;
    let started = Instant::now();
    let (code, opened) = fetch(&root, "RM06 file", RM06.link)?;
    let elapsed = started.elapsed();
    let reason = &opened["error"]["reason"];
    assert!(
        reason != "deadline" && reason != "stalled",
        "the site or the network was slow: without yt-dlp, {} bytes did not arrive in {} s ({reason})",
        RM06.bytes,
        elapsed.as_secs()
    );
    assert_eq!(code, Some(0), "{opened}");
    assert_eq!(opened["data"]["source_bytes"], RM06.bytes);
    assert_eq!(
        opened["data"]["source_id"],
        format!("src_sha256_{}", RM06.sha256)
    );
    let rate = u128::from(RM06.bytes) * 1_000 / elapsed.as_millis().max(1);
    let needed = u128::from(RM06_PAGE_BYTES / u64::from(FETCH_SECONDS));
    println!("RM06 file: {rate} bytes a second; the page's video needs {needed}");
    assert!(
        rate >= needed,
        "the site or the network was slow: {rate} bytes a second without yt-dlp, and the page's video needs {needed}"
    );
    Ok(())
}

/// The whole path against the real site: the web page answer, the managed
/// pair, phase 1's checks, the download and the record.
#[test]
#[ignore = "opt-in live check; installs the real yt-dlp and reads a public Internet Archive page; the manual hosted workflow runs it"]
fn a_public_page_is_fetched_through_the_managed_yt_dlp() -> TestResult {
    let root = OwnedRoot::new()?;
    install_online_links(&root)?;
    let opened = fetch_rm06_page(&root)?;
    let origin = &opened["data"]["origin"];
    assert_eq!(origin["kind"], "platform_page");
    assert_eq!(origin["yt_dlp"]["source"], "managed");
    assert_eq!(origin["js_runtime"]["source"], "managed");
    assert!(origin.get("address_check").is_none());
    let text = opened.to_string();
    assert!(
        !text.contains("/details/") && !text.contains("Astronauts"),
        "the link or the title was printed"
    );
    let session = opened["data"]["session_id"]
        .as_str()
        .ok_or("no session id")?;
    let (code, _) = vsift(&root, &["session", "close", session])?;
    assert_eq!(code, Some(0));
    Ok(())
}

/// The engine's whole path through a registered yt-dlp: found, identified as
/// `setup check` identifies it, run with no runtime, and recorded. The
/// workflow fetches the pinned file; the recorded digest is the proof of it.
#[cfg(any(windows, target_os = "macos"))]
#[test]
#[ignore = "opt-in live check; set VSIFT_LIVE_USER_YT_DLP to the pinned yt-dlp and it reads a public Internet Archive page; the manual hosted workflow runs it"]
fn a_public_page_is_fetched_through_a_registered_yt_dlp() -> TestResult {
    let supplied =
        env::var("VSIFT_LIVE_USER_YT_DLP").map_err(|_| "set VSIFT_LIVE_USER_YT_DLP to the file")?;
    let root = OwnedRoot::new()?;
    let (code, configured) = vsift(
        &root,
        &["setup", "configure", "yt-dlp", "--executable", &supplied],
    )?;
    assert_eq!(code, Some(0), "{configured}");
    let opened = fetch_rm06_page(&root)?;
    let origin = &opened["data"]["origin"];
    assert_eq!(origin["kind"], "platform_page");
    assert_eq!(origin["yt_dlp"]["source"], "user_managed");
    assert_eq!(origin["yt_dlp"]["sha256"], PINNED_USER_YT_DLP_SHA256);
    assert!(
        origin.get("js_runtime").is_none(),
        "no runtime was registered: {origin}"
    );
    let text = opened.to_string();
    assert!(
        !text.contains("/details/") && !text.contains("Astronauts"),
        "the link or the title was printed"
    );
    let session = opened["data"]["session_id"]
        .as_str()
        .ok_or("no session id")?;
    let (code, _) = vsift(&root, &["session", "close", session])?;
    assert_eq!(code, Some(0));
    Ok(())
}

/// A hosted runner may or may not meet a bot wall on that site, so two outcomes
/// pass: the typed refusal, or real separate streams joined. Anything else
/// fails, and goes to the planner with the evidence.
#[test]
#[ignore = "opt-in live check; a dispatch of the manual hosted workflow runs it once for a change and at each re-pin"]
fn a_nasa_youtube_page_is_joined_or_refused_as_a_bot_check() -> TestResult {
    let root = OwnedRoot::new()?;
    install_online_links(&root)?;
    let (code, opened) = fetch(&root, "YouTube page", NASA_YOUTUBE_PAGE)?;
    println!(
        "YouTube page: {}",
        opened["data"].get("origin").unwrap_or(&opened["error"])
    );
    let text = opened.to_string();
    assert!(
        !text.contains("watch?v=") && !text.contains("Perseverance"),
        "the link or the title was printed"
    );
    if code != Some(0) {
        assert_eq!(opened["error"]["code"], "SOURCE_FETCH_FAILED", "{opened}");
        assert_eq!(opened["error"]["reason"], "bot_check", "{opened}");
        return Ok(());
    }
    let origin = &opened["data"]["origin"];
    assert_eq!(origin["kind"], "platform_page");
    assert_eq!(origin["joined"], "audio_video", "{origin}");
    let session = opened["data"]["session_id"]
        .as_str()
        .ok_or("no session id")?;
    let (code, _) = vsift(&root, &["session", "close", session])?;
    assert_eq!(code, Some(0));
    Ok(())
}

/// For the one run from an ordinary network that the hosted runners cannot
/// give (they meet `YouTube`'s bot wall): the user-supplied tools, found through
/// `setup configure`, and no pass on a refusal. Only `joined: audio_video`
/// passes, because `a_nasa_youtube_page_is_joined_or_refused_as_a_bot_check`
/// already passes on the typed refusal and so proves nothing about a pair.
/// `VSIFT_LIVE_USER_YT_DLP` is the pinned yt-dlp; `VSIFT_LIVE_USER_JS_RUNTIME`
/// is a Deno the person supplies, which `YouTube` needs.
#[test]
#[ignore = "opt-in live check; run by hand from an ordinary network with the maintainer's go, never on this machine's automatic runs"]
fn a_nasa_youtube_page_is_joined_through_registered_tools() -> TestResult {
    let tool = env::var("VSIFT_LIVE_USER_YT_DLP").map_err(|_| "set VSIFT_LIVE_USER_YT_DLP")?;
    let root = OwnedRoot::new()?;
    let (code, configured) = vsift(
        &root,
        &["setup", "configure", "yt-dlp", "--executable", &tool],
    )?;
    assert_eq!(code, Some(0), "{configured}");
    if let Ok(runtime) = env::var("VSIFT_LIVE_USER_JS_RUNTIME") {
        let (code, configured) = vsift(
            &root,
            &["setup", "configure", "js-runtime", "--executable", &runtime],
        )?;
        assert_eq!(code, Some(0), "{configured}");
    }
    let (code, opened) = fetch(&root, "YouTube page", NASA_YOUTUBE_PAGE)?;
    println!(
        "YouTube page: {}",
        opened["data"].get("origin").unwrap_or(&opened["error"])
    );
    assert_eq!(code, Some(0), "no pair was joined: {}", opened["error"]);
    let origin = &opened["data"]["origin"];
    assert_eq!(origin["joined"], "audio_video", "{origin}");
    let session = opened["data"]["session_id"]
        .as_str()
        .ok_or("no session id")?;
    let (code, _) = vsift(&root, &["session", "close", session])?;
    assert_eq!(code, Some(0));
    Ok(())
}

#[test]
#[ignore = "opt-in live check; reads a public NASA web page; the manual hosted workflow runs it"]
fn a_public_video_page_is_refused_as_a_web_page() -> TestResult {
    let root = OwnedRoot::new()?;
    let (code, refused) = fetch(&root, "page", RM09_PAGE)?;
    println!("page: {}", refused["error"]);
    assert_eq!(code, Some(3), "{refused}");
    assert_eq!(refused["error"]["code"], "SOURCE_FETCH_FAILED");
    assert_eq!(refused["error"]["reason"], "web_page");
    Ok(())
}

/// The version of each installed optional component, as `setup check` reports
/// it, for the record.
fn installed_versions(root: &OwnedRoot) -> Result<Value, Box<dyn Error>> {
    let (code, checked) = vsift(root, &["setup", "check", "--profile", "desktop"])?;
    assert_eq!(code, Some(0), "{checked}");
    let components = checked["optional_components"]
        .as_array()
        .and_then(|rows| rows.iter().find(|row| row["name"] == "online_links"))
        .ok_or("no online_links row")?["components"]
        .clone();
    assert!(
        components.as_array().is_some_and(|list| !list.is_empty()),
        "no optional component is reported: {checked}"
    );
    Ok(components)
}

/// What one listed page did: fetched (and how it was joined) or refused (and
/// why). Anything but a fetch or a typed `SOURCE_FETCH_FAILED` is a failure
/// of `VSift`'s own, and goes in `problems`.
fn qualify_one(
    root: &OwnedRoot,
    item: &Listed,
    problems: &mut Vec<String>,
) -> Result<Value, Box<dyn Error>> {
    let mut entry = serde_json::json!({
        "id": item.id,
        "licence": item.licence,
        "host": item.link.split('/').nth(2).unwrap_or(""),
    });
    // An answer that is not JSON must not lose the record of the other pages.
    let Ok((code, outcome)) = fetch(root, item.id, item.link) else {
        entry["outcome"] = "unreadable".into();
        problems.push(format!("{}: no answer, or one that was not JSON", item.id));
        println!("{} {entry}", item.id);
        return Ok(entry);
    };
    let text = outcome.to_string();
    if text.contains("https://") {
        problems.push(format!("{}: a link was printed", item.id));
    }
    if code == Some(0) {
        let data = &outcome["data"];
        entry["outcome"] = "fetched".into();
        entry["kind"] = data["origin"]["kind"].clone();
        entry["provider"] = data["origin"]["provider"].clone();
        entry["joined"] = data["origin"]["joined"].clone();
        entry["bytes"] = data["source_bytes"].clone();
        if let Some(expected) = item.must_be_refused_as {
            problems.push(format!(
                "{}: fetched, but must be refused as {expected}",
                item.id
            ));
        }
        if let Some(session) = data["session_id"].as_str() {
            let (closed, _) = vsift(root, &["session", "close", session])?;
            assert_eq!(closed, Some(0));
        }
    } else if outcome["error"]["code"] == "SOURCE_FETCH_FAILED" {
        let reason = outcome["error"]["reason"].as_str().unwrap_or("none");
        entry["outcome"] = "refused".into();
        entry["reason"] = reason.into();
        if item
            .must_be_refused_as
            .is_some_and(|expected| expected != reason)
        {
            problems.push(format!("{}: refused as {reason}", item.id));
        }
    } else {
        entry["outcome"] = "untyped".into();
        entry["code"] = outcome["error"]["code"].clone();
        problems.push(format!(
            "{}: an untyped failure: {}",
            item.id, outcome["error"]["code"]
        ));
    }
    println!("{} {entry}", item.id);
    Ok(entry)
}

/// #409's opt-in platform qualification: every page of the named list, through
/// the managed pair, from a hosted runner of each system. The record is the
/// product: the system, yt-dlp and runtime versions, the date, the outcome of
/// each, and whether a real pair of streams was ever joined. It holds no link,
/// and the test fails only when
/// `VSift` itself misbehaves (a link printed, an untyped failure, a refusal case
/// that gave another reason), never because a site walled the runner.
#[test]
#[ignore = "opt-in live check; installs the real yt-dlp and reads the named public pages; the manual hosted workflow runs it with `qualify`"]
fn the_listed_videos_are_fetched_or_refused_and_recorded() -> TestResult {
    let root = OwnedRoot::new()?;
    install_online_links(&root)?;
    let versions = installed_versions(&root)?;
    let mut problems = Vec::new();
    let mut outcomes = Vec::new();
    for item in &LISTED {
        outcomes.push(qualify_one(&root, item, &mut problems)?);
    }
    let pair_seen = outcomes
        .iter()
        .any(|entry| entry["joined"] == "audio_video");
    let record = serde_json::json!({
        "record_version": 1,
        "date": env::var("VSIFT_QUALIFICATION_DATE").unwrap_or_else(|_| String::from("unknown")),
        "runner": env::consts::OS,
        "components": versions,
        "outcomes": outcomes,
        "pair_seen": pair_seen,
        "problems": problems,
    });
    let text = serde_json::to_string_pretty(&record)?;
    println!("{text}");
    if let Ok(path) = env::var("VSIFT_QUALIFICATION_RECORD") {
        fs::write(
            path,
            format!(
                "{text}
"
            ),
        )?;
    }
    assert!(problems.is_empty(), "{problems:?}");
    Ok(())
}
