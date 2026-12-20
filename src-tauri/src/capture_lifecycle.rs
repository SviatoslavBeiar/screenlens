use crate::capture::Intent;
use std::sync::Mutex;

use tauri::{
    ipc::Response, AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewWindow,
};

use crate::{
    capture::{
        self, CaptureError, Display, DragEndpoints, PreviewMeta, SelectionContext, Sessions,
    },
    show_assistant, ASSISTANT,
};

pub const OVERLAY: &str = "overlay";
const CHANGED: &str = "capture-session-changed";
pub type CaptureState = Mutex<Sessions>;

#[derive(serde::Serialize)]
pub struct AssistantState {
    preview: Option<PreviewMeta>,
    intent: Intent,
    error: Option<CaptureError>,
    restored: Option<Vec<crate::ai::Turn>>,
}

pub fn notify(app: &AppHandle, window: &str) {
    if let Err(error) = app.emit_to(tauri::EventTarget::webview_window(window), CHANGED, ()) {
        eprintln!("Could not update the capture view: {error}");
    }
}

fn hide(app: &AppHandle, label: &str) -> Result<(), CaptureError> {
    match app.get_webview_window(label) {
        Some(window) => window.hide().map_err(|_| CaptureError::Unavailable),
        None if label == ASSISTANT => Ok(()),
        None => Err(CaptureError::Unavailable),
    }
}

fn fail(app: &AppHandle, id: u32, error: CaptureError) {
    app.state::<CaptureState>().lock().unwrap().fail(id, error);
    let _ = hide(app, OVERLAY);
    notify(app, OVERLAY);
    show_review(app, None);
}

pub fn busy(app: &AppHandle) -> bool {
    app.state::<CaptureState>().lock().unwrap().busy()
}

pub fn begin_capture(app: &AppHandle) {
    let _ = start_capture(app, Intent::Capture);
}

#[tauri::command]
pub fn capture_translation(window: WebviewWindow) -> Result<(), CaptureError> {
    permit(&window, ASSISTANT)?;
    start_capture(window.app_handle(), Intent::Translation)
}
#[tauri::command]
pub fn capture_smart(window: WebviewWindow) -> Result<(), CaptureError> {
    permit(&window, ASSISTANT)?;
    start_capture(window.app_handle(), Intent::Smart)
}

pub fn start_capture(app: &AppHandle, intent: Intent) -> Result<(), CaptureError> {
    if app
        .state::<crate::assistant_startup::AssistantStartup>()
        .creating()
    {
        return Err(CaptureError::Busy);
    }
    let id = crate::gemini_settings::while_idle(app, || {
        let sessions = app.state::<CaptureState>();
        let mut sessions = sessions.lock().unwrap();
        let id = sessions.begin()?;
        sessions.intent = intent;
        Some(id)
    })
    .map_err(|_| CaptureError::Busy)?
    .ok_or(CaptureError::Busy)?;
    crate::cancel_pending_assistant(app);
    let display = (|| {
        let pointer = app
            .cursor_position()
            .map_err(|_| CaptureError::Unavailable)?;
        let monitor = app
            .monitor_from_point(pointer.x, pointer.y)
            .map_err(|_| CaptureError::Unavailable)?
            .ok_or(CaptureError::Unavailable)?;
        let display = Display::from_monitor(&monitor);
        if !display.contains(pointer.x, pointer.y) {
            return Err(CaptureError::Unavailable);
        }
        crate::translation::dismiss(app).map_err(|_| CaptureError::Unavailable)?;
        hide(app, ASSISTANT)?;
        hide(app, OVERLAY)?;
        Ok(display)
    })();
    notify(app, ASSISTANT);
    let display = match display {
        Ok(display) => display,
        Err(error) => {
            fail(app, id, error);
            return Ok(());
        }
    };

    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let frame = capture::snapshot(display);
        let ui_app = app.clone();
        let _ = app.run_on_main_thread(move || {
            let result = frame.and_then(|frame| show_selection(&ui_app, id, display, frame));
            if let Err(error) = result {
                fail(&ui_app, id, error);
            }
        });
    });
    Ok(())
}

