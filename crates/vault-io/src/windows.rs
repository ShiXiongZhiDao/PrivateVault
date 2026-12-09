#![allow(unsafe_code)]

use std::ffi::{OsStr, OsString};
use std::fs::File;
use std::io;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::io::{AsRawHandle, FromRawHandle, RawHandle};
use std::path::{Path, PathBuf};
use std::ptr;

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE, LocalFree};
use windows_sys::Win32::Security::Cryptography::{
    CRYPT_INTEGER_BLOB, CryptProtectData, CryptUnprotectData,
};
use windows_sys::Win32::Security::{
    Authorization::{
        ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW,
        GetSecurityInfo, SE_FILE_OBJECT,
    },
    CopySid, DACL_SECURITY_INFORMATION, EqualSid, GetLengthSid, GetSecurityDescriptorOwner,
    GetTokenInformation, IsValidSid, OWNER_SECURITY_INFORMATION, SECURITY_ATTRIBUTES,
    SetFileSecurityW, TOKEN_INFORMATION_CLASS, TOKEN_OWNER, TOKEN_QUERY, TOKEN_USER, TokenOwner,
    TokenUser,
};
use windows_sys::Win32::Storage::FileSystem::{
    BY_HANDLE_FILE_INFORMATION, CREATE_NEW, DELETE, FILE_ATTRIBUTE_DIRECTORY,
    FILE_ATTRIBUTE_NORMAL, FILE_ATTRIBUTE_REPARSE_POINT, FILE_ATTRIBUTE_TEMPORARY,
    FILE_DISPOSITION_FLAG_DELETE, FILE_DISPOSITION_FLAG_POSIX_SEMANTICS, FILE_DISPOSITION_INFO_EX,
    FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_GENERIC_READ,
    FILE_GENERIC_WRITE, FILE_LIST_DIRECTORY, FILE_READ_ATTRIBUTES, FILE_RENAME_INFO,
    FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, FILE_TRAVERSE, FILE_TYPE_DISK,
    FileDispositionInfoEx, FileRenameInfo, GetFileInformationByHandle, GetFileType,
    GetFinalPathNameByHandleW, OPEN_EXISTING, READ_CONTROL, SetFileInformationByHandle,
    VOLUME_NAME_DOS,
};
use windows_sys::Win32::System::StationsAndDesktops::{
    CloseDesktop, DESKTOP_SWITCHDESKTOP, OpenInputDesktop,
};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use zeroize::Zeroizing;

pub(crate) fn wide(path: &OsStr) -> Vec<u16> {
    path.encode_wide().chain(std::iter::once(0)).collect()
}

pub fn is_workstation_locked() -> io::Result<bool> {
    unsafe {
        let desktop = OpenInputDesktop(0, 0, DESKTOP_SWITCHDESKTOP);
        if desktop.is_null() {
            let error = io_error();
            return match error.raw_os_error() {
                Some(5) => Ok(true),
                _ => Err(error),
            };
        }
        CloseDesktop(desktop);
        Ok(false)
    }
}

fn io_error() -> io::Error {
    io::Error::last_os_error()
}

struct SecurityDescriptor(*mut std::ffi::c_void);

impl Drop for SecurityDescriptor {
    fn drop(&mut self) {
        unsafe {
            LocalFree(self.0);
        }
    }
}

struct TokenHandle(HANDLE);

impl Drop for TokenHandle {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}

/// 读取当前进程 token 指定信息类的原始缓冲区（首部为该类对应的结构体）。
fn token_information(class: TOKEN_INFORMATION_CLASS) -> io::Result<Vec<usize>> {
    unsafe {
        let mut raw_token = ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut raw_token) == 0 {
            return Err(io_error());
        }
        let token = TokenHandle(raw_token);
        let mut needed = 0u32;
        GetTokenInformation(token.0, class, ptr::null_mut(), 0, &mut needed);
        if needed == 0 {
            return Err(io_error());
        }
        let words = (needed as usize).div_ceil(std::mem::size_of::<usize>());
        let mut buffer = vec![0usize; words];
        if GetTokenInformation(
            token.0,
            class,
            buffer.as_mut_ptr().cast(),
            needed,
            &mut needed,
        ) == 0
        {
            return Err(io_error());
        }
        Ok(buffer)
    }
}

