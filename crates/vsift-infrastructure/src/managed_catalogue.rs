//! Reviewed managed-artifact catalogue and exact host-target assessment.

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
use std::fs;
use std::{collections::HashSet, error::Error, fmt, path::Path};

use vsift_application::{
    AcceptedManagedArtifact, AcceptedManagedCatalogue, ManagedSetupAction, ReviewedArchiveLimits,
    ReviewedArchiveLink, ReviewedArchiveSelection, ReviewedBanner, ReviewedCompatibilityPolicy,
    ReviewedManagedFile, ReviewedRuntimeCopy, SupersededManagedVersion, SupersessionReason,
};
use vsift_domain::{
    ArtifactIntegrity, ArtifactIntegrityError, AsrModelProfile, ManagedArtifactFormat,
    ManagedComponent, ManagedTarget, ReviewedAsrModel,
};

use crate::{
    ArchiveInventoryBounds, ManagedCandidateError, ManagedCandidateFailure, ManagedPayloadError,
    ManagedRuntimeLayoutError, ManagedRuntimeRole, PreparedManagedRuntime, PublisherOrigin,
    PublisherSourceError, ReviewedArchiveAlias, ReviewedArchiveFile, ReviewedPayloadArchive,
    ReviewedPublisherArtifact, ReviewedRuntimeAlias, ReviewedRuntimeLayout, StagedManagedArtifact,
    StagedManagedCandidate, StagedManagedPayload,
};

/// Revision `r4` (2026-10-21) added the optional online-video components
/// (#409); `r5` (2026-11-04) re-pins `FFmpeg` to the month-end build of
/// 2026-10-31 (`n9.0.2-39`, the `0.2.4` hot fix); `r6` (2026-11-09) points the
/// `FFmpeg` pin at the repository's new owner (see [`FFMPEG_BUILDS_PUBLISHER`]);
/// `r7` (2026-11-20) adds the optional `ocr` group (W5b); `r8` (2026-11-21)
/// adds the optional `speakers` group (W5c); `r9` (2026-11-30) re-pins
/// `FFmpeg` to the 9.1 month-end build of 2026-11-30 (`n9.1-7`, `0.3.0-rc.4`,
/// L-261); `r10` (2026-12-03) adds the optional `speech_small` group (Q2);
/// `r11` (2026-12-24) re-pins the OCR runner to `0.2.0` (Q22); `r12`
/// (2026-12-26) re-pins yt-dlp to `2026.12.12` and Deno to `2.9.10` (L-323);
/// `r13` (2026-12-31) re-pins `FFmpeg` to the 9.1 month-end build of
/// 2026-12-31 (L-321).
const CATALOGUE_REVISION: &str = "ubuntu-24.04-x86_64-2026-12-31-r13";
/// The Windows x86-64 catalogue (ADR 0032). `r2` (2026-11-04) re-pins
/// `FFmpeg` to the same month-end build as Ubuntu; `r3` (2026-11-09) points it
/// at the repository's new owner, like Ubuntu's `r6`; `r4` (2026-11-20) adds
/// whisper.cpp, `VSift`'s own build (decision D2), so the catalogue is complete;
/// `r5` (2026-11-20) adds the optional `ocr` group (W5b); `r6` (2026-11-21) adds
/// the optional `speakers` group (W5c); `r7` (2026-11-30) re-pins `FFmpeg` to
/// the same 9.1 month-end build as Ubuntu's `r9`; `r8` (2026-12-03) adds the
/// optional `speech_small` group (Q2); `r9` (2026-12-24) re-pins the OCR runner
/// to `0.2.0` (Q22); `r10` (2026-12-26) adds the optional `online_links` group,
/// at the same versions as Ubuntu's `r12` (#672); `r11` (2026-12-31) re-pins
/// `FFmpeg` to the same month-end build as Ubuntu's `r13` (L-321).
const WINDOWS_CATALOGUE_REVISION: &str = "windows-x86_64-2026-12-31-r11";
/// The macOS arm64 catalogue (ADR 0032). `r1` (2026-11-20) is the first
/// revision: `FFmpeg` and whisper.cpp from `VSift`'s own engine releases, and
/// the same model; `r2` (2026-11-20) adds the optional `ocr` group (W5b); `r3`
/// (2026-11-21) adds the optional `speakers` group (W5c); `r4` (2026-11-30)
/// re-pins `FFmpeg` to `VSift`'s build of the same 9.1 commit as the other pins;
/// `r5` (2026-12-03) adds the optional `speech_small` group (Q2); `r6`
/// (2026-12-24) re-pins the OCR runner to `0.2.0` (Q22); `r7` (2026-12-26) adds
/// the optional `online_links` group, like Windows' `r10` (#672); `r8`
/// (2027-01-01) re-pins `FFmpeg` to `VSift`'s build of the same commit as the
/// other pins (L-321).
const MACOS_CATALOGUE_REVISION: &str = "macos-arm64-2027-01-01-r8";
/// The publisher record of every engine `VSift` builds and publishes itself
/// (`engines.yml`, ADR 0032 decision D): each archive is built twice and
/// compared, attested, and pinned here from its release's `.inventory.json`.
const VSIFT_ENGINE_PUBLISHER: &str = "VSift engine release";
/// Where `engines.yml` publishes: `<this>/<tag>/<stem>.tar.gz`.
#[cfg(test)]
const VSIFT_ENGINE_RELEASES: &str = "https://github.com/smormah/vsift/releases/download";
const WINDOWS_WHISPER_URL: &str = "https://github.com/smormah/vsift/releases/download/whisper-cli-windows-v1.9.5-r1/whisper-cli-windows-1.9.5-r1-windows-x64.tar.gz";
const MACOS_WHISPER_URL: &str = "https://github.com/smormah/vsift/releases/download/whisper-cli-macos-v1.9.5-r1/whisper-cli-macos-1.9.5-r1-macos-arm64.tar.gz";
const OCR_LINUX_URL: &str = "https://github.com/smormah/vsift/releases/download/ocr-runner-v0.2.0-r1/ocr-runner-0.2.0-r1-linux-x64.tar.gz";
const OCR_WINDOWS_URL: &str = "https://github.com/smormah/vsift/releases/download/ocr-runner-v0.2.0-r1/ocr-runner-0.2.0-r1-windows-x64.tar.gz";
const OCR_MACOS_URL: &str = "https://github.com/smormah/vsift/releases/download/ocr-runner-v0.2.0-r1/ocr-runner-0.2.0-r1-macos-arm64.tar.gz";
/// sherpa-onnx v1.13.8's prebuilt shared archives (ADR 0031, ADR 0032), one per
/// target, as the publisher's release serves them. Their only digest is
/// GitHub's own asset digest (L-217).
///
/// A new version, or a new segmentation model below, must re-derive
/// `ENGINE_EDGE_TOLERANCE_MICROS` in `vsift-application`'s `speakers` from the new
/// `ComputeResult` timing (ADR 0031 note of 2026-12-03);
/// `a_sherpa_onnx_bump_re_derives_the_turn_edge_tolerance` fails until it does.
const SHERPA_LINUX_URL: &str = "https://github.com/k2-fsa/sherpa-onnx/releases/download/v1.13.8/sherpa-onnx-v1.13.8-linux-x64-shared.tar.bz2";
const SHERPA_WINDOWS_URL: &str = "https://github.com/k2-fsa/sherpa-onnx/releases/download/v1.13.8/sherpa-onnx-v1.13.8-win-x64-shared-MT-Release.tar.bz2";
const SHERPA_MACOS_URL: &str = "https://github.com/k2-fsa/sherpa-onnx/releases/download/v1.13.8/sherpa-onnx-v1.13.8-osx-arm64-shared.tar.bz2";
/// The pyannote segmentation 3.0 model, ONNX export by the sherpa-onnx
/// project, at the Hugging Face revision `9403a690` (ADR 0031). The SHA-256 is
/// Hugging Face's own LFS digest of the file.
const SPEAKER_SEGMENTATION_URL: &str = "https://huggingface.co/csukuangfj/sherpa-onnx-pyannote-segmentation-3-0/resolve/9403a6902bb58e3d5ae8c7e77c3422de279db2e0/model.onnx";
const SPEAKER_SEGMENTATION_BYTES: u64 = 5_992_913;
const SPEAKER_SEGMENTATION_SHA256: &str =
    "220ad67ca923bef2fa91f2390c786097bf305bceb5e261d4af67b38e938e1079";
/// The `NeMo` `TitaNet` small speaker-embedding model, as sherpa-onnx's
/// `speaker-recongition-models` release serves it (the tag is the publisher's
/// spelling). The SHA-256 is the release's own `checksum.txt` entry.
const SPEAKER_EMBEDDING_URL: &str = "https://github.com/k2-fsa/sherpa-onnx/releases/download/speaker-recongition-models/nemo_en_titanet_small.onnx";
const SPEAKER_EMBEDDING_BYTES: u64 = 40_257_283;
const SPEAKER_EMBEDDING_SHA256: &str =
    "ad4a1802485d8b34c722d2a9d04249662f2ece5d28a7a039063ca22f515a789e";
/// The reviewed prefix of the first line the diarization tool prints when it
/// runs on the install smoke's tone: the configuration it loaded, which it
/// prints only after it has parsed both model paths.
const EXPECTED_DIARIZER_FIRST_LINE: &str = "OfflineSpeakerDiarizationConfig(";
const MACOS_FFMPEG_URL: &str = "https://github.com/smormah/vsift/releases/download/ffmpeg-macos-v9.1.0.70-r1/ffmpeg-macos-9.1.0.70-r1-macos-arm64.tar.gz";
/// The first-line prefixes of `VSift`'s macOS `FFmpeg` build: the same
/// upstream commit as the other pins, with `VSift`'s revision as its extra
/// version (`docs/operations/engines.md`).
const EXPECTED_MACOS_FFMPEG_VERSION: &str = "ffmpeg version n9.1-70-g8012bd6348-vsift-r1";
const EXPECTED_MACOS_FFPROBE_VERSION: &str = "ffprobe version n9.1-70-g8012bd6348-vsift-r1";
/// The reviewed `FFmpeg` publisher: the maintainer of the `FFmpeg-Builds`
/// repository, whose month-end builds both `FFmpeg` pins come from.
///
/// On 2026-11-07 that repository was transferred from the user account `BtbN`
/// to the organisation `FFmpeg-Builds`: the repository id (292087234), its
/// creation date, the tag commit `5031c6f1` and both assets' sizes and SHA-256
/// digests are unchanged, so it is the same publisher and the same bytes. The
/// pins moved to the new address and nothing else changed;
/// `reviewed_redirect` still refuses the old address's redirect, on purpose
/// (ADR 0032, note of 2026-11-09). The display name keeps the old account name
/// so a reader of a plan can still recognise the publisher.
const FFMPEG_BUILDS_PUBLISHER: &str = "FFmpeg-Builds (BtbN)";
const WINDOWS_FFMPEG_URL: &str = "https://github.com/FFmpeg-Builds/FFmpeg-Builds/releases/download/autobuild-2026-12-31-12-43/ffmpeg-n9.1-70-g8012bd6348-win64-lgpl-9.1.zip";
/// New plans stop a month before `BtbN`'s two-year retention of the pinned
/// month-end build (`autobuild-2026-12-31-12-43`, kept to about 2028-12-31)
/// ends, as the 2026-11-30 build's 2028-11-01 did.
const STOP_NEW_PLANS_AT: u64 = 1_859_241_600;
const STOP_NEW_PLANS_DATE: &str = "2028-12-01T00:00:00Z";
const FFMPEG_URL: &str = "https://github.com/FFmpeg-Builds/FFmpeg-Builds/releases/download/autobuild-2026-12-31-12-43/ffmpeg-n9.1-70-g8012bd6348-linux64-lgpl-9.1.tar.xz";
const WHISPER_URL: &str =
    "https://github.com/ggml-org/whisper.cpp/releases/download/b5454/whisper-bin-ubuntu-x64.tar.gz";
const MODEL_URL: &str = "https://huggingface.co/ggerganov/whisper.cpp/resolve/80da2d8bfee42b0e836fc3a9890373e5defc00a6/ggml-base.bin";
const MODEL_BYTES: u64 = 147_951_465;
const MODEL_SHA256: &str = "60ed5bc3dd14eea856493d334349b405782ddcaf0028d4b5df4088345fba2efe";
/// The `q5_1` quantization of the multilingual base model (maintainer decision
/// D6). Revision `80da2d8` predates the repository's quantized files, so this
/// pins the repository's newest revision, `5359861` (2024-10-29), at which
/// `ggml-base.bin` is byte-identical to the base pin above (same Git LFS
/// SHA-256): both reviewed models exist together at one immutable revision.
/// The maintainer accepted this pin revision on 2026-09-25.
const MODEL_Q5_1_URL: &str = "https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1/ggml-base-q5_1.bin";
const MODEL_Q5_1_BYTES: u64 = 59_707_625;
const MODEL_Q5_1_SHA256: &str = "422f1ae452ade6f30a004d7e5c6a43195e4433bc370bf23fac9cc591f01a8898";
/// The multilingual `small` model and its `q5_1` quantization (ADR 0017,
/// note of 2026-12-03), at the same revision `5359861` as the `q5_1` pin
/// above. It was still the repository's newest revision on 2026-12-03. Each
/// size and SHA-256 is Hugging Face's own Git LFS record of the file at that
/// revision, read from the Hub's file metadata, not from a download.
const MODEL_SMALL_URL: &str = "https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1/ggml-small.bin";
const MODEL_SMALL_BYTES: u64 = 487_601_967;
const MODEL_SMALL_SHA256: &str = "1be3a9b2063867b937e64e2ec7483364a79917e157fa98c5d94b5c1fffea987b";
const MODEL_SMALL_Q5_1_URL: &str = "https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1/ggml-small-q5_1.bin";
const MODEL_SMALL_Q5_1_BYTES: u64 = 190_085_487;
const MODEL_SMALL_Q5_1_SHA256: &str =
    "ae85e4a935d7a567bd102fe55afc16bb595bdb618e11b2fc7591bc08120411bb";
const COMPATIBILITY_FIXTURE_BYTES: u64 = 76_500;
const COMPATIBILITY_FIXTURE_SHA256: &str =
    "65cec002d7dd8747e8ceb76f25270d35f38bfe354292e3c07bfa6169e2445070";
const EXPECTED_FFMPEG_VERSION: &str = "ffmpeg version n9.1-70-g8012bd6348-20261231";
const EXPECTED_FFPROBE_VERSION: &str = "ffprobe version n9.1-70-g8012bd6348-20261231";
/// yt-dlp's stable `2026.12.12`, the publisher's one-file executable of each
/// target ([`YtDlpRelease`]).
const YT_DLP_LINUX_URL: &str =
    "https://github.com/yt-dlp/yt-dlp/releases/download/2026.12.12/yt-dlp_linux";
const YT_DLP_WINDOWS_URL: &str =
    "https://github.com/yt-dlp/yt-dlp/releases/download/2026.12.12/yt-dlp.exe";
const YT_DLP_MACOS_URL: &str =
    "https://github.com/yt-dlp/yt-dlp/releases/download/2026.12.12/yt-dlp_macos";
/// The first line `yt-dlp --version` prints, on every target.
const EXPECTED_YT_DLP_VERSION: &str = "2026.12.12";
/// Deno 2.9.10's release zip of each target ([`DenoRelease`]).
const DENO_LINUX_URL: &str =
    "https://github.com/denoland/deno/releases/download/v2.9.10/deno-x86_64-unknown-linux-gnu.zip";
const DENO_WINDOWS_URL: &str =
    "https://github.com/denoland/deno/releases/download/v2.9.10/deno-x86_64-pc-windows-msvc.zip";
const DENO_MACOS_URL: &str =
    "https://github.com/denoland/deno/releases/download/v2.9.10/deno-aarch64-apple-darwin.zip";
/// The reviewed prefix of the first line `deno --version` prints; the rest
/// names the release channel and target.
const EXPECTED_DENO_VERSION: &str = "deno 2.9.10 ";
/// The reviewed prefix of the one line `vsift-ocr-runner describe` prints:
/// the protocol `VSift` speaks, runner 0.2.0 and `ONNX` Runtime 1.31.0. The
/// runner names the library by its digest (`KNOWN_RUNTIMES`), so a library
/// of any other build prints `sha256-...` and fails this check; what follows
/// (the library's and the two models' SHA-256) is pinned by the archive's
/// per-file digests, not repeated here.
const EXPECTED_OCR_RUNNER_DESCRIPTION: &str = "{\"record\":\"describe\",\"protocol\":2,\"runner_version\":\"0.2.0\",\"runtime_version\":\"1.31.0\"";

/// Every reviewed publisher route of every catalogue, with the origin its
/// redirects are held to: the only URLs a managed download ever starts from.
const REVIEWED_ROUTES: [(&str, PublisherOrigin); 22] = [
    (FFMPEG_URL, PublisherOrigin::GitHubRelease),
    (WHISPER_URL, PublisherOrigin::GitHubRelease),
    (MODEL_URL, PublisherOrigin::HuggingFaceModel),
    (DENO_LINUX_URL, PublisherOrigin::GitHubRelease),
    (DENO_WINDOWS_URL, PublisherOrigin::GitHubRelease),
    (DENO_MACOS_URL, PublisherOrigin::GitHubRelease),
    (YT_DLP_LINUX_URL, PublisherOrigin::GitHubRelease),
    (YT_DLP_WINDOWS_URL, PublisherOrigin::GitHubRelease),
    (YT_DLP_MACOS_URL, PublisherOrigin::GitHubRelease),
    (WINDOWS_FFMPEG_URL, PublisherOrigin::GitHubRelease),
    (WINDOWS_WHISPER_URL, PublisherOrigin::GitHubRelease),
    (MACOS_FFMPEG_URL, PublisherOrigin::GitHubRelease),
    (MACOS_WHISPER_URL, PublisherOrigin::GitHubRelease),
    (OCR_LINUX_URL, PublisherOrigin::GitHubRelease),
    (OCR_WINDOWS_URL, PublisherOrigin::GitHubRelease),
    (OCR_MACOS_URL, PublisherOrigin::GitHubRelease),
    (SHERPA_LINUX_URL, PublisherOrigin::GitHubRelease),
    (SHERPA_WINDOWS_URL, PublisherOrigin::GitHubRelease),
    (SHERPA_MACOS_URL, PublisherOrigin::GitHubRelease),
    (SPEAKER_SEGMENTATION_URL, PublisherOrigin::HuggingFaceModel),
    (SPEAKER_EMBEDDING_URL, PublisherOrigin::GitHubRelease),
    (MODEL_SMALL_URL, PublisherOrigin::HuggingFaceModel),
];

/// Reviewed source data is internally inconsistent and must not produce a plan.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ManagedCatalogueError {
    /// A pinned size or digest is invalid.
    InvalidIntegrity,
    /// A direct-origin URL does not match its reviewed publisher route.
    InvalidPublisherSource,
    /// Selected paths, runtime copies or archive limits disagree.
    InvalidLayout,
    /// An action differs from the exact currently accepted source entry.
    UnacceptedAction,
}

impl fmt::Display for ManagedCatalogueError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::InvalidIntegrity => "managed catalogue integrity metadata is invalid",
            Self::InvalidPublisherSource => "managed catalogue publisher source is invalid",
            Self::InvalidLayout => "managed catalogue runtime inventory is invalid",
            Self::UnacceptedAction => "managed action differs from the accepted catalogue",
        })
    }
}

impl Error for ManagedCatalogueError {}

impl From<ArtifactIntegrityError> for ManagedCatalogueError {
    fn from(_: ArtifactIntegrityError) -> Self {
        Self::InvalidIntegrity
    }
}

impl From<PublisherSourceError> for ManagedCatalogueError {
    fn from(_: PublisherSourceError) -> Self {
        Self::InvalidPublisherSource
    }
}

/// Detects only host profiles that have explicit R0 setup semantics.
///
/// Linux is accepted only when `/etc/os-release` identifies Ubuntu 24.04 on
/// x86-64. Unknown derivatives and versions fail closed as unsupported.
#[must_use]
pub fn detect_managed_target() -> ManagedTarget {
    #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
    return ManagedTarget::WindowsX86_64;

    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    return ManagedTarget::MacOsArm64;

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    {
        let Ok(release) = fs::read_to_string("/etc/os-release") else {
            return ManagedTarget::Unsupported;
        };
        let mut identifier = None;
        let mut version = None;
        for line in release.lines() {
            if let Some(value) = line.strip_prefix("ID=") {
                identifier = Some(trim_os_release_value(value));
            } else if let Some(value) = line.strip_prefix("VERSION_ID=") {
                version = Some(trim_os_release_value(value));
            }
        }
        if identifier == Some("ubuntu") && version == Some("24.04") {
            return ManagedTarget::Ubuntu2404X86_64;
        }
        ManagedTarget::Unsupported
    }

    #[cfg(not(any(
        all(target_os = "windows", target_arch = "x86_64"),
        all(target_os = "macos", target_arch = "aarch64"),
        all(target_os = "linux", target_arch = "x86_64")
    )))]
    ManagedTarget::Unsupported
}

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
fn trim_os_release_value(value: &str) -> &str {
    value.trim_matches('"')
}

/// The accepted catalogue of `target`, or `None` for a target that has none
/// (ADR 0032: Ubuntu 24.04 x86-64, Windows x86-64 and macOS arm64).
///
/// # Errors
///
/// Fails closed if any literal reviewed digest or publisher URL becomes invalid.
pub fn accepted_catalogue(
    target: ManagedTarget,
) -> Result<Option<AcceptedManagedCatalogue>, ManagedCatalogueError> {
    match target {
        ManagedTarget::Ubuntu2404X86_64 => accepted_ubuntu_catalogue().map(Some),
        ManagedTarget::WindowsX86_64 => accepted_windows_catalogue().map(Some),
        ManagedTarget::MacOsArm64 => accepted_macos_catalogue().map(Some),
        ManagedTarget::Unsupported => Ok(None),
    }
}

