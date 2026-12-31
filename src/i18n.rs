//! Textes en anglais et en français, et mémorisation de la langue choisie.

use std::{
    fmt, fs, io,
    path::{Path, PathBuf},
};

use crate::config;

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

/// Le fichier qui retient la langue, dans le dossier de réglages.
pub(crate) const FILE: &str = "language";

fn settings_file() -> Option<PathBuf> {
    Some(config::dir()?.join(FILE))
}

/// Problème que l'utilisateur doit comprendre, traduit à l'affichage.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Problem {
    InvalidCode,
    InvalidRelay,
    NoRelay,
    PortBusy,
    HostSilent,
    HostUnreachable,
    IncomingRefused,
    StreamInterrupted,
    NothingListening,
    Refused,
}

impl Problem {
    pub fn text(self, lang: Lang) -> &'static str {
        let (en, fr) = match self {
            Self::InvalidCode => (
                "Invalid code: copy the whole code again",
                "Code invalide : recopie-le en entier",
            ),
            Self::InvalidRelay => (
                "Invalid relay address: it starts with https://",
                "Adresse de relais invalide : elle commence par https://",
            ),
            Self::NoRelay => (
                "No relay server reachable: check your Internet connection",
                "Aucun serveur relais joignable : vérifie ta connexion Internet",
            ),
            Self::PortBusy => (
                "A port of the profile is already in use on this PC",
                "Un port du profil est déjà utilisé sur ce PC",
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
            Self::NothingListening => (
                "Nothing is listening on this port on the host: is the server running?",
                "Rien n'écoute sur ce port chez l'hôte : le serveur est-il lancé ?",
            ),
            Self::Refused => (
                "The host of this code refuses this PC",
                "L'hôte de ce code refuse ce PC",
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
    pub active: &'static str,
    pub no_tunnel: &'static str,
    pub profiles: &'static str,
    pub no_profile: &'static str,
    pub new_profile: &'static str,
    pub join_tab: &'static str,
    pub edit: &'static str,
    pub delete: &'static str,
    pub save: &'static str,
    pub cancel: &'static str,
    pub confirm_delete: &'static str,
    pub name: &'static str,
    pub ports: &'static str,
    pub ports_hint: &'static str,
    pub optional_code: &'static str,
    pub hosted_profiles: &'static str,
    pub joined_profiles: &'static str,
    pub host_button: &'static str,
    pub join_button: &'static str,
    pub join_title: &'static str,
    pub code_placeholder: &'static str,
    pub machine_name: &'static str,
    pub role_host: &'static str,
    pub role_guest: &'static str,
    pub starting: &'static str,
    pub ready: &'static str,
    pub connecting: &'static str,
    pub connected: &'static str,
    pub reconnecting: &'static str,
    pub disconnected: &'static str,
    pub kicked: &'static str,
    pub banned: &'static str,
    pub failed: &'static str,
    pub code: &'static str,
    pub copy: &'static str,
    pub share_hint: &'static str,
    pub change_code: &'static str,
    pub apply: &'static str,
    pub renew: &'static str,
    pub renew_hint: &'static str,
    pub reconnect: &'static str,
    pub stop: &'static str,
    pub address: &'static str,
    pub machines: &'static str,
    pub count_hint: &'static str,
    pub no_machine: &'static str,
    pub machine: &'static str,
    pub status: &'static str,
    pub path: &'static str,
    pub latency: &'static str,
    pub since: &'static str,
    pub traffic: &'static str,
    pub open: &'static str,
    pub direct: &'static str,
    pub relay: &'static str,
    pub kick: &'static str,
    pub ban: &'static str,
    pub unban: &'static str,
    pub banned_list: &'static str,
    pub ban_question: &'static str,
    pub ban_renew: &'static str,
    pub host_banned: &'static str,
    pub autostart: &'static str,
    pub autostart_mark: &'static str,
    pub open_window: &'static str,
    pub quit: &'static str,
    pub quit_question: &'static str,
    pub connected_machines: &'static str,
    pub to_tray: &'static str,
    pub log: &'static str,
    pub already_running: &'static str,
    pub options: &'static str,
    pub notify: &'static str,
    pub start_with_system: &'static str,
    pub check_updates: &'static str,
    pub machine_arrived: &'static str,
    pub update_available: &'static str,
    pub download: &'static str,
    pub cli_commands: &'static str,
    pub cli_unknown_machine: &'static str,
    pub cli_ambiguous: &'static str,
    pub cli_usage: &'static str,
    pub cli_stop: &'static str,
    pub cli_error: &'static str,
    pub uninstall: &'static str,
    pub uninstall_question: &'static str,
    pub uninstall_detail: &'static str,
    pub keep_profiles: &'static str,
    pub uninstalled: &'static str,
    pub uninstall_left: &'static str,
    pub cli_confirm: &'static str,
    pub cli_yes: &'static str,
    pub cli_cancelled: &'static str,
    pub cli_not_running: &'static str,
    pub cli_window_running: &'static str,
    pub cli_no_tunnel: &'static str,
    pub cli_stopped: &'static str,
    pub cli_new_code: &'static str,
    pub cli_which_profile: &'static str,
    pub cli_background: &'static str,
    pub cli_start_failed: &'static str,
    pub relay_server: &'static str,
    pub relay_hint: &'static str,
    pub relay_public: &'static str,
}

const EN: Texts = Texts {
    tagline: "Share your ports, no VPN",
    active: "Active tunnels",
    no_tunnel: "No active tunnel.",
    profiles: "Profiles",
    no_profile: "No profile yet.",
    new_profile: "New profile",
    join_tab: "Join",
    edit: "Edit",
    delete: "Delete",
    save: "Save",
    cancel: "Cancel",
    confirm_delete: "Delete this profile and its code?",
    name: "Name",
    ports: "Ports, one per line",
    ports_hint: "4000/tcp\n6112/udp",
    optional_code: "Friend's code (leave empty if you host)",
    hosted_profiles: "I host",
    joined_profiles: "I join",
    host_button: "Host",
    join_button: "Connect",
    join_title: "Join with a code",
    code_placeholder: "Code from the host",
    machine_name: "Name of this PC, shown to hosts",
    role_host: "Host",
    role_guest: "Guest",
    starting: "Preparing the code...",
    ready: "Ready",
    connecting: "Connecting...",
    connected: "Connected",
    reconnecting: "Retrying...",
    disconnected: "Disconnected",
    kicked: "Removed by the host",
    banned: "Banned by the host",
    failed: "Failed",
    code: "Code",
    copy: "Copy",
    share_hint: "Do not post this code publicly.",
    change_code: "Change",
    apply: "Apply",
    renew: "New code",
    renew_hint: "Connected friends stay connected and get the new code.",
    reconnect: "Reconnect",
    stop: "Stop",
    address: "Address to connect to:",
    machines: "Machines",
    count_hint: "Connected machines / machines seen since hosting started",
    no_machine: "No machine has connected yet.",
    machine: "Machine",
    status: "Status",
    path: "Path",
    latency: "Latency",
    since: "For",
    traffic: "Sent / received",
    open: "Open",
    direct: "Direct",
    relay: "Relay",
    kick: "KICK",
    ban: "BAN",
    unban: "Lift ban",
    banned_list: "Banned machines",
    ban_question: "Ban this machine?",
    ban_renew: "Also change the code (recommended)",
    host_banned: "banned",
    autostart: "Host when the application opens",
    autostart_mark: "starts automatically",
    open_window: "Open",
    quit: "Quit",
    quit_question: "Quitting cuts the active tunnels. Quit?",
    connected_machines: "Connected machines",
    to_tray: "Minimize to tray",
    log: "Log",
    already_running: "Tunnel-Connect is already running on this PC",
    options: "Options",
    notify: "Notify me when a machine connects",
    start_with_system: "Start with Windows, in the notification area",
    check_updates: "Check GitHub for a new version at startup",
    machine_arrived: "Machine connected",
    update_available: "New version available",
    download: "Download",
    cli_commands: "Commands: machines, kick <machine>, ban <machine> [new-code], unban <machine>, new-code [profile], stop",
    cli_unknown_machine: "Unknown machine",
    cli_ambiguous: "Several machines match: use the identifier",
    cli_usage: "\
Usage:
  tunnel-connect-cli list                    list the profiles
  tunnel-connect-cli host <profile>...       host one or more profiles
  tunnel-connect-cli join <code>...          join one or more friends
  tunnel-connect-cli uninstall               remove settings, keys and profiles
  tunnel-connect-cli relay [<url>|default]   show or choose the relay server
  tunnel-connect-cli log [<profile>]         show the last lines of the log
For a console that is hosting or joined, from another terminal:
  tunnel-connect-cli status                  tunnels, codes and machines
  tunnel-connect-cli new-code [<profile>]    change the code of a hosted profile
  tunnel-connect-cli kick|ban|unban <machine>
  tunnel-connect-cli stop                    stop all tunnels
Options:
  -b, --background                           with host or join, give the terminal back
  --keep-profiles                            with uninstall, keep the profiles
  --lang <en|fr>                             choose and remember the language
  -V, --version                              show the version",
    cli_stop: "Press Ctrl+C to stop.",
    cli_error: "Error:",
    uninstall: "Uninstall",
    uninstall_question: "Uninstall Tunnel-Connect?",
    uninstall_detail: "Settings, keys, bans and logs are deleted for good: the codes you shared stop working.",
    keep_profiles: "Keep my profiles",
    uninstalled: "Uninstalled. To finish, delete the program:",
    uninstall_left: "Files remain in:",
    cli_confirm: "Type \"yes\" to continue:",
    cli_yes: "yes",
    cli_cancelled: "Cancelled: nothing was deleted.",
    cli_not_running: "No console is running.",
    cli_window_running: "Another copy is running (window or console): it cannot receive this command.",
    cli_no_tunnel: "No hosted profile with this name.",
    cli_stopped: "Stopped.",
    cli_new_code: "New code requested.",
    cli_which_profile: "Several profiles are hosted: give the name.",
    cli_background: "Running in the background. To stop: tunnel-connect-cli stop",
    cli_start_failed: "The background console could not start. See: tunnel-connect-cli log",
    relay_server: "Relay server",
    relay_hint: "Empty: public iroh relays. Used by the next tunnels; restart for joined ones.",
    relay_public: "public iroh relays",
};

const FR: Texts = Texts {
    tagline: "Partagez vos ports, sans VPN",
    active: "Tunnels actifs",
    no_tunnel: "Aucun tunnel actif.",
    profiles: "Profils",
    no_profile: "Aucun profil pour l'instant.",
    new_profile: "Nouveau profil",
    join_tab: "Rejoindre",
    edit: "Modifier",
    delete: "Supprimer",
    save: "Enregistrer",
    cancel: "Annuler",
    confirm_delete: "Supprimer ce profil et son code ?",
    name: "Nom",
    ports: "Ports, un par ligne",
    ports_hint: "4000/tcp\n6112/udp",
    optional_code: "Code de l'ami (laisse vide si tu héberges)",
    hosted_profiles: "J'héberge",
    joined_profiles: "Je rejoins",
    host_button: "Héberger",
    join_button: "Se connecter",
    join_title: "Rejoindre avec un code",
    code_placeholder: "Code reçu de l'hôte",
    machine_name: "Nom de ce PC, montré aux hôtes",
    role_host: "Hôte",
    role_guest: "Invité",
    starting: "Préparation du code...",
    ready: "Prêt",
    connecting: "Connexion...",
    connected: "Connecté",
    reconnecting: "Nouvel essai...",
    disconnected: "Déconnecté",
    kicked: "Retiré par l'hôte",
    banned: "Banni par l'hôte",
    failed: "Échec",
    code: "Code",
    copy: "Copier",
    share_hint: "Ne publie pas ce code.",
    change_code: "Modifier",
    apply: "Valider",
    renew: "Nouveau code",
    renew_hint: "Les amis connectés le restent et reçoivent le nouveau code.",
    reconnect: "Reconnecter",
    stop: "Arrêter",
    address: "Adresse à utiliser :",
    machines: "Machines",
    count_hint: "Machines connectées / machines vues depuis le début de l'hébergement",
    no_machine: "Aucune machine ne s'est encore connectée.",
    machine: "Machine",
    status: "Statut",
    path: "Chemin",
    latency: "Latence",
    since: "Depuis",
    traffic: "Envoyé / reçu",
    open: "Ouvertes",
    direct: "Direct",
    relay: "Relais",
    kick: "KICK",
    ban: "BAN",
    unban: "Lever le ban",
    banned_list: "Machines bannies",
    ban_question: "Bannir cette machine ?",
    ban_renew: "Changer aussi le code (recommandé)",
    host_banned: "banni",
    autostart: "Héberger à l'ouverture de l'application",
    autostart_mark: "démarrage auto",
    open_window: "Ouvrir",
    quit: "Quitter",
    quit_question: "Quitter coupera les tunnels actifs. Quitter ?",
    connected_machines: "Machines connectées",
    to_tray: "Réduire dans la zone de notification",
    log: "Journal",
    already_running: "Tunnel-Connect est déjà ouvert sur ce PC",
    options: "Options",
    notify: "Me prévenir quand une machine se connecte",
    start_with_system: "Démarrer avec Windows, dans la zone de notification",
    check_updates: "Chercher une nouvelle version sur GitHub à l'ouverture",
    machine_arrived: "Machine connectée",
    update_available: "Nouvelle version disponible",
    download: "Télécharger",
    cli_commands: "Commandes : machines, kick <machine>, ban <machine> [new-code], unban <machine>, new-code [profil], stop",
    cli_unknown_machine: "Machine inconnue",
    cli_ambiguous: "Plusieurs machines correspondent : utilise l'identifiant",
    cli_usage: "\
Utilisation :
  tunnel-connect-cli list                    lister les profils
  tunnel-connect-cli host <profil>...        héberger un ou plusieurs profils
  tunnel-connect-cli join <code>...          rejoindre un ou plusieurs amis
  tunnel-connect-cli uninstall               effacer réglages, clés et profils
  tunnel-connect-cli relay [<url>|default]   voir ou choisir le serveur relais
  tunnel-connect-cli log [<profil>]          afficher la fin du journal
Pour une console qui héberge ou a rejoint, depuis un autre terminal :
  tunnel-connect-cli status                  tunnels, codes et machines
  tunnel-connect-cli new-code [<profil>]     changer le code d'un profil hébergé
  tunnel-connect-cli kick|ban|unban <machine>
  tunnel-connect-cli stop                    arrêter tous les tunnels
Options :
  -b, --background                           avec host ou join, rendre le terminal
  --keep-profiles                            avec uninstall, garder les profils
  --lang <en|fr>                             choisir et retenir la langue
  -V, --version                              afficher la version",
    cli_stop: "Ctrl+C pour arrêter.",
    cli_error: "Erreur :",
    uninstall: "Désinstaller",
    uninstall_question: "Désinstaller Tunnel-Connect ?",
    uninstall_detail: "Les réglages, les clés, les bans et les journaux sont effacés définitivement : les codes partagés ne fonctionneront plus.",
    keep_profiles: "Garder mes profils",
    uninstalled: "Désinstallation terminée. Pour finir, supprime le programme :",
    uninstall_left: "Des fichiers restent dans :",
    cli_confirm: "Tape « oui » pour continuer :",
    cli_yes: "oui",
    cli_cancelled: "Annulé : rien n'a été effacé.",
    cli_not_running: "Aucune console ne tourne.",
    cli_window_running: "Une autre copie tourne (fenêtre ou console) : elle ne peut pas recevoir cette commande.",
    cli_no_tunnel: "Aucun profil hébergé de ce nom.",
    cli_stopped: "Arrêté.",
    cli_new_code: "Nouveau code demandé.",
    cli_which_profile: "Plusieurs profils sont hébergés : précise le nom.",
    cli_background: "En arrière-plan. Pour arrêter : tunnel-connect-cli stop",
    cli_start_failed: "La console en arrière-plan n'a pas pu démarrer. Voir : tunnel-connect-cli log",
    relay_server: "Serveur relais",
    relay_hint: "Vide : relais publics d'iroh. Sert aux prochains tunnels ; redémarre pour ceux rejoints.",
    relay_public: "relais publics d'iroh",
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
            "Un port du profil est déjà utilisé sur ce PC (os error 10048)"
        );
    }
}
