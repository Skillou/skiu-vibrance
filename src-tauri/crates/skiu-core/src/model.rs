use serde::{Deserialize, Serialize};

/// Identifiant d'un ecran cote pilote (valeur opaque du handle NVAPI).
pub type DisplayId = usize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum Scope {
    /// La vibrance de jeu s'applique a tous les ecrans.
    #[default]
    All,
    /// Seulement a l'ecran ou se trouve la fenetre du jeu.
    GameMonitor,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum Theme {
    #[default]
    Auto,
    Light,
    Dark,
}

/// Ordre d'affichage de la liste des jeux.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum GamesSort {
    /// Ordre de la liste, choisi par l'utilisateur.
    #[default]
    Custom,
    Name,
}

fn yes() -> bool {
    true
}

/// `exe` d'une regle qui accepte n'importe quel programme (dossier ou titre requis).
pub const ANY_EXE: &str = "*";

/// Delai maximal avant le retour au niveau bureau (ms).
pub const EXIT_DELAY_MAX: u32 = 10_000;

/// Bornes de la duree d'une transition progressive (ms).
pub const FADE_MS_MIN: u32 = 50;
pub const FADE_MS_MAX: u32 = 5_000;

/// Programmes jamais consideres comme des jeux en mode « plein ecran = jeu »
/// (bureau, ecran de verrouillage, menus de Windows, l'application elle-meme).
pub const NEVER_FULLSCREEN_GAMES: &[&str] = &[
    "explorer.exe",
    "applicationframehost.exe",
    "lockapp.exe",
    "logonui.exe",
    "searchhost.exe",
    "searchapp.exe",
    "startmenuexperiencehost.exe",
    "shellexperiencehost.exe",
    "textinputhost.exe",
    "screenclippinghost.exe",
    "snippingtool.exe",
    "taskmgr.exe",
    "skiu-vibrance.exe",
    "skiu vibrance.exe",
];

/// Exclusions proposees par defaut pour « plein ecran = jeu » : navigateurs,
/// lecteurs video et presentations, souvent en plein ecran sans etre des jeux.
pub fn default_fullscreen_exclusions() -> Vec<String> {
    [
        "chrome.exe",
        "msedge.exe",
        "firefox.exe",
        "opera.exe",
        "brave.exe",
        "vlc.exe",
        "mpc-hc64.exe",
        "mpc-be64.exe",
        "potplayermini64.exe",
        "wmplayer.exe",
        "microsoft.media.player.exe",
        "video.ui.exe",
        "powerpnt.exe",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect()
}

/// Dossier compare sans casse, separateurs unifies et sans `\` final.
pub(crate) fn folder_key(folder: &str) -> String {
    folder
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_lowercase()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Game {
    pub id: String,
    pub name: String,
    /// Nom du fichier, ex. `cs2.exe` (comparaison insensible a la casse).
    pub exe: String,
    #[serde(default)]
    pub path: Option<String>,
    /// `None` = suit le niveau « en jeu » par defaut.
    #[serde(default)]
    pub percent: Option<i32>,
    #[serde(default = "yes")]
    pub enabled: bool,
    /// Le titre de la fenetre doit contenir ce texte (insensible a la casse) :
    /// distingue les jeux lances par un executable generique (`javaw.exe`...).
    #[serde(default)]
    pub title: Option<String>,
    /// Le programme doit se trouver dans ce dossier (ou un sous-dossier) :
    /// distingue deux `launcher.exe`, ou avec `exe = "*"` tout un dossier de jeux.
    #[serde(default)]
    pub folder: Option<String>,
}

impl Default for Game {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            exe: String::new(),
            path: None,
            percent: None,
            enabled: true,
            title: None,
            folder: None,
        }
    }
}

impl Game {
    /// Regle « tout programme » (dossier ou titre seulement).
    pub fn any_exe(&self) -> bool {
        self.exe == ANY_EXE
    }

    /// Vrai si la fenetre au premier plan correspond a ce jeu (actif ou non).
    pub fn matches(&self, fg: &Fg) -> bool {
        if !self.any_exe() && !self.exe.eq_ignore_ascii_case(&fg.exe) {
            return false;
        }
        if let Some(t) = &self.title {
            if !fg.title.to_lowercase().contains(&t.to_lowercase()) {
                return false;
            }
        }
        if let Some(f) = &self.folder {
            let Some(path) = &fg.path else {
                return false;
            };
            let p = path.replace('/', "\\").to_lowercase();
            if !p.starts_with(&format!("{}\\", folder_key(f))) {
                return false;
            }
        }
        true
    }