/// 校验并复制 SID 到自有缓冲区（避免随 token 缓冲区释放而失效）。
fn copy_sid(sid: *mut std::ffi::c_void) -> io::Result<Vec<usize>> {
    unsafe {
        let length = GetLengthSid(sid);
        if length == 0 || IsValidSid(sid) == 0 {
            return Err(io::Error::other("invalid token SID"));
        }
        let mut copy = vec![0usize; (length as usize).div_ceil(std::mem::size_of::<usize>())];
        if CopySid(length, copy.as_mut_ptr().cast(), sid) == 0 {
            return Err(io_error());
        }
        Ok(copy)
    }
}

fn current_user_sid() -> io::Result<Vec<usize>> {
    let buffer = token_information(TokenUser)?;
    let sid = unsafe { (*buffer.as_ptr().cast::<TOKEN_USER>()).User.Sid };
    copy_sid(sid)
}

/// token 的默认所有者。提权（UAC）进程的 Owner 会被改写为 BUILTIN\Administrators，
/// 而 User 仍是登录账户；此时本进程创建的文件按 Owner 继承，两个 SID 都算「当前用户资产」。
fn current_owner_sid() -> io::Result<Vec<usize>> {
    let buffer = token_information(TokenOwner)?;
    let sid = unsafe { (*buffer.as_ptr().cast::<TOKEN_OWNER>()).Owner };
    copy_sid(sid)
}

fn current_user_descriptor() -> io::Result<SecurityDescriptor> {
    let mut sid = current_user_sid()?;
    unsafe {
        let mut sid_string = ptr::null_mut();
        if ConvertSidToStringSidW(sid.as_mut_ptr().cast(), &mut sid_string) == 0 {
            return Err(io_error());
        }
        let mut length = 0usize;
        while *sid_string.add(length) != 0 && length < 1024 {
            length += 1;
        }
        if length == 1024 {
            LocalFree(sid_string.cast());
            return Err(io::Error::other("current-user SID string is too long"));
        }
        let sid = String::from_utf16_lossy(std::slice::from_raw_parts(sid_string, length));
        LocalFree(sid_string.cast());
        let sddl: Vec<u16> = format!("D:P(A;;FA;;;{sid})")
            .encode_utf16()
            .chain(Some(0))
            .collect();
        let mut descriptor = ptr::null_mut();
        if ConvertStringSecurityDescriptorToSecurityDescriptorW(
            sddl.as_ptr(),
            1,
            &mut descriptor,
            ptr::null_mut(),
        ) == 0
        {
            return Err(io_error());
        }
        Ok(SecurityDescriptor(descriptor))
    }
}

pub fn restrict_directory_to_current_user(path: &Path) -> io::Result<()> {
    let descriptor = current_user_descriptor()?;
    let path = wide(path.as_os_str());
    let success =
        unsafe { SetFileSecurityW(path.as_ptr(), DACL_SECURITY_INFORMATION, descriptor.0) };
    if success == 0 {
        Err(io_error())
    } else {
        Ok(())
    }
}

fn file_information(file: &File) -> io::Result<BY_HANDLE_FILE_INFORMATION> {
    let mut information = unsafe { std::mem::zeroed() };
    unsafe {
        if GetFileInformationByHandle(file.as_raw_handle(), &mut information) == 0 {
            return Err(io_error());
        }
    }
    Ok(information)
}

fn is_plain_directory(file: &File) -> io::Result<bool> {
    if unsafe { GetFileType(file.as_raw_handle()) } != FILE_TYPE_DISK {
        return Ok(false);
    }
    let attributes = file_information(file)?.dwFileAttributes;
    Ok(
        attributes & FILE_ATTRIBUTE_DIRECTORY != 0
            && attributes & FILE_ATTRIBUTE_REPARSE_POINT == 0,
    )
}

