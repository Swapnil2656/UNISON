//! Menu bar / system tray mini-controller for SyncSpeaker.
//!
//! Provides one-click access to Show Window, Play / Pause, Stop Session, and
//! Quit without needing to pull the main window to the front.

use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager};

use crate::commands::{lock_session, shutdown, Session};
use crate::controls::flush_everywhere;
use syncspeaker_protocol::Message;

pub fn setup(app: &AppHandle) -> tauri::Result<()> {
    let show = MenuItem::with_id(app, "show", "Show SyncSpeaker", true, None::<&str>)?;
    let play_pause = MenuItem::with_id(app, "play_pause", "Play / Pause", true, None::<&str>)?;
    let stop = MenuItem::with_id(app, "stop", "Stop Session", true, None::<&str>)?;
    let sep = PredefinedMenuItem::separator(app)?;
    let quit = MenuItem::with_id(app, "quit", "Quit SyncSpeaker", true, None::<&str>)?;

    let menu = Menu::with_items(app, &[&show, &sep, &play_pause, &stop, &sep, &quit])?;

    let mut builder = TrayIconBuilder::new()
        .menu(&menu)
        .tooltip("SyncSpeaker")
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "show" => reveal_main_window(app),
            "play_pause" => toggle_play_pause(),
            "stop" => shutdown(),
            "quit" => {
                shutdown();
                app.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                reveal_main_window(tray.app_handle());
            }
        });

    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }

    let _tray = builder.build(app)?;
    Ok(())
}

fn reveal_main_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.set_focus();
    }
}

fn toggle_play_pause() {
    let guard = lock_session();
    if let Session::Host(host) = &*guard {
        if let Some(file) = &host.file {
            if file.transport().playing {
                if file.pause() {
                    flush_everywhere(host, Message::Pause);
                }
            } else {
                file.play();
            }
        }
    }
}
