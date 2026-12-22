'use strict';
const assert = require('node:assert/strict');
const childProcess = require('node:child_process');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const test = require('node:test');
const { wordsOf, flags, judgeChunk, compare, chunkLines, recordingScript, repeatedChunks, SECOND } = require('./second-opinion.cjs');

const part = (from, to, text) => ({ from_us: from * SECOND, to_us: to * SECOND, words: wordsOf(text) });
const seg = (from, to, text, chunk, more = {}) => ({ start_us: from * SECOND, end_us: to * SECOND, text, alignment: { chunk_index: chunk }, ...more });
const none = { wordless_ranges: [], untranscribed_ranges: [], no_speech_ranges: [] };
const LOOP = [part(10, 11, 'zebra crossing'), part(11, 12, 'Zebra crossing.'), part(12, 13, 'zebra crossing')];
const FIRST = [part(0, 4, 'one two three four'), ...LOOP, part(20, 24, 'five six')];

test('the reading rule is the domain\'s', () => {
  const of = (...texts) => flags(texts.map((text) => ({ words: wordsOf(text) })));
  assert.deepEqual(of('a b', 'a b', 'a b', 'c'), [true, true, true, false]);
  assert.deepEqual(of('a b', 'a b', 'c'), [false, false, false], 'twice is speech');
  assert.deepEqual(of('a b c d', 'a x c d', 'a b c d'), [true, true, true], 'one inner word may differ from four words');
  assert.deepEqual(of('a b c', 'a x c', 'a b c'), [false, false, false]);
  assert.deepEqual(of('', '', ''), [false, false, false], 'a segment without words is never flagged');
  assert.deepEqual(of('yeah yeah yeah yeah yeah yeah yeah yeah'), [true]);
  assert.deepEqual(of('yeah yeah yeah yeah yeah yeah yeah'), [false], 'seven is below the line');
  assert.deepEqual(of('no no no no no no no no a b c d e f g h i'), [false], 'less than half of the segment');
  assert.deepEqual(wordsOf("Don't stop\u2026 \u266a 1.1kg"), ['dont', 'stop', '11kg']);
});

