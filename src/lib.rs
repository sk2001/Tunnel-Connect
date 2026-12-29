//! Relais TCP au-dessus d'une connexion iroh (QUIC chiffré).
//!
//! Chaque connexion TCP du jeu correspond à un flux QUIC bidirectionnel.

pub mod i18n;
pub mod session;

use std::{net::SocketAddr, sync::Arc};

use anyhow::{Context, Result, ensure};
use iroh::{
    Endpoint,
    endpoint::{Connection, RecvStream, SendStream},
};
use tokio::net::{TcpListener, TcpStream};

use crate::i18n::{Failure, Problem};

/// Identifiant du protocole : les deux côtés doivent utiliser la même valeur.
pub const ALPN: &[u8] = b"d2-connect/1";

/// Port TCP des parties « TCP/IP » de Diablo II.
pub const GAME_PORT: u16 = 4000;

/// Octet envoyé à l'ouverture d'un flux. QUIC n'annonce un flux au pair qu'au
/// premier envoi : sans lui, un serveur qui parle en premier resterait bloqué.
const HELLO: u8 = 1;

/// Ce qui arrive pendant une session, à afficher par l'interface.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// L'hôte est prêt : code à transmettre à l'invité.
    Ready(String),
    /// L'invité est relié à l'hôte.
    Connected,
    GuestJoined,
    GuestLeft,
    /// La connexion avec l'hôte est fermée.
    HostGone(String),
    /// Problème qui n'arrête pas la session.
    Warning(Failure),
}

/// Destinataire des événements.
pub type Notify = Arc<dyn Fn(Event) + Send + Sync>;

/// Côté hôte : relaie chaque flux reçu vers `target` (le jeu local).
pub async fn serve_host(endpoint: Endpoint, target: SocketAddr, notify: Notify) {
    while let Some(incoming) = endpoint.accept().await {
        let notify = notify.clone();
        tokio::spawn(async move {
            match incoming.await {
                Ok(connection) => serve_guest(connection, target, notify).await,
                Err(error) => notify(Event::Warning(Failure {
                    problem: Some(Problem::IncomingRefused),
                    detail: error.to_string(),
                })),
            }
        });
    }
}

async fn serve_guest(connection: Connection, target: SocketAddr, notify: Notify) {
    notify(Event::GuestJoined);

    while let Ok((send, recv)) = connection.accept_bi().await {
        let notify = notify.clone();
        tokio::spawn(async move {
            if let Err(error) = forward_to_game(send, recv, target).await {
                notify(interrupted(&error));
            }
        });
    }

    notify(Event::GuestLeft);
}

async fn forward_to_game(send: SendStream, mut recv: RecvStream, target: SocketAddr) -> Result<()> {
    let mut hello = [0u8; 1];
    recv.read_exact(&mut hello).await?;
    ensure!(hello[0] == HELLO, "unknown stream header");

    let game = TcpStream::connect(target)
        .await
        .context(Problem::GameNotListening)?;

    pipe(game, send, recv).await
}

/// Avertissement pour un flux coupé, avec sa cause si elle est connue.
fn interrupted(error: &anyhow::Error) -> Event {
    let mut failure = Failure::from(error);
    failure.problem.get_or_insert(Problem::StreamInterrupted);
    Event::Warning(failure)
}

/// Côté invité : relaie chaque connexion TCP locale vers l'hôte.
/// Se termine quand la connexion avec l'hôte est fermée.
pub async fn serve_join(
    connection: Connection,
    listener: TcpListener,
    notify: Notify,
) -> Result<()> {
    loop {
        tokio::select! {
            accepted = listener.accept() => {
                let (game, _) = accepted?;
                let connection = connection.clone();
                let notify = notify.clone();
                tokio::spawn(async move {
                    if let Err(error) = forward_to_host(connection, game).await {
                        notify(interrupted(&error));
                    }
                });
            }
            reason = connection.closed() => {
                notify(Event::HostGone(reason.to_string()));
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
