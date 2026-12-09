#![forbid(unsafe_code)]

pub mod backup;
pub mod constants;
pub mod encoding;
pub mod error;
pub mod header;
pub mod manifest;
pub mod object;
pub mod recovery;
pub mod thumbnail;

pub use error::FormatError;
pub use header::{CredentialSlot, VaultHeader};
pub use manifest::{
    Asset, Folder, Manifest, ManifestHeader, Tag, decode_manifest, decrypt_manifest,
    encode_manifest, encrypt_manifest,
};
pub use object::{
    ObjectFooter, ObjectHeader, block_count, block_plaintext_len, chunk_aad, chunk_nonce,
    decrypt_chunk, decrypt_chunk_with_key, derive_chunk_key, encrypt_chunk, encrypt_chunk_with_key,
    object_file_len,
};
pub use recovery::RecoveryCode;
pub use thumbnail::ThumbnailHeader;
