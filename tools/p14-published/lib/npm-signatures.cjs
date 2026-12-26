'use strict';

// `npm audit signatures` over an install of the published packages, with npm's own answers
// recorded beside it (#762, L-320). Shared by clean-install.cjs (RQ-01) and verify-release.cjs
// (RQ-19).
//
// On 2026-12-23 the check failed twice on hosted Ubuntu for `@vsift/linux-x64@0.4.1-rc.2` with
// EMISSINGSIGNATUREKEY, while every other job accepted the same bytes. The npm the pinned Node.js
// carries (10.9.9, `pacote/lib/registry.js`) says so when no attestation in the registry's answer
// names a key. npm adds its own publish attestation, the one that names a key, a minute or two
// after it accepts a version, and its CDN keeps an answer for a year at each location: a copy
// made in between stays incomplete there. Runs 51533491825 and 51589058846 recorded such a copy on
// 2026-12-24, served at PDX. That the two jobs of 2026-12-23 met the same one is very likely, not
// proven: neither kept the answer it got. Hence the three parts of this module:
//
//   1. every run records what registry.npmjs.org answers for each audited package;
//   2. `npm audit signatures` runs as before, and a pass is a pass;
//   3. for that one error the second host's answer for the package is recorded too, and only when
//      the two answers show that one fault does the whole audit run again against the second
//      host. Its pass is reported under its own name. Anything else fails at once.
//
// **The second host is not free of saved copies.** `registry.npmjs.com` keeps its own for a year
// too (seen on 2026-12-24: the first read of a record came from the origin, the next from a copy).
// Its copies are separate and it is rarely asked, so they are likely to be later ones, and that is
// all it offers. The rule never relies on more: an incomplete copy there fails the check. Reading
// it makes such a copy, so it is read only after that one error: a read on every run could leave an
// incomplete copy of a new version there and spoil the second chance.
//
// A newer npm is not the answer: it accepts the incomplete answer without saying so.

const crypto = require('node:crypto');
const fs = require('node:fs');
const path = require('node:path');
const { isDeepStrictEqual } = require('node:util');

const { QualificationError, USER_AGENT, describeStatus, expect, requireSuccess, run, writeFile } = require('./common.cjs');
const { REQUEST_TIMEOUT_MS, describeFailure, expectPackageName, readBounded } = require('./registry-wait.cjs');
const { parseVersion } = require('./release.cjs');

/** The host every package manager uses, and the one `npm audit signatures` asks first. */
const FIRST_HOST = 'registry.npmjs.org';
/** npm's other official name for the same registry, with saved copies of its own. */
const SECOND_HOST = 'registry.npmjs.com';
/** The attestation npm itself signs, with a registry key, when it publishes. */
const PUBLISH_PREDICATE = 'https://github.com/npm/attestation/tree/main/specs/publish/v0.1';
/** The attestation the Release workflow signs, with a certificate and so without a key id. */
const PROVENANCE_PREDICATE = 'https://slsa.dev/provenance/v1';
/** An answer is about 14 KB; one this large is not read. */
const ANSWER_LIMIT_BYTES = 1024 * 1024;
/**
 * What npm 10 sends for these reads. The CDN's answers vary by both headers, so another value
 * could be answered from another copy than the one npm got.
 */
const NPM_ACCEPT = Object.freeze({ accept: '*/*', 'accept-encoding': 'gzip,deflate' });
/** Where npm keeps what it took from Sigstore's TUF repository, inside its cache folder. */
const TUF_FOLDER = path.join('_tuf', 'tuf-repo-cdn.sigstore.dev');
/** The key list npm uses for the first host, as Sigstore names it. */
const TUF_KEYS_TARGET = `${FIRST_HOST}/keys.json`;

const isObject = (value) => value !== null && typeof value === 'object' && !Array.isArray(value);
/** Text from the network for a log line: printable ASCII only, and short. */
const printable = (value) => String(value).replace(/[^\x20-\x7e]/g, '?').slice(0, 120);

// ---------------------------------------------------------------- what npm's hosts answer

/** The path npm reads a version's attestations from; the slash of a scope is `%2f`, as npm writes it. */
function attestationsPath(name, version) {
  expectPackageName(name);
  parseVersion(version);
  return `/-/npm/v1/attestations/${name.replace('/', '%2f')}@${version}`;
}

