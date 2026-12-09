#![allow(unsafe_code)]

use std::fs::{self, File, OpenOptions};
use std::io;
use std::path::{Component, Path, PathBuf};

use vault_security::{CancellationToken, Result, VaultError};
/// A same-directory staging file opened with DELETE access for handle-based
/// no-replace publication. No DACL is applied, so exFAT and network shares work.
pub(crate) struct TempFile {
    path: PathBuf,
    file: Option<File>,
    published: bool,
}

impl TempFile {
    pub(crate) fn create(directory: &Path) -> Result<Self> {
        validate_directory(directory, false)?;
        loop {
            let path = directory.join(format!(
                ".pvbackup-{}.tmp",
                vault_crypto::random_hex::<16>()?
            ));
            match create_staging_file(&path) {
                Ok(file) => {
                    return Ok(Self {
                        path,
                        file: Some(file),
                        published: false,
                    });
                }
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(error.into()),
            }
        }
    }

    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    pub(crate) fn file_mut(&mut self) -> io::Result<&mut File> {
        self.file
            .as_mut()
            .ok_or_else(|| io::Error::other("staging file is closed"))
    }

    pub(crate) fn sync(&self) -> Result<()> {
        self.file
            .as_ref()
            .ok_or(VaultError::ManagerCorrupt)?
            .sync_all()?;
        Ok(())
    }

    pub(crate) fn publish(&mut self, target: &Path, cancel: &CancellationToken) -> Result<()> {
        let file = self.file.as_ref().ok_or(VaultError::ManagerCorrupt)?;
        file.sync_all()?;
        cancel.commit(|| rename_file_no_replace(file, target).map_err(map_publish_error))?;
        self.published = true;
        Ok(())
    }

    pub(crate) fn discard(mut self) -> std::result::Result<(), io::Error> {
        let Some(file) = self.file.take() else {
            return Ok(());
        };
        let result = delete_owned_file(&file);
        if result.is_ok() {
            self.published = true;
        }
        result
    }
}

impl Drop for TempFile {
    fn drop(&mut self) {
        if !self.published
            && let Some(file) = self.file.take()
        {
            let _ = delete_owned_file(&file);
        }
    }
}

pub(crate) fn create_temp_directory(parent: &Path) -> Result<PathBuf> {
    validate_directory(parent, true)?;
    loop {
        let path = parent.join(format!(
            ".pvmvault-restore-{}.tmp",
            vault_crypto::random_hex::<16>()?
        ));
        match fs::create_dir(&path) {
            Ok(()) => return Ok(path),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error.into()),
        }
    }
}

pub(crate) fn open_staging_for_read(path: &Path) -> Result<File> {
    validate_directory(
        path.parent().ok_or(VaultError::ManagerPathNotAllowed)?,
        false,
    )?;
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::{
            FILE_FLAG_OPEN_REPARSE_POINT, FILE_GENERIC_READ, FILE_SHARE_DELETE, FILE_SHARE_READ,
            FILE_SHARE_WRITE,
        };
        let file = OpenOptions::new()
            .read(true)
            .access_mode(FILE_GENERIC_READ)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
            .open(path)?;
        validate_regular_file(&file)?;
        Ok(file)
    }
    #[cfg(not(windows))]
    {
        let file = OpenOptions::new().read(true).open(path)?;
        validate_regular_file(&file)?;
        Ok(file)
    }
}

pub(crate) fn create_new_file(path: &Path) -> Result<File> {
    let parent = path.parent().ok_or(VaultError::ManagerPathNotAllowed)?;
    validate_directory(parent, false)?;
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::{
            DELETE, FILE_ATTRIBUTE_NORMAL, FILE_FLAG_OPEN_REPARSE_POINT, FILE_GENERIC_WRITE,
            FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE,
        };
        let file = OpenOptions::new()
            .write(true)
            .access_mode(FILE_GENERIC_WRITE | DELETE)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE)
            .create_new(true)
            .custom_flags(FILE_ATTRIBUTE_NORMAL | FILE_FLAG_OPEN_REPARSE_POINT)
            .open(path)?;
        validate_regular_file(&file)?;
        Ok(file)
    }
    #[cfg(not(windows))]
    {
        let file = OpenOptions::new().write(true).create_new(true).open(path)?;
        validate_regular_file(&file)?;
        Ok(file)
    }
}

