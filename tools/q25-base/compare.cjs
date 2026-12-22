'use strict';

// THROWAWAY BRANCH ONLY (story Q25, never merged). What one recording's words
// become from decoding profile r0-v2 to r0-v3: counts and times, never a word.
//
// Both runs cut the recording into the same chunks on the same runner, so a
// chunk whose first pass was not dropped decodes to the same words. Segments
// are compared as whole recordings; a stretch is time that one run's segments
// cover and the other's do not.

const checks = require('../p14-campaigns/lib/real-media-checks.cjs');

const SECOND = 1_000_000;
/** A difference shorter than this is a moved segment edge, not a stretch; its count is still reported. */
const SHORTEST_STRETCH_US = SECOND / 4;

const wordsOf = (segment) => checks.words(segment.text);
const written = (segments) => segments.filter((segment) => wordsOf(segment).length > 0);
const overlap = (a, b) => Math.max(0, Math.min(a.to_us, b.to_us) - Math.max(a.from_us, b.from_us));
const span = (segment) => ({ from_us: segment.start_us, to_us: segment.end_us });
const covered = (range, ranges) => checks.mergeRanges(ranges || []).reduce((total, other) => total + overlap(range, other), 0);

/** The words of `segments` with a time each: spread evenly over their segment. */
function timedWords(segments) {
  return written(segments).flatMap((segment) => {
    const list = wordsOf(segment);
    const step = (segment.end_us - segment.start_us) / list.length;
    return list.map((word, index) => ({ word, at_us: segment.start_us + step * (index + 0.5) }));
  });
}

/** `ranges` without the time `holes` cover. */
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

/** How many words of `a` are in `b` in the same order (longest common subsequence). */
function commonWords(a, b) {
  let row = new Array(b.length + 1).fill(0);
  for (const left of a) {
    const next = [0];
    for (let index = 0; index < b.length; index += 1) {
      next.push(left === b[index] ? row[index] + 1 : Math.max(row[index + 1], next[index]));
    }
    row = next;
  }
  return row[b.length];
}

const within = (list, range, slack = 0) => list.filter((entry) => entry.at_us >= range.from_us - slack && entry.at_us < range.to_us + slack).map((entry) => entry.word);

/** What the listened reference says about a stretch: `null` when the item has none. */
function referenceOver(range, reference) {
  if (!reference) return null;
  const ranges = (list) => list.map((entry) => ({ from_us: Math.round(entry.start_s * SECOND), to_us: Math.round(entry.end_s * SECOND) }));
  return { speech_us: covered(range, ranges(reference.turns)), unscored_us: covered(range, ranges(reference.unscored)), no_speech_us: covered(range, reference.no_speech_us || []) };
}

/** Every stretch `from` wrote words over and `to` did not. */
function stretches(from, to, evidence) {
  const words = timedWords(from.segments);
  const other = timedWords(to.segments);
  const shifted = timedWords(evidence.shifted.segments);
  const all = without(written(from.segments).map(span), written(to.segments).map(span));
  const kept = all.filter((range) => range.to_us - range.from_us >= SHORTEST_STRETCH_US);
  return {
    shorter: all.length - kept.length,
    list: kept.map((range) => {
      const own = within(words, range);
      const near = within(shifted, range, 2 * SECOND);
      const sources = written(from.segments).filter((segment) => overlap(span(segment), range) > 0);
      return {
        ...range,
        words: own.length,
        // Words that only moved: `to` has them within two seconds of the stretch.
        words_kept_near: commonWords(own, within(other, range, 2 * SECOND)),
        flagged_as_loop: sources.some((segment) => segment.repetition_suspected === true),
        chunks: [...new Set(sources.map((segment) => (segment.alignment ? segment.alignment.chunk_index : null)))],
        confidence_bp: sources.map((segment) => (segment.confidence ? segment.confidence.value_basis_points : null)),
        wordless_us: covered(range, to.coverage.wordless_ranges),
        untranscribed_us: covered(range, to.coverage.untranscribed_ranges),
        no_speech_us: covered(range, to.coverage.no_speech_ranges),
        // The r0-v2 run with its chunks cut half a step later, in a session of its own.
        shifted_heard: range.from_us >= evidence.shifted.from_us,
        shifted_words: within(shifted, range).length,
        shifted_same_words: commonWords(own, near),
        reference: referenceOver(range, evidence.reference),
      };
    }),
  };
}

