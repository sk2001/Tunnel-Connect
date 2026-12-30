//! Textes en anglais et en français, et mémorisation de la langue choisie.

use std::{
    fmt, fs, io,
    path::{Path, PathBuf},
};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Lang {
    #[default]
    En,
    Fr,
}

impl Lang {
    pub fn code(self) -> &'static str {
        match self {
            Self::En => "en",
            Self::Fr => "fr",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        [Self::En, Self::Fr]
            .into_iter()
            .find(|lang| code.trim().eq_ignore_ascii_case(lang.code()))
    }

    pub fn texts(self) -> &'static Texts {
        match self {
            Self::En => &EN,
            Self::Fr => &FR,
        }
    }

    /// Langue enregistrée, ou anglais à défaut.
    pub fn load() -> Self {
        settings_file().map_or_else(Self::default, |path| Self::load_from(&path))
    }

    pub fn save(self) -> io::Result<()> {
        let path = settings_file()
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no settings folder"))?;
        self.save_to(&path)
    }

    fn load_from(path: &Path) -> Self {
        fs::read_to_string(path)
            .ok()
            .and_then(|code| Self::from_code(&code))
            .unwrap_or_default()
    }

    fn save_to(self, path: &Path) -> io::Result<()> {
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)?;
        }
        fs::write(path, self.code())
    }
}

/// `%APPDATA%\tunnel-connect\language` sous Windows,
/// `$XDG_CONFIG_HOME/tunnel-connect/language` (à défaut `~/.config`) sous Linux.
fn settings_file() -> Option<PathBuf> {
    let base = if cfg!(windows) {
        PathBuf::from(std::env::var_os("APPDATA")?)
    } else {
        match std::env::var_os("XDG_CONFIG_HOME").filter(|value| !value.is_empty()) {
            Some(folder) => PathBuf::from(folder),
            None => PathBuf::from(std::env::var_os("HOME")?).join(".config"),
        }
    };
    Some(base.join("tunnel-connect").join("language"))
}

/// Problème que l'utilisateur doit comprendre, traduit à l'affichage.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Problem {
    InvalidCode,
    NoRelay,
    PortBusy,
    HostSilent,
    HostUnreachable,
    IncomingRefused,
    StreamInterrupted,
    GameNotListening,
}

impl Problem {
    pub fn text(self, lang: Lang) -> &'static str {
        let (en, fr) = match self {
            Self::InvalidCode => (
                "Invalid code: copy the whole code again",
                "Code invalide : recopie-le en entier",
            ),
            Self::NoRelay => (
                "No relay server reachable: check your Internet connection",
                "Aucun serveur relais joignable : vérifie ta connexion Internet",
            ),
            Self::PortBusy => (
                "Port 4000 is already in use on this PC",
                "Le port 4000 est déjà utilisé sur ce PC",
            ),
            Self::HostSilent => (
                "The host is not answering: is their tunnel-connect open?",
                "L'hôte ne répond pas : son tunnel-connect est-il ouvert ?",
            ),
            Self::HostUnreachable => (
                "Cannot connect to the host: is the code up to date?",
                "Connexion à l'hôte impossible : le code est-il à jour ?",
            ),
            Self::IncomingRefused => ("Incoming connection refused", "Connexion entrante refusée"),
            Self::StreamInterrupted => ("Stream interrupted", "Flux interrompu"),
            Self::GameNotListening => (
                "The game is not listening on port 4000: has the game been created?",
                "Le jeu n'écoute pas sur le port 4000 : la partie est-elle créée ?",
            ),
        };
        match lang {
            Lang::En => en,
            Lang::Fr => fr,
        }
    }
}

impl fmt::Display for Problem {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.text(Lang::En))
    }
}

/// Une erreur : le problème reconnu, s'il y en a un, et son détail technique.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failure {
    pub problem: Option<Problem>,
    pub detail: String,
}

impl Failure {
    pub fn text(&self, lang: Lang) -> String {
        match self.problem {
            Some(problem) if self.detail.is_empty() => problem.text(lang).to_owned(),
            Some(problem) => format!("{} ({})", problem.text(lang), self.detail),
            None => self.detail.clone(),
        }
    }
}

impl From<Problem> for Failure {
    fn from(problem: Problem) -> Self {
        Self {
            problem: Some(problem),
            detail: String::new(),
        }
    }
}

impl From<&anyhow::Error> for Failure {
    fn from(error: &anyhow::Error) -> Self {
        let problem = error.downcast_ref::<Problem>().copied();
        // Le texte du problème est déjà traduit : seules ses causes restent.
        let skipped = usize::from(problem.is_some());
        let detail = error
            .chain()
            .skip(skipped)
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join(": ");
        Self { problem, detail }
    }
}

