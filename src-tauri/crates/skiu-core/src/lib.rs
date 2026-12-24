//! Logique pure de Skiu Vibrance : reglages, conversion de niveaux et moteur
//! de bascule automatique. Aucun appel systeme ici : tout passe par les traits
//! `Dvc` (pilote graphique) et `Sys` (fenetres), ce qui permet de tester le
//! moteur sans carte NVIDIA ni Windows.

mod engine;
mod library;
mod model;
mod privacy;
mod store;
mod traits;

pub use engine::{
    app_name, Engine, PREVIEW_MAX, RELOAD_AFTER, RELOAD_FIRST, RELOAD_MAX, RESYNC_EVERY,
    SAVE_DEBOUNCE, SAVE_RETRY,
};
pub use library::{
    epic_app, gaming_root, guess_main_exe, is_known, shortcut_target, steam_app, steam_libraries,
    xbox_config, FoundGame, LauncherScan,
};
pub use model::*;
pub use privacy::mask_home;
pub use store::{
    backup, export_settings, list_backups, load_settings, parse_import, read_backup, save_settings,
    BackupInfo, BACKUP_EVERY,
};
pub use traits::{Dvc, Sys};
