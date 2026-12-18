#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod ai;
mod capture;
mod capture_lifecycle;
mod credentials;
mod gemini_settings;

use capture_lifecycle::{begin_capture, CaptureState, OVERLAY};
use serde::Serialize;
use tauri::{
    menu::{Menu, MenuItem},
    tray::TrayIconBuilder,
    AppHandle, Emitter, Manager, WindowEvent,
};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};

const ASSISTANT: &str = "assistant";
const TRAY: &str = "screenlens";
const SHORTCUT_LABEL: &str = "Ctrl+Alt+Shift+S";

fn capture_shortcut() -> Shortcut {
    Shortcut::new(
        Some(Modifiers::CONTROL | Modifiers::ALT | Modifiers::SHIFT),
        Code::KeyS,
    )
}

#[derive(Serialize)]
struct ShortcutStatus {
    shortcut: &'static str,
    registered: bool,
}

#[tauri::command]
fn assistant_status(app: AppHandle) -> ShortcutStatus {
    ShortcutStatus {
        shortcut: SHORTCUT_LABEL,
        registered: app.global_shortcut().is_registered(capture_shortcut()),
    }
}

#[tauri::command]
fn retry_shortcut(app: AppHandle) -> ShortcutStatus {
    let shortcut = capture_shortcut();
    let global_shortcut = app.global_shortcut();
    if !global_shortcut.is_registered(shortcut) {
        if let Err(error) = global_shortcut.register(shortcut) {
            eprintln!("ScreenLens global shortcut unavailable: {error}");
        }
    }

    let status = assistant_status(app.clone());
    if let Some(tray) = app.tray_by_id(TRAY) {
        let tooltip = if status.registered {
            "ScreenLens (Ctrl+Alt+Shift+S)"
        } else {
            "ScreenLens (shortcut unavailable, see Settings)"
        };
        if let Err(error) = tray.set_tooltip(Some(tooltip)) {
            eprintln!("ScreenLens tray tooltip unavailable: {error}");
        }
    }
    status
}

fn show_assistant(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(ASSISTANT) {
        if let Err(error) = window
            .unminimize()
            .and_then(|()| window.show())
            .and_then(|()| window.set_focus())
        {
            eprintln!("Could not open ScreenLens: {error}");
        }
    }
}

fn main() {
    tauri::Builder::default()
        .manage(CaptureState::default())
        .manage(gemini_settings::GeminiSettings::new())
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, shortcut, event| {
                    if *shortcut == capture_shortcut() && event.state() == ShortcutState::Pressed {
                        begin_capture(app);
                    }
                })
                .build(),
        )
        .invoke_handler(tauri::generate_handler![
            assistant_status,
            retry_shortcut,
            capture_lifecycle::assistant_state,
            capture_lifecycle::read_crop_preview,
            capture_lifecycle::discard_capture,
            capture_lifecycle::capture_again,
            capture_lifecycle::selection_context,
            capture_lifecycle::submit_selection,
            capture_lifecycle::cancel_selection,
            gemini_settings::gemini_settings,
            gemini_settings::save_gemini_preferences,
            gemini_settings::enter_gemini_key,
            gemini_settings::remove_gemini_key,
            gemini_settings::test_gemini_connection,
            gemini_settings::start_analysis,
            gemini_settings::cancel_analysis,
        ])
        .setup(|app| {
            let capture = MenuItem::with_id(app, "capture", "Capture", true, None::<&str>)?;
            let settings = MenuItem::with_id(app, "settings", "Settings", true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&capture, &settings, &quit])?;
            let icon = app
                .default_window_icon()
                .ok_or("ScreenLens icon is missing")?
                .clone();

            TrayIconBuilder::with_id(TRAY)
                .icon(icon)
                .menu(&menu)
                .show_menu_on_left_click(true)
                .on_menu_event(|app, event| match event.id().as_ref() {
                    "capture" => begin_capture(app),
                    "settings"
                        if gemini_settings::while_idle(app, || !capture_lifecycle::busy(app))
                            == Ok(true) =>
                    {
                        show_assistant(app);
                        let _ = app.emit_to(
                            tauri::EventTarget::webview_window(ASSISTANT),
                            "open-gemini-settings",
                            (),
                        );
                    }
                    "quit" => {
                        gemini_settings::dismiss(app);
                        if let Err(error) = app.global_shortcut().unregister_all() {
                            eprintln!("Could not release the ScreenLens shortcut: {error}");
                        }
                        app.exit(0);
                    }
                    _ => {}
                })
                .build(app)?;

            if !retry_shortcut(app.handle().clone()).registered {
                show_assistant(app.handle());
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() == ASSISTANT {
                if let WindowEvent::CloseRequested { api, .. } = event {
                    api.prevent_close();
                    gemini_settings::dismiss(window.app_handle());
                    capture_lifecycle::close_assistant(window.app_handle());
                    if let Err(error) = window.hide() {
                        eprintln!("Could not hide ScreenLens: {error}");
                    }
                }
            } else if window.label() == OVERLAY {
                match event {
                    WindowEvent::CloseRequested { api, .. } => {
                        api.prevent_close();
                        capture_lifecycle::close_overlay(window.app_handle());
                    }
                    WindowEvent::Moved(_)
                    | WindowEvent::Resized(_)
                    | WindowEvent::ScaleFactorChanged { .. } => {
                        capture_lifecycle::overlay_geometry_changed(window.app_handle());
                    }
                    _ => {}
                }
            }
        })
        .run(tauri::generate_context!())
        .expect("run ScreenLens");
}

#[cfg(test)]
mod tests {
    use super::{capture_shortcut, Shortcut, SHORTCUT_LABEL};

    #[test]
    fn displayed_shortcut_matches_registration() {
        assert_eq!(
            SHORTCUT_LABEL.parse::<Shortcut>().unwrap(),
            capture_shortcut()
        );
    }
}