/// The accepted catalogue of the host this runs on ([`detect_managed_target`]).
///
/// # Errors
///
/// Fails closed if any literal reviewed digest or publisher URL becomes invalid.
pub fn accepted_host_catalogue() -> Result<Option<AcceptedManagedCatalogue>, ManagedCatalogueError>
{
    accepted_catalogue(detect_managed_target())
}

/// The accepted Windows x86-64 catalogue (ADR 0032): `FFmpeg` and `FFprobe`
/// from the same `FFmpeg-Builds` month-end release as the Ubuntu pin, as its
/// LGPL zip; whisper.cpp v1.9.5 as `VSift`'s own build, because upstream's
/// Windows build needs the Visual C++ runtime (decision D2); and the same model.
///
/// It lists three superseded versions, two of `FFmpeg` (`0.3.0-rc.1` to
/// `0.5.0-rc.1`) and the OCR runner `0.1.0` (listed by
/// `windows_superseded_versions`). Its optional groups are those of Ubuntu:
/// `online_links` (Deno and yt-dlp), `ocr` (the runner's own release), `speakers`
/// (sherpa-onnx's tool and two models) and `speech_small`.
///
/// # Errors
///
/// Fails closed if any literal reviewed digest or publisher URL becomes invalid.
pub fn accepted_windows_catalogue() -> Result<AcceptedManagedCatalogue, ManagedCatalogueError> {
    target_catalogue(
        WINDOWS_CATALOGUE_REVISION,
        ManagedTarget::WindowsX86_64,
        vec![
            windows_ffmpeg_artifact()?,
            engine_artifact(&WINDOWS_WHISPER)?,
            model_artifact()?,
        ],
        vec![
            deno_artifact(&WINDOWS_DENO)?,
            yt_dlp_artifact(&WINDOWS_YT_DLP)?,
            engine_artifact(&WINDOWS_OCR)?,
            sherpa_artifact(&WINDOWS_SHERPA)?,
            speaker_segmentation_artifact()?,
            speaker_embedding_artifact()?,
            speech_small_artifact()?,
        ],
        compatibility_policy()?,
        windows_superseded_versions(),
    )
}

/// The accepted macOS arm64 catalogue (ADR 0032): `FFmpeg` and `FFprobe` and
/// whisper.cpp v1.9.5, each `VSift`'s own build (decision D1 for `FFmpeg`: no
/// publisher offers an LGPL static macOS build), and the same model.
///
/// Its compatibility policy is the shared one with the banner of `VSift`'s
/// `FFmpeg` build ([`macos_compatibility_policy`]). It lists two superseded
/// versions, the `FFmpeg` of `0.3.0-rc.1` to `rc.3` and the OCR runner `0.1.0`
/// (listed by `macos_superseded_versions`); its optional groups are those of
/// Windows.
///
/// # Errors
///
/// Fails closed if any literal reviewed digest or publisher URL becomes invalid.
pub fn accepted_macos_catalogue() -> Result<AcceptedManagedCatalogue, ManagedCatalogueError> {
    target_catalogue(
        MACOS_CATALOGUE_REVISION,
        ManagedTarget::MacOsArm64,
        vec![
            engine_artifact(&MACOS_FFMPEG)?,
            engine_artifact(&MACOS_WHISPER)?,
            model_artifact()?,
        ],
        vec![
            deno_artifact(&MACOS_DENO)?,
            yt_dlp_artifact(&MACOS_YT_DLP)?,
            engine_artifact(&MACOS_OCR)?,
            sherpa_artifact(&MACOS_SHERPA)?,
            speaker_segmentation_artifact()?,
            speaker_embedding_artifact()?,
            speech_small_artifact()?,
        ],
        macos_compatibility_policy()?,
        macos_superseded_versions(),
    )
}

/// A catalogue of core artifacts and the optional groups' artifacts, each
/// layout checked, under the shared stop-new-plans boundary.
fn target_catalogue(
    revision: &str,
    target: ManagedTarget,
    artifacts: Vec<AcceptedManagedArtifact>,
    optional_artifacts: Vec<AcceptedManagedArtifact>,
    compatibility: ReviewedCompatibilityPolicy,
    superseded: Vec<SupersededManagedVersion>,
) -> Result<AcceptedManagedCatalogue, ManagedCatalogueError> {
    for artifact in artifacts.iter().chain(&optional_artifacts) {
        validate_layout(artifact)?;
    }
    Ok(AcceptedManagedCatalogue {
        revision: String::from(revision),
        target,
        stop_new_plans_at: STOP_NEW_PLANS_AT,
        stop_new_plans_date: String::from(STOP_NEW_PLANS_DATE),
        artifacts,
        optional_artifacts,
        compatibility,
        superseded,
    })
}

/// Every artifact the compiled catalogues of all targets accept: the only
/// actions that ever receive publisher authority.
fn every_accepted_artifact() -> Result<Vec<AcceptedManagedArtifact>, ManagedCatalogueError> {
    let mut artifacts = Vec::new();
    for catalogue in [
        accepted_ubuntu_catalogue()?,
        accepted_windows_catalogue()?,
        accepted_macos_catalogue()?,
    ] {
        artifacts.extend(catalogue.artifacts);
        artifacts.extend(catalogue.optional_artifacts);
    }
    Ok(artifacts)
}

/// Returns the complete accepted catalogue for Ubuntu 24.04 x86-64.
///
/// # Errors
///
/// Fails closed if any literal reviewed digest or publisher URL becomes invalid.
pub fn accepted_ubuntu_catalogue() -> Result<AcceptedManagedCatalogue, ManagedCatalogueError> {
    let artifacts = vec![ffmpeg_artifact()?, whisper_artifact()?, model_artifact()?];
    let optional_artifacts = vec![
        deno_artifact(&LINUX_DENO)?,
        yt_dlp_artifact(&LINUX_YT_DLP)?,
        engine_artifact(&LINUX_OCR)?,
        sherpa_artifact(&LINUX_SHERPA)?,
        speaker_segmentation_artifact()?,
        speaker_embedding_artifact()?,
        speech_small_artifact()?,
    ];
    for artifact in artifacts.iter().chain(&optional_artifacts) {
        validate_layout(artifact)?;
    }
    Ok(AcceptedManagedCatalogue {
        revision: String::from(CATALOGUE_REVISION),
        target: ManagedTarget::Ubuntu2404X86_64,
        stop_new_plans_at: STOP_NEW_PLANS_AT,
        stop_new_plans_date: String::from(STOP_NEW_PLANS_DATE),
        artifacts,
        optional_artifacts,
        compatibility: compatibility_policy()?,
        superseded: superseded_versions(),
    })
}

/// The earlier reviewed versions the current pins replace, and why.
///
/// `setup check` names one of these when the managed store still selects it
/// (a machine that installed with an earlier release). A re-pin adds the
/// version it replaces here, with `SecurityFixes` when the new pin carries
/// fixes for security defects of the old one, and keeps the earlier entries:
/// a machine can skip releases. whisper.cpp v1.9.2 lacks v1.9.3 to v1.9.5's
/// memory-safety fixes and the fix of CVE-2026-110810 (L-137); the `FFmpeg`
/// of `0.2.3` and earlier lacks the 2026-10-31 build's (L-132), and the
/// 2026-10-31 build of `0.2.4` to `0.3.0-rc.3` lacks the 2026-11-30 build's
/// (L-261), which itself lacks the 2026-12-31 build's (L-321). The
/// OCR runner `0.1.0` has a `Maintenance` entry, and the yt-dlp and Deno of
/// `0.3.0` to `0.4.1` have `SecurityFixes` ones (L-323). The model has not been
/// re-pinned, so it has no entry. Windows and macOS list their own
/// ([`windows_superseded_versions`], [`macos_superseded_versions`]); their first
/// yt-dlp and Deno are the current ones.
fn superseded_versions() -> Vec<SupersededManagedVersion> {
    vec![
        SupersededManagedVersion {
            component: ManagedComponent::WhisperCli,
            version: String::from("whisper.cpp-v1.9.2-ubuntu-x64"),
            reason: SupersessionReason::SecurityFixes,
        },
        // The FFmpeg of `0.2.3` and earlier. The 2026-10-31 build is 112
        // commits later on `release/9.0`, among them memory-safety fixes in
        // code VSift runs (the VP8, VP9, H.264, Opus and AAC decoders, the
        // `mov` keys atom, a Matroska duration overflow).
        SupersededManagedVersion {
            component: ManagedComponent::MediaTools,
            version: String::from("n9.0.1-11-ge47273f4d9-20260831"),
            reason: SupersessionReason::SecurityFixes,
        },
        // The FFmpeg of `0.2.4` to `0.3.0-rc.3`. The 2026-11-30 build of the
        // 9.1 line has the fixes of four High records the 2026-10-31 build
        // lacks, in code VSift reaches (LCEVC on the H.264 and HEVC frame path,
        // FLIC and `libaribcaption` through the probe; L-261), and of 155 more.
        SupersededManagedVersion {
            component: ManagedComponent::MediaTools,
            version: String::from("n9.0.2-39-g7adfbe40dc-20261031"),
            reason: SupersessionReason::SecurityFixes,
        },
        // The FFmpeg of `0.3.0-rc.4` to `0.5.0-rc.1`: the 2026-11-30 build lacks six
        // memory-safety fixes that `release/9.1` took on 2026-12-15, two in the
        // HEVC decoder on the frame path and four in VVC (L-321).
        SupersededManagedVersion {
            component: ManagedComponent::MediaTools,
            version: String::from("n9.1-7-gb19b76de55-20261130"),
            reason: SupersessionReason::SecurityFixes,
        },
        superseded_ocr_runner("ocr-runner-0.1.0-r1-linux-x64"),
        // The yt-dlp of `0.3.0` to `0.4.1`. Its file bundles certifi 2026.7.22
        // (GHSA-6q48-6c7w-9gw2: a trusted root with compromised keys) and Brotli
        // 1.2.0 (GHSA-9v8h-qqgm-4m35: an out-of-bounds write a web server can
        // reach); yt-dlp's builds from 2026.10.26 have both fixes.
        SupersededManagedVersion {
            component: ManagedComponent::YtDlp,
            version: String::from("yt-dlp-2026.08.19-linux-x86_64"),
            reason: SupersessionReason::SecurityFixes,
        },
        // The Deno of `0.3.0` to `0.4.1`. No advisory names it, but the notes of
        // 2.9.8 and 2.9.9 close several file accesses that skipped the
        // permission check, and yt-dlp relies on Deno running with none.
        SupersededManagedVersion {
            component: ManagedComponent::JsRuntimeDeno,
            version: String::from("deno-2.9.7-x86_64-linux-gnu"),
            reason: SupersessionReason::SecurityFixes,
        },
    ]
}

/// The OCR runner of `0.3.0` to `0.4.1`, by its version key on one target.
/// Runner `0.2.0` reads each line image once and can read quickly; it fixes no
/// security defect, so the reason is `Maintenance` (story Q22).
fn superseded_ocr_runner(version: &str) -> SupersededManagedVersion {
    SupersededManagedVersion {
        component: ManagedComponent::OcrRunner,
        version: String::from(version),
        reason: SupersessionReason::Maintenance,
    }
}

/// The earlier reviewed versions the Windows pins replace: the `FFmpeg` that
/// the pre-releases `0.3.0-rc.1` to `rc.3` installed, which lacks the
/// 2026-11-30 build's security fixes (L-261), the one that `0.3.0-rc.4` to
/// `0.5.0-rc.1` installed, which lacks the 2026-12-31 build's (L-321), and the
/// OCR runner `0.1.0`.
/// whisper.cpp and the model have not been re-pinned on Windows.
fn windows_superseded_versions() -> Vec<SupersededManagedVersion> {
    vec![
        SupersededManagedVersion {
            component: ManagedComponent::MediaTools,
            version: String::from("n9.0.2-39-g7adfbe40dc-20261031-win64"),
            reason: SupersessionReason::SecurityFixes,
        },
        // The FFmpeg of `0.3.0-rc.4` to `0.5.0-rc.1`: the 2026-11-30 build lacks six
        // memory-safety fixes that `release/9.1` took on 2026-12-15, two in the
        // HEVC decoder on the frame path and four in VVC (L-321).
        SupersededManagedVersion {
            component: ManagedComponent::MediaTools,
            version: String::from("n9.1-7-gb19b76de55-20261130-win64"),
            reason: SupersessionReason::SecurityFixes,
        },
        superseded_ocr_runner("ocr-runner-0.1.0-r1-windows-x64"),
    ]
}

/// The earlier reviewed versions the macOS pins replace: `VSift`'s builds of the
/// `FFmpeg` commits that `0.3.0-rc.1` to `rc.3` installed, which lacks the first
/// 9.1 commit's security fixes (L-261), and that `0.3.0-rc.4` to `0.5.0-rc.1`
/// installed, which lacks six more (L-321), and the OCR runner `0.1.0`.
/// whisper.cpp and the model have not been re-pinned on macOS.
fn macos_superseded_versions() -> Vec<SupersededManagedVersion> {
    vec![
        SupersededManagedVersion {
            component: ManagedComponent::MediaTools,
            version: String::from("n9.0.2-39-g7adfbe40dc-vsift-r1-macos-arm64"),
            reason: SupersessionReason::SecurityFixes,
        },
        // The FFmpeg of `0.3.0-rc.4` to `0.5.0-rc.1`: the commit of the 2026-11-30
        // build lacks the six memory-safety fixes too (L-321).
        SupersededManagedVersion {
            component: ManagedComponent::MediaTools,
            version: String::from("n9.1-7-gb19b76de55-vsift-r1-macos-arm64"),
            reason: SupersessionReason::SecurityFixes,
        },
        superseded_ocr_runner("ocr-runner-0.1.0-r1-macos-arm64"),
    ]
}

/// Returns the reviewed compatibility policy that any selected provider set must meet.
///
/// The policy is target-independent: it fixes the fixture, output limits,
/// deadlines and audio contract. It is published with the Ubuntu catalogue
/// revision, but bring-your-own verification uses it on every target.
///
/// # Errors
///
/// Fails if the reviewed fixture integrity literal is malformed.
pub fn reviewed_compatibility_policy() -> Result<ReviewedCompatibilityPolicy, ManagedCatalogueError>
{
    compatibility_policy()
}

/// Returns the exact size and SHA-256 of the reviewed pinned whisper.cpp model.
///
/// # Errors
///
/// Fails if the reviewed model literals are malformed.
pub fn pinned_whisper_model() -> Result<ArtifactIntegrity, ManagedCatalogueError> {
    Ok(model_artifact()?.integrity)
}

/// One reviewed pinned whisper.cpp model: its profile, exact identity and the
/// immutable publisher URL it was reviewed at.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ReviewedWhisperModel {
    /// Profile a file with this identity runs as.
    pub profile: ReviewedAsrModel,
    /// Exact size and SHA-256.
    pub integrity: ArtifactIntegrity,
    /// HTTPS URL at a pinned Hugging Face revision.
    pub source_url: &'static str,
    /// File name at that revision.
    pub file_name: &'static str,
}

/// Returns every reviewed pinned whisper.cpp model, in the order of
/// [`ReviewedAsrModel::ALL`] (the default first).
///
/// A registered model runs only when its size and SHA-256 equal one of these
/// (maintainer decisions D5 and D6, and ADR 0017's note of 2026-12-03 for the
/// two `small` profiles); which one it equals is its profile, so no
/// configuration field selects a profile. Only the default is part of the
/// managed installation plan.
///
/// # Errors
///
/// Fails if any reviewed model literal or publisher URL is malformed.
pub fn reviewed_whisper_models() -> Result<[ReviewedWhisperModel; 4], ManagedCatalogueError> {
    let reviewed =
        |profile: ReviewedAsrModel| -> Result<ReviewedWhisperModel, ManagedCatalogueError> {
            let (bytes, sha256, source_url, file_name) = match profile {
                ReviewedAsrModel::Base => (MODEL_BYTES, MODEL_SHA256, MODEL_URL, "ggml-base.bin"),
                ReviewedAsrModel::BaseQ5_1 => (
                    MODEL_Q5_1_BYTES,
                    MODEL_Q5_1_SHA256,
                    MODEL_Q5_1_URL,
                    "ggml-base-q5_1.bin",
                ),
                ReviewedAsrModel::Small => (
                    MODEL_SMALL_BYTES,
                    MODEL_SMALL_SHA256,
                    MODEL_SMALL_URL,
                    "ggml-small.bin",
                ),
                ReviewedAsrModel::SmallQ5_1 => (
                    MODEL_SMALL_Q5_1_BYTES,
                    MODEL_SMALL_Q5_1_SHA256,
                    MODEL_SMALL_Q5_1_URL,
                    "ggml-small-q5_1.bin",
                ),
            };
            let integrity = integrity(bytes, sha256)?;
            validate_source(source_url, PublisherOrigin::HuggingFaceModel, integrity)?;
            Ok(ReviewedWhisperModel {
                profile,
                integrity,
                source_url,
                file_name,
            })
        };
    let [first, second, third, fourth] = ReviewedAsrModel::ALL;
    Ok([
        reviewed(first)?,
        reviewed(second)?,
        reviewed(third)?,
        reviewed(fourth)?,
    ])
}

/// The profile of a model file with this exact size and SHA-256:
/// [`AsrModelProfile::Unreviewed`] unless it equals a reviewed pin.
#[must_use]
pub fn whisper_model_profile(bytes: u64, sha256: [u8; 32]) -> AsrModelProfile {
    reviewed_whisper_models()
        .ok()
        .and_then(|models| {
            models.into_iter().find(|model| {
                model.integrity.bytes() == bytes && model.integrity.sha256() == sha256
            })
        })
        .map_or(AsrModelProfile::Unreviewed, |model| model.profile.profile())
}

/// The reviewed model a model file is expected to run as, judged by its size
/// alone, for limits that follow the model's speed
/// ([`ReviewedAsrModel::pace`]); `base` when the file cannot be read or has
/// no reviewed size.
///
/// This is an estimate, never an identity: every reviewed pin has its own
/// size, and a run still identifies the file by size and SHA-256 before it
/// recognises anything, refusing any other file ([`whisper_model_profile`]).
/// A file of a reviewed size with other bytes is therefore refused before
/// the estimate could matter, and the speed it gives is never recorded.
#[must_use]
pub fn expected_whisper_model(model: &Path) -> ReviewedAsrModel {
    let Ok(metadata) = std::fs::metadata(model) else {
        return ReviewedAsrModel::Base;
    };
    reviewed_whisper_models()
        .ok()
        .and_then(|models| {
            models
                .into_iter()
                .find(|reviewed| reviewed.integrity.bytes() == metadata.len())
        })
        .map_or(ReviewedAsrModel::Base, |reviewed| reviewed.profile)
}

/// The policy of the Ubuntu and Windows catalogues, whose `FFmpeg` pins are
/// the same `FFmpeg-Builds` release and print the same banner.
fn compatibility_policy() -> Result<ReviewedCompatibilityPolicy, ManagedCatalogueError> {
    compatibility_policy_for(EXPECTED_FFMPEG_VERSION, EXPECTED_FFPROBE_VERSION)
}

/// The macOS catalogue's policy: the shared fixture, limits, deadlines and
/// audio contract, with the banner of `VSift`'s own `FFmpeg` build. Only the
/// managed smoke checks the banner, against the catalogue being installed;
/// bring-your-own verification keeps [`reviewed_compatibility_policy`].
fn macos_compatibility_policy() -> Result<ReviewedCompatibilityPolicy, ManagedCatalogueError> {
    compatibility_policy_for(
        EXPECTED_MACOS_FFMPEG_VERSION,
        EXPECTED_MACOS_FFPROBE_VERSION,
    )
}

fn compatibility_policy_for(
    ffmpeg_banner: &str,
    ffprobe_banner: &str,
) -> Result<ReviewedCompatibilityPolicy, ManagedCatalogueError> {
    Ok(ReviewedCompatibilityPolicy {
        fixture: ArtifactIntegrity::from_sha256_hex(
            COMPATIBILITY_FIXTURE_BYTES,
            COMPATIBILITY_FIXTURE_SHA256,
        )?,
        expected_ffmpeg_version: String::from(ffmpeg_banner),
        expected_ffprobe_version: String::from(ffprobe_banner),
        stream_limit_bytes: 64 * 1024,
        audio_file_limit_bytes: 256 * 1024,
        transcript_file_limit_bytes: 64 * 1024,
        media_deadline_seconds: 60,
        inference_deadline_seconds: 180,
        audio_sample_rate_hz: 16_000,
        audio_channels: 1,
        optional_banners: vec![
            ReviewedBanner {
                component: ManagedComponent::JsRuntimeDeno,
                first_line_prefix: String::from(EXPECTED_DENO_VERSION),
            },
            ReviewedBanner {
                component: ManagedComponent::YtDlp,
                first_line_prefix: String::from(EXPECTED_YT_DLP_VERSION),
            },
            ReviewedBanner {
                component: ManagedComponent::OcrRunner,
                first_line_prefix: String::from(EXPECTED_OCR_RUNNER_DESCRIPTION),
            },
            // The models are data and print nothing: only the tool has a
            // banner, the first line of its run on the smoke's tone with
            // both models staged (`managed_smoke`).
            ReviewedBanner {
                component: ManagedComponent::SpeakerDiarizer,
                first_line_prefix: String::from(EXPECTED_DIARIZER_FIRST_LINE),
            },
        ],
    })
}

