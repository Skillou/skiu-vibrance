use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

use crate::{
    model::{
        DisplayId, Fg, Game, GpuInfo, RuleTest, Runtime, Scope, Settings, WindowInfo,
        NEVER_FULLSCREEN_GAMES,
    },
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
/// Intervalle entre deux paliers d'une transition progressive.
pub const FADE_STEP: Duration = Duration::from_millis(30);
/// Temps passe en plein ecran avant de proposer d'ajouter une application inconnue.
pub const SUGGEST_AFTER: Duration = Duration::from_secs(5);
/// Attente minimale entre deux cycles (evite de tourner a vide pres d'une echeance).
const MIN_WAIT: Duration = Duration::from_millis(5);

/// Transition progressive en cours sur un ecran.
#[derive(Debug, Clone, Copy)]
struct Fade {
    from: i32,
    to: i32,
    start: Instant,
    /// Duree choisie au depart de la transition.
    time: Duration,
}

impl Fade {
    fn at(&self, now: Instant) -> i32 {
        let t = (now.duration_since(self.start).as_secs_f64() / self.time.as_secs_f64()).min(1.0);
        self.from + ((self.to - self.from) as f64 * t).round() as i32
    }
}

/// Origine du niveau « en jeu » : un jeu de la liste, ou une application en plein ecran.
#[derive(Debug, Clone, PartialEq)]
enum Source {
    Game(String),
    Fullscreen(WindowInfo),
}

/// Dernier jeu vu au premier plan : il garde son niveau pendant le delai de sortie.
#[derive(Debug, Clone)]
struct Held {
    source: Source,
    monitor: Option<String>,
    seen: Instant,
}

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
    /// Jeu dont l'apercu montre le niveau (`None` : niveau « en jeu » par defaut).
    preview_game: Option<String>,
    held: Option<Held>,
    fades: HashMap<DisplayId, Fade>,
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
    /// Derniere application inconnue vue en plein ecran.
    unknown: Option<WindowInfo>,
    /// Depuis quand elle est au premier plan sans interruption.
    unknown_since: Option<Instant>,
    /// Programmes deja proposes depuis le demarrage.
    suggested: Vec<String>,
}

/// Jeu detecte au premier plan (ou apercu), avec le niveau a appliquer.
struct GameHit {
    game: Option<Game>,
    fullscreen: Option<WindowInfo>,
    percent: i32,
    monitor: Option<String>,
    /// Le jeu n'est plus au premier plan : niveau garde pendant le delai de sortie.
    leaving: bool,
}

