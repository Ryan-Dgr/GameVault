import { platformName, type Game, type Preferences } from "./library";

export function filterAndSort(games: Game[], query: string, preferences: Preferences, favoritesOnly: boolean): Game[] {
  const search = query.trim().toLocaleLowerCase();
  const favorites = new Set(preferences.favorites);
  return games.filter(game =>
    (preferences.platform === "all" || game.platform === preferences.platform) &&
    (!favoritesOnly || favorites.has(game.id)) && game.name.toLocaleLowerCase().includes(search)
  ).sort((a, b) => {
    const byName = a.name.localeCompare(b.name, undefined, { sensitivity: "base", numeric: true }) || a.id.localeCompare(b.id);
    if (preferences.sort === "platform") return platformName[a.platform].localeCompare(platformName[b.platform]) || byName;
    return preferences.sort === "nameDesc" ? -byName : byName;
  });
}
