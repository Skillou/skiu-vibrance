import { Ban, Eye, Gamepad2, Play, Maximize, Monitor, PauseCircle, Plus, RefreshCw, Sparkles, TriangleAlert } from "lucide-react";
import { AppIcon } from "../components/AppIcon";
import { VFader } from "../components/VFader";
import { newGame } from "../lib/games";
import { RESUME, usePauseText } from "../lib/pause";
import type { GpuInfo, Patch, Runtime, Settings, Toast, WindowInfo } from "../types";

interface Props {
  settings: Settings;
  gpu: GpuInfo;
  runtime: Runtime;
  patch: Patch;
  preview: (on: boolean, game?: string | null) => void;
  retryGpu: () => void;
  toast: Toast;
}

export function VibrancePage({ settings, gpu, runtime, patch, preview, retryGpu, toast }: Props) {
  const inGame = !!runtime.activeGameName && !settings.paused;
  const activeGame = settings.games.find((g) => g.id === runtime.activeGameId);
  const previewed = settings.games.find((g) => g.id === runtime.previewGameId);
  const full = !settings.paused && !runtime.previewing ? runtime.fullscreenApp : null;
  const unknown = !settings.paused && !full && settings.suggestGames ? runtime.unknownApp : null;
  const pauseText = usePauseText(settings);
  const status = settings.paused
    ? { icon: <PauseCircle size={20} />, title: "Bascule en pause", sub: `${pauseText}. Le niveau Bureau reste appliqué partout.` }
    : runtime.previewing
      ? {
          icon: <Eye size={20} />,
          title: previewed ? `Aperçu : ${previewed.name}` : "Aperçu en cours",
          sub: previewed ? "Le niveau de ce jeu est appliqué quelques secondes." : "Le niveau Jeu est appliqué quelques secondes.",
        }
      : inGame
        ? {
            icon: full ? <Maximize size={20} /> : <Gamepad2 size={20} />,
            title: runtime.activeGameName!,
            sub: runtime.leaving
              ? "Jeu quitté — retour au niveau Bureau dans un instant."
              : full
                ? "Application en plein écran — vibrance de jeu appliquée."
                : "Jeu détecté — vibrance de jeu appliquée.",
          }
        : { icon: <Monitor size={20} />, title: "Bureau", sub: "Aucun jeu actif — vibrance de bureau." };

  const appName = (w: WindowInfo) => (w.title.trim() && w.title.trim().length <= 40 ? w.title.trim() : w.exe.replace(/\.exe$/i, ""));

  const addApp = (w: WindowInfo) => {
    const name = appName(w);
    patch((s) =>
      s.games.some((g) => !g.title && !g.folder && g.exe.toLowerCase() === w.exe.toLowerCase())
        ? {}
        : { games: [...s.games, newGame({ name, exe: w.exe, path: w.path ?? null })] },
    );
    toast(`${name} ajouté à tes jeux`);
  };

  const excludeApp = (w: WindowInfo) => {
    const exe = w.exe.toLowerCase();
    patch((s) => ({ fullscreenExclusions: s.fullscreenExclusions.includes(exe) ? s.fullscreenExclusions : [...s.fullscreenExclusions, exe] }));
    toast(`${w.exe} ne sera plus traité comme un jeu`, {
      label: "Annuler",
      run: () => patch((s) => ({ fullscreenExclusions: s.fullscreenExclusions.filter((x) => x !== exe) })),
    });
  };

  const min = gpu.minPercent;
  const max = gpu.maxPercent;

  return (
    <div className="page">
      <div className="page-head">
        <div>
          <div className="eyebrow">Vibrance numérique</div>
          <h1>Des couleurs qui s'adaptent à ce que tu joues.</h1>
        </div>
      </div>

      {!gpu.available && (
        <div className="notice warn">
          <TriangleAlert size={18} />
          <div>
            <strong>Carte NVIDIA non détectée</strong>
            <p>{gpu.error ?? "Aucun pilote NVIDIA compatible n'a répondu."} Nouvelle tentative automatique en arrière-plan.</p>
          </div>
          <button className="btn notice-btn" onClick={retryGpu}>
            <RefreshCw size={15} /> Réessayer
          </button>
        </div>
      )}

      {gpu.available && runtime.error && (
        <div className="notice warn" role="alert">
          <TriangleAlert size={18} />
          <div>
            <strong>Le pilote a refusé le changement de vibrance</strong>
            <p>{runtime.error} — nouvelle tentative automatique.</p>
          </div>
        </div>
      )}

      {unknown && (
        <div className="notice info">
          <Gamepad2 size={18} />
          <div>
            <strong>{appName(unknown)} n'est pas dans tes jeux</strong>
            <p>Vu en plein écran : ajoute-le pour qu'il reçoive ta vibrance de jeu.</p>
          </div>
          <button className="btn notice-btn" onClick={() => excludeApp(unknown)}>
            Ne plus proposer
          </button>
          <button className="btn primary notice-btn" onClick={() => addApp(unknown)}>
            <Plus size={15} /> Ajouter
          </button>
        </div>
      )}

      <section className={`glass hero${inGame || runtime.previewing ? " live" : ""}`}>
        {inGame && !runtime.previewing && (activeGame?.path || full?.path) ? (
          <AppIcon path={activeGame?.path ?? full?.path} name={runtime.activeGameName!} />
        ) : (
          <span className="hero-icon">{status.icon}</span>
        )}
        <div className="hero-text">
          <div className="eyebrow">État actuel</div>
          <h2>{status.title}</h2>
          <p>{status.sub}</p>
          {full && (
            <div className="hero-actions">
              <button className="link" onClick={() => addApp(full)}>
                <Plus size={13} /> Ajouter à mes jeux
              </button>
              <button className="link" onClick={() => excludeApp(full)}>
                <Ban size={13} /> Ce n'est pas un jeu
              </button>
            </div>
          )}
        </div>
        <div className="hero-value">
          <div className="big-number sm">
            {runtime.appliedPercent ?? "–"}
            {runtime.appliedPercent != null && <small>%</small>}
          </div>
          <span>appliqué</span>
        </div>
        {settings.paused ? (
          <button className="btn primary" onClick={() => patch(RESUME)}>
            <Play size={16} /> Reprendre
          </button>
        ) : (
          <button className={`btn ${runtime.previewing ? "primary" : ""}`} disabled={!gpu.available} onClick={() => preview(!runtime.previewing)}>
            <Sparkles size={16} />
            {runtime.previewing ? "Arrêter l'aperçu" : "Aperçu du niveau jeu"}
          </button>
        )}
      </section>

      <div className="fader-grid">
        <VFader
          title="Bureau"
          hint="Quand aucun jeu n'est au premier plan"
          icon={<Monitor size={18} />}
          value={settings.desktop}
          min={min}
          max={max}
          presets={[gpu.defaultPercent, 60, 70]}
          onChange={(v) => patch({ desktop: v })}
          disabled={!gpu.available}
          badge={!inGame && !runtime.previewing && !settings.paused ? "Actif" : null}
        />
        <VFader
          title="Jeu par défaut"
          hint="Pour tout jeu sans réglage personnalisé"
          icon={<Gamepad2 size={18} />}
          tone="warm"
          value={settings.gameDefault}
          min={min}
          max={max}
          presets={[70, 80, 90, 100]}
          onChange={(v) => patch({ gameDefault: v })}
          disabled={!gpu.available}
          badge={inGame || runtime.previewing ? "Actif" : null}
        />
      </div>
    </div>
  );
}
