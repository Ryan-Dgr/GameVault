import { useEffect, useRef, useState } from "react";
import { consoleService } from "../hooks/useConsoleMode";
import { errorMessage } from "../services/library";
import type { ConsoleState } from "../services/models";

const confirmations = {
  close: { label: "Close Game", message: "GameVault will ask the game to close. Save your progress and respond to any in-game prompts." },
  switch: { label: "Close and Switch", message: "GameVault will ask the game to close. Save your progress and respond to any in-game prompts." },
  exit: { label: "Exit GameVault", message: "The game may keep running after GameVault closes. To close the game first, cancel and choose Close Game." },
  shutdown: { label: "Shut Down PC", message: "Windows will shut down and end this Moonlight stream. Save any open work first." },
};
type Confirmation = keyof typeof confirmations;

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
      } else if (action === "exit") {
        await flush();
        await consoleService.exit(confirmation?.action === "exit");
        return;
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
  const prompt = confirmation && confirmations[confirmation.action];
  const shutdownWarning = confirmation?.action === "shutdown";

  return <dialog ref={dialog} className="add-dialog console-menu" aria-labelledby="console-menu-title"
    aria-describedby={prompt ? "console-menu-warning" : undefined}
    onCancel={event => { event.preventDefault(); back(); }}>
    <h2 id="console-menu-title">{prompt?.label ?? "Console menu"}</h2>
    {confirmation && prompt ? <>
      <p id="console-menu-warning" className={shutdownWarning ? "console-shutdown-warning" : undefined}>{prompt.message}</p>
      <div className="console-menu-actions">
        <button ref={primaryFocus} className="secondary-button" disabled={busy} onClick={back}>Cancel</button>
        <button className={shutdownWarning ? "secondary-button console-shutdown-button" : "primary-button"} disabled={busy}
          onClick={() => void submit(confirmation.action, confirmation.launchId)}>{prompt.label}</button>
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
        <button className="secondary-button" disabled={busy}
          onClick={() => status.gameId ? ask("exit") : void submit("exit", status.launchId)}>Exit GameVault</button>
        <button className="secondary-button" disabled={busy} onClick={() => ask("shutdown")}>Shut Down PC</button>
      </div>
      {status.notice && <p role="status">{status.notice}</p>}
    </>}
    {error && <p className="error-text" role="alert">{error}</p>}
  </dialog>;
}
