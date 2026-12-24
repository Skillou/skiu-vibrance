import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { getCurrentWindow } from "@tauri-apps/api/window";
import pkg from "../package.json";
import { folderKey } from "./lib/games";
import {
  ANY_EXE,
  type AppState,
  type BackupInfo,
  type Dropped,
  type FileDrop,
  type Game,
  type GpuInfo,
  type LauncherScan,
  type Picked,
  type RefusedHotkeys,
  type RuleTest,
  type Runtime,
  type Settings,
  type SettingsEvent,
  type WindowInfo,
} from "./types";

export const isTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

/* ------------------------------------------------------------------ */
/* Mode démo (navigateur) : permet de tester l'interface sans Windows. */
/* ------------------------------------------------------------------ */
const demo = {
  state: {
    settings: {
      desktop: 55,
      gameDefault: 80,
      paused: false,
      pauseUntil: null,
      pauseUntilRestart: false,
      gamesSort: "custom",
      scope: "gameMonitor",
      restoreOnExit: true,
      closeToTray: true,
      theme: "auto",
      autoUpdate: true,
      exitDelayMs: 1500,
      fade: false,
      fadeMs: 500,
      suggestGames: true,
      hotkeys: { enabled: false, pause: "Ctrl+Shift+F9", up: "Ctrl+Shift+F11", down: "Ctrl+Shift+F10" },
      fullscreenAuto: false,
      fullscreenExclusions: ["chrome.exe", "msedge.exe", "firefox.exe", "vlc.exe"],
      games: [
        { id: "1", name: "Counter-Strike 2", exe: "cs2.exe", percent: 100, enabled: true },
        { id: "2", name: "VALORANT", exe: "VALORANT-Win64-Shipping.exe", percent: 90, enabled: true },
        { id: "3", name: "Apex Legends", exe: "r5apex.exe", percent: null, enabled: true },
        { id: "4", name: "Cyberpunk 2077", exe: "Cyberpunk2077.exe", path: String.raw`D:\Jeux\Cyberpunk 2077\Cyberpunk2077.exe`, percent: 70, enabled: false },
        { id: "5", name: "Minecraft", exe: "javaw.exe", title: "Minecraft", percent: 85, enabled: true },
        { id: "6", name: "Steam", exe: "*", folder: String.raw`D:\Steam\steamapps\common`, percent: null, enabled: true },
      ],
    },
    gpu: {
      available: true,
      name: "NVIDIA GeForce RTX 4070",
      api: "NVAPI · DVC étendu",
      minPercent: 0,
      maxPercent: 100,
      defaultPercent: 50,
      displays: 2,
      error: null,
    },
    runtime: {
      previewing: false,
      appliedPercent: 55,
      activeGameId: null,
      activeGameName: null,
      unknownApp: { exe: "HadesII.exe", title: "Hades II", path: null },
    },
    rev: 0,
    autostart: false,
    version: pkg.version,
    defaultExclusions: ["chrome.exe", "msedge.exe", "firefox.exe", "vlc.exe"],
  } as AppState,
};

const demoWindows: WindowInfo[] = [
  { exe: "eldenring.exe", title: "ELDEN RING™", path: String.raw`D:\Jeux\ELDEN RING\eldenring.exe` },
  { exe: "RocketLeague.exe", title: "Rocket League (64-bit, DX11)", path: null },
  { exe: "Overwatch.exe", title: "Overwatch", path: null },
  { exe: "javaw.exe", title: "Minecraft 1.21", path: String.raw`C:\Java\javaw.exe` },
  { exe: "chrome.exe", title: "Skiu — Google Chrome", path: null },
];
const demoBackups: { info: BackupInfo; settings: Settings }[] = [];
let demoSettings: (ev: SettingsEvent) => void = () => {};

/** Réglages remplacés par le « moteur » de démonstration (import, sauvegarde). */
function demoReplace(settings: Settings) {
  const old = demo.state.settings;
  demoBackups.unshift({ info: { savedAt: Date.now(), games: old.games.length, desktop: old.desktop, gameDefault: old.gameDefault }, settings: old });
  demo.state.settings = structuredClone(settings);
  demo.state.rev++;
  demoSettings({ settings: structuredClone(settings), rev: demo.state.rev });
}

function demoRuntime(): Runtime {
  const s = demo.state.settings;
  const rt = demo.state.runtime;
  const g = s.games.find((x) => x.id === rt.previewGameId);
  const u = rt.unknownApp;
  if (u && (s.fullscreenExclusions.includes(u.exe.toLowerCase()) || s.games.some((x) => x.exe === u.exe))) rt.unknownApp = null;
  return { ...rt, appliedPercent: rt.previewing ? (g?.percent ?? s.gameDefault) : s.desktop };
}

const iconCache = new Map<string, Promise<string | null>>();

const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

