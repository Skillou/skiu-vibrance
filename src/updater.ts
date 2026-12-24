import { relaunch } from "@tauri-apps/plugin-process";
import { check, type Update } from "@tauri-apps/plugin-updater";
import { useCallback, useEffect, useRef, useState } from "react";
import { api, isTauri } from "./api";

export type UpdateStatus = "idle" | "checking" | "upToDate" | "available" | "downloading" | "installing" | "error";

export interface UpdateState {
  status: UpdateStatus;
  /** Nouvelle version disponible. */
  version?: string;
  date?: string;
  notes?: string;
  /** Progression du téléchargement, 0 à 1 (null si taille inconnue). */
  progress: number | null;
  error?: string;
  lastCheck?: Date;
}

/** Nouvelle vérification en arrière-plan tant que l'application tourne. */
const RECHECK_EVERY_MS = 6 * 60 * 60 * 1000;
/** Délai avant la première vérification, pour ne pas ralentir le démarrage. */
const FIRST_CHECK_DELAY_MS = 4000;
/** Lancée avec Windows, l'application précède souvent le réseau : nouveaux essais rapprochés. */
const RETRY_DELAYS_MS = [30_000, 60_000, 120_000, 300_000, 600_000];
/** Fenêtre cachée et jeu en cours : on attend avant de proposer la mise à jour. */
const ANNOUNCE_RETRY_MS = 60_000;

const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

function errorText(e: unknown): string {
  const s = String(e instanceof Error ? e.message : e);
  // Du plus précis au plus général : « request » apparaît aussi dans les erreurs 404.
  if (/signature/i.test(s)) return "Signature de la mise à jour invalide : installation refusée par sécurité.";
  if (/404|not found|latest\.json|valid release json/i.test(s)) return "Aucune version publiée pour l'instant.";
  if (/network|dns|connect|timed? ?out|request|sending/i.test(s)) return "Impossible de joindre le serveur de mises à jour (connexion Internet ?).";
  return s;
}

export function useUpdater(auto: boolean) {
  const [state, setState] = useState<UpdateState>({ status: "idle", progress: null });
  const pending = useRef<Update | null>(null);
  const busy = useRef(false);
  /** Version remise à « plus tard » : reproposée au prochain démarrage. */
  const [dismissed, setDismissed] = useState<string | null>(null);

  /**
   * `silent` : en cas d'erreur ou si à jour, on ne dérange pas l'utilisateur.
   * Renvoie `false` si la vérification a échoué.
   */
  const checkNow = useCallback(async (silent = false): Promise<boolean> => {
    if (busy.current) return true;
    busy.current = true;
    if (!silent) setState((s) => ({ ...s, status: "checking", error: undefined }));
    try {
      if (!isTauri) {
        await sleep(700);
        setState({ status: "available", version: "99.0.0", date: new Date().toISOString(), notes: "Version de **démonstration**.\n\n- **Exemple** de nouveauté (mode démo)\n- Exemple de correction, avec <b>du HTML</b>\n  sur deux lignes", progress: null, lastCheck: new Date() });
        return true;
      }
      const update = await check({ timeout: 20000 });
      pending.current = update;
      if (update) {
        setState({ status: "available", version: update.version, date: update.date, notes: update.body, progress: null, lastCheck: new Date() });
      } else {
        setState((s) => ({ status: silent && s.status === "idle" ? "idle" : "upToDate", progress: null, lastCheck: new Date() }));
      }
      return true;
    } catch (e) {
      setState((s) => (silent ? { ...s, lastCheck: new Date() } : { status: "error", error: errorText(e), progress: null, lastCheck: new Date() }));
      return false;
    } finally {
      busy.current = false;
    }
  }, []);

  const install = useCallback(async () => {
    if (busy.current) return;
    busy.current = true;
    setState((s) => ({ ...s, status: "downloading", progress: 0, error: undefined }));
    try {
      if (!isTauri) {
        for (let i = 1; i <= 20; i++) {
          await sleep(80);
          setState((s) => ({ ...s, progress: i / 20 }));
        }
        setState((s) => ({ ...s, status: "installing" }));
        return;
      }
      const update = pending.current ?? (await check({ timeout: 20000 }));
      if (!update) {
        setState({ status: "upToDate", progress: null, lastCheck: new Date() });
        return;
      }
      let total = 0;
      let done = 0;
      await update.download((ev) => {
        if (ev.event === "Started") {
          total = ev.data.contentLength ?? 0;
          setState((s) => ({ ...s, progress: total ? 0 : null }));
        } else if (ev.event === "Progress") {
          done += ev.data.chunkLength;
          if (total) setState((s) => ({ ...s, progress: Math.min(1, done / total) }));
        } else if (ev.event === "Finished") {
          setState((s) => ({ ...s, status: "installing", progress: 1 }));
        }
      });
      // L'installateur ferme l'application sans lui laisser le temps de remettre le
      // niveau Bureau : on le fait avant de le lancer (et on reprend s'il échoue).
      await api.prepareUpdate(true).catch(() => undefined);
      try {
        await update.install();
      } catch (e) {
        await api.prepareUpdate(false).catch(() => undefined);
        throw e;
      }
      // Sous Windows l'installateur ferme l'application lui-même ; ailleurs on relance.
      await relaunch();
    } catch (e) {
      setState((s) => ({ ...s, status: "error", error: errorText(e), progress: null }));
    } finally {
      busy.current = false;
    }
  }, []);

  useEffect(() => {
    if (!auto) return;
    let timer: number;
    let failures = 0;
    let stopped = false;
    const run = async () => {
      failures = (await checkNow(true)) ? 0 : failures + 1;
      if (stopped) return;
      timer = window.setTimeout(run, (failures && RETRY_DELAYS_MS[failures - 1]) || RECHECK_EVERY_MS);
    };
    timer = window.setTimeout(run, FIRST_CHECK_DELAY_MS);
    return () => {
      stopped = true;
      window.clearTimeout(timer);
    };
  }, [auto, checkNow]);

  // `version` reste connue après un échec d'installation : la fenêtre propose alors de réessayer.
  const { status, version } = state;
  const promptOpen =
    !!version && version !== dismissed && (status === "available" || status === "downloading" || status === "installing" || status === "error");

  // Application réduite dans la zone de notification : la fenêtre s'ouvre pour annoncer la
  // nouvelle version, une seule fois, et jamais par-dessus un jeu ou un plein écran.
  const announced = useRef<string | null>(null);
  const announce = status === "available" && promptOpen ? version : null;
  useEffect(() => {
    if (!announce || announced.current === announce) return;
    let timer: number;
    let stopped = false;
    const attempt = async () => {
      const shown = await api.announceUpdate().catch(() => false);
      if (stopped) return;
      if (shown) announced.current = announce;
      else timer = window.setTimeout(attempt, ANNOUNCE_RETRY_MS);
    };
    attempt();
    return () => {
      stopped = true;
      window.clearTimeout(timer);
    };
  }, [announce]);

  const dismiss = useCallback(() => setDismissed(version ?? null), [version]);
  const reopen = useCallback(() => setDismissed(null), []);

  return { state, checkNow, install, promptOpen, dismiss, reopen };
}

export type Updater = ReturnType<typeof useUpdater>;
