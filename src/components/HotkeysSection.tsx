import { TriangleAlert, X } from "lucide-react";
import { useEffect, useState } from "react";
import { api } from "../api";
import { hotkeyFrom, hotkeyLabel } from "../lib/hotkey";
import type { HotkeyAction, Patch, RefusedHotkeys, Settings } from "../types";
import { Switch } from "./Switch";

const ACTIONS: { id: HotkeyAction; title: string }[] = [
  { id: "pause", title: "Mettre en pause ou reprendre" },
  { id: "up", title: "Augmenter le niveau de 5 %" },
  { id: "down", title: "Baisser le niveau de 5 %" },
];

function HotkeyInput({ value, label, onChange }: { value: string; label: string; onChange: (v: string) => void }) {
  const [recording, setRecording] = useState(false);
  return (
    <button
      className={`hotkey${recording ? " on" : ""}`}
      aria-label={`${label} : ${value ? hotkeyLabel(value) : "aucun raccourci"}`}
      title="Cliquer puis taper le raccourci (avec Ctrl ou Alt, ou une touche F1 à F12)"
      onClick={() => setRecording(true)}
      onBlur={() => setRecording(false)}
      onKeyDown={(e) => {
        if (!recording || e.key === "Tab") return;
        e.preventDefault();
        e.stopPropagation();
        if (e.key === "Escape") return setRecording(false);
        const combo = hotkeyFrom(e.nativeEvent);
        if (!combo) return;
        setRecording(false);
        onChange(combo);
      }}
    >
      {recording ? "Tape le raccourci…" : value ? hotkeyLabel(value) : "Aucun"}
    </button>
  );
}

export function HotkeysSection({ settings, patch }: { settings: Settings; patch: Patch }) {
  const [refused, setRefused] = useState<RefusedHotkeys>({ pause: false, up: false, down: false });
  useEffect(() => {
    api.refusedHotkeys().then(setRefused).catch(() => {});
    const off = api.onHotkeys(setRefused);
    return () => {
      off.then((f) => f());
    };
  }, []);
  const keys = settings.hotkeys;
  const set = (id: HotkeyAction, combo: string) => patch((s) => ({ hotkeys: { ...s.hotkeys, [id]: combo } }));

  return (
    <section className="glass group">
      <div className="row">
        <div>
          <strong>Raccourcis clavier</strong>
          <p>Agissent partout, même en jeu. Le niveau modifié est celui du jeu en cours, sinon celui du bureau.</p>
        </div>
        <div className="row-ctl">
          <Switch on={keys.enabled} onChange={(enabled) => patch((s) => ({ hotkeys: { ...s.hotkeys, enabled } }))} label="Raccourcis clavier" />
        </div>
      </div>
      {keys.enabled &&
        ACTIONS.map(({ id, title }) => {
          const twin = keys[id] !== "" && ACTIONS.some((a) => a.id !== id && keys[a.id] === keys[id]);
          return (
            <div className="row" key={id}>
              <div>
                <strong>{title}</strong>
                {(twin || refused[id]) && (
                  <p className="hotkey-bad" role="alert">
                    <TriangleAlert size={13} />
                    {twin ? "Même raccourci que pour une autre action." : "Déjà utilisé par une autre application : choisis-en un autre."}
                  </p>
                )}
              </div>
              <div className="row-ctl hotkey-ctl">
                <HotkeyInput value={keys[id]} label={title} onChange={(v) => set(id, v)} />
                <button className="round ghost" disabled={!keys[id]} onClick={() => set(id, "")} aria-label={`Désactiver : ${title}`} title="Désactiver">
                  <X size={15} />
                </button>
              </div>
            </div>
          );
        })}
    </section>
  );
}
