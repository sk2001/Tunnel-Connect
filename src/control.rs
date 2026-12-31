//! Commandes envoyées, depuis un autre terminal, à la console qui tourne.
//! La connexion reste sur ce PC et exige un jeton, écrit dans le dossier de
//! réglages : seul son propriétaire peut le lire.

use std::{
    fs,
    io::{self, BufRead, BufReader, Read, Write},
    net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream},
    path::Path,
    sync::mpsc,
    thread,
    time::Duration,
};

use iroh::SecretKey;
use serde::{Deserialize, Serialize};

use crate::{Instance, config};

/// Port et jeton de la console qui tourne.
pub(crate) const FILE: &str = "control";

const PATIENCE: Duration = Duration::from_secs(5);
const MAX_REQUEST: u64 = 4096;

#[derive(Serialize, Deserialize)]
struct Message {
    token: String,
    words: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Reply {
    pub ok: bool,
    pub text: String,
    /// Un tunnel n'a pas encore fini de démarrer.
    pub pending: bool,
}

/// Une commande reçue, à laquelle il faut répondre.
pub struct Request {
    pub words: Vec<String>,
    reply: mpsc::Sender<Reply>,
    written: mpsc::Receiver<()>,
}

impl Request {
    pub fn reply(self, reply: Reply) {
        self.reply.send(reply).ok();
    }

    /// Ne rend la main qu'une fois la réponse envoyée : le programme peut alors
    /// s'arrêter. À ne pas appeler depuis la fonction donnée à `serve`.
    pub fn reply_before_exit(self, reply: Reply) {
        if self.reply.send(reply).is_ok() {
            self.written.recv_timeout(PATIENCE).ok();
        }
    }
}

impl Instance {
    /// Appelle `handle` pour chaque commande qui présente le bon jeton.
    pub fn serve(&self, handle: impl Fn(Request) + Clone + Send + 'static) -> io::Result<()> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        let port = listener.local_addr()?.port();
        // Une clé neuve sert de jeton aléatoire.
        let token: String = SecretKey::generate()
            .to_bytes()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        config::write(
            &self.folder().join(FILE),
            format!("{port}\n{token}\n").as_bytes(),
        )?;
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let (token, handle) = (token.clone(), handle.clone());
                // Un client muet ne doit pas bloquer les autres.
                thread::spawn(move || answer(stream, &token, handle).ok());
            }
        });
        Ok(())
    }
}

fn answer(mut stream: TcpStream, token: &str, handle: impl Fn(Request)) -> io::Result<()> {
    stream.set_read_timeout(Some(PATIENCE))?;
    let mut line = String::new();
    BufReader::new((&stream).take(MAX_REQUEST)).read_line(&mut line)?;
    let message: Message = serde_json::from_str(&line)?;
    if message.token != token {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    let (reply, received) = mpsc::channel();
    let (done, written) = mpsc::channel();
    handle(Request {
        words: message.words,
        reply,
        written,
    });
    let reply = received.recv_timeout(PATIENCE).map_err(io::Error::other)?;
    writeln!(stream, "{}", serde_json::to_string(&reply)?)?;
    done.send(()).ok();
    Ok(())
}

/// Envoie une commande à la console qui tourne. Échoue s'il n'y en a pas.
pub fn send(folder: &Path, words: &[String]) -> io::Result<Reply> {
    let file = fs::read_to_string(folder.join(FILE))?;
    let (port, token) = file
        .trim()
        .split_once('\n')
        .ok_or(io::ErrorKind::InvalidData)?;
    let port: u16 = port.parse().map_err(io::Error::other)?;
    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let mut stream = TcpStream::connect_timeout(&address, PATIENCE)?;
    stream.set_read_timeout(Some(PATIENCE))?;
    let message = Message {
        token: token.to_owned(),
        words: words.to_vec(),
    };
    writeln!(stream, "{}", serde_json::to_string(&message)?)?;
    let mut line = String::new();
    BufReader::new(stream).read_line(&mut line)?;
    Ok(serde_json::from_str(&line)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_only_with_the_token() {
        let folder = std::env::temp_dir().join(format!("tc-control-{}", std::process::id()));
        let instance = Instance::acquire(&folder).unwrap().unwrap();
        instance
            .serve(|request| {
                let text = request.words.join(" ");
                request.reply(Reply {
                    ok: true,
                    text,
                    pending: false,
                });
            })
            .unwrap();
        let words = ["new-code".to_owned(), "My server".to_owned()];
        assert_eq!(send(&folder, &words).unwrap().text, "new-code My server");

        let file = fs::read_to_string(folder.join(FILE)).unwrap();
        let port = file.lines().next().unwrap();
        fs::write(folder.join(FILE), format!("{port}\nwrong\n")).unwrap();
        assert!(send(&folder, &words).is_err());

        drop(instance);
        fs::remove_dir_all(folder).ok();
    }
}
