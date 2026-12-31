//! Un tunnel hébergé : un profil, son code et ses machines.

use std::{
    collections::HashMap,
    future::IntoFuture,
    net::{Ipv4Addr, SocketAddr},
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};

use anyhow::{Context, Result, bail};
use iroh::{
    Endpoint,
    endpoint::{Connection, RecvStream, SendStream},
};
use tokio::{
    net::{TcpStream, UdpSocket},
    sync::mpsc,
    time::{MissedTickBehavior, interval, timeout},
};

use crate::{
    i18n::{Failure, Problem},
    profile::{Banned, HostState, PortSpec, Profile, Protocol, Store, clean_name},
    protocol::{self, BANNED, KICKED, Message, STOPPED},
    relay::{self, Open},
    tunnel::{Board, Command, Network, Peer, PeerStatus, Status, Traffic},
};

/// Échanges UDP simultanés au plus par machine.
const MAX_FLOWS: usize = 256;
const FLOW_IDLE: Duration = Duration::from_secs(60);
const RETRY_DELAY: Duration = Duration::from_secs(15);

/// Une machine qui vient de se présenter.
struct Arrival {
    connection: Connection,
    send: SendStream,
    recv: RecvStream,
    name: String,
    /// Code présenté par l'invité.
    code: String,
}

enum Event {
    Arrived(Box<Arrival>),
    Left(usize),
    Warning(Failure),
}

struct Link {
    connection: Connection,
    peer: String,
    control: mpsc::UnboundedSender<Message>,
    open: Arc<AtomicUsize>,
}

struct Host {
    store: Store,
    network: Network,
    id: String,
    profile: Profile,
    state: HostState,
    board: Board,
    events: mpsc::UnboundedSender<Event>,
    endpoints: Vec<Endpoint>,
    links: HashMap<usize, Link>,
    peers: Vec<Peer>,
}

pub async fn run(
    store: Store,
    network: Network,
    id: String,
    board: Board,
    mut commands: mpsc::UnboundedReceiver<Command>,
) {
    // Sans réseau, par exemple à l'ouverture de la session Windows, on réessaie.
    let (mut host, mut received) = loop {
        let (events, received) = mpsc::unbounded_channel();
        let start = Host::start(
            store.clone(),
            network.clone(),
            id.clone(),
            board.clone(),
            events,
        );
        let started = tokio::select! {
            started = start => started,
            () = stop_requested(&mut commands) => return,
        };
        let error = match started {
            Ok(host) => break (host, received),
            Err(error) => error,
        };
        board.update(|s| {
            s.status = Status::Failed;
            s.notice = Some(Failure::from(&error));
        });
        if error.downcast_ref::<Problem>() != Some(&Problem::NoRelay) {
            stop_requested(&mut commands).await;
            return;
        }
        tokio::select! {
            () = tokio::time::sleep(RETRY_DELAY) => {}
            () = stop_requested(&mut commands) => return,
        }
        board.update(|s| s.status = Status::Starting);
    };

    let mut ticker = interval(Duration::from_secs(1));
    ticker.set_missed_tick_behavior(MissedTickBehavior::Delay);
    loop {
        tokio::select! {
            command = commands.recv() => match command {
                None | Some(Command::Stop) => break,
                Some(command) => {
                    if let Err(error) = host.command(command).await {
                        host.warn(Failure::from(&error));
                    }
                }
            },
            Some(event) = received.recv() => host.event(event),
            _ = ticker.tick() => {}
        }
        host.publish();
    }

    for link in host.links.values() {
        link.connection.close(STOPPED, b"stopped");
    }
    for endpoint in &host.endpoints {
        endpoint.close().await;
    }
}

async fn stop_requested(commands: &mut mpsc::UnboundedReceiver<Command>) {
    while !matches!(commands.recv().await, None | Some(Command::Stop)) {}
}

impl Host {
    async fn start(
        store: Store,
        network: Network,
        id: String,
        board: Board,
        events: mpsc::UnboundedSender<Event>,
    ) -> Result<Self> {
        let profile = store.load(&id)?;
        board.update(|s| {
            s.title = profile.name.clone();
            s.ports = profile.ports.clone();
        });
        let state = store.host_state(&id)?;
        let mut host = Self {
            store,
            network,
            id,
            profile,
            state,
            board,
            events,
            endpoints: Vec::new(),
            links: HashMap::new(),
            peers: Vec::new(),
        };
        let endpoint = host.listen(host.state.key()?).await?;
        host.network.online(&endpoint).await?;
        for key in host.state.old_keys() {
            host.listen(key).await?;
        }
        // Le code doit être publié avant d'annoncer que l'hôte est prêt.
        host.publish();
        host.board.update(|s| s.status = Status::Ready);
        Ok(host)
    }

