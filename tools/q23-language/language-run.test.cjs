'use strict';
const assert = require('node:assert/strict');
const childProcess = require('node:child_process');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const test = require('node:test');
const q23 = require('./language-run.cjs');

const { SECOND } = q23;
const AUDIO = 30 * SECOND;
const part = (from, to, text) => ({ from_us: from * SECOND, to_us: to * SECOND, text, words: q23.wordsOf(text) });
const answer = (language, ...segments) => ({ language, segments });
const LOOP = [part(10, 11, 'zebra crossing'), part(11, 12, 'Zebra crossing.'), part(12, 13, 'zebra crossing')];
const TEN = 'we were at the house and it was very good';
/** A record as `measure` leaves it: heard as `tag` at `p`, with `words` words, or never decoded (`words` null). */
const heard = (index, tag, p = 0.9, words = 40, flagged = 0) => ({ index, audio_us: AUDIO, tag, p, probed: true, first: words === null ? null : { words, flagged, segments: [], gap: [], outcome: 'no-loop' }, forced: null, replaced: null, english: null });
const fixed = (record) => Object.assign(record, { forced: { flagged: 0, segments: [], gap: [], words: 60, outcome: 'no-loop' }, replaced: { kept: 'new', words: 60, lost: [], unlisted: 0 }, english: 'yes' });

test('the loop rule, the markers and rule b are the domain\'s', () => {
  const of = (...texts) => q23.flags(texts.map((text) => ({ words: q23.wordsOf(text) })));
  assert.deepEqual(of('a b', 'a b', 'a b', 'c'), [true, true, true, false]);
  assert.deepEqual(of('a b', 'a b', 'c'), [false, false, false]);
  assert.deepEqual(of('a b c d', 'a x c d', 'a b c d'), [true, true, true]);
  assert.deepEqual(of('yeah yeah yeah yeah yeah yeah yeah yeah'), [true]);
  assert.deepEqual([' [Music] ', '(a) [b]', '', '[Music] hello', '[open'].map(q23.isMarker), [true, true, true, false, false]);
  assert.equal(q23.ruleB([TEN]).english, 'yes');
  assert.equal(q23.ruleB(['we were at the']).english, 'too-short');
  assert.equal(q23.ruleB(['zebra quagga okapi zebra quagga okapi zebra quagga okapi zebra']).english, 'no', 'no function word');
  assert.equal(q23.ruleB(['the \u011fa and \u0131f in the zoo was it on the way']).english, 'no', 'two words in twelve hold letters outside a-z');
});

test('an answer is read as vsift reads it', () => {
  const read = (transcription, audio = 28 * SECOND) => q23.readAnswer(Buffer.from(JSON.stringify({ result: { language: 'tr' }, transcription })), 2, audio);
  const seg = (from, to, text) => ({ offsets: { from, to }, text });
  const told = read([seg(0, 1000, ' [Music]'), seg(1000, 29500, ' Hello there')]);
  assert.equal(told.language, 'tr');
  assert.deepEqual(told.segments.map(({ from_us, to_us, words }) => [from_us, to_us, words]), [[51 * SECOND, 78 * SECOND, ['hello', 'there']]], 'in the recording\'s time, cut at the audio\'s end');
  assert.equal(read([seg(0, 30001, 'a')]), null, 'an end past the bound is rejected, and it was the only segment');
  assert.equal(read([seg(0, 30001, 'a')], 29 * SECOND).segments.length, 1, 'two seconds of run-on are allowed');
  assert.equal(read([seg(5, 5, 'a'), seg(6, 9, 'b')]).segments.length, 1, 'one rejected of two is dropped');
  assert.equal(read([seg(5, 5, 'a'), seg(6, 6, 'b'), seg(7, 9, 'c')]), null, 'two rejected of three refuse the answer');
  assert.equal(read([seg(5000, 6000, 'a'), seg(1000, 2000, 'b')]), null, 'out of order');
  assert.equal(read([{ text: 'no times' }]), null);
  assert.equal(q23.readAnswer(Buffer.from([0x7b, 0xff]), 0, AUDIO), null, 'not UTF-8');
  assert.deepEqual(read([]).segments, []);
});

