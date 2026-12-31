//! Un tunnel rejoint : ports locaux ouverts et liaison avec l'hôte.

use std::{
    collections::HashMap,
    io::ErrorKind,
    net::{Ipv4Addr, SocketAddr},
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicU32, AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};

use anyhow::{Context, Result, anyhow};
use iroh::{
    Endpoint, EndpointId,
    endpoint::{Connection, ConnectionError, RecvStream, SendStream},
};
use tokio::{
    net::{TcpListener, UdpSocket},
    sync::{OnceCell, mpsc, watch},
    task::JoinHandle,
    time::{MissedTickBehavior, interval, timeout},
};

use crate::{
    i18n::{Failure, Problem},
    profile::{PortSpec, Profile, Protocol, Store, clean_name},
    protocol::{self, ALPN, BANNED, KICKED, Message, REPLACED, STOPPED},
    relay::{self, Open},
    tunnel::{Board, Command, NETWORK_TIMEOUT, Network, Status, Traffic},
};

const FLOW_IDLE: Duration = Duration::from_secs(60);
const RETRY_DELAYS: [u64; 4] = [2, 5, 10, 15];
const MAX_FLOWS: usize = 256;

/// Le point d'accès commun à tous les tunnels rejoints : une seule identité.
pub type SharedEndpoint = Arc<OnceCell<Endpoint>>;

/// Une liaison établie avec un hôte.
#[derive(Clone)]
struct Link {
    connection: Connection,
    open: Arc<AtomicUsize>,
}

struct Welcome {
    link: Link,
    send: SendStream,
    recv: RecvStream,
    profile_id: String,
    name: String,
    ports: Vec<PortSpec>,
    /// Code réellement utilisé, après redirection.
    code: EndpointId,
}

enum Event {
    Attempt(u64, Box<Result<Welcome, Refusal>>),
    NewCode(usize, String),
    Closed(usize, ConnectionError),
    Warning(Failure),
}

enum Refusal {
    Banned,
    Kicked,
    Error(anyhow::Error),
}

struct Current {
    link: Link,
    profile_id: String,
    /// Gardé ouvert : le fermer fermerait le flux de contrôle.
    _control: SendStream,
}

struct UdpFlow {
    client: SocketAddr,
    link: Link,
    last: Instant,
    _open: Open,
}

#[derive(Default)]
struct Flows {
    by_number: HashMap<(u16, u32), UdpFlow>,
    by_client: HashMap<(u16, SocketAddr), u32>,
}

impl Flows {
    fn retain(&mut self, mut keep: impl FnMut(&UdpFlow) -> bool) {
        self.by_number.retain(|_, flow| keep(flow));
        let numbers = &self.by_number;
        self.by_client
            .retain(|(port, _), number| numbers.contains_key(&(*port, *number)));
    }
}

type SharedFlows = Arc<Mutex<Flows>>;

fn lock(flows: &SharedFlows) -> MutexGuard<'_, Flows> {
    flows
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Les ports ouverts sur ce PC.
struct Listeners {
    address: Ipv4Addr,
    ports: Vec<PortSpec>,
    tasks: Vec<JoinHandle<()>>,
    sockets: Arc<HashMap<u16, Arc<UdpSocket>>>,
}

impl Listeners {
    /// Ouvre tous les ports sur la première adresse de la boucle locale où ils
    /// sont tous libres : deux tunnels peuvent ainsi utiliser le même port.
    async fn open(
        ports: &[PortSpec],
        current: watch::Receiver<Option<Link>>,
        flows: SharedFlows,
        events: mpsc::UnboundedSender<Event>,
    ) -> Result<Self> {
        let mut busy = None;
        for last in 1..=16 {
            let address = Ipv4Addr::new(127, 0, 0, last);
            match bind_all(address, ports).await {
                Ok((tcp, udp)) => {
                    return Ok(Self::serve(
                        address, ports, tcp, udp, current, flows, events,
                    ));
                }
                Err((port, error)) if error.kind() == ErrorKind::AddrInUse => {
                    busy = Some((port, error));
                }
                Err((port, error)) => {
                    return Err(anyhow!(error).context(port).context(Problem::PortBusy));
                }
            }
        }
        let (port, error) = busy.context("no loopback address")?;
        Err(anyhow!(error).context(port).context(Problem::PortBusy))
    }

