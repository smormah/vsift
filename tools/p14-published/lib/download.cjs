'use strict';

// A bounded, verified HTTPS download, for fetching the reviewed artifacts of
// the managed catalogue into a folder before the offline install (RQ-03). It
// follows AGENTS.md's rule for downloads: HTTPS only, a pinned provenance (the
// URL, the size and the SHA-256 come from the published binary's own plan), a
// bounded size and a cryptographic check before the file is kept.
//
// A lost or stalled connection, a 5xx answer and a download that ends early are
// tried again, a few times with a short wait, each into an empty file; the
// limits are those of `verified_download` in tools/p06_windows_candidate_smoke.py.
// Nothing about the bytes is tried again: too long, or the right size with the
// wrong SHA-256, fails at once.
//
// Requests carry only the neutral identifier of lib/common.cjs (USER_AGENT): no
// person, machine or credential.

const crypto = require('node:crypto');
const fs = require('node:fs');
const path = require('node:path');

const { QualificationError, USER_AGENT, expect } = require('./common.cjs');

/** The hosts the reviewed catalogue's redirects may end on (install.md section 9). */
const ALLOWED_HOSTS = Object.freeze([
  'github.com',
  'release-assets.githubusercontent.com',
  'objects.githubusercontent.com',
  'huggingface.co',
  'us.aws.cdn.hf.co',
  'cdn-lfs.huggingface.co',
]);

/** The most redirects a download follows (install.md section 9: more than three leave the reviewed route). */
const MAXIMUM_REDIRECTS = 3;

/** The most a single artifact may be (the schema's ceiling, 1 GiB). */
const MAXIMUM_BYTES = 1024 * 1024 * 1024;

/** A download is tried this often, with these waits between the tries. */
const TRIES = 3;
const WAITS_MS = Object.freeze([10_000, 30_000]);
/** How long the connection may bring nothing. */
const STALL_MS = 30_000;
/** The most all the tries of one file may take. */
const BUDGET_MS = 600_000;

/** A try failed in the network or at the server, so another try may succeed. */
class DownloadInterrupted extends QualificationError {}

/** The file name an artifact has: the last segment of its reviewed URL. */
function artifactName(url) {
  const { pathname } = new URL(url);
  const name = decodeURIComponent(pathname.split('/').filter(Boolean).pop() || '');
  expect(/^[A-Za-z0-9][A-Za-z0-9._-]*$/.test(name) && name !== '.' && name !== '..', `the URL ${url} does not end in a plain file name`);
  return name;
}

/** Whether a URL is HTTPS on one of the allowed hosts, with no credentials in it. */
function isAllowed(url, hosts = ALLOWED_HOSTS) {
  let parsed;
  try {
    parsed = new URL(url);
  } catch {
    return false;
  }
  return parsed.protocol === 'https:' && parsed.username === '' && parsed.password === '' && hosts.includes(parsed.hostname);
}

/**
 * What a failed connection or read means: try again, or (a certificate that does
 * not verify) fail at once. Only the error's code is kept: its message may carry
 * a URL with a query string.
 */
function transferFault(name, error) {
  const code = String((error && ((error.cause && error.cause.code) || error.code || error.name)) || 'no code');
  if (/CERT|ERR_TLS|SELF_SIGNED|UNABLE_TO/.test(code)) {
    return new QualificationError(`${name}: the certificate did not verify (${code})`);
  }
  return new DownloadInterrupted(`${name}: the connection failed (${code})`);
}

/** Follows the reviewed redirects and returns the response that is not one. */
async function request({ url, name, hosts, fetchImpl, signal, progressed }) {
  // Every hop is checked: a redirect may only lead to another reviewed host,
  // over HTTPS, and at most three times (the route VSift itself allows).
  let finalUrl = url;
  for (let hop = 0; ; hop += 1) {
    let response;
    try {
      response = await fetchImpl(finalUrl, { headers: { 'user-agent': USER_AGENT }, redirect: 'manual', signal });
    } catch (error) {
      throw transferFault(name, error);
    }
    progressed();
    if (![301, 302, 303, 307, 308].includes(response.status)) {
      return { response, finalUrl };
    }
    expect(hop < MAXIMUM_REDIRECTS, `${name}: more than ${MAXIMUM_REDIRECTS} redirects`);
    const location = response.headers.get('location');
    expect(location !== null, `${name}: a redirect without a location`);
    finalUrl = new URL(location, finalUrl).href;
    expect(isAllowed(finalUrl, hosts), `${name} redirected off the reviewed route`);
  }
}

