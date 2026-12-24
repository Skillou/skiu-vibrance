mod journal;

use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Condvar, Mutex, MutexGuard,
    },
    time::{Duration, Instant},
};

use serde::Serialize;
use skiu_core::{
    default_fullscreen_exclusions, load_settings, mask_home, save_settings, Engine, GpuInfo,
    Runtime, Scope, Settings, WindowInfo,
};
use skiu_win::EndReason;
use tauri::{
    menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Emitter, Manager, RunEvent, State, WindowEvent,
};
use tauri_plugin_autostart::{MacosLauncher, ManagerExt};
use tauri_plugin_dialog::DialogExt;

/// Frequence de detection du jeu au premier plan quand Windows ne signale pas
/// les changements de fenetre.
const POLL_EVERY: Duration = Duration::from_millis(300);
/// Releve de securite quand Windows signale les changements de fenetre : rattrape
/// un passage en plein ecran ou un titre qui change sans changement de fenetre.
const POLL_WATCHED: Duration = Duration::from_secs(1);

/// Reveil de la surveillance avant la fin de son attente (fenetre au premier plan changee).
#[derive(Default)]
struct Wake {
    pending: Mutex<bool>,
    cv: Condvar,
}

impl Wake {
    fn notify(&self) {
        *self.pending.lock().unwrap_or_else(|p| p.into_inner()) = true;
        self.cv.notify_one();
    }

    /// Attend `timeout`, ou moins si un reveil est demande (meme juste avant l'appel).
    fn wait(&self, timeout: Duration) {
        let guard = self.pending.lock().unwrap_or_else(|p| p.into_inner());
        let (mut guard, _) = self
            .cv
            .wait_timeout_while(guard, timeout, |pending| !*pending)
            .unwrap_or_else(|p| p.into_inner());
        *guard = false;
    }
}

