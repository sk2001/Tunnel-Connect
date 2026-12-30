//! Fenêtre de tunnel-connect.

// Sans console derrière la fenêtre dans la version finale.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod theme;

use std::{
    sync::{Arc, mpsc},
    time::Duration,
};

use eframe::egui;
use tokio::{runtime::Runtime, sync::oneshot, task::JoinHandle};
use tunnel_connect::{
    Event, Notify,
    i18n::{Failure, Lang},
    session::{self, parse_code},
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let runtime = Runtime::new()?;
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([420.0, 520.0])
            .with_min_inner_size([380.0, 480.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Tunnel-Connect",
        options,
        Box::new(|cc| {
            theme::apply(&cc.egui_ctx);
            Ok(Box::new(App::new(runtime)))
        }),
    )?;
    Ok(())
}

enum Message {
    Event(Event),
    /// La session est terminée, avec son éventuelle erreur.
    Ended(Option<Failure>),
}

/// Message affiché sous les cartes, traduit au moment du dessin.
enum Notice {
    Failure(Failure),
    HostGone(String),
}

impl Notice {
    fn text(&self, lang: Lang) -> String {
        match self {
            Self::Failure(failure) => failure.text(lang),
            Self::HostGone(reason) => format!("{}: {reason}", lang.texts().host_gone),
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Role {
    Host,
    Guest,
}

struct Session {
    role: Role,
    /// Vide après une demande d'arrêt.
    stop: Option<oneshot::Sender<()>>,
    task: JoinHandle<()>,
    code: Option<String>,
    connected: bool,
    guests: usize,
}

struct App {
    runtime: Runtime,
    messages: mpsc::Receiver<Message>,
    sender: mpsc::Sender<Message>,
    session: Option<Session>,
    code_input: String,
    notice: Option<Notice>,
    lang: Lang,
    /// Le code affiché vient d'être copié.
    copied: bool,
}

impl App {
    fn new(runtime: Runtime) -> Self {
        let (sender, messages) = mpsc::channel();
        Self {
            runtime,
            messages,
            sender,
            session: None,
            code_input: String::new(),
            notice: None,
            lang: Lang::load(),
            copied: false,
        }
    }

    /// Démarre une session ; `code` est celui de l'hôte à rejoindre.
    fn start(&mut self, ctx: &egui::Context, role: Role) {
        let code = match role {
            Role::Host => None,
            Role::Guest => match parse_code(&self.code_input) {
                Ok(code) => Some(code),
                Err(error) => {
                    self.notice = Some(Notice::Failure(Failure::from(&error)));
                    return;
                }
            },
        };
        let (sender, context) = (self.sender.clone(), ctx.clone());
        let send = move |message| {
            // La fenêtre a pu se fermer entre-temps.
            sender.send(message).ok();
            context.request_repaint();
        };
        let notify: Notify = {
            let send = send.clone();
            Arc::new(move |event| send(Message::Event(event)))
        };

        let (stop, stopped) = oneshot::channel();
        let task = self.runtime.spawn(async move {
            let result = match code {
                None => session::host(notify, stopped).await,
                Some(code) => session::join(code, notify, stopped).await,
            };
            send(Message::Ended(
                result.err().map(|error| Failure::from(&error)),
            ));
        });

        self.notice = None;
        self.copied = false;
        self.session = Some(Session {
            role,
            stop: Some(stop),
            task,
            code: None,
            connected: false,
            guests: 0,
        });
    }

    fn receive(&mut self) {
        while let Ok(message) = self.messages.try_recv() {
            match message {
                Message::Ended(error) => {
                    self.session = None;
                    if let Some(failure) = error {
                        self.notice = Some(Notice::Failure(failure));
                    }
                }
                Message::Event(Event::HostGone(reason)) => {
                    self.notice = Some(Notice::HostGone(reason));
                }
                Message::Event(Event::Warning(failure)) => {
                    self.notice = Some(Notice::Failure(failure));
                }
                Message::Event(event) => {
                    let Some(session) = &mut self.session else {
                        continue;
                    };
                    match event {
                        Event::Ready(code) => session.code = Some(code),
                        Event::Connected => session.connected = true,
                        Event::GuestJoined => session.guests += 1,
                        Event::GuestLeft => session.guests = session.guests.saturating_sub(1),
                        Event::HostGone(_) | Event::Warning(_) => {}
                    }
                }
            }
        }
    }

    fn home(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let t = self.lang.texts();

        theme::card(ui, |ui| {
            theme::title(ui, "🖥", t.host_title);
            theme::hint(ui, t.host_hint);
            ui.add_space(10.0);
            if theme::button(ui, true, theme::primary(t.host_button)).clicked() {
                self.start(&ctx, Role::Host);
            }
        });
        ui.add_space(12.0);

        theme::card(ui, |ui| {
            theme::title(ui, "➡", t.join_title);
            theme::hint(ui, t.join_hint);
            ui.add_space(10.0);
            let field = ui.add(theme::field(&mut self.code_input, t.code_placeholder));
            ui.add_space(8.0);
            let has_code = !self.code_input.trim().is_empty();
            let submitted = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            let clicked = theme::button(ui, has_code, theme::secondary(t.join_button)).clicked();
            if has_code && (clicked || submitted) {
                self.start(&ctx, Role::Guest);
            }
        });
    }

    fn running(&mut self, ui: &mut egui::Ui) {
        let t = self.lang.texts();
        let Some(session) = &mut self.session else {
            return;
        };

        theme::card(ui, |ui| {
            match (session.role, &session.code, session.connected) {
                (Role::Host, Some(code), _) => {
                    theme::title(ui, "🖥", t.ready_title);
                    theme::hint(ui, t.ready_hint);
                    ui.add_space(10.0);
                    theme::code_box(ui, code);
                    ui.add_space(8.0);
                    let label = if self.copied { t.copied } else { t.copy };
                    if theme::button(ui, true, theme::primary(label)).clicked() {
                        ui.copy_text(code.clone());
                        self.copied = true;
                    }
                    ui.add_space(12.0);
                    match session.guests {
                        0 => theme::status(ui, theme::WAITING, t.waiting),
                        1 => theme::status(ui, theme::ONLINE, t.one_guest),
                        n => theme::status(ui, theme::ONLINE, &format!("{n} {}", t.many_guests)),
                    }
                    theme::hint(ui, t.in_game_host);
                }
                (Role::Guest, _, true) => {
                    theme::status(ui, theme::ONLINE, t.connected);
                    ui.add_space(10.0);
                    theme::hint(ui, t.in_game_join);
                    theme::hint(ui, t.address);
                    ui.add_space(6.0);
                    theme::code_box(ui, "127.0.0.1");
                }
                (role, _, _) => {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(match role {
                            Role::Host => t.preparing,
                            Role::Guest => t.connecting,
                        });
                    });
                }
            }
        });

        ui.add_space(12.0);
        if theme::button(ui, session.stop.is_some(), theme::secondary(t.stop)).clicked()
            && let Some(stop) = session.stop.take()
        {
            stop.send(()).ok();
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.receive();
        egui::CentralPanel::default()
            .frame(theme::background())
            .show(ui, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    if theme::header(ui, &mut self.lang) {
                        // Sans écriture possible, le choix vaut pour cette fois.
                        self.lang.save().ok();
                    }
                    theme::stretched(ui, |ui| {
                        if self.session.is_some() {
                            self.running(ui);
                        } else {
                            self.home(ui);
                        }
                    });
                    if let Some(notice) = &self.notice {
                        ui.add_space(12.0);
                        theme::notice(ui, &notice.text(self.lang));
                    }
                });
            });
    }

    /// Ferme proprement la connexion pour que l'autre côté soit prévenu.
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if let Some(mut session) = self.session.take() {
            if let Some(stop) = session.stop.take() {
                stop.send(()).ok();
            }
            self.runtime.block_on(async {
                tokio::time::timeout(Duration::from_secs(2), session.task)
                    .await
                    .ok();
            });
        }
    }
}
