use crate::model::Settings;
use serde::Serialize;
use serde_json::Value;
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    time::Duration,
};

/// Nombre de sauvegardes conservees ; au-dela, les plus anciennes sont supprimees.
const BACKUPS_KEPT: usize = 10;
/// Ecart minimal entre deux sauvegardes automatiques : une serie de petites
/// modifications ne doit pas chasser les versions plus anciennes.
pub const BACKUP_EVERY: Duration = Duration::from_secs(10 * 60);
/// Signature des fichiers exportes.
const EXPORT_APP: &str = "skiu-vibrance";

fn without_bom(bytes: &[u8]) -> &[u8] {
    bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes)
}

fn parse(bytes: &[u8]) -> Option<Settings> {
    let mut s: Settings = serde_json::from_slice(without_bom(bytes)).ok()?;
    s.sanitize();
    Some(s)
}

/// Lit les reglages ; `None` si le fichier n'existe pas ou est illisible.
///
/// Un fichier present mais invalide (JSON tronque, edition manuelle ratee...) est
/// conserve sous `settings.json.bak` avant d'etre remplace : la liste de jeux de
/// l'utilisateur n'est jamais perdue silencieusement.
pub fn load_settings(path: &Path) -> Option<Settings> {
    // Lecture en octets : un fichier non UTF-8 est lui aussi « invalide », pas « absent ».
    let bytes = fs::read(path).ok()?;
    match parse(&bytes) {
        Some(s) => Some(s),
        None => {
            let _ = fs::rename(path, path.with_extension("json.bak"));
            None
        }
    }
}

/// Ecriture atomique et durable : fichier temporaire vide sur le disque, puis renommage.
/// Sans `sync_all`, une coupure de courant juste apres le renommage peut laisser un
/// fichier vide, que `load_settings` traiterait comme corrompu.
pub fn save_settings(path: &Path, settings: &Settings) -> io::Result<()> {
    let json = serde_json::to_string_pretty(settings).map_err(io::Error::other)?;
    write_atomic(path, &json)
}

fn write_atomic(path: &Path, json: &str) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("json.tmp");
    let written = fs::File::create(&tmp).and_then(|mut f| {
        f.write_all(json.as_bytes())?;
        f.sync_all()
    });
    if let Err(e) = written.and_then(|()| fs::rename(&tmp, path)) {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    Ok(())
}

/// Ecrit les reglages dans un fichier a partager ou a garder. Les chemins situes dans le
/// dossier personnel `home` sont retires (ils contiennent le nom de l'utilisateur) : ils
/// ne servent qu'aux icones et seront retrouves au prochain lancement de chaque jeu.
pub fn export_settings(
    path: &Path,
    settings: &Settings,
    version: &str,
    home: Option<&str>,
) -> io::Result<()> {
    let mut s = settings.clone();
    s.paused = false;
    s.sanitize();
    if let Some(home) = home.map(str::to_lowercase).filter(|h| !h.is_empty()) {
        for g in &mut s.games {
            if g.path
                .as_ref()
                .is_some_and(|p| p.to_lowercase().starts_with(&home))
            {
                g.path = None;
            }
        }
    }
    let file = serde_json::json!({ "app": EXPORT_APP, "version": version, "settings": s });
    let json = serde_json::to_string_pretty(&file).map_err(io::Error::other)?;
    write_atomic(path, &json)
}

/// Reglages d'un fichier exporte, ou d'une copie de `settings.json`. `None` si ce n'est
/// ni l'un ni l'autre : tous les champs etant facultatifs, n'importe quel objet JSON
/// passerait sinon pour des reglages par defaut.
pub fn parse_import(bytes: &[u8]) -> Option<Settings> {
    let value: Value = serde_json::from_slice(without_bom(bytes)).ok()?;
    let body = if value.get("app").and_then(Value::as_str) == Some(EXPORT_APP) {
        value.get("settings")?.clone()
    } else {
        value
    };
    if !body.get("games")?.is_array() || !body.get("desktop")?.is_i64() {
        return None;
    }
    let mut s: Settings = serde_json::from_value(body).ok()?;
    s.sanitize();
    Some(s)
}

