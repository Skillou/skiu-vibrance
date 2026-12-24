//! Export, import et sauvegardes des reglages.

use std::{fs, sync::Arc, time::Duration};

use skiu_core::{
    backup, export_settings, list_backups, parse_import, read_backup, BackupInfo, Settings,
};
use tauri::{AppHandle, State};
use tauri_plugin_dialog::DialogExt;

use crate::{clock_ms, edit_engine, hotkeys, journal, Shared};

const FILE_TYPE: &str = "Réglages Skiu Vibrance";

/// Enregistre les reglages dans un fichier choisi par l'utilisateur. `false` s'il annule.
#[tauri::command]
pub async fn export_to_file(
    app: AppHandle,
    shared: State<'_, Arc<Shared>>,
) -> Result<bool, String> {
    let settings = shared.lock().settings().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let Some(file) = app
            .dialog()
            .file()
            .set_title("Exporter les réglages")
            .set_file_name("skiu-vibrance.json")
            .add_filter(FILE_TYPE, &["json"])
            .blocking_save_file()
        else {
            return Ok(false);
        };
        let path = file.into_path().map_err(|e| e.to_string())?;
        let home = std::env::var("USERPROFILE").ok();
        export_settings(&path, &settings, env!("CARGO_PKG_VERSION"), home.as_deref())
            .map_err(|e| e.to_string())?;
        Ok(true)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Lit un fichier de reglages choisi par l'utilisateur, sans rien appliquer : l'interface
/// demande d'abord confirmation. `None` s'il annule.
#[tauri::command]
pub async fn pick_import(app: AppHandle) -> Result<Option<Settings>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let Some(file) = app
            .dialog()
            .file()
            .set_title("Importer des réglages")
            .add_filter(FILE_TYPE, &["json"])
            .blocking_pick_file()
        else {
            return Ok(None);
        };
        let path = file.into_path().map_err(|e| e.to_string())?;
        // Un fichier de reglages pese quelques Ko : inutile d'en lire un enorme.
        if fs::metadata(&path).map_err(|e| e.to_string())?.len() > 5 * 1024 * 1024 {
            return Err("invalide".into());
        }
        let bytes = fs::read(&path).map_err(|e| e.to_string())?;
        parse_import(&bytes).map(Some).ok_or("invalide".into())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Remplace les reglages apres avoir sauvegarde les actuels, meme tout juste modifies.
fn replace(app: &AppHandle, shared: &Shared, settings: Settings) {
    let pending = shared.lock().flush();
    if let Some(s) = pending {
        shared.save(app, &s);
    }
    if let Err(e) = backup(&shared.path, clock_ms(), Duration::ZERO) {
        journal::write(format!("Sauvegarde des reglages impossible : {e}"));
    }
    edit_engine(app, |e, now| e.replace_settings(settings, now));
    hotkeys::apply(app);
}

#[tauri::command]
pub fn apply_import(app: AppHandle, shared: State<'_, Arc<Shared>>, settings: Settings) {
    journal::write("Reglages importes");
    replace(&app, &shared, settings);
}

#[tauri::command]
pub fn backups(shared: State<'_, Arc<Shared>>) -> Vec<BackupInfo> {
    list_backups(&shared.path)
}

#[tauri::command]
pub fn restore_backup(
    app: AppHandle,
    shared: State<'_, Arc<Shared>>,
    saved_at: u64,
) -> Result<(), String> {
    let settings = read_backup(&shared.path, saved_at).ok_or("sauvegarde illisible")?;
    journal::write("Sauvegarde des reglages restauree");
    replace(&app, &shared, settings);
    Ok(())
}
