//! Profils de connexion (YAML) et secrets rangés à côté.

use std::{
    fmt, fs, io,
    path::PathBuf,
    str::FromStr,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use anyhow::{Context, Result, anyhow, bail, ensure};
use iroh::SecretKey;
use serde::{Deserialize, Deserializer, Serialize, Serializer, de::Error as _};

use crate::config;

/// Nombre maximal de ports par profil.
pub const MAX_PORTS: usize = 64;

/// Durée pendant laquelle un ancien code redirige encore les amis connus.
const OLD_KEY_LIFETIME: Duration = Duration::from_secs(30 * 24 * 3600);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Protocol {
    Tcp,
    Udp,
}

/// Un port et son protocole, écrit `4000/tcp` : il n'y a pas de valeur par défaut.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PortSpec {
    pub port: u16,
    pub protocol: Protocol,
}

impl FromStr for PortSpec {
    type Err = anyhow::Error;

    fn from_str(text: &str) -> Result<Self> {
        let error = || anyhow!("invalid port \"{text}\": write port/tcp or port/udp");
        let (port, protocol) = text.trim().split_once('/').with_context(error)?;
        let protocol = match protocol.to_ascii_lowercase().as_str() {
            "tcp" => Protocol::Tcp,
            "udp" => Protocol::Udp,
            _ => return Err(error()),
        };
        let port = port.parse().ok().filter(|port| *port != 0);
        Ok(Self {
            port: port.with_context(error)?,
            protocol,
        })
    }
}

impl fmt::Display for PortSpec {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let protocol = match self.protocol {
            Protocol::Tcp => "tcp",
            Protocol::Udp => "udp",
        };
        write!(formatter, "{}/{protocol}", self.port)
    }
}

impl Serialize for PortSpec {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for PortSpec {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        // `- 4000` est un nombre en YAML : le message doit rester le même.
        let text = match serde_yaml_ng::Value::deserialize(deserializer)? {
            serde_yaml_ng::Value::String(text) => text,
            serde_yaml_ng::Value::Number(number) => number.to_string(),
            _ => return Err(D::Error::custom("write each port as port/tcp or port/udp")),
        };
        text.parse().map_err(D::Error::custom)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    pub name: String,
    pub ports: Vec<PortSpec>,
    /// Code de l'hôte, pour un profil que l'on rejoint.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    /// Héberger ce profil dès l'ouverture de l'application.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub autostart: bool,
}

impl Profile {
    pub fn validate(&self) -> Result<()> {
        ensure!(!self.name.trim().is_empty(), "the profile has no name");
        ensure!(!self.ports.is_empty(), "the profile has no port");
        ensure!(self.ports.len() <= MAX_PORTS, "too many ports");
        for (index, port) in self.ports.iter().enumerate() {
            ensure!(port.port != 0, "port 0 cannot be used");
            if self.ports[..index].contains(port) {
                bail!("port {port} is listed twice");
            }
        }
        Ok(())
    }

    pub fn parse(yaml: &str) -> Result<Self> {
        let profile: Self = serde_yaml_ng::from_str(yaml)?;
        profile.validate()?;
        Ok(profile)
    }
}

/// Ancienne clé, gardée pour rediriger les amis vers le nouveau code.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OldKey {
    pub secret: String,
    /// Secondes depuis 1970.
    pub expires: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Banned {
    pub id: String,
    pub name: String,
}

/// Ce que l'hôte retient d'un profil. Contient des clés privées.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HostState {
    /// Identifie le profil même quand son code change.
    pub profile_id: String,
    pub secret: String,
    #[serde(default)]
    pub previous: Vec<OldKey>,
    #[serde(default)]
    pub banned: Vec<Banned>,
    /// Identifiants des amis déjà acceptés.
    #[serde(default)]
    pub known: Vec<String>,
}

impl HostState {
    fn new() -> Self {
        let random = SecretKey::generate().public().to_string();
        Self {
            profile_id: random,
            secret: encode(&SecretKey::generate()),
            previous: Vec::new(),
            banned: Vec::new(),
            known: Vec::new(),
        }
    }

    pub fn key(&self) -> Result<SecretKey> {
        decode(&self.secret)
    }

    /// Change le code ; l'ancien ne sert plus qu'à rediriger.
    pub fn rotate(&mut self) {
        let secret = std::mem::replace(&mut self.secret, encode(&SecretKey::generate()));
        let expires = now() + OLD_KEY_LIFETIME.as_secs();
        self.previous.push(OldKey { secret, expires });
    }

    pub fn old_keys(&self) -> Vec<SecretKey> {
        self.previous
            .iter()
            .filter_map(|old| decode(&old.secret).ok())
            .collect()
    }
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}

fn encode(key: &SecretKey) -> String {
    key.to_bytes()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn decode(text: &str) -> Result<SecretKey> {
    let text = text.trim();
    ensure!(text.len() == 64 && text.is_ascii(), "damaged key");
    let mut bytes = [0u8; 32];
    for (index, byte) in bytes.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&text[index * 2..index * 2 + 2], 16).context("damaged key")?;
    }
    Ok(SecretKey::from_bytes(&bytes))
}