fn create_staging_file(path: &Path) -> io::Result<File> {
    let parent = path
        .parent()
        .ok_or_else(|| io::Error::other("staging file has no parent"))?;
    validate_directory(parent, false).map_err(|error| io::Error::other(error.to_string()))?;
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::{
            DELETE, FILE_ATTRIBUTE_TEMPORARY, FILE_FLAG_OPEN_REPARSE_POINT, FILE_GENERIC_READ,
            FILE_GENERIC_WRITE, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE,
        };
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .access_mode(FILE_GENERIC_READ | FILE_GENERIC_WRITE | DELETE)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE)
            .create_new(true)
            .custom_flags(FILE_ATTRIBUTE_TEMPORARY | FILE_FLAG_OPEN_REPARSE_POINT)
            .open(path)?;
        if file.metadata()?.file_type().is_symlink() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "staging file is a link",
            ));
        }
        Ok(file)
    }
    #[cfg(not(windows))]
    {
        OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .open(path)
    }
}

pub(crate) fn validate_directory(path: &Path, require_ntfs: bool) -> Result<()> {
    let absolute = std::path::absolute(path).map_err(|_| VaultError::ManagerPathNotAllowed)?;
    let mut current = PathBuf::new();
    for component in absolute.components() {
        match component {
            Component::Prefix(_) => {
                current.push(component.as_os_str());
                continue;
            }
            Component::RootDir | Component::Normal(_) => current.push(component.as_os_str()),
            Component::CurDir => continue,
            Component::ParentDir => return Err(VaultError::ManagerPathNotAllowed),
        }
        let name = current.file_name().and_then(|name| name.to_str());
        if name.is_some_and(|name| name.contains(':') || name.ends_with(['.', ' '])) {
            return Err(VaultError::ManagerPathNotAllowed);
        }
        let metadata =
            fs::symlink_metadata(&current).map_err(|_| VaultError::ManagerPathNotAllowed)?;
        if !metadata.is_dir() || metadata.file_type().is_symlink() || is_reparse(&metadata) {
            return Err(VaultError::ManagerPathNotAllowed);
        }
    }
    if require_ntfs {
        validate_local_ntfs(&absolute)?;
    }
    Ok(())
}

pub(crate) fn validate_regular_file(file: &File) -> Result<()> {
    let metadata = file.metadata()?;
    if !metadata.file_type().is_file() || metadata.file_type().is_symlink() || is_reparse(&metadata)
    {
        return Err(VaultError::ManagerPathNotAllowed);
    }
    Ok(())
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

#[cfg(windows)]
fn validate_local_ntfs(path: &Path) -> Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{
        GetDriveTypeW, GetVolumeInformationW, GetVolumePathNameW,
    };
    let path: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    let mut root = vec![0u16; 32_768];
    let length = unsafe { GetVolumePathNameW(path.as_ptr(), root.as_mut_ptr(), root.len() as u32) };
    if length == 0 {
        return Err(VaultError::ManagerPathNotAllowed);
    }
    root.truncate(length as usize);
    if unsafe { GetDriveTypeW(root.as_ptr()) } == 4 {
        return Err(VaultError::ManagerPathNotAllowed);
    }
    let mut filesystem = [0u16; 64];
    if unsafe {
        GetVolumeInformationW(
            root.as_ptr(),
            std::ptr::null_mut(),
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            filesystem.as_mut_ptr(),
            filesystem.len() as u32,
        )
    } == 0
    {
        return Err(VaultError::ManagerPathNotAllowed);
    }
    let end = filesystem
        .iter()
        .position(|unit| *unit == 0)
        .unwrap_or(filesystem.len());
    if !filesystem[..end]
        .iter()
        .eq([b'N' as u16, b'T' as u16, b'F' as u16, b'S' as u16].iter())
    {
        return Err(VaultError::ManagerPathNotAllowed);
    }
    Ok(())
}

#[cfg(not(windows))]
fn validate_local_ntfs(_path: &Path) -> Result<()> {
    Err(VaultError::ManagerUnsupported)
}

