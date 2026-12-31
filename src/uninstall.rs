//! Retire ce que Tunnel-Connect a écrit sur le PC. Le programme lui-même reste :
//! un exécutable qui tourne ne peut pas s'effacer.

use std::{fs, io, path::Path};

use anyhow::{Context, Result};

use crate::{LOG_FILE, i18n};

/// Démarrage avec Windows : clé de `HKEY_CURRENT_USER` et nom de la valeur.
pub const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
pub const RUN_NAME: &str = "Tunnel-Connect";
/// Identifiant déclaré à Windows pour les notifications.
pub const APP_ID: &str = "TunnelConnect.App";

/// Les fichiers créés directement dans le dossier de réglages.
const FILES: [&str; 6] = [
    "identity.key",
    "settings.yaml",
    "machine-name",
    "icon.png",
    i18n::FILE,
    LOG_FILE,
];

/// Seuls les fichiers de Tunnel-Connect sont effacés : un fichier ajouté par
/// l'utilisateur reste, avec son dossier. Le verrou est laissé à `Instance`.
pub(crate) fn remove_files(root: &Path, keep_profiles: bool) -> Result<()> {
    for name in FILES {
        remove_file(&root.join(name))?;
        // Reste d'une écriture interrompue.
        remove_file(&root.join(format!("{name}.tmp")))?;
    }
    remove_file(&root.join(format!("{LOG_FILE}.old")))?;
    remove_yaml(&root.join("hosts"))?;
    if !keep_profiles {
        remove_yaml(&root.join("profiles"))?;
    }
    Ok(())
}

/// Les entrées du registre. Sous Linux, il n'y a rien hors du dossier.
pub(crate) fn remove_system_entries() -> Result<()> {
    #[cfg(windows)]
    {
        use windows_registry::CURRENT_USER;

        // Une entrée déjà absente n'est pas une erreur.
        let absent = |result: windows_registry::Result<()>| match result {
            // ERROR_FILE_NOT_FOUND
            Err(error) if error.code().0 as u32 == 0x8007_0002 => Ok(()),
            other => other,
        };
        absent(
            CURRENT_USER
                .create(RUN_KEY)
                .and_then(|key| key.remove_value(RUN_NAME)),
        )
        .context(RUN_KEY)?;
        let notifications = format!(r"Software\Classes\AppUserModelId\{APP_ID}");
        absent(CURRENT_USER.remove_tree(&notifications)).context(notifications)?;
    }
    Ok(())
}

pub(crate) fn remove_file(path: &Path) -> Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => {
            Err(error).with_context(|| path.display().to_string())
        }
        _ => Ok(()),
    }
}

/// Le dossier disparaît s'il ne reste rien dedans.
pub(crate) fn remove_empty_folder(folder: &Path) -> Result<()> {
    match fs::remove_dir(folder) {
        Err(error)
            if !matches!(
                error.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::DirectoryNotEmpty
            ) =>
        {
            Err(error).with_context(|| folder.display().to_string())
        }
        _ => Ok(()),
    }
}

fn remove_yaml(folder: &Path) -> Result<()> {
    let entries = match fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error).with_context(|| folder.display().to_string()),
    };
    for entry in entries {
        let path = entry?.path();
        let name = path.file_name().and_then(|name| name.to_str());
        if name.is_some_and(|name| name.ends_with(".yaml") || name.ends_with(".yaml.tmp")) {
            remove_file(&path)?;
        }
    }
    remove_empty_folder(folder)
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    /// Un dossier de réglages complet, plus un fichier de l'utilisateur.
    fn installation(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("tc-{name}-{}", std::process::id()));
        fs::remove_dir_all(&root).ok();
        for folder in ["hosts", "profiles"] {
            fs::create_dir_all(root.join(folder)).unwrap();
            fs::write(root.join(folder).join("p-test.yaml"), "x").unwrap();
        }
        for file in FILES {
            fs::write(root.join(file), "x").unwrap();
        }
        root
    }

    #[test]
    fn removes_everything_it_wrote() {
        let root = installation("uninstall-all");
        remove_files(&root, false).unwrap();
        remove_empty_folder(&root).unwrap();
        assert!(!root.exists());
    }

    #[test]
    fn keeps_profiles_and_unknown_files() {
        let root = installation("uninstall-keep");
        fs::write(root.join("notes.txt"), "x").unwrap();
        remove_files(&root, true).unwrap();
        remove_empty_folder(&root).unwrap();
        assert!(root.join("profiles").join("p-test.yaml").exists());
        assert!(root.join("notes.txt").exists());
        assert!(!root.join("hosts").exists());
        assert!(!root.join("identity.key").exists());
        fs::remove_dir_all(root).unwrap();
    }
}