    fn serve(
        address: Ipv4Addr,
        ports: &[PortSpec],
        tcp: Vec<(u16, TcpListener)>,
        udp: Vec<(u16, UdpSocket)>,
        current: watch::Receiver<Option<Link>>,
        flows: SharedFlows,
        events: mpsc::UnboundedSender<Event>,
    ) -> Self {
        let mut tasks = Vec::new();
        for (port, listener) in tcp {
            let (current, events) = (current.clone(), events.clone());
            tasks.push(tokio::spawn(serve_tcp(port, listener, current, events)));
        }
        let mut sockets = HashMap::new();
        let next = Arc::new(AtomicU32::new(1));
        for (port, socket) in udp {
            let socket = Arc::new(socket);
            sockets.insert(port, socket.clone());
            let (current, flows, next) = (current.clone(), flows.clone(), next.clone());
            tasks.push(tokio::spawn(serve_udp(port, socket, current, flows, next)));
        }
        Self {
            address,
            ports: ports.to_vec(),
            tasks,
            sockets: Arc::new(sockets),
        }
    }

    /// Ferme les ports et attend qu'ils soient libérés.
    async fn close(mut self) {
        for task in &self.tasks {
            task.abort();
        }
        for task in self.tasks.drain(..) {
            task.await.ok();
        }
    }
}

impl Drop for Listeners {
    fn drop(&mut self) {
        for task in &self.tasks {
            task.abort();
        }
    }
}

type Bound = (Vec<(u16, TcpListener)>, Vec<(u16, UdpSocket)>);

async fn bind_all(
    address: Ipv4Addr,
    ports: &[PortSpec],
) -> Result<Bound, (String, std::io::Error)> {
    let (mut tcp, mut udp) = (Vec::new(), Vec::new());
    for spec in ports {
        let target = (address, spec.port);
        let failed = |error| (format!("{address}:{spec}"), error);
        match spec.protocol {
            Protocol::Tcp => {
                let listener = TcpListener::bind(target).await.map_err(failed)?;
                tcp.push((spec.port, listener));
            }
            Protocol::Udp => {
                let socket = UdpSocket::bind(target).await.map_err(failed)?;
                udp.push((spec.port, socket));
            }
        }
    }
    Ok((tcp, udp))
}

async fn serve_tcp(
    port: u16,
    listener: TcpListener,
    current: watch::Receiver<Option<Link>>,
    events: mpsc::UnboundedSender<Event>,
) {
    loop {
        let Ok((local, _)) = listener.accept().await else {
            tokio::time::sleep(Duration::from_millis(100)).await;
            continue;
        };
        // Sans hôte, la connexion est refermée aussitôt.
        let Some(link) = current.borrow().clone() else {
            continue;
        };
        let events = events.clone();
        tokio::spawn(async move {
            let _open = Open::new(&link.open);
            if let Err(error) = relay::open_tcp(&link.connection, port, local).await {
                let mut failure = Failure::from(&error);
                failure.problem.get_or_insert(Problem::StreamInterrupted);
                events.send(Event::Warning(failure)).ok();
            }
        });
    }
}

