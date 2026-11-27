import { Eye, EyeOff, Folder, FolderOpen, FolderPlus, Gamepad2, Pencil, Plus, ScanSearch, Search, Trash2, X } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { api } from "../api";
import { AppIcon } from "../components/AppIcon";
import { Slider } from "../components/Slider";
import { Switch } from "../components/Switch";
import { uid } from "../lib/uid";
import { ANY_EXE, type Game, type GpuInfo, type Patch, type Runtime, type Settings, type Toast, type WindowInfo } from "../types";

interface Props {
  settings: Settings;
  gpu: GpuInfo;
  runtime: Runtime;
  patch: Patch;
  preview: (on: boolean, game?: string | null) => void;
  toast: Toast;
}

const sameExe = (a: string, b: string) => a.toLowerCase() === b.toLowerCase();

/** Règle simple : le programme seul, sans condition de titre ni de dossier. */
const plain = (g: Game) => !g.title && !g.folder && g.exe !== ANY_EXE;

/** Nom lisible pour une fenêtre : son titre s'il est court, sinon le nom du fichier. */
const displayName = (w: WindowInfo) => {
  const t = w.title.trim();
  return t.length > 0 && t.length < 40 ? t : w.exe.replace(/\.exe$/i, "");
};

/** Dossier contenant un fichier (`C:\Jeux\x.exe` → `C:\Jeux`). */
const parentDir = (path: string) => {
  const i = Math.max(path.lastIndexOf("\\"), path.lastIndexOf("/"));
  return i > 0 ? path.slice(0, i) : null;
};

const lastSegment = (path: string) => path.split(/[\\/]/).filter(Boolean).pop() ?? path;

/** Résumé de la règle de détection, affiché sous le nom du jeu. */
function ruleText(g: Game) {
  const parts = [g.exe === ANY_EXE ? "Tout programme" : g.exe];
  if (g.folder) parts.push(`dans ${g.folder}`);
  if (g.title) parts.push(`titre « ${g.title} »`);
  return parts.join(" · ");
}

function GameName({ name, onRename }: { name: string; onRename: (n: string) => void }) {
  const [editing, setEditing] = useState(false);
  const [draft, setDraft] = useState(name);

  const commit = () => {
    setEditing(false);
    const n = draft.trim();
    if (n && n !== name) onRename(n);
  };

  if (editing) {
    return (
      <input
        className="name-input"
        autoFocus
        value={draft}
        maxLength={60}
        onChange={(e) => setDraft(e.target.value)}
        onBlur={commit}
        onKeyDown={(e) => {
          if (e.key === "Enter") commit();
          else if (e.key === "Escape") {
            e.stopPropagation();
            setEditing(false);
          }
        }}
        aria-label="Nom du jeu"
      />
    );
  }
  return (
    <button
      className="name-btn"
      title="Renommer"
      onClick={() => {
        setDraft(name);
        setEditing(true);
      }}
    >
      <h3>{name}</h3>
      <Pencil size={12} />
    </button>
  );
}

/** Champ validé à la sortie (ou Entrée) : une valeur intermédiaire n'est jamais envoyée. */
function RuleInput({ value, placeholder, label, onCommit }: { value: string; placeholder: string; label: string; onCommit: (v: string) => void }) {
  const [draft, setDraft] = useState(value);
  useEffect(() => setDraft(value), [value]);
  const commit = () => {
    if (draft.trim() !== value) onCommit(draft.trim());
  };
  return (
    <input
      className="rule-input"
      value={draft}
      placeholder={placeholder}
      aria-label={label}
      onChange={(e) => setDraft(e.target.value)}
      onBlur={commit}
      onKeyDown={(e) => {
        if (e.key === "Enter") commit();
        else if (e.key === "Escape") {
          e.stopPropagation();
          setDraft(value);
        }
      }}
    />
  );
}

