use keyring_core::{Entry, Error};
use serde::Serialize;
use zeroize::Zeroizing;

use crate::ai::AiError;

const MAX_KEY: usize = 512;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CredentialStatus {
    Missing,
    Configured,
    Unavailable,
}

pub struct Vault {
    entry: Option<Entry>,
}

impl Vault {
    pub fn new() -> Self {
        Self {
            entry: platform_entry().ok(),
        }
    }

    fn entry(&self) -> Result<&Entry, AiError> {
        self.entry.as_ref().ok_or(AiError::VaultUnavailable)
    }

    pub fn status(&self) -> CredentialStatus {
        match self.read() {
            Ok(_) | Err(AiError::InvalidKey) => CredentialStatus::Configured,
            Err(AiError::MissingKey) => CredentialStatus::Missing,
            Err(_) => CredentialStatus::Unavailable,
        }
    }

    pub fn read(&self) -> Result<Zeroizing<String>, AiError> {
        let value =
            self.entry()?
                .get_password()
                .map(Zeroizing::new)
                .map_err(|error| match error {
                    Error::NoEntry => AiError::MissingKey,
                    _ => AiError::VaultUnavailable,
                })?;
        validate_key(&value)?;
        Ok(value)
    }

    pub fn save(&self, key: &str) -> Result<(), AiError> {
        let entry = self.entry()?;
        validate_key(key)?;
        entry
            .set_password(key)
            .map_err(|_| AiError::VaultUnavailable)
    }

    pub fn remove(&self) -> Result<(), AiError> {
        match self.entry()?.delete_credential() {
            Ok(()) | Err(Error::NoEntry) => Ok(()),
            Err(_) => Err(AiError::VaultUnavailable),
        }
    }
}

fn validate_key(key: &str) -> Result<(), AiError> {
    if key.is_empty() || key.len() > MAX_KEY || !key.bytes().all(|c| c.is_ascii_graphic()) {
        Err(AiError::InvalidKey)
    } else {
        Ok(())
    }
}

#[cfg(windows)]
fn platform_entry() -> keyring_core::Result<Entry> {
    use std::{collections::HashMap, sync::Arc};
    let store: Arc<keyring_core::CredentialStore> = windows_native_keyring_store::Store::new()?;
    Entry::new_in_store_with_modifiers(
        &store,
        "ScreenLens",
        "Gemini",
        &HashMap::from([("target", "ScreenLens/Gemini"), ("persistence", "Local")]),
    )
}

#[cfg(not(windows))]
fn platform_entry() -> keyring_core::Result<Entry> {
    Err(Error::NoEntry)
}

#[cfg(windows)]
pub fn prompt(window: &tauri::WebviewWindow) -> Result<Option<Zeroizing<String>>, AiError> {
    use windows::{
        core::PCWSTR,
        Win32::{
            Foundation::{HINSTANCE, LPARAM},
            System::LibraryLoader::GetModuleHandleW,
            UI::WindowsAndMessaging::DialogBoxParamW,
        },
    };

    let owner = window
        .hwnd()
        .map_err(|_| AiError::NativeDialogUnavailable)?;
    let mut secret: Option<Zeroizing<String>> = None;
    // The modal dialog runs on the Tauri window thread, and the result outlives its callback.
    let result = unsafe {
        let module =
            GetModuleHandleW(PCWSTR::null()).map_err(|_| AiError::NativeDialogUnavailable)?;
        DialogBoxParamW(
            Some(HINSTANCE(module.0)),
            PCWSTR(std::ptr::without_provenance(101)),
            Some(owner),
            Some(dialog_proc),
            LPARAM((&mut secret as *mut Option<Zeroizing<String>>) as isize),
        )
    };
    if result == -1 {
        Err(AiError::NativeDialogUnavailable)
    } else {
        Ok(secret)
    }
}

#[cfg(not(windows))]
pub fn prompt(_: &tauri::WebviewWindow) -> Result<Option<Zeroizing<String>>, AiError> {
    Err(AiError::NativeDialogUnavailable)
}

#[cfg(windows)]
unsafe extern "system" fn dialog_proc(
    hwnd: windows::Win32::Foundation::HWND,
    message: u32,
    wparam: windows::Win32::Foundation::WPARAM,
    lparam: windows::Win32::Foundation::LPARAM,
) -> isize {
    use windows::{
        core::w,
        Win32::{
            Foundation::{LPARAM, WPARAM},
            UI::{
                Controls::{EM_EMPTYUNDOBUFFER, EM_SETLIMITTEXT},
                WindowsAndMessaging::*,
            },
        },
    };
    const KEY: i32 = 1001;
    const HELP: i32 = 1002;

    // The edit control and the result pointer belong to this dialog only.
    unsafe {
        let close = |result| {
            let _ = SetDlgItemTextW(hwnd, KEY, w!(""));
            SendDlgItemMessageW(hwnd, KEY, EM_EMPTYUNDOBUFFER, WPARAM(0), LPARAM(0));
            let _ = EndDialog(hwnd, result);
        };
        let command = (wparam.0 & 0xffff) as i32;
        match message {
            WM_INITDIALOG => {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, lparam.0);
                SendDlgItemMessageW(hwnd, KEY, EM_SETLIMITTEXT, WPARAM(MAX_KEY), LPARAM(0));
                1
            }
            WM_CLOSE => {
                close(0);
                1
            }
            WM_COMMAND if command == IDCANCEL.0 => {
                close(0);
                1
            }
            WM_COMMAND if command == IDOK.0 => {
                let mut input = Zeroizing::new([0u16; MAX_KEY + 1]);
                let length = GetDlgItemTextW(hwnd, KEY, &mut input[..]) as usize;
                let key = String::from_utf16(&input[..length])
                    .ok()
                    .map(Zeroizing::new);
                if let Some(key) = key.filter(|value| validate_key(value).is_ok()) {
                    let result =
                        GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Option<Zeroizing<String>>;
                    if let Some(result) = result.as_mut() {
                        *result = Some(key);
                    }
                    close(1);
                } else {
                    let _ = SetDlgItemTextW(
                        hwnd,
                        HELP,
                        w!("Enter a key without spaces or line breaks."),
                    );
                }
                1
            }
            _ => 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vault_reports_status_and_never_falls_back_when_unavailable() {
        let entry = Entry::new_with_credential(std::sync::Arc::new(keyring_core::mock::Cred {
            specifiers: ("test".into(), "test".into()),
            inner: Default::default(),
        }));
        let vault = Vault { entry: Some(entry) };
        assert_eq!(vault.status(), CredentialStatus::Missing);
        assert_eq!(vault.save("fake key"), Err(AiError::InvalidKey));
        vault.save("test_one").unwrap();
        assert_eq!(vault.status(), CredentialStatus::Configured);
        vault.save("test_two").unwrap();
        assert_eq!(vault.read().unwrap().as_str(), "test_two");
        vault
            .entry()
            .unwrap()
            .as_any()
            .downcast_ref::<keyring_core::mock::Cred>()
            .unwrap()
            .set_error(Error::Invalid("mock".into(), "vault fault".into()));
        assert_eq!(vault.status(), CredentialStatus::Unavailable);
        vault.remove().unwrap();
        assert_eq!(vault.status(), CredentialStatus::Missing);
        let unavailable = Vault { entry: None };
        assert_eq!(
            unavailable.save("test_three"),
            Err(AiError::VaultUnavailable)
        );
        assert!(matches!(unavailable.read(), Err(AiError::VaultUnavailable)));
    }
}