/// Exact production-source binding for one action from the accepted Ubuntu plan.
///
/// Constructing this value rechecks every field against the reviewed literals;
/// a serialized plan or caller-edited action cannot supply transport authority.
#[derive(Clone, Debug)]
pub struct ReviewedUbuntuAction {
    artifact: AcceptedManagedArtifact,
    publisher: ReviewedPublisherArtifact,
    bounds: Option<ArchiveInventoryBounds>,
}

/// A reviewed action cannot enter its owned payload staging path.
#[derive(Debug)]
pub enum ReviewedActionStageError {
    /// Staged bytes were verified against a different reviewed artifact.
    IntegrityMismatch,
    /// Reviewed raw-file or archive payload staging failed.
    Payload(ManagedPayloadError),
}

impl fmt::Display for ReviewedActionStageError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::IntegrityMismatch => "staged artifact differs from the accepted action",
            Self::Payload(_) => "reviewed managed payload could not be staged",
        })
    }
}

impl Error for ReviewedActionStageError {}

impl ReviewedUbuntuAction {
    /// Rebinds a planned action to the exact current accepted source entry.
    ///
    /// # Errors
    ///
    /// Rejects any changed action inventory, URL, digest, disclosure or version.
    pub fn from_accepted_action(
        action: &ManagedSetupAction,
    ) -> Result<Self, ManagedCatalogueError> {
        // The authority is an exact compiled entry of any target's catalogue,
        // and its URL is one of the reviewed literal routes.
        let expected = every_accepted_artifact()?
            .into_iter()
            .find(|artifact| *artifact == action.artifact)
            .ok_or(ManagedCatalogueError::UnacceptedAction)?;
        let (url, origin) = REVIEWED_ROUTES
            .into_iter()
            .find(|(url, _)| *url == expected.source_url)
            .ok_or(ManagedCatalogueError::InvalidPublisherSource)?;
        if action.id != format!("install-{}", expected.component.identifier()) {
            return Err(ManagedCatalogueError::UnacceptedAction);
        }
        validate_layout(&expected)?;
        let bounds = expected
            .archive_limits
            .map(|limits| ArchiveInventoryBounds::new(limits.entries, limits.expanded_bytes))
            .transpose()
            .map_err(|_| ManagedCatalogueError::InvalidLayout)?;
        let publisher =
            ReviewedPublisherArtifact::from_reviewed_source(url, origin, expected.integrity)?;
        Ok(Self {
            artifact: expected,
            publisher,
            bounds,
        })
    }

    /// Binds a test catalogue's action to a local test server: the artifact
    /// is fetched from `<base_url>/<file name of its source URL>`.
    ///
    /// Development builds only (`install-test-hooks`, refused in a release
    /// build and by the governance check): unlike
    /// [`Self::from_accepted_action`] it does not require the compiled
    /// literals, so the transaction tests can install small fixture
    /// artifacts. The action's size, SHA-256 and layout review still apply.
    ///
    /// # Errors
    ///
    /// Rejects an invalid layout or a URL that is not a canonical loopback
    /// route.
    #[cfg(any(test, feature = "install-test-hooks"))]
    pub fn loopback_for_tests(
        action: &ManagedSetupAction,
        base_url: &str,
        proxy: Option<&str>,
    ) -> Result<Self, ManagedCatalogueError> {
        validate_layout(&action.artifact)?;
        let file_name = action
            .artifact
            .source_url
            .rsplit('/')
            .next()
            .filter(|name| !name.is_empty())
            .ok_or(ManagedCatalogueError::InvalidPublisherSource)?;
        let bounds = action
            .artifact
            .archive_limits
            .map(|limits| ArchiveInventoryBounds::new(limits.entries, limits.expanded_bytes))
            .transpose()
            .map_err(|_| ManagedCatalogueError::InvalidLayout)?;
        let publisher = ReviewedPublisherArtifact::loopback_for_tests(
            &format!("{base_url}/{file_name}"),
            action.artifact.integrity,
            proxy,
        )?;
        Ok(Self {
            artifact: action.artifact.clone(),
            publisher,
            bounds,
        })
    }

    /// Immutable publisher source and exact artifact integrity for bounded transfer.
    #[must_use]
    pub const fn publisher_source(&self) -> &ReviewedPublisherArtifact {
        &self.publisher
    }

    /// Exact accepted component and version metadata for later publication.
    #[must_use]
    pub const fn artifact(&self) -> &AcceptedManagedArtifact {
        &self.artifact
    }

    /// Applies the complete reviewed raw-file or archive policy to staged bytes.
    ///
    /// The returned payload is unactivated and still requires runtime assembly
    /// and provider compatibility smoke before any publication.
    ///
    /// # Errors
    ///
    /// Refuses a different whole-artifact identity and propagates typed raw
    /// copy or bounded archive-extraction failures.
    pub fn stage_payload<'a>(
        &self,
        staged: &'a StagedManagedArtifact,
    ) -> Result<StagedManagedPayload<'a>, ReviewedActionStageError> {
        if staged.integrity() != self.artifact.integrity {
            return Err(ReviewedActionStageError::IntegrityMismatch);
        }
        if self.artifact.format == ManagedArtifactFormat::RawFile {
            let Some(file) = self.artifact.files.first() else {
                return Err(ReviewedActionStageError::Payload(
                    ManagedPayloadError::InvalidReview,
                ));
            };
            return staged
                .stage_reviewed_raw_file(&file.name, file.integrity)
                .map_err(ReviewedActionStageError::Payload);
        }
        let Some(limits) = self.artifact.archive_limits else {
            return Err(ReviewedActionStageError::Payload(
                ManagedPayloadError::InvalidReview,
            ));
        };
        let archive = match self.artifact.format {
            ManagedArtifactFormat::TarXz => ReviewedPayloadArchive::XzTar {
                max_compressed_bytes: self.artifact.integrity.bytes(),
                max_tar_bytes: limits.max_stream_bytes,
            },
            ManagedArtifactFormat::TarGz => ReviewedPayloadArchive::GzipTar {
                max_compressed_bytes: self.artifact.integrity.bytes(),
                max_tar_bytes: limits.max_stream_bytes,
            },
            ManagedArtifactFormat::TarBz2 => ReviewedPayloadArchive::Bzip2Tar {
                max_compressed_bytes: self.artifact.integrity.bytes(),
                max_tar_bytes: limits.max_stream_bytes,
            },
            ManagedArtifactFormat::Zip => ReviewedPayloadArchive::Zip {
                archive_bytes: self.artifact.integrity.bytes(),
            },
            ManagedArtifactFormat::RawFile => {
                return Err(ReviewedActionStageError::Payload(
                    ManagedPayloadError::InvalidReview,
                ));
            }
        };
        let Some(bounds) = self.bounds else {
            return Err(ReviewedActionStageError::Payload(
                ManagedPayloadError::InvalidReview,
            ));
        };
        let links = self
            .artifact
            .archive_links
            .iter()
            .map(|link| ReviewedArchiveAlias {
                path: &link.archive_path,
                target: &link.target,
            })
            .collect::<Vec<_>>();
        let files = self
            .artifact
            .selected_files
            .iter()
            .map(|file| ReviewedArchiveFile {
                path: &file.archive_path,
                integrity: file.integrity,
            })
            .collect::<Vec<_>>();
        staged
            .stage_reviewed_payload(archive, bounds, &links, &files)
            .map_err(ReviewedActionStageError::Payload)
    }

    /// Copies the exact selected files and reviewed regular aliases into an
    /// unactivated private runtime; no archive link is materialized as a link.
    ///
    /// # Errors
    ///
    /// Rejects changed payload bytes, invalid layout or unsafe private storage.
    pub fn prepare_runtime<'payload>(
        &self,
        payload: &'payload StagedManagedPayload<'_>,
    ) -> Result<PreparedManagedRuntime<'payload, 'payload>, ManagedRuntimeLayoutError> {
        let selected = match self.artifact.format {
            ManagedArtifactFormat::RawFile => self
                .artifact
                .files
                .iter()
                .map(|file| (file.name.as_str(), file.integrity))
                .collect::<Vec<_>>(),
            ManagedArtifactFormat::TarXz
            | ManagedArtifactFormat::TarGz
            | ManagedArtifactFormat::TarBz2
            | ManagedArtifactFormat::Zip => self
                .artifact
                .selected_files
                .iter()
                .map(|file| (file.runtime_name.as_str(), file.integrity))
                .collect::<Vec<_>>(),
        };
        if payload.selected_names().len() != selected.len()
            || selected
                .iter()
                .any(|(name, integrity)| payload.selected_integrity(name) != Some(*integrity))
        {
            return Err(ManagedRuntimeLayoutError::InvalidReview);
        }
        let max_bytes = self
            .artifact
            .files
            .iter()
            .try_fold(0_u64, |total, file| {
                total.checked_add(file.integrity.bytes())
            })
            .ok_or(ManagedRuntimeLayoutError::InvalidReview)?;
        let aliases = self
            .artifact
            .runtime_copies
            .iter()
            .map(|copy| ReviewedRuntimeAlias {
                name: &copy.name,
                source_selected: &copy.source_selected,
            })
            .collect::<Vec<_>>();
        let executables = self
            .artifact
            .files
            .iter()
            .filter(|file| file.executable)
            .map(|file| file.name.as_str())
            .collect::<Vec<_>>();
        payload.prepare_reviewed_runtime(ReviewedRuntimeLayout {
            max_bytes,
            aliases: &aliases,
            executables: &executables,
        })
    }

    /// Applies the reviewed payload and runtime policy to verified staged
    /// bytes and returns one owned, unactivated smoke candidate.
    ///
    /// The candidate names the reviewed smoke roles of its component: the
    /// media-tools archive supplies `ffmpeg` and `ffprobe`, the whisper.cpp
    /// archive `whisper-cli`, the model artifact its one model file, the
    /// runtime zip `deno`, the yt-dlp artifact `yt-dlp`, the OCR archive
    /// `vsift-ocr-runner` (the runtime library and models stay beside it),
    /// sherpa-onnx's archive its diarization tool (ONNX Runtime stays beside
    /// it), and each speaker model artifact its one model file.
    ///
    /// # Errors
    ///
    /// Returns the typed failure with what cleanup did with the stage.
    pub fn stage_candidate(
        &self,
        staged: StagedManagedArtifact,
    ) -> Result<StagedManagedCandidate, ManagedCandidateError> {
        let component = self.artifact.component;
        let model = self.artifact.files.first().map(|file| file.name.clone());
        let named = |role| {
            managed_executable_name(role)
                .map(|name| (role, name))
                .into_iter()
        };
        let owned: Vec<(ManagedRuntimeRole, String)> = match component {
            ManagedComponent::MediaTools => named(ManagedRuntimeRole::Ffmpeg)
                .chain(named(ManagedRuntimeRole::Ffprobe))
                .collect(),
            ManagedComponent::WhisperCli => named(ManagedRuntimeRole::WhisperCli).collect(),
            ManagedComponent::WhisperModel | ManagedComponent::WhisperModelSmall => model
                .map(|name| vec![(ManagedRuntimeRole::SpeechModel, name)])
                .unwrap_or_default(),
            ManagedComponent::JsRuntimeDeno => named(ManagedRuntimeRole::Deno).collect(),
            ManagedComponent::YtDlp => named(ManagedRuntimeRole::YtDlp).collect(),
            ManagedComponent::OcrRunner => named(ManagedRuntimeRole::OcrRunner).collect(),
            ManagedComponent::SpeakerDiarizer => {
                named(ManagedRuntimeRole::SpeakerDiarizer).collect()
            }
            ManagedComponent::SpeakerSegmentationModel => model
                .map(|name| vec![(ManagedRuntimeRole::SpeakerSegmentationModel, name)])
                .unwrap_or_default(),
            ManagedComponent::SpeakerEmbeddingModel => model
                .map(|name| vec![(ManagedRuntimeRole::SpeakerEmbeddingModel, name)])
                .unwrap_or_default(),
        };
        let roles: Vec<(ManagedRuntimeRole, &str)> = owned
            .iter()
            .map(|(role, name)| (*role, name.as_str()))
            .collect();
        StagedManagedCandidate::assemble(staged, component, &roles, |artifact| {
            let payload = self.stage_payload(artifact).map_err(|error| match error {
                ReviewedActionStageError::IntegrityMismatch => {
                    ManagedCandidateFailure::IntegrityMismatch
                }
                ReviewedActionStageError::Payload(payload) => {
                    ManagedCandidateFailure::Payload(payload)
                }
            })?;
            match self.prepare_runtime(&payload) {
                Ok(runtime) => {
                    let runtime = runtime.into_parts();
                    Ok((payload.into_parts(), runtime))
                }
                Err(error) => {
                    // A payload that cannot be cleaned stays for the stage
                    // disposal to report.
                    let _ = payload.discard();
                    Err(ManagedCandidateFailure::Runtime(error))
                }
            }
        })
    }
}

/// The file name a managed runtime gives an executable role on this host:
/// the reviewed name (`ffmpeg`, `ffprobe`, `whisper-cli`, `deno`, `yt-dlp`,
/// `vsift-ocr-runner`)
/// with the platform's executable suffix (`.exe` on Windows, empty on Ubuntu
/// and macOS). `None` for the model, whose name is its catalogue file's.
#[must_use]
pub fn managed_executable_name(role: ManagedRuntimeRole) -> Option<String> {
    let base = match role {
        ManagedRuntimeRole::Ffmpeg => "ffmpeg",
        ManagedRuntimeRole::Ffprobe => "ffprobe",
        ManagedRuntimeRole::WhisperCli => "whisper-cli",
        ManagedRuntimeRole::Deno => "deno",
        ManagedRuntimeRole::YtDlp => "yt-dlp",
        ManagedRuntimeRole::OcrRunner => "vsift-ocr-runner",
        ManagedRuntimeRole::SpeakerDiarizer => "sherpa-onnx-offline-speaker-diarization",
        ManagedRuntimeRole::SpeechModel
        | ManagedRuntimeRole::SpeakerSegmentationModel
        | ManagedRuntimeRole::SpeakerEmbeddingModel => return None,
    };
    Some(format!("{base}{}", std::env::consts::EXE_SUFFIX))
}

fn validate_layout(artifact: &AcceptedManagedArtifact) -> Result<(), ManagedCatalogueError> {
    let mut names = HashSet::new();
    for file in &artifact.files {
        if !flat_name(&file.name) || !names.insert(file.name.to_ascii_lowercase()) {
            return Err(ManagedCatalogueError::InvalidLayout);
        }
    }
    if artifact.format == ManagedArtifactFormat::RawFile {
        return if artifact.archive_limits.is_none()
            && artifact.selected_files.is_empty()
            && artifact.archive_links.is_empty()
            && artifact.runtime_copies.is_empty()
            && artifact.files.len() == 1
            && artifact.files[0].integrity == artifact.integrity
        {
            Ok(())
        } else {
            Err(ManagedCatalogueError::InvalidLayout)
        };
    }

    let Some(limits) = artifact.archive_limits else {
        return Err(ManagedCatalogueError::InvalidLayout);
    };
    // A zip's reader refuses every link, so a zip review names none.
    if artifact.format == ManagedArtifactFormat::Zip && !artifact.archive_links.is_empty() {
        return Err(ManagedCatalogueError::InvalidLayout);
    }
    if limits.max_stream_bytes < limits.expanded_bytes
        || limits.entries == 0
        || limits.expanded_bytes == 0
        || artifact.selected_files.is_empty()
    {
        return Err(ManagedCatalogueError::InvalidLayout);
    }
    let mut selected_paths = HashSet::new();
    let mut selected_names = HashSet::new();
    for selection in &artifact.selected_files {
        if !archive_path(&selection.archive_path)
            || !flat_name(&selection.runtime_name)
            || selection.archive_path.rsplit('/').next() != Some(selection.runtime_name.as_str())
            || !selected_paths.insert(selection.archive_path.to_ascii_lowercase())
            || !selected_names.insert(selection.runtime_name.to_ascii_lowercase())
            || !artifact.files.iter().any(|file| {
                file.name == selection.runtime_name && file.integrity == selection.integrity
            })
        {
            return Err(ManagedCatalogueError::InvalidLayout);
        }
    }
    let mut link_paths = HashSet::new();
    for link in &artifact.archive_links {
        if !archive_path(&link.archive_path)
            || !flat_name(&link.target)
            || !link_paths.insert(link.archive_path.to_ascii_lowercase())
            || selected_paths.contains(&link.archive_path.to_ascii_lowercase())
        {
            return Err(ManagedCatalogueError::InvalidLayout);
        }
    }
    let mut copy_names = HashSet::new();
    for copy in &artifact.runtime_copies {
        let Some(source) = artifact
            .files
            .iter()
            .find(|file| file.name == copy.source_selected)
        else {
            return Err(ManagedCatalogueError::InvalidLayout);
        };
        if !flat_name(&copy.name)
            || selected_names.contains(&copy.name.to_ascii_lowercase())
            || !selected_names.contains(&copy.source_selected.to_ascii_lowercase())
            || !copy_names.insert(copy.name.to_ascii_lowercase())
            || !artifact
                .files
                .iter()
                .any(|file| file.name == copy.name && file.integrity == source.integrity)
        {
            return Err(ManagedCatalogueError::InvalidLayout);
        }
    }
    if artifact.files.iter().all(|file| {
        selected_names.contains(&file.name.to_ascii_lowercase())
            || copy_names.contains(&file.name.to_ascii_lowercase())
    }) {
        Ok(())
    } else {
        Err(ManagedCatalogueError::InvalidLayout)
    }
}

fn flat_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 128
        && name != "."
        && name != ".."
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-' | b'_'))
}

fn archive_path(path: &str) -> bool {
    !path.is_empty() && path.len() <= 256 && path.split('/').all(flat_name)
}

fn ffmpeg_artifact() -> Result<AcceptedManagedArtifact, ManagedCatalogueError> {
    let integrity = integrity(
        59_127_196,
        "e5352dc8a9e09b6e5e5adba8b656b1e96ccfab76bfb95d978a476eb55faa17e1",
    )?;
    validate_source(FFMPEG_URL, PublisherOrigin::GitHubRelease, integrity)?;
    Ok(AcceptedManagedArtifact {
        component: ManagedComponent::MediaTools,
        version: String::from("n9.1-70-g8012bd6348-20261231"),
        publisher: String::from(FFMPEG_BUILDS_PUBLISHER),
        source_url: String::from(FFMPEG_URL),
        integrity,
        format: ManagedArtifactFormat::TarXz,
        // The measured tar stream and expansion of the 2026-12-31 archive (run
        // 53012232270). The maintainer raised both on 2026-12-26 ("Yes, raise
        // them"): the stream from 461,322,240 to 463,820,800 bytes and the
        // expansion from 461,265,166 to 463,761,134.
        archive_limits: Some(ReviewedArchiveLimits {
            max_stream_bytes: 463_820_800,
            entries: 73,
            expanded_bytes: 463_761_134,
        }),
        selected_files: vec![
            selection(
                "ffmpeg-n9.1-70-g8012bd6348-linux64-lgpl-9.1/LICENSE.txt",
                "LICENSE.txt",
                7_651,
                "da7eabb7bafdf7d3ae5e9f223aa5bdc1eece45ac569dc21b3b037520b4464768",
            )?,
            selection(
                "ffmpeg-n9.1-70-g8012bd6348-linux64-lgpl-9.1/bin/ffmpeg",
                "ffmpeg",
                146_788_016,
                "47fd1691505f7f876a1ce6f9f5a65b0b1bf9ea003aea579326ef3977209d7404",
            )?,
            selection(
                "ffmpeg-n9.1-70-g8012bd6348-linux64-lgpl-9.1/bin/ffprobe",
                "ffprobe",
                146_542_192,
                "dfebb2d8619730352f89c93718e11454c712dda858b83eee109a58f14cbf4f31",
            )?,
        ],
        archive_links: Vec::new(),
        runtime_copies: Vec::new(),
        licence: String::from("LGPL version 3 archive notice (publisher-labelled static build)"),
        notice_url: String::from("https://github.com/FFmpeg/FFmpeg/blob/n9.1/COPYING.LGPLv3"),
        source_code_url: String::from(
            "https://github.com/FFmpeg-Builds/FFmpeg-Builds/tree/f9657781b2b015692f7de1cbb54cb5a8301eb323",
        ),
        trust_limit: String::from(
            "Third-party static build: the archive LGPLv3 notice and hosted F01 media operations were checked; a complete compiled-component source/licence inventory and legal clearance are not claimed.",
        ),
        files: vec![
            file(
                "LICENSE.txt",
                7_651,
                "da7eabb7bafdf7d3ae5e9f223aa5bdc1eece45ac569dc21b3b037520b4464768",
                false,
            )?,
            file(
                "ffmpeg",
                146_788_016,
                "47fd1691505f7f876a1ce6f9f5a65b0b1bf9ea003aea579326ef3977209d7404",
                true,
            )?,
            file(
                "ffprobe",
                146_542_192,
                "dfebb2d8619730352f89c93718e11454c712dda858b83eee109a58f14cbf4f31",
                true,
            )?,
        ],
    })
}

