// Generated from Rust models.rs. Run cargo test export_frontend_types -- --ignored.
export type Game = { "platform": "steam", id: string, name: string, app_id: number, install_path: string, } | { "platform": "epic", id: string, name: string, app_name: string, catalog_namespace: string | null, catalog_item_id: string | null, install_path: string, version: string | null, } | { "platform": "manual", id: string, name: string, executable_path: string, };
export type Library = { games: Array<Game>, steamFound: boolean, epicFound: boolean, epicManifestPath: string | null, libraryPaths: Array<string>, warnings: Array<string>, dataPath: string, details: { [key in string]?: GameInfo }, scanDurationMs: number, };
export type PlatformFilter = "all" | "steam" | "epic" | "manual";
export type SortOrder = "nameAsc" | "nameDesc" | "platform" | "sizeDesc";
export type Preferences = { favorites: Array<string>, platform: PlatformFilter, sort: SortOrder, launchMode: LaunchMode, telemetryEnabled: boolean, sampleIntervalSecs: number, controllerEnabled: boolean, showTools: boolean, processMatches: { [key in string]?: string }, };
export type LaunchMode = "keepOpen" | "strict" | "tracking";
export type GameInfo = { version: string | null, versionSource: string, observedAt: number | null, reportedBytes: number | null, isTool: boolean, };
export type StorageMeasurement = { gameId: string, root: string, bytes: number, measuredAt: number, skipped: number, partial: boolean, stale: boolean, };
export type SessionRecord = { id: string, deviceId: string, tzOffsetMinutes: number, updatedAt: number | null, syncedAt: number | null, gameId: string, gameName: string, platform: string, status: string, startedAt: number | null, endedAt: number | null, durationSeconds: number, trackingMethod: string, limitations: string, endedNormally: boolean | null, avgCpuPercent: number | null, peakRamBytes: number | null, avgGpuPercent: number | null, avgFps: number | null, lowFps: number | null, };
export type GameStats = { gameId: string, name: string, seconds: number, sessions: number, lastPlayed: number, };
export type PeriodStats = { period: string, seconds: number, };
export type StatsReport = { totalSeconds: number, totalSessions: number, averageSeconds: number, games: Array<GameStats>, daily: Array<PeriodStats>, weekly: Array<PeriodStats>, monthly: Array<PeriodStats>, recent: Array<SessionRecord>, };
export type TelemetrySample = { timestamp: number, gameCpuPercent: number | null, gameRamBytes: number | null, systemCpuPercent: number | null, systemRamBytes: number | null, gpuPercent: number | null, gpuMemoryBytes: number | null, };
export type Reachability = "reachable" | "unreachable";
export type CloudStatus = { apiVersion: number, deviceName: string, pc: Reachability, agentOnline: boolean, sunshine: Reachability, moonlightHost: string, };
export type CloudPowerAction = "wake" | "shutdown";
export type CloudPowerResult = "wakeSent" | "shutdownQueued";
