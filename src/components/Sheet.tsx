import { X } from "lucide-react";
import { useEffect, type ReactNode } from "react";
import { createPortal } from "react-dom";

interface Props {
  title: string;
  hint?: string;
  onClose: () => void;
  children?: ReactNode;
  footer?: ReactNode;
}

/** Fenêtre de dialogue au-dessus de la page : Échap ou un clic à côté la ferme. */
export function Sheet({ title, hint, onClose, children, footer }: Props) {
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => e.key === "Escape" && onClose();
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onClose]);
  // Hors de la page : une carte floutée (backdrop-filter) retiendrait la fenêtre dans son cadre.
  return createPortal(
    <div className="scrim" onMouseDown={onClose}>
      <div className="glass sheet" role="dialog" aria-modal="true" aria-label={title} onMouseDown={(e) => e.stopPropagation()}>
        <header>
          <div>
            <h3>{title}</h3>
            {hint && <p>{hint}</p>}
          </div>
          <button className="round ghost" onClick={onClose} aria-label="Fermer">
            <X size={16} />
          </button>
        </header>
        {children}
        {footer && <footer>{footer}</footer>}
      </div>
    </div>,
    document.body,
  );
}