/// Nom lisible d'une application en plein ecran : son titre s'il est court, sinon son fichier.
pub fn app_name(w: &WindowInfo) -> String {
    let t = w.title.trim();
    if !t.is_empty() && t.chars().count() <= 40 {
        return t.to_string();
    }
    let exe = w.exe.as_str();
    exe.len()
        .checked_sub(4)
        .filter(|&n| n > 0 && exe.is_char_boundary(n) && exe[n..].eq_ignore_ascii_case(".exe"))
        .map_or(exe, |n| &exe[..n])
        .to_string()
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
            preview_game: None,
            held: None,
            fades: HashMap::new(),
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
            unknown: None,
            unknown_since: None,
            suggested: Vec::new(),
        };
        let before = me.settings.clone();
        if me.settings.pause_until_restart {
            me.settings.paused = false;
        }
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

    /// Un jeu ou une application en plein ecran est au premier plan : ne pas ouvrir de fenetre.
    pub fn user_is_busy(&mut self) -> bool {
        self.runtime.active_game_id.is_some() || self.sys.foreground().is_some_and(|f| f.fullscreen)
    }

    /// Programmes ouverts, une seule fenetre par programme.
    pub fn list_windows(&mut self) -> Vec<WindowInfo> {
        let mut out: Vec<WindowInfo> = Vec::new();
        for w in self.sys.windows() {
            if !out.iter().any(|o| o.exe.eq_ignore_ascii_case(&w.exe)) {
                out.push(w);
            }
        }
        out
    }

    /// Teste une regle de detection sur toutes les fenetres ouvertes.
    pub fn test_rule(&mut self, rule: &Game) -> RuleTest {
        rule.test_rule(&self.sys.windows())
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
            settings.pause_until = self.settings.pause_until;
            settings.pause_until_restart = self.settings.pause_until_restart;
        }
        self.update_settings(settings, now)
    }

    /// Pause ou reprise depuis la zone de notification. `until` : heure de fin (ms depuis
    /// 1970) ; `until_restart` : jusqu'au prochain demarrage de l'application.
    pub fn set_pause(
        &mut self,
        on: bool,
        until: Option<u64>,
        until_restart: bool,
        now: Instant,
    ) -> Runtime {
        self.settings.paused = on;
        self.settings.pause_until = until;
        self.settings.pause_until_restart = until_restart;
        self.normalize();
        self.mark_engine_change(now);
        self.step(now);
        self.runtime.clone()
    }

    /// Change le niveau en cours de `delta` % : celui du jeu actif, le niveau « en jeu »
    /// pour une application en plein ecran, sinon le niveau bureau.
    pub fn nudge_level(&mut self, delta: i32, now: Instant) -> Runtime {
        let id = self.runtime.active_game_id.clone();
        let default = self.settings.game_default;
        if let Some(g) = self
            .settings
            .games
            .iter_mut()
            .find(|g| Some(&g.id) == id.as_ref())
        {
            g.percent = Some(g.percent.unwrap_or(default) + delta);
        } else if self.runtime.fullscreen_app.is_some() {
            self.settings.game_default += delta;
        } else {
            self.settings.desktop += delta;
        }
        self.engine_edit(now)
    }

    pub fn set_desktop(&mut self, percent: i32, now: Instant) -> Runtime {
        self.settings.desktop = percent;
        self.engine_edit(now)
    }

    pub fn set_game_default(&mut self, percent: i32, now: Instant) -> Runtime {
        self.settings.game_default = percent;
        self.engine_edit(now)
    }

    /// Ajoute un programme a la liste des jeux, sauf s'il y est deja.
    pub fn add_game(&mut self, w: &WindowInfo, now: Instant) -> Runtime {
        if !self.settings.games.iter().any(|g| g.matches(&Fg::from(w))) {
            self.settings.games.push(Game {
                name: app_name(w),
                exe: w.exe.clone(),
                path: w.path.clone(),
                ..Game::default()
            });
        }
        self.engine_edit(now)
    }

    /// Ne plus jamais traiter ce programme comme un jeu, ni proposer de l'ajouter.
    pub fn exclude(&mut self, exe: &str, now: Instant) -> Runtime {
        self.settings.fullscreen_exclusions.push(exe.to_string());
        self.engine_edit(now)
    }

    fn engine_edit(&mut self, now: Instant) -> Runtime {
        self.normalize();
        self.mark_engine_change(now);
        self.step(now);
        self.runtime.clone()
    }

    fn is_unknown(&self, w: &WindowInfo) -> bool {
        !self.fullscreen_excluded(&w.exe)
            && !self.settings.games.iter().any(|g| g.matches(&Fg::from(w)))
    }

    /// Retient l'application inconnue affichee en plein ecran.
    fn track_unknown(&mut self, fg: Option<&Fg>, now: Instant) {
        let seen = fg
            .filter(|f| f.fullscreen)
            .map(|f| WindowInfo {
                exe: f.exe.clone(),
                title: f.title.clone(),
                path: f.path.clone(),
            })
            .filter(|w| self.is_unknown(w));
        let Some(w) = seen else {
            self.unknown_since = None;
            return;
        };
        // Un titre qui change en cours de partie n'est pas une nouvelle application.
        if self.unknown.as_ref().is_none_or(|u| u.exe != w.exe) {
            self.unknown = Some(w);
            self.unknown_since = None;
        }
        self.unknown_since.get_or_insert(now);
    }

    /// Application inconnue a proposer maintenant : une seule fois par programme, et
    /// jamais quand le mode « plein ecran = jeu » lui donne deja le niveau « en jeu ».
    pub fn take_suggestion(&mut self, now: Instant) -> Option<WindowInfo> {
        if !self.settings.suggest_games || self.settings.fullscreen_auto {
            return None;
        }
        let since = self.unknown_since?;
        let w = self.unknown.as_ref()?;
        if now.duration_since(since) < SUGGEST_AFTER || self.suggested.contains(&w.exe) {
            return None;
        }
        self.suggested.push(w.exe.clone());
        Some(w.clone())
    }

    /// Leve une pause arrivee a son terme (`clock` : ms depuis 1970). Renvoie vrai si c'est
    /// le cas ; le cycle suivant reprend la bascule.
    pub fn expire_pause(&mut self, clock: u64, now: Instant) -> bool {
        let over = self.settings.paused && self.settings.pause_until.is_some_and(|t| clock >= t);
        if over {
            self.settings.paused = false;
            self.normalize();
            self.mark_engine_change(now);
        }
        over
    }

    /// Remplace tous les reglages (import ou sauvegarde restauree). La pause en cours est
    /// gardee : elle depend du moment, pas de la configuration.
    pub fn replace_settings(&mut self, mut settings: Settings, now: Instant) -> Runtime {
        settings.paused = self.settings.paused;
        settings.pause_until = self.settings.pause_until;
        settings.pause_until_restart = self.settings.pause_until_restart;
        self.settings = settings;
        self.normalize();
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
            self.preview_game = None;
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
                .find(|o| o.id == g.id)
                .and_then(|o| o.path.clone());
        }
        self.settings = settings;
        self.normalize();
        self.dirty_at = Some(now);
        self.step(now);
        self.runtime.clone()
    }

    /// Apercu du niveau « en jeu » par defaut, ou de celui du jeu `game` (identifiant).
    pub fn set_preview(&mut self, on: bool, game: Option<String>, now: Instant) -> Runtime {
        self.preview_until = if on { Some(now + PREVIEW_MAX) } else { None };
        self.preview_game = if on { game } else { None };
        self.step(now);
        self.runtime.clone()
    }

    /// Delai avant le prochain cycle utile, au plus `max` : plus court pendant une
    /// transition progressive, pour revenir au bureau a la fin du delai de sortie,
    /// a la fin de l'apercu ou pour enregistrer les reglages.
    pub fn next_tick(&self, now: Instant, max: Duration) -> Duration {
        let mut wait = max;
        if !self.fades.is_empty() {
            wait = wait.min(FADE_STEP);
        }
        if self.runtime.leaving {
            if let Some(h) = &self.held {
                let end = h.seen + Duration::from_millis(self.settings.exit_delay_ms.into());
                wait = wait.min(end.saturating_duration_since(now));
            }
        }
        if let Some(t) = self.preview_until {
            wait = wait.min(t.saturating_duration_since(now));
        }
        if let Some(t) = self.dirty_at {
            wait = wait.min((t + SAVE_DEBOUNCE).saturating_duration_since(now));
        }
        wait.max(MIN_WAIT)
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
        self.fades.clear();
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

    /// Programme exclu du mode « plein ecran = jeu » (Windows lui-meme ou choix de l'utilisateur).
    fn fullscreen_excluded(&self, exe: &str) -> bool {
        let exe = exe.to_lowercase();
        NEVER_FULLSCREEN_GAMES.contains(&exe.as_str())
            || self.settings.fullscreen_exclusions.contains(&exe)
    }

    /// Jeu correspondant a la fenetre au premier plan. La regle la plus precise l'emporte
    /// (a egalite, la premiere de la liste) ; si elle est desactivee, aucun niveau « en jeu »,
    /// pas meme celui du mode plein ecran : l'utilisateur a choisi d'ignorer ce programme.
    fn detect(&mut self, fg: &Fg, now: Instant) -> Option<Source> {
        let best = self
            .settings
            .games
            .iter()
            .enumerate()
            .filter(|(_, g)| g.matches(fg))
            .max_by_key(|&(i, g)| (g.specificity(), std::cmp::Reverse(i)))
            .map(|(i, _)| i);
        if let Some(i) = best {
            let entry = &mut self.settings.games[i];
            if !entry.enabled {
                return None;
            }
            // Jeu ajoute sans chemin, ou deplace depuis (certains dossiers changent a chaque
            // mise a jour) : on retient celui du processus, qui sert a afficher son icone.
            let learned = !entry.any_exe()
                && fg.path.as_ref().is_some_and(|p| {
                    !entry
                        .path
                        .as_ref()
                        .is_some_and(|old| old.eq_ignore_ascii_case(p))
                });
            if learned {
                entry.path = fg.path.clone();
            }
            let id = entry.id.clone();
            if learned {
                self.mark_engine_change(now);
            }
            return Some(Source::Game(id));
        }
        (self.settings.fullscreen_auto && fg.fullscreen && !self.fullscreen_excluded(&fg.exe)).then(
            || {
                Source::Fullscreen(WindowInfo {
                    exe: fg.exe.clone(),
                    title: fg.title.clone(),
                    path: fg.path.clone(),
                })
            },
        )
    }

    /// Niveau a appliquer pour un jeu retenu, d'apres les reglages actuels (le jeu a pu
    /// etre desactive, retire ou exclu depuis).
    fn hit_for(&self, held: &Held, leaving: bool) -> Option<GameHit> {
        let (game, fullscreen) = match &held.source {
            Source::Game(id) => {
                let g = self
                    .settings
                    .games
                    .iter()
                    .find(|g| &g.id == id && g.enabled)?;
                (Some(g.clone()), None)
            }
            Source::Fullscreen(w) => {
                if !self.settings.fullscreen_auto || self.fullscreen_excluded(&w.exe) {
                    return None;
                }
                (None, Some(w.clone()))
            }
        };
        let percent = game
            .as_ref()
            .and_then(|g| g.percent)
            .unwrap_or(self.settings.game_default);
        Some(GameHit {
            game,
            fullscreen,
            percent,
            monitor: held.monitor.clone(),
            leaving,
        })
    }

    fn matching_game(&mut self, now: Instant) -> Option<GameHit> {
        if let Some(t) = self.preview_until {
            // La pause (y compris depuis la zone de notification) interrompt l'apercu.
            if now >= t || self.settings.paused || self.suspended {
                self.preview_until = None;
                self.preview_game = None;
            }
        }
        if self.preview_until.is_some() {
            let percent = self
                .preview_game
                .as_ref()
                .and_then(|id| self.settings.games.iter().find(|g| &g.id == id))
                .and_then(|g| g.percent)
                .unwrap_or(self.settings.game_default);
            return Some(GameHit {
                game: None,
                fullscreen: None,
                percent,
                monitor: None,
                leaving: false,
            });
        }
        if self.settings.paused || self.suspended {
            self.held = None;
            self.unknown_since = None;
            return None;
        }
        let fg = self.sys.foreground();
        self.track_unknown(fg.as_ref(), now);
        if let Some(fg) = fg {
            if let Some(source) = self.detect(&fg, now) {
                let held = Held {
                    source,
                    monitor: fg.monitor,
                    seen: now,
                };
                let hit = self.hit_for(&held, false);
                self.held = Some(held);
                return hit;
            }
        }
        // Plus de jeu au premier plan : le dernier garde son niveau pendant le delai de
        // sortie, pour qu'un Alt+Tab rapide ne fasse pas clignoter les couleurs.
        let delay = Duration::from_millis(self.settings.exit_delay_ms.into());
        let kept = self
            .held
            .as_ref()
            .filter(|h| now.duration_since(h.seen) < delay)
            .and_then(|h| self.hit_for(h, true));
        if kept.is_none() {
            self.held = None;
        }
        kept
    }

    /// Niveau a ecrire sur l'ecran `d` pour aller vers `target`, progressivement si
    /// la transition est activee.
    fn fade_value(&mut self, d: DisplayId, target: i32, now: Instant) -> i32 {
        if let Some(f) = self.fades.get(&d).copied() {
            if f.to == target {
                let v = f.at(now);
                if v == target {
                    self.fades.remove(&d);
                }
                return v;
            }
        }
        // Nouvelle cible : on part du niveau actuel (eventuellement en pleine transition).
        self.fades.remove(&d);
        match self.applied.get(&d) {
            Some(&cur) if cur != target => {
                self.fades.insert(
                    d,
                    Fade {
                        from: cur,
                        to: target,
                        start: now,
                        time: Duration::from_millis(self.settings.fade_ms.into()),
                    },
                );
                cur
            }
            _ => target,
        }
    }

    fn step(&mut self, now: Instant) {
        let hit = self.matching_game(now);
        let displays = self.dvc.displays();
        self.applied.retain(|d, _| displays.contains(d));
        // Pas de transition pendant l'installation d'une mise a jour : le niveau bureau
        // doit etre en place avant la fermeture imposee par l'installateur.
        let fade = self.settings.fade && !self.suspended;
        if fade {
            self.fades.retain(|d, _| displays.contains(d));
        } else {
            self.fades.clear();
        }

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
            let value = if fade {
                self.fade_value(d, target, now)
            } else {
                target
            };
            if self.applied.get(&d) != Some(&value) {
                match self.dvc.set_percent(d, value) {
                    Ok(()) => {
                        self.applied.insert(d, value);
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
        // Pendant une transition, c'est le niveau vise (l'interface n'a pas a suivre chaque palier).
        let shown = game_display.or_else(|| displays.first().copied());
        let applied_percent = shown.and_then(|d| {
            self.fades
                .get(&d)
                .map(|f| f.to)
                .or_else(|| self.applied.get(&d).copied())
        });

        // Ajoutee ou exclue depuis : plus rien a proposer.
        if self.unknown.as_ref().is_some_and(|w| !self.is_unknown(w)) {
            self.unknown = None;
            self.unknown_since = None;
        }

        let game = hit.as_ref().and_then(|h| h.game.as_ref());
        let fullscreen = hit.as_ref().and_then(|h| h.fullscreen.clone());
        self.runtime = Runtime {
            active_game_id: game.map(|g| g.id.clone()),
            active_game_name: game
                .map(|g| g.name.clone())
                .or_else(|| fullscreen.as_ref().map(app_name)),
            previewing: self.preview_until.is_some(),
            preview_game_id: self.preview_until.and(self.preview_game.clone()),
            fullscreen_app: fullscreen,
            unknown_app: self.unknown.clone(),
            leaving: hit.as_ref().is_some_and(|h| h.leaving),
            applied_percent,
            error: self.last_error.clone(),
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Duree de transition par defaut.
    const FADE_TIME: Duration = Duration::from_millis(500);
    use crate::model::{WindowInfo, ANY_EXE};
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
            ..Game::default()
        }
    }

    fn fg(exe: &str, monitor: &str) -> Option<Fg> {
        Some(Fg {
            exe: exe.into(),
            path: None,
            monitor: Some(monitor.into()),
            ..Fg::default()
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
            exit_delay_ms: 0,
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
        e.set_preview(true, None, t);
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
        let rt = e.set_preview(true, None, t);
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
            ..Fg::default()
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
    fn follows_a_game_that_moved() {
        let (mut e, log) = setup(vec![game("cs2.exe", None)]);
        let t = Instant::now();
        set_fg(&log, window("cs2.exe", r"D:\Steam\cs2.exe", "", false));
        e.tick(t);
        assert!(e.take_engine_changes());
        set_fg(&log, window("cs2.exe", r"d:\steam\CS2.exe", "", false));
        e.tick(t);
        assert!(!e.take_engine_changes(), "meme fichier, casse differente");
        set_fg(&log, window("cs2.exe", r"E:\Jeux\cs2.exe", "", false));
        e.tick(t);
        assert!(e.take_engine_changes());
        assert_eq!(
            e.settings().games[0].path.as_deref(),
            Some(r"E:\Jeux\cs2.exe")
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
        e.set_pause(true, None, false, t);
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
        e.set_preview(true, None, t);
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

    fn set_fg(log: &Arc<Mutex<Log>>, fg: Option<Fg>) {
        log.lock().unwrap().fg = fg;
    }

    fn with(mut e: Engine, f: impl FnOnce(&mut Settings), t: Instant) -> Engine {
        let mut s = e.settings().clone();
        f(&mut s);
        e.update_settings(s, t);
        // Enregistrement considere comme fait : ne fausse pas `next_tick`.
        e.flush();
        e
    }

    #[test]
    fn exit_delay_keeps_game_level_during_quick_alt_tab() {
        let (e, log) = setup(vec![game("cs2.exe", Some(100))]);
        let t = Instant::now();
        let mut e = with(e, |s| s.exit_delay_ms = 1000, t);
        set_fg(&log, fg("cs2.exe", "\\\\.\\DISPLAY1"));
        e.tick(t);
        take(&log);
        set_fg(&log, fg("discord.exe", "\\\\.\\DISPLAY1"));
        let (rt, _) = e.tick(t + Duration::from_millis(300));
        assert!(
            take(&log).is_empty(),
            "pas de retour au bureau pendant le delai"
        );
        assert!(rt.leaving);
        assert_eq!(rt.active_game_name.as_deref(), Some("cs2"));
        let wait = e.next_tick(t + Duration::from_millis(300), Duration::from_secs(1));
        assert_eq!(wait, Duration::from_millis(700), "reveil a la fin du delai");
        // Retour au jeu avant la fin : rien n'a bouge.
        set_fg(&log, fg("cs2.exe", "\\\\.\\DISPLAY1"));
        let (rt, _) = e.tick(t + Duration::from_millis(600));
        assert!(!rt.leaving);
        set_fg(&log, None);
        e.tick(t + Duration::from_millis(1200));
        assert!(
            take(&log).is_empty(),
            "le delai repart du dernier passage au jeu"
        );
        let (rt, _) = e.tick(t + Duration::from_millis(1600));
        assert_eq!(take(&log), vec![(1, 50), (2, 50)]);
        assert!(!rt.leaving && rt.active_game_name.is_none());
    }

    #[test]
    fn exit_delay_switches_immediately_to_another_game_or_on_pause() {
        let (e, log) = setup(vec![game("a.exe", Some(70)), game("b.exe", Some(90))]);
        let t = Instant::now();
        let mut e = with(e, |s| s.exit_delay_ms = 5000, t);
        set_fg(&log, fg("a.exe", "x"));
        e.tick(t);
        take(&log);
        set_fg(&log, fg("b.exe", "x"));
        e.tick(t + Duration::from_millis(10));
        assert_eq!(take(&log), vec![(1, 90), (2, 90)]);
        set_fg(&log, None);
        e.set_pause(true, None, false, t + Duration::from_millis(20));
        assert_eq!(take(&log), vec![(1, 50), (2, 50)], "la pause n'attend pas");
    }

    #[test]
    fn exit_delay_ends_when_game_is_disabled() {
        let (e, log) = setup(vec![game("a.exe", Some(70))]);
        let t = Instant::now();
        let mut e = with(e, |s| s.exit_delay_ms = 5000, t);
        set_fg(&log, fg("a.exe", "x"));
        e.tick(t);
        set_fg(&log, None);
        e.tick(t + Duration::from_millis(10));
        take(&log);
        let e = with(
            e,
            |s| s.games[0].enabled = false,
            t + Duration::from_millis(20),
        );
        assert_eq!(take(&log), vec![(1, 50), (2, 50)]);
        assert!(e.runtime().active_game_id.is_none());
    }

    #[test]
    fn fade_steps_progressively_then_settles() {
        let (e, log) = setup(vec![game("a.exe", Some(100))]);
        let t = Instant::now();
        let mut e = with(e, |s| s.fade = true, t);
        e.tick(t);
        take(&log);
        set_fg(&log, fg("a.exe", "x"));
        let (rt, _) = e.tick(t);
        assert!(take(&log).is_empty(), "premier palier = niveau actuel");
        assert_eq!(
            rt.applied_percent,
            Some(100),
            "l'interface voit le niveau vise"
        );
        assert_eq!(e.next_tick(t, Duration::from_secs(1)), FADE_STEP);
        e.tick(t + FADE_TIME / 2);
        assert_eq!(take(&log), vec![(1, 75), (2, 75)]);
        e.tick(t + FADE_TIME);
        assert_eq!(take(&log), vec![(1, 100), (2, 100)]);
        assert_eq!(
            e.next_tick(t + FADE_TIME, Duration::from_secs(1)),
            Duration::from_secs(1)
        );
        // Changement de cible en cours de route : on repart du niveau atteint.
        set_fg(&log, None);
        e.tick(t + FADE_TIME * 2);
        e.tick(t + FADE_TIME * 2 + FADE_TIME / 2);
        assert_eq!(take(&log), vec![(1, 75), (2, 75)]);
        set_fg(&log, fg("a.exe", "x"));
        e.tick(t + FADE_TIME * 3);
        e.tick(t + FADE_TIME * 4);
        assert_eq!(take(&log), vec![(1, 100), (2, 100)]);
    }

    #[test]
    fn fade_uses_the_chosen_duration_both_ways() {
        let (e, log) = setup(vec![game("a.exe", Some(100))]);
        let t = Instant::now();
        let ms = |n: u64| t + Duration::from_millis(n);
        let mut e = with(
            e,
            |s| {
                s.fade = true;
                s.fade_ms = 2000;
                s.exit_delay_ms = 0;
            },
            t,
        );
        e.tick(t);
        take(&log);
        set_fg(&log, fg("a.exe", "x"));
        e.tick(t);
        e.tick(ms(1000));
        assert_eq!(take(&log), vec![(1, 75), (2, 75)]);
        e.tick(ms(2000));
        assert_eq!(take(&log), vec![(1, 100), (2, 100)]);
        set_fg(&log, None);
        e.tick(ms(3000));
        e.tick(ms(4000));
        assert_eq!(take(&log), vec![(1, 75), (2, 75)]);
        e.tick(ms(5000));
        assert_eq!(take(&log), vec![(1, 50), (2, 50)]);
    }

    fn full(exe: &str) -> Option<Fg> {
        fg(exe, "x").map(|f| Fg {
            fullscreen: true,
            ..f
        })
    }

    #[test]
    fn unknown_fullscreen_app_is_suggested_once() {
        let (mut e, log) = setup(vec![game("known.exe", None)]);
        let t = Instant::now();
        let at = |n: u64| t + Duration::from_secs(n);
        for exe in ["known.exe", "chrome.exe", "explorer.exe"] {
            set_fg(&log, full(exe));
            e.tick(t);
            e.tick(at(9));
            assert_eq!(e.take_suggestion(at(9)), None, "{exe}");
            assert_eq!(e.runtime().unknown_app, None, "{exe}");
        }
        set_fg(&log, full("new.exe"));
        e.tick(at(10));
        assert_eq!(e.take_suggestion(at(11)), None, "trop tot");
        e.tick(at(15));
        assert_eq!(e.take_suggestion(at(15)).unwrap().exe, "new.exe");
        assert_eq!(e.take_suggestion(at(30)), None, "une seule fois");

        // Revenu au bureau, l'ajout reste propose dans l'interface.
        set_fg(&log, None);
        let (rt, _) = e.tick(at(31));
        let app = rt.unknown_app.unwrap();
        let rt = e.add_game(&app, at(31));
        assert_eq!(rt.unknown_app, None);
        assert_eq!(e.settings().games[1].name, "new");
        e.add_game(&app, at(31));
        assert_eq!(e.settings().games.len(), 2, "pas de doublon");
    }

    #[test]
    fn excluded_or_disabled_suggestions_are_silent() {
        let (e, log) = setup(vec![]);
        let t = Instant::now();
        let later = t + SUGGEST_AFTER;
        let mut e = with(e, |s| s.suggest_games = false, t);
        set_fg(&log, full("new.exe"));
        e.tick(t);
        e.tick(later);
        assert_eq!(e.take_suggestion(later), None);
        let mut e = with(e, |s| s.suggest_games = true, later);
        assert_eq!(e.exclude("NEW.exe", later).unknown_app, None);
        e.tick(later + SUGGEST_AFTER);
        assert_eq!(e.take_suggestion(later + SUGGEST_AFTER), None);
    }

    #[test]
    fn nudge_changes_the_level_in_use() {
        let (mut e, log) = setup(vec![game("a.exe", None)]);
        let t = Instant::now();
        e.tick(t);
        e.nudge_level(5, t);
        assert_eq!(e.settings().desktop, 55);
        set_fg(&log, fg("a.exe", "x"));
        e.tick(t);
        let level = e.settings().game_default;
        assert_eq!(e.nudge_level(-5, t).applied_percent, Some(level - 5));
        assert_eq!(e.settings().games[0].percent, Some(level - 5));
        for _ in 0..50 {
            e.nudge_level(5, t);
        }
        assert_eq!(e.settings().games[0].percent, Some(100), "borne");
        assert_eq!(
            (e.settings().desktop, e.settings().game_default),
            (55, level)
        );
    }

    #[test]
    fn timed_pause_ends_by_itself() {
        let (mut e, _) = setup(vec![]);
        let t = Instant::now();
        e.set_pause(true, Some(1_000), false, t);
        e.take_engine_changes();
        assert!(!e.expire_pause(999, t));
        assert!(e.settings().paused);
        assert!(e.expire_pause(1_000, t));
        assert!(!e.settings().paused);
        assert_eq!(e.settings().pause_until, None);
        assert!(e.take_engine_changes(), "l'interface est prevenue");
        // Sans heure de fin, la pause dure.
        e.set_pause(true, None, false, t);
        assert!(!e.expire_pause(u64::MAX, t));
    }

    #[test]
    fn pause_until_restart_ends_with_a_new_engine() {
        let restarted = |until_restart: bool| {
            let (mut e, log) = setup(vec![]);
            e.set_pause(true, None, until_restart, Instant::now());
            Engine::new(
                e.settings().clone(),
                Box::new(FakeDvc(log.clone())),
                Box::new(FakeSys(log)),
            )
            .settings()
            .paused
        };
        assert!(!restarted(true));
        assert!(restarted(false));
    }

    #[test]
    fn replaced_settings_keep_the_current_pause_and_reach_the_ui() {
        let (mut e, _) = setup(vec![game("a.exe", None)]);
        let t = Instant::now();
        e.set_pause(true, None, false, t);
        e.take_engine_changes();
        let rev = e.rev();
        e.replace_settings(
            Settings {
                desktop: 64,
                ..Settings::default()
            },
            t,
        );
        assert_eq!(e.settings().desktop, 64);
        assert!(e.settings().games.is_empty() && e.settings().paused);
        assert!(e.take_engine_changes() && e.rev() > rev);
        assert!(e.flush().is_some(), "a enregistrer");
    }

    #[test]
    fn next_tick_wakes_up_for_pending_save() {
        let (mut e, _) = setup(vec![]);
        let t = Instant::now();
        let s = e.settings().clone();
        e.update_settings(s, t);
        let max = Duration::from_secs(1);
        assert_eq!(e.next_tick(t, max), SAVE_DEBOUNCE);
        e.take_dirty(t + SAVE_DEBOUNCE);
        assert_eq!(e.next_tick(t + SAVE_DEBOUNCE, max), max);
    }

    #[test]
    fn suspended_skips_fade() {
        let (e, log) = setup(vec![game("a.exe", Some(100))]);
        let t = Instant::now();
        let mut e = with(e, |s| s.fade = true, t);
        set_fg(&log, fg("a.exe", "x"));
        e.tick(t);
        e.tick(t + FADE_TIME / 2);
        take(&log);
        // En pleine transition : le niveau bureau est ecrit d'un coup.
        e.set_suspended(true, t + FADE_TIME / 2);
        assert_eq!(take(&log), vec![(1, 50), (2, 50)]);
    }

    #[test]
    fn preview_shows_level_of_chosen_game() {
        let (mut e, log) = setup(vec![game("a.exe", Some(65)), game("b.exe", None)]);
        let t = Instant::now();
        e.tick(t);
        take(&log);
        let rt = e.set_preview(true, Some("a.exe".into()), t);
        assert_eq!(take(&log), vec![(1, 65), (2, 65)]);
        assert_eq!(rt.preview_game_id.as_deref(), Some("a.exe"));
        assert!(rt.active_game_id.is_none());
        e.set_preview(true, Some("b.exe".into()), t);
        assert_eq!(
            take(&log),
            vec![(1, 80), (2, 80)],
            "jeu sans reglage : niveau par defaut"
        );
        let rt = e.set_preview(false, None, t);
        assert!(rt.preview_game_id.is_none());
        assert_eq!(take(&log), vec![(1, 50), (2, 50)]);
    }

    fn window(exe: &str, path: &str, title: &str, fullscreen: bool) -> Option<Fg> {
        Some(Fg {
            exe: exe.into(),
            path: Some(path.into()),
            title: title.into(),
            fullscreen,
            monitor: None,
        })
    }

    #[test]
    fn title_and_folder_rules_pick_the_most_precise_game() {
        let games = vec![
            game("javaw.exe", Some(60)),
            Game {
                id: "mc".into(),
                name: "Minecraft".into(),
                exe: "javaw.exe".into(),
                title: Some("minecraft".into()),
                percent: Some(90),
                ..Game::default()
            },
            Game {
                id: "steam".into(),
                exe: ANY_EXE.into(),
                folder: Some("D:\\Steam\\steamapps\\common\\".into()),
                percent: Some(75),
                ..Game::default()
            },
        ];
        let (mut e, log) = setup(games);
        let t = Instant::now();
        assert_eq!(e.settings().games[2].name, "common", "nom tire du dossier");
        set_fg(
            &log,
            window("javaw.exe", "C:\\Java\\javaw.exe", "Minecraft 1.21", false),
        );
        assert_eq!(e.tick(t).0.active_game_id.as_deref(), Some("mc"));
        set_fg(
            &log,
            window("javaw.exe", "C:\\Java\\javaw.exe", "IntelliJ", false),
        );
        assert_eq!(e.tick(t).0.active_game_id.as_deref(), Some("javaw.exe"));
        set_fg(
            &log,
            window(
                "hades.exe",
                "d:/steam/SteamApps/common/Hades/hades.exe",
                "",
                false,
            ),
        );
        let (rt, _) = e.tick(t);
        assert_eq!(rt.active_game_id.as_deref(), Some("steam"));
        assert_eq!(rt.applied_percent, Some(75));
        assert!(
            e.settings().games[2].path.is_none(),
            "pas de chemin appris pour un dossier"
        );
        set_fg(
            &log,
            window("x.exe", "D:\\Steam\\steamapps\\commonx\\x.exe", "", false),
        );
        assert!(
            e.tick(t).0.active_game_id.is_none(),
            "dossier voisin au nom proche"
        );
    }

    #[test]
    fn disabled_precise_rule_wins_over_folder_rule() {
        let games = vec![
            Game {
                id: "steam".into(),
                exe: ANY_EXE.into(),
                folder: Some("D:\\Steam".into()),
                ..Game::default()
            },
            Game {
                enabled: false,
                ..game("tool.exe", None)
            },
        ];
        let (mut e, log) = setup(games);
        set_fg(&log, window("tool.exe", "D:\\Steam\\tool.exe", "", true));
        assert!(e.tick(Instant::now()).0.active_game_id.is_none());
    }

    #[test]
    fn fullscreen_mode_treats_unknown_fullscreen_apps_as_games() {
        let (mut e, log) = setup(vec![]);
        let t = Instant::now();
        set_fg(&log, window("hades.exe", "C:\\G\\hades.exe", "Hades", true));
        assert!(
            e.tick(t).0.fullscreen_app.is_none(),
            "mode desactive par defaut"
        );
        let mut e = with(e, |s| s.fullscreen_auto = true, t);
        let (rt, _) = e.tick(t);
        assert_eq!(rt.active_game_name.as_deref(), Some("Hades"));
        assert_eq!(
            rt.fullscreen_app.as_ref().map(|w| w.exe.as_str()),
            Some("hades.exe")
        );
        assert_eq!(rt.applied_percent, Some(80));
        set_fg(
            &log,
            window("hades.exe", "C:\\G\\hades.exe", "Hades", false),
        );
        assert!(
            e.tick(t).0.fullscreen_app.is_none(),
            "fenetre normale : bureau"
        );
        set_fg(
            &log,
            window("Chrome.exe", "C:\\c\\chrome.exe", "YouTube", true),
        );
        assert!(
            e.tick(t).0.fullscreen_app.is_none(),
            "navigateur exclu par defaut"
        );
        set_fg(
            &log,
            window("explorer.exe", "C:\\Windows\\explorer.exe", "", true),
        );
        assert!(
            e.tick(t).0.fullscreen_app.is_none(),
            "Windows jamais considere"
        );
        set_fg(&log, window("hades.exe", "C:\\G\\hades.exe", "Hades", true));
        let mut e = with(e, |s| s.fullscreen_exclusions.push(" HADES.EXE ".into()), t);
        assert!(e.tick(t).0.fullscreen_app.is_none(), "exclusion ajoutee");
        assert!(e
            .settings()
            .fullscreen_exclusions
            .contains(&"hades.exe".to_string()));
    }

    #[test]
    fn user_is_busy_in_a_game_or_any_fullscreen_app() {
        let (mut e, log) = setup(vec![game("cs2.exe", None)]);
        set_fg(&log, window("notepad.exe", "C:\\n.exe", "", false));
        e.tick(Instant::now());
        assert!(!e.user_is_busy());
        set_fg(&log, window("inconnu.exe", "C:\\i.exe", "", true));
        assert!(e.user_is_busy(), "plein ecran, meme hors de la liste");
        set_fg(&log, window("cs2.exe", "C:\\cs2.exe", "", false));
        e.tick(Instant::now());
        assert!(e.user_is_busy(), "jeu fenetre");
    }

    #[test]
    fn listed_game_beats_fullscreen_mode_and_disabled_blocks_it() {
        let (e, log) = setup(vec![game("hades.exe", Some(95))]);
        let t = Instant::now();
        let mut e = with(e, |s| s.fullscreen_auto = true, t);
        set_fg(&log, window("hades.exe", "C:\\G\\hades.exe", "Hades", true));
        let (rt, _) = e.tick(t);
        assert_eq!(rt.applied_percent, Some(95));
        assert!(rt.fullscreen_app.is_none());
        let mut e = with(e, |s| s.games[0].enabled = false, t);
        assert!(e.tick(t).0.active_game_name.is_none());
    }
}
