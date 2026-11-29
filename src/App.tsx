import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { isTauri } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { AlertCircle, ChartColumn, Download, Gamepad2, LayoutGrid, Minimize, Settings2, Star } from "lucide-react";
import { AddGameDialog } from "./components/AddGameDialog";
import { GameDetail } from "./components/GameDetail";
import { GameOptions } from "./components/GameOptions";
import { UpdateOffer } from "./components/UpdateOffer";
import { useAppUpdater } from "./hooks/useAppUpdater";
import { useLibrary } from "./hooks/useLibrary";
import { usePreferences } from "./hooks/usePreferences";
import { useStatistics } from "./hooks/useStatistics";
import { useStorage } from "./hooks/useStorage";
import { useController } from "./hooks/useController";
import { useCloud } from "./hooks/useCloud";
import { navigate } from "./services/controller";
import { LibraryPage } from "./pages/LibraryPage";
import { SettingsPage } from "./pages/SettingsPage";
import { StatsPage } from "./pages/StatsPage";
import { UpdatesPage } from "./pages/UpdatesPage";
import { filterAndSort, recentGames } from "./services/collection";
import { appVersion } from "./services/desktop";
import { errorMessage, libraryService, type Game } from "./services/library";
import "./App.css";

const navigation = [
  ["library", "Library", LayoutGrid],
  ["favorites", "Favorites", Star],
  ["stats", "Stats", ChartColumn],
  ["updates", "Updates", Download],
  ["settings", "Settings", Settings2],
] as const;
type Page = typeof navigation[number][0];
type LaunchNotice = { id: string; text: string; error: boolean };

