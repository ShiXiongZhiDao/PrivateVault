#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use vault_manager_format::VaultHeader;
use vault_manager_format::constants::{
    ALGORITHM_SUITE_ID, FORMAT_VERSION, MANIFEST_HEADER_LEN, MAX_MANIFEST_PLAINTEXT_LEN,
    PVM1_MAGIC, PVMH_MAX_LEN, PVMH_MIN_LEN,
};
use vault_manager_store::{ExclusiveLock, VAULT_EXTENSION, VaultLayout, validate_relative_name};
use vault_security::{CancellationToken, Result, VaultError};

use crate::error::BackupError;
use crate::format::{
    self, BackupHeader, Entry, EntryKind, MAX_ENTRIES, read_array, write_entry, write_footer,
};
use crate::os::{self, TempFile};
use crate::verify::verify_backup_file;

#[derive(Debug)]
pub struct ClosedVaultLock {
    root: PathBuf,
    _lock: ExclusiveLock,
}

impl ClosedVaultLock {
    /// Acquired by the caller only after the Manager session has locked and
    /// dropped its VMK. Acquisition fails while another session holds `.lock`.
    pub fn acquire(vault_dir: &Path) -> Result<Self> {
        let layout = VaultLayout::new(vault_dir.to_path_buf());
        validate_vault_root(layout.root())?;
        let lock = ExclusiveLock::acquire(&layout.lock_file())?;
        let root = std::path::absolute(vault_dir).map_err(|_| VaultError::ManagerPathNotAllowed)?;
        Ok(Self { root, _lock: lock })
    }

