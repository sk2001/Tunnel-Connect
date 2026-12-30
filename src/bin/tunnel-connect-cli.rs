//! Version console de tunnel-connect.

use std::sync::Arc;

use anyhow::{Context, Result, bail};
use iroh::EndpointId;
use tunnel_connect::{
    Event, Notify,
    i18n::{Failure, Lang},
    session::{self, parse_code},
};

enum Mode {
    Host,
    Join(EndpointId),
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
            "host" => mode = Some(Mode::Host),
            "join" => {
                let code = args.next().context("join <code>")?;
                mode = Some(Mode::Join(parse_code(&code)?));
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
            other => bail!("{other}\n{}", lang.texts().cli_usage),
        }
    }

    let chosen = *lang;
    let notify: Notify = Arc::new(move |event| print(chosen, event));
    let stop = tokio::signal::ctrl_c();
    match mode.context(chosen.texts().cli_usage)? {
        Mode::Host => session::host(notify, stop).await,
        Mode::Join(code) => session::join(code, notify, stop).await,
    }
}

fn print(lang: Lang, event: Event) {
    let t = lang.texts();
    match event {
        Event::Ready(code) => println!(
            "\n{}\n\n  {code}\n\n{}\n{}\n",
            t.cli_code, t.in_game_host, t.cli_stop
        ),
        Event::Connected => println!(
            "{}\n{}\n{} 127.0.0.1\n{}\n",
            t.connected, t.in_game_join, t.address, t.cli_stop
        ),
        Event::GuestJoined => println!("{}", t.cli_guest_joined),
        Event::GuestLeft => println!("{}", t.cli_guest_left),
        Event::HostGone(reason) => println!("{}: {reason}", t.host_gone),
        Event::Warning(failure) => eprintln!("{}", failure.text(lang)),
    }
}
