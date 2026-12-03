import { useEffect, useState } from "react";
import { isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { call, errorMessage } from "../services/library";
import type { ConsoleGameAction, ConsoleState } from "../services/models";

export const consoleService = {
  action: (action: ConsoleGameAction, launchId: number, confirmed = false) =>
    call<void>("console_game_action", { action, launchId, confirmed }),
  shutdown: () => call<void>("console_shutdown", { confirmed: true }),
  exit: (confirmed: boolean) => call<void>("console_exit", { confirmed }),
};

export function useConsoleMode() {
  const [status, setStatus] = useState<ConsoleState>();
  const [error, setError] = useState("");
  useEffect(() => {
    if (!isTauri()) return;
    let disposed = false;
    let unlisten: (() => void) | undefined;
    const update = (next: ConsoleState) => {
      if (!disposed) setStatus(current => !current || next.revision > current.revision ? next : current);
    };
    void (async () => {
      try {
        const stop = await listen<ConsoleState>("console-state", event => update(event.payload));
        if (disposed) { stop(); return; }
        unlisten = stop;
        update(await call<ConsoleState>("console_state"));
      } catch (reason) {
        if (!disposed) setError(errorMessage(reason));
      }
    })();
    return () => { disposed = true; unlisten?.(); };
  }, []);
  return { status, error };
}
