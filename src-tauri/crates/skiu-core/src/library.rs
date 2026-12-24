//! Lecture des fichiers ou les lanceurs decrivent les jeux installes, et des raccourcis
//! Windows. Uniquement de l'analyse de contenu : les fichiers sont lus par `skiu-win`.

use serde::Serialize;
use serde_json::Value;

use crate::model::{folder_key, Game};

/// Jeu installe, trouve chez un lanceur.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FoundGame {
    pub name: String,
    /// Dossier d'installation : tout programme lance depuis ce dossier appartient au jeu.
    pub folder: String,
    /// Programme principal (connu du lanceur ou devine), pour l'icone.
    pub path: Option<String>,
    /// Deja dans la liste de l'utilisateur.
    pub known: bool,
}

/// Resultat de la recherche chez un lanceur installe.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LauncherScan {
    pub launcher: String,
    pub games: Vec<FoundGame>,
    /// Le lanceur est installe mais ses jeux n'ont pas pu etre lus.
    pub error: Option<String>,
}

/// Vrai si un jeu de la liste designe deja le jeu installe dans `folder`.
pub fn is_known(games: &[Game], folder: &str, path: Option<&str>) -> bool {
    let key = folder_key(folder);
    let inside = format!("{key}\\");
    let exe = path.and_then(|p| p.rsplit(['\\', '/']).next());
    games.iter().any(|g| {
        g.folder.as_ref().is_some_and(|f| folder_key(f) == key)
            || g.path
                .as_ref()
                .is_some_and(|p| folder_key(p).starts_with(&inside))
            // Jeu ajoute par son seul nom de fichier, jamais lance depuis.
            || (g.path.is_none() && exe.is_some_and(|e| g.exe.eq_ignore_ascii_case(e)))
    })
}

/// Paires cle / valeur d'un fichier VDF de Steam, avec leur profondeur.
fn vdf_pairs(text: &str) -> Vec<(usize, String, String)> {
    let mut out = Vec::new();
    let mut depth = 0;
    let mut key: Option<String> = None;
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        match c {
            '{' => {
                depth += 1;
                key = None;
            }
            '}' => {
                depth = usize::saturating_sub(depth, 1);
                key = None;
            }
            '"' => {
                let mut s = String::new();
                while let Some(c) = chars.next() {
                    match c {
                        '"' => break,
                        '\\' => s.extend(chars.next()),
                        c => s.push(c),
                    }
                }
                match key.take() {
                    Some(k) => out.push((depth, k, s)),
                    None => key = Some(s),
                }
            }
            _ => {}
        }
    }
    out
}

/// Bibliotheques declarees dans `libraryfolders.vdf`.
pub fn steam_libraries(text: &str) -> Vec<String> {
    vdf_pairs(text)
        .into_iter()
        .filter(|(depth, k, v)| {
            // Ancien format : `"1" "D:\\Steam"` directement sous la racine.
            (*depth == 2 && k == "path")
                || (*depth == 1 && k.parse::<u32>().is_ok() && v.contains(['\\', '/']))
        })
        .map(|(_, _, v)| v)
        .collect()
}

/// Nom et dossier (sous `steamapps/common`) decrits par un `appmanifest_*.acf`.
/// Les composants installes par Steam pour ses jeux ne sont pas des jeux.
pub fn steam_app(text: &str) -> Option<(String, String)> {
    let pairs = vdf_pairs(text);
    let get = |key: &str| {
        pairs
            .iter()
            .find(|(d, k, _)| *d == 1 && k.eq_ignore_ascii_case(key))
            .map(|(_, _, v)| v.clone())
            .filter(|v| !v.is_empty())
    };
    let name = get("name")?;
    let tool = name.starts_with("Steamworks Common")
        || name.starts_with("Proton ")
        || name.starts_with("Steam Linux Runtime")
        || name == "SteamVR";
    (!tool).then_some((name, get("installdir")?))
}

