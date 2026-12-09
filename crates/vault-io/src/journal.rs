#![forbid(unsafe_code)]

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use vault_security::{Result, VaultError};
use zeroize::Zeroizing;

use crate::windows;

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub struct JournalEntry {
    pub task_id: String,
    pub path: PathBuf,
}

#[derive(Debug, Deserialize, Serialize)]
struct JournalData {
    entries: Vec<JournalEntry>,
}

#[derive(Clone, Debug)]
pub struct CleanupJournal {
    path: PathBuf,
    data: Arc<Mutex<JournalData>>,
}

impl CleanupJournal {
    pub fn open(path: PathBuf) -> Result<Self> {
        let entries = match fs::read(&path) {
            Ok(encrypted) => {
                let plaintext = windows::unprotect_data(&encrypted).map_err(VaultError::from)?;
                let data: JournalData = serde_json::from_slice(&plaintext)
                    .map_err(|_| VaultError::MalformedContainer)?;
                data.entries
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Vec::new(),
            Err(error) => return Err(VaultError::from(error)),
        };
        Ok(Self {
            path,
            data: Arc::new(Mutex::new(JournalData { entries })),
        })
    }

    pub fn register(&self, task_id: &str, path: &Path) -> Result<()> {
        let mut data = self
            .data
            .lock()
            .map_err(|_| VaultError::ResourceExhausted)?;
        if data.entries.iter().any(|entry| entry.path == path) {
            return Ok(());
        }
        let mut updated = data.entries.clone();
        updated.push(JournalEntry {
            task_id: task_id.to_owned(),
            path: path.to_owned(),
        });
        self.save_locked(&JournalData {
            entries: updated.clone(),
        })?;
        data.entries = updated;
        Ok(())
    }

    pub fn unregister(&self, path: &Path) -> Result<()> {
        let mut data = self
            .data
            .lock()
            .map_err(|_| VaultError::ResourceExhausted)?;
        let mut updated = data.entries.clone();
        updated.retain(|entry| entry.path != path);
        if updated.len() != data.entries.len() {
            self.save_locked(&JournalData {
                entries: updated.clone(),
            })?;
            data.entries = updated;
        }
        Ok(())
    }

    pub fn entries(&self) -> Result<Vec<JournalEntry>> {
        let data = self
            .data
            .lock()
            .map_err(|_| VaultError::ResourceExhausted)?;
        Ok(data.entries.clone())
    }

    fn save_locked(&self, data: &JournalData) -> Result<()> {
        let plaintext =
            Zeroizing::new(serde_json::to_vec(data).map_err(|_| VaultError::ResourceExhausted)?);
        let encrypted = windows::protect_data(&plaintext).map_err(VaultError::from)?;
        let parent = self
            .path
            .parent()
            .unwrap_or_else(|| std::path::Path::new("."));
        fs::create_dir_all(parent).map_err(VaultError::from)?;
        let directory = windows::OutputDirectory::open(parent).map_err(VaultError::from)?;
        let (_path, mut file) = loop {
            let name = format!(".pvlt-journal-{}.tmp", vault_crypto::random_hex::<16>()?);
            match windows::create_private_file_in(&directory, std::ffi::OsStr::new(&name)) {
                Ok(file) => break (directory.path().join(name), file),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(VaultError::from(error)),
            }
        };
        let result = (|| -> Result<()> {
            file.write_all(&encrypted).map_err(VaultError::from)?;
            file.sync_all().map_err(VaultError::from)?;
            windows::rename_replace(&file, &self.path).map_err(VaultError::from)
        })();
        if result.is_err() {
            let _ = windows::delete_owned_file(&file);
        }
        result
    }
}

pub(crate) fn is_exact_temp_name(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
        return false;
    };
    let Some(hex) = name
        .strip_prefix(".pvault-tmp-")
        .and_then(|name| name.strip_suffix(".tmp"))
    else {
        return false;
    };
    hex.len() == 32
        && hex
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

pub fn pending_temp_files(journal: &CleanupJournal) -> Result<Vec<JournalEntry>> {
    let mut pending = Vec::new();
    for entry in journal.entries()? {
        if is_exact_temp_name(&entry.path) && windows::validate_temp_file(&entry.path)? {
            pending.push(entry);
        }
    }
    Ok(pending)
}

pub fn cleanup_confirmed(
    journal: &CleanupJournal,
    entries: &[JournalEntry],
) -> Result<Vec<JournalEntry>> {
    let registered = journal.entries()?;
    let mut remaining = Vec::new();
    for entry in entries {
        let is_registered = registered.iter().any(|known| known == entry);
        if !is_registered || !is_exact_temp_name(&entry.path) {
            remaining.push(entry.clone());
            continue;
        }
        match windows::delete_temp_file(&entry.path) {
            Ok(windows::DeleteResult::Deleted | windows::DeleteResult::Missing) => {
                journal.unregister(&entry.path)?;
            }
            Ok(windows::DeleteResult::Rejected) | Err(_) => remaining.push(entry.clone()),
        }
    }
    Ok(remaining)
}
