import { Fragment, useEffect, useState } from "react";
import { CalendarDays, Clock3, Gamepad2, RefreshCw, Timer } from "lucide-react";
import type { useStatistics } from "../hooks/useStatistics";
import { bytes, date, desktopService, duration, percent, shortDate } from "../services/desktop";
import { errorMessage } from "../services/library";
import type { SessionRecord, TelemetrySample } from "../services/models";

const sessionStatus: Record<string, string> = {
  pending: "Waiting for game",
  running: "Tracking",
  completed: "Completed",
  interrupted: "Interrupted",
  handoffFailed: "Handoff failed",
  notDetected: "Game not detected",
};

export function StatsPage({ report, error, loading, refresh }: ReturnType<typeof useStatistics>) {
  const [period, setPeriod] = useState<"daily" | "weekly" | "monthly">("daily");
  const [session, setSession] = useState<string | null>(null);
  const periods = report?.[period].slice().reverse() ?? [];
  const max = Math.max(1, ...periods.map(point => point.seconds));
  return <section className="data-page">
    <header className="page-heading">
      <div><h1 tabIndex={-1}>Stats</h1><p className="small page-description">Playtime and sessions recorded on this PC.</p></div>
      <button className="secondary-button" disabled={loading} onClick={() => void refresh()}><RefreshCw size={16} className={loading ? "animate-spin" : ""} /> {loading ? "Loading…" : "Refresh statistics"}</button>
    </header>
    {error && <p role="alert" className="error-text">{error}</p>}
    {report && <>
      <dl className="summary-metrics">
        <div><dt><Clock3 size={16} /> Recorded playtime</dt><dd>{duration(report.totalSeconds)}</dd></div>
        <div><dt><CalendarDays size={16} /> Sessions</dt><dd>{report.totalSessions}</dd></div>
        <div><dt><Gamepad2 size={16} /> Games played</dt><dd>{report.games.length}</dd></div>
        <div><dt><Timer size={16} /> Average session</dt><dd>{duration(report.averageSeconds)}</dd></div>
      </dl>
      {!report.totalSessions && <div className="empty-state"><Clock3 size={26} /><h2>No recorded playtime</h2><p>Play a game with Keep GameVault open or Low RAM + Tracking selected to record a session.</p></div>}
      {periods.length > 0 && <div className="stats-grid">
        <section className="settings-section">
          <div className="collection-heading">
            <h2>Playtime</h2>
            <div className="filter-tabs" role="group" aria-label="Playtime period">
              {(["daily", "weekly", "monthly"] as const).map(key => <button key={key} aria-pressed={key === period} onClick={() => setPeriod(key)}>{key[0].toUpperCase() + key.slice(1)}</button>)}
            </div>
          </div>
          <div className="table-scroll"><ul className="playtime-chart" aria-label={`${period} recorded playtime`}>
            {periods.map(point => <li className="chart-column" key={point.period}>
              <div className="chart-track">
                <span className="chart-bar" style={{ height: `${point.seconds / max * 100}%` }} aria-hidden="true" />
                <strong>{duration(point.seconds)}</strong>
              </div>
              <span>{point.period}</span>
            </li>)}
          </ul></div>
          <p className="small">Sessions are grouped by the date and time zone where they started.</p>
        </section>
        <section className="settings-section">
          <h2>Most played</h2>
          <ul className="ranked-games">
            {report.games.map(game => <li key={game.gameId}><div><strong>{game.name}</strong><small>{game.sessions} {game.sessions === 1 ? "session" : "sessions"} · {shortDate(game.lastPlayed)}</small></div><strong>{duration(game.seconds)}</strong></li>)}
          </ul>
        </section>
      </div>}
      {report.recent.length > 0 && <section className="settings-section">
        <h2>Recent sessions and attempts</h2>
        <div className="table-scroll"><table>
          <thead><tr><th scope="col">Game</th><th scope="col">Status</th><th scope="col">Started</th><th scope="col">Duration</th><th scope="col">Avg. CPU</th><th scope="col">Peak RAM</th></tr></thead>
          <tbody>{report.recent.map(row => <Fragment key={row.id}>
            <tr>
              <td><button className="session-heading" aria-expanded={session === row.id} onClick={() => setSession(session === row.id ? null : row.id)}>{row.gameName}</button></td>
              <td>{sessionStatus[row.status] ?? row.status}</td><td>{date(row.startedAt)}</td><td>{row.startedAt ? duration(row.durationSeconds) : "—"}</td><td>{percent(row.avgCpuPercent)}</td><td>{bytes(row.peakRamBytes)}</td>
            </tr>
            {session === row.id && <tr><td colSpan={6}><SessionDetails row={row} /></td></tr>}
          </Fragment>)}</tbody>
        </table></div>
      </section>}
    </>}
  </section>;
}

function SessionDetails({ row }: { row: SessionRecord }) {
  const [samples, setSamples] = useState<TelemetrySample[]>([]);
  const [error, setError] = useState("");
  const [loading, setLoading] = useState(true);
  useEffect(() => {
    let active = true;
    desktopService.samples(row.id).then(values => { if (active) setSamples(values); })
      .catch(error => { if (active) setError(errorMessage(error)); })
      .finally(() => { if (active) setLoading(false); });
    return () => { active = false; };
  }, [row.id]);
  const latest = samples[0];
  return <div className="session-details">
    <dl className="metric-list">
      <dt>Tracking method</dt><dd>{row.trackingMethod === "exactExecutable" ? "Exact executable" : "Install directory"}</dd>
      <dt>Average GPU busiest engine</dt><dd>{percent(row.avgGpuPercent)}</dd>
      <dt>Average FPS</dt><dd>{row.avgFps?.toFixed(1) ?? "Unavailable"}</dd>
      <dt>1% low FPS</dt><dd>{row.lowFps ?? "Unavailable"}</dd>
      <dt>Frame times</dt><dd>Unavailable</dd>
      <dt>Ended normally</dt><dd>{row.endedNormally == null ? "Unknown" : row.endedNormally ? "Yes" : "No"}</dd>
    </dl>
    <p className="small">{row.limitations}</p>
    <h3>Latest recorded telemetry</h3>
    {error ? <p className="error-text" role="alert">{error}</p> : latest ? <>
      <p className="small">{date(latest.timestamp)} · {samples.length} retained samples loaded</p>
      <dl className="metric-list">
        <dt>Game CPU</dt><dd>{percent(latest.gameCpuPercent)}</dd><dt>Game RAM</dt><dd>{bytes(latest.gameRamBytes)}</dd>
        <dt>System CPU</dt><dd>{percent(latest.systemCpuPercent)}</dd><dt>System RAM in use</dt><dd>{bytes(latest.systemRamBytes)}</dd>
        <dt>Game GPU busiest engine</dt><dd>{percent(latest.gpuPercent)}</dd><dt>Game dedicated GPU memory</dt><dd>{bytes(latest.gpuMemoryBytes)}</dd>
        <dt>CPU / GPU temperatures</dt><dd>Unavailable</dd>
      </dl>
    </> : <p className="small">{loading ? "Loading telemetry…" : "No detailed telemetry samples are available."}</p>}
  </div>;
}
