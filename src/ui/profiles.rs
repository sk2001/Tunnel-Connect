//! La liste des profils et leur édition.

use eframe::egui::{self, RichText, TextEdit, Ui};
use tunnel_connect::{
    Manager,
    i18n::{Failure, Lang, Texts},
    parse_code,
    profile::{PortSpec, Profile},
};

use super::theme;

#[derive(Default)]
pub struct State {
    editor: Option<Editor>,
    /// Profil dont la suppression attend une confirmation.
    deleting: Option<String>,
}

#[derive(Default)]
struct Editor {
    /// Vide pour un nouveau profil.
    id: Option<String>,
    name: String,
    ports: String,
    code: String,
    autostart: bool,
    /// Profil client existant : il garde un code et ne devient pas hôte.
    joined: bool,
}

impl Editor {
    fn profile(&self) -> anyhow::Result<Profile> {
        let ports = self
            .ports
            .lines()
            .filter(|line| !line.trim().is_empty())
            .map(str::parse::<PortSpec>)
            .collect::<anyhow::Result<_>>()?;
        let code = self.code.trim();
        if self.joined || !code.is_empty() {
            parse_code(code)?;
        }
        let profile = Profile {
            name: self.name.trim().to_owned(),
            ports,
            code: (!code.is_empty()).then(|| code.to_owned()),
            autostart: self.autostart && code.is_empty(),
        };
        profile.validate()?;
        Ok(profile)
    }
}

impl State {
    /// Ouvre l'éditeur d'un nouveau profil.
    pub fn add(&mut self) {
        self.editor = Some(Editor::default());
    }

    pub fn show(
        &mut self,
        ui: &mut Ui,
        lang: Lang,
        manager: &mut Manager,
        notice: &mut Option<Failure>,
    ) {
        let t = lang.texts();
        if self.editor.is_some() {
            theme::card(ui, |ui| self.edit(ui, lang, manager, notice));
            ui.add_space(8.0);
        }
        // Relus à chaque dessin : les fichiers peuvent être modifiés à la main.
        let profiles = manager.store().profiles();
        if profiles.is_empty() {
            theme::hint(ui, t.no_profile);
        }
        // Les profils que l'on héberge, puis ceux que l'on rejoint.
        let (joined, hosted): (Vec<_>, Vec<_>) = profiles
            .into_iter()
            .partition(|(_, profile)| profile.as_ref().is_ok_and(|profile| profile.code.is_some()));
        for (title, group) in [(t.hosted_profiles, hosted), (t.joined_profiles, joined)] {
            if group.is_empty() {
                continue;
            }
            ui.add_space(6.0);
            ui.label(RichText::new(title).strong());
            for (id, profile) in group {
                ui.add_space(4.0);
                ui.push_id(&id, |ui| {
                    theme::row(ui, |ui| match &profile {
                        Ok(profile) => self.profile(ui, t, manager, notice, &id, profile),
                        Err(error) => theme::notice(ui, &Failure::from(error).text(lang)),
                    });
                });
            }
        }
        self.confirm_delete(ui, t, manager, notice);
    }

    /// Une ligne : les boutons à droite, le nom et les ports dans la place restante.
    fn profile(
        &mut self,
        ui: &mut Ui,
        t: &Texts,
        manager: &mut Manager,
        notice: &mut Option<Failure>,
        id: &str,
        profile: &Profile,
    ) {
        let ports: Vec<_> = profile.ports.iter().map(ToString::to_string).collect();
        let hosted = manager.is_hosted(id);
        egui::Sides::new().shrink_left().truncate().show(
            ui,
            |ui| {
                ui.label(RichText::new(&profile.name).strong());
                theme::hint(ui, &ports.join("  "));
                if profile.autostart {
                    theme::hint(ui, t.autostart_mark);
                }
            },
            // De droite à gauche.
            |ui| {
                if ui
                    .add_enabled(!hosted, egui::Button::new(t.delete))
                    .clicked()
                {
                    self.deleting = Some(id.to_owned());
                }
                if ui.button(t.edit).clicked() {
                    self.editor = Some(Editor {
                        id: Some(id.to_owned()),
                        name: profile.name.clone(),
                        ports: ports.join("\n"),
                        code: profile.code.clone().unwrap_or_default(),
                        autostart: profile.autostart,
                        joined: profile.code.is_some(),
                    });
                }
                match &profile.code {
                    Some(code) => {
                        if ui.button(t.join_button).clicked() {
                            match parse_code(code) {
                                Ok(code) => {
                                    manager.join(code, Some(id.to_owned()));
                                    *notice = None;
                                }
                                Err(error) => *notice = Some(Failure::from(&error)),
                            }
                        }
                    }
                    None => {
                        if ui
                            .add_enabled(!hosted, egui::Button::new(t.host_button))
                            .clicked()
                        {
                            *notice = manager.host(id).err().map(|e| Failure::from(&e));
                        }
                    }
                }
            },
        );
    }

    fn edit(
        &mut self,
        ui: &mut Ui,
        lang: Lang,
        manager: &mut Manager,
        notice: &mut Option<Failure>,
    ) {
        let t = lang.texts();
        let Some(editor) = &mut self.editor else {
            return;
        };
        theme::hint(ui, t.name);
        ui.add(theme::field(&mut editor.name, t.name));
        theme::hint(ui, t.ports);
        ui.add(
            TextEdit::multiline(&mut editor.ports)
                .hint_text(t.ports_hint)
                .desired_rows(3)
                .desired_width(f32::INFINITY),
        );
        // Un profil hôte existant n'a pas de code à saisir.
        if editor.id.is_none() || editor.joined {
            theme::hint(
                ui,
                if editor.joined {
                    t.host_code
                } else {
                    t.optional_code
                },
            );
            ui.add(theme::field(&mut editor.code, t.code_placeholder));
        }
        // Seul un profil que l'on héberge peut démarrer tout seul.
        if !editor.joined && editor.code.trim().is_empty() {
            ui.checkbox(&mut editor.autostart, t.autostart);
        }
        let profile = editor.profile();
        if let Err(error) = &profile {
            theme::hint(ui, &Failure::from(error).text(lang));
        }
        let (mut save, mut cancel) = (false, false);
        ui.horizontal(|ui| {
            save = ui
                .add_enabled(profile.is_ok(), egui::Button::new(t.save))
                .clicked();
            cancel = ui.button(t.cancel).clicked();
        });
        if save && let Ok(profile) = profile {
            let store = manager.store();
            let result = match &editor.id {
                Some(id) => store.save(id, &profile),
                None => store.create(&profile).map(drop),
            };
            *notice = result.err().map(|e| Failure::from(&e));
            if notice.is_none() {
                self.editor = None;
            }
        }
        if cancel {
            self.editor = None;
        }
    }

    fn confirm_delete(
        &mut self,
        ui: &mut Ui,
        t: &Texts,
        manager: &mut Manager,
        notice: &mut Option<Failure>,
    ) {
        let Some(id) = &self.deleting else { return };
        let (mut confirmed, mut cancelled) = (false, false);
        let modal = egui::Modal::new(egui::Id::unique("delete")).show(ui.ctx(), |ui| {
            ui.label(RichText::new(t.confirm_delete).strong());
            ui.label(id.as_str());
            ui.horizontal(|ui| {
                confirmed = ui.button(t.delete).clicked();
                cancelled = ui.button(t.cancel).clicked();
            });
        });
        if confirmed && let Err(error) = manager.store().delete(id) {
            *notice = Some(Failure::from(&anyhow::Error::from(error)));
        }
        if confirmed || cancelled || modal.should_close() {
            self.deleting = None;
        }
    }
}
