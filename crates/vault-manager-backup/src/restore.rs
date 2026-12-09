#![forbid(unsafe_code)]

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use vault_manager_store::{VAULT_EXTENSION, validate_relative_name};
use vault_security::{CancellationToken, VaultError};

use crate::BackupCredential;
use crate::auth::{self, Preflight};
use crate::error::BackupError;
use crate::format::visit_backup;
use crate::os;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RestoreReport {
    pub path: PathBuf,
    pub vault_id: [u8; 16],
    pub entry_count: u64,
    pub total_file_bytes: u64,
}

/// Restores under `dest_parent`. `None` uses the name `Restored`. The supplied
/// name is a stem, without the `.pvmvault` extension.
pub fn restore_backup(
    backup: &Path,
    credential: BackupCredential<'_>,
    dest_parent: &Path,
    name: Option<&str>,
    cancel: &CancellationToken,
) -> std::result::Result<RestoreReport, BackupError> {
    let name = name.unwrap_or("Restored");
    validate_relative_name(name)?;
    restore_backup_to(
        backup,
        credential,
        &dest_parent.join(format!("{name}.{VAULT_EXTENSION}")),
        cancel,
    )
}

/// Restores to an exact, nonexistent `.pvmvault` target on local NTFS.
/// Full cryptographic authentication always runs before publication.
pub fn restore_backup_to(
    backup: &Path,
    credential: BackupCredential<'_>,
    target: &Path,
    cancel: &CancellationToken,
) -> std::result::Result<RestoreReport, BackupError> {
    cancel.check()?;
    let parent = target
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    validate_target(target, parent)?;
    let Preflight {
        mut reader,
        header,
        auth,
    } = auth::preflight(backup, Some(credential)).map_err(BackupError::new)?;
    let mut auth = auth
        .ok_or(VaultError::ManagerCorrupt)
        .map_err(BackupError::new)?;
    let temporary = os::create_temp_directory(parent).map_err(BackupError::new)?;
    let mut staging = StagingDirectory::new(temporary);
    if let Err(error) = vault_io::restrict_directory_to_current_user(staging.path()) {
        return Err(retain_staging(staging, VaultError::from(error)));
    }
    for directory in ["objects", "thumbs", ".tmp"] {
        if let Err(error) = fs::create_dir(staging.path().join(directory)) {
            return Err(retain_staging(staging, VaultError::from(error)));
        }
    }
    let result = (|| -> VaultErrorResult {
        visit_backup(&mut reader, |entry, data| {
            cancel.check()?;
            let relative = Path::new(&entry.path);
            let parent = relative.parent().unwrap_or_else(|| Path::new(""));
            ensure_directory(staging.path(), parent)?;
            let path = staging.path().join(relative);
            let mut file = os::create_new_file(&path)?;
            auth.process_entry(entry, data, Some(&mut file))?;
            file.sync_all()?;
            Ok(())
        })?;
        auth.finish()?;
        let lock_path = staging.path().join(".lock");
        let lock = os::create_new_file(&lock_path)?;
        lock.sync_all()?;
        cancel.check()?;
        Ok(())
    })();
    if let Err(error) = result {
        return Err(retain_staging(staging, error));
    }
    if let Err(error) = cancel.commit(|| os::rename_directory_no_replace(staging.path(), target)) {
        return Err(retain_staging(staging, error));
    }
    staging.published = true;
    Ok(RestoreReport {
        path: target.to_path_buf(),
        vault_id: header.vault_id,
        entry_count: header.entry_count,
        total_file_bytes: header.total_file_bytes,
    })
}

type VaultErrorResult = std::result::Result<(), VaultError>;

struct StagingDirectory {
    path: PathBuf,
    published: bool,
    retained: bool,
}

impl StagingDirectory {
    fn new(path: PathBuf) -> Self {
        Self {
            path,
            published: false,
            retained: false,
        }
    }

    fn path(&self) -> &Path {
        &self.path
    }

    fn retain(mut self) -> PathBuf {
        self.retained = true;
        self.path.clone()
    }
}

impl Drop for StagingDirectory {
    fn drop(&mut self) {
        if !self.published && !self.retained {
            let _ = fs::remove_dir_all(&self.path);
        }
    }
}

fn retain_staging(staging: StagingDirectory, error: VaultError) -> BackupError {
    let path = staging.retain();
    BackupError::with_temporary_path(error, path)
}

fn validate_target(target: &Path, parent: &Path) -> Result<(), VaultError> {
    let name = target
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or(VaultError::ManagerPathNotAllowed)?;
    validate_relative_name(name)?;
    if !name.ends_with(&format!(".{VAULT_EXTENSION}")) {
        return Err(VaultError::ManagerPathNotAllowed);
    }
    os::validate_directory(parent, true)?;
    match fs::symlink_metadata(target) {
        Ok(_) => Err(VaultError::ManagerTargetExists),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.into()),
    }
}

fn ensure_directory(root: &Path, relative: &Path) -> Result<(), VaultError> {
    let mut current = root.to_path_buf();
    for component in relative.components() {
        let std::path::Component::Normal(part) = component else {
            return Err(VaultError::ManagerPathNotAllowed);
        };
        current.push(part);
        match fs::create_dir(&current) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error.into()),
        }
        os::validate_directory(&current, false)?;
    }
    Ok(())
}