fn is_plain_regular_file(file: &File) -> io::Result<bool> {
    if unsafe { GetFileType(file.as_raw_handle()) } != FILE_TYPE_DISK {
        return Ok(false);
    }
    let attributes = file_information(file)?.dwFileAttributes;
    Ok(attributes & (FILE_ATTRIBUTE_DIRECTORY | FILE_ATTRIBUTE_REPARSE_POINT) == 0)
}

/// 文件所有者是否为本进程的账户资产。提权进程创建的文件继承 token 的 Owner
/// （BUILTIN\Administrators），未提权时是登录账户 User；两者都视为当前用户。
/// Owner SID 只是「额外接受」的来源：查询失败时降级为仅比较 User，不能让一次失败把
/// 本进程所有临时文件都判成无效（那会把全局 io_error 变成必然）。
fn owned_by_current_user(file: &File) -> io::Result<bool> {
    let mut user_sid = current_user_sid()?;
    let mut owner_sid = current_owner_sid().ok();
    unsafe {
        let mut owner = ptr::null_mut();
        let mut group = ptr::null_mut();
        let mut dacl = ptr::null_mut();
        let mut sacl = ptr::null_mut();
        let mut descriptor = ptr::null_mut();
        let status = GetSecurityInfo(
            file.as_raw_handle(),
            SE_FILE_OBJECT,
            OWNER_SECURITY_INFORMATION,
            &mut owner,
            &mut group,
            &mut dacl,
            &mut sacl,
            &mut descriptor,
        );
        if status != 0 {
            return Err(io::Error::from_raw_os_error(status as i32));
        }
        let _descriptor = SecurityDescriptor(descriptor);
        let mut defaulted = 0;
        if GetSecurityDescriptorOwner(descriptor, &mut owner, &mut defaulted) == 0 {
            return Err(io_error());
        }
        if owner.is_null() || IsValidSid(owner) == 0 {
            return Ok(false);
        }
        let user = user_sid.as_mut_ptr().cast();
        let default_owner = owner_sid.as_mut().map(|sid| sid.as_mut_ptr().cast());
        Ok(owner_matches(owner, user, default_owner))
    }
}

/// 所有者判定：接受登录账户 User 或 token 默认 Owner 任一即视为本进程资产。
/// 提权进程两者的 SID 不同（Owner 为 BUILTIN\Administrators），因此必须两者都比；
/// `default_owner_sid` 为 `None`（Owner 查询失败）时退化为只比较 User。
fn owner_matches(
    owner: *mut std::ffi::c_void,
    user_sid: *mut std::ffi::c_void,
    default_owner_sid: Option<*mut std::ffi::c_void>,
) -> bool {
    unsafe {
        EqualSid(owner, user_sid) != 0
            || default_owner_sid.is_some_and(|sid| EqualSid(owner, sid) != 0)
    }
}

fn open_existing_with_share(path: &OsStr, access: u32, flags: u32, share: u32) -> io::Result<File> {
    let path = wide(path);
    unsafe {
        let handle = windows_sys::Win32::Storage::FileSystem::CreateFileW(
            path.as_ptr(),
            access,
            share,
            ptr::null(),
            OPEN_EXISTING,
            flags | FILE_FLAG_OPEN_REPARSE_POINT,
            ptr::null_mut(),
        );
        if handle == INVALID_HANDLE_VALUE {
            return Err(io_error());
        }
        Ok(File::from_raw_handle(handle as RawHandle))
    }
}

fn open_existing(path: &OsStr, access: u32, flags: u32) -> io::Result<File> {
    open_existing_with_share(
        path,
        access,
        flags,
        FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
    )
}

pub(crate) fn create_private_file(path: &OsStr) -> io::Result<File> {
    let path = wide(path);
    let descriptor = current_user_descriptor()?;
    let attributes = SECURITY_ATTRIBUTES {
        nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: descriptor.0,
        bInheritHandle: 0,
    };
    unsafe {
        let handle = windows_sys::Win32::Storage::FileSystem::CreateFileW(
            path.as_ptr(),
            FILE_GENERIC_READ | FILE_GENERIC_WRITE | DELETE,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            &attributes,
            CREATE_NEW,
            FILE_ATTRIBUTE_TEMPORARY | FILE_FLAG_OPEN_REPARSE_POINT,
            ptr::null_mut(),
        );
        if handle == INVALID_HANDLE_VALUE {
            return Err(io_error());
        }
        Ok(File::from_raw_handle(handle as RawHandle))
    }
}

