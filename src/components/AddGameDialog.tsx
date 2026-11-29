import { useEffect, useRef, useState } from "react";
import { FolderOpen, LoaderCircle, X } from "lucide-react";
import { errorMessage, libraryService } from "../services/library";

export function AddGameDialog({ onClose, onAdded }: { onClose: () => void; onAdded: () => Promise<void> }) {
  const dialog = useRef<HTMLDialogElement>(null);
  const nameInput = useRef<HTMLInputElement>(null);
  const [name, setName] = useState("");
  const [path, setPath] = useState("");
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const [browsing, setBrowsing] = useState(false);
  const blocked = busy || browsing;
  useEffect(() => {
    const element = dialog.current;
    element?.showModal();
    nameInput.current?.focus();
    return () => { element?.close(); };
  }, []);
  return <dialog ref={dialog} className="add-dialog" aria-labelledby="add-title" onCancel={event => { event.preventDefault(); if (!blocked) onClose(); }}>
    <form onSubmit={async event => {
      event.preventDefault();
      if (blocked) return;
      if (!name.trim() || !/\.exe$/i.test(path.trim())) {
        setError("Enter a game name and the full path to a Windows .exe file.");
        return;
      }
      setBusy(true);
      setError("");
      try { await libraryService.add(name.trim(), path.trim()); await onAdded(); onClose(); }
      catch (error) { setError(errorMessage(error)); }
      finally { setBusy(false); }
    }}>
      <div className="dialog-heading"><h2 id="add-title">Add local game</h2><button type="button" className="icon-button" aria-label="Close dialog" disabled={blocked} onClick={onClose}><X size={20} /></button></div>
      <label htmlFor="game-name">Game name</label>
      <input id="game-name" ref={nameInput} required maxLength={120} value={name} onChange={event => setName(event.target.value)} placeholder="Enter the game's name" disabled={busy} />
      <label htmlFor="game-path">Executable path</label>
      <div className="path-input">
        <input id="game-path" required value={path} onChange={event => setPath(event.target.value)} placeholder={String.raw`C:\Games\My Game\game.exe`} aria-describedby="path-hint" disabled={busy} />
        <button type="button" className="secondary-button" disabled={blocked} onClick={async () => {
          setBrowsing(true);
          setError("");
          try {
            const file = await libraryService.pickExecutable();
            if (file) setPath(file);
          } catch (error) { setError(errorMessage(error)); }
          finally { setBrowsing(false); requestAnimationFrame(() => dialog.current?.querySelector<HTMLInputElement>("#game-path")?.focus()); }
        }}><FolderOpen size={16} /> Browse</button>
      </div>
      <p className="small" id="path-hint">Choose or enter the full path to the game's Windows executable.</p>
      {error && <p className="error-text" role="alert">{error}</p>}
      <div className="dialog-actions"><button type="button" className="secondary-button" disabled={blocked} onClick={onClose}>Cancel</button><button className="primary-button" disabled={blocked}>{busy && <LoaderCircle className="animate-spin" size={16} />} Add game</button></div>
    </form>
  </dialog>;
}
