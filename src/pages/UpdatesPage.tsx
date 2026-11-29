import { useEffect, useState } from "react";
import { ExternalLink, RefreshCw, ShieldCheck } from "lucide-react";
import { appVersion, desktopService, date, type UpdaterStatus } from "../services/desktop";
import { errorMessage, platformName, type Library } from "../services/library";

export function UpdatesPage({ library, refresh }: { library: Library | null; refresh: () => Promise<void> }) {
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
    <AppUpdater />
  </section>;
}

function AppUpdater() {
  const [updater, setUpdater] = useState<UpdaterStatus | null>(null);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState<"checking" | "installing">();
  useEffect(() => {
    let active = true;
    desktopService.updateStatus().then(status => { if (active) setUpdater(status); })
      .catch(error => { if (active) setError(errorMessage(error)); });
    return () => { active = false; };
  }, []);
  return <section className="settings-section updater">
    <h2 className="action-row"><ShieldCheck size={19} /> GameVault updates</h2>
    <p>Installed version {updater?.currentVersion ?? appVersion}</p>
    <p className={`status-label ${updater?.configured ? "available" : ""}`} role="status">{updater?.message ?? (error ? "Updater status unavailable." : "Loading updater status…")}</p>
    <button className="secondary-button" disabled={!updater?.configured || !!busy} onClick={async () => {
      setBusy("checking");
      setError("");
      try { setUpdater(await desktopService.checkUpdate()); }
      catch (error) { setError(errorMessage(error)); }
      finally { setBusy(undefined); }
    }}>{busy === "checking" ? "Checking…" : "Check for updates"}</button>
    {updater?.availableVersion && <>
      <p>Available version {updater.availableVersion}</p>
      {updater.notes && <pre className="release-notes">{updater.notes}</pre>}
      <button className="primary-button" disabled={!!busy} onClick={async () => {
        setBusy("installing");
        setError("");
        try { await desktopService.installUpdate(); }
        catch (error) { setError(errorMessage(error)); setBusy(undefined); }
      }}>{busy === "installing" ? "Downloading and verifying…" : "Install signed update"}</button>
    </>}
    {error && <p className="error-text" role="alert">{error}</p>}
  </section>;
}
