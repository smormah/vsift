# Who said what: speaker labels

From `0.3.0`, VSift can label a transcript's segments by voice: `S1`, `S2` and so on. You can then read who said
each part, search one person's words, and record the names you know. This page says how, and what a label can and
cannot tell you.

## Label the voices

Speaker labels need the speaker-diarization tool and its two models. On Ubuntu 24.04 x64, Windows x64 and macOS on
Apple silicon, VSift installs them when you ask (`vsift setup --include speaker-labels`; about 67 to 75 MB in three
downloads, nothing else needs them). The tool is sherpa-onnx's (Apache-2.0, with ONNX Runtime, MIT); the models are
the pyannote segmentation 3.0 model (Copyright (c) 2022 CNRS, MIT licence; ONNX export by the sherpa-onnx project)
and NVIDIA's NeMo TitaNet small speaker-embedding model (Copyright NVIDIA Corporation; Apache License 2.0, and
attributed here as the Creative Commons Attribution 4.0 licence of NVIDIA's TitaNet model card requires). You can also
give their paths each time:

```console
vsift transcript speakers <session> --json
vsift transcript speakers <session> --speakers 2 --json
vsift transcript speakers <session> --diarizer <tool> --segmentation-model <model.onnx> --embedding-model <titanet.onnx> --json
```

Give `--speakers` when you know how many people speak; it is passed on as given. Without it, the tool decides.
If the tool keeps fewer voices apart than you gave, the answer says so (`count_shortfall`: found 2 of the 3
requested) because two people may then share a label. Run it again without `--speakers`: on one of the recordings
tested, that kept apart two voices a given count had merged.
On the hosted test machine it took about a twelfth of the recording's length: around five minutes for an hour; a slower computer takes longer. One run hears at
most two hours; for a longer recording, label a part at a time with `--from` and `--to` (in microseconds). Labels
of two parts are not linked: `S1` in one part need not be `S1` in the other.

Transcripts and search work without the tool: if it is missing, only `transcript speakers` fails, with
`MISSING_CAPABILITY` and what to install. The same code with a `Fix:` line that begins **Nothing is missing**
means the tool is there and ran, but its answer broke its own rules; see
[Troubleshooting](troubleshooting.md#missing_capability-a-tool-or-model-is-missing). (In `0.3.0` a recording whose
speech ran to the end of the range failed this way with no `Fix:` line; `0.4.0` labels it.)

A stretch of the recording in which no audio can be decoded is heard as silence, and the run goes on: the segments
there, if any, get no label, and the answer counts them as unlabelled. Any other failure to decode the audio fails
the whole run, and nothing is committed. Transcription follows the same rule: such a stretch is a gap in the
transcript, and any other decode failure fails the transcription.

Label a transcript once it is finished. While a transcription is still running (`job start` in the background,
or `vsift <video>`), `transcript speakers` answers `BUSY` and names the job: follow it with `job status` and run
`transcript speakers` again when it has ended. A transcription you cancelled keeps what it had written, and those
segments can be labelled; the answer then says the labels cover only them. `vsift <video>` never labels speakers
by itself.

## Read and search by speaker

Once a transcript has labels, `transcript get` and `search` show them on every segment (`speaker_label`) and list
them once (`speakers`). To read one person's words only:

```console
vsift search <session> --query "invoice" --speaker S2 --json
```

## Record a name

A label says "the same voice", never who the person is. If you know who `S2` is, say so:

```console
vsift transcript name-speaker <session> --label S2 --name "Alice Example" --json
vsift transcript name-speaker <session> --label S2 --clear --json
```

The name is shown as your statement: `Alice Example (S2, named by the user)`. Search accepts it too
(`--speaker "Alice Example"`). VSift never guesses a name from a voice or from a name on the screen, and an agent
using the VSift skill records a name only when you give it.

An assistant connected through MCP ([`mcp.md`](../agents/mcp.md)) has the same two steps as the tools `speakers`
and `name_speaker`, under the same rule for names. One `speakers` call there labels at most an hour, and labelling
again replaces the earlier labels and their names ([L-275](../planning/known-limits.md#l-275)).

## What to trust

- **Labels are provisional.** Two people with similar voices can end up under one label, and nothing in the answer
  shows that it happened ([L-207](../planning/known-limits.md#l-207)). If a label seems to answer itself, check it:
  listen to the segment's clip (`vsift audio`).
- **The precision is a segment.** Each segment gets one label, or none. A segment in which two people speak has
  **no confident speaker**; so does one where the tool heard little speech. The answer lists those segments.
- **The evidence is thin so far** ([L-206](../planning/known-limits.md#l-206)): synthetic conversations and a few
  real recordings. On two NASA recordings, a two-person call and a three-person interview, about 2 segments in 100
  got the wrong label.
- **Nothing about a voice is kept.** The tool works out what each voice sounds like in its own memory and forgets
  it when it ends. VSift keeps only the labels, their times and the names you recorded, in the session, which is
  removed when it expires unless you keep it.
- **Older versions cannot open it.** A release before `0.3.0` reads a session with speaker labels as damaged
  (`INTEGRITY_FAILURE`) and refuses all of it ([L-218](../planning/known-limits.md#l-218)).
