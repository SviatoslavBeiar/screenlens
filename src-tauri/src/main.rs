#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod ai;
mod smart;
mod spatial;
use capture::Intent;
mod assistant_startup;
mod capture;
mod capture_lifecycle;
mod credentials;
mod desktop;
mod gemini_settings;
mod history;
mod history_commands;
mod translation;

use assistant_startup::{AssistantStartup, AssistantView, ShowAction};
use capture_lifecycle::{begin_capture, CaptureState, OVERLAY};
use desktop::{retry_shortcut, ActiveShortcut};
use tauri::{
    menu::{Menu, MenuItem},
    tray::TrayIconBuilder,
    AppHandle, Emitter, Manager, WebviewWindow, WindowEvent,
};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

const ASSISTANT: &str = "assistant";
const TRAY: &str = "screenlens";
fn show_assistant(app: &AppHandle, placement: Option<(capture::Display, desktop::Rect)>) {
    request_assistant(app, AssistantView::Review(placement));
}

fn request_assistant(app: &AppHandle, view: AssistantView) {
    match app.state::<AssistantStartup>().request(view) {
        Some(ShowAction::Present(view)) => present_assistant(app, view),
        Some(ShowAction::Create) => {
            let app = app.clone();
            // Tauri documents that creating a WebView2 window inside a synchronous
            // command or native event callback can deadlock on Windows.
            tauri::async_runtime::spawn_blocking(move || {
                let result = desktop::create_assistant(&app);
                let ui_app = app.clone();
                if let Err(error) = app.run_on_main_thread(move || match result {
                    Ok(_window) => {
                        #[cfg(debug_assertions)]
                        eprintln!(
                            "ScreenLens assistant created on request; visible: {:?}",
                            _window.is_visible()
                        );
                        if let Some(view) = ui_app.state::<AssistantStartup>().created() {
                            present_assistant(&ui_app, view);
                        }
                    }
                    Err(error) => {
                        eprintln!("Could not create ScreenLens assistant: {error}");
                        if let Some(window) = ui_app.get_webview_window(ASSISTANT) {
                            let _ = window.destroy();
                        }
                        ui_app.state::<AssistantStartup>().creation_failed();
                    }
                }) {
                    eprintln!("Could not complete assistant creation: {error}");
                }
            });
        }
        None => {}
    }
}

fn present_assistant(app: &AppHandle, view: AssistantView) {
    if let Some(window) = app.get_webview_window(ASSISTANT) {
        let show = || -> tauri::Result<()> {
            if window.is_minimized()? {
                window.unminimize()?;
            }
            if let AssistantView::Review(Some((display, region))) = view {
                capture_lifecycle::position_review(app, display, region);
            }
            window.show()?;
            if view == AssistantView::Settings {
                app.emit_to(
                    tauri::EventTarget::webview_window(ASSISTANT),
                    "open-gemini-settings",
                    (),
                )?;
            }
            window.set_focus()
        };
        if let Err(error) = show() {
            eprintln!("Could not open ScreenLens: {error}");
        }
    }
}

#[tauri::command]
fn assistant_ready(window: WebviewWindow) -> Result<(), ai::AiError> {
    if window.label() != ASSISTANT {
        return Err(ai::AiError::WrongWindow);
    }
    let app = window.app_handle();
    if let Some(view) = app.state::<AssistantStartup>().rendered() {
        present_assistant(app, view);
    }
    #[cfg(debug_assertions)]
    eprintln!(
        "ScreenLens assistant frontend ready; visible: {:?}",
        window.is_visible()
    );
    Ok(())
}

fn cancel_pending_assistant(app: &AppHandle) {
    app.state::<AssistantStartup>().clear_pending();
}

fn hide_assistant(app: &AppHandle) {
    cancel_pending_assistant(app);
    desktop::remember_size(app);
    gemini_settings::dismiss(app);
    capture_lifecycle::close_assistant(app);
    if let Some(window) = app.get_webview_window(ASSISTANT) {
        let _ = window.hide();
    }
}

