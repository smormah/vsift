'use strict';

// The `speakers` mode's tooling (0.4.0, story Q1, #660), on scripted answers:
// no binary, no media, no engine, no network.

const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const test = require('node:test');
const speakers = require('../lib/real-media-speakers.cjs');
const { parseArguments } = require('../real-media-speakers.cjs');

const SECOND = speakers.SECOND;
const ABSOLUTE = path.resolve(path.sep, 'tools', 'x');
const TOOLS = path.resolve(__dirname, '..', '..');
const required = (extra = []) => ['--vsift', ABSOLUTE, '--media', ABSOLUTE, '--work', ABSOLUTE, '--report', ABSOLUTE, '--ffmpeg', ABSOLUTE, '--ffprobe', ABSOLUTE, ...extra];

/** A `transcript speakers` answer as the CLI prints it, reduced to what the judgement reads. */
function labelled({ from = 0, to, labels = 2, ranges = [[from, to]] }) {
  return {
    exit: 0,
    json: {
      status: 'complete',
      error: null,
      data: {
        speakers: {
          diarized_range: { from_us: from, to_us: to },
          labels: Array.from({ length: labels }, (_, index) => ({ label: `S${index + 1}` })),
          coverage: { labelled_ranges: ranges.map(([start, end]) => ({ from_us: start, to_us: end })) },
        },
      },
    },
  };
}

/** The answer 0.3.0 gave on a range ending in speech: MISSING_CAPABILITY with no remediation. */
const DEFECT = { exit: 2, json: { status: 'failed', data: null, error: { code: 'MISSING_CAPABILITY', remediation: [] } } };

// ---------------------------------------------------------------------------
// The plan
// ---------------------------------------------------------------------------

test('RM06 and RM11 give the plan\'s cases: each whole, the cut, and the ranges inside speech', () => {
  const plan = speakers.planCases(['RM06', 'RM11']);
  assert.deepEqual(plan.map((entry) => [entry.label, entry.cut_seconds, entry.runs.map((run) => `${run.case}:${run.label}`)]), [
    ['rm06', null, ['1a:whole', '2a:to-320s']],
    ['rm06-cut-320s', 320, ['1b:whole']],
    ['rm11', null, ['1a:whole', '2b:830-870s', '2b:850-870s']],
  ]);
  const control = plan.flatMap((entry) => entry.runs.filter((run) => run.control).map((run) => `${entry.label}:${run.label}`));
  assert.deepEqual(control, ['rm06:to-320s', 'rm06-cut-320s:whole'], 'the control runs the same two commands as the plan');
});

test('another public item is labelled whole only, and a private or malformed id is refused', () => {
  assert.deepEqual(speakers.planCases(['RM09']).map((entry) => entry.runs.map((run) => run.case)), [['1a']]);
  assert.throws(() => speakers.planCases(['P01']), /not a public item id/);
  assert.throws(() => speakers.planCases([]), /at least one item/);
});

test('every range and cut said to end inside speech does so in the listened reference', () => {
  const insideOneTurn = (item, seconds) => {
    const reference = JSON.parse(fs.readFileSync(path.join(TOOLS, `p16_speakers_${item.toLowerCase()}_reference.json`), 'utf8'));
    return reference.turns.find((turn) => turn.start_s < seconds && seconds < turn.end_s) || null;
  };
  for (const [item, ranges] of Object.entries(speakers.RANGES_INSIDE_SPEECH)) {
    for (const range of ranges) {
      const end = insideOneTurn(item, range.to_us / SECOND);
      assert.ok(end, `${item} ${range.label}: its end is inside a turn`);
      if (range.from_us > 0) {
        const start = insideOneTurn(item, range.from_us / SECOND);
        if (range.label === '850-870s') assert.deepEqual(start, end, `${item} ${range.label}: both edges inside one turn`);
      }
    }
  }
  for (const [item, cut] of Object.entries(speakers.CUTS_INSIDE_SPEECH)) {
    assert.ok(insideOneTurn(item, cut.seconds), `${item} cut at ${cut.seconds} s ends inside a turn`);
  }
});

test('the arguments of a run name the session and, for a range, both edges', () => {
  assert.deepEqual(speakers.speakersArguments('ses_1', null), ['transcript', 'speakers', 'ses_1']);
  assert.deepEqual(speakers.speakersArguments('ses_1', { from_us: 0, to_us: 320 * SECOND }),
    ['transcript', 'speakers', 'ses_1', '--from', '0', '--to', '320000000']);
});

test('the setup door installs the core and the speaker-labels extra unattended', () => {
  assert.deepEqual(speakers.SETUP_DOOR_ARGUMENTS, ['setup', '--unattended', '--install', 'video,speech', '--include', 'speaker-labels']);
});

// ---------------------------------------------------------------------------
// The judgement
// ---------------------------------------------------------------------------

