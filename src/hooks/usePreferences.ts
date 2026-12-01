import { useCallback, useEffect, useRef, useState } from "react";
import { defaultPreferences, errorMessage, libraryService, type Preferences } from "../services/library";

export function usePreferences() {
  const [preferences, setPreferences] = useState(defaultPreferences);
  const [ready, setReady] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const current = useRef(defaultPreferences);
  const saved = useRef(defaultPreferences);
  const queue = useRef(Promise.resolve());
  const lastSaveError=useRef<string|null>(null);
  useEffect(() => {
    let active = true;
    libraryService.preferences().then(value => {
      if (active) { saved.current = value; current.current = value; setPreferences(value); setReady(true); }
    }).catch(e => { if (active) setError(errorMessage(e)); });
    return () => { active = false; };
  }, []);
  const update = useCallback((change: (old: Preferences) => Preferences) => {
    if (!ready) return;
    const next = change(current.current);
    current.current = next; setPreferences(next);
    // Keep the last successful snapshot as the base for merging changes on disk.
    queue.current = queue.current.then(() => libraryService.savePreferences(next, saved.current))
      .then(() => {saved.current=next;lastSaveError.current=null;setError(null);}).catch(e => {lastSaveError.current=errorMessage(e);setError(`Preferences were not saved: ${lastSaveError.current}`);});
  }, [ready]);
  const flush=useCallback(async()=>{await queue.current;if(lastSaveError.current)throw new Error(lastSaveError.current);},[]);
  return { preferences, ready, error, update, flush };
}
