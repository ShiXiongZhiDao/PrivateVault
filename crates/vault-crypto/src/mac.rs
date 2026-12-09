use hmac::{Hmac, KeyInit, Mac};
use sha2::{Digest, Sha256};
use vault_security::{Result, VaultError};

pub fn hmac_sha256(key: &[u8], data: &[u8]) -> Result<[u8; 32]> {
    if key.len() != 32 {
        return Err(VaultError::InvalidInput("HMAC key must be 32 bytes"));
    }
    let mut mac = Hmac::<Sha256>::new_from_slice(key)
        .map_err(|_| VaultError::InvalidInput("HMAC key must be 32 bytes"))?;
    mac.update(data);
    let output = mac.finalize().into_bytes();
    let mut tag = [0u8; 32];
    tag.copy_from_slice(&output);
    Ok(tag)
}

pub fn verify_hmac_sha256(key: &[u8], data: &[u8], expected: &[u8; 32]) -> Result<()> {
    if key.len() != 32 {
        return Err(VaultError::InvalidInput("HMAC key must be 32 bytes"));
    }
    let mut mac = Hmac::<Sha256>::new_from_slice(key)
        .map_err(|_| VaultError::InvalidInput("HMAC key must be 32 bytes"))?;
    mac.update(data);
    mac.verify_slice(expected)
        .map_err(|_| VaultError::PasswordOrIntegrityFailure)
}

pub fn sha256(data: &[u8]) -> [u8; 32] {
    Sha256::digest(data).into()
}
