use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

use crate::{
    model::{DisplayId, Game, GpuInfo, Runtime, Scope, Settings, WindowInfo},
    traits::{Dvc, Sys},
};

/// Duree maximale de l'apercu « en jeu » (securite si l'utilisateur oublie de l'arreter).
pub const PREVIEW_MAX: Duration = Duration::from_secs(12);
/// Delai sans modification avant d'ecrire les reglages sur le disque.
pub const SAVE_DEBOUNCE: Duration = Duration::from_millis(600);
/// Delai avant une nouvelle tentative quand l'ecriture des reglages a echoue
/// (fichier verrouille par un antivirus, disque plein...).
pub const SAVE_RETRY: Duration = Duration::from_secs(5);
/// Intervalle de verification du niveau reel du pilote : certains jeux (plein ecran
/// exclusif) ou le pilote lui-meme remettent la vibrance a zero dans notre dos.
pub const RESYNC_EVERY: Duration = Duration::from_secs(3);
/// Ecart tolere (en %) entre le niveau lu et le niveau voulu (arrondis de l'echelle native).
const RESYNC_TOLERANCE: i32 = 1;
/// Erreurs pilote ininterrompues pendant ce delai : le pilote est recharge
/// (mise a jour du pilote, GPU reinitialise...).
pub const RELOAD_AFTER: Duration = Duration::from_secs(10);
/// Premier delai entre deux rechargements du pilote, double a chaque echec.
pub const RELOAD_FIRST: Duration = Duration::from_secs(5);
/// Delai maximal entre deux rechargements.
pub const RELOAD_MAX: Duration = Duration::from_secs(120);

/// Pilote provisoire pendant un rechargement (l'ancien doit etre libere avant
/// de charger le nouveau, sinon Windows rendrait la meme DLL deja chargee).
struct Detached;

impl Dvc for Detached {
    fn info(&self) -> GpuInfo {
        GpuInfo::unavailable("Pilote en cours de rechargement")
    }
    fn displays(&self) -> Vec<DisplayId> {
        Vec::new()
    }
    fn display_for_monitor(&self, _: &str) -> Option<DisplayId> {
        None
    }
    fn get_percent(&mut self, _: DisplayId) -> Result<i32, String> {
        Err("pilote en cours de rechargement".into())
    }
    fn set_percent(&mut self, _: DisplayId, _: i32) -> Result<(), String> {
        Err("pilote en cours de rechargement".into())
    }
}

pub struct Engine {
    settings: Settings,
    dvc: Box<dyn Dvc>,
    sys: Box<dyn Sys>,
    applied: HashMap<DisplayId, i32>,
    runtime: Runtime,
    preview_until: Option<Instant>,
    dirty_at: Option<Instant>,
    last_error: Option<String>,
    last_resync: Option<Instant>,
    /// Le moteur a modifie les reglages de lui-meme : l'interface doit etre prevenue.
    engine_changed: bool,
    /// Revision des modifications faites par le moteur (pause depuis la zone de
    /// notification, chemin appris...) : sert a reperer une copie perimee de l'interface.
    rev: u64,
    /// Plage reellement pilotable (en %), si le pilote est disponible.
    range: Option<(i32, i32)>,
    /// Debut de la serie d'erreurs pilote en cours.
    error_since: Option<Instant>,
    /// Pas de nouveau rechargement du pilote avant cet instant.
    next_reload: Option<Instant>,
    reload_delay: Duration,
    /// Premier lancement sans pilote : le niveau bureau sera repris a sa connexion.
    adopt_pending: bool,
    /// Mise a jour en cours d'installation : niveau bureau partout, sans bascule.
    suspended: bool,
}

/// Jeu detecte au premier plan (ou apercu), avec le niveau a appliquer.
struct GameHit {
    game: Option<Game>,
    percent: i32,
    monitor: Option<String>,
}

impl Engine {
    pub fn new(settings: Settings, dvc: Box<dyn Dvc>, sys: Box<dyn Sys>) -> Self {
        let info = dvc.info();
        let range = (info.available && info.max_percent > info.min_percent)
            .then_some((info.min_percent, info.max_percent));
        let mut me = Self {
            settings,
            dvc,
            sys,
            applied: HashMap::new(),
            runtime: Runtime::default(),
            preview_until: None,
            dirty_at: None,
            last_error: None,
            last_resync: None,
            engine_changed: false,
            rev: 0,
            range,
            error_since: None,
            // Le pilote vient d'etre charge : s'il est absent, on retentera plus tard.
            next_reload: range.is_none().then(|| Instant::now() + RELOAD_FIRST),
            reload_delay: RELOAD_FIRST,
            adopt_pending: false,
            suspended: false,
        };
        let before = me.settings.clone();
        me.normalize();
        if me.settings != before {
            // Reglages corriges (bornes, doublons) : on les reecrit au prochain cycle.
            me.dirty_at = Some(Instant::now());
        }
        me
    }