/** One bounded GET with npm's own `Accept` headers and no credential; never throws. */
async function get(url, fetchImpl) {
  try {
    const response = await fetchImpl(url, {
      headers: { 'user-agent': USER_AGENT, ...NPM_ACCEPT },
      redirect: 'manual',
      signal: AbortSignal.timeout(REQUEST_TIMEOUT_MS),
    });
    const text = await readBounded(response, ANSWER_LIMIT_BYTES);
    return { status: response.status, headers: response.headers, text, problem: text === null ? 'the answer is too large' : null };
  } catch (error) {
    return { status: null, headers: new Headers(), text: null, problem: describeFailure(error) };
  }
}

/** The attestations of an answer as `{predicateType, keyid, bundle}`, or null when it is not one. */
function parseAttestations(text) {
  let document;
  try {
    document = JSON.parse(text);
  } catch {
    return null;
  }
  if (!isObject(document) || !Array.isArray(document.attestations)) {
    return null;
  }
  const parsed = [];
  for (const entry of document.attestations) {
    const signatures = entry?.bundle?.dsseEnvelope?.signatures;
    // npm reads the first signature only, so an entry with more than one is not judged here.
    if (typeof entry?.predicateType !== 'string' || !Array.isArray(signatures) || signatures.length !== 1 || !isObject(signatures[0])) {
      return null;
    }
    const keyid = signatures[0].keyid ?? '';
    if (typeof keyid !== 'string') {
      return null;
    }
    parsed.push({ predicateType: entry.predicateType, keyid, bundle: entry.bundle });
  }
  return parsed;
}

/** What `host` answers now for a package's attestations, with the facts that tell a saved copy. */
async function readAnswer(host, { name, version }, fetchImpl = fetch) {
  const { status, headers, text, problem } = await get(`https://${host}${attestationsPath(name, version)}`, fetchImpl);
  const attestations = status === 200 && text !== null ? parseAttestations(text) : null;
  return {
    host,
    name,
    version,
    status,
    problem: problem ?? (status === 200 && attestations === null ? 'the answer is not a list of attestations' : null),
    attestations,
    lastModified: headers.get('last-modified'),
    age: headers.get('age'),
    cacheStatus: headers.get('cf-cache-status'),
    // `a6e8f86c88b64911-LHR`: the part after the dash is the location that answered.
    location: /-([A-Z]{3})$/.exec(headers.get('cf-ray') ?? '')?.[1] ?? null,
  };
}

/** One line for the job log. */
function describeAnswer(answer) {
  const list = (values) => (values.length === 0 ? 'none' : values.map(printable).join(', '));
  const parts = [answer.status === null ? 'no HTTP status' : `HTTP ${answer.status}`];
  if (answer.problem !== null) {
    parts.push(answer.problem);
  }
  if (answer.attestations !== null) {
    parts.push(`predicate types: ${list(answer.attestations.map((entry) => entry.predicateType))}`);
    parts.push(`key ids: ${list(answer.attestations.map((entry) => entry.keyid).filter((keyid) => keyid !== ''))}`);
  }
  for (const [label, value] of [
    ['last-modified', answer.lastModified],
    ['age', answer.age],
    ['cf-cache-status', answer.cacheStatus],
    ['location', answer.location],
  ]) {
    parts.push(`${label}: ${value === null ? 'not given' : printable(value)}`);
  }
  return parts.join('; ');
}

// ---------------------------------------------------------------- the keys

/**
 * The key list npm took from Sigstore's TUF repository for the first host, read from the cache
 * folder of the run that just ended. npm seeds that folder with a list from its own package, so
 * the file alone proves nothing: it must be the one the signed metadata beside it names.
 */
function readTufKeys(cache) {
  const folder = path.join(cache, TUF_FOLDER);
  let bytes;
  let target;
  let document;
  try {
    target = JSON.parse(fs.readFileSync(path.join(folder, `${FIRST_HOST}.json`), 'utf8')).signed.targets[TUF_KEYS_TARGET];
    bytes = fs.readFileSync(path.join(folder, 'targets', encodeURIComponent(TUF_KEYS_TARGET)));
    document = JSON.parse(bytes.toString('utf8'));
  } catch {
    throw new QualificationError("the key list npm took from Sigstore's TUF repository cannot be read from its cache");
  }
  expect(
    typeof target?.hashes?.sha256 === 'string' && crypto.createHash('sha256').update(bytes).digest('hex') === target.hashes.sha256,
    "the key list in npm's cache is not the one Sigstore's signed metadata names",
  );
  expect(Array.isArray(document?.keys), "Sigstore's key list has no keys");
  return document.keys.map((key) => ({ keyid: key?.keyId, key: key?.publicKey?.rawBytes, expires: key?.publicKey?.validFor?.end ?? null }));
}

