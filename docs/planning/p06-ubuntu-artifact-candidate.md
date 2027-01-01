# P06 Ubuntu x64 artifact review and hosted qualification

Date: 2026-09-13. Target for investigation: Ubuntu 24.04 x64 on a disposable
hosted runner. This is a read-only source and archive-inventory review, not an
accepted managed-install catalogue, compatibility result or P06 E2E checkpoint.
(Later position, 2026-11-01: P06 closed on the scope ADR 0015 narrowed it to and is
complete in the [delivery ledger](delivery-ledger.json); this record keeps its dated
position.)
No downloaded executable was run on the maintainer desktop.
On 2026-09-21 the exact set below was accepted into reviewed source for
**read-only Ubuntu 24.04 x86-64 plans**. That later decision does not turn the
hosted candidate experiment into a production installer, real-speech or P06
E2E test.

**2026-11-03:** the FFmpeg row below is the pin of `0.2.3` and earlier; `0.2.4` pins the month-end build of 2026-10-31 (`n9.0.2-39`), reviewed in [the section of that date](#2026-11-03-re-pin-ffmpeg-n902-39-the-month-end-build-of-2026-10-31).
**2026-10-18:** the whisper.cpp row below is the pin of `0.2.2` and earlier; `main` pins v1.9.5 from the build release `b5454`, reviewed in [the section of that date](#2026-10-18-re-pin-whispercpp-v195-build-b5454).

| Component | Direct publisher origin | Bytes | Independently calculated SHA-256 |
| --- | --- | ---: | --- |
| FFmpeg/FFprobe LGPL build | [BtbN 2026-08-31 month-end release](https://github.com/BtbN/FFmpeg-Builds/releases/tag/autobuild-2026-08-31-13-27), `ffmpeg-n9.0.1-11-ge47273f4d9-linux64-lgpl-9.0.tar.xz` | 113,372,924 | `204fc02692b11249c3e688ad18538ce2939129a1fc6abc32a6b2638a024496cf` |
| whisper.cpp CPU CLI | [Upstream v1.9.2 release](https://github.com/ggml-org/whisper.cpp/releases/tag/v1.9.2), `whisper-bin-ubuntu-x64.tar.gz` | 9,497,583 | `46811a3ecf584307480a220b9ef5ff81b7b22dc41577cbc274ce3afc61f753b1` |
| Multilingual `base` model | [Pinned model revision](https://huggingface.co/ggerganov/whisper.cpp/commit/80da2d8bfee42b0e836fc3a9890373e5defc00a6), `ggml-base.bin` | 147,951,465 | `60ed5bc3dd14eea856493d334349b405782ddcaf0028d4b5df4088345fba2efe` |

The two archives were downloaded from their release URLs to a temporary review
directory. Their calculated digests matched the publishers' release-asset digests.
The model row repeats the previously verified pinned LFS value; this review did
not download it again. BtbN says the month-end release is retained for two years,
so catalogue acceptance requires an explicit expiry and reviewed replacement.
It must not silently switch to a floating `latest` asset.

The [BtbN release tag](https://github.com/BtbN/FFmpeg-Builds/releases/tag/autobuild-2026-08-31-13-27)
resolves to build-repository commit
[`8267213e26c1031621e6e1210fe3aa4867214f6a`](https://github.com/BtbN/FFmpeg-Builds/tree/8267213e26c1031621e6e1210fe3aa4867214f6a).
That snapshot contains the publisher's
[packaging script](https://github.com/BtbN/FFmpeg-Builds/blob/8267213e26c1031621e6e1210fe3aa4867214f6a/build.sh),
[Linux x64 LGPL variant](https://github.com/BtbN/FFmpeg-Builds/blob/8267213e26c1031621e6e1210fe3aa4867214f6a/variants/linux64-lgpl.sh),
and [dependency build scripts](https://github.com/BtbN/FFmpeg-Builds/tree/8267213e26c1031621e6e1210fe3aa4867214f6a/scripts.d).
The binary version suffix resolves to upstream FFmpeg commit
[`e47273f4d9227152dcbf543cebaf9e2430ddbcc4`](https://github.com/FFmpeg/FFmpeg/commit/e47273f4d9227152dcbf543cebaf9e2430ddbcc4).
The [whisper.cpp v1.9.2 tag](https://github.com/ggml-org/whisper.cpp/tree/306c88f4d1286aec1bf96e544632897886af5501)
resolves to `306c88f4d1286aec1bf96e544632897886af5501`.
These links identify available source and build inputs; they do not prove that
every dependency at build time is reproducible from those snapshots or supply
a cryptographic publisher signature for either binary. A future catalogue must
retain the independently calculated fixed archive hashes above as its trust
anchor and disclose the publisher/source links.

For this month-end candidate, stop issuing new install plans by **2028-08-01**
unless a replacement archive is reviewed and pinned. This proposed cutoff is
one month before the publisher's two-year retention window ends; it is a
maintenance policy, not a promise that GitHub will serve the asset until then.

The FFmpeg archive contains 73 entries, 66 regular files, no links and
370,667,773 expanded bytes. These selected regular files were hashed from the
verified archive without execution:

On 2026-09-14 the same publisher URL was downloaded to a temporary review
file on the maintainer machine, measured at 113,372,924 bytes and verified
against the pinned SHA-256 above. No executable was run. Opt-in Rust test
`p06_ffmpeg_archive` (`2a960ba`) passed the production read-only XZ/tar
inventory reader with exactly 73 entries and 370,667,773 declared expanded
bytes. The local inspection took about 82 seconds. This proves format
compatibility for fixed archive bytes only, not production time/resource
suitability, extraction or managed installation.

The later selected-file integrity increment (`5454dcb`) updates this opt-in
test to compare the three selected regular files below against their recorded
size and SHA-256 while inspecting the complete archive. The earlier run above
predates this additional assertion. A fresh opt-in run against the pinned
publisher URL passed on 2026-09-14 after the archive size and SHA-256 matched;
the selected-file inspection took 145.67 seconds without executing binaries.

The contained-staging increment (`57b8113`) changes this opt-in test to write
only `LICENSE.txt`, `ffmpeg` and `ffprobe` as private regular files under an
empty temporary directory capability, then removes that temporary directory.
It does not grant executable permission, run the files or activate the layout.
On 2026-09-15 a fresh publisher download matched the pinned whole-archive size
and SHA-256, and the updated opt-in staging test passed in 106.30 seconds. The
temporary selected files were removed without execution.

| Relative file under its version root | Bytes | SHA-256 |
| --- | ---: | --- |
| `LICENSE.txt` | 7,651 | `da7eabb7bafdf7d3ae5e9f223aa5bdc1eece45ac569dc21b3b037520b4464768` |
| `bin/ffmpeg` | 116,038,416 | `ed57193f048a65bfb0aa3c360639d7f7109ca014405201e3ea478c9ca4ea20fc` |
| `bin/ffprobe` | 115,829,520 | `0e3357bef1737ec02ae600e7f6e4e409966d8d0647521ca523c622be574137b7` |

On 2026-09-14 the pinned FFmpeg archive was downloaded again from the same
publisher URL into a temporary file, verified against the SHA-256 above, and
inspected without executing a binary. Its sole `LICENSE.txt` is the GNU Lesser
General Public License **version 3** text, matching the selected file hash
above. This is a concrete archive notice, not a complete inventory of every
compiled library's licence or corresponding source. The [publisher release](https://github.com/BtbN/FFmpeg-Builds/releases/tag/autobuild-2026-08-31-13-27)
labels this asset `LGPL, static`; [FFmpeg's own licence guidance](https://ffmpeg.org/legal.html)
explains that build configuration and linked components matter. A managed plan
must link the exact archive notice and the build's source/configuration
references, and describe the build accurately without claiming legal clearance.

The whisper.cpp archive contains 44 entries, 35 regular files, eight symbolic
links and 24,519,182 expanded bytes. It includes an MIT `LICENSE` file. The
following selected regular files were hashed from the verified archive:

On 2026-09-14 the same publisher URL was downloaded to a temporary review
file on the maintainer machine, measured at 9,497,583 bytes and verified
against the pinned SHA-256 above. No executable was run. Opt-in Rust test
`p06_whisper_archive` (`c52df98`) independently verified the file digest,
then passed the production read-only gzip/tar inventory reader with exactly
44 entries, 24,519,182 declared expanded bytes and all eight reviewed link
headers. This proves format compatibility for the fixed archive bytes only;
it does not qualify extraction, runtime behaviour or a managed install.

The later selected-file integrity increment (`5454dcb`) updates this opt-in
test to compare the six selected regular files below against their recorded
size and SHA-256 while inspecting the complete archive. The earlier run above
predates this additional assertion. A fresh opt-in run against the pinned
publisher URL passed on 2026-09-14 after the archive size and SHA-256 matched;
the selected-file inspection took 2.48 seconds without executing binaries.

The contained-staging increment (`57b8113`) changes this opt-in test to write
only the six reviewed regular files as private flat files under an empty
temporary directory capability, then removes that directory. None of the eight
archive symlinks is materialized. This does not create the required reviewed
regular-file aliases, grant executable permission, run a binary or activate the
layout.
On 2026-09-15 a fresh publisher download matched the pinned whole-archive size
and SHA-256, and the updated opt-in staging test passed in 2.47 seconds. The
temporary selected files were removed without execution.

On 2026-09-15 a fresh pinned whisper.cpp publisher archive also passed
exact-byte import into the positively marked per-user managed-data root,
gzip/tar selected-file assembly beneath that artifact's private stage,
`whisper-cli` size/SHA-256 recheck and explicit discard. This exercised the
owned composition, still without executable modes, aliases, smoke or
activation; it does not accept the candidate as a managed source.

The next owned-runtime-layout increment takes the same exact archive through
a separate private runtime copy. Six reviewed SONAME aliases are regular-file
copies from the selected versioned libraries, never extracted symlinks;
`whisper-cli` receives Unix owner-only executable mode. The opt-in Rust test
rechecks all twelve runtime files and then discards runtime, payload and
artifact without executing the candidate. This confirms the production
layout primitive accepts the pinned archive bytes. It does not qualify
runtime compatibility, model-backed smoke, notice/source closure, catalogue
acceptance or installation.

The opt-in hosted workflow now composes that ignored Rust integration check
before its separate Python candidate smoke. It obtains a fresh bounded,
SHA-256-verified archive on the disposable Ubuntu runner, exercises the
production owned import/payload/runtime/discard path without binary execution,
and removes the downloaded archive even if the check fails. The later Python
step independently downloads and executes pinned candidate inputs. Protected
[run 35053264628](https://github.com/smormah/vsift/actions/runs/35053264628)
passed this composition on Ubuntu 24.04. The Rust production-layout check took
3.48 seconds and explicitly discarded its runtime before the independent
candidate execution. This target-host evidence does not establish an atomic
install or accept a catalogue.

| Relative file under `whisper-bin-ubuntu-x64/` | Bytes | SHA-256 |
| --- | ---: | --- |
| `LICENSE` | 1,078 | `94f29bbed6a22c35b992c5c6ebf0e7c92f13b836b90f36f461c9cf2f0f1d010d` |
| `whisper-cli` | 976,312 | `61fa94d25ba9a4695118883011f35e8521c158145ec73bcd8805a7c11760e6d7` |
| `libggml.so.0.18.1` | 54,936 | `1985fa3dc169a16715a0998da0a075b29be8f68ea2501e3c043be53be7f11857` |
| `libggml-base.so.0.18.1` | 910,680 | `bc41368cecccc3db8b4f52ad168b51413ee6c005a772b1d3e4f4b3bb47777553` |
| `libggml-cpu-x64.so` | 878,024 | `b7c084e19dc63a83acf9d6dac8d2cba089026996bf805659e10d650d5a51c216` |
| `libggml-cpu-alderlake.so` | 1,013,360 | `53633ffd2a2c668ae08a283b38821a88c61523de2e407096a0c1b6a1cad1d41e` |
| `libggml-cpu-cannonlake.so` | 1,074,912 | `b28b1ac4709a87c8868921b30eae141aaf8f4d8fb620b584d453cfef5eb698f0` |
| `libggml-cpu-cascadelake.so` | 1,070,816 | `643f51af219a74b86178992eabbcb683d9f37a38b81d1e9ad63605874331477c` |
| `libggml-cpu-cooperlake.so` | 1,070,816 | `e02b7d041ddbf19a9f1a0a0f61d54e6d8bb6072b6ee09c001e2dd0b4c3b74398` |
| `libggml-cpu-haswell.so` | 1,017,456 | `4e6e0cfe5f94806bf38e3f75d8128df6c65ab8c8c9cf279e392bd9c0b6d5c1f7` |
| `libggml-cpu-icelake.so` | 1,070,816 | `89248d02d6aa6f06f64a654139f9c1e7cedf4215407f49c8930af98db2df8bf3` |
| `libggml-cpu-ivybridge.so` | 951,704 | `c7b66231986e403482de7ef7474b59523ef5968f1c923f12519a30fdc4567741` |
| `libggml-cpu-piledriver.so` | 951,704 | `5e0e0bc4c3ab21bc4ff43386d1f683c9b07f9a7ce0f6786b0dab7a19570991d5` |
| `libggml-cpu-sandybridge.so` | 959,896 | `fccf45830c2929fe8261064c987fc94da85afdb7fc57cfaae52132cbbeda825c` |
| `libggml-cpu-sapphirerapids.so` | 1,337,176 | `fb4f9e70b2d83220165afad2073be0ea36ad8e91829f84753c7e9bf7e0b38a54` |
| `libggml-cpu-skylakex.so` | 1,074,912 | `089070b665ba61e8c34f61c9f6d7cf86df5d71847522ecb434d23afb16d466fb` |
| `libggml-cpu-sse42.so` | 881,976 | `f0d5d2cf7dbfd3081be59b6ba97a34399c4954a2f8b1ba8d80d9894545225f8e` |
| `libggml-cpu-zen4.so` | 1,070,816 | `d17c9e99888b523b1699603b9453594fd47d1e2e686c77dff32d125f7b0c6c36` |
| `libwhisper.so.1.9.2` | 611,280 | `afd9560fa2dd20a7c0f9aa682f9c4f339b2d223f2ad6fa200fc229bc3b1606d6` |

The selected `LICENSE` matches [whisper.cpp v1.9.2's MIT notice](https://github.com/ggml-org/whisper.cpp/blob/v1.9.2/LICENSE).
The [pinned model card](https://huggingface.co/ggerganov/whisper.cpp/blob/80da2d8bfee42b0e836fc3a9890373e5defc00a6/README.md)
declares MIT for the converted Whisper weights and identifies their OpenAI
origin; [OpenAI Whisper's notice](https://github.com/openai/whisper/blob/main/LICENSE)
is MIT. These are publisher/repository disclosures; no model bytes were
redownloaded during this notice inspection.

The symlinks are expected SONAME aliases and parakeet aliases in the upstream
archive. P06's extraction policy must not blindly materialize archive links.
One candidate transformation is to select and verify required regular files,
then create reviewed regular-file copies for required SONAME aliases; this is
not accepted until a hosted compatibility test establishes the exact required
libraries and the security tests reject malicious link metadata. Do not infer
that `whisper-cli --help` proves model-backed operation.

Before catalogue acceptance, verify binary-specific notices and corresponding
source references, pin the complete required file/alias inventory, run bounded
F01 media and model-backed smoke on hosted Ubuntu 24.04, measure resource use,
test malicious archives and failures, then prove the production installer and
P06 E2E stage. Supplied tone audio cannot prove speech accuracy. Manual/BYO
fallback remains necessary on every named target.

## Opt-in hosted experiment

`.github/workflows/p06-ubuntu-candidate-smoke.yml` runs a candidate-only Python
qualification script on a disposable Ubuntu 24.04 x64 runner with no repository
permissions or persisted checkout credentials. Before that script, the workflow
now downloads fresh pinned whisper.cpp bytes with the same bounded verifier and
runs the production Rust owned-runtime integration check without executing the
candidate. The Python script independently repeats the recorded archive/model
hashes, checks archive budgets and paths, extracts only the selected regular
files, materializes reviewed SONAME aliases as regular copies, and runs FFprobe,
FFmpeg and whisper.cpp against owned F01 tone media. Five local archive and
diagnostic guardrail tests and read-only selected-file extraction passed in the
last recorded run. The workflow is not the production installer and does not
prove real-speech accuracy or resource suitability.

Protected [PR #61](https://github.com/smormah/vsift/pull/61) merged this
candidate runner as `a9ecd1b` after Ubuntu, Windows and macOS Quality,
Governance, Documentation, strict-worker, dependency policy/review and
CodeQL/Rust checks passed. The opt-in [hosted run 34782768288](https://github.com/smormah/vsift/actions/runs/34782768288)
passed on Ubuntu 24.04.5 x64, glibc 2.39, kernel
`6.17.0-1022-azure`, runner image `20260907.300.1`. It verified both archive
hashes and downloaded model hash, selected-file hashes, non-link alias layout,
FFprobe F01 inspection, FFmpeg 16 kHz mono audio extraction and whisper.cpp
model-backed inference. Four archive guardrail tests passed in the same job.
The FFmpeg and FFprobe executables reported
`n9.0.1-11-ge47273f4d9-20260831`.

This is candidate compatibility evidence only. F01 audio is a tone, so the run
cannot measure speech accuracy. It did not measure peak resources, run the Rust
installer, qualify arbitrary Ubuntu desktop configurations, resolve binary
notices or close D-01..D-10 and the P06 E2E stage. The link-copy layout needs a
full required-library inventory and production extraction tests before it can
become an accepted catalogue entry.

## Follow-up hosted observation

Protected [PR #68](https://github.com/smormah/vsift/pull/68) merged the
bounded diagnostic runner as `78e005d` after Ubuntu and Windows Quality and
all other required checks passed. Its first macOS Quality attempt hit the
existing intermittent P03 `Busy` failure tracked in
[issue #66](https://github.com/smormah/vsift/issues/66); the unchanged-commit
rerun passed. The opt-in [hosted Ubuntu run 34851335044](https://github.com/smormah/vsift/actions/runs/34851335044)
then passed all five archive/diagnostic guardrail tests and verified the two
archive hashes, model hash, selected files, F01 media operations and model-backed
inference on Linux `6.17.0-1022-azure` x64 with glibc 2.39.

The pinned FFmpeg binary reported `n9.0.1-11-ge47273f4d9-20260831`. Its
observed build configuration included `--enable-version3`, `--enable-openssl`,
`--enable-libx264` **absent** (`--disable-libx264`), `--disable-libx265` and
`--disable-libfdk-aac`; the full bounded configuration is in the hosted job
log. `ffmpeg -L` printed a GNU Lesser General Public License statement; the
script captured only one line of that multi-line statement, so the archive's
independently checked LGPL version 3 `LICENSE.txt` remains the precise notice
evidence. This does not enumerate the obligations or source location of every
compiled component. A plan-facing notice and source reference review remains
open.

F01 model-backed inference took **23.05 seconds**. The runner reported
**290,820 KiB** as the largest peak RSS among *all* child processes in the
smoke, including archive/media operations, using Linux `RUSAGE_CHILDREN`.
That figure is not an isolated whisper.cpp memory measurement or a controlled
resource qualification. F01 is tone-only, so it cannot establish speech
accuracy. These observations do not exercise the production Rust installer,
promote this candidate to an accepted catalogue, or close D-01..D-10/P06 E2E.

## Production-layout hosted checkpoint

Protected [PR #97](https://github.com/smormah/vsift/pull/97) merged the hosted
production-layout checkpoint as `a405e33` after all protected Ubuntu, macOS and
Windows quality, documentation, governance, strict-worker, dependency and Rust
analysis checks passed. The manually dispatched
[Ubuntu run 35053264628](https://github.com/smormah/vsift/actions/runs/35053264628)
then passed five Python guardrail tests and a fresh pinned whisper.cpp download.
The Rust production path imported the exact archive, assembled the selected
payload, prepared and rechecked the twelve-file runtime, and discarded runtime,
payload and artifact without candidate execution in 3.48 seconds.

The subsequent independent candidate experiment again verified both archives
and the pinned model, observed FFmpeg/FFprobe
`n9.0.1-11-ge47273f4d9-20260831`, and passed F01 model-backed inference in
23.03 seconds. The largest child peak RSS across the whole smoke was 291,688
KiB on Linux `6.17.0-1022-azure` x64 with glibc 2.39. F01 remains tone-only,
and the resource figure is not an isolated provider measurement. The run does
not exercise plan acceptance, atomic activation, repair/rollback/uninstall or
the D-01..D-10/P06 E2E matrix.

## Reviewed production-smoke policy

Catalogue revision `ubuntu-24.04-x86_64-2026-09-22-r2` converts the successful
candidate inputs into a typed, digest-bound policy for the future production
executor. It pins F01 at 76,500 bytes and SHA-256
`65cec002d7dd8747e8ceb76f25270d35f38bfe354292e3c07bfa6169e2445070`,
the observed FFmpeg and FFprobe build prefixes, 64 KiB per captured stream and
transcript, 256 KiB for generated WAV audio, 60 seconds for media work, 180
seconds for inference, and 16-kHz mono audio. The exact build prefixes are
`ffmpeg version n9.0.1-11-ge47273f4d9-20260831` and
`ffprobe version n9.0.1-11-ge47273f4d9-20260831`.
All values participate in plan acceptance. This is a reviewed decision derived
from the hosted observations, not a production smoke result; D-06 stays open
until the Rust transaction executes and cleans up this policy before activation.

## 2026-10-04 refresh candidate: n9.0.2-22 (reviewed, **not accepted**)

P14 PR 7b ([#272](https://github.com/smormah/vsift/issues/272); the reading is the addendum of
[`p14-scan-reading-2026-10-02.md`](p14-scan-reading-2026-10-02.md)). The maintainer decided on
2026-10-04 to refresh the reviewed FFmpeg. This section is the review of the newest build of the
catalogue's variant, in the form of the review above; it does **not** change the catalogue, which
still pins the 2026-08-31 build, and it is not a pin. Why the pin does not move yet is under
"Retention" below.

| Item | Shipped pin (catalogue revision `ubuntu-24.04-x86_64-2026-09-22-r2`) | Refresh candidate |
| --- | --- | --- |
| Release | [`autobuild-2026-08-31-13-27`](https://github.com/BtbN/FFmpeg-Builds/releases/tag/autobuild-2026-08-31-13-27), month-end | [`autobuild-2026-10-03-18-14`](https://github.com/BtbN/FFmpeg-Builds/releases/tag/autobuild-2026-10-03-18-14), a daily build published 2026-10-03T18:14:54Z |
| Asset | `ffmpeg-n9.0.1-11-ge47273f4d9-linux64-lgpl-9.0.tar.xz` | `ffmpeg-n9.0.2-22-g46d8f462ee-linux64-lgpl-9.0.tar.xz` |
| Bytes | 113,372,924 | 137,945,828 |
| SHA-256 | `204fc02692b11249c3e688ad18538ce2939129a1fc6abc32a6b2638a024496cf` | `e1097ccc18f89e6723c0e3f31737c11636063f49b22902adaaa68ba414b7ff0e` |
| Build scripts (BtbN) | `8267213e26c1031621e6e1210fe3aa4867214f6a` | `9acad4a9ef1583096af7836cc1e9c8cbcb4d3950` (65 commits later) |
| FFmpeg source | `e47273f4d9227152dcbf543cebaf9e2430ddbcc4` (n9.0.1 plus 11) | `46d8f462eeb87ee1f704d8c44a0ee24fca471ad1` (n9.0.2 plus 22; 95 commits later) |
| Entries / expanded bytes | 73 / 370,667,773 | 73 / 450,447,717 (66 regular files, 7 directories, no links) |
| `bin/ffmpeg` | 116,038,416 bytes, `ed57193f…4ea20fc` | 142,612,616 bytes, `d37bafb28c3b738bcaf3aee2a5383820e58f218cae034487ebb4b3cfa6c41e47` |
| `bin/ffprobe` | 115,829,520 bytes, `0e3357be…74137b7` | 142,383,176 bytes, `466152cc3d23806e44e77fecdfa42a32c145bb5892dcc63c5504d131c7e35992` |
| `LICENSE.txt` | 7,651 bytes, `da7eabb7…4464768` | the same bytes (the LGPL version 3 text) |

The archive was downloaded on 2026-10-04 over HTTPS by the repository's own bounded downloader into an
ignored folder of a worktree (size capped at the publisher's, redirects HTTPS only), its SHA-256
calculated independently and equal to the digest GitHub shows for the release asset, read through
the archive index and the three selected files (nothing was extracted to disk or run), then deleted.

- **Two reviewed bounds refuse it.** The tar stream cap in the catalogue (400,000,000 bytes) is below
  the expanded size, and the XZ compressed-size cap `MAX_XZ_ARCHIVE_BYTES` (128 MiB, 134,217,728) is below
  the archive. A pin of this build needs both raised (the evidence branch used 500,000,000 and 150 MiB,
  157,286,400), each a reviewed decision on a bound that exists to stop a decompression bomb. If the
  archive, the selected payload and the runtime copy exist at once, the installer's peak disk use for
  this component rises from about 580 MB to about 710 MB (arithmetic from the sizes, not a measurement);
  `install.md` advises 1 GB free, which would then be closer to the line.
- **The recipe changed, not only the version.** BtbN's build scripts moved by 65 commits between the two
  releases. The recorded configuration (`ffmpeg -L`'s `configuration` line, captured by the hosted
  smoke) differs from the shipped build's by exactly three components, `--enable-librsvg`,
  `--enable-lcms2` and `--enable-vapoursynth` (and the `--extra-version` date), which accounts for
  the 22 percent growth: librsvg brings the GLib, Cairo and Pango libraries and a Rust runtime into a
  static binary. VSift reaches none of them (it forces `-f mov` or `-f matroska`, allows only the `file`
  protocol and builds its own filter graphs), but it is more third-party code in a binary whose
  compiled-component licence and source inventory is already not claimed. Accepting this build needs that
  inventory reviewed again for the three, which this review did not do.
- **The upstream difference.** 95 commits, listed with their reachability in the addendum above: 17 touch
  code VSift runs for a supported stream. None of the 47 records of the scan reading is fixed only here.

**Hosted evidence on the candidate** (branch `p14-pr7b-ffmpeg-candidate-evidence`, commit `f4695c3`:
the pins, the bounds, the version strings and the catalogue revision `…-2026-10-04-r3`; **not part of
the pull request and never to be merged**; run on Ubuntu 24.04 runners with no repository secret):

| Workflow and run | Result |
| --- | --- |
| `P06 Ubuntu candidate smoke`, [37164086257](https://github.com/smormah/vsift/actions/runs/37164086257) | Passed. The five guardrail tests; the production layout checks (whisper.cpp archive 4.40 s, FFmpeg archive **120.80 s**, model 28.62 s); FFmpeg and FFprobe report `n9.0.2-22-g46d8f462ee-20261003`; F01 media operations and model-backed inference passed in **1.70 s**; largest child peak RSS across the smoke **293,188 KiB** (the shipped build: 290,820 and 291,688 KiB in the two runs above). Tone audio only, as before. |
| `P13 managed smoke`, [37164083942](https://github.com/smormah/vsift/actions/runs/37164083942) | Passed, three jobs, from the source build of the branch. The pinned smoke before activation (layout, banners, media fixture, speech fixture and recheck in 4.8 s, and the banner-mismatch negative control); the real `setup plan`, `setup install`, `setup check` and a rerun (`[ok] FFmpeg … [managed version]`; warm `setup check` 0.72 s, first `frame get` 0.37 s, warm 0.24 s, as in L-087); the install end to end with the two kills and the local-ASR journey (61.5 s) |
| `P07 local ASR`, [37164090634](https://github.com/smormah/vsift/actions/runs/37164090634) | See [`p14-qualification.md`](p14-qualification.md) section 19. |

**Retention.** BtbN's README (read 2026-10-04): the last build of each month is kept for two years and the last
14 daily builds are kept. This candidate is a daily build: it will be deleted when 14 newer daily builds exist,
about 2026-10-17. A catalogue that pins it stops being installable then, for every VSift release that names it
(`setup install` fails closed at the download with `DOWNLOAD_FAILED`; nothing activates; installed tools keep
working), and the catalogue's `stop_new_plans_at` (2028-08-01) would still say it is good until 2028, which
would be false. A clock short enough to be true would make every test that plans an install fail on that day.
So the rule is the one of 2026-09-13, stated again: **pin a month-end build only.**

**Procedure for a re-pin** (a new catalogue revision). The intended next pin is **the last build of October 2026
(2026-10-31, kept two years)** once it exists. When: **before the candidate cut, if the cut can wait for it** (a
catalogue change is a change under `crates` and makes every evidence item scoped to it stale, so a re-pin after
the cut means a second candidate); if the candidate is cut before 2026-11-01 it ships the shipped pin and the
re-pin waits until **after the stable**, not between the two. What blocks it: the build existing and being on
a line the reading covers (a new upstream line is a new review); the maintainer accepting the raised bounds
and the compiled-component inventory; the hosted smokes and the pull request's CI passing; the reading for it.
The reasoning, and what existing installs do, are in the addendum's "The next pin" in
[`p14-scan-reading-2026-10-02.md`](p14-scan-reading-2026-10-02.md#the-next-pin-and-what-existing-installs-do).

1. Choose the build: the last release of the month, variant `linux64-lgpl` of the newest release branch (or the line the
   catalogue then follows); read the scan reading's method for it (`tools/p14-campaigns/ffmpeg-ancestry.cjs`)
   and record the numbers beside the previous ones.
2. Download it with the bounded downloader; record bytes, SHA-256 (equal to the publisher's digest), the
   inventory (entries, expanded bytes, links), the three selected files and the build scripts' commit;
   compare the recorded `configuration` line with the shipped build's.
3. Raise the two bounds only as far as the new archive needs, with a note here; update the catalogue (the
   literals, the revision, the stop date from the new retention), `p06_ffmpeg_archive.rs`, the two Python
   smoke pins, the version strings of the snapshot tests and the non-frozen schema examples. The frozen
   0.1.0 examples, the corpus and the agent-trial container stay as they are. The evidence branch's single
   commit (`f4695c3`) is the template for exactly these edits.
4. Run the same hosted workflows on the branch (`P13 managed smoke`, `P06 Ubuntu` and `P06 Windows candidate
   smoke`, `P07 local ASR`), then `P14 journeys` and the campaigns on the release candidate that carries it.
5. Record the retention (the month-end date and the two-year end) and the new stop date.
6. Say in the release notes that the new pin reaches new installs only: an installed FFmpeg that verifies is
   not replaced (`setup remove ffmpeg_ffprobe`, then an install, replaces it).

This candidate is **not accepted**: the maintainer has not accepted it into the catalogue, the retention
rule forbids pinning it, two bounds and the compiled-component inventory are open, and the candidate-time
reading of RQ-13 is not done.

## 2026-10-18 re-pin: whisper.cpp v1.9.5 (build b5454)

Cycle 2 ([#322](https://github.com/smormah/vsift/issues/322), [#399](https://github.com/smormah/vsift/issues/399),
[L-137](known-limits.md#l-137)). This section is the review of the new whisper.cpp bytes, in the form of the
review above, and the catalogue on `main` now pins them (revision `ubuntu-24.04-x86_64-2026-10-18-r3`,
for `0.2.3`; the published releases up to `0.2.2` keep v1.9.2). FFmpeg and the models are unchanged.
**The maintainer has not reviewed this re-pin yet**, and the binaries' retention is open
([L-181](known-limits.md#l-181)).

| Item | Earlier pin (`0.2.2` and before) | Re-pin |
| --- | --- | --- |
| Release | [v1.9.2](https://github.com/ggml-org/whisper.cpp/releases/tag/v1.9.2) (2026-08-04), its own assets | [v1.9.5](https://github.com/ggml-org/whisper.cpp/releases/tag/v1.9.5) (2026-10-06), whose assets are those of the build release [`b5454`](https://github.com/ggml-org/whisper.cpp/releases/tag/b5454) that its notes name |
| Source commit | `306c88f4d1286aec1bf96e544632897886af5501` | `d1be6fde11ac6e0407606b4e42fe72d34add8037` (the annotated tag `v1.9.5` and the tag `b5454` both resolve to it) |
| Build | upstream's release workflow at the tag | upstream's release workflow on `master` at that commit (`WHISPER_BUILD_IS_DEV=OFF`, `GGML_CPU_ALL_VARIANTS=ON`, `GGML_BACKEND_DL=ON`, Ubuntu 22.04 runner), with a GitHub SLSA build-provenance attestation naming the commit and upstream run 37476924266 (read through the attestation API; the signature was not verified here) |
| Archive | `whisper-bin-ubuntu-x64.tar.gz`, 9,497,583 bytes, `46811a3e…f753b1` | `whisper-bin-ubuntu-x64.tar.gz`, **10,364,195** bytes, SHA-256 **`a72becf15d7917f990f6313867a52638b82b7f9ef237fb0c980dac56a135781c`** (GitHub's published digest for the asset and the attestation's subject; the hosted download matched it) |
| Entries / expanded bytes | 44 / 24,519,182 | 47 / 28,128,870 (the tar stream is about 28.2 MB, under the reviewed 30,000,000 cap, which is unchanged) |
| Selected files | 19 | the same 19 roles: `LICENSE` (same bytes), `whisper-cli` (976,312 bytes, `110a858e…`), `libggml.so.0.26.0`, `libggml-base.so.0.26.0`, `libwhisper.so.1.9.5`, the generic and 13 optimised CPU backends |
| Archive links | 8 | 8, the same names with the new versions (ggml 0.18.1 to 0.26.0, whisper and parakeet 1.9.2 to 1.9.5); the two parakeet links stay unselected |

**How the per-file values were read without a download to a developer machine.** Upstream publishes only
the archive's digest. `tools/p06_archive_inventory.py` (new, with its tests) fetches a pinned archive on a
hosted runner with the smokes' bounded, HTTPS-only download, checks its size and SHA-256 against the pin,
then walks the archive index and hashes every regular file without extracting anything or running it. The
`P06 Ubuntu candidate smoke` and `P06 Windows candidate smoke` workflows run it before their other steps and
print the inventory as JSON and in the job summary. The first dispatch (runs
[39159588381](https://github.com/smormah/vsift/actions/runs/39159588381) and
[39159591141](https://github.com/smormah/vsift/actions/runs/39159591141), with the archive pins already moved and
the per-file pins not) gave the inventory and failed, as expected, at the first per-file check; the per-file pins
were copied from it into the catalogue (`WHISPER_FILES`), `tools/p06_ubuntu_candidate_smoke.py` and the opt-in
`p06_whisper_archive` test.

**What changed upstream that VSift could meet** (a reading of `examples/cli/cli.cpp`, `src/whisper.cpp`,
`include/whisper.h` and the build files at both tags; nothing was run here):

- **The command line VSift passes** (`-m -f -of -ojf -np -l auto -t <n> -p 1 -bs 5 -bo 5 -sns -ng`): no flag,
  default or help line changed, and the `-ojf` writer is untouched, so the parser and its v1.9.2 fixtures still
  describe the output. New: exit status 3 when the model file is missing and 11 when an input or output file
  failed (before, a JSON file that could not be written still exited 0). The adapter reads any non-zero exit,
  and a missing JSON file, as `ProviderFailed`, so its behaviour is the same. The backend loader now runs after
  `-np` silences the log, so the loader line no longer reaches standard error (VSift ignores it either way).
- **Model loading:** the loader rejects a tensor header with `n_dims` outside 0 to 4 and a tensor type outside
  ggml's types (the two model-file fixes, CVE-2026-110810 among them), and a VAD model whose layer count is not
  4; the file format is unchanged, and both pinned models load (P07 below). `include/whisper.h` is byte-identical.
- **Recognition:** the short-audio read is clamped (`8631825d`); decoder 0's random generator is re-seeded per
  call, which matters only for several calls on one state (VSift runs one chunk per process); an integer
  overflow in `whisper_full_parallel` is fixed (VSift passes `-p 1`); the rest is new accelerator back ends
  (Vitis AI, compiled out here, and an Apple encoder read from the variable `ANEFORGE_ENCODER`, which VSift
  never sets: the child's environment is cleared).
- **ggml** moves from 0.18.1 to 0.26.0 (most of the 582 commits are back ends for other hardware).

**Hosted evidence on the re-pin's branch (2026-10-18), all green:**

- `P06 Ubuntu candidate smoke` [39162404765](https://github.com/smormah/vsift/actions/runs/39162404765): the
  inventory, the Rust layout check of the real archive through the production staging (47 entries, 19 files, 25
  runtime names), and F01 through the new build: inference 0.90 s, largest child peak RSS 291,604 KiB (Linux
  6.17, glibc 2.39).
- `P07 local ASR` [39163129897](https://github.com/smormah/vsift/actions/runs/39163129897) (Ubuntu): the adapter,
  the checkpoint with `setup check` verification, and T-04 for both profiles. **Accuracy is identical to v1.9.2's**
  (run 39082010927 on `v0.2.2-rc.1`): `base` clean WER 3.25%, F08 61.53%, `base_q5_1` 4.06% and 46.15%, the same
  known misses and no unexpected one; `base` real-time factor 0.248 (0.254 before), peak 319 MiB (321).
- `P13 managed smoke` [39163133718](https://github.com/smormah/vsift/actions/runs/39163133718): the smoke of the
  pinned tools before activation, the install through the CLI from an empty base (`setup check`:
  `whisper.cpp v1.9.5 (reviewed build) [managed version]`; warm `setup check` 0.64 s) and the kill-and-rerun
  install stage with the A-08 journey on the managed tools.

**Not shown:** an upgrade of a machine that has the v1.9.2 managed install (the plan proposes v1.9.5 because the
selected version is not the catalogue's; the two-version lifecycle is tested with stand-in files only); a
crafted model file against the new loader (the hostile-media campaign on the candidate); the candidate's dated
scan reading. The trial harness's own whisper.cpp (the Codex container's source build and scenario A-08) still
names v1.9.2: those are frozen trial inputs and move with the next freeze.

## 2026-11-03 re-pin: FFmpeg n9.0.2-39 (the month-end build of 2026-10-31)

The hot fix `0.2.4` ([#272](https://github.com/smormah/vsift/issues/272), [L-132](known-limits.md#l-132); #351 stays open,
[L-144](known-limits.md#l-144)). This section is the review of the new FFmpeg bytes, in the form of the reviews above, and the
catalogue on `release/0.2.x` pins them (revision `ubuntu-24.04-x86_64-2026-11-03-r4`, for `0.2.4`; the published releases up to
`0.2.3` keep the build of 2026-08-31). whisper.cpp and the models are unchanged. **The maintainer accepted the build on 2026-11-04**
("Accept the build"): the two raised bounds and the three components the recipe added.

**Which line.** BtbN's release `autobuild-2026-10-31-12-59` (published 2026-10-31T12:59:47Z; the next is 2026-11-01, so it is
October's last and is kept for two years, to about 2028-10-31) carries the `linux64-lgpl` variant on three lines: `master`
(`N-128227-g4811625b5f`), 9.0 (`n9.0.2-39-g7adfbe40dc`) and 8.1. The 9.0 line is the one every reading covers. Only the `master`
build has the fix of CVE-2026-107678 (L-144), which is on FFmpeg's `master` alone; the maintainer chose the 9.0 line on 2026-11-03
("9.0, keep #351 open"), because `master` is unreleased development code that no reading has covered.

| Item | Earlier pin (`0.2.3` and before) | Re-pin |
| --- | --- | --- |
| Release | [`autobuild-2026-08-31-13-27`](https://github.com/BtbN/FFmpeg-Builds/releases/tag/autobuild-2026-08-31-13-27), month-end | [`autobuild-2026-10-31-12-59`](https://github.com/BtbN/FFmpeg-Builds/releases/tag/autobuild-2026-10-31-12-59), month-end |
| Asset | `ffmpeg-n9.0.1-11-ge47273f4d9-linux64-lgpl-9.0.tar.xz` | `ffmpeg-n9.0.2-39-g7adfbe40dc-linux64-lgpl-9.0.tar.xz` |
| Bytes | 113,372,924 | **136,027,168** |
| SHA-256 | `204fc02692b11249c3e688ad18538ce2939129a1fc6abc32a6b2638a024496cf` | **`6046d6731b26f58887e953561551d254a6eec9fbca4100dfeab56e19af8328d5`** (GitHub's published digest for the asset; the hosted download matched it) |
| Build scripts (BtbN) | `8267213e26c1031621e6e1210fe3aa4867214f6a` | `5031c6f1082414e53688d39e521849905071070d` (the release tag's commit) |
| FFmpeg source | `e47273f4d9227152dcbf543cebaf9e2430ddbcc4` (n9.0.1 plus 11) | `7adfbe40dcde598f93a6963d2f7b22cd75202ccc` (n9.0.2 plus 39; 112 commits later on `release/9.0`, a strict descendant) |
| Entries / expanded bytes | 73 / 370,667,773 | 73 / 444,067,173 (66 regular files, 7 directories, no links); the tar stream is about 444.1 MB |
| `bin/ffmpeg` | 116,038,416 bytes, `ed57193f…4ea20fc` | 140,488,520 bytes, `d372f20463a8ffb9eef1675242cdbf9aae19b647503b073fc9b5b1f42b91c94a` |
| `bin/ffprobe` | 115,829,520 bytes, `0e3357be…74137b7` | 140,259,080 bytes, `9a7f735d3df4f56dd8406cd7a03a227686bec55b1edc496c25bd8b1867e44498` |
| `LICENSE.txt` | 7,651 bytes, `da7eabb7…4464768` | the same bytes |

**How the per-file values were read without a download to a developer machine.** As for the whisper.cpp re-pin:
`tools/p06_archive_inventory.py` gained the `ubuntu-ffmpeg` target and `P06 Ubuntu candidate smoke` a step that runs it. The first
dispatch, with the archive pin moved and the per-file pins not (run
[41693413562](https://github.com/smormah/vsift/actions/runs/41693413562), 2026-11-03), gave the inventory and failed, as expected, at
the Rust layout check's first per-file pin; the per-file pins were copied from it into the catalogue,
`tools/p06_ubuntu_candidate_smoke.py` and the opt-in `p06_ffmpeg_archive` test.

**Two reviewed bounds raised, each only as far as this archive needs.** `MAX_XZ_ARCHIVE_BYTES` (the ceiling on compressed XZ input)
from 128 MiB (134,217,728) to 130 MiB (136,314,880), 287,712 bytes above the archive; and the catalogue's tar stream cap for this
artifact from 400,000,000 to 450,000,000, about 5.9 MB above the stream. Both exist to stop a decompression bomb; each artifact is
still read only up to its own pinned size. If the archive, the selected payload and the runtime copy exist at once, the installer's
peak disk use for this component is about 700 MB (arithmetic from the sizes, not a measurement), under the 1 GB `install.md` advises.

**What changed upstream that VSift can meet** (the commit subjects of the 112, read through GitHub's compare on 2026-11-03; nothing was
run here): the `n9.0.2` point release and the commits after it. On the code VSift runs for a supported stream: the `mov` demuxer's keys
atom (an entry count bounded by the atom size, a key string no longer zeroed before it is read, an array allocated without clearing),
a leak on a failed reallocation in `mov`, a Matroska duration float-cast overflow, the VP8 decoder no longer waiting on a negative
reference row, VP9's flush, an H.264 NULL-plane fill, Opus's SILK arrays zero-initialised and its channel pointers checked, an AAC NULL
dereference, encryption-info init data with zero-sized key IDs refused, and `libswscale` copies; no commit to `libswscale/output.c`
([L-122](known-limits.md#l-122) is unchanged). The fix ancestry over all 85 FFmpeg records published from June to 2026-11-03: every
record fixed in the earlier build is fixed in this one; it adds CVE-2026-107660 (the mbedtls TLS hostname check; not reachable, VSift
allows only the `file` protocol); CVE-2026-107675 to -107677, CVE-2026-107678 (L-144) and the five records of 2026-11-01
([L-227](known-limits.md#l-227)) are fixed on `master` only.

**The build recipe.** The `configuration` line the hosted smoke recorded (run 41699004066) differs from the shipped build's (run
39162404765) by exactly the three components the review of 2026-10-04 found: `--enable-librsvg`, `--enable-lcms2` and
`--enable-vapoursynth` (and the `--extra-version` date); 99 options against 96. librsvg brings GLib, Cairo, Pango and a Rust runtime
into the static binary. It is more third-party code in a binary whose full compiled-component source and licence inventory is still
not claimed (the catalogue's trust limit says so); the three additions are reviewed here. **The maintainer accepted the recipe with
the build on 2026-11-04** ("Accept the build").

*The three added components* (read on 2026-11-03 from BtbN's scripts at `5031c6f1` (`scripts.d/45-lcms2.sh`,
`scripts.d/50-librsvg/*.sh`, `scripts.d/50-vapoursynth.sh`), the projects' licence files at those commits and FFmpeg's source at
`7adfbe40dcde`, through `gh api` and the projects' raw files; nothing was downloaded as a build and nothing was run):

| Component | What BtbN builds | Licence | Can VSift reach it? |
| --- | --- | --- | --- |
| **librsvg** (FFmpeg's `librsvg` SVG decoder) | [GNOME/librsvg](https://github.com/GNOME/librsvg) `0c074d0a` (2.63.4), static, with `cargo vendor` of its `Cargo.lock` (361 packages, the Rust crates; their licences were not read one by one) | LGPL-2.1-or-later | **No.** The decoder is `AV_CODEC_ID_SVG`; neither the `mov` tag tables (`isom_tags.c`), the Video for Windows table (`riff.c`) nor Matroska's (`matroska.c`) names that codec, and the image demuxers that would are not enabled |
| what librsvg pulls in | [GLib](https://github.com/GNOME/glib) `50b938a3` (2.91.0, LGPL-2.1); [Cairo](https://gitlab.freedesktop.org/cairo/cairo) `74755964` (LGPL-2.1 or MPL-1.1); [Pango](https://github.com/GNOME/pango) `68e981d2` (1.58.2, LGPL-2.0); [pixman](https://gitlab.freedesktop.org/pixman/pixman) `e7fd4414` (0.46.5, MIT); [libffi](https://github.com/libffi/libffi) `bc553867` (3.8.0, MIT); [PCRE2](https://github.com/PCRE2Project/pcre2) `be940c4e` (10.50, BSD-3-Clause with the PCRE2 exception). FreeType, Fontconfig, HarfBuzz, FriBidi, libxml2 and zlib were in the earlier build already | as listed | **No:** reached only through the SVG decoder |
| **lcms2** (ICC colour profiles) | [Little-CMS](https://github.com/mm2/Little-CMS) `1112313b` (2.20), static | MIT | **No.** FFmpeg uses it in `libavcodec/decode.c` only when a caller sets `-flags2 +icc_profiles`, and in the `iccdetect` and `iccgen` filters; VSift's arguments set no `flags2`, and its filter graphs are its own (`select`, `trim`, `format`, `crop`, `scale`, `showinfo`, and `aresample` and `asetnsamples` for audio), none of them the ICC filters |
| **vapoursynth** (FFmpeg's `vapoursynth` demuxer) | [VapourSynth](https://github.com/vapoursynth/vapoursynth) tag `R81`: **the headers only**; no VapourSynth code is compiled in. FFmpeg loads `libvapoursynth-script` at run time (`dlopen` in `libavformat/vapoursynth.c`) when the demuxer is selected | LGPL-2.1 | **No.** Every FFmpeg and FFprobe call VSift makes forces the demuxer and the protocol: `-protocol_whitelist file` and `-f` with `mov` or `matroska` (`SourceContainer::demuxer`, `crates/vsift-infrastructure/src/source_snapshot.rs`) in `crates/vsift-infrastructure/src/ffmpeg_media.rs` (the probe, lines 210 to 218; the frame, crop and audio requests, lines 308 to 310, 523 to 525 and 590 to 592) and `ffmpeg_media/evidence.rs` (`evidence_request`, lines 510 to 512). The test `crates/vsift-infrastructure/tests/ffmpeg_input_arguments.rs` (added with this re-pin) pins it: every one of the five inputs has `-protocol_whitelist file` and then `-f` with the source's demuxer before `-i`, with no other `-f` between, and the demuxers are `mov` and `matroska` only; removing one `-f` fails it. The malicious-media campaign's `playlist-hls`, `concat-script` and `sdp-text` cases (other formats named `.mp4` or `.mkv`) show such a file refused |

**Timing.** P06's F01 model-backed inference took 1.80 s against 0.90 s with the earlier build (one run each; 1.70 s on the 2026-10-04
candidate, also a binary of about 142 MB). `P07 local ASR`'s real-time factors on Ubuntu are unchanged (`base` 0.251 against 0.248,
`base_q5_1` 0.295 against 0.294; run 41699014254 against 39163129897), so recognition is not slower. The P06 figure is one cold run that
likely includes paging in the larger static FFmpeg (about 140 MB against 116 MB); it was not measured further.

**The supersession reason** (`security_fixes` for the build of 2026-08-31) was ruled by the planner on 2026-11-03: the 112 commits carry
memory-safety fixes in decoders and demuxers VSift runs for supported streams.

**Retention and the stop date.** Month-end, kept to about 2028-10-31; the catalogue stops issuing new plans on 2028-10-01.

**Existing installs.** The build of 2026-08-31 is listed as superseded for security fixes, so `setup check` on a machine set up by
`0.2.3` or earlier says its FFmpeg is older than the reviewed one, and `setup plan` and `setup install` then install the new build.

**Hosted evidence on the re-pin's branch (2026-11-03):**

- `P06 Ubuntu candidate smoke` [41699004066](https://github.com/smormah/vsift/actions/runs/41699004066), passed: the inventory of both
  archives, the Rust layout check of the real FFmpeg archive through the production staging (73 entries, the three selected files),
  and F01 through the new build: FFmpeg and FFprobe report `n9.0.2-39-g7adfbe40dc-20261031`, media operations and model-backed
  inference passed (inference 1.80 s; 0.90 s with the earlier build in run 39162404765, one run each), largest child peak RSS
  291,240 KiB (291,604 before).
- `P13 managed smoke` [41699009267](https://github.com/smormah/vsift/actions/runs/41699009267): the pinned smoke before activation, the
  install through the CLI and the kill-and-rerun install stage passed. **The real upgrade from `0.2.2` failed, for a reason the re-pin
  intends:** `setup check` of this build on a machine `0.2.2` set up named its FFmpeg (`n9.0.1-11-ge47273f4d9-20260831`) as superseded
  for security fixes beside its whisper.cpp v1.9.2, and the test expected the whisper.cpp update alone. The test now checks both
  updates, both activations and both previous versions.
- `P13 managed smoke` [41700245272](https://github.com/smormah/vsift/actions/runs/41700245272), on the corrected test, passed, all four
  jobs. **The real upgrade from `0.2.2`:** its own install (`[ok] FFmpeg … n9.0.1-11-ge47273f4d9-20260831`), this build's `setup check`
  naming both `[update, security] ffmpeg_ffprobe` and `[update, security] whisper_cli`, then `setup plan` and `setup install` activating
  the new FFmpeg and whisper.cpp v1.9.5 (the model already current), `[ok] FFmpeg … n9.0.2-39-g7adfbe40dc-20261031`, no update left, both
  earlier versions kept as previous, and a transcription on the upgraded tools.
- `P07 local ASR` [41699014254](https://github.com/smormah/vsift/actions/runs/41699014254), Ubuntu 24.04 and Windows Server 2025, passed
  (on Windows the tools are the job's own, not the catalogue's). **Accuracy on Ubuntu is identical to the earlier build's** (the
  whisper.cpp re-pin's run 39163129897): `base` clean WER 3.25%, F08 61.53%; `base_q5_1` 4.06% and 46.15%; no unexpected miss.

**Not shown:** a crafted file against the new build (the hostile-media campaign on the candidate, with the `pssh` and decoder cases);
the candidate's dated scan reading. The Windows candidate smoke and the agent-trial container keep the 2026-08-31 build on this
branch (Windows has no managed install in `0.2.x`; the forward-port to `main` moves the Windows pin too).

## 2026-11-30 re-pin: FFmpeg n9.1-7 (the 9.1 month-end build of 2026-11-30)

This is the re-pin of `0.3.0-rc.4`. It fixes the four High records of [L-261](known-limits.md#l-261), and #645 stays open.
This section reviews the new bytes in the form of the reviews above. The catalogue on `release/0.3.x` pins them as revision
`ubuntu-24.04-x86_64-2026-11-30-r9`; whisper.cpp and the models are unchanged.

**Which line.** BtbN no longer builds 9.0: the build of 2026-10-31 was its last. Its month-end release `autobuild-2026-11-30-12-45`
(published 2026-11-30T12:46:47Z, kept to about 2028-11-30) carries the 9.1 line. The maintainer chose it on 2026-11-29 ("rc.4,
launch 0.3.0").

**The fix check** is the scan reading's addendum of 2026-11-30 ([`p14-scan-reading-2026-11-29.md`](p14-scan-reading-2026-11-29.md)):
- all four High records are fixed by identical cherry-picks;
- no fix of the old pin or of `n9.0.3` is lost;
- CVE-2026-107678 ([L-144](known-limits.md#l-144)) and L-227's five are fixed.

| Item | Earlier pin (`0.2.4` to `0.3.0-rc.3`) | Re-pin |
| --- | --- | --- |
| Release | `autobuild-2026-10-31-12-59`, month-end | `autobuild-2026-11-30-12-45`, month-end |
| Asset | `ffmpeg-n9.0.2-39-g7adfbe40dc-linux64-lgpl-9.0.tar.xz` | `ffmpeg-n9.1-7-gb19b76de55-linux64-lgpl-9.1.tar.xz` |
| Bytes | 136,027,168 | **58,722,972** |
| SHA-256 | `6046d6731b26f58887e953561551d254a6eec9fbca4100dfeab56e19af8328d5` | **`bf268ec74d429d326b1aabcce78012d463f383ada0a2d1c438f9343a753cb1d6`** (GitHub's published digest; the hosted download matched it) |
| Build scripts (BtbN) | `5031c6f1082414e53688d39e521849905071070d` | `c749f2e6531ef8ff4b83c5babe7af739d5243aa6` (the release tag's commit) |
| FFmpeg source | `7adfbe40dcde` (n9.0.2 plus 39) | `b19b76de5528db185d0887a931957afbb16d3194` (n9.1 plus 7, on `release/9.1`) |
| XZ packing | several independent blocks (`xz -T0`) | **one block with a 256 MiB dictionary** (`xz --list -vv`); a 461,322,240-byte tar stream |
| Entries / expanded bytes | 73 / 444,067,173 | 73 / 461,265,166 |
| `bin/ffmpeg` | 140,488,520 bytes, `d372f204…c94a` | 145,953,296 bytes, `1d77103db4f2876f9016f76e2ed1a36e75655eefda8e8bcdf003898116b2e341` |
| `bin/ffprobe` | 140,259,080 bytes, `9a7f735d…4498` | 145,711,568 bytes, `9381ded3881598b5bc2a3fd0ac573081c1a42ba9e7ae2ba93cb22eee1d3a2965` |
| `LICENSE.txt` | 7,651 bytes, `da7eabb7…4464768` | the same bytes |

**Why the archive is less than half the size.** BtbN changed its packing, not what it builds. Commits `d05871a37b` (2026-11-25) and
`c749f2e653` (2026-11-28) pack Linux archives with `tar --sort=name -I "xz -T1 --lzma2=preset=9,dict=256MiB"`. One block with a
large dictionary lets `ffprobe` compress as matches against `ffmpeg`, which is mostly the same code. The programs themselves grew by
about 5.5 MB each.

**Three reviewed bounds moved, each to the measured need and each by the maintainer's decision**
([ADR 0007](../decisions/0007-managed-runtime-provisioning.md)'s note of 2026-11-30):
- **The XZ decoder memory** goes from 128 MiB to 262,184 KiB, 40 KiB plus the 256 MiB dictionary ("Yes, raise them", 2026-11-29).
- **The tar stream cap** goes from 450,000,000 to 461,322,240 bytes (the same decision).
- **The Windows zip's expansion limit** moves too ([`p06-windows-artifact-candidate.md`](p06-windows-artifact-candidate.md);
  "Yes, raise it", 2026-11-30).

`MAX_XZ_ARCHIVE_BYTES` stays at 130 MiB. The whole archive's SHA-256 is checked before any byte is decoded.

**The build recipe.** The `configuration` line the pinned smoke recorded (run 46456681933) differs from the earlier build's (run
41699004066) by exactly two components, besides the `--extra-version` date:
- **`--enable-libcurl` is added.** BtbN builds curl with nghttp2, nghttp3, ngtcp2, libpsl and OpenSSL 3.6.5 for FFmpeg newer
  than 9.0. Their licences (MIT-style, MIT or Apache-2.0) are compatible with the LGPL build.
- **`--enable-libzvbi` becomes `--disable-libzvbi`.** BtbN builds it only for nonfree variants since 2026-11-07.

`--enable-liblcevc-dec`, `--enable-libaribcaption`, `--enable-libaribb24` and `--enable-libdav1d` stay.

VSift cannot reach curl. Every FFmpeg and FFprobe input VSift opens is forced to `-protocol_whitelist file` (the scan reading's
addendum lists the lines), so no curl-backed protocol is opened.

**Will VSift parse 9.1's output?** The source read found no change to what VSift parses. 9.1's `stream=` entries of
`-show_entries` no longer include `programs` or `stream_groups`, and VSift reads neither. The hosted runs below put the pinned bytes
through VSift.

**Retention and the stop date.** The build is month-end and kept to about 2028-11-30, so the catalogue stops issuing new plans on
2028-11-01.

**Existing installs.** The build of 2026-10-31 is listed as superseded for security fixes, beside the build of 2026-08-31. So
`setup check` on a machine set up by `0.2.4` to `0.3.0-rc.3` says its FFmpeg is older than the reviewed one.

**Hosted evidence on the re-pin's branch (2026-11-30):**

- **The inventory:** `P06 Ubuntu candidate smoke` [46446052874](https://github.com/smormah/vsift/actions/runs/46446052874), with the
  archive pin moved and the per-file pins not. It gave the inventory and the `xz --list -vv` listing, then failed, as expected,
  at the Rust layout check's pinned size.
- **The smoke on the new pins:** `P06 Ubuntu candidate smoke` [46456681933](https://github.com/smormah/vsift/actions/runs/46456681933)
  passed.
  - The Rust layout check of the real archive passed through the production staging, under the raised XZ memory and tar stream
    bounds.
  - FFmpeg and FFprobe report `n9.1-7-gb19b76de55-20261130`.
  - The F01 media operations and model-backed inference passed. Inference took 1.00 s, and the largest child peak RSS was
    292,988 KiB (291,240 with the earlier build).
- **Speech:** `P07 local ASR` [46456697223](https://github.com/smormah/vsift/actions/runs/46456697223) passed on Ubuntu 24.04 and
  Windows Server 2025, with the new FFmpeg from these pins on both.
  - **Accuracy on Ubuntu is identical to the earlier build's:** `base` clean WER 3.25% and F08 61.53%, with no unexpected miss.
    The real-time factor was 0.266.
  - The real recording-time tags and the dense-burst listing passed through 9.1.
- **Still to run:** `P13 managed smoke` follows once macOS is pinned; it is recorded in the pull request.

**Not shown here:** a crafted file against the new build. `P14 malicious media` and `P14 journeys` install a published
`vsift-cli`, so by the planner's ruling of 2026-11-30 they run once on the tag `v0.3.0-rc.4`.

## 2026-12-31 re-pin: FFmpeg n9.1-70 (the 9.1 month-end build of 2026-12-31)

This is the re-pin of `0.5.0`. It brings the six memory-safety fixes of [L-321](known-limits.md#l-321); #773 stays open. The
catalogue pins it as revision `ubuntu-24.04-x86_64-2026-12-31-r13`; whisper.cpp and the models are unchanged.

| Item | Earlier pin (`0.3.0-rc.4` to `0.5.0-rc.1`) | Re-pin |
| --- | --- | --- |
| Release | `autobuild-2026-11-30-12-45`, month-end | `autobuild-2026-12-31-12-43`, month-end (BtbN run 52961829823) |
| Asset | `ffmpeg-n9.1-7-gb19b76de55-linux64-lgpl-9.1.tar.xz` | `ffmpeg-n9.1-70-g8012bd6348-linux64-lgpl-9.1.tar.xz` |
| Bytes | 58,722,972 | **59,127,196** |
| SHA-256 | `bf268ec74d429d326b1aabcce78012d463f383ada0a2d1c438f9343a753cb1d6` | **`e5352dc8a9e09b6e5e5adba8b656b1e96ccfab76bfb95d978a476eb55faa17e1`** (GitHub's published digest; the hosted runner's hash of the download equals it) |
| Build scripts (BtbN) | `c749f2e6531ef8ff4b83c5babe7af739d5243aa6` | `f9657781b2b015692f7de1cbb54cb5a8301eb323` (the release tag's commit) |
| FFmpeg source | `b19b76de5528` (n9.1 plus 7) | `8012bd6348d71fba31006a7eb94d8d9c3b877be2` (n9.1 plus 70, on `release/9.1`) |
| Tar stream | 461,322,240 bytes | **463,820,800 bytes** |
| Entries / expanded bytes | 73 / 461,265,166 | 73 / **463,761,134** |
| `bin/ffmpeg` | 145,953,296 bytes, `1d77103d…e341` | 146,788,016 bytes, `47fd1691505f7f876a1ce6f9f5a65b0b1bf9ea003aea579326ef3977209d7404` |
| `bin/ffprobe` | 145,711,568 bytes, `9381ded3…2965` | 146,542,192 bytes, `dfebb2d8619730352f89c93718e11454c712dda858b83eee109a58f14cbf4f31` |
| `LICENSE.txt` | 7,651 bytes, `da7eabb7…4464768` | 7,651 bytes, `da7eabb7…4464768`, unchanged |

**The fix check** (GitHub's comparison of commits, 2026-12-31). All six fixes are in the new commit's history: `d51bb70aedfb`,
`3019bc879a10`, `02922d76b01c`, `328ab735f6fb`, `afb597dac2b9` and `05bd2918026c`. The commit is 63 ahead of the earlier pin and
0 behind, so no fix of the earlier pin is lost. The dated scan reading of the candidate reads the records against it.

**The decoder list** (`decoder_list.rs`, [L-227](known-limits.md#l-227)) needs no change: `libavcodec/allcodecs.c` and `configure` are the
same files at both commits.

**The libraries inside.** The set of enabled libraries was the same in the rehearsal's build of 2026-12-25, and BtbN's scripts changed after
it only in the compiler set-up and in which NVIDIA headers go with which FFmpeg version. By commit, from the scripts:

| Library | Earlier pin | Re-pin |
| --- | --- | --- |
| dav1d (AV1) | 1.5.5, `6c7bee685677` | two commits after 1.6.0: `5d6387559f48` (a new task scheduler, and errors reported that 1.5.5 dropped; [L-322](known-limits.md#l-322)) |
| zlib | 1.4, `99623ef70973` | untagged `1.4.0.1-motley`, `3a4e51569cbd` |
| Brotli | `3dce8720b741` | `eb9188788756`. Both descend from the fix of CVE-2026-111497 (`0ed4268a4401`), although `version.h` says 1.2.0. No route from a video file to it was found in the source |
| libaribcaption | 1.1.2, `d59c9d640364` | 87 commits later, `f1fb3be467da`, with a use-after-free fix |
| LCEVCdec | 4.3.1, `e295d8438ba5` | 4.3.2, `86aa4348d841` |

**Licences.** VSift's notices need no change. HarfBuzz adds `COPYING.unicode` (the Unicode License V3, permissive) to its licence files.

**What the programs load.** The smoke prints the shared libraries of `ffmpeg` and `ffprobe` for this build and the one it replaces. In
the rehearsal the newer build also loaded `libresolv.so.2`, which is part of glibc, and dropped nothing.

**Three size limits moved,** by the maintainer's decision of 2026-12-26 ("Yes, raise them");
[ADR 0007](../decisions/0007-managed-runtime-provisioning.md)'s note of 2027-01-01 has the figures. `MAX_XZ_ARCHIVE_BYTES`, the entry
count and the XZ decoder memory limit do not move.

**Retention and the stop date.** The build is month-end and kept to about 2028-12-31, so the catalogue stops issuing new plans on
2028-12-01.

**Existing installs.** The build of 2026-11-30 is listed as superseded for security fixes, beside the two before it.

**Hosted evidence.**

- **The inventory:** `P06 Ubuntu candidate smoke` [53012232270](https://github.com/smormah/vsift/actions/runs/53012232270), with the archive
  pin moved and the per-file pins not. It gave the inventory, then failed, as expected, at the first step that still named the earlier build.
- **The rehearsal, on the daily build of 2026-12-25** (`n9.1-60-g6e8d120833`, ten commits earlier; #778, never merged): both P06 smokes
  (52007053472, 52007070385), `P13 managed smoke` (52007088863), `P07 local ASR` (52007105652) and the `Engines` dry run (52006989579) passed.
  One later run failed: `P06 Ubuntu candidate smoke` [52015882338](https://github.com/smormah/vsift/actions/runs/52015882338), because the new
  listing of shared libraries used one log name for both builds. That was a fault of the check, not of FFmpeg; each listing now has its own log,
  and 52018918825 passed.
- **The runs on the pinned build** are recorded in the pull request.

**Not shown here:** a crafted file against the new build, and a real recording in AV1 ([L-322](known-limits.md#l-322)).
