import { invoke, isTauri } from "@tauri-apps/api/core";

import type { Game, Library, Preferences } from "./models";
export type { Game, Library, Preferences } from "./models";
export type Platform = Game["platform"];
export const defaultPreferences: Preferences = { favorites: [], platform: "all", sort: "nameAsc", launchMode: "keepOpen", telemetryEnabled: false, sampleIntervalSecs: 2, controllerEnabled: false, showTools: false, processMatches: {} };
export const platformName: Record<Platform, string> = { steam: "Steam", epic: "Epic Games", manual: "Local" };
export function call<T>(command: string, args?: Record<string, unknown> | ArrayBuffer, options?: { headers: Record<string, string> }): Promise<T> {
  if (!isTauri()) return Promise.reject(new Error("Open the desktop app with npm run tauri dev. Installed games are unavailable in a browser preview."));
  return invoke<T>(command, args, options);
}
export const libraryService = {
  load: () => call<Library>("get_library"),
  pickExecutable: () => call<string | null>("pick_executable"),
  add: (name: string, executablePath: string) => call<void>("add_manual_game", { name, executablePath }),
  remove: (id: string) => call<void>("remove_manual_game", { id }),
  launch: (id: string) => call<{ willClose: boolean; tracking: boolean; leftFullscreen: boolean; message: string }>("launch_game", { id }),
  preferences: () => call<Preferences>("get_preferences"),
  savePreferences: (preferences: Preferences, previous: Preferences) => call<void>("save_preferences", { preferences, previous }),
};
export const errorMessage = (error: unknown) => error instanceof Error ? error.message : String(error);