test('a flagged chunk is judged as the domain does', () => {
  const told = (second, guarded = null) => judgeChunk({ chunk: 0, first: FIRST, second, guarded });
  const stays = told(LOOP, [part(0, 4, 'one')]);
  assert.deepEqual([stays.r0v2, stays.r0v3], ['loop-stays', 'loop-dropped']);
  assert.equal(told(LOOP, LOOP).r0v3, 'loop-stays');
  assert.equal(told('failed', 'failed').r0v3, 'loop-stays');
  assert.equal(told([part(9, 14, 'new words')], []).r0v3, 'loop-dropped', 'words over the loop are not kept');
  const kept = told([part(20, 24, 'five six')]);
  assert.equal(kept.r0v2, 'second-kept');
  assert.deepEqual(kept.beside, { ranges: [{ from_us: 0, to_us: 4 * SECOND }], words: 4, first_words: 6, second_words: 2 });
  const lines = chunkLines('before', [kept], { ...none, untranscribed_ranges: [{ from_us: 3 * SECOND, to_us: 13 * SECOND }] }).join('\n');
  assert.match(lines, /lost=4\.00 s listed-as-untranscribed=1\.00 s words=4 of the first answer's 6/);
  assert.match(lines, /TOTAL chunks=1 lost=4\.00 s words=4/);
});

test('only a flagged segment may go, nothing may come, and no word is printed', () => {
  const speech = [seg(0, 4, 'quagga one two', 0), seg(30, 34, 'three', 1)];
  const loop = [seg(5, 6, 'zebra', 0, { repetition_suspected: true })];
  const run = (segments, coverage = none) => ({ segments, coverage });
  const good = compare('RM05', run([...speech, ...loop]), run(speech, { ...none, untranscribed_ranges: [{ from_us: 5 * SECOND, to_us: 6 * SECOND }] }), []);
  assert.deepEqual(good.rules, { 'only flagged words differ': true, 'no word at 0.00-25.00': false });
  assert.match(good.out.join('\n'), /untranscribed_ranges before=0\.00 s after=1\.00 s added=5\.00-6\.00/);
  assert.doesNotMatch(good.out.join('\n'), /zebra|quagga/);
  assert.equal(compare('RM09', run([...speech, ...loop]), run(loop), []).rules['only flagged words differ'], false, 'speech went');
  assert.equal(compare('RM09', run(speech), run([...speech, seg(8, 9, 'new', 0)]), []).rules['only flagged words differ'], false, 'a word came');
  assert.equal(compare('RM11', run([...speech, ...loop]), run(speech), []).rules['the transcript is identical'], false, 'RM11 may not even lose a loop');
  assert.equal(compare('RM11', run(speech), run(speech), []).rules['the transcript is identical'], true);
});

test('speech between two dropped loops of one chunk is not part of a loop', () => {
  const again = [part(26, 27, 'quagga'), part(27, 28, 'quagga'), part(28, 29, 'quagga')];
  const chunk = judgeChunk({ chunk: 0, first: [...FIRST, ...again], second: LOOP, guarded: [] });
  assert.equal(chunk.r0v3, 'loop-dropped');
  assert.deepEqual(chunk.loop, [{ from_us: 10 * SECOND, to_us: 13 * SECOND }, { from_us: 26 * SECOND, to_us: 29 * SECOND }]);
  const run = (segments) => ({ segments, coverage: none });
  const gone = [seg(11, 12, 'zebra crossing', 0), seg(20, 24, 'five six', 0), seg(27, 28, 'quagga', 0), seg(27, 28, 'quagga', 1)];
  const told = compare('RM09', run(gone), run([]), [chunk]);
  assert.deepEqual(told.out.filter((line) => line.startsWith('GONE-NOT-FLAGGED')).map((line) => line.replace(/words=\d+ part-of-a-dropped-loop-in-its-chunk=/, '')), [
    'GONE-NOT-FLAGGED chunk=0 11.00-12.00 true',
    'GONE-NOT-FLAGGED chunk=0 20.00-24.00 false',
    'GONE-NOT-FLAGGED chunk=0 27.00-28.00 true',
    'GONE-NOT-FLAGGED chunk=1 27.00-28.00 false',
  ]);
  assert.equal(told.rules['only flagged words differ'], false, 'the harness stays strict');
});

test('the stand-in keeps each decoding\'s answer and ends as the real recogniser did', { skip: process.platform === 'win32' && !process.env.Q25_SH }, () => {
  const folder = fs.mkdtempSync(path.join(os.tmpdir(), 'q25-'));
  const at = (name) => path.join(folder, name);
  fs.mkdirSync(at('answers'));
  const answer = JSON.stringify({ transcription: [{ offsets: { from: 1000, to: 40000 }, text: ' Hello there' }] });
  fs.writeFileSync(at('real'), `#!/bin/sh\ncase "$*" in *fail*) exit 3;; esac\nwhile [ "$1" != "-of" ]; do shift; [ $# -gt 0 ] || exit 0; done\necho '${answer}' > "$2.json"\n`, { mode: 0o755 });
  fs.writeFileSync(at('stand-in'), recordingScript(at('real'), at('answers')), { mode: 0o755 });
  const call = (chunk, ...args) => childProcess.spawnSync(at('stand-in'), ['-m', 'x', '-of', at(`chunk-${chunk}`), ...args], { env: {} }).status;
  assert.deepEqual([call('00002'), call('00002', '-et', '2.80', '-bs', '1'), call('00002', '-nth', '0'), call('00003', '--fail')], [0, 0, 0, 3]);
  assert.equal(childProcess.spawnSync(at('stand-in'), ['--help'], { env: {} }).status, 0);
  assert.deepEqual(fs.readdirSync(at('answers')).sort(), ['00002-first.json', '00002-guarded.json', '00002-second.json', '00003-first.failed']);
  const [two, three] = repeatedChunks(at('answers'));
  assert.deepEqual(two.first, [{ from_us: 51 * SECOND, to_us: 80 * SECOND, words: ['hello', 'there'] }], 'in the recording\'s time, cut at the chunk\'s end');
  assert.deepEqual([three.chunk, three.first, three.second], [3, 'failed', null]);
});
