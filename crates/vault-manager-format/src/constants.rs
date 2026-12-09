#![forbid(unsafe_code)]

pub const PVMH_MAGIC: &[u8; 4] = b"PVMH";
pub const PVM1_MAGIC: &[u8; 4] = b"PVM1";
/// PVM1 manifest format version (unchanged by PVMH v2).
pub const FORMAT_VERSION: u16 = 1;
pub const ALGORITHM_SUITE_ID: u16 = 1;
pub const KDF_ID: u16 = 1;

/// PVMH v2 header constants.
pub const PVMH_VERSION: u16 = 2;
pub const PVMH_PREAMBLE_LEN: usize = 34;
pub const PVMH_SLOT_LEN: usize = 102;
pub const PVMH_MAC_LEN: usize = 32;
pub const PVMH_MIN_LEN: usize = PVMH_PREAMBLE_LEN + PVMH_SLOT_LEN + PVMH_MAC_LEN;
pub const PVMH_MAX_LEN: usize = PVMH_PREAMBLE_LEN + 2 * PVMH_SLOT_LEN + PVMH_MAC_LEN;
pub const MAX_SLOT_COUNT: usize = 2;
pub const SLOT_TYPE_PASSWORD: u8 = 1;
pub const SLOT_TYPE_RECOVERY: u8 = 2;
pub const SLOT_KDF_ARGON2ID: u8 = 1;
pub const SLOT_KDF_HKDF_SHA256: u8 = 2;
pub const SLOT_WRAP_AAD_PREFIX: &[u8] = b"PVMV/v2/slot-wrap";
pub const HEADER_MAC_LABEL: &[u8] = b"private-vault/pvmv/v2/header-mac";
pub const RECOVERY_WRAP_LABEL: &[u8] = b"private-vault/pvmv/v2/recovery-wrap";
pub const RECOVERY_ENTROPY_LEN: usize = 20;
pub const RECOVERY_CODE_CHARS: usize = 32;
pub const RECOVERY_CHECKSUM_CHARS: usize = 4;
pub const RECOVERY_TOTAL_CHARS: usize = 36;

pub const VMK_LEN: usize = 32;
pub const WRAPPED_VMK_LEN: usize = 48;
pub const AEAD_TAG_LEN: usize = 16;

pub const DEFAULT_M_COST_KIB: u32 = 262_144;
pub const DEFAULT_T_COST: u32 = 3;
pub const DEFAULT_P_COST: u32 = 1;
pub const MIN_M_COST_KIB: u32 = 19_456;
pub const MAX_M_COST_KIB: u32 = 262_144;
pub const MIN_T_COST: u32 = 1;
pub const MAX_T_COST: u32 = 6;
pub const MIN_P_COST: u32 = 1;
pub const MAX_P_COST: u32 = 8;

pub const MANIFEST_HEADER_LEN: usize = 64;
pub const MANIFEST_KDF_LABEL: &[u8] = b"private-vault/pvmv/v1/manifest";
pub const MANIFEST_AAD_PREFIX: &[u8] = b"PVMV/v1/manifest";

pub const MAX_MANIFEST_CIPHERTEXT_LEN: usize = 128 * 1024 * 1024;
pub const MAX_MANIFEST_PLAINTEXT_LEN: usize = MAX_MANIFEST_CIPHERTEXT_LEN - AEAD_TAG_LEN;
pub const MAX_VAULT_NAME_BYTES: usize = 256;
pub const MAX_FOLDER_COUNT: usize = 10_000;
pub const MAX_TAG_COUNT: usize = 10_000;
pub const MAX_ASSET_COUNT: usize = 100_000;
pub const MAX_FOLDER_DEPTH: usize = 256;
pub const MAX_NAME_BYTES: usize = 1_024;
pub const MAX_TAG_NAME_BYTES: usize = 256;
pub const MAX_MIME_BYTES: usize = 128;
pub const MAX_TAGS_PER_ASSET: usize = 64;
pub const MAX_PROGRESS_BYTES: usize = 4_096;

pub const ZERO_ID: [u8; 16] = [0; 16];

pub const PVO1_MAGIC: &[u8; 4] = b"PVO1";
pub const PVO1_FOOTER_MAGIC: &[u8; 8] = b"PVO1FTR1";
pub const PVO1_HEADER_LEN: usize = 180;
pub const PVO1_FOOTER_LEN: usize = 92;
pub const PVO1_BLOCK_1_MIB: u32 = 1024 * 1024;
pub const PVO1_BLOCK_4_MIB: u32 = 4 * 1024 * 1024;
pub const PVO1_MAX_PLAINTEXT_LEN: u64 = 16 * 1024 * 1024 * 1024 * 1024;
pub const OBJECT_WRAP_LABEL: &[u8] = b"private-vault/pvmv/v1/object-wrap";
pub const OBJECT_HEADER_LABEL: &[u8] = b"private-vault/pvmv/v1/object-header";
pub const OBJECT_FOOTER_LABEL: &[u8] = b"private-vault/pvmv/v1/object-footer";
pub const OBJECT_CHUNK_LABEL: &[u8] = b"private-vault/pvmv/v1/object-chunk";
pub const OBJECT_DEK_AAD_PREFIX: &[u8] = b"PVMV/v1/object-dek-wrap";
pub const OBJECT_FOOTER_AAD_PREFIX: &[u8] = b"PVMV/v1/object-footer";
pub const OBJECT_CHUNK_AAD_PREFIX: &[u8] = b"PVMV/v1/object-chunk";

pub const PVT1_MAGIC: &[u8; 4] = b"PVT1";
pub const PVT1_HEADER_LEN: usize = 89;
pub const PVT1_MAX_PLAINTEXT_LEN: u32 = 1024 * 1024;
pub const THUMBNAIL_LABEL: &[u8] = b"private-vault/pvmv/v1/thumbnail";
pub const THUMBNAIL_AAD_PREFIX: &[u8] = b"PVMV/v1/thumbnail";
pub const THUMBNAIL_MIME_JPEG: u8 = 1;