    async fn listen(&mut self, key: iroh::SecretKey) -> Result<Endpoint> {
        let endpoint = self.network.bind(key, true).await?;
        self.endpoints.push(endpoint.clone());
        tokio::spawn(accept(endpoint.clone(), self.events.clone()));
        Ok(endpoint)
    }

    fn code(&self) -> Result<String> {
        Ok(self.state.key()?.public().to_string())
    }

    fn save(&self) -> Result<()> {
        self.store.save_host_state(&self.id, &self.state)
    }

    fn log(&self, message: &str) {
        self.store
            .log(&format!("[{}] {message}", self.profile.name));
    }

    fn warn(&self, failure: Failure) {
        self.board.update(|s| s.notice = Some(failure));
    }

    fn event(&mut self, event: Event) {
        match event {
            Event::Arrived(arrival) => {
                if let Err(error) = self.arrived(*arrival) {
                    self.warn(Failure::from(&error));
                }
            }
            Event::Left(stable_id) => {
                let Some(link) = self.links.remove(&stable_id) else {
                    return;
                };
                if self.links.values().any(|other| other.peer == link.peer) {
                    return;
                }
                if let Some(peer) = self.peers.iter_mut().find(|p| p.id == link.peer)
                    && peer.status == PeerStatus::Connected
                {
                    peer.status = PeerStatus::Disconnected;
                    peer.since = Instant::now();
                }
            }
            Event::Warning(failure) => self.warn(failure),
        }
    }

    fn arrived(&mut self, arrival: Arrival) -> Result<()> {
        let Arrival {
            connection,
            mut send,
            recv,
            name,
            code: used,
        } = arrival;
        let id = connection.remote_id().to_string();
        if self.state.banned.iter().any(|banned| banned.id == id) {
            connection.close(BANNED, b"banned");
            self.log("banned machine refused");
            return Ok(());
        }
        if used != self.code()? {
            // Seuls les amis déjà connus apprennent le nouveau code.
            if !self.state.known.contains(&id) {
                connection.close(STOPPED, b"unknown code");
                self.log("unknown machine refused: it used an old code");
                return Ok(());
            }
            let code = self.code()?;
            tokio::spawn(async move {
                if protocol::send(&mut send, &Message::Moved { code })
                    .await
                    .is_ok()
                {
                    // L'invité ferme après lecture.
                    timeout(Duration::from_secs(5), connection.closed())
                        .await
                        .ok();
                }
                connection.close(STOPPED, b"moved");
            });
            return Ok(());
        }

        // Une machine est entrée : un ancien avertissement n'a plus d'intérêt.
        self.board.update(|s| s.notice = None);
        if !self.state.known.contains(&id) {
            self.state.known.push(id.clone());
            self.save()?;
        }
        let name = clean_name(&name);
        match self.peers.iter_mut().find(|peer| peer.id == id) {
            Some(peer) => {
                if peer.status != PeerStatus::Connected {
                    peer.since = Instant::now();
                }
                peer.status = PeerStatus::Connected;
                peer.name = name;
            }
            None => self.peers.push(Peer {
                id: id.clone(),
                name,
                status: PeerStatus::Connected,
                since: Instant::now(),
                traffic: Traffic::default(),
            }),
        }

        let (control, messages) = mpsc::unbounded_channel();
        control
            .send(Message::Welcome {
                profile_id: self.state.profile_id.clone(),
                name: self.profile.name.clone(),
                ports: self.profile.ports.clone(),
            })
            .ok();
        let open = Arc::new(AtomicUsize::new(0));
        let stable_id = connection.stable_id();
        self.links.insert(
            stable_id,
            Link {
                connection: connection.clone(),
                peer: id,
                control,
                open: open.clone(),
            },
        );
        tokio::spawn(serve(
            connection,
            (send, recv),
            messages,
            Arc::new(self.profile.ports.clone()),
            open,
            self.events.clone(),
        ));
        Ok(())
    }

