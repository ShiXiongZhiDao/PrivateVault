#![forbid(unsafe_code)]

use std::collections::BTreeSet;
use std::fs::File;
use std::io::{self, BufReader, Read, Seek, SeekFrom};
use std::path::Path;

use vault_security::{Result, VaultError};

use crate::BackupCredential;
use crate::auth::{self, Preflight};
use crate::format::{
    BackupHeader, Entry, FOOTER_LEN, HEADER_LEN, read_array, read_entry, read_footer, visit_backup,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum VerificationLevel {
    /// PVBK structure and every SHA-256 are valid; cryptographic authenticity
    /// and the vault password were not checked.
    StructureAndSha256Only,
    /// Header, Manifest, every object chunk, and every thumbnail authenticated.
    FullyAuthenticated,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VerificationReport {
    pub header: BackupHeader,
    pub level: VerificationLevel,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BackupSummary {
    pub header: BackupHeader,
    pub entries: Vec<Entry>,
}

/// Verifies structure, ordering, path policy, counts, lengths, Footer, trailing
/// bytes, and every file SHA-256. `Some(password)` additionally authenticates
/// the vault Header/Manifest and all object/thumbnail cryptographic content.
pub fn verify_backup(
    path: &Path,
    credential: Option<BackupCredential<'_>>,
) -> Result<VerificationReport> {
    verify_backup_file(vault_io::open_source_file(path.as_os_str())?, credential)
}

pub(crate) fn verify_backup_file(
    file: File,
    credential: Option<BackupCredential<'_>>,
) -> Result<VerificationReport> {
    let Preflight {
        mut reader,
        header,
        mut auth,
    } = auth::preflight_file(file, credential)?;
    visit_backup(&mut reader, |entry, data| {
        if let Some(auth) = auth.as_mut() {
            auth.process_entry(entry, data, None)
        } else {
            io::copy(data, &mut io::sink())?;
            Ok(())
        }
    })?;
    if let Some(auth) = auth {
        auth.finish()?;
    }
    Ok(VerificationReport {
        header,
        level: if credential.is_some() {
            VerificationLevel::FullyAuthenticated
        } else {
            VerificationLevel::StructureAndSha256Only
        },
    })
}

/// Reads only the PVBK index. No file payload is loaded or hashed.
pub fn inspect_backup(path: &Path) -> Result<BackupSummary> {
    let file = vault_io::open_source_file(path.as_os_str())?;
    let file_len = file.metadata()?.len();
    let mut reader = BufReader::new(file);
    let header = BackupHeader::decode(&read_array::<HEADER_LEN>(&mut reader)?)?;
    let mut offset = HEADER_LEN as u64;
    let mut previous: Option<String> = None;
    let mut paths = BTreeSet::new();
    let mut entries = Vec::new();
    entries
        .try_reserve_exact(header.entry_count as usize)
        .map_err(|_| VaultError::ResourceExhausted)?;
    let mut total = 0u64;
    for _ in 0..header.entry_count {
        let entry = read_entry(&mut reader)?;
        offset = offset
            .checked_add(2)
            .and_then(|value| value.checked_add(entry.path.len() as u64))
            .and_then(|value| value.checked_add(8 + 32))
            .ok_or(VaultError::ManagerLimit)?;
        if previous.as_ref().is_some_and(|path| entry.path <= *path)
            || !paths.insert(entry.path.clone())
        {
            return Err(VaultError::ManagerCorrupt);
        }
        previous = Some(entry.path.clone());
        total = total
            .checked_add(entry.file_len)
            .ok_or(VaultError::ManagerLimit)?;
        offset = offset
            .checked_add(entry.file_len)
            .ok_or(VaultError::ManagerLimit)?;
        if offset > file_len {
            return Err(VaultError::ManagerCorrupt);
        }
        reader.seek(SeekFrom::Start(offset))?;
        entries.push(entry);
    }
    if total != header.total_file_bytes {
        return Err(VaultError::ManagerCorrupt);
    }
    read_footer(&mut reader, &header)?;
    offset = offset
        .checked_add(FOOTER_LEN as u64)
        .ok_or(VaultError::ManagerLimit)?;
    if offset != file_len {
        return Err(VaultError::ManagerCorrupt);
    }
    let mut trailing = [0u8; 1];
    if reader.read(&mut trailing)? != 0 {
        return Err(VaultError::ManagerCorrupt);
    }
    Ok(BackupSummary { header, entries })
}
