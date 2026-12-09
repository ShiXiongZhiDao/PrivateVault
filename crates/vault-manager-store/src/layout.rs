#![forbid(unsafe_code)]

use std::path::{Path, PathBuf};

use vault_security::{Result, VaultError};

use crate::{GENERATION_DIGITS, VAULT_EXTENSION};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VaultLayout {
    root: PathBuf,
}

impl VaultLayout {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn objects(&self) -> PathBuf {
        self.root.join("objects")
    }
    pub fn thumbs(&self) -> PathBuf {
        self.root.join("thumbs")
    }
    pub fn temp(&self) -> PathBuf {
        self.root.join(".tmp")
    }
    pub fn lock_file(&self) -> PathBuf {
        self.root.join(".lock")
    }

    pub fn header_path(&self, generation: u64) -> Result<PathBuf> {
        Ok(self
            .root
            .join(format!("vault.{generation:0GENERATION_DIGITS$}.header")))
    }

    pub fn manifest_path(&self, generation: u64) -> Result<PathBuf> {
        Ok(self
            .root
            .join(format!("manifest.{generation:0GENERATION_DIGITS$}.pvm")))
    }

    pub fn object_path(&self, id: &str) -> Result<PathBuf> {
        validate_hex_id(id)?;
        Ok(self
            .objects()
            .join(&id[..2])
            .join(&id[2..4])
            .join(format!("{id}.pvo")))
    }

    pub fn thumb_path(&self, id: &str) -> Result<PathBuf> {
        validate_hex_id(id)?;
        Ok(self.thumbs().join(format!("{id}.pvt")))
    }

    pub fn validate(&self) -> Result<()> {
        crate::path::validate_directory(&self.root)?;
        if self
            .root
            .file_name()
            .and_then(|name| name.to_str())
            .is_none_or(|name| !name.ends_with(&format!(".{VAULT_EXTENSION}")))
        {
            return Err(VaultError::ManagerPathNotAllowed);
        }
        for directory in [self.objects(), self.thumbs(), self.temp()] {
            crate::path::validate_directory(&directory)?;
        }
        let metadata = std::fs::symlink_metadata(self.lock_file())?;
        if !metadata.file_type().is_file() {
            return Err(VaultError::ManagerCorrupt);
        }
        Ok(())
    }
}

fn validate_hex_id(id: &str) -> Result<()> {
    if id.len() != 32
        || !id
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
    {
        return Err(VaultError::ManagerPathNotAllowed);
    }
    Ok(())
}
