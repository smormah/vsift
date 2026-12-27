# P14 scan reading, 2026-12-24 (RQ-13, R-SEC03), for the release candidates 0.4.1-rc.1 and 0.4.1-rc.2

Status: a dated record of what was read on 2026-12-24, for both candidates of `0.4.1`: `0.4.1-rc.1` (tag `v0.4.1-rc.1`, object `d7f2f95c`, at `1637cd766f4d`, published 2026-12-19 by
Release run 50512540613) and `0.4.1-rc.2` (tag `v0.4.1-rc.2`, object `98624571`, at `8e024c8488d0`, published 2026-12-23 by Release run 51311606331). It is a reading against
[`p14-scan-reading-2026-12-14.md`](p14-scan-reading-2026-12-14.md), the last accepted reading, and the stable `0.4.0`'s short reading of 2026-12-15 (run 49437237727, in
[`release-0.4.0.md`](release-0.4.0.md)). It repeats their methods over the window from those sources to this day (2026-12-14 to 2026-12-24). It reads only public sources. Nothing was
dismissed, closed, patched or changed in any setting, no catalogue was touched, nobody upstream was contacted, nothing was posted or commented anywhere, the reading itself opened no issue, nothing was
downloaded from a run and nothing was installed on a developer machine.

**Result: one new finding, in FFmpeg. We treat it as High until a severity is published; that is our own caution, not a published score.** FFmpeg fixed two memory-safety faults in its HEVC
decoder and four in its VVC decoder on 2026-12-15, and the pinned build lacks all six (finding 1). VSift reads frames from HEVC; VVC is reached at most through the probe, which was not
tested. The published `0.3.0` and `0.4.0` have the same build. Nothing else of High or critical severity turned up on a path VSift uses: of 58 new FFmpeg records, the 27 the pinned build does not fix each
name a filter VSift never builds into a graph, and no RustSec or GitHub advisory of the window names a locked crate. The hosted runs on both tags give the figures of 2026-12-14 wherever the logs show them.

**Decision: Finding 1 is accepted by the maintainer for `0.4.1` only (2026-12-24, "Ship 0.4.1"), stated openly, with the re-pin in the release after it.** The planner read and accepted the rest of
this reading on 2026-12-24; it holds no other finding.

## What changed in the tree since the last reading

Between `7a5ea05fef22` (`v0.4.0`) and `8e024c8488d0` (`v0.4.1-rc.2`): `git diff v0.4.0 v0.4.1-rc.2`, read 2026-12-24. Between the two candidates no third-party crate, catalogue, pin or
engine moved; both lockfiles changed only in the workspace's own version lines.