pub(crate) fn create_private_file_in(
    directory: &OutputDirectory,
    name: &OsStr,
) -> io::Result<File> {
    directory.verify()?;
    let file = create_private_file(directory.path().join(name).as_os_str())?;
    let result = (|| -> io::Result<()> {
        if !is_plain_regular_file(&file)? || !owned_by_current_user(&file)? {
            return Err(io::Error::other("temporary file failed safety validation"));
        }
        directory.verify()?;
        let parent = final_path(&file)?
            .parent()
            .ok_or_else(|| io::Error::other("temporary file has no parent"))?
            .to_owned();
        if parent != directory.final_path()? {
            return Err(io::Error::other(
                "temporary file escaped its output directory",
            ));
        }
        Ok(())
    })();
    if let Err(error) = result {
        let _ = delete_owned_file(&file);
        return Err(error);
    }
    Ok(file)
}

fn final_path(file: &File) -> io::Result<PathBuf> {
    unsafe {
        let needed =
            GetFinalPathNameByHandleW(file.as_raw_handle(), ptr::null_mut(), 0, VOLUME_NAME_DOS);
        if needed == 0 {
            return Err(io_error());
        }
        let mut buffer = vec![0u16; needed as usize + 1];
        let length = GetFinalPathNameByHandleW(
            file.as_raw_handle(),
            buffer.as_mut_ptr(),
            buffer.len() as u32,
            VOLUME_NAME_DOS,
        );
        if length == 0 || length as usize >= buffer.len() {
            return Err(io_error());
        }
        buffer.truncate(length as usize);
        Ok(PathBuf::from(OsString::from_wide(&buffer)))
    }
}

#[derive(Debug)]
pub(crate) struct OutputDirectory {
    path: PathBuf,
    // Excluding FILE_SHARE_DELETE pins every checked path component until publication.
    handles: Vec<File>,
}

impl OutputDirectory {
    pub(crate) fn open(path: &Path) -> io::Result<Self> {
        let absolute = std::path::absolute(path)?;
        let mut current = PathBuf::new();
        let mut handles = Vec::new();
        for component in absolute.components() {
            match component {
                std::path::Component::CurDir => continue,
                _ => current.push(component.as_os_str()),
            }
            let handle = open_existing_with_share(
                current.as_os_str(),
                FILE_LIST_DIRECTORY | FILE_TRAVERSE | FILE_READ_ATTRIBUTES,
                FILE_ATTRIBUTE_NORMAL | FILE_FLAG_BACKUP_SEMANTICS,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
            )?;
            if !is_plain_directory(&handle)? {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "output path traverses a reparse point or is not a directory",
                ));
            }
            handles.push(handle);
        }
        if handles.is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "output path is empty",
            ));
        }
        Ok(Self {
            path: absolute,
            handles,
        })
    }

    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    fn directory_handle(&self) -> io::Result<&File> {
        self.handles
            .last()
            .ok_or_else(|| io::Error::other("validated output directory has no handle"))
    }

    fn final_path(&self) -> io::Result<PathBuf> {
        final_path(self.directory_handle()?)
    }

    fn verify(&self) -> io::Result<()> {
        for handle in &self.handles {
            if !is_plain_directory(handle)? {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "output directory became a reparse point",
                ));
            }
        }
        Ok(())
    }

    fn same_directory(&self, other: &Self) -> io::Result<bool> {
        let left = file_information(self.directory_handle()?)?;
        let right = file_information(other.directory_handle()?)?;
        Ok(left.dwVolumeSerialNumber == right.dwVolumeSerialNumber
            && left.nFileIndexHigh == right.nFileIndexHigh
            && left.nFileIndexLow == right.nFileIndexLow)
    }
}

