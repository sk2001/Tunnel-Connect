//! Les tunnels actifs.

use std::{
    collections::{HashMap, HashSet},
    time::Duration,
};

use eframe::egui::{self, Align, Grid, Layout, RichText, Ui};
use tunnel_connect::{
    Command, Manager, Path, Peer, PeerStatus, Role, Snapshot, Status, Traffic,
    i18n::{Failure, Lang, Texts},
    parse_code,
};

use super::theme;

#[derive(Default)]
pub struct State {
    /// Tunnels dont le détail est affiché.
    expanded: HashSet<u64>,
    /// Codes en cours de modification, par tunnel.
    editing: HashMap<u64, String>,
    ban: Option<Ban>,
}

struct Ban {
    tunnel: u64,
    id: String,
    name: String,
    renew: bool,
}

impl State {
    /// Affiche le détail de ce tunnel.
    pub fn expand(&mut self, number: u64) {
        self.expanded.insert(number);
    }

    pub fn show(&mut self, ui: &mut Ui, lang: Lang, manager: &mut Manager) {
        let t = lang.texts();
        let snapshots = manager.snapshots();
        if snapshots.is_empty() {
            theme::hint(ui, t.no_tunnel);
        }
        for (number, snapshot) in snapshots {
            ui.add_space(8.0);
            ui.push_id(number, |ui| {
                theme::card(ui, |ui| {
                    self.header(ui, t, number, &snapshot);
                    if self.expanded.contains(&number) {
                        ui.separator();
                        self.tunnel(ui, lang, manager, number, &snapshot);
                    }
                });
            });
        }
        self.confirm_ban(ui, t, manager);
    }

