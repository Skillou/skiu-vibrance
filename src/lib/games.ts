import { ANY_EXE, type Game, type Settings } from "../types";
import { uid } from "./uid";

export const sameExe = (a: string, b: string) => a.toLowerCase() === b.toLowerCase();

/** Règle simple : le programme seul, sans condition de titre ni de dossier. */
export const plain = (g: Game) => !g.title && !g.folder && g.exe !== ANY_EXE;

export const folderKey = (path: string) => path.replace(/\//g, "\\").replace(/\\+$/, "").toLowerCase();

/** Même règle de détection : même programme, même titre et même dossier. */
export const sameRule = (a: Game, b: Game) =>
  sameExe(a.exe, b.exe) && (a.title ?? "").toLowerCase() === (b.title ?? "").toLowerCase() && folderKey(a.folder ?? "") === folderKey(b.folder ?? "");

export const newGame = (g: Pick<Game, "name" | "exe"> & Partial<Game>): Game => ({ id: uid(), path: null, percent: null, enabled: true, ...g });

/** Jeux de `added` qui ne sont pas déjà dans la liste. */
export function withoutDuplicates(games: Game[], added: Game[]): Game[] {
  const out: Game[] = [];
  for (const g of added) if (![...games, ...out].some((x) => sameRule(x, g))) out.push(g);
  return out;
}

/** Copie placée sous l'original, avec un nom qui n'est pas encore pris. */
export function duplicate(games: Game[], id: string, copyId: string): Game[] {
  const i = games.findIndex((g) => g.id === id);
  if (i < 0) return games;
  const base = games[i].name.replace(/ \(copie(?: \d+)?\)$/, "");
  const taken = new Set(games.map((g) => g.name.toLowerCase()));
  let name = `${base} (copie)`;
  for (let n = 2; taken.has(name.toLowerCase()); n++) name = `${base} (copie ${n})`;
  const out = [...games];
  out.splice(i + 1, 0, { ...games[i], id: copyId, name });
  return out;
}

/**
 * Annule une action groupée : les jeux `ids` retrouvent leur état et leur place d'avant,
 * sans toucher à ce qui a changé depuis sur les autres.
 */
export function undoGames(before: Game[], now: Game[], ids: Set<string>): Game[] {
  const current = new Map(now.map((g) => [g.id, g]));
  // Jeux toujours présents : leur ordre actuel est gardé ; les jeux retirés reprennent leur rang.
  const out = now.map((g) => (ids.has(g.id) ? (before.find((b) => b.id === g.id) ?? g) : g));
  before.forEach((g, i) => {
    if (ids.has(g.id) && !current.has(g.id) && !out.some((x) => sameRule(x, g) && x.name === g.name)) {
      out.splice(Math.min(i, out.length), 0, g);
    }
  });
  return out;
}

export function sortedGames(s: Pick<Settings, "games" | "gamesSort">): Game[] {
  return s.gamesSort === "name" ? [...s.games].sort((a, b) => a.name.localeCompare(b.name, "fr", { sensitivity: "base", numeric: true })) : s.games;
}

/** Texte comparé sans casse ni accents. */
const fold = (t: string) => t.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();

export const matchesQuery = (g: Game, query: string) => {
  const q = fold(query.trim());
  return !q || fold(g.name).includes(q) || g.exe.toLowerCase().includes(q);
};

export const plural = (n: number, one: string, many = `${one}s`) => `${n} ${n > 1 ? many : one}`;