fn main() {
    tauri::Builder::default()
        .manage(CaptureState::default())
        .manage(gemini_settings::GeminiSettings::new())
        .manage(ActiveShortcut::default())
        .manage(translation::Overlay::default())
        .manage(AssistantStartup::default())
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, shortcut, event| {
                    if event.state() == ShortcutState::Pressed {
                        let shortcuts = app.state::<ActiveShortcut>();
                        if shortcuts.matches(shortcut, Intent::Capture) {
                            begin_capture(app);
                        } else if shortcuts.matches(shortcut, Intent::Translation) {
                            let _ = capture_lifecycle::start_capture(app, Intent::Translation);
                        } else if shortcuts.matches(shortcut, Intent::Smart) {
                            let _ = capture_lifecycle::start_capture(app, Intent::Smart);
                        }
                    }
                })
                .build(),
        )
        .invoke_handler(tauri::generate_handler![
            assistant_ready,
            capture_lifecycle::capture_smart,
            translation::marks_layout,
            translation::update_panel,
            translation::smart_action,
            translation::cancel_smart_action,
            capture_lifecycle::capture_translation,
            gemini_settings::translate_region,
            translation::translation_layout,
            translation::translation_ready,
            translation::close_translation,
            desktop::assistant_status,
            desktop::retry_shortcut,
            desktop::set_capture_shortcut,
            desktop::set_pin,
            desktop::privacy_status,
            desktop::set_privacy_mode,
            desktop::save_analysis_choices,
            desktop::dismiss_assistant,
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
            history_commands::save_history_preferences,
            history_commands::list_history,
            history_commands::history_detail,
            history_commands::history_image,
            history_commands::rename_history,
            history_commands::delete_history,
            history_commands::clear_history,
            history_commands::remove_history_screenshots,
            history_commands::restore_history,
        ])
        .setup(|app| {
            history_commands::initialize(app.handle());
            let capture = MenuItem::with_id(app, "capture", "Capture", true, None::<&str>)?;
            let smart = MenuItem::with_id(app, "smart", "Smart AI Overlay", true, None::<&str>)?;
            let translate = MenuItem::with_id(app, "translate", "Translate Overlay", true, None::<&str>)?;
            let settings = MenuItem::with_id(app, "settings", "Settings", true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&capture, &translate, &smart, &settings, &quit])?;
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
                    "smart" => {
                        let _ = capture_lifecycle::start_capture(app, Intent::Smart);
                    }
                    "translate" => {
                        let _ = capture_lifecycle::start_capture(app, Intent::Translation);
                    }
                    "settings"
                        if gemini_settings::while_idle(app, || !capture_lifecycle::busy(app))
                            == Ok(true) =>
                    {
                        let _ = translation::dismiss(app);
                        request_assistant(app, AssistantView::Settings);
                    }
                    "quit" => {
                        let _ = translation::dismiss(app);
                        desktop::remember_size(app);
                        gemini_settings::dismiss(app);
                        capture_lifecycle::close_assistant(app);
                        if let Err(error) = app.global_shortcut().unregister_all() {
                            eprintln!("Could not release the ScreenLens shortcut: {error}");
                        }
                        history_commands::shutdown(app);
                    }
                    _ => {}
                })
                .build(app)?;

            desktop::initialize(app.handle());
            let registered = retry_shortcut(app.handle().clone()).registered;
            desktop::register_overlay_shortcuts(app.handle());
            #[cfg(debug_assertions)]
            eprintln!("ScreenLens startup: global shortcut registered: {registered}; assistant created: {}", app.get_webview_window(ASSISTANT).is_some());
            if !registered {
                show_assistant(app.handle(), None);
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() == ASSISTANT {
                if let WindowEvent::CloseRequested { api, .. } = event {
                    api.prevent_close();
                    hide_assistant(window.app_handle());
                }
            } else if matches!(window.label(), "translation" | "smart" | "marks") {
                if let WindowEvent::CloseRequested { api, .. } = event {
                    api.prevent_close();
                    let _ = translation::dismiss(window.app_handle());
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
