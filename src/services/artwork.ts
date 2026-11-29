import { convertFileSrc } from "@tauri-apps/api/core";
import { call } from "./library";

export type ArtworkKind = "cover" | "hero";
export type ArtworkResult = { path: string | null; source: "steam" | "local" | "custom" | "fallback"; message: string | null };
type LoadedArtwork = ArtworkResult & { url: string | null };
const requests = new Map<string, Promise<LoadedArtwork>>();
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
      request = queued(() => call<ArtworkResult>("get_artwork", { id, kind, retry })).then(result => ({ ...result, url: result.path ? `${convertFileSrc(result.path)}?v=${Date.now()}` : null }));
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
    requests.delete(`${id}/cover`); requests.delete(`${id}/hero`);
    subscribers.get(id)?.forEach(notify => notify());
  },
  async setCustom(id: string, file: File) {
    if (file.size > 8 * 1024 * 1024) throw new Error("Choose an image under 8 MB.");
    if (!["image/jpeg", "image/png", "image/webp"].includes(file.type)) throw new Error("Choose a JPEG, PNG, or WebP image.");
    await call<void>("set_custom_artwork", { id, bytes: Array.from(new Uint8Array(await file.arrayBuffer())) });
    artworkService.invalidate(id);
  },
  async resetCustom(id: string) { await call<void>("reset_custom_artwork", { id }); artworkService.invalidate(id); },
};
