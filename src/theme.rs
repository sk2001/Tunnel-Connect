//! Style « moderne épuré » de la fenêtre : couleurs et éléments réutilisés.

use eframe::egui::{
    self, Align, Button, Color32, CornerRadius, Frame, Layout, Margin, RichText, Stroke, TextEdit,
    Ui, vec2,
};
use tunnel_connect::i18n::Lang;

const BACKGROUND: Color32 = Color32::from_rgb(0x0f, 0x17, 0x2a);
const CARD: Color32 = Color32::from_rgb(0x1e, 0x29, 0x3b);
const BORDER: Color32 = Color32::from_rgb(0x33, 0x41, 0x55);
const TEXT: Color32 = Color32::from_rgb(0xf1, 0xf5, 0xf9);
const MUTED: Color32 = Color32::from_rgb(0x94, 0xa3, 0xb8);
const ACCENT: Color32 = Color32::from_rgb(0x38, 0xbd, 0xf8);
const ON_ACCENT: Color32 = Color32::from_rgb(0x04, 0x24, 0x3a);
pub const ONLINE: Color32 = Color32::from_rgb(0x4a, 0xde, 0x80);
pub const WAITING: Color32 = Color32::from_rgb(0xfb, 0xbf, 0x24);

const RADIUS: CornerRadius = CornerRadius::same(10);
const BUTTON_HEIGHT: f32 = 38.0;

pub fn apply(ctx: &egui::Context) {
    ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(|style| {
        let visuals = &mut style.visuals;
        visuals.override_text_color = Some(TEXT);
        visuals.panel_fill = BACKGROUND;
        // Fond des champs de saisie.
        visuals.extreme_bg_color = BACKGROUND;
        visuals.selection.bg_fill = ACCENT.gamma_multiply(0.35);
        visuals.selection.stroke = Stroke::new(1.0, ACCENT);
        for widget in [
            &mut visuals.widgets.inactive,
            &mut visuals.widgets.hovered,
            &mut visuals.widgets.active,
        ] {
            widget.corner_radius = RADIUS;
        }
        style.spacing.button_padding = vec2(14.0, 8.0);
    });
}

pub fn background() -> Frame {
    Frame::new().fill(BACKGROUND).inner_margin(Margin::same(20))
}

/// Titre et sélecteur de langue. Renvoie `true` si la langue a changé.
pub fn header(ui: &mut Ui, lang: &mut Lang) -> bool {
    let before = *lang;
    ui.horizontal(|ui| {
        let (badge, _) = ui.allocate_exact_size(vec2(36.0, 36.0), egui::Sense::hover());
        ui.painter().rect_filled(badge, RADIUS, ACCENT);
        ui.painter().text(
            badge.center(),
            egui::Align2::CENTER_CENTER,
            "D2",
            egui::FontId::proportional(17.0),
            ON_ACCENT,
        );
        ui.label(RichText::new("Tunnel-Connect").size(24.0).strong());
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.selectable_value(lang, Lang::Fr, "FR");
            ui.selectable_value(lang, Lang::En, "EN");
        });
    });
    hint(ui, lang.texts().tagline);
    ui.add_space(18.0);
    *lang != before
}

pub fn card(ui: &mut Ui, content: impl FnOnce(&mut Ui)) {
    Frame::new()
        .fill(CARD)
        .corner_radius(CornerRadius::same(14))
        .inner_margin(Margin::same(16))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            stretched(ui, content);
        });
}

/// Aligne à gauche en étirant les boutons sur toute la largeur.
pub fn stretched(ui: &mut Ui, content: impl FnOnce(&mut Ui)) {
    ui.with_layout(
        Layout::top_down(Align::Min).with_cross_justify(true),
        content,
    );
}

/// Ajoute un bouton pleine largeur, au libellé centré.
pub fn button(ui: &mut Ui, enabled: bool, button: Button<'_>) -> egui::Response {
    ui.vertical_centered_justified(|ui| ui.add_enabled(enabled, button))
        .inner
}

pub fn title(ui: &mut Ui, icon: &str, text: &str) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(icon).size(17.0).color(ACCENT));
        ui.label(RichText::new(text).size(17.0).strong());
    });
}

pub fn hint(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).size(12.5).color(MUTED));
}

/// Pastille de couleur suivie d'un libellé.
pub fn status(ui: &mut Ui, color: Color32, text: &str) {
    ui.horizontal(|ui| {
        let (dot, _) = ui.allocate_exact_size(vec2(10.0, 10.0), egui::Sense::hover());
        ui.painter().circle_filled(dot.center(), 5.0, color);
        ui.label(RichText::new(text).strong());
    });
}

/// Valeur à recopier (code ou adresse).
pub fn code_box(ui: &mut Ui, value: &str) {
    Frame::new()
        .fill(BACKGROUND)
        .corner_radius(RADIUS)
        .inner_margin(Margin::same(10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let text = RichText::new(value).monospace().color(ACCENT);
            ui.add(egui::Label::new(text).wrap());
        });
}

pub fn notice(ui: &mut Ui, text: &str) {
    Frame::new()
        .stroke(Stroke::new(1.0, WAITING))
        .corner_radius(RADIUS)
        .inner_margin(Margin::same(10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(text).color(WAITING));
        });
}

pub fn field<'a>(value: &'a mut String, hint: &'a str) -> TextEdit<'a> {
    TextEdit::singleline(value)
        .hint_text(RichText::new(hint).color(MUTED))
        .margin(Margin::symmetric(10, 9))
        .desired_width(f32::INFINITY)
}

/// Bouton principal, plein.
pub fn primary(text: &str) -> Button<'_> {
    wide(Button::new(RichText::new(text).strong().color(ON_ACCENT))).fill(ACCENT)
}

/// Bouton secondaire, à contour.
pub fn secondary(text: &str) -> Button<'_> {
    wide(Button::new(RichText::new(text).color(ACCENT)))
        .fill(Color32::TRANSPARENT)
        .stroke(Stroke::new(1.0, BORDER))
}

fn wide(button: Button<'_>) -> Button<'_> {
    button
        .corner_radius(RADIUS)
        .min_size(vec2(0.0, BUTTON_HEIGHT))
}
