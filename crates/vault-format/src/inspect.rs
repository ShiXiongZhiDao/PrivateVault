use serde::{Deserialize, Serialize};
use std::io::{Read, Seek, SeekFrom};

use vault_crypto::KdfParams;
use vault_security::{Result, VaultError};

use crate::{FOOTER_LEN, expected_container_length, parse_footer, parse_header};

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StructureReport {
    pub format_version: u16,
    pub algorithm_suite_id: u16,
    pub kdf_id: u16,
    pub kdf_params: KdfParams,
    pub header_length: usize,
    pub metadata_ciphertext_length: usize,
    pub chunk_size: usize,
    pub chunk_count: u64,
    pub total_plaintext_length: u64,
    pub container_length: u64,
}

pub fn inspect_container<R: Read + Seek>(reader: &mut R) -> Result<StructureReport> {
    let container_length = reader.seek(SeekFrom::End(0))?;
    if container_length < 241 + FOOTER_LEN as u64 {
        return Err(VaultError::MalformedContainer);
    }

    reader.seek(SeekFrom::Start(0))?;
    let mut prefix = [0u8; 10];
    reader.read_exact(&mut prefix)?;
    let header_length = u32::from_be_bytes(
        prefix[6..10]
            .try_into()
            .map_err(|_| VaultError::MalformedContainer)?,
    ) as usize;
    if !(crate::MIN_HEADER_LEN..=crate::MAX_HEADER_LEN).contains(&header_length) {
        return Err(VaultError::MalformedContainer);
    }
    let required = (header_length as u64)
        .checked_add(FOOTER_LEN as u64)
        .ok_or(VaultError::MalformedContainer)?;
    if container_length < required {
        return Err(VaultError::MalformedContainer);
    }

    reader.seek(SeekFrom::Start(0))?;
    let mut header_bytes = Vec::new();
    header_bytes
        .try_reserve_exact(header_length)
        .map_err(|_| VaultError::ResourceExhausted)?;
    header_bytes.resize(header_length, 0);
    reader.read_exact(&mut header_bytes)?;
    let header = parse_header(&header_bytes)?;

    reader.seek(SeekFrom::Start(container_length - FOOTER_LEN as u64))?;
    let mut footer_bytes = [0u8; FOOTER_LEN];
    reader.read_exact(&mut footer_bytes)?;
    let footer = parse_footer(&footer_bytes)?;

    if expected_container_length(
        header.length as usize,
        footer.total_plaintext_length,
        footer.chunk_count,
    )? != container_length
    {
        return Err(VaultError::MalformedContainer);
    }

    Ok(StructureReport {
        format_version: header.version,
        algorithm_suite_id: header.suite_id,
        kdf_id: header.kdf_id,
        kdf_params: header.params,
        header_length: header.length as usize,
        metadata_ciphertext_length: header.metadata_ciphertext.len(),
        chunk_size: crate::CHUNK_SIZE,
        chunk_count: footer.chunk_count,
        total_plaintext_length: footer.total_plaintext_length,
        container_length,
    })
}
