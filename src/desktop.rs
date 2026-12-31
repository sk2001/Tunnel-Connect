//! Ce qui dépend du bureau : montrer ou cacher la fenêtre, et l'icône de la
//! zone de notification (Windows seulement : sous Linux, Wayland ne permet pas
//! de cacher une fenêtre).

use eframe::egui;
#[cfg(windows)]
pub use windows::{Notifier, Tray, allow_foreground, set_start_at_login, starts_at_login};

/// La fenêtre, pilotable depuis un autre fil et même lorsqu'elle est cachée.
#[derive(Clone)]
pub struct Window {
    context: egui::Context,
    #[cfg(windows)]
    handle: Option<isize>,
}

#[cfg(not(windows))]
impl Window {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        Self {
            context: cc.egui_ctx.clone(),
        }
    }

    pub fn show(&self) {
        for command in [
            egui::ViewportCommand::Visible(true),
            egui::ViewportCommand::Minimized(false),
            egui::ViewportCommand::Focus,
        ] {
            self.context.send_viewport_cmd(command);
        }
        self.context.request_repaint();
    }
}

#[cfg(windows)]
mod windows {
    use std::{path::Path, sync::Arc};

    use eframe::egui::{self, IconData};
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use tauri_winrt_notification::Toast;
    use tray_icon::{
        Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent,
        menu::{Menu, MenuEvent, MenuItem},
    };
    use tunnel_connect::i18n::Texts;
    use windows_registry::CURRENT_USER;
    use windows_sys::Win32::{
        Foundation::HWND,
        UI::WindowsAndMessaging::{
            ASFW_ANY, AllowSetForegroundWindow, GetForegroundWindow, IsIconic, SW_HIDE, SW_RESTORE,
            SW_SHOW, SetForegroundWindow, ShowWindow,
        },
    };

    use super::Window;

    /// À appeler avant de demander à une autre copie de se montrer : Windows
    /// réserve le premier plan au programme que l'on vient de lancer.
    pub fn allow_foreground() {
        // SAFETY: aucun pointeur n'est passé.
        unsafe { AllowSetForegroundWindow(ASFW_ANY) };
    }

    // winit ne traite plus ses commandes quand la fenêtre est cachée : on parle
    // directement à Windows.
    impl Window {
        pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
            let handle = cc.window_handle().ok().and_then(|h| match h.as_raw() {
                RawWindowHandle::Win32(window) => Some(window.hwnd.get()),
                _ => None,
            });
            Self {
                context: cc.egui_ctx.clone(),
                handle,
            }
        }

        pub fn show(&self) {
            if let Some(handle) = self.handle {
                let window = handle as HWND;
                // SAFETY: la fenêtre vit aussi longtemps que l'application, et
                // Windows ignore un identifiant périmé.
                unsafe {
                    let state = if IsIconic(window) != 0 {
                        SW_RESTORE
                    } else {
                        SW_SHOW
                    };
                    ShowWindow(window, state);
                    SetForegroundWindow(window);
                }
            }
            self.context.request_repaint();
        }

        /// L'utilisateur regarde déjà la fenêtre.
        pub fn is_foreground(&self) -> bool {
            // SAFETY: aucun pointeur n'est passé.
            let front = unsafe { GetForegroundWindow() };
            self.handle == Some(front as isize)
        }

        fn hide(&self) {
            if let Some(handle) = self.handle {
                // SAFETY: voir `show`.
                unsafe { ShowWindow(handle as HWND, SW_HIDE) };
            }
        }
    }

    const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    const RUN_NAME: &str = "Tunnel-Connect";

    fn login_command() -> anyhow::Result<String> {
        let executable = std::env::current_exe()?;
        Ok(format!("\"{}\" --minimized", executable.display()))
    }

    /// Faux aussi quand l'entrée vise un exécutable déplacé depuis.
    pub fn starts_at_login() -> bool {
        let registered = CURRENT_USER
            .open(RUN_KEY)
            .and_then(|key| key.get_string(RUN_NAME));
        matches!((registered, login_command()), (Ok(a), Ok(b)) if a == b)
    }

    pub fn set_start_at_login(wanted: bool) -> anyhow::Result<()> {
        let key = CURRENT_USER.create(RUN_KEY)?;
        if wanted {
            key.set_string(RUN_NAME, login_command()?)?;
        } else {
            key.remove_value(RUN_NAME)?;
        }
        Ok(())
    }

    /// Les notifications de Windows. Un programme sans installateur doit
    /// d'abord déclarer son nom dans le registre.
    pub struct Notifier;

    const APP_ID: &str = "TunnelConnect.App";

    impl Notifier {
        pub fn register(settings: &Path, image: &[u8]) -> anyhow::Result<Self> {
            let icon = settings.join("icon.png");
            std::fs::create_dir_all(settings)?;
            std::fs::write(&icon, image)?;
            let key = CURRENT_USER.create(format!(r"Software\Classes\AppUserModelId\{APP_ID}"))?;
            key.set_string("DisplayName", "Tunnel-Connect")?;
            key.set_string("IconUri", icon.display().to_string())?;
            Ok(Self)
        }

        pub fn show(&self, title: &str, body: &str) -> anyhow::Result<()> {
            Toast::new(APP_ID).title(title).text1(body).show()?;
            Ok(())
        }
    }

    pub struct Tray {
        window: Window,
        open: MenuItem,
        quit: MenuItem,
        _icon: TrayIcon,
    }

    impl Tray {
        /// `None` si Windows refuse l'icône : la fenêtre ne se cache alors pas.
        pub fn new(window: &Window, image: &IconData, texts: &Texts) -> Option<Self> {
            window.handle?;
            let open = MenuItem::with_id("open", texts.open_window, true, None);
            let quit = MenuItem::with_id("quit", texts.quit, true, None);
            let menu = Menu::new();
            menu.append_items(&[&open, &quit]).ok()?;
            let image = Icon::from_rgba(image.rgba.clone(), image.width, image.height).ok()?;
            let icon = TrayIconBuilder::new()
                .with_icon(image)
                .with_tooltip("Tunnel-Connect")
                .with_menu(Box::new(menu))
                .with_menu_on_left_click(false)
                .build()
                .ok()?;

            let clicked = window.clone();
            TrayIconEvent::set_event_handler(Some(move |event| {
                if let TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                } = event
                {
                    clicked.show();
                }
            }));
            let chosen = window.clone();
            MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
                chosen.show();
                // « Quitter » passe par la même confirmation que la croix.
                if event.id == "quit" {
                    chosen
                        .context
                        .send_viewport_cmd(egui::ViewportCommand::Close);
                }
            })));
            Some(Self {
                window: window.clone(),
                open,
                quit,
                _icon: icon,
            })
        }

        pub fn set_texts(&self, texts: &Texts) {
            self.open.set_text(texts.open_window);
            self.quit.set_text(texts.quit);
        }

        pub fn hide_window(&self) {
            self.window.hide();
        }
    }
}
