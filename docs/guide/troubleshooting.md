# Troubleshooting

When a VSift command fails it says why, in a fixed form, and almost always what to do next. This page
explains how to read that, lists every failure code with its exit status, and walks through the situations
people meet most. If you are an AI assistant or a program, the same facts are in the JSON form of the error
([JSON reference](reference/json.md)).

## How to read an error

A failure goes to the error stream, prints nothing else, and ends the command with a non-zero exit status:

```text
Error: The arguments of this request are invalid. (INVALID_ARGUMENT)
Fix: The requested time is at or after the end of the video, so no frame is displayed there. Nothing was changed. Request a time before the end of the video.
```

- `Error:` is a fixed sentence and **the code in brackets**, which is what to look up below and what a program
  should act on.
- `Fix:` is one thing to do. When the fix is a command, a `Run:` line gives it exactly (for a rejected command line,
  the help for the command you meant). There can be several `Fix:` lines.
- `Affected:` lists the ids involved, and `Retry after: <ms> ms` appears when waiting is the fix.
- With `--json` the same facts are in the `error` object of the result: `code`, `message`, `retryable`,
  `retry_after_ms`, `affected_ids` and `remediation`.

The fixed sentences of an error never repeat text from your video, a transcript or a file name, so a hostile
file name or a line of a transcript cannot reach your terminal through them. (That also means an error often does
not name the file it is about: you know which command you just ran.) The one exception is a rejected command line:
there VSift quotes the command line under a label that says it is untrusted text.

## The failure codes

The exit status is the command's own, so a script can tell the classes apart. The exit statuses 126 and
127 never come from `vsift` itself; they are the npm launcher's (see [Problems installing](#problems-installing-or-starting-vsift)).

