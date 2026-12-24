import { Plus, RefreshCw, Search, X } from "lucide-react";
import { useCallback, useEffect, useRef, useState, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { api } from "../api";
import type { WindowInfo } from "../types";
import { AppIcon } from "./AppIcon";

interface Props {
  title: string;
  hint: string;
  /** Programmes déjà choisis (en minuscules), absents de la liste. */
  hidden: Set<string>;
  onPick: (w: WindowInfo) => void;
  onClose: () => void;
  /** Texte affiché quand aucune fenêtre n'est disponible. */
  empty: string;
  footer?: ReactNode;
}

/** Choix d'un programme parmi les fenêtres ouvertes. */
export function WindowPicker({ title, hint, hidden, onPick, onClose, empty, footer }: Props) {
  const [wins, setWins] = useState<WindowInfo[] | null>(null);
  const [loading, setLoading] = useState(false);
  const [query, setQuery] = useState("");
  const searchRef = useRef<HTMLInputElement>(null);

  // La liste précédente reste affichée pendant l'actualisation.
  const refresh = useCallback(async () => {
    setLoading(true);
    setWins(await api.listWindows().catch(() => []));
    setLoading(false);
  }, []);

  useEffect(() => {
    refresh();
    requestAnimationFrame(() => searchRef.current?.focus());
  }, [refresh]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => e.key === "Escape" && onClose();
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onClose]);

  const q = query.trim().toLowerCase();
  const candidates = (wins ?? []).filter(
    (w) => !hidden.has(w.exe.toLowerCase()) && (!q || w.exe.toLowerCase().includes(q) || w.title.toLowerCase().includes(q)),
  );

  // Hors de la page : une carte floutée (backdrop-filter) retiendrait la fenêtre dans son cadre.
  return createPortal(
    <div className="scrim" onMouseDown={onClose}>
      <div className="glass sheet" role="dialog" aria-modal="true" aria-label={title} onMouseDown={(e) => e.stopPropagation()}>
        <header>
          <div>
            <h3>{title}</h3>
            <p>{hint}</p>
          </div>
          <button className="round ghost" onClick={onClose} aria-label="Fermer">
            <X size={16} />
          </button>
        </header>
        <div className="search-row">
          <label className="search">
            <Search size={15} />
            <input
              ref={searchRef}
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              placeholder="Filtrer par nom ou par .exe"
              onKeyDown={(e) => {
                if (e.key === "Enter" && candidates.length === 1) onPick(candidates[0]);
              }}
            />
          </label>
          <button className="round ghost tool" onClick={refresh} disabled={loading} aria-label="Actualiser la liste des fenêtres" title="Actualiser la liste">
            <RefreshCw size={16} className={loading ? "spin" : ""} />
          </button>
        </div>
        <div className="sheet-list">
          {wins === null && <div className="sheet-empty">Recherche des fenêtres…</div>}
          {wins !== null && candidates.length === 0 && <div className="sheet-empty">{q ? "Aucune fenêtre ne correspond." : empty}</div>}
          {candidates.map((w) => (
            <button key={w.exe} className="sheet-row" onClick={() => onPick(w)}>
              <AppIcon path={w.path} name={w.exe} small />
              <span className="sheet-row-text">
                <strong>{w.title || w.exe}</strong>
                <code>{w.exe}</code>
              </span>
              <Plus size={16} />
            </button>
          ))}
        </div>
        {footer && <footer>{footer}</footer>}
      </div>
    </div>,
    document.body,
  );
}
