'use strict';

// The `speakers` mode of .github/workflows/p14-real-media.yml (0.4.0, story Q1,
// #660): `vsift transcript speakers` through the CLI on real recordings whose
// labelled range ends while someone is still speaking. On 0.3.0 such a range
// failed with MISSING_CAPABILITY and no advice, because the speaker tool times
// a voice still speaking at the end of what it heard up to 31 ms past that end.
//
// This module holds the plan and the judgement and touches nothing: no
// process, no file, no network. real-media-speakers.cjs runs it.
//
// Node.js 22, no dependency.

const path = require('node:path');

const SECOND = 1_000_000;

/** A whole recording's labelled range may end this far from the duration FFprobe reads, either way. */
const WHOLE_RANGE_TOLERANCE_US = SECOND;

/** The window before a recording's end in which the last transcript segment is looked for. */
const TAIL_WINDOW_US = 20 * SECOND;

class SpeakerCasesError extends Error {}

/**
 * Where a range ends inside speech, per item, read from the speaker references
 * (tools/p16_speakers_rm06_reference.json and tools/p16_speakers_rm11_reference.json,
 * confirmed by the maintainer's listening on 2026-11-18). `control` marks the
 * ranges the published 0.3.0 runs too.
 */
const RANGES_INSIDE_SPEECH = Object.freeze({
  RM06: Object.freeze([
    Object.freeze({ case: '2a', label: 'to-320s', from_us: 0, to_us: 320 * SECOND, control: true,
      note: 'ends inside speaker B\'s turn of 277.00 to 368.12 s' }),
  ]),
  RM11: Object.freeze([
    Object.freeze({ case: '2b', label: '830-870s', from_us: 830 * SECOND, to_us: 870 * SECOND, control: false,
      note: 'ends inside speaker B\'s turn of 838.54 to 887.94 s' }),
    Object.freeze({ case: '2b', label: '850-870s', from_us: 850 * SECOND, to_us: 870 * SECOND, control: false,
      note: 'both edges inside speaker B\'s turn of 838.54 to 887.94 s' }),
  ]),
});

/**
 * A copy of the first seconds of an item, cut on the runner, that certainly
 * ends mid-speech: its whole recording is then a range ending in speech.
 */
const CUTS_INSIDE_SPEECH = Object.freeze({
  RM06: Object.freeze({ case: '1b', label: 'cut-320s', seconds: 320, control: true,
    note: 'the first 320 s, ending inside speaker B\'s turn of 277.00 to 368.12 s' }),
});

/**
 * The recordings to open and the runs on each, in order: every item whole
 * (case 1a), then any cut of it (case 1b, whole), with the item's ranges inside
 * speech (case 2) on the whole item.
 * @param {string[]} itemIds the items fetched, public ids only
 * @returns {{ label: string, item_id: string, cut_seconds: number | null, runs: object[] }[]}
 */
function planCases(itemIds) {
  if (itemIds.length === 0) throw new SpeakerCasesError('the speakers mode needs at least one item');
  const media = [];
  for (const id of itemIds) {
    if (!/^RM[0-9]{2}$/.test(id)) throw new SpeakerCasesError(`${id} is not a public item id (RMnn)`);
    const whole = { case: '1a', label: 'whole', range: null, control: false, note: 'the whole recording' };
    const ranges = (RANGES_INSIDE_SPEECH[id] || []).map((entry) => ({ case: entry.case, label: entry.label,
      range: { from_us: entry.from_us, to_us: entry.to_us }, control: entry.control, note: entry.note }));
    media.push({ label: id.toLowerCase(), item_id: id, cut_seconds: null, runs: [whole, ...ranges] });
    const cut = CUTS_INSIDE_SPEECH[id];
    if (cut) {
      media.push({ label: `${id.toLowerCase()}-${cut.label}`, item_id: id, cut_seconds: cut.seconds,
        runs: [{ case: cut.case, label: 'whole', range: null, control: cut.control, note: cut.note }] });
    }
  }
  return media;
}

/**
 * The session root of one recording's runs: a path under `folder` that does
 * not exist yet. Only `folder` is made. VSift makes the root itself, private to
 * its user, and refuses (STORAGE_IO) a root that other accounts can read, as a
 * folder made here with the default mode would be (run 47216509671).
 * @param {string} folder the recording's folder for one binary
 * @param {(folder: string) => void} makeDirectory
 */
function prepareSessionRoot(folder, makeDirectory) {
  makeDirectory(folder);
  return path.join(folder, 'root');
}

