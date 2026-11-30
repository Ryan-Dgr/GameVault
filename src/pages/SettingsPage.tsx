import { Gamepad2, HardDrive, Radar, SlidersHorizontal } from "lucide-react";
import type { Library, Preferences } from "../services/library";
import { appVersion } from "../services/desktop";
import { CloudSettings } from "../components/CloudSettings";
import type { useCloud } from "../hooks/useCloud";

type Props = {
  library: Library | null; loading: boolean; onRefresh: () => void; preferences: Preferences;
  ready: boolean; update: (change: (preferences: Preferences) => Preferences) => void; controllerStatus: string;
  fullscreen: boolean; onControllerView: () => void;
  cloud: ReturnType<typeof useCloud>;
};

const profiles = [
  ["keepOpen", "Keep GameVault open", "Keep the library open and record gameplay with a helper that exits when the session ends."],
  ["strict", "Strict Low RAM", "Close GameVault and WebView2 after handoff. No tray or session helper stays running."],
  ["tracking", "Low RAM + Tracking", "Close the interface after handoff and record gameplay with a helper that exits when the session ends."],
] as const;

export function SettingsPage({ library, loading, onRefresh, preferences, ready, update, controllerStatus, fullscreen, onControllerView, cloud }: Props) {
  const tracking = preferences.launchMode !== "strict";
  return <section className="settings-page">
    <header className="page-heading"><div><h1 tabIndex={-1}>Settings</h1><p className="small page-description">Manage launch behavior, library sources and controls.</p></div><span className="small">GameVault {appVersion}</span></header>
    <div className="settings-grid">
      <div className="settings-column">
      <section className="settings-section">
        <h2 className="action-row"><SlidersHorizontal size={19} /> Launch behavior</h2>
        <fieldset className="launch-profiles" disabled={!ready}>
          <legend className="sr-only">Launch profile</legend>
          {profiles.map(([value, title, description]) => <label className="profile" key={value}>
            <input type="radio" name="launch-mode" value={value} checked={preferences.launchMode === value} onChange={() => update(p => ({ ...p, launchMode: value }))} />
            <span><strong>{title}</strong><small>{description}</small></span>
          </label>)}
        </fieldset>
      </section>
      <section className="settings-section">
        <h2 className="action-row"><Radar size={19} /> Performance &amp; tracking</h2>
        <label className="setting-check"><input type="checkbox" disabled={!ready || !tracking} checked={preferences.telemetryEnabled} onChange={e => update(p => ({ ...p, telemetryEnabled: e.target.checked }))} /> Record hardware telemetry</label>
        <label className="setting-field">Sampling interval<select disabled={!ready || !tracking} value={preferences.sampleIntervalSecs} onChange={e => update(p => ({ ...p, sampleIntervalSecs: Number(e.target.value) }))}>{[1, 2, 5, 10].map(value => <option key={value} value={value}>{value} seconds</option>)}</select></label>
        {!tracking && <p className="small">Select Keep GameVault open or Low RAM + Tracking to change these controls.</p>}
        <p className="small">The interval controls session observation and optional CPU, RAM and supported GPU sampling. FPS, frame times and temperatures are unavailable.</p>
        <p className="small">Detailed samples are retained for up to 30 days and 100,000 rows. You can set an exact process executable in a game's details when automatic matching misses it.</p>
      </section>
      </div>
      <div className="settings-column">
      <section className="settings-section">
        <h2 className="action-row"><HardDrive size={19} /> Game sources</h2>
        <dl className="source-status">
          <dt>Steam</dt><dd>{!library ? "Unavailable" : library.steamFound ? "Detected" : "Not detected"}</dd>
          <dt>Epic Games Launcher</dt><dd>{!library ? "Unavailable" : library.epicFound ? "Detected" : "Not detected"}</dd>
          <dt>Local executables</dt><dd>{library ? library.games.filter(game => game.platform === "manual").length : "Unavailable"}</dd>
        </dl>
        <label className="setting-check"><input type="checkbox" disabled={!ready} checked={preferences.showTools} onChange={e => update(p => ({ ...p, showTools: e.target.checked }))} /> Show tools and software</label>
        <button className="secondary-button" onClick={onRefresh} disabled={loading}>{loading ? "Scanning…" : "Rescan installed games"}</button>
        {library && <p className="small">Last metadata scan {library.scanDurationMs.toFixed(1)} ms</p>}
        <details><summary>Library paths and local data</summary>
          {!!library?.libraryPaths.length && <><h3>Steam libraries</h3>{library.libraryPaths.map(path => <p className="path-value" key={path}>{path}</p>)}</>}
          {library?.epicManifestPath && <><h3>Epic manifests</h3><p className="path-value">{library.epicManifestPath}</p></>}
          <h3>Local data</h3><p className="path-value">{library?.dataPath || "Available in the desktop app"}</p>
        </details>
      </section>
      <section className="settings-section">
        <h2 className="action-row"><Gamepad2 size={19} /> Controller</h2>
        <label className="setting-check"><input type="checkbox" disabled={!ready} checked={preferences.controllerEnabled} onChange={e => update(p => ({ ...p, controllerEnabled: e.target.checked }))} /> Enable controller navigation</label>
        <p role="status" className="small">{controllerStatus}</p>
        <p className="small">Use the D-pad or left stick to move, A / Cross to select, X / Square to toggle a favorite, and B / Circle to go back. The shoulder buttons change sections. Press F11 to switch window modes.</p>
        <button className="secondary-button" onClick={onControllerView}><Gamepad2 size={16} /> {fullscreen ? "Return to windowed" : "Open controller view"}</button>
      </section>
      <CloudSettings cloud={cloud} />
      </div>
    </div>
  </section>;
}
