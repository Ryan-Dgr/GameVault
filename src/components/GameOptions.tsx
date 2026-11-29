import { useEffect, useState } from "react";
import { bytes, date } from "../services/desktop";
import type { Game, Preferences } from "../services/library";
import type { GameInfo, StorageMeasurement } from "../services/models";

type Props = {
  game: Game; info?: GameInfo; size?: StorageMeasurement; busyId: string | null; measure: () => void;
  cancel: () => void; preferences: Preferences; ready: boolean; update: (change: (p: Preferences) => Preferences) => void;
};

export function GameOptions({ game, info, size, busyId, measure, cancel, preferences, ready, update }: Props) {
  const savedPath = preferences.processMatches[game.id] ?? "";
  const [path, setPath] = useState(savedPath);
  useEffect(() => { setPath(savedPath); }, [game.id, savedPath]);
  return <div className="game-options">
    <section>
      <h3>Install size</h3>
      <p>{bytes(size?.bytes ?? info?.reportedBytes)}{!size && info?.reportedBytes != null && <span className="small"> · Steam-reported</span>}</p>
      {size && <p className="small">Measured {date(size.measuredAt)}{size.stale ? " · Metadata changed, measure again" : ""}{size.partial ? ` · Partial measurement (${size.skipped} entries skipped)` : ""}</p>}
      <div className="action-row"><button className="secondary-button" disabled={busyId !== null} onClick={measure}>{busyId === game.id ? "Measuring…" : "Measure folder size"}</button>{busyId === game.id && <button className="text-button" onClick={cancel}>Cancel scan</button>}</div>
      <p className="small">Size uses logical file lengths. Links and junctions are skipped. Shared files may overlap.</p>
    </section>
    <section>
      <h3>Session tracking</h3>
      <label className="setting-field">Optional exact game executable<input value={path} disabled={!ready} onChange={e => setPath(e.target.value)} placeholder={String.raw`C:\Games\Game\actual-game.exe`} /></label>
      <div className="action-row">
        <button className="secondary-button" disabled={!ready || !path.trim() || path.trim() === savedPath} onClick={() => update(p => ({ ...p, processMatches: { ...p.processMatches, [game.id]: path.trim() } }))}>Save match</button>
        <button className="text-button" disabled={!ready || !savedPath} onClick={() => update(p => {
          const matches = { ...p.processMatches };
          delete matches[game.id];
          return { ...p, processMatches: matches };
        })}>Use automatic</button>
      </div>
      <p className="small">Automatic matching observes new game processes in the install folder or the executable saved for a local entry.</p>
    </section>
  </div>;
}