/** The arguments of one `transcript speakers` run (`--json` is added by the runner). */
function speakersArguments(session, range) {
  return range === null
    ? ['transcript', 'speakers', session]
    : ['transcript', 'speakers', session, '--from', String(range.from_us), '--to', String(range.to_us)];
}

/**
 * The setup door's arguments: the core and the speaker-labels extra, installed
 * unattended from the reviewed catalogue's pins, as a person's script would.
 * 0.3.0 and later take the same form.
 */
const SETUP_DOOR_ARGUMENTS = Object.freeze(['setup', '--unattended', '--install', 'video,speech', '--include', 'speaker-labels']);

/**
 * Judges the setup: the door exits 0, and `setup check` is ready with the
 * `speakers` group installed from the managed store.
 * @param {{ exit: number | null, json: object | null }} door
 * @param {{ exit: number | null, json: object | null }} check
 */
function judgeSetup(door, check) {
  const findings = [];
  if (door.exit !== 0) {
    const failure = failureOf(door.json);
    findings.push(`the setup door exited ${door.exit}${failure.code ? ` with ${failure.code}` : ''}`);
  }
  const report = check.json || {};
  if (check.exit !== 0) findings.push(`setup check exited ${check.exit}`);
  if (report.status !== 'ready') findings.push(`setup check status is ${report.status === undefined ? 'missing' : report.status}`);
  const row = (report.optional_components || []).find((entry) => entry && entry.name === 'speakers');
  if (!row) findings.push('setup check lists no speakers group');
  else if (row.status !== 'installed') findings.push(`the speakers group is ${row.status}`);
  return { passed: findings.length === 0, findings };
}

/** A failure envelope's code and remediation summaries: fixed texts, never a transcript. */
function failureOf(json) {
  const error = json && json.error;
  if (!error || typeof error.code !== 'string') return { code: null, remediation: [] };
  const remediation = Array.isArray(error.remediation)
    ? error.remediation.map((entry) => (entry && typeof entry.summary === 'string' ? entry.summary : null)).filter(Boolean)
    : [];
  return { code: error.code, remediation };
}

/**
 * Judges one `transcript speakers` answer by the plan's pass rule: exit 0, at
 * least one label, the labelled range the one asked for (a whole recording's
 * within a second of its duration), and every labelled stretch touching that
 * range. The domain itself refuses a turn outside the range, so an answer that
 * exits 0 has none.
 *
 * A labelled stretch may run past an edge, and that is correct: `labelled_ranges`
 * holds the whole range of every labelled transcript segment that overlaps the
 * labelled range (`SpeakerRecord::coverage` in crates/vsift-domain/src/speakers.rs),
 * and a `--to` inside a sentence ends inside a segment. The turns themselves are
 * not in the answer; `DiarizationError::TurnOutsideAudio` in the same file refuses
 * any outside the range. So only a stretch lying wholly outside the range fails.
 * @param {{ exit: number | null, json: object | null }} answer
 * @param {{ range: { from_us: number, to_us: number } | null, duration_us: number }} expected
 */
function judgeSpeakers(answer, expected) {
  const findings = [];
  const failure = failureOf(answer.json);
  const speakers = answer.json && answer.json.data && answer.json.data.speakers;
  const labels = speakers && Array.isArray(speakers.labels) ? speakers.labels.length : 0;
  const diarized = speakers && speakers.diarized_range ? speakers.diarized_range : null;
  if (answer.exit !== 0) findings.push(`exit ${answer.exit}${failure.code ? ` with ${failure.code}` : ''}`);
  if (answer.exit === 0) {
    if (labels === 0) findings.push('no label');
    if (!diarized || !Number.isInteger(diarized.from_us) || !Number.isInteger(diarized.to_us)) {
      findings.push('no diarized_range');
    } else if (expected.range === null) {
      if (diarized.from_us !== 0 || Math.abs(diarized.to_us - expected.duration_us) > WHOLE_RANGE_TOLERANCE_US) {
        findings.push(`diarized_range ${diarized.from_us}-${diarized.to_us} is not the whole recording of ${expected.duration_us} us`);
      }
    } else if (diarized.from_us !== expected.range.from_us || diarized.to_us !== expected.range.to_us) {
      findings.push(`diarized_range ${diarized.from_us}-${diarized.to_us} is not the range asked for, ${expected.range.from_us}-${expected.range.to_us}`);
    }
    const labelled = (speakers && speakers.coverage && speakers.coverage.labelled_ranges) || [];
    if (diarized && labelled.some((range) => range.to_us <= diarized.from_us || range.from_us >= diarized.to_us)) {
      findings.push('a labelled stretch lies wholly outside the labelled range');
    }
  }
  return {
    passed: findings.length === 0,
    findings,
    exit: answer.exit,
    status: (answer.json && answer.json.status) || null,
    code: failure.code,
    remediation: failure.remediation,
    labels,
    diarized_range: diarized,
  };
}

