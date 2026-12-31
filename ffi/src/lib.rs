//! Interface C de Tunnel-Connect. Le contrat est décrit dans
//! `include/tunnel_connect.h`.
//!
//! Aucune `panic` ne traverse l'interface : chaque fonction la transforme en
//! erreur, lisible avec `tc_last_error`.

mod status;

use std::{
    cell::RefCell,
    ffi::{CStr, CString, c_char, c_int},
    panic::{AssertUnwindSafe, catch_unwind},
    path::PathBuf,
    ptr,
    sync::{Arc, Mutex, MutexGuard},
};

use anyhow::{Context, Result, bail};
use serde::Deserialize;
use tokio::runtime::Runtime;
use tunnel_connect::{
    Command, Instance, Manager, Network, Role, Snapshot, parse_code,
    profile::{PortSpec, Profile, Store},
};

const OK: c_int = 0;
const ERROR: c_int = -1;

thread_local! {
    static LAST_ERROR: RefCell<String> = const { RefCell::new(String::new()) };
}

/// Ce que désigne le pointeur `tc_instance`.
pub struct TcInstance {
    manager: Mutex<Manager>,
    runtime: Runtime,
    /// Verrou du dossier, rendu en dernier.
    _lock: Instance,
}

impl TcInstance {
    fn open(folder: PathBuf) -> Result<Self> {
        let lock = Instance::acquire(&folder)?.context("this folder is already in use")?;
        let runtime = Runtime::new()?;
        let manager = Manager::new(
            runtime.handle().clone(),
            Store::new(folder),
            Network::Public,
            Arc::new(|| {}),
        );
        Ok(Self {
            manager: Mutex::new(manager),
            runtime,
            _lock: lock,
        })
    }

    fn manager(&self) -> MutexGuard<'_, Manager> {
        self.manager
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn close(self) {
        let manager = self
            .manager
            .into_inner()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        self.runtime.block_on(Manager::shutdown(manager));
    }

    fn tunnel(&self, tunnel: u64) -> Result<Snapshot> {
        self.manager()
            .snapshots()
            .into_iter()
            .find_map(|(number, snapshot)| (number == tunnel).then_some(snapshot))
            .context("unknown tunnel")
    }
}

fn set_error(message: String) {
    LAST_ERROR.with(|last| *last.borrow_mut() = message);
}

/// Exécute `action` ; `failure` est rendu en cas d'erreur ou de `panic`.
fn guard<T>(failure: T, action: impl FnOnce() -> Result<T>) -> T {
    match catch_unwind(AssertUnwindSafe(action)) {
        Ok(Ok(value)) => value,
        Ok(Err(error)) => {
            set_error(format!("{error:#}"));
            failure
        }
        Err(_) => {
            set_error("internal error".to_owned());
            failure
        }
    }
}

/// # Safety
/// `text` est nul ou pointe une chaîne C.
unsafe fn read<'a>(text: *const c_char) -> Result<&'a str> {
    if text.is_null() {
        bail!("missing text argument");
    }
    // SAFETY: non nul, et terminé par zéro d'après le contrat.
    unsafe { CStr::from_ptr(text) }
        .to_str()
        .context("text is not valid UTF-8")
}

/// # Safety
/// `instance` est nul ou vient de `tc_open` et n'est pas fermé.
unsafe fn borrow<'a>(instance: *const TcInstance) -> Result<&'a TcInstance> {
    // SAFETY: voir ci-dessus.
    unsafe { instance.as_ref() }.context("missing instance")
}

/// Une chaîne que l'appelant rendra à `tc_free_string`.
fn give(text: String) -> Result<*mut c_char> {
    Ok(CString::new(text)?.into_raw())
}

/// # Safety
/// `tunnel` est nul ou pointe un entier inscriptible.
unsafe fn give_tunnel(tunnel: *mut u64, number: u64) {
    // SAFETY: voir ci-dessus.
    if let Some(tunnel) = unsafe { tunnel.as_mut() } {
        *tunnel = number;
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn tc_version() -> *const c_char {
    concat!(env!("CARGO_PKG_VERSION"), "\0").as_ptr().cast()
}

#[unsafe(no_mangle)]
pub extern "C" fn tc_last_error() -> *mut c_char {
    let message = LAST_ERROR.with(|last| last.borrow().replace('\0', " "));
    CString::new(message).map_or(ptr::null_mut(), CString::into_raw)
}

/// # Safety
/// `text` est nul ou vient de cette bibliothèque et n'a pas encore été libéré.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tc_free_string(text: *mut c_char) {
    if !text.is_null() {
        // SAFETY: créé par `CString::into_raw`.
        drop(unsafe { CString::from_raw(text) });
    }
}

/// # Safety
/// `folder` est une chaîne C.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tc_open(folder: *const c_char) -> *mut TcInstance {
    guard(ptr::null_mut(), || {
        // SAFETY: contrat de la fonction.
        let folder = unsafe { read(folder) }?;
        if folder.is_empty() {
            bail!("empty folder");
        }
        let instance = TcInstance::open(PathBuf::from(folder))?;
        Ok(Box::into_raw(Box::new(instance)))
    })
}

