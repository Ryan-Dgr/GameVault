import { platformName, type Game, type Library, type Preferences } from "./library";
import type { GameInfo, StatsReport, StorageMeasurement } from "./models";

export type RecentGame = { game: Game; lastPlayed: number };

export function recentGames(library: Library | null, report: StatsReport | null, showTools: boolean): RecentGame[] {
  if (!library || !report) return [];
  const available = new Map(library.games
    .filter(game => showTools || !library.details[game.id]?.isTool)
    .map(game => [game.id, game]));
  return report.games.slice()
    .sort((a, b) => b.lastPlayed - a.lastPlayed)
    .flatMap(record => {
      const game = available.get(record.gameId);
      if (!game || !Number.isFinite(record.lastPlayed) || record.lastPlayed <= 0 || record.seconds <= 0) return [];
      available.delete(record.gameId);
      return [{ game, lastPlayed: record.lastPlayed }];
    })
    .slice(0, 4);
}

export function filterAndSort(games: Game[], query: string, preferences: Preferences, favoritesOnly: boolean,details:Record<string,GameInfo|undefined>={},sizes:Record<string,StorageMeasurement>={}): Game[] {
  const search = query.trim().toLocaleLowerCase();
  const favorites = new Set(preferences.favorites);
  return games.filter(game =>
    (preferences.showTools || !details[game.id]?.isTool) &&
    (preferences.platform === "all" || game.platform === preferences.platform) &&
    (!favoritesOnly || favorites.has(game.id)) && game.name.toLocaleLowerCase().includes(search)
  ).sort((a, b) => {
    const byName = a.name.localeCompare(b.name, undefined, { sensitivity: "base", numeric: true }) || a.id.localeCompare(b.id);
    if (preferences.sort === "platform") return platformName[a.platform].localeCompare(platformName[b.platform]) || byName;
    if (preferences.sort === "sizeDesc") return ((sizes[b.id]?.bytes ?? details[b.id]?.reportedBytes ?? -1)-(sizes[a.id]?.bytes ?? details[a.id]?.reportedBytes ?? -1)) || byName;
    return preferences.sort === "nameDesc" ? -byName : byName;
  });
}
