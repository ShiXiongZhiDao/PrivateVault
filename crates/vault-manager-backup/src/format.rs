#![forbid(unsafe_code)]

use std::collections::BTreeSet;
use std::io::{self, Read, Seek, SeekFrom, Write};

use sha2::{Digest, Sha256};
use vault_security::{Result, VaultError};

pub const PVBK_MAGIC: &[u8; 4] = b"PVBK";
pub const PVBK_END_MAGIC: &[u8; 8] = b"PVBKEND1";
pub const PVBK_VERSION: u16 = 1;
pub const HEADER_LEN: usize = 48;
pub const FOOTER_LEN: usize = 24;
pub const MAX_ENTRIES: u64 = 200_000;
pub const MAX_ENTRY_PATH_BYTES: usize = 512;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EntryKind {
    Header(u64),
    Manifest(u64),
    Object([u8; 16]),
    Thumbnail([u8; 16]),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BackupHeader {
    pub vault_id: [u8; 16],
    pub created_at: i64,
    pub entry_count: u64,
    pub total_file_bytes: u64,
}

impl BackupHeader {
    pub fn encode(&self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(HEADER_LEN);
        bytes.extend_from_slice(PVBK_MAGIC);
        bytes.extend_from_slice(&PVBK_VERSION.to_le_bytes());
        bytes.extend_from_slice(&0u16.to_le_bytes());
        bytes.extend_from_slice(&self.vault_id);
        bytes.extend_from_slice(&self.created_at.to_le_bytes());
        bytes.extend_from_slice(&self.entry_count.to_le_bytes());
        bytes.extend_from_slice(&self.total_file_bytes.to_le_bytes());
        bytes
    }

    pub fn decode(bytes: &[u8]) -> Result<Self> {
        if bytes.len() != HEADER_LEN {
            return Err(VaultError::ManagerCorrupt);
        }
        if &bytes[..4] != PVBK_MAGIC {
            return Err(VaultError::ManagerCorrupt);
        }
        if u16_at(bytes, 4)? != PVBK_VERSION || u16_at(bytes, 6)? != 0 {
            return Err(VaultError::ManagerUnsupported);
        }
        let header = Self {
            vault_id: take::<16>(bytes, 8)?,
            created_at: i64_at(bytes, 24)?,
            entry_count: u64_at(bytes, 32)?,
            total_file_bytes: u64_at(bytes, 40)?,
        };
        if header.entry_count > MAX_ENTRIES {
            return Err(VaultError::ManagerLimit);
        }
        Ok(header)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Entry {
    pub path: String,
    pub file_len: u64,
    pub sha256: [u8; 32],
}

impl Entry {
    pub fn kind(&self) -> Result<EntryKind> {
        parse_path(&self.path)
    }

    pub fn write_metadata(&self, writer: &mut impl Write) -> Result<()> {
        validate_path(&self.path)?;
        let path_len = u16::try_from(self.path.len()).map_err(|_| VaultError::ManagerLimit)?;
        writer.write_all(&path_len.to_le_bytes())?;
        writer.write_all(self.path.as_bytes())?;
        writer.write_all(&self.file_len.to_le_bytes())?;
        writer.write_all(&self.sha256)?;
        Ok(())
    }
}

pub fn read_entry(reader: &mut impl Read) -> Result<Entry> {
    let path_len = u16::from_le_bytes(read_array::<2>(reader)?) as usize;
    if path_len == 0 || path_len > MAX_ENTRY_PATH_BYTES {
        return Err(if path_len == 0 {
            VaultError::ManagerPathNotAllowed
        } else {
            VaultError::ManagerLimit
        });
    }
    let mut path_bytes = vec_for(path_len)?;
    reader.read_exact(&mut path_bytes)?;
    let path = String::from_utf8(path_bytes).map_err(|_| VaultError::ManagerPathNotAllowed)?;
    validate_path(&path)?;
    let file_len = u64_at(&read_array::<8>(reader)?, 0)?;
    let sha256 = take::<32>(&read_array::<32>(reader)?, 0)?;
    Ok(Entry {
        path,
        file_len,
        sha256,
    })
}

/// Writes one entry and its data without buffering the file. The SHA-256 field
/// is patched after the streamed copy, then the writer is returned to the end.
pub fn write_entry<W: Write + Seek>(
    writer: &mut W,
    entry: &Entry,
    mut data: impl Read,
) -> Result<()> {
    validate_path(&entry.path)?;
    let start = writer.stream_position()?;
    let path_len = u16::try_from(entry.path.len()).map_err(|_| VaultError::ManagerLimit)?;
    writer.write_all(&path_len.to_le_bytes())?;
    writer.write_all(entry.path.as_bytes())?;
    writer.write_all(&entry.file_len.to_le_bytes())?;
    let sha_offset = start
        .checked_add(2)
        .and_then(|value| value.checked_add(entry.path.len() as u64))
        .and_then(|value| value.checked_add(8))
        .ok_or(VaultError::ManagerLimit)?;
    writer.write_all(&[0; 32])?;

    let mut hasher = Sha256::new();
    let mut copied = 0u64;
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let count = data.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        copied = copied
            .checked_add(count as u64)
            .ok_or(VaultError::ManagerLimit)?;
        if copied > entry.file_len {
            return Err(VaultError::ManagerCorrupt);
        }
        hasher.update(&buffer[..count]);
        writer.write_all(&buffer[..count])?;
    }
    if copied != entry.file_len {
        return Err(VaultError::ManagerCorrupt);
    }
    let end = writer.stream_position()?;
    writer.seek(SeekFrom::Start(sha_offset))?;
    writer.write_all(&hasher.finalize())?;
    writer.seek(SeekFrom::Start(end))?;
    Ok(())
}

pub fn write_footer(writer: &mut impl Write, header: &BackupHeader) -> Result<()> {
    writer.write_all(PVBK_END_MAGIC)?;
    writer.write_all(&header.entry_count.to_le_bytes())?;
    writer.write_all(&header.total_file_bytes.to_le_bytes())?;
    Ok(())
}

pub fn read_footer(reader: &mut impl Read, expected: &BackupHeader) -> Result<()> {
    let bytes = read_array::<FOOTER_LEN>(reader)?;
    if &bytes[..8] != PVBK_END_MAGIC {
        return Err(VaultError::ManagerCorrupt);
    }
    if u64_at(&bytes, 8)? != expected.entry_count
        || u64_at(&bytes, 16)? != expected.total_file_bytes
    {
        return Err(VaultError::ManagerCorrupt);
    }
    Ok(())
}

/// Streams every entry through `visitor` while checking ordering, lengths,
/// counts, Footer, trailing bytes, and each file's SHA-256. The visitor must
/// consume the complete entry stream.
pub fn visit_backup(
    reader: &mut impl Read,
    mut visitor: impl FnMut(&Entry, &mut dyn Read) -> Result<()>,
) -> Result<BackupHeader> {
    let header = BackupHeader::decode(&read_array::<HEADER_LEN>(reader)?)?;
    let mut previous: Option<String> = None;
    let mut paths = BTreeSet::new();
    let mut total = 0u64;
    for _ in 0..header.entry_count {
        let entry = read_entry(reader)?;
        if previous.as_ref().is_some_and(|path| entry.path <= *path)
            || !paths.insert(entry.path.clone())
        {
            return Err(VaultError::ManagerCorrupt);
        }
        previous = Some(entry.path.clone());
        total = total
            .checked_add(entry.file_len)
            .ok_or(VaultError::ManagerLimit)?;
        let mut hashed = HashedReader {
            inner: reader.take(entry.file_len),
            hasher: Sha256::new(),
        };
        visitor(&entry, &mut hashed)?;
        if hashed.inner.limit() != 0 {
            return Err(VaultError::ManagerCorrupt);
        }
        if hashed.hasher.finalize().as_slice() != entry.sha256 {
            return Err(VaultError::ManagerCorrupt);
        }
    }
    if total != header.total_file_bytes {
        return Err(VaultError::ManagerCorrupt);
    }
    read_footer(reader, &header)?;
    let mut trailing = [0u8; 1];
    if reader.read(&mut trailing)? != 0 {
        return Err(VaultError::ManagerCorrupt);
    }
    Ok(header)
}

pub fn validate_path(path: &str) -> Result<()> {
    if path.is_empty() || path.len() > MAX_ENTRY_PATH_BYTES {
        return Err(VaultError::ManagerPathNotAllowed);
    }
    if path.contains(['\\', ':', '\0']) || path.starts_with('/') {
        return Err(VaultError::ManagerPathNotAllowed);
    }
    for component in path.split('/') {
        if component.is_empty()
            || component == "."
            || component == ".."
            || component.ends_with(['.', ' '])
            || component.chars().any(char::is_control)
            || component.contains(['<', '>', '"', '|', '?', '*'])
            || is_reserved_name(component)
        {
            return Err(VaultError::ManagerPathNotAllowed);
        }
    }
    parse_path(path).map(|_| ())
}

pub fn parse_path(path: &str) -> Result<EntryKind> {
    validate_path_components(path)?;
    if let Some(generation) = parse_generation(path, "vault.", ".header") {
        return Ok(EntryKind::Header(generation));
    }
    if let Some(generation) = parse_generation(path, "manifest.", ".pvm") {
        return Ok(EntryKind::Manifest(generation));
    }
    let object_prefix = "objects/";
    if let Some(rest) = path.strip_prefix(object_prefix) {
        let mut parts = rest.split('/');
        let first = parts.next().ok_or(VaultError::ManagerPathNotAllowed)?;
        let second = parts.next().ok_or(VaultError::ManagerPathNotAllowed)?;
        let file = parts.next().ok_or(VaultError::ManagerPathNotAllowed)?;
        if parts.next().is_some()
            || !is_lower_hex(first, 2)
            || !is_lower_hex(second, 2)
            || !file.ends_with(".pvo")
        {
            return Err(VaultError::ManagerPathNotAllowed);
        }
        let id = parse_id(&file[..file.len() - 4])?;
        if first != &file[..2] || second != &file[2..4] {
            return Err(VaultError::ManagerPathNotAllowed);
        }
        return Ok(EntryKind::Object(id));
    }
    if let Some(file) = path.strip_prefix("thumbs/")
        && file.ends_with(".pvt")
    {
        return Ok(EntryKind::Thumbnail(parse_id(&file[..file.len() - 4])?));
    }
    Err(VaultError::ManagerPathNotAllowed)
}

pub fn hex_id(id: &[u8; 16]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut output = String::with_capacity(32);
    for byte in id {
        output.push(HEX[(byte >> 4) as usize] as char);
        output.push(HEX[(byte & 0x0f) as usize] as char);
    }
    output
}

pub fn object_path(id: &[u8; 16]) -> String {
    let hex = hex_id(id);
    format!("objects/{}/{}/{hex}.pvo", &hex[..2], &hex[2..4])
}

pub fn thumbnail_path(id: &[u8; 16]) -> String {
    format!("thumbs/{}.pvt", hex_id(id))
}

fn validate_path_components(path: &str) -> Result<()> {
    if path.is_empty()
        || path.len() > MAX_ENTRY_PATH_BYTES
        || path.contains(['\\', ':', '\0'])
        || path.starts_with('/')
    {
        return Err(VaultError::ManagerPathNotAllowed);
    }
    for component in path.split('/') {
        if component.is_empty()
            || component == "."
            || component == ".."
            || component.ends_with(['.', ' '])
            || component.chars().any(char::is_control)
        {
            return Err(VaultError::ManagerPathNotAllowed);
        }
    }
    Ok(())
}

fn parse_generation(path: &str, prefix: &str, suffix: &str) -> Option<u64> {
    let digits = path.strip_prefix(prefix)?.strip_suffix(suffix)?;
    if digits.len() != 20 || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok().filter(|generation| *generation > 0)
}

fn parse_id(value: &str) -> Result<[u8; 16]> {
    if !is_lower_hex(value, 32) {
        return Err(VaultError::ManagerPathNotAllowed);
    }
    let mut output = [0u8; 16];
    for (index, byte) in output.iter_mut().enumerate() {
        let pair = &value[index * 2..index * 2 + 2];
        *byte = u8::from_str_radix(pair, 16).map_err(|_| VaultError::ManagerPathNotAllowed)?;
    }
    Ok(output)
}

fn is_lower_hex(value: &str, len: usize) -> bool {
    value.len() == len
        && value
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
}

fn is_reserved_name(name: &str) -> bool {
    let stem = name
        .split('.')
        .next()
        .unwrap_or_default()
        .to_ascii_uppercase();
    matches!(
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
    )
}

struct HashedReader<R> {
    inner: R,
    hasher: Sha256,
}

impl<R: Read> Read for HashedReader<R> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let count = self.inner.read(buffer)?;
        self.hasher.update(&buffer[..count]);
        Ok(count)
    }
}