    fn matches(&self, vault_dir: &Path) -> bool {
        std::path::absolute(vault_dir).is_ok_and(|root| root == self.root)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CreateReport {
    pub path: PathBuf,
    pub vault_id: [u8; 16],
    pub created_at: i64,
    pub entry_count: u64,
    pub total_file_bytes: u64,
}

/// Creates a closed-vault PVBK snapshot.
///
/// `closed_session_lock` must be obtained from [`ClosedVaultLock::acquire`]
/// after the Manager session has locked/dropped its VMK. It binds the OS lock
/// to this source directory and is kept alive for the whole scan and copy.
pub fn create_backup(
    vault_dir: &Path,
    destination: &Path,
    closed_session_lock: &ClosedVaultLock,
    cancel: &CancellationToken,
) -> std::result::Result<CreateReport, BackupError> {
    cancel.check()?;
    if !closed_session_lock.matches(vault_dir) {
        return Err(VaultError::ManagerPathNotAllowed.into());
    }
    let layout = VaultLayout::new(vault_dir.to_path_buf());
    validate_vault_root(layout.root())?;
    validate_destination(destination)?;
    let entries = scan_source(&layout, cancel).map_err(BackupError::new)?;
    let header = BackupHeader {
        vault_id: read_source_header(&entries)?,
        created_at: unix_now()?,
        entry_count: entries.len() as u64,
        total_file_bytes: entries.values().try_fold(0u64, |total, entry| {
            total
                .checked_add(entry.file_len)
                .ok_or(VaultError::ManagerLimit)
        })?,
    };
    let parent = destination
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let mut temp = TempFile::create(parent).map_err(BackupError::new)?;
    let result = (|| -> Result<BackupHeader> {
        {
            let writer = temp.file_mut()?;
            writer.write_all(&header.encode())?;
            for source in entries.values() {
                cancel.check()?;
                let file = vault_io::open_source_file(source.path.as_os_str())?;
                if file.metadata()?.len() != source.file_len {
                    return Err(VaultError::ManagerCorrupt);
                }
                let entry = Entry {
                    path: source.relative.clone(),
                    file_len: source.file_len,
                    sha256: [0; 32],
                };
                write_entry(writer, &entry, file)?;
            }
            write_footer(writer, &header)?;
        }
        temp.sync()?;
        let verified = verify_backup_file(os::open_staging_for_read(temp.path())?, None)?;
        if verified.header != header {
            return Err(VaultError::ManagerCorrupt);
        }
        Ok(header)
    })();
    let header = match result {
        Ok(header) => header,
        Err(source) => {
            let path = temp.path().to_path_buf();
            return Err(match temp.discard() {
                Ok(()) => BackupError::new(source),
                Err(_cleanup) => BackupError::with_temporary_path(source, path),
            });
        }
    };
    if let Err(source) = temp.publish(destination, cancel) {
        let path = temp.path().to_path_buf();
        return Err(match temp.discard() {
            Ok(()) => BackupError::new(source),
            Err(_cleanup) => BackupError::with_temporary_path(source, path),
        });
    }
    Ok(CreateReport {
        path: destination.to_path_buf(),
        vault_id: header.vault_id,
        created_at: header.created_at,
        entry_count: header.entry_count,
        total_file_bytes: header.total_file_bytes,
    })
}

#[derive(Debug)]
struct SourceEntry {
    relative: String,
    path: PathBuf,
    file_len: u64,
}

fn validate_vault_root(root: &Path) -> Result<()> {
    os::validate_directory(root, false)?;
    if root
        .file_name()
        .and_then(|name| name.to_str())
        .is_none_or(|name| !name.ends_with(&format!(".{VAULT_EXTENSION}")))
    {
        return Err(VaultError::ManagerPathNotAllowed);
    }
    Ok(())
}

fn validate_destination(destination: &Path) -> Result<()> {
    let name = destination
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or(VaultError::ManagerPathNotAllowed)?;
    validate_relative_name(name)?;
    if !name.ends_with(".pvbackup") {
        return Err(VaultError::ManagerPathNotAllowed);
    }
    let parent = destination
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    os::validate_directory(parent, false)?;
    if fs::symlink_metadata(destination).is_ok() {
        return Err(VaultError::ManagerTargetExists);
    }
    Ok(())
}

fn scan_source(
    layout: &VaultLayout,
    cancel: &CancellationToken,
) -> Result<BTreeMap<String, SourceEntry>> {
    let mut entries = BTreeMap::new();
    let mut header_generation: Option<u64> = None;
    let mut manifest_generation: Option<u64> = None;
    for entry in fs::read_dir(layout.root())? {
        cancel.check()?;
        let entry = entry?;
        let metadata = fs::symlink_metadata(entry.path())?;
        reject_reparse(&metadata)?;
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        match name {
            ".lock" => {
                if !metadata.is_file() {
                    return Err(VaultError::ManagerCorrupt);
                }
            }
            ".tmp" => {
                if !metadata.is_dir() {
                    return Err(VaultError::ManagerCorrupt);
                }
                if fs::read_dir(entry.path())?.next().transpose()?.is_some() {
                    return Err(VaultError::ManagerBusy);
                }
            }
            "objects" | "thumbs" => {
                if !metadata.is_dir() {
                    return Err(VaultError::ManagerCorrupt);
                }
                scan_tree(&entry.path(), name, &mut entries, cancel)?;
            }
            _ => {
                if let Some(generation) = generation(name, "vault.", ".header") {
                    if !metadata.is_file() {
                        return Err(VaultError::ManagerCorrupt);
                    }
                    header_generation = Some(
                        header_generation.map_or(generation, |current| current.max(generation)),
                    );
                } else if let Some(generation) = generation(name, "manifest.", ".pvm") {
                    if !metadata.is_file() {
                        return Err(VaultError::ManagerCorrupt);
                    }
                    manifest_generation = Some(
                        manifest_generation.map_or(generation, |current| current.max(generation)),
                    );
                }
            }
        }
    }
    let header_generation = header_generation.ok_or(VaultError::ManagerCorrupt)?;
    let manifest_generation = manifest_generation.ok_or(VaultError::ManagerCorrupt)?;
    for relative in [
        format!("vault.{header_generation:020}.header"),
        format!("manifest.{manifest_generation:020}.pvm"),
    ] {
        let path = layout.root().join(&relative);
        let metadata = fs::symlink_metadata(&path)?;
        if !metadata.is_file() || is_reparse(&metadata) {
            return Err(VaultError::ManagerCorrupt);
        }
        insert_entry(&mut entries, relative, path, metadata.len())?;
    }
    if entries.len() as u64 > MAX_ENTRIES {
        return Err(VaultError::ManagerLimit);
    }
    validate_source_metadata(layout, &entries, header_generation, manifest_generation)?;
    Ok(entries)
}

fn scan_tree(
    directory: &Path,
    relative_root: &str,
    entries: &mut BTreeMap<String, SourceEntry>,
    cancel: &CancellationToken,
) -> Result<()> {
    for entry in fs::read_dir(directory)? {
        cancel.check()?;
        let entry = entry?;
        let metadata = fs::symlink_metadata(entry.path())?;
        reject_reparse(&metadata)?;
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        if name == ".tmp" || name.ends_with(".tmp") {
            continue;
        }
        let relative = format!("{relative_root}/{name}");
        if metadata.is_dir() {
            if relative.split('/').count() <= 4 {
                scan_tree(&entry.path(), &relative, entries, cancel)?;
            }
        } else if metadata.is_file() && format::parse_path(&relative).is_ok() {
            insert_entry(entries, relative, entry.path(), metadata.len())?;
        }
    }
    Ok(())
}

fn insert_entry(
    entries: &mut BTreeMap<String, SourceEntry>,
    relative: String,
    path: PathBuf,
    file_len: u64,
) -> Result<()> {
    if entries.len() as u64 >= MAX_ENTRIES {
        return Err(VaultError::ManagerLimit);
    }
    entries.insert(
        relative.clone(),
        SourceEntry {
            relative,
            path,
            file_len,
        },
    );
    Ok(())
}

fn read_source_header(entries: &BTreeMap<String, SourceEntry>) -> Result<[u8; 16]> {
    let source = entries
        .values()
        .find(|entry| matches!(entry.kind(), Ok(EntryKind::Header(_))))
        .ok_or(VaultError::ManagerCorrupt)?;
    let mut file = vault_io::open_source_file(source.path.as_os_str())?;
    let len = usize::try_from(source.file_len).map_err(|_| VaultError::ManagerLimit)?;
    if !(PVMH_MIN_LEN..=PVMH_MAX_LEN).contains(&len) {
        return Err(VaultError::ManagerCorrupt);
    }
    let mut bytes = vec![0u8; len];
    file.read_exact(&mut bytes).map_err(VaultError::from)?;
    let header = VaultHeader::decode(&bytes).map_err(map_format_error)?;
    let EntryKind::Header(generation) = source.kind()? else {
        return Err(VaultError::ManagerCorrupt);
    };
    if header.generation != generation {
        return Err(VaultError::ManagerCorrupt);
    }
    Ok(header.vault_id)
}

fn validate_source_metadata(
    layout: &VaultLayout,
    entries: &BTreeMap<String, SourceEntry>,
    header_generation: u64,
    manifest_generation: u64,
) -> Result<()> {
    let header_path = layout.header_path(header_generation)?;
    let mut header_file = vault_io::open_source_file(header_path.as_os_str())?;
    let header_len =
        usize::try_from(header_file.metadata()?.len()).map_err(|_| VaultError::ManagerLimit)?;
    if !(PVMH_MIN_LEN..=PVMH_MAX_LEN).contains(&header_len) {
        return Err(VaultError::ManagerCorrupt);
    }
    let mut header_bytes = vec![0u8; header_len];
    header_file
        .read_exact(&mut header_bytes)
        .map_err(VaultError::from)?;
    let header = VaultHeader::decode(&header_bytes).map_err(map_format_error)?;
    if header.generation != header_generation {
        return Err(VaultError::ManagerCorrupt);
    }
    let manifest_path = layout.manifest_path(manifest_generation)?;
    let mut manifest_file = vault_io::open_source_file(manifest_path.as_os_str())?;
    let prefix = read_array::<MANIFEST_HEADER_LEN>(&mut manifest_file)?;
    if &prefix[..4] != PVM1_MAGIC
        || u16::from_le_bytes([prefix[4], prefix[5]]) != FORMAT_VERSION
        || u16::from_le_bytes([prefix[6], prefix[7]]) != ALGORITHM_SUITE_ID
    {
        return Err(VaultError::ManagerCorrupt);
    }
    let payload_len = u64::from_le_bytes(
        prefix[56..64]
            .try_into()
            .map_err(|_| VaultError::ManagerCorrupt)?,
    );
    if payload_len > MAX_MANIFEST_PLAINTEXT_LEN as u64 {
        return Err(VaultError::ManagerLimit);
    }
    let expected = (MANIFEST_HEADER_LEN as u64)
        .checked_add(payload_len)
        .and_then(|value| value.checked_add(16))
        .ok_or(VaultError::ManagerLimit)?;
    if manifest_file.metadata()?.len() != expected {
        return Err(VaultError::ManagerCorrupt);
    }
    if prefix[8..24] != header.vault_id
        || u64::from_le_bytes(
            prefix[24..32]
                .try_into()
                .map_err(|_| VaultError::ManagerCorrupt)?,
        ) != manifest_generation
    {
        return Err(VaultError::ManagerCorrupt);
    }
    if !entries.contains_key(&format!("vault.{header_generation:020}.header"))
        || !entries.contains_key(&format!("manifest.{manifest_generation:020}.pvm"))
    {
        return Err(VaultError::ManagerCorrupt);
    }
    Ok(())
}

trait SourceEntryKind {
    fn kind(&self) -> Result<EntryKind>;
}

impl SourceEntryKind for SourceEntry {
    fn kind(&self) -> Result<EntryKind> {
        format::parse_path(&self.relative)
    }
}

fn generation(name: &str, prefix: &str, suffix: &str) -> Option<u64> {
    let digits = name.strip_prefix(prefix)?.strip_suffix(suffix)?;
    if digits.len() != 20 || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok().filter(|generation| *generation > 0)
}

fn reject_reparse(metadata: &fs::Metadata) -> Result<()> {
    if metadata.file_type().is_symlink() || is_reparse(metadata) {
        Err(VaultError::ManagerPathNotAllowed)
    } else {
        Ok(())
    }
}

fn is_reparse(metadata: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        metadata.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        metadata.file_type().is_symlink()
    }
}

fn map_format_error(error: vault_manager_format::FormatError) -> VaultError {
    match error {
        vault_manager_format::FormatError::UnsupportedFormat
        | vault_manager_format::FormatError::UnsupportedKdfParameters => {
            VaultError::ManagerUnsupported
        }
        vault_manager_format::FormatError::LimitExceeded(_)
        | vault_manager_format::FormatError::ResourceExhausted => VaultError::ManagerLimit,
        _ => VaultError::ManagerCorrupt,
    }
}

fn unix_now() -> Result<i64> {
    i64::try_from(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| VaultError::ManagerCorrupt)?
            .as_secs(),
    )
    .map_err(|_| VaultError::ManagerLimit)
}