    async fn command(&mut self, command: Command) -> Result<()> {
        match command {
            Command::Kick(id) => self.cut(&id, PeerStatus::Kicked),
            Command::Ban { id, renew } => {
                if !self.state.banned.iter().any(|banned| banned.id == id) {
                    let name = self.peers.iter().find(|peer| peer.id == id);
                    let name = name.map_or_else(String::new, |peer| peer.name.clone());
                    self.state.banned.push(Banned {
                        id: id.clone(),
                        name,
                    });
                    self.save()?;
                }
                // Avant le nouveau code, qu'il ne doit pas recevoir.
                self.cut(&id, PeerStatus::Banned);
                if renew {
                    self.renew().await?;
                }
            }
            Command::Unban(id) => {
                self.state.banned.retain(|banned| banned.id != id);
                self.save()?;
                for peer in &mut self.peers {
                    if peer.id == id && peer.status == PeerStatus::Banned {
                        peer.status = PeerStatus::Disconnected;
                    }
                }
            }
            Command::Renew => self.renew().await?,
            _ => {}
        }
        Ok(())
    }

    fn cut(&mut self, id: &str, status: PeerStatus) {
        let (code, reason): (_, &[u8]) = match status {
            PeerStatus::Banned => (BANNED, b"banned"),
            _ => (KICKED, b"kicked"),
        };
        // Retirée tout de suite : elle ne doit plus recevoir de message.
        self.links.retain(|_, link| {
            if link.peer == id {
                link.connection.close(code, reason);
            }
            link.peer != id
        });
        if let Some(peer) = self.peers.iter_mut().find(|peer| peer.id == id) {
            peer.status = status;
            peer.since = Instant::now();
            peer.traffic.open = 0;
        }
    }

    /// Change le code sans couper les connexions en cours : elles restent sur
    /// l'ancien point d'accès et apprennent le nouveau code.
    async fn renew(&mut self) -> Result<()> {
        let mut next = self.state.clone();
        next.rotate();
        let endpoint = self.network.bind(next.key()?, true).await?;
        self.network.online(&endpoint).await?;
        self.store.save_host_state(&self.id, &next)?;
        self.state = next;

        // Les points d'accès précédents ne servent plus qu'à rediriger.
        tokio::spawn(accept(endpoint.clone(), self.events.clone()));
        self.endpoints.push(endpoint);

        let code = self.code()?;
        for link in self.links.values() {
            link.control
                .send(Message::NewCode { code: code.clone() })
                .ok();
        }
        Ok(())
    }

    fn publish(&mut self) {
        for peer in &mut self.peers {
            if peer.status != PeerStatus::Connected {
                peer.traffic.open = 0;
                continue;
            }
            let mut traffic = Traffic::default();
            for link in self.links.values().filter(|link| link.peer == peer.id) {
                traffic.add(&link.connection, link.open.load(Ordering::Relaxed));
            }
            peer.traffic = traffic;
        }
        let code = self.code().ok();
        self.board.update(|s| {
            s.code = code;
            s.peers = self.peers.clone();
            s.banned = self.state.banned.clone();
        });
    }
}

/// Reçoit les connexions d'un point d'accès jusqu'à sa fermeture.
async fn accept(endpoint: Endpoint, events: mpsc::UnboundedSender<Event>) {
    let code = endpoint.id().to_string();
    while let Some(incoming) = endpoint.accept().await {
        let (events, code) = (events.clone(), code.clone());
        tokio::spawn(async move {
            // Une négociation qui échoue avant d'identifier l'appelant vient
            // d'un paquet abîmé ou égaré : il n'y a rien à signaler.
            let Ok(Ok(connection)) = timeout(Duration::from_secs(10), incoming.into_future()).await
            else {
                return;
            };
            let presented = timeout(Duration::from_secs(10), async {
                let (send, mut recv) = connection.accept_bi().await?;
                let Message::Hello { name } = protocol::receive(&mut recv).await? else {
                    bail!("unexpected message");
                };
                Ok(Arrival {
                    connection,
                    send,
                    recv,
                    name,
                    code,
                })
            })
            .await;
            let event = match presented {
                Ok(Ok(arrival)) => Event::Arrived(Box::new(arrival)),
                Ok(Err(error)) => Event::Warning(Failure {
                    problem: Some(Problem::IncomingRefused),
                    detail: error.to_string(),
                }),
                Err(_) => Event::Warning(Problem::IncomingRefused.into()),
            };
            events.send(event).ok();
        });
    }
}

