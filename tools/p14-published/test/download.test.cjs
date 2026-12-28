'use strict';

const test = require('node:test');
const assert = require('node:assert/strict');
const crypto = require('node:crypto');
const fs = require('node:fs');
const http = require('node:http');
const os = require('node:os');
const path = require('node:path');
const { Readable } = require('node:stream');

const download = require('../lib/download.cjs');

const BODY = Buffer.from('reviewed artifact bytes');
const SHA = crypto.createHash('sha256').update(BODY).digest('hex');

function fakeFetch({ body = BODY, status = 200, redirects = [], headers = {} } = {}) {
  const hops = [...redirects];
  return async (requested, options) => {
    assert.equal(options.headers['user-agent'], 'vsift-p14-qualification', 'only the neutral identifier is sent');
    assert.deepEqual(Object.keys(options.headers), ['user-agent']);
    assert.equal(options.redirect, 'manual');
    if (hops.length > 0) {
      return { ok: false, status: 302, headers: { get: (name) => (name === 'location' ? hops.shift() : null) }, body: Readable.from([]) };
    }
    return {
      ok: status >= 200 && status < 300,
      status,
      headers: { get: (name) => headers[name.toLowerCase()] ?? null },
      body: Readable.from([body]),
    };
  };
}

function scratch(t) {
  const directory = fs.mkdtempSync(path.join(os.tmpdir(), 'p14 download '));
  t.after(() => fs.rmSync(directory, { recursive: true, force: true }));
  return directory;
}

test('the file name is the last segment of the reviewed URL, and only a plain name is accepted', () => {
  assert.equal(download.artifactName('https://github.com/BtbN/FFmpeg-Builds/releases/download/autobuild/ffmpeg-n9.0.1-linux64-gpl.tar.xz'), 'ffmpeg-n9.0.1-linux64-gpl.tar.xz');
  assert.equal(download.artifactName('https://huggingface.co/ggerganov/whisper.cpp/resolve/abc/ggml-base.bin'), 'ggml-base.bin');
  for (const bad of ['https://github.com/', 'https://github.com/a/%2e%2e', 'https://github.com/a/b%2Fc', 'https://github.com/a/-x', 'https://github.com/a/.hidden']) {
    assert.throws(() => download.artifactName(bad), /plain file name/, bad);
  }
});

test('only HTTPS addresses on a reviewed host, without credentials, are allowed', () => {
  assert.equal(download.isAllowed('https://github.com/a/b'), true);
  assert.equal(download.isAllowed('https://release-assets.githubusercontent.com/x'), true);
  for (const bad of ['http://github.com/a', 'https://evil.example/a', 'https://user:pass@github.com/a', 'https://github.com.evil.example/a', 'ftp://github.com/a', 'not a url']) {
    assert.equal(download.isAllowed(bad), false, bad);
  }
});

test('a download is kept only when its size and SHA-256 are the reviewed ones', async (t) => {
  const destination = path.join(scratch(t), 'artifact.bin');
  const result = await download.downloadVerified({
    url: 'https://github.com/a/artifact.bin',
    bytes: BODY.length,
    sha256: SHA,
    destination,
    fetchImpl: fakeFetch({ redirects: ['https://release-assets.githubusercontent.com/x'], headers: { 'content-length': String(BODY.length) } }),
  });
  assert.equal(result.bytes, BODY.length);
  assert.deepEqual(fs.readFileSync(destination), BODY);
});

test('a wrong digest, a wrong size, an off-route redirect and an HTTP error leave no file behind', async (t) => {
  const directory = scratch(t);
  const attempt = (name, options, fetchOptions) =>
    download.downloadVerified({
      url: 'https://github.com/a/artifact.bin',
      bytes: BODY.length,
      sha256: SHA,
      destination: path.join(directory, name),
      fetchImpl: fakeFetch(fetchOptions),
      sleep: async () => {},
      log: () => {},
      ...options,
    });
  await assert.rejects(attempt('digest', {}, { body: Buffer.from('reviewed artifact byteS') }), /SHA-256/);
  await assert.rejects(attempt('size', { bytes: BODY.length + 1 }, {}), /received/);
  await assert.rejects(attempt('long', { bytes: 4 }, {}), /more than the reviewed/);
  await assert.rejects(attempt('route', {}, { redirects: ['https://evil.example/x'] }), /redirected off the reviewed route/);
  await assert.rejects(attempt('downgrade', {}, { redirects: ['http://github.com/x'] }), /redirected off the reviewed route/);
  await assert.rejects(attempt('relative', {}, { redirects: ['//evil.example/x'] }), /redirected off the reviewed route/);
  await assert.rejects(attempt('hops', {}, { redirects: Array(4).fill('https://github.com/y') }), /more than 3 redirects/);
  await assert.rejects(attempt('status', {}, { status: 404 }), /HTTP 404/);
  await assert.rejects(attempt('declared', {}, { headers: { 'content-length': '5' } }), /declares 5 bytes/);
  await assert.rejects(attempt('http', { url: 'http://github.com/a/x' }, {}), /not an HTTPS address/);
  await assert.rejects(attempt('huge', { bytes: download.MAXIMUM_BYTES + 1 }, {}), /out of bounds/);
  assert.deepEqual(fs.readdirSync(directory), [], 'nothing was kept');
});

