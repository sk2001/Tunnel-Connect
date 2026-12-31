//! Fenêtre de tunnel-connect.

// Sans console derrière la fenêtre dans la version finale.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod desktop;
mod ui;
mod update;

use std::{cell::Cell, rc::Rc, sync::Arc};

use eframe::egui;
use tokio::runtime::Runtime;
use tunnel_connect::{Instance, Manager, Network, i18n::Lang, profile::Store};

const IMAGE: &[u8] = include_bytes!("../assets/tunnel-connect.png");

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Lancement à l'ouverture de la session : la fenêtre reste cachée.
    let minimized = std::env::args().any(|arg| arg == "--minimized");
    let store = Store::open()?;
    let Some(instance) = Instance::acquire(store.root())? else {
        if minimized {
            return Ok(());
        }
        // Une copie tourne déjà : on lui demande de se montrer.
        #[cfg(windows)]
        desktop::allow_foreground();
        if !Instance::signal(store.root()) {
            // La copie qui tourne n'a pas de fenêtre (version console).
            message(Lang::load().texts().already_running.to_owned())?;
        }
        return Ok(());
    };
    let runtime = Runtime::new()?;
    let icon = eframe::icon_data::from_png_bytes(IMAGE)?;
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([760.0, 720.0])
            .with_min_inner_size([420.0, 480.0])
            .with_active(!minimized)
            .with_icon(icon.clone()),
        ..Default::default()
    };
    let uninstall = Rc::new(Cell::new(None));
    let asked_to_uninstall = uninstall.clone();
    let root = store.root().to_owned();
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
            let updates = update::Found::default();
            if store.settings().check_updates {
                update::check(runtime.handle(), updates.clone(), context.clone());
            }
            #[cfg(windows)]
            let notifications = notifications(&store, window.clone());
            #[allow(unused_mut)]
            let mut manager = Manager::new(
                runtime.handle().clone(),
                store,
                Network::Public,
                Arc::new(move || context.request_repaint()),
            );
            #[cfg(windows)]
            if let Some(arrived) = notifications {
                manager.on_arrival(arrived);
            }
            Ok(Box::new(ui::App::new(
                runtime,
                manager,
                window,
                &icon,
                updates,
                minimized,
                asked_to_uninstall,
            )))
        }),
    )?;
    // L'application est fermée : plus rien n'écrit dans le dossier.
    if let Some(keep_profiles) = uninstall.get() {
        let t = Lang::load().texts();
        let program = std::env::current_exe()?.display().to_string();
        let text = match instance.uninstall(keep_profiles) {
            Ok(()) if root.exists() => format!(
                "{}\n{program}\n\n{} {}",
                t.uninstalled,
                t.uninstall_left,
                root.display()
            ),
            Ok(()) => format!("{}\n{program}", t.uninstalled),
            Err(error) => format!("{} {error:#}", t.cli_error),
        };
        message(text)?;
    }
    Ok(())
}

/// Prévient quand une machine se connecte et que la fenêtre n'est pas devant.
#[cfg(windows)]
fn notifications(store: &Store, window: desktop::Window) -> Option<tunnel_connect::Arrivals> {
    let notifier = desktop::Notifier::register(store.root(), IMAGE)
        .map_err(|error| store.log(&format!("notifications: {error}")))
        .ok()?;
    let store = store.clone();
    Some(Arc::new(move |tunnel: &str, machine: &str| {
        if !store.settings().notify || window.is_foreground() {
            return;
        }
        let title = Lang::load().texts().machine_arrived;
        if let Err(error) = notifier.show(title, &format!("{machine} → {tunnel}")) {
            store.log(&format!("notifications: {error}"));
        }
    }))
}

/// Une petite fenêtre qui affiche seulement un message.
fn message(text: String) -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([460.0, 160.0])
            .with_resizable(false),
        ..Default::default()
    };
    eframe::run_ui_native("Tunnel-Connect", options, move |ui, _frame| {
        egui::CentralPanel::default().show(ui, |ui| ui.label(&text));
    })
}