pub(crate) fn read_array<const N: usize>(reader: &mut (impl Read + ?Sized)) -> Result<[u8; N]> {
    let mut bytes = [0u8; N];
    reader.read_exact(&mut bytes)?;
    Ok(bytes)
}

fn take<const N: usize>(bytes: &[u8], offset: usize) -> Result<[u8; N]> {
    let end = offset.checked_add(N).ok_or(VaultError::ManagerCorrupt)?;
    let source = bytes.get(offset..end).ok_or(VaultError::ManagerCorrupt)?;
    let mut output = [0u8; N];
    output.copy_from_slice(source);
    Ok(output)
}

fn u16_at(bytes: &[u8], offset: usize) -> Result<u16> {
    Ok(u16::from_le_bytes(take(bytes, offset)?))
}

fn u64_at(bytes: &[u8], offset: usize) -> Result<u64> {
    Ok(u64::from_le_bytes(take(bytes, offset)?))
}

fn i64_at(bytes: &[u8], offset: usize) -> Result<i64> {
    Ok(i64::from_le_bytes(take(bytes, offset)?))
}

fn vec_for(len: usize) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    bytes
        .try_reserve_exact(len)
        .map_err(|_| VaultError::ResourceExhausted)?;
    bytes.resize(len, 0);
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use std::io::Cursor;

    use super::*;

    fn sample() -> (BackupHeader, Vec<Entry>, Vec<u8>) {
        let header = BackupHeader {
            vault_id: [0x11; 16],
            created_at: 7,
            entry_count: 1,
            total_file_bytes: 3,
        };
        let entry = Entry {
            path: "thumbs/0000000000000000000000000000000a.pvt".to_owned(),
            file_len: 3,
            sha256: Sha256::digest(b"abc").into(),
        };
        let mut bytes = header.encode();
        entry.write_metadata(&mut bytes).unwrap();
        bytes.extend_from_slice(b"abc");
        write_footer(&mut bytes, &header).unwrap();
        (header, vec![entry], bytes)
    }

    #[test]
    fn exact_layout_and_streaming_validation() {
        let (header, entries, bytes) = sample();
        assert_eq!(header.encode().len(), 48);
        assert_eq!(&bytes[..4], b"PVBK");
        assert_eq!(&bytes[bytes.len() - 24..bytes.len() - 16], b"PVBKEND1");
        let mut seen = Vec::new();
        let decoded = visit_backup(&mut Cursor::new(&bytes), |entry, data| {
            let mut copy = Vec::new();
            std::io::copy(data, &mut copy)?;
            seen.push((entry.clone(), copy));
            Ok(())
        })
        .unwrap();
        assert_eq!(decoded, header);
        assert_eq!(seen, vec![(entries[0].clone(), b"abc".to_vec())]);
    }

    #[test]
    fn rejects_tamper_truncation_and_append() {
        let (_, entries, bytes) = sample();
        let mut tampered = bytes.clone();
        let path_len = entries[0].path.len();
        tampered[HEADER_LEN + 2 + path_len + 8 + 32] ^= 1;
        assert!(
            visit_backup(&mut Cursor::new(tampered), |_, data| {
                std::io::copy(data, &mut std::io::sink())?;
                Ok(())
            })
            .is_err()
        );
        assert!(
            visit_backup(&mut Cursor::new(&bytes[..bytes.len() - 1]), |_, data| {
                std::io::copy(data, &mut std::io::sink())?;
                Ok(())
            })
            .is_err()
        );
        let mut appended = bytes;
        appended.push(0);
        assert!(
            visit_backup(&mut Cursor::new(appended), |_, data| {
                std::io::copy(data, &mut std::io::sink())?;
                Ok(())
            })
            .is_err()
        );
    }

    #[test]
    fn rejects_unsafe_or_non_whitelisted_paths() {
        for path in [
            "",
            "../escape",
            "/absolute",
            "C:/vault.header",
            "objects/../x",
            "objects\\aa\\bb\\x.pvo",
            "thumbs/00000000000000000000000000000000.pvt:stream",
            "thumbs/00000000000000000000000000000000.pvt.",
            "thumbs/00000000000000000000000000000000.pvt ",
            "thumbs/0000000000000000000000000000000G.pvt",
            "vault.1.header",
            ".lock",
            ".tmp/file",
        ] {
            assert!(validate_path(path).is_err(), "{path}");
        }
        assert!(validate_path("vault.00000000000000000001.header").is_ok());
        assert!(validate_path("manifest.00000000000000000002.pvm").is_ok());
        assert!(validate_path("objects/ab/cd/abcd0000000000000000000000000000.pvo").is_ok());
    }
}
