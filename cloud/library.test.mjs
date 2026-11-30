import assert from 'node:assert/strict';
import { createHash, randomBytes, randomUUID } from 'node:crypto';
import { mkdtemp, rm } from 'node:fs/promises';
import { EventEmitter, once } from 'node:events';
import { request as httpRequest } from 'node:http';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';
import { validateConfig } from './config.mjs';
import { cloudServer } from './server.mjs';

// Synthetic 3 x 4 JPEG.
const jpeg = Buffer.from([
  '/9j/4AAQSkZJRgABAQEAYABgAAD/2wBDAAMCAgMCAgMDAwMEAwMEBQgFBQQEBQoHBwYIDAoMDAsKCwsNDhIQDQ4RDgsLEBYQERMUFRUVDA8XGBYUGBIUFRT',
  '/2wBDAQMEBAUEBQkFBQkUDQsNFBQUFBQUFBQUFBQUFBQUFBQUFBQUFBQUFBQUFBQUFBQUFBQUFBQUFBQUFBQUFBQUFBT/wAARCAAEAAMDASIAAhEBAxEB',
  '/8QAHwAAAQUBAQEBAQEAAAAAAAAAAAECAwQFBgcICQoL/8QAtRAAAgEDAwIEAwUFBAQAAAF9AQIDAAQRBRIhMUEGE1FhByJxFDKBkaEII0KxwRVS0fAkM2JyggkKFhcYGRolJicoKSo0NTY3ODk6Q0RFRkdISUpTVFVWV1hZWmNkZWZnaGlqc3R1dnd4eXqDhIWGh4iJipKTlJWWl5iZmqKjpKWmp6ipqrKztLW2t7i5usLDxMXGx8jJytLT1NXW19jZ2uHi4+Tl5ufo6erx8vP09fb3+Pn6',
  '/8QAHwEAAwEBAQEBAQEBAQAAAAAAAAECAwQFBgcICQoL/8QAtREAAgECBAQDBAcFBAQAAQJ3AAECAxEEBSExBhJBUQdhcRMiMoEIFEKRobHBCSMzUvAVYnLRChYkNOEl8RcYGRomJygpKjU2Nzg5OkNERUZHSElKU1RVVldYWVpjZGVmZ2hpanN0dXZ3eHl6goOEhYaHiImKkpOUlZaXmJmaoqOkpaanqKmqsrO0tba3uLm6wsPExcbHyMnK0tPU1dbX2Nna4uPk5ebn6Onq8vP09fb3+Pn6',
  '/9oADAMBAAIRAxEAPwD8qqKKKAP/2Q==',
].join(''), 'base64');
const hashOf = bytes => createHash('sha256').update(bytes).digest('hex');
const cover = hashOf(jpeg);
const token = () => randomBytes(32).toString('hex');
const config = {
  deviceName: 'Disposable PC', operatorToken: token(), agentToken: token(), sunshineHost: '100.65.1.2',
  wake: { source: '192.168.1.2', broadcast: '192.168.1.255', mac: '02:00:00:00:00:01' },
  library: { deviceId: randomUUID(), publisherToken: token() },
};
const interfaces = { eth0: [{ family: 'IPv4', address: '192.168.1.2', netmask: '255.255.255.0' }] };
const catalog = '/v1/library';
const publisher = '/v1/agent/library';
const { deviceId, publisherToken } = config.library;
const { operatorToken, agentToken } = config;
const game = { gameId: 'steam:42', name: 'Example', platform: 'steam', installed: true, cover };
const snapshot = (revision, games, completePlatforms = ['steam', 'epic', 'manual']) =>
  ({ schemaVersion: 1, deviceId, revision, completePlatforms, games });

