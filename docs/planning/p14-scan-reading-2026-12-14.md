# P14 scan reading, 2026-12-14 (RQ-13, R-SEC03), for the release candidates 0.4.0-rc.1 and 0.4.0-rc.2

Status: a dated record of what was read on 2026-12-14, for both candidates of `0.4.0`: `0.4.0-rc.1` (tag `v0.4.0-rc.1`, object `d0c591b6`, at `8cb9fa948675`, published 2026-12-10 by
Release run 48161216997) and `0.4.0-rc.2` (tag `v0.4.0-rc.2`, object `a5293874`, at `01152186331c`, published 2026-12-12 by Release run 48986253572). **The stable `0.4.0` is cut from
`0.4.0-rc.2`** (the maintainer's decision "Ship 0.4.0, fix in 0.4.1"). No dated reading was written for `0.4.0-rc.1`'s round, so this one covers both candidates. It is a reading against
[`p14-scan-reading-2026-12-02.md`](p14-scan-reading-2026-12-02.md), the last accepted reading, and the stable `0.3.0`'s short reading of the same day (run 46950770850, in
[`release-0.3.0.md`](release-0.3.0.md)). It repeats their methods over the window from those sources to this day (2026-12-02 to 2026-12-14). It is longer than a candidate's short reading because
`0.4.0` brings new bytes: the MCP server's dependency tree (`rmcp` 3.12.1 and the crates it brings) and `serde_json` 1.0.157. It reads only public sources, with the tools' own default
clients. Nothing was dismissed, closed, patched or changed in any setting, no catalogue was touched, nobody upstream was contacted, nothing was posted or commented anywhere, no issue was
opened and nothing was installed on a developer machine.

**Result: no new High or critical finding in anything VSift ships or runs.** The hosted runs on both tags computed the same figures, apart from the version line. Against the 2 Dec run, they
differ only where the tree moved: the SBOM grew by the MCP server's crates, and `cargo deny` now warns of four yanked crates (`pin-project-lite` 0.2.17, as at the stable `0.3.0`, and
`serde`, `serde_core` and `serde_derive` 1.0.229, yanked on 2026-12-08). Neither yank comes with an advisory. **The sixteen new crates carry no advisory against their locked versions:** `rmcp`'s
four RustSec and five GitHub advisories are all fixed in 3.9.0 or earlier, and all concern its HTTP transport or OAuth client, which VSift does not build. `serde_json` 1.0.157 is patched for
RUSTSEC-2026-0649, -0650 and -0659. **FFmpeg:** 34 records were published in the window. The one High record that names a decoder VSift can reach, CVE-2026-145314 (`mpeg12dec`), is fixed
in the pinned commit `b19b76de5528`. Ten High records among 28 in `libavfilter` are not fixed in the pinned build, and each names a filter VSift never builds into a graph (below).
**The Node.js pins are behind (observation 1):** Node.js 22.24.0 and 24.24.0 (2026-12-07) are security releases that fix four High records. The pins, 22.23.5 in every test and check job
and 24.22.3 in the publish job, are older. Node.js runs in CI and in the publish job only, nothing VSift ships contains it, and none of the four is reachable from those jobs. The planner
ruled it an observation, not a stop (2026-12-14). Five observations follow, none a finding. **RQ-13 is `passed` for `0.4.0-rc.2`; the maintainer accepted this reading on 2026-12-14** ("Accept it", the answer to the coordinator's question "Do you accept the 0.4.0 security scan reading: accept it, or not yet?", typed in the coordinator's chat at about 04:22 UTC; recorded by the stable commit of `0.4.0`).

## What changed in the tree since the last reading

Between `4fed0a5b8d9b` (`v0.3.0`, the stable, whose reading is of 2026-12-02) and `01152186331c` (`v0.4.0-rc.2`): `git diff v0.3.0 v0.4.0-rc.2`, read 2026-12-14. Between `v0.4.0-rc.1` and
`v0.4.0-rc.2`, no third-party crate, catalogue, pin or engine moved. Both lockfiles changed only in the workspace's own version lines.