/// The reviewed regular files selected from the whisper.cpp v1.9.5 Ubuntu x64
/// archive: name, bytes, SHA-256 and whether it is executable.
///
/// Since v1.9.3 upstream publishes a release's binaries only under the build
/// release of the same commit, and the v1.9.5 release names it: `b5454`, built
/// from `d1be6fde11ac` (the tag's commit) by upstream's release workflow with
/// `WHISPER_BUILD_IS_DEV=OFF`. The sizes and digests were read from the archive
/// on a hosted runner (`tools/p06_archive_inventory.py`).
///
/// The first six are the CLI, its libraries and notice; the alias table in
/// [`whisper_artifact`] refers to them by position. The rest are ggml's
/// optimised CPU backends, which it selects at load time for the host CPU;
/// without them only the generic `libggml-cpu-x64.so` could load, about 11x
/// slower on hosted runners (issue #153).
const WHISPER_FILES: [(&str, u64, &str, bool); 19] = [
    (
        "LICENSE",
        1_078,
        "94f29bbed6a22c35b992c5c6ebf0e7c92f13b836b90f36f461c9cf2f0f1d010d",
        false,
    ),
    (
        "whisper-cli",
        976_312,
        "110a858e128d1fbc5a75899b42a1de8a7a4c10856bfe45dad1adc278f6459d14",
        true,
    ),
    (
        "libggml.so.0.26.0",
        55_184,
        "25406a47ddc7a6b45adb4995ad5efbc6a7ef6efbc43e64a506d978d11dd6fec8",
        false,
    ),
    (
        "libggml-base.so.0.26.0",
        931_232,
        "8cd57970d5ba71529442758c0b42cb820ed319e03be0691aead74ef298d3f51f",
        false,
    ),
    (
        "libggml-cpu-x64.so",
        942_168,
        "c19a80e868a34bdb197e2901c8f785a77640d6e56055134514b5fa2807171af5",
        false,
    ),
    (
        "libwhisper.so.1.9.5",
        615_800,
        "1517f17d5188f7ef70cbb66a2b8ce258c510d20c25018d18e2801351de13cd55",
        false,
    ),
    (
        "libggml-cpu-alderlake.so",
        1_280_320,
        "d33aa9c10d716534dff77655da446f09516ee4583b695e8cc1aa447e57848dac",
        false,
    ),
    (
        "libggml-cpu-cannonlake.so",
        1_362_352,
        "0cb6e59a34c9798a512398e820942ee18ce99c1e0b308ec593e78655759eaafe",
        false,
    ),
    (
        "libggml-cpu-cascadelake.so",
        1_374_344,
        "a0286798b10092eabaf5f81ce9ae664aa78d3c609ed2138fa8a7ca22da73ef7d",
        false,
    ),
    (
        "libggml-cpu-cooperlake.so",
        1_374_344,
        "4169f4b9c975e46ddc386b695f64fb3a38a3dacd40bbb15465a2a5dbcabb9a1f",
        false,
    ),
    (
        "libggml-cpu-haswell.so",
        1_284_416,
        "a63377026e388671d7925e729fced52d9dd85d1bca780dce97bc2c74817053d4",
        false,
    ),
    (
        "libggml-cpu-icelake.so",
        1_374_344,
        "3f28f5a44dd3640cf179d4f678ea9bdacc536ad69b6b5fb5efd155b6b91c49c8",
        false,
    ),
    (
        "libggml-cpu-ivybridge.so",
        1_213_104,
        "8b22efecdde26d41d3d864f2d5f6e29c31e0951d6453465d1f4fbda50b9eaa4b",
        false,
    ),
    (
        "libggml-cpu-piledriver.so",
        1_209_008,
        "e04b72d641d4ae129c05a2ca167dae4843eb0ecae5d40a31a5d98ae480641b11",
        false,
    ),
    (
        "libggml-cpu-sandybridge.so",
        1_217_200,
        "806218b034614ad31dbe4fbae48bcc0282c966bbe9f0085380d1c49b6b0f7d0b",
        false,
    ),
    (
        "libggml-cpu-sapphirerapids.so",
        1_636_576,
        "d190abfe2ad900b24da89c883f633dc621f69ba12b2f5664659826374c1f4cfb",
        false,
    ),
    (
        "libggml-cpu-skylakex.so",
        1_362_352,
        "66d8e2a22ef39225eb2d80e3a1dd9c8a7dd2be41966760c27f22e79623611dd5",
        false,
    ),
    (
        "libggml-cpu-sse42.so",
        950_184,
        "58e6f62fa6bc2732c5a8b6323377ae62ba6cc1ebad9dfd298b6548819bd94375",
        false,
    ),
    (
        "libggml-cpu-zen4.so",
        1_374_344,
        "42bb25dff93816eb12327a1b82c04ae436dd17eebf30da556143ec9acffd9582",
        false,
    ),
];

fn whisper_artifact() -> Result<AcceptedManagedArtifact, ManagedCatalogueError> {
    let integrity = integrity(
        10_364_195,
        "a72becf15d7917f990f6313867a52638b82b7f9ef237fb0c980dac56a135781c",
    )?;
    validate_source(WHISPER_URL, PublisherOrigin::GitHubRelease, integrity)?;
    let base_files = WHISPER_FILES;
    let mut files = base_files
        .into_iter()
        .map(|(name, bytes, sha256, executable)| file(name, bytes, sha256, executable))
        .collect::<Result<Vec<_>, _>>()?;
    for (name, source) in [
        ("libggml.so.0", 2_usize),
        ("libggml.so", 2),
        ("libggml-base.so.0", 3),
        ("libggml-base.so", 3),
        ("libwhisper.so.1", 5),
        ("libwhisper.so", 5),
    ] {
        let source_integrity = files[source].integrity;
        files.push(ReviewedManagedFile {
            name: String::from(name),
            integrity: source_integrity,
            executable: false,
        });
    }
    Ok(AcceptedManagedArtifact {
        component: ManagedComponent::WhisperCli,
        version: String::from("whisper.cpp-v1.9.5-ubuntu-x64"),
        publisher: String::from("ggml-org whisper.cpp"),
        source_url: String::from(WHISPER_URL),
        integrity,
        format: ManagedArtifactFormat::TarGz,
        archive_limits: Some(ReviewedArchiveLimits {
            max_stream_bytes: 30_000_000,
            entries: 47,
            expanded_bytes: 28_128_870,
        }),
        selected_files: base_files
            .into_iter()
            .map(|(name, bytes, sha256, _)| {
                selection(
                    &format!("whisper-bin-ubuntu-x64/{name}"),
                    name,
                    bytes,
                    sha256,
                )
            })
            .collect::<Result<Vec<_>, _>>()?,
        archive_links: whisper_archive_links(),
        runtime_copies: whisper_runtime_copies(),
        licence: String::from("MIT"),
        notice_url: String::from("https://github.com/ggml-org/whisper.cpp/blob/v1.9.5/LICENSE"),
        source_code_url: String::from("https://github.com/ggml-org/whisper.cpp/tree/v1.9.5"),
        trust_limit: String::from(
            "Hosted Ubuntu 24.04 x86-64 tone-audio model-backed inference passed; real-speech accuracy, arbitrary Ubuntu hosts and the production installer remain unqualified.",
        ),
        files,
    })
}

/// `FFmpeg` and `FFprobe` for Windows x86-64: the LGPL zip of the release the
/// Ubuntu pin comes from, the same source commit and banner. The archive's
/// digest is GitHub's release metadata; its 48 entries, expanded size and the
/// three selected files were read on a hosted runner (`P06 Windows candidate
/// smoke`, run 53012231892, for the 2026-12-31 build), which also shows the
/// two programs importing only the universal C runtime and system DLLs, and
/// the zip using only what the managed zip reader accepts (stored and deflate
/// entries, no comments, no zip64).
fn windows_ffmpeg_artifact() -> Result<AcceptedManagedArtifact, ManagedCatalogueError> {
    let integrity = integrity(
        178_862_981,
        "77988d8ca79e8b082519000915e348938d7669e4d1e9f64abfc0d8ee4e02ee93",
    )?;
    validate_source(
        WINDOWS_FFMPEG_URL,
        PublisherOrigin::GitHubRelease,
        integrity,
    )?;
    let root = "ffmpeg-n9.1-70-g8012bd6348-win64-lgpl-9.1";
    let pins = [
        (
            "LICENSE.txt",
            "LICENSE.txt",
            7_651,
            "da7eabb7bafdf7d3ae5e9f223aa5bdc1eece45ac569dc21b3b037520b4464768",
            false,
        ),
        (
            "bin/ffmpeg.exe",
            "ffmpeg.exe",
            138_911_232,
            "a691e643367859832e3e645ddd94c90f7357c0f315651471796edae006b454f6",
            true,
        ),
        (
            "bin/ffprobe.exe",
            "ffprobe.exe",
            138_696_704,
            "9b0555c446d01d2567e1883edbbf28d38ee23d7a25a983b112aebd21beedea61",
            true,
        ),
    ];
    Ok(AcceptedManagedArtifact {
        component: ManagedComponent::MediaTools,
        version: String::from("n9.1-70-g8012bd6348-20261231-win64"),
        publisher: String::from(FFMPEG_BUILDS_PUBLISHER),
        source_url: String::from(WINDOWS_FFMPEG_URL),
        integrity,
        format: ManagedArtifactFormat::Zip,
        // The measured expansion of the 2026-12-31 zip (run 53012231892). The
        // maintainer raised the limit on 2026-12-26 ("Yes, raise them") from
        // 430,570,497 to 432,110,593 bytes.
        archive_limits: Some(ReviewedArchiveLimits {
            max_stream_bytes: 432_110_593,
            entries: 48,
            expanded_bytes: 432_110_593,
        }),
        selected_files: pins
            .iter()
            .map(|(path, name, bytes, sha256, _)| {
                selection(&format!("{root}/{path}"), name, *bytes, sha256)
            })
            .collect::<Result<Vec<_>, _>>()?,
        archive_links: Vec::new(),
        runtime_copies: Vec::new(),
        licence: String::from("LGPL version 3 archive notice (publisher-labelled static build)"),
        notice_url: String::from("https://github.com/FFmpeg/FFmpeg/blob/n9.1/COPYING.LGPLv3"),
        source_code_url: String::from(
            "https://github.com/FFmpeg-Builds/FFmpeg-Builds/tree/f9657781b2b015692f7de1cbb54cb5a8301eb323",
        ),
        trust_limit: String::from(
            "Third-party static build of the same source as the Ubuntu pin: the archive's LGPLv3 notice, its inventory and imports were read on a hosted Windows runner; a complete compiled-component source and licence inventory and legal clearance are not claimed.",
        ),
        files: pins
            .iter()
            .map(|(_, name, bytes, sha256, executable)| file(name, *bytes, sha256, *executable))
            .collect::<Result<Vec<_>, _>>()?,
    })
}

/// One archive of `VSift`'s engine release workflow, as its published
/// `.inventory.json` describes it (ADR 0032 decision D).
///
/// Every engine archive has the same shape: a gzip tar whose one root folder
/// is the archive stem `<engine>-<version>-<target>`, holding only regular
/// files. So one table per archive is the whole review, and a new engine (the
/// OCR runner, W5b) is one more table. The pins are copied from the
/// inventory, never from a local download: `entries` counts the root folder,
/// `expanded_bytes` the files, and `tar_stream_bytes` the whole tar stream
/// with its record padding, which is the reviewed stream cap.
struct EngineRelease {
    component: ManagedComponent,
    /// The managed version key: the upstream version, `VSift`'s revision and the target.
    version: &'static str,
    /// The release tag, `<engine>-v<version>`.
    tag: &'static str,
    /// The archive stem and its root folder.
    stem: &'static str,
    /// `<VSIFT_ENGINE_RELEASES>/<tag>/<stem>.tar.gz`, one of [`REVIEWED_ROUTES`].
    url: &'static str,
    archive_bytes: u64,
    archive_sha256: &'static str,
    entries: usize,
    expanded_bytes: u64,
    tar_stream_bytes: u64,
    /// Path under the root, bytes, SHA-256, executable. The runtime name is
    /// the path's last part.
    files: &'static [(&'static str, u64, &'static str, bool)],
    licence: &'static str,
    notice_url: &'static str,
    trust_limit: &'static str,
}

/// whisper.cpp v1.9.5 for Windows x86-64, `VSift`'s build (decision D2):
/// static C runtime, AVX2, FMA and F16C, no `OpenMP`, one executable that
/// imports only system DLLs. P07 local ASR ran its speech clips on the
/// published archive before this pin (run 44733161663). Inventory SHA-256
/// `91b11f3b9cd354ce32526dcd3a5443979fc7955d359047433b294faa499b0f27`,
/// publish run 44299218614.
const WINDOWS_WHISPER: EngineRelease = EngineRelease {
    component: ManagedComponent::WhisperCli,
    version: "whisper.cpp-v1.9.5-vsift-r1-windows-x64",
    tag: "whisper-cli-windows-v1.9.5-r1",
    stem: "whisper-cli-windows-1.9.5-r1-windows-x64",
    url: WINDOWS_WHISPER_URL,
    archive_bytes: 860_865,
    archive_sha256: "1b52871d69438a6d3c612bd020f865540d0021ab58aefcf1dd7c395e78d4501f",
    entries: 3,
    expanded_bytes: 2_148_427,
    tar_stream_bytes: 2_160_640,
    files: &[
        (
            "LICENSE",
            1_099,
            "bcd8ec749126d45cb06737d0690295d73df4b6e7e194205bcf91190368f27285",
            false,
        ),
        (
            "whisper-cli.exe",
            2_147_328,
            "5e69216878a5f0ea533e067146d3bbd85183b0eb6198ab40dd89d57dc55454ec",
            true,
        ),
    ],
    licence: "MIT",
    notice_url: "https://github.com/ggml-org/whisper.cpp/blob/v1.9.5/LICENSE",
    trust_limit: "VSift's own build of whisper.cpp v1.9.5 (static runtime, no OpenMP), built twice and compared byte for byte, attested, and checked by P07 on hosted Windows. It needs a CPU with AVX2, FMA and F16C (L-216); arbitrary Windows hosts remain unqualified.",
};

/// whisper.cpp v1.9.5 for macOS arm64, `VSift`'s build: static, with
/// Accelerate and Metal (its shaders embedded), one executable that links
/// only system libraries. `VSift` runs it with `-ng`, so recognition stays on
/// the CPU whether or not the Mac has Metal. Inventory SHA-256
/// `c8938490876857da881829c1992abaad483bafc9bec5c229747dd8c3304e367b`,
/// publish run 44303732626.
const MACOS_WHISPER: EngineRelease = EngineRelease {
    component: ManagedComponent::WhisperCli,
    version: "whisper.cpp-v1.9.5-vsift-r1-macos-arm64",
    tag: "whisper-cli-macos-v1.9.5-r1",
    stem: "whisper-cli-macos-1.9.5-r1-macos-arm64",
    url: MACOS_WHISPER_URL,
    archive_bytes: 2_093_165,
    archive_sha256: "999cc618b47f28b88f182a693947b23da7c705a01b3c0cc8e7880ac1b8ca8367",
    entries: 3,
    expanded_bytes: 8_025_022,
    tar_stream_bytes: 8_028_160,
    files: &[
        (
            "LICENSE",
            1_078,
            "94f29bbed6a22c35b992c5c6ebf0e7c92f13b836b90f36f461c9cf2f0f1d010d",
            false,
        ),
        (
            "whisper-cli",
            8_023_944,
            "39abe0df7b80c16e20b6ea722fcb32500730e004c90fb7458c49ac92dc164601",
            true,
        ),
    ],
    licence: "MIT",
    notice_url: "https://github.com/ggml-org/whisper.cpp/blob/v1.9.5/LICENSE",
    trust_limit: "VSift's own build of whisper.cpp v1.9.5, built twice and compared byte for byte and attested; recognition runs on the CPU (-ng). Checked on hosted macOS arm64 runners only; other Macs remain unqualified.",
};

/// `FFmpeg` and `FFprobe` for macOS arm64, `VSift`'s LGPL static build of the
/// same upstream commit as the other pins (`8012bd6348`, decision D1), with
/// `VideoToolbox`, `AudioToolbox` and zlib only. Its corresponding source is
/// published in the same release. Inventory SHA-256
/// `99fab9a8a37935a3898889a70e7de9497650fbf1e33b5dd8edbd218ebc3e86bc`,
/// publish run 53055945760.
const MACOS_FFMPEG: EngineRelease = EngineRelease {
    component: ManagedComponent::MediaTools,
    version: "n9.1-70-g8012bd6348-vsift-r1-macos-arm64",
    tag: "ffmpeg-macos-v9.1.0.70-r1",
    stem: "ffmpeg-macos-9.1.0.70-r1-macos-arm64",
    url: MACOS_FFMPEG_URL,
    archive_bytes: 20_916_701,
    archive_sha256: "7458de971efae6b4cbeef12876b45723bcf36e9cfc70908d4921c0abefef61f8",
    entries: 6,
    expanded_bytes: 44_131_957,
    tar_stream_bytes: 44_144_640,
    files: &[
        (
            "COPYING.LGPLv2.1",
            26_517,
            "246041b6ecf9bc32d718a62c57877c78b5eb397b6467e74ed7ae2626ab189c30",
            false,
        ),
        (
            "LICENSE.md",
            4_352,
            "e6dc72d5665a1ebd6dcc841de59278dad4ca77ecc47b03f1064a55c3e9ea8bb8",
            false,
        ),
        (
            "bin/ffmpeg",
            22_154_760,
            "237f4f5e9fca45a7aba9d06ee9e321b7e47d2d464855776a415a45757d94696d",
            true,
        ),
        (
            "bin/ffprobe",
            21_946_328,
            "a097bf7750af5b182211d55bb784bcc789e3ef986270a5b828df4da8e2a9c394",
            true,
        ),
    ],
    licence: "LGPL-2.1-or-later (configured without GPL or nonfree parts)",
    notice_url: "https://github.com/FFmpeg/FFmpeg/blob/8012bd6348d71fba31006a7eb94d8d9c3b877be2/COPYING.LGPLv2.1",
    trust_limit: "VSift's own static build, built twice and compared byte for byte and attested, with its corresponding source in the same release. It has no dav1d, so AV1 has no software decoder (L-216). Checked on hosted macOS arm64 runners only; legal clearance is not claimed.",
};

/// The OCR runner for Ubuntu 24.04 x86-64 (ADR 0030, ADR 0032): `VSift`'s runner, ONNX
/// Runtime 1.31.0 (from Microsoft's `NuGet` package, H9), the two `PP-OCRv5` models
/// and every licence file, one archive. The files install flat beside the
/// runner, which finds them there (`Layout::beside`). Inventory SHA-256
/// `e60ee443eed6a5b9ae271fdb0c0eb508303f8ec4fa79d4b10b82a09c2b0288e3`,
/// publish run 51518608455.
const LINUX_OCR: EngineRelease = EngineRelease {
    component: ManagedComponent::OcrRunner,
    version: "ocr-runner-0.2.0-r1-linux-x64",
    tag: "ocr-runner-v0.2.0-r1",
    stem: "ocr-runner-0.2.0-r1-linux-x64",
    url: OCR_LINUX_URL,
    archive_bytes: 23_306_148,
    archive_sha256: "f045e7cf297c286813206ce0da858e0c008244e24c7da7fb1de9c327303bb1c8",
    entries: 13,
    expanded_bytes: 43_133_514,
    tar_stream_bytes: 43_151_360,
    files: &[
        (
            "LICENSES/models-NOTICE.txt",
            489,
            "8d8a53d6cbc9f5f81084f71127c3f6b399d37e7945543ef260301bb52f551745",
            false,
        ),
        (
            "LICENSES/onnxruntime-LICENSE",
            1_094,
            "c250d6278f0b47a6439fb7592b08b58a55eb9f535aa49a1db63211c3f982b674",
            false,
        ),
        (
            "LICENSES/onnxruntime-ThirdPartyNotices.txt",
            344_457,
            "c53a76501ef60db6f865f20599f220761201ac4057683acefdab37d861b86622",
            false,
        ),
        (
            "LICENSES/vsift-ocr-runner-LICENSE-APACHE",
            11_349,
            "00527a09828e8be699061d136072a9069b3d7195c322e638429201bc371958d1",
            false,
        ),
        (
            "LICENSES/vsift-ocr-runner-LICENSE-MIT",
            1_076,
            "e99e3e22f819c1e93603b993a69395256324f33163ece870b21b0367c5a68648",
            false,
        ),
        (
            "models/ch_PP-OCRv5_det_mobile.onnx",
            4_819_576,
            "4d97c44a20d30a81aad087d6a396b08f786c4635742afc391f6621f5c6ae78ae",
            false,
        ),
        (
            "models/latin_PP-OCRv5_rec_mobile.onnx",
            7_904_513,
            "b20bd37c168a570f583afbc8cd7925603890efbcdc000a59e22c269d160b5f5a",
            false,
        ),
        (
            "onnxruntime/libonnxruntime.so.1.31.0",
            29_345_384,
            "469849977cb60744ea160927e1a3a0643fd4c55c0aff743251c6d293402e334e",
            false,
        ),
        (
            "vsift-ocr-runner",
            705_576,
            "a6a56b4a5f5ed59558a83c116accdb2829e0a0c8d5a335cc6251acd180710e7f",
            true,
        ),
    ],
    licence: "Runner MIT OR Apache-2.0; ONNX Runtime MIT; models Apache-2.0",
    notice_url: "https://github.com/smormah/vsift/blob/ocr-runner-v0.2.0-r1/LICENSE-MIT",
    trust_limit: "VSift's own build of the OCR runner with Microsoft's ONNX Runtime 1.31.0 and the two PP-OCRv5 models (Apache-2.0, as converted by RapidOCR), built twice and compared byte for byte and attested. The runner reads untrusted pixels and runs only under VSift's supervisor. Checked on hosted Ubuntu 24.04 x86-64 runners only (parity against the reference pipeline on synthetic screens; real recordings agree with it less closely, L-204).",
};

