//! 开机自启（HKCU Run，当前用户，无需管理员）。
//!
//! ADR-0042：写 `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` 下的
//! `PrivateVault` 值，命令行固定为 `"<当前 exe>" --background`。不使用
//! `tauri-plugin-autostart`：它不理解任务管理器的 `StartupApproved` 禁用语义，
//! 会把"用户在任务管理器里禁用了自启"误判为已开启。
//!
//! 状态的事实来源是注册表，不写进 settings.json：
//! - Run 值不存在或为空 → 未开启；
//! - `Explorer\StartupApproved\Run` 的首字节为 `0x03` → 任务管理器已禁用；
//! - 其余情况 → 已开启。
//!
//! 每次正常启动时若已开启，会把命令行刷新成当前 exe 路径（覆盖升级/换目录后自愈）。

#![cfg(target_os = "windows")]

use windows::Win32::Foundation::ERROR_FILE_NOT_FOUND;
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_SZ, REG_VALUE_TYPE, RegCloseKey,
    RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
};
use windows::core::HSTRING;

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const APPROVED_KEY: &str =
    r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
const VALUE_NAME: &str = "PrivateVault";
/// 自启启动时带上的参数：主窗口不显示，只驻留托盘。
pub const BACKGROUND_FLAG: &str = "--background";

/// 启动参数里是否带了后台启动标记（`--background`）。
pub fn is_background_launch(args: &[String]) -> bool {
    args.iter().any(|argument| argument == BACKGROUND_FLAG)
}

/// 写进 Run 键的命令行：带引号的绝对 exe 路径 + 后台启动参数。
fn command_line() -> Result<String, String> {
    let exe = std::env::current_exe().map_err(|error| format!("无法定位当前程序路径：{error}"))?;
    Ok(format!("\"{}\" {BACKGROUND_FLAG}", exe.display()))
}

/// 当前是否已开启自启（含任务管理器禁用判定）。
pub fn is_enabled() -> bool {
    let Some(command) = read_value(RUN_KEY, VALUE_NAME) else {
        return false;
    };
    if command.is_empty() {
        return false;
    }
    if let Some(approved) = read_bytes(APPROVED_KEY, VALUE_NAME)
        && approved.first() == Some(&0x03)
    {
        // 任务管理器「启动」页里的禁用标记。
        return false;
    }
    true
}

/// 打开或关闭自启。开启时刷新为当前 exe 路径，并清掉任务管理器的禁用标记。
pub fn set_enabled(enabled: bool) -> Result<(), String> {
    let key = open_key(RUN_KEY, true).ok_or_else(|| "无法打开开机自启注册表键".to_owned())?;
    let name = HSTRING::from(VALUE_NAME);
    if enabled {
        let command = command_line()?;
        let mut bytes = Vec::with_capacity((command.len() + 1) * 2);
        for unit in command.encode_utf16().chain(std::iter::once(0)) {
            bytes.extend_from_slice(&unit.to_le_bytes());
        }
        let result = unsafe { RegSetValueExW(key, &name, None, REG_SZ, Some(&bytes)) };
        unsafe {
            let _ = RegCloseKey(key);
        };
        if result.is_err() {
            return Err("写入开机自启注册表失败".to_owned());
        }
        clear_startup_approved_block();
        return Ok(());
    }

    let result = unsafe { RegDeleteValueW(key, &name) };
    unsafe {
        let _ = RegCloseKey(key);
    };
    if result.is_err() && result != ERROR_FILE_NOT_FOUND {
        return Err("删除开机自启注册表项失败".to_owned());
    }
    Ok(())
}

/// 已开启时把 Run 键里的命令行对齐到当前 exe（升级、换目录后自愈）。
pub fn sync_command_line() {
    if !is_enabled() {
        return;
    }
    let Ok(expected) = command_line() else {
        return;
    };
    if read_value(RUN_KEY, VALUE_NAME).as_deref() != Some(expected.as_str()) {
        let _ = set_enabled(true);
    }
}

/// 开启后清掉任务管理器的禁用标记，否则 Windows 仍不会在登录时启动。
fn clear_startup_approved_block() {
    let Some(key) = open_key(APPROVED_KEY, true) else {
        return;
    };
    let name = HSTRING::from(VALUE_NAME);
    unsafe {
        let _ = RegDeleteValueW(key, &name);
        let _ = RegCloseKey(key);
    }
}

fn open_key(path: &str, write: bool) -> Option<HKEY> {
    let mut key = HKEY::default();
    let access = if write {
        KEY_SET_VALUE
    } else {
        KEY_QUERY_VALUE
    };
    let result = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            &HSTRING::from(path),
            Some(0),
            access,
            &mut key,
        )
    };
    (!result.is_err()).then_some(key)
}

/// 读字符串值（REG_SZ 的 UTF-16 数据），不存在或为空返回 `None`。
fn read_value(path: &str, name: &str) -> Option<String> {
    let bytes = read_bytes(path, name)?;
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

fn read_bytes(path: &str, name: &str) -> Option<Vec<u8>> {
    let key = open_key(path, false)?;
    let name = HSTRING::from(name);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_the_background_flag_only_from_arguments() {
        assert!(is_background_launch(&[
            "privatevault.exe".to_owned(),
            BACKGROUND_FLAG.to_owned()
        ]));
        assert!(!is_background_launch(&["privatevault.exe".to_owned()]));
        assert!(!is_background_launch(&[
            "privatevault.exe".to_owned(),
            "--backgrounds".to_owned()
        ]));
    }

    /// 会读写当前用户的 HKCU Run，只在本地手动验证时运行（CI 不跑 `--ignored`）。
    #[test]
    #[ignore = "写入当前用户的 HKCU Run，本地手动验证专用"]
    fn round_trips_the_run_value() {
        let was_enabled = is_enabled();
        set_enabled(true).expect("enable autostart");
        assert!(is_enabled(), "开启后 is_enabled 应为 true");
        let command = read_value(RUN_KEY, VALUE_NAME).expect("Run 值应存在");
        assert!(
            command.contains(BACKGROUND_FLAG),
            "命令行应带后台参数：{command}"
        );
        assert!(
            command.contains("privatevault"),
            "命令行应指向当前 exe：{command}"
        );
        set_enabled(false).expect("disable autostart");
        assert!(!is_enabled(), "关闭后 is_enabled 应为 false");
        if was_enabled {
            let _ = set_enabled(true);
        }
    }
}
