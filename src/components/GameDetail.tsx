import { useState, type ReactNode } from "react";
import { ArrowLeft, ChartColumn, Check, ExternalLink, Star, Trash2 } from "lucide-react";
import { Artwork } from "./Artwork";
import { ArtworkControls } from "./ArtworkControls";
import { LaunchFeedback, PlayButton, type LaunchNotice } from "./LaunchFeedback";
import { date, desktopService, duration } from "../services/desktop";
import { errorMessage, platformName, type Game } from "../services/library";
import type { GameInfo, GameStats } from "../services/models";

type Props = {
  game: Game;
  busy: boolean;
  launching: boolean;
  favorite: boolean;
  preferencesReady: boolean;
  onFavorite: () => void;
  onClose: () => void;
  from: string;
  onLaunch: (useShortcut?: boolean) => void;
  onRemove: () => void;
  onStats: () => void;
  info?: GameInfo;
  activity?: GameStats;
  activityState: string;
  launcherAvailable?: boolean;
  notice?: LaunchNotice;
  children?: ReactNode;
  consoleMode?: boolean;
};

export function GameDetail({ game, busy, launching, favorite, preferencesReady, onFavorite, onClose, from, onLaunch, onRemove, onStats, info, activity, activityState, launcherAvailable, notice, children, consoleMode }: Props) {
  const [confirming, setConfirming] = useState(false);
  const [launcherError, setLauncherError] = useState("");
  const [opening, setOpening] = useState(false);
  const platform = game.platform;
  const openLauncher = async () => {
    if (platform === "manual") return;
    setOpening(true);
    setLauncherError("");
    try { await desktopService.openUpdates(platform); }
    catch (error) { setLauncherError(errorMessage(error)); }
    finally { setOpening(false); }
  };
  return <section className="game-detail" aria-label={`Details for ${game.name}`} data-favorite-game={game.id}>
    <button className="breadcrumb text-button" onClick={onClose}><ArrowLeft size={17} /> {from}</button>
    <header className="hero detail-hero">
      <Artwork game={game} large />
      <div className="hero-content">
        <p className="hero-caption"><Check size={16} /> {platform === "manual" ? "Local entry" : "Installed"} · {platformName[platform]}</p>
        <h1 tabIndex={-1}>{game.name}</h1>
        <div className="action-row">
          <PlayButton disabled={busy} launching={launching} onClick={() => onLaunch()} />
          <button className="secondary-button icon-button" disabled={!preferencesReady} onClick={onFavorite} aria-label={favorite ? "Remove favorite" : "Add favorite"} aria-pressed={favorite}><Star size={17} fill={favorite ? "currentColor" : "none"} /></button>
          {!consoleMode && platform !== "manual" && <button className="secondary-button" disabled={opening || !launcherAvailable} title={!launcherAvailable ? "Launcher not detected" : undefined} onClick={() => void openLauncher()}><ExternalLink size={16} /> Open {platform === "steam" ? "Steam" : "Epic"}</button>}
        </div>
        <LaunchFeedback notice={notice} onShortcut={() => onLaunch(true)} />
        {launcherError && <LaunchFeedback notice={{ text: launcherError, error: true }} />}
      </div>
    </header>
    {!consoleMode && <div className="detail-grid">
      <section className="settings-section">
        <h2>Game information</h2>
        <dl className="metric-list">
          <dt>Platform</dt><dd>{platformName[platform]}</dd>
          <dt>{platform === "steam" ? "Installed build" : "Installed version"}</dt><dd>{info?.version || (platform === "epic" && game.version) || "Unavailable"}</dd>
          {platform === "steam" && <><dt>AppID</dt><dd>{game.app_id}</dd></>}
          {platform === "epic" && <><dt>Application</dt><dd>{game.app_name}</dd></>}
        </dl>
        <h3>{platform === "manual" ? "Executable" : "Install folder"}</h3>
        <p className="path-value">{platform === "manual" ? game.executable_path : game.install_path}</p>
        <ArtworkControls game={game} />
        {children}
        {platform === "manual" && (confirming ? <div className="remove-confirm">
          <p>Remove this entry from the library?</p>
          <div className="action-row"><button className="secondary-button" disabled={busy} onClick={onRemove}>Remove entry</button><button className="text-button" onClick={() => setConfirming(false)}>Cancel</button></div>
        </div> : <button className="remove-button" disabled={busy} onClick={() => setConfirming(true)}><Trash2 size={15} /> Remove from library</button>)}
      </section>
      <section className="settings-section activity-panel">
        <h2>Activity</h2>
        <dl className="metric-list"><dt>Last played</dt><dd>{activity ? date(activity.lastPlayed) : activityState}</dd><dt>Recorded playtime</dt><dd>{activity ? duration(activity.seconds) : "—"}</dd><dt>Recorded sessions</dt><dd>{activity?.sessions ?? "—"}</dd></dl>
        <button className="secondary-button" onClick={onStats}><ChartColumn size={16} /> View statistics</button>
      </section>
    </div>}
  </section>;
}
