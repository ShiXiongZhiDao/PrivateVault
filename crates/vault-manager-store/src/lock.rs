#![allow(unsafe_code)]

use std::fs::{File, OpenOptions};
use std::os::windows::io::AsRawHandle;
use std::path::Path;
use std::sync::Arc;

use vault_security::{Result, VaultError};
use windows_sys::Win32::Foundation::HANDLE;
use windows_sys::Win32::Storage::FileSystem::{
    LOCKFILE_EXCLUSIVE_LOCK, LOCKFILE_FAIL_IMMEDIATELY, LockFileEx,
};
use windows_sys::Win32::System::IO::OVERLAPPED;

/// An OS-held exclusive lock. Drop unlocks by closing the handle; stale files do not lock.
#[derive(Clone)]
pub struct ExclusiveLock {
    _file: Arc<File>,
}

impl ExclusiveLock {
    pub fn acquire(path: &Path) -> Result<Self> {
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .open(path)
            .map_err(|error| match error.raw_os_error() {
                Some(32 | 33) => VaultError::ManagerLockConflict,
                Some(2 | 3) => VaultError::ManagerCorrupt,
                _ => error.into(),
            })?;
        let mut overlapped: OVERLAPPED = unsafe { std::mem::zeroed() };
        let success = unsafe {
            LockFileEx(
                file.as_raw_handle() as HANDLE,
                LOCKFILE_EXCLUSIVE_LOCK | LOCKFILE_FAIL_IMMEDIATELY,
                0,
                u32::MAX,
                u32::MAX,
                &mut overlapped,
            )
        };
        if success == 0 {
            return Err(VaultError::ManagerLockConflict);
        }
        Ok(Self {
            _file: Arc::new(file),
        })
    }
}

impl std::fmt::Debug for ExclusiveLock {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ExclusiveLock")
            .finish_non_exhaustive()
    }
}
