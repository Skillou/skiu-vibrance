import { useEffect, useState } from "react";
import type { Settings } from "../types";

export type PauseLimit = "hour" | "restart" | "none";

export const pausePatch = (limit: PauseLimit): Partial<Settings> => ({
  paused: true,
  pauseUntil: limit === "hour" ? Date.now() + 3_600_000 : null,
  pauseUntilRestart: limit === "restart",
});

export const RESUME: Partial<Settings> = { paused: false, pauseUntil: null, pauseUntilRestart: false };

/** Durée restante de la pause, tenue à jour ; `null` hors pause. */
export function usePauseText(s: Settings): string | null {
  const [now, setNow] = useState(Date.now);
  const timed = s.paused && s.pauseUntil != null;
  useEffect(() => {
    if (!timed) return;
    setNow(Date.now());
    const t = window.setInterval(() => setNow(Date.now()), 10_000);
    return () => window.clearInterval(t);
  }, [timed, s.pauseUntil]);
  if (!s.paused) return null;
  if (s.pauseUntil != null) {
    const min = Math.ceil((s.pauseUntil - now) / 60_000);
    return min > 1 ? `Reprise dans ${min} min` : "Reprise dans moins d'une minute";
  }
  return s.pauseUntilRestart ? "Jusqu'au redémarrage de l'application" : "Sans limite de durée";
}