/// Textes fixes des deux interfaces.
pub struct Texts {
    pub tagline: &'static str,
    pub host_title: &'static str,
    pub host_hint: &'static str,
    pub host_button: &'static str,
    pub join_title: &'static str,
    pub join_hint: &'static str,
    pub code_placeholder: &'static str,
    pub join_button: &'static str,
    pub ready_title: &'static str,
    pub ready_hint: &'static str,
    pub copy: &'static str,
    pub copied: &'static str,
    pub waiting: &'static str,
    pub one_guest: &'static str,
    /// Précédé du nombre d'amis.
    pub many_guests: &'static str,
    pub in_game_host: &'static str,
    pub connected: &'static str,
    pub in_game_join: &'static str,
    pub address: &'static str,
    pub preparing: &'static str,
    pub connecting: &'static str,
    pub stop: &'static str,
    pub host_gone: &'static str,
    pub cli_usage: &'static str,
    pub cli_code: &'static str,
    pub cli_stop: &'static str,
    pub cli_guest_joined: &'static str,
    pub cli_guest_left: &'static str,
    pub cli_error: &'static str,
}

const EN: Texts = Texts {
    tagline: "Play together, no VPN",
    host_title: "Host",
    host_hint: "Create a code and send it to your friend.",
    host_button: "Create a game",
    join_title: "Join",
    join_hint: "Paste the code you got from the host.",
    code_placeholder: "Game code",
    join_button: "Connect",
    ready_title: "Your game is ready",
    ready_hint: "Send this code to your friend. Do not post it publicly.",
    copy: "Copy code",
    copied: "✔ Code copied",
    waiting: "Waiting for your friend",
    one_guest: "1 friend connected",
    many_guests: "friends connected",
    in_game_host: "In game: Other Multiplayer > TCP/IP Game > Host Game",
    connected: "Connected to the host",
    in_game_join: "In game: Other Multiplayer > TCP/IP Game > Join Game",
    address: "Address to type:",
    preparing: "Preparing the code...",
    connecting: "Connecting to the host...",
    stop: "Stop",
    host_gone: "Connection with the host closed",
    cli_usage: "\
Usage:
  tunnel-connect-cli host             host and get a code
  tunnel-connect-cli join <code>      join a friend
Options:
  --lang <en|fr>                  choose and remember the language",
    cli_code: "Send this code to your friend:",
    cli_stop: "Press Ctrl+C to stop.",
    cli_guest_joined: "Friend connected.",
    cli_guest_left: "Friend disconnected.",
    cli_error: "Error:",
};

const FR: Texts = Texts {
    tagline: "Jouez ensemble, sans VPN",
    host_title: "Héberger",
    host_hint: "Crée un code et envoie-le à ton ami.",
    host_button: "Créer une partie",
    join_title: "Rejoindre",
    join_hint: "Colle le code reçu de l'hôte.",
    code_placeholder: "Code de la partie",
    join_button: "Se connecter",
    ready_title: "Ta partie est prête",
    ready_hint: "Envoie ce code à ton ami. Ne le publie pas.",
    copy: "Copier le code",
    copied: "✔ Code copié",
    waiting: "En attente de ton ami",
    one_guest: "1 ami connecté",
    many_guests: "amis connectés",
    in_game_host: "Dans le jeu : Other Multiplayer > TCP/IP Game > Host Game",
    connected: "Connecté à l'hôte",
    in_game_join: "Dans le jeu : Other Multiplayer > TCP/IP Game > Join Game",
    address: "Adresse à saisir :",
    preparing: "Préparation du code...",
    connecting: "Connexion à l'hôte...",
    stop: "Arrêter",
    host_gone: "Connexion avec l'hôte fermée",
    cli_usage: "\
Utilisation :
  tunnel-connect-cli host             héberger et obtenir un code
  tunnel-connect-cli join <code>      rejoindre un ami
Options :
  --lang <en|fr>                  choisir et retenir la langue",
    cli_code: "Donne ce code à ton ami :",
    cli_stop: "Ctrl+C pour arrêter.",
    cli_guest_joined: "Ami connecté.",
    cli_guest_left: "Ami déconnecté.",
    cli_error: "Erreur :",
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn english_by_default_then_remembers_the_choice() {
        let folder = std::env::temp_dir().join(format!("tunnel-connect-{}", std::process::id()));
        let path = folder.join("language");

        assert_eq!(Lang::load_from(&path), Lang::En);
        Lang::Fr.save_to(&path).unwrap();
        assert_eq!(Lang::load_from(&path), Lang::Fr);

        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn translates_a_problem_and_keeps_its_cause() {
        let error = anyhow::anyhow!("os error 10048").context(Problem::PortBusy);

        assert_eq!(
            Failure::from(&error).text(Lang::Fr),
            "Le port 4000 est déjà utilisé sur ce PC (os error 10048)"
        );
    }
}