/** A stand-in that answers each request with the next of `outcomes`, each a function of the request's signal. */
function sequence(...outcomes) {
  const calls = [];
  const signals = [];
  const fetchImpl = async (requested, options) => {
    calls.push(requested);
    signals.push(options.signal);
    return outcomes.shift()(options.signal);
  };
  return { calls, signals, fetchImpl };
}

const answer = (body = BODY, status = 200, headers = {}) => async () => ({
  ok: status >= 200 && status < 300,
  status,
  headers: { get: (name) => headers[name.toLowerCase()] ?? null },
  body: Readable.from([body]),
});

/** Never answers: only the signal ends it, as with `fetch`. */
const silent = (signal) =>
  new Promise((_, reject) => signal.addEventListener('abort', () => reject(signal.reason), { once: true }));

/** Answers, sends the first bytes and then nothing more. */
const stallsMidway = async (signal) => ({
  ...(await answer()()),
  body: (async function* body() {
    yield BODY.subarray(0, 5);
    await silent(signal);
  })(),
});

const refused = async () => {
  throw new TypeError('fetch failed', { cause: Object.assign(new Error('refused'), { code: 'ECONNREFUSED' }) });
};

const dropped = async () => ({
  ...(await answer()()),
  body: (async function* body() {
    yield BODY.subarray(0, 5);
    throw new TypeError('terminated', { cause: Object.assign(new Error('closed'), { code: 'UND_ERR_SOCKET' }) });
  })(),
});

/** One download against the stand-in, with the waits and the log recorded instead of spent. */
async function attempted(t, outcomes, options = {}) {
  const destination = path.join(scratch(t), 'artifact.bin');
  const { calls, signals, fetchImpl } = sequence(...outcomes);
  const waits = [];
  const lines = [];
  let error = null;
  try {
    await download.downloadVerified({
      url: 'https://github.com/a/artifact.bin?token=not-for-the-log',
      bytes: BODY.length,
      sha256: SHA,
      destination,
      fetchImpl,
      stallMs: 50,
      sleep: async (ms) => waits.push(ms),
      log: (line) => lines.push(line),
      ...options,
    });
  } catch (caught) {
    error = caught;
  }
  const content = fs.existsSync(destination) ? fs.readFileSync(destination) : null;
  // Every try lets go of its connection, whether or not anything read the body.
  assert.ok(signals.every((signal) => signal.aborted), 'a try left its request open');
  return { error, content, calls: calls.length, waits, log: lines.join('\n') };
}

test('a stall, a refused connection, a 5xx or an early end is tried again into an empty file', async (t) => {
  const failures = [
    ['no answer', silent, 'the connection timed out'],
    ['stall midway', stallsMidway, 'the connection timed out'],
    ['refused', refused, 'ECONNREFUSED'],
    ['dropped midway', dropped, 'UND_ERR_SOCKET'],
    ['504', answer(BODY, 504), 'HTTP 504'],
    ['500', answer(BODY, 500), 'HTTP 500'],
    ['early end', answer(BODY.subarray(0, 7)), `received 7 of the ${BODY.length} bytes`],
  ];
  for (const [label, failure, reason] of failures) {
    const run = await attempted(t, [failure, answer()]);
    assert.equal(run.error, null, label);
    assert.deepEqual(run.content, BODY, label);
    assert.deepEqual([run.calls, run.waits], [2, [10_000]], label);
    assert.match(run.log, /^download retry: artifact\.bin: .*; try 1 of 3 failed, next try in 10 s$/, label);
    assert.ok(run.log.includes(reason), `${label}: ${run.log}`);
    assert.ok(!run.log.includes('token'), label);
  }
});

