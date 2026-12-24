//! Jeux installes par Steam, Epic Games, GOG, Battle.net, Riot, EA, Ubisoft et Xbox.
//! Chaque lanceur est lu separement : un lanceur absent est ignore, un lanceur illisible
//! est signale sans empecher de voir les autres.

use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
};

use skiu_core::{
    epic_app, gaming_root, guess_main_exe, is_known, steam_app, steam_libraries, xbox_config,
    FoundGame, Game, LauncherScan,
};

use crate::registry::{subkeys, text, Root};

/// Jeu brut : nom, dossier, programme s'il est connu.
type Raw = (String, PathBuf, Option<PathBuf>);
/// `Ok(None)` : lanceur absent.
type Scan = Result<Option<Vec<Raw>>, String>;
type Reader = fn() -> Scan;

const UNINSTALL: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall";
const UNINSTALL_32: &str = r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall";

const LAUNCHERS: &[(&str, Reader)] = &[
    ("Steam", steam),
    ("Epic Games", epic),
    ("GOG", gog),
    ("Battle.net", battle_net),
    ("Riot Games", riot),
    ("EA", ea),
    ("Ubisoft Connect", ubisoft),
    ("Xbox", xbox),
];

fn read_text(path: &Path) -> Result<String, String> {
    fs::read(path)
        .map(|b| String::from_utf8_lossy(&b).into_owned())
        .map_err(|e| e.to_string())
}

fn steam() -> Scan {
    let Some(root) = text(Root::User, r"Software\Valve\Steam", "SteamPath").or_else(|| {
        text(
            Root::Machine,
            r"SOFTWARE\WOW6432Node\Valve\Steam",
            "InstallPath",
        )
    }) else {
        return Ok(None);
    };
    let apps = Path::new(&root).join("steamapps");
    if !apps.is_dir() {
        return Ok(None); // Desinstalle, ou jamais lance.
    }
    let mut libraries = vec![PathBuf::from(&root)];
    let list = apps.join("libraryfolders.vdf");
    if list.exists() {
        libraries.extend(
            steam_libraries(&read_text(&list)?)
                .into_iter()
                .map(PathBuf::from),
        );
    }
    let mut out = Vec::new();
    for library in libraries {
        // Bibliotheque sur un disque debranche : les autres restent lisibles.
        let apps = library.join("steamapps");
        for file in fs::read_dir(&apps).into_iter().flatten().flatten() {
            let name = file.file_name().to_string_lossy().to_lowercase();
            if !name.starts_with("appmanifest_") || !name.ends_with(".acf") {
                continue;
            }
            if let Some((name, dir)) = read_text(&file.path()).ok().and_then(|t| steam_app(&t)) {
                out.push((name, apps.join("common").join(dir), None));
            }
        }
    }
    Ok(Some(out))
}

fn program_data() -> PathBuf {
    std::env::var_os("ProgramData").map_or_else(|| r"C:\ProgramData".into(), PathBuf::from)
}

fn epic() -> Scan {
    let dir = program_data().join(r"Epic\EpicGamesLauncher\Data\Manifests");
    if !dir.is_dir() {
        return Ok(None);
    }
    let mut out = Vec::new();
    for file in fs::read_dir(&dir).map_err(|e| e.to_string())?.flatten() {
        if file.path().extension().is_none_or(|e| e != "item") {
            continue;
        }
        let app = fs::read(file.path()).ok().and_then(|b| epic_app(&b).ok());
        if let Some((name, folder, exe)) = app.flatten() {
            let folder = PathBuf::from(folder);
            let exe = (!exe.is_empty()).then(|| folder.join(exe));
            out.push((name, folder, exe));
        }
    }
    Ok(Some(out))
}

fn gog() -> Scan {
    let root = r"SOFTWARE\WOW6432Node\GOG.com\Games";
    let Some(keys) = subkeys(Root::Machine, root) else {
        return Ok(None);
    };
    Ok(Some(
        keys.iter()
            .filter_map(|k| {
                let get = |name: &str| text(Root::Machine, &format!(r"{root}\{k}"), name);
                if get("dependsOn").is_some() {
                    return None; // Contenu additionnel.
                }
                Some((
                    get("gameName")?,
                    get("path")?.into(),
                    get("exe").map(Into::into),
                ))
            })
            .collect(),
    ))
}

fn ubisoft() -> Scan {
    let root = r"SOFTWARE\WOW6432Node\Ubisoft\Launcher\Installs";
    let Some(keys) = subkeys(Root::Machine, root) else {
        return Ok(None);
    };
    Ok(Some(
        keys.iter()
            .filter_map(|k| {
                let dir =
                    PathBuf::from(text(Root::Machine, &format!(r"{root}\{k}"), "InstallDir")?);
                Some((dir.file_name()?.to_string_lossy().into_owned(), dir, None))
            })
            .collect(),
    ))
}

/// Programme inscrit dans la liste de desinstallation de Windows.
struct Installed {
    key: String,
    name: String,
    publisher: String,
    uninstall: String,
    folder: Option<PathBuf>,
}

