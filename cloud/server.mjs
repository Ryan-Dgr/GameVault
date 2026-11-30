import { createHash, randomUUID, timingSafeEqual } from 'node:crypto';
import { createServer } from 'node:http';
import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { loadConfig } from './config.mjs';
import { probeSunshine, wakePC } from './network.mjs';
import { coverLimit, coverPattern, openLibrary, snapshotLimit } from './library.mjs';
import { actionID, remoteLaunch } from './launch.mjs';

const heartbeatFreshMs = 30_000;
const actionCooldownMs = 30_000;
const shutdownExpiresMs = 20_000;
const replayMs = 120_000;
const digest = value => createHash('sha256').update(value).digest();
const files = new Map([
  ['/', ['index.html', 'text/html; charset=utf-8']],
  ['/dashboard.css', ['dashboard.css', 'text/css; charset=utf-8']],
  ['/dashboard.mjs', ['dashboard.mjs', 'text/javascript; charset=utf-8']],
]);
const routes = new Map([
  ['/v1/status', ['operator', 'GET']],
  ['/v1/power/wake', ['operator', 'POST']],
  ['/v1/power/shutdown', ['operator', 'POST']],
  ['/v1/agent/heartbeat', ['agent', 'POST']],
  ['/v1/library', ['operator', 'GET, POST']],
  ['/v1/agent/library', ['publisher', 'GET, PUT']],
  ['/v1/launch', ['operator', 'GET, POST, DELETE']],
  ['/v1/agent/launch', ['publisher', 'GET, POST']],
]);