function RulesPanel({ game, update, toast }: { game: Game; update: (p: Partial<Game>) => void; toast: Toast }) {
  const anyExe = game.exe === ANY_EXE;
  const gameDir = game.path ? parentDir(game.path) : null;

  const setFolder = (folder: string) => {
    // Une règle « tout programme » sans dossier ni titre engloberait tout : refusée.
    if (anyExe && !folder && !game.title) {
      toast("Ce jeu est défini par son dossier : il ne peut pas rester vide");
      return;
    }
    update({ folder: folder || null });
  };

  const browse = async () => {
    try {
      const dir = await api.pickFolder();
      if (dir) setFolder(dir);
    } catch {
      toast("Impossible d'ouvrir le sélecteur de dossiers");
    }
  };

  return (
    <div className="rules">
      <label className="rule-field">
        <span>
          <strong>Titre de la fenêtre contient</strong>
          <small>Pour un programme générique (javaw.exe, launcher.exe…) qui lance plusieurs jeux.</small>
        </span>
        <RuleInput
          value={game.title ?? ""}
          placeholder="ex. Minecraft"
          label={`Titre de fenêtre pour ${game.name}`}
          onCommit={(title) => {
            if (anyExe && !title && !game.folder) {
              toast("Ce jeu est défini par son titre : il ne peut pas rester vide");
              return;
            }
            update({ title: title || null });
          }}
        />
      </label>
      <div className="rule-field">
        <span>
          <strong>{anyExe ? "Dossier des jeux" : "Seulement depuis ce dossier"}</strong>
          <small>
            {anyExe ? "Tout programme lancé depuis ce dossier (ou un sous-dossier) reçoit ce niveau." : "Distingue deux programmes du même nom installés à des endroits différents."}
          </small>
        </span>
        <div className="rule-row">
          <RuleInput value={game.folder ?? ""} placeholder={String.raw`ex. D:\Jeux`} label={`Dossier pour ${game.name}`} onCommit={setFolder} />
          {!anyExe && gameDir && game.folder !== gameDir && (
            <button className="btn sm" onClick={() => setFolder(gameDir)} title={gameDir}>
              <Folder size={14} /> Dossier du jeu
            </button>
          )}
          <button className="btn sm" onClick={browse}>
            <FolderOpen size={14} /> Parcourir…
          </button>
        </div>
      </div>
    </div>
  );
}