    /// Compare la regle aux fenetres ouvertes : celles qui correspondent, ou a defaut
    /// le critere qui les ecarte toutes.
    pub fn test_rule(&self, windows: &[WindowInfo]) -> RuleTest {
        let only = |rule: Game| -> Vec<WindowInfo> {
            windows
                .iter()
                .filter(|w| rule.matches(&Fg::from(*w)))
                .cloned()
                .collect()
        };
        let matches = only(self.clone());
        if !matches.is_empty() {
            return RuleTest {
                matches,
                ..RuleTest::default()
            };
        }
        let by_exe = only(Game {
            title: None,
            folder: None,
            ..self.clone()
        });
        if by_exe.is_empty() {
            return RuleTest {
                blocker: Some(RuleBlocker::Program),
                ..RuleTest::default()
            };
        }
        let by_title = only(Game {
            folder: None,
            ..self.clone()
        });
        // Le titre n'est en cause que si aucune fenetre du programme ne le porte.
        let (blocker, near) = if by_title.is_empty() {
            (RuleBlocker::Title, by_exe)
        } else {
            (RuleBlocker::Folder, by_title)
        };
        RuleTest {
            blocker: Some(blocker),
            // Regle « tout programme » : citer toutes les fenetres n'aiderait pas.
            near: if self.any_exe() { Vec::new() } else { near },
            ..RuleTest::default()
        }
    }

    /// Precision de la regle : la plus precise l'emporte quand plusieurs correspondent
    /// (un `launcher.exe` d'un dossier donne passe avant un `launcher.exe` quelconque).
    pub fn specificity(&self) -> u8 {
        u8::from(!self.any_exe()) * 4
            + u8::from(self.folder.is_some()) * 2
            + u8::from(self.title.is_some())
    }

    /// Cle d'unicite : meme programme, meme titre et meme dossier.
    fn rule_key(&self) -> String {
        let mut key = self.exe.to_lowercase();
        if let Some(t) = &self.title {
            key.push('|');
            key.push_str(&t.to_lowercase());
        }
        if let Some(f) = &self.folder {
            key.push('@');
            key.push_str(&folder_key(f));
        }
        key
    }
}

/// Raccourcis clavier globaux, ex. `Ctrl+Shift+F9`. Vide : pas de raccourci pour cette action.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Hotkeys {
    pub enabled: bool,
    pub pause: String,
    pub up: String,
    pub down: String,
}

impl Default for Hotkeys {
    fn default() -> Self {
        Self {
            // A activer soi-meme : un raccourci global est pris a toutes les applications.
            enabled: false,
            pause: "Ctrl+Shift+F9".into(),
            down: "Ctrl+Shift+F10".into(),
            up: "Ctrl+Shift+F11".into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    /// Niveau au bureau, en % (echelle du Panneau NVIDIA).
    pub desktop: i32,
    /// Niveau par defaut en jeu, en %.
    pub game_default: i32,
    pub games: Vec<Game>,
    pub games_sort: GamesSort,
    pub paused: bool,
    /// Fin de la pause (ms depuis 1970), ou `None` si elle n'a pas d'heure de fin.
    pub pause_until: Option<u64>,
    /// La pause prend fin au prochain demarrage de l'application.
    pub pause_until_restart: bool,
    pub scope: Scope,
    pub restore_on_exit: bool,
    pub close_to_tray: bool,
    pub theme: Theme,
    /// Recherche une nouvelle version au demarrage.
    pub auto_update: bool,
    /// Delai (ms) avant de revenir au niveau bureau quand le jeu quitte le premier plan :
    /// un Alt+Tab rapide ne fait pas clignoter les couleurs.
    pub exit_delay_ms: u32,
    /// Passage progressif d'un niveau a l'autre plutot qu'une bascule immediate.
    pub fade: bool,
    /// Duree (ms) de ce passage progressif.
    pub fade_ms: u32,
    /// Toute application en plein ecran (hors exclusions) recoit le niveau « en jeu ».
    pub fullscreen_auto: bool,
    /// Programmes (`.exe`) exclus du mode « plein ecran = jeu ».
    pub fullscreen_exclusions: Vec<String>,
    /// Propose d'ajouter une application inconnue passee en plein ecran.
    pub suggest_games: bool,
    pub hotkeys: Hotkeys,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            desktop: 50,
            game_default: 80,
            games: Vec::new(),
            games_sort: GamesSort::Custom,
            paused: false,
            pause_until: None,
            pause_until_restart: false,
            scope: Scope::All,
            restore_on_exit: true,
            close_to_tray: true,
            theme: Theme::Auto,
            auto_update: true,
            exit_delay_ms: 1500,
            fade: false,
            fade_ms: 500,
            fullscreen_auto: false,
            fullscreen_exclusions: default_fullscreen_exclusions(),
            suggest_games: true,
            hotkeys: Hotkeys::default(),
        }
    }
}

