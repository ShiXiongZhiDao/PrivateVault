#![forbid(unsafe_code)]

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use crate::manager::{ManagerTaskStatusDto, emit_status};
use crate::{AppState, SafeError};
use serde::Serialize;
use tauri::{AppHandle, Manager};
use vault_core::VaultError;
use vault_manager_backup::{
    BackupCredential, BackupError, BackupSummary, ClosedVaultLock,
    create_backup as create_backup_file, inspect_backup as inspect_backup_file,
    restore_backup as restore_backup_file, verify_backup as verify_backup_file,
};

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupHeaderDto {
    pub vault_id: String,
    pub created_at: i64,
    pub entry_count: u64,
    pub total_file_bytes: u64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupEntryDto {
    pub path: String,
    pub file_len: u64,
    pub sha256: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupSummaryDto {
    pub header: BackupHeaderDto,
    pub entries: Vec<BackupEntryDto>,
}

impl From<BackupSummary> for BackupSummaryDto {
    fn from(value: BackupSummary) -> Self {
        Self {
            header: BackupHeaderDto {
                vault_id: hex(&value.header.vault_id),
                created_at: value.header.created_at,
                entry_count: value.header.entry_count,
                total_file_bytes: value.header.total_file_bytes,
            },
            entries: value
                .entries
                .into_iter()
                .map(|entry| BackupEntryDto {
                    path: entry.path,
                    file_len: entry.file_len,
                    sha256: hex(&entry.sha256),
                })
                .collect(),
        }
    }
}

#[tauri::command]
pub fn create_backup(app: AppHandle, dest_path: String) -> Result<String, SafeError> {
    let status = app.state::<AppState>().vault_manager.get_vault_status();
    if !status.locked {
        return Err(VaultError::ManagerBusy.into());
    }
    let vault_path = status.path.ok_or(VaultError::ManagerCorrupt)?;
    let destination = PathBuf::from(dest_path);
    let (task_id, entry) = app.state::<AppState>().manager_tasks.start("backup");
    let task_app = app.clone();
    let status = Arc::clone(&entry.status);
    let cancel = entry.cancel.clone();
    std::thread::spawn(move || {
        emit_status(&task_app, &status);
        let result = (|| {
            let lock = ClosedVaultLock::acquire(&vault_path)?;
            create_backup_file(&vault_path, &destination, &lock, &cancel).map(|_| ())
        })();
        finish_backup_task(&task_app, &status, result);
    });
    Ok(task_id)
}

#[tauri::command]
pub fn inspect_backup(_app: AppHandle, path: String) -> Result<BackupSummaryDto, SafeError> {
    inspect_backup_file(&PathBuf::from(path))
        .map(Into::into)
        .map_err(|error| SafeError::from(error.safe_error()))
}

#[tauri::command]
pub fn verify_backup(
    app: AppHandle,
    path: String,
    password: Option<String>,
    recovery_code: Option<String>,
) -> Result<String, SafeError> {
    if password.is_some() && recovery_code.is_some() {
        return Err(VaultError::InvalidInput("provide at most one credential").into());
    }
    let path = PathBuf::from(path);
    let key = inspect_backup_file(&path)
        .map(|summary| hex(&summary.header.vault_id))
        .map_err(|error| SafeError::from(error.safe_error()))?;
    let limiter = Arc::clone(&app.state::<AppState>().rate_limiter);
    limiter.check(&key).map_err(SafeError::from)?;
    let (task_id, entry) = app.state::<AppState>().manager_tasks.start("verify-backup");
    let task_app = app.clone();
    let status = Arc::clone(&entry.status);
    let credentialed = password.is_some() || recovery_code.is_some();
    std::thread::spawn(move || {
        emit_status(&task_app, &status);
        let credential = match (password.as_deref(), recovery_code.as_deref()) {
            (Some(password), None) => Some(BackupCredential::Password(password)),
            (None, Some(recovery)) => Some(BackupCredential::Recovery(recovery)),
            _ => None,
        };
        let result = verify_backup_file(&path, credential)
            .map(|_| ())
            .map_err(BackupError::from);
        if credentialed {
            match &result {
                Ok(()) => limiter.success(&key),
                Err(error)
                    if matches!(error.safe_error().category, "wrong_password" | "corrupt") =>
                {
                    limiter.failure(&key)
                }
                Err(_) => {}
            }
        }
        finish_backup_task(&task_app, &status, result);
    });
    Ok(task_id)
}

#[tauri::command]
pub fn restore_backup(
    app: AppHandle,
    path: String,
    password: Option<String>,
    recovery_code: Option<String>,
    dest_parent: String,
    name: Option<String>,
    full_verify: bool,
) -> Result<String, SafeError> {
    if password.is_some() == recovery_code.is_some() {
        return Err(VaultError::InvalidInput("provide exactly one credential").into());
    }
    if !app
        .state::<AppState>()
        .vault_manager
        .get_vault_status()
        .locked
    {
        return Err(VaultError::ManagerBusy.into());
    }
    let path = PathBuf::from(path);
    let key = inspect_backup_file(&path)
        .map(|summary| hex(&summary.header.vault_id))
        .map_err(|error| SafeError::from(error.safe_error()))?;
    let limiter = Arc::clone(&app.state::<AppState>().rate_limiter);
    limiter.check(&key).map_err(SafeError::from)?;
    let dest_parent = PathBuf::from(dest_parent);
    let (task_id, entry) = app.state::<AppState>().manager_tasks.start("restore");
    let task_app = app.clone();
    let status = Arc::clone(&entry.status);
    let cancel = entry.cancel.clone();
    std::thread::spawn(move || {
        emit_status(&task_app, &status);
        let credential = match (password.as_deref(), recovery_code.as_deref()) {
            (Some(password), None) => BackupCredential::Password(password),
            (None, Some(recovery)) => BackupCredential::Recovery(recovery),
            _ => {
                let result = Err(BackupError::from(VaultError::InvalidInput(
                    "provide exactly one credential",
                )));
                finish_backup_task(&task_app, &status, result);
                return;
            }
        };
        let result = (|| -> Result<(), BackupError> {
            if full_verify {
                verify_backup_file(&path, Some(credential)).map_err(BackupError::from)?;
            }
            restore_backup_file(&path, credential, &dest_parent, name.as_deref(), &cancel)
                .map(|_| ())
        })();
        match &result {
            Ok(()) => limiter.success(&key),
            Err(error) if matches!(error.safe_error().category, "wrong_password" | "corrupt") => {
                limiter.failure(&key)
            }
            Err(_) => {}
        }
        finish_backup_task(&task_app, &status, result);
    });
    Ok(task_id)
}

fn finish_backup_task(
    app: &AppHandle,
    status: &Mutex<ManagerTaskStatusDto>,
    result: Result<(), BackupError>,
) {
    let (state, error) = match result {
        Ok(()) => ("completed".to_owned(), None),
        Err(error) => {
            let safe = error.safe_error();
            let state = if safe.category == "cancelled" {
                "cancelled"
            } else {
                "failed"
            };
            (
                state.to_owned(),
                Some((safe.category.to_owned(), safe.code)),
            )
        }
    };
    {
        let mut status = status.lock().unwrap_or_else(|error| error.into_inner());
        status.state = state;
        status.error_category = error.as_ref().map(|value| value.0.clone());
        status.error_code = error.map(|value| value.1);
    }
    emit_status(app, status);
}

fn hex(value: &[u8]) -> String {
    value.iter().map(|byte| format!("{byte:02x}")).collect()
}