async function fixture(t, { enrolled = true, brokenMount = false, now, remoteLaunch = false,
  probe = () => false, wake = () => true } = {}) {
  const directory = await mkdtemp(join(tmpdir(), 'gamevault-cloud-test-'));
  let server;
  let origin;
  const observed = new EventEmitter();
  async function start() {
    server = cloudServer({ ...config, library: enrolled ? { ...config.library, remoteLaunch } : undefined }, {
      libraryPath: brokenMount ? join(directory, 'absent', 'library.sqlite') : join(directory, 'library.sqlite'),
      probe, wake, reportLibraryError: () => {}, now,
    });
    server.on('request', (request, response) => {
      if (request.headers['gamevault-publisher-run']) {
        response.once('close', () => observed.emit('pollClosed'));
        observed.emit('poll');
      }
    });
    server.listen(0, '127.0.0.1');
    await once(server, 'listening');
    origin = `http://127.0.0.1:${server.address().port}`;
  }
  async function stop() {
    await new Promise((resolve, reject) => {
      server.close(error => error ? reject(error) : resolve());
      server.closeAllConnections();
    });
    server = undefined;
  }
  t.after(async () => {
    if (server) await stop();
    await rm(directory, { force: true, recursive: true });
  });
  await start();
  function request(route, credential, { method = 'GET', type, body, headers = {}, signal } = {}) {
    headers = { ...headers };
    if (credential) headers.Authorization = `Bearer ${credential}`;
    if (type) headers['Content-Type'] = type;
    return fetch(origin + route, { method, headers, body, signal });
  }
  return {
    request, observed,
    read: async () => (await request(catalog, operatorToken)).json(),
    revision: async () => (await request(publisher, publisherToken)).json(),
    publish: value => request(publisher, publisherToken, {
      method: 'PUT', type: 'application/json', body: JSON.stringify(value),
    }),
    upload: bytes => request(`${publisher}/covers/${hashOf(bytes)}`, publisherToken, {
      method: 'PUT', type: 'image/jpeg', body: bytes,
    }),
    oversized: (route, type, length) => new Promise((resolve, reject) => {
      const outgoing = httpRequest(origin + route, {
        method: 'PUT', headers: {
          Authorization: `Bearer ${publisherToken}`, 'Content-Type': type, 'Content-Length': length,
        },
      }, response => {
        response.resume();
        response.on('end', () => { outgoing.destroy(); resolve(response.statusCode); });
      });
      outgoing.on('error', reject);
      outgoing.flushHeaders();
    }),
    async restart() { await stop(); await start(); },
  };
}

function launchApi(api) {
  const run = randomUUID();
  const id = randomUUID();
  const route = '/v1/launch';
  const hostRoute = '/v1/agent/launch';
  const status = async () => (await api.request('/v1/status', operatorToken)).json();
  const create = (epoch, { launchId = id, credential = operatorToken,
    body = { deviceId, gameId: game.gameId } } = {}) => api.request(route, credential, {
    method: 'POST', type: 'application/json', body: JSON.stringify(body),
    headers: { 'GameVault-Launch-Id': launchId, 'GameVault-Launch-Epoch': epoch },
  });
  const operator = (method, launchId = id) => api.request(route, operatorToken,
    { method, headers: { 'GameVault-Launch-Id': launchId } });
  const host = (method, extra, { worker = run, device = deviceId, credential = publisherToken } = {}) =>
    api.request(hostRoute, credential, { method,
      headers: { 'GameVault-Publisher-Run': worker, 'GameVault-Device-Id': device, ...extra } });
  return { id, status, create, operator, poll: (state, options) => host('GET', { 'GameVault-Session': state }, options),
    report: (result, options) => host('POST', { 'GameVault-Launch-Id': id, 'GameVault-Launch-Result': result }, options) };
}