    /// La ligne de la liste : le nom à gauche, l'état tout à droite.
    fn header(&mut self, ui: &mut Ui, t: &Texts, number: u64, snapshot: &Snapshot) {
        let role = match snapshot.role {
            Role::Host => t.role_host,
            Role::Guest => t.role_guest,
        };
        ui.horizontal(|ui| {
            let open = self.expanded.contains(&number);
            let arrow = if open { "▼" } else { "▶" };
            let name = format!("{arrow}  {} — {role}", snapshot.title);
            let name = RichText::new(name).size(16.0).strong();
            if ui.selectable_label(false, name).clicked() && !self.expanded.remove(&number) {
                self.expanded.insert(number);
            }
            // Un avertissement reste signalé quand le détail est replié.
            if let Some(notice) = &snapshot.notice {
                ui.colored_label(theme::WAITING, "⚠")
                    .on_hover_text(notice.text(Lang::load()));
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let (color, status) = status(t, snapshot.status);
                ui.label(RichText::new(status).strong().color(color));
                if snapshot.role == Role::Host {
                    let connected = snapshot
                        .peers
                        .iter()
                        .filter(|peer| peer.status == PeerStatus::Connected)
                        .count();
                    ui.label(format!("({connected}/{})", snapshot.peers.len()))
                        .on_hover_text(t.count_hint);
                }
            });
        });
    }

    fn tunnel(
        &mut self,
        ui: &mut Ui,
        lang: Lang,
        manager: &mut Manager,
        number: u64,
        snapshot: &Snapshot,
    ) {
        let t = lang.texts();
        if !snapshot.ports.is_empty() {
            let ports: Vec<_> = snapshot.ports.iter().map(ToString::to_string).collect();
            theme::hint(ui, &ports.join("   "));
        }
        if let Some(notice) = &snapshot.notice {
            theme::notice(ui, &notice.text(lang));
        }

        if let Some(code) = &snapshot.code {
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(t.code);
                let short: String = code.chars().take(16).collect();
                ui.monospace(format!("{short}…")).on_hover_text(code);
                if ui.button(t.copy).clicked() {
                    ui.copy_text(code.clone());
                }
                match snapshot.role {
                    Role::Host => {
                        if ui.button(t.renew).on_hover_text(t.renew_hint).clicked() {
                            manager.command(number, Command::Renew);
                        }
                    }
                    Role::Guest => {
                        if ui.button(t.change_code).clicked() {
                            self.editing.insert(number, String::new());
                        }
                    }
                }
            });
            if snapshot.role == Role::Host {
                theme::hint(ui, t.share_hint);
            }
        }
        self.code_editor(ui, t, manager, number);

        match snapshot.role {
            Role::Host => {
                ui.add_space(8.0);
                self.machines(ui, t, manager, number, snapshot);
            }
            Role::Guest => guest_link(ui, t, snapshot),
        }

        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if snapshot.role == Role::Guest {
                let lost = matches!(
                    snapshot.status,
                    Status::Kicked | Status::Banned | Status::Reconnecting | Status::Failed
                );
                if lost && ui.button(t.reconnect).clicked() {
                    manager.command(number, Command::Reconnect);
                }
                if snapshot.profile.is_none()
                    && !snapshot.ports.is_empty()
                    && ui.button(t.save_profile).clicked()
                {
                    manager.command(number, Command::Save);
                }
            }
            if ui.button(t.stop).clicked() {
                self.editing.remove(&number);
                self.expanded.remove(&number);
                manager.command(number, Command::Stop);
            }
        });
    }

    fn code_editor(&mut self, ui: &mut Ui, t: &Texts, manager: &mut Manager, number: u64) {
        let Some(code) = self.editing.get_mut(&number) else {
            return;
        };
        ui.add(theme::field(code, t.code_placeholder));
        // Un code mal formé ne touche pas à la liaison.
        let parsed = parse_code(code);
        if let Err(error) = &parsed
            && !code.trim().is_empty()
        {
            theme::hint(ui, &Failure::from(error).text(Lang::load()));
        }
        let (mut apply, mut cancel) = (false, false);
        ui.horizontal(|ui| {
            apply = ui
                .add_enabled(parsed.is_ok(), egui::Button::new(t.apply))
                .clicked();
            cancel = ui.button(t.cancel).clicked();
        });
        if apply && let Ok(parsed) = parsed {
            manager.command(number, Command::ChangeCode(parsed));
        }
        if apply || cancel {
            self.editing.remove(&number);
        }
    }

    fn machines(
        &mut self,
        ui: &mut Ui,
        t: &Texts,
        manager: &mut Manager,
        number: u64,
        snapshot: &Snapshot,
    ) {
        ui.label(RichText::new(t.machines).strong());
        if snapshot.peers.is_empty() {
            theme::hint(ui, t.no_machine);
        } else {
            egui::ScrollArea::horizontal()
                .id_salt("peers")
                .show(ui, |ui| {
                    Grid::new("peers").striped(true).show(ui, |ui| {
                        for title in [
                            t.machine, t.status, t.path, t.latency, t.since, t.traffic, t.open,
                        ] {
                            theme::hint(ui, title);
                        }
                        ui.end_row();
                        for peer in &snapshot.peers {
                            self.machine(ui, t, manager, number, peer);
                            ui.end_row();
                        }
                    });
                });
        }
        if !snapshot.banned.is_empty() {
            ui.add_space(6.0);
            ui.label(RichText::new(t.banned_list).strong());
            for banned in &snapshot.banned {
                ui.horizontal(|ui| {
                    ui.label(machine_label(&banned.name, &banned.id))
                        .on_hover_text(&banned.id);
                    if ui.small_button(t.unban).clicked() {
                        manager.command(number, Command::Unban(banned.id.clone()));
                    }
                });
            }
        }
    }

    fn machine(&mut self, ui: &mut Ui, t: &Texts, manager: &mut Manager, number: u64, peer: &Peer) {
        ui.label(machine_label(&peer.name, &peer.id))
            .on_hover_text(&peer.id);
        let connected = peer.status == PeerStatus::Connected;
        let (color, status) = match peer.status {
            PeerStatus::Connected => (theme::ONLINE, t.connected),
            PeerStatus::Disconnected => (theme::WAITING, t.disconnected),
            PeerStatus::Kicked => (theme::WAITING, t.kicked),
            PeerStatus::Banned => (theme::WAITING, t.host_banned),
        };
        ui.colored_label(color, status);
        let traffic: Traffic = peer.traffic;
        ui.label(if connected {
            path(t, traffic.path)
        } else {
            "—"
        });
        ui.label(if connected {
            latency(traffic.latency)
        } else {
            "—".to_owned()
        });
        ui.label(duration(peer.since.elapsed()));
        if connected {
            ui.label(format!(
                "{} / {}",
                size(traffic.sent),
                size(traffic.received)
            ));
            ui.label(traffic.open.to_string());
        } else {
            ui.label("—");
            ui.label("—");
        }
        ui.horizontal(|ui| {
            if connected && ui.small_button(t.kick).clicked() {
                manager.command(number, Command::Kick(peer.id.clone()));
            }
            if peer.status != PeerStatus::Banned && ui.small_button(t.ban).clicked() {
                self.ban = Some(Ban {
                    tunnel: number,
                    id: peer.id.clone(),
                    name: peer.name.clone(),
                    renew: true,
                });
            }
        });
    }

    fn confirm_ban(&mut self, ui: &mut Ui, t: &Texts, manager: &mut Manager) {
        let Some(ban) = &mut self.ban else { return };
        let (mut confirmed, mut cancelled) = (false, false);
        let modal = egui::Modal::new(egui::Id::unique("ban")).show(ui.ctx(), |ui| {
            ui.label(RichText::new(t.ban_question).strong());
            ui.label(machine_label(&ban.name, &ban.id));
            ui.checkbox(&mut ban.renew, t.ban_renew);
            if ban.renew {
                theme::hint(ui, t.renew_hint);
            }
            ui.horizontal(|ui| {
                confirmed = ui.button(t.ban).clicked();
                cancelled = ui.button(t.cancel).clicked();
            });
        });
        if confirmed {
            let command = Command::Ban {
                id: ban.id.clone(),
                renew: ban.renew,
            };
            manager.command(ban.tunnel, command);
        }
        if confirmed || cancelled || modal.should_close() {
            self.ban = None;
        }
    }
}

