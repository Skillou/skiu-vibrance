import { AppWindow, CheckCircle2, ClipboardCopy, Cpu, Download, FolderOpen, Layers, Loader2, Monitor, Moon, Play, Plus, RefreshCw, RotateCcw, Sun, SunMoon, TriangleAlert, Tv, X } from "lucide-react";
import { useCallback, useState } from "react";
import { api } from "../api";
import { DataSection } from "../components/DataSection";
import { HotkeysSection } from "../components/HotkeysSection";
import { ReleaseNotes } from "../components/ReleaseNotes";
import { Segmented } from "../components/Segmented";
import { Switch } from "../components/Switch";
import { WindowPicker } from "../components/WindowPicker";
import { pausePatch, RESUME, usePauseText } from "../lib/pause";
import type { AppState, Patch, Settings, Toast } from "../types";
import type { Updater } from "../updater";

interface Props {
  state: AppState;
  settings: Settings;
  patch: Patch;
  autostart: boolean;
  setAutostart: (v: boolean) => void;
  updater: Updater;
  retryGpu: () => void;
  toast: Toast;
}

function Row({ title, desc, children }: { title: string; desc: string; children: React.ReactNode }) {
  return (
    <div className="row">
      <div>
        <strong>{title}</strong>
        <p>{desc}</p>
      </div>
      <div className="row-ctl">{children}</div>
    </div>
  );
}

function UpdateSection({ version, settings, patch, updater }: { version: string; settings: Settings; patch: Props["patch"]; updater: Updater }) {
  const { state: u, checkNow, install } = updater;
  const busy = u.status === "checking" || u.status === "downloading" || u.status === "installing";
  const pct = u.progress != null ? Math.round(u.progress * 100) : null;
  const since = u.lastCheck ? u.lastCheck.toLocaleTimeString("fr-FR", { hour: "2-digit", minute: "2-digit" }) : null;

  let line: React.ReactNode;
  switch (u.status) {
    case "checking":
      line = <><Loader2 size={14} className="spin" /> Recherche en cours…</>;
      break;
    case "upToDate":
      line = <><CheckCircle2 size={14} className="ok" /> Tu as la dernière version{since ? ` (vérifié à ${since})` : ""}.</>;
      break;
    case "available":
      line = <><Download size={14} className="accent" /> Version {u.version} disponible.</>;
      break;
    case "downloading":
      line = <><Loader2 size={14} className="spin" /> Téléchargement{pct != null ? ` ${pct} %` : "…"}</>;
      break;
    case "installing":
      line = <><Loader2 size={14} className="spin" /> Installation, l'application va redémarrer…</>;
      break;
    case "error":
      line = <><TriangleAlert size={14} className="bad" /> {u.error}</>;
      break;
    default:
      line = <>Version installée : {version}</>;
  }

  return (
    <section className="glass group">
      <div className="row">
        <div>
          <strong>Mises à jour</strong>
          <p className="update-line">{line}</p>
        </div>
        <div className="row-ctl">
          {u.status === "available" ? (
            <button className="btn primary" onClick={install}>
              <Download size={16} /> Installer et redémarrer
            </button>
          ) : (
            <button className="btn" onClick={() => checkNow(false)} disabled={busy}>
              <RefreshCw size={16} className={u.status === "checking" ? "spin" : ""} /> Rechercher
            </button>
          )}
        </div>
      </div>
      {(u.status === "downloading" || u.status === "installing") && (
        <div className="progress" role="progressbar" aria-valuemin={0} aria-valuemax={100} aria-valuenow={pct ?? undefined}>
          <i style={{ width: `${pct ?? 100}%` }} className={pct == null ? "indeterminate" : ""} />
        </div>
      )}
      {u.status === "available" && u.notes && <ReleaseNotes title={`Nouveautés ${u.version}`} notes={u.notes} />}
      <Row title="Vérifier automatiquement" desc="Au démarrage puis toutes les 6 heures. Rien n'est installé sans ton accord.">
        <Switch on={settings.autoUpdate} onChange={(autoUpdate) => patch({ autoUpdate })} label="Vérifier automatiquement les mises à jour" />
      </Row>
    </section>
  );
}