impl Settings {
    /// Remet les valeurs dans des bornes sures et retire les doublons.
    pub fn sanitize(&mut self) {
        self.desktop = self.desktop.clamp(0, 100);
        self.game_default = self.game_default.clamp(0, 100);
        self.exit_delay_ms = self.exit_delay_ms.min(EXIT_DELAY_MAX);
        self.fade_ms = self.fade_ms.clamp(FADE_MS_MIN, FADE_MS_MAX);
        if !self.paused {
            self.pause_until = None;
            self.pause_until_restart = false;
        }
        let mut excl: Vec<String> = Vec::new();
        for x in &self.fullscreen_exclusions {
            let x = x.trim().to_lowercase();
            if !x.is_empty() && !excl.contains(&x) {
                excl.push(x);
            }
        }
        self.fullscreen_exclusions = excl;
        let clean = |v: &mut Option<String>| {
            *v = v
                .as_deref()
                .map(str::trim)
                .filter(|t| !t.is_empty())
                .map(str::to_string);
        };
        for g in &mut self.games {
            g.exe = g.exe.trim().to_string();
            clean(&mut g.title);
            clean(&mut g.folder);
            if let Some(f) = &mut g.folder {
                // `C:\Jeux\` et `C:\Jeux` designent le meme dossier ; `C:\` reste tel quel.
                while f.len() > 3 && (f.ends_with('\\') || f.ends_with('/')) {
                    f.pop();
                }
            }
        }
        // Une copie (autre nom) garde sa place le temps que sa regle soit precisee : a regle
        // egale, le premier jeu de la liste l'emporte.
        let mut seen: Vec<(String, String)> = Vec::new();
        self.games.retain(|g| {
            let key = (g.rule_key(), g.name.trim().to_lowercase());
            // « Tout programme » sans dossier ni titre engloberait tout : refuse.
            let unbounded = g.any_exe() && g.title.is_none() && g.folder.is_none();
            if g.exe.is_empty() || unbounded || seen.contains(&key) {
                false
            } else {
                seen.push(key);
                true
            }
        });
        let mut ids: Vec<String> = Vec::new();
        for g in &mut self.games {
            g.percent = g.percent.map(|p| p.clamp(0, 100));
            g.name = g.name.trim().to_string();
            if g.name.is_empty() {
                g.name = if g.any_exe() {
                    g.folder
                        .as_deref()
                        .and_then(|f| f.rsplit(['\\', '/']).find(|s| !s.is_empty()))
                        .or(g.title.as_deref())
                        .unwrap_or("Jeux")
                        .to_string()
                } else {
                    strip_exe(&g.exe).to_string()
                };
            }
            // L'interface retrouve un jeu par son identifiant : il doit etre unique.
            if g.id.is_empty() || ids.contains(&g.id) {
                let mut id = g.rule_key();
                while ids.contains(&id) {
                    id.push('_');
                }
                g.id = id;
            }
            ids.push(g.id.clone());
        }
    }

    /// Ramene tous les niveaux dans la plage que le pilote sait reellement appliquer
    /// (ex. 50-100 % avec l'interface DVC classique).
    pub fn clamp_to(&mut self, min: i32, max: i32) {
        if max <= min {
            return;
        }
        self.desktop = self.desktop.clamp(min, max);
        self.game_default = self.game_default.clamp(min, max);
        for g in &mut self.games {
            g.percent = g.percent.map(|p| p.clamp(min, max));
        }
    }
}

/// Nom de fichier sans son extension `.exe` (insensible a la casse).
fn strip_exe(exe: &str) -> &str {
    match exe.len().checked_sub(4) {
        Some(n) if n > 0 && exe.is_char_boundary(n) && exe[n..].eq_ignore_ascii_case(".exe") => {
            &exe[..n]
        }
        _ => exe,
    }
}

