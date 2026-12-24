'use strict';

// The npm signature check (#762, L-320): what it records, and the one failure it may take to npm's
// second host. No network and no npm: both are stand-ins.
//
// fixtures/npm-signatures/ holds RECORDED answers: the complete attestations of two packages at
// 0.4.1-rc.2 and the registry's key list (registry.npmjs.org, 2026-12-23), and the key list npm
// 10.9.9 took from Sigstore's TUF repository (2026-12-24). The two failed jobs did not keep the
// answer they got, so every INCOMPLETE answer below is SYNTHETIC: a recorded one with npm's publish
// attestation taken out.
//
// Each refusal breaks one condition and leaves the others met, and the stand-in for the second
// audit passes, so a refusal test fails when its rule is removed.

const test = require('node:test');
const assert = require('node:assert/strict');
const crypto = require('node:crypto');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');

const { QualificationError, Recorder, USER_AGENT } = require('../lib/common.cjs');
const { ANSWER_LIMIT_BYTES, PUBLISH_PREDICATE, attestationsPath, checkNpmSignatures, describeAnswer, readAnswer } = require('../lib/npm-signatures.cjs');

const VERSION = '0.4.1-rc.2';
const LINUX = '@vsift/linux-x64';
const FIRST = 'registry.npmjs.org';
const SECOND = 'registry.npmjs.com';
const CHECK = 'npm audit signatures';

const fixture = (name) => fs.readFileSync(path.join(__dirname, 'fixtures', 'npm-signatures', name), 'utf8');
/** A new copy each time, so that a test may change it. */
const complete = (name = LINUX) => JSON.parse(fixture(`attestations-${name.split('/').pop()}-${VERSION}.json`));
const registryKeys = () => JSON.parse(fixture('registry-keys.json'));
const sigstoreKeys = () => JSON.parse(fixture('sigstore-tuf-keys.json'));
const without = (answer, predicateType) => ({ attestations: answer.attestations.filter((entry) => entry.predicateType !== predicateType) });
/** SYNTHETIC: what a copy made before npm added its publish attestation would hold. */
const incomplete = (name = LINUX) => without(complete(name), PUBLISH_PREDICATE);

const result = (status, stdout, stderr = '') => ({ status, signal: null, stdout, stderr });
const verified = (signatures, attestations = signatures) =>
  result(0, `audited ${signatures} packages in 1s\n\n${signatures} packages have verified registry signatures\n\n${attestations} packages have verified attestations\n\n`);
/** The three lines of the failed job of run 51389049470, with a shorter log path. */
const failed = (code, message, extra = '') =>
  result(1, '', `npm error code ${code}\nnpm error ${message}\n${extra}npm error A complete log of this run can be found in: /tmp/audit-cache/_logs/debug-0.log\n`);
const KEYLESS = `${LINUX}@${VERSION} has attestations but no corresponding public key(s) can be found`;
const missingKey = () => failed('EMISSINGSIGNATUREKEY', KEYLESS);

const HEADERS = { 'last-modified': 'Wed, 23 Dec 2026 11:50:00 GMT', age: '18800', 'cf-cache-status': 'HIT', 'cf-ray': 'a6e8f86c88b64911-SEA' };

/**
 * Runs the check over a stand-in install. By default the first audit fails as the two jobs did, the
 * first host's copy is incomplete, and all else is in order: the case that is accepted.
 */