pub(crate) fn validate_temp_file(path: &Path) -> io::Result<bool> {
    let file = match open_existing(
        path.as_os_str(),
        READ_CONTROL | FILE_READ_ATTRIBUTES,
        FILE_ATTRIBUTE_NORMAL | FILE_FLAG_BACKUP_SEMANTICS,
    ) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error),
    };
    if !is_plain_regular_file(&file)? || !owned_by_current_user(&file)? {
        return Ok(false);
    }
    let directory = OutputDirectory::open(path.parent().unwrap_or_else(|| Path::new(".")))?;
    directory.verify()?;
    let parent = final_path(&file)?
        .parent()
        .ok_or_else(|| io::Error::other("temporary file has no parent"))?
        .to_owned();
    Ok(parent == directory.final_path()?)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum DeleteResult {
    Deleted,
    Missing,
    Rejected,
}

pub(crate) fn delete_temp_file(path: &Path) -> io::Result<DeleteResult> {
    let file = match open_existing(
        path.as_os_str(),
        DELETE | READ_CONTROL | FILE_READ_ATTRIBUTES,
        FILE_ATTRIBUTE_NORMAL,
    ) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(DeleteResult::Missing),
        Err(error) => return Err(error),
    };
    if !is_plain_regular_file(&file)? || !owned_by_current_user(&file)? {
        return Ok(DeleteResult::Rejected);
    }
    let directory = OutputDirectory::open(path.parent().unwrap_or_else(|| Path::new(".")))?;
    directory.verify()?;
    let parent = final_path(&file)?
        .parent()
        .ok_or_else(|| io::Error::other("temporary file has no parent"))?
        .to_owned();
    if parent != directory.final_path()? {
        return Ok(DeleteResult::Rejected);
    }
    delete_owned_file(&file)?;
    Ok(DeleteResult::Deleted)
}

pub(crate) fn delete_owned_file(file: &File) -> io::Result<()> {
    if !is_plain_regular_file(file)? || !owned_by_current_user(file)? {
        return Err(io::Error::other("refusing to delete an unverified file"));
    }
    let disposition = FILE_DISPOSITION_INFO_EX {
        Flags: FILE_DISPOSITION_FLAG_DELETE | FILE_DISPOSITION_FLAG_POSIX_SEMANTICS,
    };
    unsafe {
        if SetFileInformationByHandle(
            file.as_raw_handle(),
            FileDispositionInfoEx,
            (&disposition as *const FILE_DISPOSITION_INFO_EX).cast(),
            std::mem::size_of::<FILE_DISPOSITION_INFO_EX>() as u32,
        ) == 0
        {
            return Err(io_error());
        }
    }
    Ok(())
}

pub fn open_source_file(path: &OsStr) -> io::Result<File> {
    let path = Path::new(path);
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let directory = OutputDirectory::open(parent)?;
    directory.verify()?;
    let path = wide(path.as_os_str());
    unsafe {
        let handle = windows_sys::Win32::Storage::FileSystem::CreateFileW(
            path.as_ptr(),
            FILE_GENERIC_READ,
            // 只读共享（规范要求）：保证读取期间源文件不被写入，否则「加密过程中源被篡改」
            // 的检测会失效。源文件被其他程序以写模式占用时明确拒绝并报 io_error。
            FILE_SHARE_READ,
            ptr::null(),
            OPEN_EXISTING,
            FILE_ATTRIBUTE_NORMAL | FILE_FLAG_OPEN_REPARSE_POINT,
            ptr::null_mut(),
        );
        if handle == INVALID_HANDLE_VALUE {
            return Err(io_error());
        }
        let file = File::from_raw_handle(handle as RawHandle);
        if !is_plain_regular_file(&file)? {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "source is a reparse point or not a regular file",
            ));
        }
        let actual_parent = final_path(&file)?
            .parent()
            .ok_or_else(|| io::Error::other("source file has no parent"))?
            .to_owned();
        if actual_parent != directory.final_path()? {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "source escaped its validated parent directory",
            ));
        }
        Ok(file)
    }
}

pub(crate) fn rename_replace(file: &File, target: &Path) -> io::Result<()> {
    rename(file, target, true, None)
}

