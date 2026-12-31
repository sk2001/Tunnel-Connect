//! Une seule copie de Tunnel-Connect à la fois : deux copies utiliseraient la
//! même identité et les mêmes clés.

use std::{
    fs::{self, File, OpenOptions, TryLockError},
    io::{self, BufRead, BufReader, Write},
    net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream},
    path::{Path, PathBuf},
    thread,
    time::Duration,
};

use crate::{control, uninstall};

const REQUEST: &str = "show";
const ANSWER: &str = "tunnel-connect";
const PATIENCE: Duration = Duration::from_secs(2);

/// Tant que cette valeur vit, les autres copies sont refusées.
pub struct Instance {
    folder: PathBuf,
    _lock: File,
}

impl Instance {
    /// `None` si une autre copie tourne déjà.
    pub fn acquire(folder: &Path) -> io::Result<Option<Self>> {
        fs::create_dir_all(folder)?;
        let lock = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .open(folder.join("instance.lock"))?;
        match lock.try_lock() {
            Ok(()) => {}
            Err(TryLockError::WouldBlock) => return Ok(None),
            Err(TryLockError::Error(error)) => return Err(error),
        }
        // Le port et le jeton d'une copie précédente n'ont plus de sens.
        fs::remove_file(folder.join("instance.port")).ok();
        fs::remove_file(folder.join(control::FILE)).ok();
        Ok(Some(Self {
            folder: folder.to_owned(),
            _lock: lock,
        }))
    }

    pub(crate) fn folder(&self) -> &Path {
        &self.folder
    }

    /// Efface ce que Tunnel-Connect a écrit. Détenir l'instance garantit
    /// qu'aucune autre copie ne tourne.
    pub fn uninstall(self, keep_profiles: bool) -> anyhow::Result<()> {
        uninstall::remove_system_entries()?;
        uninstall::remove_files(&self.folder, keep_profiles)?;
        let folder = self.folder.clone();
        // Le verrou doit être fermé avant d'effacer son fichier.
        drop(self);
        uninstall::remove_file(&folder.join("instance.port"))?;
        uninstall::remove_file(&folder.join(control::FILE))?;
        uninstall::remove_file(&folder.join("instance.lock"))?;
        uninstall::remove_empty_folder(&folder)
    }

    /// Appelle `show` quand une autre copie demande à voir la fenêtre.
    pub fn listen(&self, show: impl Fn() + Send + 'static) -> io::Result<()> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        let port = listener.local_addr()?.port();
        fs::write(self.folder.join("instance.port"), port.to_string())?;
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                if answer(stream).is_ok() {
                    show();
                }
            }
        });
        Ok(())
    }

    /// Demande à la copie qui tourne de montrer sa fenêtre.
    pub fn signal(folder: &Path) -> bool {
        request(folder).is_ok()
    }
}

fn read_line(stream: &TcpStream) -> io::Result<String> {
    stream.set_read_timeout(Some(PATIENCE))?;
    let mut line = String::new();
    BufReader::new(io::Read::take(stream, 64)).read_line(&mut line)?;
    Ok(line.trim().to_owned())
}

fn answer(mut stream: TcpStream) -> io::Result<()> {
    if read_line(&stream)? != REQUEST {
        return Err(io::ErrorKind::InvalidData.into());
    }
    writeln!(stream, "{ANSWER}")
}

fn request(folder: &Path) -> io::Result<()> {
    let port = fs::read_to_string(folder.join("instance.port"))?;
    let port: u16 = port.trim().parse().map_err(io::Error::other)?;
    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let mut stream = TcpStream::connect_timeout(&address, PATIENCE)?;
    writeln!(stream, "{REQUEST}")?;
    if read_line(&stream)? != ANSWER {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use super::*;

    #[test]
    fn refuses_a_second_copy_and_wakes_the_first() {
        let folder =
            std::env::temp_dir().join(format!("tunnel-connect-instance-{}", std::process::id()));
        let first = Instance::acquire(&folder).unwrap().unwrap();
        let (shown, asked) = mpsc::channel();
        first.listen(move || shown.send(()).unwrap()).unwrap();
        assert!(Instance::acquire(&folder).unwrap().is_none());
        assert!(Instance::signal(&folder));
        asked.recv_timeout(PATIENCE).unwrap();
        drop(first);
        assert!(Instance::acquire(&folder).unwrap().is_some());
        fs::remove_dir_all(folder).ok();
    }
}
