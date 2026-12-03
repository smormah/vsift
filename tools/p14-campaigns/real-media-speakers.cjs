#!/usr/bin/env node
'use strict';

// The `speakers` mode of .github/workflows/p14-real-media.yml (0.4.0, story Q1,
// #660): `vsift transcript speakers`, through the CLI, on real recordings whose
// labelled range ends while someone is still speaking. It runs on a hosted
// runner and nowhere else: it installs the managed tools and transcribes about
// half an hour of speech.
//
//   node real-media-speakers.cjs --vsift <exe> --media <dir> --work <dir> --report <dir>
//     --ffmpeg <exe> --ffprobe <exe> --item RMnn [--item RMnn]...
//     [--control-vsift <exe>] [--manifest <file>]
//
// Each `vsift` gets its own per-user folders and an empty PATH, and installs
// the core and the speaker-labels extra through the setup door from the
// reviewed catalogue's pins. For each item it labels the whole recording; for
// RM06 also a copy of its first 320 s cut here by FFmpeg (ending mid-speech)
// and the range to 320 s; for RM11 two ranges inside one speaker's turn (see
// lib/real-media-speakers.cjs). --control-vsift runs the cut and the range to
// 320 s on another release, the published 0.3.0, whose rows are recorded and
// never fail the run.
//
// Into --report/speakers it writes each `transcript speakers` answer as it came
// (labels and times only), `speakers.json` (every verdict) and `summary.md`. A
// transcript's text is never kept or printed: a failure prints its code and
// remediation. Public items only. Exit 0 when every row of the version under
// test passes, 1 when one does not, 2 when the run could not be made.
//
// Node.js 22, no dependency.

const childProcess = require('node:child_process');
const crypto = require('node:crypto');
const fs = require('node:fs');
const path = require('node:path');
const media = require('./lib/real-media.cjs');
const campaign = require('./lib/real-media-campaign.cjs');
const measure = require('./lib/progress-measurement.cjs');
const speakers = require('./lib/real-media-speakers.cjs');

const STEP_TIMEOUT_MS = 2 * 60 * 60 * 1000;

function parseArguments(argv) {
  const options = { items: [], manifest: path.join(__dirname, 'real-media', 'manifest.json'), controlVsift: null };
  const names = { '--vsift': 'vsift', '--media': 'media', '--work': 'work', '--report': 'report', '--ffmpeg': 'ffmpeg',
    '--ffprobe': 'ffprobe', '--manifest': 'manifest', '--control-vsift': 'controlVsift' };
  for (let index = 0; index < argv.length; index += 2) {
    const flag = argv[index];
    const value = argv[index + 1];
    if (value === undefined) throw new speakers.SpeakerCasesError(`${flag} needs a value`);
    if (flag === '--item') options.items.push(value);
    else if (names[flag]) options[names[flag]] = value;
    else throw new speakers.SpeakerCasesError(`unknown option ${flag}`);
  }
  for (const key of ['vsift', 'media', 'work', 'report', 'ffmpeg', 'ffprobe', ...(options.controlVsift ? ['controlVsift'] : [])]) {
    if (!options[key] || !path.isAbsolute(options[key])) throw new speakers.SpeakerCasesError(`--${key.replace(/[A-Z]/g, (c) => `-${c.toLowerCase()}`)} must be an absolute path`);
  }
  if (options.items.length === 0) throw new speakers.SpeakerCasesError('name at least one item with --item');
  return options;
}

function digestOf(file, algorithm) {
  const hash = crypto.createHash(algorithm);
  const descriptor = fs.openSync(file, 'r');
  try {
    const buffer = Buffer.alloc(1 << 20);
    let read;
    while ((read = fs.readSync(descriptor, buffer, 0, buffer.length, null)) > 0) hash.update(buffer.subarray(0, read));
  } finally {
    fs.closeSync(descriptor);
  }
  return hash.digest('hex');
}

/**
 * Runs one `vsift` with its own per-user folders and an empty PATH, so the
 * managed tools alone serve it, and returns its answer, timed. The log line
 * carries the exit, the failure code and the remediation, never the output.
 */
