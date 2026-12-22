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

/**
 * The planner's rule for a lost stretch, fixed on 2026-12-22 before any run: the
 * first line that fits. An indication, not proof: both runs use one model.
 * Inside RM11's confirmed turns the reference decides. A stretch that holds no
 * whole word is a moved segment edge, not a stretch r0-v2 wrote words in.
 */
function verdict(one) {
  if (one.words === 0) return 'no-word';
  if (one.reference && one.reference.speech_us > 0) return 'SPEECH-IN-REFERENCE';
  // The planner, 2026-12-22 after the `base` run: on RM11 the reference comes before line 1.
  if (one.reference && one.reference.no_speech_us > 0 && one.reference.no_speech_us >= one.to_us - one.from_us) return 'invented-in-reference';
  if (!one.shifted_heard) return 'UNDECIDED';
  if (one.words >= 3 && one.shifted_same_words * 2 >= one.words) return 'PROBABLY-SPEECH';
  if (one.shifted_same_words === 0 || one.flagged_as_loop) return 'probably-invented';
  return 'UNDECIDED';
}

/** The words of `a` that no longest common subsequence with `b` keeps, each with its time. */
function missingWords(a, b) {
  const table = [new Array(b.length + 1).fill(0)];
  for (const left of a) {
    const above = table[table.length - 1];
    const row = [0];
    for (let index = 0; index < b.length; index += 1) row.push(left.word === b[index].word ? above[index] + 1 : Math.max(above[index + 1], row[index]));
    table.push(row);
  }
  const missing = [];
  let i = a.length;
  let j = b.length;
  while (i > 0) {
    if (j > 0 && a[i - 1].word === b[j - 1].word) { i -= 1; j -= 1; } else if (j > 0 && table[i][j - 1] >= table[i - 1][j]) j -= 1;
    else { missing.unshift(a[i - 1]); i -= 1; }
  }
  return missing;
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
  // Where `to` has a segment that holds no word (a sound mark): it counts as transcribed.
  const wordlessSegments = to.segments.filter((segment) => wordsOf(segment).length === 0).map(span);
  return {
    shorter: all.length - kept.length,
    list: kept.map((range) => {
      const own = within(words, range);
      const near = within(shifted, range, 2 * SECOND);
      const sources = written(from.segments).filter((segment) => overlap(span(segment), range) > 0);
      const one = {
        ...range,
        words: own.length,
        // Words that only moved: `to` has them within two seconds of the stretch.
        words_kept_near: commonWords(own, within(other, range, 2 * SECOND)),
        flagged_as_loop: sources.every((segment) => segment.repetition_suspected === true),
        chunks: [...new Set(sources.map((segment) => (segment.alignment ? segment.alignment.chunk_index : null)))],
        confidence_bp: sources.map((segment) => (segment.confidence ? segment.confidence.value_basis_points : null)),
        wordless_us: covered(range, to.coverage.wordless_ranges),
        untranscribed_us: covered(range, to.coverage.untranscribed_ranges),
        no_speech_us: covered(range, to.coverage.no_speech_ranges),
        // What is on none of the three lists, and how much of that a segment without words covers.
        unlisted: without([range], [...to.coverage.wordless_ranges, ...to.coverage.untranscribed_ranges, ...to.coverage.no_speech_ranges]),
        untranscribed: without([range], without([range], to.coverage.untranscribed_ranges)),
        wordless_segments: wordlessSegments,
        // The r0-v2 run with its chunks cut half a step later, in a session of its own.
        shifted_heard: range.from_us >= evidence.shifted.from_us,
        shifted_words: within(shifted, range).length,
        shifted_same_words: commonWords(own, near),
        reference: referenceOver(range, evidence.reference),
      };
      return { ...one, verdict: verdict(one) };
    }),
  };
}

/**
 * Every chunk whose words changed. One that has fewer words than before lost
 * some: those words, over the time they span, are read by the same rule. One
 * whose words only differ is counted, not judged.
 */
function changedChunks(from, to, evidence) {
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
  const shifted = timedWords(evidence.shifted.segments);
  return [...new Set([...a.keys(), ...b.keys()])].sort((x, y) => x - y).flatMap((chunk) => {
    const left = timedWords(a.get(chunk) || []);
    const right = timedWords(b.get(chunk) || []);
    const text = (list) => list.map((entry) => entry.word);
    if (text(left).join(' ') === text(right).join(' ')) return [];
    const both = [...(a.get(chunk) || []), ...(b.get(chunk) || [])];
    const entry = { chunk, from_us: Math.min(...both.map((s) => s.start_us)), to_us: Math.max(...both.map((s) => s.end_us)), before: left.length, after: right.length, in_both: commonWords(text(left), text(right)) };
    if (right.length >= left.length) return [{ ...entry, lost: null }];
    const missing = missingWords(left, right);
    const range = { from_us: Math.floor(missing[0].at_us), to_us: Math.ceil(missing[missing.length - 1].at_us) + 1 };
    const sources = (a.get(chunk) || []).filter((segment) => missing.some((word) => word.at_us >= segment.start_us && word.at_us < segment.end_us));
    const lost = {
      ...range,
      words: missing.length,
      flagged_as_loop: sources.every((segment) => segment.repetition_suspected === true),
      shifted_heard: range.from_us >= evidence.shifted.from_us,
      shifted_same_words: commonWords(text(missing), within(shifted, range, 2 * SECOND)),
      // Only the time around each missing word, so a turn beside a kept word does not count.
      reference: evidence.reference ? { ...referenceOver(range, evidence.reference), speech_us: missing.reduce((total, word) => total + referenceOver({ from_us: Math.floor(word.at_us), to_us: Math.floor(word.at_us) + 1 }, evidence.reference).speech_us, 0) } : null,
    };
    return [{ ...entry, lost: { ...lost, verdict: verdict(lost) } }];
  });
}