/// Sauvegarde proposee dans l'interface.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupInfo {
    /// Date de la sauvegarde, en ms depuis 1970 : sert aussi d'identifiant.
    pub saved_at: u64,
    pub games: usize,
    pub desktop: i32,
    pub game_default: i32,
}

fn backup_file(path: &Path, saved_at: u64) -> PathBuf {
    path.with_file_name("backups")
        .join(format!("settings-{saved_at}.json"))
}

/// Dates des sauvegardes presentes, de la plus recente a la plus ancienne.
fn backup_dates(path: &Path) -> Vec<u64> {
    let mut dates: Vec<u64> = fs::read_dir(path.with_file_name("backups"))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|f| {
            let name = f.file_name().into_string().ok()?;
            name.strip_prefix("settings-")?
                .strip_suffix(".json")?
                .parse()
                .ok()
        })
        .collect();
    dates.sort_unstable_by(|a, b| b.cmp(a));
    dates
}

/// Garde une copie du fichier de reglages actuel avant qu'il soit remplace, sauf s'il est
/// identique a la derniere sauvegarde ou si elle date de moins de `every`.
/// `clock` : heure actuelle, en ms depuis 1970.
pub fn backup(path: &Path, clock: u64, every: Duration) -> io::Result<()> {
    let Ok(current) = fs::read(path) else {
        return Ok(()); // Premier enregistrement : rien a garder.
    };
    let dates = backup_dates(path);
    if let Some(&last) = dates.first() {
        // Horloge reculee depuis : la sauvegarde « du futur » ne bloque pas les suivantes.
        let recent = last <= clock && u128::from(clock - last) < every.as_millis();
        if recent || fs::read(backup_file(path, last)).is_ok_and(|b| b == current) {
            return Ok(());
        }
    }
    let file = backup_file(path, clock);
    fs::create_dir_all(file.parent().unwrap_or(path))?;
    fs::write(&file, current)?;
    for old in backup_dates(path).into_iter().skip(BACKUPS_KEPT) {
        let _ = fs::remove_file(backup_file(path, old));
    }
    Ok(())
}

/// Sauvegardes lisibles, de la plus recente a la plus ancienne.
pub fn list_backups(path: &Path) -> Vec<BackupInfo> {
    backup_dates(path)
        .into_iter()
        .filter_map(|saved_at| {
            let s = read_backup(path, saved_at)?;
            Some(BackupInfo {
                saved_at,
                games: s.games.len(),
                desktop: s.desktop,
                game_default: s.game_default,
            })
        })
        .collect()
}

