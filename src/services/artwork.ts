import { convertFileSrc } from "@tauri-apps/api/core";
import { call } from "./library";

export type ArtworkKind = "cover" | "hero";
export type ArtworkResult = { path: string | null; source: "steam" | "local" | "custom" | "fallback"; message: string | null };
type LoadedArtwork = ArtworkResult & { url: string | null };
const requests = new Map<string, Promise<LoadedArtwork>>();
const revisions = new Map<string, number>();
const subscribers = new Map<string, Set<() => void>>();
const waiting: Array<() => void> = [];
let active = 0;
async function queued<T>(job: () => Promise<T>): Promise<T> {
  if (active >= 4) await new Promise<void>(resolve => waiting.push(resolve));
  else active++;
  try { return await job(); }
  finally { const next = waiting.shift(); if (next) next(); else active--; }
}
export const artworkService = {
  load(id: string, kind: ArtworkKind, retry = false): Promise<LoadedArtwork> {
    const key = `${id}/${kind}`;
    if (retry) requests.delete(key);
    let request = requests.get(key);
    if (!request) {
      const revision = revisions.get(id) ?? 0;
      request = queued(() => call<ArtworkResult>("get_artwork", { id, kind, retry })).then(result => ({ ...result, url: result.path ? `${convertFileSrc(result.path)}?v=${revision}` : null }));
      requests.set(key, request);
      void request.catch(() => { if (requests.get(key) === request) requests.delete(key); });
    }
    return request;
  },
  subscribe(id: string, notify: () => void) {
    const listeners = subscribers.get(id) ?? new Set(); listeners.add(notify); subscribers.set(id, listeners);
    return () => { listeners.delete(notify); if (!listeners.size) subscribers.delete(id); };
  },
  invalidate(id: string) {
    revisions.set(id, (revisions.get(id) ?? 0) + 1);
    requests.delete(`${id}/cover`); requests.delete(`${id}/hero`);
    subscribers.get(id)?.forEach(notify => notify());
  },
  async setCustom(id: string, file: File) {
    if (file.size > 8 * 1024 * 1024) throw new Error("Choose an image under 8 MB.");
    if (!["image/jpeg", "image/png", "image/webp"].includes(file.type)) throw new Error("Choose a JPEG, PNG, or WebP image.");
    // JSON escapes keep the game ID reversible even when a legacy local ID has Unicode.
    const headerId = JSON.stringify(id).replace(/[^\x20-\x7e]/g, character => `\\u${character.charCodeAt(0).toString(16).padStart(4, "0")}`);
    await call<void>("set_custom_artwork", await file.arrayBuffer(), { headers: { "x-gamevault-game-id": headerId } });
    artworkService.invalidate(id);
  },
  async resetCustom(id: string) { await call<void>("reset_custom_artwork", { id }); artworkService.invalidate(id); },
};
