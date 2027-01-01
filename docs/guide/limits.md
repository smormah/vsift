# Limits: what VSift cannot do, in plain words

This page lists the limits a user is likely to meet, so you can judge what to trust. Each one links to its
entry in the [known-limits register](../planning/known-limits.md), which is the full record and the
authority. This page describes VSift 0.5.0 as it is, not as it will be.

The short version: **VSift is tested mostly on synthetic videos and a synthetic voice, and on a handful of real public
recordings.** On real speech there is only a rough accuracy figure, from two short stretches of public talks, and none
for real meetings or noisy rooms ([#674](https://github.com/smormah/vsift/issues/674)). So every figure below says what
was measured, on what.

## What VSift can read

- **Containers and codecs.** MP4 and MOV files and Matroska and WebM files; video in H.264, H.265, VP8, VP9, AV1
  or MPEG-4; audio in AAC, MP3, Opus, Vorbis, FLAC or uncompressed PCM. Anything else (AVI, FLV, WMV) is
  refused, not guessed at: re-save it first.
- **Size.** Up to 4 hours and 20 GiB, 32 streams and 16 megapixels per picture. A bigger file is refused.
- **Ten minutes to open a video.** Opening a video copies it into VSift's own folder, and the copy is stopped after
  ten minutes, however far it got. A disk in your computer is nearly always fast enough. A big video on
  a network drive, a memory stick, an SD card or a folder that downloads from the cloud when first read may not be:
  copy it to a disk in your computer first and open that copy
  ([what the message looks like](troubleshooting.md#invalid_source-the-video-or-the-transcript-cannot-be-used)).
  Nothing raises the ten minutes, and trying again starts the copy from the beginning.
- **Per command.** A page of results is 20 by default and 100 at most (`--limit`); a burst of frames is 12 by
  default and 100 at most (`--max-frames`); an audio clip is 30 seconds at most and is a WAV at 16 kHz mono;
  a session keeps at most 512 stored items; one result is at most 1 MiB. Bigger asks fail with
  `RESOURCE_LIMIT`: ask for less.
- **A supplied transcript.** SRT or WebVTT in UTF-8, at most 20,000 cues, 4,096 bytes per cue and 8 MiB.
- **Clock times (from 0.3.0).** A result's real-world time is only as good as its source: the time you gave
  with `--recorded-at`, the recorder's own note, or the file's creation time, which is often the time it was
  converted. A recording that was paused or cut in the middle has clock times that are wrong after the cut:
  `vsift clocks` can show such a gap when a clock is in view, and it changes nothing until you accept it. The
  file's own tags are read only after `vsift setup check` (or any command that looks at the picture or sound)
  has checked the media tools once ([how it works](evidence-and-citations.md#when-it-happened-by-the-clock)).
  `handoff check --session` holds the clock time a citation states, not a time written in a sentence.

## The words: speech recognition

- **Its accuracy is measured mostly on a synthetic voice** ([L-022](../planning/known-limits.md#l-022)). The recogniser is
  whisper.cpp with its `base` model. On clean synthetic speech it got 3 to 4% of the words wrong. On two two-minute
  stretches of real public talks its words differed from the human captions by 14 to 15%, and the larger model's by about
  11% ([the measurement](../decisions/0017-local-asr-through-whisper-cpp.md#the-measurement-hosted-runners-2026-12-03-head-02a55124)).
  Captions are not word for word, so that is a rough guide. Regional accents and people talking over each other have not
  been measured; expect more mistakes there.
- **Noise makes it worse** ([L-020](../planning/known-limits.md#l-020)). With steady office noise added to synthetic
  speech it got 5 to 7% of the words wrong, and on one short, noisy clip in two languages more than half. Real noise
  is not measured. A transcript of a noisy recording can be substantially wrong.
- **Names and numbers are the usual casualties** ([L-021](../planning/known-limits.md#l-021)). In the tests,
  "queued", "invoice 4407" and "E-409" were misheard. Search will not bridge the difference: `4407` does not
  find a mishearing written `407` or `Invoice407`, and `407` finds `4407` only as a part-word hit
  (`inside_number`), which is not the number. Check any number you rely on against the audio clip. Since 0.4.0 you can install a larger speech model,
  which is slower: `vsift setup --include larger-speech-model` (one download of 488 MB, about 800 MiB of memory while it
  transcribes and about three times as long; [L-265](../planning/known-limits.md#l-265)). A transcript made before keeps
  its words: transcribe the whole recording again to hear it all with the larger model
  ([L-274](../planning/known-limits.md#l-274)). A model you registered with `setup configure-model` comes first; since
  0.4.1 `vsift setup check` says which model transcriptions use, and says so when the larger model is installed but
  not in use, with the command that switches ([L-263](../planning/known-limits.md#l-263)).
- **The confidence figure is the recogniser's own** and is not a probability. VSift marks it as uncalibrated.
- **Speech recognition prints nothing until it is finished** ([L-017](../planning/known-limits.md#l-017)), and a long
  recording takes many minutes. Press Ctrl-C to stop; running it again continues.
- **A stretch can be left without a transcript (0.2.1 and later; 0.2.0 fails the whole run instead,
  [#353](https://github.com/smormah/vsift/issues/353)).** When the recogniser's answer for a 30-second stretch cannot be
  placed in that stretch of audio, VSift leaves the stretch out, keeps the rest and says so: the result is
  `partial` and lists the stretch as not transcribed by that run, and it stays listed through every later run, however
  far from it, until a run reads it. A `transcript get` and a `search` over a range that includes the stretch are `partial`
  too and list it, so an empty page there is never a silence. A recording with long pauses can have a few. When you were re-transcribing a recording
  that already had a transcript, the words it had that reach into such a stretch are kept whole (unless the new words
  overlap them); a word said there that no transcript has cannot be found. Transcribing just that stretch again may cover it (the audio is
  then cut at other points), and a transcript file you supply can. If most stretches fail, the command fails
  instead ([troubleshooting](troubleshooting.md#missing_capability-a-tool-or-model-is-missing)). A worker `job run`
  or `job batch` request reports it too since `0.2.2`: its retranscribe step is `partial` and lists the same stretches
  in its `coverage` (in `0.2.1` the step was `complete` either way).
- **A transcript segment can start seconds before its first word ([L-024](../planning/known-limits.md#l-024)).** The
  recogniser often starts the first segment of a 30-second chunk at the chunk's first instant, whatever the audio holds, so
  after a pause, noise or a silent stretch a cited start can come before the words: on real recordings by 1 to 4 seconds
  where it could be compared, and by about 15 seconds after a long silent lead. Such a segment's
  `alignment.provider_start_us` is 0. The words are inside the segment; to place them, listen to the segment's clip
  (`vsift audio`) or read the frames around it. Such a segment also counts as transcribed over the time it claims.
  `0.2.3` says so and changes nothing in the times; word-level times are to be evaluated in R1.
- **Speech can be written in the wrong language, on a recording in two languages and on one in one language spoken with an
  accent ([L-188](../planning/known-limits.md#l-188)).** The recogniser guesses a language for each 30-second chunk. On a talk in
  English with a Turkish accent it took one chunk for Turkish and wrote Turkish words nobody said. **Since
  `0.5.0`** a chunk taken for another language than most of the recording is transcribed again in the recording's when the guess
  was unsure, and is marked `May not be in the language spoken` either way; the answer is then `partial`. Each marked piece names the language it was first taken for.
  If that language really was spoken there, the text may be a translation. Listen to a marked piece (`vsift audio`) before quoting it. A recording that really changes language is marked where it does.
  - **If the whole recording is in one language, say so:** `vsift transcript retranscribe <session> --language en`. It is not an
    option of `vsift <video>` ([L-311](../planning/known-limits.md#l-311)).
  - **What the mark cannot see:** speech in another language that the recogniser turned into a fluent translation
    ([L-312](../planning/known-limits.md#l-312)), and any transcript made by an earlier version. A piece of fewer than ten words is
    never transcribed again ([L-313](../planning/known-limits.md#l-313)), and neither is any
    part of a recording under 80 seconds, unless you name the language.
- **Where two chunks meet, a word or two can still be missing or repeated (0.2.1 and later, [L-155](../planning/known-limits.md#l-155) and [L-156](../planning/known-limits.md#l-156)).** The
  recogniser works on 30-second chunks that overlap by five seconds, and VSift joins them. Before this version it could
  drop the end of a sentence at a join, with no sign (found on two real recordings; it is in `0.2.0` and `0.2.1-rc.1`).
  In `0.2.1`, VSift keeps a piece of speech again whenever leaving it out would leave more than half a
  second of what the chunks heard in no segment, so up to about one word at the end of a copy can still be missing (with no
  sign), and where the two chunks wrote the overlap differently the same words can appear twice. Since `0.2.3` VSift looks
  for a repeat in every pair of overlapping pieces of two neighbouring chunks, and lets one word differ among four or more
  (earlier versions looked at one pair per join and wanted every word equal). It removes a repeated piece only when what else
  is kept covers its time, so a piece that runs on past the one it repeats stays, and its words appear twice; earlier versions
  dropped it, and the stretch it covered then had no segment. VSift judges by time, not by words, so it can still keep a copy
  twice where nothing was lost. **More can be missing where a chunk loops** ([L-201](../planning/known-limits.md#l-201)):
  since `0.2.3` a piece that repeats the piece just before it no longer hides the next chunk's words, and since `0.3.0` nor
  does a piece that loops on its own words (one to four words said eight times or more in a row, most of the piece; this kept
  15 words at one join of a real talk). A loop of another kind still can.
  **The cost of the fix is mostly repeats, not holes; both are in the transcript.** The cause was worked out from the
  times in a report, not from the recogniser's own output of the recordings, and the fix has not been tried on them.
- **Repeated text is flagged, and since 0.4.1 decoded again ([L-276](../planning/known-limits.md#l-276)).** On noisy
  audio the recogniser can write words that were never said, again and again. Since 0.4.1 a 30 s piece of the recording
  where it did is decoded once more (decoding profile `r0-v2`). When the new try has no repeats and no words where the
  repeats were, the repeats' stretch becomes a gap: a read or search over it is `partial` and lists it as not
  transcribed, and the audio there, often crowd noise, may hold real speech, such as a chant, so listen to it if it
  matters. Otherwise the repeats stay, flagged. New words where the repeats were are never kept in their place: on a
  talk they were another language's nonsense, and they would have looked like a complete transcript. A transcript made by an earlier version keeps its
  repeats until you transcribe it again. VSift flags three or more pieces in a row with
  the same words, and a piece that says one to four words eight times or more in a row: a read or search over them is
  `partial` and tells you to listen first. The flag
  misses loops of other shapes: a sentence repeated with another piece between the copies, copies that differ in more than
  one word, or a sentence written just twice. A real chant is flagged too. Bundle search, `handoff` citations and job
  results do not carry the flag; the `.srt` of `vsift <video>` does not mark it (its `.txt` does).
- **Words lost beside the repeats are listed, not brought back ([L-305](../planning/known-limits.md#l-305), [L-310](../planning/known-limits.md#l-310)).**
  When the new try above drops the repeats, it can lose other words of the same 30 s piece too; VSift lists that time as not
  transcribed as well. If you transcribed with `0.4.1-rc.1`, transcribe again: it listed only the repeats' stretch. Invented words
  that do not repeat are kept, so check a lone word or an odd phrase over noise before you quote it.
- **Words the recogniser wrote that VSift could not place are listed, not found (0.2.1 and later, [L-158](../planning/known-limits.md#l-158) and [L-159](../planning/known-limits.md#l-159)).** When
  the recogniser writes words whose times do not fit its audio (an empty or backwards range, or one that runs past the
  chunk), VSift drops them and counts them (`provider_segments_rejected`). If such a segment has a word in it, the revision
  lists the stretch from its start to the next segment's start, or to the end of the chunk's audio when nothing follows it
  there (`local_asr.unplaced_ranges`), as where the words may lie, less what kept words cover, if that is more than half a second.
  Since `0.2.3` that includes a segment with an empty range, one placed after its audio ends and the last of a chunk,
  which earlier releases only counted, so a loss there was not listed; a pause where the recogniser wrote words can now be
  listed too. Only a rejected segment with no letter or digit is just counted.
  From `0.5.0`, each dropped piece's reason and chunk are in `local_asr.rejected_segments`. The last words of a recording
  or of a chunk are still lost, and listed, when the recogniser ran on past the audio further than VSift accepts (more than
  two seconds past a full chunk, one second until story Q19's second change) or wrote an empty range ([L-300](../planning/known-limits.md#l-300)).
- **Where the recogniser stops writing over sound, VSift says so, but it may be a pause (from `0.5.0`, [L-301](../planning/known-limits.md#l-301)).**
  The recogniser can stop writing words partway through a 30-second chunk without saying so. Since story Q19 a stretch of
  more than one second after a chunk's last words, in the part of the recording only that chunk hears, over audio that is
  not silent, is listed as `wordless_ranges`: no words were written over audio that isn't silent; it may be a pause. A
  search does not count it as transcribed, but it does not make the answer `partial`, and the readable output names it on a
  line that begins `No words over sound that may be speech`. Listen to it if it matters. The silence test passes room
  noise and music, so pauses are listed too; and words skipped in the middle of a chunk, or for one second or less, are
  still missed and counted as transcribed.
  The run stays `complete` (it read everything), and `search` lists the stretch as not transcribed: a word said there cannot
  be found. A `transcript get` over the stretch answers `partial` and lists it too: it shows no words there, which is not a silence. Each stretch is an upper bound: the words took only part of it, so `search` can call more time untranscribed than
  was lost. Retranscribing just the stretch may give the same stretch; a transcript file you supply (`ingest --transcript`)
  is the sure remedy. The list is stored in the session, and **`0.2.0` and earlier, and `0.2.1-rc.1`, read a revision that holds it as
  damaged** (`INTEGRITY_FAILURE`). They read the newest revision first: if that one holds it they can read nothing of the
  session; if only an older one does, they read the newest normally and refuse the older ones (by id, in `handoff check --session`
  and in `bundle validate`). Use the newer version, or discard the session.
- **A stretch can be listed as not transcribed that the first run did read** ([L-033](../planning/known-limits.md#l-033)).
  When a re-transcription of a range follows a first run with few or no words (a recording with one spoken stretch, say, or
  one in which the first run heard only silence), the new transcript carries nothing from the first run and no longer
  remembers that it had read the rest of the recording, so a `transcript get` or a `search` of the whole recording lists that
  rest as not transcribed, and the silence the first run found is not listed as silence any more. The stretch is listed
  wrongly and is never reported as silence: the safe error. Transcribing the stretch again, or the whole recording, clears it.
- **Your terms help, and can also put words in** (`--terms`, since `0.5.0`, [L-302](../planning/known-limits.md#l-302) to
  [L-304](../planning/known-limits.md#l-304)). Over noise or silence the recogniser can write one of your terms that nobody
  said; every piece that holds a term or reads like the list is marked, but a mark is not proof either way. A term that is
  never spoken can also turn a nearby ordinary word into one of its words, unmarked, so give only terms you expect to be
  spoken. The hint does not
  reach every part of a 30-second piece of audio, so a term can be spelt right early and wrong later. Other programs on the
  same computer can see the terms while the recogniser runs, so never give a secret.
- **Transcribing with your terms takes about twice as long** ([L-328](../planning/known-limits.md#l-328)). The terms can make
  the recogniser leave out speech, so VSift recognises each 30-second piece without them first and keeps the answer with them
  only when nothing of note is missing. **A few words can still come out differently or be missing**,
  usually up to seven in a row and sometimes more where two pieces meet. To check a passage, transcribe it again without
  `--terms` and compare. In a piece where the check
  fails, your terms do not help. `0.5.0-rc.1` had no such check and could leave out whole sentences: transcribe
  again what you made with it and `--terms`.

## The voices: speaker labels (`0.3.0`)

- **A label is a voice, not a person, and it is provisional** ([L-207](../planning/known-limits.md#l-207)). Two
  similar voices can share one label with nothing in the answer to show it; in the tests, two similar synthetic
  voices were always heard as one. A name appears only when you record it ([speaker labels](speaker-labels.md)).
- **One label per segment, or none.** A segment in which two people speak, or with little speech heard, has no
  confident speaker, and a search by speaker does not find it.
- **Two hours per run** ([L-205](../planning/known-limits.md#l-205)): the tool holds the whole stretch in memory
  (about 2 GB for two hours). Label a longer recording a part at a time; labels of two parts are not linked.
- **Measured on little real speech** ([L-206](../planning/known-limits.md#l-206)): synthetic conversations and one
  real two-person call, whose reference was read from its transcript.

## The pictures: screen changes and frames

- **Small changes are often not listed** ([L-028](../planning/known-limits.md#l-028)). The size of a change VSift
  counts was set on synthetic screens. On a real, heavily compressed screen recording it listed no false change, and
  it saw nearly every new line of text, caption or page. But it saw only about half of the changed words, and few
  cursor moves or single changed characters. Look at the frames themselves when a small edit matters.
- **It looks twice a second** ([L-029](../planning/known-limits.md#l-029)). A change shorter than half a second
  can fall between looks and is not reported, and the coverage lines cannot say so. A burst of frames around a
  moment finds it if you suspect one.
- **Searching what you kept (`vsift bundle search`, new in 0.3.0) reads only the bundles you name**, at most 64 and
  1 GiB a call, and a hit is a lead and not a citation: to cite a moment, open the source with `ingest`. A recording you
  processed with `vsift <video>` leaves no bundle, so it is not found unless you retained it
  ([L-212](../planning/known-limits.md#l-212)).
- **No real motion has been measured** ([L-030](../planning/known-limits.md#l-030)). The practice recordings
  draw no scrolling, cursor movement or loading animation, so how well VSift sees those is unknown.
- **VSift reads text in a picture only when you ask** (`vsift ocr`, new in 0.3.0, with the optional OCR runner, which `vsift setup --include on-screen-text` installs: one download of 18 to 25 MB; on Windows it also needs Microsoft's Visual C++ Redistributable, which most PCs already have). It
  then reads Latin-script text off each candidate's frame and one frame every 10 seconds, and `ocr search` finds it with
  the frame, time and place on the screen, even in a recording with no speech. It reads only those frames, and no other script
  ([L-202](../planning/known-limits.md#l-202)); a text that appears and goes between them is not found. On a real
  recording, a page that scrolled past in about five seconds fell between two of those frames, and about 70 of its words
  were not read, while the coverage said `complete`. `--period-us` reads more frames, and takes longer. What it read
  is the engine's reading: check the frame before you rely on a value. A hit's `read_on` names the frame its
  text was recognised on: another frame than the hit's own when the line looked exactly the same there (OCR runner 0.2.0, from 0.5.0).
  **`vsift ocr --reading quick`** (from 0.5.0) lets a line that looks unchanged keep its earlier text, so a small change can be
  missed ([L-318](../planning/known-limits.md#l-318)). On four real recordings it took 16 to 28% less recognition time and lost
  under 1% of the words on three of them, and about 7% on a talk filmed with a moving camera. Those figures count distinct
  words over a whole recording, so a line that shows out-of-date text for a moment is not counted, and the time is the
  text reader's alone. The result warns when it holds such frames, and
  `vsift ocr --reading complete` reads just those again; a kept bundle cannot be read again. It needs OCR runner 0.2.0. If you added on-screen text with 0.4.1 or earlier, you still have runner 0.1.0, which reads every line and saves nothing: `vsift setup check` tells you, and `vsift setup plan --include ocr`, accepted with `vsift setup install`, updates it. Without `ocr`, VSift gives you the frame and
  you (or an assistant that can open images) read it. A crop at native size helps with small text. **Small numbers can be misread** ([L-018](../planning/known-limits.md#l-018)):
  in a compressed recording, a frame taken while the screen moves can turn a digit into a different one, and
  enlarging the picture does not bring it back. Read numbers from a frame where the screen has settled, and check them
  against a neighbouring frame (`frame neighbours`) or the transcript.
- **`ocr` shares the machine with your other calls.** It reads with 2 threads, so `frame get`, a crop or a clip
  still runs beside it. `--threads 4` can read faster on a computer with 4 or more physical cores, and slower on one
  with 2 cores and 4 hardware threads, which many laptops have: try it on yours. If other calls take the room
  between two batches of frames, the call ends
  early with `stopped` `engine_failed` and keeps what it read, though nothing failed
  ([L-278](../planning/known-limits.md#l-278)). Run `ocr` again: it carries on from the frames it hadn't
  read.
- **Candidates are places to look, not findings.**

## The files `vsift <video>` writes (new in 0.3.0)

- **Settled screens, and frames for at most 180 of them** ([L-234](../planning/known-limits.md#l-234)).
  `<name>-vsift/screen-changes.txt` lists the settled screens: the first frame, each screen once motion settles, and a
  change at least 5 s after the one listed before it, each with its reason; its header says how many changes were
  found in all. With more than 180 listed, the frames are spread evenly over them and the others are listed with
  `no frame (evidence room)`: a 19-minute talk lists 183 settled screens of 589 changes, so 3 have no frame. The cost: a screen shown for less than 5 s after a listed one, a dialog that flashes up 3 s after a click say, is
  not listed unless motion settles on it, and the run closes its session, so the changes it left out are kept
  nowhere. To see every change, keep a session of the video: `vsift ingest <video>`, then
  `vsift candidates <session> --from 0 --to <microseconds>`, with the session id `ingest` gives; the list's header
  writes the exact `--to` in. The changes counted are the ones `candidates` would give you, so a change its
  per-window limit leaves out is not counted either.
- **Screen changes in the first four hours only** ([L-235](../planning/known-limits.md#l-235)). The transcript covers
  the whole video; the list and the finish screen say where the screen changes stop.
- **The ids in the files name a closed session** ([L-236](../planning/known-limits.md#l-236)). They say which run made
  the files, but the run closes its session, so no command can look them up afterwards. The SHA-256 of the video and
  of every frame can be checked by anyone, any time, with any hashing tool.
- **A file held open by another program on Windows is not updated** ([L-237](../planning/known-limits.md#l-237)).
  While the run works, `<name>.txt` and `<name>.srt` are replaced by a fresh snapshot at most every 10 s; an editor
  that locks the file keeps that from happening until it lets go. At the end VSift tries for 30 s, then stops with
  `STORAGE_IO`, and the file keeps its last snapshot. A file that is not writable is reported the same way.
- **`--keep` keeps the transcript and the frames, not the video or on-screen text**
  ([L-244](../planning/known-limits.md#l-244)). `vsift <video>` does not run `ocr`, so `bundle search` finds spoken
  words only in what it keeps, and says so for each recording. Two videos with one name cannot share a keep folder. If
  the recording cannot be kept, your files stand and VSift leaves its session open, with its private copy of the video,
  for about a day unused, and gives you the `session retain` command to run. Until then the transcript's header, which
  says the session was closed, is not true.
- **A hidden `.<name>.<random>.vsift-partial` file** can be left beside the outputs if the computer or the process
  stops hard in the middle of an update. It is VSift's and safe to delete.
- **Stopping and starting again.** Ctrl-C keeps the files, each saying where it stopped (`STOPPED: ...`), and keeps VSift's private
  copy of the video; the same command continues where the run stopped, and writes again a file of that run you
  deleted. A private copy expires after a day unused: after that the same command refuses the files, as for any file
  in the way, and you move them away first. A run that fails after writing the files leaves them saying so (`STOPPED
  WITH AN ERROR: ...`); they will not be finished.
- **A run that is still working is never taken over.** The same command started while the first run of that video
  is still writing its files (from a second terminal, or an assistant that ran it again after a timeout) is refused,
  says another VSift run is writing them, and changes nothing. Wait for the first run to finish, or stop it and run
  the command again to continue it, or write elsewhere with `--output <folder>`.
- **The files take the folder's ordinary permissions**, because you write them to share. Beside the video they are as
  exposed as the video itself; `--output <folder>` writes them elsewhere.

## Where and how it was tested

- **Windows 11, macOS 15 on Apple silicon, Ubuntu 24.04 on x64.** VSift is built for these. The
  published packages were installed and run on hosted test machines of each, which are not clean machines, and no person
  has used it on a Mac
  ([L-035](../planning/known-limits.md#l-035), the [support matrix](../planning/support-and-resource-profiles.md)).
  Another Linux may work; nobody has tried. Windows on Arm, Intel Macs and Windows 10 are refused with a clear message.
- **VSift can install its tools for you on three systems:** Ubuntu 24.04 on x64 and, since 0.3.0, Windows on x64 and macOS
  on Apple silicon. Everywhere else you install FFmpeg, FFprobe and whisper.cpp yourself. Only on Ubuntu has an install
  been tested against a power cut ([L-037](../planning/known-limits.md#l-037), [L-215](../planning/known-limits.md#l-215)).
  Tools you install yourself, such as Homebrew's builds on macOS, are not reviewed by VSift
  ([L-114](../planning/known-limits.md#l-114)).
- **The programs are not signed** ([L-098](../planning/known-limits.md#l-098)). Windows SmartScreen or Smart App
  Control and macOS Gatekeeper may warn about or stop a downloaded file; nobody has yet seen them react to a
  VSift file. [Install guide, section 4](../operations/install.md#4-windows-and-macos-smartscreen-gatekeeper-and-what-to-check-instead).
- **Going back to an older VSift does not work reliably:** it may refuse a session a newer one wrote, so finish or
  close your sessions first ([L-044](../planning/known-limits.md#l-044)).

## Safety and your data

- **FFmpeg, FFprobe and whisper.cpp are not sandboxed on a desktop** ([L-004](../planning/known-limits.md#l-004)).
  VSift starts them without a shell and limits their time and output (and, for FFmpeg, each memory allocation), but
  a flaw in one of them, triggered by a crafted video, would run with your rights. Open videos you would be willing to open in any player.
- **The FFmpeg that VSift installs lacks some security fixes** that FFmpeg has made only in its development version so
  far, so open only videos from sources you trust ([L-329](../planning/known-limits.md#l-329)).
- **yt-dlp and Deno, the two tools for web page videos, contain parts with published security faults** that their
  newest releases don't fix yet, so open only links you trust ([what that means, and what to do](online-videos.md#security)).
- **Nothing is uploaded by VSift.** An assistant that reads its output may send what it reads to its own service;
  that is up to the assistant and how you set it up. **There is one exception before `0.5.0`, on Linux and
  macOS, if you added on-screen text:** when VSift reads text on screen, a library inside the reader queues usage data to be
  sent to Microsoft. In our test on Linux it held the reader's full path, which normally includes your account name, a hash of
  a random device id, and details of the system and processor, but nothing from the picture or its text. On macOS
  the library makes the same files, but we did not find that path in them. We have not seen anything being sent. `vsift setup remove ocr_runner` stops it;
  setting the library's own variable yourself does not, because VSift starts the reader with an empty environment
  ([L-325](../planning/known-limits.md#l-325)).
- **Text in a video can try to give orders to an assistant** ([L-007](../planning/known-limits.md#l-007)). VSift
  labels it untrusted and an assistant using the skill refuses to act on it, but no tool can make every model immune.
- **One local copy.** Sessions and bundles live on your disk. If the disk or the machine is lost, so is the evidence
  ([L-057](../planning/known-limits.md#l-057)); a bundle copied elsewhere survives. Cleanup deletes files the ordinary
  way, not securely.
- **Durability across a power cut** is shown only on Ubuntu 24.04 with a local ext4 disk
  ([L-008](../planning/known-limits.md#l-008)), and only as far as the disk honours its flushes
  ([L-056](../planning/known-limits.md#l-056)). Elsewhere a crash of VSift itself is survived; a power cut during a
  write may not be.

## AI assistants

- **Two assistants have been tried**, Claude Code and Codex, each with two models, on synthetic videos, with the skill
  (Codex last on 0.2.2-rc.1). On the first candidate of 0.5.0, Claude Code passed all
  [17 counted runs with the skill](../planning/p14-agent-trials/batch-2-0.5.0-rc.1/SUMMARY.md) and all
  [five over `vsift mcp`](../planning/p14-agent-trials/mcp-0.5.0-rc.1/SUMMARY.md). The trial without the skill was stopped after 3 of its 13 runs, because an assistant tried
  to save a file outside its folder; its own client refused, so nothing was written
  ([#787](https://github.com/smormah/vsift/issues/787)). The one run with Codex over `vsift mcp`, on
  the 0.4.0 candidate, did not pass ([the record](../planning/p14-agent-trials/mcp-0.4.0-rc.2/SUMMARY.md)).
  Other assistants and models are untested; two models were tried and fell short of the bar
  ([L-082](../planning/known-limits.md#l-082), [L-084](../planning/known-limits.md#l-084)).
  Codex's own Windows sandbox cannot run VSift ([L-076](../planning/known-limits.md#l-076)).
  [The skill guide](../agents/skill.md#models-and-clients-trialled) has the figures, and later results go into the
  [release record](../planning/release-0.5.0.md).
- **A report can still be wrong.** The trial reports were right most of the time, not always; the cited evidence is
  what lets you check. One known slip: stating the content of a blurred region as seen in the pixels when only the
  narration said it ([L-095](../planning/known-limits.md#l-095)).
- **The words in a transcript keep hidden characters in `text`.** Quote `display_text`, which shows them as
  `<U+XXXX>` ([L-083](../planning/known-limits.md#l-083)).

## Behaviour that may change

- **The readable text VSift prints without `--json` may change in any release.** Programs should read `--json`,
  whose shape is versioned and only ever grows ([CLI contract](../contracts/cli-v1.md)).
- **The library behind the command line is not a published interface yet**
  ([L-043](../planning/known-limits.md#l-043)).