export default function App() {
  const { library, loading, error, refresh } = useLibrary();
  const { preferences, ready, error: preferenceError, update, flush } = usePreferences();
  const statistics = useStatistics();
  const refreshStatistics = statistics.refresh;
  const storage = useStorage(library);
  const appUpdater = useAppUpdater(!!library && isTauri(), flush);
  const [page, setPage] = useState<Page>("library");
  const cloud = useCloud(page === "settings");
  const [fullscreen, setFullscreen] = useState(false);
  const [query, setQuery] = useState("");
  const [selectedId, setSelectedId] = useState<string>();
  const [adding, setAdding] = useState(false);
  const [launching, setLaunching] = useState<string>();
  const [removing, setRemoving] = useState(false);
  const [launchNotice, setLaunchNotice] = useState<LaunchNotice>();
  const [windowError, setWindowError] = useState("");
  const main = useRef<HTMLElement>(null);
  const search = useRef<HTMLInputElement>(null);
  const detailOpener = useRef<string>(null);
  const addOpener = useRef<HTMLElement>(null);
  const launchInFlight = useRef(false);
  const fullscreenInFlight = useRef(false);
  const selected = library?.games.find(game => game.id === selectedId);
  const libraryPage = page === "library" || page === "favorites";
  const games = useMemo(() => filterAndSort(library?.games ?? [], query, preferences, page === "favorites", library?.details, storage.sizes), [library, query, preferences, page, storage.sizes]);
  const recent = useMemo(() => recentGames(library, statistics.report, preferences.showTools), [library, statistics.report, preferences.showTools]);

  const focusContent = useCallback((selector = ".page-heading h1") => {
    requestAnimationFrame(() => {
      const target = main.current?.querySelector<HTMLElement>(selector) ?? main.current;
      target?.focus({ preventScroll: true });
      target?.scrollIntoView({ block: "nearest" });
    });
  }, []);
  const goTo = useCallback((next: Page, moveFocus = true) => {
    setSelectedId(undefined);
    setPage(next);
    main.current?.scrollTo(0, 0);
    if (next === "stats") void refreshStatistics(true);
    if (moveFocus) focusContent();
  }, [focusContent, refreshStatistics]);
  const openDetail = (game: Game, opener: string) => {
    detailOpener.current = opener;
    setSelectedId(game.id);
    main.current?.scrollTo(0, 0);
    const padNavigation = document.documentElement.classList.contains("controller-navigation");
    focusContent((fullscreen || padNavigation) && ready && !launching ? ".play-button" : "h1");
  };
  const closeDetail = useCallback(() => {
    setSelectedId(undefined);
    requestAnimationFrame(() => {
      const target = [...(main.current?.querySelectorAll<HTMLElement>("[data-game-focus]") ?? [])]
        .find(button => button.dataset.gameFocus === detailOpener.current);
      if (target) {
        target.focus();
        target.scrollIntoView({ block: "nearest" });
      } else {
        (search.current ?? main.current)?.focus();
      }
    });
  }, []);
  const openAdd = (opener: HTMLElement) => {
    addOpener.current = opener;
    setAdding(true);
  };
  const closeAdd = () => {
    setAdding(false);
    requestAnimationFrame(() => addOpener.current?.focus());
  };
  const favorite = (id: string) => update(p => ({
    ...p,
    favorites: p.favorites.includes(id) ? p.favorites.filter(value => value !== id) : [...p.favorites, id],
  }));
  const toggleFullscreen = useCallback(async () => {
    if (fullscreenInFlight.current || launchInFlight.current) return;
    fullscreenInFlight.current = true;
    try {
      if (!isTauri()) throw new Error("Fullscreen window controls require the desktop app.");
      const window = getCurrentWindow();
      const next = !(await window.isFullscreen());
      await window.setFullscreen(next);
      setFullscreen(next);
      setWindowError("");
      if (next) {
        const target = main.current?.querySelector(".hero .play-button:not(:disabled)") ? ".hero .play-button"
          : main.current?.querySelector(".game-select") ? ".game-select" : "h1";
        focusContent(target);
      }
    } catch (error) {
      setWindowError(errorMessage(error));
    } finally {
      fullscreenInFlight.current = false;
    }
  }, [focusContent]);
  const back = useCallback(() => {
    const dialog = document.querySelector<HTMLDialogElement>("dialog[open]");
    if (dialog) dialog.dispatchEvent(new Event("cancel", { cancelable: true }));
    else if (selectedId) closeDetail();
    else if (fullscreen) void toggleFullscreen();
    else goTo("library");
  }, [selectedId, closeDetail, fullscreen, toggleFullscreen, goTo]);
  const changeTab = useCallback((step: number) => {
    const current = navigation.findIndex(([key]) => key === page);
    goTo(navigation[(current + step + navigation.length) % navigation.length][0]);
  }, [page, goTo]);
  const controllerStatus = useController(preferences.controllerEnabled && ready, back, changeTab, id => {
    if (ready) favorite(id);
  });

  useEffect(() => {
    const key = (event: KeyboardEvent) => {
      const dialogOpen = !!document.querySelector("dialog[open]");
      if (event.key === "F11" && !dialogOpen) {
        event.preventDefault();
        if (!event.repeat) void toggleFullscreen();
      } else if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "k" && !dialogOpen) {
        event.preventDefault();
        if (!libraryPage || selectedId) goTo(libraryPage ? page : "library", false);
        requestAnimationFrame(() => { search.current?.focus(); search.current?.select(); });
      } else if (event.key === "Escape" && !dialogOpen) {
        event.preventDefault();
        back();
      } else if (fullscreen && ["ArrowUp", "ArrowDown", "ArrowLeft", "ArrowRight"].includes(event.key)
        && !(event.target instanceof HTMLInputElement || event.target instanceof HTMLSelectElement)) {
        event.preventDefault();
        navigate(event.key.slice(5).toLowerCase() as "up" | "down" | "left" | "right");
      }
    };
    window.addEventListener("keydown", key);
    return () => window.removeEventListener("keydown", key);
  }, [back, fullscreen, toggleFullscreen, goTo, libraryPage, page, selectedId]);

  const launch = async (game: Game) => {
    if (launchInFlight.current || fullscreenInFlight.current || removing || !ready) return;
    launchInFlight.current = true;
    setLaunching(game.id);
    setLaunchNotice(undefined);
    let closing = false;
    try {
      await flush();
      const outcome = await libraryService.launch(game.id);
      closing = outcome.willClose;
      if (outcome.leftFullscreen) setFullscreen(false);
      setLaunchNotice({ id: game.id, text: outcome.message, error: false });
      if (outcome.tracking && !closing) void refreshStatistics(true);
    } catch (error) {
      setLaunchNotice({ id: game.id, text: errorMessage(error), error: true });
      if (fullscreen && isTauri()) {
        await getCurrentWindow().isFullscreen().then(setFullscreen).catch(() => {});
      }
    } finally {
      if (!closing) {
        launchInFlight.current = false;
        setLaunching(undefined);
      }
    }
  };

  const remove = async () => {
    if (!selected || removing || launchInFlight.current) return;
    setRemoving(true);
    setLaunchNotice(undefined);
    try {
      await libraryService.remove(selected.id);
      update(p => ({ ...p, favorites: p.favorites.filter(id => id !== selected.id) }));
      detailOpener.current = null;
      closeDetail();
      await refresh();
    } catch (error) {
      setLaunchNotice({ id: selected.id, text: errorMessage(error), error: true });
    } finally {
      setRemoving(false);
    }
  };

  return <div className={`app-shell ${fullscreen ? "fullscreen" : ""}`}>
    <a className="skip-link" href="#content">Skip to content</a>
    <aside className="sidebar">
      <button className="brand" aria-label="GameVault library" onClick={() => goTo("library")}>
        <span className="brand-mark"><Gamepad2 size={19} /></span><span>GameVault</span>
      </button>
      <nav aria-label="Main navigation">
        {navigation.map(([key, label, Icon]) => <button key={key} className="nav-item" aria-current={page === key ? "page" : undefined} onClick={() => goTo(key)} title={label}><Icon size={18} /><span>{label}</span></button>)}
      </nav>
      <div className="sidebar-bottom">
        <button className="controller-button" onClick={() => void toggleFullscreen()} title={fullscreen ? "Windowed (F11)" : "Controller view (F11)"} aria-pressed={fullscreen}>
          {fullscreen ? <Minimize size={18} /> : <Gamepad2 size={18} />}
          <span>{fullscreen ? "Windowed" : "Controller view"}</span>
        </button>
        <div className="library-status"><span><i className={library ? "online" : ""} />{library ? "Local library" : "Library"}</span><span>v{appVersion}</span></div>
      </div>
    </aside>
    <div className="workspace">
      {appUpdater.showBanner && <section className="update-banner" aria-label="GameVault update">
        <UpdateOffer updater={appUpdater} onDismiss={() => {
          appUpdater.dismiss();
          main.current?.focus({ preventScroll: true });
        }} />
      </section>}
      <main id="content" ref={main} tabIndex={-1}>
        {fullscreen && <p className="controller-hints"><Gamepad2 size={18} /> Controller view <span>D-pad to move · A / Cross to select · X / Square to favorite · B / Circle to go back · F11 for windowed</span></p>}
        {(error || preferenceError || storage.error || windowError) && <div className="message error-message" role="alert">
          <AlertCircle size={18} /><span>{error || preferenceError || storage.error || windowError}</span>
          {error && <button className="text-button" onClick={() => void refresh()}>Retry scan</button>}
        </div>}
        {!!library?.warnings.length && <details className="warnings"><summary>{library.warnings.length} library {library.warnings.length === 1 ? "notice" : "notices"}</summary><ul>{library.warnings.map((warning, i) => <li key={i}>{warning}</li>)}</ul></details>}
        {libraryPage && selected ? <GameDetail key={selected.id} game={selected}
          busy={removing || !!launching || !ready} launching={launching === selected.id}
          favorite={preferences.favorites.includes(selected.id)} preferencesReady={ready}
          onFavorite={() => favorite(selected.id)} onClose={closeDetail} from={page === "favorites" ? "Favorites" : "Library"}
          onLaunch={() => void launch(selected)} onRemove={() => void remove()} onStats={() => goTo("stats")}
          info={library?.details[selected.id]} activity={statistics.report?.games.find(game => game.gameId === selected.id)}
          activityState={statistics.loading ? "Loading…" : statistics.error ? "Unavailable" : "No recorded sessions"}
          launcherAvailable={selected.platform === "steam" ? library?.steamFound : library?.epicFound}
          notice={launchNotice?.id === selected.id ? launchNotice : undefined}>
          <GameOptions game={selected} info={library?.details[selected.id]} size={storage.sizes[selected.id]} busyId={storage.busyId} measure={() => void storage.measure(selected.id)} cancel={storage.cancel} preferences={preferences} ready={ready} update={update} />
        </GameDetail> : libraryPage ? <LibraryPage library={library} games={games} recent={page === "library" ? recent : []}
          loading={loading} query={query} setQuery={setQuery} searchRef={search} preferences={preferences}
          preferencesReady={ready} updatePreferences={update} favoritesOnly={page === "favorites"}
          onSelect={openDetail} onAdd={openAdd} onFavorite={favorite} sizes={storage.sizes} onRefresh={() => { void refresh(); void statistics.refresh(); }}
          onPlay={game => void launch(game)} launching={launching} notice={launchNotice} />
        : page === "settings" ? <SettingsPage library={library} loading={loading} onRefresh={() => void refresh()} preferences={preferences} ready={ready} update={update} controllerStatus={controllerStatus} fullscreen={fullscreen} onControllerView={() => void toggleFullscreen()} cloud={cloud} />
        : page === "stats" ? <StatsPage {...statistics} />
        : <UpdatesPage library={library} refresh={refresh} updater={appUpdater} />}
      </main>
    </div>
    {adding && <AddGameDialog onClose={closeAdd} onAdded={refresh} />}
  </div>;
}