const DELAYS = [
  { value: "0", label: "Aucun" },
  { value: "500", label: "0,5 s" },
  { value: "1500", label: "1,5 s" },
  { value: "3000", label: "3 s" },
  { value: "5000", label: "5 s" },
];

const FADES = [
  { value: "250", label: "0,25 s" },
  { value: "500", label: "0,5 s" },
  { value: "1000", label: "1 s" },
  { value: "2000", label: "2 s" },
];

/** Choix le plus proche d'une valeur (le fichier a pu être modifié à la main). */
const nearest = (options: { value: string }[], n: number) => options.reduce((a, b) => (Math.abs(+b.value - n) < Math.abs(+a.value - n) ? b : a)).value;

function DetectionSection({ settings, patch, defaults, toast }: { settings: Settings; patch: Patch; defaults: string[]; toast: Toast }) {
  const [picking, setPicking] = useState(false);
  const closePicker = useCallback(() => setPicking(false), []);
  const [draft, setDraft] = useState("");
  const exclusions = settings.fullscreenExclusions;
  const exclude = (exe: string) =>
    patch((s) => ({ fullscreenExclusions: s.fullscreenExclusions.includes(exe) ? s.fullscreenExclusions : [...s.fullscreenExclusions, exe] }));
  const addExclusion = () => {
    let exe = draft.trim().toLowerCase();
    if (!exe) return;
    if (!exe.endsWith(".exe")) exe += ".exe";
    exclude(exe);
    setDraft("");
  };
  const removeExclusion = (exe: string) => {
    const index = exclusions.indexOf(exe);
    patch((s) => ({ fullscreenExclusions: s.fullscreenExclusions.filter((x) => x !== exe) }));
    toast(`${exe} retiré des exclusions`, {
      label: "Annuler",
      // L'exclusion reprend sa place, sauf si elle a été rajoutée entre-temps.
      run: () =>
        patch((s) => {
          if (s.fullscreenExclusions.includes(exe)) return {};
          const list = [...s.fullscreenExclusions];
          list.splice(Math.min(Math.max(index, 0), list.length), 0, exe);
          return { fullscreenExclusions: list };
        }),
    });
  };
  const restoreDefaults = () => {
    patch((s) => ({ fullscreenExclusions: [...defaults, ...s.fullscreenExclusions.filter((x) => !defaults.includes(x))] }));
    toast("Exclusions d'origine rétablies");
  };
  return (
    <section className="glass group">
      <Row title="Délai avant le retour au bureau" desc="Garde la vibrance de jeu un instant après avoir quitté le jeu : un Alt+Tab rapide ne fait pas clignoter les couleurs.">
        <Segmented label="Délai avant le retour au bureau" value={nearest(DELAYS, settings.exitDelayMs)} onChange={(v) => patch({ exitDelayMs: Number(v) })} options={DELAYS} />
      </Row>
      <Row title="Transition progressive" desc="Passe d'un niveau à l'autre en douceur au lieu d'une bascule immédiate.">
        <Switch on={settings.fade} onChange={(fade) => patch({ fade })} label="Transition progressive" />
      </Row>
      {settings.fade && (
        <Row title="Durée de la transition" desc="La même en entrant dans un jeu et en revenant au bureau.">
          <Segmented label="Durée de la transition" value={nearest(FADES, settings.fadeMs)} onChange={(v) => patch({ fadeMs: Number(v) })} options={FADES} />
        </Row>
      )}
      <Row title="Plein écran = jeu" desc="Toute application en plein écran reçoit le niveau Jeu par défaut, même si elle n'est pas dans ta liste.">
        <Switch on={settings.fullscreenAuto} onChange={(fullscreenAuto) => patch({ fullscreenAuto })} label="Plein écran = jeu" />
      </Row>
      <Row title="Proposer les jeux inconnus" desc="Une notification propose d'ajouter une application absente de ta liste quand elle passe en plein écran.">
        <Switch on={settings.suggestGames} onChange={(suggestGames) => patch({ suggestGames })} label="Proposer les jeux inconnus" />
      </Row>
      {(settings.fullscreenAuto || settings.suggestGames) && (
        <div className="excl">
          <p>Jamais traités comme des jeux, ni proposés :</p>
          <div className="excl-list">
            {settings.fullscreenExclusions.map((x) => (
              <span key={x} className="excl-chip">
                {x}
                <button onClick={() => removeExclusion(x)} aria-label={`Retirer ${x} des exclusions`}>
                  <X size={12} />
                </button>
              </span>
            ))}
            <span className="excl-add">
              <input
                value={draft}
                placeholder="programme.exe"
                aria-label="Ajouter une exclusion"
                onChange={(e) => setDraft(e.target.value)}
                onKeyDown={(e) => e.key === "Enter" && addExclusion()}
              />
              <button onClick={addExclusion} disabled={!draft.trim()} aria-label="Ajouter l'exclusion">
                <Plus size={13} />
              </button>
            </span>
          </div>
          <div className="excl-actions">
            <button className="link" onClick={() => setPicking(true)}>
              <AppWindow size={13} /> Choisir parmi les fenêtres ouvertes…
            </button>
            {defaults.some((x) => !exclusions.includes(x)) && (
              <button className="link" onClick={restoreDefaults} title="Tes ajouts personnels sont conservés">
                <RotateCcw size={13} /> Rétablir la liste d'origine
              </button>
            )}
          </div>
        </div>
      )}
      {picking && (
        <WindowPicker
          title="Exclure un programme"
          hint="Il ne sera jamais traité comme un jeu, même en plein écran."
          empty="Aucune autre fenêtre ouverte. Lance le programme puis actualise."
          hidden={new Set(exclusions)}
          onPick={(w) => {
            exclude(w.exe.toLowerCase());
            setPicking(false);
            toast(`${w.exe} ajouté aux exclusions`);
          }}
          onClose={closePicker}
        />
      )}
    </section>
  );
}