pub fn read_backup(path: &Path, saved_at: u64) -> Option<Settings> {
    parse(&fs::read(backup_file(path, saved_at)).ok()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backups_are_spaced_deduplicated_and_limited() {
        let dir = temp_dir("backups");
        let file = dir.join("settings.json");
        let every = BACKUP_EVERY.as_millis() as u64;
        backup(&file, 1, BACKUP_EVERY).unwrap();
        assert!(list_backups(&file).is_empty(), "rien a garder");

        let save = |desktop: i32| {
            let s = Settings {
                desktop,
                ..Settings::default()
            };
            save_settings(&file, &s).unwrap();
        };
        save(60);
        backup(&file, every, BACKUP_EVERY).unwrap();
        save(61);
        backup(&file, every + 1, BACKUP_EVERY).unwrap();
        assert_eq!(list_backups(&file).len(), 1, "trop rapprochee");
        backup(&file, every + 1, Duration::ZERO).unwrap();
        backup(&file, every * 5, BACKUP_EVERY).unwrap();
        assert_eq!(list_backups(&file).len(), 2, "contenu identique ignore");
        assert_eq!(read_backup(&file, every).unwrap().desktop, 60);
        assert_eq!(read_backup(&file, 42), None);

        for i in 0..15 {
            save(i);
            backup(&file, every * (10 + i as u64), BACKUP_EVERY).unwrap();
        }
        let list = list_backups(&file);
        assert_eq!(list.len(), BACKUPS_KEPT);
        assert_eq!(list[0].desktop, 14, "la plus recente d'abord");
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn export_then_import_and_reject_other_files() {
        let dir = temp_dir("export");
        let file = dir.join("export.json");
        let game = |exe: &str, path: &str| Game {
            id: exe.into(),
            name: exe.into(),
            exe: exe.into(),
            path: Some(path.into()),
            ..Game::default()
        };
        let s = Settings {
            desktop: 61,
            paused: true,
            games: vec![
                game("a.exe", r"C:\Users\Moi\a.exe"),
                game("b.exe", r"D:\b.exe"),
            ],
            ..Settings::default()
        };
        export_settings(&file, &s, "0.9.0", Some(r"c:\users\moi")).unwrap();
        let bytes = fs::read(&file).unwrap();
        assert!(!String::from_utf8_lossy(&bytes).contains("Moi"));
        let back = parse_import(&bytes).unwrap();
        assert_eq!(
            (back.desktop, back.games.len(), back.paused),
            (61, 2, false)
        );
        assert_eq!(back.games[1].path.as_deref(), Some(r"D:\b.exe"));

        // Une copie de settings.json convient aussi.
        assert!(parse_import(&serde_json::to_vec(&s).unwrap()).is_some());
        for bad in [
            "",
            "{}",
            "[]",
            r#"{"name":"x","version":"1"}"#,
            r#"{"app":"skiu-vibrance"}"#,
            r#"{"desktop":50,"games":[{"exe":1}]}"#,
        ] {
            assert_eq!(parse_import(bad.as_bytes()), None, "{bad}");
        }
        let _ = fs::remove_dir_all(dir);
    }

    use crate::model::{Game, Theme};

    fn temp_dir(tag: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!("skiu-test-{tag}-{}", std::process::id()))
    }

    #[test]
    fn roundtrip() {
        let dir = temp_dir("rt");
        let file = dir.join("settings.json");
        let mut s = Settings {
            desktop: 61,
            theme: Theme::Dark,
            ..Settings::default()
        };
        s.games.push(Game {
            id: "a".into(),
            name: "CS2".into(),
            exe: "cs2.exe".into(),
            path: Some("C:\\x\\cs2.exe".into()),
            percent: Some(90),
            enabled: true,
            ..Game::default()
        });
        save_settings(&file, &s).unwrap();
        assert_eq!(load_settings(&file), Some(s));
        assert_eq!(load_settings(&dir.join("absent.json")), None);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn corrupt_file_is_backed_up() {
        let dir = temp_dir("bad");
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("settings.json");
        fs::write(&file, "{\"desktop\": 6").unwrap();
        assert_eq!(load_settings(&file), None);
        assert!(!file.exists());
        assert_eq!(
            fs::read_to_string(dir.join("settings.json.bak")).unwrap(),
            "{\"desktop\": 6"
        );
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn non_utf8_file_is_backed_up() {
        let dir = temp_dir("bin");
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("settings.json");
        fs::write(&file, [0xff, 0xfe, 0x00, 0x7b]).unwrap();
        assert_eq!(load_settings(&file), None);
        assert!(dir.join("settings.json.bak").exists());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn failed_save_leaves_previous_file_and_no_temp() {
        let dir = temp_dir("fail");
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("settings.json");
        let s = Settings::default();
        save_settings(&file, &s).unwrap();
        // Un dossier a la place du fichier temporaire : l'ecriture echoue.
        fs::create_dir_all(dir.join("settings.json.tmp")).unwrap();
        let changed = Settings {
            desktop: 77,
            ..Settings::default()
        };
        assert!(save_settings(&file, &changed).is_err());
        assert_eq!(load_settings(&file), Some(s), "ancien fichier intact");
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn utf8_bom_is_accepted() {
        let dir = temp_dir("bom");
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("settings.json");
        fs::write(&file, "\u{feff}{\"desktop\": 66}").unwrap();
        assert_eq!(load_settings(&file).map(|s| s.desktop), Some(66));
        let _ = fs::remove_dir_all(dir);
    }
}