async fn serve_udp(
    port: u16,
    socket: Arc<UdpSocket>,
    current: watch::Receiver<Option<Link>>,
    flows: SharedFlows,
    next: Arc<AtomicU32>,
) {
    let mut buffer = vec![0u8; 65_535];
    loop {
        let Ok((length, client)) = socket.recv_from(&mut buffer).await else {
            // Windows signale ici qu'une réponse précédente n'a pas été lue.
            tokio::time::sleep(Duration::from_millis(10)).await;
            continue;
        };
        let target = {
            let mut flows = lock(&flows);
            match flows.by_client.get(&(port, client)).copied() {
                // Un échange commencé reste sur sa liaison.
                Some(number) => flows.by_number.get_mut(&(port, number)).map(|flow| {
                    flow.last = Instant::now();
                    (flow.link.clone(), number)
                }),
                None => match current.borrow().clone() {
                    Some(link) if flows.by_number.len() < MAX_FLOWS => {
                        let number = next.fetch_add(1, Ordering::Relaxed);
                        let flow = UdpFlow {
                            client,
                            link: link.clone(),
                            last: Instant::now(),
                            _open: Open::new(&link.open),
                        };
                        flows.by_number.insert((port, number), flow);
                        flows.by_client.insert((port, client), number);
                        Some((link, number))
                    }
                    _ => None,
                },
            }
        };
        if let Some((link, number)) = target {
            relay::send_packet(&link.connection, port, number, &buffer[..length])
                .await
                .ok();
        }
    }
}

/// Rend les réponses de l'hôte aux programmes locaux.
fn deliver(link: &Link, sockets: Arc<HashMap<u16, Arc<UdpSocket>>>, flows: SharedFlows) {
    let mut packets = relay::packets(link.connection.clone());
    let id = link.connection.stable_id();
    tokio::spawn(async move {
        while let Some(packet) = packets.recv().await {
            let client = lock(&flows)
                .by_number
                .get_mut(&(packet.port, packet.flow))
                .filter(|flow| flow.link.connection.stable_id() == id)
                .map(|flow| {
                    flow.last = Instant::now();
                    flow.client
                });
            if let (Some(client), Some(socket)) = (client, sockets.get(&packet.port)) {
                socket.send_to(&packet.data, client).await.ok();
            }
        }
    });
}

/// Se présente à l'hôte, en suivant ses redirections.
async fn connect(
    store: Store,
    network: Network,
    endpoint: SharedEndpoint,
    mut code: EndpointId,
) -> Result<Welcome, Refusal> {
    let endpoint = endpoint
        .get_or_try_init(|| async { network.bind(store.identity()?, false).await })
        .await
        .map_err(Refusal::Error)?;
    for _ in 0..4 {
        let connection = timeout(NETWORK_TIMEOUT, endpoint.connect(code, ALPN))
            .await
            .context(Problem::HostSilent)
            .and_then(|result| result.context(Problem::HostUnreachable))
            .map_err(Refusal::Error)?;
        let answer = timeout(NETWORK_TIMEOUT, async {
            let (mut send, mut recv) = connection.open_bi().await?;
            let name = store.machine_name();
            protocol::send(&mut send, &Message::Hello { name }).await?;
            let message = protocol::receive(&mut recv).await?;
            anyhow::Ok((send, recv, message))
        })
        .await;
        let (send, recv, message) = match answer {
            Ok(Ok(answer)) => answer,
            failed => {
                return Err(match connection.close_reason() {
                    Some(reason) => refusal(reason),
                    None => Refusal::Error(match failed {
                        Ok(Err(error)) => error.context(Problem::HostUnreachable),
                        _ => anyhow::Error::msg(Problem::HostSilent),
                    }),
                });
            }
        };
        match message {
            Message::Welcome {
                profile_id,
                name,
                ports,
            } => {
                let name = clean_name(&name);
                let profile = Profile {
                    name,
                    ports,
                    code: None,
                    autostart: false,
                };
                // Ce que l'hôte envoie est vérifié avant d'ouvrir des ports.
                profile.validate().map_err(Refusal::Error)?;
                return Ok(Welcome {
                    link: Link {
                        connection,
                        open: Arc::new(AtomicUsize::new(0)),
                    },
                    send,
                    recv,
                    profile_id,
                    name: profile.name,
                    ports: profile.ports,
                    code,
                });
            }
            Message::Moved { code: next } => {
                code = crate::tunnel::parse_code(&next).map_err(Refusal::Error)?;
                connection.close(REPLACED, b"moved");
            }
            _ => return Err(Refusal::Error(anyhow!("unexpected message"))),
        }
    }
    Err(Refusal::Error(anyhow!("too many redirections")))
}

