//! Journal de fonctionnement (`skiu-vibrance.log` dans le dossier des journaux) :
//! demarrage, jeux detectes, erreurs du pilote, rechargements, fermeture.
//! Le fichier est borne : au-dela de `MAX_SIZE`, il devient `skiu-vibrance.old.log`.

use std::{
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
    time::{SystemTime, UNIX_EPOCH},
};

const MAX_SIZE: u64 = 256 * 1024;

static FILE: OnceLock<PathBuf> = OnceLock::new();
static LOCK: Mutex<()> = Mutex::new(());

pub fn init(dir: &Path) {
    let _ = fs::create_dir_all(dir);
    let _ = FILE.set(dir.join("skiu-vibrance.log"));
}

pub fn dir() -> Option<&'static Path> {
    FILE.get().and_then(|f| f.parent())
}

/// Ajoute une ligne horodatee (heure de Windows). Une erreur d'ecriture est ignoree : le journal
/// ne doit jamais gener le fonctionnement de l'application.
pub fn write(msg: impl AsRef<str>) {
    let Some(path) = FILE.get() else { return };
    let _guard = LOCK.lock().unwrap_or_else(|p| p.into_inner());
    if fs::metadata(path).is_ok_and(|m| m.len() > MAX_SIZE) {
        let _ = fs::rename(path, path.with_extension("old.log"));
    }
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(f, "{} {}", timestamp(), msg.as_ref());
    }
}

/// Dernieres lignes du journal (pour le diagnostic).
pub fn tail(n: usize) -> Vec<String> {
    let Some(path) = FILE.get() else {
        return Vec::new();
    };
    let _guard = LOCK.lock().unwrap_or_else(|p| p.into_inner());
    let text = fs::read(path)
        .map(|b| String::from_utf8_lossy(&b).into_owned())
        .unwrap_or_default();
    let lines: Vec<&str> = text.lines().collect();
    lines[lines.len().saturating_sub(n)..]
        .iter()
        .map(|l| l.to_string())
        .collect()
}

fn timestamp() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format_local(secs, skiu_win::utc_offset_minutes())
}

/// `AAAA-MM-JJ HH:MM:SS +HH:MM` : heure locale et son decalage avec l'heure UTC.
fn format_local(utc_secs: u64, offset_min: i32) -> String {
    let local = utc_secs.saturating_add_signed(i64::from(offset_min) * 60);
    let sign = if offset_min < 0 { '-' } else { '+' };
    let abs = offset_min.unsigned_abs();
    format!(
        "{} {sign}{:02}:{:02}",
        format_date(local),
        abs / 60,
        abs % 60
    )
}

/// `AAAA-MM-JJ HH:MM:SS` (algorithme des dates civiles de H. Hinnant).
fn format_date(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02}:{:02}",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

#[cfg(test)]
mod tests {
    use super::{format_date, format_local};

    #[test]
    fn formats_dates() {
        assert_eq!(format_date(0), "1970-01-01 00:00:00");
        assert_eq!(format_date(951_782_400), "2000-02-29 00:00:00");
        assert_eq!(format_date(1_795_176_245), "2026-11-20 12:04:05");
    }

    #[test]
    fn shows_local_time_with_its_offset() {
        // 20 novembre 2026, 23:30 UTC : deja le 21 a Paris, encore l'apres-midi a Terre-Neuve.
        let secs = 1_795_217_400;
        assert_eq!(format_date(secs), "2026-11-20 23:30:00");
        assert_eq!(format_local(secs, 60), "2026-11-21 00:30:00 +01:00");
        assert_eq!(format_local(secs, -210), "2026-11-20 20:00:00 -03:30");
    }
}
