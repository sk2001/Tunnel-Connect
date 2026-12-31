//! Version console de tunnel-connect.

#[path = "tunnel-connect-cli/background.rs"]
mod background;

use std::{collections::HashMap, fs, sync::Arc, time::Duration};

use anyhow::{Context, Result, bail};
use tokio::{runtime::Handle, sync::mpsc, time::interval};
use tunnel_connect::{
    Command, Instance, LOG_FILE, Manager, Network, PeerStatus, Role, Snapshot, Status,
    control::{self, Reply, Request},
    i18n::{Failure, Lang},
    parse_code,
    profile::{Profile, Store},
};

enum Mode {
    List,
    Host(Vec<String>),
    Join(Vec<String>),
    Uninstall,
    Log(Vec<String>),
    /// Commande destinée à la console qui tourne.
    Remote(Vec<String>),
}

/// Lignes montrées par `log`.
const LOG_LINES: usize = 50;

#[tokio::main]
async fn main() {
    let mut lang = Lang::load();
    if let Err(error) = run(&mut lang).await {
        let message = Failure::from(&error).text(lang);
        // En arrière-plan, personne ne lit la sortie d'erreur.
        if std::env::args().any(|arg| arg == background::DETACHED)
            && let Ok(store) = Store::open()
        {
            store.log(&message);
        }
        eprintln!("{} {message}", lang.texts().cli_error);
        std::process::exit(1);
    }
}

async fn run(lang: &mut Lang) -> Result<()> {
    let mut args = std::env::args().skip(1);
    let mut mode = None;
    let mut keep_profiles = false;
    let mut in_background = false;
    // La copie lancée par `--background`.
    let mut detached = false;

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "list" if mode.is_none() => mode = Some(Mode::List),
            "host" if mode.is_none() => mode = Some(Mode::Host(Vec::new())),
            "join" if mode.is_none() => mode = Some(Mode::Join(Vec::new())),
            "uninstall" if mode.is_none() => mode = Some(Mode::Uninstall),
            "--keep-profiles" => keep_profiles = true,
            "-b" | "--background" => in_background = true,
            background::DETACHED => detached = true,
            "log" if mode.is_none() => mode = Some(Mode::Log(Vec::new())),
            verb @ ("status" | "stop" | "new-code" | "kick" | "ban" | "unban")
                if mode.is_none() =>
            {
                mode = Some(Mode::Remote(vec![verb.to_owned()]));
            }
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
                Some(
                    Mode::Host(values)
                    | Mode::Join(values)
                    | Mode::Log(values)
                    | Mode::Remote(values),
                ) => values.push(other.to_owned()),
                _ => bail!("{other}\n{}", lang.texts().cli_usage),
            },
        }
    }

    if keep_profiles && !matches!(mode, Some(Mode::Uninstall)) {
        bail!("--keep-profiles\n{}", lang.texts().cli_usage);
    }

    let starts =
        matches!(&mode, Some(Mode::Host(values) | Mode::Join(values)) if !values.is_empty());
    if in_background && !starts {
        bail!("--background\n{}", lang.texts().cli_usage);
    }

    let store = Store::open()?;
    match &mode {
        Some(Mode::Uninstall) => return uninstall(*lang, &store, keep_profiles),
        Some(Mode::Log(profile)) => return show_log(&store, &profile.join(" ")),
        Some(Mode::Remote(words)) => return remote(*lang, &store, words),
        _ => {}
    }
    if in_background {
        return background::start(*lang, &store);
    }
    // La liste se lit sans risque ; héberger ou rejoindre utilise l'identité.
    let instance = match mode {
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
                let id = find_profile(&profiles, &name)
                    .with_context(|| format!("unknown profile: {name}"))?;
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

    let (requests, mut received) = mpsc::unbounded_channel::<Request>();
    if let Some(instance) = &instance {
        let served = instance.serve(move |request| {
            requests.send(request).ok();
        });
        if let Err(error) = served {
            // Sans canal, la console reste utilisable au clavier.
            if detached {
                return Err(error.into());
            }
            store.log(&format!("control: {error}"));
        }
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
            Some(line) = lines.recv() => {
                if line.trim() == "stop" {
                    break;
                }
                let words: Vec<String> = line.split_whitespace().map(str::to_owned).collect();
                if !words.is_empty() {
                    println!("{}", execute(*lang, &mut manager, &words).text);
                }
            }
            Some(request) = received.recv() => {
                // La réponse suit la langue du terminal qui demande.
                let mut words = request.words.clone();
                let asked = (!words.is_empty())
                    .then(|| words.remove(0))
                    .and_then(|code| Lang::from_code(&code))
                    .unwrap_or(*lang);
                if words.first().is_some_and(|word| word == "stop") {
                    Manager::shutdown(manager).await;
                    request.reply_before_exit(Reply {
                        ok: true,
                        text: asked.texts().cli_stopped.to_owned(),
                        pending: false,
                    });
                    return Ok(());
                }
                request.reply(execute(asked, &mut manager, &words));
            }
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

/// Le nom du profil ou celui de son fichier. Un profil client peut porter le
/// même nom : le profil hôte passe devant.
fn find_profile<'a>(profiles: &'a [(String, Result<Profile>)], name: &str) -> Option<&'a str> {
    let wanted = |(id, profile): &&(String, Result<Profile>)| {
        id == name || profile.as_ref().is_ok_and(|p| p.name == name)
    };
    let hostable = |(_, profile): &&(String, Result<Profile>)| {
        profile.as_ref().is_ok_and(|p| p.code.is_none())
    };
    profiles
        .iter()
        .filter(wanted)
        .find(hostable)
        .or_else(|| profiles.iter().find(wanted))
        .map(|(id, _)| id.as_str())
}

