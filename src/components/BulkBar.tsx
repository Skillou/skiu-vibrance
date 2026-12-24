import { Trash2, X } from "lucide-react";
import { useState } from "react";
import { plural } from "../lib/games";
import type { Game, GpuInfo } from "../types";
import { Slider } from "./Slider";

interface Props {
  count: number;
  allOn: boolean;
  gpu: GpuInfo;
  initial: number;
  onAll: () => void;
  onChange: (p: Partial<Game>, done: string) => void;
  onRemove: () => void;
  onClose: () => void;
}

/** Actions sur les jeux sélectionnés. */
export function BulkBar({ count, allOn, gpu, initial, onAll, onChange, onRemove, onClose }: Props) {
  const [level, setLevel] = useState(initial);
  const off = count === 0;
  const s = count > 1 ? "s" : "";
  return (
    <div className="glass bulk" role="toolbar" aria-label="Actions sur la sélection">
      <label className="bulk-all">
        <input type="checkbox" checked={allOn} onChange={onAll} />
        {off ? "Tout sélectionner" : `${plural(count, "sélectionné")}`}
      </label>
      <div className="bulk-level">
        <Slider value={level} min={gpu.minPercent} max={gpu.maxPercent} onChange={setLevel} label="Niveau de la sélection" tone="warm" disabled={off} />
        <button className="btn sm" disabled={off} onClick={() => onChange({ percent: level }, `Niveau ${level} % appliqué à ${plural(count, "jeu", "jeux")}`)}>
          Appliquer {level} %
        </button>
        <button className="btn sm" disabled={off} onClick={() => onChange({ percent: null }, `Niveau par défaut pour ${plural(count, "jeu", "jeux")}`)}>
          Par défaut
        </button>
      </div>
      <div className="bulk-actions">
        <button className="btn sm" disabled={off} onClick={() => onChange({ enabled: true }, `${plural(count, "jeu", "jeux")} activé${s}`)}>
          Activer
        </button>
        <button className="btn sm" disabled={off} onClick={() => onChange({ enabled: false }, `${plural(count, "jeu", "jeux")} désactivé${s}`)}>
          Désactiver
        </button>
        <button className="btn sm" disabled={off} onClick={onRemove}>
          <Trash2 size={14} /> Retirer
        </button>
        <button className="round ghost tool" onClick={onClose} aria-label="Quitter la sélection" title="Quitter la sélection">
          <X size={16} />
        </button>
      </div>
    </div>
  );
}