| What | Moved? | What git shows |
| --- | --- | --- |
| `Cargo.lock` | **yes: the MCP server's tree and `serde_json`** | 16 crates added, all brought by `rmcp` (the table below), `serde_json` 1.0.151 to 1.0.157 (window fix #690), the new workspace crate `vsift-mcp`, and the workspace's version lines. 310 crate names (297 from crates.io), against 293 (281) at `v0.3.0`. No crate removed and no other third-party version moved |
| `fuzz/Cargo.lock` | **`serde_json` and version text only** | `serde_json` 1.0.151 to 1.0.157 and the workspace crates' version lines; 197 names (191 from crates.io), unchanged |
| The catalogues (`managed_catalogue.rs`) | **yes: the larger speech model (#659)** | Ubuntu `ubuntu-24.04-x86_64-2026-11-30-r9` to `-2026-12-03-r10`, Windows `windows-x86_64-2026-11-30-r7` to `-2026-12-03-r8`, macOS `macos-arm64-2026-11-30-r4` to `-2026-12-03-r5`. They add the reviewed `small` and `small_q5_1` whisper.cpp models (Hugging Face revision `5359861c739e`, 487,601,967 and 190,085,487 bytes) and the `speech_small` group. **FFmpeg (BtbN `autobuild-2026-11-30-12-45`, `n9.1-7-gb19b76de55`; macOS `ffmpeg-macos-v9.1.0.7-r1`), whisper.cpp, the `base` models, ONNX Runtime, the speakers engine, yt-dlp and Deno did not move** |
| The workflows and action pins | **one action pin** | `EmbarkStudios/cargo-deny-action` v2.1.1 (`3c634983`) to v2.1.5 (`bb119f76`) in `security.yml` (#647). The other changed workflows (nightly, P07, P13 managed smoke, P14 real media, P16 OCR runner) use the 12 pins they already used. 13 distinct pins, as at `v0.3.0` |
| The Node.js pins | no | 22.23.5 in every test and check job, 24.22.3 in the publish job |
| The worker image digest | no | `ubuntu@sha256:68ee22004a91...` (and the second pin `a61567bd3182...`, unchanged) |
| The Rust toolchain | no | 1.99.1 |
| whisper.cpp | no | v1.9.5 (`b5454` on Ubuntu; VSift's own Windows and macOS builds `whisper-cli-*-v1.9.5-r1`) |
| FFmpeg and the engine recipes (`tools/engines/`) | no | as on 2026-12-02 |

**The new crates** (`Cargo.lock` at `v0.4.0-rc.2`; licences as each crate's manifest declares them, which `cargo deny` reads and accepts, `licenses ok`; advisories from RustSec and GitHub's
advisory database, read 2026-12-14):

| Crate | Version | Brought by | Licence | Advisories against this version |
| --- | --- | --- | --- | --- |
| `rmcp` | 3.12.1 | `vsift-mcp` | Apache-2.0 | none. RustSec has four (RUSTSEC-2026-0189, fixed in 1.4.0; -0457, fixed in 3.7.0; -0461, fixed in 3.6.0; -0462, fixed in 3.9.0); GitHub has five (GHSA-89vp-x53w-74fx, -33f5-2c5q-wgwj, -9pj6-vhgr-3mwh, -c9xm-49cp-xcr9, fixed by 2.0.0; -9g45-5xwm-f3wc, fixed in 2.1.0). All concern the Streamable HTTP transport or the OAuth client; `vsift mcp` serves over standard input and output only. 3.13.0 (2026-12-09) names no security fix |
| `schemars`, `schemars_derive` | 1.2.3 | `rmcp` | MIT | none |
| `serde_derive_internals` | 0.30.0 | `schemars_derive` | MIT OR Apache-2.0 | none |
| `dyn-clone` | 1.0.20 | `schemars` | MIT OR Apache-2.0 | none |
| `jiff`, `jiff-core`, `jiff-static` | 1.1.0 | `rmcp` | Unlicense OR MIT | none |
| `pastey` | 0.2.3 | `rmcp` | MIT OR Apache-2.0 | none |
| `thiserror`, `thiserror-impl` | 2.0.21 | `rmcp` | MIT OR Apache-2.0 | none |
| `tokio-util` | 0.7.20 | `rmcp` | MIT | none |
| `tracing-attributes` | 0.1.31 | `tracing`, with the feature `rmcp` turns on | MIT | none |
| `unicode-normalization` | 0.1.26 | `rmcp` | (MIT OR Apache-2.0) AND Unicode-3.0 | none |
| `tinyvec` | 1.13.3 | `unicode-normalization` | Zlib OR Apache-2.0 OR MIT | none |
| `uuid` | 1.29.3 | `rmcp` | Apache-2.0 OR MIT | none |
| `serde_json` (moved) | 1.0.157 | the workspace | MIT OR Apache-2.0 | none: RUSTSEC-2026-0649 and -0650 (patched in 1.0.157) and -0659 (patched in 1.0.156), all dated 2026-12-06. GitHub's database has no `serde_json` advisory |

So the hosted runs on these tags read the dependencies that ship. The new surface is a Rust tree; no engine moved.

## How it was read

- **The hosted part:** `P14 scan reading` on each tag, one job each, both successful:
  - [48550086897](https://github.com/smormah/vsift/actions/runs/48550086897), dispatched on `v0.4.0-rc.1` (`8cb9fa948675`) with `version=0.4.0-rc.1` on 2026-12-10 at 12:52 UTC (ended 12:54 UTC);
  - [48994504951](https://github.com/smormah/vsift/actions/runs/48994504951), dispatched on `v0.4.0-rc.2` (`01152186331c`) with `version=0.4.0-rc.2` on 2026-12-12 at 15:57 UTC (ended 15:58 UTC).

  **Read through their artifacts** (`p14-scan-reading`, 145,355 and 145,345 bytes, nine files each). Each one's SHA-256 (`dacb19f6...` and `58b94071...`) equalled the digest GitHub's API names
  before it was opened. They were read in a scratch folder outside the repository and **both were deleted after the reading** (2026-12-14, 03:14 UTC).
- **By hand on 2026-12-14:** RustSec's history from the 2 Dec reading's database commit (`9f3c50ad6a9b`, 2026-12-02) to `9af89d8dc6de` (2026-12-11), 41 commits; GitHub's alert stores, CodeQL
  analyses and advisory database (read-only `gh api`); the National Vulnerability Database's public interface (anonymous, `curl -q` with its default identifier, no key, requests spaced seven
  seconds apart); FFmpeg's GitHub mirror and the ancestry tool (`tools/p14-campaigns/ffmpeg-ancestry.cjs`) over the records the keyword finds published (34) or modified (42) from 2026-12-02,
  against the pinned commit `b19b76de5528`; `release/9.1` compared with that commit; curl's own advisory list (`curl.se/docs/vuln.json`) and OpenSSL's vulnerability list; the releases and
  repository advisories of whisper.cpp, sherpa-onnx, yt-dlp, Deno, ONNX Runtime and the MCP Rust SDK (`rmcp`'s home); ONNX Runtime's NuGet registration; the Node.js release index and the
  notes of 22.24.0 and 24.24.0; Rust's releases; npm's registry (`npm view`, no login, empty npm configuration); the Docker registry (an anonymous token and manifest reads); and `serde`'s
  releases. `cargo deny` was not run again by hand: the hosted runs' reports stand. The saved responses are in a scratch folder outside the repository and are not committed.

## Source by source

| Source | What was read | Result | Disposition |
| --- | --- | --- | --- |
| Cargo (the hosted runs) | the artifacts | `advisories ok, bans ok, licenses ok, sources ok` for both lockfiles on both tags (`cargo-deny` 0.20.2). The advisory summary is 0 errors and **4 warnings, all `yanked`:** `pin-project-lite` 0.2.17 (yanked on 2026-12-02, already seen by the stable `0.3.0`'s run 46950770850) and `serde`, `serde_core` and `serde_derive` 1.0.229, **new**, in both lockfiles. The workspace's 11 warnings are those four, six duplicate versions (`base64`, `getrandom`, `io-lifetimes`, `r-efi`, `syn`, `windows-sys`) and the licence exception not encountered; the fuzz crate's 8 are the four and four duplicates (`base64`, `io-lifetimes`, `syn`, `windows-sys`). **rc.1's and rc.2's reports are identical but for the workspace's version text.** Against 46802408857 (2 Dec): the four yanked warnings are the difference; the duplicates are the same six and four | observation 2 |
| The published executable (the hosted runs) | the artifacts | `vsift 0.4.0-rc.1 (8cb9fa948675)` and `vsift 0.4.0-rc.2 (01152186331c)`, installed from the registry as `@vsift/linux-x64`. Each needs `GLIBC_2.34` at most, `libssl.so.3` (`OPENSSL_3.0.0`), `libcrypto.so.3`, `libgcc_s.so.1`, `libm.so.6`, `libc.so.6` and the loader. **Equal to 46802408857's** but for the version line | none needed |
| Inventory (the hosted runs) | the release's CycloneDX SBOM for the Linux executable against `cargo metadata` | 186 library components and 187 crates resolved on both tags. The one difference is the root package (`vsift-cli 0.4.0-rc.1`, `vsift-cli 0.4.0-rc.2`); none is unresolved in the other direction. Against 46802408857 (167, 168, the root): 19 more on each side. Fifteen of the sixteen new crates are in the SBOM (not `jiff-static`, a compile-time macro crate), with `vsift-mcp`; the other three were not identified by name | none needed. The SBOM lists the Rust graph only; the managed engines are not in it |
| RustSec | the database between `9f3c50ad6a9b` (2026-12-02) and `9af89d8dc6de` (2026-12-11): 41 commits; 45 advisory files added and 7 modified, across 26 crates (`ark-crypto-primitives`, `aws-smithy-json`, `bcrypt`, `calamine`, `compress-tools`, `cookie`, `crypto-bigint`, `datadog-opentelemetry`, `gotatun`, `hipstr`, `lettre`, `libz-sys`, `ordered_hash_map`, `oxml`, `p521`, `pqcrypto-falcon`, `pqcrypto-mldsa`, `sequoia-openpgp`, `serde_json`, `smartstring`, `starship`, `static-alloc`, `wasmtime`, `wasmtime-wasi-http` among them) | **only `serde_json` is locked**, and 1.0.157 is patched for its three (above). `fuzz/Cargo.lock` still has `rustix` 1.1.5 (RUSTSEC-2026-0486, already known); nothing else is new | none for what ships; observation 2 of 2026-11-29 stands |
| GitHub alerts | code-scanning (open, fixed, dismissed), Dependabot (open, fixed, dismissed, auto-dismissed) and secret-scanning (open, resolved) alerts; CodeQL analyses since 2026-12-02 | 0 in each state of each store. 81 analyses since 2026-12-02, all with 0 results: `main` and the merge refs of 29 pull requests, the cuts of both candidates (#686, #708) and the window fixes (#690, #700, #701, #706) among them. Two, on #681's merge ref, ended "unsuccessful execution". The newest is CodeQL 2.27.6, 29 rules | none needed |
| GitHub's advisory database | Rust advisories published or updated from 2026-12-02; `actions` advisories updated from 2026-12-02; each new crate by name | Rust: 13 (`crw-renderer`, `apollo-router` and `apollo-federation`, `gotatun`, `fulgur`, `bcrypt`, `ammonia`, `wasmtime`, `rsa`); **none names a locked crate.** Actions: one, GHSA-q5pw-pp6j-mvfc (`Samsung/CredSweeper`), not used. By name: only `rmcp` has advisories (above) | none needed |
| **FFmpeg: the records** | the NVD keyword `ffmpeg`, published 2026-12-02 to 2026-12-14 (34 records) and modified in the same window (42) | 33 of the 34 published name FFmpeg itself: CVE-2026-144455 (LoongArch YUV conversion, Medium), -144456 (NULL dereference, Medium), **-145314 (the MPEG-1/2 video decoder, High 7.2)**, -150003 and -150646 (`libswscale`, Medium), and 28 in `libavfilter` from 2026-12-13 (CVE-2026-151018 to -151045, 10 High, 16 Medium, 2 Low, "Undergoing Analysis"). The other names another product (MediaChips, CVE-2026-148127), as does one modified record (`ffmate`, CVE-2026-136124). The modified set adds CVE-2026-137905 to -137911, all fixed in the pinned commit | below |
| **FFmpeg: ancestry** | the tool over both sets against `b19b76de5528`; `release/9.1` compared with it | **Fixed in the pinned commit:** CVE-2026-145314 (both fix commits, `9b7ca3b71d` and `f1a000d41f`, are ancestors), -144455, -144456, and -137905 to -137911 (four ancestors, three identical cherry-picks). **Not fixed (absent):** the 28 `libavfilter` records; none names a filter VSift uses (the section below). **Name no commit:** CVE-2026-150003 and -150646 (`libswscale`, below) and the two other products. **`release/9.1` has 27 commits after the pin** (2026-12-03 to 2026-12-09, head `0cad0744d7b8`): audio decoders that now reject a missing or invalid sample rate (`alac`, `qdm2`, `imc`, `mpegaudiodec`'s AHX, `ws-snd1`, `vima`, `libspeexdec`) or set a default (`ra144`, `ra288`, `sipr`, `siren`, `bmvaudio`), an HEVC flush fix, the CAF demuxer (seven commits) and the AV1 Annex B demuxer. No record names any of them | observation 3 |
| **FFmpeg: `libswscale`** | the records' text; VSift's filter graphs at the tag | CVE-2026-150003 (Medium 6.8): a NULL dereference in `gamut_from_colorspace()` (`cms.c`) during 3D LUT colour mapping, reached with crafted input such as an AV1 file with unassigned `color_primaries` 13 to 21. VSift's frame graphs end in `scale` and `format`, so that it is reachable is **not excluded**; its effect is a crash of the FFmpeg child process, which VSift reports as a failed call. CVE-2026-150646 (Medium 6.8) needs control of the bicubic scaler's parameters; VSift sets `flags=area` and no parameter | observation 4 |
| L-261's four records, CVE-2026-107678, L-227, L-122 | the 2 Dec reading | unchanged: the pinned commit has not moved | as on 2026-12-02 |
| **The new surface: the MCP server's crates** | RustSec, GitHub's advisory database and the MCP Rust SDK's repository advisories and releases | the table above: nothing against the locked versions. The SDK's repository has no advisory published since 2026-12-02 | none needed |
| **The `libcurl` surface of the FFmpeg build** | curl's advisory list; OpenSSL's vulnerability list; the NVD keywords `libcurl`, `curl`, `openssl`, `nghttp2`, `nghttp3`, `ngtcp2` and `libpsl` | curl published 19 records on 2026-12-09, all fixed in 8.24.0: 14 Low, 5 Medium. The build's curl (`d999cc6c6bb1`, after 8.23.0, before 8.24.0) may carry some of them. OpenSSL's newest advisory is still that of 2026-12-01 (its CVE-2026-123780, 4.x only, is now scored 7.5 by the NVD). The NVD records for the other keywords name other products (Guzzle, CodeIgniter4, `curl_cffi`, RNP, Envoy, librelp, libssh, Node.js). **Unreachable, as on 2026-12-02:** every FFmpeg input VSift opens is restricted to `-protocol_whitelist file` and a forced demuxer, and yt-dlp runs with its own downloader | none needed |
| **whisper.cpp v1.9.5** | the NVD for `whisper.cpp` and `ggml` modified from 2026-12-02; releases and advisories | CVE-2026-150756 (Medium 6.9, 2026-12-13, "Deferred"): an out-of-bounds read in `whisper_encode_internal` through the `offset_t` argument **of `whisper-server`**, in whisper.cpp up to 1.9.6. VSift runs `whisper-cli` with its own arguments and never starts the server. `ggml`: the two records of the 2 Dec reading, re-modified (llama.cpp's RPC server and `ggml_acc_impl`). No release after v1.9.6 (2026-11-23); no repository advisory | observation 5 |
| **ONNX Runtime 1.31.0** | the NVD keyword `onnxruntime`; NuGet's registration of `Microsoft.ML.OnnxRuntime`; the GitHub repository | 0 records; NuGet marks no vulnerability on 1.30.0 to 1.32.0 and lists nothing newer. **The GitHub repository answers again** (1.32.0, 2026-11-13; no repository advisory since 2026-12-02), where it answered 404 from 2026-11-18 | no finding |
| **sherpa-onnx v1.13.8** | the NVD keyword `sherpa-onnx`; releases and advisories | 0 records; v2.0.4 (2026-12-09) names no security fix; 0 advisories | no new finding |
| **yt-dlp 2026.08.19** and **Deno 2.9.7** | the NVD keywords `yt-dlp` and `deno`; releases and advisories | yt-dlp: one record, CVE-2026-147524, which names `yt-dlp-web-ui`, not yt-dlp; 2026.12.06 and 2026.12.12 name no security fix (2026.12.06 adds a security policy); no advisory. Deno: 0 records; v2.9.9 (2026-12-09) names no security fix; no advisory | no new finding |
| Runtime and build | the Node.js release index and release notes; Rust's releases; npm's registry; the Docker registry | **Node.js: 22.24.0 and 24.24.0 (2026-12-07) are security releases, newer than the pins** (observation 1, below). **Rust:** 1.100.1 (2026-11-27) is still the newest; the pin is 1.99.1, and no security note. **npm:** `next` `0.4.0-rc.2` and `latest` `0.3.0` on all four packages. **Docker:** `ubuntu:24.04` now names `sha256:168a88cc61bd...` (`sha256:261d8cb462e9...` on 2026-12-02); the pin `sha256:68ee22004a91...` is still served | observation 1; observation 3 of 2026-11-29 (the image pin) stands |

## FFmpeg's new `libavfilter` records and the filters VSift builds

The 28 records of 2026-12-13 each name one filter, or a helper only text-drawing filters call. A filter runs only when the command's own filter graph names it; an input file cannot add one.
**The filters VSift builds** are read from the source at `v0.4.0-rc.2`: `select` and `showinfo` for frames (`ffmpeg_media.rs`, the frame command), `select`, `scale` (`flags=area`), `format=gray`
and `showinfo` for the visual samples, `aresample`, `atrim`, `asetnsamples` and `ashowinfo` for the PCM decode, and `select`, `format=rgb24`, `crop` and `showinfo` for the evidence listing and
its frames (`ffmpeg_media/evidence.rs`).

| Records | Filter or file | Highest severity | In VSift's graphs? |
| --- | --- | --- | --- |
| CVE-2026-151019 | `f_drawgraph` | High 7.3 | no |
| CVE-2026-151020, -151021 | `vf_v360` | High 7.3 | no |
| CVE-2026-151025 | `vf_stereo3d` | High 7.3 | no |
| CVE-2026-151029 | `avf_showfreqs` | High 7.3 | no |
| CVE-2026-151034 | `avf_showvolume` | High 7.3 | no |
| CVE-2026-151035 | `vf_removelogo` | High 7.3 | no |
| CVE-2026-151036 | `vf_waveform` | High 7.3 | no |
| CVE-2026-151030, -151040 | `af_headphone` | High 7.3 | no |
| CVE-2026-151041, -151042 | `vf_dctdnoiz` | High 7.3 | no |
| CVE-2026-151018, -151024, -151043 | `af_tremolo`, `af_vibrato` | Medium | no |
| CVE-2026-151022, -151023, -151026, -151032 | `af_ladspa`, `af_flanger`, `af_mcompand`, `af_aecho` | Medium | no |
| CVE-2026-151028, -151033, -151037, -151038, -151039, -151044 | `vf_vaguedenoiser`, `vf_hflip`, `vf_smartblur`, `vf_removegrain`, `vf_swapuv`, `vf_histogram` | Medium | no |
| CVE-2026-151045 | `src_movie` (the `movie` source) | Medium | no |
| CVE-2026-151027, -151031 | `vf_drawvg`; `textutils.c`'s `ff_print_pts`, reached through `drawtext` or `qrencode` | Low | no |

**So none of the 28 is on a path VSift uses.** They are not fixed in the pinned build; a re-pin would take them in when FFmpeg's 9.1 line carries their fixes.

## The Node.js pins (observation 1)

**The pins.** Every test and check job pins Node.js 22.23.5 (`NODE_VERSION` in `release.yml`, line 142, and `node-version` in `ci.yml`, `guide.yml`, `nightly.yml`,
`p13-managed-smoke.yml` and the other workflows that run Node.js), and the publish job pins 24.22.3 (`PUBLISH_NODE_VERSION`, `release.yml` line 146). **The stable `0.4.0`'s
publish job will run on 24.22.3**, as both candidates' did, since this pull request changes no pin.

**The security releases of 2026-12-07.** Node.js 22.24.0 and 24.24.0 fix four High records, and eight or nine Medium ones, that the pinned versions carry. None is
reachable from the jobs that run Node.js here, which make outbound HTTPS requests to npm's registry and GitHub and run no server:

| Record | What it concerns | Why the CI and publish jobs do not reach it |
| --- | --- | --- |
| CVE-2026-143941 (High) | http2: a file handle in in-flight reads | server-side; no job serves http2 |
| CVE-2026-143942 (High) | TLS: `authorized` kept on renegotiation | server-side; no job accepts TLS connections |
| CVE-2026-143943 (High) | TLS: bracketed IPv6 server identities | needs a TLS client connecting to an IPv6-literal server name; npm and GitHub are reached by host name |
| CVE-2026-143948 (High) | crypto: a prompt while parsing a public PEM | needs a PEM passphrase prompt; no job parses a PEM that prompts |

**Nothing VSift ships contains Node.js:** the npm launcher runs on the person's own Node.js. The stop rule (`release.md` 6.30) covers a High or critical finding on a path
VSift uses, and none of these is one. **The planner ruled on 2026-12-14 that this is an observation, not a stop.** **It is the second time:** at `0.2.3-rc.1` the pins also fell
behind a Node.js security release, which gave #526 (still open) and the pin move #527. #526 is its home again, not a new issue; the pin move is `0.4.1` work on `main`,
and this records-only pull request changes no pin.

## What it does not show, and what is weaker than it sounds

- **A reading of public records and public history, not a test of a binary.** Nothing ran FFmpeg, whisper.cpp or `vsift mcp` on crafted input. That CVE-2026-145314 is fixed in the build is shown
  by ancestry, not by a reproducer.
- **"Not on a path VSift uses" rests on VSift's own arguments**, read from the source at the tag: the filter graphs above, the protocol whitelist, yt-dlp's downloader and the server
  `whisper-cli` is not. It also rests on FFmpeg's documented behaviour that a graph runs only the filters it names. Nothing ran a crafted input to watch a filter or protocol stay out.
- **CVE-2026-150003 is not excluded** (observation 4). It is a crash, and it is Medium.
- **The new crates were read for advisories, not reviewed as code.** `rmcp` parses every JSON-RPC message the client sends; no fuzz target reads `vsift mcp`'s arguments (RQ-07's gap review).
- **The window is twelve days.** The 28 `libavfilter` records are a day old and "Undergoing Analysis"; their scores are the reporter's.
- **Gaps carried over:** the worker image's packages are unscanned; the Windows and macOS executables' system libraries were not read; the native tools are not in the SBOM or in `cargo deny`.
- **A status, not a review of every alert:** zero alerts in an empty store shows that no alert was raised, not that the code is free of findings.

## Triage record

Nothing was opened as an issue and no register entry was added by the reading. A High record on a path VSift uses would stop the release (`release.md` 6.30). The reading named the
Node.js records for the planner, who ruled on 2026-12-14 that they are an observation, not a stop: Node.js does not ship in VSift, and none of the four is reachable from the CI or publish
jobs. A comment on #526 (the same subject, open since `0.2.3`) is drafted for the maintainer; the pin move is `0.4.1` work on `main`. **The maintainer accepted the reading on 2026-12-14** ("Accept it", relayed by the coordinator; recorded by the stable commit of `0.4.0`): it accepts the reading as it stands, with its five observations, and changes no status.

| Finding | Issue | Severity | Disposition |
| --- | --- | --- | --- |
| **Observation 1 (new): the Node.js pins are older than the security releases of 2026-12-07.** 22.24.0 and 24.24.0 fix CVE-2026-143941 (http2, a file handle in in-flight reads), -143942 (TLS, `authorized` kept on renegotiation), -143943 (TLS, bracketed IPv6 server identities) and -143948 (crypto, prompts while parsing a public PEM), all High, and eight or nine Medium. The pins are 22.23.5 in every test and check job and 24.22.3 in the publish job (`release.yml`, `PUBLISH_NODE_VERSION`) | #526 (stays open) | High (the records') | **an observation, not a stop (the planner, 2026-12-14).** Nothing VSift ships contains Node.js; the npm launcher runs on the person's own. The CI and publish jobs make outbound HTTPS requests only; -143941 and -143942 concern servers, and -143943 a server named by an IPv6 literal. The same finding at `0.2.3-rc.1` gave #526 (still open) and the pin move #527 |
| **Observation 2 (new): `serde`, `serde_core` and `serde_derive` 1.0.229 are yanked** (2026-12-08, when 1.0.230 synchronised `serde`'s `rust-version` with `serde_derive`'s), as `pin-project-lite` 0.2.17 was on 2026-12-02 | none | information | no advisory names them; both lockfiles carry them since `0.3.0`. For the planner's intake on `main` |
| **Observation 3 (new): FFmpeg's `release/9.1` has 27 commits after the pin,** among them sample-rate checks in decoders a MOV or Matroska file can carry (`alac`, `qdm2`) and an HEVC flush fix | none | information | no record names them. For the planner: worth a look at the next month-end build |
| **Observation 4 (new): CVE-2026-150003** (`libswscale`, Medium), not excluded on VSift's `scale` | none | Medium (the record's) | a crash of the child process; names no commit. For the planner: the same re-pin |
| **Observation 5 (new): CVE-2026-150756** (whisper.cpp up to 1.9.6, `whisper-server`, Medium) | none | Medium (the record's) | VSift never runs the server; no fix is released |
| The 28 `libavfilter` records (10 High) | none | High, Medium, Low (the records') | not on a path VSift uses (above) |
| CVE-2026-145314 (`mpeg12dec`, High) | none | High (the record's) | fixed in the pinned build |
| Observations 2 to 5 of 2026-11-29 and 2026-12-02 (`rustix` in the fuzz lockfile, the image pin, OpenSSL 3.6's support, the online-links join's rule test) | none | information / low | unchanged |
| No other new finding on 2026-12-14 | none | n/a | none needed |

## The requests made (nothing personal went out)

Each was a read-only `GET` or `HEAD`, made with the client's own default identifier, with no key, no account, no cookie and no contact detail; no service asked for one.

| Host | Requests | What |
| --- | --- | --- |
| `services.nvd.nist.gov` | 17 | the keywords `ffmpeg` (published, modified), `whisper.cpp`, `ggml`, `onnxruntime`, `sherpa-onnx`, `yt-dlp`, `deno`, `libcurl`, `curl`, `openssl`, `nghttp2`, `nghttp3`, `ngtcp2`, `libpsl`, `rmcp`, `serde_json`; seven seconds apart |
| `curl.se` | 1 | curl's advisory list (`/docs/vuln.json`) |
| `openssl-library.org` | 1 | the vulnerability list |
| `nodejs.org` | 1 | the release index |
| `api.nuget.org` | 1 | `Microsoft.ML.OnnxRuntime`'s registration |
| `auth.docker.io`, `registry-1.docker.io` | 1 and 2 | an anonymous token; manifest reads for `ubuntu:24.04` and the pinned digest (no layer) |
| `registry.npmjs.org` | 4 | `npm view <package> dist-tags` for the four packages, with empty npm configuration files |
| `api.github.com` (`gh`, GitHub's own authentication) | a few hundred | this repository's alerts, analyses, runs and the two artifacts; the advisory database; RustSec's history and files; the ancestry tool's commit and compare reads on `FFmpeg/FFmpeg`; the repository advisories and releases of whisper.cpp, sherpa-onnx, yt-dlp, Deno, ONNX Runtime, the MCP Rust SDK, `serde` and Node.js; Rust's releases. **Two artifact downloads:** the runs' `p14-scan-reading` (145,355 and 145,345 bytes, digests checked, deleted after the reading) |

Nothing was written anywhere.

## Repeating it

The stable `0.4.0` runs `P14 scan reading` on its own tag and gets a short dated reading against this one (RQ-13 is `repeat`). Compare the hosted figures with this reading's (they equal
48994504951's), then make the read-only calls above over the window since 2026-12-14. For FFmpeg, run the ancestry tool against `b19b76de5528` and the head of `release/9.1`, and read any
commit on `release/9.1` after the pin that touches a decoder, demuxer or protocol. For a new `libavfilter` record, compare its filter with the graphs VSift builds (the section above) before
calling it reachable. For the MCP server, read `rmcp`'s and its crates' advisories by their locked versions. Look up a pinned action's advisories by its own version, compare both lockfiles
(the fuzz one too) with RustSec, compare the Node.js pins with the newest security release of their line, and compare the worker image pin with the digest `ubuntu:24.04` names.
