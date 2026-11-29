import { createHash, timingSafeEqual } from 'node:crypto';
import { createServer } from 'node:http';
import { fileURLToPath } from 'node:url';
import { loadConfig } from './config.mjs';
import { probeSunshine, wakePC } from './network.mjs';

const heartbeatFreshMs = 30_000;
const actionCooldownMs = 30_000;
const shutdownExpiresMs = 20_000;
const replayMs = 120_000;
const actionID = /^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/;
const digest = value => createHash('sha256').update(value).digest();
const routes = new Map([
  ['/v1/status', ['operator', 'GET']],
  ['/v1/power/wake', ['operator', 'POST']],
  ['/v1/power/shutdown', ['operator', 'POST']],
  ['/v1/agent/heartbeat', ['agent', 'POST']],
]);

export function cloudServer(config, {
  now = () => performance.now(), wake = () => wakePC(config.wake),
  probe = () => probeSunshine(config.sunshineHost, config.sunshinePort),
} = {}) {
  const operator = digest(config.operatorToken);
  const agent = digest(config.agentToken);
  let heartbeat = -Infinity;
  let agentRun;
  let shutdownUntil = -Infinity;
  let lastAction = -Infinity;
  let probeResult;
  let probeUntil = -Infinity;
  let probing;
  const receipts = new Map();

  function sunshine() {
    if (now() < probeUntil) return probeResult;
    probing ??= Promise.resolve().then(probe).catch(() => false).then(reachable => {
      probeResult = reachable;
      probeUntil = now() + 2000;
      probing = undefined;
      return reachable;
    });
    return probing;
  }

  function power(action, id) {
    const time = now();
    for (const [key, receipt] of receipts) {
      if (time - receipt.time >= replayMs) receipts.delete(key);
    }
    const previous = receipts.get(id);
    if (previous) return previous.action === action ? previous.result : [409, { error: 'keyConflict' }];
    if (time - lastAction < actionCooldownMs) return [429, { error: 'powerCooldown' }];
    const online = time - heartbeat < heartbeatFreshMs;
    if (action === 'shutdown' && !online) return [409, { error: 'agentUnreachable' }];
    if (action === 'wake' && online) return [409, { error: 'alreadyOnline' }];

    lastAction = time;
    let result;
    if (action === 'shutdown') {
      shutdownUntil = time + shutdownExpiresMs;
      result = [202, { result: 'shutdownQueued' }];
    } else {
      result = Promise.resolve().then(wake).catch(() => false).then(sent => sent
        ? [202, { result: 'wakeSent' }] : [503, { error: 'wakeFailed' }]);
    }
    receipts.set(id, { time, action, result });
    return result;
  }

  const server = createServer({
    maxHeaderSize: 4096, headersTimeout: 5000, requestTimeout: 7000,
    keepAliveTimeout: 2000, connectionsCheckingInterval: 1000,
  }, async (request, response) => {
    const send = (status, body) => {
      response.writeHead(status, {
        'Content-Type': 'application/json',
        'Cache-Control': 'no-store',
        'X-Content-Type-Options': 'nosniff',
      });
      response.end(JSON.stringify(body));
    };

    try {
      if (request.headers['transfer-encoding'] ||
          (request.headers['content-length'] !== undefined && request.headers['content-length'] !== '0')) {
        response.setHeader('Connection', 'close');
        return send(400, { error: 'unexpectedBody' });
      }
      const match = /^Bearer ([a-f0-9]{64})$/.exec(request.headers.authorization ?? '');
      if (!match) return send(401, { error: 'unauthorized' });
      const given = digest(match[1]);
      const isOperator = timingSafeEqual(given, operator);
      const isAgent = timingSafeEqual(given, agent);
      if (!isOperator && !isAgent) return send(401, { error: 'unauthorized' });
      const route = routes.get(request.url);
      if (!route) return send(404, { error: 'notFound' });
      const [role, method] = route;
      if (role === 'operator' ? !isOperator : !isAgent) return send(403, { error: 'forbidden' });
      if (request.method !== method) {
        response.setHeader('Allow', method);
        return send(405, { error: 'methodNotAllowed' });
      }
      if (request.url === '/v1/agent/heartbeat') {
        const run = request.headers['gamevault-agent-run'];
        if (typeof run !== 'string' || !actionID.test(run)) return send(400, { error: 'invalidAgentRun' });
        heartbeat = now();
        const shutdown = run === agentRun && heartbeat < shutdownUntil;
        agentRun = run;
        shutdownUntil = -Infinity;
        return send(200, { command: shutdown ? 'shutdown' : null });
      }
      if (request.url === '/v1/status') {
        const reachable = await sunshine();
        return send(200, {
          apiVersion: 1, deviceName: config.deviceName,
          pc: now() - heartbeat < heartbeatFreshMs || reachable ? 'reachable' : 'unreachable',
          agentOnline: now() - heartbeat < heartbeatFreshMs,
          sunshine: reachable ? 'reachable' : 'unreachable',
          moonlightHost: config.sunshineHost,
        });
      }
      const id = request.headers['idempotency-key'];
      if (typeof id !== 'string' || !actionID.test(id)) return send(400, { error: 'invalidIdempotencyKey' });
      const [status, body] = await power(request.url === '/v1/power/wake' ? 'wake' : 'shutdown', id);
      return send(status, body);
    } catch {
      if (!response.headersSent) send(500, { error: 'internalError' });
    }
  });
  server.on('checkContinue', (_request, response) => {
    response.writeHead(417, { Connection: 'close', 'Cache-Control': 'no-store' }).end();
  });
  server.maxConnections = 32;
  server.maxRequestsPerSocket = 16;
  server.setTimeout(8000, socket => socket.destroy());
  return server;
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  try {
    const config = loadConfig('/etc/gamevault/cloud.json');
    const server = cloudServer(config);
    server.on('error', () => {
      console.error('Cannot listen on the GameVault Cloud loopback port.');
      process.exitCode = 1;
    });
    server.listen(8787, '127.0.0.1', () => console.log('GameVault Cloud listening on 127.0.0.1:8787.'));
  } catch (error) {
    console.error(error.message);
    process.exitCode = 1;
  }
}
