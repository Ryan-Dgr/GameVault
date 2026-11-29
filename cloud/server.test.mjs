import assert from 'node:assert/strict';
import { randomBytes, randomUUID } from 'node:crypto';
import { test } from 'node:test';
import { validateConfig } from './config.mjs';
import { magicPacket } from './network.mjs';
import { cloudServer } from './server.mjs';

const config = {
  operatorToken: randomBytes(32).toString('hex'),
  agentToken: randomBytes(32).toString('hex'),
  deviceName: 'Test PC',
  sunshineHost: '100.65.0.2',
  sunshinePort: 47989,
  wake: { source: '192.168.100.2', broadcast: '192.168.100.255', mac: '02:12:34:56:78:90' },
};
const interfaces = { eth0: [
  { family: 'IPv4', internal: false, address: '192.168.100.2', netmask: '255.255.255.0' },
] };
const status = '/v1/status';
const heartbeat = '/v1/agent/heartbeat';
const agentRun = randomUUID();
const wake = '/v1/power/wake';
const shutdown = '/v1/power/shutdown';

// Exercise the HTTP handler without a listening socket or real power operations.
function call(server, url, {
  method = url === status ? 'GET' : 'POST', token = config.operatorToken, headers = {},
} = {}) {
  return new Promise(resolve => {
    const request = { url, method, headers: {
      authorization: `Bearer ${token}`, 'gamevault-agent-run': agentRun, ...headers,
    } };
    const response = {
      status: 0, headers: {}, headersSent: false,
      setHeader(key, value) { this.headers[key.toLowerCase()] = value; },
      writeHead(code, extra) {
        this.status = code;
        this.headersSent = true;
        for (const [key, value] of Object.entries(extra)) this.setHeader(key, value);
      },
      end(body) { resolve({ status: this.status, headers: this.headers, body: JSON.parse(body) }); },
    };
    server.emit('request', request, response);
  });
}

test('requires role-specific credentials and rejects unexpected methods, URLs and bodies', async () => {
  let probes = 0;
  const server = cloudServer(config, { probe: () => { probes++; return true; } });
  for (const headers of [
    { authorization: undefined, 'tailscale-user-login': 'admin' },
    { authorization: 'Bearer invalid' },
  ]) assert.equal((await call(server, status, { headers })).status, 401);
  assert.equal((await call(server, status, { token: config.agentToken })).status, 403);
  assert.equal((await call(server, shutdown, { token: config.agentToken })).status, 403);
  assert.equal((await call(server, heartbeat)).status, 403);
  assert.equal((await call(server, heartbeat, {
    token: config.agentToken, headers: { 'gamevault-agent-run': undefined },
  })).status, 400);
  assert.equal((await call(server, status, { method: 'HEAD' })).status, 405);
  assert.equal((await call(server, `${status}?otherTarget=true`)).status, 404);
  assert.equal((await call(server, status, { headers: { 'content-length': '100000' } })).status, 400);
  assert.equal((await call(server, status, { headers: { 'transfer-encoding': 'chunked' } })).status, 400);
  assert.equal((await call(server, wake, { headers: { 'idempotency-key': 'bad' } })).status, 400);
  assert.equal(probes, 0);
  const response = await call(server, status);
  assert.equal(response.headers['cache-control'], 'no-store');
  assert.equal(response.headers['access-control-allow-origin'], undefined);
  assert.equal(probes, 1);
});

test('uses independent freshness and probe evidence and coalesces concurrent probes', async () => {
  let now = 0;
  let sunshine = false;
  let probes = 0;
  const server = cloudServer(config, { now: () => now, probe: () => { probes++; return sunshine; } });
  const [offline, duplicate] = await Promise.all([call(server, status), call(server, status)]);
  assert.deepEqual(offline, duplicate);
  assert.deepEqual(offline.body, {
    apiVersion: 1, deviceName: 'Test PC', pc: 'unreachable', agentOnline: false,
    sunshine: 'unreachable', moonlightHost: '100.65.0.2',
  });
  assert.equal(probes, 1);
  await call(server, heartbeat, { token: config.agentToken });
  const { body: agentOnly } = await call(server, status);
  assert.equal(agentOnly.pc, 'reachable');
  assert.equal(agentOnly.sunshine, 'unreachable');
  assert.equal(agentOnly.agentOnline, true);
  now += 30_000;
  sunshine = true;
  const { body: sunshineOnly } = await call(server, status);
  assert.equal(sunshineOnly.pc, 'reachable');
  assert.equal(sunshineOnly.sunshine, 'reachable');
  assert.equal(sunshineOnly.agentOnline, false);
  now += 2000;
  sunshine = false;
  assert.equal((await call(server, status)).body.pc, 'unreachable');
});

