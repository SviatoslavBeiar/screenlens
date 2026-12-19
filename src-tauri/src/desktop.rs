use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, LogicalSize, Manager, WebviewWindow};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut};

use crate::{
    ai::{validate_language, AiError, Mode},
    gemini_settings::{settings_path, Preferences},
    ASSISTANT, TRAY,
};

pub const DEFAULT_SHORTCUT: &str = "Ctrl+Alt+Shift+S";
pub const MIN_WIDTH: u32 = 340;
pub const MIN_HEIGHT: u32 = 320;

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowSize {
    pub width: u32,
    pub height: u32,
}

impl Default for WindowSize {
    fn default() -> Self {
        Self {
            width: 420,
            height: 520,
        }
    }
}

impl WindowSize {
    pub fn bounded(self) -> Self {
        if !(MIN_WIDTH..=2400).contains(&self.width) || !(MIN_HEIGHT..=2400).contains(&self.height)
        {
            Self::default()
        } else {
            self
        }
    }
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct DesktopPreferences {
    pub shortcut: String,
    pub pinned: bool,
    pub window_size: WindowSize,
    pub last_mode: Mode,
}

impl Default for DesktopPreferences {
    fn default() -> Self {
        Self {
            shortcut: DEFAULT_SHORTCUT.into(),
            pinned: true,
            window_size: WindowSize::default(),
            last_mode: Mode::Explain,
        }
    }
}

impl DesktopPreferences {
    pub fn sanitize(&mut self) {
        self.window_size = self.window_size.bounded();
        self.shortcut =
            validate_shortcut(&self.shortcut).unwrap_or_else(|| DEFAULT_SHORTCUT.into());
    }
}

fn validate_shortcut(value: &str) -> Option<String> {
    if value.len() > 40 {
        return None;
    }
    let mut parts = value.split('+').peekable();
    let (mut ctrl, mut alt, mut shift) = (false, false, false);
    while let Some(part) = parts.next() {
        if parts.peek().is_none() {
            if !ctrl
                || !(alt || shift)
                || part.len() != 1
                || !part.as_bytes()[0].is_ascii_alphanumeric()
            {
                return None;
            }
            return Some(format!(
                "Ctrl{}{}+{}",
                if alt { "+Alt" } else { "" },
                if shift { "+Shift" } else { "" },
                part.to_ascii_uppercase()
            ));
        }
        match part.to_ascii_lowercase().as_str() {
            "ctrl" if !ctrl => ctrl = true,
            "alt" if !alt => alt = true,
            "shift" if !shift => shift = true,
            _ => return None,
        }
    }
    None
}

pub struct ActiveShortcut(Mutex<String>);

impl Default for ActiveShortcut {
    fn default() -> Self {
        Self(Mutex::new(DEFAULT_SHORTCUT.into()))
    }
}

impl ActiveShortcut {
    pub fn matches(&self, shortcut: &Shortcut) -> bool {
        self.0
            .lock()
            .unwrap()
            .parse::<Shortcut>()
            .is_ok_and(|current| current == *shortcut)
    }
}

#[derive(Serialize)]
pub struct ShortcutStatus {
    pub shortcut: String,
    pub registered: bool,
    pub error: Option<&'static str>,
}

fn permit(window: &WebviewWindow) -> Result<(), AiError> {
    if window.label() == ASSISTANT {
        Ok(())
    } else {
        Err(AiError::WrongWindow)
    }
}

fn update(app: &AppHandle, edit: impl FnOnce(&mut Preferences)) -> Result<(), AiError> {
    let path = settings_path(app)?;
    let mut preferences = Preferences::load(&path).unwrap_or_default();
    edit(&mut preferences);
    preferences.save(&path)
}

fn refresh_tooltip(app: &AppHandle, status: &ShortcutStatus) {
    if let Some(tray) = app.tray_by_id(TRAY) {
        let tooltip = if status.registered {
            format!("ScreenLens ({})", status.shortcut)
        } else {
            "ScreenLens (shortcut unavailable, see Settings)".into()
        };
        let _ = tray.set_tooltip(Some(tooltip));
    }
}

#[tauri::command]
pub fn assistant_status(app: AppHandle) -> ShortcutStatus {
    let shortcut = app.state::<ActiveShortcut>().0.lock().unwrap().clone();
    let registered = shortcut
        .parse::<Shortcut>()
        .is_ok_and(|shortcut| app.global_shortcut().is_registered(shortcut));
    ShortcutStatus {
        shortcut,
        registered,
        error: None,
    }
}

#[tauri::command]
pub fn retry_shortcut(app: AppHandle) -> ShortcutStatus {
    let status = assistant_status(app.clone());
    if !status.registered {
        if let Ok(shortcut) = status.shortcut.parse::<Shortcut>() {
            let _ = app.global_shortcut().register(shortcut);
        }
    }
    let status = assistant_status(app.clone());
    refresh_tooltip(&app, &status);
    status
}

// Register the candidate before releasing the old shortcut; roll back if saving fails.
fn change_shortcut(
    old: &str,
    candidate: &str,
    register: impl FnOnce(&str) -> bool,
    unregister: impl Fn(&str) -> bool,
    persist: impl Fn(&str) -> bool,
) -> Result<String, &'static str> {
    let candidate = validate_shortcut(candidate).ok_or("invalid_shortcut")?;
    if !register(&candidate) {
        return Err("shortcut_conflict");
    }
    if !persist(&candidate) {
        if candidate != old {
            unregister(&candidate);
        }
        return Err("shortcut_save_failed");
    }
    if candidate != old && !unregister(old) {
        persist(old);
        unregister(&candidate);
        return Err("shortcut_conflict");
    }
    Ok(candidate)
}

