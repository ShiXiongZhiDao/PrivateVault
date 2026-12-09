#![allow(unsafe_code)]

use std::collections::HashSet;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use vault_security::{Result, VaultError};

mod generation;
mod layout;
mod lock;
mod path;

pub use generation::GENERATION_DIGITS;
pub use layout::VaultLayout;
pub use lock::ExclusiveLock;

pub const VAULT_EXTENSION: &str = "pvmvault";
pub const FORMAT_VERSION: u16 = 1;

pub fn validate_relative_name(name: &str) -> Result<()> {
    if name.is_empty() || name.len() > 256 {
        return Err(VaultError::ManagerPathNotAllowed);
    }
    let path = Path::new(name);
    if path.components().count() != 1
        || !matches!(path.components().next(), Some(Component::Normal(_)))
    {
        return Err(VaultError::ManagerPathNotAllowed);
    }
    if name.contains(['/', '\\', ':', '<', '>', '"', '|', '?', '*', '\0'])
        || name.ends_with(['.', ' '])
        || name.chars().any(char::is_control)
    {
        return Err(VaultError::ManagerPathNotAllowed);
    }
    const RESERVED: [&str; 22] = [
        "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
        "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
    ];
    let stem = name
        .split('.')
        .next()
        .unwrap_or_default()
        .to_ascii_uppercase();
    if RESERVED.contains(&stem.as_str()) {
        return Err(VaultError::ManagerPathNotAllowed);
    }
    Ok(())
}

/// Creates a fully populated sibling directory and atomically publishes it.
/// The callback must authenticate both returned byte strings before returning.
pub fn create_vault_locked(
    parent_dir: impl AsRef<Path>,
    name: &str,
    populate: impl FnOnce(&VaultLayout) -> Result<(Vec<u8>, Vec<u8>)>,
) -> Result<CreatedVault> {
    validate_relative_name(name)?;
    path::validate_directory(parent_dir.as_ref())?;
    vault_io::ensure_available(parent_dir.as_ref(), 16 * 1024 * 1024)?;
    let target = parent_dir
        .as_ref()
        .join(format!("{name}.{VAULT_EXTENSION}"));
    if fs::symlink_metadata(&target).is_ok() {
        return Err(VaultError::ManagerTargetExists);
    }
    let temporary = loop {
        let candidate = parent_dir.as_ref().join(format!(
            "{name}.{VAULT_EXTENSION}.tmp-{}",
            vault_crypto::random_hex::<16>()?
        ));
        match fs::create_dir(&candidate) {
            Ok(()) => break candidate,
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error.into()),
        }
    };
    let layout = VaultLayout::new(temporary.clone());
    vault_io::restrict_directory_to_current_user(layout.root())?;
    let result = (|| -> Result<()> {
        for directory in [layout.objects(), layout.thumbs(), layout.temp()] {
            fs::create_dir(&directory)?;
            vault_io::restrict_directory_to_current_user(&directory)?;
        }
        let (header, manifest) = populate(&layout)?;
        publish_bytes(&layout.header_path(1)?, &header)?;
        publish_bytes(&layout.manifest_path(1)?, &manifest)?;
        read_back(&layout.header_path(1)?)?;
        read_back(&layout.manifest_path(1)?)?;
        File::create(layout.lock_file())?.sync_all()?;
        path::rename_directory_no_replace(&temporary, &target).map_err(|error| {
            if error.kind() == io::ErrorKind::AlreadyExists {
                VaultError::ManagerTargetExists
            } else {
                error.into()
            }
        })?;
        Ok(())
    })();
    if let Err(error) = result {
        let _ = fs::remove_dir_all(&temporary);
        return Err(error);
    }
    let layout = VaultLayout::new(target);
    layout.validate()?;
    let lock = ExclusiveLock::acquire(&layout.lock_file())?;
    Ok(CreatedVault {
        store: VaultStore::from_layout_and_lock(layout.clone(), lock),
        layout,
    })
}

pub fn create_vault(
    parent_dir: impl AsRef<Path>,
    name: &str,
    populate: impl FnOnce(&VaultLayout) -> Result<(Vec<u8>, Vec<u8>)>,
) -> Result<VaultLayout> {
    Ok(create_vault_locked(parent_dir, name, populate)?.layout)
}

pub struct CreatedVault {
    pub layout: VaultLayout,
    pub store: VaultStore,
}

pub fn open_vault(path: impl AsRef<Path>) -> Result<VaultStore> {
    VaultStore::open(path.as_ref())
}