/// The OCR runner for Windows x86-64 (ADR 0030, ADR 0032): `VSift`'s runner, ONNX
/// Runtime 1.31.0 (from Microsoft's `NuGet` package, H9), the two `PP-OCRv5` models
/// and every licence file, one archive. The files install flat beside the
/// runner, which finds them there (`Layout::beside`). Inventory SHA-256
/// `f720f5ddc01499ba90a94c6b9418e4f42ee926abe7384af6fa33ed44c9d1c29f`,
/// publish run 51518608455.
const WINDOWS_OCR: EngineRelease = EngineRelease {
    component: ManagedComponent::OcrRunner,
    version: "ocr-runner-0.2.0-r1-windows-x64",
    tag: "ocr-runner-v0.2.0-r1",
    stem: "ocr-runner-0.2.0-r1-windows-x64",
    url: OCR_WINDOWS_URL,
    archive_bytes: 18_472_152,
    archive_sha256: "d4f4cdeceb9f382a6fc9029b4523e567d23e97531b7bafce31673ffc97969a7c",
    entries: 13,
    expanded_bytes: 30_997_234,
    tar_stream_bytes: 31_016_960,
    files: &[
        (
            "LICENSES/models-NOTICE.txt",
            489,
            "8d8a53d6cbc9f5f81084f71127c3f6b399d37e7945543ef260301bb52f551745",
            false,
        ),
        (
            "LICENSES/onnxruntime-LICENSE",
            1_094,
            "c250d6278f0b47a6439fb7592b08b58a55eb9f535aa49a1db63211c3f982b674",
            false,
        ),
        (
            "LICENSES/onnxruntime-ThirdPartyNotices.txt",
            344_457,
            "c53a76501ef60db6f865f20599f220761201ac4057683acefdab37d861b86622",
            false,
        ),
        (
            "LICENSES/vsift-ocr-runner-LICENSE-APACHE",
            11_349,
            "00527a09828e8be699061d136072a9069b3d7195c322e638429201bc371958d1",
            false,
        ),
        (
            "LICENSES/vsift-ocr-runner-LICENSE-MIT",
            1_076,
            "e99e3e22f819c1e93603b993a69395256324f33163ece870b21b0367c5a68648",
            false,
        ),
        (
            "models/ch_PP-OCRv5_det_mobile.onnx",
            4_819_576,
            "4d97c44a20d30a81aad087d6a396b08f786c4635742afc391f6621f5c6ae78ae",
            false,
        ),
        (
            "models/latin_PP-OCRv5_rec_mobile.onnx",
            7_904_513,
            "b20bd37c168a570f583afbc8cd7925603890efbcdc000a59e22c269d160b5f5a",
            false,
        ),
        (
            "onnxruntime/onnxruntime.dll",
            17_253_176,
            "0c42dc4e278f0968fdf9ebf1b1e54a74c657a9942e70803e453c91993451cf4c",
            false,
        ),
        (
            "vsift-ocr-runner.exe",
            661_504,
            "386c1b2cac00f738edeaacc2b69d5bf43b70efa0de75f7cdd14ef3393e2c0ba9",
            true,
        ),
    ],
    licence: "Runner MIT OR Apache-2.0; ONNX Runtime MIT; models Apache-2.0",
    notice_url: "https://github.com/smormah/vsift/blob/ocr-runner-v0.2.0-r1/LICENSE-MIT",
    trust_limit: "VSift's own build of the OCR runner with Microsoft's ONNX Runtime 1.31.0 and the two PP-OCRv5 models (Apache-2.0, as converted by RapidOCR), built twice and compared byte for byte and attested. The runner reads untrusted pixels and runs only under VSift's supervisor. Checked on hosted Windows runners only (parity against the reference pipeline on synthetic screens; real recordings agree with it less closely, L-204).",
};

/// The OCR runner for macOS arm64 (ADR 0030, ADR 0032): `VSift`'s runner, ONNX
/// Runtime 1.31.0 (from Microsoft's `NuGet` package, H9), the two `PP-OCRv5` models
/// and every licence file, one archive. The files install flat beside the
/// runner, which finds them there (`Layout::beside`). Inventory SHA-256
/// `09d87e6ba03d170df84da56bedd34e6385b041ea9dbbededd653bad33767d949`,
/// publish run 51518608455.
const MACOS_OCR: EngineRelease = EngineRelease {
    component: ManagedComponent::OcrRunner,
    version: "ocr-runner-0.2.0-r1-macos-arm64",
    tag: "ocr-runner-v0.2.0-r1",
    stem: "ocr-runner-0.2.0-r1-macos-arm64",
    url: OCR_MACOS_URL,
    archive_bytes: 24_692_095,
    archive_sha256: "eb36efae8691df0fb78e8a75cdf0062ee23bc88afd0166af324a74885ced7b52",
    entries: 13,
    expanded_bytes: 58_578_042,
    tar_stream_bytes: 58_593_280,
    files: &[
        (
            "LICENSES/models-NOTICE.txt",
            489,
            "8d8a53d6cbc9f5f81084f71127c3f6b399d37e7945543ef260301bb52f551745",
            false,
        ),
        (
            "LICENSES/onnxruntime-LICENSE",
            1_094,
            "c250d6278f0b47a6439fb7592b08b58a55eb9f535aa49a1db63211c3f982b674",
            false,
        ),
        (
            "LICENSES/onnxruntime-ThirdPartyNotices.txt",
            344_457,
            "c53a76501ef60db6f865f20599f220761201ac4057683acefdab37d861b86622",
            false,
        ),
        (
            "LICENSES/vsift-ocr-runner-LICENSE-APACHE",
            11_349,
            "00527a09828e8be699061d136072a9069b3d7195c322e638429201bc371958d1",
            false,
        ),
        (
            "LICENSES/vsift-ocr-runner-LICENSE-MIT",
            1_076,
            "e99e3e22f819c1e93603b993a69395256324f33163ece870b21b0367c5a68648",
            false,
        ),
        (
            "models/ch_PP-OCRv5_det_mobile.onnx",
            4_819_576,
            "4d97c44a20d30a81aad087d6a396b08f786c4635742afc391f6621f5c6ae78ae",
            false,
        ),
        (
            "models/latin_PP-OCRv5_rec_mobile.onnx",
            7_904_513,
            "b20bd37c168a570f583afbc8cd7925603890efbcdc000a59e22c269d160b5f5a",
            false,
        ),
        (
            "onnxruntime/libonnxruntime.1.31.0.dylib",
            44_830_288,
            "83973572676032b4ba9418afed0b51f45599d35bb4e4628ca8ae1954c8362e31",
            false,
        ),
        (
            "vsift-ocr-runner",
            665_200,
            "afdd8decabd70d4d7f2357e52eb78c0c89f31b671607b9d5127c6bd1ab96a517",
            true,
        ),
    ],
    licence: "Runner MIT OR Apache-2.0; ONNX Runtime MIT; models Apache-2.0",
    notice_url: "https://github.com/smormah/vsift/blob/ocr-runner-v0.2.0-r1/LICENSE-MIT",
    trust_limit: "VSift's own build of the OCR runner with ONNX Runtime 1.31.0 from Microsoft's NuGet package and the two PP-OCRv5 models (Apache-2.0, as converted by RapidOCR), built twice and compared byte for byte and attested. The runner reads untrusted pixels and runs only under VSift's supervisor. Checked on hosted macOS arm64 runners only (parity against the reference pipeline on synthetic screens; real recordings agree with it less closely, L-204).",
};

/// One sherpa-onnx v1.13.8 prebuilt shared archive (ADR 0031, ADR 0032): the
/// publisher's own `.tar.bz2` of a target, from which the managed install
/// takes two files, the diarization tool and ONNX Runtime, and installs them
/// flat beside each other (the loader finds the library there on every system).
///
/// The pins come from the `flat-folder` job of `P16 speakers evaluation` (run
/// 39621390749, `docs/planning/speaker-labels-evaluation.md` section 10.1),
/// which listed every archive member and ran the tool from such a folder;
/// the archive's size and SHA-256 are GitHub's release-asset digest, the only
/// one the publisher has (L-217). `entries` is the most the archive may hold
/// (its members and the folders they sit in), `expanded_bytes` their sizes, and
/// `tar_stream_bytes` the cap on the decompressed tar stream (the members'
/// records and padding with a small margin). The hosted `P13 managed smoke`
/// jobs read all three from the archive itself and print them.
struct SherpaRelease {
    /// The managed version key: the publisher's version and the target.
    version: &'static str,
    url: &'static str,
    archive_bytes: u64,
    archive_sha256: &'static str,
    /// The archive's one root folder.
    root: &'static str,
    entries: usize,
    expanded_bytes: u64,
    tar_stream_bytes: u64,
    /// Path under the root, bytes, SHA-256, of the diarization tool; the
    /// installed name is the path's last part.
    tool: (&'static str, u64, &'static str),
    /// The same for ONNX Runtime's library, which the tool names and loads
    /// from beside itself.
    runtime: (&'static str, u64, &'static str),
}

const LINUX_SHERPA: SherpaRelease = SherpaRelease {
    version: "sherpa-onnx-1.13.8-linux-x64",
    url: SHERPA_LINUX_URL,
    archive_bytes: 28_156_791,
    archive_sha256: "c0bdb7907d3a74bba1d55d22bf4d9fa75586cf1530614ebe88a27b9118e015c4",
    root: "sherpa-onnx-v1.13.8-linux-x64-shared",
    entries: 50,
    expanded_bytes: 86_050_728,
    tar_stream_bytes: 86_400_000,
    tool: (
        "bin/sherpa-onnx-offline-speaker-diarization",
        497_136,
        "fbb2a4d5db13cac4824f3a70e5a5d8f6f7765e39fa5aadbaed53885426a3ede1",
    ),
    runtime: (
        "lib/libonnxruntime.so",
        27_026_609,
        "4b3607aebd1784b26b6f9b20e4bd974c7ab8287043e4d095cb7d2cb40b5e566e",
    ),
};

const WINDOWS_SHERPA: SherpaRelease = SherpaRelease {
    version: "sherpa-onnx-1.13.8-windows-x64",
    url: SHERPA_WINDOWS_URL,
    archive_bytes: 24_805_859,
    archive_sha256: "6dffdc715a4465b989446a6105265d2cb345e7101591a17d35534b6758f6e8df",
    root: "sherpa-onnx-v1.13.8-win-x64-shared-MT-Release",
    entries: 38,
    expanded_bytes: 67_766_399,
    tar_stream_bytes: 68_100_000,
    tool: (
        "bin/sherpa-onnx-offline-speaker-diarization.exe",
        651_264,
        "053eb31b597d5b257759eaf4088948a0bb5988943ce518365c6558485feba72e",
    ),
    runtime: (
        "bin/onnxruntime.dll",
        17_799_168,
        "7f66f939a881baf4f46a2216496798edf4a1429878b646d12674aa62f27d8a25",
    ),
};

const MACOS_SHERPA: SherpaRelease = SherpaRelease {
    version: "sherpa-onnx-1.13.8-macos-arm64",
    url: SHERPA_MACOS_URL,
    archive_bytes: 20_314_448,
    archive_sha256: "b10e5c7e2c30ea03de9c442655d14860d9edc475c6251d58a8f5f06e913a1d56",
    root: "sherpa-onnx-v1.13.8-osx-arm64-shared",
    entries: 42,
    expanded_bytes: 66_830_207,
    tar_stream_bytes: 67_200_000,
    tool: (
        "bin/sherpa-onnx-offline-speaker-diarization",
        405_440,
        "e1170a93308867d8e343ac22a00b46b1d8e786c763c32a17caff07cf934ff66f",
    ),
    runtime: (
        "lib/libonnxruntime.dylib",
        28_775_120,
        "3567d114f7299d559993e536d605a6f46d7bc9d2542004accc80ee9bf5457f0b",
    ),
};

/// The publisher record of sherpa-onnx's own releases: the engine archives
/// and the `TitaNet` model. One record, one repository (`k2-fsa/sherpa-onnx`).
const SHERPA_PUBLISHER: &str = "k2-fsa sherpa-onnx";

/// The `speakers` group's tool: the two files of sherpa-onnx's archive.
fn sherpa_artifact(
    release: &SherpaRelease,
) -> Result<AcceptedManagedArtifact, ManagedCatalogueError> {
    let integrity = integrity(release.archive_bytes, release.archive_sha256)?;
    validate_source(release.url, PublisherOrigin::GitHubRelease, integrity)?;
    let runtime_name = |path: &'static str| path.rsplit('/').next().unwrap_or(path);
    let members = [(release.tool, true), (release.runtime, false)];
    Ok(AcceptedManagedArtifact {
        component: ManagedComponent::SpeakerDiarizer,
        version: String::from(release.version),
        publisher: String::from(SHERPA_PUBLISHER),
        source_url: String::from(release.url),
        integrity,
        format: ManagedArtifactFormat::TarBz2,
        archive_limits: Some(ReviewedArchiveLimits {
            max_stream_bytes: release.tar_stream_bytes,
            entries: release.entries,
            expanded_bytes: release.expanded_bytes,
        }),
        selected_files: members
            .iter()
            .map(|((path, bytes, sha256), _)| {
                selection(
                    &format!("{}/{path}", release.root),
                    runtime_name(path),
                    *bytes,
                    sha256,
                )
            })
            .collect::<Result<Vec<_>, _>>()?,
        archive_links: Vec::new(),
        runtime_copies: Vec::new(),
        licence: String::from(
            "Apache-2.0 (sherpa-onnx); MIT (the ONNX Runtime library its archive bundles)",
        ),
        notice_url: String::from("https://github.com/k2-fsa/sherpa-onnx/blob/v1.13.8/LICENSE"),
        source_code_url: String::from("https://github.com/k2-fsa/sherpa-onnx/tree/v1.13.8"),
        trust_limit: String::from(
            "Publisher release archive with no publisher signature or checksum file: GitHub's asset digest is the only anchor (L-217). The archive holds no licence file, so none is installed beside the tool (L-226). Started once on a tone from a flat folder on hosted Ubuntu 24.04, Windows and macOS runners (P16 speakers evaluation run 39621390749); speech quality is ADR 0031's evaluation, not a claim about this archive.",
        ),
        files: members
            .iter()
            .map(|((path, bytes, sha256), executable)| {
                file(runtime_name(path), *bytes, sha256, *executable)
            })
            .collect::<Result<Vec<_>, _>>()?,
    })
}

/// The `speakers` group's segmentation model: pyannote 3.0, one raw file at a
/// pinned Hugging Face revision. The URL's file is `model.onnx`; it installs
/// under a name that says which model it is.
fn speaker_segmentation_artifact() -> Result<AcceptedManagedArtifact, ManagedCatalogueError> {
    let integrity = integrity(SPEAKER_SEGMENTATION_BYTES, SPEAKER_SEGMENTATION_SHA256)?;
    validate_source(
        SPEAKER_SEGMENTATION_URL,
        PublisherOrigin::HuggingFaceModel,
        integrity,
    )?;
    Ok(AcceptedManagedArtifact {
        component: ManagedComponent::SpeakerSegmentationModel,
        version: String::from("pyannote-segmentation-3.0-9403a690"),
        publisher: String::from("csukuangfj sherpa-onnx pyannote segmentation (Hugging Face)"),
        source_url: String::from(SPEAKER_SEGMENTATION_URL),
        integrity,
        format: ManagedArtifactFormat::RawFile,
        archive_limits: None,
        selected_files: Vec::new(),
        archive_links: Vec::new(),
        runtime_copies: Vec::new(),
        licence: String::from(
            "MIT (pyannote segmentation 3.0, Copyright (c) 2022 CNRS; ONNX export by the sherpa-onnx project)",
        ),
        notice_url: String::from(
            "https://huggingface.co/csukuangfj/sherpa-onnx-pyannote-segmentation-3-0/blob/9403a6902bb58e3d5ae8c7e77c3422de279db2e0/LICENSE",
        ),
        source_code_url: String::from(
            "https://huggingface.co/csukuangfj/sherpa-onnx-pyannote-segmentation-3-0/tree/9403a6902bb58e3d5ae8c7e77c3422de279db2e0",
        ),
        trust_limit: String::from(
            "Pinned file at one immutable Hugging Face revision, anchored by Hugging Face's own LFS SHA-256. It loaded in the diarization tool on hosted runners (P16 speakers evaluation run 39621390749); the repository carries the licence text but VSift installs none beside the model (L-226).",
        ),
        files: vec![file(
            "pyannote-segmentation-3.0.onnx",
            SPEAKER_SEGMENTATION_BYTES,
            SPEAKER_SEGMENTATION_SHA256,
            false,
        )?],
    })
}

/// The `speakers` group's embedding model: `NeMo` `TitaNet` small, one raw
/// file of sherpa-onnx's model release.
fn speaker_embedding_artifact() -> Result<AcceptedManagedArtifact, ManagedCatalogueError> {
    let integrity = integrity(SPEAKER_EMBEDDING_BYTES, SPEAKER_EMBEDDING_SHA256)?;
    validate_source(
        SPEAKER_EMBEDDING_URL,
        PublisherOrigin::GitHubRelease,
        integrity,
    )?;
    Ok(AcceptedManagedArtifact {
        component: ManagedComponent::SpeakerEmbeddingModel,
        version: String::from("nemo-en-titanet-small"),
        publisher: String::from(SHERPA_PUBLISHER),
        source_url: String::from(SPEAKER_EMBEDDING_URL),
        integrity,
        format: ManagedArtifactFormat::RawFile,
        archive_limits: None,
        selected_files: Vec::new(),
        archive_links: Vec::new(),
        runtime_copies: Vec::new(),
        licence: String::from(
            "Apache-2.0 (NeMo Toolkit) and CC-BY-4.0 (NVIDIA's TitaNet model card, which requires attribution)",
        ),
        notice_url: String::from(
            "https://github.com/k2-fsa/sherpa-onnx/releases/tag/speaker-recongition-models",
        ),
        source_code_url: String::from("https://github.com/k2-fsa/sherpa-onnx/tree/v1.13.8"),
        trust_limit: String::from(
            "Release asset anchored by the release's own checksum.txt (the release tag is a name the publisher can re-point; the pinned size and SHA-256 are what VSift trusts). The attribution TitaNet requires is the notice shown with the speakers group (ADR 0031); VSift installs no licence file beside the model (L-226).",
        ),
        files: vec![file(
            "nemo_en_titanet_small.onnx",
            SPEAKER_EMBEDDING_BYTES,
            SPEAKER_EMBEDDING_SHA256,
            false,
        )?],
    })
}

/// The accepted artifact of one engine release: every inventory file is
/// selected by its path under the root and installed flat by its last part.
fn engine_artifact(
    release: &EngineRelease,
) -> Result<AcceptedManagedArtifact, ManagedCatalogueError> {
    let integrity = integrity(release.archive_bytes, release.archive_sha256)?;
    validate_source(release.url, PublisherOrigin::GitHubRelease, integrity)?;
    let runtime_name = |path: &'static str| path.rsplit('/').next().unwrap_or(path);
    Ok(AcceptedManagedArtifact {
        component: release.component,
        version: String::from(release.version),
        publisher: String::from(VSIFT_ENGINE_PUBLISHER),
        source_url: String::from(release.url),
        integrity,
        format: ManagedArtifactFormat::TarGz,
        archive_limits: Some(ReviewedArchiveLimits {
            max_stream_bytes: release.tar_stream_bytes,
            entries: release.entries,
            expanded_bytes: release.expanded_bytes,
        }),
        selected_files: release
            .files
            .iter()
            .map(|(path, bytes, sha256, _)| {
                selection(
                    &format!("{}/{path}", release.stem),
                    runtime_name(path),
                    *bytes,
                    sha256,
                )
            })
            .collect::<Result<Vec<_>, _>>()?,
        archive_links: Vec::new(),
        runtime_copies: Vec::new(),
        licence: String::from(release.licence),
        notice_url: String::from(release.notice_url),
        source_code_url: format!(
            "https://github.com/smormah/vsift/releases/tag/{}",
            release.tag
        ),
        trust_limit: String::from(release.trust_limit),
        files: release
            .files
            .iter()
            .map(|(path, bytes, sha256, executable)| {
                file(runtime_name(path), *bytes, sha256, *executable)
            })
            .collect::<Result<Vec<_>, _>>()?,
    })
}

fn whisper_archive_links() -> Vec<ReviewedArchiveLink> {
    [
        ("libwhisper.so", "libwhisper.so.1"),
        ("libwhisper.so.1", "libwhisper.so.1.9.5"),
        ("libparakeet.so", "libparakeet.so.1"),
        ("libparakeet.so.1", "libparakeet.so.1.9.5"),
        ("libggml.so", "libggml.so.0"),
        ("libggml.so.0", "libggml.so.0.26.0"),
        ("libggml-base.so", "libggml-base.so.0"),
        ("libggml-base.so.0", "libggml-base.so.0.26.0"),
    ]
    .into_iter()
    .map(|(name, target)| ReviewedArchiveLink {
        archive_path: format!("whisper-bin-ubuntu-x64/{name}"),
        target: String::from(target),
    })
    .collect()
}

fn whisper_runtime_copies() -> Vec<ReviewedRuntimeCopy> {
    [
        ("libggml.so.0", "libggml.so.0.26.0"),
        ("libggml.so", "libggml.so.0.26.0"),
        ("libggml-base.so.0", "libggml-base.so.0.26.0"),
        ("libggml-base.so", "libggml-base.so.0.26.0"),
        ("libwhisper.so.1", "libwhisper.so.1.9.5"),
        ("libwhisper.so", "libwhisper.so.1.9.5"),
    ]
    .into_iter()
    .map(|(name, source_selected)| ReviewedRuntimeCopy {
        name: String::from(name),
        source_selected: String::from(source_selected),
    })
    .collect()
}

