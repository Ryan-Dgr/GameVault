import { useEffect, useRef, useState } from "react";
import { FolderPlus, LoaderCircle, X } from "lucide-react";
import { errorMessage, libraryService } from "../services/library";

export function AddGameDialog({ onClose, onAdded }: { onClose: () => void; onAdded: () => Promise<void> }) {
  const dialog = useRef<HTMLDialogElement>(null);
  const [name, setName] = useState(""); const [path, setPath] = useState("");
  const [error, setError] = useState(""); const [busy, setBusy] = useState(false);
  useEffect(() => { dialog.current?.showModal(); }, []);
  return <dialog ref={dialog} className="add-dialog" onCancel={e => { if (busy) e.preventDefault(); else onClose(); }}>
    <form onSubmit={async e => {
      e.preventDefault(); setBusy(true); setError("");
      try { await libraryService.add(name, path); await onAdded(); onClose(); }
      catch (e) { setError(errorMessage(e)); } finally { setBusy(false); }
    }}>
      <div className="flex items-center justify-between"><span className="dialog-icon"><FolderPlus size={23} /></span><button type="button" className="icon-button" aria-label="Close dialog" disabled={busy} onClick={onClose}><X size={20} /></button></div>
      <h2>Add a game</h2><p>Add an installed Windows game by executable path.</p>
      <label htmlFor="game-name">Game name</label><input id="game-name" autoFocus required maxLength={120} value={name} onChange={e => setName(e.target.value)} placeholder="Enter the game’s name" disabled={busy} />
      <label htmlFor="game-path">Executable path</label><input id="game-path" required value={path} onChange={e => setPath(e.target.value)} placeholder={String.raw`C:\Games\My Game\game.exe`} disabled={busy} />
      <p className="small">Paste the full path to an existing .exe file, without quotes. Only add executables you trust.</p>
      {error && <p className="error-text" role="alert">{error}</p>}
      <div className="dialog-actions"><button type="button" className="secondary-button" disabled={busy} onClick={onClose}>Cancel</button><button className="primary-button" disabled={busy}>{busy ? <LoaderCircle className="animate-spin" size={16} /> : <FolderPlus size={16} />} Add to library</button></div>
    </form>
  </dialog>;
}

