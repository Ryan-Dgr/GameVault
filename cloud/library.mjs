import { createHash } from 'node:crypto';
import { DatabaseSync } from 'node:sqlite';

export const deviceIdPattern = /^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/;
export const coverPattern = /^[0-9a-f]{64}$/;
export const snapshotLimit = 1_500_000;
export const coverLimit = 96 * 1024;
const gameLimit = 1000;
const platforms = ['steam', 'epic', 'manual'];
const digest = value => createHash('sha256').update(value).digest('hex');

function isCover(image) {
  if (image.length < 4 || image[0] !== 255 || image[1] !== 216) return false;
  let frame = false;
  let offset = 2;
  while (offset + 4 <= image.length) {
    if (image[offset++] !== 255) return false;
    const marker = image[offset++];
    const size = image.readUInt16BE(offset);
    if (size < 2 || offset + size > image.length) return false;
    if (marker === 0xc0) {
      if (frame || size !== 17 || image[offset + 2] !== 8 || image[offset + 7] !== 3) return false;
      const height = image.readUInt16BE(offset + 3);
      const width = image.readUInt16BE(offset + 5);
      if (!height || height > 900 || !width || width > 600) return false;
      frame = true;
    } else if (marker === 0xda) {
      if (!frame || size !== 12 || image[offset + 2] !== 3) return false;
      // The normalized baseline JPEG has one interleaved scan and no trailing data.
      for (let pos = offset + size; pos < image.length - 1; pos++) {
        if (image[pos] !== 255) continue;
        const code = image[++pos];
        if (code === 0 || (code >= 0xd0 && code <= 0xd7)) continue;
        return code === 0xd9 && pos === image.length - 1;
      }
      return false;
    } else if (!(marker === 0xc4 || marker === 0xdb || marker === 0xdd ||
        marker === 0xfe || (marker >= 0xe0 && marker <= 0xef))) return false;
    offset += size;
  }
  return false;
}

function snapshot(value) {
  if (!value || value.schemaVersion !== 1 || !Number.isSafeInteger(value.revision) || value.revision < 1 ||
      !Array.isArray(value.completePlatforms) || value.completePlatforms.length > platforms.length ||
      !value.completePlatforms.every(platform => platforms.includes(platform)) ||
      new Set(value.completePlatforms).size !== value.completePlatforms.length ||
      !Array.isArray(value.games) || value.games.length > gameLimit) return;
  const games = new Map();
  for (const game of value.games) {
    if (!game || typeof game.gameId !== 'string' || game.gameId.length > 800 ||
        !platforms.includes(game.platform) || !game.gameId.startsWith(game.platform + ':') ||
        game.gameId.length <= game.platform.length + 1 || /[\p{C}\s]/u.test(game.gameId) ||
        typeof game.name !== 'string' || !game.name.trim() || game.name.length > 256 || /\p{Cc}/u.test(game.name) ||
        typeof game.installed !== 'boolean' ||
        (game.cover !== null && (typeof game.cover !== 'string' || !coverPattern.test(game.cover))) ||
        games.has(game.gameId)) return;
    const { gameId, name, platform, installed, cover } = game;
    games.set(gameId, { gameId, name, platform, installed, cover });
  }
  return { revision: value.revision, completePlatforms: [...value.completePlatforms].sort(),
    games: [...games.values()].sort((a, b) => a.gameId < b.gameId ? -1 : 1) };
}

export function openLibrary(path, deviceId) {
  const db = new DatabaseSync(path);
  try {
    db.exec(`
      PRAGMA trusted_schema = OFF;
      PRAGMA cache_size = -2048;
      PRAGMA max_page_count = 32768;
      CREATE TABLE IF NOT EXISTS catalog (
        device TEXT PRIMARY KEY, revision INTEGER NOT NULL, digest TEXT NOT NULL,
        updated_at TEXT NOT NULL, games TEXT NOT NULL
      ) STRICT;
      CREATE TABLE IF NOT EXISTS covers (
        hash TEXT PRIMARY KEY, image BLOB NOT NULL
      ) STRICT;
    `);
    // Changing enrollment must be an explicit data migration, not an accidental second writer.
    if (db.prepare('SELECT 1 FROM catalog WHERE device <> ?').get(deviceId)) {
      throw new Error('Library database belongs to another device.');
    }
    return libraryStore(db, deviceId);
  } catch (error) {
    db.close();
    throw error;
  }
}

