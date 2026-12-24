export type Scope = "all" | "gameMonitor";
export type GamesSort = "custom" | "name";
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
  gamesSort: GamesSort;
  paused: boolean;
  /** Fin de la pause (ms depuis 1970), si elle est limitée. */
  pauseUntil: number | null;
  /** La pause prend fin au prochain démarrage de l'application. */
  pauseUntilRestart: boolean;
  scope: Scope;
  restoreOnExit: boolean;
  closeToTray: boolean;
  theme: Theme;
  autoUpdate: boolean;
  /** Délai avant le retour au niveau Bureau quand le jeu quitte le premier plan (ms). */
  exitDelayMs: number;
  /** Passage progressif d'un niveau à l'autre. */
  fade: boolean;
  fadeMs: number;
  /** Toute application en plein écran reçoit le niveau Jeu. */
  fullscreenAuto: boolean;
  fullscreenExclusions: string[];
  /** Propose d'ajouter une application inconnue passée en plein écran. */
  suggestGames: boolean;
  hotkeys: Hotkeys;
}

export type HotkeyAction = "pause" | "up" | "down";
/** Raccourcis globaux, ex. `Ctrl+Shift+F9` ; vide : aucun. */
export type Hotkeys = { enabled: boolean } & Record<HotkeyAction, string>;
/** Raccourcis que Windows a refusés (déjà pris par une autre application). */
export type RefusedHotkeys = Record<HotkeyAction, boolean>;

export interface FoundGame {
  name: string;
  folder: string;
  path?: string | null;
  /** Déjà dans la liste. */
  known: boolean;
}

export interface LauncherScan {
  launcher: string;
  games: FoundGame[];
  error?: string | null;
}

export interface BackupInfo {
  savedAt: number;
  games: number;
  desktop: number;
  gameDefault: number;
}

/** Test d'une règle : fenêtres reconnues, ou critère qui les écarte. */
export interface RuleTest {
  matches: WindowInfo[];
  blocker?: "program" | "title" | "folder" | null;
  near: WindowInfo[];
}

export interface Dropped {
  file: string;
  game?: Picked | null;
  error?: "type" | "launcher" | "missing" | null;
}

export type FileDrop = { type: "over" | "leave" } | { type: "drop"; paths: string[] };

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
  /** Dernière application vue en plein écran, ni dans la liste ni exclue. */
  unknownApp?: WindowInfo | null;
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
