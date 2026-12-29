use std::{
    io::Write,
    net::{Ipv4Addr, SocketAddr},
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};

use anyhow::{Context, Result, bail};
use d2_connect::{ALPN, GAME_PORT, serve_host, serve_join};
use iroh::{Endpoint, EndpointId, endpoint::presets};
use tokio::{net::TcpListener, time::timeout};

const DEFAULT_GAME: &str = r"C:\Program Files (x86)\Diablo II\Diablo II.exe";
const NETWORK_TIMEOUT: Duration = Duration::from_secs(30);
const USAGE: &str = "\
Utilisation :
  d2-connect                  menu interactif
  d2-connect host             héberger et obtenir un code
  d2-connect join <code>      rejoindre un ami
Options :
  --game <chemin>             exécutable du jeu à lancer
  --no-game                   ne pas lancer le jeu";

enum Mode {
    Host,
    Join(EndpointId),
}

#[tokio::main]
async fn main() {
    let interactive = std::env::args().len() == 1;
    if let Err(error) = run().await {
        eprintln!("Erreur : {error:#}");
        // Après un double-clic, la fenêtre se fermerait avant la lecture.
        if interactive {
            let _ = prompt("Appuie sur Entrée pour fermer.");
        }
        std::process::exit(1);
    }
}

async fn run() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let mut mode = None;
    let mut game = Some(PathBuf::from(DEFAULT_GAME));

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "host" => mode = Some(Mode::Host),
            "join" => {
                let code = args.next().context("code manquant après « join »")?;
                mode = Some(Mode::Join(parse_code(&code)?));
            }
            "--game" => {
                game = Some(
                    args.next()
                        .context("chemin manquant après « --game »")?
                        .into(),
                )
            }
            "--no-game" => game = None,
            "-h" | "--help" => {
                println!("{USAGE}");
                return Ok(());
            }
            other => bail!("argument inconnu : {other}\n{USAGE}"),
        }
    }

    let mode = match mode {
        Some(mode) => mode,
        None => ask_mode()?,
    };

    match mode {
        Mode::Host => host(game.as_deref()).await,
        Mode::Join(code) => join(code, game.as_deref()).await,
    }
}

async fn host(game: Option<&Path>) -> Result<()> {
    let endpoint = Endpoint::builder(presets::N0)
        .alpns(vec![ALPN.to_vec()])
        .bind()
        .await?;
    timeout(NETWORK_TIMEOUT, endpoint.online())
        .await
        .context("aucun serveur relais joignable : vérifie ta connexion Internet")?;

    println!("\nDonne ce code à ton ami :\n\n  {}\n", endpoint.id());
    println!("Il change à chaque lancement. Ne le publie pas : il permet de rejoindre ta partie.");
    println!("Dans le jeu : Other Multiplayer > TCP/IP Game > Host Game.");
    println!("Laisse cette fenêtre ouverte (Ctrl+C pour arrêter).\n");
    launch(game);

    let target = SocketAddr::from((Ipv4Addr::LOCALHOST, GAME_PORT));
    tokio::select! {
        () = serve_host(endpoint.clone(), target) => {}
        result = tokio::signal::ctrl_c() => result?,
    }
    endpoint.close().await;
    Ok(())
}

async fn join(code: EndpointId, game: Option<&Path>) -> Result<()> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, GAME_PORT))
        .await
        .with_context(|| format!("le port {GAME_PORT} est déjà utilisé sur ce PC"))?;
    let endpoint = Endpoint::bind(presets::N0).await?;

    println!("Connexion à l'hôte...");
    let connection = timeout(NETWORK_TIMEOUT, endpoint.connect(code, ALPN))
        .await
        .context("l'hôte ne répond pas : son lanceur est-il ouvert ?")?
        .context("connexion à l'hôte impossible : le code est-il à jour ?")?;

    println!("Connecté.");
    println!("Dans le jeu : Other Multiplayer > TCP/IP Game > Join Game, adresse 127.0.0.1");
    println!("Laisse cette fenêtre ouverte (Ctrl+C pour arrêter).\n");
    launch(game);

    tokio::select! {
        result = serve_join(connection, listener) => result?,
        result = tokio::signal::ctrl_c() => result?,
    }
    endpoint.close().await;
    Ok(())
}

/// Lance le jeu. Un échec n'arrête pas le tunnel : le jeu peut être lancé à la main.
fn launch(game: Option<&Path>) {
    let Some(path) = game else { return };
    let mut command = Command::new(path);
    command.arg("-3dfx");
    if let Some(folder) = path.parent() {
        command.current_dir(folder);
    }
    if let Err(error) = command.spawn() {
        eprintln!(
            "Jeu non lancé ({}) : {error}. Lance-le à la main.",
            path.display()
        );
    }
}

fn parse_code(code: &str) -> Result<EndpointId> {
    code.trim()
        .parse()
        .ok()
        .context("code invalide : recopie-le en entier")
}

fn ask_mode() -> Result<Mode> {
    match prompt("1) Héberger\n2) Rejoindre\nTon choix : ")?.as_str() {
        "1" => Ok(Mode::Host),
        "2" => Ok(Mode::Join(parse_code(&prompt("Colle le code : ")?)?)),
        _ => bail!("choix invalide"),
    }
}

fn prompt(question: &str) -> Result<String> {
    print!("{question}");
    std::io::stdout().flush()?;
    let mut answer = String::new();
    std::io::stdin().read_line(&mut answer)?;
    Ok(answer.trim().to_owned())
}