export function SettingsPage({ state, settings, patch, autostart, setAutostart, updater, retryGpu, toast }: Props) {
  const g = state.gpu;
  const pauseText = usePauseText(settings);
  const copyDiagnostic = async () => {
    try {
      const text = await api.diagnostic();
      try {
        await navigator.clipboard.writeText(text);
      } catch {
        // Repli si l'API presse-papiers est refusée par la WebView.
        const area = document.createElement("textarea");
        area.value = text;
        document.body.appendChild(area);
        area.select();
        const ok = document.execCommand("copy");
        area.remove();
        if (!ok) throw new Error("copie refusée");
      }
      toast("Diagnostic copié : colle-le dans ton message d'aide");
    } catch {
      toast("Impossible de copier le diagnostic");
    }
  };
  return (
    <div className="page">
      <div className="page-head">
        <div>
          <div className="eyebrow">Préférences</div>
          <h1>Réglages</h1>
        </div>
      </div>

      <section className="glass group">
        <Row title="Apparence" desc="Clair, sombre, ou selon Windows.">
          <Segmented
            label="Apparence"
            value={settings.theme}
            onChange={(theme) => patch({ theme })}
            options={[
              { value: "auto", label: "Auto", icon: <SunMoon size={14} /> },
              { value: "light", label: "Clair", icon: <Sun size={14} /> },
              { value: "dark", label: "Sombre", icon: <Moon size={14} /> },
            ]}
          />
        </Row>
        <Row title="Écrans concernés" desc="Appliquer la vibrance de jeu à tous les écrans ou seulement à celui du jeu.">
          <Segmented
            label="Écrans concernés"
            value={settings.scope}
            onChange={(scope) => patch({ scope })}
            options={[
              { value: "gameMonitor", label: "Écran du jeu", icon: <Monitor size={14} /> },
              { value: "all", label: "Tous", icon: <Tv size={14} /> },
            ]}
          />
        </Row>
      </section>

      <DetectionSection settings={settings} patch={patch} defaults={state.defaultExclusions} toast={toast} />

      <section className="glass group">
        <Row title="Lancer avec Windows" desc="Démarre discrètement dans la zone de notification.">
          <Switch on={autostart} onChange={setAutostart} label="Lancer avec Windows" />
        </Row>
        <Row title="Réduire dans la zone de notification" desc="Fermer la fenêtre garde la bascule active en arrière-plan.">
          <Switch on={settings.closeToTray} onChange={(closeToTray) => patch({ closeToTray })} label="Réduire à la fermeture" />
        </Row>
        <Row title="Restaurer à la fermeture" desc="Remet la vibrance de bureau quand tu quittes l'application.">
          <Switch on={settings.restoreOnExit} onChange={(restoreOnExit) => patch({ restoreOnExit })} label="Restaurer à la fermeture" />
        </Row>
        <Row title={settings.paused ? "En pause" : "Mettre en pause"} desc={pauseText ? `${pauseText}.` : "Désactive temporairement la bascule automatique."}>
          {settings.paused ? (
            <button className="btn primary" onClick={() => patch(RESUME)}>
              <Play size={15} /> Reprendre
            </button>
          ) : (
            <div className="btn-row">
              <button className="btn sm" onClick={() => patch(pausePatch("hour"))}>Une heure</button>
              <button className="btn sm" onClick={() => patch(pausePatch("restart"))}>Jusqu'au redémarrage</button>
              <button className="btn sm" onClick={() => patch(pausePatch("none"))}>Sans limite</button>
            </div>
          )}
        </Row>
      </section>

      <HotkeysSection settings={settings} patch={patch} />

      <DataSection settings={settings} toast={toast} />

      <UpdateSection version={state.version} settings={settings} patch={patch} updater={updater} />

      <section className="glass group diag">
        <div className="diag-head">
          <Cpu size={18} />
          <strong>Diagnostic</strong>
          <span className={`dot ${g.available ? "ok" : "bad"}`} />
          <span className="diag-state">{g.available ? "Pilote NVIDIA joignable" : "Indisponible"}</span>
        </div>
        <dl>
          <div><dt>Carte</dt><dd>{g.available ? g.name : "—"}</dd></div>
          <div><dt>Interface</dt><dd>{g.available ? g.api : "—"}</dd></div>
          <div><dt>Plage</dt><dd>{g.available ? `${g.minPercent}–${g.maxPercent} %` : "—"}</dd></div>
          <div><dt>Écrans</dt><dd>{g.available ? g.displays : "—"}</dd></div>
          <div><dt>Version</dt><dd>{state.version}</dd></div>
        </dl>
        {g.error && <p className="diag-err">{g.error}</p>}
        <div className="diag-actions">
          {!g.available && (
            <button className="btn" onClick={retryGpu}>
              <RefreshCw size={15} /> Réessayer la connexion
            </button>
          )}
          <button className="btn" onClick={copyDiagnostic}>
            <ClipboardCopy size={15} /> Copier le diagnostic
          </button>
          <button className="btn" onClick={() => api.openLogs().catch(() => toast("Impossible d'ouvrir le dossier des journaux"))}>
            <FolderOpen size={15} /> Ouvrir les journaux
          </button>
        </div>
        <p className="diag-note">
          <Layers size={14} /> Ne fonctionne qu'avec les cartes NVIDIA. Skiu Vibrance utilise l'interface officielle du pilote, sans DLL tierce.
        </p>
      </section>
    </div>
  );
}
