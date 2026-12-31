//! Hôte et invités sur la même machine, sans serveur relais.
//! De faux serveurs remplacent les services relayés.

use std::{net::Ipv4Addr, sync::Arc, time::Duration};

use iroh::address_lookup::memory::MemoryLookup;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream, UdpSocket},
    runtime::Handle,
    time::{sleep, timeout},
};
use tunnel_connect::{
    Command, Manager, Network, PeerStatus, Snapshot, Status, parse_code,
    profile::{Profile, Store},
};

/// Un serveur TCP et un serveur UDP qui renvoient ce qu'ils reçoivent, sur le
/// même port. Le serveur TCP parle en premier.
async fn fake_server() -> u16 {
    // Un port libre en TCP peut être pris ou réservé en UDP (plages exclues de
    // Windows) : les écoutes refusées restent ouvertes pour obtenir un autre port.
    let mut refused = Vec::new();
    let (tcp, port, udp) = loop {
        let tcp = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
        let port = tcp.local_addr().unwrap().port();
        match UdpSocket::bind((Ipv4Addr::LOCALHOST, port)).await {
            Ok(udp) => break (tcp, port, udp),
            Err(error) => {
                assert!(
                    refused.len() < 2000,
                    "no port free for TCP and UDP: {error}"
                );
                refused.push(tcp);
            }
        }
    };
    tokio::spawn(async move {
        while let Ok((mut socket, _)) = tcp.accept().await {
            tokio::spawn(async move {
                socket.write_all(b"welcome").await.ok();
                let mut buffer = [0u8; 64];
                while let Ok(length @ 1..) = socket.read(&mut buffer).await {
                    socket.write_all(&buffer[..length]).await.ok();
                }
            });
        }
    });
    tokio::spawn(async move {
        let mut buffer = vec![0u8; 65_535];
        while let Ok((length, from)) = udp.recv_from(&mut buffer).await {
            udp.send_to(&buffer[..length], from).await.ok();
        }
    });
    port
}

fn machine(network: &Network, name: &str) -> Manager {
    let folder = std::env::temp_dir().join(format!("tc-it-{name}-{}", std::process::id()));
    std::fs::remove_dir_all(&folder).ok();
    let store = Store::new(folder);
    store.set_machine_name(name).unwrap();
    Manager::new(Handle::current(), store, network.clone(), Arc::new(|| {}))
}

async fn wait(manager: &Manager, number: u64, ready: impl Fn(&Snapshot) -> bool) -> Snapshot {
    let mut last = None;
    for _ in 0..600 {
        let found = manager.snapshots().into_iter().find(|(n, _)| *n == number);
        let snapshot = found.expect("tunnel").1;
        if ready(&snapshot) {
            return snapshot;
        }
        last = Some(snapshot);
        sleep(Duration::from_millis(50)).await;
    }
    panic!("state never reached: {last:#?}");
}

async fn check_tcp(client: &mut TcpStream, text: &[u8]) {
    client.write_all(text).await.unwrap();
    let mut echo = vec![0u8; text.len()];
    client.read_exact(&mut echo).await.unwrap();
    assert_eq!(echo, text);
}

async fn open_tcp(address: Ipv4Addr, port: u16) -> TcpStream {
    let mut client = TcpStream::connect((address, port)).await.unwrap();
    let mut greeting = [0u8; 7];
    client.read_exact(&mut greeting).await.unwrap();
    assert_eq!(&greeting, b"welcome");
    client
}

async fn check_udp(address: Ipv4Addr, port: u16, size: usize) {
    let socket = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
    socket.connect((address, port)).await.unwrap();
    let data: Vec<u8> = (0..size).map(|i| i as u8).collect();
    let mut buffer = vec![0u8; 65_535];
    for _ in 0..20 {
        socket.send(&data).await.unwrap();
        if let Ok(length) = timeout(Duration::from_millis(500), socket.recv(&mut buffer)).await {
            assert_eq!(&buffer[..length.unwrap()], data);
            return;
        }
    }
    panic!("no UDP answer for {size} bytes");
}

#[tokio::test(flavor = "multi_thread")]
async fn hosts_joins_kicks_renews_and_bans() {
    timeout(Duration::from_secs(90), scenario()).await.unwrap();
}