test('a whole recording passes with labels and a range within a second of its duration', () => {
  const duration = 1_116_133_000;
  const verdict = speakers.judgeSpeakers(labelled({ to: duration - 40_000 }), { range: null, duration_us: duration });
  assert.equal(verdict.passed, true, verdict.findings.join('; '));
  assert.equal(verdict.labels, 2);
  const far = speakers.judgeSpeakers(labelled({ to: duration - 2 * SECOND }), { range: null, duration_us: duration });
  assert.equal(far.passed, false);
  assert.match(far.findings.join(), /not the whole recording/);
});

test('a range passes only when the labelled range is exactly the one asked for', () => {
  const range = { from_us: 830 * SECOND, to_us: 870 * SECOND };
  assert.equal(speakers.judgeSpeakers(labelled({ from: range.from_us, to: range.to_us }), { range, duration_us: 0 }).passed, true);
  const clipped = speakers.judgeSpeakers(labelled({ from: range.from_us, to: range.to_us - 1 }), { range, duration_us: 0 });
  assert.match(clipped.findings.join(), /not the range asked for/);
});

test('the 0.3.0 defect fails with its code, and no label fails too', () => {
  const failed = speakers.judgeSpeakers(DEFECT, { range: null, duration_us: SECOND });
  assert.equal(failed.passed, false);
  assert.equal(failed.code, 'MISSING_CAPABILITY');
  assert.deepEqual(failed.findings, ['exit 2 with MISSING_CAPABILITY']);
  const silent = speakers.judgeSpeakers(labelled({ to: SECOND, labels: 0 }), { range: null, duration_us: SECOND });
  assert.deepEqual(silent.findings, ['no label']);
});

test('a labelled stretch wholly outside the labelled range fails', () => {
  const range = { from_us: 0, to_us: 320 * SECOND };
  const answer = labelled({ to: range.to_us, ranges: [[0, 10 * SECOND], [321 * SECOND, 330 * SECOND]] });
  assert.match(speakers.judgeSpeakers(answer, { range, duration_us: 0 }).findings.join(), /wholly outside/);
  const touching = labelled({ to: range.to_us, ranges: [[318 * SECOND, 322 * SECOND]] });
  assert.equal(speakers.judgeSpeakers(touching, { range, duration_us: 0 }).passed, true, 'a segment crossing the edge is not outside');
});

test('a failure keeps its code and remediation summaries only', () => {
  const failure = speakers.failureOf({ error: { code: 'MISSING_CAPABILITY', remediation: [{ summary: 'Nothing is missing: run setup check.', command: null }, {}] } });
  assert.deepEqual(failure, { code: 'MISSING_CAPABILITY', remediation: ['Nothing is missing: run setup check.'] });
  assert.deepEqual(speakers.failureOf(null), { code: null, remediation: [] });
});

test('the setup is ready only with the door passed and the speakers group installed', () => {
  const door = { exit: 0, json: { status: 'complete' } };
  const check = (row) => ({ exit: 0, json: { status: 'ready', optional_components: row ? [row] : [] } });
  assert.equal(speakers.judgeSetup(door, check({ name: 'speakers', status: 'installed' })).passed, true);
  assert.deepEqual(speakers.judgeSetup(door, check({ name: 'speakers', status: 'not_installed' })).findings, ['the speakers group is not_installed']);
  assert.deepEqual(speakers.judgeSetup(door, check(null)).findings, ['setup check lists no speakers group']);
  const refused = speakers.judgeSetup({ exit: 7, json: { error: { code: 'DOWNLOAD_FAILED' } } }, check({ name: 'speakers', status: 'installed' }));
  assert.deepEqual(refused.findings, ['the setup door exited 7 with DOWNLOAD_FAILED']);
});

test('the tail\'s last segment is read for its end and label, never its text', () => {
  const tail = speakers.lastSegmentLabel({ data: { items: [
    { end_us: 319 * SECOND, text: 'kept on the runner', speaker_label: { label: 'S2', no_confident_speaker: null } },
    { end_us: 305 * SECOND, text: 'earlier', speaker_label: { label: 'S1', no_confident_speaker: null } },
  ] } });
  assert.deepEqual(tail, { end_us: 319 * SECOND, label: 'S2', no_confident_speaker: null });
  assert.equal(speakers.lastSegmentLabel({ data: { items: [] } }), null);
  assert.deepEqual(speakers.tailRange(10 * SECOND), { from_us: 0, to_us: 10 * SECOND });
  assert.deepEqual(speakers.tailRange(320 * SECOND), { from_us: 300 * SECOND, to_us: 320 * SECOND });
});

// ---------------------------------------------------------------------------
// The run's verdict and summary
// ---------------------------------------------------------------------------

function record(rows, setupPassed = true) {
  return {
    under_test: { version: 'vsift 0.4.0-rc.1' },
    control: { version: 'vsift 0.3.0' },
    setup: { under_test: { passed: setupPassed, findings: setupPassed ? [] : ['setup check status is missing'] }, control: { passed: true, findings: [] } },
    rows,
  };
}

