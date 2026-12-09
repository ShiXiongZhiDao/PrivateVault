use std::sync::{Mutex, PoisonError};

use argon2::{Algorithm, Argon2, Block, Params, Version};
use secrecy::{ExposeSecret, SecretBox, SecretString};
use serde::{Deserialize, Serialize};
use unicode_normalization::{UNICODE_VERSION, UnicodeNormalization};
use vault_security::{Result, VaultError};
use zeroize::Zeroizing;

use crate::keys::SecretKey;

pub const MAX_RAW_PASSWORD_BYTES: usize = 16_384;
pub const MAX_PASSWORD_BYTES: usize = 1_024;

// Shared by PVLT and Manager derivations for the lifetime of the process.
static KDF_GATE: Mutex<()> = Mutex::new(());

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KdfParams {
    pub memory_kib: u32,
    pub iterations: u32,
    pub parallelism: u32,
}

impl KdfParams {
    pub const DEFAULT: Self = Self {
        memory_kib: 65_536,
        iterations: 3,
        parallelism: 1,
    };

    pub fn validate(self) -> Result<()> {
        if self.memory_kib < 19_456
            || self.memory_kib > 262_144
            || self.iterations < 1
            || self.iterations > 6
            || self.parallelism < 1
            || self.parallelism > 8
            || self.memory_kib < 8 * self.parallelism
        {
            return Err(VaultError::UnsupportedKdfParameters);
        }
        Ok(())
    }

    pub const fn is_above_default(self) -> bool {
        self.memory_kib > Self::DEFAULT.memory_kib
            || self.iterations > Self::DEFAULT.iterations
            || self.parallelism > Self::DEFAULT.parallelism
    }

    fn argon_params(self) -> Result<Params> {
        self.validate()?;
        Params::new(self.memory_kib, self.iterations, self.parallelism, Some(32))
            .map_err(|_| VaultError::UnsupportedKdfParameters)
    }
}

impl Default for KdfParams {
    fn default() -> Self {
        Self::DEFAULT
    }
}

pub fn normalize_password(input: &str) -> Result<Zeroizing<Vec<u8>>> {
    if input.len() > MAX_RAW_PASSWORD_BYTES {
        return Err(VaultError::InvalidInput("password input is too long"));
    }

    let mut normalized = Zeroizing::new(Vec::new());
    normalized
        .try_reserve(MAX_PASSWORD_BYTES)
        .map_err(|_| VaultError::ResourceExhausted)?;

    for character in input.nfc() {
        let mut encoded = [0u8; 4];
        let text = character.encode_utf8(&mut encoded);
        let next_len = normalized
            .len()
            .checked_add(text.len())
            .ok_or(VaultError::InvalidInput("password input is too long"))?;
        if next_len > MAX_PASSWORD_BYTES {
            return Err(VaultError::InvalidInput("password input is too long"));
        }
        normalized.extend_from_slice(text.as_bytes());
    }

    if normalized.is_empty() {
        return Err(VaultError::InvalidInput("password must not be empty"));
    }
    Ok(normalized)
}

pub fn derive_kek(password: SecretString, params: KdfParams, salt: &[u8; 16]) -> Result<SecretKey> {
    let params = params.argon_params()?;
    let password = normalize_password(password.expose_secret())?;
    let argon2 = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
    let _guard = KDF_GATE.lock().unwrap_or_else(PoisonError::into_inner);

    let mut memory = Zeroizing::new(Vec::new());
    memory
        .try_reserve_exact(argon2.params().block_count())
        .map_err(|_| VaultError::ResourceExhausted)?;
    memory.resize(argon2.params().block_count(), Block::default());

    let mut output = Zeroizing::new([0u8; 32]);
    let derivation = argon2.hash_password_into_with_memory(
        password.as_slice(),
        salt,
        output.as_mut_slice(),
        memory.as_mut_slice(),
    );
    derivation.map_err(|_| VaultError::ResourceExhausted)?;

    Ok(SecretBox::new(Box::new(output)))
}

pub fn unicode_version() -> (u8, u8, u8) {
    UNICODE_VERSION
}

#[cfg(test)]
mod tests {
    use super::{KDF_GATE, PoisonError};

    #[test]
    fn kdf_gate_is_shared_across_threads() {
        let guard = KDF_GATE.lock().unwrap_or_else(PoisonError::into_inner);
        let blocked = std::thread::spawn(|| KDF_GATE.try_lock().is_err())
            .join()
            .unwrap_or(false);
        assert!(blocked, "another thread must observe the held global gate");
        drop(guard);
        assert!(
            KDF_GATE.try_lock().is_ok(),
            "released gate must be acquirable"
        );
    }
}