function runner(vsift, user, log) {
  const env = { ...process.env, PATH: '', LOCALAPPDATA: user, APPDATA: path.join(user, 'roaming'), XDG_CONFIG_HOME: path.join(user, 'config'),
    XDG_CACHE_HOME: path.join(user, 'cache'), XDG_DATA_HOME: path.join(user, 'data'), HOME: user };
  return (step, args, { root = null } = {}) => {
    const full = [...(root ? ['--session-root', root] : []), ...args, '--json'];
    const started = process.hrtime.bigint();
    const result = childProcess.spawnSync(vsift, full, { encoding: 'utf8', env, input: '', maxBuffer: 1 << 29, timeout: STEP_TIMEOUT_MS, windowsHide: true });
    const seconds = Number(process.hrtime.bigint() - started) / 1e9;
    let json = null;
    try {
      json = JSON.parse(result.stdout);
    } catch {
      json = null;
    }
    const failure = speakers.failureOf(json);
    log(`  ${step}: exit ${result.status} in ${seconds.toFixed(1)} s${failure.code ? ` (${failure.code})` : ''}`);
    for (const summary of failure.remediation) log(`    remediation: ${summary}`);
    return { step, exit: result.status, seconds, json, stdout: result.stdout || '' };
  };
}

const spawnTool = (program, args) => {
  const result = childProcess.spawnSync(program, args, { encoding: 'utf8', maxBuffer: 1 << 24, windowsHide: true });
  return { status: result.status, stdout: result.stdout || '' };
};

function probeDurationUs(ffprobe, file) {
  const probed = spawnTool(ffprobe, ['-v', 'error', '-show_entries', 'format=duration', '-of', 'default=noprint_wrappers=1:nokey=1', file]);
  const duration = Number(probed.stdout.trim());
  if (probed.status !== 0 || !Number.isFinite(duration) || duration <= 0) throw new speakers.SpeakerCasesError('FFprobe could not read a recording\'s duration');
  return Math.round(duration * speakers.SECOND);
}

/** One binary's setup: the door, then `setup check`. */
function setUp(role, binary, runFolder, log) {
  const user = path.join(runFolder, role, 'user');
  fs.mkdirSync(user, { recursive: true });
  const line = childProcess.spawnSync(binary, ['--version'], { encoding: 'utf8' }).stdout.trim();
  // The commit's build carries main's version until the release bumps it, so it is named as the build.
  const version = role === 'under_test' ? `${line} (this commit's build)` : line;
  const run = runner(binary, user, log);
  log(`setup (${role}, ${version})`);
  const door = run('setup door', [...speakers.SETUP_DOOR_ARGUMENTS]);
  const check = run('setup check', ['setup', 'check']);
  return { role, version, sha256: digestOf(binary, 'sha256'), run, setup: speakers.judgeSetup(door, check) };
}

function shortCommand(entry, run) {
  const what = entry.cut_seconds === null ? entry.item_id : `${entry.item_id} cut ${entry.cut_seconds} s`;
  return run.range === null ? `${what} whole` : `${what} --from ${run.range.from_us} --to ${run.range.to_us}`;
}

/** Opens one recording with one binary, transcribes it whole, then labels each range of the plan. */
function labelRecording({ binary, entry, runs, file, durationUs, runFolder, resultsFolder }) {
  const root = speakers.prepareSessionRoot(path.join(runFolder, binary.role, entry.label), (folder) => fs.mkdirSync(folder, { recursive: true }));
  const at = (step, args) => binary.run(step, args, { root });
  const row = (run, verdict, extra = {}) => ({ role: binary.role, version: binary.version, case: run.case, item_id: entry.item_id,
    recording: entry.label, command: shortCommand(entry, run), note: run.note, verdict, ...extra });
  const failedBefore = (step, answer) => {
    const failure = speakers.failureOf(answer.json);
    const verdict = { passed: false, findings: [`${step} exited ${answer.exit}${failure.code ? ` with ${failure.code}` : ''}`], exit: answer.exit,
      status: (answer.json && answer.json.status) || null, code: failure.code, remediation: failure.remediation, labels: 0, diarized_range: null };
    return runs.map((run) => row(run, verdict));
  };

  const ingest = at('ingest', ['ingest', file]);
  const session = ingest.json && ingest.json.data && ingest.json.data.session_id;
  if (ingest.exit !== 0 || typeof session !== 'string') return failedBefore('ingest', ingest);
  const transcribed = at('transcript retranscribe (whole)', ['transcript', 'retranscribe', session]);
  if (transcribed.exit !== 0) return failedBefore('transcript retranscribe', transcribed);

  const rows = [];
  for (const run of runs) {
    const answer = at(`transcript speakers (${run.label === 'whole' ? 'whole' : run.label})`, speakers.speakersArguments(session, run.range));
    const name = `${binary.role === 'control' ? 'control-' : ''}${entry.label}-speakers-${run.label}.json`;
    fs.writeFileSync(path.join(resultsFolder, name), answer.stdout);
    const verdict = speakers.judgeSpeakers(answer, { range: run.range, duration_us: durationUs });
    let tail = null;
    if (binary.role === 'under_test' && run.range === null && entry.cut_seconds !== null) {
      // Case 1b: does the last segment, which ends mid-speech, carry a label? Recorded, never a failure.
      const window = speakers.tailRange(durationUs);
      const got = at('transcript get (tail)', ['transcript', 'get', session, '--from', String(window.from_us), '--to', String(window.to_us), '--limit', '100']);
      tail = got.exit === 0 ? speakers.lastSegmentLabel(got.json) : null;
    }
    rows.push(row(run, verdict, { result_file: name, ...(tail ? { tail } : {}) }));
  }
  return rows;
}

