const byId = id => document.getElementById(id);
const login = byId('login');
const form = byId('login-form');
const tokenField = byId('token');
const dashboard = byId('dashboard');
const grid = byId('game-grid');
const detail = byId('game-detail');
const confirm = byId('shutdown-confirm');
const wake = byId('wake');
const shutdown = byId('shutdown');
const refresh = byId('refresh');
const search = byId('search');
const platform = byId('platform');
const sort = byId('sort');
const labels = { steam: 'Steam', epic: 'Epic', manual: 'Manual' };
const names = new Intl.Collator(undefined, { sensitivity: 'base', numeric: true });
const dates = new Intl.DateTimeFormat(undefined, { dateStyle: 'medium', timeStyle: 'short' });
const hashes = /^[0-9a-f]{64}$/;
let session;

function message(id, text = '') {
  byId(id).textContent = text;
}

class ApiError extends Error {
  constructor(status, code) {
    super(code);
    this.status = status;
  }
}

async function api(current, path, { method = 'GET', id, libraryRefresh } = {}) {
  const headers = { Authorization: `Bearer ${current.token}` };
  if (id) headers['Idempotency-Key'] = id;
  if (libraryRefresh) headers['GameVault-Library-Refresh'] = libraryRefresh;
  const response = await fetch(path, {
    method, headers, credentials: 'omit', redirect: 'error', cache: 'no-store',
    signal: AbortSignal.any([current.abort.signal, AbortSignal.timeout(12_000)]),
  });
  if (response.ok) return response;
  if (response.status === 401 && session === current) signOut('Sign in again with your operator token.');
  const body = await response.json().catch(() => ({}));
  throw new ApiError(response.status, body.error);
}

function signOut(reason = '', focus = true) {
  const previous = session;
  session = undefined;
  if (previous) {
    previous.token = '';
    previous.abort.abort();
    previous.observer.disconnect();
    for (const url of previous.coverUrls.values()) URL.revokeObjectURL(url);
  }
  detail.close();
  confirm.close();
  grid.replaceChildren();
  byId('detail-body').replaceChildren();
  for (const id of ['detail-title', 'synced', 'library-count', 'library-message', 'library-refresh-message',
    'status-message', 'power-message']) {
    message(id);
  }
  message('device-name', 'Gaming PC');
  message('moonlight-host', '—');
  for (const id of ['pc-state', 'agent-state', 'sunshine-state']) state(id, null, '', '');
  search.value = '';
  platform.value = '';
  sort.value = 'nameAsc';
  tokenField.value = '';
  dashboard.hidden = true;
  byId('navigation').hidden = true;
  byId('sign-out').hidden = true;
  login.hidden = false;
  form.querySelector('button').disabled = false;
  message('login-error', reason);
  if (focus) tokenField.focus();
}

function state(id, value, good, bad) {
  byId(id).dataset.tone = value === true ? 'good' : '';
  message(id, value === null ? 'Unknown' : value ? good : bad);
}

function showStatus(current, status) {
  current.status = status;
  message('device-name', status?.deviceName ?? 'Gaming PC');
  state('pc-state', status ? status.pc === 'reachable' : null, 'Reachable', 'Unreachable');
  state('agent-state', status?.agentOnline ?? null, 'Online', 'Unreachable');
  state('sunshine-state', status ? status.sunshine === 'reachable' : null, 'Reachable', 'Unreachable');
  message('moonlight-host', status?.moonlightHost ?? '—');
  updatePower(current);
}

function updatePower(current) {
  const status = current.status;
  const busy = current.powerPending || Date.now() < current.cooldownUntil;
  wake.disabled = busy || status?.pc !== 'unreachable';
  shutdown.disabled = busy || !status?.agentOnline;
}

async function readStatus(current) {
  const status = await (await api(current, '/v1/status')).json();
  if (session !== current) return;
  if (status.apiVersion !== 1) throw new Error('Unsupported status version');
  showStatus(current, status);
  message('status-message');
}

