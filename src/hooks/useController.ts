import { useEffect, useRef, useState } from "react";
import { ControllerInput, ControllerScroll, navigate, startControllerPolling } from "../services/controller";

export function useController(enabled: boolean, onBack: () => void, onTab: (step: number) => void, onFavorite: (id: string) => void, onMenu?: () => void) {
  const [status, setStatus] = useState("Controller navigation is disabled.");
  const callbacks = useRef({ onBack, onTab, onFavorite, onMenu });
  callbacks.current = { onBack, onTab, onFavorite, onMenu };

  useEffect(() => {
    if (!enabled) { setStatus("Controller navigation is disabled."); return; }
    if (typeof navigator.getGamepads !== "function") {
      setStatus("Gamepad API unavailable in this WebView2 runtime.");
      return;
    }

    const root = document.documentElement;
    let input = new ControllerInput();
    const scroll = new ControllerScroll();
    let previousPad: string | undefined;
    let resume = false;
    let mousePosition: [number, number] | undefined;
    let reportedStatus = "";
    const report = (message: string) => {
      if (message === reportedStatus) return;
      reportedStatus = message;
      setStatus(message);
    };
    const switchToPointerOrKeyboard = () => {
      if (root.classList.contains("controller-navigation")) {
        root.classList.remove("controller-navigation");
        input.suppressHeld();
      }
    };
    const pointerMove = (event: PointerEvent) => {
      if (event.pointerType !== "mouse") return;
      const position: [number, number] = [event.clientX, event.clientY];
      if (!mousePosition || position[0] !== mousePosition[0] || position[1] !== mousePosition[1]) {
        mousePosition = position;
        switchToPointerOrKeyboard();
      }
    };
    const suspend = (lostForeground = false) => {
      resume ||= lostForeground || previousPad !== undefined;
      scroll.reset();
      switchToPointerOrKeyboard();
    };
    const polling = startControllerPolling(() => {
      if (document.hidden || !document.hasFocus()) {
        suspend();
        return document.hidden ? undefined : 300;
      }

      let pad: Gamepad | undefined;
      try {
        pad = Array.from(navigator.getGamepads()).find(
          (candidate): candidate is Gamepad => !!candidate?.connected && candidate.mapping === "standard",
        );
      } catch {
        suspend();
        report("Controller input is unavailable. Retrying while GameVault is focused.");
        return 300;
      }
      if (!pad) {
        suspend();
        report("Press a button on a connected standard controller to begin.");
        return 300;
      }

      const identity = `${pad.index}:${pad.id}`;
      if (identity !== previousPad) {
        input = new ControllerInput();
        scroll.reset();
        previousPad = identity;
      }
      const now = performance.now();
      const actions = input.read(pad, now);
      report("Standard controller connected. Mouse and keyboard are also available.");
      if (resume) {
        input.suppressHeld();
        resume = false;
        return 50;
      }
      if (actions.some(action => action !== "menu" || callbacks.current.onMenu)) root.classList.add("controller-navigation");
      for (const action of actions) {
        if (action === "up" || action === "down" || action === "left" || action === "right") {
          navigate(action, true);
        } else if (action === "select") {
          const active = document.activeElement;
          const surface = document.querySelector("dialog[open]") ?? document.querySelector(".app-shell");
          if (active instanceof HTMLElement && surface?.contains(active)
            && active.matches("button:enabled, input:enabled:not([type=file]):not([type=hidden]), select:enabled, summary, a[href]")
            && active.getClientRects().length) active.click();
          else navigate("down", true);
        } else if (action === "back") {
          callbacks.current.onBack();
        } else if (action === "favorite") {
          const game = document.activeElement?.closest<HTMLElement>("[data-favorite-game]");
          if (!document.querySelector("dialog[open]") && game?.dataset.favoriteGame) {
            callbacks.current.onFavorite(game.dataset.favoriteGame);
          }
        } else if (action === "menu") {
          if (!document.querySelector("dialog[open]")) callbacks.current.onMenu?.();
        } else if (!document.querySelector("dialog[open]")) {
          callbacks.current.onTab(action === "next" ? 1 : -1);
        }
      }
      return callbacks.current.onMenu && scroll.step(pad.axes[3] ?? 0, now) ? "frame" : 50;
    });
    const blur = () => { suspend(true); polling.wake(); };
    const visibility = () => {
      if (document.hidden) suspend(true);
      polling.wake();
    };
    window.addEventListener("focus", polling.wake);
    window.addEventListener("blur", blur);
    window.addEventListener("gamepadconnected", polling.wake);
    window.addEventListener("gamepaddisconnected", polling.wake);
    document.addEventListener("visibilitychange", visibility);
    window.addEventListener("pointermove", pointerMove, { passive: true });
    window.addEventListener("pointerdown", switchToPointerOrKeyboard, { passive: true });
    window.addEventListener("keydown", switchToPointerOrKeyboard);
    return () => {
      polling.stop();
      root.classList.remove("controller-navigation");
      window.removeEventListener("focus", polling.wake);
      window.removeEventListener("blur", blur);
      window.removeEventListener("gamepadconnected", polling.wake);
      window.removeEventListener("gamepaddisconnected", polling.wake);
      document.removeEventListener("visibilitychange", visibility);
      window.removeEventListener("pointermove", pointerMove);
      window.removeEventListener("pointerdown", switchToPointerOrKeyboard);
      window.removeEventListener("keydown", switchToPointerOrKeyboard);
    };
  }, [enabled]);

  return status;
}
