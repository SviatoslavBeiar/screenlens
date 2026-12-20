use crate::capture::Intent;
use std::{
    borrow::Cow,
    fs::File,
    io::Read,
    path::{Path, PathBuf},
    sync::Mutex,
};

use serde::{Deserialize, Serialize};
use tauri::{ipc::Channel, AppHandle, Emitter, Manager, WebviewWindow};
use tokio_util::sync::CancellationToken;

use crate::{
    ai::{
        gemini::{AnalysisInput, GeminiProvider, ModelId, MAX_PNG},
        prompt, validate_context, validate_language, AiError, Mode, Turn,
    },
    capture::Sessions,
    capture_lifecycle::CaptureState,
    credentials::{self, CredentialStatus, Vault},
    ASSISTANT,
};

const FIXTURE: &[u8] = include_bytes!("../../src/assets/gemini-sample.png");

pub struct GeminiSettings {
    vault: Mutex<Vault>,
    provider: Result<GeminiProvider, AiError>,
    gate: Mutex<Gate>,
}

impl GeminiSettings {
    pub fn new() -> Self {
        Self {
            vault: Mutex::new(Vault::new()),
            provider: GeminiProvider::new(),
            gate: Mutex::new(Gate::default()),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
struct Ticket {
    session_id: u32,
    request_id: u32,
}

struct Active {
    ticket: Ticket,
    cancel: CancellationToken,
}

struct Gate {
    session_id: u32,
    next_request: u32,
    active: Option<Active>,
    dialog_open: bool,
    finalizing: bool,
}

impl Default for Gate {
    fn default() -> Self {
        Self {
            session_id: 1,
            next_request: 1,
            active: None,
            dialog_open: false,
            finalizing: false,
        }
    }
}

impl Gate {
    fn ensure_idle(&self) -> Result<(), AiError> {
        if self.active.is_some() || self.dialog_open || self.finalizing {
            Err(AiError::Busy)
        } else {
            Ok(())
        }
    }

    fn check(&self, ticket: Ticket) -> Result<(), AiError> {
        self.ensure_idle()?;
        if ticket.session_id != self.session_id || ticket.request_id != self.next_request {
            return Err(AiError::StaleRequest);
        }
        Ok(())
    }

    fn begin(&mut self, ticket: Ticket) -> Result<CancellationToken, AiError> {
        self.check(ticket)?;
        let cancel = CancellationToken::new();
        self.next_request = self.next_request.wrapping_add(1);
        self.active = Some(Active {
            ticket,
            cancel: cancel.clone(),
        });
        Ok(cancel)
    }

    fn cancel(&self, ticket: Ticket) -> Result<(), AiError> {
        let active = self
            .active
            .as_ref()
            .filter(|active| active.ticket == ticket && ticket.session_id == self.session_id)
            .ok_or(AiError::StaleRequest)?;
        active.cancel.cancel();
        Ok(())
    }

    fn invalidate(&mut self) {
        if let Some(active) = &self.active {
            active.cancel.cancel();
        }
        self.session_id = self.session_id.wrapping_add(1);
    }

    fn finish(&mut self, ticket: Ticket, result: Result<(), AiError>) -> Option<AnalysisKind> {
        if self.active.as_ref()?.ticket != ticket {
            return None;
        }
        let active = self.active.take()?;
        if active.cancel.is_cancelled() {
            return Some(AnalysisKind::Cancelled);
        }
        Some(match result {
            Ok(()) => AnalysisKind::Done,
            Err(AiError::Cancelled) => AnalysisKind::Cancelled,
            Err(code) => AnalysisKind::Error { code },
        })
    }
}

#[derive(Serialize)]
pub struct AnalysisEvent {
    #[serde(flatten)]
    ticket: Ticket,
    #[serde(flatten)]
    event: AnalysisKind,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum AnalysisKind {
    Delta { text: String },
    Done,
    Cancelled,
    Error { code: AiError },
    HistoryError { code: crate::history::HistoryError },
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Preferences {
    model_id: String,
    pub target_language: String,
    #[serde(default, deserialize_with = "desktop_or_default")]
    pub desktop: crate::desktop::DesktopPreferences,
    #[serde(default, deserialize_with = "history_or_default")]
    pub history: crate::history::HistoryPreferences,
}

fn desktop_or_default<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<crate::desktop::DesktopPreferences, D::Error> {
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(serde_json::from_value(value).unwrap_or_default())
}

fn history_or_default<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<crate::history::HistoryPreferences, D::Error> {
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(serde_json::from_value(value).unwrap_or_default())
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            model_id: String::new(),
            target_language: "en".into(),
            desktop: Default::default(),
            history: Default::default(),
        }
    }
}

impl Preferences {
    fn canonicalize(mut self) -> Result<Self, AiError> {
        self.desktop.sanitize();
        self.history.sanitize();
        validate_language(&self.target_language)?;
        if !self.model_id.is_empty() {
            self.model_id = ModelId::parse(&self.model_id)?.as_str().to_owned();
        }
        Ok(self)
    }

    pub fn load(path: &Path) -> Result<Self, AiError> {
        let file = match File::open(path) {
            Ok(file) => file,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Self::default())
            }
            Err(_) => return Err(AiError::SettingsUnavailable),
        };
        let mut bytes = Vec::new();
        file.take(4097)
            .read_to_end(&mut bytes)
            .map_err(|_| AiError::SettingsUnavailable)?;
        if bytes.len() > 4096 {
            return Err(AiError::SettingsUnavailable);
        }
        let mut prefs =
            serde_json::from_slice::<Self>(&bytes).map_err(|_| AiError::SettingsUnavailable)?;
        if validate_language(&prefs.target_language).is_err() {
            prefs.target_language = Self::default().target_language;
        }
        if !prefs.model_id.is_empty() && ModelId::parse(&prefs.model_id).is_err() {
            prefs.model_id.clear();
        }
        prefs
            .canonicalize()
            .map_err(|_| AiError::SettingsUnavailable)
    }

    pub fn save(self, path: &Path) -> Result<(), AiError> {
        let prefs = self.canonicalize()?;
        let folder = path.parent().ok_or(AiError::SettingsUnavailable)?;
        std::fs::create_dir_all(folder).map_err(|_| AiError::SettingsUnavailable)?;
        let mut temp =
            tempfile::NamedTempFile::new_in(folder).map_err(|_| AiError::SettingsUnavailable)?;
        serde_json::to_writer(&mut temp, &prefs).map_err(|_| AiError::SettingsUnavailable)?;
        temp.as_file()
            .sync_all()
            .map_err(|_| AiError::SettingsUnavailable)?;
        temp.persist(path)
            .map_err(|_| AiError::SettingsUnavailable)?;
        Ok(())
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsView {
    preferences: Preferences,
    settings_error: Option<AiError>,
    credential_status: CredentialStatus,
    session_id: u32,
    next_request_id: u32,
}

pub fn settings_path(app: &AppHandle) -> Result<PathBuf, AiError> {
    app.path()
        .app_config_dir()
        .map(|directory| directory.join("gemini-settings.json"))
        .map_err(|_| AiError::SettingsUnavailable)
}

fn permit(window: &WebviewWindow) -> Result<(), AiError> {
    if window.label() == ASSISTANT {
        Ok(())
    } else {
        Err(AiError::WrongWindow)
    }
}

pub fn while_idle<T>(app: &AppHandle, action: impl FnOnce() -> T) -> Result<T, AiError> {
    let state = app.state::<GeminiSettings>();
    let gate = state.gate.lock().unwrap();
    gate.ensure_idle()?;
    Ok(action())
}

pub fn session_token(app: &AppHandle) -> u32 {
    app.state::<GeminiSettings>()
        .gate
        .lock()
        .unwrap()
        .session_id
}

pub fn restore_if_current(
    app: &AppHandle,
    token: u32,
    revision: u32,
    saved: crate::history::Restored,
) -> Result<(), AiError> {
    let state = app.state::<GeminiSettings>();
    let mut gate = state.gate.lock().unwrap();
    gate.ensure_idle()?;
    let captures = app.state::<CaptureState>();
    let mut captures = captures.lock().unwrap();
    if gate.session_id != token || captures.revision() != revision {
        return Err(AiError::StaleCapture);
    }
    captures.restore(saved).map_err(|_| AiError::Busy)?;
    gate.invalidate();
    Ok(())
}

pub fn dismiss(app: &AppHandle) {
    app.state::<GeminiSettings>()
        .gate
        .lock()
        .unwrap()
        .invalidate();
    let _ = app.emit_to(
        tauri::EventTarget::webview_window(ASSISTANT),
        "gemini-settings-dismissed",
        (),
    );
}

#[tauri::command]
pub fn gemini_settings(window: WebviewWindow) -> Result<SettingsView, AiError> {
    permit(&window)?;
    let state = window.state::<GeminiSettings>();
    let (preferences, settings_error) =
        match settings_path(window.app_handle()).and_then(|path| Preferences::load(&path)) {
            Ok(prefs) => (prefs, None),
            Err(code) => (Preferences::default(), Some(code)),
        };
    let credential_status = state.vault.lock().unwrap().status();
    let gate = state.gate.lock().unwrap();
    Ok(SettingsView {
        preferences,
        settings_error,
        credential_status,
        session_id: gate.session_id,
        next_request_id: gate.next_request,
    })
}

#[tauri::command]
pub fn save_gemini_preferences(
    window: WebviewWindow,
    mut preferences: Preferences,
) -> Result<(), AiError> {
    permit(&window)?;
    let state = window.state::<GeminiSettings>();
    let mut gate = state.gate.lock().unwrap();
    gate.ensure_idle()?;
    let path = settings_path(window.app_handle())?;
    let existing = Preferences::load(&path).unwrap_or_default();
    preferences.desktop = existing.desktop;
    preferences.history = existing.history;
    preferences.save(&path)?;
    gate.invalidate();
    Ok(())
}

#[tauri::command]
pub fn enter_gemini_key(window: WebviewWindow) -> Result<(), AiError> {
    permit(&window)?;
    let state = window.state::<GeminiSettings>();
    {
        let mut gate = state.gate.lock().unwrap();
        gate.ensure_idle()?;
        if state.vault.lock().unwrap().status() == CredentialStatus::Unavailable {
            return Err(AiError::VaultUnavailable);
        }
        gate.dialog_open = true;
    }
    let submitted = credentials::prompt(&window);
    let mut gate = state.gate.lock().unwrap();
    gate.dialog_open = false;
    if let Some(key) = submitted? {
        state.vault.lock().unwrap().save(&key)?;
        gate.invalidate();
    }
    Ok(())
}

#[tauri::command]
pub fn remove_gemini_key(window: WebviewWindow) -> Result<(), AiError> {
    permit(&window)?;
    let state = window.state::<GeminiSettings>();
    let mut gate = state.gate.lock().unwrap();
    gate.ensure_idle()?;
    state.vault.lock().unwrap().remove()?;
    gate.invalidate();
    Ok(())
}

#[tauri::command]
pub async fn test_gemini_connection(window: WebviewWindow) -> Result<(), AiError> {
    permit(&window)?;
    let state = window.state::<GeminiSettings>();
    state.gate.lock().unwrap().ensure_idle()?;
    let key = state.vault.lock().unwrap().read()?;
    let preferences = Preferences::load(&settings_path(window.app_handle())?)?;
    let model = ModelId::parse(&preferences.model_id)?;
    let provider = state.provider.as_ref().map_err(|code| *code)?;
    provider.check_model(&key, &model).await
}

#[derive(Clone, Copy, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
enum AnalysisImage {
    Synthetic,
    Capture { capture_session_id: u32 },
}

impl AnalysisImage {
    fn capture_id(self) -> Option<u32> {
        match self {
            Self::Synthetic => None,
            Self::Capture { capture_session_id } => Some(capture_session_id),
        }
    }

    fn history(self, captures: &Sessions, follow_up: bool) -> Result<Vec<Turn>, AiError> {
        if !follow_up {
            return Ok(Vec::new());
        }
        let id = self.capture_id().ok_or(AiError::NoConversation)?;
        let history = &captures
            .reviewed(id)
            .map_err(|_| AiError::StaleCapture)?
            .conversation;
        if history.is_empty() {
            return Err(AiError::NoConversation);
        }
        validate_context(history)?;
        Ok(history.clone())
    }
    fn reviewed_png(
        self,
        captures: &Sessions,
        approved: bool,
    ) -> Result<Cow<'static, [u8]>, AiError> {
        if !approved {
            return Err(AiError::ConsentRequired);
        }
        match self {
            Self::Synthetic => Ok(Cow::Borrowed(FIXTURE)),
            Self::Capture { capture_session_id } => {
                let preview = captures
                    .reviewed(capture_session_id)
                    .map_err(|_| AiError::StaleCapture)?;
                if preview.png.len() > MAX_PNG {
                    return Err(AiError::ImageTooLarge);
                }
                Ok(Cow::Owned(preview.png.clone()))
            }
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AnalysisRequest {
    session_id: u32,
    request_id: u32,
    mode: Mode,
    target_language: Option<String>,
    image: AnalysisImage,
    approved: bool,
    question: Option<String>,
    #[serde(default)]
    follow_up: bool,
}

#[tauri::command]
pub fn start_analysis(
    window: WebviewWindow,
    request: AnalysisRequest,
    channel: Channel<AnalysisEvent>,
) -> Result<(), AiError> {
    permit(&window)?;
    let app = window.app_handle();
    let state = app.state::<GeminiSettings>();
    let ticket = Ticket {
        session_id: request.session_id,
        request_id: request.request_id,
    };
    let mut gate = state.gate.lock().unwrap();
    gate.check(ticket)?;
    if request.image.capture_id().is_some()
        && app.state::<CaptureState>().lock().unwrap().intent != Intent::Capture
    {
        return Err(AiError::StaleCapture);
    }
    let png = request.image.reviewed_png(
        &app.state::<CaptureState>().lock().unwrap(),
        request.approved,
    )?;
    let history = request.image.history(
        &app.state::<CaptureState>().lock().unwrap(),
        request.follow_up,
    )?;
    if request.follow_up && request.mode != Mode::Ask {
        return Err(AiError::InvalidQuestion);
    }
    let key = state.vault.lock().unwrap().read()?;
    let preferences = Preferences::load(&settings_path(app)?)?;
    let model = ModelId::parse(&preferences.model_id)?;
    let history_preferences = preferences.history;
    let history_epoch = app.state::<crate::history::HistoryStore>().epoch();
    let language = request
        .target_language
        .unwrap_or(preferences.target_language);
    if matches!(request.mode, Mode::Translate) {
        validate_language(&language)?;
    }
    let question = prompt(request.mode, &language, request.question.as_deref())?;
    let provider = state.provider.clone()?;
    let cancel = gate.begin(ticket)?;
    let capture_id = request.image.capture_id();
    if let Some(id) = capture_id {
        if !request.follow_up {
            if let Some(preview) = app.state::<CaptureState>().lock().unwrap().reviewed_mut(id) {
                preview.conversation.clear();
                preview.history_id = None;
            }
        }
    }
    drop(gate);
    let task_app = app.clone();
    tauri::async_runtime::spawn(async move {
        let state = task_app.state::<GeminiSettings>();
        let mut answer = String::new();
        let result = provider
            .stream(
                AnalysisInput {
                    key: &key,
                    model: &model,
                    question: &question,
                    history: &history,
                    png: &png,
                },
                &cancel,
                |text| {
                    let gate = state.gate.lock().unwrap();
                    if gate.session_id != ticket.session_id || cancel.is_cancelled() {
                        return Err(AiError::Cancelled);
                    }
                    answer.push_str(text);
                    channel
                        .send(AnalysisEvent {
                            ticket,
                            event: AnalysisKind::Delta { text: text.into() },
                        })
                        .map_err(|_| AiError::Cancelled)
                },
            )
            .await;
        let (event, exchange) = {
            let mut gate = state.gate.lock().unwrap();
            let event = gate.finish(ticket, result);
            let mut exchange = None;
            if matches!(event, Some(AnalysisKind::Done)) && gate.session_id == ticket.session_id {
                if let Some(id) = capture_id {
                    if let Some(preview) = task_app
                        .state::<CaptureState>()
                        .lock()
                        .unwrap()
                        .reviewed_mut(id)
                    {
                        if history_preferences.enabled {
                            exchange = Some(crate::history::Exchange {
                                epoch: history_epoch,
                                preferences: history_preferences,
                                existing: preview.history_id,
                                completion: uuid::Uuid::new_v4().to_string(),
                                mode: request.mode,
                                model: model.as_str().to_owned(),
                                question: question.clone(),
                                answer: answer.clone(),
                                width: preview.meta.width,
                                height: preview.meta.height,
                                png: (history_preferences.save_screenshots
                                    && preview.history_id.is_none())
                                .then(|| png.to_vec()),
                            });
                        }
                        preview.conversation.push(Turn { question, answer });
                    }
                }
            }
            gate.finalizing = exchange.is_some();
            (event, exchange)
        };
        if let Some(exchange) = exchange {
            let worker_app = task_app.clone();
            let saved = tauri::async_runtime::spawn_blocking(move || {
                worker_app
                    .state::<crate::history::HistoryStore>()
                    .save(exchange)
            })
            .await
            .unwrap_or(Err(crate::history::HistoryError::Unavailable));
            let mut gate = state.gate.lock().unwrap();
            gate.finalizing = false;
            if gate.session_id == ticket.session_id {
                match saved {
                    Ok(Some(history_id)) => {
                        if let Some(id) = capture_id {
                            if let Some(preview) = task_app
                                .state::<CaptureState>()
                                .lock()
                                .unwrap()
                                .reviewed_mut(id)
                            {
                                preview.history_id = Some(history_id);
                            }
                        }
                    }
                    Err(code) => {
                        let _ = channel.send(AnalysisEvent {
                            ticket,
                            event: AnalysisKind::HistoryError { code },
                        });
                    }
                    Ok(None) => {}
                }
            }
        }
        if let Some(event) = event {
            let _ = channel.send(AnalysisEvent { ticket, event });
        }
    });
    Ok(())
}

pub async fn overlay_request(
    app: &AppHandle,
    body: serde_json::Value,
    png: Option<&[u8]>,
    cancel: &CancellationToken,
) -> Result<String, AiError> {
    let state = app.state::<GeminiSettings>();
    let model = ModelId::parse(&Preferences::load(&settings_path(app)?)?.model_id)?;
    let key = state.vault.lock().unwrap().read()?;
    state
        .provider
        .clone()?
        .structured(&key, &model, body, png, cancel)
        .await
}
fn approved_overlay(
    sessions: &Sessions,
    id: u32,
    approved: bool,
) -> Result<&crate::capture::Preview, AiError> {
    if !approved {
        return Err(AiError::ConsentRequired);
    }
    if sessions.intent == Intent::Capture {
        return Err(AiError::StaleCapture);
    }
    sessions.reviewed(id).map_err(|_| AiError::StaleCapture)
}

#[tauri::command]
pub async fn translate_region(
    window: WebviewWindow,
    session_id: u32,
    request_id: u32,
    capture_session_id: u32,
    language: String,
    smart: Option<bool>,
    approved: bool,
) -> Result<(), AiError> {
    permit(&window)?;
    let app = window.app_handle();
    let state = app.state::<GeminiSettings>();
    let ticket = Ticket {
        session_id,
        request_id,
    };
    let smart = smart.unwrap_or(false);
    if !smart {
        validate_language(&language)?;
    }
    let (png, region, display, cancel) = {
        let mut gate = state.gate.lock().unwrap();
        gate.check(ticket)?;
        let sessions = app.state::<CaptureState>();
        let sessions = sessions.lock().unwrap();
        let preview = approved_overlay(&sessions, capture_session_id, approved)?;
        if smart != (sessions.intent == Intent::Smart) {
            return Err(AiError::ConsentRequired);
        }
        let png = preview.png.clone();
        let region = preview.screen_region;
        (
            png,
            region,
            sessions.source_display.ok_or(AiError::StaleCapture)?,
            gate.begin(ticket)?,
        )
    };
    let result = async {
        let detected = crate::translation::detect(png.clone(), region, &cancel).await;
        let blocks = match detected {
            Err(AiError::NoText | AiError::OcrUnavailable | AiError::OcrLimit) if smart => vec![],
            other => other?,
        };
        if smart {
            let body = crate::smart::request(&blocks, region.width, region.height);
            let raw = overlay_request(app, body, Some(&png), &cancel).await?;
            let data = crate::smart::Analysis::parse(&raw, &blocks, region.width, region.height)?;
            if !crate::capture_lifecycle::display_still_present(app, display) {
                return Err(AiError::StaleCapture);
            }
            return crate::translation::present(app, region, vec![], Some(data), &cancel).await;
        }
        let texts = blocks.iter().map(|b| b.text.clone()).collect::<Vec<_>>();
        let preferences = Preferences::load(&settings_path(app)?)?;
        let model = ModelId::parse(&preferences.model_id)?;
        let key = state.vault.lock().unwrap().read()?;
        let provider = state.provider.clone()?;
        let response = provider
            .translate_blocks(&key, &model, &language, &texts, &cancel)
            .await?;
        let translated = crate::translation::translated(blocks, &response)?;
        if cancel.is_cancelled() {
            return Err(AiError::Cancelled);
        }
        if !crate::capture_lifecycle::display_still_present(app, display) {
            return Err(AiError::StaleCapture);
        }
        crate::translation::present(app, region, translated, None, &cancel).await
    }
    .await;
    let outcome = {
        let mut gate = state.gate.lock().unwrap();
        let outcome = gate.finish(ticket, result);
        if matches!(outcome, Some(AnalysisKind::Done)) {
            app.state::<CaptureState>()
                .lock()
                .unwrap()
                .discard(Some(capture_session_id));
        }
        outcome
    };
    match outcome {
        Some(AnalysisKind::Done) => {
            crate::capture_lifecycle::notify(app, ASSISTANT);
            Ok(())
        }
        other => {
            let _ = crate::translation::dismiss(app);
            match other {
                Some(AnalysisKind::Error { code }) => Err(code),
                _ => Err(AiError::Cancelled),
            }
        }
    }
}

#[tauri::command]
pub fn cancel_analysis(
    window: WebviewWindow,
    session_id: u32,
    request_id: u32,
) -> Result<(), AiError> {
    permit(&window)?;
    window
        .state::<GeminiSettings>()
        .gate
        .lock()
        .unwrap()
        .cancel(Ticket {
            session_id,
            request_id,
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::capture::Display;

    #[test]
    fn analysis_uses_the_reviewed_png_and_requires_approval_and_a_current_capture() {
        let mut captures = Sessions::default();
        let id = captures.begin().unwrap();
        let display = Display {
            x: 0,
            y: 0,
            width: 10,
            height: 10,
            scale: 1.0,
        };
        let frame = image::RgbaImage::from_pixel(10, 10, image::Rgba([1, 2, 3, 255]));
        captures.start_selection(id, display, frame).unwrap();
        let drag = serde_json::from_str(r#"{"start":{"x":1,"y":1},"end":{"x":8,"y":9}}"#).unwrap();
        let crop = captures.process(id, drag).unwrap().encode().unwrap();
        captures.finish(id, Ok(crop));

        let request = || AnalysisImage::Capture {
            capture_session_id: id,
        };
        assert!(matches!(
            approved_overlay(&captures, id, true),
            Err(AiError::StaleCapture)
        ));
        captures.intent = Intent::Smart;
        assert!(matches!(
            approved_overlay(&captures, id, false),
            Err(AiError::ConsentRequired)
        ));
        captures.intent = Intent::Translation;
        assert!(matches!(
            approved_overlay(&captures, id, false),
            Err(AiError::ConsentRequired)
        ));
        assert!(approved_overlay(&captures, id, true).is_ok());
        assert!(matches!(
            approved_overlay(&captures, id + 1, true),
            Err(AiError::StaleCapture)
        ));
        let reviewed = &captures.reviewed(id).unwrap().png;
        assert_eq!(
            request().reviewed_png(&captures, true).unwrap().as_ref(),
            reviewed
        );
        assert_eq!(
            request().reviewed_png(&captures, false),
            Err(AiError::ConsentRequired)
        );
        assert!(matches!(
            request().history(&captures, true),
            Err(AiError::NoConversation)
        ));
        captures.reviewed_mut(id).unwrap().conversation.push(Turn {
            question: "Analyze".into(),
            answer: "Answer".into(),
        });
        assert_eq!(
            request().history(&captures, true).unwrap()[0].answer,
            "Answer"
        );
        assert!(request().history(&captures, false).unwrap().is_empty());
        captures.begin().unwrap();
        assert!(matches!(
            request().history(&captures, true),
            Err(AiError::StaleCapture)
        ));
        assert_eq!(
            request().reviewed_png(&captures, true),
            Err(AiError::StaleCapture)
        );
    }

    #[test]
    fn cancels_current_request_and_rejects_stale_session_and_reused_id() {
        let mut gate = Gate::default();
        let first = Ticket {
            session_id: 1,
            request_id: 1,
        };
        let wrong = Ticket {
            session_id: 1,
            request_id: 9,
        };
        let cancel = gate.begin(first).unwrap();
        assert!(matches!(gate.begin(first), Err(AiError::Busy)));
        assert_eq!(gate.cancel(wrong), Err(AiError::StaleRequest));
        gate.cancel(first).unwrap();
        assert!(cancel.is_cancelled());
        assert_eq!(gate.finish(first, Ok(())), Some(AnalysisKind::Cancelled));
        assert_eq!(gate.finish(first, Ok(())), None);
        assert!(matches!(gate.begin(first), Err(AiError::StaleRequest)));
        let second = Ticket {
            session_id: 1,
            request_id: 2,
        };
        let cancel = gate.begin(second).unwrap();
        gate.invalidate();
        assert!(cancel.is_cancelled());
        assert_eq!(gate.cancel(second), Err(AiError::StaleRequest));
        assert_eq!(
            gate.finish(second, Err(AiError::Network)),
            Some(AnalysisKind::Cancelled)
        );
        assert!(matches!(
            gate.begin(Ticket {
                session_id: 1,
                request_id: 3
            }),
            Err(AiError::StaleRequest)
        ));
        let fresh = Ticket {
            session_id: 2,
            request_id: 3,
        };
        gate.begin(fresh).unwrap();
        assert_eq!(gate.finish(fresh, Ok(())), Some(AnalysisKind::Done));
    }

    #[test]
    fn preferences_preserve_legacy_fields_persist_desktop_and_reject_unknown_fields() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("config/gemini-settings.json");
        let empty = Preferences::load(&path).unwrap();
        assert_eq!(empty.model_id, "");
        assert_eq!(empty.target_language, "en");
        assert_eq!(empty.desktop.shortcut, crate::desktop::DEFAULT_SHORTCUT);
        assert!(empty.desktop.pinned);
        assert!(!empty.desktop.privacy_mode);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, r#"{"modelId":"old","targetLanguage":"pl"}"#).unwrap();
        let old = Preferences::load(&path).unwrap();
        assert_eq!(old.desktop.last_mode, Mode::Explain);
        assert!(!old.desktop.privacy_mode);
        assert_eq!(old.target_language, "pl");
        assert_eq!(old.history, Default::default());
        std::fs::write(
            &path,
            r#"{"modelId":"old","targetLanguage":"pl","history":{"enabled":"bad"}}"#,
        )
        .unwrap();
        let fallback = Preferences::load(&path).unwrap();
        assert_eq!(fallback.model_id, "old");
        assert_eq!(fallback.history, Default::default());
        std::fs::write(
            &path,
            r#"{"modelId":"old","targetLanguage":"pl","desktop":{"lastMode":"bad"}}"#,
        )
        .unwrap();
        let fallback = Preferences::load(&path).unwrap();
        assert_eq!(fallback.model_id, "old");
        assert_eq!(fallback.target_language, "pl");
        assert_eq!(fallback.desktop.last_mode, Mode::Explain);
        std::fs::write(&path, r#"{"modelId":"old","targetLanguage":"pl","desktop":{"shortcut":"S","windowSize":{"width":1,"height":1}}}"#).unwrap();
        let fallback = Preferences::load(&path).unwrap();
        assert_eq!(fallback.desktop.shortcut, crate::desktop::DEFAULT_SHORTCUT);
        assert_eq!(fallback.desktop.window_size.width, 420);
        Preferences {
            model_id: "models/test-model".into(),
            target_language: "pt-BR".into(),
            ..Preferences::default()
        }
        .save(&path)
        .unwrap();
        let saved = Preferences::load(&path).unwrap();
        assert_eq!(saved.model_id, "test-model");
        assert_eq!(saved.target_language, "pt-BR");
        Preferences {
            model_id: "replacement".into(),
            target_language: "pl".into(),
            desktop: crate::desktop::DesktopPreferences {
                shortcut: "Ctrl+Shift+K".into(),
                smart_shortcut: "Ctrl+Alt+J".into(),
                translation_shortcut: "Ctrl+Alt+U".into(),
                pinned: false,
                privacy_mode: true,
                last_mode: Mode::Ask,
                window_size: crate::desktop::WindowSize {
                    width: 500,
                    height: 640,
                },
            },
            history: crate::history::HistoryPreferences {
                enabled: true,
                save_screenshots: true,
                retention_days: Some(7),
            },
        }
        .save(&path)
        .unwrap();
        let saved = Preferences::load(&path).unwrap();
        assert_eq!(saved.model_id, "replacement");
        assert_eq!(saved.desktop.shortcut, "Ctrl+Shift+K");
        assert_eq!(saved.desktop.smart_shortcut, "Ctrl+Alt+J");
        assert_eq!(saved.desktop.translation_shortcut, "Ctrl+Alt+U");
        assert!(!saved.desktop.pinned);
        assert!(saved.desktop.privacy_mode);
        assert!(saved.history.enabled && saved.history.save_screenshots);
        assert_eq!(saved.history.retention_days, Some(7));
        assert_eq!(saved.desktop.last_mode, Mode::Ask);
        assert_eq!(saved.desktop.window_size.width, 500);
        std::fs::write(
            &path,
            r#"{"modelId":"test","targetLanguage":"en","unexpected":true}"#,
        )
        .unwrap();
        assert!(matches!(
            Preferences::load(&path),
            Err(AiError::SettingsUnavailable)
        ));
    }
}