#[cfg(windows)]
fn rename_file_no_replace(file: &File, target: &Path) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Foundation::HANDLE;
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_RENAME_INFO, FileRenameInfo, SetFileInformationByHandle,
    };
    let target = std::path::absolute(target)?;
    validate_directory(
        target
            .parent()
            .ok_or_else(|| io::Error::other("target has no parent"))?,
        false,
    )
    .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "invalid target parent"))?;
    let target: Vec<u16> = target.as_os_str().encode_wide().chain(Some(0)).collect();
    let name_bytes = (target.len() - 1)
        .checked_mul(2)
        .ok_or_else(|| io::Error::other("path too long"))?;
    let offset = std::mem::offset_of!(FILE_RENAME_INFO, FileName);
    let allocation = offset
        .checked_add(name_bytes)
        .and_then(|value| value.checked_add(2))
        .ok_or_else(|| io::Error::other("path too long"))?;
    let mut storage = vec![0u128; allocation.div_ceil(std::mem::size_of::<u128>())];
    unsafe {
        let info = storage.as_mut_ptr().cast::<FILE_RENAME_INFO>();
        (*info).Anonymous.ReplaceIfExists = false;
        (*info).RootDirectory = std::ptr::null_mut();
        (*info).FileNameLength = name_bytes as u32;
        std::ptr::copy_nonoverlapping(target.as_ptr(), (*info).FileName.as_mut_ptr(), target.len());
        if SetFileInformationByHandle(
            file.as_raw_handle() as HANDLE,
            FileRenameInfo,
            info.cast(),
            allocation as u32,
        ) == 0
        {
            return Err(io::Error::last_os_error());
        }
    }
    Ok(())
}

#[cfg(not(windows))]
fn rename_file_no_replace(_file: &File, _target: &Path) -> io::Result<()> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "Windows required",
    ))
}

pub(crate) fn rename_directory_no_replace(source: &Path, target: &Path) -> Result<()> {
    if fs::symlink_metadata(target).is_ok() {
        return Err(VaultError::ManagerTargetExists);
    }
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::Storage::FileSystem::{MOVEFILE_WRITE_THROUGH, MoveFileExW};
        let source: Vec<u16> = source.as_os_str().encode_wide().chain(Some(0)).collect();
        let target: Vec<u16> = target.as_os_str().encode_wide().chain(Some(0)).collect();
        if unsafe { MoveFileExW(source.as_ptr(), target.as_ptr(), MOVEFILE_WRITE_THROUGH) } == 0 {
            return Err(map_publish_error(io::Error::last_os_error()));
        }
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = (source, target);
        Err(VaultError::ManagerUnsupported)
    }
}

fn map_publish_error(error: io::Error) -> VaultError {
    if error.kind() == io::ErrorKind::AlreadyExists
        || matches!(error.raw_os_error(), Some(80 | 183))
    {
        VaultError::ManagerTargetExists
    } else {
        error.into()
    }
}

#[cfg(windows)]
fn delete_owned_file(file: &File) -> io::Result<()> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Foundation::HANDLE;
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_DISPOSITION_FLAG_DELETE, FILE_DISPOSITION_FLAG_POSIX_SEMANTICS,
        FILE_DISPOSITION_INFO_EX, FileDispositionInfoEx, SetFileInformationByHandle,
    };
    validate_regular_file(file).map_err(|error| io::Error::other(error.to_string()))?;
    let disposition = FILE_DISPOSITION_INFO_EX {
        Flags: FILE_DISPOSITION_FLAG_DELETE | FILE_DISPOSITION_FLAG_POSIX_SEMANTICS,
    };
    if unsafe {
        SetFileInformationByHandle(
            file.as_raw_handle() as HANDLE,
            FileDispositionInfoEx,
            (&disposition as *const FILE_DISPOSITION_INFO_EX).cast(),
            std::mem::size_of::<FILE_DISPOSITION_INFO_EX>() as u32,
        )
    } == 0
    {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

#[cfg(not(windows))]
fn delete_owned_file(file: &File) -> io::Result<()> {
    validate_regular_file(file).map_err(|error| io::Error::other(error.to_string()))?;
    let _ = file;
    Ok(())
}
