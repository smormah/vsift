#!/usr/bin/env node
'use strict';

// THROWAWAY BRANCH ONLY (story Q23, never merged). One speech model on one hosted
// runner: which language each chunk is heard as and how surely, and what the rule
// "hear first, then decode again as the run's language" would do. Counts, times,
// language tags and probabilities only: no word of a transcript is printed, and
// what the recogniser wrote stays in the job's temporary folder.
//
//   node language-run.cjs --vsift <exe> --media <dir> --work <dir> --ffmpeg <exe>
//     --ffprobe <exe> --whisper <exe> --model <file> --profile <base|small>
//     --stop-at <unix seconds> [--items RM03,RM09] [--noise <clip,clip,...>]
//
// The rule and the pass rules are the planner's of 2026-12-22, fixed before any run.
// vsift itself cuts the audio: a stand-in for whisper-cli keeps each chunk's WAV and
// the exact arguments, and this file replays them with the real whisper-cli.
//
// "First answer" below is the answer today's product keeps for a chunk: `-l auto`,
// and decoding profile r0-v2's second decoding when the first one loops.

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
const RUN_ON_US = 2 * SECOND;
const MAIN = 'en';
/** The gate: heard less surely than this, and at least this many words. */
const UNSURE_BELOW = 0.7;
const GATE_WORDS = 10;
/** A vote needs this many words; a chunk is judged once this many chunks are heard. */
const VOTE_WORDS = 10;
const JUDGED_AFTER = 4;
/** 3 is the rule. 2 is reported beside it, from the same data (planner, 2026-12-22). */
const LEAST_VOTES = [3, 2];
const FIRST_CHUNKS = 6;
const SECOND_DECODING = ['-et', '2.80', '-bs', '1'];
/** Chunks vsift gave the recogniser in hosted run 51036551043, both models. */
const ANSWERED_BEFORE = { RM03: 47, RM05: 38, RM09: 61, RM11: 21 };
/** RM03's fault, 50-105 s, and RM09's Russian sentence, 900-930 s. */
const RM03_CHUNKS = [2, 3];
const RM09_RUSSIAN = 36;

class OutOfTime extends Error {}

// ---- words and loops, as the domain has them (search/repetition.rs, asr.rs)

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

/** A segment that is only bracketed notes, such as a music marker, holds no words. */
function isMarker(text) {
  let rest = text.trim();
  while (rest) {
    const close = { '[': ']', '(': ')' }[rest[0]];
    const end = close ? rest.indexOf(close) : -1;
    if (end < 0) return false;
    rest = rest.slice(end + 1).trimStart();
  }
  return true;
}

// ---- rule b: does a stretch of 10 words or more read as English?

const FUNCTION_WORDS = new Set(`a about above after again against all am an and any are as at be because been before being below
between both but by can could did do does doing down during each few for from further had has have having he her here hers herself him
himself his how i if in into is it its itself just me more most my myself no nor not now of off on once only or other our ours ourselves
out over own same she should so some such than that the their theirs them themselves then there these they this those through to too
under until up very was we were what when where which while who whom why will with would you your yours yourself yourselves i'm it's
that's we're they're you're don't can't won't isn't aren't wasn't there's let's we've i've we'll i'll he's she's what's let get got also
okay ok yes yeah oh um uh so gonna going`.split(/\s+/));

