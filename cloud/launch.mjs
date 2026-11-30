import { randomUUID } from 'node:crypto';

export const actionID = /^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/;
const results = new Set(['complete', 'alreadyRunning', 'notInstalled', 'locked', 'failed']);
const sessions = new Set(['ready', 'locked', 'unavailable']);
const pendingMs = 180_000;
const cooldownMs = 30_000;
const receiptMs = 300_000;
const reply = (status, error) => [status, { error }];

export function remoteLaunch({ deviceId, installed, now, sunshine, agentOnline, shutdownPending, wake }) {
  let epoch = randomUUID();
  let epochUntil = now() + receiptMs;
  const jobs = new Map();
  let job;
  let sample;
  let waiting;
  let nextLaunch = -Infinity;
  let checking;

  function launchEpoch() {
    const time = now();
    if (time >= epochUntil) {
      epoch = randomUUID();
      epochUntil = time + receiptMs;
    }
    return epoch;
  }

  function finish(item, state) {
    item.phase = state;
    item.finished = now();
    clearInterval(item.timer);
  }

  function progress(item) {
    if (item.phase !== 'waiting') return item.phase;
    if (item.offer) return 'waitingForLaunch';
    const recent = sample && now() < sample.until;
    if (!recent && !agentOnline() && !item.sunshine) return 'waitingForPc';
    if (recent && sample.state === 'locked') return 'waitingForUnlock';
    if (!recent || sample.state !== 'ready') return 'waitingForSession';
    return item.sunshine ? 'waitingForLaunch' : 'waitingForSunshine';
  }

  function current() {
    if (job?.phase === 'waiting' && (now() >= job.until || (job.offer && now() >= job.offer.until))) {
      finish(job, job.offer ? 'offerExpired' : `${progress(job)}Timeout`);
    }
    if (job?.phase === 'launching' && now() >= job.until) finish(job, 'unknown');
    return job && job.finished === undefined ? job : undefined;
  }

  function receipt(item, status = 200) {
    return [status, { id: item.id, state: progress(item) }];
  }

  function advance() {
    const item = current();
    if (item?.phase !== 'waiting' || item.offer) return;
    if (checking?.item === item) return checking.promise;
    const promise = check(item).finally(() => {
      if (checking?.item === item) checking = undefined;
    });
    checking = { item, promise };
    return promise;
  }

  async function check(item) {
    item.sunshine = await sunshine();
    if (current() !== item || item.offer || item.wakeAttempted || item.sunshine || agentOnline() ||
        (sample && now() < sample.until)) return;
    item.wakeAttempted = true;
    const [status, payload] = await wake(item.id);
    if (current() === item && status !== 202 && payload.error !== 'alreadyOnline') {
      finish(item, payload.error === 'wakeFailed' ? 'wakeFailed' : 'powerCooldown');
    }
  }

  async function operator(method, id, requestEpoch, body) {
    current();
    if (!actionID.test(id ?? '')) return reply(400, 'invalidLaunchId');
    const time = now();
    const previous = jobs.get(id);
    if (method !== 'POST') {
      if (!previous || time - previous.finished >= receiptMs) return reply(404, 'unknownLaunch');
      if (method === 'DELETE') {
        if (previous.phase === 'launching') return reply(409, 'launchAlreadyClaimed');
        if (previous.phase === 'waiting') finish(previous, 'cancelled');
      } else if (previous.phase === 'waiting' && !previous.offer) {
        await advance();
      }
      return receipt(previous);
    }
    if (requestEpoch !== launchEpoch()) return reply(409, 'staleLaunchEpoch');
    if (!body || Object.keys(body).length !== 2 || typeof body.deviceId !== 'string' ||
        typeof body.gameId !== 'string') return reply(400, 'invalidLaunch');
    if (body.deviceId !== deviceId) return reply(403, 'unenrolledDevice');
    if (previous) return previous.gameId === body.gameId ? receipt(previous, 202) : reply(409, 'keyConflict');
    if (current() || shutdownPending()) return reply(409, 'deviceBusy');
    if (time < nextLaunch) return reply(429, 'launchCooldown');
    if (!installed(body.gameId)) return reply(409, 'gameNotInstalled');
    for (const [key, entry] of jobs) {
      if (time - entry.finished >= receiptMs) jobs.delete(key);
    }
    nextLaunch = time + cooldownMs;
    job = { id, gameId: body.gameId, phase: 'waiting', until: time + pendingMs, sunshine: false };
    jobs.set(id, job);
    job.timer = setInterval(advance, 3000).unref();
    void advance();
    waiting?.();
    return receipt(job, 202);
  }

  async function publisher(method, headers, response) {
    const { 'gamevault-publisher-run': run, 'gamevault-device-id': device,
      'gamevault-session': state, 'gamevault-launch-id': id, 'gamevault-launch-result': result } = headers;
    if (device !== deviceId) return reply(403, 'unenrolledDevice');
    if (!actionID.test(run ?? '')) return reply(400, 'invalidPublisherRun');
    const item = current();
    if (method === 'POST') {
      if (!actionID.test(id ?? '') || (result !== 'claim' && !results.has(result))) return reply(400, 'invalidLaunchResult');
      if (item?.id !== id || item.offer?.run !== run) return reply(409, 'launchUnavailable');
      if (result === 'claim') {
        const observation = sample;
        if (item.phase !== 'waiting' || observation?.run !== run || observation.state !== 'ready' ||
            now() >= observation.until) return reply(409, 'launchUnavailable');
        const reachable = await sunshine();
        if (current() !== item || item.phase !== 'waiting' || sample !== observation ||
            now() >= observation.until || response.destroyed) {
          return reply(409, 'launchUnavailable');
        }
        if (!reachable) {
          finish(item, 'waitingForSunshineTimeout');
          return reply(409, 'sunshineUnavailable');
        }
        if (!installed(item.gameId)) {
          finish(item, 'notInstalled');
          return reply(409, 'gameNotInstalled');
        }
        item.phase = 'launching';
        item.until = now() + 15_000;
        nextLaunch = now() + cooldownMs;
      } else {
        // Only a claimed command can report dispatch success or failure.
        if (item.phase !== 'launching') return reply(409, 'launchUnavailable');
        finish(item, result);
      }
      return [200, { accepted: true }];
    }
    if (!sessions.has(state) || id !== undefined || result !== undefined) return reply(400, 'invalidPublisherPoll');
    if (waiting) return reply(409, 'publisherAlreadyWaiting');
    const observation = { state, run, until: now() + 26_000 };
    sample = observation;
    if (!item) await wait(response);
    if (response.destroyed) return;
    const pending = current();
    if (pending?.phase === 'waiting' && !pending.offer) {
      pending.sunshine = await sunshine();
      if (current() === pending && !response.destroyed && !pending.offer && sample === observation &&
          state === 'ready' && pending.sunshine) {
        pending.offer = { run, until: now() + 15_000 };
        return [200, { command: { id: pending.id, deviceId, gameId: pending.gameId } }];
      }
    }
    return [200, { command: null }];
  }

  function wait(response) {
    return new Promise(resolve => {
      const done = () => {
        clearTimeout(timer);
        response.off('close', done);
        waiting = undefined;
        resolve();
      };
      const timer = setTimeout(done, 20_000);
      response.setTimeout(25_000);
      response.once('close', done);
      waiting = done;
    });
  }

  return { launchEpoch, operator, publisher, busy: () => Boolean(current()),
    close: () => { if (job) finish(job, 'unknown'); } };
}