| Code | Exit | What it means | What to do |
| --- | ---: | --- | --- |
| `INTERNAL` | 1 | Something failed inside VSift that is not your input's fault. | Run the command again. If it happens again, report it (last section), with the output of `vsift setup check --json`. Do not attach your recording or transcript. |
| `INVALID_ARGUMENT` | 2 | The command line is wrong, or a value does not make sense for this video or session. | Read the `Fix:` line and run the `Run:` command: it is the help for the command you meant. Examples below. |
| `UNSUPPORTED_SCHEMA` | 2 | A stored record, bundle or worker request is in a version this VSift does not know. | Use the VSift that wrote it, or a newer one. For a worker request, fix its `schema_version`. |
| `MISSING_CAPABILITY` | 2 | A tool or model VSift needs is missing or does not pass its check, or this machine cannot do what you asked (a durable workspace needs Ubuntu 24.04 with ext4). | Run `vsift setup check` and follow it. [Below](#missing_capability-a-tool-or-model-is-missing). |
| `ISOLATION_UNAVAILABLE` | 2 | You asked for the Linux worker boundary (`--host-isolation strict-linux`, an operator option) on a machine that cannot show it. | Leave the option out. Operators: [worker runbook](../operations/worker-host.md). |
| `COMMAND_NOT_IMPLEMENTED` | 2 | A command this version reserves but does not have. No command answers it in this release. | Nothing to fix; a page that names the command is ahead of your version. |
| `IDEMPOTENCY_CONFLICT` | 2 | A worker request reused an operation id for a different request. | Use a new operation id. Operators only: [runbook](../operations/worker-host.md). |
| `INVALID_SOURCE` | 3 | VSift cannot use the video or the transcript you named. | [Below](#invalid_source-the-video-or-the-transcript-cannot-be-used). |
| `SOURCE_FETCH_FAILED` | 3 | From 0.3.0: a link given with `vsift ingest --url` could not be fetched. Nothing was opened; local video files are not affected. | Read `reason` and the `Fix:` line. [Below](#source_fetch_failed-a-video-link-could-not-be-fetched). |
| `BUSY` | 4 | Another VSift process is using the same session or the machine's share of capacity. It is meant to be retried. | Wait for the `Retry after:` time and run the same command again. If it is still busy, a transcription or a visual analysis may hold the capacity (for minutes): wait for it to end. Running the commands for one session one at a time avoids it. From 0.5.0, a `transcript get` or `search` asked before a transcription has published its first part answers `BUSY` too, with "The transcript is not available yet.", `Retry after:` five seconds and the job: that is waiting, not a failure; run `vsift job status <job>` and read again once the transcript has begun to appear (over MCP, the `job_status` tool). Since 0.2.2, when a transcription of the same session is what holds it, the answer says so, names the job (`Affected:`) and gives `Run: vsift job status <job>`: run that, and ask again once the job is no longer running. |
| `DEADLINE_EXCEEDED` | 5 | The command ran past its time limit. | Ask for a smaller range of the video and run it again. Work that was already finished, such as the chunks of a transcription, is kept. |
| `RESOURCE_LIMIT` | 5 | The request is larger than a built-in limit: too many frames or results, a file over a size bound, a recogniser that ran out of memory. | Ask for less: a shorter range, fewer frames, a smaller file. [Limits](limits.md) lists the numbers. |
| `CANCELLED` | 6 | You pressed Ctrl-C, or a supervisor stopped the command. | Run it again. Long work (a transcription) continues from where it stopped. |
| `STORAGE_IO` | 7 | Reading or writing a file failed: the path is wrong, the file cannot be read, a link where a file is expected, the disk is full. | [Below](#storage_io-a-file-could-not-be-read-or-written). |
| `INTEGRITY_FAILURE` | 7 | Something VSift stored does not match its own record, or a folder VSift did not create was named as its session root. | [Below](#integrity_failure-what-is-stored-is-not-what-vsift-wrote). |
| `DOWNLOAD_FAILED` | 7 | `setup install` could not fetch a tool. | The reason is in the message; the [install guide](../operations/install.md#9-proxies-firewalls-and-corporate-environments) has a table of reasons and what to do. |

## `INVALID_ARGUMENT`: the command line or a value is wrong

The most common failure, and the one with the most help in the message. Two real ones:

**A session with no transcript yet.** You searched before there were any words. Give VSift a transcript, or
let it listen:

<!-- check -->
```console
$ vsift ingest ./F04-speech.mp4
Opened session ses_9f3a6c1e…
Source: src_sha256_c93562cb… (140234 bytes)
Generation: 1 (process_crash_consistent)
Transcript: none imported

Lifecycle: ephemeral, expires 2026-10-05T19:00:00Z
```

<!-- check: exit 2 -->
```console
$ vsift search <session> --query hello
Error: The arguments of this request are invalid. (INVALID_ARGUMENT)
Fix: This session has no transcript yet. Open the video again with ingest --transcript to import a SubRip or WebVTT file, or run transcript retranscribe with this session to transcribe its speech locally with whisper.cpp.
```

If a transcription of the session is already running, waiting or interrupted, the fix names that job instead
(`job status <job>`, or `job resume <job>` for an interrupted one): do not start another transcription; read again
as its parts are published. A running or waiting transcription answers `BUSY` (exit 4, "The transcript is not
available yet.", from 0.5.0; 0.4.1 and earlier answered `INVALID_ARGUMENT` here); an interrupted one stays
`INVALID_ARGUMENT`, because only `job resume` helps it.

**A time past the end of the video:**

<!-- check: exit 2 -->
```console
$ vsift frame get <session> --at 99000000
Error: The arguments of this request are invalid. (INVALID_ARGUMENT)
Fix: The requested time is at or after the end of the video, so no frame is displayed there. Nothing was changed. Request a time before the end of the video.
```

Other causes you will meet:

- **A missing or unknown option.** The message carries a `Run: vsift <command> --help` line: run it.
- **PowerShell and `--rect`.** `crop --rect 10,20,300,80` is split by PowerShell at the commas into several
  arguments. Quote it: `--rect "10,20,300,80"` (the message says so).
- **A negative number.** Write it with an equals sign: `--transcript-offset=-250000`.
- **A transcript whose times do not fit the video** (`no_cues_within_source`): check the offset and that the
  file belongs to this video ([use an existing transcript](use-an-existing-transcript.md)).
- **`handoff check --file`** needs an absolute path.
- **`setup configure-model` refuses a model file** (from `0.4.0`). VSift runs only the whisper.cpp models it has
  reviewed. The `Fix:` line names them and their exact sizes. A different model, such as a `medium`
  file you downloaded, is refused, and the model registered before stays in use, so speech recognition keeps
  working. Register one of the files named, or let VSift install the default with `vsift setup`. Up to `0.3.0`
  any file was registered and transcription then failed with `MISSING_CAPABILITY` until a reviewed model was
  registered again.

## `INVALID_SOURCE`: the video or the transcript cannot be used

VSift refuses a file it cannot trust or read. When it cannot open a file as a video, the `Fix:` line says what
VSift opens, what else is refused the same way and what to try (from 0.5.0; 0.4.1 and earlier print only the
`Error:` line there):

<!-- check: exit 3 -->
```console
$ vsift ingest ./not-a-video.mp4
Error: The source is invalid or unsupported. (INVALID_SOURCE)
Fix: VSift could not open this file as a video, and nothing was changed. It opens MP4 and MOV files and Matroska and WebM files, with video in H.264, H.265, VP8, VP9, AV1 or MPEG-4 and audio in AAC, MP3, Opus, Vorbis, FLAC or uncompressed PCM. A file of another kind, an AVI, FLV or WMV file, a video in another codec, a damaged file, a file over four hours or over the size limits and a file that changed while VSift read it are all refused this way. Check that the file plays in an ordinary player and is not being written to. If it is another format, re-save it as MP4 or MKV and open the new file; if it may be the wrong file, ask the user which one they meant.
```

Go through these, in order:

1. **Is it a video VSift opens?** MP4 and MOV files and Matroska and WebM files, with video in H.264, H.265, VP8,
   VP9, AV1 or MPEG-4 and audio in AAC, MP3, Opus, Vorbis, FLAC or uncompressed PCM. An AVI, FLV or WMV file, or
   a video in another codec, is refused: re-save it as MP4 or MKV with your video editor or FFmpeg, then open the new
   file. Check that the file plays in an ordinary player.
2. **Is it a regular file?** A folder, a named pipe or a device is refused (a folder on Windows is reported under
   [`STORAGE_IO`](#storage_io-a-file-could-not-be-read-or-written), with a line that says it is a folder; a pipe or a
   device has a `Fix:` line that says it is not a regular file, and so has a socket, which is reported under
   `STORAGE_IO`). So is a link: name the file the link points to.
3. **Is it too big?** Over 20 GiB, or four hours, or very many streams, or pictures larger than 16 megapixels.
   [Limits](limits.md) has the numbers.
4. **Did it take ten minutes and then fail?** Then nothing is wrong with the video, whatever the first line says.
   Opening a video copies it into VSift's own folder, and the copy is stopped after ten minutes. It has a `Fix:`
   line of its own, which begins "Copying this video into VSift's session took longer than the ten-minute limit". It
   happens with a big video on a network drive, a memory stick, an SD card or a folder that downloads from the cloud
   when first read. Copy the video to a disk in your computer and open that copy: that usually fixes it. If VSift's
   own folder is on a network drive or a slow disk, that can be the slow side instead. Trying again from the same
   place starts the copy from the beginning. A copy that clearly cannot fit is stopped after a minute or so instead:
   its `Fix:` line begins "Copying this video into VSift's session would take longer than the ten-minute limit", and
   the advice is the same.
5. **If it is a transcript** (the message comes from `ingest --transcript`): the `Fix:` line names the reason and the
   line. The usual ones are text with no times (`untimed_text`), a timestamp in the wrong form
   (`invalid_timestamp`), cues out of order and a file that is not UTF-8. Export it again as SRT or WebVTT.

## `STORAGE_IO`: a file could not be read or written

<!-- check: exit 7 -->
```console
$ vsift ingest ./no-such-video.mp4
Error: Storage or output I/O prevented completion. (STORAGE_IO)
Fix: No file is at the path you gave, so nothing was read or copied. No storage failed (the code is the closest published one). A relative path is read from the folder the command was run in, which may not be the folder that holds the file; a folder on the path that does not exist gives the same answer. Check the spelling of the name and of the folders, or give the file's full path, and run the command again. If you do not know where the file is, ask the user for its full path instead of guessing.
```

The code says a file could not be read or written, which is not always what happened, so the `Fix:` line says what
did. It never repeats your path (VSift does not echo paths), so you know which file it is about from the command you
just ran. In practice:

- **The path is wrong** (the commonest first mistake). The line begins "No file is at the path you gave". Check the
  spelling and the folder you are in: a relative path is read from the folder you ran the command in, which may not
  be the folder that holds the video. Give the full path if in doubt. The same goes for the path after
  `--transcript`.
- **The path is a folder.** On Windows the line begins "The path you gave is a folder, not a file". Name the video
  file itself. (Linux and macOS call this an invalid source, [above](#invalid_source-the-video-or-the-transcript-cannot-be-used).)
- **The file may not be read.** The line begins "The operating system did not let VSift open the file". Your account
  needs permission to read it, or copy the file to a folder you own and open the copy.
- **The file is locked by another program, or the disk is full.** Close the other program, or free some space (a
  session holds a copy of the video, so it needs at least that much room, plus room for the frames) and run it
  again. A full disk has a `Fix:` line of its own; a locked file may have none.
- **A link where a file is expected.** Name the file itself.
- **A `--session-root` folder name VSift does not use.** The line begins "The last folder name of the session root
  you gave is one VSift does not use". The last part of the folder you named must not hold a colon, end with a
  space or a dot, or be a device name Windows keeps (`CON`, `NUL`, `COM1` and the like); on Windows it must also hold
  no control character and none of `< > " | ? *`. Name another folder.
- **A session folder that no longer lets you in (Windows).** The line begins "The VSift session_root
  folder's permissions no longer include your own account". Earlier versions could leave a new session folder
  with only SYSTEM and Administrators when several commands first used it at once. Give your account its access
  back with the `icacls` command the line shows, using the folder's path, or delete the folder; VSift does not
  change it for you.
- **An id that does not exist.** A session id with a typo, or one that has been cleaned up, can end here: check
  `vsift session list`. An expired session cannot be used; open the video again.
- **VSift's own folders are open to other accounts.** The message says so, in fixed words, and the fix is to
  remove the extra access or delete that folder and retry ([install guide](../operations/install.md#12-problems)).

A failed `ingest` can leave a session in the list marked `initializing`; a cleanup removes it
([clean up and uninstall](clean-up-and-uninstall.md)).

## `MISSING_CAPABILITY`: a tool or model is missing

VSift needs FFmpeg and FFprobe for everything that looks inside a video, and, for recognising speech, whisper.cpp and
a model. When one is missing, the error says which kind of thing, and `setup check` says exactly what:

```console
$ vsift ingest ./F04-speech.mp4 --transcript ./F04-speech.srt
Error: A required local capability is unavailable. (MISSING_CAPABILITY)
Fix: Importing a supplied transcript needs FFmpeg and FFprobe to measure the video, but not Whisper or a model. Install trusted builds or register working ones with setup configure ffmpeg|ffprobe --executable <path>, then run setup check. No need to search folders: ask the user where each one is.
```

```console
$ vsift setup check
VSift setup check

  Part        Status         Uses         What it's for
  Video       not set up     FFmpeg       reading videos, taking frames
  Speech      not set up     whisper.cpp  turning speech into text
  Web videos  not available  yt-dlp       web page videos (optional)

Your setup isn't complete: video and speech are missing.
Speech needs two things, whisper.cpp and its model, and neither is set up yet.
The installation guide shows where to get it: https://github.com/smormah/vsift/blob/main/docs/operations/install.md
Next: vsift setup
```

*The error is from a Windows 11 machine whose `PATH` had no media tools; the table is the form VSift prints, taken from its
own tests. Neither is checked automatically here, because they depend on the machine.* The last line names the one thing to
do next: `vsift setup`, the setup door (since `0.3.0`). Where VSift can install a part for you (Ubuntu 24.04 x64, Windows x64 and macOS on Apple silicon), it offers to
and installs it on your yes; otherwise it gives the `setup configure` command for the first part that is missing. The fix
is the same everywhere: install the tool, or tell VSift where it is:

```console
vsift setup configure ffmpeg --executable /absolute/path/to/ffmpeg
vsift setup configure ffprobe --executable /absolute/path/to/ffprobe
vsift setup check
```

(The `Error:` line above, and the JSON, still carry the advice written for an assistant; versions before `0.3.0` print
that advice, and "Install or locate this trusted tool" before `0.2.1`, in the readable `setup check` too. Nobody needs to
search folders for the tool.)

On those three systems `vsift setup plan --profile desktop` lets VSift install reviewed builds itself, after you read
and accept the plan. A tool that is present but "failed VSift's media-tool check" is a different problem: it is
an FFmpeg that starts and does the wrong thing, so install a standard build. [Install guide, section 5](../operations/install.md#5-install-ffmpeg-ffprobe-whispercpp-and-the-speech-model).

**`setup check` says `no answer` for a tool you have.** `no answer` is not `not set up`: VSift found the
tool and got no answer in time. `setup check` starts FFmpeg, FFprobe and whisper.cpp one after another and waits for each to
answer (the first two are asked for their version, whisper.cpp for its help text), and the three share one time limit, 30 seconds in all. The first time a program runs after you installed it or restarted the
machine it can take seconds to start, for example while a virus scanner reads a large program for the first time, and a
slow first tool leaves less time for the next ones. The sentences under the table say which of two things happened:

```text
VSift setup check

  Part        Status         Uses         What it's for
  Video       no answer      FFmpeg       reading videos, taking frames
  Speech      no answer      whisper.cpp  turning speech into text
  Web videos  not available  yt-dlp       web page videos (optional)

Your setup isn't complete: video and speech did not answer in time.
FFmpeg was found but did not answer within 30 seconds, the time all three tool checks share.
FFprobe and whisper.cpp were found but not tried: the time ran out first.
A first run after installing a tool or restarting the machine can be slow, for example while a virus scanner reads a large program for the first time.
To allow more time, add --timeout-seconds (up to 60).
Next: vsift setup check
```

*This is the fixed form VSift prints, taken from its own tests, where stand-in tools never answer; it is not
checked automatically here because a real tool that times out depends on the machine.* What to do:

1. **Run `vsift setup check` again.** A second run right after the first is normally much quicker.
2. If it still says `no answer`, allow the most time there is: `vsift setup check --timeout-seconds 60`.
3. If it still does, the tool itself hangs or does not start, and VSift says so instead of offering more time. Run
   the tool yourself and see what it does: `ffmpeg -version` and `ffprobe -version` should each print a version at once,
   and `whisper-cli --help` its options. A tool that prints nothing, or waits, is the problem, not VSift: repair or
   replace that tool. This is the only place that says so; the answer of `setup check` stops at "the tool itself hangs".

While FFmpeg or FFprobe says `no answer` the JSON status is `blocked` and the exit status is 2, as for a missing tool, because
VSift could not confirm the tool; nothing is wrong with your setup if the next run says `ready`. The answer never tells you
to install a tool it found. The speech test is worked out separately and can pass in the same
run: both are true (the tool gave the check no answer in time, and the tools worked a moment later).
`vsift setup plan` uses the same 30 seconds and has no option to change it; for a tool that did not answer it says so and
proposes nothing because of it, so run `setup check` until the tool answers and then the plan again. Two things to know
about the plan. It can take up to twice as long on a machine where VSift has installed a tool, because it looks at the
tools twice, and the two looks can disagree (a tool shown as `available` beside a step that says its check did not
finish). And FFmpeg and FFprobe come in one build: when one of them is really missing, the plan installs that build, and
VSift then uses its copy of the other one too, in place of yours that only timed out, unless you registered yours with
`setup configure`. The timed-out tool's line in the plan says so.

**In every version before `0.2.1-rc.3`** (`0.1.0`, `0.2.0` and the earlier candidates) the limit was 5 seconds for the three tools together, which a large
FFmpeg build can use up on its first start, and a `[timeout]` line was followed by "Install or locate this trusted tool",
which was wrong ([#391](https://github.com/smormah/vsift/issues/391), [L-161](../planning/known-limits.md#l-161); seen on
one Windows 11 machine). There, run the check again, or run `vsift setup check --timeout-seconds 30`.

**On Windows, `MISSING_CAPABILITY` from every media command when `setup check` is fine, in `0.2.2` and earlier.** If
the `Fix:` line says the tools "failed VSift's media-tool check at the probe step (process_failure)" and tells you to
reinstall FFmpeg and FFprobe, or `candidates` and `frame get` fail with no `Fix:` line right after an `ingest` that
worked, the tools are not the problem: the folder VSift ran them in was too long for Windows to start a program in
([#469](https://github.com/smormah/vsift/issues/469)). It happens when your per-user folder (`%LOCALAPPDATA%`) is 142
characters or longer, or a `--session-root` about 203 or longer (187 for speech recognition). Do not reinstall
anything. Use a shorter `--session-root`, or run VSift with `LOCALAPPDATA` set to a shorter folder of your own. From
`0.2.3` VSift starts each tool from the tool's own folder, so neither length matters. Two limits stay: the path of
`vsift`, FFmpeg or whisper.cpp itself must be shorter than 260 characters, or Windows cannot start it ([Problems
installing or starting VSift](#problems-installing-or-starting-vsift)); and an FFmpeg older than 6.0, which added long
paths on Windows, may not open a session's copy of the video past 260 characters (not tried; FFmpeg 9.0 does, [L-193](../planning/known-limits.md#l-193)).

**`MISSING_CAPABILITY` from `transcript retranscribe` when `setup check` is fine.** If the `Fix:` line begins
`Local speech recognition failed at the output_validation step (malformed_output)` and names
`too_many_rejected_segments`, nothing is missing: VSift checked the tools on a built-in clip before it ran, and they
work. But whisper.cpp's answers for most of what it was given could not be placed in its audio, so VSift will not
present them as a transcript. The line says how many 30-second chunks failed and where the first is, in
microseconds, the unit of `--from` and `--to`, and what it says to do next depends on how many chunks were answered.
If it says **this stretch of the recording could not be transcribed** (three chunks or fewer), try a slightly
different range with `--from` and `--to`, which cuts the audio at other points and may work. If it says **most of the
speech this run covered could not be transcribed reliably** (more than three), use a transcript you already have:
`vsift ingest <video> --transcript <file>` with an SRT or WebVTT file. Either way that transcript file needs no speech
recognition. Nothing was committed, the job is marked failed and not resumable, and the same command run again
starts it from the beginning. (A recording in which only a stretch or two fail is not this: it finishes as `partial`,
with those stretches listed as not transcribed. Before `0.2.1` a single such stretch failed the whole run.)

**`MISSING_CAPABILITY` from `transcript speakers` on a whole recording, while a part of it works.** In `0.3.0`,
labelling a recording whose speech ran right up to the end of the range (the whole recording, or a `--to` in the middle
of a sentence) failed with `MISSING_CAPABILITY` and no `Fix:` line, although the speaker tool was installed and a
range ending in a pause worked. The speaker tool times a voice that is still speaking at the end to a few hundredths
of a second past it, and VSift refused that as a turn outside the audio. From `0.4.0` such a turn is cut at the end of
the range. Nothing needs to be installed: in `0.3.0`, end the range with `--to` a second or two earlier, in a
pause. From `0.4.0` every `MISSING_CAPABILITY` of `transcript speakers` has a `Fix:` line. One that begins
**Nothing is missing** means the speaker tool is there and ran, but its answer broke its own rules. Run
`vsift setup check`: if it says the speaker tool or a model is not the reviewed one, install the reviewed ones. If
the check passes, label a shorter part with `--from` and `--to` to find where it fails, and report it. One that says the
tool **changed while it ran** means an update or a replaced file. Run the command again once the update has finished.

**A sentence breaks off where two 30-second chunks meet and carries on in the middle of a phrase, or `search` or `transcript get` is `partial`
for a stretch of a recording whose run was `complete`.** The first is the defect of [#359](https://github.com/smormah/vsift/issues/359) in `0.2.0` and
`0.2.1-rc.1`: the transcript lost the end of a copy at a join and `search` called the stretch transcribed. From `0.2.1` on, run `vsift transcript retranscribe` again over that part (`--from` and `--to` a minute either side);
the new run is meant to close any hole longer than half a second in what the chunks wrote, and may repeat words where the
chunks wrote the overlap differently (not yet checked on a real recording). The second is the stretch the revision lists
under `local_asr.unplaced_ranges` (in the readable text, under a line that begins `Words were heard in these stretches`): the
recogniser wrote words there whose times could not be placed, so VSift dropped them and says
where they may lie, as an upper bound. Since `0.4.1` such a stretch can also be a suspected loop (one sentence written
again and again) that a second decoding of its 30 s chunk dropped without putting any words there, and
words beside the loop that went with it: the words are not kept, and the audio under it, often crowd noise, may hold real speech, such as a chant. Listen to it if it matters.
Transcribing just that stretch again cuts the audio at other points and may cover
it, but may give the same stretch; a transcript file you supply is the sure remedy (`vsift ingest <video> --transcript <file>`).
From `0.5.0`, `--json` also says why each dropped piece was dropped and in which 30 s chunk
(`local_asr.rejected_segments`): `end_past_bound` at the end of a chunk or a recording means the recogniser ran on past
the audio further than VSift accepts (more than two seconds past a full chunk, since story Q19's second change), which is
a known loss ([L-300](../planning/known-limits.md#l-300)); a recording's
last words are no longer dropped merely because its audio decoded a little past the end of the video.

**`search` or `transcript get` is `partial` with nothing missing, and segments say `Repetition suspected` (0.4.0 and
later).** Nothing is missing: the recogniser wrote the same words again and again there (three or more pieces in a row, or
one word said over and over in one piece), and on a noisy recording that usually means it invented them. The result says
`Repetition suspected` and lists the stretch, each such piece says so, and in `--json` the envelope's `reasons` holds
`repetition_suspected` while `gaps` stays empty. Listen to the stretch before you quote it (`vsift audio <session> --from
<from_us> --to <to_us>`). If the words were really said (a chant, a slogan), quote them; if not, the stretch has no usable
text, and a transcript file you have is the sure remedy. Transcribing the stretch again may loop the same way
([limits](limits.md), [L-276](../planning/known-limits.md#l-276)).

**`search` or `transcript get` is `partial` with nothing missing, and segments say `May not be in the language spoken` (
0.5.0 and later).** Nothing is missing: the recogniser heard that half minute as another language than the rest of the
recording, or its words do not read as the language they are written in. They may be a translation, or invented. In `--json` the
envelope's `reasons` holds `language_suspected` while `gaps` stays empty. Listen to the stretch before you quote it
(`vsift audio <session> --from <from_us> --to <to_us>`). If the whole recording is in one language, transcribe it again and name
it: `vsift transcript retranscribe <session> --language en`. If the stretch really is in another language, name that language for
that stretch, with `--from`, `--to` and `--language` ([limits](limits.md), [L-188](../planning/known-limits.md#l-188)).

## `SOURCE_FETCH_FAILED`: a video link could not be fetched

From 0.3.0, `vsift ingest --url <link>` fetches one video from a direct `https://` link to the file (MP4, MOV,
MKV or WebM), or from a public video page through yt-dlp when one is set up, into a new session. When it cannot,
nothing is opened, no partial file is kept, local video files work as before, and the answer's `reason` says why.
The link itself is never printed or stored.

| `reason` | What happened | What to do |
| --- | --- | --- |
| `not_https`, `credentials_in_link`, `port_not_allowed` | The link is not `https://`, carries a user name or password, or names another port than 443. | Ask for a plain `https://` link to the file, or for the file. |
| `address_refused` | The link, or a redirect, points at a private, local or internal address. VSift never fetches those. | If the video is on your own network, download it and open the file. |
| `web_page` | The link is a web page and no yt-dlp is set up to read it. | On Windows x64, macOS on Apple silicon and Ubuntu 24.04, add the optional part: `vsift setup plan --profile desktop --include online_links` shows it. Elsewhere, register your own: `vsift setup configure yt-dlp --executable <absolute-path>`. Each site's terms apply. Or use the link to the video file, or open a file you downloaded. |
| `not_a_video` | What the link or the page served is not a video file. | Use the link to the video file itself, or download the video and open the file. |
| `login_required`, `age_restricted`, `private` | The site shows this video only after a sign-in. VSift never signs in and uses no cookies. | Download the video yourself, if you may, and open the file. |
| `bot_check` | The site asked for proof that a person is asking, which is common from shared and cloud addresses. | Download the video yourself and open the file. |
| `drm`, `region_blocked` | The video is protected against copying, or not offered where you are. VSift does not get around either. | Use another copy you may use. |
| `removed`, `unsupported_site` | The site says the video is gone, or yt-dlp has no way to read the site. | Check the link, or find the video file's own link. |
| `extractor_broken` | yt-dlp could not read the site as it is today, which happens when a site changes. This is not a VSift defect. An Instagram post with several photos or videos can end here too. | If VSift installed yt-dlp, update VSift, then run `vsift setup --include web-videos`: it brings a newer reviewed yt-dlp if there is one. A yt-dlp you supplied is yours to update. For an Instagram post with several items, download the video and open the file. |
| `js_runtime_missing` | The site needs a JavaScript runtime that yt-dlp could not use. | With a yt-dlp you supplied, register Deno: `vsift setup configure js-runtime --executable <absolute-path>`. Otherwise run `vsift setup check`. |
| `playlist`, `live`, `too_long`, `not_https_format` | The link is a playlist or channel, an Instagram post with several photos or videos, a stream that is live or not finished, a video over four hours, or offered only as a stream VSift does not fetch. | Use the link to one finished video, or open a file. |
| `media_tools_missing` | The site offers separate audio and video, and joining them needs FFmpeg. | Run `vsift setup check`, then the command again. |
| `network`, `unexpected_output`, `online_step_failed` | yt-dlp could not reach the site, left something other than the file expected (all of it was removed), or failed for a cause VSift cannot name. | Run the command again later. If you supplied yt-dlp, it may be out of date. |
| `tls`, `proxy_auth`, `offline`, `stalled`, `truncated` | The network: a certificate that is not trusted, a proxy that wants credentials, no connection, no data for 30 seconds, a connection that ended early. | Check the network and run the command again. Proxy settings come from `HTTPS_PROXY` (or `ALL_PROXY`) and `NO_PROXY` (see below). |
| `proxy_unusable` | `HTTPS_PROXY` or `ALL_PROXY` is set, but not to a proxy VSift can use. VSift does not go around a proxy you set. | Set it to the proxy's URL (`http://proxy.example:3128`) or to `host:port`, or unset it to connect directly. |
| `size`, `deadline` | The video is larger than the download limit (4 GiB by default) or took longer than the time limit (30 minutes). | `--max-download-bytes` (up to 20 GiB) and `--max-download-seconds` (up to 4 hours) raise them. |
| `http_status`, `partial`, `compressed`, `redirect_policy` | The server did not send the whole video: an error, a part of it, a compressed body, or too many or unsafe redirects. | Check the link; a link that needs a sign-in does not work, because VSift never signs in. |
| `strict_isolation` | This host allows no network for VSift. | Fetch the video elsewhere and give this host the file. |

**Proxies.** VSift reads `HTTPS_PROXY` (or `https_proxy`), else `ALL_PROXY` (or `all_proxy`), as a proxy URL or as
`host:port`. VSift uses `http` and `https` proxies only. `NO_PROXY` (or `no_proxy`) is a comma-separated list
matched by host name only: an entry is a host (`videos.example.org`), a domain whose hosts it covers (`example.org` or
`.example.org`), or `*` for every host. Other forms that some tools accept are not read: a wildcard inside an entry
(`*.example.org`), an IP address or a CIDR range, and an entry with a port. A host they were meant to exclude is sent
through the proxy. VSift decides this for the link and again for each redirect, by that address's own host, so a
redirect can go direct while the link went through the proxy, or the other way round. Through a proxy, VSift cannot
see the address a name resolves to, so it refuses internal-looking names (one label, `localhost`, `.local`,
`.internal`, `.corp` and the like) on each request the proxy carries. The proxy itself may have a private address,
as most company proxies do: its name is your setting, so VSift does not check it.
yt-dlp gets the same proxy variables, in its environment and never on its command line. Whatever the proxy, yt-dlp
makes its own connections, which VSift cannot see or limit.

## `INTEGRITY_FAILURE`: what is stored is not what VSift wrote

Three causes cover nearly every case.

- **A `--session-root` folder VSift did not create.** If you gave `--session-root` a folder that already existed,
  even an empty one you made yourself, VSift will not adopt it. Name a path that does not exist yet, or delete the
  folder if it holds nothing you need ([install guide](../operations/install.md#12-problems)). `--session-root` is an
  operator option that ordinary use never needs: leave it out and VSift uses its own private folder.
- **A bundle that was changed or damaged** since it was saved. `bundle validate` names that. Restore the bundle from
  where it came from.
- **A session written by a newer VSift and read by an older one.** `0.2.0`, earlier releases and `0.2.1-rc.1` read a
  stored record strictly, and a session whose record has `unplaced_ranges` (words the recogniser wrote that no segment
  holds, [L-160](../planning/known-limits.md#l-160)) is damage to them. They read the newest revision first: if that one
  holds the member, nothing of the session can be read; if only an older revision does, the newest reads normally and the
  older ones fail when asked for by id, in `handoff check --session` and in `bundle validate`. Nothing is wrong with the
  session. Use the newer VSift, or discard it. The same holds for a session with speaker labels opened by a release
  before `0.3.0`: it does not know the stored speaker record, so it refuses the whole session
  ([L-218](../planning/known-limits.md#l-218)).

## Problems installing or starting VSift

If `vsift` starts and prints a message beginning `vsift (npm launcher):`, the launcher in front of the real program
refused to run it and exited with 126 or 127:

| Exit | What happened | What to do |
| ---: | --- | --- |
| 127 | No program for your machine is installed: optional dependencies were left out (`--omit=optional`), the lockfile came from another system, or the machine is not one the release is built for | Reinstall `vsift-cli` with optional dependencies, on Windows 11 x64, macOS 15 on Apple silicon or Linux x64 |
| 126 | The program was found but refused: a different version, a changed file, or it could not start (on Linux, glibc or OpenSSL 3 missing; on Windows, a very long install path) | Reinstall `vsift-cli`. [Install guide, section 10](../operations/install.md#10-what-the-launcher-checks-and-its-exit-codes-126-and-127) |

On Windows, do not start `vsift` through `cmd.exe` with text you did not write (a search taken from a
transcript, for example): the command file npm writes lets `cmd.exe` read the command line a second time. Use
PowerShell or Git Bash ([install guide, section 2](../operations/install.md#2-install-with-a-package-manager)).

## When nothing here helps

1. Run `vsift setup check --json` and `vsift --version`.
2. Look for the same error in [the issues](https://github.com/smormah/vsift/issues).
3. If you report it, remove secrets, personal information, transcripts and sensitive paths first, and use a
   synthetic or rights-safe video if you can ([SUPPORT.md](../../SUPPORT.md)). A suspected security
   problem is not reported in public: [SECURITY.md](../../SECURITY.md).
