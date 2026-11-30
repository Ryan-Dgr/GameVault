import { Cloud } from "lucide-react";
import { useLayoutEffect, useRef, type FormEvent } from "react";
import type { useCloud } from "../hooks/useCloud";

export function CloudSettings({ cloud }: { cloud: ReturnType<typeof useCloud> }) {
  const section = useRef<HTMLElement>(null);
  const serverInput = useRef<HTMLInputElement>(null);
  const refreshButton = useRef<HTMLButtonElement>(null);
  const shutdownButton = useRef<HTMLButtonElement>(null);
  const dialog = useRef<HTMLDialogElement>(null);
  const cancelButton = useRef<HTMLButtonElement>(null);
  const wasConnected = useRef(cloud.connected);

  useLayoutEffect(() => {
    if (wasConnected.current === cloud.connected) return;
    wasConnected.current = cloud.connected;
    const focus = document.activeElement;
    if (focus === document.body || section.current?.contains(focus)) {
      (cloud.connected ? refreshButton : serverInput).current?.focus();
    }
  }, [cloud.connected]);

  function connect(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (!cloud.ready || cloud.busy) return;
    const form = event.currentTarget;
    const token = new FormData(form).get("operatorToken");
    if (typeof token !== "string") return;
    form.reset();
    void cloud.connect(token);
  }

  function cancelShutdown() {
    dialog.current?.close();
    shutdownButton.current?.focus();
  }

  return <section ref={section} className="settings-section">
    <h2 className="action-row"><Cloud size={19} /> GameVault Cloud</h2>
    {!cloud.desktop ? <p className="small">Open the desktop app to connect to GameVault Cloud.</p> :
      cloud.connected ? <>
        <p className="small path-value">{cloud.server.trim()}</p>
        {cloud.status && <dl className="source-status">
          <dt>Gaming PC</dt><dd>{cloud.status.deviceName}</dd>
          <dt>PC reachability</dt><dd>{cloud.status.pc === "reachable" ? "Reachable" : "Unreachable"}</dd>
          <dt>Windows agent</dt><dd>{cloud.status.agentOnline ? "Online" : "Unreachable"}</dd>
          <dt>Sunshine</dt><dd>{cloud.status.sunshine === "reachable" ? "Reachable" : "Unreachable"}</dd>
          <dt>Moonlight host</dt><dd>{cloud.status.moonlightHost}</dd>
        </dl>}
        <div className="action-row cloud-actions">
          <button ref={refreshButton} type="button" className="secondary-button" aria-disabled={cloud.busy}
            onClick={() => { if (!cloud.busy) void cloud.refresh(); }}>Refresh status</button>
          <button type="button" className="secondary-button" disabled={cloud.busy || cloud.status?.pc !== "unreachable"}
            onClick={() => { refreshButton.current?.focus(); void cloud.power("wake"); }}>Wake PC</button>
          <button ref={shutdownButton} type="button" className="secondary-button" disabled={cloud.busy || !cloud.status?.agentOnline}
            onClick={() => { dialog.current?.showModal(); cancelButton.current?.focus(); }}>Shut down PC</button>
          <button type="button" className="secondary-button" disabled={cloud.busy}
            onClick={cloud.disconnect}>Disconnect</button>
        </div>
        <dialog ref={dialog} className="add-dialog" aria-labelledby="cloud-shutdown-title"
          onCancel={event => { event.preventDefault(); cancelShutdown(); }}>
          <h2 id="cloud-shutdown-title">Shut down {cloud.status?.deviceName ?? "gaming PC"}?</h2>
          <div className="dialog-actions">
            <button ref={cancelButton} type="button" className="secondary-button" onClick={cancelShutdown}>Cancel</button>
            <button type="button" className="primary-button" onClick={() => {
              dialog.current?.close();
              refreshButton.current?.focus();
              void cloud.power("shutdown");
            }}>Shut down PC</button>
          </div>
        </dialog>
      </> : <form className="cloud-form" onSubmit={connect} autoComplete="off">
        <label className="setting-field">Tailscale Serve URL
          <input ref={serverInput} type="url" placeholder="https://server.tailnet.ts.net:8443" value={cloud.server} maxLength={275}
            disabled={!cloud.ready} readOnly={cloud.busy} onChange={event => cloud.setServer(event.target.value)} required />
        </label>
        <label className="setting-field">Operator token
          <input type="password" name="operatorToken" autoComplete="off" maxLength={64}
            disabled={!cloud.ready} readOnly={cloud.busy} required />
        </label>
        <button type="submit" className="secondary-button" disabled={!cloud.ready} aria-disabled={cloud.busy}>Connect</button>
        <p className="small">GameVault saves the server URL. Enter the token again after restarting GameVault.</p>
      </form>}
    {cloud.busy && <p className="small" role="status">Contacting GameVault Cloud…</p>}
    {cloud.message && <p className="small" role="status">{cloud.message}</p>}
    {cloud.error && <p className="small" role="alert">{cloud.error}</p>}
  </section>;
}