fn refusal(reason: ConnectionError) -> Refusal {
    match &reason {
        ConnectionError::ApplicationClosed(close) if close.error_code == BANNED => Refusal::Banned,
        ConnectionError::ApplicationClosed(close) if close.error_code == KICKED => Refusal::Kicked,
        _ => Refusal::Error(anyhow!(reason).context(Problem::HostUnreachable)),
    }
}

struct Guest {
    store: Store,
    network: Network,
    endpoint: SharedEndpoint,
    board: Board,
    events: mpsc::UnboundedSender<Event>,
    code: EndpointId,
    saved: Option<String>,
    name: String,
    ports: Vec<PortSpec>,
    listeners: Option<Listeners>,
    current: Option<Current>,
    /// Anciennes liaisons qui finissent leurs échanges.
    draining: Vec<Current>,
    link: watch::Sender<Option<Link>>,
    flows: SharedFlows,
    attempt: u64,
    connecting: Option<JoinHandle<()>>,
    retry: Option<Instant>,
    failures: usize,
}

pub async fn run(
    store: Store,
    network: Network,
    endpoint: SharedEndpoint,
    code: EndpointId,
    saved: Option<String>,
    board: Board,
    mut commands: mpsc::UnboundedReceiver<Command>,
) {
    let (events, mut received) = mpsc::unbounded_channel();
    let mut guest = Guest {
        store,
        network,
        endpoint,
        board,
        events,
        code,
        saved,
        name: String::new(),
        ports: Vec::new(),
        listeners: None,
        current: None,
        draining: Vec::new(),
        link: watch::Sender::new(None),
        flows: SharedFlows::default(),
        attempt: 0,
        connecting: None,
        retry: None,
        failures: 0,
    };
    guest.dial(code);

    let mut ticker = interval(Duration::from_secs(1));
    ticker.set_missed_tick_behavior(MissedTickBehavior::Delay);
    loop {
        tokio::select! {
            command = commands.recv() => match command {
                None | Some(Command::Stop) => break,
                Some(command) => guest.command(command),
            },
            Some(event) = received.recv() => guest.event(event).await,
            _ = ticker.tick() => guest.tick(),
        }
        guest.publish();
    }
    guest.close().await;
}

impl Guest {
    fn dial(&mut self, code: EndpointId) {
        if let Some(previous) = self.connecting.take() {
            previous.abort();
        }
        self.attempt += 1;
        self.retry = None;
        let attempt = self.attempt;
        let (store, network, endpoint) = (
            self.store.clone(),
            self.network.clone(),
            self.endpoint.clone(),
        );
        let events = self.events.clone();
        self.connecting = Some(tokio::spawn(async move {
            let result = connect(store, network, endpoint, code).await;
            events.send(Event::Attempt(attempt, Box::new(result))).ok();
        }));
        if self.current.is_none() {
            let status = if self.failures == 0 {
                Status::Connecting
            } else {
                Status::Reconnecting
            };
            self.board.update(|s| s.status = status);
        }
    }

    fn command(&mut self, command: Command) {
        match command {
            Command::ChangeCode(code) => {
                self.failures = 0;
                self.board.update(|s| s.notice = None);
                // Sans liaison, le nouveau code vaut tout de suite pour les essais.
                if self.current.is_none() {
                    self.code = code;
                    self.remember();
                }
                self.dial(code);
            }
            Command::Reconnect => {
                self.failures = 0;
                self.board.update(|s| s.notice = None);
                self.dial(self.code);
            }
            _ => {}
        }
    }