test('every try failing fails clearly and keeps no file', async (t) => {
  const run = await attempted(t, [answer(BODY, 504), stallsMidway, answer(BODY.subarray(0, 7))]);
  assert.match(run.error.message, /^artifact\.bin: the download ended early, .*\(try 3 of 3, the last\)$/);
  assert.deepEqual([run.content, run.calls, run.waits], [null, 3, [10_000, 30_000]]);
  assert.equal(run.log.split('\n').length, 2);
  assert.ok(!`${run.log}${run.error.message}`.includes('token'));
});

test('wrong bytes, a refusal and a bad certificate are not tried again', async (t) => {
  const certificate = async () => {
    throw new TypeError('fetch failed', { cause: Object.assign(new Error('expired'), { code: 'CERT_HAS_EXPIRED' }) });
  };
  const failures = [
    [answer(Buffer.from('reviewed artifact byteS')), /SHA-256/],
    [answer(Buffer.concat([BODY, BODY])), /more than the reviewed/],
    [answer(BODY, 200, { 'content-length': '5' }), /declares 5 bytes/],
    [answer(BODY, 404), /HTTP 404/],
    [answer(BODY, 403), /HTTP 403/],
    [answer(BODY, 429), /HTTP 429/],
    [certificate, /certificate did not verify \(CERT_HAS_EXPIRED\)/],
  ];
  for (const [failure, message] of failures) {
    const run = await attempted(t, [failure]);
    assert.match(run.error.message, message);
    assert.deepEqual([run.content, run.calls, run.waits, run.log], [null, 1, [], ''], String(message));
  }
});

test('all tries of a file share one budget', async (t) => {
  // Less than the first wait is left after the first try, so no second one starts.
  const early = await attempted(t, [answer(BODY, 504)], { budgetMs: 5_000 });
  assert.match(early.error.message, /HTTP 504 \(try 1 of 3, the last\)/);
  assert.deepEqual([early.calls, early.waits], [1, []]);
  // A try still running when the budget is spent is stopped there.
  const running = await attempted(t, [stallsMidway], { stallMs: 60_000, budgetMs: 50 });
  assert.match(running.error.message, /not finished within 0\.05 s \(try 1 of 3, the last\)/);
  assert.deepEqual([running.content, running.calls], [null, 1]);
});

test('a file that was already there is left alone', async (t) => {
  const destination = path.join(scratch(t), 'artifact.bin');
  fs.writeFileSync(destination, 'not ours');
  await assert.rejects(
    download.downloadVerified({ url: 'https://github.com/a/artifact.bin', bytes: BODY.length, sha256: SHA, destination, fetchImpl: fakeFetch() }),
    /EEXIST/,
  );
  assert.equal(fs.readFileSync(destination, 'utf8'), 'not ours');
});

test('the real fetch, against a server on this machine: a stall and a cut connection are tried again', async (t) => {
  const behaviours = [
    () => {}, // never answers
    (response) => {
      response.writeHead(200, { 'content-length': BODY.length });
      response.write(BODY.subarray(0, 5)); // then nothing
    },
    (response) => {
      response.writeHead(200, { 'content-length': BODY.length });
      response.write(BODY.subarray(0, 5), () => response.socket.destroy()); // then gone
    },
  ];
  for (const [index, behaviour] of behaviours.entries()) {
    let requests = 0;
    const server = http.createServer((_, response) => {
      requests += 1;
      if (requests === 1) {
        behaviour(response);
      } else {
        response.end(BODY);
      }
    });
    await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
    const local = `http://127.0.0.1:${server.address().port}/artifact.bin`;
    const destination = path.join(scratch(t), 'artifact.bin');
    const lines = [];
    try {
      // The reviewed address stays the one that is checked; only the transport is local.
      await download.downloadVerified({
        url: 'https://github.com/a/artifact.bin',
        bytes: BODY.length,
        sha256: SHA,
        destination,
        fetchImpl: (_, options) => fetch(local, options),
        stallMs: 500,
        sleep: async () => {},
        log: (line) => lines.push(line),
      });
    } finally {
      server.closeAllConnections();
      server.close();
    }
    assert.deepEqual(fs.readFileSync(destination), BODY, `behaviour ${index}`);
    assert.deepEqual([requests, lines.length], [2, 1], `behaviour ${index}: ${lines.join(' | ')}`);
    assert.match(lines[0], index < 2 ? /the connection timed out/ : /the connection failed \(|ended early/, `behaviour ${index}`);
  }
});