/// Jeu decrit par un manifeste d'Epic Games : nom, dossier et programme.
/// `Ok(None)` : contenu additionnel, installation incomplete ou logiciel.
pub fn epic_app(bytes: &[u8]) -> Result<Option<(String, String, String)>, serde_json::Error> {
    let v: Value = serde_json::from_slice(bytes)?;
    let text = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or_default();
    let addon = !text("MainGameAppName").is_empty() && text("MainGameAppName") != text("AppName");
    let incomplete = v.get("bIsIncompleteInstall").and_then(Value::as_bool) == Some(true);
    let game = v
        .get("AppCategories")
        .and_then(Value::as_array)
        .is_none_or(|c| c.is_empty() || c.iter().any(|c| c == "games"));
    let (name, folder) = (text("DisplayName"), text("InstallLocation"));
    if addon || incomplete || !game || name.is_empty() || folder.is_empty() {
        return Ok(None);
    }
    Ok(Some((
        name.into(),
        folder.into(),
        text("LaunchExecutable").into(),
    )))
}

/// Dossier des jeux Xbox d'un disque, d'apres son fichier `.GamingRoot`.
pub fn gaming_root(bytes: &[u8]) -> Option<String> {
    let body = bytes.strip_prefix(b"RGBX")?.get(4..)?;
    let s = utf16_until_nul(body);
    (!s.is_empty()).then_some(s)
}

/// Valeur d'un attribut dans la premiere balise `tag` d'un fichier XML.
fn xml_attr(text: &str, tag: &str, attr: &str) -> Option<String> {
    let start = text.find(&format!("<{tag} "))? + tag.len() + 1;
    let body = &text[start..start + text[start..].find('>')?];
    let at = body.find(&format!(" {attr}=\""))? + attr.len() + 3;
    let value = &body[at..at + body[at..].find('"')?];
    let value = value
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&");
    (!value.trim().is_empty()).then_some(value)
}

/// Nom affiche et programme d'un `MicrosoftGame.config`. Un nom traduit (`ms-resource:`)
/// n'est pas lisible ici : le nom du dossier sert alors de repli.
pub fn xbox_config(text: &str) -> (Option<String>, Option<String>) {
    (
        xml_attr(text, "ShellVisuals", "DefaultDisplayName")
            .filter(|n| !n.starts_with("ms-resource")),
        xml_attr(text, "Executable", "Name"),
    )
}

/// Programmes d'accompagnement, jamais le jeu lui-meme.
const NOT_THE_GAME: &[&str] = &[
    "unins",
    "crash",
    "redist",
    "setup",
    "install",
    "report",
    "helper",
    "cefprocess",
    "subprocess",
    "anticheat",
    "battleye",
    "beservice",
    "easyanti",
    "dotnet",
    "vc_",
    "dxweb",
    "updater",
    "webview",
    "benchmark",
    "server",
    "editor",
];

