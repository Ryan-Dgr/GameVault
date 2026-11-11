import { useCallback, useEffect, useRef, useState } from "react";
import { libraryService, errorMessage, type Library } from "../services/library";

export function useLibrary() {
  const [library, setLibrary] = useState<Library | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const request = useRef(0);
  const refresh = useCallback(async () => {
    const current = ++request.current;
    setLoading(true); setError(null);
    try { const data = await libraryService.load(); if (current === request.current) setLibrary(data); }
    catch (e) { if (current === request.current) setError(errorMessage(e)); }
    finally { if (current === request.current) setLoading(false); }
  }, []);
  useEffect(() => { void refresh(); return () => { request.current++; }; }, [refresh]);
  return { library, loading, error, refresh };
}