async fn scenario() {
    let network = Network::Local(MemoryLookup::new());
    let port = fake_server().await;
    let mut host = machine(&network, "host");
    let mut friend = machine(&network, "friend");
    let mut other = machine(&network, "other");

    let profile = Profile {
        name: "Test".to_owned(),
        ports: vec![
            format!("{port}/tcp").parse().unwrap(),
            format!("{port}/udp").parse().unwrap(),
        ],
        code: None,
        autostart: false,
    };
    let id = host.store().create(&profile).unwrap();
    let hosting = host.host(&id).unwrap();
    assert!(host.host(&id).is_err());
    let ready = wait(&host, hosting, |s| s.status == Status::Ready).await;
    let code = parse_code(ready.code.as_deref().unwrap()).unwrap();

    let joined = friend.join(code, None);
    let connected = wait(&friend, joined, |s| s.status == Status::Connected).await;
    assert_eq!(connected.title, "Test");
    assert_eq!(connected.ports, profile.ports);
    // Le port est déjà pris par le faux serveur : une autre adresse est choisie.
    let address = connected.address.unwrap();
    assert_ne!(address, Ipv4Addr::LOCALHOST);

    let mut client = open_tcp(address, port).await;
    check_tcp(&mut client, b"ping").await;
    check_udp(address, port, 100).await;
    check_udp(address, port, 20_000).await;

    let joined_other = other.join(code, None);
    let second = wait(&other, joined_other, |s| s.status == Status::Connected).await;
    assert_ne!(second.address, Some(address));
    let seen = wait(&host, hosting, |s| s.peers.len() == 2).await;
    let friend_id = seen
        .peers
        .iter()
        .find(|p| p.name == "friend")
        .unwrap()
        .id
        .clone();
    let other_id = seen
        .peers
        .iter()
        .find(|p| p.name == "other")
        .unwrap()
        .id
        .clone();

    // Le profil est enregistré tout seul et suivra les changements de code.
    let saved = wait(&friend, joined, |s| s.profile.is_some()).await;
    let saved = saved.profile.unwrap();
    // Un profil reçu d'un hôte ne peut pas être hébergé par le client.
    assert!(friend.host(&saved).is_err());

    // Le même code ne crée pas un second profil.
    let again = friend.join(code, None);
    let again_state = wait(&friend, again, |s| s.profile.is_some()).await;
    assert_eq!(again_state.profile.as_ref(), Some(&saved));
    assert_eq!(friend.store().profiles().len(), 1);
    friend.command(again, Command::Stop);

    host.command(hosting, Command::Kick(other_id.clone()));
    wait(&other, joined_other, |s| s.status == Status::Kicked).await;
    other.command(joined_other, Command::Reconnect);
    wait(&other, joined_other, |s| s.status == Status::Connected).await;

    // Ban avec nouveau code : la connexion de l'ami reste ouverte.
    host.command(
        hosting,
        Command::Ban {
            id: other_id.clone(),
            renew: true,
        },
    );
    wait(&other, joined_other, |s| s.status == Status::Banned).await;
    let renewed = wait(&friend, joined, |s| s.code != Some(code.to_string())).await;
    check_tcp(&mut client, b"still").await;
    let new_code = renewed.code.unwrap();
    assert_eq!(
        friend.store().load(&saved).unwrap().code,
        Some(new_code.clone())
    );
    let banned = wait(&host, hosting, |s| !s.banned.is_empty()).await;
    assert_eq!(banned.code.as_deref(), Some(new_code.as_str()));
    let status = |s: &Snapshot, id: &str| s.peers.iter().find(|p| p.id == id).unwrap().status;
    assert_eq!(status(&banned, &other_id), PeerStatus::Banned);
    assert_eq!(status(&banned, &friend_id), PeerStatus::Connected);

    // Banni, il est refusé même avec le bon code.
    other.command(
        joined_other,
        Command::ChangeCode(parse_code(&new_code).unwrap()),
    );
    wait(&other, joined_other, |s| s.status == Status::Banned).await;

    // Changement de code vers le même hôte : la partie continue.
    friend.command(joined, Command::ChangeCode(parse_code(&new_code).unwrap()));
    sleep(Duration::from_secs(2)).await;
    check_tcp(&mut client, b"again").await;
    let mut fresh = open_tcp(address, port).await;
    check_tcp(&mut fresh, b"new").await;

    // Absent pendant un changement de code, l'ami connu est redirigé.
    friend.command(joined, Command::Stop);
    host.command(hosting, Command::Renew);
    let latest = wait(&host, hosting, |s| {
        s.code.as_deref() != Some(new_code.as_str())
    })
    .await;
    let back = friend.join(parse_code(&new_code).unwrap(), Some(saved.clone()));
    let back_state = wait(&friend, back, |s| s.status == Status::Connected).await;
    assert_eq!(back_state.code, latest.code);
    assert_eq!(friend.store().load(&saved).unwrap().code, latest.code);

    // Un inconnu n'apprend rien avec un ancien code.
    let mut stranger = machine(&network, "stranger");
    let attempt = stranger.join(code, None);
    let failed = wait(&stranger, attempt, |s| s.status == Status::Reconnecting).await;
    assert_eq!(failed.code, Some(code.to_string()));

    Manager::shutdown(stranger).await;
    Manager::shutdown(other).await;
    Manager::shutdown(friend).await;
    Manager::shutdown(host).await;
}
