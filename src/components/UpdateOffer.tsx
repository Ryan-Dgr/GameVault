import type { useAppUpdater } from "../hooks/useAppUpdater";

export type AppUpdater = ReturnType<typeof useAppUpdater>;

export function UpdateOffer({ updater, onDismiss }: { updater: AppUpdater; onDismiss?: () => void }) {
  const { status, busy, progress, install, installError } = updater;
  if (!status?.availableVersion) return null;
  const installing = busy === "installing";
  return <>
    <div className="update-offer-heading">
      <div>
        <p role={onDismiss ? "status" : undefined}><strong>GameVault {status.availableVersion} is available.</strong></p>
        <p className="small">GameVault restarts after the update and keeps your library, artwork, settings and play history.</p>
      </div>
      <div className="action-row">
        <button className="primary-button" disabled={!!busy} onClick={() => void install()}>{onDismiss ? "Update now" : "Install and restart"}</button>
        {onDismiss && <button className="text-button" disabled={installing} onClick={onDismiss}>Dismiss</button>}
      </div>
    </div>
    {status.notes && <details className="update-release-notes">
      <summary>Release notes</summary>
      <pre className="release-notes">{status.notes}</pre>
    </details>}
    {installing && <div role="status">
      {progress?.stage === "downloading" ? <>
        <p>Downloading update…</p>
        <progress value={progress.total ? Math.min(progress.downloaded, progress.total) : undefined} max={progress.total || undefined} aria-label="Update download progress" />
      </> : <p>{progress?.stage === "verifying" ? "Verifying the signature…" : progress?.stage === "installing" ? "Starting setup…" : "Preparing update…"}</p>}
    </div>}
    {installError && <p className="error-text" role="alert">{installError}</p>}
  </>;
}
