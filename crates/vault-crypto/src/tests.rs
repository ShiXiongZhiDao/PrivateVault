#![allow(clippy::expect_used, clippy::unwrap_used)]

use crate::kdf::KdfParams;
use crate::{
    ALGORITHM_SUITE_ID, CHUNK_SIZE, ChunkContext, FORMAT_VERSION, MAX_METADATA_PLAINTEXT_LEN,
    MIN_METADATA_PLAINTEXT_LEN, Subkeys, WrappedDek, chunk_aad, chunk_nonce, decrypt_aead,
    decrypt_chunk, decrypt_metadata, derive_kek, derive_subkeys, encrypt_aead, encrypt_chunk,
    encrypt_metadata, encrypt_metadata_with_nonce, generate_dek, hkdf_sha256, hmac_sha256,
    metadata_aad, normalize_password, random_array, sha256, unwrap_dek, verify_hmac_sha256,
    wrap_aad, wrap_dek, wrap_dek_with_nonce,
};
use secrecy::{ExposeSecret, SecretString};
use vault_security::VaultError;
use zeroize::Zeroizing;

fn fixed_bytes<const N: usize>(seed: u8) -> [u8; N] {
    std::array::from_fn(|index| seed.wrapping_add(index as u8))
}

fn fixed_header_core() -> [u8; 178] {
    fixed_bytes(3)
}

#[test]
fn password_normalization_is_nfc_and_preserves_spaces() {
    let nfc = normalize_password("Café🔐").expect("valid password");
    let nfd = normalize_password("Cafe\u{301}🔐").expect("valid password");
    assert_eq!(nfc.as_slice(), nfd.as_slice());
    assert_eq!(nfc.as_slice(), "Café🔐".as_bytes());
    assert_ne!(
        normalize_password(" secret ")
            .expect("valid password")
            .as_slice(),
        normalize_password("secret")
            .expect("valid password")
            .as_slice()
    );
    assert_eq!(crate::kdf::unicode_version(), (18, 0, 0));
}

#[test]
fn password_length_limits_apply_before_and_after_normalization() {
    assert!(matches!(
        normalize_password(""),
        Err(VaultError::InvalidInput("password must not be empty"))
    ));
    assert!(normalize_password(&"a".repeat(1_024)).is_ok());
    assert!(normalize_password(&"a".repeat(1_025)).is_err());
    assert!(normalize_password(&"a".repeat(16_384)).is_err());
    assert!(normalize_password(&"a".repeat(16_385)).is_err());
    assert!(normalize_password(&"🔐".repeat(256)).is_ok());
    assert!(normalize_password(&"🔐".repeat(257)).is_err());
    assert!(normalize_password(&"\u{0344}".repeat(300)).is_err());
}

#[test]
fn kdf_parameter_bounds_are_enforced() {
    assert!(KdfParams::DEFAULT.validate().is_ok());
    assert!(
        KdfParams {
            memory_kib: 19_456,
            iterations: 1,
            parallelism: 1
        }
        .validate()
        .is_ok()
    );
    assert!(
        KdfParams {
            memory_kib: 262_144,
            iterations: 6,
            parallelism: 8
        }
        .validate()
        .is_ok()
    );
    for params in [
        KdfParams {
            memory_kib: 19_455,
            iterations: 3,
            parallelism: 1,
        },
        KdfParams {
            memory_kib: 262_145,
            iterations: 3,
            parallelism: 1,
        },
        KdfParams {
            memory_kib: 65_536,
            iterations: 0,
            parallelism: 1,
        },
        KdfParams {
            memory_kib: 65_536,
            iterations: 7,
            parallelism: 1,
        },
        KdfParams {
            memory_kib: 65_536,
            iterations: 3,
            parallelism: 0,
        },
        KdfParams {
            memory_kib: 65_536,
            iterations: 3,
            parallelism: 9,
        },
    ] {
        assert!(matches!(
            params.validate(),
            Err(VaultError::UnsupportedKdfParameters)
        ));
    }
    assert!(!KdfParams::DEFAULT.is_above_default());
    assert!(
        KdfParams {
            memory_kib: 131_072,
            ..KdfParams::DEFAULT
        }
        .is_above_default()
    );
}

#[test]
fn kdf_is_deterministic_for_nfc_and_rejects_wrong_password_by_change() {
    let salt = fixed_bytes(11);
    let first = derive_kek(SecretString::from("Café🔐"), KdfParams::DEFAULT, &salt).expect("KDF");
    let equivalent = derive_kek(
        SecretString::from("Cafe\u{301}🔐"),
        KdfParams::DEFAULT,
        &salt,
    )
    .expect("KDF");
    let wrong = derive_kek(SecretString::from("Café🔐!"), KdfParams::DEFAULT, &salt).expect("KDF");
    assert_eq!(first.expose_secret(), equivalent.expose_secret());
    assert_ne!(first.expose_secret(), wrong.expose_secret());
    assert!(format!("{first:?}").contains("[REDACTED]"));
}

