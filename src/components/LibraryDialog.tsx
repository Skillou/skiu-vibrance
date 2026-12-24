import { RefreshCw, TriangleAlert } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import { api } from "../api";
import { plural } from "../lib/games";
import type { FoundGame, LauncherScan } from "../types";
import { AppIcon } from "./AppIcon";
import { Sheet } from "./Sheet";

interface Props {
  onAdd: (games: FoundGame[]) => void;
  onClose: () => void;
}

/** « Trouver mes jeux » : jeux installés, groupés par lanceur. */
export function LibraryDialog({ onAdd, onClose }: Props) {
  const [scan, setScan] = useState<LauncherScan[] | null>(null);
  const [failed, setFailed] = useState(false);
  const [picked, setPicked] = useState<Set<string>>(new Set());

  const refresh = useCallback(async () => {
    setScan(null);
    setFailed(false);
    setPicked(new Set());
    try {
      setScan(await api.scanLibrary());
    } catch {
      setFailed(true);
      setScan([]);
    }
  }, []);
  useEffect(() => {
    refresh();
  }, [refresh]);

  const set = (folders: string[], on: boolean) =>
    setPicked((p) => {
      const next = new Set(p);
      for (const f of folders) {
        if (on) next.add(f);
        else next.delete(f);
      }
      return next;
    });

  const all = (scan ?? []).flatMap((l) => l.games);
  const addable = all.filter((g) => !g.known).map((g) => g.folder);
  const allOn = addable.length > 0 && addable.every((f) => picked.has(f));

  let empty: string | null = null;
  if (scan && all.length === 0) {
    if (failed) empty = "La recherche n'a pas abouti. Réessaie, ou ajoute tes jeux avec « Ajouter un jeu ».";
    else if (scan.length === 0)
      empty = "Aucun lanceur trouvé sur ce PC (Steam, Epic Games, GOG, Battle.net, Riot Games, EA, Ubisoft Connect, Xbox). Ajoute tes jeux avec « Ajouter un jeu ».";
    else empty = `Aucun jeu installé trouvé avec ${scan.map((l) => l.launcher).join(", ")}. Un jeu tout juste installé apparaît une fois son téléchargement terminé.`;
  }

  return (
    <Sheet
      title="Trouver mes jeux"
      hint="Chaque jeu est reconnu par son dossier d'installation, même si son programme change de nom."
      onClose={onClose}
      footer={
        <>
          <button className="btn" onClick={refresh} disabled={!scan}>
            <RefreshCw size={15} className={scan ? "" : "spin"} /> Relancer
          </button>
          <button className="btn primary" disabled={picked.size === 0} onClick={() => onAdd(all.filter((g) => picked.has(g.folder)))}>
            {picked.size === 0 ? "Ajouter" : `Ajouter ${plural(picked.size, "jeu", "jeux")}`}
          </button>
        </>
      }
    >
      {addable.length > 0 && (
        <label className="lib-all">
          <input type="checkbox" checked={allOn} onChange={() => set(addable, !allOn)} /> Tout sélectionner
        </label>
      )}
      <div className="sheet-list">
        {!scan && <div className="sheet-empty">Recherche des jeux installés…</div>}
        {empty && <div className="sheet-empty">{empty}</div>}
        {scan
          ?.filter((l) => l.games.length > 0 || l.error)
          .map((l) => (
            <section key={l.launcher} className="lib-group" aria-label={l.launcher}>
              <h4>
                {l.launcher} <span>{l.games.length > 0 && plural(l.games.length, "jeu", "jeux")}</span>
              </h4>
              {l.error && (
                <p className="lib-error">
                  <TriangleAlert size={13} /> Jeux illisibles pour ce lanceur.
                </p>
              )}
              {l.games.map((g) => (
                <label key={g.folder} className={`sheet-row${g.known ? " known" : ""}`} title={g.folder}>
                  <input type="checkbox" disabled={g.known} checked={picked.has(g.folder)} onChange={(e) => set([g.folder], e.target.checked)} />
                  <AppIcon path={g.path} name={g.name} small />
                  <span className="sheet-row-text">
                    <strong>{g.name}</strong>
                    <code>{g.known ? "Déjà dans ta liste" : g.folder}</code>
                  </span>
                </label>
              ))}
            </section>
          ))}
      </div>
    </Sheet>
  );
}