/// Sert une machine acceptée jusqu'à la fermeture de sa connexion.
async fn serve(
    connection: Connection,
    (mut send, _recv): (SendStream, RecvStream),
    mut messages: mpsc::UnboundedReceiver<Message>,
    ports: Arc<Vec<PortSpec>>,
    open: Arc<AtomicUsize>,
    events: mpsc::UnboundedSender<Event>,
) {
    tokio::spawn(async move {
        while let Some(message) = messages.recv().await {
            if protocol::send(&mut send, &message).await.is_err() {
                break;
            }
        }
    });
    tokio::spawn(serve_udp(connection.clone(), ports.clone(), open.clone()));

    while let Ok((send, recv)) = connection.accept_bi().await {
        let (ports, open, events) = (ports.clone(), open.clone(), events.clone());
        tokio::spawn(async move {
            let _open = Open::new(&open);
            if let Err(error) = forward(send, recv, &ports).await {
                let mut failure = Failure::from(&error);
                failure.problem.get_or_insert(Problem::StreamInterrupted);
                events.send(Event::Warning(failure)).ok();
            }
        });
    }
    events.send(Event::Left(connection.stable_id())).ok();
}

async fn forward(send: SendStream, mut recv: RecvStream, ports: &[PortSpec]) -> Result<()> {
    let port = relay::requested_port(&mut recv).await?;
    let wanted = PortSpec {
        port,
        protocol: Protocol::Tcp,
    };
    // L'hôte n'ouvre que les ports de son profil.
    if !ports.contains(&wanted) {
        bail!("port {wanted} is not in the profile");
    }
    let target = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let local = TcpStream::connect(target)
        .await
        .with_context(|| wanted.to_string())
        .context(Problem::NothingListening)?;
    relay::pipe(local, send, recv).await
}

/// Un échange UDP : une prise locale par couple port et numéro.
struct Flow {
    socket: Arc<UdpSocket>,
    reader: tokio::task::JoinHandle<()>,
    last: Instant,
    _open: Open,
}

impl Drop for Flow {
    fn drop(&mut self) {
        self.reader.abort();
    }
}

async fn serve_udp(connection: Connection, ports: Arc<Vec<PortSpec>>, open: Arc<AtomicUsize>) {
    let mut packets = relay::packets(connection.clone());
    let mut flows: HashMap<(u16, u32), Flow> = HashMap::new();
    // Les réponses du serveur signalent leur activité.
    let (active, mut activity) = mpsc::channel::<(u16, u32)>(64);
    let mut ticker = interval(Duration::from_secs(5));
    loop {
        tokio::select! {
            packet = packets.recv() => {
                let Some(packet) = packet else { break };
                let key = (packet.port, packet.flow);
                let wanted = PortSpec { port: packet.port, protocol: Protocol::Udp };
                if !ports.contains(&wanted) {
                    continue;
                }
                if !flows.contains_key(&key) {
                    if flows.len() >= MAX_FLOWS {
                        continue;
                    }
                    let Ok(flow) = open_flow(&connection, key, &open, active.clone()).await else {
                        continue;
                    };
                    flows.insert(key, flow);
                }
                if let Some(flow) = flows.get_mut(&key) {
                    flow.last = Instant::now();
                    // UDP : un paquet perdu l'est, comme sur un réseau.
                    flow.socket.send(&packet.data).await.ok();
                }
            }
            Some(key) = activity.recv() => {
                if let Some(flow) = flows.get_mut(&key) {
                    flow.last = Instant::now();
                }
            }
            _ = ticker.tick() => flows.retain(|_, flow| flow.last.elapsed() < FLOW_IDLE),
        }
    }
}

async fn open_flow(
    connection: &Connection,
    (port, number): (u16, u32),
    open: &Arc<AtomicUsize>,
    active: mpsc::Sender<(u16, u32)>,
) -> Result<Flow> {
    let socket = Arc::new(UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).await?);
    socket.connect((Ipv4Addr::LOCALHOST, port)).await?;
    let (connection, replies) = (connection.clone(), socket.clone());
    let reader = tokio::spawn(async move {
        let mut buffer = vec![0u8; 65_535];
        loop {
            match replies.recv(&mut buffer).await {
                Ok(length) => {
                    active.try_send((port, number)).ok();
                    let data = &buffer[..length];
                    if relay::send_packet(&connection, port, number, data)
                        .await
                        .is_err()
                        && connection.close_reason().is_some()
                    {
                        break;
                    }
                }
                // Windows signale ainsi que personne n'écoutait : on continue.
                Err(_) => tokio::time::sleep(Duration::from_millis(100)).await,
            }
        }
    });
    Ok(Flow {
        socket,
        reader,
        last: Instant::now(),
        _open: Open::new(open),
    })
}
