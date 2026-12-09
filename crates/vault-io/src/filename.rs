#![forbid(unsafe_code)]

use std::ffi::OsStr;
use std::path::PathBuf;

use vault_crypto::{hex_lower, random_hex};
use vault_security::{Result, VaultError};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FilenameMode {
    PreserveOriginal,
    Random,
}

pub fn safe_restore_filename(name: &str, file_id: &[u8; 16]) -> String {
    let fallback = format!("decrypted_{}.bin", hex_lower(file_id));
    if name.is_empty()
        || name == "."
        || name == ".."
        || name.contains(['/', '\\'])
        || name.chars().any(char::is_control)
        || name.contains(['<', '>', ':', '"', '|', '?', '*'])
        || name.ends_with(['.', ' '])
        || name.encode_utf16().count() > 255
    {
        return fallback;
    }
    let stem = name
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end_matches(' ')
        .chars()
        .map(|character| match character {
            '¹' => '1',
            '²' => '2',
            '³' => '3',
            other => other,
        })
        .collect::<String>()
        .to_ascii_uppercase();
    let reserved = matches!(
        stem.as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    );
    if reserved { fallback } else { name.to_owned() }
}

pub fn output_filename(original: &OsStr, mode: FilenameMode) -> Result<PathBuf> {
    let name = match mode {
        FilenameMode::PreserveOriginal => {
            let original = original
                .to_str()
                .ok_or(VaultError::InvalidInput("original filename is not UTF-8"))?;
            let mut name = original.to_owned();
            name.push_str(".pvault");
            if name.encode_utf16().count() > 255 {
                return Err(VaultError::InvalidInput("output filename is too long"));
            }
            name
        }
        FilenameMode::Random => format!("{}.pvault", random_hex::<16>()?),
    };
    Ok(PathBuf::from(name))
}
