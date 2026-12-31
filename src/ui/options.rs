//! Les réglages de l'application.

use eframe::egui::Ui;
use tunnel_connect::{
    Manager,
    i18n::{Failure, Lang},
};

use super::theme;

pub fn show(ui: &mut Ui, lang: Lang, manager: &Manager, notice: &mut Option<Failure>) {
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
    });
}