/// Etat partage entre les commandes, le thread de surveillance et le menu de la zone de notification.
struct Shared {
    engine: Mutex<Engine>,
    path: PathBuf,
    /// Serialise les ecritures (surveillance et fermeture partagent le fichier temporaire).
    save_lock: Mutex<()>,
    /// Derniere ecriture en echec : l'interface n'est prevenue qu'au debut d'une serie d'echecs.
    save_failing: AtomicBool,
    pause_item: Mutex<Option<CheckMenuItem<tauri::Wry>>>,
    wake: Wake,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, Engine> {
        self.engine.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Enregistre les reglages ; en cas d'echec, le moteur les garde a enregistrer.
    fn save(&self, app: &AppHandle, settings: &Settings) {
        let result = {
            let _guard = self.save_lock.lock().unwrap_or_else(|p| p.into_inner());
            save_settings(&self.path, settings)
        };
        match result {
            Ok(()) => {
                if self.save_failing.swap(false, Ordering::Relaxed) {
                    journal::write("Reglages de nouveau enregistres");
                    let _ = app.emit("save-error", None::<String>);
                }
            }
            Err(e) => {
                self.lock().save_failed(Instant::now());
                if !self.save_failing.swap(true, Ordering::Relaxed) {
                    journal::write(format!("Echec d'enregistrement des reglages : {e}"));
                    let _ = app.emit("save-error", Some(e.to_string()));
                }
            }
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct StateDto {
    settings: Settings,
    /// Revision des modifications faites par le moteur (voir `update_settings`).
    rev: u64,
    gpu: GpuInfo,
    runtime: Runtime,
    autostart: bool,
    version: String,
    /// Liste d'origine des exclusions du mode « plein ecran = jeu ».
    default_exclusions: Vec<String>,
}

/// Reglages modifies par le moteur, avec leur revision.
#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct SettingsEvent {
    settings: Settings,
    rev: u64,
}

fn settings_event(e: &Engine) -> SettingsEvent {
    SettingsEvent {
        settings: e.settings().clone(),
        rev: e.rev(),
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Picked {
    name: String,
    exe: String,
    path: String,
}

/// Texte de l'infobulle de la zone de notification, a jour avec l'etat courant.
fn tray_tooltip(runtime: &Runtime, paused: bool) -> String {
    let level = runtime
        .applied_percent
        .map(|p| format!(" · {p} %"))
        .unwrap_or_default();
    let state = if runtime.error.is_some() {
        "erreur pilote".to_string()
    } else if runtime.previewing {
        format!("aperçu{level}")
    } else if paused {
        "en pause".to_string()
    } else if let Some(name) = &runtime.active_game_name {
        format!("{name}{level}")
    } else {
        format!("bureau{level}")
    };
    format!("Skiu Vibrance — {state}")
}

fn refresh_tray(app: &AppHandle, runtime: &Runtime, paused: bool) {
    if let Some(tray) = app.tray_by_id("main") {
        let _ = tray.set_tooltip(Some(tray_tooltip(runtime, paused)));
    }
}

fn set_pause_check(shared: &Shared, paused: bool) {
    if let Some(item) = shared.pause_item.lock().ok().and_then(|g| g.clone()) {
        let _ = item.set_checked(paused);
    }
}

fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}

/// Decharge puis recharge le pilote NVIDIA. Renvoie ses nouvelles informations si elles ont change.
fn reload_driver(e: &mut Engine, now: Instant) -> Option<GpuInfo> {
    if e.gpu().available {
        journal::write("Erreurs persistantes du pilote : rechargement");
    }
    let changed = e.reload_driver(skiu_win::load_dvc, now);
    let info = e.gpu();
    if changed {
        journal::write(if info.available {
            format!("Pilote connecte : {} ({})", info.name, info.api)
        } else {
            format!(
                "Pilote indisponible : {}",
                info.error.as_deref().unwrap_or("raison inconnue")
            )
        });
    }
    changed.then_some(info)
}

/// Journalise les changements notables d'etat (jeu detecte, erreur pilote).
fn log_transition(prev: &Runtime, rt: &Runtime) {
    if prev.active_game_name != rt.active_game_name {
        let level = rt
            .applied_percent
            .map(|p| format!(" ({p} %)"))
            .unwrap_or_default();
        journal::write(match &rt.active_game_name {
            Some(name) => format!("Jeu detecte : {name}{level}"),
            None => format!("Retour au bureau{level}"),
        });
    }
    if prev.error != rt.error {
        match &rt.error {
            Some(err) => journal::write(format!("Erreur pilote : {err}")),
            None => journal::write("Pilote de nouveau operationnel"),
        }
    }
}

/// Fermeture de l'application ou de la session Windows : enregistre et remet le niveau bureau.
fn shutdown(app: &AppHandle, shared: &Shared, why: &str) {
    journal::write(why);
    let pending = shared.lock().flush();
    if let Some(s) = pending {
        shared.save(app, &s);
    }
    let mut e = shared.lock();
    if e.settings().restore_on_exit {
        // Plus de bascule vers un jeu entre la restauration et la fin du processus.
        e.set_suspended(true, Instant::now());
    }
    e.restore();
}

#[tauri::command]
fn get_state(app: AppHandle, shared: State<'_, Arc<Shared>>) -> StateDto {
    // Lecture du registre faite avant de prendre le verrou du moteur.
    let autostart = app.autolaunch().is_enabled().unwrap_or(false);
    let e = shared.lock();
    StateDto {
        settings: e.settings().clone(),
        rev: e.rev(),
        gpu: e.gpu(),
        runtime: e.runtime().clone(),
        autostart,
        version: env!("CARGO_PKG_VERSION").to_string(),
        default_exclusions: default_fullscreen_exclusions(),
    }
}

/// `rev` : derniere revision du moteur connue de l'interface. Une copie anterieure a une
/// pause decidee depuis la zone de notification ne l'annule pas.
#[tauri::command]
fn update_settings(
    app: AppHandle,
    shared: State<'_, Arc<Shared>>,
    settings: Settings,
    rev: u64,
) -> Runtime {
    let (runtime, paused) = {
        let mut e = shared.lock();
        let rt = e.update_settings_seen(settings, rev, Instant::now());
        (rt, e.settings().paused)
    };
    shared.wake.notify();
    set_pause_check(&shared, paused);
    refresh_tray(&app, &runtime, paused);
    runtime
}

#[tauri::command]
/// `game` : identifiant du jeu dont l'apercu montre le niveau (sinon niveau par defaut).
fn set_preview(
    app: AppHandle,
    shared: State<'_, Arc<Shared>>,
    on: bool,
    game: Option<String>,
) -> Runtime {
    let (runtime, paused) = {
        let mut e = shared.lock();
        (e.set_preview(on, game, Instant::now()), e.settings().paused)
    };
    // La surveillance recalcule son attente (fin de l'apercu, transition progressive).
    shared.wake.notify();
    refresh_tray(&app, &runtime, paused);
    runtime
}

/// Nouvelle tentative de connexion au pilote, demandee depuis l'interface.
#[tauri::command]
fn retry_gpu(app: AppHandle, shared: State<'_, Arc<Shared>>) -> GpuInfo {
    journal::write("Nouvelle tentative de connexion au pilote (manuelle)");
    let (info, changes, runtime, paused) = {
        let mut e = shared.lock();
        reload_driver(&mut e, Instant::now());
        let changes = e.take_engine_changes().then(|| settings_event(&e));
        (e.gpu(), changes, e.runtime().clone(), e.settings().paused)
    };
    if let Some(ev) = changes {
        let _ = app.emit("settings", ev);
    }
    let _ = app.emit("runtime", &runtime);
    refresh_tray(&app, &runtime, paused);
    info
}

/// Une mise a jour va etre installee (`on`) ou son installation a echoue (`!on`).
/// L'installateur ferme l'application sans lui laisser le temps de restaurer le
/// niveau bureau : on l'applique avant, et on enregistre les reglages.
#[tauri::command]
fn prepare_update(app: AppHandle, shared: State<'_, Arc<Shared>>, on: bool) -> Runtime {
    let (runtime, pending, paused) = {
        let mut e = shared.lock();
        let rt = e.set_suspended(on, Instant::now());
        let pending = if on { e.flush() } else { None };
        (rt, pending, e.settings().paused)
    };
    if let Some(s) = pending {
        shared.save(&app, &s);
    }
    journal::write(if on {
        "Installation d'une mise a jour : niveau bureau applique"
    } else {
        "Installation interrompue : bascule automatique reprise"
    });
    refresh_tray(&app, &runtime, paused);
    runtime
}

/// Montre la fenetre pour annoncer une nouvelle version. Renvoie `false` sans rien
/// ouvrir si un jeu ou une application en plein ecran est au premier plan.
#[tauri::command]
fn announce_update(app: AppHandle, shared: State<'_, Arc<Shared>>) -> bool {
    let visible = app
        .get_webview_window("main")
        .is_some_and(|w| w.is_visible().unwrap_or(false) && !w.is_minimized().unwrap_or(false));
    if visible {
        return true;
    }
    if shared.lock().user_is_busy() {
        return false;
    }
    journal::write("Nouvelle version disponible : annonce affichee");
    show_main(&app);
    true
}

/// Rapport a copier pour demander de l'aide : version, pilote, ecrans, reglages, journal.
#[tauri::command]
fn diagnostic(shared: State<'_, Arc<Shared>>) -> String {
    let (gpu, levels, settings, runtime) = {
        let mut e = shared.lock();
        (
            e.gpu(),
            e.display_levels(),
            e.settings().clone(),
            e.runtime().clone(),
        )
    };
    let yes = |b: bool| if b { "oui" } else { "non" };
    let mut out = vec![format!(
        "Skiu Vibrance {} ({} {})",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS,
        std::env::consts::ARCH
    )];
    if gpu.available {
        out.push(format!(
            "Carte : {} · {} · plage {}–{} % · défaut {} %",
            gpu.name, gpu.api, gpu.min_percent, gpu.max_percent, gpu.default_percent
        ));
    } else {
        out.push(format!(
            "Pilote indisponible : {}",
            gpu.error.as_deref().unwrap_or("raison inconnue")
        ));
    }
    let levels: Vec<String> = levels
        .iter()
        .enumerate()
        .map(|(i, l)| match l {
            Ok(p) => format!("écran {} = {p} %", i + 1),
            Err(err) => format!("écran {} = erreur ({err})", i + 1),
        })
        .collect();
    out.push(format!(
        "Niveaux lus : {}",
        if levels.is_empty() {
            "aucun écran".to_string()
        } else {
            levels.join(", ")
        }
    ));
    let enabled = settings.games.iter().filter(|g| g.enabled).count();
    out.push(format!(
        "Réglages : bureau {} %, jeu {} %, écrans {}, pause {}, restaurer {}, {} jeu(x) dont {} actif(s)",
        settings.desktop,
        settings.game_default,
        match settings.scope {
            Scope::All => "tous",
            Scope::GameMonitor => "écran du jeu",
        },
        yes(settings.paused),
        yes(settings.restore_on_exit),
        settings.games.len(),
        enabled
    ));
    out.push(format!(
        "Détection : retour au bureau après {} ms, transition {}, plein écran = jeu {}{}",
        settings.exit_delay_ms,
        yes(settings.fade),
        yes(settings.fullscreen_auto),
        if settings.fullscreen_auto {
            format!(" (exclus : {})", settings.fullscreen_exclusions.join(", "))
        } else {
            String::new()
        }
    ));
    if !settings.games.is_empty() {
        let exes: Vec<String> = settings
            .games
            .iter()
            .map(|g| {
                let mut rule = g.exe.clone();
                if let Some(t) = &g.title {
                    rule.push_str(&format!(" [titre « {t} »]"));
                }
                if let Some(f) = &g.folder {
                    rule.push_str(&format!(" [dossier {f}]"));
                }
                if let Some(p) = g.percent {
                    rule.push_str(&format!(" ({p} %)"));
                }
                if !g.enabled {
                    rule.push_str(" désactivé");
                }
                rule
            })
            .collect();
        out.push(format!("Jeux : {}", exes.join(", ")));
    }
    out.push(format!(
        "État : {}{}{}",
        if runtime.previewing {
            "aperçu".to_string()
        } else if let Some(w) = &runtime.fullscreen_app {
            format!("plein écran ({})", w.exe)
        } else {
            runtime
                .active_game_name
                .as_deref()
                .map(|n| format!("en jeu ({n})"))
                .unwrap_or_else(|| "bureau".to_string())
        },
        runtime
            .applied_percent
            .map(|p| format!(", {p} % appliqué"))
            .unwrap_or_default(),
        runtime
            .error
            .as_deref()
            .map(|e| format!(", erreur : {e}"))
            .unwrap_or_default()
    ));
    let tail = journal::tail(40);
    if !tail.is_empty() {
        out.push(String::new());
        out.push("Journal (heure locale) :".to_string());
        out.extend(tail);
    }
    // Le rapport finit souvent dans une tache publique : pas de nom d'utilisateur dedans.
    let report = out.join("\n");
    match std::env::var("USERPROFILE") {
        Ok(home) => mask_home(&report, &home),
        Err(_) => report,
    }
}

/// Ouvre le dossier des journaux dans l'Explorateur.
#[tauri::command]
fn open_logs() -> Result<(), String> {
    let dir = journal::dir().ok_or("journal indisponible")?;
    std::process::Command::new("explorer")
        .arg(dir)
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn list_windows(shared: State<'_, Arc<Shared>>) -> Vec<WindowInfo> {
    shared.lock().list_windows()
}

#[tauri::command]
async fn pick_exe(app: AppHandle) -> Option<Picked> {
    tauri::async_runtime::spawn_blocking(move || {
        let file = app
            .dialog()
            .file()
            .set_title("Choisir le jeu (.exe)")
            .add_filter("Programmes", &["exe"])
            .blocking_pick_file()?;
        let path = file.into_path().ok()?;
        Some(Picked {
            name: path.file_stem()?.to_string_lossy().to_string(),
            exe: path.file_name()?.to_string_lossy().to_string(),
            path: path.to_string_lossy().to_string(),
        })
    })
    .await
    .ok()
    .flatten()
}

/// Choix d'un dossier (regle « tous les programmes de ce dossier »).
#[tauri::command]
async fn pick_folder(app: AppHandle) -> Option<String> {
    tauri::async_runtime::spawn_blocking(move || {
        let dir = app
            .dialog()
            .file()
            .set_title("Choisir le dossier des jeux")
            .blocking_pick_folder()?;
        Some(dir.into_path().ok()?.to_string_lossy().to_string())
    })
    .await
    .ok()
    .flatten()
}

/// Icone d'un executable (data URL PNG), ou `None` si introuvable.
#[tauri::command]
async fn exe_icon(path: String) -> Option<String> {
    let p = std::path::Path::new(&path);
    if !p.is_absolute() || !p.is_file() {
        return None;
    }
    tauri::async_runtime::spawn_blocking(move || skiu_win::exe_icon_data_url(&path))
        .await
        .ok()
        .flatten()
}

/// Parmi `paths`, les fichiers qui n'existent plus. En cas de doute (acces refuse, comme
/// dans le dossier des jeux Xbox), le fichier est considere comme present.
#[tauri::command]
async fn missing_files(paths: Vec<String>) -> Vec<String> {
    tauri::async_runtime::spawn_blocking(move || {
        paths
            .into_iter()
            .filter(|p| matches!(std::path::Path::new(p).try_exists(), Ok(false)))
            .collect()
    })
    .await
    .unwrap_or_default()
}

#[tauri::command]
fn set_autostart(app: AppHandle, enabled: bool) -> Result<bool, String> {
    let manager = app.autolaunch();
    let result = if enabled {
        manager.enable()
    } else {
        manager.disable()
    };
    result.map_err(|e| e.to_string())?;
    manager.is_enabled().map_err(|e| e.to_string())
}

#[tauri::command]
fn quit_app(app: AppHandle) {
    app.exit(0);
}

/// Surveille la fenetre au premier plan, recharge le pilote si besoin
/// et enregistre les reglages modifies.
fn spawn_monitor(app: AppHandle, shared: Arc<Shared>) {
    let watched = {
        let shared = shared.clone();
        skiu_win::on_foreground_change(move || shared.wake.notify())
    };
    journal::write(if watched {
        "Changements de fenetre signales par Windows"
    } else {
        "Changements de fenetre non signales : releve toutes les 300 ms"
    });
    let poll = if watched { POLL_WATCHED } else { POLL_EVERY };
    std::thread::spawn(move || {
        let mut prev = Runtime::default();
        loop {
            let (runtime, changed, to_save, paused, engine_changes, gpu, wait) = {
                let mut e = shared.lock();
                let now = Instant::now();
                let gpu = if e.driver_needs_reload(now) {
                    reload_driver(&mut e, now)
                } else {
                    None
                };
                let (rt, changed) = e.tick(now);
                let engine_changes = e.take_engine_changes().then(|| settings_event(&e));
                (
                    rt,
                    changed,
                    e.take_dirty(now),
                    e.settings().paused,
                    engine_changes,
                    gpu,
                    e.next_tick(now, poll),
                )
            };
            if let Some(info) = gpu {
                let _ = app.emit("gpu", &info);
            }
            if let Some(ev) = engine_changes {
                let _ = app.emit("settings", ev);
            }
            if changed {
                log_transition(&prev, &runtime);
                let _ = app.emit("runtime", &runtime);
                refresh_tray(&app, &runtime, paused);
                prev = runtime;
            }
            if let Some(s) = to_save {
                shared.save(&app, &s);
            }
            shared.wake.wait(wait);
        }
    });
}

fn build_tray(app: &AppHandle, shared: &Arc<Shared>) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "open", "Ouvrir Skiu Vibrance", true, None::<&str>)?;
    let paused = shared.lock().settings().paused;
    let pause = CheckMenuItem::with_id(
        app,
        "pause",
        "Mettre la bascule en pause",
        true,
        paused,
        None::<&str>,
    )?;
    let update = MenuItem::with_id(
        app,
        "update",
        "Rechercher les mises à jour…",
        true,
        None::<&str>,
    )?;
    let sep = PredefinedMenuItem::separator(app)?;
    let quit = MenuItem::with_id(app, "quit", "Quitter", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &pause, &update, &sep, &quit])?;
    if let Ok(mut slot) = shared.pause_item.lock() {
        *slot = Some(pause);
    }

    let mut builder = TrayIconBuilder::with_id("main")
        .tooltip("Skiu Vibrance")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "open" => show_main(app),
            "pause" => {
                if let Some(shared) = app.try_state::<Arc<Shared>>() {
                    let (runtime, ev) = {
                        let mut e = shared.lock();
                        let rt = e.toggle_pause(Instant::now());
                        // Deja transmis ici : la surveillance n'a pas a le refaire.
                        e.take_engine_changes();
                        (rt, settings_event(&e))
                    };
                    let paused = ev.settings.paused;
                    journal::write(if paused {
                        "Pause (zone de notification)"
                    } else {
                        "Reprise (zone de notification)"
                    });
                    set_pause_check(&shared, paused);
                    refresh_tray(app, &runtime, paused);
                    let _ = app.emit("settings", ev);
                    let _ = app.emit("runtime", &runtime);
                }
            }
            "update" => {
                show_main(app);
                let _ = app.emit("check-update", ());
            }
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    builder.build(app)?;
    Ok(())
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            show_main(app)
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            Some(vec!["--minimized"]),
        ))
        .setup(|app| {
            if let Ok(dir) = app.path().app_log_dir() {
                journal::init(&dir);
            }
            let path = app.path().app_data_dir()?.join("settings.json");
            let saved = load_settings(&path);
            let first_run = saved.is_none();
            let (dvc, sys) = skiu_win::platform();
            let mut engine = Engine::new(saved.unwrap_or_default(), dvc, sys);
            if first_run {
                engine.adopt_current_as_desktop();
            }
            let gpu = engine.gpu();
            journal::write(format!(
                "Demarrage de Skiu Vibrance {} — {}",
                env!("CARGO_PKG_VERSION"),
                if gpu.available {
                    format!("{} ({}, {} ecran(s))", gpu.name, gpu.api, gpu.displays)
                } else {
                    format!(
                        "pilote indisponible : {}",
                        gpu.error.as_deref().unwrap_or("raison inconnue")
                    )
                }
            ));
            let shared = Arc::new(Shared {
                engine: Mutex::new(engine),
                path,
                save_lock: Mutex::new(()),
                save_failing: AtomicBool::new(false),
                pause_item: Mutex::new(None),
                wake: Wake::default(),
            });
            app.manage(shared.clone());
            build_tray(app.handle(), &shared)?;
            {
                // Deconnexion, arret de Windows ou installateur : la fermeture normale
                // n'a pas toujours lieu.
                let app = app.handle().clone();
                let shared = shared.clone();
                skiu_win::on_session_end(move |reason| {
                    let why = match reason {
                        EndReason::Session => "Fin de session Windows",
                        EndReason::Installer => "Fermeture demandee par un installateur",
                    };
                    shutdown(&app, &shared, why);
                });
            }
            spawn_monitor(app.handle().clone(), shared);

            // Lance par Windows au demarrage : on reste discret dans la zone de notification.
            if !std::env::args().any(|a| a == "--minimized") {
                show_main(app.handle());
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_state,
            update_settings,
            set_preview,
            retry_gpu,
            prepare_update,
            announce_update,
            diagnostic,
            open_logs,
            list_windows,
            pick_exe,
            pick_folder,
            exe_icon,
            missing_files,
            set_autostart,
            quit_app
        ])
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                if let Some(shared) = window.app_handle().try_state::<Arc<Shared>>() {
                    if shared.lock().settings().close_to_tray {
                        api.prevent_close();
                        let _ = window.hide();
                    }
                }
            }
        })
        .build(tauri::generate_context!())
        .expect("erreur au demarrage de Skiu Vibrance")
        .run(|app, event| {
            if let RunEvent::Exit = event {
                if let Some(shared) = app.try_state::<Arc<Shared>>() {
                    shutdown(app, &shared, "Fermeture de l'application");
                }
            }
        });
}
