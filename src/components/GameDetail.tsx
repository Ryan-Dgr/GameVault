import { useState } from "react";
import { Play, LoaderCircle, X, Trash2, Star } from "lucide-react";
import { Artwork } from "./Artwork";
import { ArtworkControls } from "./ArtworkControls";
import { platformName, type Game } from "../services/library";

export function GameDetail({ game, busy, favorite, preferencesReady, onFavorite, onClose, onLaunch, onRemove }: { game: Game; busy: boolean; favorite: boolean; preferencesReady: boolean; onFavorite: () => void; onClose: () => void; onLaunch: () => void; onRemove: () => void }) {
  const [confirming, setConfirming] = useState(false);
  return <aside className="detail-panel" aria-label={`Details for ${game.name}`}>
    <div className="detail-heading"><span>{platformName[game.platform]}</span><button className="icon-button" onClick={onClose} aria-label="Close game details"><X size={18} /></button></div>
    <div><Artwork game={game} large /><ArtworkControls key={game.id} game={game} /></div>
    <div className="detail-body"><h2>{game.name}</h2><p className="installed"><span /> Installed</p>
      <div className="detail-actions"><button className="primary-button play-button" onClick={onLaunch} disabled={busy}>{busy ? <LoaderCircle className="animate-spin" size={17} /> : <Play size={17} fill="currentColor" />}{busy ? "Launching…" : "Play"}</button><button className={`secondary-button ${favorite ? "is-favorite" : ""}`} disabled={!preferencesReady} onClick={onFavorite} aria-label={favorite ? "Remove favorite" : "Add favorite"} aria-pressed={favorite}><Star size={17} fill={favorite ? "currentColor" : "none"} /></button></div>
      <dl><dt>Platform</dt><dd>{platformName[game.platform]}</dd>{game.platform === "steam" && <><dt>AppID</dt><dd>{game.app_id}</dd></>}{game.platform === "epic" && <><dt>Application</dt><dd>{game.app_name}</dd>{game.version && <><dt>Version</dt><dd>{game.version}</dd></>}</>}</dl>
      <h3>{game.platform === "manual" ? "Executable" : "Install folder"}</h3><p className="path-value">{game.platform === "manual" ? game.executable_path : game.install_path}</p>
      <p className="small">{game.platform === "manual" ? "Launches the executable from its installation folder." : `${platformName[game.platform]} handles authentication and updates.`}</p>
      {game.platform === "manual" && (confirming ? <div className="remove-confirm"><p>Remove this library entry? Game files will stay in place.</p><button className="secondary-button" disabled={busy} onClick={onRemove}>Remove</button><button className="text-button" onClick={() => setConfirming(false)}>Cancel</button></div> : <button className="remove-button" disabled={busy} onClick={() => setConfirming(true)}><Trash2 size={14} /> Remove from library</button>)}
    </div>
  </aside>;
}