/// 只读打开保险箱：做结构检查但不持有锁文件。
/// 用于不需要会话的只读操作（如凭据验证、读取 vault_id），
/// 避免与已解锁会话的锁文件冲突。
pub fn open_vault_unlocked(path: impl AsRef<Path>) -> Result<VaultStore> {
    let layout = VaultLayout::new(path.as_ref().to_path_buf());
    layout.validate()?;
    Ok(VaultStore { layout, lock: None })
}

#[derive(Clone, Debug)]
pub struct VaultStore {
    layout: VaultLayout,
    lock: Option<Arc<ExclusiveLock>>,
}

impl VaultStore {
    pub fn from_layout_and_lock(layout: VaultLayout, lock: ExclusiveLock) -> Self {
        Self {
            layout,
            lock: Some(Arc::new(lock)),
        }
    }

    /// 拆出布局与锁（锁为 None 表示未持有）；用于目录重命名时先释放锁。
    pub fn into_layout_and_lock(self) -> (VaultLayout, Option<Arc<ExclusiveLock>>) {
        (self.layout, self.lock)
    }

    /// 仅布局、不持锁的占位 store；只用于被整体替换前的临时值。
    pub fn detached(layout: VaultLayout) -> Self {
        Self { layout, lock: None }
    }

    pub fn open(path: &Path) -> Result<Self> {
        let layout = VaultLayout::new(path.to_path_buf());
        layout.validate()?;
        let lock = ExclusiveLock::acquire(&layout.lock_file())?;
        cleanup_temp(&layout.temp())?;
        Ok(Self {
            layout,
            lock: Some(Arc::new(lock)),
        })
    }

    pub fn layout(&self) -> &VaultLayout {
        &self.layout
    }

    pub fn lock(&self) -> Result<&ExclusiveLock> {
        self.lock.as_deref().ok_or(VaultError::ManagerLocked)
    }

    pub fn latest_generation(&self, kind: GenerationKind) -> Result<u64> {
        let (prefix, suffix) = kind.parts();
        let mut selected = None;
        for entry in fs::read_dir(self.layout.root())? {
            let entry = entry?;
            if !entry.file_type()?.is_file() {
                continue;
            }
            let name = entry.file_name();
            let Some(name) = name.to_str() else { continue };
            let Some(generation) = parse_generation_name(name, prefix, suffix) else {
                continue;
            };
            if selected.is_none_or(|current| generation > current) {
                selected = Some(generation);
            }
        }
        selected.ok_or(VaultError::ManagerCorrupt)
    }

    pub fn header_path(&self, generation: u64) -> Result<PathBuf> {
        self.layout.header_path(generation)
    }

    pub fn manifest_path(&self, generation: u64) -> Result<PathBuf> {
        self.layout.manifest_path(generation)
    }

    pub fn read_header(&self, generation: u64) -> Result<Vec<u8>> {
        read_back(&self.header_path(generation)?)
    }

    pub fn read_manifest(&self, generation: u64) -> Result<Vec<u8>> {
        read_back(&self.manifest_path(generation)?)
    }

    pub fn object_path(&self, object_id: &str) -> Result<PathBuf> {
        self.layout.object_path(object_id)
    }

    pub fn thumb_path(&self, thumb_id: &str) -> Result<PathBuf> {
        self.layout.thumb_path(thumb_id)
    }

    pub fn publish_object_stream(
        &self,
        object_id: &str,
        expected_len: u64,
        mut reader: impl Read,
    ) -> Result<()> {
        let target = self.object_path(object_id)?;
        let parent = target
            .parent()
            .ok_or(VaultError::ManagerPathNotAllowed)?
            .to_path_buf();
        fs::create_dir_all(&parent)?;
        path::validate_directory(&parent)?;
        vault_io::restrict_directory_to_current_user(&parent)?;
        let (temporary, mut file) = loop {
            let candidate = parent.join(format!(
                ".pvault-tmp-{}.tmp",
                vault_crypto::random_hex::<16>()?
            ));
            match create_temp_file(&candidate) {
                Ok(file) => break (candidate, file),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(error.into()),
            }
        };
        let result = (|| -> Result<()> {
            let mut written = 0u64;
            let mut buffer = [0u8; 64 * 1024];
            loop {
                let count = reader.read(&mut buffer)?;
                if count == 0 {
                    break;
                }
                let next = written
                    .checked_add(count as u64)
                    .ok_or(VaultError::ManagerLimit)?;
                if next > expected_len {
                    return Err(VaultError::ManagerLimit);
                }
                file.write_all(&buffer[..count])?;
                written = next;
            }
            if written != expected_len {
                return Err(VaultError::ManagerCorrupt);
            }
            file.sync_all()?;
            path::rename_file_no_replace(&file, &target)?;
            if fs::metadata(&target)?.len() != expected_len {
                return Err(VaultError::ManagerCorrupt);
            }
            Ok(())
        })();
        if result.is_err() {
            let _ = fs::remove_file(&temporary);
        }
        result
    }