async function check({
  audit = missingKey(),
  second = verified(2),
  first = { [LINUX]: incomplete() },
  uncut = {},
  keys = registryKeys(),
  tuf = sigstoreKeys(),
  tufHash,
  tufTargets,
  silent = [],
} = {}) {
  const work = fs.mkdtempSync(path.join(os.tmpdir(), 'vsift-npm-signatures-'));
  const project = path.join(work, 'project');
  const cache = path.join(work, 'audit-cache');
  const commands = [];
  const requests = [];
  const runCommand = (command, args, env, options) => {
    commands.push({ command, args, cache: env.npm_config_cache, cwd: options.cwd });
    if (args[0] === 'install') {
      for (const name of ['vsift-cli', LINUX]) {
        fs.mkdirSync(path.join(project, 'node_modules', name), { recursive: true });
        fs.writeFileSync(path.join(project, 'node_modules', name, 'package.json'), JSON.stringify({ name, version: VERSION }));
      }
      return result(0, '');
    }
    if (args.includes('--registry')) {
      return second;
    }
    // What npm leaves in its cache: Sigstore's signed metadata and the key list it names.
    const folder = path.join(cache, '_tuf', 'tuf-repo-cdn.sigstore.dev');
    fs.mkdirSync(path.join(folder, 'targets'), { recursive: true });
    const text = JSON.stringify(tuf);
    const sha256 = tufHash ?? crypto.createHash('sha256').update(text).digest('hex');
    fs.writeFileSync(path.join(folder, 'targets', 'registry.npmjs.org%2Fkeys.json'), text);
    fs.writeFileSync(path.join(folder, 'registry.npmjs.org.json'), JSON.stringify({ signed: { targets: tufTargets ?? { 'registry.npmjs.org/keys.json': { hashes: { sha256 } } } } }));
    if (audit instanceof Error) {
      throw audit;
    }
    return audit;
  };
  const fetchImpl = async (url, options) => {
    requests.push({ url, options, after: commands.length });
    const { host, pathname } = new URL(url);
    if (silent.includes(`${host} ${pathname.endsWith('/keys') ? 'keys' : 'attestations'}`)) {
      throw new TypeError('fetch failed');
    }
    if (pathname === '/-/npm/v1/keys') {
      return new Response(JSON.stringify(keys));
    }
    const name = ['vsift-cli', LINUX].find((candidate) => pathname === attestationsPath(candidate, VERSION));
    assert.ok(name !== undefined, `an unexpected address: ${url}`);
    const answer = (host === FIRST ? first : uncut)[name] ?? complete(name);
    return new Response(typeof answer === 'string' ? answer : JSON.stringify(answer), { headers: host === FIRST ? HEADERS : {} });
  };
  const recorder = new Recorder();
  const write = process.stdout.write;
  let log = '';
  process.stdout.write = (text) => {
    log += text;
    return true;
  };
  let passed;
  try {
    passed = await checkNpmSignatures({ recorder, check: CHECK, project, version: VERSION, env: { npm_config_cache: cache }, runCommand, fetchImpl });
  } finally {
    process.stdout.write = write;
    fs.rmSync(work, { recursive: true, force: true });
  }
  const audits = commands.filter(({ args }) => args[0] === 'audit');
  return { passed, outcome: recorder.results[0], observed: recorder.results.slice(1), table: recorder.markdown('T'), log, audits, requests, cache, project };
}

const secondHostReads = (run) => run.requests.filter(({ url }) => new URL(url).host === SECOND);

/** The check failed for the stated reason with another error: the second host was not touched. */
async function failedAtOnce(options, reason) {
  const run = await check(options);
  assert.equal(run.passed, false);
  assert.match(run.outcome.detail, reason);
  assert.equal(run.audits.length, 1, 'the second host must not be audited');
  assert.equal(secondHostReads(run).length, 0, 'the second host must not be read');
  assert.equal(run.observed.length, 2, "the first host's answers are recorded on a failure too");
}

/** The check failed for the stated reason after the one known error, and npm did not audit again. */
async function refused(options, reason) {
  const run = await check(options);
  assert.equal(run.passed, false);
  assert.match(run.outcome.detail, reason);
  assert.equal(run.audits.length, 1, 'the second host must not be audited');
  assert.equal(run.observed.length, 3, 'the answers are recorded on a failure too');
}

// ---------------------------------------------------------------- what is recorded

test('a pass stays an ordinary pass, records the first host\'s answer for each package and never reads the second', async () => {
  const run = await check({ audit: verified(2), first: {} });
  assert.equal(run.passed, true);
  assert.equal(run.outcome.verdict, undefined);
  assert.match(run.table, /\| npm audit signatures \| pass \| 2 packages with verified registry signatures, 2 with verified attestations \|/);
  assert.equal(run.audits.length, 1);
  assert.deepEqual(run.audits[0].args, ['audit', 'signatures']);
  assert.equal(secondHostReads(run).length, 0);
  assert.deepEqual(
    run.observed.map((entry) => entry.name),
    ['vsift-cli', LINUX].map((name) => `npm's attestations of ${name}@${VERSION} from ${FIRST}`),
  );
  assert.equal(
    run.observed[1].detail,
    'HTTP 200; predicate types: https://github.com/npm/attestation/tree/main/specs/publish/v0.1, https://slsa.dev/provenance/v1; ' +
      'key ids: SHA256:DhQ8wR5APBvFHLF/+Tc+AYvPOdTpcIDqOhxsBHRwC7U; last-modified: Wed, 23 Dec 2026 11:50:00 GMT; age: 18800; cf-cache-status: HIT; location: SEA',
  );
  for (const { detail } of run.observed) {
    assert.ok(detail.length <= 400, 'the summary table cuts a detail at 400 characters');
  }
});

