//! Ajout de jeux : lanceurs installes et fichiers deposes sur la fenetre.

use std::{fs, path::Path, sync::Arc};

use serde::Serialize;
use skiu_core::{shortcut_target, LauncherScan};
use tauri::State;

use crate::{Picked, Shared};

#[tauri::command]
pub async fn scan_library(shared: State<'_, Arc<Shared>>) -> Result<Vec<LauncherScan>, String> {
    let games = shared.lock().settings().games.clone();
    tauri::async_runtime::spawn_blocking(move || skiu_win::scan_launchers(&games))
        .await
        .map_err(|e| e.to_string())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum DropError {
    /// Ni un programme ni un raccourci vers un programme.
    Type,
    /// Raccourci internet d'un lanceur (`steam://...`) : il ne dit pas ou est le jeu.
    Launcher,
    /// Raccourci dont la cible n'existe plus.
    Missing,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Dropped {
    file: String,
    game: Option<Picked>,
    error: Option<DropError>,
}

/// Remplace les variables `%NOM%` d'un chemin.
fn expand(path: &str) -> String {
    let mut out = String::new();
    for (i, part) in path.split('%').enumerate() {
        match std::env::var(part) {
            Ok(value) if i % 2 == 1 => out.push_str(&value),
            _ if i % 2 == 1 => return path.to_string(),
            _ => out.push_str(part),
        }
    }
    out
}

fn picked(path: &Path) -> Option<Picked> {
    Some(Picked {
        name: path.file_stem()?.to_string_lossy().into_owned(),
        exe: path.file_name()?.to_string_lossy().into_owned(),
        path: path.to_string_lossy().into_owned(),
    })
}

fn has_ext(path: &Path, ext: &str) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case(ext))
}

fn resolve(path: &Path) -> Result<Picked, DropError> {
    if has_ext(path, "exe") && path.is_file() {
        return picked(path).ok_or(DropError::Type);
    }
    if has_ext(path, "url") {
        return Err(DropError::Launcher);
    }
    if !has_ext(path, "lnk") {
        return Err(DropError::Type);
    }
    let target = fs::read(path)
        .ok()
        .and_then(|b| shortcut_target(&b))
        .ok_or(DropError::Type)?;
    let target = expand(&target);
    let target = Path::new(&target);
    if !has_ext(target, "exe") {
        return Err(DropError::Type);
    }
    if !target.is_file() {
        return Err(DropError::Missing);
    }
    let mut game = picked(target).ok_or(DropError::Type)?;
    // Le raccourci porte le nom du jeu, plus lisible que celui du programme.
    if let Some(name) = path.file_stem() {
        game.name = name
            .to_string_lossy()
            .trim_end_matches(" - Raccourci")
            .trim_end_matches(" - Shortcut")
            .to_string();
    }
    Ok(game)
}

/// Programmes designes par les fichiers deposes sur la fenetre.
#[tauri::command]
pub async fn resolve_drop(paths: Vec<String>) -> Vec<Dropped> {
    tauri::async_runtime::spawn_blocking(move || {
        paths
            .iter()
            .map(|p| {
                let path = Path::new(p);
                let result = resolve(path);
                Dropped {
                    file: path
                        .file_name()
                        .map_or_else(|| p.clone(), |n| n.to_string_lossy().into_owned()),
                    error: result.as_ref().err().copied(),
                    game: result.ok(),
                }
            })
            .collect()
    })
    .await
    .unwrap_or_default()
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn dropped_files_are_resolved_or_refused() {
        let dir = std::env::temp_dir().join(format!("skiu-drop-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let file = |name: &str| {
            let p = dir.join(name);
            fs::write(&p, b"x").unwrap();
            p
        };
        assert_eq!(resolve(&file("Jeu.EXE")).unwrap().name, "Jeu");
        assert_eq!(resolve(&file("a.txt")).err(), Some(DropError::Type));
        assert_eq!(resolve(&file("a.lnk")).err(), Some(DropError::Type));
        assert_eq!(resolve(&file("a.url")).err(), Some(DropError::Launcher));
        assert_eq!(resolve(&dir).err(), Some(DropError::Type));

        // Vrai raccourci cree par Windows.
        let link = dir.join("Mon jeu - Raccourci.lnk");
        let script = format!(
            "$s=(New-Object -ComObject WScript.Shell).CreateShortcut('{}');$s.TargetPath='{}';$s.Save()",
            link.display(),
            dir.join("Jeu.EXE").display()
        );
        let made = std::process::Command::new("powershell")
            .args(["-NoProfile", "-Command", &script])
            .status()
            .unwrap();
        assert!(made.success());
        let game = resolve(&link).unwrap();
        assert_eq!(
            (game.name.as_str(), game.exe.as_str()),
            ("Mon jeu", "Jeu.EXE")
        );
        fs::remove_file(dir.join("Jeu.EXE")).unwrap();
        assert_eq!(resolve(&link).err(), Some(DropError::Missing));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn variables_are_expanded() {
        let windir = std::env::var("WINDIR").unwrap();
        assert_eq!(expand(r"%WINDIR%\a.exe"), format!(r"{windir}\a.exe"));
        assert_eq!(expand(r"%SKIU_ABSENT%\a.exe"), r"%SKIU_ABSENT%\a.exe");
        assert_eq!(expand(r"C:\a.exe"), r"C:\a.exe");
    }
}