    pub fn publish_object(&self, object_id: &str, bytes: &[u8]) -> Result<()> {
        self.publish_object_stream(object_id, bytes.len() as u64, bytes)
    }

    pub fn open_object_file(&self, object_id: &str) -> Result<File> {
        let path = self.object_path(object_id)?;
        path::validate_directory(path.parent().ok_or(VaultError::ManagerPathNotAllowed)?)?;
        if !fs::symlink_metadata(&path)?.is_file() {
            return Err(VaultError::ManagerCorrupt);
        }
        Ok(vault_io::open_source_file(path.as_os_str())?)
    }

    pub fn publish_thumbnail(&self, thumb_id: &str, bytes: &[u8]) -> Result<()> {
        let target = self.thumb_path(thumb_id)?;
        fs::create_dir_all(self.layout.thumbs())?;
        vault_io::restrict_directory_to_current_user(&self.layout.thumbs())?;
        publish_bytes(&target, bytes)?;
        Ok(())
    }

    pub fn read_thumbnail(&self, thumb_id: &str) -> Result<Vec<u8>> {
        read_back(&self.thumb_path(thumb_id)?)
    }

    pub fn delete_object(&self, object_id: &str) -> Result<()> {
        remove_file_if_exists(&self.object_path(object_id)?)
    }

    pub fn delete_thumbnail(&self, thumb_id: &str) -> Result<()> {
        remove_file_if_exists(&self.thumb_path(thumb_id)?)
    }

    pub fn list_object_ids(&self) -> Result<Vec<String>> {
        let mut ids = Vec::new();
        let root = self.layout.objects();
        for first in fs::read_dir(&root)? {
            let first = first?;
            if !first.file_type()?.is_dir() {
                continue;
            }
            for second in fs::read_dir(first.path())? {
                let second = second?;
                if !second.file_type()?.is_dir() {
                    continue;
                }
                for entry in fs::read_dir(second.path())? {
                    let entry = entry?;
                    if !entry.file_type()?.is_file() {
                        continue;
                    }
                    if let Some(id) = parse_object_id(&entry.file_name().to_string_lossy()) {
                        ids.push(id);
                    }
                }
            }
        }
        ids.sort_unstable();
        Ok(ids)
    }

    pub fn list_thumbnail_ids(&self) -> Result<Vec<String>> {
        let mut ids = Vec::new();
        for entry in fs::read_dir(self.layout.thumbs())? {
            let entry = entry?;
            if entry.file_type()?.is_file()
                && let Some(id) = parse_object_id(&entry.file_name().to_string_lossy())
            {
                ids.push(id);
            }
        }
        ids.sort_unstable();
        Ok(ids)
    }

    pub fn find_orphans(
        &self,
        referenced_objects: &HashSet<String>,
        referenced_thumbnails: &HashSet<String>,
    ) -> Result<OrphanReport> {
        Ok(OrphanReport {
            objects: self
                .list_object_ids()?
                .into_iter()
                .filter(|id| !referenced_objects.contains(id))
                .collect(),
            thumbnails: self
                .list_thumbnail_ids()?
                .into_iter()
                .filter(|id| !referenced_thumbnails.contains(id))
                .collect(),
        })
    }

    pub fn publish_header(&self, generation: u64, bytes: &[u8]) -> Result<()> {
        let target = self.header_path(generation)?;
        let bytes = publish_bytes(&target, bytes)?;
        if read_back(&target)? != bytes {
            return Err(VaultError::ManagerCorrupt);
        }
        let _ = self.prune(GenerationKind::Header, 1);
        Ok(())
    }

    pub fn publish_manifest(&self, generation: u64, bytes: &[u8]) -> Result<()> {
        let target = self.manifest_path(generation)?;
        let bytes = publish_bytes(&target, bytes)?;
        if read_back(&target)? != bytes {
            return Err(VaultError::ManagerCorrupt);
        }
        let _ = self.prune(GenerationKind::Manifest, 2);
        Ok(())
    }

    pub fn remove_header(&self, generation: u64) -> Result<()> {
        remove_generation(self.layout.root(), GenerationKind::Header, generation)
    }

