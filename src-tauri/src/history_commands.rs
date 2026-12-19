use tauri::{ipc::Response, AppHandle, Manager, WebviewWindow};

use crate::{
    capture_lifecycle::{self, CaptureState},
    gemini_settings::{self, settings_path, Preferences},
    history::{Detail, HistoryError, HistoryPreferences, HistoryStore, Summary},
    ASSISTANT,
};

fn permit(window: &WebviewWindow) -> Result<(), HistoryError> {
    if window.label() == ASSISTANT {
        Ok(())
    } else {
        Err(HistoryError::WrongWindow)
    }
}

async fn run<T: Send + 'static>(
    window: &WebviewWindow,
    work: impl FnOnce(&HistoryStore) -> Result<T, HistoryError> + Send + 'static,
) -> Result<T, HistoryError> {
    permit(window)?;
    let app = window.app_handle().clone();
    tauri::async_runtime::spawn_blocking(move || work(&app.state::<HistoryStore>()))
        .await
        .map_err(|_| HistoryError::Unavailable)?
}

pub fn initialize(app: &AppHandle) {
    let path = app
        .path()
        .app_local_data_dir()
        .ok()
        .map(|directory| directory.join("history.sqlite3"));
    app.manage(HistoryStore::new(path));
    let prefs = settings_path(app)
        .and_then(|path| Preferences::load(&path))
        .unwrap_or_default()
        .history;
    schedule_maintenance(app, prefs);
}

fn schedule_maintenance(app: &AppHandle, prefs: HistoryPreferences) {
    let epoch = app.state::<HistoryStore>().epoch();
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        if app.state::<HistoryStore>().maintain(prefs, epoch).is_err() {
            eprintln!("ScreenLens history maintenance could not complete.");
        }
    });
}

pub fn shutdown(app: &AppHandle) {
    if !app.state::<HistoryStore>().begin_shutdown() {
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        app.state::<HistoryStore>().finish_shutdown();
        app.exit(0);
    });
}

#[tauri::command]
pub fn save_history_preferences(
    window: WebviewWindow,
    mut preferences: HistoryPreferences,
) -> Result<(), HistoryError> {
    permit(&window)?;
    if preferences
        .retention_days
        .is_some_and(|days| !matches!(days, 7 | 30 | 90))
    {
        return Err(HistoryError::InvalidInput);
    }
    preferences.sanitize();
    let app = window.app_handle();
    gemini_settings::while_idle(app, || {
        let path = settings_path(app).map_err(|_| HistoryError::Unavailable)?;
        let mut current = Preferences::load(&path).map_err(|_| HistoryError::Unavailable)?;
        current.history = preferences;
        app.state::<HistoryStore>().preferences_changed();
        current.save(&path).map_err(|_| HistoryError::Unavailable)
    })
    .map_err(|_| HistoryError::Busy)??;
    schedule_maintenance(app, preferences);
    Ok(())
}

#[tauri::command]
pub async fn list_history(
    window: WebviewWindow,
    query: String,
    limit: u32,
    offset: u32,
) -> Result<Vec<Summary>, HistoryError> {
    run(&window, move |store| store.list(&query, limit, offset)).await
}

#[tauri::command]
pub async fn history_detail(window: WebviewWindow, id: i64) -> Result<Detail, HistoryError> {
    run(&window, move |store| store.detail(id)).await
}

#[tauri::command]
pub async fn history_image(window: WebviewWindow, id: i64) -> Result<Response, HistoryError> {
    run(&window, move |store| store.image(id))
        .await
        .map(Response::new)
}

#[tauri::command]
pub async fn rename_history(
    window: WebviewWindow,
    id: i64,
    title: String,
) -> Result<(), HistoryError> {
    run(&window, move |store| store.rename(id, &title)).await
}

#[tauri::command]
pub async fn delete_history(window: WebviewWindow, id: i64) -> Result<(), HistoryError> {
    run(&window, move |store| store.delete(id)).await
}

#[tauri::command]
pub async fn clear_history(window: WebviewWindow) -> Result<(), HistoryError> {
    run(&window, |store| store.clear(false)).await
}

#[tauri::command]
pub async fn remove_history_screenshots(window: WebviewWindow) -> Result<(), HistoryError> {
    run(&window, |store| store.clear(true)).await
}

#[tauri::command]
pub async fn restore_history(window: WebviewWindow, id: i64) -> Result<(), HistoryError> {
    permit(&window)?;
    let app = window.app_handle();
    if gemini_settings::while_idle(app, || capture_lifecycle::busy(app)) != Ok(false) {
        return Err(HistoryError::Busy);
    }
    let token = gemini_settings::session_token(app);
    let revision = app.state::<CaptureState>().lock().unwrap().revision();
    let epoch = app.state::<HistoryStore>().epoch();
    let saved = run(&window, move |store| store.restore(id)).await?;
    if app.state::<HistoryStore>().epoch() != epoch {
        return Err(HistoryError::Changed);
    }
    gemini_settings::restore_if_current(app, token, revision, saved)
        .map_err(|_| HistoryError::Changed)?;
    capture_lifecycle::notify(app, ASSISTANT);
    Ok(())
}
