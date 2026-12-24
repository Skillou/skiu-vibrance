import { useEffect, useRef, useState } from "react";
import { api } from "../api";
import type { Dropped } from "../types";

/** Fichiers déposés sur la fenêtre. Renvoie vrai tant qu'un fichier la survole. */
export function useFileDrop(onDrop: (files: Dropped[]) => void): boolean {
  const [over, setOver] = useState(false);
  const handler = useRef(onDrop);
  handler.current = onDrop;
  useEffect(() => {
    const off = api.onFileDrop((ev) => {
      setOver(ev.type === "over");
      if (ev.type === "drop" && ev.paths.length > 0) {
        api
          .resolveDrop(ev.paths)
          .then((files) => handler.current(files))
          .catch(() => handler.current([]));
      }
    });
    return () => {
      off.then((f) => f());
    };
  }, []);
  return over;
}