fn model_artifact() -> Result<AcceptedManagedArtifact, ManagedCatalogueError> {
    let integrity = integrity(MODEL_BYTES, MODEL_SHA256)?;
    validate_source(MODEL_URL, PublisherOrigin::HuggingFaceModel, integrity)?;
    Ok(AcceptedManagedArtifact {
        component: ManagedComponent::WhisperModel,
        version: String::from("whisper-base-multilingual-80da2d8"),
        publisher: String::from("ggerganov whisper.cpp model repository"),
        source_url: String::from(MODEL_URL),
        integrity,
        format: ManagedArtifactFormat::RawFile,
        archive_limits: None,
        selected_files: Vec::new(),
        archive_links: Vec::new(),
        runtime_copies: Vec::new(),
        licence: String::from("MIT (repository model-card disclosure)"),
        notice_url: String::from(
            "https://huggingface.co/ggerganov/whisper.cpp/blob/80da2d8bfee42b0e836fc3a9890373e5defc00a6/README.md",
        ),
        source_code_url: String::from(
            "https://huggingface.co/ggerganov/whisper.cpp/tree/80da2d8bfee42b0e836fc3a9890373e5defc00a6",
        ),
        trust_limit: String::from(
            "Pinned model bytes passed hosted tone-audio inference; speech accuracy and model suitability remain P07 qualification work. The repository model card labels MIT.",
        ),
        files: vec![ReviewedManagedFile {
            name: String::from("ggml-base.bin"),
            integrity,
            executable: false,
        }],
    })
}

/// The reviewed profile the optional `speech_small` group installs (ADR 0017
/// and ADR 0032, notes of 2026-12-03): the full `small` model, the maintainer's
/// choice of 2026-12-03 on the hosted measurement, where it was the more
/// accurate of the two and, on x86, the faster. `small_q5_1` stays a reviewed
/// profile a user may register with `setup configure-model`.
const SPEECH_SMALL_PROFILE: ReviewedAsrModel = ReviewedAsrModel::Small;
/// The managed version key of the `speech_small` group's model: the profile
/// and the Hugging Face revision it is pinned at.
const SPEECH_SMALL_VERSION: &str = "whisper-small-multilingual-5359861";

/// The `speech_small` group's one artifact: the reviewed `small` model file
/// [`SPEECH_SMALL_PROFILE`] names, raw, at its pinned revision. The same on
/// every target: a model is data, which every reviewed whisper.cpp build reads.
fn speech_small_artifact() -> Result<AcceptedManagedArtifact, ManagedCatalogueError> {
    let model = reviewed_whisper_models()?
        .into_iter()
        .find(|model| model.profile == SPEECH_SMALL_PROFILE)
        .ok_or(ManagedCatalogueError::InvalidIntegrity)?;
    let revision_url = |kind: &str| {
        model
            .source_url
            .split_once("/resolve/")
            .and_then(|(repository, rest)| {
                rest.split_once('/')
                    .map(|(revision, _)| format!("{repository}/{kind}/{revision}"))
            })
            .ok_or(ManagedCatalogueError::InvalidPublisherSource)
    };
    Ok(AcceptedManagedArtifact {
        component: ManagedComponent::WhisperModelSmall,
        version: String::from(SPEECH_SMALL_VERSION),
        publisher: String::from("ggerganov whisper.cpp model repository"),
        source_url: String::from(model.source_url),
        integrity: model.integrity,
        format: ManagedArtifactFormat::RawFile,
        archive_limits: None,
        selected_files: Vec::new(),
        archive_links: Vec::new(),
        runtime_copies: Vec::new(),
        licence: String::from("MIT (repository model-card disclosure)"),
        notice_url: format!("{}/README.md", revision_url("blob")?),
        source_code_url: revision_url("tree")?,
        trust_limit: String::from(
            "Pinned model bytes; accuracy, speed and memory measured by the P07 qualification and the real-media campaign (ADR 0017, note of 2026-12-03). The repository model card labels MIT.",
        ),
        files: vec![ReviewedManagedFile {
            name: String::from(model.file_name),
            integrity: model.integrity,
            executable: false,
        }],
    })
}

/// One target's file of Deno 2.9.10's release: a zip that holds one executable.
/// The archive digest is GitHub's asset digest and the publisher's `.sha256sum`;
/// the entry's size and SHA-256 were read on a hosted runner of the target and
/// equal the publisher's digest of the executable
/// (`tools/online_video_component_review.py`, run 52020813476). Deno publishes no
/// signature beside the zip.
struct DenoRelease {
    /// The managed version key: the publisher's version and the target.
    version: &'static str,
    url: &'static str,
    zip_bytes: u64,
    zip_sha256: &'static str,
    /// The zip's one entry and the name it is installed under.
    executable: &'static str,
    executable_bytes: u64,
    executable_sha256: &'static str,
}

const LINUX_DENO: DenoRelease = DenoRelease {
    version: "deno-2.9.10-x86_64-linux-gnu",
    url: DENO_LINUX_URL,
    zip_bytes: 43_006_120,
    zip_sha256: "8ce63c0f2940d01c56d01c24669876398f2308ace98791f0648e882e09cb2b63",
    executable: "deno",
    executable_bytes: 99_100_152,
    executable_sha256: "33a65bff89cc744cdd766078f37b5076e0b1f3b1b3b0c18d1ef1c0025c0638c2",
};

const WINDOWS_DENO: DenoRelease = DenoRelease {
    version: "deno-2.9.10-x86_64-windows",
    url: DENO_WINDOWS_URL,
    zip_bytes: 44_231_544,
    zip_sha256: "a450f28de01bcad49005eb4a1963883e871c19a0a1f642292882e5d079f3482d",
    executable: "deno.exe",
    executable_bytes: 101_156_128,
    executable_sha256: "428008ea031e5de664a50d321e1f628bde45d6d40d333e861868b1af412340b2",
};

const MACOS_DENO: DenoRelease = DenoRelease {
    version: "deno-2.9.10-aarch64-macos",
    url: DENO_MACOS_URL,
    zip_bytes: 39_611_127,
    zip_sha256: "ca251cc3a3e5372d6e3e45fe897f618b85b810996d23397d5c07c2581e7d0b85",
    executable: "deno",
    executable_bytes: 83_946_992,
    executable_sha256: "90b73e204e819c4acdc3ee8be3cbff1730c42a64789dbd0914b6f92523d81c4d",
};

/// The managed Deno runtime: the one executable of the publisher's zip.
fn deno_artifact(release: &DenoRelease) -> Result<AcceptedManagedArtifact, ManagedCatalogueError> {
    let integrity = integrity(release.zip_bytes, release.zip_sha256)?;
    validate_source(release.url, PublisherOrigin::GitHubRelease, integrity)?;
    Ok(AcceptedManagedArtifact {
        component: ManagedComponent::JsRuntimeDeno,
        version: String::from(release.version),
        publisher: String::from("Deno Land deno"),
        source_url: String::from(release.url),
        integrity,
        format: ManagedArtifactFormat::Zip,
        archive_limits: Some(ReviewedArchiveLimits {
            max_stream_bytes: release.executable_bytes,
            entries: 1,
            expanded_bytes: release.executable_bytes,
        }),
        selected_files: vec![selection(
            release.executable,
            release.executable,
            release.executable_bytes,
            release.executable_sha256,
        )?],
        archive_links: Vec::new(),
        runtime_copies: Vec::new(),
        licence: String::from("MIT"),
        notice_url: String::from("https://github.com/denoland/deno/blob/v2.9.10/LICENSE.md"),
        source_code_url: String::from("https://github.com/denoland/deno/tree/v2.9.10"),
        trust_limit: String::from(
            "Publisher release zip with no publisher signature beside it: the pinned digests are the anchor, and the publisher's own .sha256sum files agree (hosted review). yt-dlp runs it with no file or network permission; it was started on hosted Ubuntu 24.04 x86-64, Windows x86-64 and macOS arm64 runners.",
        ),
        files: vec![file(
            release.executable,
            release.executable_bytes,
            release.executable_sha256,
            true,
        )?],
    })
}

/// One target's file of yt-dlp 2026.12.12's release: the publisher's one-file
/// executable (ADR 0028, amendment of 2026-12-27: why not the unpacked build). Its
/// SHA-256 is GitHub's asset digest and is listed in the release's
/// `SHA2-256SUMS`, whose signature the hosted review
/// (`tools/online_video_component_review.py`, run 52020813476) verified with the
/// key at the release tag, fingerprint `AC0CBBE6848D6A873464AF4E57CF65933B5A7581`.
struct YtDlpRelease {
    /// The managed version key: the publisher's version and the target.
    version: &'static str,
    url: &'static str,
    /// The name it is installed under.
    executable: &'static str,
    bytes: u64,
    sha256: &'static str,
}

const LINUX_YT_DLP: YtDlpRelease = YtDlpRelease {
    version: "yt-dlp-2026.12.12-linux-x86_64",
    url: YT_DLP_LINUX_URL,
    executable: "yt-dlp",
    bytes: 41_443_808,
    sha256: "57fb976d662123be366065e364f0f4a8924007c2988c7b1ca3b309201333cc7a",
};

const WINDOWS_YT_DLP: YtDlpRelease = YtDlpRelease {
    version: "yt-dlp-2026.12.12-windows-x86_64",
    url: YT_DLP_WINDOWS_URL,
    executable: "yt-dlp.exe",
    bytes: 23_676_803,
    sha256: "4ecf269cf8d492df9a1e5c8b52658a2b531bb18cb7739045229707fa3d8c76b6",
};

/// The publisher's file holds code for both kinds of Mac; `VSift` offers it on
/// Apple silicon only.
const MACOS_YT_DLP: YtDlpRelease = YtDlpRelease {
    version: "yt-dlp-2026.12.12-macos-arm64",
    url: YT_DLP_MACOS_URL,
    executable: "yt-dlp",
    bytes: 37_929_376,
    sha256: "1f5896e8d8f6a29c97ce1b9831923284cbe852d086a52b9d7286065e5bbed619",
};

/// The optional yt-dlp: the publisher's one-file executable of a target.
fn yt_dlp_artifact(
    release: &YtDlpRelease,
) -> Result<AcceptedManagedArtifact, ManagedCatalogueError> {
    let integrity = integrity(release.bytes, release.sha256)?;
    validate_source(release.url, PublisherOrigin::GitHubRelease, integrity)?;
    Ok(AcceptedManagedArtifact {
        component: ManagedComponent::YtDlp,
        version: String::from(release.version),
        publisher: String::from("yt-dlp"),
        source_url: String::from(release.url),
        integrity,
        format: ManagedArtifactFormat::RawFile,
        archive_limits: None,
        selected_files: Vec::new(),
        archive_links: Vec::new(),
        runtime_copies: Vec::new(),
        licence: String::from(
            "GPL-3.0-or-later (the PyInstaller executable is a combined work; yt-dlp's own source is under the Unlicense)",
        ),
        notice_url: String::from("https://github.com/yt-dlp/yt-dlp/blob/2026.12.12/README.md"),
        source_code_url: String::from("https://github.com/yt-dlp/yt-dlp/tree/2026.12.12"),
        trust_limit: String::from(
            "Publisher one-file build whose SHA-256 is in the release's GPG-signed SHA2-256SUMS (checked at review, not on this machine); it was started on hosted Ubuntu 24.04 x86-64, Windows x86-64 and macOS arm64 runners. Sites change: extraction is not qualified and can break between VSift releases. Downloading is subject to each site's terms.",
        ),
        files: vec![file(
            release.executable,
            release.bytes,
            release.sha256,
            true,
        )?],
    })
}

fn file(
    name: &str,
    bytes: u64,
    sha256: &str,
    executable: bool,
) -> Result<ReviewedManagedFile, ManagedCatalogueError> {
    Ok(ReviewedManagedFile {
        name: String::from(name),
        integrity: integrity(bytes, sha256)?,
        executable,
    })
}

fn selection(
    archive_path: &str,
    runtime_name: &str,
    bytes: u64,
    sha256: &str,
) -> Result<ReviewedArchiveSelection, ManagedCatalogueError> {
    Ok(ReviewedArchiveSelection {
        archive_path: String::from(archive_path),
        runtime_name: String::from(runtime_name),
        integrity: integrity(bytes, sha256)?,
    })
}

fn integrity(bytes: u64, sha256: &str) -> Result<ArtifactIntegrity, ManagedCatalogueError> {
    ArtifactIntegrity::from_sha256_hex(bytes, sha256).map_err(Into::into)
}

