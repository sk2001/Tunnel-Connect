//! Fenêtre de tunnel-connect.

// Sans console derrière la fenêtre dans la version finale.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod ui;

use std::sync::Arc;

use eframe::egui;
use tokio::runtime::Runtime;
use tunnel_connect::{Manager, Network, profile::Store};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let runtime = Runtime::new()?;
    let store = Store::open()?;
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([760.0, 720.0])
            .with_min_inner_size([420.0, 480.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Tunnel-Connect",
        options,
        Box::new(|cc| {
            ui::theme::apply(&cc.egui_ctx);
            let context = cc.egui_ctx.clone();
            let manager = Manager::new(
                runtime.handle().clone(),
                store,
                Network::Public,
                Arc::new(move || context.request_repaint()),
            );
            Ok(Box::new(ui::App::new(runtime, manager)))
        }),
    )?;
    Ok(())
}