test('a chunk is decoded a second time only for a loop, and keeps what r0-v2 keeps', () => {
  const never = () => { throw new Error('no second decoding'); };
  assert.equal(q23.keep(answer('en', part(0, 4, 'one two')), never).outcome, 'no-loop');
  assert.equal(q23.keep(null, never).refused, true);
  const first = answer('tr', part(0, 4, 'one two three four'), ...LOOP, part(20, 24, 'five six'));
  const kept = q23.keep(first, () => answer('tr', part(20, 24, 'five six')));
  assert.deepEqual([kept.outcome, kept.words, kept.flagged, kept.gap], ['second-kept', 2, 0, [{ from_us: 0, to_us: 4 * SECOND }, { from_us: 10 * SECOND, to_us: 13 * SECOND }]]);
  for (const second of [null, answer('tr', ...LOOP), answer('tr', part(9, 14, 'new words'))]) {
    const stays = q23.keep(first, () => second);
    assert.deepEqual([stays.outcome, stays.words, stays.flagged], ['loop-stays', 12, 6]);
  }
});

test('a new answer that loops or was refused leaves the first; otherwise what only the first had is listed', () => {
  const none = () => null;
  const first = q23.keep(answer('tr', part(0, 10, 'a b c'), part(20, 30, 'd e')), none);
  const over = (...segments) => q23.replace(first, q23.keep(answer('en', ...segments), none), 0, 28 * SECOND);
  assert.deepEqual(over(...LOOP), { kept: 'first', words: 5, lost: [], unlisted: 0 });
  assert.equal(q23.replace(first, q23.keep(null, none), 0, AUDIO).kept, 'first');
  assert.deepEqual(over(part(0, 25, 'x')), { kept: 'new', words: 1, lost: [{ from_us: 25 * SECOND, to_us: 28 * SECOND }], unlisted: 2 * SECOND }, 'time outside the audio cannot be listed, and says so');
});

test('the run\'s language needs the votes, more than half of them, and the first four chunks', () => {
  const en = [heard(0, 'en'), heard(1, 'en'), heard(2, 'tr', 0.57), heard(3, 'en')];
  assert.deepEqual(q23.languagesAt(en, 0, 3), ['en'], 'the first chunk waits for the fourth');
  assert.deepEqual(q23.languagesAt([heard(0, 'en'), heard(1, 'en'), heard(2, 'en'), heard(3, 'tr', 0.54, 74, 74)], 3, 3), ['en'], 'a loop has no vote');
  const short = [heard(0, 'en'), heard(1, 'en', 0.9, 9), heard(2, 'tr', 0.57), heard(3, 'en')];
  assert.deepEqual([q23.languagesAt(short, 3, 3), q23.languagesAt(short, 3, 2)], [['none'], ['en']], 'two votes are not three');
  assert.deepEqual(q23.languagesAt([...en.slice(0, 2), heard(2, 'tr'), heard(3, 'tr')], 3, 2), ['none'], 'half is not more than half');
  assert.deepEqual(q23.languagesAt([heard(0, 'en', 0.9, null), heard(1, 'en'), heard(2, 'en'), heard(3, 'tr')], 3, 3), ['en', 'none'], 'an English chunk not decoded may or may not vote');
  assert.deepEqual(q23.languagesAt([heard(0, 'tr', 0.6, null), heard(1, 'en'), heard(2, 'en'), heard(3, 'en')], 3, 3), ['unmeasured']);
  assert.deepEqual(q23.languagesAt([heard(0, 'tr'), heard(1, 'tr'), heard(2, 'tr'), heard(3, 'en', 0.9, null)], 3, 3), ['tr']);
});

test('only the chunks a verdict still needs are decoded', () => {
  const records = [heard(0, 'en'), heard(1, 'en', 0.9, null), heard(5, 'en', 0.9, null), heard(6, 'tr', 0.6), heard(7, 'en', 0.9, null)];
  assert.equal(q23.stillNeeded(records).index, 1);
  assert.equal(q23.stillNeeded([...records.slice(0, 3), heard(6, 'tr', 0.8)]), null, 'a sure chunk is never gated');
  assert.equal(q23.stillNeeded([...records.slice(0, 3), heard(6, 'tr', 0.6, 9)]), null, 'nor one under ten words');
  assert.equal(q23.stillNeeded([heard(0, 'en'), heard(1, 'en'), heard(2, 'en'), heard(6, 'tr', 0.6)]), null);
});