fn installed() -> Vec<Installed> {
    let mut out = Vec::new();
    for (root, path) in [
        (Root::Machine, UNINSTALL),
        (Root::Machine, UNINSTALL_32),
        (Root::User, UNINSTALL),
    ] {
        for key in subkeys(root, path).unwrap_or_default() {
            let get = |name: &str| text(root, &format!(r"{path}\{key}"), name);
            if let Some(name) = get("DisplayName") {
                out.push(Installed {
                    name,
                    publisher: get("Publisher").unwrap_or_default(),
                    uninstall: get("UninstallString").unwrap_or_default().to_lowercase(),
                    folder: get("InstallLocation")
                        .map(|f| PathBuf::from(f.trim_matches('"').replace('/', "\\"))),
                    key,
                });
            }
        }
    }
    out
}

/// Jeux d'un lanceur qui les declare seulement a Windows.
fn from_installed(launcher: &[&str], keep: impl Fn(&Installed) -> bool) -> Scan {
    let all = installed();
    let itself = |p: &Installed| {
        launcher
            .iter()
            .any(|n| p.name.trim().eq_ignore_ascii_case(n))
    };
    let games: Vec<Raw> = all
        .iter()
        .filter(|p| !itself(p) && keep(p))
        .filter_map(|p| Some((p.name.clone(), p.folder.clone()?, None)))
        .collect();
    Ok((!games.is_empty() || all.iter().any(itself)).then_some(games))
}

fn battle_net() -> Scan {
    from_installed(&["Battle.net"], |p| {
        p.uninstall.contains("battle.net") && p.uninstall.contains("--uid")
    })
}

fn riot() -> Scan {
    from_installed(&["Riot Client", "Riot Vanguard"], |p| {
        p.key.starts_with("Riot Game ")
    })
}

fn ea() -> Scan {
    from_installed(&["EA app", "EA Desktop", "Origin"], |p| {
        p.uninstall.contains("eainstaller")
            || (p.publisher.starts_with("Electronic Arts") && p.uninstall.contains("cleanup.exe"))
    })
}

fn xbox() -> Scan {
    let mut found = false;
    let mut out = Vec::new();
    let mut error = None;
    for letter in 'A'..='Z' {
        let drive = PathBuf::from(format!(r"{letter}:\"));
        let Some(root) = fs::read(drive.join(".GamingRoot"))
            .ok()
            .and_then(|b| gaming_root(&b))
        else {
            continue;
        };
        found = true;
        let dirs = match fs::read_dir(drive.join(root.trim_start_matches(['\\', '/']))) {
            Ok(d) => d,
            Err(e) => {
                error = Some(e.to_string());
                continue;
            }
        };
        for dir in dirs.flatten() {
            let content = dir.path().join("Content");
            let Ok(config) = read_text(&content.join("MicrosoftGame.config")) else {
                continue;
            };
            let (name, exe) = xbox_config(&config);
            out.push((
                name.unwrap_or_else(|| dir.file_name().to_string_lossy().into_owned()),
                dir.path(),
                exe.map(|e| content.join(e)),
            ));
        }
    }
    match error {
        Some(e) if out.is_empty() => Err(e),
        _ => Ok(found.then_some(out)),
    }
}

/// Programmes du dossier d'un jeu. La recherche est bornee : certains jeux ont des
/// centaines de milliers de fichiers, loin du programme principal.
fn executables(folder: &Path) -> Vec<(String, u64)> {
    let mut out = Vec::new();
    let mut level = vec![folder.to_path_buf()];
    let mut budget = 5_000;
    for _ in 0..5 {
        let mut next = Vec::new();
        for dir in level {
            for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
                budget -= 1;
                if budget == 0 {
                    return out;
                }
                let Ok(kind) = entry.file_type() else {
                    continue;
                };
                let path = entry.path();
                if kind.is_dir() {
                    next.push(path);
                } else if path
                    .extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("exe"))
                {
                    let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
                    out.push((path.to_string_lossy().into_owned(), size));
                }
            }
        }
        level = next;
    }
    out
}

fn display(path: &Path) -> String {
    path.to_string_lossy()
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_string()
}

/// Lanceurs installes et leurs jeux, tries par nom. `games` : liste de l'utilisateur.
pub fn scan(games: &[Game]) -> Vec<LauncherScan> {
    let results: Vec<(&str, Scan)> = std::thread::scope(|s| {
        let running: Vec<_> = LAUNCHERS
            .iter()
            .map(|&(name, read)| (name, s.spawn(read)))
            .collect();
        running
            .into_iter()
            .map(|(name, t)| (name, t.join().unwrap_or_else(|_| Err("illisible".into()))))
            .collect()
    });
    // Un jeu lance par deux lanceurs (Ubisoft via Steam...) n'apparait que chez le premier.
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for (launcher, result) in results {
        let (raw, error) = match result {
            Ok(None) => continue,
            Ok(Some(raw)) => (raw, None),
            Err(e) => (Vec::new(), Some(e)),
        };
        let mut found = Vec::new();
        for (name, folder, exe) in raw {
            let shown = display(&folder);
            // Un dossier racine engloberait tout le disque.
            if folder.parent().is_none() || !folder.is_dir() || !seen.insert(shown.to_lowercase()) {
                continue;
            }
            let path = exe
                .filter(|e| e.is_file())
                .map(|e| display(&e))
                .or_else(|| guess_main_exe(&name, &executables(&folder)))
                .map(|p| p.replace('/', "\\"));
            found.push(FoundGame {
                known: is_known(games, &shown, path.as_deref()),
                name: name.replace(['™', '®'], "").trim().to_string(),
                folder: shown,
                path,
            });
        }
        found.sort_by_key(|g| g.name.to_lowercase());
        out.push(LauncherScan {
            launcher: launcher.into(),
            games: found,
            error,
        });
    }
    out
}
