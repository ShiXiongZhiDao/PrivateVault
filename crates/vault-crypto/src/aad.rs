use vault_security::{Result, VaultError};

use crate::kdf::KdfParams;

pub const FORMAT_VERSION: u16 = 1;
pub const ALGORITHM_SUITE_ID: u16 = 1;
pub const KDF_ID: u16 = 1;
pub const HEADER_CORE_LEN: usize = 178;
pub const CHUNK_SIZE: usize = 4 * 1024 * 1024;
pub const AEAD_TAG_LEN: usize = 16;
pub const MAX_METADATA_PLAINTEXT_LEN: usize = 1_038;
pub const MIN_METADATA_PLAINTEXT_LEN: usize = 15;

pub fn wrap_aad(
    version: u16,
    suite_id: u16,
    kdf_id: u16,
    params: KdfParams,
    salt: &[u8; 16],
    file_id: &[u8; 16],
) -> [u8; 66] {
    let mut aad = [0u8; 66];
    aad[..16].copy_from_slice(b"PVLT/v1/dek-wrap");
    aad[16..18].copy_from_slice(&version.to_be_bytes());
    aad[18..20].copy_from_slice(&suite_id.to_be_bytes());
    aad[20..22].copy_from_slice(&kdf_id.to_be_bytes());
    aad[22..26].copy_from_slice(&params.memory_kib.to_be_bytes());
    aad[26..30].copy_from_slice(&params.iterations.to_be_bytes());
    aad[30..34].copy_from_slice(&params.parallelism.to_be_bytes());
    aad[34..50].copy_from_slice(salt);
    aad[50..66].copy_from_slice(file_id);
    aad
}

pub fn metadata_aad(
    version: u16,
    suite_id: u16,
    file_id: &[u8; 16],
    header_core: &[u8],
) -> Result<[u8; 214]> {
    if header_core.len() != HEADER_CORE_LEN {
        return Err(VaultError::InvalidInput("header core must be 178 bytes"));
    }
    let mut aad = [0u8; 214];
    aad[..16].copy_from_slice(b"PVLT/v1/metadata");
    aad[16..18].copy_from_slice(&version.to_be_bytes());
    aad[18..20].copy_from_slice(&suite_id.to_be_bytes());
    aad[20..36].copy_from_slice(file_id);
    aad[36..].copy_from_slice(header_core);
    Ok(aad)
}

#[allow(clippy::too_many_arguments)]
pub fn chunk_aad(
    version: u16,
    suite_id: u16,
    file_id: &[u8; 16],
    header_digest: &[u8; 32],
    chunk_index: u64,
    plaintext_len: usize,
    ciphertext_len: usize,
) -> Result<[u8; 81]> {
    let plaintext_len = u32::try_from(plaintext_len)
        .map_err(|_| VaultError::InvalidInput("chunk plaintext is too long"))?;
    let ciphertext_len = u32::try_from(ciphertext_len)
        .map_err(|_| VaultError::InvalidInput("chunk ciphertext is too long"))?;
    let expected_ciphertext_len = plaintext_len
        .checked_add(AEAD_TAG_LEN as u32)
        .ok_or(VaultError::InvalidInput("chunk ciphertext is too long"))?;
    if plaintext_len == 0
        || plaintext_len as usize > CHUNK_SIZE
        || ciphertext_len != expected_ciphertext_len
    {
        return Err(VaultError::InvalidInput("invalid chunk lengths"));
    }

    let mut aad = [0u8; 81];
    aad[..13].copy_from_slice(b"PVLT/v1/chunk");
    aad[13..15].copy_from_slice(&version.to_be_bytes());
    aad[15..17].copy_from_slice(&suite_id.to_be_bytes());
    aad[17..33].copy_from_slice(file_id);
    aad[33..65].copy_from_slice(header_digest);
    aad[65..73].copy_from_slice(&chunk_index.to_be_bytes());
    aad[73..77].copy_from_slice(&plaintext_len.to_be_bytes());
    aad[77..81].copy_from_slice(&ciphertext_len.to_be_bytes());
    Ok(aad)
}

pub fn chunk_nonce(nonce_prefix: &[u8; 16], chunk_index: u64) -> [u8; 24] {
    let mut nonce = [0u8; 24];
    nonce[..16].copy_from_slice(nonce_prefix);
    nonce[16..].copy_from_slice(&chunk_index.to_be_bytes());
    nonce
}