export function cloudServer(config, {
  now = () => performance.now(), wake = () => wakePC(config.wake),
  probe = () => probeSunshine(config.sunshineHost, config.sunshinePort),
  libraryPath = '/var/lib/gamevault/library.sqlite',
  reportLibraryError = () => console.error('GameVault Cloud library storage is unavailable. Check the catalog mount and enrollment.'),
} = {}) {
  const operator = digest(config.operatorToken);
  const agent = digest(config.agentToken);
  const publisher = config.library && digest(config.library.publisherToken);
  const assets = new Map([...files].map(([route, [name, type]]) =>
    [route, [readFileSync(new URL(`./web/${name}`, import.meta.url)), type]]));
  let library;
  if (config.library) {
    try {
      library = openLibrary(libraryPath, config.library.deviceId);
    } catch {
      reportLibraryError();
    }
  }
  let readingBodies = 0;
  let heartbeat = -Infinity;
  let agentRun;
  let shutdownUntil = -Infinity;
  let lastShutdown = -Infinity;
  let lastAction = -Infinity;
  let lastWake;
  let probeResult;
  let probeUntil = -Infinity;
  let probing;
  const receipts = new Map();
  let publisherPoll;
  let publisherRun;
  let publisherUntil = -Infinity;
  let refresh;
  const completedRefreshes = new Map();
  const launch = config.library?.remoteLaunch && library && remoteLaunch({
    deviceId: config.library.deviceId, installed: library.installed, now, sunshine,
    agentOnline: () => now() - heartbeat < heartbeatFreshMs,
    shutdownPending: () => now() - lastShutdown < actionCooldownMs,
    wake: id => now() - lastAction < actionCooldownMs && lastWake ? lastWake : power('wake', `launch:${id}`),
  });

  function refreshStatus() {
    if (refresh && now() >= refresh.until && refresh.state === 'pending') refresh.state = 'expired';
    return refresh;
  }

  function queueRefresh() {
    const current = refreshStatus();
    if (current?.state === 'pending') return [202, { id: current.id }];
    if (!publisherPoll && now() >= publisherUntil) return [409, { error: 'publisherUnavailable' }];
    if (current && now() - current.created < actionCooldownMs) return [429, { error: 'libraryCooldown' }];
    const created = now();
    for (const [id, receipt] of completedRefreshes) {
      if (receipt.until <= created) completedRefreshes.delete(id);
    }
    if (current) completedRefreshes.set(current.id, { state: current.state, until: created + replayMs });
    refresh = { id: randomUUID(), run: publisherRun, created, until: created + 8_000, state: 'pending' };
    publisherPoll?.deliver();
    return [202, { id: refresh.id }];
  }

  function pollPublisher(response, send, headers) {
    const run = headers['gamevault-publisher-run'];
    const id = headers['gamevault-library-refresh'];
    const result = headers['gamevault-library-result'];
    if (typeof run !== 'string' || !actionID.test(run) ||
        ((id !== undefined || result !== undefined) &&
         (typeof id !== 'string' || !actionID.test(id) || !['started', 'complete', 'failed'].includes(result)))) {
      return send(400, { error: 'invalidPublisherPoll' });
    }
    const current = refreshStatus();
    const ownRefresh = current?.state === 'pending' && current.run === run &&
      current.delivered && current.id === id;
    if (result === 'started') {
      if (!ownRefresh || now() >= current.created + 8_000) return send(409, { error: 'refreshUnavailable' });
      if (!current.started) {
        current.started = true;
        current.until = now() + 240_000;
      }
      return send(200, { started: true });
    }
    if (publisherPoll) return send(409, { error: 'publisherAlreadyWaiting' });
    if (ownRefresh && current.started) {
      current.state = result;
    }
    publisherRun = run;
    publisherUntil = -Infinity;
    response.setTimeout(30_000);
    const cleanup = () => {
      clearTimeout(timer);
      publisherPoll = undefined;
      response.off('close', cleanup);
    };
    const idle = () => {
      cleanup();
      publisherUntil = now() + 3_000;
      send(200, { command: null });
    };
    const deliver = () => {
      const job = refreshStatus();
      if (response.destroyed || job?.state !== 'pending' || job.delivered || job.run !== run) return;
      cleanup();
      job.delivered = true;
      send(200, { command: job.id });
    };
    const timer = setTimeout(idle, 25_000);
    response.once('close', cleanup);
    publisherPoll = { deliver };
    deliver();
  }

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
    if (action === 'shutdown' && launch && launch.busy()) return [409, { error: 'deviceBusy' }];
    if (time - lastAction < actionCooldownMs) return [429, { error: 'powerCooldown' }];
    const online = time - heartbeat < heartbeatFreshMs;
    if (action === 'shutdown' && !online) return [409, { error: 'agentUnreachable' }];
    if (action === 'wake' && online) return [409, { error: 'alreadyOnline' }];

    lastAction = time;
    let result;
    if (action === 'shutdown') {
      lastWake = undefined;
      lastShutdown = time;
      shutdownUntil = time + shutdownExpiresMs;
      result = [202, { result: 'shutdownQueued' }];
    } else {
      result = Promise.resolve().then(wake).catch(() => false).then(sent => sent
        ? [202, { result: 'wakeSent' }] : [503, { error: 'wakeFailed' }]);
      lastWake = result;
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
      response.end(Buffer.isBuffer(body) ? body : JSON.stringify(body));
    };

    const rejectBody = (status, error) => {
      response.setHeader('Connection', 'close');
      return send(status, { error });
    };
    try {
      response.setHeader('X-Frame-Options', 'DENY');
      response.setHeader('Referrer-Policy', 'no-referrer');
      response.setHeader('Content-Security-Policy', "default-src 'none'; script-src 'self'; style-src 'self'; connect-src 'self'; img-src blob:; form-action 'none'; frame-ancestors 'none'; base-uri 'none'");
      const libraryPrefix = '/v1/library/covers/';
      const publisherPrefix = '/v1/agent/library/covers/';
      const operatorHash = request.url.startsWith(libraryPrefix) && request.url.slice(libraryPrefix.length);
      const publisherHash = request.url.startsWith(publisherPrefix) && request.url.slice(publisherPrefix.length);
      const cover = coverPattern.test(operatorHash) || coverPattern.test(publisherHash);
      const snapshot = request.method === 'PUT' && request.url === '/v1/agent/library';
      const coverUpload = request.method === 'PUT' && coverPattern.test(publisherHash);
      const launchRequest = request.method === 'POST' && request.url === '/v1/launch';
      if (request.headers['transfer-encoding'] || (!snapshot && !coverUpload && !launchRequest &&
          (request.headers['content-length'] !== undefined && request.headers['content-length'] !== '0'))) {
        return rejectBody(400, 'unexpectedBody');
      }
      if (request.url === '/health/ready' && request.method === 'GET') {
        const ready = !config.library || Boolean(library);
        return send(ready ? 200 : 503, { ready });
      }
      const file = assets.get(request.url);
      if (file && (request.method === 'GET' || request.method === 'HEAD')) {
        const [data, type] = file;
        response.writeHead(200, { 'Content-Type': type, 'Content-Length': data.length,
          'X-Content-Type-Options': 'nosniff', 'Cache-Control': 'no-store' });
        return response.end(request.method === 'HEAD' ? undefined : data);
      }
      const match = /^Bearer ([a-f0-9]{64})$/.exec(request.headers.authorization ?? '');
      if (!match) return rejectBody(401, 'unauthorized');
      const given = digest(match[1]);
      const isOperator = timingSafeEqual(given, operator);
      const isAgent = timingSafeEqual(given, agent);
      const isPublisher = publisher && timingSafeEqual(given, publisher);
      if (!isOperator && !isAgent && !isPublisher) return rejectBody(401, 'unauthorized');
      const route = cover ? (operatorHash ? ['operator', 'GET'] : ['publisher', 'PUT']) : routes.get(request.url);
      if (!route) return send(404, { error: 'notFound' });
      const [role, methods] = route;
      if (!(role === 'operator' ? isOperator : role === 'agent' ? isAgent : isPublisher)) {
        return rejectBody(403, 'forbidden');
      }
      if (!methods.split(', ').includes(request.method)) {
        response.setHeader('Allow', methods);
        return send(405, { error: 'methodNotAllowed' });
      }
      if (request.url === '/v1/launch' || request.url === '/v1/agent/launch') {
        if (!config.library?.remoteLaunch) return rejectBody(404, 'launchDisabled');
        if (!launch) return rejectBody(503, 'libraryUnavailable');
        let result;
        if (role === 'publisher') {
          result = await launch.publisher(request.method, request.headers, response);
        } else {
          let payload;
          if (launchRequest) {
            const length = Number(request.headers['content-length']);
            if (request.headers['content-type'] !== 'application/json') return rejectBody(415, 'invalidContentType');
            if (!Number.isSafeInteger(length) || length < 1) return rejectBody(400, 'invalidLength');
            if (length > 8192) return rejectBody(413, 'bodyTooLarge');
            if (readingBodies >= 4) return rejectBody(503, 'serverBusy');
            readingBodies++;
            try {
              payload = JSON.parse(new TextDecoder('utf-8', { fatal: true }).decode(await readBody(request, length)));
            } catch {
              return rejectBody(400, 'invalidBody');
            } finally {
              readingBodies--;
            }
          }
          result = await launch.operator(request.method, request.headers['gamevault-launch-id'],
            request.headers['gamevault-launch-epoch'], payload);
        }
        if (result && !response.destroyed) return send(...result);
        return;
      }
      if (cover || request.url === '/v1/library' || request.url === '/v1/agent/library') {
        if (!config.library) return rejectBody(404, 'libraryDisabled');
        if (!library) return rejectBody(503, 'libraryUnavailable');
        if (snapshot || coverUpload) {
          const expected = snapshot ? 'application/json' : 'image/jpeg';
          const limit = snapshot ? snapshotLimit : coverLimit;
          const length = Number(request.headers['content-length']);
          if (request.headers['content-type'] !== expected) return rejectBody(415, 'invalidContentType');
          if (!Number.isSafeInteger(length) || length < 1) return rejectBody(400, 'invalidLength');
          if (length > limit) return rejectBody(413, 'bodyTooLarge');
          if (readingBodies >= 4) return rejectBody(503, 'serverBusy');
          let payload;
          readingBodies++;
          try {
            payload = await readBody(request, length);
            if (snapshot) payload = JSON.parse(new TextDecoder('utf-8', { fatal: true }).decode(payload));
          } catch {
            return rejectBody(400, 'invalidBody');
          } finally {
            readingBodies--;
          }
          const [status, body] = snapshot ? library.publish(payload) : library.upload(publisherHash, payload);
          return send(status, body);
        }
        if (operatorHash) {
          const image = library.cover(operatorHash);
          if (!image) return send(404, { error: 'unknownCover' });
          response.writeHead(200, { 'Content-Type': 'image/jpeg', 'Content-Length': image.length,
            'X-Content-Type-Options': 'nosniff', 'Cache-Control': 'no-store' });
          return response.end(image);
        }
        if (role === 'publisher') {
          if (request.headers['gamevault-publisher-run'] !== undefined) {
            return pollPublisher(response, send, request.headers);
          }
          return send(200, library.revision());
        }
        if (request.method === 'POST') {
          const [status, body] = queueRefresh();
          return send(status, body);
        }
        const id = request.headers['gamevault-library-refresh'];
        if (id !== undefined) {
          if (typeof id !== 'string' || !actionID.test(id)) return send(400, { error: 'invalidLibraryRefresh' });
          const job = refreshStatus();
          const receipt = completedRefreshes.get(id);
          return send(200, { result: job?.id === id ? job.state :
            receipt && now() < receipt.until ? receipt.state : 'expired' });
        }
        return send(200, library.read());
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
          ...(launch ? { launchEpoch: launch.launchEpoch() } : {}),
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
  if (launch) server.on('close', launch.close);
  if (library) server.on('close', () => library.close());
  return server;
}

async function readBody(request, length) {
  const timer = setTimeout(() => request.destroy(), 7000);
  try {
    const bytes = Buffer.alloc(length);
    let offset = 0;
    for await (const chunk of request) {
      if (offset + chunk.length > length) throw new Error('Oversized body.');
      chunk.copy(bytes, offset);
      offset += chunk.length;
    }
    if (offset !== length) throw new Error('Incomplete body.');
    return bytes;
  } finally {
    clearTimeout(timer);
  }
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
