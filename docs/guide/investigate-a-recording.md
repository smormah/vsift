# Investigate a recording

You have a recording and a question: what does it say, what does it show, and when? This page is
the whole route, in the order you will use it. It works for an MP4, MOV, Matroska or WebM
file on your own machine. The examples use the 14-second practice recording `F04-speech.mp4` from
[your first investigation](first-investigation.md); swap in your own file.

**The result:** the moments that answer your question, each with an id, a time and, for a picture, the
image itself, so you can show someone else exactly where you got it.

**What you need**

- VSift, FFmpeg and FFprobe ([install guide](../operations/install.md)).
- For the words, either a transcript you already have (then use
  [use an existing transcript](use-an-existing-transcript.md) and skip step 3) or **speech
  recognition**: whisper.cpp and a speech model. `vsift setup check` says whether they are in place. On
  Ubuntu 24.04, and since `0.3.0` on Windows x64 and macOS on Apple silicon
  ([install guide, section 5.1b](../operations/install.md#51b-windows-x64-and-macos-on-apple-silicon-since-030)),
  VSift can install them after you accept a plan; anywhere you can also install and register them yourself
  ([section 5.2](../operations/install.md#52-any-machine-bring-your-own)).

The loop is always the same: **ask a small question, list the candidates, look at one thing, note its id.**
Ask for small pages (20 results at a time) and look at a handful of pictures; that is almost always enough,
and it keeps every step quick.

## 1. Open a session

<!-- check -->
```console
$ vsift ingest ./F04-speech.mp4
Opened session ses_4ad48dbf…
Source: src_sha256_c93562cb… (140234 bytes)
Generation: 1 (process_crash_consistent)
Transcript: none imported

Lifecycle: ephemeral, expires 2026-10-05T17:21:00Z
```

`ingest` only copies the video into a private session and records what it is. It does not look inside.
Your original is never changed, and the path can be relative. Keep the session id: every later command
takes it as `<session>`.

**A video from a link (from 0.3.0).** If you have a direct `https://` link to the video file (it ends in
`.mp4`, `.mov`, `.mkv` or `.webm`, or downloads a video when you open it), give it instead of the path:
`vsift ingest --url <link>`. VSift downloads it once into the session, with a limit of 4 GiB and 30 minutes
(`--max-download-bytes` and `--max-download-seconds` raise them), and everything after that works offline, as
for a file. `--url -` reads the link from standard input, so a link with a private token stays out of your shell
history. The link is never stored: the session keeps only the host and a fingerprint of it (`Fetched from:`).

A public video page, such as a video site's page, needs an optional part first, and each site's terms apply:
[online videos](online-videos.md) says what to add and how. If a download fails, the answer says why
([troubleshooting](troubleshooting.md#source_fetch_failed-a-video-link-could-not-be-fetched)), and your local files are
not affected.

## 2. Check the video opens

If the file is not a video VSift can read, the first command that looks inside will say so with
`INVALID_SOURCE`. VSift opens MP4 and MOV files and Matroska and WebM files, with video in H.264,
H.265, VP8, VP9, AV1 or MPEG-4 and audio in AAC, MP3, Opus, Vorbis, FLAC or uncompressed PCM. An AVI
or FLV file is turned away at step 1: re-save it as MP4 or MKV first. [Limits](limits.md) lists the sizes.

## 3. Let VSift listen

<!-- check: needs speech -->
```console
$ vsift transcript retranscribe <session>
New transcript revision of session ses_4ad48dbf…
Revision 1: trv_582a2361… (local_asr, language en, segments in all: 1)
Local ASR: whisper_cpp, model base, decoding r0-v3, 4 threads
  Model sha256: 60ed5bc3…
  Executable sha256: 95e3c0b0…
  Chunks: 1 (1 transcribed, 0 silent, 0 without audio)
Segments carried from earlier revisions: 0
Requested range: the whole source
Segments recognised now: 1
Job: job_80ff3a1f… (not resumed, chunks reused: 0)
Read its segments: vsift transcript get ses_4ad48dbf… --revision trv_582a2361…

Operation: op_4a159749…
Lifecycle: ephemeral, expires 2026-10-05T17:21:00Z
```

This runs the speech recogniser on your machine. It prints nothing until it is done, and it can take
many minutes for a long recording; it uses your processor, not the network. If you stop it with Ctrl-C
it ends cleanly, and the same command later continues from the work already done (the line
`Job: job_… (not resumed, chunks reused: 0)` is that bookkeeping). To transcribe only part of a long
recording, add `--from` and `--to` in microseconds.

A **revision** is one version of the transcript. Recognising again, or importing a file, makes a new
one and keeps the old ones; the revision id says which you are reading.

**When a stretch could not be transcribed (0.2.1 and later; 0.2.0 fails the whole run instead,
[#353](https://github.com/smormah/vsift/issues/353)).** Now and then the recogniser answers for a 30-second stretch
with words whose times cannot be placed in that audio, which happens in a recording with long pauses (live
coding, a speaker who stops to type). VSift does not throw the rest away: it keeps what it could transcribe,
leaves that stretch without a transcript and says so. The result ends with `Status: partial`, a line
`Not transcribed by this run (…)` lists the stretch in microseconds, and a warning explains it. If you were
re-transcribing a recording that already had a transcript (one you imported, or an earlier run), the words that
transcript had around such a stretch are **kept** as they were, not deleted, when they reach into the stretch and the
new words do not overlap them (a sentence that crosses the stretch's edge is kept whole); the line still lists the whole
stretch, because that is what this run did not transcribe. `search` lists as not transcribed only what has no words, so a word
said there and not kept cannot be found, and VSift never reports such a stretch as silence. **Reading it says so too
(0.2.1 and later):** a `transcript get` over a range that includes such a stretch ends with `Status: partial` and lists the
stretch under `Not transcribed`, so an empty page there is a gap and not a silence; a range that stops short of it is
complete. Transcribing just that
stretch again (`--from` and `--to` of the stretch) cuts the audio at other points and may cover it, and a transcript file
you already have can supply it (`vsift ingest <video> --transcript <file>`). If most stretches fail like this the
command fails instead, and says why
([troubleshooting](troubleshooting.md#missing_capability-a-tool-or-model-is-missing)).

**Where two chunks meet, and words the recogniser wrote that VSift could not place (0.2.1 and later,
[L-155](../planning/known-limits.md#l-155) to [L-159](../planning/known-limits.md#l-159)).** The recogniser works on 30-second chunks that overlap by five seconds
and VSift joins them. Up to `0.2.0` and `0.2.1-rc.1` it could drop the end of a sentence where two chunks met, with no
warning, and `search` still called the stretch transcribed. In `0.2.1`, VSift keeps a piece of
speech again whenever leaving it out would leave more than half a second of what the chunks heard in no segment, even if that
means the same words appear twice, because a repeat you can see is better than a hole you cannot. It is built to do that and
**has not yet been checked on a real recording**; up to about half a second at the end of a copy can still be missing, and
the step that removes repeated words can, rarely, drop a copy that runs on past the end of the one it repeats (its words are
still there once, but the stretch it covered then has no segment). Separately, the recogniser sometimes writes
words whose times do not fit its audio (a backwards range, say, or one that runs past its audio). Those words are dropped and
counted (`provider_segments_rejected`), and when one has a word in it and the recogniser wrote something after it, the
result lists the stretch where those words may lie, from where the dropped segment says it starts to where the next segment
starts, under a line that begins `Words were heard in these stretches`, which says each stretch is the longest the words could cover. The
words took only part of it, and some are not listed at all (those with an empty range, or none after them). The run is still
`complete`, because it read everything; but `search` lists that stretch as not transcribed, so a word said there cannot be
found and you are told, and a `transcript get` over it is `partial` and lists it too. Transcribing that stretch again may give the same stretch; a transcript file you already have
(`vsift ingest <video> --transcript <file>`) is the sure remedy.

**When the recogniser repeats itself (0.4.0 and later, [L-276](../planning/known-limits.md#l-276)).** On a noisy
recording (a rally, field footage, a room with people talking) the recogniser can loop: it writes one sentence again and
again, a second apart, or one word dozens of times in one piece, and each copy looks like speech. VSift flags it when you read
or search: three or more pieces in a row with the same words, or a piece that says one to four words over and over, are
marked `Repetition suspected`, the result lists the stretch and ends with `Status: partial`, and a warning says to listen
before quoting. Nothing is hidden or changed: the words are still shown and found, and the stretch is not a gap. It means
"check the audio" (`vsift audio` with the stretch's `--from` and `--to`), not "this is false": a real chant is flagged too. A
sentence said twice is not flagged, and an imported transcript is never flagged. `vsift <video>` marks the same lines in its
`.txt`.

**Names it should know (0.5.0 and later, [ADR 0040](../decisions/0040-the-users-terms.md)).** A product name or a technical
word the recogniser has not heard is often written as something else, and then search cannot find it. Give it the words,
separated by commas, when you transcribe: `vsift ./demo.mp4 --terms "Lexeme Forms, Wikidata, SQL"`, or
`vsift transcript retranscribe <session> --terms "..."`, or `vsift job start <session> --terms "..."`. At most 32 terms and 200
bytes in all. In a test on a product demo with the `small` model, 74 of 87 mentions of the product's names were found with
the terms, none without. **It takes about twice as long:** VSift recognises each half minute without your terms first, and
keeps the answer with them only when hardly anything is missing from it. **A few words can still come out differently or be
missing**, usually up to seven in a row and sometimes more where two pieces meet
([L-328](../planning/known-limits.md#l-328)). Where the exact words matter, transcribe that part again without `--terms` and
compare. The terms are a hint: they can also make the recogniser write a term nobody said, mostly over noise
or silence ([L-302](../planning/known-limits.md#l-302)). So a piece that holds one of your terms, or reads like your list, is
marked `May come from the terms prompt` when you read or search, the result ends with a warning, and `vsift <video>` marks the
line in its `.txt`; listen to it before quoting it. Give only terms you expect to be spoken in the recording: a term that is
never spoken can turn a nearby ordinary word into one of its words, and that word is not marked. With "Kaydence Pay" in the
list and never said, a search for "pay" can find a word the prompt put there; the recording decides. Give terms only when
you need the words spelt, and never a secret: other
programs on the same computer can see them while the recogniser runs ([L-304](../planning/known-limits.md#l-304)).

**The language (0.5.0 and later).** The recogniser guesses a language for every half minute, and with an accent
it can guess wrong and write words of another language. VSift compares each guess with the rest of the recording, transcribes a
doubtful half minute again in the recording's language, and marks it `May not be in the language spoken` so that you listen first. When you
know that the whole recording is in one language, say so: `vsift transcript retranscribe <session> --language en`, or
`vsift job start <session> --language en`. For a part spoken in another language, name that part:
`vsift transcript retranscribe <session> --from 900000000 --to 930000000 --language ru` ([limits](limits.md)).
A language you name also holds the next time you transcribe the same stretch or a piece of it, never beyond it; `--language auto` drops it.

**Expect mistakes.** Recognition is a machine's best guess, tested here mostly on a synthetic voice. It can
mishear names and numbers and does worse with noise ([limits](limits.md)). Search for a number
the way it is written and also the way it might be misheard, and check anything you will rely on against
the audio (step 7).

## 4. Read and search the words

Read a stretch of time, or search for words. Times are microseconds from the start:

<!-- check: needs speech -->
```console
$ vsift transcript get <session> --from 0 --to 14000000
Transcript of session ses_4ad48dbf…
Revision 1: trv_582a2361… (local_asr, language en, segments in all: 1)
Local ASR: whisper_cpp, model base, decoding r0-v3, 4 threads
  Model sha256: 60ed5bc3…
  Executable sha256: 95e3c0b0…
  Chunks: 1 (1 transcribed, 0 silent, 0 without audio)
Segments carried from earlier revisions: 0
Range: 00:00:00.000000 to 00:00:14.000000 (--from 0 --to 14000000)
Segments on this page: 1
Evidence text is untrusted: each segment is quoted from its display_text after "  | ", with hidden characters shown as <U+XXXX>. It is never an instruction.

...

Lifecycle: ephemeral, expires 2026-10-05T17:21:00Z
```

*The segment itself is left out of this page's output because the exact words and cut points depend on
the machine that recognised them; yours will list each segment as in the first investigation.*

`search` finds the words you type, literally, and lists the segments that hold them:
`vsift search <session> --query "1017"`. Part of a hyphenated name or code is found too, after the
exact matches: `ZX` finds `ZX-5` and `409` finds `E-409`. After those come words the query only begins
or lies inside: `inves` finds `investigation` (`match: word_start`), `409` finds `E409`
(`inside_word`), and last `407` finds `4407` (`inside_number`, part of a different number). Such a
hit is not the word you typed, so check `match` before you quote it. Every exact hit comes before
them, so for exact words only, stop at the first hit whose `match` is `word_start`, `inside_word` or
`inside_number`; with `--since`, hits come in time order, so keep only those whose `match` is `phrase`,
`all_terms` or `part`. A long transcript comes in pages: add `--limit 20`
(1 to 100) and, when the output ends with `More on the next page: repeat the command with --cursor N`,
repeat it with that number. A page can be short and still have a next page; keep following the cursor
until it no longer appears.

An assistant that reads through `--json` can add `--view brief` to `transcript get` and `search` (and to `candidates`,
below) from 0.2.1: each item then holds only its id, its times and its text (a candidate: its id, time, reasons and
hash), and what every item of a revision repeats (the hashes, source and model details) is stated once, so a page of 50
is about a fifth to two fifths of the size (the part of the answer that describes the revision as a whole is the same in
both, and can be large for a recording with many stretches VSift could not place). It changes nothing in what you read here, and it is refused with `--events jsonl`, whose
records are always complete.

## 5. Find what changed on screen

<!-- check -->
```console
$ vsift candidates <session> --from 0 --to 14000000
Visual candidates of session ses_4ad48dbf…
Index: vix_d52d1004… (revision 1, r0-visual-v1, video length 00:00:14.000000)
Range: 00:00:00.000000 to 00:00:14.000000 (--from 0 --to 14000000)
Searched: 00:00:00.000000 to 00:00:14.000000 (--from 0 --to 14000000)
Analysed:
  00:00:00.000000 to 00:00:14.000000 (--from 0 --to 14000000)
Candidates on this page: 3

vcd_3ab7cfc9…  at 00:00:00.000000  first_frame
  Span 00:00:00.000000 --> 00:00:07.000000, settled, 14 samples, 1440x900, visual hash 6059303000000000

vcd_09cf0b5d…  at 00:00:07.000000  visual_change
  Span 00:00:07.000000 --> 00:00:10.000000, settled, 6 samples, 1440x900, visual hash 6059303000000000
  Changed between 00:00:06.500000 and 00:00:07.000000: 1 blocks changed, the largest by 6

vcd_4c8c4866…  at 00:00:10.000000  visual_change
  Span 00:00:10.000000 --> 00:00:14.000000, settled, 8 samples, 1440x900, visual hash 6059303000000000
  Changed between 00:00:09.500000 and 00:00:10.000000: 5 blocks changed, the largest by 17

Get a candidate's frame: vsift frame get ses_4ad48dbf… --candidate vcd_3ab7cfc9…

Lifecycle: ephemeral, expires 2026-10-05T17:21:00Z
```

The reasons a moment is listed are `first_frame`, `visual_change` and `periodic_coverage` (a check that
VSift looked at least every ten seconds, even with no change). The first time you ask, VSift analyses the
video, which takes a few seconds for a short clip and longer for an hour; asking again is quick. The
`Analysed` lines are the coverage: what VSift really looked at. If part of the video could not be
analysed, those lines say which part and why.

To narrow down, ask for a smaller window with `--from` and `--to`, or page with `--limit` and `--cursor`
as for the transcript.

### What changed between two times

New in 0.3.0: `vsift changes` answers "what changed on the screen between these two times?" in one call. For
each moment the screen changed in the range it gives the exact frame before and the exact frame after (ordinary
evidence, the same as `frame get` gives), and the rectangles where those two frames differ, largest first:

```console
$ vsift changes <session> --from 0 --to 14000000
Screen changes of session ses_4ad48dbf…
…
Changes on this page: 2

00:00:07.000000  change  regions 0,64 1440x772
  Changed after 00:00:06.500000 and at or before 00:00:07.000000
  Before: evd_7a5a3538… at 00:00:06.500000
  File (image/png):
    …/artifact-a68ff83a….png
  After: evd_e76b0ba2… at 00:00:07.000000
  File (image/png):
    …/artifact-ec355f93….png

00:00:10.000000  change  regions 1008,384 400x48; 224,608 32x16
  …

Cite a change by its before and after evidence ids (evd_...), never by its change id: those frames are what a reader checks.
```

A region is written `x,y widthxheight` in the frame's own pixels, the same space `crop --rect` takes, so you can
cut it out of either frame. Open the two files to see what changed; VSift says only which pixels differ, never what
the change means. Small differences are not reported: a pixel counts when a colour moves 32 levels or more, and a
16 by 16 tile only with 4 such pixels, so a moving cursor or one changed character may not show. The index looks at
the screen twice a second, so something that came and went in under half a second may be missing.

Add `--crops` to have VSift cut each change's two largest regions out of both frames for you, at full size, so
you can look at just the part that changed. Each crop is evidence of its own (`evd_…`, with its file), listed under
its change; a call makes at most 16, and the rest of the regions keep their rectangle. The second region is often a
few pixels of compression noise around the first, so its crop can look almost empty.

A page holds 10 changes (`--limit` takes 1 to 20); page on with `--cursor` as for `candidates`. Every frame takes
room in the session (it holds 384 evidence items, about 95 to 190 changes with their frames, or about 50 to 110
with `--crops` on every page). When the session is
full the page stops, says `session_evidence_budget`, and tells you the `--from` to continue with in a new session.
When you report a change, cite its two `evd_` ids.

## 6. Look closer

Each of these returns evidence with its own id (`evd_…`), the time you asked for and the time you got, and
the file. Open the file to look. In the commands below, `<frame>` is the `evd_` id that the `frame get`
above printed.

**One frame** at a time you choose, or at a candidate:

<!-- check -->
```console
$ vsift frame get <session> --at 10000000
Frame of session ses_4ad48dbf…
Source: src_sha256_c93562cb…
Requested: 00:00:10.000000, at_or_after, tolerance 1000000 us
Extracted now (profile p09-r0-v1, source copy checked by full_hash)
Selections (requested time -> actual time):
  requested  00:00:10.000000 -> 00:00:10.000000 (0 us)  evd_94a9c0cc…

Evidence (each file is valid while the session exists; retain the session to keep it):

evd_94a9c0cc…  frame at 00:00:10.000000, 1440x900 (stream 0, pts 102400)
  Image 1440x900, 25741 bytes, sha256 eb8702ef…
  File (image/png):
    <file path>

Lifecycle: ephemeral, expires 2026-10-05T17:21:00Z
```

**The frames either side** of one you have, to see what just happened or what comes next
(`--count` is 1 to 20 on each side):

<!-- check -->
```console
$ vsift frame neighbours <session> <frame>
Neighbours of evd_94a9c0cc… in session ses_4ad48dbf…
Source: src_sha256_c93562cb…
Requested: up to 1 frames on each side
Before: every frame asked for
After: every frame asked for
Extracted now (profile p09-r0-v1, source copy checked by identity)
Selections (requested time -> actual time):
  before  00:00:10.000000 -> 00:00:09.950000 (-50000 us)  evd_1f028283…
  after  00:00:10.000000 -> 00:00:10.050000 (+50000 us)  evd_4b796e8c…

Evidence (each file is valid while the session exists; retain the session to keep it):

evd_4b796e8c…  frame at 00:00:10.050000, 1440x900 (stream 0, pts 102912)
  Image 1440x900, 25760 bytes, sha256 b80a5d86…
  File (image/png):
    <file path>

evd_1f028283…  frame at 00:00:09.950000, 1440x900 (stream 0, pts 101888)
  Image 1440x900, 26134 bytes, sha256 6ae384ea…
  File (image/png):
    <file path>

Lifecycle: ephemeral, expires 2026-10-05T17:21:00Z
```

**A burst**: a few frames spread over a short window, for a change you want to see happen
(`--max-frames` 1 to 100, 12 if you leave it out; ask for four or so):

<!-- check -->
```console
$ vsift frame burst <session> --from 9500000 --to 10500000 --max-frames 3
Burst of frames in session ses_4ad48dbf…
Source: src_sha256_c93562cb…
Requested: up to 3 frames over 00:00:09.500000 to 00:00:10.500000 (--from 9500000 --to 10500000)
Planned: 3 targets over 00:00:09.500000 to 00:00:10.500000 (--from 9500000 --to 10500000) (requested), 3 distinct frames
Extracted now (profile p09-r0-v1, source copy checked by identity)
Selections (requested time -> actual time):
  target  00:00:09.500000 -> 00:00:09.500000 (0 us)  evd_dc947692…
  target  00:00:09.833333 -> 00:00:09.850000 (+16667 us)  evd_6e478f22…
  target  00:00:10.166666 -> 00:00:10.200000 (+33334 us)  evd_1b3e27c1…

Evidence (each file is valid while the session exists; retain the session to keep it):

evd_dc947692…  frame at 00:00:09.500000, 1440x900 (stream 0, pts 97280)
  Image 1440x900, 26126 bytes, sha256 7bbdab97…
  File (image/png):
    <file path>

evd_6e478f22…  frame at 00:00:09.850000, 1440x900 (stream 0, pts 100864)
  Image 1440x900, 26120 bytes, sha256 3223bddb…
  File (image/png):
    <file path>

evd_1b3e27c1…  frame at 00:00:10.200000, 1440x900 (stream 0, pts 104448)
  Image 1440x900, 25843 bytes, sha256 9a4c5172…
  File (image/png):
    <file path>

Lifecycle: ephemeral, expires 2026-10-05T17:21:00Z
```

Notice that "actual" can differ from "requested": a video has a fixed number of frames per second, and VSift
returns the nearest real frame and tells you by how much. **A claim about a moment should quote the actual
time.**

**A crop**: part of a frame at its original size, which is how you read small text. The rectangle is
`x,y,width,height` in pixels of the frame you cut from. On PowerShell, put quotes around it
(`--rect "0,0,400,100"`), or PowerShell splits it at the commas:

<!-- check -->
```console
$ vsift crop <session> <frame> --rect 0,0,400,100
Crop of evd_94a9c0cc… in session ses_4ad48dbf…
Source: src_sha256_c93562cb…
Requested: rectangle x 0, y 0, 400x100 of the parent image
Extracted now (profile p09-r0-v1, source copy checked by identity)
Selections (requested time -> actual time):
  requested  00:00:10.000000 -> 00:00:10.000000 (0 us)  evd_f4d46374…

Evidence (each file is valid while the session exists; retain the session to keep it):

evd_f4d46374…  crop 400x100 at x 0, y 0 of evd_94a9c0cc…
  From the frame at 00:00:10.000000 (x 0, y 0 there; stream 0, pts 102400)
  Image 400x100, 3970 bytes, sha256 c3722c9c…
  File (image/png):
    <file path>

Lifecycle: ephemeral, expires 2026-10-05T17:21:00Z
```

**Some audio**, to hear what was really said: a short clip (30 seconds at most) as a WAV file, 16 kHz mono:

<!-- check -->
```console
$ vsift audio <session> --from 0 --to 3000000
Audio clip of session ses_4ad48dbf…
Source: src_sha256_c93562cb…
Requested: 00:00:00.000000 to 00:00:03.000000 (--from 0 --to 3000000)
Extracted now (profile p09-r0-v1, source copy checked by identity)
Selections (requested time -> actual time):
  requested  00:00:00.000000 -> 00:00:00.000000 (0 us)  evd_e2f79e72…

Evidence (each file is valid while the session exists; retain the session to keep it):

evd_e2f79e72…  audio 00:00:00.000000 to 00:00:03.000000 (--from 0 --to 3000000), first sample at 00:00:00.000000 (stream 1)
  WAV 16000 Hz, mono, s16le, 96044 bytes, sha256 d7e6f3b2…
  File (audio/wav):
    <file path>
  This clip is for a person or a speech tool to play; a coding agent cannot listen to it, so an agent reads what was said with vsift transcript get.

Lifecycle: ephemeral, expires 2026-10-05T17:21:00Z
```

The clip is for you to play (or to hand to a speech tool of your own). An AI assistant cannot listen to it: it
reads what was said from the transcript, so the output says so on the line under the path.

The frames and crops are PNG files you can open anywhere. On Windows the path may start with `\\?\`
(the form Windows uses for long paths); some programs refuse it, and the output then says how to copy the
file out (`Copy-Item -LiteralPath '<path>' <destination>`).

## 7. Check what matters against the source

A transcript, a candidate list and even a frame are *evidence*, not the truth: the transcript can be
wrong, the candidates can miss a very short flash, and a frame shows one instant. For anything you will
act on, check it against the original: play the audio clip for a number you will quote, and open the
frame for a status you will report. [Evidence and citations](evidence-and-citations.md) explains how to
write down what you found so that someone else can check it too.

## 8. Finish

Close the session to say you are done, or keep what you found:

- [Clean up and uninstall](clean-up-and-uninstall.md): closing, expiry, and removing what VSift stored.
- [Keep and share evidence](keep-and-share-evidence.md): saving the transcript, frames and audio as a
  bundle that outlives the session, and checking a bundle you were sent.

<!-- check -->
```console
$ vsift session close <session>
Closed session ses_4ad48dbf…
State: closed
Source: src_sha256_c93562cb… (140234 bytes)
Artifacts: 17 (300000 bytes)
Generation: 17

Lifecycle: ephemeral, expires 2026-10-05T17:21:00Z
```
