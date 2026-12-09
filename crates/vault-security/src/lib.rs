#![forbid(unsafe_code)]

use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

#[derive(Debug, thiserror::Error)]
pub enum VaultError {
    #[error("password or integrity verification failed")]
    PasswordOrIntegrityFailure,
    #[error("unsupported container format")]
    UnsupportedFormat,
    #[error("unsupported KDF parameters")]
    UnsupportedKdfParameters,
    #[error("malformed container")]
    MalformedContainer,
    #[error("file operation failed")]
    Io(io::Error),
    #[error("insufficient memory, disk, or system resources")]
    ResourceExhausted,
    #[error("operation cancelled")]
    Cancelled,
    #[error("target already exists")]
    AlreadyExists,
    #[error("explicit KDF confirmation required")]
    KdfConfirmationRequired,
    #[error("Manager operation requires an unlocked vault")]
    ManagerLocked,
    #[error("Manager operation is already in progress")]
    ManagerBusy,
    #[error("wrong password or vault authentication failed")]
    ManagerWrongPassword,
    #[error("unsupported Manager format or feature")]
    ManagerUnsupported,
    #[error("vault data is corrupt or incomplete")]
    ManagerCorrupt,
    #[error("Manager resource or data limit exceeded")]
    ManagerLimit,
    #[error("vault path is not allowed")]
    ManagerPathNotAllowed,
    #[error("Manager session expired")]
    ManagerSessionExpired,
    #[error("vault target already exists")]
    ManagerTargetExists,
    #[error("vault is locked by another session")]
    ManagerLockConflict,
    #[error("too many failed unlock attempts; try again later")]
    ManagerRateLimited,
    #[error("{0}")]
    InvalidInput(&'static str),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SafeError {
    pub category: &'static str,
    pub code: u32,
}

impl VaultError {
    pub fn safe_error(&self) -> SafeError {
        SafeError {
            category: self.category(),
            code: self.code(),
        }
    }

    pub fn category(&self) -> &'static str {
        match self {
            Self::PasswordOrIntegrityFailure => "password_or_integrity_failure",
            Self::UnsupportedFormat => "unsupported_format",
            Self::UnsupportedKdfParameters => "unsupported_kdf_parameters",
            Self::MalformedContainer => "malformed_container",
            Self::Io(_) => "io_error",
            Self::AlreadyExists => "io_error",
            Self::ResourceExhausted => "resource_exhausted",
            Self::Cancelled => "cancelled",
            Self::ManagerLocked => "locked",
            Self::ManagerBusy => "busy",
            Self::ManagerWrongPassword => "wrong_password",
            Self::ManagerUnsupported => "unsupported",
            Self::ManagerCorrupt => "corrupt",
            Self::ManagerLimit => "limit",
            Self::ManagerPathNotAllowed => "path_not_allowed",
            Self::ManagerSessionExpired => "session_expired",
            Self::ManagerTargetExists => "path_not_allowed",
            Self::ManagerLockConflict => "busy",
            Self::ManagerRateLimited => "rate_limited",
            Self::InvalidInput(_) => "invalid_input",
            Self::KdfConfirmationRequired => "invalid_input",
        }
    }

    pub fn code(&self) -> u32 {
        match self {
            Self::PasswordOrIntegrityFailure => 1_000,
            Self::UnsupportedFormat => 2_000,
            Self::UnsupportedKdfParameters => 2_001,
            Self::MalformedContainer => 3_000,
            Self::Io(_) => 4_000,
            Self::AlreadyExists => 4_001,
            Self::ResourceExhausted => 5_000,
            Self::Cancelled => 6_000,
            Self::ManagerLocked => 8_001,
            Self::ManagerBusy => 8_002,
            Self::ManagerWrongPassword => 8_003,
            Self::ManagerUnsupported => 8_004,
            Self::ManagerCorrupt => 8_005,
            Self::ManagerLimit => 8_006,
            Self::ManagerPathNotAllowed => 8_007,
            Self::ManagerSessionExpired => 8_008,
            Self::ManagerTargetExists => 8_009,
            Self::ManagerLockConflict => 8_010,
            Self::ManagerRateLimited => 8_011,
            Self::InvalidInput(_) => 7_000,
            Self::KdfConfirmationRequired => 7_001,
        }
    }
}

impl From<io::Error> for VaultError {
    fn from(error: io::Error) -> Self {
        let disk_full = error.kind() == io::ErrorKind::StorageFull
            || matches!(error.raw_os_error(), Some(39 | 112 | 1816));
        if disk_full {
            Self::ResourceExhausted
        } else {
            Self::Io(error)
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct CancellationToken {
    cancelled: Arc<AtomicBool>,
    publication_lock: Arc<Mutex<()>>,
}

impl CancellationToken {
    pub fn cancel(&self) {
        let _guard = self.publication_lock.lock();
        self.cancelled.store(true, Ordering::SeqCst);
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::SeqCst)
    }

    pub fn check(&self) -> Result<()> {
        if self.is_cancelled() {
            Err(VaultError::Cancelled)
        } else {
            Ok(())
        }
    }

    pub fn commit<T>(&self, operation: impl FnOnce() -> Result<T>) -> Result<T> {
        let _guard = self
            .publication_lock
            .lock()
            .map_err(|_| VaultError::ResourceExhausted)?;
        self.check()?;
        operation()
    }
}

pub type Result<T> = std::result::Result<T, VaultError>;
