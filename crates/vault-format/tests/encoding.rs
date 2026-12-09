#![allow(clippy::expect_used, clippy::unwrap_used)]

use vault_format::{
    CHUNK_SIZE, MAX_FILENAME_BYTES, MAX_PLAINTEXT_LEN, Metadata, chunk_ciphertext_len, chunk_count,
    chunk_plaintext_len, expected_container_length,
};
use vault_security::VaultError;

#[test]
fn chunk_lengths_cover_empty_single_and_final_short_chunks() {
    assert_eq!(chunk_count(0).unwrap(), 0);
    assert!(chunk_plaintext_len(0, 0).is_err());
    assert_eq!(chunk_count(1).unwrap(), 1);
    assert_eq!(chunk_plaintext_len(1, 0).unwrap(), 1);
    assert_eq!(chunk_ciphertext_len(1, 0).unwrap(), 17);
    assert_eq!(chunk_count(CHUNK_SIZE as u64).unwrap(), 1);
    assert_eq!(
        chunk_plaintext_len(CHUNK_SIZE as u64, 0).unwrap(),
        CHUNK_SIZE
    );
    assert_eq!(chunk_count(CHUNK_SIZE as u64 + 1).unwrap(), 2);
    assert_eq!(
        chunk_plaintext_len(CHUNK_SIZE as u64 + 1, 0).unwrap(),
        CHUNK_SIZE
    );
    assert_eq!(chunk_plaintext_len(CHUNK_SIZE as u64 + 1, 1).unwrap(), 1);
    assert!(chunk_plaintext_len(CHUNK_SIZE as u64 + 1, 2).is_err());
}

#[test]
fn container_length_uses_checked_arithmetic_and_exact_chunk_count() {
    assert_eq!(expected_container_length(241, 0, 0).unwrap(), 333);
    assert_eq!(expected_container_length(300, 1, 1).unwrap(), 409);
    assert!(expected_container_length(300, 1, 0).is_err());
    assert!(matches!(
        expected_container_length(usize::MAX, 0, 0),
        Err(VaultError::MalformedContainer)
    ));
    assert!(matches!(
        chunk_count(u64::MAX),
        Err(VaultError::ResourceExhausted)
    ));
    assert!(matches!(
        chunk_count(MAX_PLAINTEXT_LEN + 1),
        Err(VaultError::ResourceExhausted)
    ));
}

#[test]
fn metadata_roundtrip_preserves_exact_unicode_filename() {
    for filename in [
        "a.bin",
        "秘密🔐.txt",
        "e\u{301}.txt",
        &"x".repeat(MAX_FILENAME_BYTES),
    ] {
        let metadata = Metadata::new(filename.to_owned(), 12_345).unwrap();
        let encoded = metadata.encode().unwrap();
        assert_eq!(Metadata::parse(&encoded).unwrap(), metadata);
    }
    let shortest = Metadata::new("x".to_owned(), 0).unwrap().encode().unwrap();
    let longest = Metadata::new("x".repeat(MAX_FILENAME_BYTES), 0)
        .unwrap()
        .encode()
        .unwrap();
    assert_eq!(shortest.len(), 15);
    assert_eq!(longest.len(), 1_038);
    assert!(Metadata::parse(&shortest).is_ok());
    assert!(Metadata::parse(&longest).is_ok());
}

#[test]
fn metadata_rejects_invalid_lengths_versions_and_flags() {
    assert!(Metadata::new(String::new(), 0).is_err());
    assert!(Metadata::new("x".repeat(MAX_FILENAME_BYTES + 1), 0).is_err());
    assert!(matches!(
        Metadata::new("a".to_owned(), MAX_PLAINTEXT_LEN + 1),
        Err(VaultError::ResourceExhausted)
    ));
    let mut oversized = Metadata::new("a.bin".to_owned(), 42)
        .unwrap()
        .encode()
        .unwrap();
    oversized[6..14].copy_from_slice(&(MAX_PLAINTEXT_LEN + 1).to_be_bytes());
    assert!(matches!(
        Metadata::parse(&oversized),
        Err(VaultError::ResourceExhausted)
    ));

    let valid = Metadata::new("a.bin".to_owned(), 42)
        .unwrap()
        .encode()
        .unwrap();
    let mut version = valid.clone();
    version[0..2].copy_from_slice(&2u16.to_be_bytes());
    assert!(matches!(
        Metadata::parse(&version),
        Err(VaultError::UnsupportedFormat)
    ));
    let mut flags = valid.clone();
    flags[2..4].copy_from_slice(&1u16.to_be_bytes());
    assert!(matches!(
        Metadata::parse(&flags),
        Err(VaultError::MalformedContainer)
    ));
    let mut name_len = valid.clone();
    name_len[4..6].copy_from_slice(&0u16.to_be_bytes());
    assert!(matches!(
        Metadata::parse(&name_len),
        Err(VaultError::MalformedContainer)
    ));
    let mut invalid_utf8 = valid.clone();
    invalid_utf8[14] = 0xff;
    assert!(matches!(
        Metadata::parse(&invalid_utf8),
        Err(VaultError::MalformedContainer)
    ));
    let mut trailing = valid;
    trailing.push(0);
    assert!(matches!(
        Metadata::parse(&trailing),
        Err(VaultError::MalformedContainer)
    ));
}
