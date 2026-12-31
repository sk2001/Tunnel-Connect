//! Fenêtre de tunnel-connect.

// Sans console derrière la fenêtre dans la version finale.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod desktop;
mod ui;

use std::sync::Arc;

use eframe::egui;
use tokio::runtime::Runtime;
use tunnel_connect::{Instance, Manager, Network, i18n::Lang, profile::Store};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let store = Store::open()?;
    let Some(instance) = Instance::acquire(store.root())? else {
        // Une copie tourne déjà : on lui demande de se montrer.
        #[cfg(windows)]
        desktop::allow_foreground();
        if !Instance::signal(store.root()) {
            already_running()?;
        }
        return Ok(());
    };
    let runtime = Runtime::new()?;
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/tunnel-connect.png"))?;
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([760.0, 720.0])
            .with_min_inner_size([420.0, 480.0])
            .with_icon(icon.clone()),
        ..Default::default()
    };
    eframe::run_native(
        "Tunnel-Connect",
        options,
        Box::new(|cc| {
            ui::theme::apply(&cc.egui_ctx);
            let context = cc.egui_ctx.clone();
            let window = desktop::Window::new(cc);
            let asked = window.clone();
            // Sans cet appel, une deuxième copie explique seulement pourquoi
            // elle ne s'ouvre pas.
            if let Err(error) = instance.listen(move || asked.show()) {
                store.log(&format!("instance: {error}"));
            }
            let manager = Manager::new(
                runtime.handle().clone(),
                store,
                Network::Public,
                Arc::new(move || context.request_repaint()),
            );
            Ok(Box::new(ui::App::new(runtime, manager, window, &icon)))
        }),
    )?;
    Ok(())
}

/// Quand la copie qui tourne n'a pas de fenêtre à montrer (version console).
fn already_running() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([420.0, 120.0])
            .with_resizable(false),
        ..Default::default()
    };
    let text = Lang::load().texts().already_running;
    eframe::run_ui_native("Tunnel-Connect", options, move |ui, _frame| {
        egui::CentralPanel::default().show(ui, |ui| ui.label(text));
    })
}