test('a rule passes, fails or is not shown', () => {
  const language = (records, least = 3) => q23.languageRule(records, least).outcome;
  const good = [heard(0, 'en'), heard(1, 'en'), heard(2, 'tr', 0.57), heard(3, 'en')];
  assert.equal(language(good), 'PASSES');
  assert.equal(language([heard(0, 'tr'), heard(1, 'tr'), heard(2, 'tr'), heard(3, 'en'), heard(4, 'en')]), 'FAILS');
  assert.equal(language([heard(0, null, null, null), ...good.slice(1)]), 'NOT SHOWN');
  assert.equal(language([]), 'NOT SHOWN');
  assert.deepEqual(q23.languageRule([...good, heard(4, 'en', 0.9, null), heard(9, 'en')], 3).spans, [{ from: 3, to: 9, told: 'en' }]);

  assert.equal(q23.rm03Rule(good, 3), 'NOT SHOWN', 'its new answer was not measured');
  fixed(good[2]);
  assert.equal(q23.rm03Rule(good, 3), 'PASSES');
  assert.equal(q23.rm03Rule([heard(0, 'en', 0.9, 5), ...good.slice(1)], 3), 'FAILS', 'no language without three votes');
  assert.equal(q23.rm03Rule([heard(0, 'en', 0.9, 5), ...good.slice(1)], 2), 'PASSES');
  assert.equal(q23.rm03Rule([heard(0, 'en'), heard(1, 'en'), heard(2, 'en'), heard(3, 'en')], 3), 'NOT SHOWN', 'nothing misheard is never a pass');
  assert.equal(q23.rm03Rule([...good.slice(0, 2), fixed(heard(2, 'tr', 0.71)), good[3]], 3), 'FAILS', 'too sure for the gate');
  assert.equal(q23.rm03Rule([...good.slice(0, 2), Object.assign(fixed(heard(2, 'tr', 0.6)), { english: 'no' }), good[3]], 3), 'FAILS');
  assert.equal(q23.rm03Rule(good.slice(0, 3), 3), 'NOT SHOWN', 'a chunk is missing');

  assert.deepEqual([[heard(36, 'ru', 0.7)], [heard(36, 'ru', 0.69)], [heard(36, 'en')], []].map(q23.rm09Rule), ['PASSES', 'FAILS', 'NOT SHOWN', 'NOT SHOWN']);
});

test('the noise rule counts the gate and --language apart', () => {
  const clip = (tag, p, words, forced) => Object.assign(heard(0, tag, p, words), { replaced: { kept: 'new', words: forced, lost: [], unlisted: 0 } });
  assert.deepEqual(q23.noiseRule([clip('ja', 0.3, 1, 9), clip('en', 0.3, 1, 50)], 2), { gate: 'PASSES', language: 'PASSES WITH 10 WORDS ONLY', total: { today: 2, gate: 2, language1: 10, language10: 2 } });
  assert.deepEqual(q23.noiseRule([clip('ja', 0.3, 73, 2), clip('ja', 0.8, 20, 30)], 2).total, { today: 93, gate: 22, language1: 32, language10: 32 });
  assert.equal(q23.noiseRule([clip('ja', 0.3, 12, 13)], 1).language, 'FAILS');
  assert.equal(q23.noiseRule([clip('ja', 0.3, 1, 1)], 2).gate, 'NOT SHOWN', 'a clip is missing');
});

test('the arguments are vsift\'s own, and nothing else is accepted', () => {
  const kept = ['-m', '/m', '-f', '/w/chunk-00002.wav', '-of', '/w/chunk-00002', '-ojf', '-np', '-l', 'auto', '-t', '4', '-p', '1', '-bs', '5', '-bo', '5', '-sns', '-ng'];
  assert.deepEqual(q23.decodingArguments(kept, '/a.wav', '/out', 'en', true), ['-m', '/m', '-f', '/a.wav', '-of', '/out', '-ojf', '-np', '-l', 'en', '-t', '4', '-p', '1', '-bs', '5', '-bo', '5', '-sns', '-ng', '-et', '2.80', '-bs', '1']);
  assert.deepEqual(q23.probeArguments(kept, '/a.wav'), ['-m', '/m', '-f', '/a.wav', '-dl', '-t', '4', '-p', '1', '-ng']);
  assert.throws(() => q23.decodingArguments([...kept, '-nth', '0'], '/a.wav', '/out', 'auto', false), /other arguments/);
});

test('the language is read from one line and nothing else is kept', () => {
  const line = 'whisper_full_with_state: auto-detected language: tr (p = 0.539012)';
  assert.deepEqual(q23.readProbe(`loading /home/someone/model.bin\n${line}\n`), { tag: 'tr', p: 0.539012 });
  for (const bad of ['', `${line}\n${line}`, line.replace('0.539012', '1.500000'), line.replace('0.539012', 'nan'), ` ${line}`]) assert.deepEqual(q23.readProbe(bad), { tag: null, p: null });
});

/** A recogniser that answers from a table: `said[chunk] = { tag, p, auto, en }`, each answer a list of segments. */
function pretend(said, limit = Infinity) {
  const asked = [];
  const ask = (what) => { if (asked.length >= limit) throw new q23.OutOfTime(); asked.push(what); };
  return { asked, chunks: () => Object.keys(said).map(Number), audioUs: () => AUDIO,
    probe: (chunk) => { ask(`probe ${chunk}`); return { tag: said[chunk].tag, p: said[chunk].p }; },
    decode: (chunk, language, again) => { ask(`${language}${again ? ' again' : ''} ${chunk}`); return answer(language === 'auto' ? said[chunk].tag : language, ...said[chunk][language]); } };
}

