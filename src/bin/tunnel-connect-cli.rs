//! Version console de tunnel-connect.

use std::{collections::HashMap, sync::Arc, time::Duration};

use anyhow::{Context, Result, bail};
use tokio::{runtime::Handle, sync::mpsc, time::interval};
use tunnel_connect::{
    Command, Instance, Manager, Network, PeerStatus, Role, Snapshot, Status,
    i18n::{Failure, Lang},
    parse_code,
    profile::{Profile, Store},
};

enum Mode {
    List,
    Host(Vec<String>),
    Join(Vec<String>),
    Uninstall,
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
    let mut keep_profiles = false;

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "list" if mode.is_none() => mode = Some(Mode::List),
            "host" if mode.is_none() => mode = Some(Mode::Host(Vec::new())),
            "join" if mode.is_none() => mode = Some(Mode::Join(Vec::new())),
            "uninstall" if mode.is_none() => mode = Some(Mode::Uninstall),
            "--keep-profiles" => keep_profiles = true,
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

    if keep_profiles && !matches!(mode, Some(Mode::Uninstall)) {
        bail!("--keep-profiles\n{}", lang.texts().cli_usage);
    }

    let store = Store::open()?;
    if let Some(Mode::Uninstall) = mode {
        return uninstall(*lang, &store, keep_profiles);
    }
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
                // Un profil client peut porter le même nom : le profil hôte passe devant.
                let wanted = |(id, profile): &&(String, Result<Profile>)| {
                    *id == name || profile.as_ref().is_ok_and(|p| p.name == name)
                };
                let hostable = |(_, profile): &&(String, Result<Profile>)| {
                    profile.as_ref().is_ok_and(|p| p.code.is_none())
                };
                let found = profiles
                    .iter()
                    .filter(wanted)
                    .find(hostable)
                    .or_else(|| profiles.iter().find(wanted));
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
    let hosting = manager
        .snapshots()
        .iter()
        .any(|(_, snapshot)| snapshot.role == Role::Host);
    if hosting {
        println!("{}", lang.texts().cli_commands);
    }
    // La lecture du clavier bloque : elle a son propre fil.
    let (typed, mut lines) = mpsc::unbounded_channel();
    std::thread::spawn(move || {
        for line in std::io::stdin().lines().map_while(std::result::Result::ok) {
            if typed.send(line).is_err() {
                break;
            }
        }
    });
    let mut shown = HashMap::new();
    let mut ticker = interval(Duration::from_millis(500));
    let stop = tokio::signal::ctrl_c();
    tokio::pin!(stop);
    loop {
        tokio::select! {
            _ = &mut stop => break,
            _ = ticker.tick() => {}
            // Fin de l'entrée : la branche s'éteint, les tunnels continuent.
            Some(line) = lines.recv() => interpret(*lang, &mut manager, &line),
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

/// Demande confirmation, puis efface tout ce que Tunnel-Connect a écrit.
fn uninstall(lang: Lang, store: &Store, keep_profiles: bool) -> Result<()> {
    let t = lang.texts();
    let instance = Instance::acquire(store.root())?.context(t.already_running)?;
    println!("{}\n{}", t.uninstall_question, t.uninstall_detail);
    println!("{}", store.root().display());
    println!("{}", t.cli_confirm);
    let mut answer = String::new();
    std::io::stdin().read_line(&mut answer)?;
    if !answer.trim().eq_ignore_ascii_case(t.cli_yes) {
        println!("{}", t.cli_cancelled);
        return Ok(());
    }
    instance.uninstall(keep_profiles)?;
    if store.root().exists() {
        println!("{} {}", t.uninstall_left, store.root().display());
    }
    println!("{} {}", t.uninstalled, std::env::current_exe()?.display());
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Action<'a> {
    Machines,
    Kick(&'a str),
    Ban(&'a str, bool),
    Unban(&'a str),
}

/// Le nom d'une machine peut contenir des espaces.
fn parse_action(line: &str) -> Option<Action<'_>> {
    let line = line.trim();
    let (verb, rest) = line.split_once(' ').unwrap_or((line, ""));
    let rest = rest.trim();
    match verb {
        "machines" if rest.is_empty() => Some(Action::Machines),
        "kick" if !rest.is_empty() => Some(Action::Kick(rest)),
        "unban" if !rest.is_empty() => Some(Action::Unban(rest)),
        "ban" if !rest.is_empty() => Some(match rest.strip_suffix(" new-code") {
            Some(machine) => Action::Ban(machine.trim(), true),
            None => Action::Ban(rest, false),
        }),
        _ => None,
    }
}

/// Le nom exact, sans tenir compte de la casse, ou le début de l'identifiant.
fn matches(wanted: &str, id: &str, name: &str) -> bool {
    name.eq_ignore_ascii_case(wanted) || (wanted.len() >= 4 && id.starts_with(wanted))
}

fn interpret(lang: Lang, manager: &mut Manager, line: &str) {
    let t = lang.texts();
    let Some(action) = parse_action(line) else {
        if !line.trim().is_empty() {
            println!("{}", t.cli_commands);
        }
        return;
    };
    let tunnels = manager.snapshots();
    let (wanted, banned) = match action {
        Action::Machines => {
            for (_, snapshot) in &tunnels {
                println!("{}", describe(lang, snapshot));
                for banned in &snapshot.banned {
                    let id = short(&banned.id);
                    println!("  {} ({id}): {}", banned.name, t.host_banned);
                }
            }
            return;
        }
        Action::Unban(wanted) => (wanted, true),
        Action::Kick(wanted) | Action::Ban(wanted, _) => (wanted, false),
    };
    // Chaque machine trouvée, avec son tunnel.
    let found: Vec<(u64, String)> = tunnels
        .iter()
        .flat_map(|(number, snapshot)| {
            let machines: Vec<(&str, &str)> = if banned {
                let list = snapshot.banned.iter();
                list.map(|b| (b.id.as_str(), b.name.as_str())).collect()
            } else {
                let list = snapshot.peers.iter();
                list.map(|p| (p.id.as_str(), p.name.as_str())).collect()
            };
            machines
                .into_iter()
                .filter(|(id, name)| matches(wanted, id, name))
                .map(|(id, _)| (*number, id.to_owned()))
        })
        .collect();
    let Some((_, first)) = found.first() else {
        println!("{}: {wanted}", t.cli_unknown_machine);
        return;
    };
    if found.iter().any(|(_, id)| id != first) {
        println!("{}", t.cli_ambiguous);
        return;
    }
    for (number, id) in found {
        let command = match action {
            Action::Kick(_) => Command::Kick(id),
            Action::Ban(_, renew) => Command::Ban { id, renew },
            Action::Unban(_) => Command::Unban(id),
            Action::Machines => continue,
        };
        manager.command(number, command);
    }
}

fn short(id: &str) -> String {
    id.chars().take(8).collect()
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
        text += &format!("\n  {} ({}): {status}", peer.name, short(&peer.id));
    }
    if let Some(notice) = &snapshot.notice {
        text += &format!("\n  {}", notice.text(lang));
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_commands() {
        assert_eq!(parse_action("kick My PC"), Some(Action::Kick("My PC")));
        assert_eq!(parse_action("ban ab12"), Some(Action::Ban("ab12", false)));
        assert_eq!(
            parse_action(" ban My PC new-code "),
            Some(Action::Ban("My PC", true))
        );
        assert_eq!(parse_action("kick"), None);
        assert!(matches("my pc", "ab12cd", "My PC"));
        assert!(matches("ab12", "ab12cd", "x"));
        assert!(!matches("ab1", "ab12cd", "x"));
    }
}
