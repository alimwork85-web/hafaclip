use crate::i18n::tr;
use crate::icon_art::draw_icon_rgba;
use tauri::image::Image;
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager};

pub struct TrayState {
    tray: TrayIcon,
    icon_on: Image<'static>,
    icon_paused: Image<'static>,
}

pub const MENU_OPEN: &str = "tray_open";
pub const MENU_PAUSE: &str = "tray_pause";
pub const MENU_EDGE_LEFT: &str = "tray_edge_left";
pub const MENU_EDGE_RIGHT: &str = "tray_edge_right";
pub const MENU_STARTUP: &str = "tray_startup";
pub const MENU_QUIT: &str = "tray_quit";

impl TrayState {
    pub fn build(
        app: &AppHandle,
        lang: &str,
        edge: &str,
        launch_at_login: bool,
        paused: bool,
    ) -> tauri::Result<Self> {
        let icon_on = Image::new_owned(draw_icon_rgba(32, false), 32, 32);
        let icon_paused = Image::new_owned(draw_icon_rgba(32, true), 32, 32);
        let menu = build_menu(app, lang, edge, launch_at_login, paused)?;
        let tooltip = tooltip_text(lang, paused);

        let tray = TrayIconBuilder::with_id("main-tray")
            .icon(if paused {
                icon_paused.clone()
            } else {
                icon_on.clone()
            })
            .tooltip(tooltip)
            .menu(&menu)
            .show_menu_on_left_click(false)
            .on_tray_icon_event(|tray, event| {
                if let TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                } = event
                {
                    crate::tray_clicked(tray.app_handle());
                }
            })
            .build(app)?;

        Ok(Self {
            tray,
            icon_on,
            icon_paused,
        })
    }

    pub fn refresh(
        &self,
        app: &AppHandle,
        lang: &str,
        edge: &str,
        launch_at_login: bool,
        paused: bool,
    ) {
        let _ = self.tray.set_icon(Some(if paused {
            self.icon_paused.clone()
        } else {
            self.icon_on.clone()
        }));
        let _ = self.tray.set_tooltip(Some(tooltip_text(lang, paused)));
        if let Ok(menu) = build_menu(app, lang, edge, launch_at_login, paused) {
            let _ = self.tray.set_menu(Some(menu));
        }
    }
}

fn tooltip_text(lang: &str, paused: bool) -> String {
    if paused {
        format!("{} ({})", tr(lang, "appName"), tr(lang, "paused"))
    } else {
        tr(lang, "appName").to_string()
    }
}

fn build_menu(
    app: &AppHandle,
    lang: &str,
    edge: &str,
    launch_at_login: bool,
    paused: bool,
) -> tauri::Result<Menu<tauri::Wry>> {
    let open_item = MenuItem::with_id(app, MENU_OPEN, tr(lang, "openPanel"), true, None::<&str>)?;
    let sep1 = PredefinedMenuItem::separator(app)?;
    let pause_item = CheckMenuItem::with_id(
        app,
        MENU_PAUSE,
        tr(lang, "pauseCapturing"),
        true,
        paused,
        None::<&str>,
    )?;
    let left_item = CheckMenuItem::with_id(
        app,
        MENU_EDGE_LEFT,
        tr(lang, "opt.left"),
        true,
        edge == "left",
        None::<&str>,
    )?;
    let right_item = CheckMenuItem::with_id(
        app,
        MENU_EDGE_RIGHT,
        tr(lang, "opt.right"),
        true,
        edge == "right",
        None::<&str>,
    )?;
    let edge_menu = Submenu::with_items(app, tr(lang, "screenEdge"), true, &[&left_item, &right_item])?;
    let startup_item = CheckMenuItem::with_id(
        app,
        MENU_STARTUP,
        tr(lang, "startWithWindows"),
        true,
        launch_at_login,
        None::<&str>,
    )?;
    let sep2 = PredefinedMenuItem::separator(app)?;
    let quit_item = MenuItem::with_id(app, MENU_QUIT, tr(lang, "quit"), true, None::<&str>)?;

    let menu = Menu::with_items(app, &[&open_item, &sep1, &pause_item, &edge_menu])?;
    // A portable copy never starts with Windows (see `apply_launch_at_login`).
    if crate::win_utils::portable_data_dir().is_none() {
        menu.append(&startup_item)?;
    }
    menu.append_items(&[&sep2, &quit_item])?;
    Ok(menu)
}

pub fn handle_menu_event(app: &AppHandle, id: &str) {
    let state = app.state::<crate::AppState>();
    match id {
        MENU_OPEN => crate::trigger_shortcut_toggle(app),
        MENU_PAUSE => {
            let next = state.toggle_paused();
            state.watcher.set_paused(next);
            state.refresh_tray(app);
        }
        MENU_EDGE_LEFT => state.set_edge(app, "left"),
        MENU_EDGE_RIGHT => state.set_edge(app, "right"),
        MENU_STARTUP => {
            let next = state.toggle_launch_at_login();
            crate::win_utils::apply_launch_at_login(next);
            state.refresh_tray(app);
        }
        MENU_QUIT => {
            crate::log_event("Quit chosen from the tray menu");
            state.quitting.store(true, std::sync::atomic::Ordering::SeqCst);
            state.store.shutdown();
            state.watcher.stop();
            if let Some(ocr) = crate::ocr::shared_ocr().get() {
                ocr.stop();
            }
            app.exit(0);
        }
        _ => {}
    }
}