pub(crate) fn rename_no_replace(
    file: &File,
    target: &Path,
    directory: &OutputDirectory,
) -> io::Result<()> {
    rename(file, target, false, Some(directory))
}

fn rename(
    file: &File,
    target: &Path,
    replace: bool,
    directory: Option<&OutputDirectory>,
) -> io::Result<()> {
    let target_parent = target
        .parent()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "target has no parent"))?;
    let name = target
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "target has no filename"))?;
    if name == std::ffi::OsStr::new(".") || name == std::ffi::OsStr::new("..") {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "target filename is invalid",
        ));
    }
    let target_directory = OutputDirectory::open(target_parent)?;
    if let Some(directory) = directory {
        directory.verify()?;
        if !directory.same_directory(&target_directory)? {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "target is outside the temporary file's output directory",
            ));
        }
    }
    target_directory.verify()?;

    // RootDirectory with a relative name returns ERROR_INVALID_PARAMETER for
    // same-parent renames on the supported local filesystem. The canonical
    // handle-derived path plus pinned ancestors avoids ordinary path races;
    // a local writer changing the final reparse tag concurrently remains a
    // documented residual risk.
    let target_path = target_directory.final_path()?.join(name);
    let name = wide(target_path.as_os_str());
    let name_bytes = name
        .len()
        .checked_sub(1)
        .and_then(|value| value.checked_mul(2))
        .ok_or_else(|| io::Error::other("target path too long"))?;
    let offset = std::mem::offset_of!(FILE_RENAME_INFO, FileName);
    let allocation = offset
        .checked_add(name_bytes)
        .and_then(|value| value.checked_add(2))
        .ok_or_else(|| io::Error::other("target path too long"))?;
    let mut storage = vec![0u128; allocation.div_ceil(std::mem::size_of::<u128>())];
    unsafe {
        let info = storage.as_mut_ptr().cast::<FILE_RENAME_INFO>();
        (*info).Anonymous.ReplaceIfExists = replace;
        (*info).RootDirectory = ptr::null_mut();
        (*info).FileNameLength = name_bytes as u32;
        ptr::copy_nonoverlapping(name.as_ptr(), (*info).FileName.as_mut_ptr(), name.len());
        if SetFileInformationByHandle(
            file.as_raw_handle(),
            FileRenameInfo,
            info.cast(),
            allocation as u32,
        ) == 0
        {
            return Err(io_error());
        }
    }
    Ok(())
}

pub(crate) fn available_space(directory: &OsStr) -> io::Result<u64> {
    let directory = wide(directory);
    let mut available = 0u64;
    unsafe {
        if windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW(
            directory.as_ptr(),
            &mut available,
            ptr::null_mut(),
            ptr::null_mut(),
        ) == 0
        {
            return Err(io_error());
        }
    }
    Ok(available)
}

pub fn protect_data(plaintext: &[u8]) -> io::Result<Vec<u8>> {
    let mut input = Zeroizing::new(plaintext.to_vec());
    let input_blob = CRYPT_INTEGER_BLOB {
        cbData: input.len() as u32,
        pbData: input.as_mut_ptr(),
    };
    let mut output = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: ptr::null_mut(),
    };
    unsafe {
        if CryptProtectData(
            &input_blob,
            ptr::null(),
            ptr::null(),
            ptr::null(),
            ptr::null(),
            1,
            &mut output,
        ) == 0
        {
            return Err(io_error());
        }
        let result = std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec();
        LocalFree(output.pbData.cast());
        Ok(result)
    }
}

