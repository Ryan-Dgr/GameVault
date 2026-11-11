import { describe, expect, it } from "vitest";
import { filterAndSort } from "./collection";
import { defaultPreferences, type Game } from "./library";

const games: Game[] = [
  { id: "steam:2", name: "Game 10", platform: "steam", app_id: 2, install_path: "C:/Steam" },
  { id: "manual:1", name: "alpha", platform: "manual", executable_path: "C:/Game.exe" },
  { id: "epic:n:i:a", name: "Game 2", platform: "epic", app_name: "a", catalog_namespace: "n", catalog_item_id: "i", install_path: "C:/Epic", version: null },
];
describe("library collection", () => {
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
});