/** The key list a registry host serves itself, which npm uses for a host Sigstore does not list. */
async function readHostKeys(host, fetchImpl = fetch) {
  const { status, text, problem } = await get(`https://${host}/-/npm/v1/keys`, fetchImpl);
  expect(problem === null && status === 200, `${host} did not serve its key list: ${problem ?? `HTTP ${status}`}`);
  let document;
  try {
    document = JSON.parse(text);
  } catch {
    document = null;
  }
  expect(Array.isArray(document?.keys), `${host} did not serve a key list`);
  return document.keys.map((key) => ({ keyid: key?.keyid, key: key?.key, expires: key?.expires ?? null }));
}

/**
 * Requires the second host's keys to be Sigstore's. The second audit trusts every key that host
 * lists, for registry signatures too, so each must be one Sigstore vouches for (id, key material
 * and expiry), not only the key of the publish attestation, which both lists must hold.
 */
function expectSameKeys(tufKeys, hostKeys, publishKeyId) {
  const instant = (expires) => (expires === null ? null : Date.parse(expires));
  for (const key of hostKeys) {
    const vouched = tufKeys.filter((candidate) => typeof key.keyid === 'string' && candidate.keyid === key.keyid);
    expect(
      vouched.length > 0 &&
        typeof key.key === 'string' &&
        vouched.every((candidate) => candidate.key === key.key && instant(candidate.expires) === instant(key.expires)),
      `${SECOND_HOST} lists the key ${printable(key.keyid)}, which is not the same in Sigstore's list`,
    );
  }
  expect(
    hostKeys.some((key) => key.keyid === publishKeyId),
    `${SECOND_HOST} does not list the key ${printable(publishKeyId)} that npm's publish attestation names`,
  );
}

// ---------------------------------------------------------------- the decision

/**
 * The installed package that npm says has attestations but no known key, or null when the audit
 * failed in any other way. npm prints its error as `npm error` lines: the code, one message and
 * where its log is. Anything more is another failure.
 */
function packageMissingKey(audit, installed) {
  const errors = audit.stderr
    .split(/\r?\n/)
    .filter((line) => line.startsWith('npm error'))
    .map((line) => line.slice('npm error'.length).trim())
    .filter((line) => line !== '' && !line.startsWith('A complete log of this run can be found in:'));
  if (audit.status === 0 || errors.length !== 2 || errors[0] !== 'code EMISSINGSIGNATUREKEY') {
    return null;
  }
  return installed.find(({ name, version }) => errors[1] === `${name}@${version} has attestations but no corresponding public key(s) can be found`) ?? null;
}

/**
 * Requires the two hosts' answers to show the one known fault: the first host's lacks every
 * attestation that names a key, the second's has npm's publish attestation, and the provenance is
 * the same in both. Returns the key id the publish attestation names.
 */
function expectIncompleteCopy(first, second) {
  for (const answer of [first, second]) {
    expect(answer.attestations !== null, `${answer.host} gave no readable attestations: ${answer.problem ?? `HTTP ${answer.status}`}`);
  }
  expect(
    first.attestations.every((entry) => entry.keyid === ''),
    `the recorded answer of ${first.host} has an attestation with a key id, so an incomplete copy does not explain the failure`,
  );
  const publish = second.attestations.filter((entry) => entry.predicateType === PUBLISH_PREDICATE && entry.keyid !== '');
  expect(publish.length === 1, `the answer of ${second.host} is incomplete too: it does not have npm's publish attestation`);
  const provenance = [first, second].map((answer) => answer.attestations.filter((entry) => entry.predicateType === PROVENANCE_PREDICATE));
  expect(
    provenance.every((entries) => entries.length === 1) && isDeepStrictEqual(provenance[0][0].bundle, provenance[1][0].bundle),
    'the two hosts do not give the same provenance',
  );
  return publish[0].keyid;
}

/** Requires a passed audit that verified signatures and attestations of every installed package. */
function expectAllVerified(audit, installed) {
  const text = `${audit.stdout}${audit.stderr}`;
  expect(audit.status === 0, `npm audit signatures: ${describeStatus(audit)}: ${text.trim().slice(0, 1500)}`);
  const signatures = /(\d+) packages? ha(?:s|ve) verified registry signatures/.exec(text);
  const attestations = /(\d+) packages? ha(?:s|ve) verified attestations/.exec(text);
  expect(
    signatures && attestations && Number(signatures[1]) === installed.length && Number(attestations[1]) === installed.length,
    `expected ${installed.length} and ${installed.length}: ${text.trim().slice(0, 1500)}`,
  );
  return `${signatures[1]} packages with verified registry signatures, ${attestations[1]} with verified attestations`;
}