test('remote Play wakes once and waits for unlock and Sunshine before allowing one bound dispatch', async t => {
  let time = 0;
  let reachable = false;
  let wakes = 0;
  const api = await fixture(t, { remoteLaunch: true, now: () => time, probe: () => reachable,
    wake: () => { wakes++; return true; } });
  await api.publish(snapshot(1, [game]));
  const play = launchApi(api);
  const { launchEpoch } = await play.status();
  assert.equal((await play.create(launchEpoch, { credential: publisherToken })).status, 403);
  assert.equal((await play.create(launchEpoch, { body: { deviceId, gameId: game.gameId, args: ['x'] } })).status, 400);
  assert.equal((await play.create(launchEpoch, { body: { deviceId: randomUUID(), gameId: game.gameId } })).status, 403);
  assert.equal((await play.create(launchEpoch, { body: { deviceId, gameId: 'steam:123' } })).status, 409);
  assert.equal((await play.poll('ready', { credential: agentToken })).status, 403);
  assert.equal((await play.poll('ready', { device: randomUUID() })).status, 403);
  const created = await Promise.all([play.create(launchEpoch), play.create(launchEpoch)]);
  for (const response of created) {
    assert.equal(response.status, 202);
    assert.deepEqual(await response.json(), { id: play.id, state: 'waitingForPc' });
  }
  assert.equal(wakes, 1);
  assert.equal((await play.create(launchEpoch, { launchId: randomUUID() })).status, 409);
  assert.deepEqual(await (await play.poll('locked')).json(), { command: null });
  assert.equal((await (await play.operator('GET')).json()).state, 'waitingForUnlock');
  assert.deepEqual(await (await play.poll('ready')).json(), { command: null });
  assert.equal((await (await play.operator('GET')).json()).state, 'waitingForSunshine');
  assert.equal((await play.report('claim')).status, 409);
  reachable = true;
  time += 2000;
  assert.deepEqual(await (await play.poll('ready')).json(), { command: { id: play.id, deviceId, gameId: game.gameId } });
  assert.equal((await play.report('complete')).status, 409);
  assert.equal((await play.report('claim', { worker: randomUUID() })).status, 409);
  const claims = await Promise.all([play.report('claim'), play.report('claim')]);
  assert.deepEqual(claims.map(response => response.status).sort(), [200, 409]);
  assert.equal((await play.operator('DELETE')).status, 409);
  const shutdown = await api.request('/v1/power/shutdown', operatorToken,
    { method: 'POST', headers: { 'Idempotency-Key': randomUUID() } });
  assert.equal((await shutdown.json()).error, 'deviceBusy');
  assert.equal((await play.report('complete')).status, 200);
  assert.equal((await (await play.operator('GET')).json()).state, 'complete');
  assert.equal((await play.report('claim')).status, 409);
});

test('remote launch cancellation, expiry, and restart invalidate stale grants', async t => {
  let time = 0;
  const api = await fixture(t, { remoteLaunch: true, now: () => time, probe: () => true });
  await api.publish(snapshot(1, [game]));
  const first = launchApi(api);
  const { launchEpoch } = await first.status();
  await first.create(launchEpoch);
  assert.ok((await (await first.poll('ready')).json()).command);
  assert.equal((await (await first.operator('DELETE')).json()).state, 'cancelled');
  assert.equal((await first.report('claim')).status, 409);
  assert.equal((await (await first.create(launchEpoch)).json()).state, 'cancelled');
  time += 30_000;
  const second = launchApi(api);
  assert.equal((await second.create(launchEpoch)).status, 202);
  assert.ok((await (await second.poll('ready')).json()).command);
  time += 15_000;
  assert.equal((await second.report('claim')).status, 409);
  assert.equal((await (await second.operator('GET')).json()).state, 'offerExpired');
  time += 15_000;
  const third = launchApi(api);
  assert.equal((await third.create(launchEpoch)).status, 202);
  await third.poll('ready');
  assert.equal((await third.report('claim')).status, 200);
  time += 15_000;
  assert.equal((await (await third.operator('GET')).json()).state, 'unknown');
  assert.equal((await third.report('claim')).status, 409);
  await api.restart();
  assert.equal((await (await third.create(launchEpoch)).json()).error, 'staleLaunchEpoch');
  assert.equal((await third.report('claim')).status, 409);
  assert.equal((await third.operator('GET')).status, 404);
});

