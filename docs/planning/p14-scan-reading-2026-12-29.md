# P14 scan reading, 2026-12-29 (RQ-13, R-SEC03), for 0.5.0: part 1

Status: **part 1 of two, and not yet accepted.** One reading covers both candidates of `0.5.0`. This part, read on 2026-12-29, covers `0.5.0-rc.1` (tag `v0.5.0-rc.1` at `bbc046a6ad0a`) and
everything on `main` at `9bf58f1f` that `0.5.0-rc.2` is not expected to change. Part 2 is read on `0.5.0-rc.2` and adds the newer FFmpeg, its dav1d, zlib and Brotli by commit, and whatever was
published after this part. The maintainer accepts the whole reading once, after part 2; until then RQ-13 stays `0.4.1`'s. It is a reading against
[`p14-scan-reading-2026-12-24.md`](p14-scan-reading-2026-12-24.md) and the stable `0.4.1`'s short reading of 2026-12-26 (in [`release-0.4.1.md`](release-0.4.1.md#rq-13-the-reading-for-041)). It
reads public sources and one installed library on the maintainer's machine. Finding 1 includes a test that the planner ran the same day in a container without network, and a hosted run of 2026-12-30.
Nothing was changed, dismissed or posted, and the reading itself downloaded no program or CI artifact.

