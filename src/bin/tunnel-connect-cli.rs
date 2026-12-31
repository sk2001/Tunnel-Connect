//! Version console de tunnel-connect.

use std::{collections::HashMap, sync::Arc, time::Duration};

use anyhow::{Context, Result, bail};
use tokio::{runtime::Handle, time::interval};
use tunnel_connect::{
    Instance, Manager, Network, PeerStatus, Role, Snapshot, Status,
    i18n::{Failure, Lang},
    parse_code,
    profile::Store,
};

enum Mode {
    List,
    Host(Vec<String>),
    Join(Vec<String>),
}

#[tokio::main]
async fn main() {
    let mut lang = Lang::load();
    if let Err(error) = run(&mut lang).await {
        let message = Failure::from(&error).text(lang);
        eprintln!("{} {message}", lang.texts().cli_error);
        std::process::exit(1);
    }
}

async fn run(lang: &mut Lang) -> Result<()> {
    let mut args = std::env::args().skip(1);
    let mut mode = None;

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "list" if mode.is_none() => mode = Some(Mode::List),
            "host" if mode.is_none() => mode = Some(Mode::Host(Vec::new())),
            "join" if mode.is_none() => mode = Some(Mode::Join(Vec::new())),
            "--lang" => {
                *lang = args
                    .next()
                    .as_deref()
                    .and_then(Lang::from_code)
                    .context("--lang <en|fr>")?;
                lang.save()?;
            }
            "-h" | "--help" => {
                println!("{}", lang.texts().cli_usage);
                return Ok(());
            }
            "-V" | "--version" => {
                println!("tunnel-connect-cli {}", env!("CARGO_PKG_VERSION"));
                return Ok(());
            }
            other => match &mut mode {
                Some(Mode::Host(values) | Mode::Join(values)) => values.push(other.to_owned()),
                _ => bail!("{other}\n{}", lang.texts().cli_usage),
            },
        }
    }

    let store = Store::open()?;
    // La liste se lit sans risque ; héberger ou rejoindre utilise l'identité.
    let _instance = match mode {
        Some(Mode::Host(_) | Mode::Join(_)) => {
            Some(Instance::acquire(store.root())?.context(lang.texts().already_running)?)
        }
        _ => None,
    };
    let mut manager = Manager::new(
        Handle::current(),
        store.clone(),
        Network::Public,
        Arc::new(|| {}),
    );
    match mode.context(lang.texts().cli_usage)? {
        Mode::List => {
            for (id, profile) in store.profiles() {
                match profile {
                    Ok(profile) => {
                        let ports: Vec<_> = profile.ports.iter().map(ToString::to_string).collect();
                        println!("{id}: {} ({})", profile.name, ports.join(", "));
                    }
                    Err(error) => eprintln!("{}", Failure::from(&error).text(*lang)),
                }
            }
            return Ok(());
        }
        Mode::Host(names) if !names.is_empty() => {
            let profiles = store.profiles();
            for name in names {
                // Le nom du profil ou celui de son fichier.
                let found = profiles.iter().find(|(id, profile)| {
                    *id == name || profile.as_ref().is_ok_and(|p| p.name == name)
                });
                let (id, _) = found.with_context(|| format!("unknown profile: {name}"))?;
                manager.host(id)?;
            }
        }
        Mode::Join(codes) if !codes.is_empty() => {
            for code in codes {
                manager.join(parse_code(&code)?, None);
            }
        }
        _ => bail!(lang.texts().cli_usage),
    }

    println!("{}", lang.texts().cli_stop);
    let mut shown = HashMap::new();
    let mut ticker = interval(Duration::from_millis(500));
    let stop = tokio::signal::ctrl_c();
    tokio::pin!(stop);
    loop {
        tokio::select! {
            _ = &mut stop => break,
            _ = ticker.tick() => {}
        }
        for (number, snapshot) in manager.snapshots() {
            let text = describe(*lang, &snapshot);
            if shown.get(&number) != Some(&text) {
                println!("\n{text}");
                shown.insert(number, text);
            }
        }
    }
    Manager::shutdown(manager).await;
    Ok(())
}

/// Ce qui vaut la peine d'être réaffiché quand il change.
fn describe(lang: Lang, snapshot: &Snapshot) -> String {
    let t = lang.texts();
    let status = match snapshot.status {
        Status::Starting => t.starting,
        Status::Ready => t.ready,
        Status::Connecting => t.connecting,
        Status::Connected => t.connected,
        Status::Reconnecting => t.reconnecting,
        Status::Kicked => t.kicked,
        Status::Banned => t.banned,
        Status::Failed => t.failed,
    };
    let mut text = format!("[{}] {status}", snapshot.title);
    if snapshot.role == Role::Host
        && let Some(code) = &snapshot.code
    {
        text += &format!("\n  {}: {code}", t.code);
    }
    if let Some(address) = snapshot.address {
        let ports: Vec<_> = snapshot.ports.iter().map(ToString::to_string).collect();
        text += &format!("\n  {} {address} ({})", t.address, ports.join(", "));
    }
    for peer in &snapshot.peers {
        let status = match peer.status {
            PeerStatus::Connected => t.connected,
            PeerStatus::Disconnected => t.disconnected,
            PeerStatus::Kicked => t.kicked,
            PeerStatus::Banned => t.host_banned,
        };
        text += &format!("\n  {}: {status}", peer.name);
    }
    if let Some(notice) = &snapshot.notice {
        text += &format!("\n  {}", notice.text(lang));
    }
    text
}