#[test]
fn generic_aead_roundtrip_and_authentication_failures() {
    let key = fixed_bytes(9);
    let nonce = fixed_bytes(41);
    let aad = b"PVMV/v1/manifest\x00header";
    let plaintext = b"caller-supplied AAD\x00binary\xffpayload";

    let ciphertext = encrypt_aead(&key, &nonce, aad, plaintext).expect("encrypt");
    assert_eq!(ciphertext.len(), plaintext.len() + crate::AEAD_TAG_LEN);
    assert_eq!(
        decrypt_aead(&key, &nonce, aad, &ciphertext).expect("decrypt"),
        plaintext
    );
    let empty = encrypt_aead(&key, &nonce, aad, &[]).expect("encrypt empty");
    assert_eq!(empty.len(), crate::AEAD_TAG_LEN);
    assert!(
        decrypt_aead(&key, &nonce, aad, &empty)
            .expect("decrypt empty")
            .is_empty()
    );

    assert!(matches!(
        decrypt_aead(&fixed_bytes(10), &nonce, aad, &ciphertext),
        Err(VaultError::PasswordOrIntegrityFailure)
    ));
    assert!(matches!(
        decrypt_aead(&key, &fixed_bytes(42), aad, &ciphertext),
        Err(VaultError::PasswordOrIntegrityFailure)
    ));
    assert!(matches!(
        decrypt_aead(&key, &nonce, b"wrong AAD", &ciphertext),
        Err(VaultError::PasswordOrIntegrityFailure)
    ));

    for index in [0, plaintext.len(), ciphertext.len() - 1] {
        let mut tampered = ciphertext.clone();
        tampered[index] ^= 1;
        assert!(matches!(
            decrypt_aead(&key, &nonce, aad, &tampered),
            Err(VaultError::PasswordOrIntegrityFailure)
        ));
    }
    for length in [0, 1, crate::AEAD_TAG_LEN - 1] {
        assert!(matches!(
            decrypt_aead(&key, &nonce, aad, &ciphertext[..length]),
            Err(VaultError::MalformedContainer)
        ));
    }
    assert!(matches!(
        decrypt_aead(&key, &nonce, aad, &ciphertext[..ciphertext.len() - 1]),
        Err(VaultError::PasswordOrIntegrityFailure)
    ));
}

#[test]
fn hkdf_sha256_matches_rfc5869_case_1_and_separates_info() {
    // RFC 5869, Appendix A.1, SHA-256 test case 1.
    let ikm = [0x0b; 22];
    let salt: [u8; 13] = [
        0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0a, 0x0b, 0x0c,
    ];
    let info = [0xf0, 0xf1, 0xf2, 0xf3, 0xf4, 0xf5, 0xf6, 0xf7, 0xf8, 0xf9];
    let expected = [
        0x3c, 0xb2, 0x5f, 0x25, 0xfa, 0xac, 0xd5, 0x7a, 0x90, 0x43, 0x4f, 0x64, 0xd0, 0x36, 0x2f,
        0x2a, 0x2d, 0x2d, 0x0a, 0x90, 0xcf, 0x1a, 0x5a, 0x4c, 0x5d, 0xb0, 0x2d, 0x56, 0xec, 0xc4,
        0xc5, 0xbf,
    ];
    assert_eq!(hkdf_sha256(&ikm, &salt, &info).expect("HKDF"), expected);

    let first_info = hkdf_sha256(
        b"input key material",
        &[0; 32],
        b"private-vault/pvmv/v1/manifest",
    )
    .expect("first info");
    let second_info = hkdf_sha256(
        b"input key material",
        &[0; 32],
        b"private-vault/pvmv/v1/object-wrap",
    )
    .expect("second info");
    assert_ne!(first_info, second_info);
}

#[test]
fn random_material_has_expected_sizes_and_does_not_repeat() {
    let first = random_array::<32>().expect("random");
    let second = random_array::<32>().expect("random");
    assert_ne!(first, second);
    assert_eq!(first.len(), 32);
    let first_dek = generate_dek().expect("DEK");
    let second_dek = generate_dek().expect("DEK");
    assert_ne!(first_dek.expose_secret(), second_dek.expose_secret());
}