fn letters(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// Programme principal probable d'un jeu parmi `(chemin, taille)` : celui qui porte le nom
/// du jeu, sinon le plus gros, les lanceurs passant en dernier.
pub fn guess_main_exe(name: &str, files: &[(String, u64)]) -> Option<String> {
    let game = letters(name);
    files
        .iter()
        .filter_map(|(path, size)| {
            let file = path.rsplit(['\\', '/']).next()?.to_lowercase();
            let stem = file.strip_suffix(".exe")?;
            if NOT_THE_GAME.iter().any(|x| stem.contains(x)) {
                return None;
            }
            let key = letters(stem);
            let named =
                key.len() >= 3 && !game.is_empty() && (game.contains(&key) || key.contains(&game));
            Some(((!stem.contains("launcher"), named, *size), path))
        })
        .max_by_key(|(score, _)| *score)
        .map(|(_, path)| path.clone())
}

fn u32_at(b: &[u8], at: usize) -> Option<usize> {
    let bytes = b.get(at..at.checked_add(4)?)?;
    Some(u32::from_le_bytes(bytes.try_into().ok()?) as usize)
}

fn utf16_until_nul(b: &[u8]) -> String {
    let units: Vec<u16> = b
        .chunks_exact(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .take_while(|&c| c != 0)
        .collect();
    String::from_utf16_lossy(&units)
}

/// Texte 8 bits d'un raccourci (page de code occidentale), jusqu'au caractere nul.
fn ansi_until_nul(b: &[u8]) -> String {
    b.iter()
        .take_while(|&&c| c != 0)
        .map(|&c| c as char)
        .collect()
}

/// Cible d'un raccourci Windows (`.lnk`, format MS-SHLLINK), avec d'eventuelles variables
/// d'environnement. `None` si le raccourci ne designe pas un fichier local.
pub fn shortcut_target(b: &[u8]) -> Option<String> {
    const HEADER: usize = 0x4C;
    if u32_at(b, 0)? != HEADER {
        return None;
    }
    let flags = u32_at(b, 0x14)?;
    let mut at = HEADER;
    if flags & 0x1 != 0 {
        // Liste d'identifiants du Shell, precedee de sa taille.
        let size = b.get(at..at + 2)?;
        at += 2 + u16::from_le_bytes([size[0], size[1]]) as usize;
    }
    if flags & 0x2 != 0 {
        let info = b.get(at..)?;
        let info = info.get(..u32_at(info, 0)?)?;
        let local = u32_at(info, 8)? & 0x1 != 0;
        if local {
            let part = |ansi: usize, unicode: usize| -> Option<String> {
                let wide = (u32_at(info, 4)? >= 0x24)
                    .then(|| u32_at(info, unicode))
                    .flatten()
                    .filter(|&o| o != 0);
                match wide {
                    Some(o) => Some(utf16_until_nul(info.get(o..)?)),
                    None => Some(ansi_until_nul(info.get(u32_at(info, ansi)?..)?)),
                }
            };
            let target = part(0x10, 0x1C)? + &part(0x18, 0x20)?;
            if !target.is_empty() {
                return Some(target);
            }
        }
    }
    // Pas d'emplacement enregistre : chemin avec variables, dans les donnees annexes.
    let signature = 0xA000_0001u32.to_le_bytes();
    let block = b.windows(4).position(|w| w == signature)?;
    let target = utf16_until_nul(b.get(block + 4 + 260..)?.get(..520)?);
    (!target.is_empty()).then_some(target)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steam_files_are_read() {
        let new = r#""libraryfolders"
{
	"0"
	{
		"path"		"C:\\Program Files (x86)\\Steam"
		"apps" { "228980" "42" "730" "99" }
	}
	"1" { "path" "D:\\Steam" }
}"#;
        assert_eq!(
            steam_libraries(new),
            [r"C:\Program Files (x86)\Steam", r"D:\Steam"]
        );
        let old = r#""LibraryFolders" { "TimeNextStatsReport" "12" "1" "E:\\Jeux" }"#;
        assert_eq!(steam_libraries(old), [r"E:\Jeux"]);

        let app = |name: &str| {
            format!(
                r#""AppState" {{ "appid" "730" "name" "{name}" "installdir" "CSGO" "UserConfig" {{ "name" "x" }} }}"#
            )
        };
        assert_eq!(
            steam_app(&app("Counter-Strike 2")),
            Some(("Counter-Strike 2".into(), "CSGO".into()))
        );
        assert_eq!(steam_app(&app("Steamworks Common Redistributables")), None);
        assert_eq!(steam_app("n'importe quoi \"{"), None);
    }

    #[test]
    fn epic_manifests_are_filtered() {
        let base = r#""DisplayName":"Hades","InstallLocation":"D:\\Epic\\Hades","LaunchExecutable":"x64/Hades.exe","AppName":"Min""#;
        let read = |extra: &str| epic_app(format!("{{{base}{extra}}}").as_bytes()).unwrap();
        assert_eq!(
            read(r#","MainGameAppName":"Min","AppCategories":["public","games"]"#),
            Some((
                "Hades".into(),
                r"D:\Epic\Hades".into(),
                "x64/Hades.exe".into()
            ))
        );
        assert_eq!(read(r#","MainGameAppName":"Autre""#), None, "extension");
        assert_eq!(read(r#","bIsIncompleteInstall":true"#), None);
        assert_eq!(read(r#","AppCategories":["engines"]"#), None);
        assert!(epic_app(b"{").is_err());
    }

    #[test]
    fn xbox_files_are_read() {
        let mut root = b"RGBX\x01\0\0\0".to_vec();
        root.extend("XboxGames\0".encode_utf16().flat_map(u16::to_le_bytes));
        assert_eq!(gaming_root(&root).as_deref(), Some("XboxGames"));
        assert_eq!(gaming_root(b"RGBX"), None);
        let xml = r#"<Game><ExecutableList><Executable Name="Bin\Halo.exe" Id="Game"/></ExecutableList>
            <ShellVisuals DefaultDisplayName="Halo &amp; Co" StoreLogo="a.png"/></Game>"#;
        assert_eq!(
            xbox_config(xml),
            (Some("Halo & Co".into()), Some(r"Bin\Halo.exe".into()))
        );
        let xml = r#"<ShellVisuals StoreLogo="a" DefaultDisplayName="ms-resource:Name"/>"#;
        assert_eq!(xbox_config(xml), (None, None));
    }

    #[test]
    fn main_exe_is_guessed() {
        let pick = |name: &str, files: &[(&str, u64)]| {
            let files: Vec<_> = files.iter().map(|&(p, s)| (p.to_string(), s)).collect();
            guess_main_exe(name, &files)
        };
        let files = [
            (r"C:\g\UnityCrashHandler64.exe", 900),
            (r"C:\g\launcher.exe", 800),
            (r"C:\g\tool.exe", 700),
            (r"C:\g\Hades.exe", 10),
        ];
        assert_eq!(pick("Hades", &files).as_deref(), Some(r"C:\g\Hades.exe"));
        assert_eq!(pick("Autre", &files).as_deref(), Some(r"C:\g\tool.exe"));
        assert_eq!(
            pick("X", &files[..2]).as_deref(),
            Some(r"C:\g\launcher.exe")
        );
        assert_eq!(pick("X", &files[..1]), None);
    }

    #[test]
    fn known_games_are_recognised() {
        let g = |exe: &str, path: Option<&str>, folder: Option<&str>| Game {
            exe: exe.into(),
            path: path.map(Into::into),
            folder: folder.map(Into::into),
            ..Game::default()
        };
        let dir = r"D:\Jeux\Hades";
        let exe = Some(r"D:\Jeux\Hades\x64\Hades.exe");
        assert!(is_known(&[g("*", None, Some("d:/jeux/hades/"))], dir, exe));
        assert!(is_known(&[g("Hades.exe", exe, None)], dir, None));
        assert!(is_known(&[g("hades.exe", None, None)], dir, exe));
        // Le dossier parent donne un niveau commun, pas un reglage propre au jeu.
        assert!(!is_known(&[g("*", None, Some(r"D:\Jeux"))], dir, exe));
        assert!(!is_known(
            &[g("a.exe", Some(r"D:\Jeux\Hades II\a.exe"), None)],
            dir,
            exe
        ));
    }

    /// Raccourci minimal : en-tete, liste d'identifiants, puis emplacement local.
    fn lnk(unicode: bool) -> Vec<u8> {
        let mut b = vec![0u8; 0x4C];
        b[0] = 0x4C;
        b[0x14] = 0x3;
        b.extend([3, 0, 9, 9, 9]);
        let path = r"D:\Jeux\é.exe";
        let (header, body): (u32, Vec<u8>) = if unicode {
            (
                0x24,
                path.encode_utf16()
                    .chain([0])
                    .flat_map(u16::to_le_bytes)
                    .collect(),
            )
        } else {
            (0x1C, path.chars().map(|c| c as u8).chain([0]).collect())
        };
        let end = header + body.len() as u32;
        let mut info = vec![end + 2, header, 1, 0, header, 0, end];
        if unicode {
            info.extend([header, end]);
        }
        b.extend(info.iter().flat_map(|v| v.to_le_bytes()));
        b.extend(body);
        b.extend([0, 0]);
        b
    }

    #[test]
    fn shortcuts_give_their_target() {
        for unicode in [true, false] {
            let b = lnk(unicode);
            assert_eq!(shortcut_target(&b).as_deref(), Some(r"D:\Jeux\é.exe"));
            // Fichier tronque n'importe ou : jamais d'arret brutal.
            for n in 0..b.len() {
                let _ = shortcut_target(&b[..n]);
            }
        }
        assert_eq!(shortcut_target(b"[InternetShortcut]"), None);

        let mut b = vec![0u8; 0x4C];
        b[0] = 0x4C;
        b.extend(0x314u32.to_le_bytes());
        b.extend(0xA000_0001u32.to_le_bytes());
        b.extend([0; 260]);
        let mut wide: Vec<u8> = r"%ProgramFiles%\a.exe"
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();
        wide.resize(520, 0);
        b.extend(wide);
        assert_eq!(
            shortcut_target(&b).as_deref(),
            Some(r"%ProgramFiles%\a.exe")
        );
    }
}
