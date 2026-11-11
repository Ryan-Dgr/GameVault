import { useCallback, useEffect, useRef, useState } from "react";
import { defaultPreferences, errorMessage, libraryService, type Preferences } from "../services/library";

export function usePreferences() {
  const [preferences, setPreferences] = useState(defaultPreferences);
  const [ready, setReady] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const current = useRef(defaultPreferences);
  const queue = useRef(Promise.resolve());
  useEffect(() => {
    let active = true;
    libraryService.preferences().then(value => {
      if (active) { current.current = value; setPreferences(value); setReady(true); }
    }).catch(e => { if (active) setError(errorMessage(e)); });
    return () => { active = false; };
  }, []);
  const update = useCallback((change: (old: Preferences) => Preferences) => {
    if (!ready) return;
    const next = change(current.current);
    current.current = next; setPreferences(next);
    // Serialize full snapshots so fast clicks cannot overwrite a newer preference.
    queue.current = queue.current.then(() => libraryService.savePreferences(next))
      .then(() => setError(null)).catch(e => setError(`Preferences were not saved: ${errorMessage(e)}`));
  }, [ready]);
  return { preferences, ready, error, update };
}