test('deduplicates concurrent wake and failed dispatch, with cooldown and action scoping', async () => {
  let now = 0;
  let calls = 0;
  const server = cloudServer(config, { now: () => now, wake: () => ++calls === 1 });
  const first = { headers: { 'idempotency-key': randomUUID() } };
  const second = { headers: { 'idempotency-key': randomUUID() } };
  const [sent, duplicate, cooldown] = await Promise.all([
    call(server, wake, first), call(server, wake, first), call(server, wake, second),
  ]);
  assert.equal(calls, 1);
  assert.equal(sent.status, 202);
  assert.deepEqual(sent.body, { result: 'wakeSent' });
  assert.deepEqual(sent, duplicate);
  assert.equal(cooldown.status, 429);
  assert.equal((await call(server, shutdown, first)).body.error, 'keyConflict');
  now += 30_000;
  assert.equal((await call(server, wake, second)).status, 503);
  assert.equal((await call(server, wake, second)).status, 503);
  assert.equal(calls, 2);
});

test('shutdown requires a fresh agent and is consumed once or expires', async () => {
  let now = 0;
  const server = cloudServer(config, { now: () => now });
  const pulse = () => call(server, heartbeat, { token: config.agentToken });
  const id = () => ({ headers: { 'idempotency-key': randomUUID() } });
  const first = id();
  assert.equal((await call(server, shutdown, first)).body.error, 'agentUnreachable');
  await pulse();
  assert.equal((await call(server, wake, id())).body.error, 'alreadyOnline');
  assert.deepEqual((await call(server, shutdown, first)).body, { result: 'shutdownQueued' });
  const deliveries = await Promise.all([pulse(), pulse()]);
  assert.deepEqual(deliveries.map(response => response.body.command), ['shutdown', null]);
  assert.equal((await call(server, shutdown, first)).status, 202);
  assert.equal((await pulse()).body.command, null);
  now += 30_000;
  await pulse();
  assert.equal((await call(server, shutdown, id())).status, 202);
  now += 20_000;
  assert.equal((await pulse()).body.command, null);
  now += 10_000;
  assert.equal((await call(server, shutdown, id())).status, 202);
  const replacement = await call(server, heartbeat, { token: config.agentToken, headers: {
    'gamevault-agent-run': randomUUID(),
  } });
  assert.equal(replacement.body.command, null);
  assert.equal((await pulse()).body.command, null);
});

test('validates fixed destinations and generates the exact WoL payload', () => {
  assert.deepEqual(validateConfig(config, interfaces), config);
  assert.throws(() => validateConfig({ ...config, agentToken: config.operatorToken }, interfaces), /agentToken/);
  assert.throws(() => validateConfig({ ...config, sunshineHost: '8.8.8.8' }, interfaces), /sunshineHost/);
  for (const broadcast of ['255.255.255.255', '192.168.100.10', '192.168.101.255']) {
    assert.throws(() => validateConfig({ ...config, wake: { ...config.wake, broadcast } }, interfaces), /wake.broadcast/);
  }
  assert.throws(() => validateConfig(config, {}), /wake.source/);
  assert.throws(() => validateConfig({ ...config, wake: { ...config.wake, mac: 'ff:ff:ff:ff:ff:ff' } }, interfaces), /wake.mac/);
  assert.equal(magicPacket(config.wake.mac).toString('hex'), 'ff'.repeat(6) + '021234567890'.repeat(16));
});