export const api = {
  async getState(): Promise<AppState> {
    if (isTauri) return invoke<AppState>("get_state");
    await sleep(60);
    return structuredClone({ ...demo.state, runtime: demoRuntime() });
  },
  /** `rev` : dernière révision du moteur reçue, pour qu'une copie périmée n'annule pas une pause. */
  async updateSettings(settings: Settings, rev: number): Promise<Runtime> {
    if (isTauri) return invoke<Runtime>("update_settings", { settings, rev });
    demo.state.settings = structuredClone(settings);
    return demoRuntime();
  },
  /** Aperçu du niveau Jeu par défaut, ou de celui du jeu `game` (identifiant). */
  async setPreview(on: boolean, game?: string | null): Promise<Runtime> {
    if (isTauri) return invoke<Runtime>("set_preview", { on, game: game ?? null });
    demo.state.runtime.previewing = on;
    demo.state.runtime.previewGameId = on ? (game ?? null) : null;
    return demoRuntime();
  },
  /** Nouvelle tentative de connexion au pilote NVIDIA. */
  async retryGpu(): Promise<GpuInfo> {
    if (isTauri) return invoke<GpuInfo>("retry_gpu");
    await sleep(400);
    return demo.state.gpu;
  },
  /** Avant (`true`) ou après l'échec (`false`) de l'installation d'une mise à jour. */
  async prepareUpdate(on: boolean): Promise<Runtime> {
    if (isTauri) return invoke<Runtime>("prepare_update", { on });
    return demoRuntime();
  },
  /** Montre la fenêtre pour annoncer une mise à jour ; `false` si un jeu est en cours. */
  async announceUpdate(): Promise<boolean> {
    if (isTauri) return invoke<boolean>("announce_update");
    return true;
  },
  /** Rapport texte (version, pilote, écrans, réglages, journal) à copier pour demander de l'aide. */
  async diagnostic(): Promise<string> {
    if (isTauri) return invoke<string>("diagnostic");
    return `Skiu Vibrance ${pkg.version} (mode démo)`;
  },
  async openLogs(): Promise<void> {
    if (isTauri) return invoke<void>("open_logs");
  },
  async listWindows(): Promise<WindowInfo[]> {
    if (isTauri) return invoke<WindowInfo[]>("list_windows");
    await sleep(120);
    return demoWindows;
  },
  /** Fenêtres ouvertes reconnues par la règle de `game`, ou critère qui les écarte. */
  async testRule(game: Game): Promise<RuleTest> {
    if (isTauri) return invoke<RuleTest>("test_rule", { game });
    const exe = demoWindows.filter((w) => game.exe === ANY_EXE || w.exe.toLowerCase() === game.exe.toLowerCase());
    if (!exe.length) return { matches: [], blocker: "program", near: [] };
    const title = exe.filter((w) => !game.title || w.title.toLowerCase().includes(game.title.toLowerCase()));
    if (!title.length) return { matches: [], blocker: "title", near: exe };
    const matches = title.filter((w) => !game.folder || w.path?.toLowerCase().startsWith(`${folderKey(game.folder)}\\`));
    return matches.length ? { matches, near: [] } : { matches, blocker: "folder", near: title };
  },
  /** Jeux installés, par lanceur présent sur le PC. */
  async scanLibrary(): Promise<LauncherScan[]> {
    if (isTauri) return invoke<LauncherScan[]>("scan_library");
    await sleep(300);
    const q = new URLSearchParams(location.search).get("scan");
    if (q === "none") return [];
    if (q === "empty") return [{ launcher: "Steam", games: [] }];
    const dir = String.raw`D:\Steam\steamapps\common`;
    const known = (folder: string) => demo.state.settings.games.some((g) => folderKey(g.folder ?? "") === folderKey(folder));
    const found = (name: string, folder: string) => ({ name, folder, path: null, known: known(folder) });
    return [
      { launcher: "Steam", games: [found("Hades II", `${dir}\\Hades II`), found("Hollow Knight", `${dir}\\Hollow Knight`)] },
      { launcher: "Epic Games", games: [found("Fortnite", String.raw`D:\Epic\Fortnite`)] },
      { launcher: "GOG", games: [], error: "illisible" },
    ];
  },
  /** Programmes désignés par des fichiers déposés (.exe ou raccourci). */
  async resolveDrop(paths: string[]): Promise<Dropped[]> {
    if (isTauri) return invoke<Dropped[]>("resolve_drop", { paths });
    return paths.map((path) => {
      const file = path.split("\\").pop()!;
      return /\.exe$/i.test(file) ? { file, game: { name: file.slice(0, -4), exe: file, path } } : { file, error: /\.url$/i.test(file) ? "launcher" : "type" };
    });
  },
  /** Raccourcis globaux refusés par Windows. */
  async refusedHotkeys(): Promise<RefusedHotkeys> {
    if (isTauri) return invoke<RefusedHotkeys>("refused_hotkeys");
    return { pause: false, up: true, down: false };
  },
  /** `false` si l'utilisateur annule. */
  async exportSettings(): Promise<boolean> {
    if (isTauri) return invoke<boolean>("export_to_file");
    return true;
  },
  /** Lit un fichier de réglages sans l'appliquer ; `null` si l'utilisateur annule. */
  async pickImport(): Promise<Settings | null> {
    if (isTauri) return invoke<Settings | null>("pick_import");
    if (new URLSearchParams(location.search).get("import") === "bad") throw new Error("invalide");
    return { ...structuredClone(demo.state.settings), desktop: 62, games: demo.state.settings.games.slice(0, 2) };
  },
  async applyImport(settings: Settings): Promise<void> {
    if (isTauri) return invoke<void>("apply_import", { settings });
    demoReplace(settings);
  },
  async backups(): Promise<BackupInfo[]> {
    if (isTauri) return invoke<BackupInfo[]>("backups");
    return demoBackups.map((b) => b.info);
  },
  async restoreBackup(savedAt: number): Promise<void> {
    if (isTauri) return invoke<void>("restore_backup", { savedAt });
    const b = demoBackups.find((x) => x.info.savedAt === savedAt);
    if (b) demoReplace(b.settings);
  },
  async pickExe(): Promise<Picked | null> {
    if (isTauri) return invoke<Picked | null>("pick_exe");
    return { name: "Fortnite", exe: "FortniteClient-Win64-Shipping.exe", path: "C:\\Games\\Fortnite" };
  },
  /** Choix d'un dossier de jeux (tous les programmes qu'il contient). */
  async pickFolder(): Promise<string | null> {
    if (isTauri) return invoke<string | null>("pick_folder");
    return String.raw`D:\Jeux\Epic Games`;
  },
  /** Icône d'un .exe en data URL PNG (mise en cache : une seule extraction par chemin). */
  exeIcon(path: string): Promise<string | null> {
    const key = path.toLowerCase();
    let p = iconCache.get(key);
    if (!p) {
      p = isTauri ? invoke<string | null>("exe_icon", { path }).catch(() => null) : Promise.resolve(null);
      iconCache.set(key, p);
    }
    return p;
  },
  /** Parmi `paths`, les fichiers qui n'existent plus. */
  async missingFiles(paths: string[]): Promise<string[]> {
    if (isTauri) return invoke<string[]>("missing_files", { paths });
    return paths.filter((p) => p.includes("Cyberpunk"));
  },
  async setAutostart(enabled: boolean): Promise<boolean> {
    if (isTauri) return invoke<boolean>("set_autostart", { enabled });
    demo.state.autostart = enabled;
    return enabled;
  },
  async onRuntime(cb: (r: Runtime) => void): Promise<() => void> {
    if (!isTauri) return () => {};
    return listen<Runtime>("runtime", (e) => cb(e.payload));
  },
  async onCheckUpdate(cb: () => void): Promise<() => void> {
    if (!isTauri) return () => {};
    return listen("check-update", () => cb());
  },
  async onHotkeys(cb: (r: RefusedHotkeys) => void): Promise<() => void> {
    if (!isTauri) return () => {};
    return listen<RefusedHotkeys>("hotkeys", (e) => cb(e.payload));
  },
  async onFileDrop(cb: (ev: FileDrop) => void): Promise<() => void> {
    if (!isTauri) {
      const on = (e: Event) => cb((e as CustomEvent<FileDrop>).detail);
      window.addEventListener("demo-drop", on);
      return () => window.removeEventListener("demo-drop", on);
    }
    return getCurrentWebview().onDragDropEvent(({ payload: p }) => cb(p.type === "drop" ? { type: "drop", paths: p.paths } : { type: p.type === "leave" ? "leave" : "over" }));
  },
  async onSettings(cb: (ev: SettingsEvent) => void): Promise<() => void> {
    if (!isTauri) {
      demoSettings = cb;
      return () => {};
    }
    return listen<SettingsEvent>("settings", (e) => cb(e.payload));
  },
  /** Pilote rechargé (connecté après le démarrage, ou après une mise à jour du pilote). */
  async onGpu(cb: (g: GpuInfo) => void): Promise<() => void> {
    if (!isTauri) return () => {};
    return listen<GpuInfo>("gpu", (e) => cb(e.payload));
  },
  /** Échec (message) ou retour à la normale (null) de l'enregistrement des réglages. */
  async onSaveError(cb: (error: string | null) => void): Promise<() => void> {
    if (!isTauri) return () => {};
    return listen<string | null>("save-error", (e) => cb(e.payload));
  },
};

export const win = {
  minimize: () => (isTauri ? getCurrentWindow().minimize() : undefined),
  toggleMaximize: () => (isTauri ? getCurrentWindow().toggleMaximize() : undefined),
  close: () => (isTauri ? getCurrentWindow().close() : undefined),
};