fn done(text: &str) -> Reply {
    Reply {
        ok: true,
        text: text.to_owned(),
        pending: false,
    }
}

fn failed(text: &str) -> Reply {
    Reply {
        ok: false,
        ..done(text)
    }
}

fn execute(lang: Lang, manager: &mut Manager, words: &[String]) -> Reply {
    match words.split_first() {
        Some((verb, [])) if verb == "status" => status(lang, manager),
        Some((verb, name)) if verb == "new-code" => new_code(lang, manager, &name.join(" ")),
        _ => act(lang, manager, &words.join(" ")),
    }
}

fn status(lang: Lang, manager: &Manager) -> Reply {
    let t = lang.texts();
    let mut blocks = Vec::new();
    let mut pending = false;
    for (_, snapshot) in manager.snapshots() {
        pending |= matches!(snapshot.status, Status::Starting | Status::Connecting);
        let mut block = describe(lang, &snapshot);
        for banned in &snapshot.banned {
            let id = short(&banned.id);
            block += &format!("\n  {} ({id}): {}", banned.name, t.host_banned);
        }
        blocks.push(block);
    }
    Reply {
        pending,
        ..done(&blocks.join("\n\n"))
    }
}

/// Sans nom, le seul profil hébergé.
fn new_code(lang: Lang, manager: &mut Manager, name: &str) -> Reply {
    let t = lang.texts();
    let id = find_profile(&manager.store().profiles(), name).map(str::to_owned);
    let hosted: Vec<u64> = manager
        .snapshots()
        .iter()
        .filter(|(_, snapshot)| snapshot.role == Role::Host)
        .filter(|(_, snapshot)| name.is_empty() || snapshot.profile == id)
        .map(|(number, _)| *number)
        .collect();
    match hosted[..] {
        [number] => {
            manager.command(number, Command::Renew);
            done(t.cli_new_code)
        }
        [] => failed(t.cli_no_tunnel),
        _ => failed(t.cli_which_profile),
    }
}

/// Envoie la commande à la console qui tourne et affiche sa réponse.
fn remote(lang: Lang, store: &Store, words: &[String]) -> Result<()> {
    let t = lang.texts();
    let mut message = vec![lang.code().to_owned()];
    message.extend_from_slice(words);
    let renews = words.first().is_some_and(|word| word == "new-code");
    let ask_status = [lang.code().to_owned(), "status".to_owned()];
    let before = renews
        .then(|| control::send(store.root(), &ask_status).ok())
        .flatten();
    let Ok(reply) = control::send(store.root(), &message) else {
        // Le verrou dit si une copie tourne sans canal de commande.
        match Instance::acquire(store.root())? {
            Some(_) => bail!(t.cli_not_running),
            None => bail!(t.cli_window_running),
        }
    };
    if !reply.ok {
        bail!(reply.text);
    }
    println!("{}", reply.text);
    // Le nouveau code demande quelques secondes : on l'attend pour le montrer.
    if let Some(before) = before {
        for _ in 0..80 {
            std::thread::sleep(Duration::from_millis(250));
            let after = control::send(store.root(), &ask_status)?;
            if codes(lang, &after.text) != codes(lang, &before.text) {
                println!("\n{}", after.text);
                break;
            }
        }
    }
    if words.first().is_some_and(|word| word == "stop") {
        // La commande suivante doit trouver la place libre.
        for _ in 0..50 {
            if Instance::acquire(store.root())?.is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
    Ok(())
}

/// Les lignes de `status` qui donnent un code.
fn codes(lang: Lang, status: &str) -> Vec<&str> {
    let prefix = format!("{}: ", lang.texts().code);
    status
        .lines()
        .filter(|line| line.trim_start().starts_with(&prefix))
        .collect()
}

fn show_log(store: &Store, profile: &str) -> Result<()> {
    let text = match fs::read_to_string(store.root().join(LOG_FILE)) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error.into()),
    };
    // Le journal nomme les tunnels par le nom du profil, pas par son fichier.
    let name = store
        .load(profile)
        .map_or_else(|_| profile.to_owned(), |p| p.name);
    for line in last_lines(&text, &name, LOG_LINES) {
        println!("{line}");
    }
    Ok(())
}

/// Les dernières lignes, celles d'un seul tunnel si `name` n'est pas vide.
fn last_lines<'a>(text: &'a str, name: &str, count: usize) -> Vec<&'a str> {
    let tag = format!(" [{name}] ");
    let lines: Vec<&str> = text
        .lines()
        .filter(|line| name.is_empty() || line.contains(&tag))
        .collect();
    lines[lines.len().saturating_sub(count)..].to_vec()
}

/// Une commande sur les machines, tapée ici ou dans un autre terminal.
fn act(lang: Lang, manager: &mut Manager, line: &str) -> Reply {
    let t = lang.texts();
    let Some(action) = parse_action(line) else {
        return failed(t.cli_commands);
    };
    let tunnels = manager.snapshots();
    let (wanted, banned) = match action {
        Action::Machines => {
            return status(lang, manager);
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
        return failed(&format!("{}: {wanted}", t.cli_unknown_machine));
    };
    if found.iter().any(|(_, id)| id != first) {
        return failed(t.cli_ambiguous);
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
    done("OK")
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
    fn filters_the_log_by_tunnel() {
        let text = "d [a] one\nd [b] two\nd [a] three\n";
        assert_eq!(last_lines(text, "a", 50), ["d [a] one", "d [a] three"]);
        assert_eq!(last_lines(text, "", 2), ["d [b] two", "d [a] three"]);
    }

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