    async fn event(&mut self, event: Event) {
        match event {
            Event::Attempt(attempt, result) if attempt == self.attempt => {
                self.connecting = None;
                match *result {
                    Ok(welcome) => self.connected(welcome).await,
                    Err(refusal) => self.refused(refusal),
                }
            }
            // Résultat d'un essai abandonné.
            Event::Attempt(_, result) => {
                if let Ok(welcome) = *result {
                    welcome.link.connection.close(REPLACED, b"replaced");
                }
            }
            Event::NewCode(id, code) => {
                let current = self.current.as_ref();
                if current.is_some_and(|c| c.link.connection.stable_id() == id)
                    && let Ok(code) = crate::tunnel::parse_code(&code)
                {
                    self.code = code;
                    self.remember();
                }
            }
            Event::Closed(id, reason) => self.closed(id, reason),
            Event::Warning(failure) => self.board.update(|s| s.notice = Some(failure)),
        }
    }

    async fn connected(&mut self, welcome: Welcome) {
        let Welcome {
            link,
            send,
            mut recv,
            profile_id,
            name,
            ports,
            code,
        } = welcome;
        let same = self
            .current
            .as_ref()
            .is_some_and(|current| current.profile_id == profile_id)
            && self.ports == ports;

        if let Some(previous) = self.current.take() {
            if same {
                self.draining.push(previous);
            } else {
                previous.link.connection.close(REPLACED, b"replaced");
                lock(&self.flows).retain(|_| false);
            }
        }
        if self.listeners.as_ref().is_some_and(|l| l.ports != ports) {
            self.link.send_replace(None);
            if let Some(listeners) = self.listeners.take() {
                listeners.close().await;
            }
        }
        if self.listeners.is_none() {
            let opened = Listeners::open(
                &ports,
                self.link.subscribe(),
                self.flows.clone(),
                self.events.clone(),
            )
            .await;
            match opened {
                Ok(listeners) => self.listeners = Some(listeners),
                Err(error) => {
                    link.connection.close(STOPPED, b"port busy");
                    self.link.send_replace(None);
                    self.board.update(|s| {
                        s.status = Status::Failed;
                        s.notice = Some(Failure::from(&error));
                    });
                    return;
                }
            }
        }

        self.code = code;
        self.name = name;
        self.ports = ports;
        self.failures = 0;
        if let Some(listeners) = &self.listeners {
            deliver(&link, listeners.sockets.clone(), self.flows.clone());
        }
        let id = link.connection.stable_id();
        let (events, connection) = (self.events.clone(), link.connection.clone());
        tokio::spawn(async move {
            events
                .send(Event::Closed(id, connection.closed().await))
                .ok();
        });
        let events = self.events.clone();
        tokio::spawn(async move {
            while let Ok(message) = protocol::receive(&mut recv).await {
                if let Message::NewCode { code } = message {
                    events.send(Event::NewCode(id, code)).ok();
                }
            }
        });
        self.link.send_replace(Some(link.clone()));
        self.current = Some(Current {
            link,
            profile_id,
            _control: send,
        });
        // Avant `save` : une erreur d'écriture doit rester affichée.
        self.board.update(|s| s.notice = None);
        self.save();
        self.remember();
        // Le statut en dernier : « connecté » va avec le code et les ports à jour.
        self.publish();
        self.board.update(|s| s.status = Status::Connected);
    }

    fn refused(&mut self, refusal: Refusal) {
        // Un essai raté ne touche pas à la liaison en cours.
        let linked = self.current.is_some();
        if !matches!(refusal, Refusal::Error(_)) {
            self.retry = None;
        }
        // Liés à un autre code, le statut reste : le refus doit se voir.
        let refused = linked.then(|| Problem::Refused.into());
        let (status, notice) = match refusal {
            Refusal::Banned => (Status::Banned, refused),
            Refusal::Kicked => (Status::Kicked, refused),
            Refusal::Error(error) => {
                if !linked {
                    let delay = RETRY_DELAYS[self.failures.min(RETRY_DELAYS.len() - 1)];
                    self.failures += 1;
                    self.retry = Some(Instant::now() + Duration::from_secs(delay));
                }
                (Status::Reconnecting, Some(Failure::from(&error)))
            }
        };
        self.board.update(|s| {
            if !linked {
                s.status = status;
            }
            s.notice = notice;
        });
    }

