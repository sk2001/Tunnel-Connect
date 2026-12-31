//! L'état des tunnels, en valeurs stables pour les autres langages.

use std::{ffi::c_int, time::Instant};

use serde_json::{Value, json};
use tunnel_connect::{Path, PeerStatus, Role, Snapshot, Status, Traffic, i18n::Lang};

/// Les valeurs `TC_STATE_*` de l'en-tête.
pub fn state(status: Status) -> c_int {
    match status {
        Status::Starting => 0,
        Status::Ready => 1,
        Status::Connecting => 2,
        Status::Connected => 3,
        Status::Reconnecting => 4,
        Status::Kicked => 5,
        Status::Banned => 6,
        Status::Failed => 7,
    }
}

fn name(status: Status) -> &'static str {
    match status {
        Status::Starting => "starting",
        Status::Ready => "ready",
        Status::Connecting => "connecting",
        Status::Connected => "connected",
        Status::Reconnecting => "reconnecting",
        Status::Kicked => "kicked",
        Status::Banned => "banned",
        Status::Failed => "failed",
    }
}

fn traffic(traffic: &Traffic) -> Value {
    json!({
        "path": traffic.path.map(|path| match path {
            Path::Direct => "direct",
            Path::Relay => "relay",
        }),
        "latency_ms": traffic.latency.map(|latency| latency.as_secs_f64() * 1000.0),
        "sent": traffic.sent,
        "received": traffic.received,
        "open": traffic.open,
    })
}

pub fn json(tunnels: &[(u64, Snapshot)]) -> Value {
    let now = Instant::now();
    let tunnels: Vec<Value> = tunnels
        .iter()
        .map(|(number, snapshot)| {
            let machines: Vec<Value> = snapshot
                .peers
                .iter()
                .map(|peer| {
                    json!({
                        "id": peer.id,
                        "name": peer.name,
                        "status": match peer.status {
                            PeerStatus::Connected => "connected",
                            PeerStatus::Disconnected => "disconnected",
                            PeerStatus::Kicked => "kicked",
                            PeerStatus::Banned => "banned",
                        },
                        "since_seconds": now.saturating_duration_since(peer.since).as_secs(),
                        "traffic": traffic(&peer.traffic),
                    })
                })
                .collect();
            let banned: Vec<Value> = snapshot
                .banned
                .iter()
                .map(|banned| json!({ "id": banned.id, "name": banned.name }))
                .collect();
            json!({
                "tunnel": number,
                "role": match snapshot.role {
                    Role::Host => "host",
                    Role::Guest => "guest",
                },
                "title": snapshot.title,
                "status": name(snapshot.status),
                "code": snapshot.code,
                "ports": snapshot.ports.iter().map(ToString::to_string).collect::<Vec<_>>(),
                "address": snapshot.address.map(|address| address.to_string()),
                "error": snapshot.notice.as_ref().map(|notice| notice.text(Lang::En)),
                "traffic": traffic(&snapshot.traffic),
                "machines": machines,
                "banned": banned,
            })
        })
        .collect();
    json!({ "tunnels": tunnels })
}
