# VSift user guide

<!-- guide-version: 0.5.0 -->

VSift turns a video on your machine into **timestamped speech**, **the moments the screen changed** and
**the exact frames and audio that prove them**, each with an id you can cite. You use it yourself, from a
terminal, or you let an AI assistant on your machine use it. Nothing is uploaded.

This guide teaches you to do things with it. It is written for anyone with a video, not only for programmers.

**Checked against vsift 0.5.0**, on its release candidate `0.5.0-rc.2`. The guide names the release, not a candidate:
the candidates and the release have the same commands and options. Where this guide says what a command prints, that
is real output of that build on practice recordings from the repository, and the examples are re-run whenever the
code changes ([how](#how-this-guide-is-kept-true)). **`0.5.0` is not published yet:** `npm install vsift-cli` installs the release `0.4.1` until it is,
and `0.4.1` (and the candidate `0.4.1-rc.2` it was built from) lacks everything this guide marks as `0.5.0`'s ("since `0.5.0`", "from `0.5.0`" or
"`0.5.0` and later"), and the changes the [changelog](../../CHANGELOG.md) lists for `0.5.0-rc.1` and `0.5.0-rc.2`; what this guide says about the other commands applies to it.
The release `0.4.0`, which `npm install vsift-cli` installed before `0.4.1`,
and the candidate `0.4.0-rc.2` it was built from lack everything this guide marks as `0.4.1`'s ("since `0.4.1`"),
and the changes the [changelog](../../CHANGELOG.md) lists for `0.4.1`; what this guide says about the other commands applies to them.
The release `0.3.0`, which `npm install vsift-cli` installed before `0.4.0`,
and the candidate `0.3.0-rc.4` it was built from lack everything this guide marks as `0.4.0`'s ("from `0.4.0`", "since `0.4.0`" or
"`0.4.0` and later"), and the changes the [changelog](../../CHANGELOG.md) lists for `0.4.0`; what this guide says about the other commands applies to them.
The release `0.2.4`, which `npm install vsift-cli` installed before `0.3.0`,
and the candidate `0.2.4-rc.1` it was built from lack every command, option and page this guide marks "from `0.3.0`" or
"new in `0.3.0`", and the changes the [changelog](../../CHANGELOG.md) lists for `0.3.0`; what this guide says about the other commands applies to them.
The release `0.2.3`, which `npm install vsift-cli` installed before `0.2.4`, and the candidate `0.2.3-rc.1` it was built
from have the same commands and options as `0.2.4`; `0.2.4` is the hot fix that moves the FFmpeg a new managed install gets to a newer reviewed build (n9.0.2-39, the 9.0 line), and
raises two archive size bounds for it. The release `0.2.2`, which `npm install vsift-cli` installed before
`0.2.3`, and the candidate `0.2.2-rc.1` it was built from have the same commands and options as `0.2.3`
and fewer fixes: on Windows a long per-user folder or session root made every media command fail with
`MISSING_CAPABILITY`; a recogniser's repeated sentence could hide the next chunk's words where two chunks meet, and the
rule that removes repeated words at a join could keep a word twice or leave a stretch with no segment; a recogniser
segment that could not be placed was not always listed as such; `setup check` did not say that a managed tool was
superseded by a newer reviewed one, and the managed whisper.cpp was v1.9.2; and on Windows a folder that VSift made private could
briefly lose its own user's entry. The release `0.2.1`, which `npm install vsift-cli` installed before
`0.2.2`, and the candidate `0.2.1-rc.3` it was built from have the same commands and options as `0.2.2` except
`candidates --omit`, and fewer fixes: a worker host stopped during a recognition could record the request as failed
with `MISSING_CAPABILITY` instead of cancelled, and a worker's `retranscribe` step said `complete` over a part it
could not transcribe; on Windows the free space was not checked before a video was copied; a slow copy ran its full
ten minutes before it failed; a named pipe, a device or a socket given as the video, a refused `--session-root`
name and a `frame get` refused during a transcription were answered without saying why; a very short `audio` range
of a recording without video came back empty; `session list` gave one session a page; `handoff check` read at most
64 KiB; the advice for a missing tool said to "locate" it; and the agent skill had older wording.
The second candidate of `0.2.1`, `0.2.1-rc.2`, has the same commands and
options as `0.2.1` and one fix fewer: its `setup check` gives the three tools 5 seconds in all
instead of 30, and gives a tool that only did not answer in time the advice for a missing one
([troubleshooting](troubleshooting.md#missing_capability-a-tool-or-model-is-missing)). The first candidate, `0.2.1-rc.1`, has the same commands and
options except `--view` (on `transcript get`, `search` and `candidates`) and a few fixes fewer still, that one included: where two pieces of a local
transcription met, the end of a sentence could be lost with no warning, a `transcript get` over a part nobody
transcribed did not say so, `ingest` of a path that names no file gave no hint what to do, and the agent skill had older wording.
The release `0.2.0`, which `npm install vsift-cli` installed before `0.2.1`, has the same commands and
options as `0.2.1-rc.1` and fewer fixes still: a recording with a stretch of little
recognisable speech could make the whole local transcription fail and keep nothing (where this guide says a stretch can
be left without a transcript, `0.2.0` fails the whole run instead), the help of `audio` did not say that an AI assistant
cannot listen to a clip, a `BUSY` answer from an evidence command carried no hint for when to try again, and the agent
skill had older wording still.
The candidate `0.2.0-rc.3` is the same program as `0.2.0`. The second candidate, `0.2.0-rc.2`, has the same commands and
options and a few fixes fewer (audio under a tenth of a second could reach the speech recogniser, an `audio` range of
31 microseconds or less was answered with seconds of audio, a copy that ran out of time was called an invalid video
with no explanation, and the agent skill lacked two evidence rules). The first candidate, `0.2.0-rc.1`, lacks two more
(a read of a session that overlaps a publish on Windows, and the answer for a video
over the size limit). The earlier pre-release, `0.1.0`, has the same commands and
options, but older wording in `vsift --help` and in a few error messages, none of the fixes to rare cases made since
(a named pipe or a link given as the video, too little room for the video, a short speech-recognition range, a
failed open), and one optional JSON member fewer (`missing_shared_library` in the result of `setup install`).
Everything else here applies to it.

## Where to start

| You are | Start with |
| --- | --- |
| A person with a recording and a question | [Your first investigation](first-investigation.md), then [investigate a recording](investigate-a-recording.md) |
| A person with subtitles or a transcript already | [Use an existing transcript](use-an-existing-transcript.md) |
| A person whose AI assistant will use VSift | [Let your agent investigate](let-your-agent-investigate.md), then [evidence and citations](evidence-and-citations.md) |
| Reading a report an assistant wrote | [Evidence and citations](evidence-and-citations.md) and [concepts](concepts.md) |
| A programmer or integrator | [The CLI contract](../contracts/cli-v1.md), the [JSON reference](reference/json.md) and the [command reference](reference/commands.md) |
| Running VSift for other people | [The worker-host runbook](../operations/worker-host.md) |
| Stuck on an error | [Troubleshooting](troubleshooting.md) |
| Wondering whether to trust it | [Limits](limits.md) and the [support matrix](../planning/support-and-resource-profiles.md) |

## Install it first

[The install guide](../operations/install.md) covers every route (npm, pnpm, Yarn, Bun or a download), getting
FFmpeg and FFprobe, the optional speech tools, upgrading and uninstalling. Install the release with
`npm install --global vsift-cli`; the `@next` tag is only for release candidates.

## All the pages

**Tutorial** (learn by doing)

- [Your first investigation](first-investigation.md): a 14-second practice recording, from nothing to a claim you can prove.

**How-to** (one task per page)

- [Investigate a recording](investigate-a-recording.md): the whole route for your own video.
- [Use an existing transcript](use-an-existing-transcript.md): subtitles you already have, and fixing their timing.
- [Online videos](online-videos.md): a video from a link, what works with nothing extra, the optional part for web pages, and how to add or remove it.
- [Who said what: speaker labels](speaker-labels.md): labelling the voices of a recording, searching by speaker, recording names (`0.3.0`).
- [Keep and share evidence](keep-and-share-evidence.md): saving a bundle that outlives the session, and checking one.
- [Let your agent investigate](let-your-agent-investigate.md): setting up an AI assistant and reading its report.
- [Clean up and uninstall](clean-up-and-uninstall.md): closing sessions, removing what VSift stored, removing VSift.

**Concepts** (what the words mean)

- [Concepts](concepts.md): session, source, transcript, candidate, evidence, bundle, handoff, budget.
- [Evidence and citations](evidence-and-citations.md): how to write down what you found so others can check it.

**Reference** (complete, and generated from the code)

- [Command reference](reference/commands.md): every command and option, from `vsift --help`.
- [JSON reference](reference/json.md): every JSON document, from the v1 schemas.
- [The CLI contract](../contracts/cli-v1.md): what each command promises, for programmers.

**Help**

- [Troubleshooting](troubleshooting.md): every failure code and what to do.
- [FAQ](faq.md) and [limits](limits.md).

## How this guide is kept true

- **It describes only what the release has.** A feature that is planned appears in the planning documents,
  never here.
- **Its examples are real and re-run.** A check runs the marked commands against a freshly built `vsift` on the
  practice recordings and fails if what a page shows is not what the command prints. The values that change on
  every run (identifiers, times of day, hashes, the size of an image file) are compared by kind, not by value. A
  shortened output says so, with `...`.
- **The reference pages are generated** from `vsift --help` and the v1 schemas and cannot be edited by hand; a
  check fails when they are out of date.
- **It says which version it was checked against** (above). Another release gets its own check, and its own
  guide when its behaviour differs.
- **It follows the project's rules about what may be claimed.** Words that promise support or stability appear
  only where the project can show the evidence ([the support matrix](../planning/support-and-resource-profiles.md)).

If a page and VSift disagree, VSift is right and the page has a bug: please [say so](https://github.com/smormah/vsift/issues).