async function readLibrary(current) {
  const read = (current.libraryRead ?? 0) + 1;
  current.libraryRead = read;
  try {
    const response = await api(current, '/v1/library');
    const raw = await response.text();
    if (session !== current || read !== current.libraryRead) return;
    if (current.catalogJson !== raw) {
      const catalog = JSON.parse(raw);
      if (catalog.schemaVersion !== 1) throw new Error('Unsupported library version');
      current.catalog = catalog;
      current.catalogJson = raw;
      message('synced', catalog.updatedAt ? `Last updated ${dates.format(new Date(catalog.updatedAt))}` : '');
      renderGames(current);
      if (detail.open) {
        const currentGame = current.detailGame;
        const game = catalog.games.find(entry => entry.gameId === currentGame.gameId);
        if (!game) detail.close();
        else if (game.cover !== currentGame.cover || game.installed !== currentGame.installed ||
          game.name !== currentGame.name) showGame(current, game);
      }
      const used = new Set(catalog.games.map(game => game.cover));
      for (const [hash, url] of current.coverUrls) {
        if (used.has(hash)) continue;
        URL.revokeObjectURL(url);
        current.coverUrls.delete(hash);
      }
    }
    for (const frame of grid.querySelectorAll('[data-cover]')) {
      if (!frame.querySelector('img') && !current.pendingCovers.has(frame)) current.observer.observe(frame);
    }
    const detailFrame = byId('detail-body').querySelector('[data-cover]');
    if (detail.open && detailFrame && !detailFrame.querySelector('img') && !current.pendingCovers.has(detailFrame)) {
      queueCover(current, detailFrame);
      loadCovers(current);
    }
    message('library-message', current.catalog.updatedAt ? '' : 'Waiting for the first library sync.');
  } catch (error) {
    if (session !== current || read !== current.libraryRead) return;
    message('library-message', error.status === 404 ?
      'Library sync has not been configured on this server.' : 'Could not refresh the library. Showing the last available catalog.');
  }
}

async function syncDashboard(current, includeStatus = true) {
  if (current.refreshing) return;
  current.refreshing = true;
  refresh.disabled = true;
  try {
    await Promise.all([readLibrary(current), includeStatus && readStatus(current).catch(() => {
      if (session !== current) return;
      showStatus(current, null);
      message('status-message', 'Could not check the gaming PC. Refresh to try again.');
    })]);
  } finally {
    if (session === current) {
      current.refreshing = false;
      refresh.disabled = Boolean(current.libraryRefresh);
      updatePower(current);
    }
  }
}

async function requestLibraryRefresh(current) {
  if (current.libraryRefresh) return;
  current.libraryRefresh = true;
  refresh.disabled = true;
  message('library-refresh-message', 'Requesting a library sync…');
  void syncDashboard(current);
  try {
    const { id } = await (await api(current, '/v1/library', { method: 'POST' })).json();
    if (session !== current) return;
    message('library-refresh-message', 'Waiting for the gaming PC to finish syncing…');
    const deadline = Date.now() + 250_000;
    while (session === current && Date.now() < deadline) {
      const { result } = await (await api(current, '/v1/library', { libraryRefresh: id })).json();
      if (session !== current) return;
      if (result === 'complete') {
        await readLibrary(current);
        if (session === current) message('library-refresh-message', 'Gaming PC library sync complete.');
        return;
      }
      if (result !== 'pending') break;
      await new Promise(resolve => setTimeout(resolve, 2_500));
    }
    if (session === current) message('library-refresh-message', 'The library sync did not finish. Showing the cached library.');
  } catch (error) {
    if (session !== current) return;
    const text = {
      publisherUnavailable: 'The gaming PC library publisher is unavailable. Showing the cached library.',
      libraryCooldown: 'The gaming PC was just asked to sync. Try again shortly.',
      libraryDisabled: '',
    };
    message('library-refresh-message', text[error.message] ??
      'Could not request a library sync. Showing the cached library.');
  } finally {
    if (session === current) {
      current.libraryRefresh = false;
      refresh.disabled = current.refreshing;
    }
  }
}