/// # Safety
/// `instance` vient de `tc_open`, et aucun autre appel ne l'utilise.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tc_close(instance: *mut TcInstance) {
    guard((), || {
        if !instance.is_null() {
            // SAFETY: créé par `Box::into_raw`, fermé une seule fois.
            unsafe { Box::from_raw(instance) }.close();
        }
        Ok(())
    });
}

/// # Safety
/// `instance` est ouvert ; `name` est une chaîne C.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tc_set_machine_name(
    instance: *mut TcInstance,
    name: *const c_char,
) -> c_int {
    guard(ERROR, || {
        // SAFETY: contrat de la fonction.
        let (instance, name) = unsafe { (borrow(instance)?, read(name)?) };
        instance.manager().store().set_machine_name(name)?;
        Ok(OK)
    })
}

/// # Safety
/// `instance` est ouvert ; `url` est nul ou une chaîne C.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tc_set_relay(instance: *mut TcInstance, url: *const c_char) -> c_int {
    guard(ERROR, || {
        // SAFETY: contrat de la fonction.
        let instance = unsafe { borrow(instance) }?;
        let url = if url.is_null() {
            ""
        } else {
            // SAFETY: non nul, contrat de la fonction.
            unsafe { read(url) }?
        };
        instance.manager().store().set_relay(url)?;
        Ok(OK)
    })
}

/// # Safety
/// `instance` est ouvert ; `name` et `ports` sont des chaînes C.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tc_save_profile(
    instance: *mut TcInstance,
    name: *const c_char,
    ports: *const c_char,
) -> c_int {
    guard(ERROR, || {
        // SAFETY: contrat de la fonction.
        let (instance, name, ports) = unsafe { (borrow(instance)?, read(name)?, read(ports)?) };
        let ports = ports
            .split(',')
            .map(|port| port.trim().parse::<PortSpec>())
            .collect::<Result<_>>()?;
        let profile = Profile {
            name: name.trim().to_owned(),
            ports,
            code: None,
            autostart: false,
        };
        let manager = instance.manager();
        let store = manager.store();
        // Un profil que l'on rejoint n'est jamais remplacé.
        let existing = store
            .find(&profile.name)
            .filter(|id| store.load(id).is_ok_and(|found| found.code.is_none()));
        match existing {
            Some(id) => store.save(&id, &profile)?,
            None => drop(store.create(&profile)?),
        }
        Ok(OK)
    })
}

/// # Safety
/// `instance` est ouvert ; `profile` est une chaîne C ; `tunnel` est nul ou
/// inscriptible.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tc_host(
    instance: *mut TcInstance,
    profile: *const c_char,
    tunnel: *mut u64,
) -> c_int {
    guard(ERROR, || {
        // SAFETY: contrat de la fonction.
        let (instance, profile) = unsafe { (borrow(instance)?, read(profile)?) };
        let mut manager = instance.manager();
        let id = manager.store().find(profile).context("unknown profile")?;
        let number = manager.host(&id)?;
        // SAFETY: contrat de la fonction.
        unsafe { give_tunnel(tunnel, number) };
        Ok(OK)
    })
}

/// # Safety
/// `instance` est ouvert ; `code` est une chaîne C ; `tunnel` est nul ou
/// inscriptible.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tc_join(
    instance: *mut TcInstance,
    code: *const c_char,
    tunnel: *mut u64,
) -> c_int {
    guard(ERROR, || {
        // SAFETY: contrat de la fonction.
        let (instance, code) = unsafe { (borrow(instance)?, read(code)?) };
        let code = parse_code(code)?;
        let number = instance.manager().join(code, None);
        // SAFETY: contrat de la fonction.
        unsafe { give_tunnel(tunnel, number) };
        Ok(OK)
    })
}

/// # Safety
/// `instance` est ouvert.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tc_tunnel_state(instance: *mut TcInstance, tunnel: u64) -> c_int {
    guard(ERROR, || {
        // SAFETY: contrat de la fonction.
        let instance = unsafe { borrow(instance) }?;
        Ok(status::state(instance.tunnel(tunnel)?.status))
    })
}

/// # Safety
/// `instance` est ouvert.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tc_code(instance: *mut TcInstance, tunnel: u64) -> *mut c_char {
    guard(ptr::null_mut(), || {
        // SAFETY: contrat de la fonction.
        let instance = unsafe { borrow(instance) }?;
        give(instance.tunnel(tunnel)?.code.context("no code yet")?)
    })
}

/// # Safety
/// `instance` est ouvert.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tc_address(instance: *mut TcInstance, tunnel: u64) -> *mut c_char {
    guard(ptr::null_mut(), || {
        // SAFETY: contrat de la fonction.
        let instance = unsafe { borrow(instance) }?;
        let address = instance.tunnel(tunnel)?.address;
        give(address.context("no address yet")?.to_string())
    })
}

