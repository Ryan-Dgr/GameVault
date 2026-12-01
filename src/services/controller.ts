export type ControllerAction = "up" | "down" | "left" | "right" | "select" | "back" | "favorite" | "previous" | "next" | "menu";
export type PadSnapshot = { buttons: readonly { pressed: boolean }[]; axes: readonly number[] };
export class ControllerInput {
  private held = new Map<ControllerAction, number>();
  suppressHeld() {
    for (const action of this.held.keys()) this.held.set(action, Infinity);
  }
  read(pad: PadSnapshot, time: number): ControllerAction[] {
    const pressed = (index: number) => pad.buttons[index]?.pressed ?? false;
    const states: Record<ControllerAction, boolean> = {
      up: pressed(12) || (pad.axes[1] ?? 0) < -0.55, down: pressed(13) || (pad.axes[1] ?? 0) > 0.55,
      left: pressed(14) || (pad.axes[0] ?? 0) < -0.55, right: pressed(15) || (pad.axes[0] ?? 0) > 0.55,
      select: pressed(0), back: pressed(1), favorite: pressed(2), previous: pressed(4), next: pressed(5), menu: pressed(3),
    };
    const actions: ControllerAction[] = [];
    for (const action of Object.keys(states) as ControllerAction[]) {
      if (!states[action]) { this.held.delete(action); continue; }
      const next = this.held.get(action);
      const repeat = ["up", "down", "left", "right"].includes(action);
      if (next === undefined) { actions.push(action); this.held.set(action, repeat ? time + 400 : Infinity); }
      else if (repeat && time >= next) { actions.push(action); this.held.set(action, time + 140); }
    }
    return actions;
  }
}

export function startControllerPolling(poll: () => number | undefined) {
  let timer: ReturnType<typeof setTimeout> | undefined;
  let stopped = false;
  const tick = () => {
    timer = undefined;
    const delay = poll();
    if (!stopped && timer === undefined && delay !== undefined) timer = setTimeout(tick, delay);
  };
  const wake = () => {
    if (stopped) return;
    clearTimeout(timer);
    timer = setTimeout(tick, 0);
  };
  wake();
  return { wake, stop() { stopped = true; clearTimeout(timer); } };
}

export function restoreConsoleFocus(content: HTMLElement | null, menu: HTMLButtonElement | null, gameId?: string) {
  const games = [...(content?.querySelectorAll<HTMLButtonElement>(".game-select") ?? [])];
  const target = content?.querySelector<HTMLButtonElement>(".detail-hero .play-button:enabled")
    ?? games.find(game => game.dataset.gameFocus === `cover-${gameId}`)
    ?? games[0] ?? menu;
  target?.focus({ preventScroll: true });
  target?.scrollIntoView({ block: "nearest" });
}

export function navigate(direction: "up" | "down" | "left" | "right", controller = false) {
  const surface = document.querySelector("dialog[open]") ?? document.querySelector(".app-shell");
  if (!surface) return;
  const candidates = [...surface.querySelectorAll<HTMLElement>("button:not(:disabled), input:not(:disabled):not([type=file]):not([type=hidden]), select:not(:disabled), a[href], summary")]
    .map(item => ({ item, rect: item.getBoundingClientRect() }))
    .filter(({ item, rect }) => rect.width > 2 && rect.height > 2
      && (!controller || !item.matches(".game-card .favorite-button")));
  const current = document.activeElement as HTMLElement | null;
  const focused = candidates.find(({ item }) => item === current);
  if (!focused) {
    const target = candidates.find(({ item }) => item.matches(".game-select")) ?? candidates[0];
    target?.item.focus({ preventScroll: true });
    target?.item.scrollIntoView({ block: "nearest", inline: "nearest" });
    return;
  }
  const { rect: start } = focused;
  const x = start.x + start.width / 2; const y = start.y + start.height / 2;
  const zones = [".library-hero", ".recent-grid", ".game-grid"];
  const zone = zones.findIndex(selector => focused.item.closest(selector));
  const score = ({ rect }: typeof focused) => {
    const dx = rect.x + rect.width / 2 - x; const dy = rect.y + rect.height / 2 - y;
    const along = direction === "right" ? dx : direction === "left" ? -dx : direction === "down" ? dy : -dy;
    const across = direction === "left" || direction === "right" ? Math.abs(dy) : Math.abs(dx);
    return along > 5 ? along + across * 3 : Infinity;
  };
  const ranked = candidates.filter(candidate => candidate !== focused).map(candidate => ({
    ...candidate, score: score(candidate),
  })).filter(candidate => Number.isFinite(candidate.score)).sort((a, b) => a.score - b.score);
  let target: HTMLElement | undefined = ranked[0]?.item;
  if (zone >= 0 && (direction === "up" || direction === "down")) {
    const step = direction === "up" ? -1 : 1;
    target = ranked.find(candidate => candidate.item.closest(zones[zone]))?.item;
    for (let next = zone + step; !target && next >= 0 && next < zones.length; next += step) {
      const adjacent = ranked.filter(candidate => candidate.item.closest(zones[next]));
      target = (adjacent.find(candidate => candidate.item.matches(".library-hero .play-button")) ?? adjacent[0])?.item;
    }
    target ??= ranked[0]?.item;
  }
  target?.focus({ preventScroll: true });
  (target?.closest(".library-hero") ?? target)?.scrollIntoView({ block: "nearest", inline: "nearest" });
}