/**
 * The last transcript segment of a `transcript get` answer over a recording's
 * tail: its end and its label, never its text. `null` when the answer holds no segment.
 */
function lastSegmentLabel(json) {
  const items = (json && json.data && Array.isArray(json.data.items)) ? json.data.items : [];
  if (items.length === 0) return null;
  const last = items.reduce((latest, item) => (item.end_us > latest.end_us ? item : latest));
  const label = last.speaker_label || null;
  return {
    end_us: last.end_us,
    label: label && typeof label.label === 'string' ? label.label : null,
    no_confident_speaker: label && label.no_confident_speaker ? label.no_confident_speaker : null,
  };
}

/** The tail window of a recording, for `transcript get`. */
function tailRange(durationUs) {
  return { from_us: Math.max(0, durationUs - TAIL_WINDOW_US), to_us: durationUs };
}

/**
 * Whether a control row (the published 0.3.0) reached the defect. It is
 * recorded and never fails the job: it shows the cases reach what #660 fixed.
 */
function controlOutcome(verdict) {
  if (verdict.exit === 0) return 'labelled: this case does not reach the 0.3.0 defect';
  if (verdict.code === 'MISSING_CAPABILITY') return `reached the defect: ${verdict.code}${verdict.remediation.length === 0 ? ' with no remediation' : ''}`;
  return `failed otherwise: exit ${verdict.exit}${verdict.code ? `, ${verdict.code}` : ''}`;
}

/** Whether the run passes: setup ready and every row of the version under test passed. Control rows never count. */
function runPassed(record) {
  const tested = record.rows.filter((row) => row.role === 'under_test');
  return record.setup.under_test.passed && tested.length > 0 && tested.every((row) => row.verdict.passed);
}

const cell = (text) => String(text === null || text === undefined ? '' : text).replace(/\|/g, '\\|').replace(/\n/g, ' ');

/** `summary.md`: the plan's table, one line per run, and the setup lines. No name, machine or local path. */
function markdown(record) {
  const lines = ['## Speaker labels on real recordings (P14, mode speakers)', ''];
  lines.push(`Version under test: \`${record.under_test.version}\`${record.control ? `; control: \`${record.control.version}\`` : ''}. Tester: the hosted run.`, '');
  for (const [role, setup] of Object.entries(record.setup)) {
    lines.push(`- Setup (${role === 'under_test' ? 'under test' : 'control'}): ${setup.passed ? 'ready, speaker labels installed' : `not ready: ${setup.findings.join('; ')}`}`);
  }
  lines.push('', '| Case | Version | Command (short) | Exit | Code | Labels | Note |', '| --- | --- | --- | --- | --- | --- | --- |');
  for (const row of record.rows) {
    const note = row.role === 'control'
      ? controlOutcome(row.verdict)
      : [row.verdict.passed ? 'pass' : `FAIL: ${row.verdict.findings.join('; ')}`, row.tail ? `last segment ${row.tail.label ? `labelled ${row.tail.label}` : 'unlabelled'}` : null, row.note]
        .filter(Boolean).join('; ');
    lines.push(`| ${cell(row.case)} | ${cell(row.version)} | ${cell(row.command)} | ${cell(row.verdict.exit)} | ${cell(row.verdict.code)} | ${cell(row.verdict.labels)} | ${cell(note)} |`);
  }
  lines.push('', runPassed(record) ? '**Pass:** every row of the version under test exits 0 with at least one label.' : '**Fail:** at least one row of the version under test did not pass (a release blocker for #660\'s fix).', '');
  return `${lines.join('\n')}\n`;
}

module.exports = {
  SECOND,
  WHOLE_RANGE_TOLERANCE_US,
  TAIL_WINDOW_US,
  RANGES_INSIDE_SPEECH,
  CUTS_INSIDE_SPEECH,
  SpeakerCasesError,
  planCases,
  prepareSessionRoot,
  SETUP_DOOR_ARGUMENTS,
  judgeSetup,
  speakersArguments,
  failureOf,
  judgeSpeakers,
  lastSegmentLabel,
  tailRange,
  controlOutcome,
  runPassed,
  markdown,
};