/// # Safety
/// `instance` est ouvert.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tc_status(instance: *mut TcInstance) -> *mut c_char {
    guard(ptr::null_mut(), || {
        // SAFETY: contrat de la fonction.
        let instance = unsafe { borrow(instance) }?;
        let snapshots = instance.manager().snapshots();
        give(status::json(&snapshots).to_string())
    })
}

#[derive(Deserialize)]
#[serde(tag = "command", rename_all = "kebab-case", deny_unknown_fields)]
enum Order {
    Stop {
        tunnel: u64,
    },
    Kick {
        tunnel: u64,
        machine: String,
    },
    Ban {
        tunnel: u64,
        machine: String,
        #[serde(default)]
        new_code: bool,
    },
    Unban {
        tunnel: u64,
        machine: String,
    },
    NewCode {
        tunnel: u64,
    },
    ChangeCode {
        tunnel: u64,
        code: String,
    },
    Reconnect {
        tunnel: u64,
    },
}

impl Order {
    /// Le tunnel visé, le rôle exigé et la commande.
    fn parts(self) -> Result<(u64, Option<Role>, Command)> {
        let (host, guest) = (Some(Role::Host), Some(Role::Guest));
        Ok(match self {
            Self::Stop { tunnel } => (tunnel, None, Command::Stop),
            Self::Kick { tunnel, machine } => (tunnel, host, Command::Kick(machine)),
            Self::Ban {
                tunnel,
                machine,
                new_code,
            } => (
                tunnel,
                host,
                Command::Ban {
                    id: machine,
                    renew: new_code,
                },
            ),
            Self::Unban { tunnel, machine } => (tunnel, host, Command::Unban(machine)),
            Self::NewCode { tunnel } => (tunnel, host, Command::Renew),
            Self::ChangeCode { tunnel, code } => {
                (tunnel, guest, Command::ChangeCode(parse_code(&code)?))
            }
            Self::Reconnect { tunnel } => (tunnel, guest, Command::Reconnect),
        })
    }
}

/// # Safety
/// `instance` est ouvert ; `json` est une chaîne C.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tc_command(instance: *mut TcInstance, json: *const c_char) -> c_int {
    guard(ERROR, || {
        // SAFETY: contrat de la fonction.
        let (instance, json) = unsafe { (borrow(instance)?, read(json)?) };
        let order: Order = serde_json::from_str(json).context("invalid command")?;
        let (tunnel, role, command) = order.parts()?;
        let snapshot = instance.tunnel(tunnel)?;
        if role.is_some_and(|role| role != snapshot.role) {
            bail!("this command does not apply to this tunnel");
        }
        instance.manager().command(tunnel, command);
        Ok(OK)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(pointer: *mut c_char) -> String {
        assert!(!pointer.is_null());
        // SAFETY: chaîne rendue par la bibliothèque, libérée aussitôt lue.
        let text = unsafe { CStr::from_ptr(pointer) }
            .to_str()
            .unwrap()
            .to_owned();
        unsafe { tc_free_string(pointer) };
        text
    }

    #[test]
    fn opens_saves_and_reports_errors_without_network() {
        let folder = std::env::temp_dir().join(format!("tc-ffi-{}", std::process::id()));
        std::fs::remove_dir_all(&folder).ok();
        let path = CString::new(folder.to_str().unwrap()).unwrap();
        // SAFETY: pointeurs valides, instance fermée une fois.
        unsafe {
            let instance = tc_open(path.as_ptr());
            assert!(!instance.is_null());
            assert!(tc_open(path.as_ptr()).is_null());
            assert!(text(tc_last_error()).contains("already in use"));

            let name = c"Jeu à deux";
            for ports in [c"25565/tcp", c"25565/tcp, 19132/udp"] {
                assert_eq!(tc_save_profile(instance, name.as_ptr(), ports.as_ptr()), OK);
            }
            assert_eq!(Store::new(folder.clone()).profiles().len(), 1);
            let bad = c"25565";
            assert_eq!(
                tc_save_profile(instance, name.as_ptr(), bad.as_ptr()),
                ERROR
            );

            assert_eq!(text(tc_status(instance)), r#"{"tunnels":[]}"#);
            let relay = c"https://relay.example.com";
            assert_eq!(tc_set_relay(instance, relay.as_ptr()), OK);
            let saved = Store::new(folder.clone()).settings().relay;
            assert_eq!(saved.as_deref(), Some("https://relay.example.com/"));
            assert_eq!(tc_set_relay(instance, c"relay".as_ptr()), ERROR);
            assert_eq!(tc_set_relay(instance, ptr::null()), OK);
            assert_eq!(Store::new(folder.clone()).settings().relay, None);
            let order = c"{\"command\":\"stop\",\"tunnel\":7}";
            assert_eq!(tc_command(instance, order.as_ptr()), ERROR);
            assert_eq!(text(tc_last_error()), "unknown tunnel");
            assert_eq!(tc_command(instance, ptr::null()), ERROR);
            assert_eq!(
                tc_host(ptr::null_mut(), name.as_ptr(), ptr::null_mut()),
                ERROR
            );
            tc_close(instance);
        }
        std::fs::remove_dir_all(folder).ok();
    }
}
