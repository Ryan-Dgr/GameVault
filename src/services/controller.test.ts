import { expect, it, vi } from "vitest";
import { ControllerInput, navigate, restoreConsoleFocus, startControllerPolling } from "./controller";
const pad = (indices: number[] = [], axes = [0, 0]) => ({ buttons: Array.from({ length: 16 }, (_, i) => ({ pressed: indices.includes(i) })), axes });
it("maps Square or X to a separate, edge-triggered favorite action", () => {
  const input = new ControllerInput();
  expect(input.read(pad([2]), 0)).toEqual(["favorite"]);
  expect(input.read(pad([2]), 1000)).toEqual([]);
  input.read(pad(), 1010);
  expect(input.read(pad([0]), 1020)).toEqual(["select"]);
});
it("moves up from the far side of the grid through Recent to the Continue playing panel", () => {
  const heroPanel = { scrollIntoView: vi.fn() };
  let active: object;
  const control = (region: string, x: number, y: number, selector = "", width = 100, height = 40) => {
    const item = {
      getBoundingClientRect: () => ({ x, y, width, height }),
      closest: (query: string) => query === region ? (query === ".library-hero" ? heroPanel : item) : null,
      matches: (query: string) => query === selector,
      focus: () => { active = item; },
      scrollIntoView: vi.fn(),
    };
    return item;
  };
  const play = control(".library-hero", 20, -270, ".library-hero .play-button");
  const recent = control(".recent-grid", 20, -95);
  const card = control(".game-grid", 1150, 100, ".game-select", 240, 300);
  const star = control(".game-grid", 1340, 100, ".game-card .favorite-button");
  const nearbyFilter = control(".filters", 1220, 30);
  const app = { querySelectorAll: () => [play, recent, card, star, nearbyFilter] };
  active = card;
  vi.stubGlobal("document", {
    get activeElement() { return active; },
    querySelector: (query: string) => query === ".app-shell" ? app : null,
  });
  try {
    navigate("up", true);
    expect(active).toBe(recent);
    navigate("up", true);
    expect(active).toBe(play);
    expect(heroPanel.scrollIntoView).toHaveBeenCalledOnce();
  } finally {
    vi.unstubAllGlobals();
  }
});
it("select is edge triggered and cannot repeatedly launch while held", () => {
  const input = new ControllerInput(); expect(input.read(pad([0]), 0)).toEqual(["select"]);
  expect(input.read(pad([0]), 1000)).toEqual([]); input.read(pad(), 1100);
  expect(input.read(pad([0]), 1200)).toEqual(["select"]);
});
it("opens the Console menu on a single Y press and releases before reopening", () => {
  const input = new ControllerInput();
  expect(input.read(pad([3]), 0)).toEqual(["menu"]);
  expect(input.read(pad([3]), 800)).toEqual([]);
  expect(input.read(pad(), 850)).toEqual([]);
  expect(input.read(pad([3]), 900)).toEqual(["menu"]);
});
it("keeps controller navigation inside the open confirmation dialog", () => {
  let active: object;
  const button = (y: number) => ({
    getBoundingClientRect: () => ({ x: 0, y, width: 100, height: 40 }),
    closest: () => null,
    matches: () => false,
    focus() { active = this; },
    scrollIntoView: vi.fn(),
  });
  const libraryGame = button(100);
  const cancel = button(50);
  const confirm = button(150);
  active = cancel;
  vi.stubGlobal("document", {
    get activeElement() { return active; },
    querySelector: (selector: string) => ({
      querySelectorAll: () => selector === "dialog[open]" ? [cancel, confirm] : [libraryGame],
    }),
  });
  try {
    navigate("down", true);
    expect(active).toBe(confirm);
    navigate("up", true);
    expect(active).toBe(cancel);
  } finally {
    vi.unstubAllGlobals();
  }
});
it("restores focus to the game after fullscreen returns, with a fallback for an empty library", () => {
  const button = (gameFocus = "") => ({
    dataset: { gameFocus }, focus: vi.fn(), scrollIntoView: vi.fn(),
  });
  const otherGame = button("cover-steam:1");
  const exitedGame = button("cover-epic:2");
  const menu = button();
  const content = {
    querySelector: () => null,
    querySelectorAll: () => [otherGame, exitedGame],
  } as unknown as HTMLElement;
  const menuButton = menu as unknown as HTMLButtonElement;
  restoreConsoleFocus(content, menuButton, "epic:2");
  expect(exitedGame.focus).toHaveBeenCalledOnce();
  expect(exitedGame.scrollIntoView).toHaveBeenCalledWith({ block: "nearest" });
  expect(otherGame.focus).not.toHaveBeenCalled();
  restoreConsoleFocus(null, menuButton, "epic:2");
  expect(menu.focus).toHaveBeenCalledOnce();
});
it("D-pad repeats only after the initial delay and interval", () => {
  const input = new ControllerInput(); expect(input.read(pad([15]), 0)).toEqual(["right"]);
  expect(input.read(pad([15]), 350)).toEqual([]); expect(input.read(pad([15]), 400)).toEqual(["right"]);
  expect(input.read(pad([15]), 500)).toEqual([]); expect(input.read(pad([15]), 540)).toEqual(["right"]);
});
it("ignores stick drift and handles back/shoulder edges", () => {
  const input = new ControllerInput(); expect(input.read(pad([], [0.3, -0.2]), 0)).toEqual([]);
  expect(input.read(pad([1, 5], [-0.8, 0]), 10)).toEqual(["left", "back", "next"]);
  expect(input.read(pad([1, 5], [-0.8, 0]), 20)).toEqual([]);
});
it("suppresses held controls after switching to the mouse until they are released", () => {
  const input = new ControllerInput();
  expect(input.read(pad([13, 0]), 0)).toEqual(["down", "select"]);
  input.suppressHeld();
  expect(input.read(pad([13, 0]), 500)).toEqual([]);
  expect(input.read(pad([13, 0, 5]), 600)).toEqual(["next"]);
  input.read(pad(), 650);
  expect(input.read(pad([13, 0]), 700)).toEqual(["down", "select"]);
});
it("retries discovery and keeps only one timer across repeated wakeups", () => {
  vi.useFakeTimers();
  let next: number | undefined = 300;
  const poll = vi.fn(() => next);
  const session = startControllerPolling(poll);
  try {
    vi.advanceTimersByTime(0);
    expect(poll).toHaveBeenCalledTimes(1);
    next = 50;
    vi.advanceTimersByTime(300);
    expect(poll).toHaveBeenCalledTimes(2);
    for (let i = 0; i < 4; i++) session.wake();
    expect(vi.getTimerCount()).toBe(1);
    next = undefined;
    vi.advanceTimersByTime(0);
    expect(vi.getTimerCount()).toBe(0);
    session.wake();
    vi.advanceTimersByTime(0);
    expect(poll).toHaveBeenCalledTimes(4);
    session.stop();
    session.wake();
    expect(vi.getTimerCount()).toBe(0);
  } finally {
    session.stop();
    vi.useRealTimers();
  }
});
