//! La fenêtre : tunnels actifs, profils et connexion par code.

mod dashboard;
mod options;
mod profiles;
pub mod theme;

use std::{cell::Cell, rc::Rc, time::Duration};

use eframe::egui::{self, RichText};
use tokio::runtime::Runtime;
use tunnel_connect::{
    LOG_FILE, Manager, PeerStatus, Role, Status,
    i18n::{Failure, Lang},
    parse_code,
};

use crate::{desktop::Window, update};

#[derive(Clone, Copy, Default, PartialEq)]
enum Tab {
    #[default]
    Join,
    Tunnels,
    Profiles,
    Options,
}

pub struct App {
    tab: Tab,
    runtime: Runtime,
    /// Retiré à la fermeture de la fenêtre.
    manager: Option<Manager>,
    lang: Lang,
    notice: Option<Failure>,
    dashboard: dashboard::State,
    profiles: profiles::State,
    options: options::State,
    /// Désinstallation confirmée, faite par `main` une fois l'application
    /// fermée. La valeur dit s'il faut garder les profils.
    uninstall: Rc<Cell<Option<bool>>>,
    code_input: String,
    machine_name: String,
    window: Window,
    #[cfg(windows)]
    tray: Option<crate::desktop::Tray>,
    /// La fermeture attend une réponse.
    closing: bool,
    /// Fermeture confirmée.
    quitting: bool,
    updates: update::Found,
    /// Images restant à dessiner avant de cacher la fenêtre au démarrage.
    hide_after: Option<u8>,
}

impl App {
    pub fn new(
        runtime: Runtime,
        mut manager: Manager,
        window: Window,
        icon: &egui::IconData,
        updates: update::Found,
        minimized: bool,
        uninstall: Rc<Cell<Option<bool>>>,
    ) -> Self {
        let machine_name = manager.store().machine_name();
        let lang = Lang::load();
        #[cfg(windows)]
        let tray = crate::desktop::Tray::new(&window, icon, lang.texts());
        #[cfg(not(windows))]
        let _ = icon;
        let notice = manager.autostart().first().map(Failure::from);
        Self {
            tab: Tab::default(),
            runtime,
            manager: Some(manager),
            lang,
            notice,
            dashboard: dashboard::State::default(),
            profiles: profiles::State::default(),
            options: options::State::default(),
            uninstall,
            code_input: String::new(),
            machine_name,
            window,
            #[cfg(windows)]
            tray,
            closing: false,
            quitting: false,
            updates,
            // eframe montre la fenêtre après la première image.
            hide_after: minimized.then_some(1),
        }
    }

    fn can_hide(&self) -> bool {
        #[cfg(windows)]
        return self.tray.is_some();
        #[cfg(not(windows))]
        false
    }

    fn hide(&self) {
        #[cfg(windows)]
        if let Some(tray) = &self.tray {
            tray.hide_window();
        }
    }

    /// Fermer la fenêtre couperait les tunnels : on demande d'abord.
    fn confirm_close(&mut self, ui: &mut egui::Ui) {
        let Some(manager) = &self.manager else { return };
        let tunnels = manager.snapshots();
        if ui.input(|i| i.viewport().close_requested()) && !self.quitting && !tunnels.is_empty() {
            ui.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            // La question doit être vue, même fenêtre réduite.
            self.window.show();
            self.closing = true;
        }
        if !self.closing {
            return;
        }
        let machines: usize = tunnels
            .iter()
            .map(|(_, tunnel)| match tunnel.role {
                Role::Host => tunnel
                    .peers
                    .iter()
                    .filter(|peer| peer.status == PeerStatus::Connected)
                    .count(),
                Role::Guest => usize::from(tunnel.status == Status::Connected),
            })
            .sum();
        let t = self.lang.texts();
        let can_hide = self.can_hide();
        let (mut quit, mut hide, mut cancel) = (false, false, false);
        let modal = egui::Modal::new(egui::Id::unique("quit")).show(ui.ctx(), |ui| {
            ui.label(RichText::new(t.quit_question).strong());
            ui.label(format!("{} : {}", t.active, tunnels.len()));
            ui.label(format!("{} : {machines}", t.connected_machines));
            ui.horizontal_wrapped(|ui| {
                quit = ui.button(t.quit).clicked();
                hide = can_hide && ui.button(t.to_tray).clicked();
                cancel = ui.button(t.cancel).clicked();
            });
        });
        if quit {
            self.quitting = true;
            ui.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        if hide {
            self.hide();
        }
        if quit || hide || cancel || modal.should_close() {
            self.closing = false;
        }
    }
}

/// Ouvre un dossier ou une adresse avec le programme du bureau.
fn open(target: impl AsRef<std::ffi::OsStr>) -> std::io::Result<()> {
    let opener = if cfg!(windows) {
        "explorer"
    } else {
        "xdg-open"
    };
    std::process::Command::new(opener)
        .arg(target)
        .spawn()
        .map(drop)
}

fn numbers(manager: &Manager) -> Vec<u64> {
    manager
        .snapshots()
        .into_iter()
        .map(|(number, _)| number)
        .collect()
}

/// Les onglets et, à droite, l'ajout d'un profil.
fn tabs(
    ui: &mut egui::Ui,
    lang: Lang,
    tab: &mut Tab,
    count: usize,
    profiles: &mut profiles::State,
) {
    let t = lang.texts();
    ui.horizontal(|ui| {
        theme::tab(ui, tab, Tab::Join, &format!("➡  {}", t.join_tab));
        theme::tab(
            ui,
            tab,
            Tab::Tunnels,
            &format!("📡  {} ({count})", t.active),
        );
        theme::tab(ui, tab, Tab::Profiles, &format!("📋  {}", t.profiles));
        theme::tab(ui, tab, Tab::Options, &format!("⚙  {}", t.options));
        if *tab == Tab::Profiles {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button(t.new_profile).clicked() {
                    profiles.add();
                }
            });
        }
    });
}

