//! Ce que l'hôte et l'invité échangent.

use anyhow::{Result, ensure};
use iroh::endpoint::{RecvStream, SendStream, VarInt};
use serde::{Deserialize, Serialize};

use crate::profile::PortSpec;

/// Identifiant du protocole : les deux côtés doivent utiliser la même valeur.
pub const ALPN: &[u8] = b"tunnel-connect/2";

/// Raisons d'une fermeture de connexion.
pub const STOPPED: VarInt = VarInt::from_u32(1);
pub const KICKED: VarInt = VarInt::from_u32(2);
pub const BANNED: VarInt = VarInt::from_u32(3);
pub const REPLACED: VarInt = VarInt::from_u32(4);

const MAX_MESSAGE: usize = 64 * 1024;

/// Messages du flux de contrôle, ouvert par l'invité.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum Message {
    Hello {
        name: String,
    },
    Welcome {
        profile_id: String,
        name: String,
        ports: Vec<PortSpec>,
    },
    /// Ce code n'est plus le bon.
    Moved {
        code: String,
    },
    /// Le code a changé ; la connexion en cours reste ouverte.
    NewCode {
        code: String,
    },
}

pub async fn send(stream: &mut SendStream, message: &Message) -> Result<()> {
    let body = serde_json::to_vec(message)?;
    ensure!(body.len() <= MAX_MESSAGE, "message too long");
    stream.write_all(&(body.len() as u32).to_be_bytes()).await?;
    stream.write_all(&body).await?;
    Ok(())
}

pub async fn receive(stream: &mut RecvStream) -> Result<Message> {
    let mut length = [0u8; 4];
    stream.read_exact(&mut length).await?;
    let length = u32::from_be_bytes(length) as usize;
    ensure!(length <= MAX_MESSAGE, "message too long");
    let mut body = vec![0u8; length];
    stream.read_exact(&mut body).await?;
    Ok(serde_json::from_slice(&body)?)
}
