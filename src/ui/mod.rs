//! La fenêtre : tunnels actifs, profils et connexion par code.

mod dashboard;
mod profiles;
pub mod theme;

use std::time::Duration;

use eframe::egui;
use tokio::runtime::Runtime;
use tunnel_connect::{
    Manager,
    i18n::{Failure, Lang},
    parse_code,
};

#[derive(Clone, Copy, Default, PartialEq)]
enum Tab {
    #[default]
    Tunnels,
    Profiles,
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
    code_input: String,
    machine_name: String,
}

impl App {
    pub fn new(runtime: Runtime, manager: Manager) -> Self {
        let machine_name = manager.store().machine_name();
        // Sans tunnel au démarrage, les profils sont le point de départ.
        let tab = if manager.store().profiles().is_empty() {
            Tab::Tunnels
        } else {
            Tab::Profiles
        };
        Self {
            tab,
            runtime,
            manager: Some(manager),
            lang: Lang::load(),
            notice: None,
            dashboard: dashboard::State::default(),
            profiles: profiles::State::default(),
            code_input: String::new(),
            machine_name,
        }
    }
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
        let Some(manager) = &mut self.manager else {
            return;
        };
        // Les durées et les mesures avancent sans événement.
        ui.ctx().request_repaint_after(Duration::from_secs(1));
        egui::CentralPanel::default()
            .frame(theme::background())
            .show(ui, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    if theme::header(ui, &mut self.lang) {
                        // Sans écriture possible, le choix vaut pour cette fois.
                        self.lang.save().ok();
                    }
                    theme::stretched(ui, |ui| {
                        if let Some(notice) = &self.notice {
                            theme::notice(ui, &notice.text(self.lang));
                            ui.add_space(12.0);
                        }
                        let t = self.lang.texts();
                        let count = manager.snapshots().len();
                        ui.horizontal(|ui| {
                            let tunnels = format!("📡  {} ({count})", t.active);
                            theme::tab(ui, &mut self.tab, Tab::Tunnels, &tunnels);
                            let profiles = format!("📋  {}", t.profiles);
                            theme::tab(ui, &mut self.tab, Tab::Profiles, &profiles);
                        });
                        ui.separator();
                        ui.add_space(8.0);
                        match self.tab {
                            Tab::Tunnels => {
                                self.dashboard.show(ui, self.lang, manager);
                                ui.add_space(18.0);
                                join_card(
                                    ui,
                                    self.lang,
                                    manager,
                                    &mut self.code_input,
                                    &mut self.machine_name,
                                    &mut self.notice,
                                );
                            }
                            Tab::Profiles => {
                                self.profiles.show(ui, self.lang, manager, &mut self.notice);
                                // Un tunnel vient d'être lancé : on le montre.
                                if manager.snapshots().len() > count {
                                    self.tab = Tab::Tunnels;
                                }
                            }
                        }
                    });
                });
            });
    }

    /// Ferme proprement les connexions pour que les autres soient prévenus.
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if let Some(manager) = self.manager.take() {
            self.runtime.block_on(Manager::shutdown(manager));
        }
    }
}
