import { useCallback, useEffect, useRef, useState } from "react";
import { desktopService } from "../services/desktop";
import { errorMessage } from "../services/library";
import type { StatsReport } from "../services/models";

export function useStatistics() {
  const [report, setReport] = useState<StatsReport | null>(null);
  const [error, setError] = useState("");
  const [loading, setLoading] = useState(true);
  const request = useRef(0);
  const hasActiveSessions = report?.recent.some(row => row.status === "pending" || row.status === "running") ?? false;
  const refresh = useCallback(async (background = false) => {
    const current = ++request.current;
    if (!background) setLoading(true);
    try {
      const next = await desktopService.statistics();
      if (request.current === current) {
        setReport(next);
        setError("");
      }
    } catch (error) {
      if (request.current === current) setError(errorMessage(error));
    } finally {
      if (request.current === current) setLoading(false);
    }
  }, []);
  useEffect(() => {
    void refresh();
    const onFocus = () => { void refresh(true); };
    window.addEventListener("focus", onFocus);
    return () => {
      window.removeEventListener("focus", onFocus);
      request.current++;
    };
  }, [refresh]);
  useEffect(() => {
    if (!hasActiveSessions) return;
    let stopped = false;
    let timer = window.setTimeout(check, 5000);
    async function check() {
      if (document.visibilityState === "visible") await refresh(true);
      if (!stopped) timer = window.setTimeout(check, 5000);
    }
    return () => {
      stopped = true;
      window.clearTimeout(timer);
    };
  }, [hasActiveSessions, refresh]);
  return { report, error, loading, refresh };
}
