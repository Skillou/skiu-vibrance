import { Download, Loader2, RefreshCw, TriangleAlert } from "lucide-react";
import { useEffect, useRef } from "react";
import type { Updater } from "../updater";

/** Annonce d'une nouvelle version : l'utilisateur installe tout de suite ou remet à plus tard. */
export function UpdateDialog({ current, updater }: { current: string; updater: Updater }) {
  const { state: u, install, dismiss, promptOpen } = updater;
  const working = u.status === "downloading" || u.status === "installing";
  const pct = u.progress != null ? Math.round(u.progress * 100) : null;
  const main = useRef<HTMLButtonElement>(null);

  useEffect(() => {
    if (promptOpen) main.current?.focus();
  }, [promptOpen]);

  useEffect(() => {
    if (!promptOpen || working) return;
    const onKey = (e: KeyboardEvent) => e.key === "Escape" && dismiss();
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [promptOpen, working, dismiss]);

  if (!promptOpen) return null;

  return (
    <div className="scrim">
      <div className="glass sheet update-dialog" role="dialog" aria-modal="true" aria-labelledby="update-title">
        <h2 id="update-title">Une mise à jour est disponible</h2>
        <p>
          Skiu Vibrance {u.version} est prête. Tu utilises la version {current}.
        </p>

        {u.notes && (
          <div className="release-notes">
            <span className="eyebrow">Nouveautés</span>
            <p>{u.notes}</p>
          </div>
        )}

        {working && (
          <>
            <p className="update-line" role="status">
              <Loader2 size={14} className="spin" />
              {u.status === "installing" ? "Installation, l'application va redémarrer…" : `Téléchargement${pct != null ? ` ${pct} %` : "…"}`}
            </p>
            <div className="progress" role="progressbar" aria-label="Téléchargement" aria-valuemin={0} aria-valuemax={100} aria-valuenow={pct ?? undefined}>
              <i style={{ width: `${pct ?? 100}%` }} className={pct == null ? "indeterminate" : ""} />
            </div>
          </>
        )}
        {u.status === "error" && (
          <p className="update-line" role="alert">
            <TriangleAlert size={14} className="bad" /> {u.error}
          </p>
        )}

        {!working && (
          <footer>
            <button className="btn" onClick={dismiss}>Plus tard</button>
            <button ref={main} className="btn primary" onClick={install}>
              {u.status === "error" ? <RefreshCw size={16} /> : <Download size={16} />}
              {u.status === "error" ? "Réessayer" : "Mettre à jour"}
            </button>
          </footer>
        )}
      </div>
    </div>
  );
}
