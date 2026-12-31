//! Les réglages de l'application.

use eframe::egui::{self, RichText, Ui};
use tunnel_connect::{
    Manager,
    i18n::{Failure, Lang},
};

use super::theme;

#[derive(Default)]
pub struct State {
    /// Désinstallation à confirmer : faut-il garder les profils ?
    uninstalling: Option<bool>,
    /// Adresse en cours de saisie ; `None` tant qu'elle n'est pas modifiée.
    relay: Option<String>,
}

/// Une fois la désinstallation confirmée, dit s'il faut garder les profils.
pub fn show(
    ui: &mut Ui,
    lang: Lang,
    state: &mut State,
    manager: &Manager,
    notice: &mut Option<Failure>,
) -> Option<bool> {
    let t = lang.texts();
    theme::card(ui, |ui| {
        theme::title(ui, "⚙", t.options);
        let mut settings = manager.store().settings();
        let before = settings.clone();
        #[cfg(windows)]
        {
            ui.checkbox(&mut settings.notify, t.notify);
            let mut at_login = crate::desktop::starts_at_login();
            if ui.checkbox(&mut at_login, t.start_with_system).changed()
                && let Err(error) = crate::desktop::set_start_at_login(at_login)
            {
                *notice = Some(Failure::from(&error));
            }
        }
        ui.checkbox(&mut settings.check_updates, t.check_updates);
        if settings != before
            && let Err(error) = manager.store().save_settings(settings)
        {
            *notice = Some(Failure::from(&error));
        }
        ui.add_space(12.0);
        relay_field(ui, lang, state, manager, notice);
        ui.add_space(12.0);
        if ui.button(format!("{}…", t.uninstall)).clicked() {
            state.uninstalling = Some(false);
        }
    });
    confirm_uninstall(ui, lang, state)
}

fn relay_field(
    ui: &mut Ui,
    lang: Lang,
    state: &mut State,
    manager: &Manager,
    notice: &mut Option<Failure>,
) {
    let t = lang.texts();
    let saved = manager.store().settings().relay.unwrap_or_default();
    let mut text = state.relay.clone().unwrap_or_else(|| saved.clone());
    ui.label(t.relay_server);
    if ui
        .add(theme::field(&mut text, "https://relay.example.com"))
        .changed()
    {
        state.relay = Some(text.clone());
    }
    theme::hint(ui, t.relay_hint);
    let changed = text.trim() != saved;
    if ui.add_enabled(changed, egui::Button::new(t.save)).clicked() {
        match manager.store().set_relay(&text) {
            Ok(()) => {
                state.relay = None;
                *notice = None;
            }
            Err(error) => *notice = Some(Failure::from(&error)),
        }
    }
}

fn confirm_uninstall(ui: &mut Ui, lang: Lang, state: &mut State) -> Option<bool> {
    let keep_profiles = state.uninstalling.as_mut()?;
    let t = lang.texts();
    let (mut confirmed, mut cancelled) = (false, false);
    let modal = egui::Modal::new(egui::Id::unique("uninstall")).show(ui.ctx(), |ui| {
        ui.set_max_width(360.0);
        ui.label(RichText::new(t.uninstall_question).strong());
        ui.label(t.uninstall_detail);
        ui.checkbox(keep_profiles, t.keep_profiles);
        ui.horizontal(|ui| {
            confirmed = ui.button(t.uninstall).clicked();
            cancelled = ui.button(t.cancel).clicked();
        });
    });
    let keep = *keep_profiles;
    if confirmed || cancelled || modal.should_close() {
        state.uninstalling = None;
    }
    confirmed.then_some(keep)
}