    fn normalize(&mut self) {
        self.settings.sanitize();
        if let Some((lo, hi)) = self.range {
            self.settings.clamp_to(lo, hi);
        }
    }

    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    pub fn gpu(&self) -> GpuInfo {
        self.dvc.info()
    }

    pub fn runtime(&self) -> &Runtime {
        &self.runtime
    }

    pub fn list_windows(&mut self) -> Vec<WindowInfo> {
        self.sys.windows()
    }

    /// Premier lancement : reprend le niveau actuel du pilote comme niveau « bureau »
    /// pour ne rien changer a l'ecran de l'utilisateur au demarrage.
    /// Si le pilote ne repond pas encore, le niveau sera repris a sa connexion.
    pub fn adopt_current_as_desktop(&mut self) {
        let first = self.dvc.displays().into_iter().next();
        let level = first.and_then(|d| self.dvc.get_percent(d).ok());
        match level {
            Some(p) => {
                self.settings.desktop = p;
                self.normalize();
                self.dirty_at = Some(Instant::now());
                self.adopt_pending = false;
            }
            None => self.adopt_pending = true,
        }
    }

    /// Revision courante des modifications faites par le moteur.
    pub fn rev(&self) -> u64 {
        self.rev
    }

    fn mark_engine_change(&mut self, now: Instant) {
        self.rev += 1;
        self.engine_changed = true;
        self.dirty_at = Some(now);
    }

    /// Reglages envoyes par l'interface, qui connaissait la revision `seen` du moteur.
    /// Si elle n'a pas encore vu une pause decidee par le moteur (zone de notification),
    /// sa copie perimee ne doit pas l'annuler.
    pub fn update_settings_seen(
        &mut self,
        mut settings: Settings,
        seen: u64,
        now: Instant,
    ) -> Runtime {
        if seen < self.rev {
            settings.paused = self.settings.paused;
        }
        self.update_settings(settings, now)
    }

    /// Pause / reprise depuis la zone de notification.
    pub fn toggle_pause(&mut self, now: Instant) -> Runtime {
        self.settings.paused = !self.settings.paused;
        self.mark_engine_change(now);
        self.step(now);
        self.runtime.clone()
    }

    /// Mise a jour en cours : niveau bureau partout et plus de bascule (l'installateur
    /// ferme l'application sans lui laisser le temps de restaurer quoi que ce soit).
    pub fn set_suspended(&mut self, on: bool, now: Instant) -> Runtime {
        self.suspended = on;
        if on {
            self.preview_until = None;
        }
        self.step(now);
        self.runtime.clone()
    }

    /// Niveau actuel de chaque ecran, lu sur le pilote (diagnostic).
    pub fn display_levels(&mut self) -> Vec<Result<i32, String>> {
        self.dvc
            .displays()
            .into_iter()
            .map(|d| self.dvc.get_percent(d))
            .collect()
    }

    /// Vrai si le pilote doit etre recharge : absent, ou en erreur continue depuis
    /// `RELOAD_AFTER`, et le delai depuis la derniere tentative est ecoule.
    pub fn driver_needs_reload(&self, now: Instant) -> bool {
        let broken = self.range.is_none()
            || self
                .error_since
                .is_some_and(|t| now.duration_since(t) >= RELOAD_AFTER);
        broken && self.next_reload.is_none_or(|t| now >= t)
    }

    /// Libere le pilote actuel puis en charge un nouveau avec `load`.
    /// Renvoie vrai si les informations du pilote ont change.
    pub fn reload_driver(&mut self, load: impl FnOnce() -> Box<dyn Dvc>, now: Instant) -> bool {
        let before = self.dvc.info();
        drop(std::mem::replace(&mut self.dvc, Box::new(Detached)));
        self.dvc = load();
        let info = self.dvc.info();
        self.range = (info.available && info.max_percent > info.min_percent)
            .then_some((info.min_percent, info.max_percent));
        self.applied.clear();
        self.last_resync = None;
        self.error_since = None;
        // Le delai ne revient au minimum qu'apres un cycle sans erreur (voir `step`).
        self.reload_delay = (self.reload_delay * 2).min(RELOAD_MAX);
        self.next_reload = Some(now + self.reload_delay);

        if self.range.is_some() && self.adopt_pending {
            self.adopt_current_as_desktop();
            if !self.adopt_pending {
                self.mark_engine_change(now);
            }
        }
        let settings = self.settings.clone();
        self.normalize();
        if self.settings != settings {
            self.mark_engine_change(now);
        }
        self.step(now);
        info != before
    }

