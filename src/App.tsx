import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { isTauri } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { AlertCircle, ChartColumn, Download, Gamepad2, LayoutGrid, Minimize, Settings2, Star } from "lucide-react";
import { AddGameDialog } from "./components/AddGameDialog";
import { ConsoleMenu } from "./components/ConsoleMenu";
import { GameDetail } from "./components/GameDetail";
import { GameOptions } from "./components/GameOptions";
import type { LaunchNotice } from "./components/LaunchFeedback";
import { UpdateOffer } from "./components/UpdateOffer";
import { useAppUpdater } from "./hooks/useAppUpdater";
import { useLibrary } from "./hooks/useLibrary";
import { usePreferences } from "./hooks/usePreferences";
import { useStatistics } from "./hooks/useStatistics";
import { useStorage } from "./hooks/useStorage";
import { useController } from "./hooks/useController";
import { useConsoleMode } from "./hooks/useConsoleMode";
import { useCloud } from "./hooks/useCloud";
import { navigate, restoreConsoleFocus } from "./services/controller";
import { LibraryPage } from "./pages/LibraryPage";
import { SettingsPage } from "./pages/SettingsPage";
import { StatsPage } from "./pages/StatsPage";
import { UpdatesPage } from "./pages/UpdatesPage";
import { filterAndSort, recentGames } from "./services/collection";
import { appVersion } from "./services/desktop";
import { errorMessage, libraryService, type Game } from "./services/library";
import type { ConsoleState } from "./services/models";
import "./App.css";

const navigation = [
  ["library", "Library", LayoutGrid],
  ["favorites", "Favorites", Star],
  ["stats", "Stats", ChartColumn],
  ["updates", "Updates", Download],
  ["settings", "Settings", Settings2],
] as const;
type Page = typeof navigation[number][0];
const consoleNavigation = navigation.slice(0, 2);

