//! Lance la console dans un processus détaché, qui survit au terminal.

use std::{
    process::{self, Stdio},
    thread,
    time::{Duration, Instant},
};

use anyhow::{Context, Result, bail};
use tunnel_connect::{Instance, control, i18n::Lang, profile::Store};

/// Argument de la copie détachée.
pub const DETACHED: &str = "--detached";

/// Temps laissé aux tunnels pour donner leur code ou leur adresse.
const PATIENCE: Duration = Duration::from_secs(20);

pub fn start(lang: Lang, store: &Store) -> Result<()> {
    let t = lang.texts();
    drop(Instance::acquire(store.root())?.context(t.already_running)?);

    let args = std::env::args()
        .skip(1)
        .filter(|arg| arg != "-b" && arg != "--background");
    let mut command = process::Command::new(std::env::current_exe()?);
    command
        .args(args)
        .arg(DETACHED)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    detach(&mut command);
    let mut child = command.spawn()?;

    let words = [lang.code().to_owned(), "status".to_owned()];
    let started = Instant::now();
    let mut last = None;
    while started.elapsed() < PATIENCE {
        if child.try_wait()?.is_some() {
            bail!(t.cli_start_failed);
        }
        if let Ok(reply) = control::send(store.root(), &words) {
            let pending = reply.pending;
            last = Some(reply);
            if !pending {
                break;
            }
        }
        thread::sleep(Duration::from_millis(250));
    }
    let Some(reply) = last else {
        child.kill()?;
        bail!(t.cli_start_failed);
    };
    println!("{}\n\n{}", reply.text, t.cli_background);
    Ok(())
}

#[cfg(windows)]
fn detach(command: &mut process::Command) {
    use std::os::windows::{io::AsRawHandle, process::CommandExt};

    use windows_sys::Win32::{
        Foundation::{HANDLE_FLAG_INHERIT, SetHandleInformation},
        System::Threading::{CREATE_NEW_PROCESS_GROUP, CREATE_NO_WINDOW},
    };

    command.creation_flags(CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP);
    // Sinon la copie garde ouverte la sortie redirigée d'un script, qui attend.
    for handle in [
        std::io::stdin().as_raw_handle(),
        std::io::stdout().as_raw_handle(),
        std::io::stderr().as_raw_handle(),
    ] {
        // SAFETY: les flux standard restent ouverts ; un identifiant absent
        // est seulement refusé par Windows.
        unsafe { SetHandleInformation(handle, HANDLE_FLAG_INHERIT, 0) };
    }
}

#[cfg(unix)]
fn detach(command: &mut process::Command) {
    // Hors du groupe du terminal : ni Ctrl+C ni sa fermeture ne l'atteignent.
    std::os::unix::process::CommandExt::process_group(command, 0);
}
