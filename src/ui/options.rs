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
        let before = settings;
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
        if ui.button(format!("{}…", t.uninstall)).clicked() {
            state.uninstalling = Some(false);
        }
    });
    confirm_uninstall(ui, lang, state)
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