test('the requests are npm\'s own address and Accept headers, name nobody, and come after npm\'s audit', async () => {
  // The path of `dist.attestations.url` that npm printed for this package on 2026-12-23.
  assert.equal(attestationsPath(LINUX, VERSION), '/-/npm/v1/attestations/@vsift%2flinux-x64@0.4.1-rc.2');
  assert.throws(() => attestationsPath('../x', VERSION), QualificationError);
  const { requests } = await check();
  assert.deepEqual(
    requests.map(({ url }) => url),
    [
      `https://${FIRST}/-/npm/v1/attestations/vsift-cli@${VERSION}`,
      `https://${FIRST}/-/npm/v1/attestations/@vsift%2flinux-x64@${VERSION}`,
      `https://${SECOND}/-/npm/v1/attestations/@vsift%2flinux-x64@${VERSION}`,
      `https://${SECOND}/-/npm/v1/keys`,
    ],
  );
  for (const { options, after } of requests) {
    assert.deepEqual(options.headers, { 'user-agent': USER_AGENT, accept: '*/*', 'accept-encoding': 'gzip,deflate' });
    assert.equal(options.redirect, 'manual');
    assert.equal(after, 2, 'npm installed and audited first');
  }
});

test('a host that does not answer is recorded and does not turn a pass into a failure', async () => {
  const run = await check({ audit: verified(2), silent: [`${FIRST} attestations`] });
  assert.equal(run.passed, true);
  assert.match(run.observed[1].detail, /^no HTTP status; no answer: TypeError;/);
});

test('the answers are recorded when npm does not finish', async () => {
  await failedAtOnce({ audit: new QualificationError('npm audit signatures did not finish within 600 s') }, /did not finish/);
});

test('an answer that cannot be judged is described by a fixed text, and a log line cannot be forged', async () => {
  const judge = async (body, init) => describeAnswer(await readAnswer(FIRST, { name: LINUX, version: VERSION }, async () => new Response(body, init)));
  assert.match(await judge('<html>'), /^HTTP 200; the answer is not a list of attestations;/);
  assert.match(await judge('{"attestations":[{"predicateType":"x"}]}'), /not a list of attestations/);
  assert.match(await judge('gone', { status: 404 }), /^HTTP 404; last-modified/);
  assert.match(await judge('x'.repeat(ANSWER_LIMIT_BYTES + 1)), /the answer is too large/);
  const signed = (signatures) => JSON.stringify({ attestations: [{ predicateType: 'a\n::error::b', bundle: { dsseEnvelope: { signatures } } }] });
  assert.match(await judge(signed([{ keyid: 'k\r\nz' }])), /predicate types: a\?::error::b; key ids: k\?\?z;/);
  assert.match(await judge(signed([{ keyid: '' }, { keyid: 'k' }])), /not a list of attestations/, 'npm would read the first signature only');
});

// ---------------------------------------------------------------- the one case that goes on

test('the known fault: the whole audit runs on the second host with a new cache, and its pass has its own name', async () => {
  const run = await check();
  assert.equal(run.passed, true, run.outcome.detail);
  const verdict = `passed on npm's second host, ${SECOND}; the copy ${FIRST} served at SEA was incomplete`;
  assert.equal(run.outcome.verdict, verdict);
  assert.ok(run.table.includes(`| ${CHECK} | ${verdict} |`), run.table);
  assert.doesNotMatch(run.table, /\| pass \|/);
  assert.ok(run.log.includes(`${CHECK} ... ${verdict}: ${LINUX}@${VERSION} has no publish attestation in that copy`), run.log);
  assert.equal(run.audits.length, 2);
  assert.deepEqual(run.audits[1].args, ['audit', 'signatures', '--registry', 'https://registry.npmjs.com/']);
  assert.equal(run.audits[1].cwd, run.project);
  assert.notEqual(run.audits[1].cache, run.audits[0].cache);
  assert.equal(run.audits[1].cache, `${run.cache}-second-host`);
  assert.deepEqual(run.observed.map((entry) => entry.name.split(' from ')[1]), [FIRST, FIRST, SECOND]);
  assert.match(run.observed[1].detail, /key ids: none;/);
  assert.match(run.observed[2].detail, /key ids: SHA256:DhQ8.*; last-modified: not given; age: not given; cf-cache-status: not given; location: not given$/);
});

test('the second audit must verify the signatures and attestations of every installed package', async () => {
  for (const [second, reason] of [
    [verified(1, 2), /expected 2 and 2/],
    [verified(2, 1), /expected 2 and 2/],
    [verified(3), /expected 2 and 2/],
    [missingKey(), /EMISSINGSIGNATUREKEY[\s\S]*Not accepted[\s\S]*EMISSINGSIGNATUREKEY/],
    [{ ...verified(2), status: 1 }, /Not accepted through registry\.npmjs\.com: npm audit signatures: exit 1/],
  ]) {
    const run = await check({ second });
    assert.equal(run.passed, false);
    assert.match(run.outcome.detail, reason);
    assert.equal(run.audits.length, 2);
  }
});

// ---------------------------------------------------------------- everything else fails at once