/** One try into a new file, which is removed again unless it is verified. */
async function downloadOnce({ url, name, bytes, sha256, destination, hosts, fetchImpl, signal, progressed }) {
  const { response, finalUrl } = await request({ url, name, hosts, fetchImpl, signal, progressed });
  if (response.status >= 500) {
    throw new DownloadInterrupted(`${name}: HTTP ${response.status}`);
  }
  expect(response.ok, `${name}: HTTP ${response.status}`);
  const declared = response.headers.get('content-length');
  expect(declared === null || Number(declared) === bytes, `${name}: the server declares ${declared} bytes, the review says ${bytes}`);
  fs.mkdirSync(path.dirname(destination), { recursive: true });
  const hash = crypto.createHash('sha256');
  // A file that was already there is not ours to remove: `wx` fails before the `try`.
  const file = fs.openSync(destination, 'wx', 0o600);
  let received = 0;
  let verified = false;
  try {
    const chunks = response.body[Symbol.asyncIterator]();
    for (;;) {
      let step;
      try {
        step = await chunks.next();
      } catch (error) {
        throw transferFault(name, error);
      }
      if (step.done) {
        break;
      }
      progressed();
      received += step.value.length;
      expect(received <= bytes, `${name}: more than the reviewed ${bytes} bytes arrived`);
      hash.update(step.value);
      fs.writeSync(file, step.value);
    }
    if (received < bytes) {
      throw new DownloadInterrupted(`${name}: the download ended early, received ${received} of the ${bytes} bytes the review says`);
    }
    const digest = hash.digest('hex');
    if (digest !== sha256) {
      throw new QualificationError(`${name}: received ${received} bytes with SHA-256 ${digest}; the review says ${sha256}`);
    }
    verified = true;
  } finally {
    fs.closeSync(file);
    if (!verified) {
      fs.rmSync(destination, { force: true });
    }
  }
  return { finalUrl, bytes: received };
}

/**
 * Downloads `url` to `destination` and keeps it only if it has exactly `bytes`
 * bytes and the SHA-256 `sha256`. A file that fails either check is removed.
 * What the network or the server breaks is tried again (see the top of the file);
 * all tries of one file share `budgetMs`.
 *
 * @returns {Promise<{finalUrl: string, bytes: number}>}
 */
async function downloadVerified({
  url,
  bytes,
  sha256,
  destination,
  hosts = ALLOWED_HOSTS,
  fetchImpl = fetch,
  stallMs = STALL_MS,
  budgetMs = BUDGET_MS,
  sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms)),
  log = (line) => process.stderr.write(`${line}\n`),
}) {
  expect(isAllowed(url, hosts), `${url} is not an HTTPS address on a reviewed host`);
  expect(Number.isSafeInteger(bytes) && bytes > 0 && bytes <= MAXIMUM_BYTES, `the reviewed size ${bytes} is out of bounds`);
  expect(/^[0-9a-f]{64}$/.test(sha256), 'the reviewed SHA-256 is not 64 hex digits');
  const name = artifactName(url);
  const deadline = Date.now() + budgetMs;
  for (let attempt = 1; ; attempt += 1) {
    const abort = new AbortController();
    let stall;
    const stop = (code) => abort.abort(Object.assign(new Error(code), { code }));
    const progressed = () => {
      clearTimeout(stall);
      stall = setTimeout(() => stop('stalled'), stallMs);
    };
    const total = setTimeout(() => stop('budget'), Math.max(0, deadline - Date.now()));
    progressed();
    try {
      return await downloadOnce({ url, name, bytes, sha256, destination, hosts, fetchImpl, signal: abort.signal, progressed });
    } catch (error) {
      if (!(error instanceof DownloadInterrupted)) {
        throw error;
      }
      const reason = abort.signal.aborted
        ? `${name}: ${abort.signal.reason.code === 'stalled' ? 'the connection timed out' : `not finished within ${budgetMs / 1000} s`}`
        : error.message;
      const wait = WAITS_MS[attempt - 1];
      if (attempt >= TRIES || Date.now() + wait >= deadline) {
        throw new QualificationError(`${reason} (try ${attempt} of ${TRIES}, the last)`);
      }
      log(`download retry: ${reason}; try ${attempt} of ${TRIES} failed, next try in ${wait / 1000} s`);
      await sleep(wait);
    } finally {
      clearTimeout(stall);
      clearTimeout(total);
      // A body nobody read (a 4xx, a 5xx, a wrong declared size) would hold its
      // connection open and delay the tool's exit. After a success this changes nothing.
      abort.abort();
    }
  }
}

module.exports = { ALLOWED_HOSTS, BUDGET_MS, MAXIMUM_BYTES, MAXIMUM_REDIRECTS, STALL_MS, TRIES, WAITS_MS, artifactName, downloadVerified, isAllowed };