test('blocked sessions and failed wake surface specific errors while remote launch remains opt-in', async t => {
  let time = 0;
  const disabled = await fixture(t);
  assert.equal((await launchApi(disabled).status()).launchEpoch, undefined);
  assert.equal((await launchApi(disabled).poll('ready')).status, 404);
  const api = await fixture(t, { remoteLaunch: true, now: () => time, wake: () => false });
  await api.publish(snapshot(1, [game]));
  const first = launchApi(api);
  const { launchEpoch } = await first.status();
  await first.create(launchEpoch);
  assert.equal((await (await first.operator('GET')).json()).state, 'wakeFailed');
  time += 30_000;
  await api.request('/v1/agent/heartbeat', agentToken,
    { method: 'POST', headers: { 'GameVault-Agent-Run': randomUUID() } });
  const second = launchApi(api);
  await second.create(launchEpoch);
  assert.equal((await (await second.operator('GET')).json()).state, 'waitingForSession');
  time += 179_000;
  assert.deepEqual(await (await second.poll('locked')).json(), { command: null });
  time += 1000;
  assert.equal((await (await second.operator('GET')).json()).state, 'waitingForUnlockTimeout');
});

test('launch excludes a dispatched shutdown and wakes once if fresh reachability goes stale', async t => {
  let time = 0;
  let wakes = 0;
  const api = await fixture(t, { remoteLaunch: true, now: () => time, wake: () => { wakes++; return true; } });
  await api.publish(snapshot(1, [game]));
  const agent = () => api.request('/v1/agent/heartbeat', agentToken,
    { method: 'POST', headers: { 'GameVault-Agent-Run': run } });
  const run = randomUUID();
  await agent();
  assert.equal((await api.request('/v1/power/shutdown', operatorToken,
    { method: 'POST', headers: { 'Idempotency-Key': randomUUID() } })).status, 202);
  assert.deepEqual(await (await agent()).json(), { command: 'shutdown' });
  const play = launchApi(api);
  const { launchEpoch } = await play.status();
  assert.equal((await (await play.create(launchEpoch)).json()).error, 'deviceBusy');
  time += 30_000;
  await agent();
  assert.equal((await play.create(launchEpoch)).status, 202);
  assert.equal((await (await play.operator('GET')).json()).state, 'waitingForSession');
  assert.equal(wakes, 0);
  time += 30_000;
  assert.equal((await (await play.operator('GET')).json()).state, 'waitingForPc');
  time += 2000;
  await play.operator('GET');
  assert.equal(wakes, 1);
});

test('refresh requires an interactive publisher and completes even if the catalog is unchanged', async t => {
  let clock = 0;
  const api = await fixture(t, { now: () => clock });
  const start = credential => api.request(catalog, credential, { method: 'POST' });
  const run = randomUUID();
  const poll = (runId, headers = {}, signal) => api.request(publisher, publisherToken, {
    headers: { 'GameVault-Publisher-Run': runId, ...headers }, signal,
  });
  const check = async id => (await api.request(catalog, operatorToken, {
    headers: { 'GameVault-Library-Refresh': id },
  })).json();
  const ack = (runId, id) => poll(runId, {
    'GameVault-Library-Refresh': id, 'GameVault-Library-Result': 'started',
  });

  assert.equal((await start()).status, 401);
  assert.equal((await start(agentToken)).status, 403);
  assert.equal((await start(publisherToken)).status, 403);
  assert.equal((await poll('invalid')).status, 400);
  assert.deepEqual(await api.revision(), { revision: 0 });
  assert.equal((await start(operatorToken)).status, 409);
  assert.equal((await api.publish(snapshot(1, [game]))).status, 200);
  const cached = await api.read();

  const ready = once(api.observed, 'poll');
  const waiting = poll(run);
  await ready;
  assert.deepEqual(await api.read(), cached);
  assert.equal((await poll(randomUUID())).status, 409);
  const queued = await start(operatorToken);
  assert.equal(queued.status, 202);
  const { id } = await queued.json();
  assert.deepEqual(await (await waiting).json(), { command: id });
  assert.deepEqual(await (await start(operatorToken)).json(), { id });
  assert.equal((await ack(randomUUID(), id)).status, 409);
  assert.deepEqual(await (await ack(run, id)).json(), { started: true });
  assert.deepEqual(await (await ack(run, id)).json(), { started: true });
  assert.equal((await api.publish(snapshot(2, [game]))).status, 200);
  assert.deepEqual(await api.read(), cached);

  const receipt = { 'GameVault-Library-Refresh': id, 'GameVault-Library-Result': 'complete' };
  const wrongReady = once(api.observed, 'poll');
  const wrongAbort = new AbortController();
  const wrong = assert.rejects(poll(randomUUID(), receipt, wrongAbort.signal), { name: 'AbortError' });
  await wrongReady;
  assert.deepEqual(await check(id), { result: 'pending' });
  const wrongClosed = once(api.observed, 'pollClosed');
  wrongAbort.abort();
  await wrong;
  await wrongClosed;

  const reportReady = once(api.observed, 'poll');
  const reported = poll(run, receipt);
  await reportReady;
  assert.deepEqual(await check(id), { result: 'complete' });
  assert.equal((await start(operatorToken)).status, 429);
  clock += 30_000;
  const next = await (await start(operatorToken)).json();
  assert.notEqual(next.id, id);
  assert.deepEqual(await (await reported).json(), { command: next.id });
  assert.deepEqual(await check(id), { result: 'complete' });
  clock += 8_000;
  assert.deepEqual(await check(next.id), { result: 'expired' });
  assert.equal((await ack(run, next.id)).status, 409);
  await api.restart();
  assert.equal((await start(operatorToken)).status, 409);
  assert.deepEqual(await api.read(), cached);
});

