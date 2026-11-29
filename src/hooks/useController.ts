import { useEffect, useRef, useState } from "react";
import { ControllerInput, navigate } from "../services/controller";

export function useController(enabled: boolean, fullscreen: boolean, onBack: () => void, onTab: (step: number) => void) {
  const [status, setStatus] = useState("Controller navigation is disabled.");
  const callbacks=useRef({onBack,onTab}); callbacks.current={onBack,onTab};
  useEffect(() => {
    if (!enabled) { setStatus("Controller navigation is disabled."); return; }
    if (typeof navigator.getGamepads !== "function") { setStatus("Gamepad API unavailable in this WebView2 runtime. Use keyboard/mouse."); return; }
    if (!fullscreen) { setStatus("Enter fullscreen and press a controller button to start navigation."); return; }
    let timer: ReturnType<typeof setTimeout> | undefined; let input = new ControllerInput(); let running = false; let ended = false;
    const tick = () => {
      if (ended || document.hidden || !document.hasFocus()) { running = false; return; }
      let pad: Gamepad | undefined;
      try { pad = [...navigator.getGamepads()].find((value): value is Gamepad => !!value && value.connected && value.mapping === "standard"); }
      catch { setStatus("Gamepad API blocked or unavailable. Use keyboard/mouse."); running = false; return; }
      if (!pad) { setStatus("No standard controller detected. Press a controller button; keyboard/mouse remain available."); running = false; return; }
      setStatus("Standard controller connected. Navigation is active in fullscreen.");
      for (const action of input.read(pad, performance.now())) {
        document.documentElement.classList.add("controller-navigation");
        if (["up", "down", "left", "right"].includes(action)) navigate(action as "up" | "down" | "left" | "right");
        else if (action === "select") { if (document.activeElement instanceof HTMLElement && document.activeElement.matches("button,input,select")) document.activeElement.click(); else navigate("down"); }
        else if (action === "back") callbacks.current.onBack();
        else if (!document.querySelector("dialog[open]")) callbacks.current.onTab(action === "next" ? 1 : -1);
      }
      timer = setTimeout(tick, 50);
    };
    const start = () => { if (!running && !document.hidden && document.hasFocus()) { input = new ControllerInput(); running = true; tick(); } };
    const stop = () => { if (timer) clearTimeout(timer); running = false; };
    const pointer = () => document.documentElement.classList.remove("controller-navigation");
    const visibility = () => { if (document.hidden) stop(); else start(); };
    window.addEventListener("gamepadconnected", start); window.addEventListener("gamepaddisconnected", start); window.addEventListener("focus", start); window.addEventListener("blur", stop); window.addEventListener("pointerdown", pointer); document.addEventListener("visibilitychange", visibility); start();
    return () => { ended = true; stop(); document.documentElement.classList.remove("controller-navigation"); window.removeEventListener("gamepadconnected", start); window.removeEventListener("gamepaddisconnected", start); window.removeEventListener("focus", start); window.removeEventListener("blur", stop); window.removeEventListener("pointerdown", pointer); document.removeEventListener("visibilitychange", visibility); };
  }, [enabled, fullscreen]);
  return status;
}
