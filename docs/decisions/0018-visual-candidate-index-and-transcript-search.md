# ADR 0018: Visual-candidate index and transcript search

- Status: Accepted (maintainer, 2026-09-26)
- Date: 2026-09-26
- Tracking: [P08 / issue #11](https://github.com/smormah/vsift/issues/11)
- Refines: [ADR 0008](0008-cli-and-json-contract.md) (the reserved `search` and
  `candidates` commands and the envelope `coverage` member),
  [ADR 0016](0016-embeddable-engine-and-evidence-contract.md) (the evidence stream) and
  [ADR 0017](0017-local-asr-through-whisper-cpp.md) (revisions and citations)
- Scope of this record: the transcript-search half is implemented by P08 PR 1, and
  the visual-candidate half by P08 PR 3 (visual index core) and PR 4 (`candidates`
  command), with the two PR 3 deviations from the first design recorded in decision
  10. P08 PR 2 (bracketed source binding, issue #148) is recorded in the ADR 0012 note
  of 2026-09-26.

## Context

P08 turns a session's evidence into something an agent can find: speech by what was
said, and screens by when they changed (V-02..V-05, C-03, S-11). Two questions had to be
settled before code. How is text searched, and what does a search result honestly
promise about what it could not see? And how are visual candidates produced and
indexed without a whole-video decode on every request? The answers constrain the public
contract (`search`, `candidates`, the envelope `coverage`), the evidence stream, and
the session artifacts, so they are recorded here.

## Decision: transcript search

### 1. Command and request

- `search <session> --query <text> [--from <us> --to <us>] [--limit 1..100] [--cursor
  <token>] [--revision <trv_id>]`. The query is literal data: never a pattern, regular
  expression or command. `--from/--to` go together (half-open, segments intersecting the
  range are searched); `--revision` searches an older revision, the newest by default.
- The engine operation is `Engine::search`; the CLI only presents it. Search never runs
  a provider and writes nothing.

### 2. Normalisation (domain, one implementation)

Query and segment text are normalised identically into words: lowercase; `2,048` is
`2048`; a hyphen between letters or digits joins them (`E-409` is `e409`); a colon
between digits separates numbers (`10:32` is `10 32`); a decimal point between digits
is kept and a decimal compares by value (`125.00` is `125`); `zero`..`twenty` and the
tens are digits; every other non-alphanumeric character separates words. No Unicode
normalisation or accent folding: it would need Unicode tables the standard library does
not have, that is a new dependency; precomposed and decomposed spellings therefore
differ. The T-04 scorer in the infrastructure tests stays an independent oracle and
does not call this code.

A query is at most 256 bytes and 1..16 words; control characters (including tab and
newline) or nothing left after normalisation are rejected with typed reasons `empty`,
`too_long`, `too_many_terms`, `control_character`.

### 3. Matching and ranking

Within one segment: **phrase** (tier 1) when the query words joined without spaces
equal a run of consecutive segment words joined without spaces (`AB 731` finds
`AB-731`, `dialog r 17` finds `Dialog R-17`, `407` never finds `4407`); otherwise
**all terms** (tier 2) when every query word is a segment word. A phrase that runs from
one segment into the next is not found (documented limit). Ranking is tier, then
segment start, then ordinal; ordinals follow start order, so the rank is (tier,
ordinal).

### 4. Computed on demand, no persisted index

Search reads the immutable revision and matches it on every request. Measured (S-11,
Windows 11, Xeon E5-2698 v4, optimised build): a 20,000-segment revision, the import
bound, pages completely at limits 1, 20 and 100 with p95 page times of 154, 167 and
145 ms, against 142 ms for a `transcript get` page of the same record. Reading and
verifying the stored record dominates; matching adds about 10-25 ms. That is inside the
250 ms warm-page target, so no index is persisted. An index would be new persistent
state with its own integrity and lifecycle rules; it is reconsidered only if a
measurement misses the target.

### 5. Cursors

`page_search` reuses the `CursorToken`/`QueryDigest` pattern of `transcript get`: the
digest covers `vsift.search.v1`, the revision identity, the range (or none) and the
normalised words, so two spellings that normalise alike are one search; the snapshot is
the revision number; the last-item key is `<tier>-<ordinal>`; the expiry is the session
expiry at issue. Any other query, range, session or revision, an expired cursor or a
forged key is `INVALID_ARGUMENT`, never a silent restart. The page size may change
between pages.

### 6. Result and evidence stream

`--json` returns `items` (the matching segments as the published `transcript_segment`
records, exactly as `transcript get` returns them) and a parallel `hits` list
(`segment_id`, `match`). `--events jsonl` streams those same records as evidence events
in rank order, then one terminal event whose data carries `hits`, `record_count`,
coverage and the cursor. Search creates no new record type: an indexer upserts records
it may already hold, and a later search never contradicts a transcript read.

### 7. Honest coverage

Every result states, in `data.transcript_coverage`, its `basis`, `scope:
"transcript_text"` (on-screen text is never searched), the `searched_range` (the
request clipped to the source) and its `transcribed_ranges`, `untranscribed_ranges`
and `no_speech_ranges` (each at most 100, `ranges_truncated` otherwise):

- `supplied_transcript`: a supplied file is taken to cover the whole source; its
  completeness is not verified.
- `local_asr`: every chunk window a run examined is covered (transcribed, silent or
  without audio); silent and audio-less windows no transcribed window overlaps are no
  speech. A spliced revision adds, outside its replaced range, the coverage of each
  revision whose segments it carries. A run whose segments were all replaced is no
  longer recorded in the revision, so its ranges count as untranscribed: coverage can be
  understated, never overstated.
- `mixed`: local ASR spliced into supplied text (added beyond the two bases first
  proposed, because such a revision is neither).

The envelope `coverage` (frozen in v1) is `truncated: true` exactly when part of the
searched range is untranscribed, `gaps` lists those ranges as `<from_us>-<to_us>`
(merged, at most 100) and `reasons` holds distinct identifiers (`untranscribed_range`,
and `gap_list_truncated` beyond 100 gaps). Such a result has status `partial`, a fixed
warning, and exit 0, as the v1 exit table promises for a supported partial result.

### 8. Failures

Existing codes only. `INVALID_ARGUMENT` for a rejected query (fixed remediation naming
the reason), an empty range, an unknown revision (the existing revision remediation), a
session without a transcript (the existing remediation naming `transcript
retranscribe` and `ingest --transcript`), a closed or expired session, and a rejected
cursor; page sizes 0 and 101 and a lone `--from`/`--to` are parse errors, like
`transcript get`. A stored record that fails verification is `INTEGRITY_FAILURE` or
`UNSUPPORTED_SCHEMA` as for every read.

## Decision: visual-candidate index (as built by P08 PR 3 and PR 4)

### 9. Command and request

- `candidates <session> --from <us> --to <us> [--limit 1..100] [--cursor <token>]`
  pages the candidates whose representative time lies in the half-open range, 20 per
  page by default. A range that runs past the end of the video is clipped to it (the
  clipped range is reported as `coverage.searched_range`); one that starts at or after
  the end is `INVALID_ARGUMENT`. The engine operation is `Engine::candidates`; the CLI
  only presents it.
- **Built inside `candidates`.** A call first analyses the missing fixed 60 s windows
  of its range in ascending order, at most 30 (30 minutes of media) per call; the rest
  is reported as `not_analyzed` coverage and a later call continues it. A host may lower
  the budget (`EnginePorts::with_visual_window_budget`, clamped to 30).
- **Warm reads.** When every window of the range is already recorded, or the call
  carries a cursor, the page is read from the newest committed index without resolving
  a tool, running a provider or writing anything. A cursor call never analyses, so the
  pages it continues cannot change under it.
- **Order of steps on a cold call:** validate; read the newest index (the session must
  be open); resolve `FFmpeg`/`FFprobe` and run the media-tool preflight (profile 2,
  which includes the `visual_sampling` check); bind the committed copy (hashed once,
  compared by on-disk identity before every provider call, ADR 0012 note of
  2026-09-26); probe; select the first video stream whose codec the adapter decodes;
  analyse; verify the copy's full hash again; commit one new index revision; page.

### 10. Sampling and analysis (profile `r0-visual-v1`)

- Each window is decoded as one bounded `FFmpeg` run with a closed argument list: a
  `select` expression keeps actual decoded frames at least 0.5 s apart (2 Hz) from a
  lead-in 0.5 s before the window to its end, each frame keeps its own timestamp
  (`-fps_mode passthrough`), and is downscaled to 128x72 grey; `showinfo` reports the
  times, which are parsed and normalised, never inferred from the request. At most
  122 frames, 1.1 MiB of pixels, 256 KiB of diagnostics and 120 s per window.
- **Deviation from the first design (PR 3):** the input `-ss`/`-t` are given in
  normalised time with a 1 s margin (seek 1 s before the lead-in, read 1 s past the
  window end), not as the exact window in raw stream time: `FFmpeg` interprets an input
  `-ss` relative to the container's start time, which need not equal the probed origin
  (the earliest stream start, 2 s for F09), and `-t` counts from the seek point. The
  exact bounds are left to the `select` expression, which compares raw stream
  timestamps; the margin costs little decoding.
- A sample keeps only its 16x9 grid of 8x8 block means and a 64-bit difference hash.
- **Change rule (deviation, PR 3):** a block counts as changed when its mean moves by
  at least 4 grey levels; a change of screen is two such blocks, or any single block
  moving by at least 6. The proposal (two blocks at 6, or one at 12) missed F04's
  order 1001-to-1017 edit, which moves one block by 6-7. Unchanged consecutive samples
  of the synthetic corpus differ by at most 1 level. Real recordings with heavier
  compression noise are not measured.
  **Note (2026-10-19, #175):** measured on one real screen recording (RM10, H.264
  1280x720, heavily compressed): unchanged samples differ by 1 level at the 99th
  percentile, no false change; a line of text is seen 94% of the time, a word 65%, a
  cursor or one character 19%. The rule is unchanged; the recommendation to keep it is
  the maintainer's decision ([evaluation](../planning/visual-thresholds-real-media.md)).
- Each sample is compared with the previous sample and with the first sample of the
  current screen state, so slow drift is caught. Unchanged samples merge into one
  candidate whose `span` runs to the next candidate or the window end, with its
  `sample_count`. A screen seen in one sample only is `transient`; three or more
  consecutive changing samples are one `motion_start` (`in_motion`) followed by
  `settled_after_motion`. Every 10 s cell with a decoded frame has a candidate
  (`periodic_coverage` when nothing changed in it), so a static screen is represented.
  A screen that reappears later is a separate candidate with the same `visual_hash`.
- At most 32 candidates per window: the first and the coverage candidates are always
  kept, then the largest changes; the window records how many were dropped
  (`candidate_budget_exhausted`).
- Windows never merge. A candidate's identity derives from the session, source,
  stream, profile, window ordinal and representative time, so it never changes when
  later windows are analysed, and an analysed window is never analysed again.

### 11. Storage and commits

- Each call that records anything commits one `visual_index_record` artifact: the
  whole new revision (every earlier window unchanged plus the new ones, the stream's
  displayed dimensions and the probed duration), strict versioned JSON of at most
  8 MiB, at most 64 per session; only the newest is read. Retained bundles carry every
  record and `bundle validate` re-derives the window grid, spans, sample counts, change
  rule, cell coverage and identities (ADR 0013 note of 2026-09-26). The shape is
  published as `bundle-visual-index-record.schema.json`.
- Concurrent calls: a commit that finds the generation moved re-reads the newest
  revision and merges its own recorded windows onto it; windows are pure functions of
  the source, stream and profile, so a window both calls analysed is identical and the
  union is safe. At most three attempts, then `BUSY`.
- A window the provider rejects is recorded once as `undecodable` and never decoded
  again. A deadline, busy admission or cancellation stops the call, leaves that window
  and the rest unrecorded and retryable, and still commits what was analysed before.

### 12. Result, coverage, cursors and stream

- `data` (`candidates-data.schema.json`): `session_id`, the requested `range`, `index`
  (`index_id`, revision `number`, `profile`, `duration_us`, and the fixed
  `window_us`, `sample_interval_us`, `coverage_interval_us`), `coverage`
  (`searched_range`, merged `analyzed` ranges, typed `gaps` with `reason` and
  `dropped_candidates`, `ranges_truncated`), `items` and `next_cursor`.
- Each item is a published `visual_candidate` evidence record
  (`visual-candidate.schema.json`): `candidate_id` (`vcd_`), `source_id`,
  `source_segment_id`, `stream_index`, `window`, `representative_us` (the actual
  decoded frame's time, which P09 `frame get` extracts), `span`, `change_window`
  (the change happened after its `from_us` and at or before its `to_us`), `reasons`,
  `stability`, `change` (`changed_blocks`, `max_block_delta`: uncalibrated integers
  for ordering, never a confidence), `visual_hash`, `sample_count`,
  `displayed_dimensions` and `analysis` (`r0-visual-v1`, 128x72). **No thumbnails in
  P08**; images are P09.
- Gap taxonomy: `not_analyzed`, `deadline_exceeded` (the window this call timed out
  on), `undecodable`, `no_decoded_frame` (a 10 s cell of an analysed window without a
  frame), `candidate_budget_exhausted`. The envelope `coverage` is filled as for
  search: `truncated` exactly when the range has a gap, `gaps` merged across reasons as
  `<from_us>-<to_us>` (at most 100), `reasons` the distinct gap identifiers in taxonomy
  order (plus `gap_list_truncated`); such a result is `partial` with a fixed warning
  and exits 0.
- Cursors reuse `CursorToken`: the digest covers `vsift.candidates.v1`, the source,
  stream, profile, range and the state of every window the range touches (not
  analysed, undecodable, or its candidate identities); the last-item key is
  `<window>-<representative_us>`; the expiry is the session expiry at issue. Analysing
  windows outside the range leaves a cursor valid; any change inside it rejects the
  cursor (`INVALID_ARGUMENT`) rather than skipping or repeating a candidate.
- `--events jsonl`: one `visual_candidate` evidence event per item (key
  `candidate_id`), then one terminal event whose data is the page without items plus
  `record_count` (`candidates-stream-data.schema.json`).

### 13. Failures

Existing codes only. `INVALID_ARGUMENT`: an empty or reversed range, a range starting
at or after the video's end, a rejected cursor, a cursor for a session without an
index (fixed remediation), a video without a video stream (fixed remediation), a
closed or expired session; `--limit 0`/`101` and a missing `--from`/`--to` are parse
errors. `INVALID_SOURCE`: no decodable video stream, or a probe that rejects the copy.
`MISSING_CAPABILITY`: `FFmpeg`/`FFprobe` missing (only when windows must be analysed;
fixed remediation), a failed preflight, or a provider that cannot run on a window.
`DEADLINE_EXCEEDED`, `BUSY`, `CANCELLED`: only when the call analysed nothing new and
nothing of the range was indexed before; otherwise the result is partial with gaps.
`RESOURCE_LIMIT`: a record over 8 MiB or a 65th index record. `INTEGRITY_FAILURE` /
`UNSUPPORTED_SCHEMA`: a stored record that fails verification, a copy that changed
during the call, or an index that no longer describes the probed source.

### 14. Measured recall and cost

Recorded `FFmpeg` 9.0 samples of F01-F10 and F12 (always-run gate) and the same through
the binary (opt-in `p08_candidates_e2e`): every `stable` event of at least 1 s is hit;
F06's 500 ms tooltip is hit as `transient`; static F01 and F07 have no change
candidate; F04-E02, F05-E02 and F12-E02 are corpus limitations drawn with the pixels
of the state before them (issue #159), reported (F12-E02 is gated and hit by periodic
coverage); 0 false changes; 12.9 candidates per minute; median timestamp error 0.
Analysis ran at 29 media seconds per second on 1440x900 20 fps windows and 67 on a
30-minute 640x360 10 fps session (30 windows in 26.9 s). Warm pages take p95 146-152
ms through the binary on that session, and 101-103 ms in the engine on the largest
index a session can hold (four hours, every window at its 32-candidate budget, a
2.2 MB record). Details, per-event
tables and the V-03 motion clips are in the
[P08 candidate recall record](../planning/p08-candidate-recall.md).

## Decisions for maintainer confirmation

The maintainer confirmed every decision below on 2026-09-26, together with those
added by P08 PR 3 and PR 4.

1. The visual index is built inside `candidates`, at most 30 minutes of media per call,
   the rest reported as `not_analyzed`.
2. Sampling is 2 Hz of actual frames with a candidate at least every 10 s.
3. The recall gate covers `stable` events of at least 1 s; other events are reported;
   F04-E02, F05-E02 and F12-E02 are corpus limitations and issue #159 tracks
   regenerating the motion fixtures.
4. Issue #148 (each speech chunk rehashes the whole source copy) is fixed in P08 by
   bracketed source binding (P08 PR 2).
5. `search --events jsonl` streams the existing `transcript_segment` records followed by
   a terminal event with the hit list; no new record type.
6. No thumbnails in P08; images belong to P09.

Also confirm the additions made while building: search's third coverage basis
`mixed` and a supplied transcript taken to cover the whole source (PR 1); the lowered
change thresholds and the normalised, margined `-ss`/`-t` (PR 3, decision 10); and
for `candidates` (PR 4) a range past the video's end clipped rather than rejected, the
index carrying the stream's displayed dimensions for warm reads, a host-lowerable
per-call window budget, and a commit race merged at most three times before `BUSY`.

## Consequences

- Agents can find speech by what was said and are told plainly which parts of the video
  no transcript covers, so "no hit" is never mistaken for "not said".
- The public contract grows by two commands (`search`, `candidates`), one evidence
  record type (`visual_candidate`), the data schemas `search-data`,
  `search-stream-data`, `candidates-data`, `candidates-stream-data`,
  `visual-candidate` and the storage schema `bundle-visual-index-record`, with
  frozen examples; no failure code or event kind is added.
- A visual index is new persistent session state: at most 64 records of at most 8 MiB,
  strictly validated on every read and in bundles, removed with the session.
- Candidates are an agent's shortlist, not evidence: sampling at 2 Hz can miss a
  change shorter than 0.5 s or one smaller than the change rule, and every result says
  which parts of its range were not analysed or could not be.
- Search cost grows with the revision size on every request. The bound (20,000
  segments) keeps it within the page target today; an index is a later, measured
  decision.
- Accent and Unicode-form differences are not folded, and cross-segment phrases are not
  found; both are documented limits.

## Note, 2026-10-21 (0.3.0, ADR 0033): searching and reading an open revision

A search or read without `--revision` reads the newest revision, which since 0.3.0 can be an open one
that its run is still publishing: the answer is `partial` and lists what is pending, and its cursor
pages within the revision as it grows (a later page may miss a hit published after the first; known
limit L-219). `--since` searches only what was published after an earlier answer
([ADR 0033](0033-progress-during-long-transcriptions.md) section 3).

## Note, 2026-12-03 (0.4.0): a third tier, `part`, finds part of a hyphenated identifier

Why: in the maintainer's trial of 3 Dec 2026, `search ZX` did not find `ZX-5`. Decision 2 joins a hyphen
between two letters or digits, so `ZX-5` is the one word `zx5`, and decision 3 never matches a word in
part. Identifiers and error codes are what people search for most, and they are written with hyphens
(`ZX-5`, `E-409`, `deploy-eu-west`).

**Which query finds which identifier.** A text matches in tier 3, **part**, when it matches neither tier 1
nor tier 2 but would match one of them if every hyphen-joined word were also read as its parts: the words
on either side of each joining hyphen, each normalised as decision 2 says (a number word is its digits, a
decimal its value). So:

| Query | Text | Tier |
| --- | --- | --- |
| `ZX-5`, `zx5`, `ZX 5` | `error ZX-5` | phrase (unchanged) |
| `zx`, `5` | `error ZX-5` | part |
| `409` | `HTTP E-409` | part |
| `deploy eu`, `west deploy` | `stage deploy-eu-west` | part |
| `zx-5`, `zx 5` | `ZX-5-B` | part (the parts `zx` `5` `b` hold the run `zx` `5`) |
| `error zx` | `error ZX-5` | part (`error` a word, `zx` a part) |
| `407`, `440` | `invoice 4407` | none (unchanged: a part is only ever a whole hyphen-delimited piece) |
| `zx` | `ZX5`, `ZX_5` | none for `ZX5` (no hyphen, so no parts); `ZX_5` is two words already, phrase |

Considered and not chosen:

- **Prefix matching of a query word against a joined word** (`zx` a prefix of `zx5`). It finds `ZX-5` but
  also `zxq` and `zx9` with no boundary between, cannot find a later part (`5`, `eu`, `west`) and makes
  `440` find `4407`, which decision 3 refuses.
- **The parts as extra words in tiers 1 and 2.** It would make `5` an exact hit of every `ZX-5`, `E-5` and
  `v1-5` on the same footing as a spoken "five". A part is weaker evidence than a whole word, so it ranks
  below one.
- **Substring matching**, as some tools do. Decision 3's rule that a word is never matched in part (`407`
  never finds `4407`) is what keeps a number search honest; it stays.

**Ranking and the reported tier.** Hits rank by tier (`phrase`, `all_terms`, `part`), then as before. A
hit's `match` member is `part` in tier 3; a cursor's key is `3-<ordinal>` (decision 5's `<tier>-<ordinal>`).
Tiers 1 and 2 are exactly what they were: a query that found a text before finds it in the same tier, and
the only new hits are tier 3, after every earlier hit, so a cursor issued before the change continues
without repeating or losing a hit. The query digest is unchanged: the same query is the same search.

**The contract.** `match` gains the value `part` (`search`, `ocr search`, on-screen hits inside `search`,
and `bundle search`). It is the one new value of a member that was a closed list. The maintainer decided
on 3 Dec 2026 that `match` may gain values within v1 (as D3 lets the setup catalogue's values grow), and
`cli-v1.md` says so: a reader treats an unknown value as a match it does not rank. The planner accepted
this design in the review of #664. The schemas' enums and the examples carry it; contract tests pin it.

**One implementation, every caller.** The tier is decided by `SearchQuery::classify` in the domain, which
transcript search, on-screen search (`ocr search` and the `screen_text` member of `search`, ADR 0030) and
search across kept sessions (ADR 0035) all call, so the three cannot disagree. The fuzz harness
(`search_query`) checks the new tier against an independent statement of it: a part hit's query words
joined lie within the text's parts joined, or every query word is a word or a part; a text that is no hit
has a query word that is neither. Bundle ranking (ADR 0035 section 5) orders `part` after `all_terms`,
unchanged otherwise.

Known limit L-270 (resolved by the note of 2026-12-15 below): a letter-digit run written without a hyphen
(`ZX5`, `E409`) is one word with no parts, so `zx` does not find it.

## Note, 2026-12-15: part of a word, with numbers labelled (decision 3 revised)

Why: a person who types the start of a word, or the part of a code they remember, expects to find it, and
most search tools find part of a word: `inves` finds "investigation", and the tail of a number finds the
number. VSift found neither, so that person got nothing. This note revises
decision 3's rule that a word is never matched in part, and supersedes the 2026-12-03 note's rejection of
prefix and substring matching. The other decisions of this ADR stand, and no index is added (decision 4), so
no new ADR is needed.

**Three more tiers, after the first three.** A text that matches in none of tiers 1 to 3 is searched for part
of a word. Every query word must be found in it, in any order, and the hit takes the tier of the query word
found worst:

- **tier 4, `word_start`:** each query word is a whole word or part, or begins a written word or a hyphen
  part (`inves` finds "investigation", `gate` finds "API-Gateway", `zx` finds "ZX5");
- **tier 5, `inside_word`:** each lies at least inside a written word (`gation`, `ai` in "email", `409` in
  "E409"), without cutting a run of digits;
- **tier 6, `inside_number`:** at least one begins or ends strictly inside a run of digits (`407` in "4407",
  `127` in "127.50", `e40` in "E409").

A run of digits is the ASCII digits with any decimal point between them; a joining hyphen ends it, so `440`
in "E-4407" cuts it but `4407` in "E-4407" is a part (tier 3). This digit rule is what decision 3 protected:
a number search never quietly finds a different number. Tier 6 still finds the tail of a number, because people
commonly search for the last digits of an invoice or order number they remember, but it is ranked last and
labelled, so a reader can always tell a number found inside another from the number itself.

**Written forms are compared.** Tiers 4 to 6 compare the words as written: lowercased, joining hyphens and
thousands commas removed (decision 2), but before a number word becomes its digits or a decimal is trimmed.
So `ten` finds "tenant" and `twel` finds "twelve", and `10` does not find "tenant". Tiers 1 to 3 keep
decision 2's canonical words. **A query word shorter than 2 characters** (counted in characters, not bytes)
gets no part-word match: one letter is in nearly every word. Two query words may lie in one text word
(`inves tig` finds "investigation"), as `all_terms` already allows. Inside a tier there is no scoring; hits
rank by time, so ADR 0035 decision 5 ("literal and deterministic") holds.

| Query | Text | Tier |
| --- | --- | --- |
| `inves`, `investig` | `the investigation` | word_start |
| `gation` | `the investigation` | inside_word |
| `zx` | `ZX5` | word_start (was none, L-270) |
| `409` | `E409` | inside_word (was none, L-270) |
| `407`, `440` | `invoice 4407` | inside_number (was none) |
| `127` | `total 127.50` | inside_number |
| `ten` | `ten tenants` | phrase (unchanged; the word `ten` is there) |
| `ten` | `tenants` | word_start (the written form `ten`; `10` finds nothing) |
| `x` | `xylophone` | none (one character) |

**Ranking, cursors and digests.** Hits rank `phrase`, `all_terms`, `part`, `word_start`, `inside_word`,
`inside_number`, then as before; a cursor's key is `<tier>-<ordinal>` with tier `4` to `6`. Tiers 1 to 3
are exactly what they were, and every new hit comes after them in a ranked answer, so a cursor issued before
the change continues without repeating or losing a hit. The query digest (decision 5) gains the written
words only for a query whose written words differ from its canonical ones (a number word, or a decimal
with trailing zeros): `ten` and `10` were the same search and no longer are, so such a query's old cursor is
refused with the cursor's existing `INVALID_ARGUMENT`. Every other query keeps its digest. The on-screen and
bundle cursors follow the same rule.

**`--since` reads are in start order** ([ADR 0033](0033-progress-during-long-transcriptions.md)), not rank
order, so there a part-word hit can come before a whole-word one and a page can hold part-word hits only. No
`--whole-words` flag is added: in a ranked answer an exact-only reader stops at the first part-word `match`,
and in a since read it filters on `match`. Each answer adds `total_hits_by_match` beside `total_hits`
(`ocr search`, `search`'s `screen_text` member and `bundle search`), counting the hits by tier with every tier
named, so a reader sees how many hits are exact without paging. Both are additions within v1 (`match` may
gain values since the maintainer's decision of 3 Dec 2026).

**One implementation, every caller.** `SearchQuery::classify` still decides the tier for transcript search,
since reads, on-screen search and bundle search. Per query word it scans the text's written form once with a
substring search and keeps the best occurrence, stopping at the first word start, so the work is bounded by
the text's bytes times the query's words. The fuzz harness checks tiers 4 to 6 against an independent
statement that tries every position of every written word.

**On-screen text.** Grouping lines held in place (ADR 0030) searched every open run for every matching line
and cleared a flag per run on every read frame, which is quadratic in the 200,000-line bound and easier to
reach once part-word matches are common. A line now continues only a run extended on the frame before,
at most 256 of them, so a read frame costs its own lines times the previous frame's.

**Cost.** No index is added, so the stored size is unchanged. The committed inputs are the S-11 revision with
`r 17`, `segm` (every segment `word_start`), `ynth` (`inside_word`) and `inves` (no hit); an adversarial
revision of 20,000 segments of 4,096 bytes of one- to three-letter words with a 16-word query whose last word
is absent; a hit-heavy two-letter query; and a screen-text index at the line bound (781 read frames of 256
lines) with `voice`, `invoice` and `row`. The opt-in tests `q18_part_word_search_cost_at_the_import_bound` and
`q18_screen_text_search_cost_at_the_line_bound` (vsift-application) timed them in an optimised build on hosted
Ubuntu 24.04 runners (4 CPUs) on 2026-12-15: run 49658290331 on this change, and run 49658290586 on `main` at
`20c585e9` with the same timers and queries. The two runs had different processor models, so small differences
are noise.

| Case (time to the first page, or the whole search on screen text) | `main` | This change |
|---|---|---|
| S-11, `r 17` / `segm` / `ynth` / `inves` | 4 / 10 / 10 / 9 ms (only `r 17` hits) | 2 / 6 / 7 / 7 ms |
| Adversarial, the 16-word miss | 24,268 ms | 15,844 ms |
| Adversarial, `qa` (hits every segment) | 32 ms | 19 ms |
| Screen text at the line bound, `voice` | 83 ms (no hit) | 357 ms (199,936 occurrences) |
| Screen text at the line bound, `invoice` / `row` (every line) | 16,568 / 16,431 ms | 317 / 300 ms |

Part-word matching adds nothing measurable to a typical query. The adversarial miss stays the slowest case, at
the import bound of about 80 MB of text, as it was before. Screen-text search at the line bound fell from about 16 s
to about a third of a second, because a line is no longer compared with every run ever opened.

Known limits: L-270 is resolved. Case is not distinguished (`api` finds "apiary"); a one-character query word
is matched only whole; tiers 4 to 6 do not rank adjacent words higher; there is no Unicode normalisation or
case folding beyond lowercase (decision 2), and no any-word mode; text without spaces between words is one
word and is not tested on real text. See [known limits](../planning/known-limits.md) L-294 to L-299.