    fn prune(&self, kind: GenerationKind, keep: usize) -> Result<()> {
        let (prefix, suffix) = kind.parts();
        let mut generations = Vec::new();
        for entry in fs::read_dir(self.layout.root())? {
            let entry = entry?;
            if !entry.file_type()?.is_file() {
                continue;
            }
            let name = entry.file_name();
            let Some(name) = name.to_str() else { continue };
            if let Some(generation) = parse_generation_name(name, prefix, suffix) {
                generations.push(generation);
            }
        }
        generations.sort_unstable_by(|a, b| b.cmp(a));
        for generation in generations.into_iter().skip(keep) {
            remove_generation(self.layout.root(), kind, generation)?;
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug)]
pub enum GenerationKind {
    Header,
    Manifest,
}

impl GenerationKind {
    fn parts(self) -> (&'static str, &'static str) {
        match self {
            Self::Header => ("vault.", ".header"),
            Self::Manifest => ("manifest.", ".pvm"),
        }
    }
}

pub(crate) fn parse_generation_name(name: &str, prefix: &str, suffix: &str) -> Option<u64> {
    let digits = name.strip_prefix(prefix)?.strip_suffix(suffix)?;
    if digits.len() != GENERATION_DIGITS || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok().filter(|generation| *generation > 0)
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct OrphanReport {
    pub objects: Vec<String>,
    pub thumbnails: Vec<String>,
}

fn parse_object_id(name: &str) -> Option<String> {
    let id = name
        .strip_suffix(".pvo")
        .or_else(|| name.strip_suffix(".pvt"))?;
    if id.len() == 32
        && id
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
    {
        Some(id.to_owned())
    } else {
        None
    }
}

fn remove_file_if_exists(path: &Path) -> Result<()> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.into()),
    }
}

fn publish_bytes(target: &Path, bytes: &[u8]) -> Result<Vec<u8>> {
    let parent = target.parent().ok_or(VaultError::ManagerPathNotAllowed)?;
    path::validate_directory(parent)?;
    let (temporary, mut file) = loop {
        let temporary = parent.join(format!(
            ".pvault-tmp-{}.tmp",
            vault_crypto::random_hex::<16>()?
        ));
        match create_temp_file(&temporary) {
            Ok(file) => break (temporary, file),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error.into()),
        }
    };
    let result = (|| -> Result<()> {
        file.write_all(bytes)?;
        file.sync_all()?;
        path::rename_file_no_replace(&file, target)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(temporary);
        if let Ok(metadata) = fs::symlink_metadata(target)
            && metadata.file_type().is_file()
        {
            return Err(VaultError::ManagerTargetExists);
        }
    }
    result?;
    Ok(bytes.to_vec())
}

fn create_temp_file(path: &Path) -> io::Result<File> {
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::{
            DELETE, FILE_ATTRIBUTE_TEMPORARY, FILE_FLAG_OPEN_REPARSE_POINT, FILE_GENERIC_READ,
            FILE_GENERIC_WRITE, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE,
        };
        OpenOptions::new()
            .read(true)
            .write(true)
            .access_mode(FILE_GENERIC_READ | FILE_GENERIC_WRITE | DELETE)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE)
            .create_new(true)
            .custom_flags(FILE_ATTRIBUTE_TEMPORARY | FILE_FLAG_OPEN_REPARSE_POINT)
            .open(path)
    }
    #[cfg(not(windows))]
    {
        OpenOptions::new().write(true).create_new(true).open(path)
    }
}

fn read_back(path: &Path) -> Result<Vec<u8>> {
    let metadata = fs::symlink_metadata(path)?;
    if !metadata.file_type().is_file() || metadata.len() > 128 * 1024 * 1024 + 1024 {
        return Err(VaultError::ManagerCorrupt);
    }
    Ok(fs::read(path)?)
}

fn remove_generation(root: &Path, kind: GenerationKind, generation: u64) -> Result<()> {
    let layout = VaultLayout::new(root.to_path_buf());
    let path = match kind {
        GenerationKind::Header => layout.header_path(generation)?,
        GenerationKind::Manifest => layout.manifest_path(generation)?,
    };
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.into()),
    }
}

pub fn cleanup_temp(directory: &Path) -> Result<()> {
    path::validate_directory(directory)?;
    for entry in fs::read_dir(directory)? {
        let entry = entry?;
        let file_type = entry.file_type()?;
        if file_type.is_file() && is_temp_name(&entry.file_name().to_string_lossy()) {
            fs::remove_file(entry.path())?;
        }
    }
    Ok(())
}

fn is_temp_name(name: &str) -> bool {
    name.ends_with(".tmp") || name.starts_with("vault.") || name.starts_with("manifest.")
}
