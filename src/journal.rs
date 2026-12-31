//! Journal des événements, pour comprendre après coup pourquoi une connexion
//! échoue. Il ne doit contenir ni code ni clé.

use std::{
    fs::{self, OpenOptions},
    io::{self, Write},
    path::Path,
    sync::Mutex,
    time::{SystemTime, UNIX_EPOCH},
};

pub const FILE: &str = "tunnel-connect.log";

/// Au-delà, le journal devient `tunnel-connect.log.old` et repart de zéro.
const MAX_SIZE: u64 = 1024 * 1024;

/// Une suite alphanumérique aussi longue est traitée comme un code.
const SECRET_LENGTH: usize = 32;

static WRITING: Mutex<()> = Mutex::new(());

pub fn append(folder: &Path, message: &str) -> io::Result<()> {
    let _guard = WRITING
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    fs::create_dir_all(folder)?;
    let path = folder.join(FILE);
    if fs::metadata(&path).is_ok_and(|file| file.len() > MAX_SIZE) {
        fs::rename(&path, folder.join(format!("{FILE}.old")))?;
    }
    let mut file = OpenOptions::new().create(true).append(true).open(path)?;
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs());
    writeln!(file, "{} {}", date(now), redact(message))
}

/// Masque les codes et remet le message sur une ligne.
fn redact(message: &str) -> String {
    let mut clean = String::with_capacity(message.len());
    let mut word = String::new();
    for character in message.chars().chain(['\n']) {
        if character.is_ascii_alphanumeric() {
            word.push(character);
            continue;
        }
        if word.len() >= SECRET_LENGTH {
            clean.push('…');
        } else {
            clean.push_str(&word);
        }
        word.clear();
        clean.push(if character.is_control() {
            ' '
        } else {
            character
        });
    }
    clean.trim_end().to_owned()
}

/// Secondes depuis 1970 vers `AAAA-MM-JJ hh:mm:ssZ` (UTC).
fn date(seconds: u64) -> String {
    let (days, time) = (seconds / 86_400, seconds % 86_400);
    // Calendrier grégorien, compté depuis un 1er mars.
    let shifted = days + 719_468;
    let era = shifted / 146_097;
    let day_of_era = shifted % 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_from_march = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_from_march + 2) / 5 + 1;
    let month = if month_from_march < 10 {
        month_from_march + 3
    } else {
        month_from_march - 9
    };
    let year = year_of_era + era * 400 + u64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02}:{:02}Z",
        time / 3600,
        time / 60 % 60,
        time % 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_dates() {
        assert_eq!(date(0), "1970-01-01 00:00:00Z");
        assert_eq!(date(951_827_696), "2000-02-29 12:34:56Z");
        assert_eq!(date(1_798_761_599), "2026-12-31 23:59:59Z");
    }

    #[test]
    fn hides_codes() {
        let code = "ab12".repeat(16);
        assert_eq!(redact(&format!("lost {code}:\nretry")), "lost …: retry");
    }
}