fn join_card(
    ui: &mut egui::Ui,
    lang: Lang,
    manager: &mut Manager,
    code: &mut String,
    machine_name: &mut String,
    notice: &mut Option<Failure>,
) {
    let t = lang.texts();
    theme::card(ui, |ui| {
        theme::title(ui, "➡", t.join_title);
        let field = ui.add(theme::field(code, t.code_placeholder));
        ui.add_space(8.0);
        let has_code = !code.trim().is_empty();
        let submitted = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        let clicked = theme::button(ui, has_code, theme::primary(t.join_button)).clicked();
        if has_code && (clicked || submitted) {
            match parse_code(code) {
                Ok(parsed) => {
                    manager.join(parsed, None);
                    code.clear();
                    *notice = None;
                }
                Err(error) => *notice = Some(Failure::from(&error)),
            }
        }
        ui.add_space(10.0);
        theme::hint(ui, t.machine_name);
        if ui.add(theme::field(machine_name, "PC")).lost_focus()
            && let Err(error) = manager.store().set_machine_name(machine_name)
        {
            *notice = Some(Failure::from(&anyhow::Error::from(error)));
        }
    });
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.confirm_close(ui);
        match self.hide_after {
            Some(0) => {
                self.hide_after = None;
                self.hide();
            }
            Some(frames) => {
                self.hide_after = Some(frames - 1);
                ui.request_repaint();
            }
            None => {}
        }
        let update = self
            .updates
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone();
        let can_hide = self.can_hide();
        let mut hide = false;
        let Some(manager) = &mut self.manager else {
            return;
        };
        // Les durées et les mesures avancent sans événement.
        ui.ctx().request_repaint_after(Duration::from_secs(1));
        egui::CentralPanel::default()
            .frame(theme::background())
            .show(ui, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    let t = self.lang.texts();
                    let changed = theme::header(ui, &mut self.lang, |ui| {
                        if ui.button(t.log).on_hover_text(LOG_FILE).clicked()
                            && let Err(error) = open(manager.store().root())
                        {
                            self.notice = Some(Failure::from(&anyhow::Error::from(error)));
                        }
                        hide = can_hide && ui.button("—").on_hover_text(t.to_tray).clicked();
                    });
                    if changed {
                        // Sans écriture possible, le choix vaut pour cette fois.
                        self.lang.save().ok();
                        #[cfg(windows)]
                        if let Some(tray) = &self.tray {
                            tray.set_texts(self.lang.texts());
                        }
                    }
                    theme::stretched(ui, |ui| {
                        if let Some(notice) = &self.notice {
                            theme::notice(ui, &notice.text(self.lang));
                            ui.add_space(12.0);
                        }
                        if let Some(version) = &update {
                            ui.horizontal(|ui| {
                                ui.label(format!("⬆  {} : v{version}", t.update_available));
                                if ui.button(t.download).clicked()
                                    && let Err(error) = open(update::DOWNLOAD)
                                {
                                    self.notice = Some(Failure::from(&anyhow::Error::from(error)));
                                }
                            });
                            ui.add_space(8.0);
                        }
                        let before = numbers(manager);
                        let count = before.len();
                        tabs(ui, self.lang, &mut self.tab, count, &mut self.profiles);
                        ui.separator();
                        ui.add_space(8.0);
                        match self.tab {
                            Tab::Tunnels => self.dashboard.show(ui, self.lang, manager),
                            Tab::Profiles => {
                                self.profiles.show(ui, self.lang, manager, &mut self.notice);
                            }
                            Tab::Options => {
                                let confirmed = options::show(
                                    ui,
                                    self.lang,
                                    &mut self.options,
                                    manager,
                                    &mut self.notice,
                                );
                                if let Some(keep_profiles) = confirmed {
                                    self.uninstall.set(Some(keep_profiles));
                                    // Les tunnels sont coupés sans autre question.
                                    self.quitting = true;
                                    ui.send_viewport_cmd(egui::ViewportCommand::Close);
                                }
                            }
                            Tab::Join => join_card(
                                ui,
                                self.lang,
                                manager,
                                &mut self.code_input,
                                &mut self.machine_name,
                                &mut self.notice,
                            ),
                        }
                        // Un tunnel vient d'être lancé : on le montre, déplié.
                        let new = numbers(manager).into_iter().find(|n| !before.contains(n));
                        if let Some(number) = new {
                            self.dashboard.expand(number);
                            self.tab = Tab::Tunnels;
                        }
                    });
                });
            });
        if hide {
            self.hide();
        }
    }

    /// Ferme proprement les connexions pour que les autres soient prévenus.
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if let Some(manager) = self.manager.take() {
            self.runtime.block_on(Manager::shutdown(manager));
        }
    }
}