test('legacy config serves the sign-in shell and keeps Phase 1 operator API compatibility', async t => {
  const { request } = await fixture(t, { enrolled: false });
  const page = await request('/');
  assert.equal(page.status, 200);
  assert.match(await page.text(), /Sign in to GameVault Cloud/);
  assert.match(page.headers.get('content-security-policy'), /form-action 'none'.*frame-ancestors 'none'/);
  assert.equal(page.headers.get('access-control-allow-origin'), null);
  for (const asset of ['/dashboard.css', '/dashboard.mjs']) assert.equal((await request(asset)).status, 200);
  assert.equal((await request('/v1/status', operatorToken)).status, 200);
  assert.deepEqual(await (await request('/health/ready')).json(), { ready: true });
  assert.equal((await request(catalog, operatorToken)).status, 404);
});

test('an unavailable catalog mount preserves the dashboard and Phase 1 routes', async t => {
  const { request } = await fixture(t, { brokenMount: true });
  const response = await request(catalog, operatorToken);
  assert.equal(response.status, 503);
  assert.deepEqual(await response.json(), { error: 'libraryUnavailable' });
  assert.equal((await request(publisher, publisherToken)).status, 503);
  assert.equal((await request('/')).status, 200);
  assert.equal((await request('/v1/status', operatorToken)).status, 200);
  const readiness = await request('/health/ready');
  assert.equal(readiness.status, 503);
  assert.deepEqual(await readiness.json(), { ready: false });
});

test('catalog and covers enforce role, enrollment, versions, exact routes, and payload bounds', async t => {
  const { request, publish, upload, oversized, read } = await fixture(t);
  assert.deepEqual(validateConfig(config, interfaces).library, config.library);
  for (const invalid of [{ ...config.library, deviceId: 'wrong' }, { ...config.library, publisherToken: agentToken }]) {
    assert.throws(() => validateConfig({ ...config, library: invalid }, interfaces), /library\./);
  }
  assert.equal((await request(catalog)).status, 401);
  assert.equal((await request(catalog, publisherToken)).status, 403);
  assert.equal((await request(publisher, agentToken)).status, 403);
  assert.equal((await request(publisher, operatorToken)).status, 403);
  assert.equal((await request('/v1/status', publisherToken)).status, 403);
  assert.equal((await request('/v1/power/shutdown', publisherToken, { method: 'POST' })).status, 403);
  assert.equal((await request(`${catalog}/covers/${cover}`, publisherToken)).status, 403);
  assert.equal((await request(`${catalog}?path=relative`, operatorToken)).status, 404);
  const malformed = (type, body) => request(publisher, publisherToken, { method: 'PUT', type, body });
  assert.equal((await malformed('text/plain', '{}')).status, 415);
  assert.equal((await malformed('application/json', Buffer.from([0xff]))).status, 400);
  assert.equal(await oversized(publisher, 'application/json', 1_500_001), 413);
  assert.equal(await oversized(`${publisher}/covers/${cover}`, 'image/jpeg', 96 * 1024 + 1), 413);
  assert.equal((await publish({ ...snapshot(1, []), deviceId: randomUUID() })).status, 403);
  assert.equal((await publish({ ...snapshot(1, []), schemaVersion: 2 })).status, 400);
  for (const invalid of [[game, game], [{ ...game, installed: 'yes' }], [{ ...game, cover: 'https://example.invalid/' }]]) {
    assert.equal((await publish(snapshot(1, invalid))).status, 400);
  }
  assert.equal((await upload(jpeg)).status, 404);
  assert.equal((await read()).revision, 0);
});

