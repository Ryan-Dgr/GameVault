import type { Ref } from "react";
import { Clock3, Gamepad2, LoaderCircle, Plus, RefreshCw, Search, SearchX, Star, X } from "lucide-react";
import { Artwork } from "../components/Artwork";
import { LaunchFeedback, PlayButton, type LaunchNotice } from "../components/LaunchFeedback";
import { bytes, shortDate } from "../services/desktop";
import { platformName, type Game, type Library, type Preferences } from "../services/library";
import type { StorageMeasurement } from "../services/models";
import type { RecentGame } from "../services/collection";

type Props = {
  library: Library | null;
  games: Game[];
  recent: RecentGame[];
  loading: boolean;
  query: string;
  setQuery: (query: string) => void;
  searchRef: Ref<HTMLInputElement>;
  preferences: Preferences;
  preferencesReady: boolean;
  updatePreferences: (change: (preferences: Preferences) => Preferences) => void;
  favoritesOnly: boolean;
  onSelect: (game: Game, opener: string) => void;
  onAdd: (opener: HTMLElement) => void;
  onFavorite: (id: string) => void;
  sizes: Record<string, StorageMeasurement>;
  onRefresh: () => void;
  onPlay: (game: Game, useShortcut?: boolean) => void;
  launching?: string;
  consoleMode?: boolean;
  launchBlocked?: boolean;
  notice?: LaunchNotice & { id: string };
};

