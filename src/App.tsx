import { useMemo, useState } from "react";
import { AlertCircle, CheckCircle2, Gamepad2, LibraryBig, Plus, RefreshCw, Settings2, Star, X } from "lucide-react";
import { AddGameDialog } from "./components/AddGameDialog";
import { GameDetail } from "./components/GameDetail";
import { useLibrary } from "./hooks/useLibrary";
import { usePreferences } from "./hooks/usePreferences";
import { LibraryPage } from "./pages/LibraryPage";
import { SettingsPage } from "./pages/SettingsPage";
import { filterAndSort } from "./services/collection";
import { errorMessage, libraryService, platformName } from "./services/library";
import "./App.css";

export default function App() {
  const { library, loading, error, refresh } = useLibrary();
  const { preferences, ready, error: preferenceError, update } = usePreferences();
  const [page, setPage] = useState<"library" | "favorites" | "settings">("library");
  const [query, setQuery] = useState("");
  const [selectedId, setSelectedId] = useState<string>();
  const [adding, setAdding] = useState(false); const [busy, setBusy] = useState(false);
  const [notice, setNotice] = useState<{ text: string; error: boolean } | null>(null);
  const selected = library?.games.find(g => g.id === selectedId);
  const games = useMemo(() => filterAndSort(library?.games ?? [], query, preferences, page === "favorites"), [library, query, preferences, page]);
  const favorite = (id: string) => update(p => ({ ...p, favorites: p.favorites.includes(id) ? p.favorites.filter(value => value !== id) : [...p.favorites, id] }));
  const launch = async () => {
    if (!selected || busy) return; setBusy(true); setNotice(null);
    try { await libraryService.launch(selected.id); setNotice({ text: selected.platform === "manual" ? `Started ${selected.name}.` : `Launch request sent to ${platformName[selected.platform]} for ${selected.name}. Check the launcher for any prompts.`, error: false }); }
    catch (e) { setNotice({ text: errorMessage(e), error: true }); }
    finally { setBusy(false); }
  };
  const remove = async () => {
    if (!selected || busy) return; setBusy(true); setNotice(null);
    try { await libraryService.remove(selected.id); update(p => ({ ...p, favorites: p.favorites.filter(id => id !== selected.id) })); setSelectedId(undefined); await refresh(); }
    catch (e) { setNotice({ text: errorMessage(e), error: true }); }
    finally { setBusy(false); }
  };
  return <div className="app-shell">
    <aside className="sidebar"><div className="brand"><Gamepad2 size={23} /><span>GameVault</span></div><nav aria-label="Main navigation">{([ ["library", "Library", LibraryBig], ["favorites", "Favorites", Star], ["settings", "Settings", Settings2] ] as const).map(([key, label, Icon]) => <button key={key} className={`nav-item ${page === key ? "active" : ""}`} aria-current={page === key ? "page" : undefined} onClick={() => setPage(key)} title={label}><Icon size={18} /><span>{label}</span></button>)}</nav><button className="sidebar-add" onClick={() => setAdding(true)} title="Add local game"><Plus size={17} /><span>Add local game</span></button><span className="version">v0.2.0</span></aside>
    <div className="main-shell"><header className="topbar"><span>{page === "settings" ? "Settings" : "Installed games"}</span><button className="secondary-button" disabled={loading} onClick={() => void refresh()}><RefreshCw size={15} className={loading ? "animate-spin" : ""} />{loading ? "Refreshing…" : "Refresh library"}</button></header>
      <main>
        {(error || preferenceError) && <div className="message error-message" role="alert"><AlertCircle size={17} /><span>{error || preferenceError}</span>{error && <button onClick={() => void refresh()}>Retry</button>}</div>}
        {notice && <div className={`message ${notice.error ? "error-message" : "success-message"}`} role={notice.error ? "alert" : "status"}>{notice.error ? <AlertCircle size={17} /> : <CheckCircle2 size={17} />}<span>{notice.text}</span><button aria-label="Dismiss message" onClick={() => setNotice(null)}><X size={16} /></button></div>}
        {!!library?.warnings.length && <details className="warnings"><summary>{library.warnings.length} library {library.warnings.length === 1 ? "notice" : "notices"}</summary><ul>{library.warnings.map((warning, i) => <li key={i}>{warning}</li>)}</ul></details>}
        <div className="content-layout">{page !== "settings" ? <><LibraryPage library={library} games={games} loading={loading} query={query} setQuery={setQuery} preferences={preferences} preferencesReady={ready} updatePreferences={update} favoritesOnly={page === "favorites"} selectedId={selectedId} onSelect={g => { setSelectedId(g.id); setNotice(null); }} onAdd={() => setAdding(true)} onFavorite={favorite} />{selected && <GameDetail key={selected.id} game={selected} busy={busy} favorite={preferences.favorites.includes(selected.id)} preferencesReady={ready} onFavorite={() => favorite(selected.id)} onClose={() => setSelectedId(undefined)} onLaunch={() => void launch()} onRemove={() => void remove()} />}</> : <SettingsPage library={library} loading={loading} onRefresh={() => void refresh()} />}</div>
      </main>
    </div>
    {adding && <AddGameDialog onClose={() => setAdding(false)} onAdded={refresh} />}
  </div>;
}