pub fn display_still_present(app: &AppHandle, display: Display) -> bool {
    app.monitor_from_point(f64::from(display.x), f64::from(display.y))
        .ok()
        .flatten()
        .is_some_and(|monitor| Display::from_monitor(&monitor) == display)
}

fn matches_overlay(window: &WebviewWindow, display: Display) -> bool {
    display_still_present(window.app_handle(), display)
        && window.inner_position().ok() == Some(PhysicalPosition::new(display.x, display.y))
        && window.inner_size().ok() == Some(PhysicalSize::new(display.width, display.height))
        && window.scale_factor().ok() == Some(display.scale)
}

fn show_selection(
    app: &AppHandle,
    id: u32,
    display: Display,
    frame: image::RgbaImage,
) -> Result<(), CaptureError> {
    let window = app
        .get_webview_window(OVERLAY)
        .ok_or(CaptureError::Unavailable)?;
    window
        .set_position(PhysicalPosition::new(display.x, display.y))
        .map_err(|_| CaptureError::DisplayChanged)?;
    window
        .set_size(PhysicalSize::new(display.width, display.height))
        .map_err(|_| CaptureError::DisplayChanged)?;
    window
        .set_zoom(1.0)
        .map_err(|_| CaptureError::Unavailable)?;
    if !matches_overlay(&window, display) {
        return Err(CaptureError::DisplayChanged);
    }
    app.state::<CaptureState>()
        .lock()
        .unwrap()
        .start_selection(id, display, frame)?;
    notify(app, OVERLAY);
    window
        .show()
        .and_then(|()| window.set_focus())
        .map_err(|_| CaptureError::Unavailable)
}

fn show_review(app: &AppHandle, placement: Option<(Display, crate::desktop::Rect)>) {
    notify(app, ASSISTANT);
    show_assistant(app, placement);
}

pub fn position_review(app: &AppHandle, display: Display, region: crate::desktop::Rect) {
    let Some(window) = app.get_webview_window(ASSISTANT) else {
        return;
    };
    if let Ok(Some(monitor)) = app.monitor_from_point(f64::from(display.x), f64::from(display.y)) {
        if let (Ok(outer), Ok(inner), Ok(scale)) = (
            window.outer_size(),
            window.inner_size(),
            window.scale_factor(),
        ) {
            let work = monitor.work_area();
            let ratio = display.scale / scale;
            let physical = |value: u32| (f64::from(value) * ratio).round() as u32;
            let chrome_width = physical(outer.width.saturating_sub(inner.width));
            let chrome_height = physical(outer.height.saturating_sub(inner.height));
            let width = physical(inner.width).min(work.size.width.saturating_sub(chrome_width));
            let height = physical(inner.height).min(work.size.height.saturating_sub(chrome_height));
            let (x, y) = crate::desktop::adjacent_position(
                crate::desktop::Rect {
                    x: i64::from(work.position.x),
                    y: i64::from(work.position.y),
                    width: i64::from(work.size.width),
                    height: i64::from(work.size.height),
                },
                region,
                i64::from(width + chrome_width),
                i64::from(height + chrome_height),
                (8.0 * display.scale).round() as i64,
            );
            let _ = window.set_position(PhysicalPosition::new(x, y));
            if width > 0 && height > 0 && (width != inner.width || height != inner.height) {
                let _ = window.set_size(PhysicalSize::new(width, height));
            }
        }
    }
}

pub fn overlay_geometry_changed(app: &AppHandle) {
    let selection = app.state::<CaptureState>().lock().unwrap().selection();
    let Some((context, display)) = selection else {
        return;
    };
    if let Some(window) = app.get_webview_window(OVERLAY) {
        if !matches_overlay(&window, display) {
            fail(app, context.session_id, CaptureError::DisplayChanged);
        }
    }
}

pub fn close_overlay(app: &AppHandle) {
    let current = app.state::<CaptureState>().lock().unwrap().selection();
    if let Some((context, _)) = current {
        cancel(app, context.session_id);
    }
}

pub fn close_assistant(app: &AppHandle) {
    app.state::<CaptureState>().lock().unwrap().discard(None);
    notify(app, ASSISTANT);
}