    fn closed(&mut self, id: usize, reason: ConnectionError) {
        lock(&self.flows).retain(|flow| flow.link.connection.stable_id() != id);
        self.draining
            .retain(|old| old.link.connection.stable_id() != id);
        let current = self.current.as_ref();
        if !current.is_some_and(|c| c.link.connection.stable_id() == id) {
            return;
        }
        self.current = None;
        self.link.send_replace(None);
        match refusal(reason) {
            // Ni l'un ni l'autre ne se reconnecte tout seul.
            refused @ (Refusal::Banned | Refusal::Kicked) => {
                if let Some(attempt) = self.connecting.take() {
                    attempt.abort();
                }
                self.attempt += 1;
                self.refused(refused);
            }
            Refusal::Error(error) => {
                self.failures = 1;
                if self.connecting.is_none() {
                    self.retry = Some(Instant::now() + Duration::from_secs(RETRY_DELAYS[0]));
                }
                self.board.update(|s| {
                    s.status = Status::Reconnecting;
                    s.notice = Some(Failure::from(&error));
                });
            }
        }
    }

    fn tick(&mut self) {
        lock(&self.flows).retain(|flow| flow.last.elapsed() < FLOW_IDLE);
        self.draining.retain(|old| {
            let busy = old.link.open.load(Ordering::Relaxed) > 0;
            if !busy {
                old.link.connection.close(REPLACED, b"replaced");
            }
            busy
        });
        if self.retry.is_some_and(|at| Instant::now() >= at) {
            self.dial(self.code);
        }
    }

    /// Met à jour le profil enregistré, s'il y en a un.
    fn remember(&self) {
        let Some(id) = &self.saved else { return };
        let result = self.store.load(id).and_then(|mut profile| {
            let before = profile.clone();
            profile.code = Some(self.code.to_string());
            if !self.ports.is_empty() {
                profile.ports = self.ports.clone();
            }
            if profile != before {
                self.store.save(id, &profile)?;
            }
            Ok(())
        });
        if let Err(error) = result {
            self.board
                .update(|s| s.notice = Some(Failure::from(&error)));
        }
    }

    /// Enregistre l'hôte rejoint, sauf si un profil a déjà son code.
    fn save(&mut self) {
        if self.saved.is_some() {
            return;
        }
        let code = self.code.to_string();
        let known = self.store.profiles().into_iter().find(|(_, profile)| {
            profile
                .as_ref()
                .is_ok_and(|p| p.code.as_deref() == Some(code.as_str()))
        });
        if let Some((id, _)) = known {
            self.saved = Some(id);
            return;
        }
        let profile = Profile {
            name: self.name.clone(),
            ports: self.ports.clone(),
            code: Some(code),
            autostart: false,
        };
        match self.store.create(&profile) {
            Ok(id) => self.saved = Some(id),
            Err(error) => self
                .board
                .update(|s| s.notice = Some(Failure::from(&error))),
        }
    }

    fn publish(&self) {
        let mut traffic = Traffic::default();
        for link in self.current.iter().chain(&self.draining) {
            let open = link.link.open.load(Ordering::Relaxed);
            traffic.add(&link.link.connection, open);
        }
        self.board.update(|s| {
            if !self.name.is_empty() {
                s.title = self.name.clone();
            }
            s.code = Some(self.code.to_string());
            s.ports = self.ports.clone();
            s.profile = self.saved.clone();
            s.address = self.listeners.as_ref().map(|l| l.address);
            s.traffic = traffic;
        });
    }

    async fn close(mut self) {
        if let Some(attempt) = self.connecting.take() {
            attempt.abort();
        }
        self.link.send_replace(None);
        for link in self.current.iter().chain(&self.draining) {
            link.link.connection.close(STOPPED, b"stopped");
        }
        lock(&self.flows).retain(|_| false);
        if let Some(listeners) = self.listeners.take() {
            listeners.close().await;
        }
    }
}
