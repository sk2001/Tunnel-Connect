//! Copie des données entre les ports locaux et la connexion.
//!
//! Chaque connexion TCP correspond à un flux QUIC bidirectionnel. Les paquets
//! UDP voyagent en datagrammes, ou chacun dans son flux s'ils sont trop gros.

use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

use anyhow::{Result, ensure};
use bytes::{BufMut, Bytes, BytesMut};
use iroh::endpoint::{Connection, RecvStream, SendStream};
use tokio::{net::TcpStream, sync::mpsc};

/// Premier octet d'un flux TCP, suivi du port. QUIC n'annonce un flux au pair
/// qu'au premier envoi : sans lui, un serveur qui parle en premier resterait bloqué.
const TCP_STREAM: u8 = 1;

/// En-tête d'un paquet UDP : port (2 octets) puis numéro d'échange (4 octets).
const PACKET_HEADER: usize = 6;

const MAX_PACKET: usize = 65_535;

/// Compte les éléments ouverts : la valeur diminue quand la garde disparaît.
pub struct Open(Arc<AtomicUsize>);

impl Open {
    pub fn new(count: &Arc<AtomicUsize>) -> Self {
        count.fetch_add(1, Ordering::Relaxed);
        Self(count.clone())
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Relaxed);
    }
}

pub async fn open_tcp(connection: &Connection, port: u16, local: TcpStream) -> Result<()> {
    let (mut send, recv) = connection.open_bi().await?;
    let [high, low] = port.to_be_bytes();
    send.write_all(&[TCP_STREAM, high, low]).await?;
    pipe(local, send, recv).await
}

/// Lit le port demandé par un flux entrant.
pub async fn requested_port(recv: &mut RecvStream) -> Result<u16> {
    let mut header = [0u8; 3];
    recv.read_exact(&mut header).await?;
    ensure!(header[0] == TCP_STREAM, "unknown stream header");
    Ok(u16::from_be_bytes([header[1], header[2]]))
}

/// Copie les octets dans les deux sens jusqu'à la fermeture des deux côtés.
pub async fn pipe(mut local: TcpStream, send: SendStream, recv: RecvStream) -> Result<()> {
    // Désactive l'algorithme de Nagle : certains programmes envoient de petits paquets.
    local.set_nodelay(true)?;
    let mut tunnel = tokio::io::join(recv, send);
    // `copy_bidirectional` propage lui-même la fermeture de chaque sens.
    tokio::io::copy_bidirectional(&mut local, &mut tunnel).await?;
    Ok(())
}

#[derive(Debug)]
pub struct Packet {
    pub port: u16,
    pub flow: u32,
    pub data: Bytes,
}

impl Packet {
    fn encode(port: u16, flow: u32, data: &[u8]) -> Bytes {
        let mut bytes = BytesMut::with_capacity(PACKET_HEADER + data.len());
        bytes.put_u16(port);
        bytes.put_u32(flow);
        bytes.put_slice(data);
        bytes.freeze()
    }

    fn decode(mut bytes: Bytes) -> Option<Self> {
        if bytes.len() < PACKET_HEADER {
            return None;
        }
        let header = bytes.split_to(PACKET_HEADER);
        Some(Self {
            port: u16::from_be_bytes([header[0], header[1]]),
            flow: u32::from_be_bytes([header[2], header[3], header[4], header[5]]),
            data: bytes,
        })
    }
}

pub async fn send_packet(connection: &Connection, port: u16, flow: u32, data: &[u8]) -> Result<()> {
    let bytes = Packet::encode(port, flow, data);
    match connection.max_datagram_size() {
        Some(max) if bytes.len() <= max => connection.send_datagram(bytes)?,
        _ => {
            let mut stream = connection.open_uni().await?;
            stream.write_all(&bytes).await?;
            stream.finish()?;
        }
    }
    Ok(())
}

/// Réunit les paquets reçus par les deux chemins. S'arrête avec la connexion.
pub fn packets(connection: Connection) -> mpsc::Receiver<Packet> {
    let (sender, receiver) = mpsc::channel(256);
    let datagrams = (connection.clone(), sender.clone());
    tokio::spawn(async move {
        let (connection, sender) = datagrams;
        while let Ok(bytes) = connection.read_datagram().await {
            let Some(packet) = Packet::decode(bytes) else {
                continue;
            };
            if sender.send(packet).await.is_err() {
                break;
            }
        }
    });
    tokio::spawn(async move {
        while let Ok(mut stream) = connection.accept_uni().await {
            let sender = sender.clone();
            tokio::spawn(async move {
                let Ok(bytes) = stream.read_to_end(PACKET_HEADER + MAX_PACKET).await else {
                    return;
                };
                if let Some(packet) = Packet::decode(bytes.into()) {
                    sender.send(packet).await.ok();
                }
            });
        }
    });
    receiver
}