#[test]
fn hkdf_subkeys_are_deterministic_distinct_and_redacted() {
    let dek = fixed_bytes(21);
    let first = derive_subkeys(&dek).expect("subkeys");
    let second = derive_subkeys(&dek).expect("subkeys");
    assert_eq!(first.chunk(), second.chunk());
    assert_eq!(first.metadata(), second.metadata());
    assert_eq!(first.header(), second.header());
    assert_eq!(first.footer(), second.footer());
    let keys = [
        first.chunk(),
        first.metadata(),
        first.header(),
        first.footer(),
    ];
    for (index, key) in keys.iter().enumerate() {
        for other in keys.iter().skip(index + 1) {
            assert_ne!(*key, *other);
        }
    }
    assert!(format!("{first:?}").contains("[REDACTED]"));
}

#[test]
fn aad_encodings_have_exact_lengths_and_bind_fields() {
    let params = KdfParams::DEFAULT;
    let salt = fixed_bytes(31);
    let file_id = fixed_bytes(47);
    let wrap = wrap_aad(
        FORMAT_VERSION,
        ALGORITHM_SUITE_ID,
        1,
        params,
        &salt,
        &file_id,
    );
    assert_eq!(wrap.len(), 66);
    assert_eq!(&wrap[..16], b"PVLT/v1/dek-wrap");
    assert_ne!(
        wrap,
        wrap_aad(
            FORMAT_VERSION,
            ALGORITHM_SUITE_ID,
            1,
            params,
            &salt,
            &fixed_bytes(48)
        )
    );

    let header_core = fixed_header_core();
    let metadata = metadata_aad(FORMAT_VERSION, ALGORITHM_SUITE_ID, &file_id, &header_core)
        .expect("metadata AAD");
    assert_eq!(metadata.len(), 214);
    assert!(metadata_aad(FORMAT_VERSION, ALGORITHM_SUITE_ID, &file_id, &[0; 177]).is_err());

    let digest = fixed_bytes(79);
    let chunk = chunk_aad(
        FORMAT_VERSION,
        ALGORITHM_SUITE_ID,
        &file_id,
        &digest,
        7,
        64,
        80,
    )
    .expect("chunk AAD");
    assert_eq!(chunk.len(), 81);
    assert_ne!(
        chunk,
        chunk_aad(
            FORMAT_VERSION,
            ALGORITHM_SUITE_ID,
            &file_id,
            &digest,
            8,
            64,
            80
        )
        .expect("chunk AAD")
    );
    assert!(
        chunk_aad(
            FORMAT_VERSION,
            ALGORITHM_SUITE_ID,
            &file_id,
            &digest,
            7,
            64,
            79
        )
        .is_err()
    );
    assert!(
        chunk_aad(
            FORMAT_VERSION,
            ALGORITHM_SUITE_ID,
            &file_id,
            &digest,
            7,
            0,
            16
        )
        .is_err()
    );

    let prefix = fixed_bytes(101);
    let expected_nonce: [u8; 24] = [prefix.as_slice(), &7u64.to_be_bytes()]
        .concat()
        .try_into()
        .unwrap();
    assert_eq!(chunk_nonce(&prefix, 7), expected_nonce);
    assert_ne!(chunk_nonce(&prefix, 7), chunk_nonce(&prefix, 8));
}

#[test]
fn dek_wrap_roundtrip_and_tamper_detection() {
    let kek = fixed_bytes(121);
    let dek = fixed_bytes(153);
    let nonce = fixed_bytes(185);
    let aad = wrap_aad(
        FORMAT_VERSION,
        ALGORITHM_SUITE_ID,
        1,
        KdfParams::DEFAULT,
        &fixed_bytes(207),
        &fixed_bytes(223),
    );
    let wrapped = wrap_dek_with_nonce(&kek, &dek, &nonce, &aad).expect("wrap");
    assert_eq!(wrapped.ciphertext.len(), 48);
    let unwrapped = unwrap_dek(&kek, &wrapped, &aad).expect("unwrap");
    assert_eq!(unwrapped.expose_secret(), &Zeroizing::new(dek));

    let mut changed_aad = aad;
    changed_aad[0] ^= 1;
    assert!(matches!(
        unwrap_dek(&kek, &wrapped, &changed_aad),
        Err(VaultError::PasswordOrIntegrityFailure)
    ));
    assert!(matches!(
        unwrap_dek(&fixed_bytes(122), &wrapped, &aad),
        Err(VaultError::PasswordOrIntegrityFailure)
    ));
    let mut tampered = WrappedDek {
        nonce: wrapped.nonce,
        ciphertext: Zeroizing::new(*wrapped.ciphertext),
    };
    tampered.ciphertext[0] ^= 1;
    assert!(matches!(
        unwrap_dek(&kek, &tampered, &aad),
        Err(VaultError::PasswordOrIntegrityFailure)
    ));
}