#[tauri::command]
pub fn set_capture_shortcut(
    window: WebviewWindow,
    shortcut: String,
) -> Result<ShortcutStatus, AiError> {
    permit(&window)?;
    let app = window.app_handle();
    let old = assistant_status(app.clone());
    let manager = app.global_shortcut();
    let register = |value: &str| {
        value
            .parse::<Shortcut>()
            .is_ok_and(|s| manager.is_registered(s) || manager.register(s).is_ok())
    };
    let unregister = |value: &str| {
        value
            .parse::<Shortcut>()
            .is_ok_and(|s| !manager.is_registered(s) || manager.unregister(s).is_ok())
    };
    let result = change_shortcut(&old.shortcut, &shortcut, register, unregister, |value| {
        update(app, |prefs| prefs.desktop.shortcut = value.into()).is_ok()
    });
    let mut status = match result {
        Ok(value) => {
            *app.state::<ActiveShortcut>().0.lock().unwrap() = value;
            assistant_status(app.clone())
        }
        Err(error) => {
            if old.registered {
                register(&old.shortcut);
            }
            let mut status = assistant_status(app.clone());
            status.error = Some(error);
            status
        }
    };
    if !status.registered && status.error.is_none() {
        status.error = Some("shortcut_conflict");
    }
    refresh_tooltip(app, &status);
    Ok(status)
}

pub fn initialize(app: &AppHandle) {
    let prefs = settings_path(app)
        .and_then(|path| Preferences::load(&path))
        .unwrap_or_default()
        .desktop;
    *app.state::<ActiveShortcut>().0.lock().unwrap() = prefs.shortcut;
    if let Some(window) = app.get_webview_window(ASSISTANT) {
        let _ = window.set_size(LogicalSize::new(
            prefs.window_size.width,
            prefs.window_size.height,
        ));
        let _ = window.set_always_on_top(prefs.pinned);
    }
}

pub fn remember_size(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(ASSISTANT) {
        if window.is_minimized().unwrap_or(false) {
            return;
        }
        if let (Ok(size), Ok(scale)) = (window.inner_size(), window.scale_factor()) {
            let size = size.to_logical::<u32>(scale);
            let _ = update(app, |prefs| {
                prefs.desktop.window_size = WindowSize {
                    width: size.width,
                    height: size.height,
                }
                .bounded()
            });
        }
    }
}

#[tauri::command]
pub fn set_pin(window: WebviewWindow, pinned: bool) -> Result<(), AiError> {
    permit(&window)?;
    let app = window.app_handle();
    let previous = settings_path(app)
        .and_then(|path| Preferences::load(&path))
        .unwrap_or_default()
        .desktop
        .pinned;
    window
        .set_always_on_top(pinned)
        .map_err(|_| AiError::SettingsUnavailable)?;
    if let Err(error) = update(app, |prefs| prefs.desktop.pinned = pinned) {
        let _ = window.set_always_on_top(previous);
        return Err(error);
    }
    Ok(())
}

