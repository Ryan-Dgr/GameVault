import { describe, expect, it } from "vitest";
import { filterAndSort, recentGames } from "./collection";
import { defaultPreferences, type Game, type Library } from "./library";
import type { StatsReport } from "./models";

const games: Game[] = [
  { id: "steam:2", name: "Game 10", platform: "steam", app_id: 2, install_path: "C:/Steam" },
  { id: "manual:1", name: "alpha", platform: "manual", executable_path: "C:/Game.exe" },
  { id: "epic:n:i:a", name: "Game 2", platform: "epic", app_name: "a", catalog_namespace: "n", catalog_item_id: "i", install_path: "C:/Epic", version: null },
];
describe("library collection", () => {
  it("hides only marked tools and sorts known storage ahead of unknown entries",()=>{
    const details={"steam:2":{version:null,versionSource:"",observedAt:null,reportedBytes:100,isTool:true}};
    expect(filterAndSort(games,"",defaultPreferences,false,details)).toHaveLength(2);
    expect(filterAndSort(games,"",{...defaultPreferences,showTools:true,sort:"sizeDesc"},false,details)[0].id).toBe("steam:2");
    expect(games).toHaveLength(3);
  });
  it("combines search, platform, and favorites without mutating source data", () => {
    const result = filterAndSort(games, " GAME ", { ...defaultPreferences, platform: "epic", favorites: [games[2].id] }, true);
    expect(result.map(g => g.id)).toEqual([games[2].id]);
    expect(games[0].id).toBe("steam:2");
  });
  it("sorts natural names in both directions", () => {
    expect(filterAndSort(games, "", defaultPreferences, false).map(g => g.name)).toEqual(["alpha", "Game 2", "Game 10"]);
    expect(filterAndSort(games, "", { ...defaultPreferences, sort: "nameDesc" }, false).map(g => g.name)).toEqual(["Game 10", "Game 2", "alpha"]);
  });
  it("sorts by displayed platform and handles absent favorites", () => {
    expect(filterAndSort(games, "", { ...defaultPreferences, sort: "platform" }, false).map(g => g.platform)).toEqual(["epic", "manual", "steam"]);
    expect(filterAndSort(games, "", { ...defaultPreferences, favorites: ["removed:id"] }, true)).toEqual([]);
  });
  it("each platform filter contains only its own games", () => {
    for (const platform of ["steam", "epic", "manual"] as const) {
      const result = filterAndSort(games, "", { ...defaultPreferences, platform }, false);
      expect(result).toHaveLength(1); expect(result[0].platform).toBe(platform);
    }
    expect(filterAndSort(games, "absent", defaultPreferences, false)).toEqual([]);
  });

  it("uses observed playtime only for current, visible games and ranks by recency", () => {
    const library: Library = {
      games, steamFound: true, epicFound: true, epicManifestPath: null, libraryPaths: [],
      warnings: [], dataPath: "", scanDurationMs: 0,
      details: { "steam:2": { version: null, versionSource: "", observedAt: null, reportedBytes: null, isTool: true } },
    };
    const activity = (gameId: string, lastPlayed: number, seconds = 30) => ({ gameId, name: gameId, lastPlayed, seconds, sessions: 1 });
    const report: StatsReport = {
      totalSeconds: 120, totalSessions: 4, averageSeconds: 30, daily: [], weekly: [], monthly: [], recent: [],
      games: [activity("manual:1", 10), activity("removed:id", 100), activity("steam:2", 90),
        activity("epic:n:i:a", 20), activity("manual:1", 40, 0)],
    };
    expect(recentGames(library, null, false)).toEqual([]);
    expect(recentGames(library, report, false).map(({ game }) => game.id)).toEqual(["epic:n:i:a", "manual:1"]);
    expect(recentGames(library, report, true)[0].game.id).toBe("steam:2");
  });
});
