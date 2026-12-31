//! Ce qui est commun aux tunnels : état affiché, commandes et réseau.

use std::{
    net::Ipv4Addr,
    sync::{Arc, Mutex, MutexGuard},
    time::{Duration, Instant},
};

use anyhow::{Context, Result};
use iroh::{
    Endpoint, EndpointId, RelayMode, RelayUrl, SecretKey, address_lookup::memory::MemoryLookup,
    endpoint::Connection, endpoint::presets,
};
use tokio::time::timeout;

use crate::{
    i18n::{Failure, Lang, Problem},
    profile::{Banned, PortSpec, Store},
    protocol::ALPN,
};

pub const NETWORK_TIMEOUT: Duration = Duration::from_secs(30);

/// Le réseau utilisé.
#[derive(Debug, Clone)]
pub enum Network {
    /// Les serveurs publics d'iroh.
    Public,
    /// Un relais choisi par l'utilisateur. La découverte des hôtes reste celle
    /// d'iroh.
    Relay(String),
    /// Sans Internet : les pairs se trouvent dans un annuaire en mémoire.
    Local(MemoryLookup),
}

impl Network {
    /// Remplace les relais publics par celui des réglages, s'il y en a un.
    pub(crate) fn configured(&self, store: &Store) -> Self {
        match (self, store.settings().relay) {
            (Self::Public, Some(url)) => Self::Relay(url),
            _ => self.clone(),
        }
    }

    /// Ouvre un point d'accès ; `listening` pour un hôte.
    pub async fn bind(&self, key: SecretKey, listening: bool) -> Result<Endpoint> {
        let alpns = if listening {
            vec![ALPN.to_vec()]
        } else {
            Vec::new()
        };
        match self {
            Self::Public => Ok(Endpoint::builder(presets::N0)
                .secret_key(key)
                .alpns(alpns)
                .bind()
                .await?),
            Self::Relay(url) => Ok(Endpoint::builder(presets::N0)
                .relay_mode(RelayMode::custom([parse_relay(url)?]))
                .secret_key(key)
                .alpns(alpns)
                .bind()
                .await?),
            Self::Local(lookup) => {
                let endpoint = Endpoint::builder(presets::Minimal)
                    .secret_key(key)
                    .alpns(alpns)
                    .relay_mode(RelayMode::Disabled)
                    .address_lookup(lookup.clone())
                    .bind()
                    .await?;
                if listening {
                    lookup.add_endpoint_info(endpoint.addr());
                }
                Ok(endpoint)
            }
        }
    }

    /// Attend qu'un hôte soit joignable.
    pub async fn online(&self, endpoint: &Endpoint) -> Result<()> {
        if !matches!(self, Self::Local(_)) {
            timeout(NETWORK_TIMEOUT, endpoint.online())
                .await
                .context(Problem::NoRelay)?;
        }
        Ok(())
    }
}

/// Une adresse de relais : `https://` (ou `http://` pour un essai).
pub(crate) fn parse_relay(url: &str) -> Result<RelayUrl> {
    let url = url.trim();
    let web = url.starts_with("https://") || url.starts_with("http://");
    web.then(|| url.parse::<RelayUrl>().ok())
        .flatten()
        .context(Problem::InvalidRelay)
}

