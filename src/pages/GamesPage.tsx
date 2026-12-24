import { ArrowDownAZ, Copy, Eye, EyeOff, Folder, FolderOpen, FolderPlus, Gamepad2, GripVertical, Library, ListChecks, Pencil, Plus, ScanSearch, Search, Trash2, TriangleAlert, X } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import { api } from "../api";
import { AppIcon } from "../components/AppIcon";
import { BulkBar } from "../components/BulkBar";
import { LibraryDialog } from "../components/LibraryDialog";
import { RuleTester } from "../components/RuleTester";
import { Segmented } from "../components/Segmented";
import { Slider } from "../components/Slider";
import { Switch } from "../components/Switch";
import { WindowPicker } from "../components/WindowPicker";
import { duplicate, folderKey, matchesQuery, newGame, plain, plural, sameExe, sameRule, sortedGames, undoGames, withoutDuplicates } from "../lib/games";
import { uid } from "../lib/uid";
import { useMissingFiles } from "../lib/useMissingFiles";
import { useReorder } from "../lib/useReorder";
import { ANY_EXE, type FoundGame, type Game, type GpuInfo, type Patch, type Runtime, type Settings, type Toast, type WindowInfo } from "../types";

interface Props {
  settings: Settings;
  gpu: GpuInfo;
  runtime: Runtime;
  patch: Patch;
  preview: (on: boolean, game?: string | null) => void;
  toast: Toast;
}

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

function RulesPanel({ game, update, onDuplicate, toast }: { game: Game; update: (p: Partial<Game>) => void; onDuplicate: () => void; toast: Toast }) {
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
      <div className="rule-foot">
        <RuleTester game={game} />
        <button className="btn sm" onClick={onDuplicate} title="Crée une copie, pour une règle proche">
          <Copy size={14} /> Dupliquer
        </button>
      </div>
    </div>
  );
}

