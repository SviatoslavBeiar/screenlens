use crate::capture::Intent;
const SMART_SHORTCUT: &str = "Ctrl+Alt+Shift+A";
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, WebviewWindow, WebviewWindowBuilder};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut};

use crate::{
    ai::{validate_language, AiError, Mode},
    gemini_settings::{settings_path, Preferences},
    ASSISTANT, TRAY,
};

pub const DEFAULT_SHORTCUT: &str = "Ctrl+Alt+Shift+S";
pub const TRANSLATION_SHORTCUT: &str = "Ctrl+Alt+Shift+T";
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
    pub smart_shortcut: String,
    pub translation_shortcut: String,
    pub pinned: bool,
    pub window_size: WindowSize,
    pub last_mode: Mode,
    pub privacy_mode: bool,
}

impl Default for DesktopPreferences {
    fn default() -> Self {
        Self {
            shortcut: DEFAULT_SHORTCUT.into(),
            smart_shortcut: SMART_SHORTCUT.into(),
            translation_shortcut: TRANSLATION_SHORTCUT.into(),
            pinned: true,
            window_size: WindowSize::default(),
            last_mode: Mode::Explain,
            privacy_mode: false,
        }
    }
}

impl DesktopPreferences {
    pub fn sanitize(&mut self) {
        self.smart_shortcut =
            validate_shortcut(&self.smart_shortcut).unwrap_or_else(|| SMART_SHORTCUT.into());
        self.translation_shortcut = validate_shortcut(&self.translation_shortcut)
            .unwrap_or_else(|| TRANSLATION_SHORTCUT.into());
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

pub struct ActiveShortcut(Mutex<[String; 3]>);

impl Default for ActiveShortcut {
    fn default() -> Self {
        Self(Mutex::new([
            DEFAULT_SHORTCUT.into(),
            TRANSLATION_SHORTCUT.into(),
            SMART_SHORTCUT.into(),
        ]))
    }
}

impl ActiveShortcut {
    pub fn matches(&self, shortcut: &Shortcut, intent: Intent) -> bool {
        self.0.lock().unwrap()[intent as usize]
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
pub fn assistant_status(app: AppHandle, intent: Option<Intent>) -> ShortcutStatus {
    let shortcuts = app.state::<ActiveShortcut>().0.lock().unwrap().clone();
    let intent = intent.unwrap_or_default();
    let shortcut = shortcuts[intent as usize].clone();
    let registered = !shortcuts[..intent as usize].contains(&shortcut)
        && shortcut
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
    let status = assistant_status(app.clone(), None);
    if !status.registered {
        if let Ok(shortcut) = status.shortcut.parse::<Shortcut>() {
            let _ = app.global_shortcut().register(shortcut);
        }
    }
    let status = assistant_status(app.clone(), None);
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
    intent: Option<Intent>,
) -> Result<ShortcutStatus, AiError> {
    permit(&window)?;
    let app = window.app_handle();
    let old = assistant_status(app.clone(), intent);
    let index = intent.unwrap_or_default() as usize;
    let mut others = app.state::<ActiveShortcut>().0.lock().unwrap().to_vec();
    others.remove(index);
    if validate_shortcut(&shortcut).is_some_and(|s| others.contains(&s)) {
        return Ok(ShortcutStatus {
            error: Some("shortcut_conflict"),
            ..old
        });
    }
    let manager = app.global_shortcut();
    let register = |value: &str| {
        value
            .parse::<Shortcut>()
            .is_ok_and(|s| manager.is_registered(s) || manager.register(s).is_ok())
    };
    let unregister = |value: &str| {
        if others.iter().any(|s| s == value) {
            return true;
        }
        value
            .parse::<Shortcut>()
            .is_ok_and(|s| !manager.is_registered(s) || manager.unregister(s).is_ok())
    };
    let result = change_shortcut(&old.shortcut, &shortcut, register, unregister, |value| {
        update(app, |prefs| {
            if index == 2 {
                prefs.desktop.smart_shortcut = value.into()
            } else if index == 1 {
                prefs.desktop.translation_shortcut = value.into()
            } else {
                prefs.desktop.shortcut = value.into()
            }
        })
        .is_ok()
    });
    let mut status = match result {
        Ok(value) => {
            app.state::<ActiveShortcut>().0.lock().unwrap()[index] = value;
            assistant_status(app.clone(), intent)
        }
        Err(error) => {
            if old.registered {
                register(&old.shortcut);
            }
            let mut status = assistant_status(app.clone(), intent);
            status.error = Some(error);
            status
        }
    };
    if !status.registered && status.error.is_none() {
        status.error = Some("shortcut_conflict");
    }
    if index == 0 {
        refresh_tooltip(app, &status);
    }
    Ok(status)
}

pub fn register_overlay_shortcuts(app: &AppHandle) {
    let keys = app.state::<ActiveShortcut>().0.lock().unwrap().clone();
    for i in 1..keys.len() {
        if !keys[..i].contains(&keys[i]) {
            if let Ok(key) = keys[i].parse::<Shortcut>() {
                let _ = app.global_shortcut().register(key);
            }
        }
    }
}

pub fn initialize(app: &AppHandle) {
    let prefs = settings_path(app)
        .and_then(|path| Preferences::load(&path))
        .unwrap_or_default()
        .desktop;
    *app.state::<ActiveShortcut>().0.lock().unwrap() = [
        prefs.shortcut,
        prefs.translation_shortcut,
        prefs.smart_shortcut,
    ];
}

pub fn create_assistant(app: &AppHandle) -> tauri::Result<WebviewWindow> {
    let prefs = settings_path(app)
        .and_then(|path| Preferences::load(&path))
        .unwrap_or_default()
        .desktop;
    let mut config = app
        .config()
        .app
        .windows
        .iter()
        .find(|window| window.label == ASSISTANT)
        .cloned()
        .ok_or(tauri::Error::WindowNotFound)?;
    config.width = f64::from(prefs.window_size.width);
    config.height = f64::from(prefs.window_size.height);
    config.always_on_top = prefs.pinned;
    // Apply the persisted affinity during requested window construction. The
    // default disabled state needs no SetWindowDisplayAffinity call at all.
    config.content_protected = cfg!(windows) && prefs.privacy_mode;
    WebviewWindowBuilder::from_config(app, &config)?.build()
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum ProtectionState {
    Off,
    Excluded,
    MonitorOnly,
    Unknown,
    Unsupported,
}

impl ProtectionState {
    fn enabled(self) -> Option<bool> {
        match self {
            Self::Off => Some(false),
            Self::Excluded | Self::MonitorOnly => Some(true),
            Self::Unknown | Self::Unsupported => None,
        }
    }
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PrivacyStatus {
    state: ProtectionState,
    requested: bool,
    error: Option<&'static str>,
}

impl PrivacyStatus {
    fn observed(state: ProtectionState, requested: bool) -> Self {
        let error = match state {
            ProtectionState::Unsupported => Some("unsupported"),
            ProtectionState::Unknown => Some("unconfirmed"),
            _ if state.enabled() != Some(requested) => Some("native_failed"),
            _ => None,
        };
        Self {
            state,
            requested,
            error,
        }
    }
}

#[cfg(windows)]
fn protection_state(window: &WebviewWindow) -> ProtectionState {
    use windows::Win32::UI::WindowsAndMessaging::{
        GetWindowDisplayAffinity, WDA_EXCLUDEFROMCAPTURE, WDA_MONITOR, WDA_NONE,
    };
    let Ok(hwnd) = window.hwnd() else {
        return ProtectionState::Unknown;
    };
    let mut affinity = 0;
    // Tauri's Windows setter does not expose the result of SetWindowDisplayAffinity.
    // Read the native affinity to distinguish applied protection from API failure.
    if unsafe { GetWindowDisplayAffinity(hwnd, &mut affinity) }.is_err() {
        return ProtectionState::Unknown;
    }
    match affinity {
        value if value == WDA_NONE.0 => ProtectionState::Off,
        value if value == WDA_EXCLUDEFROMCAPTURE.0 => ProtectionState::Excluded,
        value if value == WDA_MONITOR.0 => ProtectionState::MonitorOnly,
        _ => ProtectionState::Unknown,
    }
}

#[cfg(not(windows))]
fn protection_state(_window: &WebviewWindow) -> ProtectionState {
    ProtectionState::Unsupported
}

fn apply_protection(window: &WebviewWindow, requested: bool) -> (ProtectionState, bool) {
    if !cfg!(windows) {
        return (ProtectionState::Unsupported, false);
    }
    let succeeded = window.set_content_protected(requested).is_ok();
    (protection_state(window), succeeded)
}

pub fn stored_privacy(app: &AppHandle) -> bool {
    settings_path(app)
        .and_then(|path| Preferences::load(&path))
        .unwrap_or_default()
        .desktop
        .privacy_mode
}

#[tauri::command]
pub fn privacy_status(window: WebviewWindow) -> Result<PrivacyStatus, AiError> {
    permit(&window)?;
    Ok(PrivacyStatus::observed(
        protection_state(&window),
        stored_privacy(window.app_handle()),
    ))
}

fn change_privacy(
    previous: ProtectionState,
    saved: bool,
    requested: bool,
    mut apply: impl FnMut(bool) -> (ProtectionState, bool),
    persist: impl FnOnce(bool) -> Result<(), AiError>,
) -> PrivacyStatus {
    let (state, succeeded) = apply(requested);
    if state == ProtectionState::Unsupported {
        return PrivacyStatus::observed(state, saved);
    }
    if !succeeded || state.enabled().is_some_and(|enabled| enabled != requested) {
        return PrivacyStatus {
            state,
            requested: saved,
            error: Some("native_failed"),
        };
    }
    // Preserve the requested preference if Windows cannot report its current
    // affinity, but expose the unconfirmed state instead of claiming protection.
    if persist(requested).is_err() {
        let (state, _) = apply(previous.enabled().unwrap_or(saved));
        return PrivacyStatus {
            state,
            requested: saved,
            error: Some("save_failed"),
        };
    }
    PrivacyStatus::observed(state, requested)
}

#[tauri::command]
pub fn set_privacy_mode(window: WebviewWindow, enabled: bool) -> Result<PrivacyStatus, AiError> {
    permit(&window)?;
    let app = window.app_handle();
    Ok(change_privacy(
        protection_state(&window),
        stored_privacy(app),
        enabled,
        |requested| apply_protection(&window, requested),
        |requested| update(app, |prefs| prefs.desktop.privacy_mode = requested),
    ))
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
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
    fn privacy_defaults_off_and_toggles_only_the_native_state() {
        assert!(!DesktopPreferences::default().privacy_mode);
        let writes = RefCell::new(Vec::new());
        let apply = |enabled| {
            (
                if enabled {
                    ProtectionState::Excluded
                } else {
                    ProtectionState::Off
                },
                true,
            )
        };
        let persist = |enabled| {
            writes.borrow_mut().push(enabled);
            Ok(())
        };
        let on = change_privacy(ProtectionState::Off, false, true, apply, persist);
        assert_eq!(
            on,
            PrivacyStatus {
                state: ProtectionState::Excluded,
                requested: true,
                error: None
            }
        );
        let off = change_privacy(on.state, true, false, apply, persist);
        assert_eq!(
            off,
            PrivacyStatus {
                state: ProtectionState::Off,
                requested: false,
                error: None
            }
        );
        assert_eq!(*writes.borrow(), vec![true, false]);
    }

    #[test]
    fn privacy_native_failure_is_reported_without_claiming_or_saving_protection() {
        let result = change_privacy(
            ProtectionState::Off,
            false,
            true,
            |_| (ProtectionState::Off, true),
            |_| panic!("failed affinity must not be saved"),
        );
        assert_eq!(result.state, ProtectionState::Off);
        assert_eq!(result.error, Some("native_failed"));
        let result = change_privacy(
            ProtectionState::Excluded,
            true,
            false,
            |_| (ProtectionState::Excluded, false),
            |_| panic!("failed affinity must not be saved"),
        );
        assert_eq!(result.state, ProtectionState::Excluded);
        assert_eq!(result.error, Some("native_failed"));
        let unsupported = change_privacy(
            ProtectionState::Unsupported,
            false,
            true,
            |_| (ProtectionState::Unsupported, false),
            |_| panic!("unsupported platform must not save"),
        );
        assert_eq!(unsupported.error, Some("unsupported"));
    }

    #[test]
    fn privacy_distinguishes_unconfirmed_and_legacy_states_and_recovers_from_save_failure() {
        let unknown = change_privacy(
            ProtectionState::Off,
            false,
            true,
            |_| (ProtectionState::Unknown, true),
            |requested| {
                assert!(requested);
                Ok(())
            },
        );
        assert_eq!(unknown.state, ProtectionState::Unknown);
        assert_eq!(unknown.error, Some("unconfirmed"));
        assert!(unknown.requested);
        let monitor = PrivacyStatus::observed(ProtectionState::MonitorOnly, true);
        assert_eq!(monitor.error, None);
        let attempts = RefCell::new(Vec::new());
        let result = change_privacy(
            ProtectionState::Off,
            false,
            true,
            |enabled| {
                attempts.borrow_mut().push(enabled);
                (
                    if enabled {
                        ProtectionState::Excluded
                    } else {
                        ProtectionState::Off
                    },
                    true,
                )
            },
            |_| Err(AiError::SettingsUnavailable),
        );
        assert_eq!(result.state, ProtectionState::Off);
        assert_eq!(result.error, Some("save_failed"));
        assert_eq!(*attempts.borrow(), vec![true, false]);
        assert_eq!(
            PrivacyStatus::observed(ProtectionState::Off, true).error,
            Some("native_failed")
        );
    }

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
        let shortcuts = ActiveShortcut::default();
        let translation = TRANSLATION_SHORTCUT.parse::<Shortcut>().unwrap();
        assert!(shortcuts.matches(&translation, Intent::Translation));
        assert!(!shortcuts.matches(&translation, Intent::Capture));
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