function main() {
  const options = parseArguments(process.argv.slice(2));
  const log = (line) => process.stdout.write(`${line}\n`);
  const manifest = media.readManifest(path.resolve(options.manifest));
  const items = media.selectApproved(manifest, options.items);
  for (const item of items) {
    if (item.private) throw new speakers.SpeakerCasesError(`${item.id}: the speakers mode runs public items only`);
  }
  const files = new Map();
  for (const item of items) {
    const file = path.join(options.media, item.id, item.file_name);
    const exists = fs.existsSync(file);
    const state = campaign.mediaState(item, { exists, size: exists ? fs.statSync(file).size : null, digest: (algorithm) => digestOf(file, algorithm) });
    if (state !== 'ready') throw new speakers.SpeakerCasesError(`${item.id}: the media file is ${state}; the speakers mode needs every item it names, fetched and matching its pin`);
    files.set(item.id, file);
  }

  const started = new Date();
  const runFolder = path.join(options.work, `speakers-${started.toISOString().replace(/[:.]/g, '-')}`);
  fs.mkdirSync(runFolder, { recursive: false });
  const resultsFolder = path.join(options.report, 'speakers');
  fs.mkdirSync(resultsFolder, { recursive: true });

  const binaries = [setUp('under_test', options.vsift, runFolder, log)];
  if (options.controlVsift) binaries.push(setUp('control', options.controlVsift, runFolder, log));
  for (const binary of binaries) {
    if (!binary.setup.passed) log(`setup (${binary.role}) not ready: ${binary.setup.findings.join('; ')}`);
  }

  const rows = [];
  const plan = speakers.planCases(items.map((item) => item.id));
  for (const entry of plan) {
    let file = files.get(entry.item_id);
    if (entry.cut_seconds !== null) {
      const destination = path.join(runFolder, 'cuts', `${entry.label}${path.extname(file)}`);
      fs.mkdirSync(path.dirname(destination), { recursive: true });
      const cut = measure.cutPrefix({ ffmpeg: options.ffmpeg, ffprobe: options.ffprobe, source: file, destination, seconds: entry.cut_seconds, spawn: spawnTool, remove: (target) => fs.rmSync(target, { force: true }) });
      log(`${entry.label}: cut by ${cut.method}, ${cut.duration_s.toFixed(1)} s`);
      file = destination;
    }
    const durationUs = probeDurationUs(options.ffprobe, file);
    for (const binary of binaries) {
      if (!binary.setup.passed) continue;
      const runs = binary.role === 'control' ? entry.runs.filter((run) => run.control) : entry.runs;
      if (runs.length === 0) continue;
      log(`${entry.label} (${binary.role})`);
      rows.push(...labelRecording({ binary, entry, runs, file, durationUs, runFolder, resultsFolder }));
    }
  }

  const record = {
    schema: 'vsift-p14-speakers/1',
    under_test: { version: binaries[0].version, sha256: binaries[0].sha256 },
    control: binaries[1] ? { version: binaries[1].version, sha256: binaries[1].sha256 } : null,
    started: started.toISOString(),
    finished: new Date().toISOString(),
    items: items.map((item) => ({ id: item.id, title: item.title, attribution: item.attribution, sha256: item.sha256 })),
    setup: Object.fromEntries(binaries.map((binary) => [binary.role, binary.setup])),
    rows,
  };
  record.passed = speakers.runPassed(record);
  fs.writeFileSync(path.join(resultsFolder, 'speakers.json'), `${JSON.stringify(record, null, 2)}\n`);
  fs.writeFileSync(path.join(resultsFolder, 'summary.md'), speakers.markdown(record));
  for (const row of rows.filter((entry) => entry.role === 'under_test' && !entry.verdict.passed)) {
    log(`FAIL ${row.case} ${row.command}: ${row.verdict.findings.join('; ')}`);
  }
  log(record.passed ? 'every row of the version under test passed' : 'at least one row of the version under test failed (see summary.md)');
  return record.passed ? 0 : 1;
}

if (require.main === module) {
  try {
    process.exitCode = main();
  } catch (error) {
    process.stderr.write(`${error instanceof media.RealMediaError ? `${error.code}: ` : ''}${error && error.message}\n`);
    process.exitCode = 2;
  }
}

module.exports = { parseArguments };
