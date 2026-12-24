'use strict';

const test = require('node:test');
const assert = require('node:assert/strict');
const childProcess = require('node:child_process');
const fs = require('node:fs');
const path = require('node:path');

const ocr = require('../lib/ocr-upgrade.cjs');

const repository = path.join(__dirname, '..', '..', '..');
const read = (relative) => fs.readFileSync(path.join(repository, relative), 'utf8');
const example = (name) => JSON.parse(read(`schemas/v1/examples/${name}`));

const OLD = 'ocr-runner-0.1.0-r1-linux-x64';
const NEW = 'ocr-runner-0.2.0-r1-linux-x64';
/** The sentence `managed_update_next_step` writes for the runner (crates/vsift-contract). */
const STEP = `The reviewed build is now ${NEW}: review setup plan --include ocr, then accept it with setup install, which selects it.`;

/** A `setup check` answer with the runner installed; the shape is the committed example's. */
function check({ version = OLD, updates = [] } = {}) {
  const document = example('setup-check.optional-installed.json');
  document.optional_components.push({ name: 'ocr', status: 'installed', add_command: null, next_step: 'x', components: [{ component: 'ocr_runner', source: 'managed', version }] });
  document.managed_updates = updates;
  return document;
}

const update = (changes = {}) => ({ component: 'ocr_runner', selected_version: OLD, reviewed_version: NEW, reason: 'maintenance', next_step: STEP, ...changes });

test('the installed runner is read from the managed row, and a check that does not pass is a failure', () => {
  assert.equal(ocr.installedRunner(check()), OLD);
  assert.throws(() => ocr.installedRunner({ ...check(), status: 'blocked' }), /setup check is blocked/);
  assert.throws(() => ocr.installedRunner(example('setup-check.optional-installed.json')), /ocr is absent/);
  const registered = check();
  registered.optional_components.at(-1).components[0].source = 'registered';
  assert.throws(() => ocr.installedRunner(registered), /"source":"registered"/);
});

test('the update must be the one from the installed runner, and its step becomes the plan', () => {
  const named = ocr.namedUpdate(check({ updates: [update()] }), OLD);
  assert.deepEqual(named, { to: NEW, plan: ['setup', 'plan', '--profile', 'desktop', '--include', 'ocr'], step: STEP });
  const whisper = update({ component: 'whisper_cli' });
  assert.deepEqual(ocr.runnerUpdates(check({ updates: [whisper] })), []);
  assert.equal(ocr.namedUpdate(check({ updates: [whisper, update()] }), OLD).to, NEW);
  assert.throws(() => ocr.namedUpdate(check(), OLD), /names 0 updates.*start from a version with an earlier runner/);
  assert.throws(() => ocr.namedUpdate(check({ updates: [update(), update()] }), OLD), /names 2 updates/);
  assert.throws(() => ocr.namedUpdate(check({ updates: [update({ selected_version: 'other' })] }), OLD), /the update is from other/);
  assert.throws(() => ocr.namedUpdate(check({ updates: [update({ reviewed_version: OLD })] }), OLD), /to itself/);
  assert.throws(() => ocr.runnerUpdates({}), /no managed_updates array/);
});

test('a step that would leave the runner out, or says something else, is a failure', () => {
  const withStep = (step) => () => ocr.namedUpdate(check({ updates: [update({ next_step: step })] }), OLD);
  // What setup check said before #764: that plan does not hold the runner.
  assert.throws(withStep(STEP.replace(' --include ocr', '')), /does not include ocr/);
  assert.throws(withStep(STEP.replace('--include ocr', '--include speakers')), /does not include ocr/);
  assert.throws(withStep('Run setup install again.'), /the step is not/);
});

test('the step this library reads is the sentence the product writes', () => {
  const contract = read('crates/vsift-contract/tests/setup_managed_update_contract.rs').replace(/\\\n\s*/g, '');
  assert.ok(contract.includes(`"${STEP}"`), 'setup check writes another sentence: change STEP and planArguments together');
});

test('the planned runner is the included group\'s one action', () => {
  const plan = example('setup-plan.optional-offered.json');
  assert.throws(() => ocr.plannedRunner(plan), /group is not_included/);
  const group = plan.data.optional_components.find((entry) => entry.name === 'ocr');
  group.status = 'included';
  assert.throws(() => ocr.plannedRunner(plan), /holds 0 actions/);
  group.actions = [{ component: 'ocr_runner', version: NEW }];
  assert.equal(ocr.plannedRunner(plan), NEW);
  plan.data.optional_components = [];
  assert.throws(() => ocr.plannedRunner(plan), /lists no ocr group/);
});

test('a reading names the engine that made it; a partial or empty one is a failure', () => {
  const answer = example('ocr.json');
  const reading = ocr.readingOf(answer);
  assert.deepEqual(reading, { runner: '0.1.0', digest: '1'.repeat(64), index: answer.data.index.index_id, readNow: 2, lines: 4 });
  ocr.requireRunner(reading, OLD);
  assert.throws(() => ocr.requireRunner(reading, NEW), /says 0\.1\.0, the installed one is ocr-runner-0\.2\.0/);
  assert.throws(() => ocr.readingOf(example('ocr.partial.json')), /ocr is partial/);
  answer.data.index.lines = 0;
  assert.throws(() => ocr.readingOf(answer), /read no line/);
});

test('a word counts only when a hit\'s own text holds it', () => {
  const search = example('ocr-search.json');
  assert.equal(ocr.holdsWord(search, 'dialog'), true);
  assert.equal(ocr.holdsWord(search, '4407'), false);
  search.data.hits = [];
  assert.equal(ocr.holdsWord(search, 'dialog'), false);
});

test('F05 is the fixture the words come from', () => {
  assert.match(read('fixtures/corpus/README.md'), /\| F05-E04 \| 0-20 s \| invoice 4407 \|/);
  assert.ok(fs.existsSync(path.join(repository, 'fixtures', 'corpus', 'generated', 'F05.mp4')));
});

test('only a dispatch turns it on, and only the Ubuntu job gets it', () => {
  for (const file of ['p14-local-upgrade.yml', 'p14-published-artifacts.yml']) {
    const text = read(`.github/workflows/${file}`);
    assert.equal(text.split('      include_ocr:\n').length - 1, 1, `${file} declares the input more than once`);
    assert.match(text, /workflow_dispatch:\n {4}inputs:\n(?: {6,}.*\n)*? {6}include_ocr:\n {8}description: .*\n {8}type: boolean\n {8}default: false\n/, file);
    assert.match(text, /if \[ "\$\{INCLUDE_OCR\}" = "true" \] && \[ "\$\{RUNNER_OS\}" = "Linux" \]; then\n\s+ocr_args=\(--include-ocr\)/, file);
  }
});

test('a from-version without on-screen text is refused before anything is installed', { skip: process.platform !== 'linux' }, () => {
  const result = childProcess.spawnSync(
    process.execPath,
    [path.join(__dirname, '..', 'upgrade.cjs'), '--mode', 'registry', '--from-version', '0.2.4', '--from-commit', 'a'.repeat(40), '--to-version', '0.4.0', '--to-version-line', 'x', '--work', 'unused', '--repo', repository, '--include-ocr'],
    { encoding: 'utf8' },
  );
  assert.equal(result.status, 1);
  assert.match(result.stderr, /needs a from-version of 0\.3\.0 or later/);
});
