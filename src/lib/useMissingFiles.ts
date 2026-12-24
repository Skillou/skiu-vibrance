import { useEffect, useState } from "react";
import { api } from "../api";

/** Parmi `paths`, ceux dont le fichier n'existe plus. Revérifié au retour sur la fenêtre. */
export function useMissingFiles(paths: string[]): Set<string> {
  const [missing, setMissing] = useState<Set<string>>(new Set());
  const key = JSON.stringify(paths);

  useEffect(() => {
    let alive = true;
    const run = () =>
      api
        .missingFiles(JSON.parse(key))
        .then((m) => alive && setMissing(new Set(m)))
        .catch(() => undefined);
    run();
    window.addEventListener("focus", run);
    return () => {
      alive = false;
      window.removeEventListener("focus", run);
    };
  }, [key]);

  return missing;
}