/// Correspondance lineaire entre l'echelle native du pilote et des pourcents.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Scale {
    pub n_min: i32,
    pub n_max: i32,
    pub p_min: i32,
    pub p_max: i32,
}

impl Scale {
    pub fn to_native(&self, percent: i32) -> i32 {
        let p = percent.clamp(self.p_min, self.p_max);
        if self.p_max == self.p_min {
            return self.n_min;
        }
        let t = (p - self.p_min) as f64 / (self.p_max - self.p_min) as f64;
        (self.n_min as f64 + t * (self.n_max - self.n_min) as f64).round() as i32
    }

    pub fn to_percent(&self, native: i32) -> i32 {
        let n = native.clamp(self.n_min.min(self.n_max), self.n_max.max(self.n_min));
        if self.n_max == self.n_min {
            return self.p_min;
        }
        let t = (n - self.n_min) as f64 / (self.n_max - self.n_min) as f64;
        (self.p_min as f64 + t * (self.p_max - self.p_min) as f64).round() as i32
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct GpuInfo {
    pub available: bool,
    pub name: String,
    /// Ex. « NVAPI · DVC Ex » ou « NVAPI · DVC classique ».
    pub api: String,
    pub min_percent: i32,
    pub max_percent: i32,
    pub default_percent: i32,
    pub displays: usize,
    pub error: Option<String>,
}

impl GpuInfo {
    pub fn unavailable(error: impl Into<String>) -> Self {
        Self {
            available: false,
            name: String::new(),
            api: "aucune".into(),
            min_percent: 0,
            max_percent: 100,
            default_percent: 50,
            displays: 0,
            error: Some(error.into()),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Runtime {
    pub active_game_id: Option<String>,
    pub active_game_name: Option<String>,
    pub previewing: bool,
    /// Jeu dont le niveau est montre par l'apercu (`None` : niveau « en jeu » par defaut).
    pub preview_game_id: Option<String>,
    /// Application en plein ecran traitee comme un jeu (mode « plein ecran = jeu »).
    pub fullscreen_app: Option<WindowInfo>,
    /// Derniere application vue en plein ecran, ni dans la liste des jeux ni exclue.
    pub unknown_app: Option<WindowInfo>,
    /// Le jeu a quitte le premier plan : retour au bureau a la fin du delai de sortie.
    pub leaving: bool,
    /// Niveau actuellement applique au premier ecran.
    pub applied_percent: Option<i32>,
    pub error: Option<String>,
}

/// Fenetre au premier plan.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Fg {
    pub exe: String,
    pub path: Option<String>,
    pub title: String,
    /// La fenetre couvre tout son ecran (plein ecran exclusif ou fenetre sans bordure).
    pub fullscreen: bool,
    /// Nom de l'ecran Windows (`\\.\DISPLAY1`).
    pub monitor: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowInfo {
    pub exe: String,
    pub title: String,
    pub path: Option<String>,
}

impl From<&WindowInfo> for Fg {
    fn from(w: &WindowInfo) -> Self {
        Fg {
            exe: w.exe.clone(),
            path: w.path.clone(),
            title: w.title.clone(),
            ..Fg::default()
        }
    }
}

/// Critere d'une regle qu'aucune fenetre ouverte ne remplit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum RuleBlocker {
    Program,
    Title,
    Folder,
}

/// Resultat du test d'une regle sur les fenetres ouvertes.
#[derive(Debug, Clone, PartialEq, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct RuleTest {
    pub matches: Vec<WindowInfo>,
    pub blocker: Option<RuleBlocker>,
    /// Fenetres ecartees par ce seul critere.
    pub near: Vec<WindowInfo>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scale_classic_maps_0_63_to_50_100() {
        let s = Scale {
            n_min: 0,
            n_max: 63,
            p_min: 50,
            p_max: 100,
        };
        assert_eq!(s.to_native(50), 0);
        assert_eq!(s.to_native(100), 63);
        assert_eq!(s.to_native(75), 32); // 31.5 arrondi
        assert_eq!(s.to_native(10), 0); // sous le minimum : borne
        assert_eq!(s.to_percent(0), 50);
        assert_eq!(s.to_percent(63), 100);
    }

    #[test]
    fn scale_ex_is_identity_on_0_100() {
        let s = Scale {
            n_min: 0,
            n_max: 100,
            p_min: 0,
            p_max: 100,
        };
        for p in [0, 1, 50, 99, 100] {
            assert_eq!(s.to_native(p), p);
            assert_eq!(s.to_percent(p), p);
        }
    }

    #[test]
    fn sanitize_clamps_and_dedupes() {
        let g = |exe: &str, p: Option<i32>| Game {
            id: exe.into(),
            name: exe.into(),
            exe: exe.into(),
            path: None,
            percent: p,
            enabled: true,
            ..Game::default()
        };
        let mut s = Settings {
            desktop: 250,
            game_default: -4,
            games: vec![g("cs2.exe", Some(400)), g("CS2.EXE", None), g("", None)],
            ..Settings::default()
        };
        s.sanitize();
        assert_eq!((s.desktop, s.game_default), (100, 0));
        assert_eq!(s.games.len(), 1);
        assert_eq!(s.games[0].percent, Some(100));
    }

    #[test]
    fn sanitize_repairs_names_and_ids() {
        let g = |id: &str, name: &str, exe: &str| Game {
            id: id.into(),
            name: name.into(),
            exe: exe.into(),
            path: None,
            percent: None,
            enabled: true,
            ..Game::default()
        };
        let mut s = Settings {
            games: vec![
                g("a", "", " Game.EXE "),
                g("a", "Autre", "autre.exe"),
                g("", "Vide", "vide.exe"),
                g("x", " ", "é.exe"),
            ],
            ..Settings::default()
        };
        s.sanitize();
        assert_eq!(s.games[0].exe, "Game.EXE");
        assert_eq!(s.games[0].name, "Game", "extension retiree sans casse");
        assert_eq!(s.games[3].name, "é");
        let ids: Vec<&str> = s.games.iter().map(|g| g.id.as_str()).collect();
        assert_eq!(ids, ["a", "autre.exe", "vide.exe", "x"]);
        assert_eq!(strip_exe(".exe"), ".exe");
        assert_eq!(strip_exe("exe"), "exe");
    }

    #[test]
    fn clamp_to_driver_range() {
        let mut s = Settings {
            desktop: 20,
            game_default: 100,
            ..Settings::default()
        };
        s.games.push(Game {
            id: "a".into(),
            name: "  ".into(),
            exe: "cs2.exe".into(),
            path: None,
            percent: Some(10),
            enabled: true,
            ..Game::default()
        });
        s.sanitize();
        s.clamp_to(50, 100);
        assert_eq!((s.desktop, s.game_default), (50, 100));
        assert_eq!(s.games[0].percent, Some(50));
        assert_eq!(
            s.games[0].name, "cs2",
            "nom vide remplace par le nom du fichier"
        );
        // Plage invalide : aucun changement.
        s.desktop = 10;
        s.clamp_to(0, 0);
        assert_eq!(s.desktop, 10);
    }

    #[test]
    fn settings_accept_partial_json() {
        let s: Settings = serde_json::from_str(r#"{"desktop": 60}"#).unwrap();
        assert_eq!(s.desktop, 60);
        assert_eq!(s.game_default, 80);
        assert!(s.close_to_tray);
        assert!(
            s.auto_update,
            "anciens reglages : mises a jour actives par defaut"
        );
        assert_eq!(s.exit_delay_ms, 1500);
        assert!(!s.fullscreen_auto);
        assert!(s.fullscreen_exclusions.iter().any(|x| x == "chrome.exe"));
    }

    #[test]
    fn sanitize_keeps_distinct_rules_and_drops_unbounded_ones() {
        let g = |exe: &str, title: Option<&str>, folder: Option<&str>| Game {
            exe: exe.into(),
            title: title.map(Into::into),
            folder: folder.map(Into::into),
            ..Game::default()
        };
        let mut s = Settings {
            exit_delay_ms: 99_999,
            fullscreen_exclusions: vec![" VLC.exe".into(), "vlc.exe".into(), " ".into()],
            games: vec![
                g("javaw.exe", None, None),
                g("javaw.exe", Some("Minecraft"), None),
                g("JAVAW.EXE", Some(" minecraft "), Some("  ")),
                g("*", None, None),
                g("*", None, Some("D:\\Jeux\\")),
                g("*", None, Some("d:/jeux")),
                g("*", None, Some("C:\\")),
            ],
            ..Settings::default()
        };
        s.sanitize();
        assert_eq!(s.exit_delay_ms, EXIT_DELAY_MAX);
        assert_eq!(s.fullscreen_exclusions, ["vlc.exe"]);
        let rules: Vec<(&str, Option<&str>, Option<&str>)> = s
            .games
            .iter()
            .map(|g| (g.exe.as_str(), g.title.as_deref(), g.folder.as_deref()))
            .collect();
        assert_eq!(
            rules,
            [
                ("javaw.exe", None, None),
                ("javaw.exe", Some("Minecraft"), None),
                ("*", None, Some("D:\\Jeux")),
                ("*", None, Some("C:\\")),
            ]
        );
        assert_eq!(s.games[2].name, "Jeux");
        assert_eq!(s.games[3].name, "C:");
        let ids: std::collections::HashSet<&str> = s.games.iter().map(|g| g.id.as_str()).collect();
        assert_eq!(ids.len(), 4, "identifiants uniques");
    }

    #[test]
    fn duplicate_with_another_name_is_kept() {
        let g = |name: &str| Game {
            name: name.into(),
            exe: "javaw.exe".into(),
            ..Game::default()
        };
        let mut s = Settings {
            games: vec![g("Minecraft"), g("Minecraft (copie)"), g("minecraft ")],
            ..Settings::default()
        };
        s.sanitize();
        let names: Vec<&str> = s.games.iter().map(|g| g.name.as_str()).collect();
        assert_eq!(names, ["Minecraft", "Minecraft (copie)"]);
        assert_ne!(s.games[0].id, s.games[1].id);
    }

    #[test]
    fn pause_limits_only_survive_while_paused() {
        let mut s = Settings {
            pause_until: Some(5),
            pause_until_restart: true,
            fade_ms: 0,
            ..Settings::default()
        };
        s.sanitize();
        assert_eq!((s.pause_until, s.pause_until_restart), (None, false));
        assert_eq!(s.fade_ms, FADE_MS_MIN);
    }

    #[test]
    fn rule_test_names_the_failing_criterion() {
        let w = |exe: &str, title: &str, path: &str| WindowInfo {
            exe: exe.into(),
            title: title.into(),
            path: Some(path.into()),
        };
        let open = [
            w("javaw.exe", "Minecraft 1.21", r"C:\Java\javaw.exe"),
            w("javaw.exe", "Editeur", r"C:\Java\javaw.exe"),
            w("a.exe", "A", r"D:\Jeux\a.exe"),
        ];
        let rule = |exe: &str, title: Option<&str>, folder: Option<&str>| {
            Game {
                exe: exe.into(),
                title: title.map(Into::into),
                folder: folder.map(Into::into),
                ..Game::default()
            }
            .test_rule(&open)
        };
        let ok = rule("JAVAW.exe", Some("minecraft"), None);
        assert_eq!((ok.matches.len(), ok.blocker), (1, None));
        assert_eq!(
            rule("b.exe", None, None).blocker,
            Some(RuleBlocker::Program)
        );
        let title = rule("javaw.exe", Some("Terraria"), None);
        assert_eq!(title.blocker, Some(RuleBlocker::Title));
        assert_eq!(title.near.len(), 2);
        let folder = rule("javaw.exe", Some("Minecraft"), Some(r"D:\Jeux"));
        assert_eq!(folder.blocker, Some(RuleBlocker::Folder));
        assert_eq!(folder.near, [open[0].clone()]);
        let any = rule(ANY_EXE, None, Some(r"E:\"));
        assert_eq!(any.blocker, Some(RuleBlocker::Folder));
        assert!(any.near.is_empty());
        assert_eq!(rule(ANY_EXE, None, Some(r"D:\")).matches.len(), 1);
    }

    #[test]
    fn folder_rule_matches_whole_folder_names_only() {
        let rule = Game {
            exe: ANY_EXE.into(),
            folder: Some("C:\\".into()),
            ..Game::default()
        };
        let fg = |p: &str| Fg {
            exe: "a.exe".into(),
            path: Some(p.into()),
            ..Fg::default()
        };
        assert!(rule.matches(&fg("c:\\x\\a.exe")), "racine d'un disque");
        assert!(!rule.matches(&fg("D:\\a.exe")));
        assert!(!rule.matches(&Fg::default()), "chemin inconnu");
    }
}