**Result: three new findings, all in parts that VSift installs only when asked.** (1) **The library that reads on-screen text queues usage data for Microsoft on
Linux, and by its source on macOS, where a run showed that it makes the same files.** A request leaving the computer was not seen on either. It blocked `0.5.0-rc.2` until the fix was merged on 2026-12-30 (#795). (2) yt-dlp 2026.12.12 contains a `urllib3` with three
advisories rated High. (3) The JavaScript engine in Deno 2.9.10 lacks Chrome's fixes since early November. No newer stable yt-dlp or Deno exists. **Nothing else new of High or critical severity was found on a path VSift uses.**

**Carried over, and stated openly: the FFmpeg that `0.5.0-rc.1` installs lacks six memory-safety fixes** ([L-321](known-limits.md#l-321); #773 stays open). The maintainer accepted that for
`0.5.0-rc.1` only. No CVE or published severity for any of the six was found up to this day. `0.5.0-rc.2` is to bring the newer FFmpeg, and part 2 reads it.

## What changed in the tree since `v0.4.1`

`git diff v0.4.1 9bf58f1f`, read 2026-12-29.

| What | Moved? | What git shows |
| --- | --- | --- |
| `Cargo.lock`, `fuzz/Cargo.lock` | **no third-party crate** | only the workspace's own version lines, `vsift-ocr-runner` 0.1.0 to 0.2.0 among them. 311 and 197 crate names, 297 and 191 of them from crates.io, as before |
| **yt-dlp and Deno** | **yes** | yt-dlp 2026.08.19 to **2026.12.12**, Deno 2.9.7 to **2.9.10**: Ubuntu since #780 (in `0.5.0-rc.1`), Windows and macOS since #781 (on `main`, not in `0.5.0-rc.1`) |
| **The OCR runner** | **yes** | 0.1.0 to **0.2.0** (build `ocr-runner-v0.2.0-r1`). Its lock file names the same third-party crates as `main`'s; ONNX Runtime stays at 1.31.0 |
| FFmpeg | not the build; **one input option is new** | the same commit, `b19b76de5528`, on all three systems. Every input now also gets a list of the decoders FFmpeg may open: all of the pinned commit's but `libaribb24` (#766, [L-227](known-limits.md#l-227)) |
| whisper.cpp, sherpa-onnx | no | v1.9.5 and v1.13.8 |
| Action pins, Node.js, Rust, the worker image | no | the same 13 action pins; Node.js 22.24.0 and 24.24.0; Rust 1.99.1; `ubuntu@sha256:68ee22004a91...` |
| Test tooling, not shipped | yes | `transformers` 5.25.0 for the synthetic voices (#744) |

## Source by source

| Source | What was read | Result | Disposition |
| --- | --- | --- | --- |
| The hosted run | `P14 scan reading` [52311662256](https://github.com/smormah/vsift/actions/runs/52311662256) on `v0.5.0-rc.1` (2026-12-28, 14:08 to 14:09 UTC), through its job log | `advisories ok, bans ok, licenses ok, sources ok` for both lock files. The published Linux executable, `vsift 0.5.0-rc.1 (bbc046a6ad0a)`, needs `GLIBC_2.34` at most and the same libraries as `0.4.1`'s. The SBOM names 186 components against 187 resolved crates; the one difference is the root package | none needed |
| RustSec | the database from `bc59f0e1a3b4` to `ee00bf4f125d` (2026-12-29, 07:45 UTC), 9 commits | they name `arone`, `iceoryx2-bb-container`, `tiny_http`, `wsts`, `z3`, `zbus` and `zlink`; **none is locked** | none needed |
| Withdrawn crates | the crates.io index at `43033dd42797`, for every locked version | five are withdrawn ("yanked"): `pin-project-lite` 0.2.17 and `serde`, `serde_core`, `serde_derive` 1.0.229, as before, and **`field-offset` 0.3.6, new** | observation 1 |
| GitHub's alerts for this repository | code scanning, secret scanning, Dependabot, the repository's advisories; CodeQL analyses since 2026-12-26 | none open. Dependabot's one alert (`transformers`) stays fixed. 40 analyses, all with 0 results; 4 ended "unsuccessful execution", one of them on `main`, where later ones ended well | none needed |
| GitHub's advisory database | Rust, `actions`, npm and pip advisories updated since 2026-12-24; every locked crate by version | Rust 0, `actions` 0; 13 npm and 7 pip ones, none for a package used here. No advisory for any locked version, in either lock file | none needed |
| FFmpeg: the records | the NVD keyword `ffmpeg`, from 2026-12-24 to 2026-12-29 | none published. Six were modified on 2026-12-25, all Medium (CVE-2026-154746, -154750, -154755, -154759, -154764, -154768); the ancestry tool finds each fix in the pinned commit | none needed |
| FFmpeg: the 9.1 branch | the messages of the commits after the pin | **62 commits after the pin,** head `8cae55430ea9` (2026-12-28), 6 of them since 2026-12-26. None of the six names a memory fault on a path VSift uses. The newest BtbN build was of 2026-12-28; the month-end one was not out | L-321 stays open; part 2 |
| whisper.cpp v1.9.5 | the NVD keywords `whisper.cpp` and `ggml`; releases and advisories | one new `ggml` record, CVE-2026-160148 (Low), in llama.cpp's model loader. v1.9.6 is still the newest, and the project lists no advisory | none needed |
| **The OCR runner's ONNX Runtime 1.31.0** | its `cmake/deps.txt`, release notes, privacy page and source; NuGet; the NVD; the advisories of its main parts | no vulnerability is marked by NuGet and no record names it. 1.32.0 (2026-11-13) is the newest. Its parts include protobuf 33.6, onnx 1.22.0 and flatbuffers 23.5.26; later advisories of onnx concern shape checks of a hostile model, and VSift loads only its own two models. **It queues usage data for upload on Linux, and by its source on macOS** | **finding 1** |
| sherpa-onnx v1.13.8 | the NVD; releases and advisories; the versions its build files name | no record. It is built with ONNX Runtime 1.28.2, from a third party's build. Its advisory page is empty | none needed |
| **yt-dlp 2026.12.12, with what is inside it** | below | the newest stable version, with no advisory of its own. **`urllib3` 2.8.0 inside it has three rated High, and its macOS program has an older Python** | **finding 2;** #779 stays open |
| **Deno 2.9.10, with what is inside it** | below | the newest version; its notes name no security fix, and the project lists no new advisory. **Its V8 is from early November** | **finding 3** |
| The MCP server's crates | the MCP Rust SDK's releases and advisories | nothing new. `rmcp` is locked at 3.12.1, after the version that fixed the last advisory (3.9.0); 3.17.1 (2026-12-28) names no security fix | none needed |
| The `libcurl` part of FFmpeg | curl's and OpenSSL's lists | curl: nothing since 2026-12-09. OpenSSL: nothing since the three Low ones of 2026-12-22. **Not reachable, as before:** every FFmpeg input is restricted to local files | none needed |
| Runtime and build | the Node.js release index; Rust's releases; npm; the Docker registry | Node.js 22.24.0 and 24.24.0 are still the newest security releases of their lines. Rust 1.101.0 (2026-12-24) names no security fix. npm: `latest` `0.4.1` and `next` `0.5.0-rc.1` on the four packages asked (`vsift-cli` and the three programs). `ubuntu:24.04` names a newer image than the pinned one, which is still served | observation 3 of 2026-11-29 (the image pin) stands |

## Inside yt-dlp and Deno (the step added after [L-323](known-limits.md#l-323))

**How yt-dlp's parts were found:** its bundle files at the tag, and the logs of its publisher's build run 49043063170. Each version was looked up in GitHub's advisory database **and on the
part's own advisory page.** The second step matters: three High advisories of `urllib3`, published on 2026-12-15, were not in GitHub's database on 2026-12-29.

| Part | Version | Advisories |
| --- | --- | --- |
| Brotli, certifi (L-323's two) | 1.2.1, 2026.11.20 | **both fixes are in** |
| **`urllib3`** | **2.8.0** | three High and one Medium, fixed in 2.8.1: finding 2 |
| `curl-cffi` | 0.17.0, with curl 8.23.0 | five Medium advisories of its own from 2026-12-11 and 12-13, and 19 of curl's (14 Low, 5 Medium). yt-dlp uses it only where a site's code asks to imitate a browser; which sites do was not traced |
| Python, on Ubuntu and Windows | 3.14.11, with OpenSSL 3.5.10 | the newest of its line. Two Low OpenSSL records are fixed only in 3.5.11 |
| **Python, on macOS** | **3.15.2,** with OpenSSL 3.5.9 and expat 2.9.0 | one version behind: finding 2 |
| `cryptography`, Ubuntu only | 51.0.1, with OpenSSL 4.1.1 | three Low OpenSSL records |
| cffi, charset-normalizer, idna, jeepney, mutagen, pycparser, pycryptodomex, requests, secretstorage, websockets, yt-dlp-ejs, PyInstaller | as its bundle files name them | none found |

**Deno's parts:** the 1,046 crates.io packages of its lock file, and its JavaScript engine, V8.

- **V8:** finding 3.
- **Nine advisories name a locked crate,** in `zip` 2.6.1, `hickory-proto` and `hickory-resolver` 0.25.2, `rand` and `rsa`; `zip`'s and `hickory`'s own pages list more, up to 2026-12-12. In
  Deno's source `zip` is used by the commands that compile, upgrade and package, which VSift never starts. `hickory` is Deno's DNS code; yt-dlp starts Deno without network rights.

## Finding 1: the on-screen text reader's library queues usage data for Microsoft on Linux, and by its source on macOS

**What:** the OCR runner contains Microsoft's own build of ONNX Runtime 1.31.0. That version is the first whose native builds upload usage data by default. VSift did not switch it off. So
`0.3.0`, `0.4.0`, `0.4.1` and `0.5.0-rc.1` are affected, on Linux and macOS, where the optional on-screen text part is installed and used.

**What it collects:** the event seen on Linux holds a hash of a random device id kept on the computer, the system and its version, the processor model, the container type, the library's version and
**the reader's full path. The reader is normally installed in the user's own folder, so that path normally contains the user's account name.** On macOS the full path was not found in the library's files. By the source, it also covers the memory size, model
names and hashes, timings and errors. The address is `mobile.events.data.microsoft.com`. **Nothing from the image or its text was in the event, and the source has no field for them.** By the source,
events not sent when the program ends wait in a file and can go out on a later run.

| System | What was read | What was shown |
| --- | --- | --- |
| Linux | Microsoft's privacy page, telemetry source and packaging scripts at v1.31.0: the uploader is built in and on | **queueing is shown.** Runner 0.2.0, started with an empty environment as VSift does, left a device id and a database with one event waiting to be sent after a `read`; `describe` alone left nothing. With `ORT_DISABLE_TELEMETRY=1` nothing was created and the output was the same. The upload address is in the library's bytes. **A request is not shown:** the network was cut off on purpose |
| macOS | the same as Linux | **the library's files are shown, not what waits in them,** by the hosted run `P13 managed smoke` 52660443445 of 2026-12-30 with runner 0.2.0: with the network cut off, a reading without the variable left a device id and a database, and one with it left nothing. The upload address is in the library's bytes. **The reader's full path was searched for in those files and not found:** by the uploader's source (`cpp_client_telemetry` v3.10.279.1), it takes only the file name on macOS, and the start of the command line on Linux. **A request is not shown** |
| Windows | the packaging scripts keep the older method, Windows' own event tracing. Windows may pass such events on, by the user's privacy settings | the installed library (the pinned file, by its SHA-256) contains neither the upload address nor the name of the off switch, and the device id it would keep is not on that computer |

- **A user cannot switch it off.** The library obeys the variable `ORT_DISABLE_TELEMETRY`, but VSift starts the runner with an empty environment, so a user's own setting never reaches it. An empty
  environment does not stop the library either: it then finds the home folder in the system's user database.
- **It leaves a folder:** `Microsoft/DeveloperTools/.onnxruntime`, under `~/.cache` on Linux and `~/Library/Application Support` on macOS. Other programs with the same library share it.
- **The fix:** VSift sets the variable to `1` wherever it starts a program that holds ONNX Runtime ([L-325](known-limits.md#l-325)). On Linux and macOS, nothing was created with it set, and
  the hosted run found no folder on either after VSift's own reading. By the source, it stops the uploader, the events and the device id before they are created. It does not affect Windows' event tracing.

**The same question for the other programs VSift ships or installs** (nothing was run; the named files were read at the pinned versions, but
GitHub's search covers each project's current default branch only):

| Program | Sends usage data? | Source |
| --- | --- | --- |
| FFmpeg | no such code found. It can use the network when told to; VSift allows it local files only | a search of its repository; VSift's arguments |
| whisper.cpp | none found. The program VSift runs, `whisper-cli`, is not linked with any network library; the project's web server is a separate program | a search of its repository; `examples/cli/CMakeLists.txt` |
| sherpa-onnx (speaker labels) | none found. Its ONNX Runtime is 1.28.2, which has no uploader | a search of its repository; ONNX Runtime's `cmake/deps.txt` and file list at v1.28.2 |
| yt-dlp | none found. Its update check is off by default, and VSift passes `--no-update` | a search of its repository; `yt_dlp/options.py` |
| Deno | it can export traces, but only if `OTEL_DENO` is set, and VSift clears the environment. Its update check is off (`DENO_NO_UPDATE_CHECK`) | `cli/args/flags.rs`, `cli/tools/upgrade.rs` |

## Finding 2: `urllib3` 2.8.0, and the older Python on macOS, inside the pinned yt-dlp

**What:** three advisories that `urllib3`'s publisher rates High (2026-12-15) are fixed in 2.8.1, three days after yt-dlp 2026.12.12. **No newer stable yt-dlp exists;** its development branch has
had 2.8.1 since 2026-12-22.

| Record | What it does | Can a site reach it through VSift? By the source |
| --- | --- | --- |
| CVE-2026-141413 | a compressed answer repeats without end and fills the memory | **yes, on all three systems:** yt-dlp reads in the way the advisory describes |
| CVE-2026-141414 | a negative chunk size makes the program read without a limit | **on macOS, probably:** the reading path yt-dlp uses also needs a fix in Python (CVE-2026-103995). Python's notes name it for 3.14.11 (Linux, Windows) and for 3.15.3; macOS has 3.15.2 |
| CVE-2026-141412 | proxy credentials reach the site | no: the library above `urllib3` never lets it follow a redirect |

**On macOS, Python 3.15.2 also has the XML parser expat 2.9.0,** with four records scored High on at least one scale (CVE-2026-113351, -115506, -117610, -118370): slow parsing, failures and crashes.
The last can also damage memory, but needs a document of several gigabytes. yt-dlp parses XML that sites send. The Linux and Windows programs have the fixed parser.

**How bad:** mainly denial of service, from a link the person chose to fetch. A fetch has a time limit, but on a desktop no memory limit. **The published `0.3.0`, `0.4.0` and `0.4.1` are affected on Ubuntu too:**
their yt-dlp 2026.08.19 has `urllib3` 2.7.0. [L-326](known-limits.md#l-326).

## Finding 3: the V8 inside Deno 2.9.10 lacks Chrome's fixes since early November

**What:** Deno 2.9.10 (2026-12-22, the newest) carries V8 15.8.62.23. Chrome 158.0.8127.107 carries 15.8.62.84, and the NVD lists **46 V8 records fixed in that Chrome version (28 High).** Another
28 (17 High) are fixed in the first two Chrome 159 versions; some of those may concern code that only V8 15.9 has. The records do not mark any as exploited. Deno's own V8 branch has only build
changes after 2026-11-07, so nothing suggests that Deno added the fixes itself.

**What limits it, by the source:** only yt-dlp's YouTube code uses Deno, and it runs YouTube's own player script. An attacker would need to control that script or the encrypted connection. yt-dlp
starts Deno with no permissions, `--no-remote` and `--no-prompt`. **A fault that breaks out of V8 would pass all of that,** because Deno runs with the user's rights and, on a desktop, in no sandbox
([L-004](known-limits.md#l-004)). No newer Deno exists to move to. The published `0.3.0`, `0.4.0` and `0.4.1` install Deno 2.9.7 on Ubuntu,
whose V8 is older still (15.0.245.2). [L-327](known-limits.md#l-327).

**The earlier readings missed this kind of gap:** they read Deno's release notes, which name no security fix, and did not compare V8.

## Observation 1: `field-offset` 0.3.6 was withdrawn from crates.io

It comes in through `windows-acl` 0.3.0, which VSift uses on Windows. Its publisher withdrew versions 0.3.2 to 0.3.7 and published 0.3.8 on 2026-12-27, because safe code could turn one of its
calls into a use after free. No advisory names it in RustSec or GitHub's database. `windows-acl` makes one call into it, `offset_of!(... => SidStart).apply_ptr_mut(...)` (`src/acl.rs`, lines 221 and 222), which takes a raw pointer to a plain
Windows structure, and not the faulty `apply_mut`. This is read from the source; nothing was run. The version to move to is 0.3.8.

## What it does not show

- **It is a reading of public records and source code; the only tests are finding 1's, on Linux and macOS.** They ran runner 0.2.0 only; 0.1.0 holds the same version of the library. No component was attacked, and "not reachable" means "not reached by the source as read".
- **The versions inside yt-dlp are those its publisher's build printed.** The programs themselves were not opened.
- **V8's records were not read one by one,** so how many apply to Deno's V8 is not known.
- **ONNX Runtime's and sherpa-onnx's parts** were checked against the advisory pages of their main parts, not all of them.
- **Gaps carried over:** the worker image's packages are unscanned; the system libraries of the Windows and macOS programs were not read; the native tools are not in the SBOM or in `cargo deny`.

## Triage record

The planner had the three findings first, reviewed this part on 2026-12-29 and set the severities in the register. Under the rule of [section 6](p14-qualification.md#6-findings-triage-and-r-sec03),
findings 2 and 3 need the maintainer's acceptance, because their publishers rate them High. **On 2026-12-30 the maintainer accepted both for `0.5.0-rc.2` and the launch of `0.5.0`, on two conditions:** no
fixed version is out by 2026-12-31, 12:00 UTC, and they are stated openly. That is not the acceptance of the whole reading, which comes after part 2.

| Finding | Register | Severity | Disposition |
| --- | --- | --- | --- |
| **Finding 1 (new): ONNX Runtime 1.31.0 queues usage data for Microsoft on Linux, and by its source on macOS** | L-325, [#794](https://github.com/smormah/vsift/issues/794) (stays open) | none published, as it is not a vulnerability record; high in the register | **blocked `0.5.0-rc.2`** (the planner, 2026-12-29); fixed on `main` since 2026-12-30 (#795), and open until a stable release has it |
| **Finding 2 (new): `urllib3` 2.8.0, and Python 3.15.2 on macOS, inside yt-dlp 2026.12.12** | L-326 | High (the publishers'); medium in the register | **accepted by the maintainer on 2026-12-30, on the two conditions above.** No newer stable yt-dlp on 2026-12-30, 02:13 UTC; look again on 31 December and in part 2 |
| **Finding 3 (new): the V8 inside Deno 2.9.10** | L-327 | High (the records'); medium in the register | **accepted by the maintainer on 2026-12-30, on the two conditions above.** No newer stable Deno on 2026-12-30, 02:13 UTC; look again on 31 December and in part 2 |
| Observation 1 (new): `field-offset` 0.3.6 withdrawn | none | information | not reachable by the source (accepted by the planner, 2026-12-29); move to 0.3.8 after the launch |
| Observation 2 of 2026-12-24: `pin-project-lite` 0.2.17 and the three `serde` crates withdrawn | none | information | unchanged; no advisory names them |
| Finding 1 of 2026-12-24 (FFmpeg) | L-321, #773 (stays open) | treated as High, our own caution | accepted for `0.5.0-rc.1` only; part 2 reads the newer build |

## The requests made (nothing personal went out)

Each was read-only, with no key, no cookie and no contact detail; no service asked for one. `curl` and the scripts named themselves `vsift-maintenance-check`; `gh` and `npm` used their own default
identifiers.

| Host | Requests | What |
| --- | --- | --- |
| `services.nvd.nist.gov` | 56 | the keywords above, eight single records, and V8's records; at least seven seconds apart, except the two for V8 |
| `curl.se`, `openssl-library.org`, `nodejs.org` | 1 each | their lists |
| `api.nuget.org` | 2 | `Microsoft.ML.OnnxRuntime`'s registration |
| `auth.docker.io`, `registry-1.docker.io` | 1 and 2 | an anonymous token; two manifest headers for `ubuntu` (no layer) |
| `registry.npmjs.org` | 4 | `npm view <package> dist-tags` with empty configuration files |
| `raw.githubusercontent.com` | 1 | one Python source page |
| `api.github.com` (`gh`, GitHub's own authentication) | several hundred | this repository's alerts, runs and logs; the advisory database; RustSec's history; the crates.io index; releases, advisories and source files of the projects above; yt-dlp's public build logs. **No artifact was downloaded** |

## Repeating it

For part 2, repeat the calls over the window from 2026-12-29, 08:00 UTC, on `0.5.0-rc.2`. Add the new FFmpeg: its commit against `release/9.1`, and dav1d, zlib and Brotli by commit. For every
part inside a program, read the part's own advisory page as well as GitHub's database. Compare the V8 in Deno's `rusty_v8` with the V8 of the newest Chrome release, and see whether a newer
yt-dlp or Deno exists.
