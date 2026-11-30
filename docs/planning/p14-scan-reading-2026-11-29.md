# P14 scan reading, 2026-11-29 (RQ-13, R-SEC03), for the release candidate 0.3.0-rc.3

Status: a dated record of what was read on 2026-11-29, the day `0.3.0-rc.3` was published (publish run 46211813895, ended 2026-11-29 at 01:55 UTC), at the tag `v0.3.0-rc.3`'s
commit `cbcca438269b`, for the candidate that the stable `0.3.0` will be cut from. It is the `0.3.0` cycle's reading: no reading by hand was written for `0.3.0-rc.1` or `0.3.0-rc.2`. It repeats
the method of [`p14-scan-reading-2026-11-04.md`](p14-scan-reading-2026-11-04.md) (for `0.2.4-rc.1`) over the window since that reading (2026-11-04 to 2026-11-29), and does not repeat the
method sections of the earlier readings it lists. It reads only public sources, with the tools' own default clients. Nothing was dismissed, closed, patched or changed in any setting, no catalogue was
touched, nobody upstream was contacted, nothing was posted or commented anywhere, no issue was opened and nothing was installed on a developer machine.

**Result: one finding, four records of high severity on paths VSift uses, which this reading names and does not settle, so RQ-13 is not recorded `passed`.** The maintainer decided on 2026-11-29 that the fix ships in `0.3.0` itself, through a fourth candidate, `0.3.0-rc.4` ("rc.4, launch 0.3.0", which supersedes the same day's "Accept, then 0.3.1"; [L-261](known-limits.md#l-261), issue #645). The keyword `ffmpeg` found 177 records published
in the window (2026-11-09: 121; 2026-11-24: 44; 173 of them name FFmpeg's own code), and the FFmpeg 9.0 line took 965 commits after the pinned build (`n9.0.2-39-g7adfbe40dc`, 2026-10-31), released as **`n9.0.3` on 2026-11-28**. For 155 of
the 177 records the pinned build lacks the fix; for 147 of them the 9.0 line has it as an identical cherry-pick. **CVE-2026-125262** (High, 7.8: a heap buffer overflow in `libavcodec/lcevcdec.c`,
reached by LCEVC enhancement data embedded in an H.264 or HEVC stream) lies on VSift's H.264 and HEVC decoding **if the Linux and Windows builds link `liblcevc_dec`, which BtbN's build script
very probably makes them do** (an inference, as for `libaribb24` on 2026-11-04: no log prints the build's configure line). FFmpeg 9.0 applies LCEVC in its generic decode path when it is built with
the library (CVE-2026-125263's text says so). The fix is absent from the pinned build, and on `release/9.0` it is a cherry-pick whose patch differs from `master`'s. VSift's own macOS build links no
external library and is not affected. Three more High records reach decoders the probe may open on a file VSift accepts: **CVE-2026-125241** (a heap write in the FLIC decoder; MP4's `flic` and Matroska's `AFLC` can declare it) and **CVE-2026-125210 and -125211** (heap corruption in `libaribcaption`, which BtbN's script very probably links; Matroska's `S_ARIBSUB` can declare an ARIB caption stream). Each of the four is unfixed in the pinned build and fixed on the 9.0 line. Under RQ-13's pass rule each is a High on a supported path, so the planner ruled (2026-11-29) that the finding covers all four. The planner rules on its weight; the maintainer decides acceptance (decided 2026-11-29: fixed in `0.3.0-rc.4`, below). **Every other reading is clean or unchanged:** no advisory names a locked crate at its locked version;
GitHub's alert stores are empty; whisper.cpp v1.9.5, the speaker engine, ONNX Runtime 1.31.0, yt-dlp 2026.08.19 and Deno 2.9.7 have no new record that reaches VSift; the Node.js pins sit on the
security releases of 2026-11-10 and 2026-11-11. **The five FFmpeg records of L-227 are fixed on the 9.0 line now** (all five as identical cherry-picks, in `n9.0.3`) but not in the pinned build,
and the backport for CVE-2026-107678 (#351, L-144) is on `release/9.0` too.

## What changed in the tree since the last reading

Between `d44d71532967` (`v0.2.4-rc.1`, the tree of 2026-11-04) and `cbcca438269b` (`v0.3.0-rc.3`; `git diff v0.2.4-rc.1 v0.3.0-rc.3`, read 2026-11-29). This is the whole `0.3.0` cycle on top of
`0.2.4`'s release branch:

- **Rust crates.** `Cargo.lock` gains 11 third-party crates: `bzip2` 0.6.1 and `libbz2-rs-sys` 0.2.5 (the bzip2/tar reader of the managed installs), `ort` and `ort-sys` 2.0.0-rc.13, `ndarray`
  0.17.2, `matrixmultiply` 0.3.11, `rawpointer` 0.2.1, `portable-atomic` 1.15.0, `portable-atomic-util` 0.2.8 and `libloading` 0.9.0 (the OCR runner, `crates/vsift-ocr-runner`, a separate
  executable shipped through the managed `ocr` group), and `terminal_size` 0.4.4. Three move: **`rustix` 1.1.5 to 1.1.6** (RUSTSEC-2026-0486, #602), **`url` 2.5.8 to 2.5.9** (RUSTSEC-2026-0592,
  #615) and `form_urlencoded` 1.2.2 to 1.2.3. None is removed. `fuzz/Cargo.lock` gains `bzip2` and `libbz2-rs-sys` and moves `url` and `form_urlencoded` the same way, **but keeps `rustix` 1.1.5**
  (below). 297 distinct crate names are locked across the two files (284 from crates.io).
- **No workflow action pin moved** (the thirteen distinct pins are byte for byte those of 2026-11-04). New workflows: `engines.yml`, `online-links-live.yml`, `online-video-components-review.yml`.
- **The Node.js pins:** every test and check job 22.23.4 to **22.23.5**, the publish job 24.22.1 to **24.22.3**.
- **FFmpeg:** the Ubuntu pin is unchanged (BtbN `autobuild-2026-10-31-12-59`, `n9.0.2-39-g7adfbe40dc`, upstream `7adfbe40dcde`), catalogue revision `ubuntu-24.04-x86_64-2026-11-03-r4` to
  `-2026-11-21-r8`. **New:** a Windows catalogue (`windows-x86_64-2026-11-21-r6`) with BtbN's win64 LGPL build of the same commit, and a macOS catalogue (`macos-arm64-2026-11-21-r3`) with VSift's
  own static LGPL build of the same commit (`ffmpeg-macos-v9.0.2.39-r1`; `--disable-autodetect`, zlib and Apple's VideoToolbox and AudioToolbox only).
- **whisper.cpp** stays v1.9.5 (the build release `b5454` on Ubuntu); new are VSift's own Windows and macOS builds of v1.9.5 (`whisper-cli-windows-v1.9.5-r1`, `whisper-cli-macos-v1.9.5-r1`).
- **New optional engines (managed groups):** the OCR runner (`ocr-runner-v0.1.0-r1`) with **ONNX Runtime 1.31.0** from Microsoft's NuGet package and the PP-OCRv5 mobile models; the speaker
  group, **sherpa-onnx v1.13.8**'s diarization tool with the ONNX Runtime its archive bundles, pyannote segmentation 3.0 (revision `9403a690`) and TitaNet small; the online-links pair,
  **yt-dlp 2026.08.19** and **Deno 2.9.7** (Linux, managed; a person's own copies elsewhere).
- The Rust toolchain pin (1.99.1) and the worker image pin (`ubuntu@sha256:68ee22004a91...`) are unchanged.

**Between `v0.3.0-rc.2` and `v0.3.0-rc.3` nothing of the above moved** (`git diff --stat v0.3.0-rc.2 v0.3.0-rc.3 -- Cargo.lock fuzz/Cargo.lock .github rust-toolchain.toml deny.toml
crates/vsift-infrastructure/src/managed_catalogue.rs tools npm/vsift-cli/package.json` lists `Cargo.lock` and `fuzz/Cargo.lock` (14 `version` lines each, the workspace's own crates `0.3.0-rc.2` to
`0.3.0-rc.3`), `npm/vsift-cli/package.json` (the version and the three platform packages' versions) and `tools/vsift-agent-trials/tests/committed_freeze.rs` (a test's pinned digest). So the
hosted run on `v0.3.0-rc.2` reads this candidate's dependencies.

## How it was read

- **The hosted part:** `P14 scan reading`, run [45719455339](https://github.com/smormah/vsift/actions/runs/45719455339), dispatched on the tag `v0.3.0-rc.2` (`0372d2ad7baa`) with
  `version=0.3.0-rc.2` on 2026-11-25 at 23:11 UTC (success, ended 23:14 UTC); the maintainer waived the dispatch on `0.3.0-rc.3`'s tag on 2026-11-29, citing this run. **Read through its artifact**
  (`p14-scan-reading`, 128,666 bytes, nine files; its SHA-256 `33093e32...` equalled the digest GitHub's API names before it was opened; read in a scratch folder outside the repository and
  **deleted after the reading**).
- **By hand on 2026-11-29:** RustSec's history between the previous reading's database commit (`965bf9ad083b`, 2026-11-03) and `3eebb903ba6c` (2026-11-28); GitHub's alert stores, CodeQL
  analyses and advisory database (read-only `gh api`); the National Vulnerability Database's public interface (anonymous, `curl -q` with its default identifier, no key, requests spaced); FFmpeg's
  GitHub mirror and the ancestry tool (`tools/p14-campaigns/ffmpeg-ancestry.cjs`) over the 265 records the keyword finds published from 2026-06-01 or modified from 2026-11-04, against the pinned
  snapshot (`7adfbe40dcde`) and the head of `release/9.0` (`968749fb2612`, 2026-11-27); BtbN's build scripts and release listing (names and sizes only); whisper.cpp, sherpa-onnx and yt-dlp's
  releases and repository advisories; ONNX Runtime's NuGet catalogue entries (its GitHub repository answers 404, as since 2026-11-18); the Node.js release index; npm's registry (`npm view`); the
  Docker registry (an anonymous token and manifest reads); the Rust releases. `cargo deny` was not run again by hand: the hosted run's two reports stand. The saved responses are in a scratch folder
  outside the repository and are not committed.

## Source by source

| Source | What was read | Result | Disposition |
| --- | --- | --- | --- |
| Cargo | the hosted run's artifact | `advisories ok, bans ok, licenses ok, sources ok` for both lockfiles (`cargo-deny` 0.20.2); the advisory summary is 0 errors, 0 warnings, 0 notes, 0 helps; the workspace's 7 warnings are six duplicate versions (`base64`, `getrandom`, `io-lifetimes`, `r-efi`, `syn`, `windows-sys`) and the licence exception not encountered, the fuzz crate's 4 are duplicates; the published Linux executable (`vsift 0.3.0-rc.2 (0372d2ad7baa)`) needs `GLIBC_2.34` at most, `libssl.so.3` (`OPENSSL_3.0.0`), `libcrypto.so.3`, `libgcc_s.so.1`, `libm.so.6`, `libc.so.6` and the loader, as every earlier version | none needed |
| RustSec | the database between `965bf9ad083b` (2026-11-03) and `3eebb903ba6c` (2026-11-28): 191 commits; 180 advisory files added and 33 modified, naming 107 crates (among them `hickory-proto`, `hickory-net`, `heapless`, `wasmtime`, `openssl`, `russh`, `lettre`, `actix-http`, `zip`, `rustls`) | four locked crates are named: **`openssl`** (eight advisories, RUSTSEC-2026-0463 and -0473 to -0479, every one patched by 0.10.80 at the latest; locked 0.10.81), **`cap-primitives`** (RUSTSEC-2026-0482, patched `>= 4.0.3`; locked 4.0.3), **`url`** (RUSTSEC-2026-0592, patched `>= 2.5.9`; locked 2.5.9) and **`rustix`** (RUSTSEC-2026-0486, informational `unsound`, patched `>= 1.1.6`; `Cargo.lock` has 1.1.6, **`fuzz/Cargo.lock` still has 1.1.5**) | none for what ships; observation 2 for the fuzz lockfile |
| GitHub alerts | code-scanning (open, fixed, dismissed), Dependabot (open, fixed, dismissed, auto-dismissed) and secret-scanning (open, resolved) alerts of the default branch; CodeQL analyses | 0 in each state of each store; CodeQL's latest analysis of `main` (`5ea10e8ae15c`, 2026-11-29, CodeQL 2.27.6) has 0 results over 29 rules; the merge ref of #637 (the tagged commit's pull request) was analysed with 0 results. Of 176 analyses since 2026-11-04, 22 ended "unsuccessful execution", all on pull-request merge refs and each followed by a successful one. **One analysis had results:** on pull request 598 (`80cff936db84`, 2026-11-10), five `rust/cleartext-logging` warnings in a test file, `watch_output/tests.rs`; the next analysis of the same pull request had 0 | none needed |
| GitHub's advisory database (Rust) | the 17 advisories published and the 35 updated from 2026-11-04; lookups by crate and locked version for the 11 new crates, the three moved ones, `rustix` 1.1.5, `openssl` 0.10.81, `cap-primitives` 4.0.3 and `tokio` 1.53.3 | the published ones name, among others, `atomic-server` (critical): **none is a locked crate**; every lookup returns 0 (the method returns 8 for `openssl@0.10.77`, a known positive). The aliases of RUSTSEC-2026-0486 and -0592 are not in GitHub's global database (404) | none needed |
| Pinned actions | the advisories of the `actions` ecosystem updated from 2026-11-04; a lookup for each pinned action at its own version (`github/codeql-action` read from its `package.json` at the pin: 4.37.10) | the seven advisories name `tmatens/compose-lint` only; all lookups return nothing (two known positives return 1) | not affected |
| **whisper.cpp v1.9.5** and the models | the NVD for `whisper.cpp` and `ggml` modified from 2026-11-04; the project's releases and advisories; `src/whisper.cpp` at v1.9.5 | `whisper.cpp`: 0 records. `ggml`: six, all naming llama.cpp: its RPC server (CVE-2026-119052, -132615, -137567, the last critical 9.8; VSift's builds run no RPC server), its sampler (CVE-2026-134540) and `ggml_roll` and `ggml_acc_impl` in `ggml/src/ggml.c` (CVE-2026-138092, -138094; whisper.cpp v1.9.5 calls neither). **v1.9.6 was released on 2026-11-23**: no security note; its one bounds fix is in a Metal kernel, and VSift runs whisper.cpp with the GPU off (`-ng`). 0 repository advisories | no new finding. The residual of #322 stands |
| **ONNX Runtime 1.31.0** (the OCR runner) | the NVD keyword `onnxruntime` modified from 2026-09-01; NuGet's catalogue entries for `Microsoft.ML.OnnxRuntime` 1.31.0, 1.31.1 (2026-10-28) and 1.32.0 (2026-11-13) | 0 NVD records. NuGet marks no vulnerability on any of the three; their release notes name only the build (the project's GitHub home, where the notes were, still answers 404). Newer versions exist; what they change was **not readable** | no finding; the missing release notes are a gap (below) |
| **sherpa-onnx v1.13.8** (the speaker group) | the NVD keyword `sherpa-onnx` modified from 2026-09-01; the project's releases and repository advisories | **CVE-2026-108954** (Medium, 6.3, "up to 1.13.8", "Deferred"): `OfflineTransducerGreedySearchDecoder::Decode`, the transducer speech recogniser; VSift runs only the diarization tool, which does not use it. v2.0.1, v2.0.2 and v2.0.3 are newer; 0 repository advisories | not reachable; no new finding |
| **yt-dlp 2026.08.19** and **Deno 2.9.7** (online links) | yt-dlp's repository advisories and releases; the NVD keywords `yt-dlp` and `deno` modified from 2026-09-01 | yt-dlp: no advisory published in the window; the newest (2026-07-04) is fixed in 2026.7.4, before the pin; 2026.10.21, 2026.10.26 and 2026.11.23 are newer. The `yt-dlp` NVD records name other products. Deno: **CVE-2026-103473** (8.1, "Awaiting Analysis"): Deno 2.7.0 to 2.9.7 **on Windows**, `node:child_process` shell escaping; the managed Deno is the Linux build, and yt-dlp runs it for JavaScript challenges, not child processes. The other `deno` records name other products or versions before the pin | not reachable as installed; no new finding |
| **FFmpeg: the records** | the NVD keyword `ffmpeg`, published 2026-06-01 to 2026-11-29 and modified from 2026-11-04: 265 records | **177 published in the window** (2026-11-09: 121, 2026-11-24: 44, 2026-11-27: 7, five others): 173 name FFmpeg code (47 High, 86 Medium, 40 Low by the records' own scores) and four name other products that call FFmpeg (Active Storage twice, `ffmate`, `simple-thumbnail`) | below |
| **FFmpeg: ancestry** | the tool over all 265 against the pinned snapshot and `release/9.0`'s head | Of the 214 that name a fix commit: **46 fixed in both** snapshots, **154 absent from the pinned build and present on the 9.0 line** (an identical cherry-pick), **3 absent from the pinned build and a cherry-pick that differs on the 9.0 line** (CVE-2026-125262, LCEVC; -125072, the `mp3adu` decoder; -125173, `libxevd`), **11 absent from both** (CVE-2026-107660, -107675, -107695, -107697 and -107698, as classified before and unchanged; -125198 MediaCodec, -125208 and -125270 V4L2, -125243 JPEG-LS, -135733 the `zmq` filter: none in VSift's configuration). CVE-2026-96611 names a hash not on the mirror, as before. 51 name no commit. **Of the 177 in the window, the pinned build lacks the fix for 155 (36 High, 81 Medium, 38 Low)** | see the triage |
| **FFmpeg: what VSift reaches** | `crates/vsift-infrastructure/src/ffmpeg_media.rs` at the tag; FFmpeg's tag tables at the pinned commit (`isom_tags.c`, `riff.c`, `matroska.c`); BtbN's build scripts as they were on 2026-10-31 | VSift forces `-f mov` or `-f matroska` and `-protocol_whitelist file`; it decodes frames only of `h264`, `hevc`, `vp8`, `vp9`, `av1` and `mpeg4` and audio only of `aac`, `pcm_s16le`, `pcm_f32le`, `mp3`, `opus`, `vorbis` and `flac`; its filters are `select`, `showinfo`, `scale`, `format`, `aresample`, `atrim`, `asetnsamples` and `ashowinfo`, with fixed arguments; the probe may open the decoder of any declared stream. **On the decode path, unfixed in the pinned build:** CVE-2026-125262 (High, finding 1); CVE-2026-125263 (Medium: LCEVC dimensions against `max_pixels`, the same build condition); CVE-2026-125183 (Medium: HEVC PPS 3D extension, CPU, also in the probe); CVE-2026-125185 (Medium: film grain, a division by zero in HEVC and VVC); CVE-2026-125223 (Medium: a VP9 leak with slice threading); CVE-2026-125221 (Medium: FLAC parser recursion, a stack exhaustion when Matroska carries FLAC); CVE-2026-125224 (Medium: Vorbis parser CPU, in Matroska); CVE-2026-135724 (Medium: a NULL dereference in HEIF tile groups under allocation failure, the `mov` demuxer); CVE-2026-137076 (Low). **Through the probe only:** CVE-2026-125241 (High: FLIC, a heap write; `flic` in MP4 and `AFLC` in Matroska can declare it) and CVE-2026-125210 and -125211 (High: `libaribcaption`, which BtbN's script enables, reached by Matroska's `S_ARIBSUB`), all three in finding 1. **Not reachable:** the encoders, muxers, protocols, hardware paths (VAAPI, VDPAU, Vulkan, QSV, V4L2, MediaCodec, VideoToolbox encoding), the filters VSift does not use (CVE-2026-135739 in `vf_scale` needs a runtime command), the bitstream filters (CVE-2026-125269 needs `h264_metadata`), the demuxers VSift does not enable, and the big-endian and 32-bit records (CVE-2026-125181, -125213, -125214, -125222, -125227, -125251) | **finding 1** (CVE-2026-125262, -125241, -125210, -125211); observation 1 (the rest, a class) |
| **FFmpeg: the five records of L-227** (CVE-2026-120243 to -120247) | the ancestry tool; `release/9.0` | **all five fixes are on `release/9.0` as identical cherry-picks** (in `n9.0.3`, 2026-11-28); **none is in the pinned build** | L-227's fix is now available on the 9.0 line; the pin has not moved |
| CVE-2026-107678 (L-144, [#351](https://github.com/smormah/vsift/issues/351)) | `libavutil/encryption_info.c` on `release/9.0` since the pin | `ad1f8f6276` (2026-11-23, "avoid stack exhaustion freeing init info list") and `4173e5782c` (2026-11-24): the backport the earlier readings looked for is on the 9.0 line now; not in the pinned build | still not fixed in the pinned build; accepted for R0 (2026-10-10); a re-pin would carry it |
| CVE-2026-38350 (L-122, [#272](https://github.com/smormah/vsift/issues/272)) | `libswscale/output.c` on `release/9.0` since the pin | four commits of 2026-11-23 and -24 (odd widths in the 16-bit RGB functions, signed overflows in two full-chroma paths, the mono error-diffusion paths); whether any is the record's fix was **not established** (the record names no commit) | accepted (2026-10-05); the residual of L-122 stands |
| The `libaribb24` records (CVE-2026-112280, -112281) | the NVD records | unchanged ("Deferred", no fix commit) | unchanged; in L-227 |
| Runtime and build | Node.js (the release index), Rust, npm, the Docker registry | **Node.js: 22.23.5 (2026-11-11, security) and 24.22.3 (2026-11-10, security) are the newest releases of their lines and the pins.** npm: the pins carry npm 10.9.9 and 11.19.1; no advisory names them. **Rust 1.100.0 (2026-11-12) and 1.100.1 (2026-11-27) are newer than the pin 1.99.1; neither note names a security fix.** `ubuntu:24.04` now names `sha256:562111b88caa...`; the worker image pin `sha256:68ee22004a91...` is still served (one more image behind than on 2026-11-04) | observation 3 (the image pin, as before) |
| Inventory | the release's CycloneDX SBOM for the Linux executable against `cargo metadata` (the hosted artifact) | 167 library components; 168 crates resolved; the one difference is the root package `vsift-cli 0.3.0-rc.2`; none unresolved in the other direction | none needed. The SBOM lists the Rust graph only; the managed engines are not in it |
| npm | `npm view vsift-cli dist-tags` | `next` 0.3.0-rc.3, `latest` 0.2.4 | none needed |

## What it does not show, and what is weaker than it sounds

- **A reading of public records and public history, not a test of a binary.** Nothing ran FFmpeg on a crafted LCEVC stream; whether the pinned build overflows on one is not observed.
- **Whether BtbN's Linux and Windows builds link `liblcevc_dec` and `libaribcaption` is inferred** from BtbN's scripts as they stood on 2026-10-31 (`50-lcevcdec.sh` enables LCEVC for FFmpeg 8.0 and later on every target but Windows on ARM; `50-libaribcaption.sh` for FFmpeg after 6.0), not read from the build's configure line, which no hosted log prints and no build was downloaded to read.
- **LCEVC is applied by default, read from the source, not observed:** at the pinned commit, `libavcodec/decode.c` (lines 2148 to 2156) allocates the LCEVC context for every video decoder unless the caller's `export_side_data` includes `enhancements`, and then applies it to any frame that carries LCEVC side data. So a build that links `liblcevc_dec` applies it to H.264 and HEVC frames VSift decodes. Setting `-export_side_data enhancements` as an input option would export the data instead of applying it, by the same lines; that is read, not tested.
- **The 9.0 line's fix for CVE-2026-125262 is a cherry-pick whose patch differs** from `master`'s; whether it is complete was not read.
- **The reachability of the probe-only decoders rests on source and tag tables,** as L-227's does; whether the probe decodes a frame of a FLIC or an ARIB caption stream with VSift's arguments was not observed.
- **ONNX Runtime's release notes were not readable** (its GitHub home is gone); 1.31.1 and 1.32.0 are newer than the pin and what they fix is unknown. The sherpa-onnx archive's bundled ONNX Runtime version was not read.
- **The freshest records are the least analysed:** most of the 177 are "Analyzed" by the CNA's own scores within days of publication; some are "Undergoing" or "Awaiting Analysis".
- **Gaps carried over:** the worker image's packages are unscanned; the Windows and macOS executables' system libraries were not read; the native tools are not in the SBOM or in `cargo deny`.
- **A status, not a review of every alert:** zero alerts in an empty store shows no alert was raised, not that the code is free of findings.

## Triage record

Nothing was opened as an issue and no register entry was added by the reading: the finding was for the planner to rule on and the maintainer to accept or not (brief C10a). **Decided 2026-11-29:** first "Accept, then 0.3.1", then "rc.4, launch 0.3.0", which supersedes it: the stable is cut from `0.3.0-rc.4`, which re-pins FFmpeg to BtbN's 9.1 month-end build of 30 Nov 2026 (BtbN no longer builds the 9.0 line), with the macOS engine rebuilt from the same commit. Its register entry is [L-261](known-limits.md#l-261), and its issue (#645) is filed by the coordinator after the maintainer has seen it.

| Finding | Issue | Severity | Disposition |
| --- | --- | --- | --- |
| **Finding 1 (new): four High FFmpeg records on paths VSift uses, unfixed in the pinned build.** CVE-2026-125262: a heap buffer overflow in LCEVC decoding, on the H.264 and HEVC frame path. CVE-2026-125241: a heap write in the FLIC decoder, through the probe. CVE-2026-125210 and -125211: heap corruption in `libaribcaption`, through the probe | #645 | **High** (the records' 7.8, 7.0, 7.0 and 7.0) | **Not settled here.** All four are fixed on the 9.0 line (`n9.0.3`): -125262 as a cherry-pick whose patch differs from `master`'s, the other three as identical cherry-picks. The Linux and Windows builds very probably link `liblcevc_dec` and `libaribcaption` (an inference from BtbN's scripts); the macOS build links neither, and the FLIC decoder is internal, so -125241 reaches all three systems' builds through the probe. VSift decodes H.264 and HEVC frames, and probes, in a bounded child process with forced demuxers. The planner's position (2026-11-29): `0.2.4`, npm `latest`, pins the identical build, so holding `0.3.0` protects nobody; the maintainer decides. RQ-13 stays open until then. **Decided 2026-11-29:** "rc.4, launch 0.3.0" (superseding "Accept, then 0.3.1"): fixed in `0.3.0-rc.4` by a re-pin to BtbN's 9.1 month-end build; RQ-13 is not `passed` for `0.3.0-rc.3` ([L-261](known-limits.md#l-261)) |
| **Observation 1 (new): the FFmpeg 9.0 line moved 965 commits past the pin, released as `n9.0.3`** | none | Medium to High by the records' scores | the pinned build lacks the fixes of 155 of the window's 177 records; those on VSift's paths are Medium or Low but for the four of finding 1 (above). The fixes of L-227's five records and of CVE-2026-107678 (#351) are on the 9.0 line now. **For the planner:** whether a re-pin to a 9.0.3 build belongs before the stable (a catalogue change: a new candidate) or after it (decided 2026-11-29: before it, in `0.3.0-rc.4`, on the 9.1 line, since BtbN no longer builds 9.0) |
| L-227: CVE-2026-120243 to -120247 | [#272](https://github.com/smormah/vsift/issues/272) | low in the register; the CNA's 6.8 | **the fixes are on the 9.0 line** (identical cherry-picks), not in the pinned build; open, owner `0.3.0` |
| CVE-2026-107678 | [#351](https://github.com/smormah/vsift/issues/351) | medium | accepted for R0 (L-144); the backport is now on `release/9.0`; not in the pinned build |
| CVE-2026-38350 | [#272](https://github.com/smormah/vsift/issues/272) | high (the record's) | accepted (L-122); unchanged |
| **Observation 2 (new): `fuzz/Cargo.lock` keeps `rustix` 1.1.5** (RUSTSEC-2026-0486, informational `unsound`, the xattr functions) | none | information / low | the fuzz harness only, nothing ships from it, and no VSift code calls those functions; `Cargo.lock` has the fix (#602). For the planner's intake: move the fuzz lockfile on `main` |
| Observation 3: the worker image pin is two images behind `ubuntu:24.04` | none | information / low | test, trial and offline-install images only, as ruled on 2026-11-04 |
| CVE-2026-108954 (sherpa-onnx) and CVE-2026-103473 (Deno on Windows) | none | medium and high (the records') | not reachable as VSift installs and runs them |
| No other new finding on 2026-11-29 | none | n/a | none needed |

## The requests made (nothing personal went out)

Each was a read-only `GET` or `HEAD`, made with the client's own default identifier, with no key, no account, no cookie and no contact detail; no service asked for one. **The National Vulnerability
Database** (`services.nvd.nist.gov`): 9 requests, spaced seven seconds apart. **NuGet** (`api.nuget.org`): 6. **The Node.js project** (`nodejs.org`): 1. **The Docker registry**: 1 anonymous token
request and 2 manifest reads for `ubuntu` (no layer was downloaded). **npm's registry**: 2 `npm view` commands. **GitHub** (`gh api`, GitHub's own authentication, as in the earlier readings):
several hundred read-only calls (this repository's alerts, analyses, runs and the hosted run's job log, the advisory database, RustSec's history and eleven advisory files, the ancestry tool's
commit and compare reads on `FFmpeg/FFmpeg`, BtbN's scripts and releases, whisper.cpp, sherpa-onnx, yt-dlp, `github/codeql-action`, `rust-lang/rust`), and the one artifact of the hosted run
(128,666 bytes, digest checked, deleted after the reading). Nothing was written anywhere.

## Repeating it

`0.3.0-rc.4` runs `P14 scan reading` on its own tag and gets a short dated reading against this one, as `0.2.4` did with run 41942985392; so does the stable (RQ-13 is `repeat`). Then the read-only calls above over the
window since this reading. For the FFmpeg rows, run the ancestry tool against the pinned snapshot and the head of `release/9.0`, and read VSift's own arguments and allow-lists before calling a
record reachable; a build script's `ffbuild_enabled` is the best evidence of linkage short of the build's configure line. Look up a pinned action's advisories by its own version, compare both
lockfiles (the fuzz one too) with RustSec, compare the Node.js pins with the newest security release of their line, and compare the worker image pin with the digest `ubuntu:24.04` names.

## Addendum, 2026-11-30: the re-pin's fix check and the new build's reach (W10, for `0.3.0-rc.4`)

This addendum is read for the re-pin that fixes finding 1. It is not a new reading of the window. `0.3.0-rc.4`'s own
reading, on its tag, repeats the whole method against this one.

**The build.** BtbN's month-end release `autobuild-2026-11-30-12-45` (published 2026-11-30 12:46:47Z) was made by its
scripts at `c749f2e6531e`, from FFmpeg `b19b76de5528` (`n9.1-7-gb19b76de55`, on `release/9.1`, 2026-11-27). Its assets
are `…-linux64-lgpl-9.1.tar.xz` (58,722,972 bytes) and `…-win64-lgpl-9.1.zip` (178,485,182 bytes). macOS gets VSift's own
build of the same commit (`ffmpeg-macos-v9.1.0.7-r1`).

**How the fixes were checked.** The NVD keyword `ffmpeg` was read with three anonymous requests (curl's default client,
no key, seven seconds apart), using this reading's window extended to 2026-11-30. That gave 267 records: this reading's
265, plus CVE-2025-71475 and -71476, published 2026-11-29 and fixed in every snapshot. The ancestry tool compared each
record's fix against four snapshots: the old pin (`7adfbe40dcde`), `release/9.0`'s head (`968749fb2612`), `n9.0.3`
(`76c070aa057b`) and the new commit.

| Row | Result on the new build (`b19b76de55`) |
| --- | --- |
| **Finding 1, the four High records** | All four are fixed by **identical** cherry-picks: CVE-2026-125262 of `fd6dfa613a` (on `n9.0.3` its patch **differs** from `master`'s), CVE-2026-125241 of `27f612b306`, -125210 of `7c06aea6f0` and -125211 of `4ec127c826` |
| **All 267 records** | 215 name a fix commit on the mirror. 211 of those are fixed in the new build, against 209 in `n9.0.3` and 52 in the old pin. 2 are fixed only in the new build: CVE-2026-107675 (`libssh` sftp) and -125198 (MediaCodec). 4 are fixed nowhere, as before, and none is in VSift's configuration: CVE-2026-125208 and -125270 (V4L2), -125243 (JPEG-LS), -135733 (`zmq`). 51 name no commit, and CVE-2026-96611's commit is not on the mirror |
| **No fix lost** | The tool lists eight fix commits as present in the old pin and `n9.0.3` but absent from the new build (records CVE-2026-70628 to -70632, -107660, -107695, -107697). Each is `release/9.0`'s cherry-pick of a `master` commit. Each `master` original is an ancestor of the new commit with an **identical** patch (files and hunks, line numbers dropped), and none is reverted (a GitHub commit search for "reverts commit <hash>" finds only the commit itself). The other absent hashes are `release/8.x` and `7.1` copies of fixes that every snapshot has |
| **CVE-2026-107678 ([L-144](known-limits.md#l-144), #351)** | **Fixed.** Its three fix commits (`969c7eb09198`, `d1434518fbd0`, `71403a21b02a`) are ancestors of the new commit and `diverged` from the old pin |
| **[L-227](known-limits.md#l-227)'s five records** (CVE-2026-120243 to -120247) | **Fixed:** all six fix commits are ancestors. The two `libaribb24` records name no commit and are unchanged |
| **[L-122](known-limits.md#l-122)** (CVE-2026-38350) | Unchanged: `86ddc8b438` is an ancestor. `libswscale/output.c` has four later fixes (`beb7168452`, `c44b37b037`, `76226ce696`, `15d9f370d3`: two signed overflows, a store past an odd width, and the mono paths' last byte). The tie stays by elimination |

**What the Linux and Windows builds link**, read from BtbN's scripts at `c749f2e6` and confirmed by each build's own
configure line. `P06 Ubuntu candidate smoke` run 46456681933 and `P06 Windows candidate smoke` run 46456689497 print it. Against
the earlier build's (run 41699004066), it adds `--enable-libcurl` and turns `--enable-libzvbi` into `--disable-libzvbi`, and
changes nothing else besides the version date.
- **Still linked:** `liblcevc_dec` (`e295d843`), `libaribcaption` (`d59c9d64`), `libaribb24` (`5e9be272`, unchanged)
  and `libdav1d` (`6c7bee68`).
- **Dropped:** `libzvbi`, which BtbN builds only for nonfree variants since 2026-11-07.
- **Newly linked: `libcurl`**, with `nghttp2`, `nghttp3`, `ngtcp2`, `libpsl` and OpenSSL. BtbN enables it for FFmpeg
  newer than 9.0. It is the backend of 9.1's new `libcurl` protocol.
  - **Versions:** curl `d999cc6c6b` (2026-11-17, 427 commits after `curl-8_23_0`), nghttp2 `c785bf23f9` (after
    v1.71.0), nghttp3 `e06a63ac6a` (after v1.19.0), ngtcp2 `9595a0dda7` (after v1.26.0), libpsl `88331dae18` (after
    0.23.3) and OpenSSL `openssl-3.6.5` (2026-09-29, the newest of the 3.6 line).
  - **Records read:** the NVD keywords `libcurl` (published from 2026-10-01: eight curl records of 2026-10-20 about
    proxies, Schannel, `libssh2`, FTP, IMAP, POP3, SMTP, TFTP, MIME and URLs; three name other products) and `openssl`
    (published from 2026-09-29: 47, the OpenSSL ones about TLS, QUIC, DTLS, CMS, X.509 and EVP encoding).
  - **Not reachable:** every one of them needs a network protocol, a certificate or a crypto call by the application.
    VSift passes `-protocol_whitelist file` before every input. The probe is at `ffmpeg_media.rs:226`, the frame command
    at `:324`, the visual samples at `:539`, the PCM decode at `:606` and the evidence listing at
    `ffmpeg_media/evidence.rs:510`, and `tests/ffmpeg_input_arguments.rs` pins all five. The online-links join's two
    inputs are at `page_acquisition.rs:566`. So FFmpeg opens no curl-backed protocol for VSift, and no residual is
    proposed.
  - **One gap:** the online-links join at `page_acquisition.rs:566` passes `-protocol_whitelist file`, but no test pins
    it. A test for it is a follow-up after the stable, by the planner's ruling of 2026-11-29.

**The second LCEVC carrier.** FFmpeg 9.1's command-line tool merges a separate LCEVC track into the mapped base stream by
itself (`fftools/ffmpeg_demux.c`, "dual track LCEVC handling").
- **How it reaches VSift:** when an MP4 has an LCEVC track that refers to a base video track with `sbas`, and VSift maps
  that base stream (`-map 0:<index>`), the tool feeds both tracks through the `lcevc_merge` bitstream filter to the H.264
  or HEVC decoder. No option controls it. So in 9.1, LCEVC reaches VSift's frame decoding by two carriers: embedded data,
  as in 9.0, and a second track.
- **The fix covers it:** CVE-2026-125262's fix is in the decoder both carriers reach. This is attack surface, not a known
  flaw.
- **The side-data option:** `-export_side_data enhancements` would cover both carriers. With it, the video decoder
  never creates its LCEVC context (`libavcodec/decode.c`: `ff_lcevc_alloc` runs only without
  `AV_CODEC_EXPORT_DATA_ENHANCEMENTS`), and the merged track reaches that same decoder. VSift does not pass it: no
  `export_side_data` or `enhancements` argument appears in `ffmpeg_media.rs` or `ffmpeg_media/`. So LCEVC is applied on
  both paths, with the fix in.
- **Frame size:** an enhanced frame can come out larger than the probed size. VSift's frame paths compare sizes and
  fail with a typed error, as with embedded LCEVC in 9.0.

**Will 9.1's output parse?** From the source read, yes:
- The `ffprobe` JSON writer, `vf_showinfo.c` and `af_ashowinfo.c` produce what `ffmpeg_media.rs` and `evidence.rs` read.
- 9.1's new "explicitly selected" rule for `-show_entries` drops `programs` and `stream_groups` from `stream=`. VSift
  reads neither: they appear nowhere in `ffmpeg_media.rs` or `ffmpeg_media/`.

The pinned binaries are then run through VSift on hosted runners, listed in the pull request.

**The requests made:** the NVD five times (three for `ffmpeg`, one each for `libcurl` and `openssl`), anonymous, with
curl's default client and no key, spaced seven seconds apart. GitHub through `gh api` for the ancestry, commits,
compares, releases and BtbN's scripts (names, sizes and digests only). Nothing was downloaded to a development machine,
and nothing personal went out.