export function LibraryPage({ library, games, recent, loading, query, setQuery, searchRef, preferences, preferencesReady, updatePreferences, favoritesOnly, onSelect, onAdd, onFavorite, sizes, onRefresh, onPlay, launching, consoleMode, launchBlocked, notice }: Props) {
  const [hero, ...others] = recent;
  const filtered = !consoleMode && (!!query.trim() || preferences.platform !== "all");
  const known = games.map(game => sizes[game.id]?.bytes ?? library?.details[game.id]?.reportedBytes).filter((value): value is number => value != null);
  return <section className="library-page">
    <header className="page-heading">
      <h1 tabIndex={-1}>{favoritesOnly ? "Favorites" : "Library"}</h1>
      <div className="library-controls">
        {!consoleMode && <div className="search-box">
          <Search size={16} aria-hidden="true" />
          <input type="search" aria-label="Find a game" aria-keyshortcuts="Control+K" placeholder="Find a game" ref={searchRef} value={query} onChange={e => setQuery(e.target.value)} />
          {query ? <button className="icon-button" aria-label="Clear search" onClick={event => { event.currentTarget.parentElement?.querySelector("input")?.focus(); setQuery(""); }}><X size={15} /></button> : <kbd aria-hidden="true">Ctrl K</kbd>}
        </div>}
        <button className="secondary-button icon-button" disabled={loading} onClick={onRefresh} aria-label="Refresh library" title="Refresh library"><RefreshCw size={17} className={loading ? "animate-spin" : ""} /></button>
        {!consoleMode && <button className="secondary-button" onClick={event => onAdd(event.currentTarget)}><Plus size={17} /> Add game</button>}
      </div>
    </header>
    {!filtered && hero && <section className="hero library-hero" aria-label="Continue playing" data-favorite-game={hero.game.id}>
      <Artwork game={hero.game} large />
      <div className="hero-content">
        <p className="hero-caption"><Clock3 size={16} /> Continue playing</p>
        <h2>{hero.game.name}</h2>
        <p className="hero-info">Last played {shortDate(hero.lastPlayed)} · {platformName[hero.game.platform]}</p>
        <div className="action-row">
          <PlayButton disabled={!!launching || launchBlocked || !preferencesReady} launching={launching === hero.game.id} onClick={() => onPlay(hero.game)} />
          <button className="secondary-button" data-game-focus="hero" onClick={() => onSelect(hero.game, "hero")}>Game details</button>
        </div>
        <LaunchFeedback notice={notice?.id === hero.game.id ? notice : undefined} onShortcut={() => onPlay(hero.game, true)} />
      </div>
    </section>}
    {!filtered && others.length > 0 && <section className="library-section">
      <h2>Recently played</h2>
      <div className="recent-grid">
        {others.map(({ game, lastPlayed }) => <button key={game.id} className="recent-card" data-favorite-game={game.id} data-game-focus={`recent-${game.id}`} onClick={() => onSelect(game, `recent-${game.id}`)}>
          <Artwork game={game} />
          <span><strong>{game.name}</strong><small>{platformName[game.platform]} · {shortDate(lastPlayed)}</small></span>
        </button>)}
      </div>
    </section>}
    <section className="library-section" aria-busy={loading}>
      <div className="collection-heading">
        <div className="section-title"><h2>{favoritesOnly ? "Saved games" : "All games"}</h2><span role="status">{games.length} {games.length === 1 ? "game" : "games"}</span></div>
        {!consoleMode && <div className="filter-row">
          <div className="filter-tabs" role="group" aria-label="Platform filter">
            {(["all", "steam", "epic", "manual"] as const).map(key => <button key={key} disabled={!preferencesReady} onClick={() => updatePreferences(p => ({ ...p, platform: key }))} aria-pressed={preferences.platform === key}>{key === "all" ? "All" : platformName[key]}</button>)}
          </div>
          <select aria-label="Sort games" disabled={!preferencesReady} value={preferences.sort} onChange={e => updatePreferences(p => ({ ...p, sort: e.target.value as Preferences["sort"] }))}>
            <option value="nameAsc">Name, A–Z</option><option value="nameDesc">Name, Z–A</option><option value="platform">Platform</option><option value="sizeDesc">Install size</option>
          </select>
        </div>}
      </div>
      {loading && !library ? <div className="empty-state"><LoaderCircle size={25} className="animate-spin" /><h3>Loading library</h3><p>Checking installed games.</p></div>
      : games.length ? <>
        <div className="game-grid">{games.map(game => {
          const favorite = preferences.favorites.includes(game.id);
          const opener = `cover-${game.id}`;
          return <article key={game.id} className="game-card" data-favorite-game={game.id}>
            <button className="game-select" data-game-focus={opener} onClick={() => onSelect(game, opener)} aria-label={`View ${game.name}`}>
              <Artwork game={game} /><strong title={game.name}>{game.name}</strong><small>{platformName[game.platform]}</small>
            </button>
            <button className="favorite-button icon-button" onClick={() => onFavorite(game.id)} disabled={!preferencesReady} aria-label={`${favorite ? "Unfavorite" : "Favorite"} ${game.name}`} aria-pressed={favorite}><Star size={16} fill={favorite ? "currentColor" : "none"} /></button>
          </article>;
        })}</div>
        {known.length > 0 && <p className="small storage-total" title="Sum of available per-game sizes. Shared files may overlap.">Known storage {bytes(known.reduce((sum, value) => sum + value, 0))} · {known.length} of {games.length} entries</p>}
      </> : <div className="empty-state">
        {filtered ? <SearchX size={30} /> : favoritesOnly ? <Star size={30} /> : <Gamepad2 size={32} />}
        <h3>{!library ? "Desktop library unavailable" : filtered ? "No matching games" : favoritesOnly ? "No favorites yet" : "No installed games found"}</h3>
        <p>{!library ? "Open GameVault on Windows to load installed games." : filtered ? "Try a different search or platform filter." : favoritesOnly ? (consoleMode ? "Press X / Square on a game to save it here." : "Use the star on a game to save it here.") : consoleMode ? "Install a game or add a local executable in GameVault Desktop, then refresh." : "Refresh after installing games in Steam or Epic, or add a local executable."}</p>
        {library && filtered && <button className="secondary-button" onClick={() => { setQuery(""); updatePreferences(p => ({ ...p, platform: "all" })); }}>Clear filters</button>}
      </div>}
    </section>
  </section>;
}