/// Les options de l'application.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Prévenir quand une machine se connecte.
    pub notify: bool,
    /// Chercher une nouvelle version à l'ouverture.
    pub check_updates: bool,
    /// Adresse de votre serveur relais ; sans elle, les relais publics d'iroh.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub relay: Option<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            notify: true,
            check_updates: true,
            relay: None,
        }
    }
}

/// Les fichiers d'une installation.
#[derive(Debug, Clone)]
pub struct Store {
    root: PathBuf,
}

impl Store {
    pub fn new(root: PathBuf) -> Self {
        Self { root }
    }

    pub fn open() -> Result<Self> {
        config::dir().map(Self::new).context("no settings folder")
    }

    pub fn root(&self) -> &std::path::Path {
        &self.root
    }

    /// Ajoute une ligne au journal. Un journal impossible à écrire ne doit
    /// rien interrompre.
    pub fn log(&self, message: &str) {
        crate::journal::append(&self.root, message).ok();
    }

    /// Un fichier absent ou illisible vaut les réglages par défaut.
    pub fn settings(&self) -> Settings {
        fs::read_to_string(self.root.join("settings.yaml"))
            .ok()
            .and_then(|text| serde_yaml_ng::from_str(&text).ok())
            .unwrap_or_default()
    }

    pub fn save_settings(&self, settings: Settings) -> Result<()> {
        let yaml = serde_yaml_ng::to_string(&settings)?;
        config::write(&self.root.join("settings.yaml"), yaml.as_bytes())?;
        Ok(())
    }

    /// Choisit le serveur relais ; vide pour revenir aux relais publics.
    pub fn set_relay(&self, url: &str) -> Result<()> {
        let url = url.trim();
        let mut settings = self.settings();
        settings.relay = match url {
            "" => None,
            url => Some(crate::tunnel::parse_relay(url)?.to_string()),
        };
        self.save_settings(settings)
    }

    pub fn profiles_dir(&self) -> PathBuf {
        self.root.join("profiles")
    }

    fn profile_path(&self, id: &str) -> PathBuf {
        self.profiles_dir().join(format!("{id}.yaml"))
    }

    fn host_path(&self, id: &str) -> PathBuf {
        self.root.join("hosts").join(format!("{id}.yaml"))
    }

    /// Tous les profils, triés par nom de fichier. Un fichier illisible garde
    /// son erreur pour qu'elle soit montrée.
    pub fn profiles(&self) -> Vec<(String, Result<Profile>)> {
        let Ok(entries) = fs::read_dir(self.profiles_dir()) else {
            return Vec::new();
        };
        let mut ids: Vec<String> = entries
            .filter_map(|entry| {
                let path = entry.ok()?.path();
                if path.extension()? != "yaml" {
                    return None;
                }
                Some(path.file_stem()?.to_str()?.to_owned())
            })
            .collect();
        ids.sort();
        ids.into_iter()
            .map(|id| {
                let profile = self.load(&id);
                (id, profile)
            })
            .collect()
    }

    /// L'identifiant d'un profil désigné par son nom ou par son fichier. Un
    /// profil client peut porter le même nom : le profil hôte passe devant.
    pub fn find(&self, name: &str) -> Option<String> {
        let profiles = self.profiles();
        let wanted = |(id, profile): &&(String, Result<Profile>)| {
            id == name || profile.as_ref().is_ok_and(|p| p.name == name)
        };
        let hostable = |(_, profile): &&(String, Result<Profile>)| {
            profile.as_ref().is_ok_and(|p| p.code.is_none())
        };
        profiles
            .iter()
            .filter(wanted)
            .find(hostable)
            .or_else(|| profiles.iter().find(wanted))
            .map(|(id, _)| id.clone())
    }

    pub fn load(&self, id: &str) -> Result<Profile> {
        let path = self.profile_path(id);
        let text = fs::read_to_string(&path).with_context(|| path.display().to_string())?;
        Profile::parse(&text).with_context(|| path.display().to_string())
    }

    pub fn save(&self, id: &str, profile: &Profile) -> Result<()> {
        profile.validate()?;
        let yaml = serde_yaml_ng::to_string(profile)?;
        config::write(&self.profile_path(id), yaml.as_bytes())?;
        Ok(())
    }

    /// Enregistre un nouveau profil et rend son identifiant, tiré du nom.
    pub fn create(&self, profile: &Profile) -> Result<String> {
        let base = slug(&profile.name);
        let mut id = base.clone();
        let mut number = 2;
        // Un état d'hôte resté seul ne doit pas passer au nouveau profil.
        while self.profile_path(&id).exists() || self.host_path(&id).exists() {
            id = format!("{base}-{number}");
            number += 1;
        }
        self.save(&id, profile)?;
        Ok(id)
    }