| What | Moved? | What git shows |
| --- | --- | --- |
| `Cargo.lock` | **no third-party crate** | the workspace's version lines, and one new workspace crate, `vsift-mcp-trials`, a test harness that is not published. 311 crate names, 297 of them from crates.io, as at `v0.4.0` |
| `fuzz/Cargo.lock` | version text only | 197 names, 191 from crates.io, unchanged |
| The catalogues (`managed_catalogue.rs`) | no | the file is unchanged |
| FFmpeg | no | BtbN `autobuild-2026-11-30-12-45`, `n9.1-7-gb19b76de55`, on Ubuntu and Windows, and VSift's own macOS build of the same commit |
| whisper.cpp | **not the engine; one argument set is new** | v1.9.5 on all three systems. A chunk already flagged as a loop is decoded once more with `-et 2.80 -bs 1` added (decoding profile `r0-v2`, #678) |
| The FFmpeg arguments | no | `ffmpeg_media.rs` changed in one comment, and `ffmpeg_media/` and `page_acquisition.rs` not at all: the filters, demuxers and protocol whitelist are those of `v0.4.0` |
| The workflows and action pins | no action pin | the same 13 pins. The workflow changes are the Node.js versions and test steps |
| The Node.js pins | **yes (#720)** | 22.23.5 to **22.24.0** in every test and check job, 24.22.3 to **24.24.0** in the publish job and in the agent-trials image. This closes observation 1 of 2026-12-14 for `0.4.1`; #526 stays open |
| The worker image digest | no | `ubuntu@sha256:68ee22004a91...` (and the second pin `a61567bd3182...`) |
| The Rust toolchain | no | 1.99.1 |

## How it was read

- **The hosted part:** `P14 scan reading` on each tag, one job each, both successful at the first attempt:
  - [50536734545](https://github.com/smormah/vsift/actions/runs/50536734545), on `v0.4.1-rc.1` (`1637cd766f4d`), 2026-12-19, 20:36 to 20:38 UTC;
  - [51328391546](https://github.com/smormah/vsift/actions/runs/51328391546), on `v0.4.1-rc.2` (`8e024c8488d0`), 2026-12-23, 12:08 to 12:10 UTC.

  **Read through their job logs, not their artifacts:** nothing was downloaded. The logs give the results, the workspace's warning count, the executable's libraries and the SBOM comparison.
  **They do not give** the names behind the warnings, the fuzz crate's warning count or the advisory summary, which are only in the artifacts. The names were worked out from public sources
  instead (the Cargo row below).
- **By hand on 2026-12-24, 13:08 to 13:30 UTC:** RustSec's history from the last reading's database commit (`9af89d8dc6de`) to `bc59f0e1a3b4`, 71 commits; the crates.io index at
  `c55b54b17d17`, for the yanked flag of every locked version; GitHub's alert stores, CodeQL analyses and advisory database (read-only `gh api`); the National Vulnerability Database's
  public interface (anonymous, no key, requests at least seven seconds apart); FFmpeg's GitHub mirror and the ancestry tool (`tools/p14-campaigns/ffmpeg-ancestry.cjs`) over the records the
  keyword finds published (61) or modified (94, those 61 among them) from 2026-12-14, against the pinned commit `b19b76de5528` and the head of `release/9.1`; the messages of all 51 commits on that
  branch after the pin, and the source they change at the pinned commit where it matters to VSift; curl's and OpenSSL's advisory lists; the releases and repository advisories of whisper.cpp, sherpa-onnx, yt-dlp, Deno, ONNX Runtime and the MCP Rust SDK; ONNX
  Runtime's NuGet registration; the Node.js release index; Rust's releases; npm's registry (`npm view <package> dist-tags`, no login, empty npm configuration); and the Docker registry (an
  anonymous token and manifest reads). The saved responses are in a scratch folder outside the repository and are not committed.

## Source by source

| Source | What was read | Result | Disposition |
| --- | --- | --- | --- |
| Cargo (the hosted runs) | the job logs; the crates.io index | `advisories ok, bans ok, licenses ok, sources ok` for both lockfiles on both tags (`cargo-deny` 0.20.2), and 11 warnings for the workspace, as on 2026-12-14. The logs do not name them. **Worked out:** four locked versions are yanked today (`pin-project-lite` 0.2.17, `serde`, `serde_core` and `serde_derive` 1.0.229), six crates are locked in two versions (`base64`, `getrandom`, `io-lifetimes`, `r-efi`, `syn`, `windows-sys`), and with the licence exception not encountered that makes 11, the set of 2026-12-14. The fuzz lockfile has the same four yanked versions and four duplicates (`base64`, `io-lifetimes`, `syn`, `windows-sys`) | observation 2 |
| The published executable (the hosted runs) | the job logs | `vsift 0.4.1-rc.1 (1637cd766f4d)` and `vsift 0.4.1-rc.2 (8e024c8488d0)`, installed from the registry as `@vsift/linux-x64`. Each needs `GLIBC_2.34` at most, `libssl.so.3` (`OPENSSL_3.0.0`), `libcrypto.so.3`, `libgcc_s.so.1`, `libm.so.6`, `libc.so.6` and the loader. **Equal to `0.4.0`'s** but for the version line | none needed |
| Inventory (the hosted runs) | the release's CycloneDX SBOM for the Linux executable against `cargo metadata` | 186 library components and 187 crates resolved on both tags; the one difference is the root package, `vsift-cli`. Equal to `0.4.0`'s | none needed. The SBOM lists the Rust graph only; the managed engines are not in it |
| RustSec | the database between `9af89d8dc6de` (2026-12-11) and `bc59f0e1a3b4` (2026-12-24): 71 commits, 53 advisory files added and 35 modified | **none names a locked crate,** in either lockfile. The added ones name, among others, `ammonia`, `ecdsa`, `etherparse`, `git2`, `matrix-sdk`, `orion`, `s2n-quic`, `starship` and `wasmtime` | none for what ships; observation 2 of 2026-11-29 (`rustix` 1.1.5 in the fuzz lockfile) stands |
| **`pin-project-lite` 0.2.17** | the crates.io index; the project's releases; RustSec and GitHub's advisory database | **still yanked, still with no advisory** in either database. Every version from 0.2.15 to 0.2.18 is yanked; 0.2.19 (2026-12-02) is not. Its notes say why: the macro accepted some declarations that `pin-project` rejects, one of which breaks a guarantee of `Pin`. That is a fault in how a crate that uses the macro could be written, not one an input file can reach | observation 2 |
| GitHub alerts | code-scanning (open, fixed, dismissed), Dependabot (open, fixed, dismissed, auto-dismissed) and secret-scanning (open, resolved) alerts; the repository's advisories; CodeQL analyses since 2026-12-14 | 0 in every state but one: **Dependabot has one fixed alert, new:** `transformers` 5.17.0 in `tools/p07-speech-requirements.txt` (observation 3). 112 analyses, all with 0 results, among them `main`, both candidates' cuts (#737, #755) and the fixes merged into `release/0.4.x` for `0.4.1-rc.2` (#750, #752). 12 of them ended "unsuccessful execution". The newest is CodeQL 2.27.7, 29 rules | observation 3 |
| GitHub's advisory database | Rust and `actions` advisories updated from 2026-12-14; the 11 pinned action repositories by name | Rust: 7 (`crw-server`, `fulgur`, `gix`, `pageant`, `russh`, `arrayref`, `py_rattler`); **none names a locked crate.** Actions: one, GHSA-w2xj-4v44-6rqr (`getplumber/plumber`), not used. By name: two older ones, for `download-artifact` before 4.1.3 and `codeql-action` up to 3.28.2; the pins are newer | none needed |
| **FFmpeg: the records** | the NVD keyword `ffmpeg`, published 2026-12-14 to 2026-12-24 (61 records) and modified in the same window (33 more) | 58 of the 61 name FFmpeg itself: 17 High, 34 Medium, 7 Low. The other three name other products (WWBN AVideo twice, FreeRDP). The 33 others are records of earlier readings, the 28 `libavfilter` ones of 2026-12-13 among them, now "Analyzed" with the same severities | below |
| **FFmpeg: ancestry** | the tool over both sets against `b19b76de5528` | **Fixed in the pinned commit: 29,** six of them High: CVE-2026-73681 (LCL/ZLIB decoder), -154747 (VP9 decoder), -154752 (ASF demuxer), -154754 (D3D12 AV1), -154760 (HLS muxer) and -154761 (MPEG-TS muxer). For two of the 29 (-73681 and -154743) the tool also reports a commit as absent: it is the copy made for an older branch, and the original is in the pin. **Not fixed: 27,** all in `libavfilter` (11 High, 12 Medium, 4 Low), none in a filter VSift uses (the section below). **Two name no commit:** CVE-2026-141533 (Medium) concerns commits between 9.0.3 and 9.1, and the pin is after 9.1; CVE-2026-155675 (Low) concerns an application that reuses the `setts` bitstream filter across streams, which VSift does not ask for | none for the records |
| **FFmpeg: the 9.1 branch** | `release/9.1` compared with the pin; the messages of the new commits; the source at the pin | **51 commits after the pin** (29 at the stable `0.4.0`'s reading), head `dc3fa0e87b48` (2026-12-23). **Six of the 22 new ones fix memory-safety faults in the HEVC and VVC decoders that the pinned build carries, and no record names them** | **finding 1,** below |
| FFmpeg: `libswscale` | the records' text; the 9.1 branch | CVE-2026-150003 and -150646 (Medium) still name no commit, and the 9.1 branch has no `libswscale` change after the pin | observation 4 of 2026-12-14 stands |
| **`libaribb24` (L-227)** | the tests of 2026-12-24 (#765, merged into `main` on 2026-12-24 as `462399e9`): [51577299748](https://github.com/smormah/vsift/actions/runs/51577299748), [51577299730](https://github.com/smormah/vsift/actions/runs/51577299730) and [51577200938](https://github.com/smormah/vsift/actions/runs/51577200938) | **no VSift argument set picks the affected library** on the pinned Ubuntu and Windows builds: all seven pick `libaribcaption`, and controls that name `libaribb24` are seen as such. On the published `0.4.1-rc.2`, `ingest`, `candidates`, `frame` and `audio` completed on a file with such a track. `0.4.1`'s FFmpeg arguments and pins are the ones tested. **It is not blocked in `0.4.1`:** the result rests on FFmpeg's own order of preference, and the block is for the release after it. No new record names either library | L-227 stays open; #272 stays open |
| The MCP server's crates | RustSec, GitHub's advisory database and the MCP Rust SDK's advisories and releases | nothing new. `rmcp` is locked at 3.12.1; 3.13.0 to 3.17.0 name no security fix. 3.15.0 releases its standard-input buffers after a large message, which 3.12.1 does not | none needed |
| The `libcurl` surface of the FFmpeg build | curl's list; OpenSSL's list; the NVD keywords `libcurl`, `curl`, `openssl`, `nghttp2`, `nghttp3`, `ngtcp2` and `libpsl` | curl has published nothing since the 19 records of 2026-12-09; the NVD took 15 of them in on 2026-12-20 and lists all but one as High, where curl says Low or Medium. OpenSSL published three on 2026-12-22, all Low (CVE-2026-120664, -121481, -95690: certificate extensions under a permissive callback, a 2 GB base64 input, DTLS). The other records name other products. **Unreachable, as on 2026-12-14:** every FFmpeg input VSift opens is restricted to `-protocol_whitelist file` and a forced demuxer, and yt-dlp runs with its own downloader | none needed |
| whisper.cpp v1.9.5 | the NVD keywords `whisper.cpp` and `ggml`; releases and advisories | CVE-2026-150756 (`whisper-server`, Medium) unchanged. `ggml`: two new records, CVE-2026-155920 (Critical) and CVE-2026-158483 (High), and a modified one, CVE-2026-137567 (Critical), all in **llama.cpp's RPC server**, which VSift does not run. No release after v1.9.6 | observation 5 of 2026-12-14 stands |
| ONNX Runtime 1.31.0, sherpa-onnx v1.13.8, yt-dlp 2026.08.19, Deno 2.9.7 | the NVD keywords; releases and repository advisories; NuGet | no record names any of the four (the `yt-dlp` and `deno` keywords find other products). NuGet marks no vulnerability. Newer: Deno v2.9.10 (2026-12-22), whose notes name no security fix. No repository advisory | no new finding |
| Runtime and build | the Node.js release index; Rust's releases; npm's registry; the Docker registry | **Node.js: the pins, 22.24.0 and 24.24.0, are the newest of their lines,** and no security release has come since. **Rust:** 1.100.1 (2026-11-27) is still the newest; the pin is 1.99.1, and no security note. **npm:** `next` `0.4.1-rc.2` and `latest` `0.4.0` on all four packages. **Docker:** `ubuntu:24.04` now names `sha256:541f4bc68ba6...`; both pins are still served | observation 3 of 2026-11-29 (the image pin) stands |

## Finding 1: decoder faults fixed on FFmpeg's 9.1 branch, with no record

FFmpeg's `release/9.1` took these fixes on 2026-12-15, after the stable `0.4.0`'s reading. Each commit message says the fault was reproduced on unmodified FFmpeg with ASAN. The branch is 51
commits ahead of the pinned commit `b19b76de5528` and none behind, and **the source at the pin lacks each fix** (read 2026-12-24). So the FFmpeg that `0.3.0`, `0.4.0` and `0.4.1-rc.2` install
has the faults on all three systems. `0.4.1` adds no exposure to them.

| Commit | File | Fault | Can VSift reach the decoder? |
| --- | --- | --- | --- |
| `d51bb70aedfb` | `libavcodec/hevc/ps.c` | use after free, from a crafted parameter set | **yes: HEVC is in the frame allow-list** (`h264`, `hevc`, `vp8`, `vp9`, `av1`, `mpeg4`) |
| `3019bc879a10` | `libavcodec/hevc/mvs.c` | read outside an array | **yes,** the same |
| `02922d76b01c` | `libavcodec/vvc/ps.c` | write outside an array; excessive memory | at most through the probe, not tested: MP4 and Matroska can carry VVC, but it is not in the allow-list, so no frame, crop or candidate command decodes it |
| `328ab735f6fb` | `libavcodec/cbs_h266_syntax_template.c` | write outside an array | the same |
| `afb597dac2b9` | `libavcodec/vvc/thread.c` | use after free | the same |
| `05bd2918026c` | `libavcodec/vvc/refs.c` | read outside an array | the same |

**What is not known:**

- **No severity is published.** No CVE names any of the six in the NVD's keyword `ffmpeg` (to 2026-12-24, 13:09 UTC) or in GitHub's advisory database. For comparison, the FFmpeg records of this
  window score a VP9 heap write and a use after free in a filter High (7.3), and most reads outside a buffer Medium. **"High" is our caution until a score exists.**
- **Nothing was run.** That a crafted MP4 or Matroska file reaches the HEVC faults through VSift is read from FFmpeg's source and VSift's arguments, not shown.
- **Whether the probe opens the VVC decoder** on such a file was not tested.

### The other 45 commits after the pin

**None of them fixes a memory fault on a path VSift is known to use.** From the commit messages:

| Commits | What they change | On a path VSift uses? |
| --- | --- | --- |
| `4df76948b585` | the ProRes RAW parser: a use after free, reproduced only by calling FFmpeg's library directly | not shown. An MP4 or MOV can select this parser; whether `ffmpeg` or `ffprobe` can trigger the fault was not read. The codec is not in the allow-list |
| `ac044a82dd62` | the ProRes encoder: a read outside an array | no: VSift does not run this encoder |
| `3e8626d5aef1`, `dc3fa0e87b48` | the ALS audio decoder: stale values from an earlier frame reach the output; its test | at most through the probe: ALS is not in the audio allow-list |
| `c00b149001ce` | a limit on SEI messages: excessive memory, not a memory fault | through the VVC decoder at most, as above; whether another VSift read runs this code was not read |
| `60caa282033b`, `259a92782bdb`, `0b247397aa2c`, `73c92581f385`, `ae4a3e101570` | VVC scaling windows: divisions by zero, integer overflow and truncation | at most through the probe |
| `c2955bd8bb2a`, `97190c688073` | VVC flushing; both messages say it is not a security issue | at most through the probe |
| `7f29bba21bd3`, `710e8d2dd102`, `6a99270c6469` | LCEVC configuration parsing: a correctness fix and names | H.264 and HEVC can carry LCEVC; no memory fault is named |
| `2df6dab38614` | HEVC: frames returned after a flush | yes, but no memory fault; in the reading of 2026-12-14 |
| `f7002ae29224`, `6f7b7d1dd650`, `eee991761308`, `4b283214c324`, `0a5b9c8e0365`, `4abaf4a5cdd0`, `18e74f8bb68d`, `e2784af7715a`, `1a759d6dfed5`, `92904fa08d19`, `e568ab9e2781`, `b094557ff302` | missing or invalid sample rates in twelve audio decoders; the result is an error, not a memory fault | at most through the probe; in the reading of 2026-12-14 |
| `88863b6f2c04`, `d2bd70bca342`, `7cf881d70dd7`, `5d9f0a29b0d2`, `2a03f938738e`, `a93877155378`, `95257c5d79fa`, `0cad0744d7b8` | the CAF demuxer and its test | no: VSift forces the `mov` or `matroska` demuxer |
| `c9c017082f31`, `d73ee673cdfb` | the AV1 Annex B demuxer and its test | no, the same |
| `918444b930d1`, `79619c55e388`, `f808c539ae0d`, `c287508b845f`, `c04ebf51dcbb`, `7b146437302f`, `e31618adba85` | an expression sign, the NVENC encoder, a licence header, a comment, the TLS and RIST transports, an end-of-file value | no memory fault is named |

## FFmpeg's new `libavfilter` records and the filters VSift builds

A filter runs only when the command's own filter graph names it; an input file cannot add one. The filters VSift builds are unchanged since `v0.4.0`: `select`, `showinfo`, `scale`
(`flags=area`), `format`, `crop`, `aresample`, `atrim`, `asetnsamples` and `ashowinfo`. The 27 unfixed records of 2026-12-21 name these:

| Records | Filter | Highest severity | In VSift's graphs? |
| --- | --- | --- | --- |
| CVE-2026-156392, -156394, -156396, -156398 | `nlmeans_opencl`, `remap_opencl`, `deshake_opencl` | High 7.3 | no |
| CVE-2026-156393, -156397, -156399, -156400, -156401 | `yadif_cuda`, `bwdif_cuda`, `bilateral_cuda`, `colorspace_cuda`, `chromakey_cuda` | High 7.3 | no |
| CVE-2026-156395 | `scale_vulkan` (not `scale`) | Medium | no |
| CVE-2026-156402, -156403, -156405, -156406, -156410 | `avsynctest`, `crossfeed`, `afir`, `anlmdn`, `asoftclip` | High 7.3 | no |
| CVE-2026-156404, -156408, -156414, -156416 | `siti`, `lensfun`, `morpho`, `blurdetect` | High 8.5 | no |
| CVE-2026-156407, -156409, -156411, -156412, -156413, -156415 | `varblur`, `blackdetect`, `deshake` (two), `segment`, `paletteuse` | Medium | no |
| CVE-2026-156417, -156418 | `whisper` (FFmpeg's own; VSift runs `whisper-cli`) | High 7.3 | no |

**So none of the 27 is on a path VSift uses.** Nor is any of the 28 of 2026-12-13, which are still unfixed in the pinned build and on the 9.1 branch.

## What it does not show, and what is weaker than it sounds

- **A reading of public records and public history, not a test of a binary.** Nothing ran FFmpeg, whisper.cpp or `vsift mcp` on crafted input. That the pinned build carries finding 1's faults is
  read from the source, not reproduced. That a file VSift accepts can trigger them is an inference from FFmpeg's source and VSift's arguments.
- **Finding 1 has no published severity.** "High" is our caution, and the comparison with other records is only that.
- **"Not on a path VSift uses" rests on VSift's own arguments,** read from the source at the tag, and on FFmpeg's documented behaviour that a graph runs only the filters it names.
- **The names behind the hosted warnings are worked out,** not read from the runs: the count matches, and the yanked flags are those of 2026-12-24, not of the days the runs were made.
- **CVE-2026-150003 is still not excluded** (observation 4 of 2026-12-14): a crash, Medium.
- **The window is ten days.** The `libavfilter` records of 2026-12-21 are three days old and "Awaiting Analysis"; their scores are the reporter's.
- **Dependabot reads `main`, not `release/0.4.x`** (observation 3).
- **Gaps carried over:** the worker image's packages are unscanned; the Windows and macOS executables' system libraries were not read; the native tools are not in the SBOM or in `cargo deny`.
- **A status, not a review of every alert:** zero alerts in an empty store shows that no alert was raised, not that the code is free of findings.

## Triage record

The reading itself opened no issue and added no register entry. **The maintainer decided on finding 1 on 2026-12-24:** "Ship 0.4.1", typed in the coordinator's chat, in answer to the question
"'Ship 0.4.1', with the FFmpeg faults stated openly and fixed in the launch release, or 'Skip 0.4.1', with everything going into the launch release?" (reported by the coordinator through the
planner). The answer covers finding 1 and `0.4.1` only. **The planner read the rest of the reading and accepted it on 2026-12-24;** it holds no other finding.

| Finding | Issue | Severity | Disposition |
| --- | --- | --- | --- |
| **Finding 1 (new): six memory-safety fixes in FFmpeg's HEVC (two) and VVC (four) decoders, on `release/9.1` since 2026-12-15, are not in the pinned build** | #773 (stays open), filed on 2026-12-24 after the reading; L-321 | **treated as High, our own caution;** none published | **accepted by the maintainer for `0.4.1` only (2026-12-24, "Ship 0.4.1"),** stated openly, with the re-pin in the release after it. A finding by the planner's ruling of 2026-12-24, because HEVC is on the frame path |
| **Observation 2 (carried): `pin-project-lite` 0.2.17 and `serde`, `serde_core` and `serde_derive` 1.0.229 are yanked** | none | information | no advisory names them; 0.2.19 and 1.0.230 are the versions to move to, on `main` |
| **Observation 3 (new): `release/0.4.x` pins `transformers` 5.17.0,** which CVE-2026-145808 (GHSA-p9cj-vqc4-6qf6, High 7.5) names: its `serve` command lets a client load another model. `main` moved to 5.25.0 on 2026-12-22 (#744), which closed the Dependabot alert | none | High (the record's) | test tooling only: `tools/p07-speech-requirements.txt` makes the synthetic test voices in three workflows. Nothing VSift ships contains it, and nothing here runs `serve`. An observation by the planner's ruling of 2026-12-24; nothing changes on `release/0.4.x` |
| Observation 1 of 2026-12-14 (the Node.js pins) | #526 (stays open) | High (the records') | the pins of `0.4.1` are the fixed versions (#720) |
| The 27 `libavfilter` records of 2026-12-21 (11 High) | none | High, Medium, Low (the records') | not on a path VSift uses (above) |
| The six High FFmpeg records the pin already fixes | none | High (the records') | fixed in the pinned build |
| Observations 4 and 5 of 2026-12-14 and the open ones of 2026-11-29 | none | Medium, information | unchanged |

## The requests made (nothing personal went out)

Each was a read-only `GET` or `HEAD`, with no key, no cookie and no contact detail; no service asked for one. `curl` named itself `vsift-maintenance-check`; `gh` and `npm` used their own
default identifiers.

| Host | Requests | What |
| --- | --- | --- |
| `services.nvd.nist.gov` | 20 | the keywords `ffmpeg` (published, modified), `whisper.cpp`, `ggml`, `onnxruntime`, `sherpa-onnx`, `yt-dlp`, `deno`, `libcurl`, `curl`, `openssl`, `nghttp2`, `nghttp3`, `ngtcp2` (twice; the first timed out), `libpsl`, `rmcp`, `serde_json`, `aribb24`, `aribcaption`; at least seven seconds apart |
| `curl.se` | 1 | curl's advisory list (`/docs/vuln.json`) |
| `openssl-library.org` | 1 | the vulnerability list |
| `nodejs.org` | 1 | the release index |
| `api.nuget.org` | 1 | `Microsoft.ML.OnnxRuntime`'s registration |
| `auth.docker.io`, `registry-1.docker.io` | 1 and 3 | an anonymous token; manifest reads for `ubuntu:24.04` and the two pinned digests (no layer) |
| `registry.npmjs.org` | 4 | `npm view <package> dist-tags` for the four packages, with empty npm configuration files. No attestation record was read |
| `api.github.com` (`gh`, GitHub's own authentication) | a few hundred | this repository's alerts, analyses, runs and job logs; the advisory database; RustSec's history; the crates.io index (no request went to crates.io itself); the ancestry tool's commit and compare reads on `FFmpeg/FFmpeg`, and source files at the pinned commit; the releases and repository advisories of the projects above. **No artifact was downloaded** |

Nothing was written anywhere.

## Repeating it

The stable `0.4.1` runs `P14 scan reading` on its own tag and gets a short dated reading against this one (RQ-13 is `repeat`). Compare the hosted figures with this reading's (they equal
51328391546's), then make the read-only calls above over the window since 2026-12-24. For FFmpeg, run the ancestry tool against the pinned commit, and **read the message of every commit on
`release/9.1` after the pin:** finding 1 has no record, so the records alone would have missed it. See whether a CVE now names one of its six commits. For a new `libavfilter` record, compare its
filter with the graphs VSift builds. Read a pinned action's advisories by its own version, compare both lockfiles with RustSec, compare the Node.js pins with the newest security release of
their line, and compare the worker image pin with the digest `ubuntu:24.04` names. Compare `release/0.4.x`'s own requirement files with Dependabot's alerts, which it raises for `main` only.