fn guest_link(ui: &mut Ui, t: &Texts, snapshot: &Snapshot) {
    let Some(address) = snapshot.address else {
        return;
    };
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.label(t.address);
        ui.monospace(address.to_string());
        if ui.button(t.copy).clicked() {
            ui.copy_text(address.to_string());
        }
    });
    if snapshot.status == Status::Connected {
        let traffic = snapshot.traffic;
        theme::hint(
            ui,
            &format!(
                "{}: {}   {}: {}   {}: {} / {}   {}: {}",
                t.path,
                path(t, traffic.path),
                t.latency,
                latency(traffic.latency),
                t.traffic,
                size(traffic.sent),
                size(traffic.received),
                t.open,
                traffic.open,
            ),
        );
    }
}

fn status(t: &Texts, status: Status) -> (egui::Color32, &'static str) {
    match status {
        Status::Starting => (theme::WAITING, t.starting),
        Status::Ready => (theme::ONLINE, t.ready),
        Status::Connecting => (theme::WAITING, t.connecting),
        Status::Connected => (theme::ONLINE, t.connected),
        Status::Reconnecting => (theme::WAITING, t.reconnecting),
        Status::Kicked => (theme::WAITING, t.kicked),
        Status::Banned => (theme::WAITING, t.banned),
        Status::Failed => (theme::WAITING, t.failed),
    }
}

/// Le nom est déclaré par l'invité : le début de l'identifiant les distingue.
fn machine_label(name: &str, id: &str) -> String {
    let short: String = id.chars().take(8).collect();
    format!("{name} ({short})")
}

fn path(t: &Texts, path: Option<Path>) -> &'static str {
    match path {
        Some(Path::Direct) => t.direct,
        Some(Path::Relay) => t.relay,
        None => "—",
    }
}

fn latency(latency: Option<Duration>) -> String {
    latency.map_or_else(|| "—".to_owned(), |l| format!("{} ms", l.as_millis()))
}

fn duration(duration: Duration) -> String {
    let seconds = duration.as_secs();
    match seconds {
        0..60 => format!("{seconds} s"),
        60..3600 => format!("{} min", seconds / 60),
        _ => format!("{} h {:02}", seconds / 3600, seconds / 60 % 60),
    }
}

fn size(bytes: u64) -> String {
    match bytes {
        0..1_000 => format!("{bytes} B"),
        1_000..1_000_000 => format!("{:.1} kB", bytes as f64 / 1e3),
        _ => format!("{:.1} MB", bytes as f64 / 1e6),
    }
}