function ruleB(texts) {
  const words = texts.flatMap((text) => (text.match(/\p{L}+(?:['\u2019]\p{L}+)*/gu) || []).map((word) => word.toLowerCase().replaceAll('\u2019', "'")));
  const share = (test) => (words.length === 0 ? 0 : words.filter(test).length / words.length);
  const functionWords = share((word) => FUNCTION_WORDS.has(word));
  const outside = share((word) => /[^a-z']/.test(word));
  const english = words.length < 10 ? 'too-short' : functionWords < 0.15 || outside >= 0.1 ? 'no' : 'yes';
  return { functionWords, outside, english };
}

// ---- ranges

const overlap = (a, b) => Math.max(0, Math.min(a.to_us, b.to_us) - Math.max(a.from_us, b.from_us));
const length = (ranges) => ranges.reduce((total, range) => total + range.to_us - range.from_us, 0);
const s = (us) => (us / SECOND).toFixed(2);
const times = (ranges) => (ranges.length === 0 ? 'none' : ranges.map((range) => `${s(range.from_us)}-${s(range.to_us)}`).join(','));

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

// ---- one decoding, and the answer a chunk keeps

const countWords = (segments) => segments.reduce((total, segment) => total + segment.words.length, 0);
const spoken = (segments) => checks.mergeRanges(segments.filter((segment) => segment.words.length > 0).map(({ from_us, to_us }) => ({ from_us, to_us })));

/** What `validate_chunk_output` makes of whisper-cli's JSON; null when it refuses the answer. */
function readAnswer(bytes, chunk, audioUs) {
  try { return validated(bytes, chunk, audioUs); } catch { return null; }
}

function validated(bytes, chunk, audioUs) {
  const start = chunk * CHUNK_STEP_US;
  const raw = JSON.parse(new TextDecoder('utf-8', { fatal: true }).decode(bytes));
  if (!Array.isArray(raw.transcription)) return null;
  const tag = raw.result && raw.result.language;
  const answer = { language: /^[a-z]{2,3}$/.test(tag) ? tag : null, segments: [] };
  let considered = 0;
  let rejected = 0;
  let previous = 0;
  for (const segment of raw.transcription) {
    const [from, to] = [segment.offsets.from * 1000, segment.offsets.to * 1000];
    if (from < previous) return null;
    previous = from;
    if (isMarker(segment.text)) continue;
    considered += 1;
    if (to <= from || from >= audioUs || to > Math.max(audioUs + RUN_ON_US, CHUNK_WINDOW_US)) { rejected += 1; continue; }
    answer.segments.push({ from_us: start + from, to_us: start + Math.min(to, audioUs), text: segment.text, words: wordsOf(segment.text) });
  }
  if (considered > 0 && (rejected === considered || (considered < 4 ? rejected > 1 : rejected * 4 > considered))) return null;
  return answer;
}

/** r0-v2: the answer kept of a chunk whose first decoding may loop. `again` is called only then. */
function keep(first, again) {
  if (first === null) return { refused: true, outcome: 'refused', language: null, segments: [], gap: [], words: 0, flagged: 0 };
  const told = (answer, outcome, gap) => ({ refused: false, outcome, language: first.language, segments: answer.segments, gap,
    words: countWords(answer.segments), flagged: countWords(answer.segments.filter((segment, index) => flags(answer.segments)[index])) });
  const marked = flags(first.segments);
  if (!marked.includes(true)) return told(first, 'no-loop', []);
  const loops = spoken(first.segments.filter((segment, index) => marked[index]));
  const beside = spoken(first.segments.filter((segment, index) => !marked[index]));
  const second = again();
  if (second === null || flags(second.segments).includes(true)) return told(first, 'loop-stays', []);
  const written = spoken(second.segments);
  if (written.some((range) => loops.some((loop) => overlap(range, loop) > 0))) return told(first, 'loop-stays', []);
  return told(second, 'second-kept', checks.mergeRanges([...loops, ...without(beside, written)]));
}

/** The new answer replaces the first unless it was refused or still holds a loop; then what only the first had is listed. */
function replace(first, forced, chunk, audioUs) {
  if (forced.refused || forced.flagged > 0) return { kept: 'first', words: first.words, lost: [], unlisted: 0 };
  const lost = without(spoken(first.segments), spoken(forced.segments));
  const window = { from_us: chunk * CHUNK_STEP_US, to_us: chunk * CHUNK_STEP_US + audioUs };
  const listed = lost.map((range) => ({ from_us: Math.max(range.from_us, window.from_us), to_us: Math.min(range.to_us, window.to_us) })).filter((range) => range.to_us > range.from_us);
  return { kept: 'new', words: forced.words, lost: listed, unlisted: length(without(lost, listed)) };
}

// ---- the run's language, as chunks arrive

/**
 * What the run's language can be when the chunk at `index` is judged: a sorted list
 * of tags and 'none'. A chunk heard as English whose words were not counted may or
 * may not vote, so both are tried. 'unmeasured' when another chunk's are missing.
 */
function languagesAt(records, index, least) {
  const heard = records.filter((record) => record.index < Math.max(index + 1, JUDGED_AFTER));
  const votes = new Map([[MAIN, 0]]);
  let unknown = 0;
  for (const record of heard) {
    if (!record.first) {
      if (record.tag !== MAIN) return ['unmeasured'];
      unknown += 1;
    } else if (record.tag && record.first.words >= VOTE_WORDS && record.first.flagged === 0) {
      votes.set(record.tag, (votes.get(record.tag) || 0) + 1);
    }
  }
  const possible = new Set();
  for (let more = 0; more <= unknown; more += 1) {
    const count = new Map(votes).set(MAIN, votes.get(MAIN) + more);
    const total = [...count.values()].reduce((sum, value) => sum + value, 0);
    const winner = [...count].find(([, value]) => value >= least && value * 2 > total);
    possible.add(winner ? winner[0] : 'none');
  }
  return [...possible].sort();
}

/** Whether the gate could act on this chunk if the run's language is another than it was heard as. */
const unsure = (record) => record.p !== null && record.p < UNSURE_BELOW && record.first !== null && record.first.words >= GATE_WORDS;
const misheard = (record) => record.tag !== MAIN;
const only = (list, value) => list.length === 1 && list[0] === value;

/** Chunks heard as English whose words are still needed to say whether the gate acts on a misheard chunk. */
function stillNeeded(records) {
  for (const record of records.filter((one) => misheard(one) && unsure(one))) {
    if (LEAST_VOTES.some((least) => languagesAt(records, record.index, least).length > 1)) {
      const next = records.find((one) => !one.first && one.tag === MAIN && one.index < Math.max(record.index + 1, JUDGED_AFTER));
      if (next) return next;
    }
  }
  return null;
}

// ---- the pass rules

/** The run's language is the main one or none, from the fourth chunk on, so no chunk is decoded again as any other. */
function languageRule(records, least) {
  const last = records.length === 0 ? -1 : records[records.length - 1].index;
  const spans = [];
  for (let index = JUDGED_AFTER - 1; index <= last; index += 1) {
    const told = languagesAt(records, index, least).join('|');
    if (spans.length > 0 && spans[spans.length - 1].told === told) spans[spans.length - 1].to = index;
    else spans.push({ from: index, to: index, told });
  }
  const seen = spans.flatMap((span) => span.told.split('|'));
  const other = seen.some((tag) => ![MAIN, 'none', 'unmeasured'].includes(tag));
  const outcome = other ? 'FAILS' : seen.length === 0 || seen.includes('unmeasured') ? 'NOT SHOWN' : 'PASSES';
  return { outcome, spans };
}

/** RM03: at least one chunk at 50-105 s misheard below 0.70, and its new answer kept, English by rule b, without a loop. */
function rm03Rule(records, least) {
  const place = RM03_CHUNKS.map((index) => records.find((record) => record.index === index));
  if (place.some((record) => !record || (misheard(record) && !record.first))) return 'NOT SHOWN';
  const wrong = place.filter(misheard);
  if (wrong.length === 0) return 'NOT SHOWN';
  const acts = (record) => (unsure(record) ? languagesAt(records, record.index, least) : ['none']);
  if (wrong.some((record) => only(acts(record), MAIN) && record.replaced && record.replaced.kept === 'new' && record.forced.flagged === 0 && record.english === 'yes')) return 'PASSES';
  return wrong.some((record) => acts(record).length > 1 || (unsure(record) && !record.forced)) ? 'NOT SHOWN' : 'FAILS';
}

function rm09Rule(records) {
  const record = records.find((one) => one.index === RM09_RUSSIAN);
  if (!record || record.tag !== 'ru' || record.p === null) return 'NOT SHOWN';
  return record.p >= UNSURE_BELOW ? 'PASSES' : 'FAILS';
}

/** The words the five clips would hold: today, by the gate in an English recording, and with `--language en` from 1 or 10 words. */
function noiseTotals(records) {
  const total = { today: 0, gate: 0, language1: 0, language10: 0 };
  for (const record of records) {
    const after = (acts) => (misheard(record) && acts ? record.replaced.words : record.first.words);
    total.today += record.first.words;
    total.gate += after(unsure(record));
    total.language1 += after(record.first.words >= 1);
    total.language10 += after(record.first.words >= 10);
  }
  return total;
}

function noiseRule(records, clips) {
  if (records.length !== clips || records.some((record) => !record.first || !record.replaced)) return { gate: 'NOT SHOWN', language: 'NOT SHOWN' };
  const total = noiseTotals(records);
  return { gate: total.gate <= total.today ? 'PASSES' : 'FAILS',
    language: total.language1 <= total.today ? 'PASSES' : total.language10 <= total.today ? 'PASSES WITH 10 WORDS ONLY' : 'FAILS', total };
}

// ---- lines: numbers, times and tags only

const answerLine = (answer) => (answer ? `words:${answer.words},flagged:${answer.flagged},outcome:${answer.outcome}${answer.gap.length > 0 ? `,gap:${times(answer.gap)}` : ''}` : 'not-measured');
const share = (value) => value.toFixed(2);

function chunkLine(record) {
  const start = record.index * CHUNK_STEP_US;
  const parts = [`CHUNK ${record.index} ${s(start)}-${s(start + record.audio_us)} heard=${record.tag || 'unreadable'} p=${record.p === null ? 'unreadable' : record.p} first=${answerLine(record.first)}`];
  if (record.forced) {
    const reads = ruleB(record.forced.segments.map((segment) => segment.text));
    parts.push(`forced-${MAIN}=${answerLine(record.forced)} function-words=${share(reads.functionWords)} outside-a-z=${share(reads.outside)} reads-as-english=${reads.english}`);
    parts.push(`if-decoded-again=${record.replaced.kept}-answer,words:${record.replaced.words},lost:${times(record.replaced.lost)},unlisted:${s(record.replaced.unlisted)}`);
  }
  return parts.join(' ');
}

// ---- running

/** A stand-in for whisper-cli. While the file `capture` exists it keeps each chunk's audio and arguments and answers
 * "no words"; otherwise it becomes the real one, so vsift's setup checks the real recogniser. vsift starts it with an
 * empty environment, so `cp` is named in full. */
function capturingScript(whisper, folder) {
  for (const value of [whisper, folder]) if (!value.startsWith('/') || /['\n\r]/.test(value)) throw new Error('absolute POSIX paths without quotes only');
  return ['#!/bin/sh', 'wav=', 'base=', 'previous=', 'for argument in "$@"; do',
    '  if [ "$previous" = "-f" ]; then wav=$argument; fi',
    '  if [ "$previous" = "-of" ]; then base=$argument; fi',
    '  previous=$argument', 'done',
    `if [ ! -f '${folder}/capture' ] || [ -z "$base" ]; then exec '${whisper}' "$@"; fi`,
    'chunk=${base##*/chunk-}',
    `/bin/cp "$wav" '${folder}'/"$chunk.wav" || exit 1`,
    `for argument in "$@"; do echo "$argument"; done > '${folder}'/"$chunk.args"`,
    'echo \'{"result":{"language":"en"},"transcription":[]}\' > "$base.json"', ''].join('\n');
}

/** The product's own first argument list, checked, with the audio, the output, the language and the decoding replaced. */
function decodingArguments(kept, wav, base, language, again) {
  const threads = kept[kept.indexOf('-t') + 1];
  const expected = ['-m', kept[1], '-f', kept[3], '-of', kept[5], '-ojf', '-np', '-l', 'auto', '-t', threads, '-p', '1', '-bs', '5', '-bo', '5', '-sns', '-ng'];
  if (!/^[1-9][0-9]*$/.test(threads) || JSON.stringify(expected) !== JSON.stringify(kept)) throw new Error('vsift gave the recogniser other arguments than this harness knows');
  if (language !== 'auto' && !/^[a-z]{2,3}$/.test(language)) throw new Error('a language is a short tag');
  const list = [...kept];
  [list[3], list[5], list[9]] = [wav, base, language];
  return again ? [...list, ...SECOND_DECODING] : list;
}

const probeArguments = (kept, wav) => ['-m', kept[1], '-f', wav, '-dl', '-t', kept[kept.indexOf('-t') + 1], '-p', '1', '-ng'];

/** The one line whisper-cli writes about the language; anything else it writes (paths included) is never kept or printed. */
function readProbe(stderr) {
  const found = [...String(stderr).matchAll(/^whisper_full_with_state: auto-detected language: ([a-z]{2,3}) \(p = ([0-9]+\.[0-9]+)\)\r?$/gm)];
  const p = found.length === 1 ? Number(found[0][2]) : NaN;
  return p >= 0 && p <= 1 ? { tag: found[0][1], p } : { tag: null, p: null };
}

/** The real recogniser over one kept chunk. It refuses to start after `stopAt`, and nothing it writes is printed. */
function recogniser({ whisper, folder, work, stopAt }) {
  const spent = { probes: 0, probe_s: 0, decodings: 0, decoding_s: 0 };
  const start = (list, kind) => {
    const left = stopAt - Date.now() / 1000;
    if (left <= 0) throw new OutOfTime();
    const began = process.hrtime.bigint();
    const result = childProcess.spawnSync(whisper, list, { env: {}, cwd: path.dirname(whisper), maxBuffer: 1 << 24, timeout: Math.ceil(left * 1000), killSignal: 'SIGKILL' });
    const seconds = Number(process.hrtime.bigint() - began) / 1e9;
    if (result.error && result.error.code === 'ETIMEDOUT') throw new OutOfTime();
    spent[`${kind}s`] += 1;
    spent[`${kind}_s`] += seconds;
    return result;
  };
  const name = (chunk) => String(chunk).padStart(5, '0');
  const kept = (chunk) => fs.readFileSync(path.join(folder, `${name(chunk)}.args`), 'utf8').split('\n').slice(0, -1);
  const wav = (chunk) => path.join(folder, `${name(chunk)}.wav`);
  return {
    spent,
    chunks: () => fs.readdirSync(folder).filter((file) => /^[0-9]{5}\.wav$/.test(file)).map((file) => Number(file.slice(0, 5))).sort((a, b) => a - b),
    audioUs: (chunk) => Math.round(((fs.statSync(wav(chunk)).size - 44) / 2 / 16000) * SECOND),
    probe: (chunk) => {
      const result = start(probeArguments(kept(chunk), wav(chunk)), 'probe');
      return result.status === 0 ? readProbe(result.stderr) : { tag: null, p: null };
    },
    decode: (chunk, language, again, audioUs) => {
      const base = path.join(work, 'answer');
      fs.rmSync(`${base}.json`, { force: true });
      const result = start(decodingArguments(kept(chunk), wav(chunk), base, language, again), 'decoding');
      if (result.status !== 0 || !fs.existsSync(`${base}.json`)) return null;
      return readAnswer(fs.readFileSync(`${base}.json`), chunk, audioUs);
    },
  };
}

const settled = (real, record, language) => keep(real.decode(record.index, language, false, record.audio_us), () => real.decode(record.index, language, true, record.audio_us));

function hearFirst(real, record, say) {
  record.first = settled(real, record, 'auto');
  if (record.first.language !== null && record.first.language !== record.tag) say(`WARNING chunk ${record.index}: the detection said ${record.tag || 'nothing'}, the decoding ${record.first.language}`);
  // As in the product: the language is the decoding's own; only p needs the detection's line.
  if (record.tag === null) record.tag = record.first.language;
}

function hearForced(real, record) {
  const forced = settled(real, record, MAIN);
  record.replaced = replace(record.first, forced, record.index, record.audio_us);
  record.english = ruleB(forced.segments.map((segment) => segment.text)).english;
  record.forced = forced;
}

/** Everything measured about the chunks in the folder, as far as the time allows. */
function measure(real, say, { everyForced = false } = {}) {
  const records = real.chunks().map((index) => ({ index, audio_us: real.audioUs(index), tag: MAIN, p: null, probed: false, first: null, forced: null, replaced: null, english: null }));
  let complete = true;
  try {
    for (const record of records) { Object.assign(record, real.probe(record.index)); record.probed = true; }
    for (const record of records.filter((one, position) => misheard(one) || everyForced || position < FIRST_CHUNKS)) {
      hearFirst(real, record, say);
      if (everyForced || (misheard(record) && record.first.words > 0)) hearForced(real, record);
    }
    for (let next = stillNeeded(records); next; next = stillNeeded(records)) hearFirst(real, next, say);
  } catch (error) {
    if (!(error instanceof OutOfTime)) throw error;
    complete = false;
    say('OUT OF TIME: what follows is not complete');
  }
  // A chunk whose language was not read makes every later verdict unmeasured, never a pass.
  for (const record of records) if (!record.probed) record.tag = null;
  return { records, complete };
}

function reportRecording(item, { records, complete }, say) {
  const heard = records.filter((record) => record.tag === MAIN && record.p !== null).map((record) => record.p).sort((a, b) => a - b);
  say(`HEARD chunks=${records.length} as-${MAIN}=${heard.length} lowest-p=${heard.length > 0 ? heard[0] : 'none'} as-${MAIN}-below-${UNSURE_BELOW}=${heard.filter((p) => p < UNSURE_BELOW).length} otherwise=${records.filter((record) => record.probed && misheard(record)).length} not-probed=${records.filter((record) => !record.probed).length}`);
  for (const record of records) if (record.probed && (misheard(record) || record.first)) say(chunkLine(record));
  for (const least of LEAST_VOTES) {
    const at = `least-votes=${least}`;
    const { outcome, spans } = languageRule(records, least);
    for (const span of spans) say(`${at} LANGUAGE judged-chunks=${span.from}-${span.to} is=${span.told}`);
    for (const record of records.filter((one) => misheard(one) && unsure(one))) say(`${at} GATE chunk=${record.index} the-run's-language=${languagesAt(records, record.index, least).join('|')}`);
    say(`${at} RULE the language is ${MAIN} or none from the fourth chunk on: ${outcome}`);
    if (item === 'RM03') say(`${at} RULE RM03's misheard chunk at 50-105 s becomes English: ${rm03Rule(records, least)}`);
  }
  if (item === 'RM09') say(`RULE RM09's Russian at 900-930 s is heard at ${UNSURE_BELOW} or more: ${rm09Rule(records)}`);
  silenceRule(records, complete, say);
}

function silenceRule(records, complete, say) {
  const replaced = records.filter((record) => record.replaced && record.replaced.kept === 'new');
  const unlisted = replaced.reduce((total, record) => total + record.replaced.unlisted, 0);
  const outcome = unlisted > 0 ? 'FAILS' : !complete || replaced.length === 0 ? 'NOT SHOWN' : 'PASSES';
  say(`RULE what only the first answer had is listed: ${outcome} (new answers=${replaced.length} listed=${s(replaced.reduce((total, record) => total + length(record.replaced.lost), 0))} s unlisted=${s(unlisted)} s)`);
}

function parse(argv) {
  const options = {};
  for (let index = 0; index < argv.length; index += 2) options[argv[index].replace(/^--/, '')] = argv[index + 1];
  for (const name of ['vsift', 'media', 'work', 'ffmpeg', 'ffprobe', 'whisper', 'model']) if (!options[name] || !path.isAbsolute(options[name])) throw new Error(`--${name} must be an absolute path`);
  if (!['base', 'small'].includes(options.profile)) throw new Error('--profile is base or small');
  if (!(Number(options['stop-at']) > 0)) throw new Error('--stop-at is a time in unix seconds');
  options.items = options.items ? options.items.split(',') : [];
  options.noise = options.noise ? options.noise.split(',') : [];
  if (options.items.length + options.noise.length === 0) throw new Error('name --items, --noise or both');
  return options;
}

/** Runs vsift with per-user folders of its own; prints the step, its exit and its time. */
function runner(vsift, user, say) {
  fs.mkdirSync(user, { recursive: true });
  const env = { ...process.env, LOCALAPPDATA: user, APPDATA: path.join(user, 'roaming'), XDG_CONFIG_HOME: path.join(user, 'config'),
    XDG_CACHE_HOME: path.join(user, 'cache'), XDG_DATA_HOME: path.join(user, 'data'), HOME: user };
  return (step, args, { root = null } = {}) => {
    const began = process.hrtime.bigint();
    const result = childProcess.spawnSync(vsift, [...(root ? ['--session-root', root] : []), ...args, '--json'], { encoding: 'utf8', env, maxBuffer: 1 << 29 });
    const seconds = Number(process.hrtime.bigint() - began) / 1e9;
    let json = null;
    try { json = JSON.parse(result.stdout); } catch { json = null; }
    say(`step ${step}: exit ${result.status} in ${seconds.toFixed(1)} s${json && json.error ? ` (${json.error.code})` : ''}`);
    return { step, exit: result.status, seconds, json };
  };
}

/** Has vsift cut one recording into its chunks, kept in `folder` with the arguments it would decode them with. */
function capture(run, file, root, folder) {
  fs.rmSync(folder, { recursive: true, force: true });
  fs.mkdirSync(folder);
  fs.writeFileSync(path.join(folder, 'capture'), '');
  const ingest = run('ingest', ['ingest', file], { root });
  const session = ingest.json && ingest.json.data && ingest.json.data.session_id;
  if (!session) throw new Error('ingest gave no session');
  const answer = run('cut into chunks', ['transcript', 'retranscribe', session], { root });
  const revision = answer.json && answer.json.data && answer.json.data.revision;
  if (!revision) throw new Error('vsift did not finish cutting the recording');
  if (revision.local_asr.decoding_profile !== 'r0-v2') throw new Error('this harness is for decoding profile r0-v2');
  return revision.local_asr.chunk_count;
}

function main(options) {
  const say = (text) => console.log(`Q23 ${options.profile} ${text}`);
  say(`runner ${JSON.stringify(campaign.runnerIdentity({ cpus: os.cpus(), cpuinfo: process.platform === 'linux' ? fs.readFileSync('/proc/cpuinfo', 'utf8') : null }))}`);
  const folder = path.join(options.work, 'chunks');
  const script = path.join(options.work, 'whisper-cli');
  fs.mkdirSync(folder);
  fs.writeFileSync(script, capturingScript(options.whisper, folder), { mode: 0o755 });
  const run = runner(options.vsift, path.join(options.work, 'user'), say);
  const setup = campaign.setup(run, { ...options, whisper: script });
  if (!setup.passed) throw new Error(`setup is not ready: ${setup.findings.length} finding(s)`);
  if (setup.local_asr.verification.status !== 'verified') throw new Error('the recogniser is not verified');
  const real = () => recogniser({ whisper: options.whisper, folder, work: options.work, stopAt: Number(options['stop-at']) });
  let failures = 0;
  /** One clip or recording that breaks says so and leaves the others their turn: this run is dispatched once. */
  const attempt = (label, work) => {
    try { work(); } catch (error) { failures += 1; say(`${label} BROKE: ${error.message}; its rules are NOT SHOWN`); }
  };
  const told = (label, tool) => say(`${label} TIME probes=${tool.spent.probes} in ${tool.spent.probe_s.toFixed(1)} s, decodings=${tool.spent.decodings} in ${tool.spent.decoding_s.toFixed(1)} s`);

  if (options.noise.length > 0) {
    const all = [];
    let complete = true;
    options.noise.forEach((clip, position) => {
      const label = `noise ${path.basename(path.dirname(clip))}/${path.basename(clip, path.extname(clip))}`;
      attempt(label, () => {
        const count = capture(run, clip, path.join(options.work, `noise-${position}`), folder);
        const tool = real();
        const result = measure(tool, (text) => say(`${label} ${text}`), { everyForced: true });
        if (count !== 1 || result.records.length !== 1) say(`${label} WARNING one chunk was expected: planned ${count}, given to the recogniser ${result.records.length}`);
        for (const record of result.records) say(`${label} ${chunkLine(record)}`);
        told(label, tool);
        complete = complete && result.complete;
        all.push(...result.records);
      });
    });
    const rule = noiseRule(all, options.noise.length);
    if (rule.total) say(`noise TOTAL clips=${options.noise.length} words today=${rule.total.today} by-the-gate-in-an-${MAIN}-recording=${rule.total.gate} by-language-${MAIN}=${rule.total.language1} by-language-${MAIN}-from-10-words=${rule.total.language10}`);
    say(`noise RULE the gate writes no more words than today: ${rule.gate}`);
    say(`noise RULE --language ${MAIN} writes no more words than today: ${rule.language}`);
    silenceRule(all, complete, (text) => say(`noise ${text}`));
  }

  const manifest = media.readManifest(path.join(__dirname, '..', 'p14-campaigns', 'real-media', 'manifest.json'));
  for (const id of options.items) {
    const lines = (text) => say(`${id} ${text}`);
    if (Date.now() / 1000 >= Number(options['stop-at'])) { lines('OUT OF TIME: nothing was measured, so every rule for it is NOT SHOWN'); continue; }
    attempt(id, () => {
      const [item] = media.selectApproved(manifest, [id]);
      const file = path.join(options.media, item.id, item.file_name);
      if (crypto.createHash('sha256').update(fs.readFileSync(file)).digest('hex') !== item.sha256) throw new Error('the recording differs from its pin');
      const count = capture(run, file, path.join(options.work, item.id), folder);
      const tool = real();
      const result = measure(tool, lines);
      if (result.records.length !== ANSWERED_BEFORE[item.id]) lines(`WARNING vsift gave the recogniser ${result.records.length} of ${count} chunks; run 51036551043 had ${ANSWERED_BEFORE[item.id]}`);
      reportRecording(item.id, result, lines);
      told(item.id, tool);
    });
  }
  if (failures > 0) process.exitCode = 1;
}

if (require.main === module) main(parse(process.argv.slice(2)));
module.exports = { wordsOf, flags, isMarker, ruleB, readAnswer, keep, replace, languagesAt, stillNeeded, languageRule, rm03Rule, rm09Rule, noiseRule, chunkLine, reportRecording,
  capturingScript, decodingArguments, probeArguments, readProbe, recogniser, measure, OutOfTime, SECOND };
