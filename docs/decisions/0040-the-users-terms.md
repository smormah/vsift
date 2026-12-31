# ADR 0040: The user's terms: `--terms`, a speech prompt that is recorded and flagged

- Status: **Accepted, 2026-12-16, by the planner**, with D1 to D4 as recommended and three additions
  (sections 3 and 12; [Outcome](#outcome-the-planners-ruling-of-2026-12-16)). Story Q20 (lane 4) of the
  matching release. Until the implementation pull request lands, what this record describes is a plan, not
  a feature.
- Date: 2026-12-16
- Refines [ADR 0017](0017-local-asr-through-whisper-cpp.md) section 2 (the closed argument list gains one
  argument, only when the person asks for it) and its decoding-profile notes of 2026-12-05;
  [ADR 0018](0018-visual-candidate-index-and-transcript-search.md) and
  [ADR 0035](0035-search-across-kept-sessions.md) (a search hit can carry a flag);
  [ADR 0037](0037-vsift-video-the-action.md) section 4 (the files beside the video record the terms);
  [ADR 0039](0039-a-thin-mcp-server.md) section 3 (`start_transcription` gains one optional argument).
- Tracking: story Q20. Register entries L-302 to L-304 (section 11) and L-328.
- **Amended 2026-12-30** ([the note at the end](#2026-12-30-note-the-answer-without-the-terms-is-the-base-l-328)): each chunk is
  recognised without the terms first, and the prompted answer may only improve on it. Sections 1, 3, 4 and 12 are
  changed where they say so.

## Context

A recording full of names and technical words is where speech recognition fails most visibly: the
maintainer's own comparison on `0.4.0` (15 Dec 2026) found a two-word product name heard as an
unrelated phrase, and technical words misheard ("sequel" for SQL). Most transcription tools let the
person give a vocabulary hint; VSift had none.

Whisper can be given a *prompt*: text it treats as what came just before the audio. A prompt of the
person's terms makes those spellings likelier. The same prompt can make the recogniser write a term
nobody said, which for evidence is worse than missing it: a search for the term then lands on a moment
where it was never spoken.

**The measurement (16 Dec 2026, hosted Ubuntu, about 306 job-minutes; runs G 49644262397, E2
49637993298, E1 49645150544, F 49662823413; throwaway branch `q20/terms-experiment`, never merged).**

- **Recall.** With the true terms as the prompt (V1), `small` heard made-up product names built to
  collide with common phrases in 74 of 87 cases across clean, 10 dB and 5 dB speech, where the control
  heard none; `base` heard 53 of 87. On public real media, RM07's captioned stretch went from 3 to 4 of 5
  rare-name occurrences. On the noisy set, recall went up at every level (`small`: 172 to 186 of 196).
- **Invention.** With wrong terms as the prompt (V3, the decoys), `small` wrote **32 decoy terms into
  noise with no speech in it** (8 segments, all made mostly of prompt words), and none on RM06's real
  pauses. Without a prompt the same model already writes about 75 noise-made words into those clips; the
  prompt turns them into the person's terms. On speech, V3 left at most one prompt word per item beyond
  the script (an upper bound: the control's count of that word was not measured). `base` invented nothing
  over noise.
- **Pace.** The prompt costs no measurable time.
- **Context carried across chunks** (another candidate) gave no gain that survived moving the chunk
  seams, and made one item clearly worse; it is not built. **One language per run** is story Q23's.

**The planner's ruling (16 Dec 2026)**: build the prompt opt-in, recorded in the revision and the
output, with a typed refusal past the prompt's bound; flag, never remove, every segment that holds a
prompted term or is made mostly of prompt words; and carry the flag into search hits themselves (CLI
JSON, text and MCP), because the harm is a search landing on a moment where nobody said the term. The
ship test's second condition is restated as **no unflagged invented word** on the corpus, the noisy set
and silent or paused stretches, at `small` and `base`. Flagging near-matches of the person's terms with
the text unchanged (a separate reading rule) comes later behind the same option.

## Decision

### 1. The option

- **`--terms <LIST>`** on `vsift <video>` (and `vsift watch <video>`), `job start` and
  `transcript retranscribe`; a `terms` field (an array of strings) in a `job run`/`job batch` request
  (`schemas/v1/job-request.schema.json`); and an optional `terms` argument (an array of strings) on the
  MCP tool `start_transcription`. Nothing else transcribes.
- `LIST` is the terms separated by commas: `--terms "Lexeme Forms, Wikidata, SQL"`. The option is given
  at most once.
- **Opt-in only.** Without `--terms` every argument list, key, record and output is byte-identical to
  today's (section 4 says how).

### 2. The terms as a value, and the bound

A domain value `PromptTerms` (in `vsift-domain`) is the only way terms reach the recogniser:

- Each term is trimmed; empty pieces are dropped. A term is 1 to 64 bytes of UTF-8, holds at least one
  letter or digit, and holds no control character and no comma.
- Duplicates are dropped, compared after the T-04 normalisation (case and spacing), keeping the first;
  the person's order is kept.
- At most **32 terms**, and the prompt (the terms joined by a comma and a space) is at most **200 bytes**.
- **Why 200 bytes is a proof, not a guess.** whisper.cpp v1.9.5 keeps the last
  `n_text_ctx / 2 - 1` = 223 tokens of a prompt (`src/whisper.cpp`, `max_prompt_ctx`), cutting the
  start silently. Its tokenizer (`tokenize`, the same file) splits the text into words and takes the
  longest vocabulary entry at each position; every single byte is a vocabulary entry, so a prompt never
  has more tokens than bytes. 200 bytes therefore always fits whole, with room to spare, without loading
  the model to count.
- A list past a bound, or an invalid term, is refused before anything runs: **`INVALID_ARGUMENT`**
  (exit 2, not retryable), from a typed `PromptTermsError` whose remediation names the bound broken and
  the counts (terms, bytes), **never the terms themselves**.

### 3. Decoding

- *(Changed by the note of 2026-12-30: the prompt goes on one more decoding of its own, after the two below, which
  carry none.)*
- The prompt reaches `whisper-cli` as **`--prompt <text>`**, one argument of the closed list, on the
  first decoding of every chunk and on the second decoding of a chunk the loop rule retries
  (decoding profile `r0-v2`), exactly as measured. `--carry-initial-prompt` is not used (not measured).
- The flag was checked in the source of v1.9.5 (`examples/cli/cli.cpp` parses `--prompt` into
  `wparams.initial_prompt`); the module's flag notes record it beside `-et`.
- **A term that starts with `-`** (for example "-dev") is safe: `cli.cpp` reads the value of `--prompt`
  with `ARGV_NEXT`, which takes the next argument whatever it starts with and skips it, so the value is
  never read as a flag (planner's addition 2; a test pins the argument list for it).
- whisper.cpp drops all prompt history in a pass at temperature 0.5 or above, and in a later pass that starts
  in a chunk's last 5 s (`src/whisper.cpp`). Recall is therefore uneven inside a chunk; this is a known
  limit (section 11), not something VSift works around.
- **The prompt shares its window with the text already decoded** (planner's addition 1, checked in
  `src/whisper.cpp` v1.9.5). The prompt goes into the rolling context; after each pass the context becomes
  the previous context followed by that pass's text, and the next pass takes its last 223 tokens. The
  first pass of every chunk sees the whole prompt. A later pass inside the same 30 s chunk (when the first
  stops early) sees the prompt's start pushed out as soon as the prompt and the text decoded so far
  exceed 223 tokens, and none of it once the text alone does. This is the same rolling-context behaviour
  the measurement used; it is part of register entry L-303.
- The prompt is set when the engine builds the whisper.cpp recogniser. The `SpeechRecognizer` port does
  not change *(it gains one method since the note of 2026-12-30)*. A host-supplied recogniser (the embeddable engine) has no prompt path: `--terms` with one is
  refused with a typed error (`INVALID_ARGUMENT`, remediation: the host's recogniser takes no terms).

### 4. Identity: a prompted run never reuses an unprompted one

The decoding profile stays `r0-v2`: it names the fixed argument list. The terms are recorded beside it,
and every key that decides reuse includes them **only when present**, so an unprompted run's keys,
job ids and records stay byte-identical to today's:

- the recognition key (`vsift.recognition.v1`), the seed key and the operation key (so the job id),
  through a `terms_digest` appended when terms are given: the SHA-256 of the prompt exactly as
  whisper.cpp receives it, that is the terms trimmed, a term whose normalised words repeat an earlier
  one's dropped, case and the person's order kept, joined by `, `;
- the request digests of `transcript retranscribe` and of `job start` (the same `--operation-id` with
  other terms is `IDEMPOTENCY_CONFLICT`);
- the revision id (`vsift.transcript-revision.local-asr.v1`);
- the stored job request, so a resume rebuilds the same prompt.

The local-ASR verification fingerprint does **not** include the terms: the fixture preflight checks the
engine and model, not a person's words, and would otherwise run again for every new list.

### 5. The record and the output

- **The run records its terms.** `AsrRun` gains an optional `PromptTerms`; the stored revision record
  gains an optional `prompt_terms` (absent when none). A carried segment keeps its own run's terms
  (`segment_provenance`), so a splice of a prompted and an unprompted run flags each part by its own run.
- **Public JSON** (additive): `local_asr` run data gains `prompt_terms` (the normalised list; absent
  when none), so every result that presents the revision shows it (`transcript get`, `search`,
  `session` status). The text views and `vsift <video>`'s transcript file name only the number of terms
  ("Terms prompt: 3 of your terms ..."), as the text views already do for a query, the person's own
  text; the list is in `--json`. *(Implementation note, 2026-12-16: the draft had the text views list
  the terms and `vsift <video>`'s JSON file show them; that file names the revision id only, and the
  text views print the count, so the terms appear in one place.)*
- **Where the terms are never echoed:** job status, progress and stream events, errors, warnings and
  logs. They say "a terms prompt of N terms" at most. The terms are the person's data, kept in the
  session like the transcript.

### 6. The flags (computed when read, never stored)

Like the repetition flag (ADR 0017, note of 2026-12-05), the flags are a reading rule over a segment and
its run's terms: they change no text, remove nothing, and are never stored.

- **`holds_prompted_term`**: the segment's words contain one of its run's terms, by the T-04 matching
  rule (normalised words; a term matches a run of words with spaces removed, so "watch list" matches
  "watchlist").
- **`prompt_echo`**: the segment has at least 2 words, and at least 80% of them are words of its run's
  terms. In the measurement this rule marked every one of the 32 invented decoy terms.
- A segment carries `prompt_flags`, an array of the two names that apply, absent when none apply (and
  always absent in an unprompted run). The text views mark the segment ("from the terms prompt?").
- A response holding a flagged segment carries a warning `PROMPTED_TERMS_IN_RESULT`, fixed text, never
  the terms. Unlike the repetition flag it does **not** turn the response `partial`: the transcript is
  complete, and the flag tells the reader how to weigh a segment.

### 7. Search hits carry the flag

The planner's condition: **a hit inside a flagged segment says so in the hit itself.**

- `search` JSON: each hit's item gains `prompt_flags` (as in section 6), beside the existing per-item
  `repetition_suspected`. The brief view keeps it.
- `search` text: the hit's line ends with "(may come from the terms prompt)".
- MCP `search` returns the CLI's envelope byte for byte (ADR 0039 section 4), so it carries the flag
  with no MCP code change.
- **Search across kept bundles** (ADR 0035): its hits carry the same `prompt_flags`, read from the kept
  record's run. (The repetition flag is not carried there; the terms flag is, because the harm is
  exactly a search landing on an unsaid term.) *Decision for the planner, D2.*
- `vsift <video>`'s files beside the video: the transcript text marks flagged segments as it marks
  suspected repetition, and its header names the terms prompt.

### 8. MCP and the trial freezes

- `start_transcription` gains an optional `terms` argument (an array of strings), an additive change
  under ADR 0039 section 9. `schemas/mcp-v1/tools.json` changes, so the MCP catalogue's digest changes:
  the pull request renews the MCP freeze for the next candidate, as Q18's does, and merges only after the
  current candidate's counted trials.
- **The skill is not changed** until the next candidate's skill batch (ruling 3). `skill_contract`'s
  checks still pass: the skill names no `--terms`.

### 9. Security and privacy

- The terms are untrusted input. They reach whisper.cpp only as one argument of an explicit argument
  list, never through a shell; the bound and the character rules apply before.
- A process's arguments are visible to other processes of the same machine for as long as `whisper-cli`
  runs. whisper.cpp v1.9.5 has no prompt-file option. So the terms are visible there; the guide says not
  to put secrets in them (section 11).
- The terms are never logged, never put in an error or a warning, and never sent anywhere.

### 10. What is not in this record

- Flagging near-matches of the person's terms with the text unchanged (the second reading rule): a
  later story behind the same `--terms`, after part-word search (Q18) lands.
- Words made from noise without any prompt: story Q25. Until it lands, the prompt can turn those words
  into the person's terms; they are flagged by section 6 (section 11).
  *(Note, 2026-12-22, at the rebase: Q25 landed as #741. It lists the words lost beside a dropped loop
  and tried whisper.cpp's no-speech guard without taking it, so words made from noise remain
  ([L-305](../planning/known-limits.md#l-305)), and this point stands as written.)*
- Terms taken from on-screen text: not done (it would let screen text steer what the transcript says).
- A prompt for other recognisers or other engines.

### 11. Register entries (L-302 to L-304, numbers from the coordinator)

1. **L-302: prompt-induced words.** A terms prompt can make the recogniser write a term nobody said, most of
   all over noise with no speech (measured: 32 decoy terms on noise-only clips with `small`, none on real
   pauses). Every such segment found so far is flagged (`prompt_echo` or `holds_prompted_term`), but a
   flag is not proof either way. Q25 addresses the noise substrate. A term never spoken can also turn a
   nearby ordinary word into one of its words, unflagged (section 12's note).
2. **L-303: the prompt is dropped in a fallback pass at temperature 0.5 or above and in a later pass starting in a
   chunk's last 5 s, and in a later pass it can be pushed out of the 223-token window by the text already
   decoded.** Recall of the terms is uneven inside a chunk.
3. **L-304: the terms are visible in the process list** while `whisper-cli` runs.

### 12. Tests (the implementation pull request)

- Domain: `PromptTerms` parsing, normalisation, duplicates and every bound (32 terms, 64 and 200
  bytes, control characters, commas, a term with no letter or digit); the two flag rules, including a
  spliced revision with prompted and unprompted runs.
- Application: every key and digest unchanged without terms (pinned against today's values), and
  different with terms; a resume rebuilds the prompt; `IDEMPOTENCY_CONFLICT` for the same operation id
  with other terms.
- Infrastructure: the argument list unchanged without terms (pinned); with terms, `--prompt` once, as
  one argument, on both decodings; the stored record round-trips `prompt_terms` and stays byte-identical
  without it.
- Contract tests and strict schemas for every new field and the warning; `INVALID_ARGUMENT` examples
  for the refusals (never echoing a term); the MCP catalogue test; help and guide reference.
- **Evidence before merge, hosted (to dispatch through the coordinator, about 90 job-minutes, Ubuntu
  only):** the product build with decoy `--terms` and with true terms on the corpus, the noisy set and
  their noise-only clips at `small` and `base`, scoring "invented words outside a flagged segment"
  against the control. The restated ship test passes only with **zero**.
- **The gain must survive, not only the guard** (planner's addition 3): the same run with the true terms
  gives S1's recall at `small`, to be close to the experiment's V1 (74 of 87). If it falls well short,
  the planner sees it before the merge.

*(Implementation note, 2026-12-16: **the ship test failed as written and was restated.** The evidence
run (P14 run 49714201683, throwaway branch `q20/terms-evidence` at `d2534c35`, 81 job-minutes, Ubuntu)
found **8 words** invented outside a flagged segment: 4 with `small` (ES03 of the noisy set at all four
levels) and 4 with `base` (N05 of S1 at 10 dB, F05 of the corpus, EN01 of the noisy set clean and at
20 dB), each with the decoys only. Each row has one more substitution than its unprompted control and
no insertion, so these are prompt-induced. That the new word is the prompt's own word is checked where
the control had no error (N05 at 10 dB, ES03 at 5 dB) and inferred elsewhere: the run kept counts,
never words. None is a whole term, which would have flagged its segment (`holds_prompted_term`); every
decoy had two words, the second an ordinary one. The planner restated the test as **no whole term
outside a flagged segment**, and it passes: 0 in 578 prompted rows, and all 32 decoy terms the prompt
invented over noise-only clips with `small` lie in flagged segments. The gain survives: S1 at `small`
finds 74 of 87 terms, as in the experiment (`base` 53); the noisy set at `small` 186 of 196 against
172 unprompted. The residue is [L-302](../planning/known-limits.md#l-302)'s, and `--terms`' help and
the guide say to give only terms expected to be spoken. Flagging any segment that holds any word of a
term was rejected: it would mark every segment with "pay" or "mail" in it.)*

## Decisions for the planner

- **D1.** The bound: 32 terms, 64 bytes a term, 200 bytes in all (recommended), or tighter.
- **D2.** Search across kept bundles carries `prompt_flags` (recommended), or a register entry instead.
- **D3.** Order of work. This change touches files that lanes Q18 (search: `vsift-domain/src/search*`,
  `crates/vsift/src/search.rs`, the search schemas, `schemas/mcp-v1/tools.json`) and Q19 (the
  transcript record and domain transcript, `vsift-contract/src/transcript.rs`, the revision schemas) are
  changing. Recommended: build now on `main`, keep the search and record edits small and additive, and
  rebase onto Q18 and Q19 when they merge, merging after both. The alternative is to wait for both to
  merge before writing those parts.
- **D4.** Warning name `PROMPTED_TERMS_IN_RESULT`, and the response stays complete (not `partial`)
  (recommended).

## Outcome: the planner's ruling of 2026-12-16

Accepted, with:

- **D1:** 32 terms, 64 bytes a term, 200 bytes in all.
- **D2:** search across kept bundles carries `prompt_flags`, in this pull request.
- **D3:** built on `main` with small additive edits, rebased onto Q18 and Q19, merged after both; the
  pull request renews the MCP freeze.
- **D4:** the warning `PROMPTED_TERMS_IN_RESULT`; the response stays complete.
- Flagging near-matches: later, behind the same option.
- Three additions: the prompt and the text already decoded share the window (section 3, L-303); a term
  starting with `-` (section 3, pinned by a test); and the evidence run shows the recall gain survives
  (section 12).

## Consequences

- A person who knows the names in a recording can get them spelt right, and every place the prompt
  could have put a word is marked where they read and where they search.
- An unprompted run is untouched: no key, record or output changes.
- The MCP catalogue changes once, additively; the skill does not change yet.
- The person can still be misled by a flagged segment that reads as speech; the flag and the register
  entry say how to weigh it.

## Alternatives

- **No prompt; flag near-matches only.** No invention risk, but the text stays wrong and a search still
  needs the near-match. Kept as the later second rule behind the same option.
- **Remove segments made of prompt words** (what some tools do over the first 90 s). Rejected: VSift
  flags and never removes (ADR 0017's 2026-12-05 note).
- **A new decoding profile for a prompted run.** Rejected: the profile names a fixed argument list; the
  terms are the person's input and are recorded on their own.
- **Carrying the previous chunk's text as the prompt.** Measured and rejected (Context).
- **`--carry-initial-prompt`.** Not measured; it would keep the terms in every pass of a chunk, which
  could raise both recall and echo.

## 2026-12-30 note: the answer without the terms is the base (L-328)

Status: ruled by the planner on 2026-12-30; the maintainer approved the change the same day.

**What was wrong.** In `0.5.0-rc.1` a run with `--terms` could leave out speech that the same run without them wrote, and
still answer `complete`. On the public recording RM07 with four terms, the `small` model wrote 1,608 words against 1,771 without
the terms, in two identical runs; two stretches of about 21 s each lost 68 words. `base` wrote 1,658 against 1,763, and one
chunk's whole answer was "Lexeme Forms, Lexeme Forms,". Nearly every loss began at the start of a 30-second chunk. Each
chunk is a `whisper-cli` run of its own that starts with the prompt, so **we infer that the prompt makes the recogniser skip a
chunk's first words; we have not proved it.** No rule saw the loss, because the segment after it claims the lost
time.

**What changes.** For each chunk of a run with terms:

1. The chunk is recognised **without the prompt**, through the whole path a run without terms takes: the second decoding after a
   suspected loop, the language check and every rule. What that keeps is the **base**.
2. It is recognised once more **with the prompt**, by the first decoding's arguments plus `--prompt`, in the base's language.
3. The prompted answer takes the base's place, whole, only if the output rules accept it, neither answer holds a suspected loop,
   both are in the same language, it lost none of the base's words, and it claims no new time at a seam, both by the rules below. **Otherwise the base stands,
   whole.** The two are never mixed.

A prompted decoding that fails or is refused leaves the base and does not fail the run; a cancellation still ends it. A chunk
decoded again in the run's language ([ADR 0017](0017-local-asr-through-whisper-cpp.md), note of 2026-12-22) follows the same rule. A base with too few
words for an anchor, with a suspected loop or with a recorded gap is not prompted at all: the prompt could only put invented words there, or
hide what the reader is told.

**The rule for lost words** (`vsift_domain::ValidatedChunk::prompted_in_place_of`). Words are compared, not times, because the times
of a prompted answer cover the loss. Three or more consecutive words that both answers have are an anchor. The prompted answer
passes when some choice of anchors, in the same order in both, leaves **at most 7 of the base's words** in a row without
an anchor: before the first, between two, or after the last. **Without a single anchor the base stands**, however short it is:
short, quiet chunks are where a prompt is likeliest to bring words nobody said. A script written without spaces is compared
letter by letter, and three letters weigh as much as a word: an anchor needs 9 letters, and at most 21 may be missing. What the prompted answer has between two anchors does not matter, so a sentence put in the place of another is
a loss too. Answers of more than 1,024 words are not compared, and the base stands.

**The rule for new time at a seam** (the same function). Consecutive chunks overlap by 5 s, and the merge there goes by time: the
chunk whose half of the overlap holds a segment's middle decides, and another chunk's copy is dropped if that chunk has any segment
at that time, whatever its words. A prompted answer that writes the same words in fewer, longer segments can claim time in which its
base wrote nothing. The merge would then drop words that only the neighbour has, although neither chunk lacks one; a test
with made-up chunks showed all ten words of a segment go. So inside an overlap a prompted answer may claim at most 0.5 s in a row
that its base does not (`SEAM_COVERAGE_TOLERANCE_MICROS`, the merge's own tolerance). Every edge of a chunk that is not the start or the end
of the recording counts, also at the edge of a run over a part: a later run over the whole recording can take that chunk's stored
answer, and the part is put into a transcript that has text there.

**What it costs.** A run with terms takes about twice as long to recognise. It is not optional and not limited to some chunks: nobody
could say beforehand where speech goes missing. The deadline is per decoding, as before; there is none for the whole run. The
estimate of the time left is measured on finished chunks, so it includes the second decoding by itself.

**What stays the same.**

- A run without terms: the same arguments, the same number of decodings, the same keys, ids, records and output.
- The decoding profile stays `r0-v3`: the lists it names are still the ones a run without terms uses.
- `MERGE_RULES_VERSION` stays 6. It names how stored answers become a transcript, and the same stored answers still merge the same
  way. Which answer is stored is decided before.
- The flags of section 6. They are read from the run's terms, whichever answer a chunk kept, so a marked segment may come from the
  answer without the prompt.
- No new warning, field or code. The result does not say which chunks kept the base.

**What changes underneath.**

- The `SpeechRecognizer` port gains `recognize_prompted`, with a default that has no such answer. Its other methods never
  use the terms. A host's own recogniser with `--terms` is still refused.
- The recognition key and the seed key name the terms as `terms-over-unprompted=` instead of `terms=`, so no run takes a chunk that the
  prompt alone had answered. The request digests and the revision id keep `terms=`: they name what was asked for. A new
  run always gets a new revision number, so an older transcript cannot pass for a new one.
- A checkpoint stores the raw output of the answer that was kept. A resume never decodes a finished chunk again, and starts an
  unfinished one from the base.

**Evidence** (hosted Linux x64 runs of 2026-12-30, on throwaway branches that are never merged; the log holds counts and times, no text).
The rule grew in three steps: the words alone (head `799f31cc`), the demand for an anchor (`c2a1a86a`), and the rule for seams
(worked out in the same run from the same answers, `7d29b4c7` and `379b243d`). Each later step can only put the answer without the
terms in place of a prompted one. The seam rule cannot change a clip of a single chunk, which all clips of the first six rows are.

| What | Result |
|---|---|
| Made-up names, `small`, with the anchor (run 52838092404) | 74 of 87; all 72 clips kept the prompted answer, with the same terms and errors as on 2026-12-16 |
| Made-up names, `base`, first version (52832635945) | 53 of 87, as before |
| Noisy set, `small`, first version (52832615476) | 184 of 196 (clean 46, 20 dB 47, 10 dB 46, 5 dB 45, of 49 each), against 172 without the terms; 186 on 2026-12-16 |
| Noisy set, `base`, first version (52832635945) | 173 of 196 |
| Corpus clips, first version | `small` 38 of 38, `base` 35 of 38, both as without the terms |
| Terms that nobody says, first version | no whole term outside a marked segment; unmarked single words: `small` 4 in 289 rows, `base` 5 in 289 |
| Time to recognise, long recordings (52832575116, 52832656012) | 1.5 to 1.9 times the run without terms |

- **The two terms fewer in the noisy set** are in one clip, EN01 at 5 dB. Its answer without the terms has a recorded gap, so it
  is not prompted. The other 57 clips that both runs measured with true terms found the same terms with the same errors.
- **Unmarked single words:** the four of `small`, and four of `base`, are the ones already on record above; N05 at 5 dB with `base` is new.
  That the later steps cannot add an invented word is reasoning, not a measurement.
- **Long recordings, first version.** Words without and with four terms, and the prompted chunks that kept the answer without them:

  | Recording | `small` | `base` |
  |---|---|---|
  | RM07 | 1,822 and 1,825; 2 of 23 | 1,812 and 1,839; 3 of 23 |
  | RM03 | 2,756 and 2,785; 5 of 46 | 2,830 and 2,852; 6 of 43 |
  | RM01 | 384 and 379; 0 of 6 | 394 and 406; 2 of 5 |

  The refused answers lacked 8 to 88 words in a row.
- **A second check compares the whole transcripts, apart from the rule:** every stretch of 8 or more words of the text without the
  terms that has no counterpart in order, and how many of its words the text with them still has within 5 s. As far as we
  could read them in the test machine's own transcripts, most such stretches are words that the text without the terms holds twice at a
  seam, or in another order. The planner's line was at most 7 words gone.
  - `small`, RM07, RM01 and RM03 (52838673930 and 52843044521, before the rule for seams): at most 5 words gone.
  - `base`, RM07 and RM01 (52850473516, 52854330787): at most 3 gone, and none with the rule for seams.
  - `base`, RM03 (52850447067, 52854306057): **one place misses the line, 825.0 s, with all 8 words gone**, with the rule for seams as
    without it; elsewhere at most 5. No new time is claimed there. The terms move the middle of one segment by half a second, past the
    middle of the overlap, so the merge keeps the other chunk's wording of the same seconds. That chunk's own answer without the
    terms had 3 of the 8 words in a row. Which wording is right the logs cannot say.
- **The final code** (branch `l328/terms-evidence-6`, `110370d1`, 2026-12-31: runs 52920452996, 52920488511 and 52920520534). The
  made-up names give 74 of 87 with `small` again, and all 72 clips kept the prompted answer. In the long recordings 825.0 s with `base`
  is still the only place with more than 7 words gone. Elsewhere at most 5 are gone, on RM03 with `base` and `small` and on RM07 with
  `small`; none on RM07 with `base` nor on RM01 with either. Recognition took 1.5 to 1.8 times as long.
- **What the rule for seams costs** (occurrences of the terms found: without terms, by the words and the anchor only, and with the
  rule for seams as well):

  | Recording | `base` | `small` |
  |---|---|---|
  | RM07, four terms | 10, 36, 32 | 23, 36, **28** |
  | RM07, one term | 1, 6, 6 | 3, 7, 7 |
  | RM01, four terms | 21, 22, 22 | 22, 22, 22 |
  | RM03, four terms | 17, 25, 25 | 23, 31, 31 |
  | Total | 49, 89, 85 | 71, 96, 88 |

  **On RM07 with four terms and `small` it gives up 8 of the 13 occurrences the terms had gained;** it refused chunks 1, 13 and 16 of
  the 23 prompted there. With `base` it gives up 4 of 26, for chunks 4, 7, 14 and 17 of 23. On RM03 it refused 1 of 43 prompted chunks
  with `base` (1 of 44 in an earlier run) and 3 of 46 with `small`, and no occurrence was lost.
- **What it brings: no recording has shown the loss it prevents, and with `small` the recordings show only its cost.** That loss, a
  neighbour's whole segment, was built in a test. With `base` the rule brought back three words on RM07 with one term, at 200.0 s. With
  `small` it brought back none, and on RM07 with four terms it added a stretch: at 425.0 s, 5 of 10 words are gone with it, while
  without it that stretch is not listed and the most words gone in one place are 3. The merge there joins chunk 16 without the terms to
  chunk 17 with them; that this mix is the cause is our guess.
- **Why it stays all the same.** A term it costs is written as it would be without `--terms`, and a reader can see that. A dropped
  segment is speech that goes missing with nothing to say so, which is what this note is about.

**What remains** is [L-328](../planning/known-limits.md#l-328): up to 7 words in a row can still go inside a chunk. Where two
chunks meet, the other chunk's wording can be kept, so more than 7 words in a row can differ from the text without the terms: 8 in
the one case measured, and we give no upper limit. The times of a kept prompted answer can be coarser.

**Alternatives not taken.** At a seam, allowing only 3 missing words in a row instead of 7: measured (runs 52854306057 and
52854330787, `base`). It cures 825.0 s, but on RM03 it finds 20 occurrences of the terms instead of 25, below the 23 the planner had set
beforehand. Refusing also an answer that leaves out time at a seam: it closed nothing more and cost one more occurrence on RM07. Comparing the times of the segments cannot see the loss. Comparing word counts lets one sentence stand for another. Splicing the missing words back in
would make a text that no decoding wrote.