#[tauri::command]
pub fn save_analysis_choices(
    window: WebviewWindow,
    mode: Mode,
    language: Option<String>,
) -> Result<(), AiError> {
    permit(&window)?;
    if let Some(language) = &language {
        validate_language(language)?;
    }
    update(window.app_handle(), |prefs| {
        prefs.desktop.last_mode = mode;
        if let Some(language) = language {
            prefs.target_language = language;
        }
    })
}

#[tauri::command]
pub fn dismiss_assistant(window: WebviewWindow) -> Result<(), AiError> {
    permit(&window)?;
    crate::hide_assistant(window.app_handle());
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub x: i64,
    pub y: i64,
    pub width: i64,
    pub height: i64,
}

pub fn adjacent_position(
    work: Rect,
    region: Rect,
    width: i64,
    height: i64,
    gap: i64,
) -> (i32, i32) {
    let width = width.min(work.width).max(0);
    let height = height.min(work.height).max(0);
    let clamp = |x: i64, y: i64| {
        (
            x.clamp(work.x, work.x + work.width - width),
            y.clamp(work.y, work.y + work.height - height),
        )
    };
    let candidates = [
        clamp(region.x + region.width + gap, region.y),
        clamp(region.x - width - gap, region.y),
        clamp(region.x, region.y + region.height + gap),
        clamp(region.x, region.y - height - gap),
    ];
    let overlap = |&(x, y): &(i64, i64)| {
        ((x + width).min(region.x + region.width) - x.max(region.x)).max(0)
            * ((y + height).min(region.y + region.height) - y.max(region.y)).max(0)
    };
    let (x, y) = candidates.into_iter().min_by_key(overlap).unwrap();
    (x as i32, y as i32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::RefCell, collections::HashSet};

    #[test]
    fn adjacent_position_uses_available_space_and_signed_work_areas() {
        let work = Rect {
            x: -1800,
            y: -200,
            width: 1800,
            height: 1000,
        };
        let region = Rect {
            x: -1700,
            y: 120,
            width: 400,
            height: 300,
        };
        assert_eq!(adjacent_position(work, region, 630, 780, 12), (-1288, 20));
        let right = Rect { x: -400, ..region };
        assert_eq!(adjacent_position(work, right, 630, 780, 12), (-1042, 20));
        assert_eq!(
            adjacent_position(work, region, 2200, 1300, 12),
            (-1800, -200)
        );
    }

    #[test]
    fn shortcut_validation_and_conflict_rollback_keep_working_registration() {
        assert_eq!(
            validate_shortcut("shift+ctrl+k").as_deref(),
            Some("Ctrl+Shift+K")
        );
        for invalid in [
            "S",
            "Ctrl+S",
            "Alt+Shift+S",
            "Ctrl+Ctrl+Shift+S",
            "Ctrl+Shift+F12",
            "Ctrl+Shift+",
        ] {
            assert!(validate_shortcut(invalid).is_none());
        }
        assert!(DEFAULT_SHORTCUT.parse::<Shortcut>().is_ok());
        let keys = RefCell::new(HashSet::from([DEFAULT_SHORTCUT.to_owned()]));
        let register = |name: &str| keys.borrow_mut().insert(name.to_owned());
        let unregister = |name: &str| keys.borrow_mut().remove(name);
        assert_eq!(
            change_shortcut(
                DEFAULT_SHORTCUT,
                "Ctrl+Shift+K",
                |_| false,
                unregister,
                |_| true
            ),
            Err("shortcut_conflict")
        );
        assert!(keys.borrow().contains(DEFAULT_SHORTCUT));
        assert_eq!(
            change_shortcut(
                DEFAULT_SHORTCUT,
                "Ctrl+Shift+K",
                register,
                unregister,
                |_| false
            ),
            Err("shortcut_save_failed")
        );
        assert_eq!(*keys.borrow(), HashSet::from([DEFAULT_SHORTCUT.to_owned()]));
        assert_eq!(
            change_shortcut(
                DEFAULT_SHORTCUT,
                "Ctrl+Shift+K",
                register,
                unregister,
                |_| true
            )
            .unwrap(),
            "Ctrl+Shift+K"
        );
        assert_eq!(*keys.borrow(), HashSet::from(["Ctrl+Shift+K".to_owned()]));
    }
}
