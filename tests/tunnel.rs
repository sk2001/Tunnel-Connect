//! Les deux côtés du tunnel sur la même machine, sans serveur relais.
//! Un faux serveur de jeu remplace Diablo II.

use std::{net::Ipv4Addr, sync::Arc, time::Duration};

use iroh::{Endpoint, RelayMode, endpoint::presets};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
};
use tunnel_connect::{ALPN, Notify, serve_host, serve_join};

#[tokio::test]
async fn relays_both_directions_when_the_server_speaks_first() -> anyhow::Result<()> {
    tokio::time::timeout(Duration::from_secs(30), scenario()).await?
}

async fn scenario() -> anyhow::Result<()> {
    let fake_game = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
    let fake_game_addr = fake_game.local_addr()?;
    tokio::spawn(async move {
        let (mut socket, _) = fake_game.accept().await.unwrap();
        socket.write_all(b"welcome").await.unwrap();
        let mut request = [0u8; 4];
        socket.read_exact(&mut request).await.unwrap();
        socket.write_all(&request).await.unwrap();
    });

    let host = Endpoint::builder(presets::N0)
        .alpns(vec![ALPN.to_vec()])
        .relay_mode(RelayMode::Disabled)
        .bind()
        .await?;
    let guest = Endpoint::builder(presets::N0)
        .relay_mode(RelayMode::Disabled)
        .bind()
        .await?;
    let ignore: Notify = Arc::new(|_| {});
    tokio::spawn(serve_host(host.clone(), fake_game_addr, ignore.clone()));

    let connection = guest.connect(host.addr(), ALPN).await?;
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
    let tunnel_addr = listener.local_addr()?;
    tokio::spawn(serve_join(connection, listener, ignore));

    let mut client = TcpStream::connect(tunnel_addr).await?;
    let mut greeting = [0u8; 7];
    client.read_exact(&mut greeting).await?;
    assert_eq!(&greeting, b"welcome");

    client.write_all(b"ping").await?;
    let mut echo = [0u8; 4];
    client.read_exact(&mut echo).await?;
    assert_eq!(&echo, b"ping");
    Ok(())
}