    pub fn update_settings(&mut self, mut settings: Settings, now: Instant) -> Runtime {
        // L'interface peut envoyer une copie anterieure a un chemin appris : on le conserve.
        for g in settings.games.iter_mut().filter(|g| g.path.is_none()) {
            g.path = self
                .settings
                .games
                .iter()
                .find(|o| o.exe.eq_ignore_ascii_case(&g.exe))
                .and_then(|o| o.path.clone());
        }
        self.settings = settings;
        self.normalize();
        self.dirty_at = Some(now);
        self.step(now);
        self.runtime.clone()
    }

    pub fn set_preview(&mut self, on: bool, now: Instant) -> Runtime {
        self.preview_until = if on { Some(now + PREVIEW_MAX) } else { None };
        self.step(now);
        self.runtime.clone()
    }

    /// Un cycle de surveillance. Renvoie l'etat courant et s'il a change.
    pub fn tick(&mut self, now: Instant) -> (Runtime, bool) {
        let before = self.runtime.clone();
        if self
            .last_resync
            .is_none_or(|t| now.duration_since(t) >= RESYNC_EVERY)
        {
            self.last_resync = Some(now);
            self.resync();
        }
        self.step(now);
        let changed = self.runtime != before;
        (self.runtime.clone(), changed)
    }

    /// Reglages a ecrire si ils sont restes stables assez longtemps.
    pub fn take_dirty(&mut self, now: Instant) -> Option<Settings> {
        match self.dirty_at {
            Some(t) if now.duration_since(t) >= SAVE_DEBOUNCE => {
                self.dirty_at = None;
                Some(self.settings.clone())
            }
            _ => None,
        }
    }

    /// L'ecriture des reglages renvoyes par `take_dirty` a echoue : ils restent a
    /// enregistrer et une nouvelle tentative aura lieu apres `SAVE_RETRY`
    /// (plus tot si l'utilisateur modifie encore un reglage).
    pub fn save_failed(&mut self, now: Instant) {
        if self.dirty_at.is_none() {
            self.dirty_at = Some(now + SAVE_RETRY - SAVE_DEBOUNCE);
        }
    }

    /// Ecriture immediate (fermeture de l'application).
    pub fn flush(&mut self) -> Option<Settings> {
        self.dirty_at.take().map(|_| self.settings.clone())
    }

    /// Vrai (une seule fois) si le moteur a modifie les reglages de lui-meme
    /// (chemin d'un jeu appris, bornes d'un nouveau pilote...) : l'interface doit
    /// alors etre mise a jour.
    pub fn take_engine_changes(&mut self) -> bool {
        std::mem::take(&mut self.engine_changed)
    }

    /// Remet le niveau « bureau » partout (fermeture de l'application).
    /// Ecrit sans se fier au cache : le niveau a pu etre modifie par un autre programme.
    pub fn restore(&mut self) {
        if !self.settings.restore_on_exit {
            return;
        }
        let target = self.settings.desktop;
        for d in self.dvc.displays() {
            let _ = self.dvc.set_percent(d, target);
        }
        self.applied.clear();
    }

    /// Oublie les niveaux que le pilote n'a plus (modifies par un jeu, le Panneau NVIDIA,
    /// un changement de resolution...) pour qu'ils soient reappliques au prochain cycle.
    fn resync(&mut self) {
        let known: Vec<(DisplayId, i32)> = self.applied.iter().map(|(&d, &p)| (d, p)).collect();
        for (d, wanted) in known {
            match self.dvc.get_percent(d) {
                Ok(actual) if (actual - wanted).abs() <= RESYNC_TOLERANCE => {}
                _ => {
                    self.applied.remove(&d);
                }
            }
        }
    }

    fn matching_game(&mut self, now: Instant) -> Option<GameHit> {
        if let Some(t) = self.preview_until {
            // La pause (y compris depuis la zone de notification) interrompt l'apercu.
            if now >= t || self.settings.paused || self.suspended {
                self.preview_until = None;
            }
        }
        if self.preview_until.is_some() {
            return Some(GameHit {
                game: None,
                percent: self.settings.game_default,
                monitor: None,
            });
        }
        if self.settings.paused || self.suspended {
            return None;
        }
        let fg = self.sys.foreground()?;
        let entry = self
            .settings
            .games
            .iter_mut()
            .find(|g| g.enabled && g.exe.eq_ignore_ascii_case(&fg.exe))?;
        // Jeu ajoute sans chemin : on retient celui du processus (sert a afficher son icone).
        let learned = entry.path.is_none() && fg.path.is_some();
        if learned {
            entry.path = fg.path.clone();
        }
        let game = entry.clone();
        if learned {
            self.mark_engine_change(now);
        }
        let percent = game.percent.unwrap_or(self.settings.game_default);
        Some(GameHit {
            game: Some(game),
            percent,
            monitor: fg.monitor,
        })
    }

