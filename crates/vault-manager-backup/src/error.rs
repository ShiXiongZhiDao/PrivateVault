#![forbid(unsafe_code)]

use std::fmt;
use std::ops::Deref;
use std::path::{Path, PathBuf};

use vault_security::{SafeError, VaultError};

/// An operation error with an optional staging path that could not be removed.
///
/// The staging path is exposed separately so normal error rendering does not
/// disclose private paths. A restored vault is never published on failure.
#[derive(Debug)]
pub struct BackupError {
    source: VaultError,
    temporary_path: Option<PathBuf>,
}

impl BackupError {
    pub(crate) fn new(source: VaultError) -> Self {
        Self {
            source,
            temporary_path: None,
        }
    }

    pub(crate) fn with_temporary_path(source: VaultError, path: PathBuf) -> Self {
        Self {
            source,
            temporary_path: Some(path),
        }
    }

    pub fn source(&self) -> &VaultError {
        &self.source
    }

    pub fn temporary_path(&self) -> Option<&Path> {
        self.temporary_path.as_deref()
    }

    pub fn safe_error(&self) -> SafeError {
        self.source.safe_error()
    }
}

impl From<VaultError> for BackupError {
    fn from(source: VaultError) -> Self {
        Self::new(source)
    }
}

impl Deref for BackupError {
    type Target = VaultError;

    fn deref(&self) -> &Self::Target {
        &self.source
    }
}

impl fmt::Display for BackupError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.source.fmt(formatter)
    }
}

impl std::error::Error for BackupError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.source)
    }
}