function coverObserver(current) {
  return new IntersectionObserver(entries => {
    for (const entry of entries) {
      if (!entry.isIntersecting) continue;
      current.observer.unobserve(entry.target);
      queueCover(current, entry.target);
    }
    loadCovers(current);
  }, { rootMargin: '180px' });
}

function queueCover(current, target, immediate = false) {
  if (current.pendingCovers.has(target) || target.querySelector('img')) return;
  current.pendingCovers.add(target);
  if (immediate) current.coverQueue.unshift(target);
  else current.coverQueue.push(target);
}

function loadCovers(current) {
  while (current.activeCovers < 4 && current.coverQueue.length && session === current) {
    const target = current.coverQueue.shift();
    if (!target.isConnected) continue;
    current.activeCovers++;
    showCover(current, target).finally(() => {
      current.pendingCovers.delete(target);
      current.activeCovers--;
      loadCovers(current);
    });
  }
}

async function showCover(current, target) {
  const hash = target.dataset.cover;
  if (!hashes.test(hash)) return;
  let url = current.coverUrls.get(hash);
  try {
    if (!url) {
      const response = await api(current, `/v1/library/covers/${hash}`);
      if (response.headers.get('content-type') !== 'image/jpeg') return;
      const image = await response.blob();
      if (session !== current || !target.isConnected) return;
      url = current.coverUrls.get(hash);
      if (!url) {
        url = URL.createObjectURL(image);
        current.coverUrls.set(hash, url);
      }
    }
    const image = new Image();
    image.alt = '';
    image.decoding = 'async';
    image.addEventListener('error', () => image.remove(), { once: true });
    image.src = url;
    target.append(image);
  } catch {
    // A failed cover can be retried on the next render.
  }
}

function artwork(current, game, immediate = false) {
  const frame = document.createElement('span');
  frame.className = 'artwork';
  frame.setAttribute('aria-hidden', 'true');
  frame.textContent = '✦';
  if (game.cover) {
    frame.dataset.cover = game.cover;
    if (immediate) queueCover(current, frame, true);
    else current.observer.observe(frame);
  }
  return frame;
}

function showGame(current, game) {
  current.detailGame = game;
  message('detail-title', game.name);
  const facts = document.createElement('dl');
  const fields = [
    ['Platform', labels[game.platform]], ['Installation', game.installed ? 'Installed' : 'Not installed'],
    ['Gaming PC', current.status?.deviceName ?? 'Gaming PC'],
  ];
  for (const [label, value] of fields) {
    const name = document.createElement('dt');
    const description = document.createElement('dd');
    name.textContent = label;
    description.textContent = value;
    facts.append(name, description);
  }
  byId('detail-body').replaceChildren(artwork(current, game, true), facts);
  if (!detail.open) detail.showModal();
  loadCovers(current);
}

function renderGames(current) {
  const focusedId = document.activeElement?.dataset.gameId;
  current.observer.disconnect();
  current.coverQueue = current.coverQueue.filter(target => {
    if (detail.contains(target)) return true;
    current.pendingCovers.delete(target);
    return false;
  });
  const all = current.catalog?.games ?? [];
  const query = search.value.trim().toLocaleLowerCase();
  const games = all.filter(game => (!platform.value || game.platform === platform.value) &&
    game.name.toLocaleLowerCase().includes(query));
  games.sort((a, b) => {
    const byName = names.compare(a.name, b.name);
    if (sort.value === 'nameDesc') return -byName;
    if (sort.value === 'platform') return names.compare(labels[a.platform], labels[b.platform]) || byName;
    if (sort.value === 'installed') return Number(b.installed) - Number(a.installed) || byName;
    return byName;
  });
  const content = document.createDocumentFragment();
  let focus;
  for (const game of games) {
    const card = document.createElement('button');
    const name = document.createElement('strong');
    const summary = document.createElement('small');
    card.type = 'button';
    card.className = 'game-card';
    card.dataset.gameId = game.gameId;
    if (focusedId === game.gameId) focus = card;
    name.textContent = game.name;
    summary.textContent = `${labels[game.platform]} · ${game.installed ? 'Installed' : 'Not installed'}`;
    card.append(artwork(current, game), name, summary);
    card.addEventListener('click', () => showGame(current, game));
    content.append(card);
  }
  grid.replaceChildren(content);
  if (focusedId) (focus ?? search).focus({ preventScroll: true });
  message('library-count', all.length === 0 && !current.catalog?.updatedAt ? '' :
    games.length ? `${games.length} ${games.length === 1 ? 'game' : 'games'}` :
      all.length ? 'No games match your filters.' : 'No games in the synced library.');
}

