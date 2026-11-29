import { useCallback, useEffect, useRef, useState } from "react";
import { desktopService } from "../services/desktop";
import { errorMessage } from "../services/library";
import type { StatsReport } from "../services/models";

export function useStatistics() {
  const [report, setReport] = useState<StatsReport | null>(null);
  const [error, setError] = useState("");
  const [loading, setLoading] = useState(true);
  const request = useRef(0);
  const refresh = useCallback(async () => {
    const current = ++request.current;
    setLoading(true);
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
    return () => { request.current++; };
  }, [refresh]);
  return { report, error, loading, refresh };
}
