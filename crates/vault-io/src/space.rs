#![forbid(unsafe_code)]

use std::path::Path;

use vault_security::{Result, VaultError};

use crate::windows;

pub fn available_space(directory: &Path) -> Result<u64> {
    windows::available_space(directory.as_os_str()).map_err(VaultError::from)
}

pub fn ensure_available(directory: &Path, required: u64) -> Result<()> {
    if available_space(directory)? < required {
        return Err(VaultError::ResourceExhausted);
    }
    Ok(())
}