/**
 * What a rule would do that leaves r0-v2 alone and takes the other run's silence
 * as a second opinion on a flagged loop: a flagged stretch over which `after`
 * has no word is dropped, the rest stays. Read from the two runs, not decoded.
 */
function loopsOf(before, after) {
  const flagged = written(before.segments).filter((segment) => segment.repetition_suspected === true);
  const other = written(after.segments).map(span);
  const silent = flagged.filter((segment) => covered(span(segment), other) === 0);
  const count = (list) => list.reduce((total, segment) => total + wordsOf(segment).length, 0);
  const ranges = (list) => checks.mergeRanges(list.map(span));
  return { flagged_words: count(flagged), flagged: ranges(flagged), dropped_words: count(silent), dropped: ranges(silent) };
}

/** The planner's pass rule: lost speech fails, an undecided stretch goes to the planner. */
function outcome(result) {
  const verdicts = [...result.lost.list, ...result.changed_chunks.map((entry) => entry.lost).filter(Boolean)].map((one) => one.verdict);
  if (verdicts.some((one) => one === 'SPEECH-IN-REFERENCE' || one === 'PROBABLY-SPEECH')) return 'FAILS';
  return verdicts.includes('UNDECIDED') ? 'TO-THE-PLANNER' : 'PASSES';
}

/** The whole comparison of one item. A run is `{ segments, coverage }`; the shifted one also says where it starts. */
function compareItem({ before, after, shifted, reference }) {
  const evidence = { shifted, reference };
  return {
    words: { before: timedWords(before.segments).length, after: timedWords(after.segments).length, shifted_before: timedWords(shifted.segments).length },
    lost: stretches(before, after, evidence),
    gained: stretches(after, before, evidence),
    changed_chunks: changedChunks(before, after, evidence),
    loops: loopsOf(before, after),
  };
}

const s = (us) => (us / SECOND).toFixed(2);

function referenceText(reference) {
  if (!reference) return 'none';
  return `speech ${s(reference.speech_us)}, unscored ${s(reference.unscored_us)}, no speech ${s(reference.no_speech_us)}`;
}

const times = (ranges) => (ranges.length === 0 ? 'none' : ranges.map((range) => `${s(range.from_us)}-${s(range.to_us)}`).join(','));

/** One line a stretch: numbers only. */
function lines(id, result) {
  const out = [`Q25 ${id} words r0-v2=${result.words.before} r0-v3=${result.words.after} shifted-r0-v2=${result.words.shifted_before}`];
  for (const [name, side] of [['LOST', result.lost], ['GAINED', result.gained]]) {
    out.push(`Q25 ${id} ${name} stretches=${side.list.length} shorter-than-0.25s=${side.shorter}`);
    for (const one of side.list) {
      out.push(`Q25 ${id} ${name} ${name === 'LOST' ? one.verdict : 'counted'} ${s(one.from_us)}-${s(one.to_us)} words=${one.words} kept-near=${one.words_kept_near} loop=${one.flagged_as_loop} chunks=${one.chunks.join(',')} conf-bp=${one.confidence_bp.join(',')}`
        + ` wordless=${s(one.wordless_us)} untranscribed=${s(one.untranscribed_us)} no-speech=${s(one.no_speech_us)}`
        + ` untranscribed-at=${times(one.untranscribed)} unlisted-at=${times(one.unlisted)} unlisted-under-a-segment-without-words=${s(one.unlisted.reduce((total, range) => total + covered(range, one.wordless_segments), 0))}`
        + ` shifted=${one.shifted_heard ? `words:${one.shifted_words},same:${one.shifted_same_words}` : 'not-heard'} reference=[${referenceText(one.reference)}]`);
    }
  }
  out.push(`Q25 ${id} CHANGED-CHUNKS ${result.changed_chunks.length}`);
  for (const one of result.changed_chunks) out.push(`Q25 ${id} CHUNK ${one.chunk} ${s(one.from_us)}-${s(one.to_us)} before=${one.before} after=${one.after} in-both=${one.in_both}`
    + (one.lost ? ` LOST ${one.lost.verdict} ${s(one.lost.from_us)}-${s(one.lost.to_us)} words=${one.lost.words} loop=${one.lost.flagged_as_loop} shifted=${one.lost.shifted_heard ? `same:${one.lost.shifted_same_words}` : 'not-heard'}` : ' counted'));
  out.push(`Q25 ${id} LOOPS r0-v2 flagged words=${result.loops.flagged_words} at=${times(result.loops.flagged)}; r0-v3 has no word over words=${result.loops.dropped_words} at=${times(result.loops.dropped)}`);
  const tally = {};
  for (const one of [...result.lost.list, ...result.changed_chunks.map((entry) => entry.lost).filter(Boolean)]) tally[one.verdict] = (tally[one.verdict] || 0) + 1;
  out.push(`Q25 ${id} VERDICTS ${JSON.stringify(tally)} (a chunk and its stretch are both counted)`);
  out.push(`Q25 ${id} OUTCOME ${outcome(result)}`);
  return out;
}

module.exports = { verdict, outcome, loopsOf, missingWords, compareItem, lines, without, commonWords, SECOND };
