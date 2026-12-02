# P14 scan reading, 2026-12-02 (RQ-13, R-SEC03), for the release candidate 0.3.0-rc.4

Status: a dated record of what was read on 2026-12-02, the day `0.3.0-rc.4` was published (publish run 46783145806, publish job ended 2026-12-02 at 02:03 UTC), at the tag `v0.3.0-rc.4`'s
commit `aae89e19c920`. **The stable `0.3.0` is cut from this candidate** (the maintainer's decision of 2026-11-29, "rc.4, launch 0.3.0"). It is a short reading against
[`p14-scan-reading-2026-11-29.md`](p14-scan-reading-2026-11-29.md) and its addendum of 2026-11-30 (W10), whose methods it repeats over the window from that reading's sources to this day
(2026-11-29 to 2026-12-02); it does not repeat their method sections. It is longer than a stable's short reading because this candidate carries new bytes: the FFmpeg re-pin to the 9.1 line.
It reads only public sources, with the tools' own default clients. Nothing was dismissed, closed, patched or changed in any setting, no catalogue was touched, nobody upstream was contacted,
nothing was posted or commented anywhere, no issue was opened and nothing was installed on a developer machine.

**Result: no new finding. L-261's four High FFmpeg records are gone from the build this candidate installs, and nothing new of High or critical severity turned up on a path VSift uses.**
The hosted run on the tag computed exactly the figures of the 29 Nov reading's run (45719455339), with the version line `vsift 0.3.0-rc.4 (aae89e19c920)`. The tree moved only in what runbook
6.27 expects: the FFmpeg pins and archive limits, one read-only `xz --list -vv` step and the lockfiles' version text. The NVD's keyword `ffmpeg` found no record published from 2026-11-30 to
2026-12-02; the two published on 2026-11-29 are the addendum's, fixed in the new build. FFmpeg's `release/9.1` has no commit after the pinned `b19b76de5528`: its head is that commit. **The
four records' fixes are ancestors of the pinned commit** (the addendum), and two hosted runs show that the published `0.3.0-rc.4` plans, downloads, verifies and runs exactly that build
(below). The new build links `libcurl` with `nghttp2`, `nghttp3`, `ngtcp2`, `libpsl` and OpenSSL. No advisory against those versions is High or critical and reachable, and **VSift cannot
reach the `libcurl` protocol:** every FFmpeg input VSift opens is restricted to `-protocol_whitelist file`, and yt-dlp is run with its own downloader. Three observations, none a finding: OpenSSL
3.6 is now out of OpenSSL's support (observation 4); the worker image pin is further behind `ubuntu:24.04` (observation 3); and the addendum understated how the online-links join's arguments
are tested (observation 5). **RQ-13 is recorded `passed` for `0.3.0-rc.4`; the maintainer accepted this reading on 2026-12-02** ("Accept the reading", relayed by the coordinator; recorded by the stable commit of `0.3.0`).

## What changed in the tree since the last reading

Between `cbcca438269b` (`v0.3.0-rc.3`, the tree of 2026-11-29) and `aae89e19c920` (`v0.3.0-rc.4`): `git diff v0.3.0-rc.3 v0.3.0-rc.4`, read 2026-12-02. 6.27 expects these changes and no others.

| What | Moved? | What git shows |
| --- | --- | --- |
| `Cargo.lock`, `fuzz/Cargo.lock` | **version text only** | 14 `version` lines in each, the workspace's own crates `0.3.0-rc.3` to `0.3.0-rc.4`; no third-party crate added, removed or moved. 297 distinct crate names across the two (284 from crates.io), as on 2026-11-29 |
| The catalogues (`managed_catalogue.rs`) | **yes: the FFmpeg pins (#649)** | Ubuntu `ubuntu-24.04-x86_64-2026-11-21-r8` to `-2026-11-30-r9`, Windows `windows-x86_64-2026-11-21-r6` to `-2026-11-30-r7`, macOS `macos-arm64-2026-11-21-r3` to `-2026-11-30-r4`. Ubuntu and Windows pin BtbN's `autobuild-2026-11-30-12-45` (`n9.1-7-gb19b76de55`; 58,722,972 and 178,485,182 bytes; build scripts `c749f2e6531e`), macOS `ffmpeg-macos-v9.1.0.7-r1`. With them: the expected version lines, the notice links, the old FFmpeg named as superseded on each system (so `setup check` reports an older managed install as lacking security fixes), and the catalogue's stop-new-plans date moved from 2028-10-01 to 2028-11-01. **whisper.cpp, the models, ONNX Runtime, the speakers engine, yt-dlp and Deno did not move** |
| The archive limits (`managed_catalogue.rs`, `xz_tar_inventory.rs`) | **yes (#649)** | the Linux archive's expanded bytes 444,067,173 to 461,265,166 and its stream bound 450,000,000 to 461,322,240; the xz decoder's memory limit 131,072 to 262,184 KiB; the Windows zip's expanded bytes and stream bound 411,498,134 to 430,570,497; the macOS archive's expanded bytes 43,342,607 to 44,115,445 (the maintainer's "Yes, raise them" of 2026-11-29 and "Yes, raise it" of 2026-11-30) |
| The workflows and action pins | **one read-only step only** | `p06-ubuntu-candidate-smoke.yml` gains "Read the pinned FFmpeg archive's xz blocks and dictionary" (`xz --list -vv`, it decodes nothing); no other workflow and no action pin changed |
| The Node.js pins | no | 22.23.5 in every test and check job, 24.22.3 in the publish job |
| The worker image digest | no | `ubuntu@sha256:68ee22004a91...` |
| The Rust toolchain | no | 1.99.1 |
| whisper.cpp | no | v1.9.5 (`b5454` on Ubuntu; VSift's own Windows and macOS builds) |
| The macOS engine recipe and build scripts (`tools/engines/`) | yes (#649) | the recipe and the two scripts build `ffmpeg-macos-v9.1.0.7-r1` from `b19b76de5528` |
| `npm/vsift-cli/package.json` | version text only | the launcher's version and its three platform packages' versions |

So the hosted run on this tag reads the dependencies that ship, and the one engine that moved is FFmpeg.

## How it was read

- **The hosted part:** `P14 scan reading`, run [46802408857](https://github.com/smormah/vsift/actions/runs/46802408857), dispatched on the tag `v0.3.0-rc.4` (`aae89e19c920`) with
  `version=0.3.0-rc.4` on 2026-12-02 at 03:25 UTC (one job, success, ended 03:27 UTC). **Read through its artifact** (`p14-scan-reading`, 128,669 bytes, nine files; its SHA-256
  `85f048d8...` equalled the digest GitHub's API names before it was opened; read in a scratch folder outside the repository and **deleted after the reading**).
- **By hand on 2026-12-02:** RustSec's history from the 29 Nov reading's database commit (`3eebb903ba6c`, 2026-11-28) to `9f3c50ad6a9b` (2026-12-02); GitHub's alert stores, CodeQL analyses and
  advisory database (read-only `gh api`); the National Vulnerability Database's public interface (anonymous, `curl -q` with its default identifier, no key, requests spaced seven seconds apart);
  FFmpeg's GitHub mirror and the ancestry tool (`tools/p14-campaigns/ffmpeg-ancestry.cjs`) over the 62 records the keyword finds published or modified from 2026-11-29, against the pinned commit
  (`b19b76de5528`, which is also `release/9.1`'s head); BtbN's build scripts at `c749f2e6` and `5031c6f1` (read through the API, nothing downloaded); curl's own advisory list (`curl.se/docs/vuln.json`),
  OpenSSL's advisory of 2026-12-01, and the repository advisories of curl, OpenSSL, nghttp2, nghttp3, ngtcp2 and libpsl; whisper.cpp, sherpa-onnx, yt-dlp and Deno's releases and advisories;
  ONNX Runtime's NuGet registration; the Node.js release index; npm's registry (`npm view`, no login, empty npm configuration); the Docker registry (an anonymous token and manifest reads); the Rust
  releases; and the logs of the step 7 runs on the tag. `cargo deny` was not run again by hand: the hosted run's two reports stand. The saved responses are in a scratch folder outside the
  repository and are not committed.

## Source by source

| Source | What was read | Result | Disposition |
| --- | --- | --- | --- |
| Cargo (the hosted run) | the artifact | `advisories ok, bans ok, licenses ok, sources ok` for both lockfiles (`cargo-deny` 0.20.2); the advisory summary is 0 errors, 0 warnings, 0 notes, 0 helps; the workspace's 7 warnings are six duplicate versions (`base64`, `getrandom`, `io-lifetimes`, `r-efi`, `syn`, `windows-sys`) and the licence exception not encountered; the fuzz crate's 4 are duplicates (`base64`, `io-lifetimes`, `syn`, `windows-sys`). **Equal to run 45719455339's figures** | none needed |
| The published executable (the hosted run) | the artifact | `vsift 0.3.0-rc.4 (aae89e19c920)`, installed from the registry as `@vsift/linux-x64`; needs `GLIBC_2.34` at most, `libssl.so.3` (`OPENSSL_3.0.0`), `libcrypto.so.3`, `libgcc_s.so.1`, `libm.so.6`, `libc.so.6` and the loader. **Equal to 45719455339's** but for the version line | none needed |
| Inventory (the hosted run) | the release's CycloneDX SBOM for the Linux executable against `cargo metadata` | 167 library components; 168 crates resolved; the one difference is the root package `vsift-cli 0.3.0-rc.4`; none unresolved in the other direction. **Equal to 45719455339's** (167, 168, the root) | none needed. The SBOM lists the Rust graph only; the managed engines are not in it |
| RustSec | the database between `3eebb903ba6c` (2026-11-28) and `9f3c50ad6a9b` (2026-12-02): 21 commits; 10 advisory files added (`cap-async-std`, `cargo-component`, `curve25519-dalek`, `hipstr`, `libcrux-ecdsa`, `sad-rsa` twice, `sevenz-rust2`, `snow`, `wavers`), one modified (`better-macro`) and fifteen renamed from placeholder names (`openpgp-cert-d`, `sequoia-net`, `sequoia-openpgp`, `sqz`) | **none names a crate in either lockfile.** `fuzz/Cargo.lock` still has `rustix` 1.1.5 (RUSTSEC-2026-0486, already known); nothing else is new | none for what ships; observation 2 stands |
| GitHub alerts | code-scanning (open, fixed, dismissed), Dependabot (open, fixed, dismissed, auto-dismissed) and secret-scanning (open, resolved) alerts; CodeQL analyses since 2026-11-29 | 0 in each state of each store. 13 analyses since 2026-11-29, all with 0 results: `main` up to `3a249ea3b640` (2026-12-02, CodeQL 2.27.6, 29 rules) and the merge refs of #640, #641, #643, #649, #650 and #652 (the tagged commit's pull request). One, on #640's merge ref, ended "unsuccessful execution" and was followed by a successful one | none needed |
| GitHub's advisory database | Rust advisories published or updated from 2026-11-29; `actions` advisories updated from 2026-11-29 | Rust: GHSA-8wcq-xq25-7fhm (`cookie`, medium) and an update of GHSA-5v8v-66v8-mwm7 (`compu-brotli-sys`, among .NET packages); **neither crate is locked.** Actions: none | none needed |
| **FFmpeg: the records** | the NVD keyword `ffmpeg`, published 2026-11-29 to 2026-12-02 (2 records) and modified in the same window (62) | **No record was published from 2026-11-30 to 2026-12-02.** The two of 2026-11-29 (CVE-2025-71475, the AAC decoder's USAC configuration, and CVE-2025-71476, HEVC `decode_slice`, both Medium 6.8) are the addendum's two, fixed in every snapshot. The NVD analysed the records of 2026-11-09 on 2026-11-30 ("Analyzed"): some scores moved (the first score listed for CVE-2026-125210, -125211 and -125241 now reads 7.3, High, where the 29 Nov reading quoted 7.0), and no result changes, below | below |
| **FFmpeg: ancestry** | the tool over the 62 against `b19b76de5528`; `release/9.1` compared with it | **53 fixed** (ancestors or identical cherry-picks), **2 absent** (CVE-2026-125208, V4L2, and -125243, JPEG-LS: the addendum's "fixed nowhere", outside VSift's configuration), **7 name no commit**: CVE-2026-125202 (VAAPI), -125219 (VDPAU), -125237 (DPX with Vulkan), -125239 (DXVA2), -125248 (FFV1's Vulkan encoder) and -125249 (Vulkan decoding), all hardware paths VSift never selects, and CVE-2026-136946 (`simple-thumbnail`, not FFmpeg). **`release/9.1`'s head is `b19b76de5528` itself** (compare: identical, 0 ahead): no fix of a decoder, demuxer or protocol has landed on the 9.1 line after the pinned commit. The newest tags are `n9.1` and `n9.2-dev` | no finding |
| **FFmpeg: L-261's four records** | the addendum; the tool; the hosted runs on the tag | **Gone from the build this candidate installs.** The addendum shows each fix in `b19b76de5528` as an identical cherry-pick (CVE-2026-125262 of `fd6dfa613a`, -125241 of `27f612b306`, -125210 of `7c06aea6f0`, -125211 of `4ec127c826`); the tool says the same today. **What the hosted runs prove about the published bytes:** the published `0.3.0-rc.4`'s own plan names `ffmpeg_ffprobe n9.1-7-gb19b76de55-20261130` (58,722,972 bytes), downloads it, verifies its size and SHA-256 and activates it (`P14 published artifacts` 46794512006, the offline install), and with the published binary under test `setup install` installs it and `setup check` reports `ffmpeg version n9.1-7-gb19b76de55-20261130` from the managed store (`P13 managed smoke` 46794507321, Ubuntu). From the tag's source the Windows (`n9.1-7-gb19b76de55-20261130-win64`) and macOS (`n9.1-7-gb19b76de55-vsift-r1`) builds install the same way (46794516743) | L-261: fixed in `0.3.0-rc.4` (a dated note; the entry stays open until the stable) |
| CVE-2026-107678 ([L-144](known-limits.md#l-144), [#351](https://github.com/smormah/vsift/issues/351)) | the addendum; `P14 malicious media` on the tag | the addendum: fixed, its three commits ancestors of the new commit. Unchanged in the window. **Observed on the tag (46800078685), not asserted:** the hostile case `mp4-pssh-200000` (200,000 protection-system boxes) now completes ingest in 0.6 s and candidates (partial) in 0.7 s, where on `0.2.4-rc.1` candidates ended at VSift's 15 s deadline | fixed in the build; the entry is the stable's to resolve |
| [L-227](known-limits.md#l-227) (CVE-2026-120243 to -120247) | the addendum | fixed (all six fix commits ancestors); the two `libaribb24` records still name no commit. Unchanged in the window | the stable's to resolve |
| [L-122](known-limits.md#l-122) (CVE-2026-38350) | the addendum | unchanged: `86ddc8b438` is an ancestor; the tie stays by elimination | accepted (2026-10-05); unchanged |
| **The new surface: `libcurl` and what it brings** | BtbN's scripts at `c749f2e6`; curl's advisory list; OpenSSL's advisory of 2026-12-01; the NVD keywords `libcurl`, `curl`, `openssl`, `nghttp2`, `nghttp3`, `ngtcp2` and `libpsl`; the six projects' repository advisories | no advisory is High or critical **and** reachable; the section below has each library | observation 4 (OpenSSL 3.6's support) |
| **whisper.cpp v1.9.5** | the NVD for `whisper.cpp` and `ggml` modified from 2026-11-29; releases and advisories | `whisper.cpp`: 0. `ggml`: three, all naming llama.cpp (its RPC server, CVE-2026-137567, critical; `ggml_roll` and `ggml_acc_impl`, CVE-2026-138092 and -138094): the 29 Nov reading's, re-modified; VSift runs no RPC server and v1.9.5 calls neither function. No release after v1.9.6 (2026-11-23); 0 advisories | no new finding |
| **ONNX Runtime 1.31.0** | the NVD keyword `onnxruntime`; NuGet's registration of `Microsoft.ML.OnnxRuntime` | 0 records; NuGet marks no vulnerability on 1.31.0, 1.31.1 or 1.32.0, and lists nothing newer; the GitHub home still answers 404 | no finding; the gap of 29 Nov stands |
| **sherpa-onnx v1.13.8** | the NVD keyword `sherpa-onnx`; releases and advisories | 0 records modified in the window; no release after v2.0.3 (2026-11-22); 0 advisories | no new finding |
| **yt-dlp 2026.08.19** and **Deno 2.9.7** | the NVD keywords `yt-dlp` and `deno`; releases and advisories | yt-dlp: 0 records, no advisory, no release after 2026.11.23. Deno: one record matched the keyword, CVE-2026-133752, which names Symfony's Serializer, not Deno; no advisory; no release after v2.9.8 (2026-10-21) | no new finding |
| Runtime and build | the Node.js release index; Rust's releases; npm's registry; the Docker registry | **Node.js:** 22.23.5 (2026-11-11) and 24.22.3 (2026-11-10) are still the newest security releases of their lines; 24.23.0 (2026-11-30) is not a security release. **Rust:** 1.100.1 (2026-11-27) is still the newest; the pin is 1.99.1, and no security note. **npm:** `next` `0.3.0-rc.4` and `latest` `0.2.4` on all four packages. **Docker:** `ubuntu:24.04` now names `sha256:261d8cb462e9...` (it named `sha256:562111b88caa...` on 2026-11-29); the pin `sha256:68ee22004a91...` is still served | observation 3 (the image pin, as before) |

## The new surface: `libcurl`, its libraries and whether VSift can reach them

**What the new build links** (BtbN's scripts at `c749f2e6`, read through the API; the build's own configure line was read by the addendum from the P06 smoke runs 46456681933 and 46456689497):
FFmpeg newer than 9.0 is built `--enable-libcurl` (`scripts.d/50-libcurl/50-libcurl.sh`: `ffbuild_ffver <= 900` disables it). curl is built with OpenSSL, HTTP/2 (`nghttp2`), HTTP/3
(`ngtcp2`, `nghttp3`) and `libpsl`, and with DICT, FILE, GOPHER, IMAP, IPFS, LDAP, LDAPS, MQTT, POP3, RTSP, SMTP, TELNET, TFTP and WebSockets disabled, and without `libssh2`.

| Library | Version at `c749f2e6` | Advisories against it | Reachable from VSift? |
| --- | --- | --- | --- |
| curl | `d999cc6c6bb1` (2026-11-17), 427 commits after `curl-8_23_0` (tagged 2026-10-14); 8.24.0 is not released (`rc-8_24_0-3` is the newest tag) | curl's own list (239 records): **every record's last affected version is 8.22.0 or earlier**, so 8.23.0 and this commit fix all of them, the eight the addendum read among them. curl rates every record of 2026-10-14 Low but one, the HTTP/2 upload use-after-free CVE-2026-92392 (High), fixed in 8.23.0. The NVD's `libcurl` and `curl` records from 2026-10-01 and 2026-11-17 name curl's own records of 2026-10-14 or other products that use libcurl (Poppler, MISP, Symfony, NukeViet, Wavelog, Faveo, Wazuh-MCP-Server). No repository advisory since 2026-06-01 | no (below) |
| OpenSSL | `openssl-3.6.5` (the script's tag filter is `openssl-3.6.*`) | OpenSSL's advisory of 2026-12-01 (four records, published by the NVD on 2026-12-01): CVE-2026-120665 (Moderate, ECH, 4.x only), -120667 (Moderate, re-encoding a DER object of more than 4 GiB, 4.x only), -123780 (Moderate, a server's ClientHello buffer, 4.x only), -120666 (Low, AES-SIV with late AAD; 4.1, 4.0, 3.5 and 3.0 named). **The advisory says 3.6 is out of support and was not analysed.** The 47 records of the addendum's window (TLS, QUIC, DTLS, CMS, X.509, EVP) are unchanged | no (below); observation 4 |
| nghttp2 | `c785bf23f9` (after v1.71.0) | the NVD's 19 `nghttp2` records: the newest that names the library itself, CVE-2026-27135, is fixed in 1.68.1; CVE-2026-58055 is the `nghttpx` proxy, not the library; the rest name Node.js, Envoy or DNSdist. No repository advisory since 2026-06-01 | no |
| nghttp3 | `e06a63ac6a` (after v1.19.0) | 0 NVD records; no repository advisory | no |
| ngtcp2 | `9595a0dda7` (after v1.26.0) | CVE-2026-40170 (fixed in 1.22.1) and CVE-2024-52811 (older); the other two name curl and Unbound. No repository advisory since 2026-06-01 | no |
| libpsl | `88331dae18` (after 0.23.3) | one NVD record, CVE-2026-82209, which is curl's (fixed in 8.22.0, above), not libpsl's; no repository advisory | no |

**Why VSift cannot reach the `libcurl` protocol.** FFmpeg opens a network protocol only when an input names one, and **every FFmpeg input VSift opens is restricted to `-protocol_whitelist file`,
then forced to its own demuxer (`-f mov` or `-f matroska`)**: the probe (`ffmpeg_media.rs:226`), the frame command (`:324`), the visual samples (`:539`), the PCM decode (`:606`) and the evidence
listing (`ffmpeg_media/evidence.rs:510`). `crates/vsift-infrastructure/tests/ffmpeg_input_arguments.rs` holds every `-i` of those two files to that rule and counts their inputs (four and one).
The online-links join (`page_acquisition.rs:566`) gives each of its two inputs the same `-protocol_whitelist file` and forced demuxer. yt-dlp, the only other program that fetches for VSift, is run with
`--downloader native` and `--fixup never` (`page_acquisition.rs`, `FIXED_ARGUMENTS`), so it downloads over HTTPS itself and never starts an FFmpeg; its format selection admits only
`protocol=https` formats. So no FFmpeg that VSift starts opens a curl-backed protocol, and no curl, nghttp2, nghttp3, ngtcp2 or libpsl code runs for VSift. **OpenSSL in the build** is curl's TLS on
every system and, on Linux, also FFmpeg's own `tls` protocol: `25-openssl.sh` configures FFmpeg `--enable-openssl` on every target but Windows, and did so in the old build's scripts (`5031c6f1`, the
same `openssl-3.6.5`), so on Linux this is not new surface; on Windows it arrives with `libcurl`. Either way it runs only under a network protocol, which the whitelist refuses. **No High or critical
advisory is both against these versions and reachable, so there is no finding here.** VSift's own Linux executable links the system's `libssl.so.3` (above); that is the person's OpenSSL, updated by
their system. Of the 2026-12-01 records only CVE-2026-120666 (Low) names a 3.x line Ubuntu 24.04 ships (3.0), and it needs an application that passes AAD to AES-SIV after the plaintext,
which VSift's TLS use does not do (OpenSSL's own TLS, QUIC and CMS do not either, by the advisory).

## What it does not show, and what is weaker than it sounds

- **A reading of public records and public history, not a test of a binary.** Nothing ran FFmpeg on a crafted LCEVC, FLIC or ARIB stream; that the four fixes are in the build is shown by
  ancestry and by the build's version line, not by a reproducer.
- **The hosted runs show which build is installed, not its configure line.** The configure line of `n9.1-7-gb19b76de55` was read by the addendum from the P06 smoke runs, before the pin; no run on
  this tag prints it.
- **Reachability rests on VSift's own arguments, read from the source at the tag, and on FFmpeg's documented behaviour** that a whitelisted protocol list refuses every other protocol. Nothing ran a
  `libcurl` URL through VSift's FFmpeg to watch it refused.
- **OpenSSL 3.6 is out of support** (observation 4): records published from now on are not analysed for it by OpenSSL. That matters only if a network protocol is ever reached.
- **The window is four days.** The 2026-11-09 records were analysed by the NVD on 2026-11-30; records published in the last days are the least analysed.
- **Gaps carried over:** the worker image's packages are unscanned; the Windows and macOS executables' system libraries were not read; the native tools are not in the SBOM or in `cargo deny`;
  ONNX Runtime's release notes are unreadable.
- **A status, not a review of every alert:** zero alerts in an empty store shows that no alert was raised, not that the code is free of findings.

## Triage record

Nothing was opened as an issue and no register entry was added by the reading. Nothing was found that stops the release (`release.md` 6.27). **Accepted by the maintainer on 2026-12-02:** the
coordinator put the reading to the maintainer with its findings, "Do you accept the 2 Dec scan reading for rc.4?", and the answer was "Accept the reading" (recorded by the stable commit of `0.3.0`).

| Finding | Issue | Severity | Disposition |
| --- | --- | --- | --- |
| **L-261 (finding 1 of 2026-11-29): the four High FFmpeg records** | #645 | High (the records') | **fixed in `0.3.0-rc.4`**: the four fixes are in the pinned `b19b76de5528`, and the published candidate installs that build on every system. The entry stays open and leaves the register with the stable's records; #645 stays open |
| Observation 1 of 2026-11-29 (the 9.0 line moved past the old pin) | none | n/a | **closed by the re-pin:** the new build has 211 of the 215 fixes named on the mirror (the addendum), and nothing has landed on `release/9.1` after it |
| Observation 2: `fuzz/Cargo.lock` keeps `rustix` 1.1.5 (RUSTSEC-2026-0486) | none | information / low | unchanged; the fuzz harness only; for the planner's intake on `main` |
| Observation 3: the worker image pin is behind `ubuntu:24.04`, which moved again in the window | none | information / low | test, trial and offline-install images only, as ruled on 2026-11-04 |
| **Observation 4 (new): the OpenSSL in BtbN's 9.1 build is 3.6.5, and OpenSSL says 3.6 is out of support** | none | information / low | unreachable (only network protocols use it, and VSift whitelists `file`); BtbN's script follows `openssl-3.6.*`. For the planner: worth a line in the stable's reading, and a look at BtbN's next month-end build |
| **Observation 5 (new): the addendum said no test pins the online-links join's `-protocol_whitelist file`** | none | information | **read today:** an in-file unit test, `a_pair_is_joined_by_a_stream_copy_with_each_input_restricted` (`page_acquisition.rs`, since #561), pins the join's exact arguments, whitelist included. What is missing is narrower: the rule test `ffmpeg_input_arguments.rs` reads only `ffmpeg_media.rs` and `evidence.rs`, so a new input added elsewhere in `page_acquisition.rs` would not be held to the rule. The planner's follow-up for `main` stands, narrowed to that; it is not fixed here |
| CVE-2026-107678 (L-144, #351), L-227 (#272), L-122 (#272) | #351, #272 | medium, low, high (the records') | L-144 and L-227: fixed in the new build (the addendum); the stable's records decide the entries. L-122: accepted, unchanged |
| No other new finding on 2026-12-02 | none | n/a | none needed |

## The requests made (nothing personal went out)

Each was a read-only `GET` or `HEAD`, made with the client's own default identifier, with no key, no account, no cookie and no contact detail; no service asked for one.

| Host | Requests | What |
| --- | --- | --- |
| `services.nvd.nist.gov` | 15 | the keywords `ffmpeg` (published, modified), `whisper.cpp`, `ggml`, `onnxruntime`, `sherpa-onnx`, `yt-dlp`, `deno`, `libcurl`, `curl`, `openssl`, `nghttp2`, `nghttp3`, `ngtcp2`, `libpsl`; seven seconds apart |
| `curl.se` | 1 | curl's advisory list (`/docs/vuln.json`) |
| `openssl-library.org` | 1 | the advisory of 2026-12-01 |
| `nodejs.org` | 1 | the release index |
| `api.nuget.org` | 1 | `Microsoft.ML.OnnxRuntime`'s registration |
| `auth.docker.io`, `registry-1.docker.io` | 1 and 2 | an anonymous token; manifest reads for `ubuntu:24.04` and the pinned digest (no layer) |
| `registry.npmjs.org` | 4 | `npm view <package> dist-tags` for the four packages, with empty npm configuration files |
| `api.github.com` (`gh`, GitHub's own authentication) | a few hundred | this repository's alerts, analyses, runs and run logs; the advisory database; RustSec's history; the ancestry tool's commit and compare reads on `FFmpeg/FFmpeg`; BtbN's scripts and tree; curl's tags; the repository advisories and releases of curl, OpenSSL, nghttp2, nghttp3, ngtcp2, libpsl, whisper.cpp, sherpa-onnx, yt-dlp, Deno and ONNX Runtime; Rust's releases. **Two artifact downloads:** the run's `p14-scan-reading` (128,669 bytes, digest checked, deleted after the reading), and by mistake the Release dry run 46767633077's `publish-plan` artifact (eleven files, 1,422,514 bytes: the publish plan, the release notes, the asset and attestation-subject checksums, and the three platforms' SBOMs and third-party notices; no engine, model or archive), which the brief did not allow; it was deleted unopened on 2026-12-02 at about 10:49 UTC (only its file names were listed), the coordinator was told, and nothing from it is used here |

Nothing was written anywhere.

## Repeating it

The stable `0.3.0` runs `P14 scan reading` on its own tag and gets a short dated reading against this one (RQ-13 is `repeat`), as `0.2.4` did with run 41942985392. Compare the hosted figures with
this reading's (they equal 45719455339's), then make the read-only calls above over the window since 2026-12-02. For FFmpeg, run the ancestry tool against `b19b76de5528` and the head of
`release/9.1`, and read any commit on `release/9.1` after the pin that touches a decoder, demuxer or protocol. For the `libcurl` surface, read BtbN's scripts at the pinned commit and each project's
own advisories; read VSift's own arguments (the whitelist on every input, yt-dlp's downloader) before calling anything reachable. Look up a pinned action's advisories by its own version, compare both
lockfiles (the fuzz one too) with RustSec, compare the Node.js pins with the newest security release of their line, and compare the worker image pin with the digest `ubuntu:24.04` names.