pub fn unprotect_data(ciphertext: &[u8]) -> io::Result<Zeroizing<Vec<u8>>> {
    let mut input = Zeroizing::new(ciphertext.to_vec());
    let input_blob = CRYPT_INTEGER_BLOB {
        cbData: input.len() as u32,
        pbData: input.as_mut_ptr(),
    };
    let mut output = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: ptr::null_mut(),
    };
    unsafe {
        if CryptUnprotectData(
            &input_blob,
            ptr::null_mut(),
            ptr::null(),
            ptr::null(),
            ptr::null(),
            1,
            &mut output,
        ) == 0
        {
            return Err(io_error());
        }
        let result = Zeroizing::new(
            std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec(),
        );
        LocalFree(output.pbData.cast());
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used, clippy::unwrap_used)]

    use super::*;
    use windows_sys::Win32::Security::Authorization::ConvertStringSidToSidW;

    /// 用已知 SID 字符串构造 PSID，供离线验证判定逻辑（不依赖当前进程的实际 token）。
    fn sid_from_string(value: &str) -> Vec<usize> {
        let utf16: Vec<u16> = value.encode_utf16().chain(Some(0)).collect();
        let mut sid = ptr::null_mut();
        unsafe {
            assert_ne!(
                ConvertStringSidToSidW(utf16.as_ptr(), &mut sid),
                0,
                "invalid fixture SID"
            );
        }
        let length = unsafe { GetLengthSid(sid) };
        let mut stored = vec![0usize; (length as usize).div_ceil(std::mem::size_of::<usize>())];
        unsafe {
            assert_eq!(
                CopySid(length, stored.as_mut_ptr().cast(), sid),
                1,
                "copy fixture SID"
            );
            LocalFree(sid.cast());
        }
        stored
    }

    /// 回归核心：提权进程 token 的 Owner（BUILTIN\Administrators）与 User（登录账户）不同，
    /// 该进程创建的文件 owner 为前者。判定必须接受 Owner，否则自建临时文件被误判为他人文件，
    /// 发布与清理同时失败（表现为 io_error #4000 与 0 字节 .tmp 残留）。
    #[test]
    fn elevated_owner_is_recognized_when_it_differs_from_user() {
        let administrator = sid_from_string("S-1-5-32-544");
        let account = sid_from_string("S-1-5-21-1-2-3-1000");
        let stranger = sid_from_string("S-1-5-21-9-9-9-1001");

        let mut administrator = administrator;
        let mut account = account;
        let mut stranger = stranger;
        let mut user = account.clone();
        let mut default_owner = administrator.clone();

        assert!(owner_matches(
            administrator.as_mut_ptr().cast(),
            user.as_mut_ptr().cast(),
            Some(default_owner.as_mut_ptr().cast()),
        ));
        // 未提权时 Owner 与 User 相同，同样成立。
        assert!(owner_matches(
            account.as_mut_ptr().cast(),
            user.as_mut_ptr().cast(),
            Some(account.as_mut_ptr().cast()),
        ));
        // Owner 查询失败降级为只比 User：登录账户仍通过。
        assert!(owner_matches(
            account.as_mut_ptr().cast(),
            user.as_mut_ptr().cast(),
            None,
        ));
        // 第三方 SID 仍必须被拒绝，信任边界没有被放宽成「任意所有者」。
        assert!(!owner_matches(
            stranger.as_mut_ptr().cast(),
            user.as_mut_ptr().cast(),
            Some(default_owner.as_mut_ptr().cast()),
        ));
    }

    /// 端到端：本进程创建的真实临时文件必须通过所有权校验，删除后不留残留。
    /// 该用例在提权与未提权两种运行方式下都成立（owner 可能是 User 或 Owner）。
    #[test]
    fn own_temp_file_passes_ownership_check_and_deletes_cleanly() {
        let directory = std::env::temp_dir();
        let name = format!(
            ".pvault-tmp-{}.tmp",
            vault_crypto::random_hex::<16>().expect("random name")
        );
        let path = directory.join(name);
        let file = create_private_file(path.as_os_str()).expect("create probe file");
        assert!(owned_by_current_user(&file).expect("query owner"));
        assert!(delete_owned_file(&file).is_ok());
        // POSIX 语义删除只标记；句柄关闭后文件名才真正消失。
        drop(file);
        assert!(!path.exists());
    }

    /// Owner 与 User 两个 SID 都必须能取到且有效，否则提权场景无法比较。
    #[test]
    fn token_exposes_both_user_and_owner_sids() {
        assert!(!current_user_sid().expect("user sid").is_empty());
        assert!(!current_owner_sid().expect("owner sid").is_empty());
    }
}
