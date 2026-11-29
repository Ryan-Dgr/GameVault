import type { StatsReport, StorageMeasurement, TelemetrySample } from "./models";
import { Channel } from "@tauri-apps/api/core";
import { call } from "./library";
import { version } from "../../package.json";
export const appVersion = version;
export type UpdaterStatus = { availableVersion: string | null; notes: string | null; message: string };
export type InstallProgress = { stage: "downloading"; downloaded: number; total: number | null } | { stage: "verifying" | "installing" };
export const desktopService = {
  statistics: () => call<StatsReport>("get_statistics"),
  samples: (id: string) => call<TelemetrySample[]>("get_session_samples", { id }),
  storage: () => call<StorageMeasurement[]>("get_storage"),
  measure: (id: string) => call<StorageMeasurement>("measure_storage", { id }),
  cancelStorage: () => call<void>("cancel_storage"),
  openUpdates: (platform: "steam" | "epic") => call<void>("open_platform_updates", { platform }),
  checkUpdate: () => call<UpdaterStatus>("check_app_update"),
  installUpdate: (version: string, onProgress: (progress: InstallProgress) => void) => {
    const progress = new Channel<InstallProgress>();
    progress.onmessage = onProgress;
    return call<void>("install_app_update", { version, progress });
  },
};
export const duration = (seconds: number) => seconds < 60 ? `${Math.round(seconds)}s` : `${Math.floor(seconds / 3600)}h ${Math.floor(seconds % 3600 / 60)}m`;
export const bytes = (value: number | null | undefined) => value == null ? "Unavailable" : value >= 1024 ** 3 ? `${(value / 1024 ** 3).toFixed(1)} GB` : `${(value / 1024 ** 2).toFixed(1)} MB`;
export const percent = (value: number | null) => value == null ? "Unavailable" : `${value.toFixed(1)}%`;
export const date = (value: number | null) => value == null ? "—" : new Date(value * 1000).toLocaleString();
export const shortDate = (value: number) => new Date(value * 1000).toLocaleDateString(undefined, { dateStyle: "medium" });
