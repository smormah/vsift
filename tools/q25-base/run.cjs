#!/usr/bin/env node
'use strict';

// THROWAWAY BRANCH ONLY (story Q25, never merged). One speech model on whole real
// recordings, r0-v2 (main at 4765766c) against r0-v3 (pull request 741), on one
// hosted runner. Counts and times only: no word of a transcript is printed or
// kept. Three runs an item: whole with each binary, and r0-v2 again with its
// chunks cut half a step later, in a session of its own.
//
//   node run.cjs --before <vsift> --after <vsift> --media <dir> --work <dir>
//     --ffmpeg <exe> --ffprobe <exe> --whisper <exe> --model <file>
//     --profile <base|small> --budget-minutes <n> --items RM05,RM11,RM03,RM09

const childProcess = require('node:child_process');
const crypto = require('node:crypto');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const media = require('../p14-campaigns/lib/real-media.cjs');
const campaign = require('../p14-campaigns/lib/real-media-campaign.cjs');
const { compareItem, lines, SECOND } = require('./compare.cjs');

const HALF_STEP_US = 12.5 * SECOND;
/** RM11's reference was confirmed by the maintainer's listening on 2026-11-18; its first 9:26 are music (the manifest's note). */
const REFERENCES = {
  RM11: () => ({ ...JSON.parse(fs.readFileSync(path.join(__dirname, '..', 'p16_speakers_rm11_reference.json'), 'utf8')), no_speech_us: [{ from_us: 0, to_us: 566 * SECOND }] }),
};

function parse(argv) {
  const options = {};
  for (let index = 0; index < argv.length; index += 2) options[argv[index].replace(/^--/, '')] = argv[index + 1];
  for (const name of ['before', 'after', 'media', 'work', 'ffmpeg', 'ffprobe', 'whisper', 'model']) {
    if (!options[name] || !path.isAbsolute(options[name])) throw new Error(`--${name} must be an absolute path`);
  }
  options.items = String(options.items || '').split(',').filter(Boolean);
  options.budgetSeconds = Number(options['budget-minutes']) * 60;
  if (!['base', 'small'].includes(options.profile)) throw new Error('--profile is base or small');
  if (options.items.length === 0 || !(options.budgetSeconds > 0)) throw new Error('--items and --budget-minutes are needed');
  return options;
}

/** Runs one binary with per-user folders of its own; prints the step, its exit and its time. */
function runner(vsift, user, name) {
  fs.mkdirSync(user, { recursive: true });
  const env = { ...process.env, LOCALAPPDATA: user, APPDATA: path.join(user, 'roaming'), XDG_CONFIG_HOME: path.join(user, 'config'),
    XDG_CACHE_HOME: path.join(user, 'cache'), XDG_DATA_HOME: path.join(user, 'data'), HOME: user };
  return (step, args, { root = null } = {}) => {
    const started = process.hrtime.bigint();
    const result = childProcess.spawnSync(vsift, [...(root ? ['--session-root', root] : []), ...args, '--json'], { encoding: 'utf8', env, maxBuffer: 1 << 29 });
    const seconds = Number(process.hrtime.bigint() - started) / 1e9;
    let json = null;
    try { json = JSON.parse(result.stdout); } catch { json = null; }
    if (!step.startsWith('transcript get')) console.log(`Q25 step ${name}: ${step}: exit ${result.status} in ${seconds.toFixed(1)} s${json && json.error ? ` (${json.error.code})` : ''}`);
    return { step, exit: result.status, seconds, json };
  };
}

/**
 * A stand-in for whisper-cli that writes `first <chunk>` or `second <chunk>` to
 * `log` and then becomes the real one (the campaign's decoding counter, with the
 * chunk's number, read from the name of the file vsift gives it). Shell built-ins
 * only: vsift starts the recogniser with an empty environment.
 */
