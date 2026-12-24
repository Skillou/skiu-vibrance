export type Scope = "all" | "gameMonitor";
export type Theme = "auto" | "light" | "dark";

export interface Game {
  id: string;
  name: string;
  exe: string;
  path?: string | null;
  percent?: number | null;
  enabled: boolean;
  /** Le titre de la fenêtre doit contenir ce texte (jeux lancés par javaw.exe…). */
  title?: string | null;
  /** Le programme doit se trouver dans ce dossier. Avec `exe = "*"` : tout le dossier. */
  folder?: string | null;
}

/** `exe` d'une règle « tous les programmes d'un dossier ». */
export const ANY_EXE = "*";

export interface Settings {
  desktop: number;
  gameDefault: number;
  games: Game[];
  paused: boolean;
  scope: Scope;
  restoreOnExit: boolean;
  closeToTray: boolean;
  theme: Theme;
  autoUpdate: boolean;
  /** Délai avant le retour au niveau Bureau quand le jeu quitte le premier plan (ms). */
  exitDelayMs: number;
  /** Passage progressif d'un niveau à l'autre. */
  fade: boolean;
  /** Toute application en plein écran reçoit le niveau Jeu. */
  fullscreenAuto: boolean;
  fullscreenExclusions: string[];
}

/** Modifie les réglages : valeurs directes, ou calculées à partir des réglages les plus récents. */
export type Patch = (p: Partial<Settings> | ((current: Settings) => Partial<Settings>)) => void;

export interface ToastAction {
  label: string;
  run: () => void;
}
export type Toast = (message: string, action?: ToastAction) => void;

export interface GpuInfo {
  available: boolean;
  name: string;
  api: string;
  minPercent: number;
  maxPercent: number;
  defaultPercent: number;
  displays: number;
  error?: string | null;
}

export interface Runtime {
  activeGameId?: string | null;
  activeGameName?: string | null;
  previewing: boolean;
  /** Jeu dont l'aperçu montre le niveau (sinon niveau Jeu par défaut). */
  previewGameId?: string | null;
  /** Application en plein écran traitée comme un jeu. */
  fullscreenApp?: WindowInfo | null;
  /** Le jeu a quitté le premier plan : retour au bureau à la fin du délai. */
  leaving?: boolean;
  appliedPercent?: number | null;
  error?: string | null;
}

export interface WindowInfo {
  exe: string;
  title: string;
  path?: string | null;
}

export interface Picked {
  name: string;
  exe: string;
  path: string;
}

/** Réglages modifiés par le moteur, avec la révision de ses modifications. */
export interface SettingsEvent {
  settings: Settings;
  rev: number;
}

export interface AppState {
  settings: Settings;
  /** Révision des modifications faites par le moteur (pause depuis la zone de notification...). */
  rev: number;
  gpu: GpuInfo;
  runtime: Runtime;
  autostart: boolean;
  version: string;
  /** Liste d'origine des exclusions du mode « plein écran = jeu ». */
  defaultExclusions: string[];
}
