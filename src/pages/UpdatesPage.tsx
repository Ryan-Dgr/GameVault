import { useState } from "react";
import { ExternalLink, RefreshCw, ShieldCheck } from "lucide-react";
import { UpdateOffer, type AppUpdater } from "../components/UpdateOffer";
import { appVersion, desktopService, date } from "../services/desktop";
import { errorMessage, platformName, type Library } from "../services/library";

export function UpdatesPage({ library, refresh, updater }: { library: Library | null; refresh: () => Promise<void>; updater: AppUpdater }) {
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState("");
  const [launcherError, setLauncherError] = useState("");
  const open = async (platform: "steam" | "epic") => {
    setMessage("");
    setLauncherError("");
    try {
      await desktopService.openUpdates(platform);
      setMessage(`Opened ${platformName[platform]}. Refresh here after managing downloads in the launcher.`);
    } catch (error) { setLauncherError(errorMessage(error)); }
  };
  return <section className="data-page">
    <header className="page-heading"><h1 tabIndex={-1}>Updates</h1><button className="secondary-button" disabled={busy} onClick={async () => {
      setBusy(true);
      try { await refresh(); } finally { setBusy(false); }
    }}><RefreshCw size={16} className={busy ? "animate-spin" : ""} /> {busy ? "Refreshing…" : "Refresh local metadata"}</button></header>
    <section className="settings-section">
      <div className="collection-heading">
        <div><h2>Installed builds</h2><p className="small">Check update availability and downloads in the original launcher.</p></div>
        <div className="action-row">
          <button className="secondary-button" disabled={!library?.steamFound} onClick={() => void open("steam")}><ExternalLink size={15} /> Open Steam</button>
          <button className="secondary-button" disabled={!library?.epicFound} onClick={() => void open("epic")}><ExternalLink size={15} /> Open Epic</button>
        </div>
      </div>
      {message && <p className="small" role="status">{message}</p>}
      {launcherError && <p className="error-text" role="alert">{launcherError}</p>}
      {library?.games.length ? <div className="table-scroll"><table>
        <thead><tr><th scope="col">Game</th><th scope="col">Platform</th><th scope="col">Installed version / build</th><th scope="col">Local observation</th></tr></thead>
        <tbody>{library.games.map(game => {
          const info = library.details[game.id];
          return <tr key={game.id}><td>{game.name}</td><td>{platformName[game.platform]}</td><td>{info?.version || "Unavailable"}</td><td>{info?.observedAt ? <>{date(info.observedAt)}<small>{info.versionSource}</small></> : "Unavailable"}</td></tr>;
        })}</tbody>
      </table></div> : <p className="small">{library ? "No installed games found." : "Installed builds are unavailable until the library loads."}</p>}
    </section>
    <section className="settings-section updater">
      <h2 className="action-row"><ShieldCheck size={19} /> GameVault updates</h2>
      <p>Installed version {appVersion}</p>
      <p className="status-label" role="status">{updater.status?.message ?? "Check GitHub Releases for a signed update."}</p>
      <button className="secondary-button" disabled={!!updater.busy} onClick={() => void updater.check()}>{updater.busy === "checking" ? "Checking…" : "Check now"}</button>
      {updater.checkError && <p className="error-text" role="alert">{updater.checkError}</p>}
      {!updater.showBanner && <UpdateOffer updater={updater} />}
    </section>
  </section>;
}