/** The launcher and the platform packages npm installed in `project`, with their versions. */
function installedPackages(project) {
  const modules = path.join(project, 'node_modules');
  const names = ['vsift-cli', ...fs.readdirSync(path.join(modules, '@vsift')).sort().map((name) => `@vsift/${name}`)];
  expect(names.length >= 2, 'npm installed no platform package');
  return names.map((name) => ({ name, version: JSON.parse(fs.readFileSync(path.join(modules, name, 'package.json'), 'utf8')).version }));
}

/**
 * Installs `vsift-cli@version` in a new project and checks its npm signatures and attestations,
 * recording the first host's answers whatever the outcome (see the head of this file).
 *
 * @param {object} options
 * @param {import('./common.cjs').Recorder} options.recorder
 * @param {string} options.check the check's name in the report
 * @param {string} options.project the folder to install in
 * @param {string} options.version
 * @param {object} options.env npm's environment; its `npm_config_cache` must be a new folder
 * @param {typeof run} [options.runCommand]
 * @param {typeof fetch} [options.fetchImpl]
 */
async function checkNpmSignatures({ recorder, check, project, version, env, runCommand = run, fetchImpl = fetch }) {
  const npm = (args, environment = env) => runCommand('npm', args, environment, { cwd: project });
  const answers = [];
  const passed = await recorder.check(check, async () => {
    writeFile(path.join(project, 'package.json'), `${JSON.stringify({ name: 'vsift-qualification', version: '0.0.0', private: true }, null, 2)}\n`);
    const install = ['install', '--ignore-scripts', '--no-audit', '--no-fund', `vsift-cli@${version}`];
    requireSuccess(npm(install), 'npm', install);
    const installed = installedPackages(project);

    let audit;
    let stopped;
    try {
      audit = npm(['audit', 'signatures']);
    } catch (error) {
      stopped = error;
    }
    // After npm's own reads, so that this check's requests cannot change what npm was given.
    answers.push(...(await Promise.all(installed.map((item) => readAnswer(FIRST_HOST, item, fetchImpl)))));
    if (stopped !== undefined) {
      throw stopped;
    }

    const affected = packageMissingKey(audit, installed);
    if (affected === null) {
      return expectAllVerified(audit, installed);
    }
    const first = answers.find((answer) => answer.name === affected.name);
    const second = await readAnswer(SECOND_HOST, affected, fetchImpl);
    answers.push(second);
    try {
      const publishKeyId = expectIncompleteCopy(first, second);
      expectSameKeys(readTufKeys(env.npm_config_cache), await readHostKeys(SECOND_HOST, fetchImpl), publishKeyId);
      const cache = `${env.npm_config_cache}-second-host`;
      expect(!fs.existsSync(cache), 'the npm cache for the second check is not new');
      const again = npm(['audit', 'signatures', '--registry', `https://${SECOND_HOST}/`], { ...env, npm_config_cache: cache });
      return {
        verdict: `passed on npm's second host, ${SECOND_HOST}; the copy ${FIRST_HOST} served at ${first.location ?? 'an unnamed location'} was incomplete`,
        detail: `${affected.name}@${affected.version} has no publish attestation in that copy (#762, L-320); on the second host: ${expectAllVerified(again, installed)}`,
      };
    } catch (error) {
      if (!(error instanceof QualificationError)) {
        throw error;
      }
      throw new QualificationError(`npm audit signatures: ${describeStatus(audit)}: ${audit.stderr.trim().slice(0, 1500)}\nNot accepted through ${SECOND_HOST}: ${error.message}`);
    }
  });
  for (const answer of answers) {
    recorder.observe(`npm's attestations of ${answer.name}@${answer.version} from ${answer.host}`, describeAnswer(answer));
  }
  return passed;
}

module.exports = {
  ANSWER_LIMIT_BYTES,
  FIRST_HOST,
  NPM_ACCEPT,
  PROVENANCE_PREDICATE,
  PUBLISH_PREDICATE,
  SECOND_HOST,
  attestationsPath,
  checkNpmSignatures,
  describeAnswer,
  readAnswer,
};
