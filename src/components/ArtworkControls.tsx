import { useRef, useState } from "react";
import { artworkService } from "../services/artwork";
import { errorMessage, type Game } from "../services/library";

export function ArtworkControls({ game }: { game: Game }) {
  const picker = useRef<HTMLInputElement>(null);
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState<string | null>(null);
  const run = async (job: () => Promise<void>) => {
    setBusy(true); setMessage(null);
    try { await job(); } catch (e) { setMessage(errorMessage(e)); }
    finally { setBusy(false); }
  };
  return <div>
    <input ref={picker} type="file" accept="image/jpeg,image/png,image/webp" className="sr-only" aria-label="Choose custom artwork" disabled={busy} onChange={e => {
      const file = e.currentTarget.files?.[0]; e.currentTarget.value = "";
      if (file) void run(() => artworkService.setCustom(game.id, file));
    }} />
    <div className="artwork-actions"><button disabled={busy} onClick={() => picker.current?.click()}>Choose cover</button><button disabled={busy} onClick={() => void run(() => artworkService.resetCustom(game.id))}>Reset cover</button>{game.platform === "steam" && <button disabled={busy} onClick={() => void run(async () => {
      const cover = await artworkService.load(game.id, "cover", true);
      const hero = await artworkService.load(game.id, "hero", true);
      artworkService.invalidate(game.id);
      if (!cover.path && !hero.path) setMessage(cover.message || "Artwork unavailable.");
    })}>Retry artwork</button>}</div>
    {busy && <p className="small" role="status">Updating artwork…</p>}
    {message && <p className="artwork-error" role="alert">{message}</p>}
  </div>;
}
