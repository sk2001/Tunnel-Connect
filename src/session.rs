//! Déroulement d'une session d'hôte ou d'invité, commun à la fenêtre et à la console.

use std::{
    net::{Ipv4Addr, SocketAddr},
    time::Duration,
};

use anyhow::{Context, Result};
use iroh::{Endpoint, EndpointId, endpoint::presets};
use tokio::{net::TcpListener, time::timeout};

use crate::{ALPN, Event, GAME_PORT, Notify, i18n::Problem, serve_host, serve_join};

const NETWORK_TIMEOUT: Duration = Duration::from_secs(30);

pub fn parse_code(code: &str) -> Result<EndpointId> {
    code.trim().parse().ok().context(Problem::InvalidCode)
}

/// Héberge jusqu'à la fin de `stop`.
pub async fn host(notify: Notify, stop: impl Future) -> Result<()> {
    tokio::pin!(stop);

    let endpoint = tokio::select! {
        endpoint = open_host() => endpoint?,
        _ = &mut stop => return Ok(()),
    };
    notify(Event::Ready(endpoint.id().to_string()));

    let target = SocketAddr::from((Ipv4Addr::LOCALHOST, GAME_PORT));
    tokio::select! {
        () = serve_host(endpoint.clone(), target, notify) => {}
        _ = &mut stop => {}
    }
    endpoint.close().await;
    Ok(())
}

async fn open_host() -> Result<Endpoint> {
    let endpoint = Endpoint::builder(presets::N0)
        .alpns(vec![ALPN.to_vec()])
        .bind()
        .await?;
    timeout(NETWORK_TIMEOUT, endpoint.online())
        .await
        .context(Problem::NoRelay)?;
    Ok(endpoint)
}

/// Rejoint l'hôte jusqu'à la fin de `stop` ou la fermeture de la connexion.
pub async fn join(code: EndpointId, notify: Notify, stop: impl Future) -> Result<()> {
    tokio::pin!(stop);

    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, GAME_PORT))
        .await
        .context(Problem::PortBusy)?;
    let endpoint = Endpoint::bind(presets::N0).await?;

    let connection = tokio::select! {
        connection = timeout(NETWORK_TIMEOUT, endpoint.connect(code, ALPN)) => connection
            .context(Problem::HostSilent)?
            .context(Problem::HostUnreachable)?,
        _ = &mut stop => return Ok(()),
    };
    notify(Event::Connected);

    tokio::select! {
        result = serve_join(connection, listener, notify) => result?,
        _ = &mut stop => {}
    }
    endpoint.close().await;
    Ok(())
}
