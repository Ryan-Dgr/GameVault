export type ControllerAction = "up" | "down" | "left" | "right" | "select" | "back" | "previous" | "next";
export type PadSnapshot = { buttons: readonly { pressed: boolean }[]; axes: readonly number[] };
export class ControllerInput {
  private held = new Map<ControllerAction, number>();
  read(pad: PadSnapshot, time: number): ControllerAction[] {
    const pressed = (index: number) => pad.buttons[index]?.pressed ?? false;
    const states: Record<ControllerAction, boolean> = {
      up: pressed(12) || (pad.axes[1] ?? 0) < -0.55, down: pressed(13) || (pad.axes[1] ?? 0) > 0.55,
      left: pressed(14) || (pad.axes[0] ?? 0) < -0.55, right: pressed(15) || (pad.axes[0] ?? 0) > 0.55,
      select: pressed(0), back: pressed(1), previous: pressed(4), next: pressed(5),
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

export function navigate(direction: "up" | "down" | "left" | "right") {
  const surface = document.querySelector("dialog[open]") ?? document.querySelector(".app-shell");
  if (!surface) return;
  const candidates = [...surface.querySelectorAll<HTMLElement>("button:not(:disabled), input:not(:disabled):not([type=file]), select:not(:disabled)")].filter(item => {
    const rect = item.getBoundingClientRect(); return rect.width > 2 && rect.height > 2;
  });
  const current = document.activeElement as HTMLElement | null;
  if (!current || !candidates.includes(current)) { (surface.querySelector<HTMLElement>(".game-select") ?? candidates[0])?.focus(); return; }
  const start = current.getBoundingClientRect(); const x = start.x + start.width / 2; const y = start.y + start.height / 2;
  const scored = candidates.filter(item => item !== current).map(item => {
    const rect = item.getBoundingClientRect(); const dx = rect.x + rect.width / 2 - x; const dy = rect.y + rect.height / 2 - y;
    const along = direction === "right" ? dx : direction === "left" ? -dx : direction === "down" ? dy : -dy;
    const across = direction === "left" || direction === "right" ? Math.abs(dy) : Math.abs(dx);
    return { item, score: along > 5 ? along + across * 3 : Infinity };
  }).sort((a, b) => a.score - b.score);
  const target = scored.find(value => Number.isFinite(value.score))?.item;
  target?.focus(); target?.scrollIntoView({ block: "nearest", inline: "nearest" });
}
