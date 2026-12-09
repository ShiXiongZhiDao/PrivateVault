use crate::footer::FOOTER_LEN;
use vault_security::{Result, VaultError};

pub const CHUNK_SIZE: usize = 4 * 1024 * 1024;
pub const MAX_PLAINTEXT_LEN: u64 = 16 * 1024 * 1024 * 1024 * 1024;

pub fn chunk_count(total_plaintext_len: u64) -> Result<u64> {
    if total_plaintext_len > MAX_PLAINTEXT_LEN {
        return Err(VaultError::ResourceExhausted);
    }
    Ok(total_plaintext_len.div_ceil(CHUNK_SIZE as u64))
}

pub fn chunk_plaintext_len(total_plaintext_len: u64, chunk_index: u64) -> Result<usize> {
    let count = chunk_count(total_plaintext_len)?;
    if chunk_index >= count {
        return Err(VaultError::MalformedContainer);
    }
    let length = if chunk_index + 1 == count {
        total_plaintext_len - chunk_index * CHUNK_SIZE as u64
    } else {
        CHUNK_SIZE as u64
    };
    usize::try_from(length).map_err(|_| VaultError::MalformedContainer)
}

pub fn chunk_ciphertext_len(total_plaintext_len: u64, chunk_index: u64) -> Result<usize> {
    chunk_plaintext_len(total_plaintext_len, chunk_index)?
        .checked_add(16)
        .ok_or(VaultError::MalformedContainer)
}

pub fn expected_container_length(
    header_length: usize,
    total_plaintext_len: u64,
    chunk_count: u64,
) -> Result<u64> {
    if chunk_count != crate::chunk::chunk_count(total_plaintext_len)? {
        return Err(VaultError::MalformedContainer);
    }
    let tags = chunk_count
        .checked_mul(16)
        .ok_or(VaultError::MalformedContainer)?;
    u64::try_from(header_length)
        .ok()
        .and_then(|value| value.checked_add(total_plaintext_len))
        .and_then(|value| value.checked_add(tags))
        .and_then(|value| value.checked_add(FOOTER_LEN as u64))
        .ok_or(VaultError::MalformedContainer)
}
