//! HKCU 注册表读取的小工具（当前用户，只读 + 打开键）。
//!
//! 开机自启（`autostart.rs`）与安装位置判定（`lib.rs` 的 `read_hkcu_install_location`）
//! 都要读同一类 `REG_SZ` 值；集中在 ADR-0042 之后，避免两份 UTF-16 解码逻辑漂移。

#![cfg(target_os = "windows")]

use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_VALUE_TYPE, RegCloseKey,
    RegOpenKeyExW, RegQueryValueExW,
};
use windows::core::HSTRING;

/// 打开 `HKEY_CURRENT_USER` 下的子键；`write` 为真时请求写权限。
pub(crate) fn open_key(subkey: &str, write: bool) -> Option<HKEY> {
    let mut key = HKEY::default();
    let access = if write {
        KEY_SET_VALUE
    } else {
        KEY_QUERY_VALUE
    };
    let result = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            &HSTRING::from(subkey),
            Some(0),
            access,
            &mut key,
        )
    };
    (!result.is_err()).then_some(key)
}

/// 读原始字节值；不存在或为空返回 `None`。
pub(crate) fn read_bytes(subkey: &str, value: &str) -> Option<Vec<u8>> {
    let key = open_key(subkey, false)?;
    let name = HSTRING::from(value);
    let mut kind = REG_VALUE_TYPE::default();
    let mut len: u32 = 0;
    let probe =
        unsafe { RegQueryValueExW(key, &name, None, Some(&mut kind), None, Some(&mut len)) };
    if probe.is_err() || len == 0 {
        unsafe {
            let _ = RegCloseKey(key);
        };
        return None;
    }
    let mut buffer = vec![0u8; len as usize];
    let read = unsafe {
        RegQueryValueExW(
            key,
            &name,
            None,
            Some(&mut kind),
            Some(buffer.as_mut_ptr()),
            Some(&mut len),
        )
    };
    unsafe {
        let _ = RegCloseKey(key);
    };
    if read.is_err() {
        return None;
    }
    buffer.truncate(len as usize);
    Some(buffer)
}

/// 读 `REG_SZ` 字符串（UTF-16LE），去掉结尾 NUL；空串视为不存在。
pub(crate) fn read_string(subkey: &str, value: &str) -> Option<String> {
    let bytes = read_bytes(subkey, value)?;
    if bytes.len() < 2 {
        return None;
    }
    let units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|chunk| u16::from_le_bytes(*chunk))
        .collect();
    let text = String::from_utf16_lossy(&units);
    let text = text.trim_end_matches('\0');
    (!text.is_empty()).then(|| text.to_owned())
}