fn cancel(app: &AppHandle, session_id: u32) {
    let cancelled = app
        .state::<CaptureState>()
        .lock()
        .unwrap()
        .cancel(session_id);
    if cancelled {
        let _ = hide(app, OVERLAY);
        notify(app, OVERLAY);
    }
}

fn permit(window: &WebviewWindow, label: &str) -> Result<(), CaptureError> {
    if window.label() == label {
        Ok(())
    } else {
        Err(CaptureError::WrongWindow)
    }
}

#[tauri::command]
pub fn selection_context(window: WebviewWindow) -> Result<Option<SelectionContext>, CaptureError> {
    permit(&window, OVERLAY)?;
    Ok(window
        .state::<CaptureState>()
        .lock()
        .unwrap()
        .selection()
        .map(|(context, _)| context))
}

#[tauri::command]
pub fn cancel_selection(window: WebviewWindow, session_id: u32) -> Result<(), CaptureError> {
    permit(&window, OVERLAY)?;
    cancel(window.app_handle(), session_id);
    Ok(())
}

#[tauri::command]
pub fn submit_selection(
    window: WebviewWindow,
    session_id: u32,
    drag_endpoints: DragEndpoints,
) -> Result<(), CaptureError> {
    permit(&window, OVERLAY)?;
    let app = window.app_handle();
    let current = app.state::<CaptureState>().lock().unwrap().selection();
    let Some((context, display)) = current.filter(|(context, _)| context.session_id == session_id)
    else {
        return Err(CaptureError::StaleSession);
    };
    if !matches_overlay(&window, display) {
        fail(app, context.session_id, CaptureError::DisplayChanged);
        return Err(CaptureError::DisplayChanged);
    }
    let job = app
        .state::<CaptureState>()
        .lock()
        .unwrap()
        .process(session_id, drag_endpoints)?;
    if let Err(error) = hide(app, OVERLAY) {
        fail(app, session_id, error);
        return Err(error);
    }
    notify(app, OVERLAY);

    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let preview = job.encode();
        let region = preview.as_ref().ok().map(|preview| preview.screen_region);
        let ui_app = app.clone();
        let _ = app.run_on_main_thread(move || {
            ui_app
                .state::<CaptureState>()
                .lock()
                .unwrap()
                .finish(session_id, preview);
            show_review(&ui_app, region.map(|region| (display, region)));
        });
    });
    Ok(())
}

#[tauri::command]
pub fn assistant_state(window: WebviewWindow) -> Result<AssistantState, CaptureError> {
    permit(&window, ASSISTANT)?;
    let state = window.state::<CaptureState>();
    let state = state.lock().unwrap();
    Ok(AssistantState {
        intent: state.intent,
        preview: state.preview().map(|preview| preview.meta),
        error: state.error,
        restored: state
            .preview()
            .filter(|preview| preview.restored)
            .map(|preview| preview.conversation.clone()),
    })
}

#[tauri::command]
pub fn read_crop_preview(window: WebviewWindow, session_id: u32) -> Result<Response, CaptureError> {
    permit(&window, ASSISTANT)?;
    let state = window.state::<CaptureState>();
    let state = state.lock().unwrap();
    let preview = state.reviewed(session_id)?;
    Ok(Response::new(preview.png.clone()))
}

#[tauri::command]
pub fn capture_again(window: WebviewWindow) -> Result<(), CaptureError> {
    permit(&window, ASSISTANT)?;
    start_capture(window.app_handle(), Intent::Capture)
}

#[tauri::command]
pub fn discard_capture(window: WebviewWindow, session_id: u32) -> Result<(), CaptureError> {
    permit(&window, ASSISTANT)?;
    crate::gemini_settings::while_idle(window.app_handle(), || {
        let state = window.state::<CaptureState>();
        let mut state = state.lock().unwrap();
        state.reviewed(session_id)?;
        state.discard(Some(session_id));
        Ok(())
    })
    .map_err(|_| CaptureError::Busy)??;
    notify(window.app_handle(), ASSISTANT);
    Ok(())
}
