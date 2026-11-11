import { beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("./library", () => ({ call: vi.fn() }));
vi.mock("@tauri-apps/api/core", () => ({ convertFileSrc: (path: string) => `http://asset.localhost/${path}` }));

beforeEach(() => { vi.resetModules(); vi.clearAllMocks(); });
describe("artwork requests", () => {
  it("deduplicates cards and resolves cached paths through the asset protocol", async () => {
    const { call } = await import("./library");
    vi.mocked(call).mockResolvedValue({ path: "cover.jpg", source: "steam", message: null });
    const { artworkService } = await import("./artwork");
    const first = artworkService.load("steam:400", "cover");
    expect(artworkService.load("steam:400", "cover")).toBe(first);
    expect((await first).url).toMatch(/^http:\/\/asset.localhost\/cover.jpg\?v=/);
    expect(call).toHaveBeenCalledTimes(1);
  });
  it("limits active downloads to four and lets queued requests finish", async () => {
    const { call } = await import("./library");
    const release: Array<() => void> = [];
    vi.mocked(call).mockImplementation(() => new Promise(resolve => release.push(() => resolve({ path: null, source: "fallback", message: "offline" }))));
    const { artworkService } = await import("./artwork");
    const requests = Array.from({ length: 6 }, (_, i) => artworkService.load(`steam:${i}`, "cover"));
    expect(call).toHaveBeenCalledTimes(4);
    release.splice(0).forEach(finish => finish());
    await vi.waitFor(() => expect(call).toHaveBeenCalledTimes(6));
    release.splice(0).forEach(finish => finish());
    expect((await Promise.all(requests)).every(result => result.url === null)).toBe(true);
  });
  it("invalidates both views after custom changes and retries rejected IPC", async () => {
    const { call } = await import("./library");
    vi.mocked(call).mockRejectedValueOnce(new Error("IPC unavailable")).mockResolvedValue({ path: null, source: "fallback", message: "missing" });
    const { artworkService } = await import("./artwork");
    await expect(artworkService.load("epic:test", "cover")).rejects.toThrow("IPC unavailable");
    await expect(artworkService.load("epic:test", "cover")).resolves.toMatchObject({ url: null });
    const notify = vi.fn(); const unsubscribe = artworkService.subscribe("epic:test", notify);
    artworkService.invalidate("epic:test"); expect(notify).toHaveBeenCalledOnce();
    await artworkService.load("epic:test", "cover"); expect(call).toHaveBeenCalledTimes(3);
    unsubscribe(); artworkService.invalidate("epic:test"); expect(notify).toHaveBeenCalledOnce();
  });
  it("rejects unsupported and oversized custom images before IPC", async () => {
    const { call } = await import("./library"); const { artworkService } = await import("./artwork");
    await expect(artworkService.setCustom("manual:1", { size: 9 * 1024 * 1024 } as File)).rejects.toThrow("8 MB");
    await expect(artworkService.setCustom("manual:1", { size: 100, type: "image/svg+xml" } as File)).rejects.toThrow("JPEG");
    expect(call).not.toHaveBeenCalled();
  });
});
