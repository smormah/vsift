# README graphics

The pictures on the project's front page. Each SVG is self-contained (no external fonts,
images or scripts), so GitHub can show it through `<img>` and it can be reused anywhere
without its surroundings. Each one carries its own dark card, so it reads the same in light
and dark themes, and a `<title>` and `<desc>` for screen readers.

| File | What it shows | Source of truth |
| --- | --- | --- |
| `hero.svg` | Logo, wordmark, the category (a video evidence engine); three frames pass through a sieve and come out as speech, a screen change and the exact frame | The real session below |
| `logo.svg` | The mark alone, 128 px | — |
| `what-you-get.svg` | The three things `vsift <video>` writes, and one piece of evidence opened: the frame at 7 s with its time, id and hash | Real output of the plain command in the recording below; the frame, its id and its hash are a line of the `screen-changes.txt` it wrote |
| `demo-terminal.svg` | Animated terminal (CSS keyframes, a loop of about 16 s that rests on the refusal): search, then a draft with a made-up citation refused by `handoff check` and the report without it passing | Real output of the build named below, trimmed |
| `evidence-timeline.svg` | 0–14 s timeline: speech, screen changes and the three real frames | The real session; the frames embedded as 496 px PNG |
| `pipeline.svg` | From video to cited handoff, with the "on your machine" boundary | `docs/architecture.md` |
| `architecture.svg` | The five crates, the contract crate and the external processes | `AGENTS.md`, `Cargo.toml` |
| `frame-*.png` | The three frames `frame get` returned, at full size | The real session |
| `crop-10s-failed.png` | The 480x110 crop of the `1017 FAILED` row that `crop` returned | The real session |

**The real session.** Recorded on 2026-12-29 with a build from source of the tag `v0.5.0-rc.1`
(commit `bbc046a6`; the program reports `0.5.0-rc.1`; it is not the published package), with its
configuration and session folders isolated in a temporary folder, on
`fixtures/corpus/generated/F04-speech.mp4` (14 s, synthetic; shown as `walkthrough.mp4`), FFmpeg 9.0
and local ASR with whisper.cpp v1.9.5 `base`, on Windows: session `ses_4bc9239572c58e288ff78442a6ce86c2`,
revision `trv_8d22df7f…`, speech segment `tsg_da65865b…` (0.000–7.000 s, 82.20%), visual candidates
`vcd_0c931b68…`, `vcd_fe297e8d…` and `vcd_dce72a01…` at 0, 7 and 10 s, frames `evd_f495d02b…`,
`evd_95de2688…` and `evd_c15b048a…`, crop `evd_80712d2c…` (`--rect 120,280,480,110`). The three
frames and the crop are byte for byte the ones in this folder (same SHA-256), so the PNG files did
not change; the ids did.

**The plain command.** `vsift ./walkthrough.mp4` in the same recording wrote the files that
`what-you-get.svg` shows, in a session of its own that it closed. Its `screen-changes.txt` lists 2
of the 3 changes, at 0 and 7 s. The one at 10 s comes 3 s after the one before it, so the
settled-screens rule leaves it out ([ADR 0037](../../decisions/0037-vsift-video-the-action.md)).
That is why the graphic opens the frame at 7 s (`evd_43bd92c2…`), not the one at 10 s.

**The made-up claim.** `draft.md` and `report.md` were written for the demo, against the session
above. Both make the same three claims about the segment and the frames at 7 and 10 s; `draft.md`
also says that at 00:12 order 1017 is retried and shows COMPLETED, citing
`evd_7f3a9c1e5b2d4860a1c7e93f0d6b2a54`, an id no command returned. Both refusal and pass are real
output of `handoff check`. Its wording must stay what happened: a report that cites what isn't there
is refused. It never detects a false statement, and a false sentence that cites real evidence
passes (BAN-09).

Anything labelled as output must stay real output; trimmed output says it is trimmed.

**Palette and type.** Navy `#0e1a2b` (background), `#13233a` and `#172a44` (cards), `#25405f`
(lines), header blue `#2a4a73` (from the frames), text `#e8eef6`, muted `#9fb2c8`, dim `#62799a`;
teal `#2dd4bf` (VSift, speech, done), amber `#f5b942` (screen changes, now), red `#e5535a`
(the FAILED status), violet `#a78bfa` (the agent, outer layers). Sans: the system UI stack;
mono: `ui-monospace, SFMono-Regular, Menlo, Consolas, monospace`. Animations stop under
`prefers-reduced-motion`.

**Rules for any edit.**

- The words in these files are public text, and since P14 PR 9a the claims check reads them (the
  text, title and description elements; `public-claims` fails on a controlled word or a banned
  phrase, like a document). Repeating this hand check as well
  costs nothing, and must print nothing but the CSS keyframe percentages:

  ```console
  grep -o -i -E "support|stable|qualified|qualif(y|ies)|certified|guarantee|production|strict|hostile|tenant|publisher|signed|filesystem|managed install|codex|any model|any coding|any llm|100%" docs/assets/readme/*.svg | sort | uniq -c
  ```

- No user names, drive letters, profile paths or email; session ids and hashes are fine. Frames
  come from the synthetic corpus only.
- Draw 840 units wide, the width of GitHub's page column, with no text below 13 units: a wider
  drawing is scaled down and its small text cannot be read. (`architecture.svg` is older and wider;
  it sits in a folded section.)
- Keep each file well under 150 KB, and keep version numbers and dates out of the graphics, so that
  a release does not make them stale. What comes next is a list of issues in the README, not a
  graphic.
