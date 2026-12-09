#![forbid(unsafe_code)]

mod aad;
mod aead;
mod hkdf;
pub mod kdf;
mod keys;
mod mac;
pub mod random;

pub use aad::{
    AEAD_TAG_LEN, ALGORITHM_SUITE_ID, CHUNK_SIZE, FORMAT_VERSION, HEADER_CORE_LEN, KDF_ID,
    MAX_METADATA_PLAINTEXT_LEN, MIN_METADATA_PLAINTEXT_LEN, chunk_aad, chunk_nonce, metadata_aad,
    wrap_aad,
};
#[cfg(any(test, feature = "testkit"))]
pub use aead::wrap_dek_with_nonce;
pub use aead::{
    ChunkContext, WrappedDek, decrypt_aead, decrypt_aead_zeroizing, decrypt_chunk,
    decrypt_metadata, encrypt_aead, encrypt_chunk, encrypt_metadata, encrypt_metadata_with_nonce,
    unwrap_dek, wrap_dek,
};
pub use hkdf::{Subkeys, derive_subkeys, hkdf_sha256, hkdf_sha256_zeroizing};
pub use kdf::{KdfParams, derive_kek, normalize_password, unicode_version};
pub use keys::SecretKey;
pub use mac::{hmac_sha256, sha256, verify_hmac_sha256};
pub use random::{generate_dek, hex_lower, random_array, random_hex};

#[cfg(test)]
mod tests;