test('a whole recording: what is decoded, what is said, and never a word of it', () => {
  const english = { tag: 'en', p: 0.95, auto: [part(0, 9, `quagga ${TEN}`)] };
  const said = Object.fromEntries([0, 1, 2, 3, 4, 5, 6, 7].map((chunk) => [chunk, english]));
  said[2] = { tag: 'tr', p: 0.57, auto: [part(50, 80, 'okapi okapi zebra okapi zebra zebra okapi okapi okapi zebra okapi')], en: [part(50, 70, `quagga ${TEN}`)] };
  const real = pretend(said);
  const lines = [];
  q23.reportRecording('RM03', q23.measure(real, (text) => lines.push(text)), (text) => lines.push(text));
  assert.deepEqual(real.asked.slice(8), ['auto 0', 'auto 1', 'auto 2', 'en 2', 'auto 3', 'auto 4', 'auto 5'], 'chunks 6 and 7 are only probed');
  const text = lines.join('\n');
  assert.doesNotMatch(text, /quagga|okapi|zebra|house/);
  assert.match(text, /^HEARD chunks=8 as-en=7 lowest-p=0\.95 .* otherwise=1 not-probed=0$/m);
  assert.match(text, /^CHUNK 2 50\.00-80\.00 heard=tr p=0\.57 .*reads-as-english=yes if-decoded-again=new-answer,words:11,lost:70\.00-80\.00,unlisted:0\.00$/m);
  assert.match(text, /^least-votes=3 GATE chunk=2 the-run's-language=en$/m);
  assert.match(text, /^least-votes=3 RULE RM03.*: PASSES$/m);
  assert.match(text, /^RULE what only the first answer had is listed: PASSES \(new answers=1 listed=10\.00 s/m);
});

test('time running out never makes a pass', () => {
  const english = { tag: 'en', p: 0.95, auto: [part(0, 9, TEN)] };
  for (const limit of [2, 5, 6]) {
    const lines = [];
    const said = { 0: english, 1: english, 2: { ...english, tag: 'tr', p: 0.5, en: [] }, 3: english };
    q23.reportRecording('RM03', q23.measure(pretend(said, limit), (text) => lines.push(text)), (text) => lines.push(text));
    assert.match(lines.join('\n'), /OUT OF TIME/);
    assert.doesNotMatch(lines.join('\n'), /PASSES/, `after ${limit} calls`);
  }
});

const posix = (file) => (process.platform === 'win32' ? file.replace(/^([A-Za-z]):/, (all, drive) => `/${drive.toLowerCase()}`).replaceAll('\\', '/') : file);
const hasShell = childProcess.spawnSync('sh', ['-c', 'test -x /bin/cp']).status === 0;

test('the stand-in keeps the audio and the arguments only while asked to', { skip: !hasShell }, () => {
  const folder = fs.mkdtempSync(path.join(os.tmpdir(), 'q23-'));
  const at = (name) => path.join(folder, name);
  fs.mkdirSync(at('chunks'));
  fs.writeFileSync(at('real'), '#!/bin/sh\nexit 7\n', { mode: 0o755 });
  fs.writeFileSync(at('stand-in'), q23.capturingScript(posix(at('real')), posix(at('chunks'))), { mode: 0o755 });
  fs.writeFileSync(at('chunk-00002.wav'), 'audio');
  const call = (...args) => childProcess.spawnSync('sh', [posix(at('stand-in')), ...args]).status;
  const args = ['-m', '/a model', '-f', posix(at('chunk-00002.wav')), '-of', posix(at('chunk-00002')), '-ojf'];
  assert.equal(call(...args), 7, 'without the file it is the real recogniser');
  fs.writeFileSync(at('chunks/capture'), '');
  assert.deepEqual([call('--help'), call(...args)], [7, 0]);
  assert.deepEqual(fs.readdirSync(at('chunks')).sort(), ['00002.args', '00002.wav', 'capture']);
  assert.deepEqual(fs.readFileSync(at('chunks/00002.args'), 'utf8').split('\n').slice(0, -1), args);
  assert.equal(fs.readFileSync(at('chunks/00002.wav'), 'utf8'), 'audio');
  assert.deepEqual(q23.readAnswer(fs.readFileSync(at('chunk-00002.json')), 2, AUDIO), { language: 'en', segments: [] });
  fs.rmSync(folder, { recursive: true, force: true });
});
