import { CheckCircle2, ScanSearch, TriangleAlert } from "lucide-react";
import { useEffect, useState } from "react";
import { api } from "../api";
import { ANY_EXE, type Game, type RuleTest } from "../types";

function explain(game: Game, t: RuleTest): string {
  const near = [...new Set(t.near.map((w) => (t.blocker === "title" ? `« ${w.title} »` : (w.path ?? w.exe))))].slice(0, 3).join(", ");
  switch (t.blocker) {
    case "program":
      return game.exe === ANY_EXE ? "Aucune fenêtre ouverte. Lance le jeu puis réessaie." : `Le programme est en cause : aucune fenêtre de ${game.exe} n'est ouverte. Lance le jeu puis réessaie.`;
    case "title":
      return `Le titre est en cause : aucune fenêtre${game.exe === ANY_EXE ? "" : ` de ${game.exe}`} ne contient « ${game.title} ».${near ? ` Titre actuel : ${near}.` : ""}`;
    default:
      return `Le dossier est en cause : aucun programme ouvert ne vient de ${game.folder}.${near ? ` Emplacement actuel : ${near}.` : ""}`;
  }
}

/** Compare la règle d'un jeu aux fenêtres ouvertes et explique ce qui bloque. */
export function RuleTester({ game }: { game: Game }) {
  const [result, setResult] = useState<RuleTest | null>(null);
  const [failed, setFailed] = useState(false);
  // Une règle modifiée rend le résultat précédent faux.
  useEffect(() => setResult(null), [game.exe, game.title, game.folder]);

  const run = async () => {
    setFailed(false);
    try {
      setResult(await api.testRule(game));
    } catch {
      setResult(null);
      setFailed(true);
    }
  };

  return (
    <div className="rule-test">
      <button className="btn sm" onClick={run}>
        <ScanSearch size={14} /> Tester la règle
      </button>
      <div role="status">
        {failed && "Test impossible pour le moment."}
        {result &&
          (result.blocker ? (
            <p className="warn">
              <TriangleAlert size={14} /> <span>{explain(game, result)}</span>
            </p>
          ) : (
            <p className="ok">
              <CheckCircle2 size={14} />
              <span>
                Correspond à{" "}
                {result.matches
                  .slice(0, 4)
                  .map((w) => `« ${w.title} » (${w.exe})`)
                  .join(", ")}
                {result.matches.length > 4 && ` et ${result.matches.length - 4} autres`}
                {!game.enabled && ". Ce jeu est désactivé : aucun niveau n'est appliqué"}.
              </span>
            </p>
          ))}
      </div>
    </div>
  );
}
