use std::{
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
        gemini::{AnalysisInput, GeminiProvider, ModelId},
        validate_language, AiError, Mode,
    },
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
}

impl Default for Gate {
    fn default() -> Self {
        Self {
            session_id: 1,
            next_request: 1,
            active: None,
            dialog_open: false,
        }
    }
}

impl Gate {
    fn ensure_idle(&self) -> Result<(), AiError> {
        if self.active.is_some() || self.dialog_open {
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
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Preferences {
    model_id: String,
    target_language: String,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            model_id: String::new(),
            target_language: "en".into(),
        }
    }
}

impl Preferences {
    fn canonicalize(mut self) -> Result<Self, AiError> {
        validate_language(&self.target_language)?;
        if !self.model_id.is_empty() {
            self.model_id = ModelId::parse(&self.model_id)?.as_str().to_owned();
        }
        Ok(self)
    }

    fn load(path: &Path) -> Result<Self, AiError> {
        let file = match File::open(path) {
            Ok(file) => file,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Self::default())
            }
            Err(_) => return Err(AiError::SettingsUnavailable),
        };
        let mut bytes = Vec::new();
        file.take(1025)
            .read_to_end(&mut bytes)
            .map_err(|_| AiError::SettingsUnavailable)?;
        if bytes.len() > 1024 {
            return Err(AiError::SettingsUnavailable);
        }
        serde_json::from_slice::<Self>(&bytes)
            .map_err(|_| AiError::SettingsUnavailable)?
            .canonicalize()
            .map_err(|_| AiError::SettingsUnavailable)
    }

    fn save(self, path: &Path) -> Result<(), AiError> {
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

fn settings_path(app: &AppHandle) -> Result<PathBuf, AiError> {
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

pub fn busy(app: &AppHandle) -> bool {
    app.state::<GeminiSettings>()
        .gate
        .lock()
        .unwrap()
        .ensure_idle()
        .is_err()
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
    preferences: Preferences,
) -> Result<(), AiError> {
    permit(&window)?;
    let state = window.state::<GeminiSettings>();
    let mut gate = state.gate.lock().unwrap();
    gate.ensure_idle()?;
    preferences.save(&settings_path(window.app_handle())?)?;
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

#[tauri::command]
pub fn start_synthetic_analysis(
    window: WebviewWindow,
    session_id: u32,
    request_id: u32,
    mode: Mode,
    approved: bool,
    channel: Channel<AnalysisEvent>,
) -> Result<(), AiError> {
    permit(&window)?;
    if !approved {
        return Err(AiError::ConsentRequired);
    }
    let app = window.app_handle();
    let state = app.state::<GeminiSettings>();
    let ticket = Ticket {
        session_id,
        request_id,
    };
    let mut gate = state.gate.lock().unwrap();
    gate.check(ticket)?;
    let key = state.vault.lock().unwrap().read()?;
    let preferences = Preferences::load(&settings_path(app)?)?;
    let model = ModelId::parse(&preferences.model_id)?;
    let provider = state.provider.clone()?;
    let cancel = gate.begin(ticket)?;
    drop(gate);
    let task_app = app.clone();
    tauri::async_runtime::spawn(async move {
        let state = task_app.state::<GeminiSettings>();
        let result = provider
            .stream(
                AnalysisInput {
                    key: &key,
                    model: &model,
                    mode,
                    language: &preferences.target_language,
                    png: FIXTURE,
                },
                &cancel,
                |text| {
                    let gate = state.gate.lock().unwrap();
                    if gate.session_id != ticket.session_id || cancel.is_cancelled() {
                        return Err(AiError::Cancelled);
                    }
                    channel
                        .send(AnalysisEvent {
                            ticket,
                            event: AnalysisKind::Delta { text: text.into() },
                        })
                        .map_err(|_| AiError::Cancelled)
                },
            )
            .await;
        let event = state.gate.lock().unwrap().finish(ticket, result);
        if let Some(event) = event {
            let _ = channel.send(AnalysisEvent { ticket, event });
        }
    });
    Ok(())
}

#[tauri::command]
pub fn cancel_synthetic_analysis(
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
    fn preferences_persist_only_model_and_language_and_reject_unknown_fields() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("config/gemini-settings.json");
        let empty = Preferences::load(&path).unwrap();
        assert_eq!(empty.model_id, "");
        assert_eq!(empty.target_language, "en");
        Preferences {
            model_id: "models/test-model".into(),
            target_language: "pt-BR".into(),
        }
        .save(&path)
        .unwrap();
        let saved = Preferences::load(&path).unwrap();
        assert_eq!(saved.model_id, "test-model");
        assert_eq!(saved.target_language, "pt-BR");
        Preferences {
            model_id: "replacement".into(),
            target_language: "pl".into(),
        }
        .save(&path)
        .unwrap();
        assert_eq!(Preferences::load(&path).unwrap().model_id, "replacement");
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
