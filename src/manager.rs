//! L'ensemble des tunnels actifs.

use std::{sync::Arc, time::Duration};

use anyhow::{Result, bail};
use iroh::EndpointId;
use tokio::{runtime::Handle, sync::mpsc, task::JoinHandle, time::timeout};

use crate::{
    guest::{self, SharedEndpoint},
    host,
    profile::Store,
    tunnel::{Arrivals, Board, Command, Network, Role, Snapshot},
};

struct Tunnel {
    number: u64,
    /// Profil hébergé : il ne peut l'être qu'une fois.
    hosted: Option<String>,
    commands: mpsc::UnboundedSender<Command>,
    board: Board,
    task: JoinHandle<()>,
}

pub struct Manager {
    runtime: Handle,
    store: Store,
    network: Network,
    changed: Arc<dyn Fn() + Send + Sync>,
    endpoint: SharedEndpoint,
    arrived: Arrivals,
    tunnels: Vec<Tunnel>,
    next: u64,
}

impl Manager {
    /// `changed` est appelé à chaque changement d'état.
    pub fn new(
        runtime: Handle,
        store: Store,
        network: Network,
        changed: Arc<dyn Fn() + Send + Sync>,
    ) -> Self {
        Self {
            runtime,
            store,
            network,
            changed,
            endpoint: SharedEndpoint::default(),
            arrived: Arc::new(|_, _| {}),
            tunnels: Vec::new(),
            next: 0,
        }
    }

    /// `arrived` est appelé quand une machine se connecte à un tunnel hébergé
    /// lancé ensuite.
    pub fn on_arrival(&mut self, arrived: Arrivals) {
        self.arrived = arrived;
    }

    pub fn store(&self) -> &Store {
        &self.store
    }

    pub fn is_hosted(&self, profile: &str) -> bool {
        self.tunnels
            .iter()
            .any(|tunnel| tunnel.hosted.as_deref() == Some(profile))
    }

    pub fn host(&mut self, profile: &str) -> Result<u64> {
        if self.is_hosted(profile) {
            bail!("this profile is already hosted");
        }
        let loaded = self.store.load(profile)?;
        // Ses ports viennent d'un autre hôte : on le rejoint, on ne l'héberge pas.
        if loaded.code.is_some() {
            bail!("this profile joins a host: it cannot be hosted");
        }
        let name = loaded.name;
        let mut snapshot = Snapshot::new(Role::Host, name);
        snapshot.profile = Some(profile.to_owned());
        let board = Board::new(
            snapshot,
            self.changed.clone(),
            self.store.clone(),
            self.arrived.clone(),
        );
        let (commands, received) = mpsc::unbounded_channel();
        self.store.log(&format!("[{}] hosting", board.read().title));
        let task = self.runtime.spawn(host::run(
            self.store.clone(),
            self.network.configured(&self.store),
            profile.to_owned(),
            board.clone(),
            received,
        ));
        Ok(self.add(Some(profile.to_owned()), commands, board, task))
    }

    /// Héberge les profils marqués pour démarrer à l'ouverture. Un profil qui
    /// rejoint un hôte (avec un code) n'est pas concerné.
    pub fn autostart(&mut self) -> Vec<anyhow::Error> {
        self.store
            .profiles()
            .into_iter()
            .filter_map(|(id, profile)| {
                let profile = profile.ok()?;
                (profile.autostart && profile.code.is_none())
                    .then(|| self.host(&id).err())
                    .flatten()
            })
            .collect()
    }

    /// Rejoint un hôte ; `profile` est le profil enregistré qui sera tenu à jour.
    pub fn join(&mut self, code: EndpointId, profile: Option<String>) -> u64 {
        let name = profile
            .as_deref()
            .and_then(|id| self.store.load(id).ok())
            .map_or_else(|| code.to_string().chars().take(8).collect(), |p| p.name);
        let mut snapshot = Snapshot::new(Role::Guest, name);
        snapshot.code = Some(code.to_string());
        snapshot.profile = profile.clone();
        let board = Board::new(
            snapshot,
            self.changed.clone(),
            self.store.clone(),
            self.arrived.clone(),
        );
        let (commands, received) = mpsc::unbounded_channel();
        self.store.log(&format!("[{}] joining", board.read().title));
        let task = self.runtime.spawn(guest::run(
            self.store.clone(),
            self.network.configured(&self.store),
            self.endpoint.clone(),
            code,
            profile,
            board.clone(),
            received,
        ));
        self.add(None, commands, board, task)
    }

    fn add(
        &mut self,
        hosted: Option<String>,
        commands: mpsc::UnboundedSender<Command>,
        board: Board,
        task: JoinHandle<()>,
    ) -> u64 {
        self.next += 1;
        self.tunnels.push(Tunnel {
            number: self.next,
            hosted,
            commands,
            board,
            task,
        });
        self.next
    }

    pub fn command(&mut self, number: u64, command: Command) {
        let stop = matches!(command, Command::Stop);
        if let Some(tunnel) = self.tunnels.iter().find(|t| t.number == number) {
            tunnel.commands.send(command).ok();
        }
        if stop {
            if let Some(tunnel) = self.tunnels.iter().find(|t| t.number == number) {
                self.store
                    .log(&format!("[{}] stopped", tunnel.board.read().title));
            }
            // La tâche finit de prévenir l'autre côté en arrière-plan.
            self.tunnels.retain(|t| t.number != number);
        }
    }

    pub fn snapshots(&self) -> Vec<(u64, Snapshot)> {
        self.tunnels
            .iter()
            .map(|t| (t.number, t.board.read()))
            .collect()
    }

    /// Ferme proprement tous les tunnels pour que les autres soient prévenus.
    pub async fn shutdown(tunnels: Self) {
        for tunnel in &tunnels.tunnels {
            tunnel.commands.send(Command::Stop).ok();
        }
        timeout(Duration::from_secs(3), async {
            for tunnel in tunnels.tunnels {
                tunnel.task.await.ok();
            }
            if let Some(endpoint) = tunnels.endpoint.get() {
                endpoint.close().await;
            }
        })
        .await
        .ok();
    }
}
