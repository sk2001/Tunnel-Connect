//! Relais TCP au-dessus d'une connexion iroh (QUIC chiffré).
//!
//! Chaque connexion TCP du jeu correspond à un flux QUIC bidirectionnel.

use std::net::SocketAddr;

use anyhow::{Context, Result, ensure};
use iroh::{
    Endpoint,
    endpoint::{Connection, RecvStream, SendStream},
};
use tokio::net::{TcpListener, TcpStream};

/// Identifiant du protocole : les deux côtés doivent utiliser la même valeur.
pub const ALPN: &[u8] = b"d2-connect/1";

/// Port TCP des parties « TCP/IP » de Diablo II.
pub const GAME_PORT: u16 = 4000;

/// Octet envoyé à l'ouverture d'un flux. QUIC n'annonce un flux au pair qu'au
/// premier envoi : sans lui, un serveur qui parle en premier resterait bloqué.
const HELLO: u8 = 1;

/// Côté hôte : relaie chaque flux reçu vers `target` (le jeu local).
pub async fn serve_host(endpoint: Endpoint, target: SocketAddr) {
    while let Some(incoming) = endpoint.accept().await {
        tokio::spawn(async move {
            match incoming.await {
                Ok(connection) => serve_guest(connection, target).await,
                Err(error) => eprintln!("Connexion entrante refusée : {error}"),
            }
        });
    }
}

async fn serve_guest(connection: Connection, target: SocketAddr) {
    let guest = connection.remote_id();
    println!("Ami connecté : {guest}");

    while let Ok((send, recv)) = connection.accept_bi().await {
        tokio::spawn(async move {
            if let Err(error) = forward_to_game(send, recv, target).await {
                eprintln!("Flux interrompu : {error:#}");
            }
        });
    }

    println!("Ami déconnecté : {guest}");
}

async fn forward_to_game(send: SendStream, mut recv: RecvStream, target: SocketAddr) -> Result<()> {
    let mut hello = [0u8; 1];
    recv.read_exact(&mut hello).await?;
    ensure!(hello[0] == HELLO, "en-tête de flux inconnu");

    let game = TcpStream::connect(target).await.with_context(|| {
        format!("le jeu n'écoute pas sur {target} : la partie est-elle créée ?")
    })?;

    pipe(game, send, recv).await
}

/// Côté invité : relaie chaque connexion TCP locale vers l'hôte.
/// Se termine quand la connexion avec l'hôte est fermée.
pub async fn serve_join(connection: Connection, listener: TcpListener) -> Result<()> {
    loop {
        tokio::select! {
            accepted = listener.accept() => {
                let (game, _) = accepted?;
                let connection = connection.clone();
                tokio::spawn(async move {
                    if let Err(error) = forward_to_host(connection, game).await {
                        eprintln!("Flux interrompu : {error:#}");
                    }
                });
            }
            reason = connection.closed() => {
                println!("Connexion avec l'hôte fermée : {reason}");
                return Ok(());
            }
        }
    }
}

async fn forward_to_host(connection: Connection, game: TcpStream) -> Result<()> {
    let (mut send, recv) = connection.open_bi().await?;
    send.write_all(&[HELLO]).await?;
    pipe(game, send, recv).await
}

/// Copie les octets dans les deux sens jusqu'à la fermeture des deux côtés.
async fn pipe(mut game: TcpStream, send: SendStream, recv: RecvStream) -> Result<()> {
    // Désactive l'algorithme de Nagle : le jeu envoie de petits paquets.
    game.set_nodelay(true)?;
    let mut tunnel = tokio::io::join(recv, send);
    // `copy_bidirectional` propage lui-même la fermeture de chaque sens.
    tokio::io::copy_bidirectional(&mut game, &mut tunnel).await?;
    Ok(())
}
