'use strict';

// Pure readers of the upgrade check's on-screen text part (`upgrade.cjs --include-ocr`): what the
// plan, `setup check` and `vsift ocr` say about the managed OCR runner before and after an upgrade.
//
// The OCR runner is the first optional tool whose pin moved (0.1.0 to 0.2.0, #764). An upgrade of
// VSift leaves the installed runner alone: it must go on reading, `setup check` must name the
// update and the step that installs it, and that step must work. Everything here reads JSON the
// product printed and throws a QualificationError that names what it found instead; nothing here
// runs a command, so each rule has a unit test.

const { expect } = require('./common.cjs');

/** The optional group's name, and the managed component inside it. */
const GROUP = 'ocr';
const COMPONENT = 'ocr_runner';
/**
 * The words the fixture F05 draws for its whole length (fixtures/corpus/README.md, F05-E04): the
 * two `P13 managed smoke` searches for.
 */
const WORDS = Object.freeze(['4407', 'invoice']);

/** The runner version a `setup plan --include ocr` would install. */
function plannedRunner(plan) {
  const group = (plan.data.optional_components || []).find((entry) => entry.name === GROUP);
  expect(group !== undefined, `the plan lists no ${GROUP} group (on-screen text can be installed from 0.3.0)`);
  expect(group.status === 'included', `the plan's ${GROUP} group is ${group.status}`);
  const actions = group.actions.filter((action) => action.component === COMPONENT);
  expect(actions.length === 1, `the plan holds ${actions.length} actions for ${COMPONENT}`);
  return actions[0].version;
}

/** The runner version `setup check` reports installed from the managed store; the check itself must pass. */
function installedRunner(check) {
  expect(check.status === 'ready', `setup check is ${check.status}`);
  const group = (check.optional_components || []).find((entry) => entry.name === GROUP);
  expect(group !== undefined && group.status === 'installed', `setup check says ${GROUP} is ${group === undefined ? 'absent' : group.status}`);
  const runner = group.components.find((component) => component.component === COMPONENT);
  expect(runner !== undefined && runner.source === 'managed', `setup check's ${COMPONENT} is ${JSON.stringify(runner)}`);
  return runner.version;
}

/** The updates of the runner that `setup check` names. */
function runnerUpdates(check) {
  expect(Array.isArray(check.managed_updates), 'setup check has no managed_updates array');
  return check.managed_updates.filter((update) => update.component === COMPONENT);
}

/**
 * The arguments of the plan that `setup check` tells the person to review, with the options read
 * from its own sentence, so the check does what VSift said and not what this tool knows. The
 * sentence leaves out `--profile`, which `setup plan` requires; `desktop` is what install.md's
 * command for this update gives.
 */
function planArguments(nextStep) {
  const step = /\breview setup plan((?: --include [a-z_]+)*), then accept it with setup install\b/.exec(nextStep);
  expect(step !== null, `the step is not "review setup plan ..., then accept it with setup install": ${JSON.stringify(nextStep)}`);
  const options = step[1].split(' ').filter((word) => word !== '');
  expect(options.includes(GROUP), `the step does not include ${GROUP}, so its plan would leave the runner out: ${JSON.stringify(nextStep)}`);
  return ['setup', 'plan', '--profile', 'desktop', ...options];
}

/**
 * The one update `setup check` must name after the upgrade: from the runner still installed to
 * another version, with the step that installs it.
 */
function namedUpdate(check, installed) {
  const updates = runnerUpdates(check);
  expect(
    updates.length === 1,
    `setup check names ${updates.length} updates for ${COMPONENT}; expected one. ` +
      'If both versions pin the same runner there is nothing to check: start from a version with an earlier runner',
  );
  const [update] = updates;
  expect(update.selected_version === installed, `the update is from ${update.selected_version}, the installed runner is ${installed}`);
  expect(update.reviewed_version !== installed, `the update is from ${installed} to itself`);
  return { to: update.reviewed_version, plan: planArguments(update.next_step), step: update.next_step };
}

/** Which engine read, from a complete `vsift ocr` answer that read something. */
function readingOf(answer) {
  const { data } = answer;
  expect(answer.status === 'complete' && data.coverage.pending === 0 && data.coverage.failed === 0, `ocr is ${answer.status}: ${JSON.stringify(data && data.coverage)}`);
  expect(data.index !== null && data.index.lines > 0, 'ocr read no line');
  return {
    runner: data.index.engine.runner_version,
    digest: data.index.engine.runner_sha256,
    index: data.index.index_id,
    readNow: data.read_now,
    lines: data.index.lines,
  };
}

/**
 * The `match` values of a whole-word hit (docs/contracts/cli-v1.md). Later versions add part-word
 * tiers (`word_start` and others) and may add more, so any other value is not a whole word.
 */
const WHOLE_WORD = Object.freeze(['phrase', 'all_terms', 'part']);

/**
 * The whole-word hits of one word's `ocr search`, each as its recognised text and its time: what an
 * upgrade must not change. Every other member may differ between versions and is not compared.
 */
function wholeWordHits(search, word) {
  expect(['complete', 'partial'].includes(search.status), `ocr search ${word}: ${JSON.stringify(search.error || search.status)}`);
  expect(search.data.next_cursor === null, `ocr search ${word} has more than one page of hits, and only the first is read here`);
  return search.data.hits
    .filter((hit) => WHOLE_WORD.includes(hit.match))
    .map((hit) => `${word}: ${JSON.stringify(hit.text)} at ${hit.frame.time_us}-${hit.last_time_us} us`);
}

/** Requires every whole-word hit of `before` in `after`, with the same text and time; `after` may hold more. */
function requireSameHits(before, after) {
  const lost = before.filter((hit) => !after.includes(hit));
  expect(lost.length === 0, `lost or moved: ${lost.join('; ')}. Found: ${after.join('; ') || 'none'}`);
}

/** Requires that a read was made by the runner of a managed version such as `ocr-runner-0.1.0-r1-linux-x64`. */
function requireRunner(reading, version) {
  expect(version.startsWith(`ocr-runner-${reading.runner}-`), `the runner that read says ${reading.runner}, the installed one is ${version}`);
}

module.exports = { COMPONENT, GROUP, WORDS, installedRunner, namedUpdate, plannedRunner, readingOf, requireRunner, requireSameHits, runnerUpdates, wholeWordHits };
