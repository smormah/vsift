#!/usr/bin/env node
'use strict';

// THROWAWAY BRANCH ONLY (story Q25, never merged). One speech model, `before`
// (main at 53a5920f, decoding profile r0-v2) against `after` (pull request 741,
// r0-v3: a third, guarded decoding as a second opinion on a loop), on one hosted
// runner. Counts and times only: no word of a transcript is printed, and what
// the recogniser wrote stays in the job's temporary folder.
//
//   node second-opinion.cjs --before <vsift> --after <vsift> --media <dir>
//     --work <dir> --ffmpeg <exe> --ffprobe <exe> --whisper <exe> --model <file>
//     --profile <base|small> (--item RM05 | --noise <clip,clip,...>)
//
// The pass rules are the planner's of 2026-12-22, fixed before any run.

const childProcess = require('node:child_process');
const crypto = require('node:crypto');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const media = require('../p14-campaigns/lib/real-media.cjs');
const campaign = require('../p14-campaigns/lib/real-media-campaign.cjs');
const checks = require('../p14-campaigns/lib/real-media-checks.cjs');

const SECOND = 1_000_000;
const CHUNK_STEP_US = 25 * SECOND;
const CHUNK_WINDOW_US = 30 * SECOND;
const PROFILES = { before: 'r0-v2', after: 'r0-v3' };
/** Where the loops this change is for were written: none of it may be left. */
const MUST_BE_EMPTY = { RM03: { from_us: 80 * SECOND, to_us: 100 * SECOND }, RM05: { from_us: 0, to_us: 25 * SECOND } };
const NOISE_LIMIT = { base: 5 };

// ---- the reading rule, as crates/vsift-domain/src/search/repetition.rs and asr.rs have it

const wordsOf = (text) => String(text).split(/\s+/u).map((word) => word.replace(/[^\p{Alphabetic}\p{N}]/gu, '').toLowerCase()).filter(Boolean);

function sameWords(one, other) {
  if (one.length !== other.length) return false;
  const different = one.filter((word, index) => word !== other[index]).length;
  return different === 0 || (different === 1 && one.length >= 4 && one[0] === other[0] && one[one.length - 1] === other[other.length - 1]);
}

function wordsLoop(words) {
  for (let unit = 1; unit <= 4; unit += 1) {
    let streak = 0;
    for (let index = 0; index + unit < words.length; index += 1) {
      streak = words[index] === words[index + unit] ? streak + 1 : 0;
      if (Math.floor((streak + unit) / unit) >= 8 && (streak + unit) * 2 >= words.length) return true;
    }
  }
  return false;
}

/** Which segments (`{ words }`, in order) the rule flags. */
function flags(segments) {
  const flagged = segments.map((segment) => wordsLoop(segment.words));
  let start = 0;
  while (start < segments.length) {
    if (segments[start].words.length === 0) { start += 1; continue; }
    let end = start + 1;
    while (end < segments.length && sameWords(segments[start].words, segments[end].words)) end += 1;
    if (end - start >= 3) flagged.fill(true, start, end);
    start = end;
  }
  return flagged;
}

// ---- ranges

const overlap = (a, b) => Math.max(0, Math.min(a.to_us, b.to_us) - Math.max(a.from_us, b.from_us));
const length = (ranges) => ranges.reduce((total, range) => total + range.to_us - range.from_us, 0);
const covered = (range, ranges) => checks.mergeRanges(ranges).reduce((total, other) => total + overlap(range, other), 0);

function without(ranges, holes) {
  const cut = checks.mergeRanges(holes);
  return checks.mergeRanges(ranges).flatMap((range) => {
    const left = [];
    let from = range.from_us;
    for (const hole of cut) {
      if (hole.to_us <= from || hole.from_us >= range.to_us) continue;
      if (hole.from_us > from) left.push({ from_us: from, to_us: hole.from_us });
      from = Math.max(from, hole.to_us);
    }
    if (from < range.to_us) left.push({ from_us: from, to_us: range.to_us });
    return left;
  });
}

const count = (segments) => segments.reduce((total, segment) => total + segment.words.length, 0);
/** The words of `segments` inside `ranges`, each word's time spread evenly over its segment. */
const wordsWithin = (segments, ranges) => segments.reduce((total, segment) => total + segment.words.filter((word, index) => {
  const at = segment.from_us + ((segment.to_us - segment.from_us) / segment.words.length) * (index + 0.5);
  return ranges.some((range) => at >= range.from_us && at < range.to_us);
}).length, 0);