function decodingLogScript(whisper, log) {
  for (const value of [whisper, log]) if (!value.startsWith('/') || /['\n\r]/.test(value)) throw new Error('absolute POSIX paths without quotes only');
  return ['#!/bin/sh', 'decoding=', 'chunk=', 'previous=', 'for argument in "$@"; do',
    '  if [ "$argument" = "-m" ] && [ -z "$decoding" ]; then decoding=first; fi',
    '  if [ "$previous" = "-et" ] && [ "$argument" = "2.80" ]; then decoding=second; fi',
    '  if [ "$previous" = "-of" ]; then chunk=${argument##*/chunk-}; chunk=${chunk%%[!0-9]*}; fi',
    '  previous=$argument', 'done',
    `if [ -n "$decoding" ]; then echo "$decoding $chunk" >> '${log}'; fi`, `exec '${whisper}' "$@"`, ''].join('\n');
}

/** The chunks a run decoded a second time, from the lines the stand-in wrote. */
function secondDecodings(text) {
  return text.split('\n').filter((line) => line.startsWith('second ')).map((line) => Number(line.slice(7)));
}

/** One transcription in a fresh session, and every segment and the coverage it reads back. */
function transcribe(run, file, root, fromUs, toUs) {
  const at = (step, args) => run(step, args, { root });
  const ingest = at('ingest', ['ingest', file]);
  const session = ingest.json && ingest.json.data && ingest.json.data.session_id;
  if (!session) throw new Error('ingest gave no session');
  const range = fromUs === null ? [] : ['--from', String(fromUs), '--to', String(toUs)];
  const answer = at(`transcribe ${fromUs === null ? 'whole' : 'shifted'}`, ['transcript', 'retranscribe', session, ...range]);
  const revision = answer.json && answer.json.data && answer.json.data.revision;
  if (!revision) throw new Error('the transcription gave no revision');
  const heard = revision.local_asr.covered_range;
  const read = campaign.allSegments(at, session, revision.revision_id, heard.to_us);
  if (read.failed) throw new Error('a page of the transcript could not be read');
  const coverage = read.first.json.data.transcript_coverage;
  if (coverage.ranges_truncated) console.log('Q25 WARNING the coverage lists were cut: a wordless figure may be too low');
  return { segments: read.segments, coverage, from_us: heard.from_us, to_us: heard.to_us, seconds: answer.seconds, profile: revision.local_asr.decoding_profile, model: revision.local_asr.model_profile,
    chunks: revision.local_asr.chunk_count, status: answer.json.status };
}

function measure(item, file, runs, folder, profile = 'base', decoded = () => null) {
  decoded();
  const before = { ...transcribe(runs.before, file, path.join(folder, 'before'), null, null), second: decoded() };
  const after = { ...transcribe(runs.after, file, path.join(folder, 'after'), null, null), second: decoded() };
  if (before.profile !== 'r0-v2' || after.profile !== 'r0-v3' || before.model !== profile || after.model !== profile) throw new Error('a run used another profile or model than it should');
  const shifted = { ...transcribe(runs.before, file, path.join(folder, 'shifted'), HALF_STEP_US, before.to_us), second: decoded() };
  for (const [name, one] of [['r0-v2', before], ['r0-v3', after], ['shifted-r0-v2', shifted]]) {
    console.log(`Q25 ${item.id} run ${name} seconds=${one.seconds.toFixed(1)} rtf=${(one.seconds / ((one.to_us - one.from_us) / SECOND)).toFixed(3)} chunks=${one.chunks} segments=${one.segments.length} status=${one.status} heard=${one.from_us / SECOND}-${one.to_us / SECOND}${one.second ? ` decoded-twice=${one.second.length === 0 ? 'none' : one.second.join(',')}` : ''}`);
  }
  const reference = REFERENCES[item.id] ? REFERENCES[item.id]() : null;
  return compareItem({ before, after, shifted, reference });
}

function main(options) {
  const started = Date.now();
  const elapsed = () => (Date.now() - started) / 1000;
  const manifest = media.readManifest(path.join(__dirname, '..', 'p14-campaigns', 'real-media', 'manifest.json'));
  console.log(`Q25 runner ${JSON.stringify(campaign.runnerIdentity({ cpus: os.cpus(), cpuinfo: process.platform === 'linux' ? fs.readFileSync('/proc/cpuinfo', 'utf8') : null }))}`);
  const log = path.join(options.work, 'decodings.log');
  const script = path.join(options.work, 'whisper-cli');
  fs.writeFileSync(log, '');
  fs.writeFileSync(script, decodingLogScript(options.whisper, log), { mode: 0o755 });
  // What was decoded twice since the last call.
  const decoded = () => { const text = fs.readFileSync(log, 'utf8'); fs.writeFileSync(log, ''); return secondDecodings(text); };
  const runs = {};
  for (const name of ['before', 'after']) {
    console.log(`Q25 binary ${name} ${childProcess.spawnSync(options[name], ['--version'], { encoding: 'utf8' }).stdout.trim()}`);
    runs[name] = runner(options[name], path.join(options.work, `user-${name}`), name);
    const setup = campaign.setup(runs[name], { ...options, whisper: script });
    if (!setup.passed) throw new Error(`setup of ${name} is not ready: ${setup.findings.length} finding(s)`);
  }
  let spent = 0;
  let audio = 0;
  let failed = 0;
  for (const id of options.items) {
    const [item] = media.selectApproved(manifest, [id]);
    // Until an item has been timed, three runs at 0.4 of real time are assumed.
    const expected = item.media.duration_s * (audio > 0 ? spent / audio : 1.2) * 1.1;
    if (elapsed() + expected > options.budgetSeconds) {
      console.log(`Q25 ${id} NOT RUN: it needs about ${Math.round(expected / 60)} min and ${Math.round((options.budgetSeconds - elapsed()) / 60)} are left`);
      continue;
    }
    const file = path.join(options.media, item.id, item.file_name);
    const digest = crypto.createHash('sha256').update(fs.readFileSync(file)).digest('hex');
    if (digest !== item.sha256) throw new Error(`${id} differs from its pin`);
    const folder = path.join(options.work, id);
    fs.mkdirSync(folder);
    const from = elapsed();
    try {
      for (const line of lines(id, measure(item, file, runs, folder, options.profile, decoded))) console.log(line);
    } catch (error) {
      failed += 1;
      console.log(`Q25 ${id} FAILED: ${error.message}`);
    }
    spent += elapsed() - from;
    audio += item.media.duration_s;
  }
  console.log(`Q25 done in ${Math.round(elapsed() / 60)} min`);
  return failed === 0 ? 0 : 1;
}

if (require.main === module) process.exitCode = main(parse(process.argv.slice(2)));
module.exports = { measure, transcribe, decodingLogScript, secondDecodings };
