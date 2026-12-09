#![deny(unsafe_code)]

mod auth;
mod error;
mod os;

pub mod create;
pub mod format;
pub mod restore;
pub mod verify;

/// Credential used to authenticate a backup container.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BackupCredential<'a> {
    Password(&'a str),
    Recovery(&'a str),
}

pub use create::{ClosedVaultLock, CreateReport, create_backup};
pub use error::BackupError;
pub use restore::{RestoreReport, restore_backup, restore_backup_to};
pub use verify::{
    BackupSummary, VerificationLevel, VerificationReport, inspect_backup, verify_backup,
};
