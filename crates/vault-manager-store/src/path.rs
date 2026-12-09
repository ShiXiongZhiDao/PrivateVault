#![allow(unsafe_code)]

use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};
use std::ptr;

use vault_security::{Result, VaultError};
use windows_sys::Win32::Storage::FileSystem::{
    GetDriveTypeW, GetVolumeInformationW, GetVolumePathNameW, MOVEFILE_WRITE_THROUGH, MoveFileExW,
};

pub(crate) fn validate_directory(path: &Path) -> Result<()> {
    let absolute = std::path::absolute(path).map_err(|_| VaultError::ManagerPathNotAllowed)?;
    let mut current = PathBuf::new();
    for component in absolute.components() {
        match component {
            Component::Prefix(prefix) => {
                let text = prefix.as_os_str().to_string_lossy();
                if !text.starts_with("\\\\?\\") && !text.starts_with("\\\\") && text.len() > 2 {
                    return Err(VaultError::ManagerPathNotAllowed);
                }
                current.push(component.as_os_str());
            }
            Component::RootDir => current.push(component.as_os_str()),
            Component::CurDir => {}
            Component::ParentDir => return Err(VaultError::ManagerPathNotAllowed),
            Component::Normal(part) => {
                let text = part.to_string_lossy();
                if text.contains(':')
                    || text.ends_with(['.', ' '])
                    || text.eq_ignore_ascii_case("OneDrive")
                {
                    return Err(VaultError::ManagerPathNotAllowed);
                }
                current.push(part);
            }
        }
        let metadata =
            fs::symlink_metadata(&current).map_err(|_| VaultError::ManagerPathNotAllowed)?;
        if !metadata.is_dir() || metadata.file_type().is_symlink() {
            return Err(VaultError::ManagerPathNotAllowed);
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            if metadata.file_attributes() & 0x400 != 0 {
                return Err(VaultError::ManagerPathNotAllowed);
            }
        }
    }
    validate_ntfs(&absolute)?;
    Ok(())
}

#[cfg(windows)]
fn validate_ntfs(path: &Path) -> Result<()> {
    use std::os::windows::ffi::OsStrExt;
    let path: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    let mut root = vec![0u16; 32768];
    let ok = unsafe { GetVolumePathNameW(path.as_ptr(), root.as_mut_ptr(), root.len() as u32) };
    if ok == 0 {
        return Err(VaultError::ManagerPathNotAllowed);
    }
    root.truncate(ok as usize);
    if unsafe { GetDriveTypeW(root.as_ptr()) } == 4 {
        return Err(VaultError::ManagerPathNotAllowed);
    }
    let mut filesystem = [0u16; 64];
    if unsafe {
        GetVolumeInformationW(
            root.as_ptr(),
            ptr::null_mut(),
            0,
            ptr::null_mut(),
            ptr::null_mut(),
            ptr::null_mut(),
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
fn validate_ntfs(_path: &Path) -> Result<()> {
    Err(VaultError::ManagerUnsupported)
}

pub(crate) fn rename_file_no_replace(file: &std::fs::File, target: &Path) -> io::Result<()> {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::Foundation::HANDLE;
        use windows_sys::Win32::Storage::FileSystem::{
            FILE_RENAME_INFO, FileRenameInfo, SetFileInformationByHandle,
        };
        let target = std::path::absolute(target)?;
        let target_parent = target
            .parent()
            .ok_or_else(|| io::Error::other("target has no parent"))?;
        validate_directory(target_parent)
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "invalid target parent"))?;
        let target: Vec<u16> = target.as_os_str().encode_wide().chain(Some(0)).collect();
        let name_bytes = (target.len() - 1) * 2;
        let offset = std::mem::offset_of!(FILE_RENAME_INFO, FileName);
        let allocation = offset + name_bytes + 2;
        let mut storage = vec![0u128; allocation.div_ceil(std::mem::size_of::<u128>())];
        unsafe {
            let info = storage.as_mut_ptr().cast::<FILE_RENAME_INFO>();
            (*info).Anonymous.ReplaceIfExists = false;
            (*info).RootDirectory = std::ptr::null_mut();
            (*info).FileNameLength = name_bytes as u32;
            std::ptr::copy_nonoverlapping(
                target.as_ptr(),
                (*info).FileName.as_mut_ptr(),
                target.len(),
            );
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
    {
        let _ = (file, target);
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "Windows required",
        ))
    }
}

pub(crate) fn rename_directory_no_replace(source: &Path, target: &Path) -> io::Result<()> {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        if fs::symlink_metadata(target).is_ok() {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "vault target exists",
            ));
        }
        let source: Vec<u16> = source.as_os_str().encode_wide().chain(Some(0)).collect();
        let target: Vec<u16> = target.as_os_str().encode_wide().chain(Some(0)).collect();
        // Zero flags means no replacement and no copy fallback.
        if unsafe { MoveFileExW(source.as_ptr(), target.as_ptr(), MOVEFILE_WRITE_THROUGH) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = (source, target);
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "Windows required",
        ))
    }
}
