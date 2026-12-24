//! Retrait des informations personnelles d'un texte destine a etre partage.

/// Remplace le dossier personnel (`C:\Users\Prenom`) par `%USERPROFILE%`, sans tenir
/// compte de la casse ni du sens des separateurs.
pub fn mask_home(text: &str, home: &str) -> String {
    let home: Vec<char> = home.trim().trim_end_matches(['\\', '/']).chars().collect();
    // Une racine (`C:`) ou une valeur vide masquerait n'importe quel chemin.
    if home.len() < 4 {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        let end = i + home.len();
        let found = end <= chars.len()
            && chars[i..end].iter().zip(&home).all(|(a, b)| same(*a, *b))
            // `C:\Users\Lea` ne doit pas couper `C:\Users\Leandre`.
            && !chars
                .get(end)
                .is_some_and(|c| c.is_alphanumeric() || matches!(c, '-' | '_'));
        if found {
            out.push_str("%USERPROFILE%");
            i = end;
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    out
}

fn same(a: char, b: char) -> bool {
    let sep = |c| matches!(c, '\\' | '/');
    a == b || (sep(a) && sep(b)) || a.to_lowercase().eq(b.to_lowercase())
}

#[cfg(test)]
mod tests {
    use super::mask_home;

    const HOME: &str = r"C:\Users\Éloïse";

    #[test]
    fn masks_every_spelling_of_the_home_folder() {
        assert_eq!(
            mask_home(
                r"[dossier C:\Users\Éloïse\Jeux], c:/users/éloïse/x.exe, C:\Users\Éloïse",
                HOME
            ),
            r"[dossier %USERPROFILE%\Jeux], %USERPROFILE%/x.exe, %USERPROFILE%"
        );
        assert_eq!(
            mask_home(r"C:\Users\Éloïse\a", r"C:\Users\Éloïse\"),
            r"%USERPROFILE%\a"
        );
    }

    #[test]
    fn leaves_other_paths_alone() {
        let text = r"D:\Jeux\x.exe et C:\Users\Éloïsette\y.exe";
        assert_eq!(mask_home(text, HOME), text);
        assert_eq!(mask_home(r"C:\Jeux", ""), r"C:\Jeux");
        assert_eq!(mask_home(r"C:\Jeux", r"C:\"), r"C:\Jeux");
    }
}
