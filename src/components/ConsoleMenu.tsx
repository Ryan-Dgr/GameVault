import { useEffect, useRef, useState } from "react";
import { consoleService } from "../hooks/useConsoleMode";
import { errorMessage } from "../services/library";
import type { ConsoleState } from "../services/models";

type Confirmation = "close" | "switch" | "shutdown";

export function ConsoleMenu({ status, onDismiss, onLibrary, onSwitch, flush }: {
  status: ConsoleState;
  onDismiss: () => void;
  onLibrary: () => void;
  onSwitch: () => void;
  flush: () => Promise<void>;
}) {
  const dialog = useRef<HTMLDialogElement>(null);
  const primaryFocus = useRef<HTMLButtonElement>(null);
  const [confirmation, setConfirmation] = useState<{ action: Confirmation; launchId: number }>();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const opening = useRef(false);

  useEffect(() => {
    const element = dialog.current;
    element?.showModal();
    return () => element?.close();
  }, []);
  useEffect(() => {
    if (!busy) primaryFocus.current?.focus();
  }, [confirmation, busy]);

  const back = () => {
    if (busy) return;
    if (confirmation) setConfirmation(undefined);
    else onDismiss();
  };
  const submit = async (action: "resume" | Confirmation, launchId: number) => {
    if (opening.current) return;
    opening.current = true;
    setBusy(true);
    setError("");
    try {
      if (action === "shutdown") {
        await flush();
        await consoleService.shutdown();
      } else {
        await consoleService.action(action === "resume" ? "resume" : "close", launchId, action !== "resume");
        if (action === "switch") onSwitch();
      }
      onDismiss();
    } catch (reason) {
      setError(errorMessage(reason));
    } finally {
      opening.current = false;
      setBusy(false);
    }
  };
  const ask = (action: Confirmation) => {
    setError("");
    setConfirmation({ action, launchId: status.launchId });
  };
  const confirmLabel = confirmation?.action === "shutdown" ? "Shut Down PC" :
    confirmation?.action === "switch" ? "Close and Switch" : "Close Game";

  return <dialog ref={dialog} className="add-dialog console-menu" aria-labelledby="console-menu-title"
    onCancel={event => { event.preventDefault(); back(); }}>
    <h2 id="console-menu-title">{confirmation ? confirmLabel : "Console menu"}</h2>
    {confirmation ? <>
      <p>{confirmation.action === "shutdown"
        ? "Windows will ask open apps to close and end this stream. Save any work first."
        : "GameVault will ask the game to close. Save your progress and respond to any in-game prompts."}</p>
      <div className="console-menu-actions">
        <button ref={primaryFocus} className="secondary-button" disabled={busy} onClick={back}>Cancel</button>
        <button className="primary-button" disabled={busy} onClick={() => void submit(confirmation.action, confirmation.launchId)}>{confirmLabel}</button>
      </div>
    </> : <>
      {status.gameName && <p>{status.gameName}{status.running ? "" : " is starting…"}</p>}
      <div className="console-menu-actions">
        {status.gameId && <>
          <button ref={status.running ? primaryFocus : undefined} className="primary-button" disabled={!status.running || busy} onClick={() => void submit("resume", status.launchId)}>Resume Game</button>
          <button className="secondary-button" disabled={!status.running || busy} onClick={() => ask("close")}>Close Game</button>
          <button className="secondary-button" disabled={!status.running || busy} onClick={() => ask("switch")}>Switch Game</button>
        </>}
        <button ref={status.running ? undefined : primaryFocus} className="secondary-button" disabled={busy} onClick={onLibrary}>Return to Library</button>
        <button className="secondary-button" disabled={busy} onClick={() => ask("shutdown")}>Shut Down PC</button>
      </div>
      {status.notice && <p role="status">{status.notice}</p>}
    </>}
    {error && <p className="error-text" role="alert">{error}</p>}
  </dialog>;
}