export function GamesPage({ settings, gpu, runtime, patch, preview, toast }: Props) {
  const [adding, setAdding] = useState(false);
  const [wins, setWins] = useState<WindowInfo[] | null>(null);
  const [query, setQuery] = useState("");
  const [rulesOpen, setRulesOpen] = useState<string | null>(null);
  const searchRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    if (!adding) return;
    setWins(null);
    setQuery("");
    api.listWindows().then(setWins).catch(() => setWins([]));
    const onKey = (e: KeyboardEvent) => e.key === "Escape" && setAdding(false);
    window.addEventListener("keydown", onKey);
    requestAnimationFrame(() => searchRef.current?.focus());
    return () => window.removeEventListener("keydown", onKey);
  }, [adding]);

  const update = (id: string, p: Partial<Game>) => patch((s) => ({ games: s.games.map((g) => (g.id === id ? { ...g, ...p } : g)) }));

  const remove = (g: Game) => {
    const index = settings.games.findIndex((x) => x.id === g.id);
    if (runtime.previewing && runtime.previewGameId === g.id) preview(false);
    patch((s) => ({ games: s.games.filter((x) => x.id !== g.id) }));
    toast(`${g.name} retiré`, {
      label: "Annuler",
      // Le jeu reprend sa place, avec son niveau et son nom, sauf s'il a été rajouté entre-temps.
      run: () =>
        patch((s) => {
          if (s.games.some((x) => x.id === g.id || (plain(g) && plain(x) && sameExe(x.exe, g.exe)))) return {};
          const games = [...s.games];
          games.splice(Math.min(Math.max(index, 0), games.length), 0, g);
          return { games };
        }),
    });
  };

  const add = (name: string, exe: string, path?: string | null) => {
    if (settings.games.some((g) => plain(g) && sameExe(g.exe, exe))) {
      toast("Ce jeu est déjà dans la liste");
      return;
    }
    patch((s) => ({ games: [...s.games, { id: uid(), name, exe, path: path ?? null, percent: null, enabled: true }] }));
    setAdding(false);
    toast(`${name} ajouté`);
  };

  const browse = async () => {
    try {
      const p = await api.pickExe();
      if (p) add(p.name, p.exe, p.path);
    } catch {
      toast("Impossible d'ouvrir le sélecteur de fichiers");
    }
  };

  const addFolder = async () => {
    try {
      const folder = await api.pickFolder();
      if (!folder) return;
      const key = folder.replace(/[\\/]+$/, "").toLowerCase();
      if (settings.games.some((g) => g.exe === ANY_EXE && !g.title && g.folder?.replace(/[\\/]+$/, "").toLowerCase() === key)) {
        toast("Ce dossier est déjà dans la liste");
        return;
      }
      const name = lastSegment(folder);
      patch((s) => ({ games: [...s.games, { id: uid(), name, exe: ANY_EXE, folder, path: null, percent: null, enabled: true }] }));
      setAdding(false);
      toast(`Dossier ${name} ajouté : tous ses programmes recevront ce niveau`);
    } catch {
      toast("Impossible d'ouvrir le sélecteur de dossiers");
    }
  };

  const known = new Set(settings.games.filter(plain).map((g) => g.exe.toLowerCase()));
  const q = query.trim().toLowerCase();
  const candidates = (wins ?? []).filter(
    (w) => !known.has(w.exe.toLowerCase()) && (!q || w.exe.toLowerCase().includes(q) || w.title.toLowerCase().includes(q)),
  );

  return (
    <div className="page">
      <div className="page-head">
        <div>
          <div className="eyebrow">Bibliothèque · {settings.games.length} jeu{settings.games.length > 1 ? "x" : ""}</div>
          <h1>Tes jeux</h1>
        </div>
        <button className="btn primary" onClick={() => setAdding(true)}>
          <Plus size={16} /> Ajouter un jeu
        </button>
      </div>

      {settings.games.length === 0 ? (
        <div className="glass empty">
          <Gamepad2 size={34} />
          <h3>Aucun jeu pour l'instant</h3>
          <p>Ajoute un jeu pour lui donner son propre niveau de vibrance, ou laisse le niveau par défaut s'appliquer.</p>
          <button className="btn primary" onClick={() => setAdding(true)}>
            <Plus size={16} /> Ajouter un jeu
          </button>
        </div>
      ) : (
        <div className="game-list">
          {settings.games.map((g) => {
            const active = runtime.activeGameId === g.id && !settings.paused;
            const previewing = runtime.previewing && runtime.previewGameId === g.id;
            const custom = g.percent != null;
            const value = g.percent ?? settings.gameDefault;
            const open = rulesOpen === g.id;
            const ruled = !!(g.title || g.folder);
            return (
              <article key={g.id} className={`glass game${active || previewing ? " active" : ""}${g.enabled ? "" : " off"}${open ? " open" : ""}`}>
                {g.exe === ANY_EXE ? (
                  <span className="game-logo folder">
                    <Folder size={20} />
                  </span>
                ) : (
                  <AppIcon path={g.path} name={g.name} />
                )}
                <div className="game-main">
                  <div className="game-title">
                    <GameName name={g.name} onRename={(name) => update(g.id, { name })} />
                    {active && <span className="live-badge">{runtime.leaving ? "Retour…" : "En jeu"}</span>}
                    {previewing && <span className="live-badge">Aperçu</span>}
                  </div>
                  <code title={g.path ?? ruleText(g)}>{ruleText(g)}</code>
                </div>
                <div className="game-slider">
                  <Slider
                    value={value}
                    min={gpu.minPercent}
                    max={gpu.maxPercent}
                    onChange={(v) => update(g.id, { percent: v })}
                    label={`Vibrance ${g.name}`}
                    tone="warm"
                    disabled={!g.enabled}
                  />
                  <div className="game-val">
                    <strong>{value}%</strong>
                    {custom ? (
                      <button className="link" onClick={() => update(g.id, { percent: null })}>
                        Réinitialiser
                      </button>
                    ) : (
                      <span>par défaut</span>
                    )}
                  </div>
                </div>
                <button
                  className={`round ghost tool${previewing ? " on" : ""}`}
                  onClick={() => preview(!previewing, g.id)}
                  disabled={!gpu.available || settings.paused}
                  aria-label={previewing ? "Arrêter l'aperçu" : `Aperçu du niveau de ${g.name}`}
                  aria-pressed={previewing}
                  title={previewing ? "Arrêter l'aperçu" : "Aperçu de ce niveau"}
                >
                  {previewing ? <EyeOff size={16} /> : <Eye size={16} />}
                </button>
                <button
                  className={`round ghost tool${open || ruled ? " on" : ""}`}
                  onClick={() => setRulesOpen(open ? null : g.id)}
                  aria-expanded={open}
                  aria-label={`Règles de détection de ${g.name}`}
                  title="Règles de détection (titre, dossier)"
                >
                  <ScanSearch size={16} />
                </button>
                <Switch on={g.enabled} onChange={(v) => update(g.id, { enabled: v })} label={`Activer ${g.name}`} />
                <button className="round ghost" onClick={() => remove(g)} aria-label={`Supprimer ${g.name}`} title="Supprimer">
                  <Trash2 size={16} />
                </button>
                {open && <RulesPanel game={g} update={(p) => update(g.id, p)} toast={toast} />}
              </article>
            );
          })}
        </div>
      )}

      {adding && (
        <div className="scrim" onMouseDown={() => setAdding(false)}>
          <div className="glass sheet" role="dialog" aria-modal="true" aria-label="Ajouter un jeu" onMouseDown={(e) => e.stopPropagation()}>
            <header>
              <div>
                <h3>Ajouter un jeu</h3>
                <p>Lance ton jeu, puis choisis-le dans la liste des fenêtres ouvertes.</p>
              </div>
              <button className="round ghost" onClick={() => setAdding(false)} aria-label="Fermer">
                <X size={16} />
              </button>
            </header>
            <label className="search">
              <Search size={15} />
              <input
                ref={searchRef}
                value={query}
                onChange={(e) => setQuery(e.target.value)}
                placeholder="Filtrer par nom ou par .exe"
                onKeyDown={(e) => {
                  if (e.key === "Enter" && candidates.length === 1) add(displayName(candidates[0]), candidates[0].exe, candidates[0].path);
                }}
              />
            </label>
            <div className="sheet-list">
              {wins === null && <div className="sheet-empty">Recherche des fenêtres…</div>}
              {wins !== null && candidates.length === 0 && (
                <div className="sheet-empty">{q ? "Aucune fenêtre ne correspond." : "Aucune fenêtre disponible. Utilise « Parcourir »."}</div>
              )}
              {candidates.map((w) => (
                <button key={w.exe} className="sheet-row" onClick={() => add(displayName(w), w.exe, w.path)}>
                  <AppIcon path={w.path} name={w.exe} small />
                  <span className="sheet-row-text">
                    <strong>{w.title || w.exe}</strong>
                    <code>{w.exe}</code>
                  </span>
                  <Plus size={16} />
                </button>
              ))}
            </div>
            <footer>
              <button className="btn" onClick={addFolder} title="Tous les programmes d'un dossier (ex. ta bibliothèque Steam)">
                <FolderPlus size={16} /> Ajouter un dossier…
              </button>
              <button className="btn" onClick={browse}>
                <FolderOpen size={16} /> Parcourir un .exe…
              </button>
            </footer>
          </div>
        </div>
      )}
    </div>
  );
}
