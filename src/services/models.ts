// Generated from Rust models.rs. Run cargo test export_frontend_types -- --ignored.
export type Game = { "platform": "steam", id: string, name: string, app_id: number, install_path: string, } | { "platform": "epic", id: string, name: string, app_name: string, catalog_namespace: string | null, catalog_item_id: string | null, install_path: string, version: string | null, } | { "platform": "manual", id: string, name: string, executable_path: string, };
export type Library = { games: Array<Game>, steamFound: boolean, epicFound: boolean, epicManifestPath: string | null, libraryPaths: Array<string>, warnings: Array<string>, dataPath: string, };
export type PlatformFilter = "all" | "steam" | "epic" | "manual";
export type SortOrder = "nameAsc" | "nameDesc" | "platform";
export type Preferences = { favorites: Array<string>, platform: PlatformFilter, sort: SortOrder, };
