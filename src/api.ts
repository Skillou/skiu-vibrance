import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import pkg from "../package.json";
import type { AppState, GpuInfo, Picked, Runtime, Settings, SettingsEvent, WindowInfo } from "./types";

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
      scope: "gameMonitor",
      restoreOnExit: true,
      closeToTray: true,
      theme: "auto",
      autoUpdate: true,
      exitDelayMs: 1500,
      fade: false,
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
    runtime: { previewing: false, appliedPercent: 55, activeGameId: null, activeGameName: null },
    rev: 0,
    autostart: false,
    version: pkg.version,
    defaultExclusions: ["chrome.exe", "msedge.exe", "firefox.exe", "vlc.exe"],
  } as AppState,
};

function demoRuntime(): Runtime {
  const s = demo.state.settings;
  const rt = demo.state.runtime;
  const g = s.games.find((x) => x.id === rt.previewGameId);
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
    return [
      { exe: "eldenring.exe", title: "ELDEN RING™", path: null },
      { exe: "RocketLeague.exe", title: "Rocket League (64-bit, DX11)", path: null },
      { exe: "Overwatch.exe", title: "Overwatch", path: null },
      { exe: "chrome.exe", title: "Skiu — Google Chrome", path: null },
    ];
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
  async onSettings(cb: (ev: SettingsEvent) => void): Promise<() => void> {
    if (!isTauri) return () => {};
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