pub fn parse_code(code: &str) -> Result<EndpointId> {
    code.trim().parse().ok().context(Problem::InvalidCode)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Host,
    Guest,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Starting,
    /// Hôte prêt à recevoir.
    Ready,
    Connecting,
    Connected,
    Reconnecting,
    /// Retiré par l'hôte.
    Kicked,
    /// Banni par l'hôte.
    Banned,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Path {
    Direct,
    Relay,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Traffic {
    pub path: Option<Path>,
    pub latency: Option<Duration>,
    pub sent: u64,
    pub received: u64,
    /// Connexions TCP et échanges UDP en cours.
    pub open: usize,
}

impl Traffic {
    /// Ajoute les mesures d'une connexion.
    pub fn add(&mut self, connection: &Connection, open: usize) {
        for path in connection.paths().iter() {
            if path.is_selected() {
                self.path = Some(if path.is_relay() {
                    Path::Relay
                } else {
                    Path::Direct
                });
                self.latency = Some(path.rtt());
            }
        }
        let stats = connection.stats();
        self.sent += stats.udp_tx.bytes;
        self.received += stats.udp_rx.bytes;
        self.open += open;
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PeerStatus {
    Connected,
    Disconnected,
    Kicked,
    Banned,
}

/// Une machine connectée à un hôte, ou qui l'a été.
#[derive(Debug, Clone)]
pub struct Peer {
    pub id: String,
    pub name: String,
    pub status: PeerStatus,
    /// Début de la connexion, ou moment de la déconnexion.
    pub since: Instant,
    pub traffic: Traffic,
}

#[derive(Debug, Clone)]
pub struct Snapshot {
    pub role: Role,
    pub title: String,
    pub status: Status,
    pub code: Option<String>,
    pub ports: Vec<PortSpec>,
    /// Profil enregistré auquel ce tunnel est lié.
    pub profile: Option<String>,
    pub notice: Option<Failure>,
    /// Hôte : les machines.
    pub peers: Vec<Peer>,
    pub banned: Vec<Banned>,
    /// Invité : adresse à saisir dans le jeu.
    pub address: Option<Ipv4Addr>,
    /// Invité : la liaison avec l'hôte.
    pub traffic: Traffic,
}

impl Snapshot {
    pub fn new(role: Role, title: String) -> Self {
        Self {
            role,
            title,
            status: Status::Starting,
            code: None,
            ports: Vec::new(),
            profile: None,
            notice: None,
            peers: Vec::new(),
            banned: Vec::new(),
            address: None,
            traffic: Traffic::default(),
        }
    }
}

#[derive(Debug, Clone)]
pub enum Command {
    Stop,
    /// Hôte : coupe une machine, qui peut revenir.
    Kick(String),
    /// Hôte : coupe une machine et la refuse, avec ou sans nouveau code.
    Ban {
        id: String,
        renew: bool,
    },
    Unban(String),
    /// Hôte : change le code.
    Renew,
    /// Invité : se connecte avec un autre code.
    ChangeCode(EndpointId),
    Reconnect,
}

/// Les machines qui viennent de se connecter.
fn arrivals(before: &Snapshot, after: &Snapshot) -> Vec<String> {
    let connected = |peer: &&Peer| peer.status == PeerStatus::Connected;
    after
        .peers
        .iter()
        .filter(connected)
        .filter(|peer| {
            !before
                .peers
                .iter()
                .filter(connected)
                .any(|old| old.id == peer.id)
        })
        .map(|peer| peer.name.clone())
        .collect()
}

/// Ce qui mérite une ligne de journal entre deux états.
fn changes(before: &Snapshot, after: &Snapshot) -> Vec<String> {
    let title = &after.title;
    let mut lines = Vec::new();
    if before.status != after.status {
        lines.push(format!("[{title}] status: {:?}", after.status));
    }
    if before.notice != after.notice
        && let Some(notice) = &after.notice
    {
        lines.push(format!("[{title}] {}", notice.text(Lang::En)));
    }
    if before.traffic.path != after.traffic.path
        && let Some(path) = after.traffic.path
    {
        lines.push(format!("[{title}] path: {path:?}"));
    }
    for peer in &after.peers {
        let known = before.peers.iter().find(|p| p.id == peer.id);
        if known.map(|p| p.status) != Some(peer.status) {
            let id: String = peer.id.chars().take(8).collect();
            lines.push(format!(
                "[{title}] machine {} ({id}): {:?}",
                peer.name, peer.status
            ));
        }
    }
    lines
}

/// L'état d'un tunnel, partagé avec l'interface.
#[derive(Clone)]
pub struct Board {
    snapshot: Arc<Mutex<Snapshot>>,
    changed: Arc<dyn Fn() + Send + Sync>,
    store: Store,
    arrived: Arrivals,
}

/// Appelé avec le nom du tunnel et celui de la machine qui s'y connecte.
pub type Arrivals = Arc<dyn Fn(&str, &str) + Send + Sync>;

impl Board {
    pub fn new(
        snapshot: Snapshot,
        changed: Arc<dyn Fn() + Send + Sync>,
        store: Store,
        arrived: Arrivals,
    ) -> Self {
        Self {
            snapshot: Arc::new(Mutex::new(snapshot)),
            changed,
            store,
            arrived,
        }
    }

    pub fn read(&self) -> Snapshot {
        self.lock().clone()
    }

    pub fn update(&self, change: impl FnOnce(&mut Snapshot)) {
        let (lines, title, arrivals) = {
            let mut snapshot = self.lock();
            let before = snapshot.clone();
            change(&mut snapshot);
            (
                changes(&before, &snapshot),
                snapshot.title.clone(),
                arrivals(&before, &snapshot),
            )
        };
        for line in lines {
            self.store.log(&line);
        }
        for machine in arrivals {
            (self.arrived)(&title, &machine);
        }
        (self.changed)();
    }

    fn lock(&self) -> MutexGuard<'_, Snapshot> {
        // Un fil qui a paniqué ne doit pas figer la fenêtre.
        self.snapshot
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}