export function GamesPage({ settings, gpu, runtime, patch, preview, toast }: Props) {
  const [adding, setAdding] = useState(false);
  const [finding, setFinding] = useState(false);
  const closeFinder = useCallback(() => setFinding(false), []);
  const [query, setQuery] = useState("");
  /** Jeux sélectionnés ; `null` hors du mode sélection. */
  const [selected, setSelected] = useState<Set<string> | null>(null);
  const [rulesOpen, setRulesOpen] = useState<string | null>(null);
  const closePicker = useCallback(() => setAdding(false), []);
  const missing = useMissingFiles(settings.games.flatMap((g) => (g.path && g.exe !== ANY_EXE ? [g.path] : [])));

  const update = (id: string, p: Partial<Game>) => patch((s) => ({ games: s.games.map((g) => (g.id === id ? { ...g, ...p } : g)) }));

  const visible = sortedGames(settings).filter((g) => matchesQuery(g, query));
  const canReorder = settings.gamesSort === "custom" && !query.trim() && !selected && settings.games.length > 1;
  const reorder = useReorder(
    visible.map((g) => g.id),
    (ids) => patch((s) => ({ games: [...s.games].sort((a, b) => ids.indexOf(a.id) - ids.indexOf(b.id)) })),
  );
  const byId = new Map(visible.map((g) => [g.id, g]));
  const shown = canReorder ? reorder.order.flatMap((id) => byId.get(id) ?? []) : visible;

  // La sélection ne porte que sur les jeux affichés : rien n'est modifié hors de la vue.
  const chosen = new Set(visible.filter((g) => selected?.has(g.id)).map((g) => g.id));
  const toggle = (id: string) =>
    setSelected((s) => {
      const next = new Set(s);
      if (!next.delete(id)) next.add(id);
      return next;
    });
  const bulk = (message: string, change: (games: Game[]) => Game[]) => {
    const before = settings.games;
    const ids = chosen;
    if (runtime.previewing && runtime.previewGameId && ids.has(runtime.previewGameId)) preview(false);
    patch((s) => ({ games: change(s.games) }));
    toast(message, { label: "Annuler", run: () => patch((s) => ({ games: undoGames(before, s.games, ids) })) });
  };

  const copy = (id: string) => {
    const copyId = uid();
    patch((s) => ({ games: duplicate(s.games, id, copyId) }));
    setRulesOpen(copyId);
    setQuery("");
    toast("Copie créée : précise son titre ou son dossier");
  };

  const addFound = (found: FoundGame[]) => {
    const games = withoutDuplicates(
      settings.games,
      found.map((f) => newGame({ name: f.name, exe: ANY_EXE, folder: f.folder, path: f.path ?? null })),
    );
    patch((s) => ({ games: [...s.games, ...games] }));
    setFinding(false);
    toast(plural(games.length, "jeu ajouté", "jeux ajoutés"));
  };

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
    patch((s) => ({ games: [...s.games, newGame({ name, exe, path: path ?? null })] }));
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

  /** Nouvel emplacement d'un jeu déplacé : sa règle de dossier suit si elle ne le contient plus. */
  const relocate = async (g: Game) => {
    try {
      const p = await api.pickExe();
      if (!p) return;
      const inFolder = !g.folder || folderKey(p.path).startsWith(`${folderKey(g.folder)}\\`);
      const moved: Game = { ...g, exe: p.exe, path: p.path, folder: inFolder ? g.folder : parentDir(p.path) };
      if (settings.games.some((x) => x.id !== g.id && sameRule(x, moved))) {
        toast("Ce jeu est déjà dans la liste");
        return;
      }
      update(g.id, { exe: moved.exe, path: moved.path, folder: moved.folder });
      toast(`Nouvel emplacement enregistré pour ${g.name}`);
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
      patch((s) => ({ games: [...s.games, newGame({ name, exe: ANY_EXE, folder })] }));
      setAdding(false);
      toast(`Dossier ${name} ajouté : tous ses programmes recevront ce niveau`);
    } catch {
      toast("Impossible d'ouvrir le sélecteur de dossiers");
    }
  };

  const known = new Set(settings.games.filter(plain).map((g) => g.exe.toLowerCase()));
  return (
    <div className="page">
      <div className="page-head">
        <div>
          <div className="eyebrow">Bibliothèque · {settings.games.length} jeu{settings.games.length > 1 ? "x" : ""}</div>
          <h1>Tes jeux</h1>
        </div>
        <div className="btn-row">
          <button className="btn" onClick={() => setFinding(true)}>
            <Library size={16} /> Trouver mes jeux
          </button>
          <button className="btn primary" onClick={() => setAdding(true)}>
            <Plus size={16} /> Ajouter un jeu
          </button>
        </div>
      </div>

      {settings.games.length > 1 && (
        <div className="games-tools">
          <label className="search">
            <Search size={15} />
            <input value={query} onChange={(e) => setQuery(e.target.value)} placeholder="Rechercher un jeu" aria-label="Rechercher un jeu" />
            {query && (
              <button className="search-clear" onClick={() => setQuery("")} aria-label="Effacer la recherche">
                <X size={14} />
              </button>
            )}
          </label>
          <Segmented
            label="Ordre des jeux"
            value={settings.gamesSort}
            onChange={(gamesSort) => patch({ gamesSort })}
            options={[
              { value: "custom", label: "Mon ordre", icon: <GripVertical size={14} /> },
              { value: "name", label: "Nom", icon: <ArrowDownAZ size={14} /> },
            ]}
          />
          <button className={`btn${selected ? " primary" : ""}`} aria-pressed={!!selected} onClick={() => setSelected(selected ? null : new Set())}>
            <ListChecks size={16} /> Sélectionner
          </button>
        </div>
      )}

      {selected && settings.games.length > 0 && (
        <BulkBar
          count={chosen.size}
          allOn={visible.length > 0 && chosen.size === visible.length}
          gpu={gpu}
          initial={settings.gameDefault}
          onAll={() => setSelected(chosen.size === visible.length ? new Set() : new Set(visible.map((g) => g.id)))}
          onChange={(p, done) => bulk(done, (games) => games.map((g) => (chosen.has(g.id) ? { ...g, ...p } : g)))}
          onRemove={() => {
            bulk(plural(chosen.size, "jeu retiré", "jeux retirés"), (games) => games.filter((g) => !chosen.has(g.id)));
            setSelected(null);
          }}
          onClose={() => setSelected(null)}
        />
      )}

      {settings.games.length === 0 ? (
        <div className="glass empty">
          <Gamepad2 size={34} />
          <h3>Aucun jeu pour l'instant</h3>
          <p>Ajoute un jeu pour lui donner son propre niveau de vibrance, ou laisse le niveau par défaut s'appliquer.</p>
          <button className="btn primary" onClick={() => setFinding(true)}>
            <Library size={16} /> Trouver mes jeux
          </button>
        </div>
      ) : (
        <div className="game-list" ref={reorder.list}>
          {shown.length === 0 && <div className="sheet-empty">Aucun jeu ne correspond à « {query.trim()} ».</div>}
          {shown.map((g) => {
            const active = runtime.activeGameId === g.id && !settings.paused;
            const previewing = runtime.previewing && runtime.previewGameId === g.id;
            const custom = g.percent != null;
            const value = g.percent ?? settings.gameDefault;
            const open = rulesOpen === g.id;
            const ruled = !!(g.title || g.folder);
            // À règle égale, le premier jeu de la liste l'emporte : la copie n'agirait jamais.
            const twin = settings.games.slice(0, settings.games.findIndex((x) => x.id === g.id)).find((x) => sameRule(x, g));
            const lost = !active && !!g.path && g.exe !== ANY_EXE && missing.has(g.path);
            return (
              <article
                key={g.id}
                data-id={g.id}
                className={`glass game${active || previewing ? " active" : ""}${g.enabled ? "" : " off"}${open ? " open" : ""}${reorder.dragging === g.id ? " dragging" : ""}`}
              >
                {selected && <input type="checkbox" checked={chosen.has(g.id)} onChange={() => toggle(g.id)} aria-label={`Sélectionner ${g.name}`} />}
                {canReorder && (
                  <button className="grip" {...reorder.handle(g.id)} aria-label={`Déplacer ${g.name} (flèches haut et bas)`} title="Glisser pour déplacer">
                    <GripVertical size={16} />
                  </button>
                )}
                {g.exe === ANY_EXE && !g.path ? (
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
                  {twin && (
                    <div className="game-lost">
                      <TriangleAlert size={12} /> Même règle que {twin.name}
                    </div>
                  )}
                  {lost && (
                    <div className="game-lost" title={`Introuvable : ${g.path}`}>
                      <TriangleAlert size={12} /> Fichier introuvable
                      <button className="link" onClick={() => relocate(g)} aria-label={`Choisir le nouvel emplacement de ${g.name}`}>
                        Localiser…
                      </button>
                    </div>
                  )}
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
                {open && <RulesPanel game={g} update={(p) => update(g.id, p)} onDuplicate={() => copy(g.id)} toast={toast} />}
              </article>
            );
          })}
        </div>
      )}

      {finding && <LibraryDialog onAdd={addFound} onClose={closeFinder} />}

      {adding && (
        <WindowPicker
          title="Ajouter un jeu"
          hint="Lance ton jeu, puis choisis-le dans la liste des fenêtres ouvertes."
          empty="Aucune fenêtre disponible. Lance ton jeu puis actualise, ou utilise « Parcourir »."
          hidden={known}
          onPick={(w) => add(displayName(w), w.exe, w.path)}
          onClose={closePicker}
          footer={
            <>
              <button className="btn" onClick={addFolder} title="Tous les programmes d'un dossier (ex. ta bibliothèque Steam)">
                <FolderPlus size={16} /> Ajouter un dossier…
              </button>
              <button className="btn" onClick={browse}>
                <FolderOpen size={16} /> Parcourir un .exe…
              </button>
            </>
          }
        />
      )}
    </div>
  );
}