#[test]
fn metadata_aead_roundtrip_and_tamper_detection() {
    let key = fixed_bytes(1);
    let nonce = fixed_bytes(33);
    let aad = [0x5a; 214];
    let plaintext = b"metadata-v1-payload";
    let ciphertext =
        encrypt_metadata_with_nonce(&key, &nonce, &aad, plaintext).expect("encrypt metadata");
    assert_eq!(
        decrypt_metadata(&key, &nonce, &aad, &ciphertext)
            .expect("decrypt")
            .as_slice(),
        plaintext
    );
    let mut tampered = ciphertext.to_vec();
    tampered[0] ^= 1;
    assert!(matches!(
        decrypt_metadata(&key, &nonce, &aad, &tampered),
        Err(VaultError::PasswordOrIntegrityFailure)
    ));
    assert!(
        encrypt_metadata_with_nonce(&key, &nonce, &aad, &vec![0; MAX_METADATA_PLAINTEXT_LEN + 1])
            .is_err()
    );
    assert!(
        encrypt_metadata_with_nonce(&key, &nonce, &aad, &[0; MIN_METADATA_PLAINTEXT_LEN - 1],)
            .is_err()
    );
    assert!(
        decrypt_metadata(
            &key,
            &nonce,
            &aad,
            &ciphertext[..MIN_METADATA_PLAINTEXT_LEN + 15]
        )
        .is_err()
    );
}

#[test]
fn chunk_aead_authenticates_before_returning_plaintext() {
    let key = fixed_bytes(65);
    let context = ChunkContext {
        nonce_prefix: fixed_bytes(97),
        file_id: fixed_bytes(113),
        header_digest: fixed_bytes(129),
    };
    let plaintext = vec![0x42; CHUNK_SIZE];
    let ciphertext = encrypt_chunk(&key, &context, 7, &plaintext).expect("encrypt chunk");
    assert_eq!(ciphertext.len(), CHUNK_SIZE + 16);
    assert_eq!(
        decrypt_chunk(&key, &context, 7, &ciphertext)
            .expect("decrypt")
            .as_slice(),
        plaintext.as_slice()
    );
    assert!(encrypt_chunk(&key, &context, 7, &[]).is_err());

    let mut tampered = ciphertext.to_vec();
    tampered[CHUNK_SIZE] ^= 1;
    assert!(matches!(
        decrypt_chunk(&key, &context, 7, &tampered),
        Err(VaultError::PasswordOrIntegrityFailure)
    ));
    assert!(matches!(
        decrypt_chunk(&key, &context, 7, &ciphertext[..16]),
        Err(VaultError::MalformedContainer)
    ));
    assert!(matches!(
        decrypt_chunk(&key, &context, 8, &ciphertext),
        Err(VaultError::PasswordOrIntegrityFailure)
    ));
}

#[test]
fn fresh_wrap_and_metadata_operations_use_fresh_nonces() {
    let kek = fixed_bytes(121);
    let dek = fixed_bytes(153);
    let aad = [0x5a; 66];
    let first = wrap_dek(&kek, &dek, &aad).expect("wrap");
    let second = wrap_dek(&kek, &dek, &aad).expect("wrap");
    assert_ne!(first.nonce, second.nonce);
    assert_ne!(first.ciphertext, second.ciphertext);

    let key = fixed_bytes(1);
    let metadata_aad = [0xa5; 214];
    let (first_ciphertext, first_nonce) =
        encrypt_metadata(&key, &metadata_aad, b"metadata-payload").expect("metadata");
    let (second_ciphertext, second_nonce) =
        encrypt_metadata(&key, &metadata_aad, b"metadata-payload").expect("metadata");
    assert_ne!(first_nonce, second_nonce);
    assert_ne!(first_ciphertext, second_ciphertext);
}

#[test]
fn hmac_and_digest_verify_exact_bytes() {
    let key: [u8; 32] = fixed_bytes(129);
    let data = fixed_bytes::<200>(17);
    let tag = hmac_sha256(&key, &data).expect("HMAC");
    assert_eq!(tag.len(), 32);
    verify_hmac_sha256(&key, &data, &tag).expect("verify");
    let mut changed = data;
    changed[100] ^= 1;
    assert!(matches!(
        verify_hmac_sha256(&key, &changed, &tag),
        Err(VaultError::PasswordOrIntegrityFailure)
    ));
    assert_eq!(sha256(&data).len(), 32);
    assert_ne!(sha256(&data), sha256(&changed));
}

#[test]
fn subkeys_implement_distinct_purpose_types() {
    let keys: Subkeys = derive_subkeys(&fixed_bytes(5)).expect("subkeys");
    assert_eq!(keys.chunk().len(), 32);
}