    /// Supprime le profil et ses clés.
    pub fn delete(&self, id: &str) -> io::Result<()> {
        match fs::remove_file(self.host_path(id)) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
            _ => {}
        }
        fs::remove_file(self.profile_path(id))
    }

    /// Clés et bannis du profil, créés au premier hébergement.
    pub fn host_state(&self, id: &str) -> Result<HostState> {
        let path = self.host_path(id);
        let mut state = match fs::read_to_string(&path) {
            // Un fichier abîmé n'est pas remplacé : il perdrait le code et les bans.
            Ok(text) => {
                serde_yaml_ng::from_str(&text).with_context(|| path.display().to_string())?
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => HostState::new(),
            Err(error) => return Err(error).with_context(|| path.display().to_string()),
        };
        state.previous.retain(|old| old.expires > now());
        self.save_host_state(id, &state)?;
        Ok(state)
    }

    pub fn save_host_state(&self, id: &str, state: &HostState) -> Result<()> {
        let yaml = serde_yaml_ng::to_string(state)?;
        config::write(&self.host_path(id), yaml.as_bytes())?;
        Ok(())
    }

    /// Identité permanente de cette installation quand elle rejoint un hôte.
    pub fn identity(&self) -> Result<SecretKey> {
        let path = self.root.join("identity.key");
        match fs::read_to_string(&path) {
            Ok(text) => decode(&text).with_context(|| path.display().to_string()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                let key = SecretKey::generate();
                config::write(&path, encode(&key).as_bytes())?;
                Ok(key)
            }
            Err(error) => Err(error).with_context(|| path.display().to_string()),
        }
    }

    /// Nom de ce PC, tel qu'il est montré aux hôtes.
    pub fn machine_name(&self) -> String {
        fs::read_to_string(self.root.join("machine-name"))
            .ok()
            .map(|name| clean_name(&name))
            .filter(|name| !name.is_empty())
            .unwrap_or_else(system_name)
    }

    pub fn set_machine_name(&self, name: &str) -> io::Result<()> {
        config::write(&self.root.join("machine-name"), clean_name(name).as_bytes())
    }
}

fn system_name() -> String {
    let name = std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .or_else(|_| fs::read_to_string("/etc/hostname"))
        .unwrap_or_default();
    let name = clean_name(&name);
    if name.is_empty() {
        "PC".to_owned()
    } else {
        name
    }
}

/// Rend affichable un nom reçu d'ailleurs.
pub fn clean_name(name: &str) -> String {
    name.chars()
        .filter(|c| !c.is_control())
        .take(64)
        .collect::<String>()
        .trim()
        .to_owned()
}

/// Nom de fichier sûr tiré d'un nom de profil.
fn slug(name: &str) -> String {
    let slug: String = name
        .to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '-' })
        .take(40)
        .collect();
    let slug = slug
        .split('-')
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    // Le préfixe évite aussi les noms réservés de Windows, comme `con`.
    format!("p-{slug}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store(name: &str) -> Store {
        let folder = std::env::temp_dir().join(format!("tc-{name}-{}", std::process::id()));
        fs::remove_dir_all(&folder).ok();
        Store::new(folder)
    }

    #[test]
    fn reads_ports_with_their_protocol() {
        let profile =
            Profile::parse("name: My server\nports:\n  - 4000/tcp\n  - 6112/udp\n").unwrap();

        assert_eq!(profile.ports[0], "4000/tcp".parse().unwrap());
        assert_eq!(profile.ports[1].protocol, Protocol::Udp);
    }

    #[test]
    fn refuses_a_port_without_protocol_and_duplicates() {
        for ports in [
            "[4000]",
            "[\"4000\"]",
            "[0/tcp]",
            "[70000/tcp]",
            "[1/tcp, 1/tcp]",
            "[]",
        ] {
            assert!(
                Profile::parse(&format!("name: x\nports: {ports}")).is_err(),
                "{ports}"
            );
        }
        let error = Profile::parse("name: x\nports: [4000]").unwrap_err();
        assert!(error.to_string().contains("port/tcp"), "{error}");
    }

    #[test]
    fn creates_loads_and_deletes_profiles() {
        let store = store("profiles");
        let profile = Profile {
            name: "My server".to_owned(),
            ports: vec!["4000/tcp".parse().unwrap()],
            code: None,
            autostart: true,
        };

        let first = store.create(&profile).unwrap();
        let second = store.create(&profile).unwrap();
        assert_eq!(
            (first.as_str(), second.as_str()),
            ("p-my-server", "p-my-server-2")
        );
        assert_eq!(store.load(&first).unwrap(), profile);
        store.delete(&second).unwrap();
        assert_eq!(store.profiles().len(), 1);
    }

    #[test]
    fn keeps_the_code_until_rotated() {
        let store = store("keys");
        let mut state = store.host_state("p-x").unwrap();
        let first = state.key().unwrap().public();
        assert_eq!(
            store.host_state("p-x").unwrap().key().unwrap().public(),
            first
        );

        state.rotate();
        store.save_host_state("p-x", &state).unwrap();
        let state = store.host_state("p-x").unwrap();
        assert_ne!(state.key().unwrap().public(), first);
        assert_eq!(state.old_keys()[0].public(), first);
        assert_eq!(
            store.identity().unwrap().public(),
            store.identity().unwrap().public()
        );
    }
}