    fn step(&mut self, now: Instant) {
        let hit = self.matching_game(now);
        let displays = self.dvc.displays();
        self.applied.retain(|d, _| displays.contains(d));

        // Ecran cible quand le reglage « seulement l'ecran du jeu » est actif.
        let game_display = match (&hit, self.settings.scope) {
            (Some(h), Scope::GameMonitor) => h
                .monitor
                .as_deref()
                .and_then(|m| self.dvc.display_for_monitor(m))
                // Ecran inconnu de l'enumeration : on retombe sur « tous les ecrans ».
                .filter(|d| displays.contains(d)),
            _ => None,
        };

        // Erreur de ce cycle seulement : une erreur passee ne doit pas rester affichee
        // une fois tous les ecrans a leur niveau (ecran debranche, pilote revenu...).
        let mut failure = None;
        for &d in &displays {
            let target = match &hit {
                Some(h) if game_display.is_none() || game_display == Some(d) => h.percent,
                _ => self.settings.desktop,
            };
            if self.applied.get(&d) != Some(&target) {
                match self.dvc.set_percent(d, target) {
                    Ok(()) => {
                        self.applied.insert(d, target);
                    }
                    Err(e) => failure = Some(e),
                }
            }
        }
        if failure.is_some() {
            self.error_since.get_or_insert(now);
        } else if !displays.is_empty() {
            self.error_since = None;
            self.reload_delay = RELOAD_FIRST;
        }
        self.last_error = failure;

        // Niveau affiche : celui de l'ecran du jeu s'il est cible, sinon le premier ecran.
        let shown = game_display.or_else(|| displays.first().copied());

        self.runtime = Runtime {
            active_game_id: hit
                .as_ref()
                .and_then(|h| h.game.as_ref())
                .map(|g| g.id.clone()),
            active_game_name: hit
                .as_ref()
                .and_then(|h| h.game.as_ref())
                .map(|g| g.name.clone()),
            previewing: self.preview_until.is_some(),
            applied_percent: shown.and_then(|d| self.applied.get(&d)).copied(),
            error: self.last_error.clone(),
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Fg, WindowInfo};
    use std::sync::{Arc, Mutex};

    struct Log {
        sets: Vec<(DisplayId, i32)>,
        /// Niveau courant de chaque ecran, cote « pilote ».
        levels: HashMap<DisplayId, i32>,
        range: (i32, i32),
        fg: Option<Fg>,
        fail: bool,
    }

    impl Default for Log {
        fn default() -> Self {
            Self {
                sets: Vec::new(),
                levels: HashMap::new(),
                range: (0, 100),
                fg: None,
                fail: false,
            }
        }
    }

    struct FakeDvc(Arc<Mutex<Log>>);
    struct FakeSys(Arc<Mutex<Log>>);

    impl Dvc for FakeDvc {
        fn info(&self) -> GpuInfo {
            let (lo, hi) = self.0.lock().unwrap().range;
            GpuInfo {
                available: true,
                displays: 2,
                min_percent: lo,
                max_percent: hi,
                ..GpuInfo::default()
            }
        }
        fn displays(&self) -> Vec<DisplayId> {
            vec![1, 2]
        }
        fn display_for_monitor(&self, name: &str) -> Option<DisplayId> {
            match name {
                "\\\\.\\DISPLAY1" => Some(1),
                "\\\\.\\DISPLAY2" => Some(2),
                _ => None,
            }
        }
        fn get_percent(&mut self, d: DisplayId) -> Result<i32, String> {
            Ok(*self.0.lock().unwrap().levels.get(&d).unwrap_or(&57))
        }
        fn set_percent(&mut self, d: DisplayId, p: i32) -> Result<(), String> {
            let mut l = self.0.lock().unwrap();
            if l.fail {
                return Err("boom".into());
            }
            l.sets.push((d, p));
            l.levels.insert(d, p);
            Ok(())
        }
    }

    impl Sys for FakeSys {
        fn foreground(&mut self) -> Option<Fg> {
            self.0.lock().unwrap().fg.clone()
        }
        fn windows(&mut self) -> Vec<WindowInfo> {
            Vec::new()
        }
    }

    fn game(exe: &str, percent: Option<i32>) -> Game {
        Game {
            id: exe.to_lowercase(),
            name: exe.trim_end_matches(".exe").to_string(),
            exe: exe.into(),
            path: None,
            percent,
            enabled: true,
        }
    }

    fn fg(exe: &str, monitor: &str) -> Option<Fg> {
        Some(Fg {
            exe: exe.into(),
            path: None,
            monitor: Some(monitor.into()),
        })
    }

    fn setup(games: Vec<Game>) -> (Engine, Arc<Mutex<Log>>) {
        setup_with(games, Log::default())
    }

    fn setup_with(games: Vec<Game>, log: Log) -> (Engine, Arc<Mutex<Log>>) {
        let log = Arc::new(Mutex::new(log));
        let settings = Settings {
            desktop: 50,
            game_default: 80,
            games,
            ..Settings::default()
        };
        let e = Engine::new(
            settings,
            Box::new(FakeDvc(log.clone())),
            Box::new(FakeSys(log.clone())),
        );
        (e, log)
    }

    fn take(log: &Arc<Mutex<Log>>) -> Vec<(DisplayId, i32)> {
        std::mem::take(&mut log.lock().unwrap().sets)
    }

    #[test]
    fn applies_desktop_level_once_without_redundant_calls() {
        let (mut e, log) = setup(vec![]);
        let t = Instant::now();
        e.tick(t);
        assert_eq!(take(&log), vec![(1, 50), (2, 50)]);
        e.tick(t);
        assert!(take(&log).is_empty(), "pas de rappel inutile au pilote");
    }

    #[test]
    fn switches_to_game_level_and_back() {
        let (mut e, log) = setup(vec![game("cs2.exe", Some(90))]);
        let t = Instant::now();
        e.tick(t);
        take(&log);

        log.lock().unwrap().fg = fg("CS2.EXE", "\\\\.\\DISPLAY1"); // casse differente
        let (rt, changed) = e.tick(t);
        assert!(changed);
        assert_eq!(rt.active_game_id.as_deref(), Some("cs2.exe"));
        assert_eq!(take(&log), vec![(1, 90), (2, 90)]);

        log.lock().unwrap().fg = fg("explorer.exe", "\\\\.\\DISPLAY1");
        let (rt, _) = e.tick(t);
        assert_eq!(rt.active_game_id, None);
        assert_eq!(take(&log), vec![(1, 50), (2, 50)]);
    }

    #[test]
    fn game_without_override_follows_default() {
        let (mut e, log) = setup(vec![game("r5apex.exe", None)]);
        log.lock().unwrap().fg = fg("r5apex.exe", "\\\\.\\DISPLAY1");
        e.tick(Instant::now());
        assert_eq!(take(&log), vec![(1, 80), (2, 80)]);
    }

    #[test]
    fn game_monitor_scope_touches_only_that_display() {
        let (mut e, log) = setup(vec![game("cs2.exe", Some(95))]);
        e.update_settings(
            Settings {
                scope: Scope::GameMonitor,
                games: vec![game("cs2.exe", Some(95))],
                ..Settings::default()
            },
            Instant::now(),
        );
        take(&log);
        log.lock().unwrap().fg = fg("cs2.exe", "\\\\.\\DISPLAY2");
        e.tick(Instant::now());
        assert_eq!(take(&log), vec![(2, 95)]);
    }

    #[test]
    fn game_monitor_scope_reports_level_of_game_display() {
        let (mut e, log) = setup(vec![game("cs2.exe", Some(95))]);
        let mut s = e.settings().clone();
        s.scope = Scope::GameMonitor;
        e.update_settings(s, Instant::now());
        log.lock().unwrap().fg = fg("cs2.exe", "\\\\.\\DISPLAY2");
        let (rt, _) = e.tick(Instant::now());
        assert_eq!(
            rt.applied_percent,
            Some(95),
            "le niveau affiche est celui de l'ecran du jeu, pas du premier ecran"
        );
        log.lock().unwrap().fg = None;
        let (rt, _) = e.tick(Instant::now());
        assert_eq!(rt.applied_percent, Some(50));
    }

    #[test]
    fn pausing_cancels_preview() {
        let (mut e, log) = setup(vec![]);
        let t = Instant::now();
        e.set_preview(true, t);
        take(&log);
        let mut s = e.settings().clone();
        s.paused = true;
        let rt = e.update_settings(s, t);
        assert!(!rt.previewing);
        assert_eq!(take(&log), vec![(1, 50), (2, 50)]);
        // La pause levee, l'apercu ne reprend pas tout seul.
        let mut s = e.settings().clone();
        s.paused = false;
        assert!(!e.update_settings(s, t).previewing);
    }

    #[test]
    fn unknown_monitor_falls_back_to_all_displays() {
        let (mut e, log) = setup(vec![game("cs2.exe", Some(95))]);
        e.update_settings(
            Settings {
                scope: Scope::GameMonitor,
                games: vec![game("cs2.exe", Some(95))],
                ..Settings::default()
            },
            Instant::now(),
        );
        take(&log);
        log.lock().unwrap().fg = fg("cs2.exe", "\\\\.\\DISPLAY9");
        e.tick(Instant::now());
        assert_eq!(take(&log), vec![(1, 95), (2, 95)]);
    }

    #[test]
    fn paused_ignores_games_and_keeps_desktop_level() {
        let (mut e, log) = setup(vec![game("cs2.exe", Some(90))]);
        let mut s = e.settings().clone();
        s.paused = true;
        e.update_settings(s, Instant::now());
        take(&log);
        log.lock().unwrap().fg = fg("cs2.exe", "\\\\.\\DISPLAY1");
        let (rt, _) = e.tick(Instant::now());
        assert_eq!(rt.active_game_id, None);
        assert!(take(&log).is_empty());
    }

    #[test]
    fn disabled_game_is_ignored() {
        let mut g = game("cs2.exe", Some(90));
        g.enabled = false;
        let (mut e, log) = setup(vec![g]);
        e.tick(Instant::now());
        take(&log);
        log.lock().unwrap().fg = fg("cs2.exe", "\\\\.\\DISPLAY1");
        e.tick(Instant::now());
        assert!(take(&log).is_empty());
    }

    #[test]
    fn preview_applies_default_then_expires() {
        let (mut e, log) = setup(vec![]);
        let t = Instant::now();
        e.tick(t);
        take(&log);
        let rt = e.set_preview(true, t);
        assert!(rt.previewing);
        assert_eq!(take(&log), vec![(1, 80), (2, 80)]);

        let (rt, changed) = e.tick(t + PREVIEW_MAX + Duration::from_millis(1));
        assert!(changed && !rt.previewing);
        assert_eq!(take(&log), vec![(1, 50), (2, 50)]);
    }

    #[test]
    fn driver_errors_are_reported_and_retried() {
        let (mut e, log) = setup(vec![]);
        log.lock().unwrap().fail = true;
        let (rt, _) = e.tick(Instant::now());
        assert_eq!(rt.error.as_deref(), Some("boom"));
        log.lock().unwrap().fail = false;
        let (rt, _) = e.tick(Instant::now());
        assert_eq!(rt.error, None);
        assert_eq!(take(&log), vec![(1, 50), (2, 50)]);
    }

    #[test]
    fn save_is_debounced() {
        let (mut e, _log) = setup(vec![]);
        let t = Instant::now();
        assert!(e.take_dirty(t).is_none());
        let s = e.settings().clone();
        e.update_settings(s, t);
        assert!(e.take_dirty(t + Duration::from_millis(100)).is_none());
        assert!(e.take_dirty(t + SAVE_DEBOUNCE).is_some());
        assert!(e.take_dirty(t + SAVE_DEBOUNCE * 3).is_none());
    }

    #[test]
    fn failed_save_is_retried_later() {
        let (mut e, _log) = setup(vec![]);
        let t = Instant::now();
        let s = e.settings().clone();
        e.update_settings(s, t);
        let t = t + SAVE_DEBOUNCE;
        assert!(e.take_dirty(t).is_some());
        e.save_failed(t);
        assert!(
            e.take_dirty(t + SAVE_RETRY - Duration::from_millis(1))
                .is_none(),
            "pas de nouvelle tentative a chaque cycle"
        );
        assert!(e.take_dirty(t + SAVE_RETRY).is_some());
        e.save_failed(t + SAVE_RETRY);
        assert!(e.flush().is_some(), "a la fermeture, on retente aussi");
    }

    #[test]
    fn change_after_failed_save_keeps_normal_debounce() {
        let (mut e, _log) = setup(vec![]);
        let t = Instant::now();
        let s = e.settings().clone();
        e.update_settings(s.clone(), t);
        let t = t + SAVE_DEBOUNCE;
        assert!(e.take_dirty(t).is_some());
        // Modification pendant l'ecriture qui va echouer : elle garde son propre delai.
        e.update_settings(s, t);
        e.save_failed(t);
        assert!(e.take_dirty(t + SAVE_DEBOUNCE).is_some());
    }

    #[test]
    fn restore_puts_desktop_level_back() {
        let (mut e, log) = setup(vec![game("cs2.exe", Some(90))]);
        log.lock().unwrap().fg = fg("cs2.exe", "\\\\.\\DISPLAY1");
        e.tick(Instant::now());
        take(&log);
        e.restore();
        assert_eq!(take(&log), vec![(1, 50), (2, 50)]);
    }

    #[test]
    fn restore_writes_even_if_cache_says_desktop() {
        let (mut e, log) = setup(vec![]);
        e.tick(Instant::now());
        take(&log);
        log.lock().unwrap().levels.insert(1, 99); // modifie par un autre programme
        e.restore();
        assert_eq!(take(&log), vec![(1, 50), (2, 50)]);
    }

    #[test]
    fn restore_disabled_does_nothing() {
        let (mut e, log) = setup(vec![]);
        let mut s = e.settings().clone();
        s.restore_on_exit = false;
        e.update_settings(s, Instant::now());
        take(&log);
        e.restore();
        assert!(take(&log).is_empty());
    }

    #[test]
    fn resync_reapplies_level_reset_by_someone_else() {
        let (mut e, log) = setup(vec![game("cs2.exe", Some(90))]);
        log.lock().unwrap().fg = fg("cs2.exe", "\\\\.\\DISPLAY1");
        let t = Instant::now();
        e.tick(t);
        take(&log);

        // Le jeu remet la vibrance par defaut sur l'ecran 1.
        log.lock().unwrap().levels.insert(1, 50);
        e.tick(t + Duration::from_millis(400));
        assert!(
            take(&log).is_empty(),
            "pas de lecture du pilote avant l'intervalle"
        );

        e.tick(t + RESYNC_EVERY);
        assert_eq!(
            take(&log),
            vec![(1, 90)],
            "seul l'ecran modifie est corrige"
        );

        e.tick(t + RESYNC_EVERY * 2);
        assert!(take(&log).is_empty(), "niveau correct : aucune ecriture");
    }

    #[test]
    fn resync_tolerates_rounding() {
        let (mut e, log) = setup(vec![]);
        let t = Instant::now();
        e.tick(t);
        take(&log);
        log.lock().unwrap().levels.insert(1, 51); // arrondi de l'echelle native
        e.tick(t + RESYNC_EVERY);
        assert!(take(&log).is_empty());
    }

    #[test]
    fn levels_are_clamped_to_driver_range() {
        let log = Log {
            range: (50, 100),
            ..Log::default()
        };
        let mut g = game("cs2.exe", Some(10));
        g.enabled = true;
        let (mut e, log) = setup_with(vec![g], log);
        let mut s = e.settings().clone();
        s.desktop = 0;
        e.update_settings(s, Instant::now());
        assert_eq!(e.settings().desktop, 50);
        assert_eq!(e.settings().games[0].percent, Some(50));
        assert_eq!(take(&log), vec![(1, 50), (2, 50)]);
    }

    #[test]
    fn out_of_range_saved_settings_are_rewritten() {
        let log = Arc::new(Mutex::new(Log {
            range: (50, 100),
            ..Log::default()
        }));
        let settings = Settings {
            desktop: 10,
            ..Settings::default()
        };
        let mut e = Engine::new(
            settings,
            Box::new(FakeDvc(log.clone())),
            Box::new(FakeSys(log)),
        );
        assert_eq!(e.settings().desktop, 50);
        assert!(e.take_dirty(Instant::now() + SAVE_DEBOUNCE).is_some());
    }

    #[test]
    fn learns_game_path_and_keeps_it_on_stale_ui_update() {
        let (mut e, log) = setup(vec![game("cs2.exe", None)]);
        let stale_ui_copy = e.settings().clone();
        log.lock().unwrap().fg = Some(Fg {
            exe: "cs2.exe".into(),
            path: Some(r"D:\Steam\cs2.exe".into()),
            monitor: None,
        });
        e.tick(Instant::now());
        assert!(e.take_engine_changes());
        assert!(!e.take_engine_changes(), "signale une seule fois");
        assert_eq!(
            e.settings().games[0].path.as_deref(),
            Some(r"D:\Steam\cs2.exe")
        );

        // L'interface renvoie sa vieille copie (sans chemin) : le chemin appris reste.
        e.update_settings(stale_ui_copy, Instant::now());
        assert_eq!(
            e.settings().games[0].path.as_deref(),
            Some(r"D:\Steam\cs2.exe")
        );
    }

    #[test]
    fn first_run_adopts_current_driver_level() {
        let (mut e, _log) = setup(vec![]);
        e.adopt_current_as_desktop();
        assert_eq!(e.settings().desktop, 57);
    }

    #[test]
    fn stale_ui_copy_does_not_undo_tray_pause() {
        let (mut e, _log) = setup(vec![]);
        let t = Instant::now();
        let seen = e.rev();
        let ui_copy = e.settings().clone();
        e.toggle_pause(t);
        assert!(e.take_engine_changes(), "l'interface doit etre prevenue");
        // Envoi de l'interface parti avant qu'elle ne recoive la pause.
        e.update_settings_seen(ui_copy, seen, t);
        assert!(e.settings().paused, "la pause n'est pas annulee");

        // L'interface a vu la pause : elle peut la lever.
        let mut s = e.settings().clone();
        s.paused = false;
        e.update_settings_seen(s, e.rev(), t);
        assert!(!e.settings().paused);
    }

    #[test]
    fn suspended_applies_desktop_and_ignores_games() {
        let (mut e, log) = setup(vec![game("cs2.exe", Some(90))]);
        let t = Instant::now();
        log.lock().unwrap().fg = fg("cs2.exe", "\\\\.\\DISPLAY1");
        e.tick(t);
        e.set_preview(true, t);
        take(&log);
        let rt = e.set_suspended(true, t);
        assert!(!rt.previewing && rt.active_game_id.is_none());
        assert_eq!(take(&log), vec![(1, 50), (2, 50)]);
        e.tick(t);
        assert!(take(&log).is_empty());
        // Installation annulee : la bascule reprend.
        e.set_suspended(false, t);
        assert_eq!(take(&log), vec![(1, 90), (2, 90)]);
    }

    /// Pilote absent (pas encore pret, en cours de mise a jour...).
    struct Absent;

    impl Dvc for Absent {
        fn info(&self) -> GpuInfo {
            GpuInfo::unavailable("absent")
        }
        fn displays(&self) -> Vec<DisplayId> {
            Vec::new()
        }
        fn display_for_monitor(&self, _: &str) -> Option<DisplayId> {
            None
        }
        fn get_percent(&mut self, _: DisplayId) -> Result<i32, String> {
            Err("absent".into())
        }
        fn set_percent(&mut self, _: DisplayId, _: i32) -> Result<(), String> {
            Err("absent".into())
        }
    }

    #[test]
    fn missing_driver_is_retried_with_backoff_then_adopted() {
        let log = Arc::new(Mutex::new(Log::default()));
        let t = Instant::now();
        let mut e = Engine::new(
            Settings::default(),
            Box::new(Absent),
            Box::new(FakeSys(log.clone())),
        );
        e.adopt_current_as_desktop();
        assert!(
            !e.driver_needs_reload(t),
            "pas de nouvelle tentative immediate"
        );
        assert!(e.driver_needs_reload(t + RELOAD_FIRST + Duration::from_millis(5)));

        let t1 = t + RELOAD_FIRST + Duration::from_millis(5);
        assert!(!e.reload_driver(|| Box::new(Absent), t1));
        assert!(!e.driver_needs_reload(t1 + RELOAD_FIRST));
        assert!(e.driver_needs_reload(t1 + RELOAD_FIRST * 2), "delai double");

        let t2 = t1 + RELOAD_FIRST * 2;
        assert!(e.reload_driver(|| Box::new(FakeDvc(log.clone())), t2));
        assert!(e.gpu().available);
        assert_eq!(
            e.settings().desktop,
            57,
            "niveau du pilote repris au premier lancement"
        );
        assert!(e.take_engine_changes());
        assert!(!e.driver_needs_reload(t2 + RELOAD_MAX));
        assert_eq!(take(&log), vec![(1, 57), (2, 57)]);
    }

    #[test]
    fn persistent_driver_errors_trigger_reload() {
        let (mut e, log) = setup(vec![]);
        let t = Instant::now();
        log.lock().unwrap().fail = true;
        e.tick(t);
        assert!(!e.driver_needs_reload(t + RELOAD_AFTER - Duration::from_millis(1)));
        assert!(e.driver_needs_reload(t + RELOAD_AFTER));

        // Le pilote recharge fonctionne : niveaux reappliques, cache oublie.
        log.lock().unwrap().fail = false;
        let t2 = t + RELOAD_AFTER;
        e.reload_driver(|| Box::new(FakeDvc(log.clone())), t2);
        assert_eq!(take(&log), vec![(1, 50), (2, 50)]);
        assert!(e.runtime().error.is_none());
        assert!(!e.driver_needs_reload(t2 + RELOAD_MAX));
    }

    #[test]
    fn brief_driver_error_does_not_trigger_reload() {
        let (mut e, log) = setup(vec![]);
        let t = Instant::now();
        log.lock().unwrap().fail = true;
        e.tick(t);
        log.lock().unwrap().fail = false;
        e.tick(t + Duration::from_secs(1));
        assert!(!e.driver_needs_reload(t + RELOAD_AFTER * 3));
    }
}