/**
 * Runs of words `from` wrote and `to` did not where both have segments: a pass
 * dropped inside a stretch that a neighbouring segment's times still cover.
 */
function changedChunks(from, to) {
  const byChunk = (segments) => {
    const map = new Map();
    for (const segment of written(segments)) {
      const chunk = segment.alignment ? segment.alignment.chunk_index : null;
      map.set(chunk, [...(map.get(chunk) || []), segment]);
    }
    return map;
  };
  const a = byChunk(from.segments);
  const b = byChunk(to.segments);
  return [...new Set([...a.keys(), ...b.keys()])].sort((x, y) => x - y).flatMap((chunk) => {
    const left = (a.get(chunk) || []).flatMap(wordsOf);
    const right = (b.get(chunk) || []).flatMap(wordsOf);
    if (left.join(' ') === right.join(' ')) return [];
    const both = [...(a.get(chunk) || []), ...(b.get(chunk) || [])];
    return [{ chunk, from_us: Math.min(...both.map((s) => s.start_us)), to_us: Math.max(...both.map((s) => s.end_us)), before: left.length, after: right.length, in_both: commonWords(left, right) }];
  });
}

/** The whole comparison of one item. A run is `{ segments, coverage }`; the shifted one also says where it starts. */
function compareItem({ before, after, shifted, reference }) {
  const evidence = { shifted, reference };
  return {
    words: { before: timedWords(before.segments).length, after: timedWords(after.segments).length, shifted_before: timedWords(shifted.segments).length },
    lost: stretches(before, after, evidence),
    gained: stretches(after, before, evidence),
    changed_chunks: changedChunks(before, after),
  };
}

const s = (us) => (us / SECOND).toFixed(2);

function referenceText(reference) {
  if (!reference) return 'none';
  return `speech ${s(reference.speech_us)}, unscored ${s(reference.unscored_us)}, no speech ${s(reference.no_speech_us)}`;
}

/** One line a stretch: numbers only. */
function lines(id, result) {
  const out = [`Q25 ${id} words r0-v2=${result.words.before} r0-v3=${result.words.after} shifted-r0-v2=${result.words.shifted_before}`];
  for (const [name, side] of [['LOST', result.lost], ['GAINED', result.gained]]) {
    out.push(`Q25 ${id} ${name} stretches=${side.list.length} shorter-than-0.25s=${side.shorter}`);
    for (const one of side.list) {
      out.push(`Q25 ${id} ${name} ${s(one.from_us)}-${s(one.to_us)} words=${one.words} kept-near=${one.words_kept_near} loop=${one.flagged_as_loop} chunks=${one.chunks.join(',')} conf-bp=${one.confidence_bp.join(',')}`
        + ` wordless=${s(one.wordless_us)} untranscribed=${s(one.untranscribed_us)} no-speech=${s(one.no_speech_us)}`
        + ` shifted=${one.shifted_heard ? `words:${one.shifted_words},same:${one.shifted_same_words}` : 'not-heard'} reference=[${referenceText(one.reference)}]`);
    }
  }
  out.push(`Q25 ${id} CHANGED-CHUNKS ${result.changed_chunks.length}`);
  for (const one of result.changed_chunks) out.push(`Q25 ${id} CHUNK ${one.chunk} ${s(one.from_us)}-${s(one.to_us)} before=${one.before} after=${one.after} in-both=${one.in_both}`);
  return out;
}

module.exports = { compareItem, lines, without, commonWords, SECOND };