fn validate_source(
    url: &'static str,
    origin: PublisherOrigin,
    integrity: ArtifactIntegrity,
) -> Result<(), ManagedCatalogueError> {
    ReviewedPublisherArtifact::from_reviewed_source(url, origin, integrity)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use vsift_application::{ManagedSetupAction, SupersessionReason};
    use vsift_domain::{AsrModelProfile, ManagedComponent, ManagedTarget, ReviewedAsrModel};

    use super::{
        EXPECTED_DENO_VERSION, EXPECTED_DIARIZER_FIRST_LINE, EXPECTED_YT_DLP_VERSION,
        FFMPEG_BUILDS_PUBLISHER, LINUX_OCR, LINUX_SHERPA, MACOS_FFMPEG, MACOS_OCR, MACOS_SHERPA,
        MACOS_WHISPER, ManagedCatalogueError, REVIEWED_ROUTES, ReviewedUbuntuAction,
        SHERPA_PUBLISHER, SPEAKER_EMBEDDING_BYTES, SPEAKER_EMBEDDING_SHA256, SPEAKER_EMBEDDING_URL,
        SPEAKER_SEGMENTATION_BYTES, SPEAKER_SEGMENTATION_SHA256, SPEAKER_SEGMENTATION_URL,
        VSIFT_ENGINE_PUBLISHER, VSIFT_ENGINE_RELEASES, WINDOWS_OCR, WINDOWS_SHERPA,
        WINDOWS_WHISPER, accepted_catalogue, accepted_macos_catalogue, accepted_ubuntu_catalogue,
        accepted_windows_catalogue, detect_managed_target, every_accepted_artifact,
        pinned_whisper_model, reviewed_compatibility_policy, reviewed_whisper_models,
        validate_layout, whisper_model_profile,
    };
    use crate::{WhisperBuildIdentity, WhisperBuildRecognition};

    /// Q1 (2026-12-03): the use case forgives a turn edge 33 ms outside the range
    /// because sherpa-onnx v1.13.8's `ComputeResult` times a turn by the centre of a
    /// frame of this segmentation model (a 270-sample hop, a 991-sample receptive
    /// field). Another engine version or model may time turns differently, so a bump
    /// fails here first: re-derive `ENGINE_EDGE_TOLERANCE_MICROS` in
    /// `vsift-application`'s `speakers` from the new source, then update these pins.
    #[test]
    fn a_sherpa_onnx_bump_re_derives_the_turn_edge_tolerance() {
        for url in [
            super::SHERPA_LINUX_URL,
            super::SHERPA_WINDOWS_URL,
            super::SHERPA_MACOS_URL,
        ] {
            assert!(url.contains("/v1.13.8/"), "{url}");
        }
        assert_eq!(
            SPEAKER_SEGMENTATION_SHA256,
            "220ad67ca923bef2fa91f2390c786097bf305bceb5e261d4af67b38e938e1079"
        );
    }

    /// Q2's review (2026-12-03): limits that follow a model's speed judge the
    /// file by its size alone, each reviewed size naming its own model, and
    /// fall back to `base` for a file that is missing or of another size; the
    /// chunk deadline keeps `base`'s 120 s and scales for the others.
    #[test]
    fn a_models_speed_is_judged_by_its_reviewed_size() -> Result<(), Box<dyn std::error::Error>> {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_nanos();
        let folder = std::env::temp_dir().join(format!(
            "vsift-expected-model-test-{}-{nanos}",
            std::process::id()
        ));
        std::fs::create_dir(&folder)?;
        let judged = judge_reviewed_sizes_in(&folder);
        std::fs::remove_dir_all(&folder)?;
        judged?;
        let deadlines: Vec<u64> = ReviewedAsrModel::ALL
            .into_iter()
            .map(|model| crate::whisper_chunk_deadline(model).as_secs())
            .collect();
        assert_eq!(deadlines, [120, 155, 483, 374]);
        assert_eq!(
            crate::whisper_chunk_deadline(ReviewedAsrModel::Base),
            crate::WHISPER_CHUNK_DEADLINE
        );
        Ok(())
    }

    /// Writes a sparse file of each reviewed size in `folder`, and files of no
    /// reviewed size, and checks the model each is judged to be.
    fn judge_reviewed_sizes_in(folder: &std::path::Path) -> Result<(), Box<dyn std::error::Error>> {
        let sizes: Vec<u64> = reviewed_whisper_models()?
            .iter()
            .map(|model| model.integrity.bytes())
            .collect();
        let unique: HashSet<u64> = sizes.iter().copied().collect();
        assert_eq!(unique.len(), sizes.len(), "every reviewed size is its own");
        for model in reviewed_whisper_models()? {
            let path = folder.join(model.file_name);
            std::fs::File::create(&path)?.set_len(model.integrity.bytes())?;
            assert_eq!(super::expected_whisper_model(&path), model.profile);
            std::fs::remove_file(&path)?;
        }
        let other = folder.join("other.bin");
        std::fs::write(&other, b"not a model")?;
        assert_eq!(
            super::expected_whisper_model(&other),
            ReviewedAsrModel::Base
        );
        assert_eq!(
            super::expected_whisper_model(&folder.join("missing.bin")),
            ReviewedAsrModel::Base
        );
        Ok(())
    }

    /// Q2 (ADR 0017 and ADR 0032, notes of 2026-12-03): the `speech_small`
    /// group installs one raw model file, the reviewed `small` pin, the
    /// same artifact on every target, on a reviewed route, as a model (no
    /// executable), with notice and source pages at its pinned revision.
    #[test]
    fn the_speech_small_group_is_the_reviewed_small_model_on_every_target()
    -> Result<(), Box<dyn std::error::Error>> {
        let reviewed = reviewed_whisper_models()?
            .into_iter()
            .find(|model| model.profile == ReviewedAsrModel::Small)
            .ok_or("no small pin")?;
        let mut artifacts = Vec::new();
        for catalogue in [
            accepted_ubuntu_catalogue()?,
            accepted_windows_catalogue()?,
            accepted_macos_catalogue()?,
        ] {
            assert!(
                catalogue
                    .artifacts
                    .iter()
                    .all(|artifact| artifact.component != ManagedComponent::WhisperModelSmall),
                "the larger model is never a core component"
            );
            let small: Vec<_> = catalogue
                .optional_artifacts
                .into_iter()
                .filter(|artifact| artifact.component == ManagedComponent::WhisperModelSmall)
                .collect();
            assert_eq!(small.len(), 1);
            artifacts.extend(small);
        }
        for artifact in &artifacts {
            assert_eq!(artifact, &artifacts[0]);
        }
        let artifact = &artifacts[0];
        assert_eq!(artifact.integrity, reviewed.integrity);
        assert_eq!(artifact.integrity.bytes(), 487_601_967);
        assert_eq!(artifact.source_url, reviewed.source_url);
        assert_eq!(artifact.version, "whisper-small-multilingual-5359861");
        assert_eq!(
            artifact.format,
            vsift_domain::ManagedArtifactFormat::RawFile
        );
        assert_eq!(artifact.files.len(), 1);
        assert_eq!(artifact.files[0].name, "ggml-small.bin");
        assert!(!artifact.files[0].executable);
        assert!(
            REVIEWED_ROUTES
                .iter()
                .any(|(url, _)| *url == artifact.source_url)
        );
        let revision = "5359861c739e955e79d9a303bcbc70fb988958b1";
        assert_eq!(
            artifact.notice_url,
            format!("https://huggingface.co/ggerganov/whisper.cpp/blob/{revision}/README.md")
        );
        assert_eq!(
            artifact.source_code_url,
            format!("https://huggingface.co/ggerganov/whisper.cpp/tree/{revision}")
        );
        assert_eq!(
            whisper_model_profile(artifact.integrity.bytes(), artifact.integrity.sha256()),
            AsrModelProfile::Small
        );
        Ok(())
    }

    /// D6: the quantized profile sits beside the default, in the same
    /// repository, and a file is its profile only by exact size and digest.
    #[test]
    fn reviewed_models_are_distinct_pins_identified_only_by_exact_identity()
    -> Result<(), Box<dyn std::error::Error>> {
        let models = reviewed_whisper_models()?;
        let [base, quantized, small_quantized, small] = models;
        assert_eq!(base.profile, ReviewedAsrModel::Base);
        assert_eq!(base.integrity, pinned_whisper_model()?);
        assert_eq!(quantized.profile, ReviewedAsrModel::BaseQ5_1);
        assert_eq!(quantized.integrity.bytes(), 59_707_625);
        assert_eq!(small_quantized.profile, ReviewedAsrModel::SmallQ5_1);
        assert_eq!(small_quantized.integrity.bytes(), 190_085_487);
        assert_eq!(small.profile, ReviewedAsrModel::Small);
        assert_eq!(small.integrity.bytes(), 487_601_967);
        let digests: HashSet<[u8; 32]> = models
            .iter()
            .map(|model| model.integrity.sha256())
            .collect();
        assert_eq!(digests.len(), models.len());
        for (model, profile) in models.into_iter().zip(ReviewedAsrModel::ALL) {
            assert_eq!(model.profile, profile);
        }
        // The three later pins share one immutable revision of the repository.
        for model in [quantized, small_quantized, small] {
            assert!(
                model
                    .source_url
                    .contains("/5359861c739e955e79d9a303bcbc70fb988958b1/")
            );
        }
        for model in models {
            assert!(
                model
                    .source_url
                    .starts_with("https://huggingface.co/ggerganov/whisper.cpp/resolve/")
            );
            assert!(model.source_url.ends_with(&format!("/{}", model.file_name)));
            assert_eq!(
                whisper_model_profile(model.integrity.bytes(), model.integrity.sha256()),
                model.profile.profile()
            );
        }
        assert_eq!(
            whisper_model_profile(base.integrity.bytes(), quantized.integrity.sha256()),
            AsrModelProfile::Unreviewed
        );
        assert_eq!(
            whisper_model_profile(
                quantized.integrity.bytes() + 1,
                quantized.integrity.sha256()
            ),
            AsrModelProfile::Unreviewed
        );
        Ok(())
    }

    /// The v1.9.2 managed install of `0.2.2` and earlier, the `FFmpeg` of
    /// `0.2.3` and earlier and that of `0.2.4` to `0.3.0-rc.3` are named, with
    /// their security reason, and nothing the catalogue pins now is superseded.
    #[test]
    fn the_earlier_pins_are_superseded_for_their_security_fixes()
    -> Result<(), Box<dyn std::error::Error>> {
        let catalogue = accepted_ubuntu_catalogue()?;
        let update = catalogue
            .update_for(
                ManagedComponent::WhisperCli,
                "whisper.cpp-v1.9.2-ubuntu-x64",
            )
            .ok_or("v1.9.2 is not reported as superseded")?;
        assert_eq!(update.reviewed_version, "whisper.cpp-v1.9.5-ubuntu-x64");
        assert_eq!(update.reason, SupersessionReason::SecurityFixes);
        let media = catalogue
            .update_for(
                ManagedComponent::MediaTools,
                "n9.0.1-11-ge47273f4d9-20260831",
            )
            .ok_or("the FFmpeg of 0.2.3 is not reported as superseded")?;
        assert_eq!(media.reviewed_version, "n9.1-70-g8012bd6348-20261231");
        assert_eq!(media.reason, SupersessionReason::SecurityFixes);
        let media = catalogue
            .update_for(
                ManagedComponent::MediaTools,
                "n9.0.2-39-g7adfbe40dc-20261031",
            )
            .ok_or("the FFmpeg of 0.2.4 to 0.3.0-rc.3 is not reported as superseded")?;
        assert_eq!(media.reviewed_version, "n9.1-70-g8012bd6348-20261231");
        assert_eq!(media.reason, SupersessionReason::SecurityFixes);
        let media = catalogue
            .update_for(ManagedComponent::MediaTools, "n9.1-7-gb19b76de55-20261130")
            .ok_or("the FFmpeg of 0.3.0-rc.4 to 0.5.0-rc.1 is not reported as superseded")?;
        assert_eq!(media.reviewed_version, "n9.1-70-g8012bd6348-20261231");
        assert_eq!(media.reason, SupersessionReason::SecurityFixes);
        let mut seen = HashSet::new();
        for entry in &catalogue.superseded {
            assert!(seen.insert((entry.component.identifier(), entry.version.clone())));
            assert!(
                catalogue
                    .artifacts
                    .iter()
                    .all(|artifact| artifact.version != entry.version),
                "a pinned version is listed as superseded"
            );
        }
        for artifact in &catalogue.artifacts {
            assert_eq!(
                catalogue.update_for(artifact.component, &artifact.version),
                None
            );
        }
        Ok(())
    }

    /// The OCR runner `0.1.0` is named as superseded on every target, for
    /// maintenance and not for security, and the pin that replaces it is not
    /// (story Q22).
    #[test]
    fn the_ocr_runner_0_1_0_is_superseded_on_every_target() -> Result<(), Box<dyn std::error::Error>>
    {
        for (catalogue, target) in [
            (accepted_ubuntu_catalogue()?, "linux-x64"),
            (accepted_windows_catalogue()?, "windows-x64"),
            (accepted_macos_catalogue()?, "macos-arm64"),
        ] {
            let update = catalogue
                .update_for(
                    ManagedComponent::OcrRunner,
                    &format!("ocr-runner-0.1.0-r1-{target}"),
                )
                .ok_or("the OCR runner 0.1.0 is not reported as superseded")?;
            let pinned = format!("ocr-runner-0.2.0-r1-{target}");
            assert_eq!(update.reviewed_version, pinned);
            assert_eq!(update.reason, SupersessionReason::Maintenance);
            assert_eq!(
                catalogue.update_for(ManagedComponent::OcrRunner, &pinned),
                None
            );
        }
        Ok(())
    }

    /// The archive bounds of the reviewed `FFmpeg` archive. The `0.2.4` re-pin
    /// raised the XZ compressed ceiling and the tar stream cap for the build of
    /// 2026-10-31 (`n9.0.2-39`); the `0.3.0-rc.4` re-pin to the 9.1 build of
    /// 2026-11-30 (`n9.1-7`) keeps the ceiling, raises the tar stream cap to
    /// exactly that archive's measured stream, and the XZ decoder memory to its
    /// dictionary's need (`xz_tar_inventory`), as the maintainer decided on
    /// 2026-11-29 ("Yes, raise them"). The `0.5.0` re-pin (L-321) raises the stream
    /// cap and the expansion again, each to the 2026-12-31 archive's measured
    /// size (the maintainer, 2026-12-26: "Yes, raise them").
    #[test]
    fn the_reviewed_ffmpeg_archive_fits_its_raised_bounds() -> Result<(), Box<dyn std::error::Error>>
    {
        let catalogue = accepted_ubuntu_catalogue()?;
        let ffmpeg = catalogue
            .artifacts
            .iter()
            .find(|artifact| artifact.component == ManagedComponent::MediaTools)
            .ok_or("the catalogue has an FFmpeg artifact")?;
        assert_eq!(ffmpeg.integrity.bytes(), 59_127_196);
        assert!(ffmpeg.integrity.bytes() <= crate::MAX_XZ_ARCHIVE_BYTES);
        let limits = ffmpeg
            .archive_limits
            .ok_or("the FFmpeg archive has reviewed limits")?;
        assert_eq!(limits.entries, 73);
        assert_eq!(limits.expanded_bytes, 463_761_134);
        // The archive's whole tar stream, the XZ stream's uncompressed size that
        // `xz --list -vv` reads in `P06 Ubuntu candidate smoke` (run
        // 53012232270): 73 headers of 512 bytes, each file padded to 512 bytes,
        // the two end blocks and the writer's record padding. The cap is that
        // size exactly, so one more byte of stream is refused.
        let tar_stream_bytes = 463_820_800_u64;
        assert_eq!(limits.max_stream_bytes, tar_stream_bytes);
        Ok(())
    }

    /// The Windows `FFmpeg` zip's expansion limit is exactly the measured
    /// expansion of the 2026-12-31 zip (`P06 Windows candidate smoke`, run
    /// 53012231892: 48 entries, 432,110,593 bytes), raised from 430,570,497 by
    /// the maintainer on 2026-12-26: an inventory of that size is admitted and
    /// one byte more is refused.
    #[test]
    fn the_reviewed_windows_ffmpeg_zip_fits_its_raised_bound()
    -> Result<(), Box<dyn std::error::Error>> {
        const MEASURED_EXPANDED_BYTES: u64 = 432_110_593;
        let windows = accepted_windows_catalogue()?;
        let ffmpeg = windows
            .artifacts
            .iter()
            .find(|artifact| artifact.component == ManagedComponent::MediaTools)
            .ok_or("the Windows catalogue has an FFmpeg artifact")?;
        let limits = ffmpeg
            .archive_limits
            .ok_or("the Windows FFmpeg zip has reviewed limits")?;
        assert_eq!(limits.entries, 48);
        assert_eq!(limits.expanded_bytes, MEASURED_EXPANDED_BYTES);
        assert_eq!(limits.max_stream_bytes, MEASURED_EXPANDED_BYTES);
        let bounds = crate::ArchiveInventoryBounds::new(limits.entries, limits.expanded_bytes)?;
        let inventory = |last_file_bytes: u64| {
            vec![
                crate::ArchiveEntry {
                    path: String::from("ffmpeg-n9.1-70-g8012bd6348-win64-lgpl-9.1/"),
                    kind: crate::ArchiveEntryKind::Directory,
                    bytes: 0,
                },
                crate::ArchiveEntry {
                    path: String::from("ffmpeg-n9.1-70-g8012bd6348-win64-lgpl-9.1/bin/ffmpeg.exe"),
                    kind: crate::ArchiveEntryKind::Regular,
                    bytes: last_file_bytes,
                },
            ]
        };
        assert_eq!(
            crate::validate_archive_inventory(&inventory(MEASURED_EXPANDED_BYTES), &[], bounds),
            Ok(())
        );
        assert_eq!(
            crate::validate_archive_inventory(&inventory(MEASURED_EXPANDED_BYTES + 1), &[], bounds),
            Err(crate::ArchiveInventoryError::TooManyBytes)
        );
        Ok(())
    }

    #[test]
    fn accepted_catalogue_is_complete_unique_and_time_bounded()
    -> Result<(), Box<dyn std::error::Error>> {
        let catalogue = accepted_ubuntu_catalogue()?;
        assert_eq!(catalogue.target, ManagedTarget::Ubuntu2404X86_64);
        assert_eq!(catalogue.artifacts.len(), 3);
        assert_eq!(
            catalogue.artifacts[0].component,
            ManagedComponent::MediaTools
        );
        assert_eq!(
            catalogue.artifacts[1].component,
            ManagedComponent::WhisperCli
        );
        assert_eq!(
            catalogue.artifacts[2].component,
            ManagedComponent::WhisperModel
        );
        assert_eq!(catalogue.stop_new_plans_date, "2028-12-01T00:00:00Z");
        assert_eq!(catalogue.compatibility.fixture.bytes(), 76_500);
        assert_eq!(
            catalogue.compatibility.fixture.sha256_hex(),
            "65cec002d7dd8747e8ceb76f25270d35f38bfe354292e3c07bfa6169e2445070"
        );
        assert_eq!(catalogue.compatibility.audio_sample_rate_hz, 16_000);
        assert_eq!(catalogue.compatibility.audio_channels, 1);
        assert_eq!(catalogue.compatibility.stream_limit_bytes, 64 * 1024);
        assert_eq!(catalogue.compatibility.audio_file_limit_bytes, 256 * 1024);
        assert_eq!(
            catalogue.compatibility.transcript_file_limit_bytes,
            64 * 1024
        );
        assert_eq!(catalogue.compatibility.media_deadline_seconds, 60);
        assert_eq!(catalogue.compatibility.inference_deadline_seconds, 180);
        for artifact in catalogue.artifacts {
            assert!(artifact.source_url.starts_with("https://"));
            assert_ne!(
                artifact.files,
                [] as [vsift_application::ReviewedManagedFile; 0]
            );
            let unique = artifact
                .files
                .iter()
                .map(|file| file.name.to_ascii_lowercase())
                .collect::<HashSet<_>>();
            assert_eq!(unique.len(), artifact.files.len());
        }
        Ok(())
    }

    /// #409, #672, W5b and W5c: on every target the optional part offers the
    /// runtime and yt-dlp (online links), the OCR runner (`ocr`), then the speaker tool and its
    /// two models (`speakers`), each pinned to its publisher's release; every
    /// program has a reviewed banner (the models are data and have none), and
    /// the zip is reviewed as exactly one executable.
    #[test]
    fn the_optional_components_are_pinned_with_their_banners()
    -> Result<(), Box<dyn std::error::Error>> {
        for (catalogue, suffix, zip_bytes, deno_bytes, yt_dlp_bytes) in [
            (
                accepted_ubuntu_catalogue()?,
                "",
                43_006_120,
                99_100_152,
                41_443_808,
            ),
            (
                accepted_windows_catalogue()?,
                ".exe",
                44_231_544,
                101_156_128,
                23_676_803,
            ),
            (
                accepted_macos_catalogue()?,
                "",
                39_611_127,
                83_946_992,
                37_929_376,
            ),
        ] {
            let components: Vec<ManagedComponent> = catalogue
                .optional_artifacts
                .iter()
                .map(|artifact| artifact.component)
                .collect();
            assert_eq!(
                components,
                [
                    ManagedComponent::JsRuntimeDeno,
                    ManagedComponent::YtDlp,
                    ManagedComponent::OcrRunner,
                    ManagedComponent::SpeakerDiarizer,
                    ManagedComponent::SpeakerSegmentationModel,
                    ManagedComponent::SpeakerEmbeddingModel,
                    ManagedComponent::WhisperModelSmall
                ]
            );
            let [deno, yt_dlp, ..] = catalogue.optional_artifacts.as_slice() else {
                return Err("seven optional artifacts".into());
            };
            assert_eq!(deno.format, vsift_domain::ManagedArtifactFormat::Zip);
            assert_eq!(deno.integrity.bytes(), zip_bytes);
            assert_eq!(deno.files.len(), 1);
            assert_eq!(deno.files[0].name, format!("deno{suffix}"));
            assert!(deno.files[0].executable);
            assert_eq!(deno.files[0].integrity.bytes(), deno_bytes);
            assert_eq!(yt_dlp.format, vsift_domain::ManagedArtifactFormat::RawFile);
            assert_eq!(yt_dlp.integrity.bytes(), yt_dlp_bytes);
            assert_eq!(yt_dlp.files[0].name, format!("yt-dlp{suffix}"));
            assert!(yt_dlp.files[0].executable);
            assert!(yt_dlp.licence.starts_with("GPL-3.0-or-later"));
            assert_eq!(deno.licence, "MIT");
            for artifact in &catalogue.optional_artifacts {
                assert!(artifact.component.is_optional());
                assert!(
                    artifact.source_url.starts_with("https://github.com/")
                        || artifact.source_url.starts_with("https://huggingface.co/")
                );
                assert_eq!(
                    catalogue
                        .compatibility
                        .optional_banner(artifact.component)
                        .is_some_and(|banner| !banner.is_empty()),
                    !artifact.component.is_model(),
                    "{}",
                    artifact.component.identifier()
                );
                assert!(vsift_domain::is_canonical_managed_key(&artifact.version));
            }
            assert_eq!(
                catalogue
                    .compatibility
                    .optional_banner(ManagedComponent::YtDlp),
                Some("2026.12.12")
            );
            assert!(
                catalogue
                    .artifacts
                    .iter()
                    .all(|artifact| !artifact.component.is_optional())
            );
        }
        Ok(())
    }

    /// The yt-dlp and Deno of `0.3.0` to `0.4.1` are named as superseded on
    /// Ubuntu, the only system that had them, for security; the pins that
    /// replace them are not named anywhere (L-323, #672).
    #[test]
    fn the_first_managed_yt_dlp_and_deno_are_superseded_on_ubuntu()
    -> Result<(), Box<dyn std::error::Error>> {
        let ubuntu = accepted_ubuntu_catalogue()?;
        for (component, earlier, pinned) in [
            (
                ManagedComponent::YtDlp,
                "yt-dlp-2026.08.19-linux-x86_64",
                "yt-dlp-2026.12.12-linux-x86_64",
            ),
            (
                ManagedComponent::JsRuntimeDeno,
                "deno-2.9.7-x86_64-linux-gnu",
                "deno-2.9.10-x86_64-linux-gnu",
            ),
        ] {
            let update = ubuntu
                .update_for(component, earlier)
                .ok_or("an earlier pin is not reported as superseded")?;
            assert_eq!(update.reviewed_version, pinned);
            assert_eq!(update.reason, SupersessionReason::SecurityFixes);
        }
        for catalogue in [
            ubuntu,
            accepted_windows_catalogue()?,
            accepted_macos_catalogue()?,
        ] {
            for artifact in &catalogue.optional_artifacts {
                assert_eq!(
                    catalogue.update_for(artifact.component, &artifact.version),
                    None
                );
            }
        }
        Ok(())
    }

    /// The hosted review checks the same pins the catalogue installs.
    #[test]
    fn the_hosted_review_checks_the_catalogue_pins() -> Result<(), Box<dyn std::error::Error>> {
        let review = include_str!("../../../tools/online_video_component_review.py");
        let mut checked = 0_usize;
        for artifact in every_accepted_artifact()?.iter().filter(|artifact| {
            matches!(
                artifact.component,
                ManagedComponent::JsRuntimeDeno | ManagedComponent::YtDlp
            )
        }) {
            assert!(
                review.contains(&artifact.integrity.sha256_hex()),
                "{}",
                artifact.version
            );
            assert!(
                review.contains(&grouped(artifact.integrity.bytes())),
                "{}",
                artifact.version
            );
            // The review writes Deno's zip as its system's name alone.
            let file = artifact.source_url.rsplit('/').next().unwrap_or_default();
            let named = file.trim_start_matches("deno-").trim_end_matches(".zip");
            assert!(!named.is_empty() && review.contains(named), "{file}");
            checked += 1;
        }
        assert_eq!(checked, 6);
        assert!(review.contains(&format!("YT_DLP_TAG = {EXPECTED_YT_DLP_VERSION:?}")));
        assert!(review.contains(&format!("DENO_BANNER_PREFIX = {EXPECTED_DENO_VERSION:?}")));
        Ok(())
    }

    /// A number as Rust and Python source write it, with `_` between thousands.
    fn grouped(number: u64) -> String {
        let digits = number.to_string();
        let mut text = String::new();
        for (index, digit) in digits.chars().enumerate() {
            if index > 0 && (digits.len() - index).is_multiple_of(3) {
                text.push('_');
            }
            text.push(digit);
        }
        text
    }

    /// A zip review names no link (its reader refuses every link), selects a
    /// file once and copies only what it selects.
    #[test]
    fn an_altered_zip_review_fails_closed() -> Result<(), Box<dyn std::error::Error>> {
        let catalogue = accepted_ubuntu_catalogue()?;
        let deno = &catalogue.optional_artifacts[0];
        assert_eq!(validate_layout(deno), Ok(()));
        let mut two = deno.clone();
        two.selected_files.push(two.selected_files[0].clone());
        let mut linked = deno.clone();
        linked
            .archive_links
            .push(vsift_application::ReviewedArchiveLink {
                archive_path: String::from("deno-link"),
                target: String::from("deno"),
            });
        let mut copied = deno.clone();
        copied
            .runtime_copies
            .push(vsift_application::ReviewedRuntimeCopy {
                name: String::from("deno-copy"),
                source_selected: String::from("deno"),
            });
        for altered in [two, linked, copied] {
            assert_eq!(
                validate_layout(&altered),
                Err(ManagedCatalogueError::InvalidLayout)
            );
        }
        Ok(())
    }

    /// ADR 0032: Windows x86-64 and macOS arm64 each have a complete
    /// catalogue of `FFmpeg`, whisper.cpp and the model, in that order; other
    /// hosts have none.
    #[test]
    fn each_target_has_its_catalogue() -> Result<(), Box<dyn std::error::Error>> {
        let core = [
            ManagedComponent::MediaTools,
            ManagedComponent::WhisperCli,
            ManagedComponent::WhisperModel,
        ];
        let windows =
            accepted_catalogue(ManagedTarget::WindowsX86_64)?.ok_or("no Windows catalogue")?;
        assert_eq!(windows, accepted_windows_catalogue()?);
        assert_eq!(windows.target, ManagedTarget::WindowsX86_64);
        assert_eq!(windows.revision, "windows-x86_64-2026-12-31-r11");
        let macos = accepted_catalogue(ManagedTarget::MacOsArm64)?.ok_or("no macOS catalogue")?;
        assert_eq!(macos, accepted_macos_catalogue()?);
        assert_eq!(macos.target, ManagedTarget::MacOsArm64);
        assert_eq!(macos.revision, "macos-arm64-2027-01-01-r8");
        for catalogue in [&windows, &macos] {
            let components: Vec<ManagedComponent> = catalogue
                .artifacts
                .iter()
                .map(|artifact| artifact.component)
                .collect();
            assert_eq!(components, core);
            assert_eq!(catalogue.artifacts[2].integrity, pinned_whisper_model()?);
            assert!(
                catalogue
                    .artifacts
                    .iter()
                    .all(|artifact| validate_layout(artifact).is_ok())
            );
        }
        let ffmpeg = &windows.artifacts[0];
        assert_eq!(ffmpeg.format, vsift_domain::ManagedArtifactFormat::Zip);
        assert_eq!(ffmpeg.integrity.bytes(), 178_862_981);
        let names = |artifact: &vsift_application::AcceptedManagedArtifact| -> Vec<String> {
            artifact
                .files
                .iter()
                .map(|file| file.name.clone())
                .collect()
        };
        assert_eq!(names(ffmpeg), ["LICENSE.txt", "ffmpeg.exe", "ffprobe.exe"]);
        assert_eq!(names(&windows.artifacts[1]), ["LICENSE", "whisper-cli.exe"]);
        assert_eq!(
            names(&macos.artifacts[0]),
            ["COPYING.LGPLv2.1", "LICENSE.md", "ffmpeg", "ffprobe"]
        );
        assert_eq!(names(&macos.artifacts[1]), ["LICENSE", "whisper-cli"]);
        assert_eq!(
            accepted_catalogue(ManagedTarget::Ubuntu2404X86_64)?,
            Some(accepted_ubuntu_catalogue()?)
        );
        assert_eq!(accepted_catalogue(ManagedTarget::Unsupported)?, None);
        Ok(())
    }

    /// Windows and macOS name each `FFmpeg` build a later pin replaced as
    /// superseded for security fixes, and point at the build pinned now.
    #[test]
    fn windows_and_macos_name_their_superseded_ffmpeg() -> Result<(), Box<dyn std::error::Error>> {
        const WINDOWS_PIN: &str = "n9.1-70-g8012bd6348-20261231-win64";
        const MACOS_PIN: &str = "n9.1-70-g8012bd6348-vsift-r1-macos-arm64";
        let windows = accepted_windows_catalogue()?;
        let macos = accepted_macos_catalogue()?;
        for (catalogue, superseded, reviewed) in [
            // `0.3.0-rc.1` to `rc.3`, then `0.3.0-rc.4` to `0.5.0-rc.1`.
            (
                &windows,
                "n9.0.2-39-g7adfbe40dc-20261031-win64",
                WINDOWS_PIN,
            ),
            (&windows, "n9.1-7-gb19b76de55-20261130-win64", WINDOWS_PIN),
            (
                &macos,
                "n9.0.2-39-g7adfbe40dc-vsift-r1-macos-arm64",
                MACOS_PIN,
            ),
            (&macos, "n9.1-7-gb19b76de55-vsift-r1-macos-arm64", MACOS_PIN),
        ] {
            let update = catalogue
                .update_for(ManagedComponent::MediaTools, superseded)
                .ok_or_else(|| format!("{superseded} is not reported as superseded"))?;
            assert_eq!(update.reviewed_version, reviewed);
            assert_eq!(update.reason, SupersessionReason::SecurityFixes);
        }
        assert_eq!(windows.superseded.len(), 3);
        assert_eq!(macos.superseded.len(), 3);
        Ok(())
    }

    /// Each engine table is the archive its release URL names: the URL is the
    /// engine release route of its tag and stem, the tag names the engine and
    /// version of the stem, and the counts add up the way the published
    /// inventory reports them (a header for the root folder, each subfolder
    /// and each file; the tar stream padded to whole 10 KiB records).
    #[test]
    fn each_engine_pin_is_the_archive_its_release_publishes()
    -> Result<(), Box<dyn std::error::Error>> {
        for release in [
            &WINDOWS_WHISPER,
            &MACOS_WHISPER,
            &MACOS_FFMPEG,
            &LINUX_OCR,
            &WINDOWS_OCR,
            &MACOS_OCR,
        ] {
            assert_eq!(
                release.url,
                format!(
                    "{VSIFT_ENGINE_RELEASES}/{}/{}.tar.gz",
                    release.tag, release.stem
                )
            );
            let (engine, version) = release.tag.split_once("-v").ok_or("not an engine tag")?;
            assert!(
                release.stem.starts_with(&format!("{engine}-{version}-")),
                "{} is not the stem of {}",
                release.stem,
                release.tag
            );
            let expanded: u64 = release.files.iter().map(|(_, bytes, _, _)| bytes).sum();
            assert_eq!(expanded, release.expanded_bytes);
            let folders = release
                .files
                .iter()
                .filter_map(|(path, _, _, _)| path.rsplit_once('/').map(|(folder, _)| folder))
                .collect::<HashSet<_>>()
                .len();
            assert_eq!(release.entries, 1 + folders + release.files.len());
            assert!(release.tar_stream_bytes >= release.expanded_bytes);
            assert_eq!(release.tar_stream_bytes % 10_240, 0);
            assert!(vsift_domain::is_canonical_managed_key(release.version));
        }
        Ok(())
    }

    /// The managed whisper.cpp of every target is a reviewed v1.9.5 build, so
    /// `setup check` names it as the pin rather than an unrecognised build.
    #[test]
    fn every_managed_whisper_is_a_reviewed_build() -> Result<(), Box<dyn std::error::Error>> {
        let mut checked = 0_usize;
        for artifact in every_accepted_artifact()? {
            if artifact.component != ManagedComponent::WhisperCli {
                continue;
            }
            let executable = artifact
                .files
                .iter()
                .find(|file| file.name.starts_with("whisper-cli"))
                .ok_or("no whisper-cli in the artifact")?;
            let identity = WhisperBuildIdentity::for_tests(
                executable.integrity.bytes(),
                executable.integrity.sha256(),
            );
            assert_eq!(
                identity.recognition(),
                WhisperBuildRecognition::ReviewedV1_9_5,
                "{}",
                artifact.version
            );
            checked += 1;
        }
        assert_eq!(checked, 3);
        Ok(())
    }

    /// The macOS policy differs from the shared one only in the banners of
    /// `VSift`'s `FFmpeg` build; bring-your-own verification keeps the shared one.
    #[test]
    fn the_macos_policy_differs_only_in_its_ffmpeg_banner() -> Result<(), Box<dyn std::error::Error>>
    {
        let shared = reviewed_compatibility_policy()?;
        let macos = accepted_macos_catalogue()?.compatibility;
        assert_eq!(
            macos.expected_ffmpeg_version,
            "ffmpeg version n9.1-70-g8012bd6348-vsift-r1"
        );
        assert_eq!(
            macos.expected_ffprobe_version,
            "ffprobe version n9.1-70-g8012bd6348-vsift-r1"
        );
        let mut aligned = macos.clone();
        aligned
            .expected_ffmpeg_version
            .clone_from(&shared.expected_ffmpeg_version);
        aligned
            .expected_ffprobe_version
            .clone_from(&shared.expected_ffprobe_version);
        assert_eq!(aligned, shared);
        assert_eq!(accepted_windows_catalogue()?.compatibility, shared);
        assert_eq!(accepted_ubuntu_catalogue()?.compatibility, shared);
        Ok(())
    }

    /// Every compiled artifact of every target, and only those, receives
    /// publisher authority, through one of the reviewed routes.
    #[test]
    fn every_target_artifact_binds_to_its_reviewed_route() -> Result<(), Box<dyn std::error::Error>>
    {
        let artifacts = every_accepted_artifact()?;
        for artifact in &artifacts {
            assert!(
                REVIEWED_ROUTES
                    .iter()
                    .any(|(url, _)| *url == artifact.source_url),
                "{}",
                artifact.source_url
            );
            let action = ManagedSetupAction {
                id: format!("install-{}", artifact.component.identifier()),
                artifact: artifact.clone(),
            };
            let reviewed = ReviewedUbuntuAction::from_accepted_action(&action)?;
            assert_eq!(reviewed.artifact(), artifact);
            let mut altered = action.clone();
            altered.artifact.files[0].executable = !altered.artifact.files[0].executable;
            assert!(matches!(
                ReviewedUbuntuAction::from_accepted_action(&altered),
                Err(ManagedCatalogueError::UnacceptedAction)
            ));
        }
        // Each route is used, and every version key is canonical.
        for (url, _) in REVIEWED_ROUTES {
            assert!(
                artifacts.iter().any(|artifact| artifact.source_url == url),
                "{url}"
            );
        }
        assert!(
            artifacts
                .iter()
                .all(|artifact| vsift_domain::is_canonical_managed_key(&artifact.version))
        );
        Ok(())
    }

    /// The repository each GitHub-hosted publisher record stands for. A
    /// pinned release URL and the record must name the same owner and
    /// repository, so a repository move (as `FFmpeg-Builds` made on
    /// 2026-11-07) cannot leave the URLs and the record apart: the move is made
    /// here and in the catalogue together, after a person has read it.
    const PUBLISHER_REPOSITORIES: [(&str, &str); 6] = [
        (FFMPEG_BUILDS_PUBLISHER, "FFmpeg-Builds/FFmpeg-Builds"),
        (VSIFT_ENGINE_PUBLISHER, "smormah/vsift"),
        ("ggml-org whisper.cpp", "ggml-org/whisper.cpp"),
        ("Deno Land deno", "denoland/deno"),
        ("yt-dlp", "yt-dlp/yt-dlp"),
        (SHERPA_PUBLISHER, "k2-fsa/sherpa-onnx"),
    ];

    #[test]
    fn every_github_release_url_names_the_repository_of_its_publisher_record()
    -> Result<(), Box<dyn std::error::Error>> {
        let mut checked = 0_usize;
        for artifact in every_accepted_artifact()? {
            let Some(path) = artifact.source_url.strip_prefix("https://github.com/") else {
                continue;
            };
            let Some((_, repository)) = PUBLISHER_REPOSITORIES
                .iter()
                .find(|(publisher, _)| *publisher == artifact.publisher)
            else {
                return Err(format!(
                    "no repository is recorded for the publisher {:?} of {}",
                    artifact.publisher, artifact.source_url
                )
                .into());
            };
            assert!(
                path.starts_with(&format!("{repository}/releases/download/")),
                "{} is not a release of {repository}, the repository of {:?}",
                artifact.source_url,
                artifact.publisher
            );
            assert!(
                artifact
                    .source_code_url
                    .starts_with(&format!("https://github.com/{repository}/")),
                "{} is not a page of {repository}, the repository of {:?}",
                artifact.source_code_url,
                artifact.publisher
            );
            checked += 1;
        }
        // On each of the three targets: FFmpeg, whisper.cpp, Deno, yt-dlp, the
        // OCR runner, the sherpa-onnx archive and the TitaNet model (the
        // segmentation model is on Hugging Face).
        assert_eq!(checked, 21);
        Ok(())
    }

    /// W5b: the `ocr` group is one archive of the OCR runner's own release per
    /// target, installed flat: the runner (the only executable), the ONNX
    /// Runtime library, the two models and every licence file, each under the
    /// name the runner looks for beside itself.
    #[test]
    fn the_ocr_group_is_one_flat_archive_of_the_runners_release_per_target()
    -> Result<(), Box<dyn std::error::Error>> {
        let runner_cli = include_str!("../../vsift-ocr-runner/src/cli.rs");
        let runner_onnx = include_str!("../../vsift-ocr-runner/src/onnx.rs");
        let models_script = include_str!("../../../tools/p16_ocr_runner.py");
        let expected_names = |library: &str, runner: &str| -> Vec<String> {
            let mut names = vec![
                String::from("models-NOTICE.txt"),
                String::from("onnxruntime-LICENSE"),
                String::from("onnxruntime-ThirdPartyNotices.txt"),
                String::from("vsift-ocr-runner-LICENSE-APACHE"),
                String::from("vsift-ocr-runner-LICENSE-MIT"),
                String::from("ch_PP-OCRv5_det_mobile.onnx"),
                String::from("latin_PP-OCRv5_rec_mobile.onnx"),
                String::from(library),
                String::from(runner),
            ];
            names.sort();
            names
        };
        let targets = [
            (
                accepted_ubuntu_catalogue()?,
                expected_names("libonnxruntime.so.1.31.0", "vsift-ocr-runner"),
            ),
            (
                accepted_windows_catalogue()?,
                expected_names("onnxruntime.dll", "vsift-ocr-runner.exe"),
            ),
            (
                accepted_macos_catalogue()?,
                expected_names("libonnxruntime.1.31.0.dylib", "vsift-ocr-runner"),
            ),
        ];
        for (catalogue, expected) in targets {
            let ocr = catalogue
                .optional_artifacts
                .iter()
                .find(|artifact| artifact.component == ManagedComponent::OcrRunner)
                .ok_or("no OCR runner artifact")?;
            assert_eq!(ocr.format, vsift_domain::ManagedArtifactFormat::TarGz);
            assert_eq!(ocr.publisher, VSIFT_ENGINE_PUBLISHER);
            let mut names: Vec<String> = ocr.files.iter().map(|file| file.name.clone()).collect();
            names.sort();
            assert_eq!(names, expected, "{:?}", catalogue.target);
            // Only the runner executes; every other file is data.
            let executables: Vec<&str> = ocr
                .files
                .iter()
                .filter(|file| file.executable)
                .map(|file| file.name.as_str())
                .collect();
            assert_eq!(executables.len(), 1);
            assert!(executables[0].starts_with("vsift-ocr-runner"));
            // The names and digests are what the runner and its release
            // script say: the files the runner finds beside itself, the two
            // models' digests, and the pinned runtime libraries.
            for file in &ocr.files {
                let sha = file.integrity.sha256_hex();
                if std::path::Path::new(&file.name)
                    .extension()
                    .is_some_and(|extension| extension.eq_ignore_ascii_case("onnx"))
                {
                    assert!(runner_cli.contains(&format!("\"{}\"", file.name)));
                    assert!(models_script.contains(&sha), "{}", file.name);
                } else if file.name.contains("onnxruntime")
                    && !file.name.contains("LICENSE")
                    && !file.name.contains("Notices")
                {
                    assert!(runner_cli.contains(&format!("\"{}\"", file.name)));
                    assert!(runner_onnx.contains(&sha), "{}", file.name);
                }
            }
            assert!(
                catalogue
                    .compatibility
                    .optional_banner(ManagedComponent::OcrRunner)
                    .is_some_and(|banner| banner.starts_with("{\"record\":\"describe\""))
            );
        }
        // The reviewed `describe` prefix names the runner version the tables pin.
        assert!(super::EXPECTED_OCR_RUNNER_DESCRIPTION.contains("\"runner_version\":\"0.2.0\""));
        for release in [&LINUX_OCR, &WINDOWS_OCR, &MACOS_OCR] {
            assert_eq!(release.tag, "ocr-runner-v0.2.0-r1");
            assert!(release.stem.starts_with("ocr-runner-0.2.0-r1-"));
        }
        Ok(())
    }

    /// W5c: the `speakers` group is sherpa-onnx's archive per target, of which
    /// two files install flat (the tool, the only executable, and ONNX Runtime
    /// beside it), then the same two models on every target. Every pin is the
    /// one the evaluation measured: the archive and model pins are the
    /// evaluation script's, and the two files' digests are the ones its
    /// flat-folder run recorded in the evaluation document.
    #[test]
    #[allow(
        clippy::too_many_lines,
        reason = "One walk over the three targets and the group's three pieces, read in order"
    )]
    fn the_speakers_group_is_the_tool_with_its_runtime_and_the_two_models()
    -> Result<(), Box<dyn std::error::Error>> {
        let script = include_str!("../../../tools/p16_speakers_eval.py");
        let evaluation = include_str!("../../../docs/planning/speaker-labels-evaluation.md");
        // The script writes a size with `_` between thousands: 28_156_791.
        let grouped = |bytes: u64| {
            let digits = bytes.to_string();
            let mut text = String::new();
            for (index, digit) in digits.chars().enumerate() {
                if index > 0 && (digits.len() - index).is_multiple_of(3) {
                    text.push('_');
                }
                text.push(digit);
            }
            text
        };
        let abbreviated = |sha: &str| format!("`{}...{}`", &sha[..8], &sha[sha.len() - 4..]);
        let targets = [
            (
                accepted_ubuntu_catalogue()?,
                &LINUX_SHERPA,
                "sherpa-onnx-offline-speaker-diarization",
                "libonnxruntime.so",
            ),
            (
                accepted_windows_catalogue()?,
                &WINDOWS_SHERPA,
                "sherpa-onnx-offline-speaker-diarization.exe",
                "onnxruntime.dll",
            ),
            (
                accepted_macos_catalogue()?,
                &MACOS_SHERPA,
                "sherpa-onnx-offline-speaker-diarization",
                "libonnxruntime.dylib",
            ),
        ];
        for (catalogue, release, tool_name, runtime_name) in targets {
            let group: Vec<&vsift_application::AcceptedManagedArtifact> = catalogue
                .optional_artifacts
                .iter()
                .filter(|artifact| {
                    vsift_application::OptionalComponent::of(artifact.component)
                        == Some(vsift_application::OptionalComponent::Speakers)
                })
                .collect();
            let [tool, segmentation, embedding] = group.as_slice() else {
                return Err("the speakers group is the tool and two models".into());
            };
            assert_eq!(tool.component, ManagedComponent::SpeakerDiarizer);
            assert_eq!(
                segmentation.component,
                ManagedComponent::SpeakerSegmentationModel
            );
            assert_eq!(embedding.component, ManagedComponent::SpeakerEmbeddingModel);

            // The tool: sherpa-onnx's own archive, two files, one executable.
            assert_eq!(tool.format, vsift_domain::ManagedArtifactFormat::TarBz2);
            assert_eq!(tool.publisher, SHERPA_PUBLISHER);
            assert_eq!(tool.source_url, release.url);
            assert!(release.url.ends_with(&format!("{}.tar.bz2", release.root)));
            assert!(script.contains(release.url.rsplit('/').next().unwrap_or_default()));
            assert!(script.contains(release.archive_sha256));
            assert!(script.contains(&grouped(release.archive_bytes)));
            assert_eq!(
                tool.files
                    .iter()
                    .map(|file| file.name.as_str())
                    .collect::<Vec<_>>(),
                [tool_name, runtime_name],
                "{:?}",
                catalogue.target
            );
            assert_eq!(
                tool.files
                    .iter()
                    .map(|file| file.executable)
                    .collect::<Vec<_>>(),
                [true, false]
            );
            for (path, _, sha256) in [release.tool, release.runtime] {
                assert!(path.ends_with(tool_name) || path.ends_with(runtime_name));
                assert!(
                    evaluation.contains(&abbreviated(sha256)),
                    "{path}: the evaluation records no such digest"
                );
            }
            assert!(evaluation.contains(&abbreviated(release.archive_sha256)));
            let limits = tool.archive_limits.ok_or("no archive limits")?;
            assert!(limits.entries >= tool.selected_files.len());
            assert!(limits.max_stream_bytes >= limits.expanded_bytes);
            assert!(vsift_domain::is_canonical_managed_key(&tool.version));
            assert_eq!(
                catalogue
                    .compatibility
                    .optional_banner(ManagedComponent::SpeakerDiarizer),
                Some(EXPECTED_DIARIZER_FIRST_LINE)
            );

            // The models: one raw file each, the same on every target.
            for (artifact, name, url, sha256, publisher_origin) in [
                (
                    segmentation,
                    "pyannote-segmentation-3.0.onnx",
                    SPEAKER_SEGMENTATION_URL,
                    SPEAKER_SEGMENTATION_SHA256,
                    "huggingface.co",
                ),
                (
                    embedding,
                    "nemo_en_titanet_small.onnx",
                    SPEAKER_EMBEDDING_URL,
                    SPEAKER_EMBEDDING_SHA256,
                    "github.com",
                ),
            ] {
                assert_eq!(
                    artifact.format,
                    vsift_domain::ManagedArtifactFormat::RawFile
                );
                assert_eq!(artifact.source_url, url);
                assert!(artifact.source_url.contains(publisher_origin));
                assert_eq!(artifact.files.len(), 1);
                assert_eq!(artifact.files[0].name, name);
                assert!(!artifact.files[0].executable);
                assert_eq!(artifact.files[0].integrity, artifact.integrity);
                assert_eq!(artifact.integrity.sha256_hex(), sha256);
                assert!(script.contains(sha256), "{name}");
                assert!(script.contains(url.rsplit('/').next().unwrap_or_default()));
                assert!(vsift_domain::is_canonical_managed_key(&artifact.version));
                assert!(
                    catalogue
                        .compatibility
                        .optional_banner(artifact.component)
                        .is_none()
                );
            }
            assert_eq!(segmentation.integrity.bytes(), SPEAKER_SEGMENTATION_BYTES);
            assert_eq!(embedding.integrity.bytes(), SPEAKER_EMBEDDING_BYTES);
            assert!(script.contains("5_992_913") && script.contains("40_257_283"));
        }
        Ok(())
    }

    #[test]
    fn host_detection_returns_a_named_or_unsupported_target() {
        assert!(matches!(
            detect_managed_target(),
            ManagedTarget::Ubuntu2404X86_64
                | ManagedTarget::WindowsX86_64
                | ManagedTarget::MacOsArm64
                | ManagedTarget::Unsupported
        ));
    }

    #[test]
    fn altered_selected_or_alias_inventory_fails_closed() -> Result<(), Box<dyn std::error::Error>>
    {
        let mut catalogue = accepted_ubuntu_catalogue()?;
        catalogue.artifacts[1].runtime_copies[0].source_selected = String::from("not-selected");
        assert_eq!(
            validate_layout(&catalogue.artifacts[1]),
            Err(ManagedCatalogueError::InvalidLayout)
        );
        let mut catalogue = accepted_ubuntu_catalogue()?;
        catalogue.artifacts[0].selected_files[0].archive_path = String::from("../outside");
        assert_eq!(
            validate_layout(&catalogue.artifacts[0]),
            Err(ManagedCatalogueError::InvalidLayout)
        );
        let mut catalogue = accepted_ubuntu_catalogue()?;
        catalogue.artifacts[1].selected_files[0].runtime_name = String::from("elsewhere");
        assert_eq!(
            validate_layout(&catalogue.artifacts[1]),
            Err(ManagedCatalogueError::InvalidLayout)
        );
        Ok(())
    }

    #[test]
    fn only_exact_accepted_actions_receive_publisher_authority()
    -> Result<(), Box<dyn std::error::Error>> {
        let catalogue = accepted_ubuntu_catalogue()?;
        for artifact in catalogue
            .artifacts
            .into_iter()
            .chain(catalogue.optional_artifacts)
        {
            let action = ManagedSetupAction {
                id: format!("install-{}", artifact.component.identifier()),
                artifact,
            };
            let reviewed = ReviewedUbuntuAction::from_accepted_action(&action)?;
            assert_eq!(
                reviewed.publisher_source().integrity(),
                action.artifact.integrity
            );
            assert_eq!(reviewed.artifact(), &action.artifact);

            let mut altered = action.clone();
            altered.artifact.version.push_str("-changed");
            assert!(matches!(
                ReviewedUbuntuAction::from_accepted_action(&altered),
                Err(ManagedCatalogueError::UnacceptedAction)
            ));
            let mut altered = action.clone();
            altered.id.push_str("-changed");
            assert!(matches!(
                ReviewedUbuntuAction::from_accepted_action(&altered),
                Err(ManagedCatalogueError::UnacceptedAction)
            ));
        }
        Ok(())
    }
}