const s = (us) => (us / SECOND).toFixed(2);
const times = (ranges) => (ranges.length === 0 ? 'none' : ranges.map((range) => `${s(range.from_us)}-${s(range.to_us)}`).join(','));

// ---- what one decoding of a chunk wrote

/**
 * A stand-in for whisper-cli: it runs the real one and keeps a copy of what it
 * wrote as `<chunk>-<decoding>.json` in `folder`, then ends as the real one did.
 * vsift starts the recogniser with an empty environment, so `cp` is named in full.
 */
function recordingScript(whisper, folder) {
  for (const value of [whisper, folder]) if (!value.startsWith('/') || /['\n\r]/.test(value)) throw new Error('absolute POSIX paths without quotes only');
  return ['#!/bin/sh', 'decoding=', 'base=', 'previous=', 'for argument in "$@"; do',
    '  if [ "$argument" = "-m" ] && [ -z "$decoding" ]; then decoding=first; fi',
    '  if [ "$previous" = "-et" ] && [ "$argument" = "2.80" ]; then decoding=second; fi',
    '  if [ "$argument" = "-nth" ]; then decoding=guarded; fi',
    '  if [ "$previous" = "-of" ]; then base=$argument; fi',
    '  previous=$argument', 'done',
    `if [ -z "$decoding" ]; then exec '${whisper}' "$@"; fi`,
    `'${whisper}' "$@"`, 'code=$?',
    'chunk=${base##*/chunk-}',
    `if [ -f "$base.json" ]; then /bin/cp "$base.json" '${folder}'/"$chunk-$decoding.json"; else : > '${folder}'/"$chunk-$decoding.failed"; fi`,
    'exit $code', ''].join('\n');
}

/** The segments of one kept answer, in the recording's time. */
function readAnswer(file, chunk) {
  const start = chunk * CHUNK_STEP_US;
  return JSON.parse(fs.readFileSync(file, 'utf8')).transcription.map((segment) => ({
    from_us: start + segment.offsets.from * 1000,
    to_us: Math.min(start + segment.offsets.to * 1000, start + CHUNK_WINDOW_US),
    words: wordsOf(segment.text),
  })).filter((segment) => segment.to_us > segment.from_us);
}

/** Every chunk decoded more than once: `{ chunk, first, second, guarded }`; a decoding is null when not asked for, 'failed' when it wrote nothing at all. */
function repeatedChunks(folder) {
  const names = fs.readdirSync(folder);
  const answer = (id, decoding) => {
    if (names.includes(`${id}-${decoding}.json`)) return readAnswer(path.join(folder, `${id}-${decoding}.json`), Number(id));
    return names.includes(`${id}-${decoding}.failed`) ? 'failed' : null;
  };
  const ids = [...new Set(names.map((name) => name.slice(0, name.indexOf('-'))))].sort();
  return ids.map((id) => ({ chunk: Number(id), first: answer(id, 'first'), second: answer(id, 'second'), guarded: answer(id, 'guarded') }));
}

/** One flagged chunk's outcomes, judged as the domain does, from what each decoding wrote. */
function judgeChunk({ chunk, first, second, guarded }) {
  if (!Array.isArray(first)) return { chunk, unread: true };
  const marked = flags(first);
  const loops = first.filter((segment, index) => marked[index]);
  const beside = first.filter((segment, index) => !marked[index] && segment.words.length > 0);
  const over = (answer) => answer.filter((segment) => segment.words.length > 0 && loops.some((loop) => overlap(loop, segment) > 0));
  const outcome = (answer) => (Array.isArray(answer) ? { words: count(answer), flagged: count(answer.filter((segment, index) => flags(answer)[index])), over_loop: count(over(answer)) } : answer);
  const told = { chunk, loop: checks.mergeRanges(loops), first: { words: count(first), flagged: count(loops) }, second: outcome(second), guarded: outcome(guarded) };
  const keepsSecond = loops.length > 0 && Array.isArray(second) && told.second.flagged === 0 && told.second.over_loop === 0;
  told.r0v2 = loops.length === 0 ? 'no-loop' : keepsSecond ? 'second-kept' : 'loop-stays';
  told.r0v3 = told.r0v2 !== 'loop-stays' ? told.r0v2 : Array.isArray(guarded) && told.guarded.over_loop === 0 ? 'loop-dropped' : 'loop-stays';
  if (keepsSecond) {
    const lost = without(beside, second.filter((segment) => segment.words.length > 0));
    told.beside = { ranges: lost, words: wordsWithin(beside, lost), first_words: count(beside), second_words: count(second) };
  }
  return told;
}

// ---- the two transcripts

const readable = (segment) => ({ from_us: segment.start_us, to_us: segment.end_us, words: wordsOf(segment.text), flagged: segment.repetition_suspected === true, chunk: segment.alignment ? segment.alignment.chunk_index : null });
const key = (segment) => `${segment.from_us}-${segment.to_us}-${segment.words.join(' ')}`;

/** The segments only one of the two transcripts has (one that lost or gained a word at a seam is in both lists). */
function differences(before, after) {
  const only = (from, to) => {
    const left = new Map();
    for (const segment of to) left.set(key(segment), (left.get(key(segment)) || 0) + 1);
    return from.filter((segment) => {
      const have = left.get(key(segment)) || 0;
      if (have > 0) left.set(key(segment), have - 1);
      return have === 0 && segment.words.length > 0;
    });
  };
  return { gone: only(before, after), new: only(after, before) };
}

/** The lines of one recording and whether each pass rule holds. */
function compare(id, before, after, chunks) {
  const out = [];
  const one = { before: before.segments.map(readable), after: after.segments.map(readable) };
  const changed = differences(one.before, one.after);
  // A dropped loop is judged in its chunk, where the reading rule sees every copy.
  const dropped = chunks.filter((chunk) => chunk.r0v3 === 'loop-dropped');
  const isLoop = (segment) => segment.flagged || dropped.some((chunk) => chunk.chunk === segment.chunk && overlap({ from_us: segment.from_us, to_us: segment.to_us }, { from_us: chunk.loop[0].from_us, to_us: chunk.loop[chunk.loop.length - 1].to_us }) > 0);
  const speech = changed.gone.filter((segment) => !segment.flagged);
  out.push(`words before=${count(one.before)} after=${count(one.after)}; flagged before=${count(one.before.filter((segment) => segment.flagged))} after=${count(one.after.filter((segment) => segment.flagged))}`);
  out.push(`GONE flagged-words=${count(changed.gone.filter((segment) => segment.flagged))} at=${times(checks.mergeRanges(changed.gone.filter((segment) => segment.flagged)))}`);
  for (const segment of speech) out.push(`GONE-NOT-FLAGGED chunk=${segment.chunk} ${s(segment.from_us)}-${s(segment.to_us)} words=${segment.words.length} part-of-a-dropped-loop-in-its-chunk=${isLoop(segment)}`);
  for (const segment of changed.new) out.push(`NEW chunk=${segment.chunk} ${s(segment.from_us)}-${s(segment.to_us)} words=${segment.words.length} flagged=${segment.flagged}`);
  for (const name of ['untranscribed_ranges', 'wordless_ranges', 'no_speech_ranges']) {
    const [was, is] = [before.coverage[name] || [], after.coverage[name] || []];
    out.push(`COVERAGE ${name} before=${s(length(was))} s after=${s(length(is))} s added=${times(without(is, was))} gone=${times(without(was, is))}`);
  }
  const rules = { 'only flagged words differ': speech.length === 0 && changed.new.length === 0 };
  if (MUST_BE_EMPTY[id]) {
    const left = wordsWithin(one.after, [MUST_BE_EMPTY[id]]);
    out.push(`LOOP-PLACE ${times([MUST_BE_EMPTY[id]])} words before=${wordsWithin(one.before, [MUST_BE_EMPTY[id]])} after=${left}`);
    rules[`no word at ${times([MUST_BE_EMPTY[id]])}`] = left === 0;
  }
  if (id === 'RM11') rules['the transcript is identical'] = changed.gone.length === 0 && changed.new.length === 0 && one.before.length === one.after.length;
  return { out, rules };
}

/** The lines about each chunk decoded more than once, for the run they were written in. */
function chunkLines(name, chunks, coverage) {
  const told = (answer) => (answer === null ? 'not-asked' : answer === 'failed' ? 'failed' : `words:${answer.words},flagged:${answer.flagged},over-the-loop:${answer.over_loop}`);
  const out = [];
  for (const chunk of chunks) {
    if (chunk.unread) { out.push(`FLAGGED-CHUNK ${name} ${chunk.chunk} UNREAD`); continue; }
    const kept = name === 'before' ? chunk.r0v2 : chunk.r0v3;
    out.push(`FLAGGED-CHUNK ${name} ${chunk.chunk} loop=${times(chunk.loop)} first=words:${chunk.first.words},flagged:${chunk.first.flagged} second=${told(chunk.second)} guarded=${told(chunk.guarded)} outcome=${kept}`);
    if (chunk.beside) {
      const listed = chunk.beside.ranges.reduce((total, range) => total + covered(range, coverage.untranscribed_ranges || []), 0);
      out.push(`BESIDE-THE-LOOP ${name} ${chunk.chunk} lost=${s(length(chunk.beside.ranges))} s listed-as-untranscribed=${s(listed)} s words=${chunk.beside.words} of the first answer's ${chunk.beside.first_words}, the second answer has ${chunk.beside.second_words}; at=${times(chunk.beside.ranges)}`);
    }
  }
  const kept = chunks.filter((chunk) => chunk.beside);
  out.push(`BESIDE-THE-LOOP ${name} TOTAL chunks=${kept.length} lost=${s(kept.reduce((total, chunk) => total + length(chunk.beside.ranges), 0))} s words=${kept.reduce((total, chunk) => total + chunk.beside.words, 0)}`);
  return out;
}

// ---- running

function parse(argv) {
  const options = {};
  for (let index = 0; index < argv.length; index += 2) options[argv[index].replace(/^--/, '')] = argv[index + 1];
  for (const name of ['before', 'after', 'media', 'work', 'ffmpeg', 'ffprobe', 'whisper', 'model']) {
    if (!options[name] || !path.isAbsolute(options[name])) throw new Error(`--${name} must be an absolute path`);
  }
  if (!['base', 'small'].includes(options.profile)) throw new Error('--profile is base or small');
  if (Boolean(options.item) === Boolean(options.noise)) throw new Error('name either --item or --noise');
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

/** One whole transcription in a fresh session, with every segment and the coverage read back. */
function transcribe(run, file, root) {
  const at = (step, args) => run(step, args, { root });
  const ingest = at('ingest', ['ingest', file]);
  const session = ingest.json && ingest.json.data && ingest.json.data.session_id;
  if (!session) throw new Error('ingest gave no session');
  const answer = at('transcribe', ['transcript', 'retranscribe', session]);
  const revision = answer.json && answer.json.data && answer.json.data.revision;
  if (!revision) throw new Error('the transcription gave no revision');
  const heard = revision.local_asr.covered_range;
  const read = campaign.allSegments(at, session, revision.revision_id, heard.to_us);
  if (read.failed) throw new Error('a page of the transcript could not be read');
  const coverage = read.first.json.data.transcript_coverage;
  if (coverage.ranges_truncated) console.log('Q25 WARNING the coverage lists were cut');
  return { segments: read.segments, coverage, to_us: heard.to_us, seconds: answer.seconds, profile: revision.local_asr.decoding_profile, model: revision.local_asr.model_profile, chunks: revision.local_asr.chunk_count, threads: revision.local_asr.threads, status: answer.json.status };
}

/** One recording or clip with both binaries. */
function both(id, file, runs, options, folder) {
  const told = {};
  for (const name of ['before', 'after']) {
    fs.rmSync(options.answers, { recursive: true, force: true });
    fs.mkdirSync(options.answers);
    const run = transcribe(runs[name], file, path.join(folder, name));
    if (run.profile !== PROFILES[name] || run.model !== options.profile) throw new Error(`the ${name} run used another profile or model than it should`);
    const all = repeatedChunks(options.answers);
    if (all.length === 0 && run.status !== 'complete') console.log(`Q25 ${id} WARNING no answer of the ${name} run was kept`);
    // The harness's copy of the reading rule must ask for a second decoding exactly where vsift did.
    const wrong = all.filter((chunk) => Array.isArray(chunk.first) && flags(chunk.first).includes(true) !== (chunk.second !== null)).map((chunk) => chunk.chunk);
    if (wrong.length > 0) console.log(`Q25 ${id} WARNING the harness's loop rule differs from vsift's in the ${name} run at chunks ${wrong.join(',')}: read their lines with care`);
    const chunks = all.filter((chunk) => chunk.second !== null).map(judgeChunk);
    console.log(`Q25 ${id} run ${name} profile=${run.profile} seconds=${run.seconds.toFixed(1)} rtf=${(run.seconds / (run.to_us / SECOND)).toFixed(3)} threads=${run.threads} chunks=${run.chunks} answers=${all.length} second=${chunks.length} guarded=${all.filter((chunk) => chunk.guarded !== null).length} segments=${run.segments.length} status=${run.status}`);
    for (const line of chunkLines(name, chunks, run.coverage)) console.log(`Q25 ${id} ${line}`);
    told[name] = { ...run, repeated: chunks };
  }
  return told;
}

function report(id, rules) {
  for (const [rule, holds] of Object.entries(rules)) console.log(`Q25 ${id} RULE ${holds ? 'holds' : 'BROKEN'}: ${rule}`);
  console.log(`Q25 ${id} OUTCOME ${Object.values(rules).every(Boolean) ? 'PASSES' : 'FAILS'}`);
}

function main(options) {
  options.answers = path.join(options.work, 'answers');
  console.log(`Q25 runner ${JSON.stringify(campaign.runnerIdentity({ cpus: os.cpus(), cpuinfo: process.platform === 'linux' ? fs.readFileSync('/proc/cpuinfo', 'utf8') : null }))}`);
  const script = path.join(options.work, 'whisper-cli');
  fs.mkdirSync(options.answers);
  fs.writeFileSync(script, recordingScript(options.whisper, options.answers), { mode: 0o755 });
  const runs = {};
  for (const name of ['before', 'after']) {
    runs[name] = runner(options[name], path.join(options.work, `user-${name}`), name);
    const setup = campaign.setup(runs[name], { ...options, whisper: script });
    if (!setup.passed) throw new Error(`setup of ${name} is not ready: ${setup.findings.length} finding(s)`);
  }
  if (options.item) {
    const manifest = media.readManifest(path.join(__dirname, '..', 'p14-campaigns', 'real-media', 'manifest.json'));
    const [item] = media.selectApproved(manifest, [options.item]);
    const file = path.join(options.media, item.id, item.file_name);
    if (crypto.createHash('sha256').update(fs.readFileSync(file)).digest('hex') !== item.sha256) throw new Error(`${item.id} differs from its pin`);
    const id = `${options.profile} ${item.id}`;
    const told = both(id, file, runs, options, path.join(options.work, item.id));
    const result = compare(item.id, told.before, told.after, told.after.repeated);
    for (const line of result.out) console.log(`Q25 ${id} ${line}`);
    report(id, result.rules);
    return;
  }
  const total = { before: 0, after: 0 };
  let speechOnly = true;
  for (const clip of options.noise.split(',')) {
    const name = path.basename(clip, path.extname(clip));
    const id = `${options.profile} noise ${path.basename(path.dirname(clip))}/${name}`;
    const told = both(id, clip, runs, options, path.join(options.work, `noise-${crypto.createHash('sha256').update(clip).digest('hex').slice(0, 12)}`));
    const result = compare('noise', told.before, told.after, told.after.repeated);
    for (const line of result.out) console.log(`Q25 ${id} ${line}`);
    speechOnly = speechOnly && Object.values(result.rules).every(Boolean);
    for (const run of ['before', 'after']) total[run] += count(told[run].segments.map(readable));
  }
  const id = `${options.profile} noise`;
  console.log(`Q25 ${id} TOTAL clips=${options.noise.split(',').length} words before=${total.before} after=${total.after}`);
  const limit = NOISE_LIMIT[options.profile];
  if (limit === undefined) console.log(`Q25 ${id} EXPECTED 3 words, wrote ${total.after}; no limit was fixed for this model`);
  report(id, { 'only flagged words differ': speechOnly, ...(limit === undefined ? {} : { [`at most ${limit} words`]: total.after <= limit }) });
}

if (require.main === module) main(parse(process.argv.slice(2)));
module.exports = { wordsOf, flags, judgeChunk, differences, compare, chunkLines, recordingScript, repeatedChunks, without, SECOND };