function libraryStore(db, deviceId) {
  const current = db.prepare('SELECT * FROM catalog WHERE device = ?');
  const save = db.prepare(`
    INSERT INTO catalog VALUES (?, ?, ?, ?, ?)
    ON CONFLICT(device) DO UPDATE SET revision = excluded.revision, digest = excluded.digest,
      updated_at = excluded.updated_at, games = excluded.games
  `);
  const available = db.prepare('SELECT hash FROM covers');
  const deleteCover = db.prepare('DELETE FROM covers WHERE hash = ?');
  const addCover = db.prepare('INSERT OR IGNORE INTO covers VALUES (?, ?)');
  const getCover = db.prepare('SELECT image FROM covers WHERE hash = ?');
  let row = current.get(deviceId);
  let games = row ? JSON.parse(row.games) : [];
  let hashes = new Set(available.all().map(entry => entry.hash));
  let referenced = new Set(games.map(game => game.cover).filter(Boolean));
  let serialized;

  function receipt(published) {
    return { revision: row.revision, missingCovers: [...new Set(published.map(game => game.cover)
      .filter(hash => hash && !hashes.has(hash)))] };
  }

  return {
    close: () => db.close(),
    installed: id => games.some(game => game.gameId === id && game.installed),
    revision: () => ({ revision: row?.revision ?? 0 }),
    read: () => serialized ??= Buffer.from(JSON.stringify({
      schemaVersion: 1, deviceId, revision: row?.revision ?? 0, updatedAt: row?.updated_at ?? null,
      games: games.map(game => ({ ...game, cover: hashes.has(game.cover) ? game.cover : null })),
    })),
    publish(value) {
      if (value?.deviceId !== deviceId) return [403, { error: 'unenrolledDevice' }];
      const incoming = snapshot(value);
      if (!incoming) return [400, { error: 'invalidSnapshot' }];
      const identity = digest(JSON.stringify([incoming.completePlatforms, incoming.games]));
      const revision = row?.revision ?? 0;
      if (incoming.revision < revision || incoming.revision > revision + 1 ||
          (incoming.revision === revision && row.digest !== identity)) {
        return [409, { error: 'revisionConflict' }];
      }
      if (row?.digest === identity) return [200, receipt(incoming.games)];

      const present = new Set(incoming.games.map(game => game.gameId));
      const absent = games.filter(game => !present.has(game.gameId)).map(game =>
        incoming.completePlatforms.includes(game.platform) ? { ...game, installed: false } : game);
      const retained = absent.filter(game => game.installed);
      if (incoming.games.length + retained.length > gameLimit) return [409, { error: 'catalogFull' }];
      const next = [...incoming.games, ...retained,
        ...absent.filter(game => !game.installed).slice(0, gameLimit - incoming.games.length - retained.length)];
      const nextRefs = new Set(next.map(game => game.cover).filter(Boolean));
      const updatedAt = new Date().toISOString();
      const obsolete = [...hashes].filter(hash => !nextRefs.has(hash));
      db.exec('BEGIN IMMEDIATE');
      try {
        save.run(deviceId, incoming.revision, identity, updatedAt, JSON.stringify(next));
        for (const hash of obsolete) deleteCover.run(hash);
        db.exec('COMMIT');
      } catch (error) {
        db.exec('ROLLBACK');
        throw error;
      }
      row = { revision: incoming.revision, digest: identity, updated_at: updatedAt };
      games = next;
      referenced = nextRefs;
      for (const hash of obsolete) hashes.delete(hash);
      serialized = undefined;
      return [200, receipt(incoming.games)];
    },
    upload(hash, image) {
      if (!referenced.has(hash)) return [404, { error: 'unknownCover' }];
      if (!isCover(image) || digest(image) !== hash) {
        return [400, { error: 'invalidCover' }];
      }
      if (!hashes.has(hash)) {
        addCover.run(hash, image);
        hashes.add(hash);
        serialized = undefined;
      }
      return [200, { result: 'coverStored' }];
    },
    cover: hash => hashes.has(hash) ? getCover.get(hash)?.image : undefined,
  };
}