test('refused: the first audit passes but does not count every installed package', async () => {
  await failedAtOnce({ audit: verified(1, 2) }, /expected 2 and 2/);
  await failedAtOnce({ audit: verified(2, 1) }, /expected 2 and 2/);
  await failedAtOnce({ audit: { ...missingKey(), status: 0 } }, /expected 2 and 2/);
});

test('refused: an invalid signature', async () => {
  const text = `audited 2 packages in 1s\n\n1 package has an invalid registry signature:\n\n${LINUX}@${VERSION} (https://registry.npmjs.org/)\n`;
  await failedAtOnce({ audit: result(1, text) }, /invalid registry signature/);
});

test('refused: another code, another message, another package or an error beside it', async () => {
  for (const audit of [
    failed('EEXPIREDSIGNATUREKEY', KEYLESS),
    failed('EMISSINGSIGNATUREKEY', `${LINUX}@${VERSION} has a registry signature with keyid: SHA256:x but no corresponding public key can be found`),
    failed('EMISSINGSIGNATUREKEY', `${LINUX}@0.4.1-rc.1 has attestations but no corresponding public key(s) can be found`),
    failed('EMISSINGSIGNATUREKEY', `${KEYLESS} today`),
    failed('EMISSINGSIGNATUREKEY', KEYLESS, 'npm error something else went wrong\n'),
  ]) {
    await failedAtOnce({ audit }, /^npm audit signatures: exit 1: npm error code/);
  }
});

test('refused: the first host\'s recorded answer has an attestation with a key id', async () => {
  await refused({ first: {} }, /has an attestation with a key id/);
  // One with a key id that is not npm's publish attestation counts too.
  const other = incomplete();
  other.attestations.push({ ...complete().attestations[0], predicateType: 'https://example.test/other' });
  await refused({ first: { [LINUX]: other } }, /has an attestation with a key id/);
});

test('refused: the second host\'s answer is incomplete too', async () => {
  await refused({ uncut: { [LINUX]: incomplete() } }, /incomplete too/);
  const unsigned = complete();
  unsigned.attestations.find((entry) => entry.predicateType === PUBLISH_PREDICATE).bundle.dsseEnvelope.signatures[0].keyid = '';
  await refused({ uncut: { [LINUX]: unsigned } }, /incomplete too/);
});

test('refused: the provenance differs, or one host has none', async () => {
  const changed = complete();
  changed.attestations.find((entry) => entry.predicateType !== PUBLISH_PREDICATE).bundle.dsseEnvelope.signatures[0].sig = 'AAAA';
  await refused({ uncut: { [LINUX]: changed } }, /same provenance/);
  await refused({ first: { [LINUX]: { attestations: [] } } }, /same provenance/);
  await refused({ uncut: { [LINUX]: without(complete(), 'https://slsa.dev/provenance/v1') } }, /same provenance/);
});

test('refused: a host does not answer, or not with attestations', async () => {
  await refused({ silent: [`${FIRST} attestations`] }, /registry\.npmjs\.org gave no readable attestations: no answer/);
  await refused({ silent: [`${SECOND} attestations`] }, /registry\.npmjs\.com gave no readable attestations: no answer/);
  await refused({ uncut: { [LINUX]: '<html>' } }, /registry\.npmjs\.com gave no readable attestations/);
  await refused({ silent: [`${SECOND} keys`] }, /did not serve its key list/);
  await refused({ keys: {} }, /did not serve a key list/);
});

test('refused: the second host\'s keys are not Sigstore\'s', async () => {
  const change = (edit) => {
    const keys = registryKeys();
    edit(keys.keys);
    return keys;
  };
  const inUse = (keys) => keys.find((key) => key.expires === null);
  const retired = (keys) => keys.find((key) => key.expires !== null);
  const notTheSame = /not the same in Sigstore's list/;
  await refused({ keys: change((keys) => { inUse(keys).key = retired(keys).key; }) }, notTheSame);
  await refused({ keys: change((keys) => { retired(keys).key = inUse(keys).key; }) }, notTheSame);
  await refused({ keys: change((keys) => { retired(keys).expires = null; }) }, notTheSame);
  await refused({ keys: change((keys) => { keys.push({ ...inUse(keys), keyid: 'SHA256:unknown' }); }) }, notTheSame);
  await refused({ keys: change((keys) => { keys.splice(keys.indexOf(inUse(keys)), 1); }) }, /does not list the key SHA256:DhQ8/);
});

test('refused: the key list in npm\'s cache is not the one Sigstore signed, or is not named', async () => {
  // npm puts a list from its own package there before it asks Sigstore, so the file alone proves nothing.
  await refused({ tufHash: '0'.repeat(64) }, /not the one Sigstore's signed metadata names/);
  await refused({ tuf: {} }, /has no keys/);
  await refused({ tufTargets: {} }, /not the one Sigstore's signed metadata names/);
});