test('persists covers and installed status across restart, reconciles removals and accepts retries', async t => {
  const { request, publish, upload, read, revision, restart } = await fixture(t);
  const installed = snapshot(1, [{ ...game, executable: 'C:\\ignored.exe' }]);
  const initial = await publish(installed);
  assert.equal(initial.status, 200);
  assert.deepEqual(await initial.json(), { revision: 1, missingCovers: [cover] });
  assert.deepEqual((await read()).games, [{ ...game, cover: null }]);
  assert.equal((await upload(jpeg)).status, 200);
  assert.deepEqual(await (await publish(snapshot(1, [game], ['manual', 'steam', 'epic']))).json(),
    { revision: 1, missingCovers: [] });
  assert.equal((await publish(snapshot(1, []))).status, 409);
  assert.deepEqual(await (await publish(snapshot(2, [game]))).json(), { revision: 1, missingCovers: [] });

  await restart();
  const state = await (await request('/v1/status', operatorToken)).json();
  assert.equal(state.pc, 'unreachable');
  assert.equal(state.agentOnline, false);
  assert.deepEqual((await read()).games, [game]);
  const image = await request(`${catalog}/covers/${cover}`, operatorToken);
  assert.equal(image.headers.get('content-type'), 'image/jpeg');
  assert.deepEqual(Buffer.from(await image.arrayBuffer()), jpeg);

  assert.equal((await publish(snapshot(2, [], ['manual', 'epic']))).status, 200);
  assert.deepEqual((await read()).games, [game]);
  assert.equal((await publish(snapshot(3, []))).status, 200);
  assert.deepEqual((await read()).games, [{ ...game, installed: false }]);
  assert.deepEqual(await revision(), { revision: 3 });
  assert.equal((await publish(installed)).status, 409);
  assert.equal((await publish(snapshot(4, [{ ...game, cover: null }]))).status, 200);
  assert.deepEqual((await read()).games, [{ ...game, cover: null }]);
  assert.equal((await request(`${catalog}/covers/${cover}`, operatorToken)).status, 404);
});

test('rejects non-matching and unsafe JPEGs even with authenticated publisher enrollment', async t => {
  const { request, publish, upload, read } = await fixture(t);
  const largeFrame = Buffer.from(jpeg);
  const frame = largeFrame.indexOf(Buffer.from([0xff, 0xc0]));
  assert.ok(frame > 0);
  largeFrame.writeUInt16BE(8192, frame + 7);
  const junk = Buffer.from([0xff, 0xd8, 0xff, 0xd9]);
  assert.equal((await publish(snapshot(1, [
    game, { ...game, gameId: 'steam:43', cover: hashOf(largeFrame) },
    { ...game, gameId: 'steam:44', cover: hashOf(junk) },
  ]))).status, 200);
  assert.equal((await upload(largeFrame)).status, 400);
  assert.equal((await upload(junk)).status, 400);
  assert.equal((await request(`${publisher}/covers/${hashOf(junk)}`, publisherToken,
    { method: 'PUT', type: 'image/jpeg', body: jpeg })).status, 400);
  assert.ok((await read()).games.every(entry => entry.cover === null));
});