const row = (role, verdict, extra = {}) => ({ role, version: role === 'control' ? 'vsift 0.3.0' : 'vsift 0.4.0-rc.1', case: '1b',
  command: 'RM06 cut 320 s whole', note: 'ends | mid-speech', verdict, ...extra });

test('a control row never fails the run; a row under test, a failed setup or no row does', () => {
  const passed = speakers.judgeSpeakers(labelled({ to: SECOND }), { range: null, duration_us: SECOND });
  const failed = speakers.judgeSpeakers(DEFECT, { range: null, duration_us: SECOND });
  assert.equal(speakers.runPassed(record([row('under_test', passed), row('control', failed)])), true);
  assert.equal(speakers.runPassed(record([row('under_test', failed)])), false);
  assert.equal(speakers.runPassed(record([row('under_test', passed)], false)), false);
  assert.equal(speakers.runPassed(record([row('control', passed)])), false);
});

test('a control row says whether it reached the defect', () => {
  const judge = (answer) => speakers.judgeSpeakers(answer, { range: null, duration_us: SECOND });
  assert.equal(speakers.controlOutcome(judge(DEFECT)), 'reached the defect: MISSING_CAPABILITY with no remediation');
  assert.match(speakers.controlOutcome(judge(labelled({ to: SECOND }))), /does not reach the 0.3.0 defect/);
  assert.equal(speakers.controlOutcome(judge({ exit: 7, json: { error: { code: 'DOWNLOAD_FAILED' } } })), 'failed otherwise: exit 7, DOWNLOAD_FAILED');
});

test('the summary is the plan\'s table, with the last segment\'s label and escaped cells', () => {
  const passed = speakers.judgeSpeakers(labelled({ to: SECOND }), { range: null, duration_us: SECOND });
  const text = speakers.markdown(record([row('under_test', passed, { tail: { end_us: SECOND, label: 'S2', no_confident_speaker: null } }), row('control', speakers.judgeSpeakers(DEFECT, { range: null, duration_us: SECOND }))]));
  assert.match(text, /\| Case \| Version \| Command \(short\) \| Exit \| Code \| Labels \| Note \|/);
  assert.match(text, /\| 1b \| vsift 0\.4\.0-rc\.1 \| RM06 cut 320 s whole \| 0 \|  \| 2 \| pass; last segment labelled S2; ends \\\| mid-speech \|/);
  assert.match(text, /\| 1b \| vsift 0\.3\.0 \| RM06 cut 320 s whole \| 2 \| MISSING_CAPABILITY \| 0 \| reached the defect/);
  assert.match(text, /\*\*Pass:\*\*/);
});

// ---------------------------------------------------------------------------
// The command line
// ---------------------------------------------------------------------------

test('the command line reads the items and the control, and refuses what it cannot run', () => {
  const options = parseArguments(required(['--item', 'RM06', '--item', 'RM11', '--control-vsift', ABSOLUTE]));
  assert.deepEqual(options.items, ['RM06', 'RM11']);
  assert.equal(options.controlVsift, ABSOLUTE);
  assert.throws(() => parseArguments(required()), /at least one item/);
  assert.throws(() => parseArguments(required(['--item', 'RM06', '--surprise', 'x'])), /unknown option/);
  assert.throws(() => parseArguments(required(['--item', 'RM06', '--control-vsift', 'vsift'])), /--control-vsift must be an absolute path/);
  assert.throws(() => parseArguments(['--vsift', 'vsift', ...required().slice(2), '--item', 'RM06']), /--vsift must be an absolute path/);
});

test('the workflow offers the mode, defaults its items and passes the inputs through the environment', () => {
  const workflow = fs.readFileSync(path.join(TOOLS, '..', '.github', 'workflows', 'p14-real-media.yml'), 'utf8');
  assert.match(workflow, /options:[\s\S]*- speakers\n/);
  assert.match(workflow, /"\$MODE" = speakers \] && \[ -z "\$ITEMS" \]; then ITEMS="RM06 RM11"/);
  assert.match(workflow, /node tools\/p14-campaigns\/real-media-speakers\.cjs/);
  assert.match(workflow, /CONTROL_VERSION: \$\{\{ inputs\.control_version \}\}/);
  assert.doesNotMatch(workflow, /run: [^\n]*\$\{\{ inputs\.control_version \}\}/, 'an input never reaches a script by interpolation');
  assert.match(workflow, /report\/speakers\/summary\.md/);
});

test('the session root is left for vsift to make private: only its parent is made here (run 47216509671)', () => {
  const made = [];
  const folder = path.join(ABSOLUTE, 'under_test', 'rm06');
  const root = speakers.prepareSessionRoot(folder, (target) => made.push(target));
  assert.deepEqual(made, [folder]);
  assert.equal(root, path.join(folder, 'root'));
  const driver = fs.readFileSync(path.join(__dirname, '..', 'real-media-speakers.cjs'), 'utf8');
  assert.doesNotMatch(driver, /mkdirSync\(root/, 'the driver never makes a session root itself');
});
