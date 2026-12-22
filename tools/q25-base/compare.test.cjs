'use strict';
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const test = require('node:test');
const { verdict, missingWords, compareItem, lines, without, commonWords, SECOND } = require('./compare.cjs');
const { measure } = require('./run.cjs');

const seg = (from, to, text, chunk, more = {}) => ({ start_us: from * SECOND, end_us: to * SECOND, text, alignment: { chunk_index: chunk }, confidence: { value_basis_points: 5000 }, ...more });
const none = { wordless_ranges: [], untranscribed_ranges: [], no_speech_ranges: [] };
const r = (from, to) => ({ from_us: from * SECOND, to_us: to * SECOND });

test('time cut out of a range leaves the pieces around it', () => {
  assert.deepEqual(without([r(0, 10)], [r(2, 3), r(5, 12)]), [r(0, 2), r(3, 5)]);
  assert.equal(commonWords(['a', 'b', 'c'], ['a', 'x', 'c']), 2);
});

test('a dropped segment is one lost stretch with its evidence, and no word is printed', () => {
  const kept = seg(0, 5, 'zebra one two', 0);
  const result = compareItem({
    before: { segments: [kept, seg(6, 10, 'quagga three four five', 0)], coverage: none },
    after: { segments: [kept], coverage: { ...none, wordless_ranges: [r(5, 25)] } },
    shifted: { from_us: 0, segments: [seg(6.5, 9, 'quagga three four six', 0)] },
    reference: { turns: [{ start_s: 7, end_s: 9 }], unscored: [] },
  });
  assert.equal(result.lost.list.length, 1);
  const [lost] = result.lost.list;
  assert.deepEqual([lost.from_us, lost.to_us, lost.words, lost.wordless_us, lost.shifted_same_words, lost.reference.speech_us], [6 * SECOND, 10 * SECOND, 4, 4 * SECOND, 3, 2 * SECOND]);
  assert.equal(result.gained.list.length, 0);
  assert.deepEqual(result.changed_chunks, [{ chunk: 0, from_us: 0, to_us: 10 * SECOND, before: 7, after: 3, in_both: 3, lost: result.changed_chunks[0].lost }]);
  assert.equal(lost.verdict, 'SPEECH-IN-REFERENCE');
  assert.equal(result.changed_chunks[0].lost.words, 4);
  assert.equal(result.changed_chunks[0].lost.verdict, 'SPEECH-IN-REFERENCE');
  assert.doesNotMatch(lines('RM99', result).join('\n'), /zebra|quagga/);
});

test('words lost under a segment that still covers their time show as a changed chunk', () => {
  const result = compareItem({
    before: { segments: [seg(0, 10, 'a b c d', 2)], coverage: none }, after: { segments: [seg(0, 10, 'a d', 2)], coverage: none },
    shifted: { from_us: 0, segments: [] }, reference: null });
  assert.equal(result.lost.list.length, 0);
  assert.equal(result.changed_chunks[0].before - result.changed_chunks[0].after, 2);
});

test('an item is measured with the right command lines', () => {
  const folder = fs.mkdtempSync(path.join(os.tmpdir(), 'q25-'));
  const calls = [];
  const fake = (profile) => (step, args) => {
    calls.push(args);
    if (args[0] === 'ingest') return { exit: 0, seconds: 1, json: { data: { session_id: 'ses_1' } } };
    if (args[1] === 'retranscribe') {
      const from = args.includes('--from') ? Number(args[args.indexOf('--from') + 1]) : 0;
      return { exit: 0, seconds: 1, json: { status: 'complete', data: { revision: { revision_id: 'trv_1', local_asr: { covered_range: { from_us: from, to_us: 60 * SECOND }, decoding_profile: profile, model_profile: 'base', chunk_count: 2 } } } } };
    }
    return { exit: 0, seconds: 1, json: { data: { items: [seg(0, 5, 'one', 0)], next_cursor: null, transcript_coverage: { ...none, ranges_truncated: false } } } };
  };
  const result = measure({ id: 'RM99' }, 'video', { before: fake('r0-v2'), after: fake('r0-v3') }, folder);
  assert.equal(result.lost.list.length + result.gained.list.length, 0);
  assert.deepEqual(calls.filter((args) => args[1] === 'retranscribe').map((args) => args.slice(3)), [[], [], ['--from', '12500000', '--to', '60000000']]);
});

test('the rule takes the first line that fits', () => {
  const one = (words, same, more = {}) => verdict({ words, shifted_same_words: same, shifted_heard: true, flagged_as_loop: false, reference: null, ...more });
  assert.equal(one(5, 5, { shifted_heard: false }), 'UNDECIDED');
  assert.equal(one(3, 2), 'PROBABLY-SPEECH');
  assert.equal(one(4, 2, { flagged_as_loop: true }), 'PROBABLY-SPEECH');
  assert.equal(one(5, 0), 'probably-invented');
  assert.equal(one(9, 1, { flagged_as_loop: true }), 'probably-invented');
  assert.equal(one(5, 2), 'UNDECIDED');
  assert.equal(one(2, 2), 'UNDECIDED');
  assert.equal(one(2, 0, { reference: { speech_us: 0 } }), 'probably-invented');
  assert.equal(one(2, 0, { reference: { speech_us: 1 } }), 'SPEECH-IN-REFERENCE');
});

test('a chunk that lost words under a covering segment is judged, one that only differs is not', () => {
  const run = (text) => ({ segments: [seg(0, 10, text, 2)], coverage: none });
  const shifted = { from_us: 0, segments: [seg(0, 10, 'x b c d y', 0)] };
  const lost = compareItem({ before: run('a b c d e'), after: run('a e'), shifted, reference: null }).changed_chunks[0];
  assert.deepEqual([lost.lost.words, lost.lost.shifted_same_words, lost.lost.verdict], [3, 3, 'PROBABLY-SPEECH']);
  assert.equal(compareItem({ before: run('a b c'), after: run('a z c'), shifted, reference: null }).changed_chunks[0].lost, null);
  const word = (text) => text.split(' ').map((entry, at_us) => ({ word: entry, at_us }));
  assert.deepEqual(missingWords(word('a b a c'), word('a c')).map((entry) => entry.word).length, 2);
});