export default function App() {
  const { status: consoleStatus, error: consoleError } = useConsoleMode();
  const consoleMode = consoleStatus?.enabled === true;
  const pages = consoleMode ? consoleNavigation : navigation;
  const [consoleMenu, setConsoleMenu] = useState(false);
  const previousConsole = useRef<ConsoleState>(undefined);
  const consoleMenuButton = useRef<HTMLButtonElement>(null);
  const { library, loading, error, refresh } = useLibrary();
  const { preferences, ready, error: preferenceError, update, flush } = usePreferences();
  const statistics = useStatistics();
  const refreshStatistics = statistics.refresh;
  const storage = useStorage(library);
  const appUpdater = useAppUpdater(!!library && isTauri() && consoleStatus?.enabled === false, flush);
  const [page, setPage] = useState<Page>("library");
  const cloud = useCloud(page === "settings");
  const [fullscreen, setFullscreen] = useState(false);
  const [query, setQuery] = useState("");
  const [selectedId, setSelectedId] = useState<string>();
  const [adding, setAdding] = useState(false);
  const [launching, setLaunching] = useState<string>();
  const [removing, setRemoving] = useState(false);
  const [launchNotice, setLaunchNotice] = useState<LaunchNotice & { id: string }>();
  const [windowError, setWindowError] = useState("");
  const main = useRef<HTMLElement>(null);
  const search = useRef<HTMLInputElement>(null);
  const detailOpener = useRef<string>(null);
  const addOpener = useRef<HTMLElement>(null);
  const launchInFlight = useRef(false);
  const fullscreenInFlight = useRef(false);
  const selected = library?.games.find(game => game.id === selectedId);
  const libraryPage = page === "library" || page === "favorites";
  const libraryReady = !!library;
  const games = useMemo(() => filterAndSort(library?.games ?? [], consoleMode ? "" : query, consoleMode ? { ...preferences, platform: "all" } : preferences, page === "favorites", library?.details, storage.sizes), [library, query, preferences, page, storage.sizes, consoleMode]);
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
  const focusConsoleGame = useCallback((gameId?: string) => {
    requestAnimationFrame(() => restoreConsoleFocus(main.current, consoleMenuButton.current, gameId));
  }, []);
  const returnToConsoleLibrary = () => {
    setConsoleMenu(false);
    goTo("library", false);
    focusConsoleGame(consoleStatus?.gameId ?? undefined);
  };
  const dismissConsoleMenu = () => {
    setConsoleMenu(false);
    requestAnimationFrame(() => {
      if (!document.querySelector("dialog[open]")) consoleMenuButton.current?.focus();
    });
  };

  useEffect(() => {
    if (!consoleMode || !libraryReady) return;
    focusConsoleGame();
  }, [consoleMode, libraryReady, focusConsoleGame]);
  useEffect(() => {
    const previous = previousConsole.current;
    previousConsole.current = consoleStatus;
    if (!consoleStatus?.enabled) return;
    setFullscreen(true);
    if (consoleStatus.gameId && consoleStatus.menuRequest !== (previous?.menuRequest ?? 0)) {
      setConsoleMenu(true);
    }
    if (previous?.gameId && !consoleStatus.gameId) {
      setConsoleMenu(false);
      setLaunchNotice(undefined);
      focusConsoleGame(previous.gameId);
    }
  }, [consoleStatus, focusConsoleGame]);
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
    if (consoleMode || fullscreenInFlight.current || launchInFlight.current) return;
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
  }, [consoleMode, focusContent]);
  const back = useCallback(() => {
    const dialog = document.querySelector<HTMLDialogElement>("dialog[open]");
    if (dialog) dialog.dispatchEvent(new Event("cancel", { cancelable: true }));
    else if (selectedId) closeDetail();
    else if (consoleMode && page === "favorites") {
      goTo("library", false);
      focusConsoleGame();
    }
    else if (consoleMode) setConsoleMenu(true);
    else if (fullscreen) void toggleFullscreen();
    else goTo("library");
  }, [selectedId, closeDetail, consoleMode, page, focusConsoleGame, fullscreen, toggleFullscreen, goTo]);
  const changeTab = useCallback((step: number) => {
    const current = pages.findIndex(([key]) => key === page);
    goTo(pages[(current + step + pages.length) % pages.length][0], !consoleMode);
    if (consoleMode) focusConsoleGame();
  }, [page, pages, consoleMode, goTo, focusConsoleGame]);
  const controllerStatus = useController(consoleMode || (preferences.controllerEnabled && ready), back, changeTab, id => {
    if (ready) favorite(id);
  }, consoleMode ? () => setConsoleMenu(true) : undefined);

  useEffect(() => {
    const key = (event: KeyboardEvent) => {
      const dialogOpen = !!document.querySelector("dialog[open]");
      if (event.key === "F11" && !dialogOpen) {
        event.preventDefault();
        if (!event.repeat) void toggleFullscreen();
      } else if (!consoleMode && (event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "k" && !dialogOpen) {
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
  }, [back, consoleMode, fullscreen, toggleFullscreen, goTo, libraryPage, page, selectedId]);

  const launch = async (game: Game, useShortcut = false) => {
    if (consoleStatus?.gameId || launchInFlight.current || fullscreenInFlight.current || removing || !ready) return;
    launchInFlight.current = true;
    setLaunching(game.id);
    setLaunchNotice(undefined);
    let closing = false;
    try {
      await flush();
      const response = await libraryService.launch(game.id, useShortcut);
      if (response.status === "shortcutRequired") {
        setLaunchNotice({
          id: game.id, error: true, offerShortcut: true,
          text: "Windows requires administrator approval. Choose a trusted shortcut for this app to continue to the Windows consent prompt.",
        });
        return;
      }
      if (response.status === "cancelled") {
        setLaunchNotice({ id: game.id, text: "Launch canceled.", error: false, offerShortcut: true });
        return;
      }
      const { outcome } = response;
      closing = outcome.willClose;
      if (outcome.leftFullscreen) setFullscreen(false);
      if (!consoleMode) setLaunchNotice({ id: game.id, text: outcome.message, error: false });
      if (outcome.tracking && !closing) void refreshStatistics(true);
    } catch (error) {
      setLaunchNotice({ id: game.id, text: errorMessage(error), error: true, offerShortcut: useShortcut });
      if (!consoleMode && fullscreen && isTauri()) {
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

  return <div className={`app-shell ${fullscreen ? "fullscreen" : ""} ${consoleMode ? "console-mode" : ""}`}>
    <a className="skip-link" href="#content">Skip to content</a>
    <aside className="sidebar">
      <button className="brand" aria-label="GameVault library" onClick={() => goTo("library")}>
        <span className="brand-mark"><Gamepad2 size={19} /></span><span>GameVault</span>
      </button>
      <nav aria-label="Main navigation">
        {pages.map(([key, label, Icon]) => <button key={key} className="nav-item" aria-current={page === key ? "page" : undefined} onClick={() => goTo(key)} title={label}><Icon size={18} /><span>{label}</span></button>)}
      </nav>
      <div className="sidebar-bottom">
        {consoleMode ? <button ref={consoleMenuButton} className="controller-button" onClick={() => setConsoleMenu(true)} aria-label="Console menu" aria-haspopup="dialog">
          <Gamepad2 size={18} /><span>Console menu</span>
        </button> : <button className="controller-button" onClick={() => void toggleFullscreen()} title={fullscreen ? "Windowed (F11)" : "Controller view (F11)"} aria-pressed={fullscreen}>
          {fullscreen ? <Minimize size={18} /> : <Gamepad2 size={18} />}
          <span>{fullscreen ? "Windowed" : "Controller view"}</span>
        </button>}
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
        {fullscreen && <p className="controller-hints"><Gamepad2 size={18} /> {consoleMode ? "Console Mode" : "Controller view"} <span>D-pad to move · A / Cross to select · X / Square to favorite · B / Circle to go back · {consoleMode ? "Right stick to scroll · Y / Triangle for menu · Hold both sticks to return from a game" : "F11 for windowed"}</span></p>}
        {consoleMode && (consoleStatus.notice || consoleStatus.gameId) && <p className="message" role="status">
          {consoleStatus.notice ?? (consoleStatus.running ? `${consoleStatus.gameName} is running. Open Console menu to resume or switch.` : `Waiting for ${consoleStatus.gameName} to open…`)}
        </p>}
        {(error || preferenceError || storage.error || windowError || consoleError) && <div className="message error-message" role="alert">
          <AlertCircle size={18} /><span>{error || preferenceError || storage.error || windowError || consoleError}</span>
          {error && <button className="text-button" onClick={() => void refresh()}>Retry scan</button>}
        </div>}
        {!!library?.warnings.length && <details className="warnings"><summary>{library.warnings.length} library {library.warnings.length === 1 ? "notice" : "notices"}</summary><ul>{library.warnings.map((warning, i) => <li key={i}>{warning}</li>)}</ul></details>}
        {libraryPage && selected ? <GameDetail key={selected.id} game={selected}
          busy={removing || !!launching || !!consoleStatus?.gameId || !ready} launching={launching === selected.id} consoleMode={consoleMode}
          favorite={preferences.favorites.includes(selected.id)} preferencesReady={ready}
          onFavorite={() => favorite(selected.id)} onClose={closeDetail} from={page === "favorites" ? "Favorites" : "Library"}
          onLaunch={useShortcut => void launch(selected, useShortcut)} onRemove={() => void remove()} onStats={() => goTo("stats")}
          info={library?.details[selected.id]} activity={statistics.report?.games.find(game => game.gameId === selected.id)}
          activityState={statistics.loading ? "Loading…" : statistics.error ? "Unavailable" : "No recorded sessions"}
          launcherAvailable={selected.platform === "steam" ? library?.steamFound : library?.epicFound}
          notice={launchNotice?.id === selected.id ? launchNotice : undefined}>
          {!consoleMode && <GameOptions game={selected} info={library?.details[selected.id]} size={storage.sizes[selected.id]} busyId={storage.busyId} measure={() => void storage.measure(selected.id)} cancel={storage.cancel} preferences={preferences} ready={ready} update={update} />}
        </GameDetail> : libraryPage ? <LibraryPage library={library} games={games} recent={page === "library" ? recent : []}
          loading={loading} query={query} setQuery={setQuery} searchRef={search} preferences={preferences}
          preferencesReady={ready} updatePreferences={update} favoritesOnly={page === "favorites"}
          onSelect={openDetail} onAdd={openAdd} onFavorite={favorite} sizes={storage.sizes} onRefresh={() => { void refresh(); void statistics.refresh(); }}
          onPlay={(game, useShortcut) => void launch(game, useShortcut)} launching={launching} notice={launchNotice} consoleMode={consoleMode} launchBlocked={!!consoleStatus?.gameId} />
        : page === "settings" ? <SettingsPage library={library} loading={loading} onRefresh={() => void refresh()} preferences={preferences} ready={ready} update={update} controllerStatus={controllerStatus} fullscreen={fullscreen} onControllerView={() => void toggleFullscreen()} cloud={cloud} />
        : page === "stats" ? <StatsPage {...statistics} />
        : <UpdatesPage library={library} refresh={refresh} updater={appUpdater} />}
      </main>
    </div>
    {adding && <AddGameDialog onClose={closeAdd} onAdded={refresh} />}
    {consoleMode && consoleMenu && <ConsoleMenu status={consoleStatus} onDismiss={dismissConsoleMenu}
      onLibrary={returnToConsoleLibrary} onSwitch={() => goTo("library", false)} flush={flush} />}
  </div>;
}