const powerErrors = {
  alreadyOnline: 'The Windows agent is already online.',
  agentUnreachable: 'The Windows agent is unreachable.',
  powerCooldown: 'Wait 30 seconds before submitting another power action.',
  wakeFailed: 'The server could not send the Wake-on-LAN packet.',
};

async function power(action) {
  const current = session;
  if (!current || (action === 'wake' ? wake.disabled : shutdown.disabled)) return;
  current.powerPending = true;
  updatePower(current);
  try {
    await api(current, `/v1/power/${action}`, { method: 'POST', id: crypto.randomUUID() });
    if (session !== current) return;
    current.cooldownUntil = Date.now() + 30_000;
    message('power-message', action === 'wake' ?
      'Wake packet sent. Windows and Sunshine may take a moment to start.' :
      'Shutdown queued for the Windows agent.');
  } catch (error) {
    if (session !== current) return;
    if (error.status === 429) current.cooldownUntil = Date.now() + 30_000;
    showStatus(current, null);
    message('power-message', powerErrors[error.message] ??
      'Request outcome is unknown. Refresh status before sending another power action.');
  } finally {
    if (session === current) {
      current.powerPending = false;
      updatePower(current);
    }
  }
}

form.addEventListener('submit', async event => {
  event.preventDefault();
  if (session) return;
  const current = { token: tokenField.value, abort: new AbortController(), coverUrls: new Map(),
    coverQueue: [], pendingCovers: new WeakSet(), activeCovers: 0, cooldownUntil: 0 };
  current.observer = coverObserver(current);
  tokenField.value = '';
  session = current;
  form.querySelector('button').disabled = true;
  message('login-error');
  try {
    await readStatus(current);
    if (session !== current) return;
    login.hidden = true;
    dashboard.hidden = false;
    byId('navigation').hidden = false;
    byId('sign-out').hidden = false;
    refresh.focus();
    syncDashboard(current, false);
  } catch {
    if (session === current) signOut('Could not sign in to GameVault Cloud.');
  }
});

byId('sign-out').addEventListener('click', () => signOut());
refresh.addEventListener('click', () => { if (session) requestLibraryRefresh(session); });
wake.addEventListener('click', () => power('wake'));
shutdown.addEventListener('click', () => confirm.showModal());
byId('confirm-shutdown').addEventListener('click', () => { confirm.close(); power('shutdown'); });
byId('cancel-shutdown').addEventListener('click', () => confirm.close());
byId('close-detail').addEventListener('click', () => detail.close());
detail.addEventListener('close', () => { if (!detail.open) byId('detail-body').replaceChildren(); });
for (const field of [search, platform, sort]) {
  field.addEventListener('input', () => { if (session) renderGames(session); });
}
function refreshWhenVisible() {
  if (session && !dashboard.hidden && !document.hidden) syncDashboard(session);
}
setInterval(refreshWhenVisible, 30_000);
document.addEventListener('visibilitychange', refreshWhenVisible);
window.addEventListener('pagehide', () => signOut('', false));
