import type { useAppUpdater } from "../hooks/useAppUpdater";

export type AppUpdater = ReturnType<typeof useAppUpdater>;

export function UpdateOffer({ updater }: { updater: AppUpdater }) {
  const { status, busy, progress, install, installError } = updater;
  if (!status?.availableVersion) return null;
  const installing = busy === "installing";
  return <>
    <p>GameVault {status.availableVersion} is available.</p>
    {status.notes && <pre className="release-notes">{status.notes}</pre>}
    <p className="small">GameVault keeps your library, artwork, settings and session history during the update.</p>
    {installing && <div role="status">
      {progress?.stage === "downloading" ? <>
        <p>Downloading update…</p>
        <progress value={progress.total ? Math.min(progress.downloaded, progress.total) : undefined} max={progress.total || undefined} aria-label="Update download progress" />
      </> : <p>{progress?.stage === "verifying" ? "Verifying the signature…" : progress?.stage === "installing" ? "Starting setup…" : "Preparing update…"}</p>}
    </div>}
    <div className="action-row">
      <button className="primary-button" disabled={!!busy} onClick={() => void install()}>Install and restart</button>
    </div>
    {installError && <p className="error-text" role="alert">{installError}</p>}
  </>;
}
