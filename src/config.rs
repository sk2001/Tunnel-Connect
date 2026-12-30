//! Dossier de configuration et écriture des fichiers.

use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

/// `%APPDATA%\tunnel-connect` sous Windows,
/// `$XDG_CONFIG_HOME/tunnel-connect` (à défaut `~/.config`) sous Linux.
pub fn dir() -> Option<PathBuf> {
    let base = if cfg!(windows) {
        PathBuf::from(std::env::var_os("APPDATA")?)
    } else {
        match std::env::var_os("XDG_CONFIG_HOME").filter(|value| !value.is_empty()) {
            Some(folder) => PathBuf::from(folder),
            None => PathBuf::from(std::env::var_os("HOME")?).join(".config"),
        }
    };
    Some(base.join("tunnel-connect"))
}

/// Remplace le fichier d'un seul coup : il n'est jamais lu à moitié écrit.
/// Sous Linux, seul son propriétaire peut le lire.
pub fn write(path: &Path, content: &[u8]) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    let mut temporary = path.as_os_str().to_owned();
    temporary.push(".tmp");
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(&temporary)?.write_all(content)?;
    fs::rename(&temporary, path)
}
