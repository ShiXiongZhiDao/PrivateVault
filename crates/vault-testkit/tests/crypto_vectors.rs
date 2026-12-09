#![allow(clippy::expect_used, clippy::unwrap_used)]

use secrecy::ExposeSecret;
use serde_json::Value;
use vault_crypto::{
    ALGORITHM_SUITE_ID, ChunkContext, FORMAT_VERSION, KdfParams, chunk_aad, chunk_nonce,
    decrypt_chunk, decrypt_metadata, derive_kek, derive_subkeys, encrypt_chunk,
    encrypt_metadata_with_nonce, hmac_sha256, metadata_aad, normalize_password, sha256, unwrap_dek,
    verify_hmac_sha256, wrap_aad, wrap_dek_with_nonce,
};

fn vector() -> Value {
    serde_json::from_str(include_str!("../vectors/pvlt-v1.json")).expect("valid vector JSON")
}

fn hex(value: &Value, key: &str) -> Vec<u8> {
    hex::decode(value[key].as_str().expect("hex string")).expect("valid hex")
}

fn fixed<const N: usize>(value: &Value, key: &str) -> [u8; N] {
    hex(value, key).try_into().expect("fixed vector length")
}

#[test]
fn argon2id_and_unicode_match_independent_vector() {
    let vector = vector();
    let kdf = &vector["kdf"];
    let params = KdfParams {
        memory_kib: kdf["memory_kib"].as_u64().expect("u32") as u32,
        iterations: kdf["iterations"].as_u64().expect("u32") as u32,
        parallelism: kdf["parallelism"].as_u64().expect("u32") as u32,
    };
    let salt = fixed(&vector["kdf"], "salt_hex");
    let expected: [u8; 32] = fixed(&vector["kdf"], "kek_hex");
    let nfc = vector["password_nfc"].as_str().expect("password");
    let nfd = vector["password_nfd"].as_str().expect("password");

    let first = derive_kek(nfc.into(), params, &salt).expect("KDF");
    let equivalent = derive_kek(nfd.into(), params, &salt).expect("KDF");
    assert_eq!(first.expose_secret().as_slice(), expected);
    assert_eq!(equivalent.expose_secret().as_slice(), expected);
    assert_eq!(
        normalize_password(nfc).expect("normalize").as_slice(),
        hex(&vector, "normalized_password_utf8_hex")
    );
}

#[test]
fn hkdf_labels_match_independent_vector() {
    let vector = vector();
    let dek = fixed(&vector, "dek_hex");
    let subkeys = derive_subkeys(&dek).expect("subkeys");
    let expected = &vector["subkeys_hex"];
    assert_eq!(subkeys.chunk(), &fixed(expected, "chunk"));
    assert_eq!(subkeys.metadata(), &fixed(expected, "metadata"));
    assert_eq!(subkeys.header(), &fixed(expected, "header"));
    assert_eq!(subkeys.footer(), &fixed(expected, "footer"));
}

#[test]
fn aad_and_nonce_match_independent_vector() {
    let vector = vector();
    let params = KdfParams::DEFAULT;
    let salt = fixed(&vector["kdf"], "salt_hex");
    let file_id = fixed(&vector, "file_id_hex");
    let wrap = wrap_aad(
        FORMAT_VERSION,
        ALGORITHM_SUITE_ID,
        1,
        params,
        &salt,
        &file_id,
    );
    assert_eq!(wrap.as_slice(), hex(&vector["wrap"], "aad_hex"));

    let header_core = hex(&vector, "header_core_hex");
    let metadata = metadata_aad(FORMAT_VERSION, ALGORITHM_SUITE_ID, &file_id, &header_core)
        .expect("metadata AAD");
    assert_eq!(metadata.as_slice(), hex(&vector["metadata"], "aad_hex"));

    let chunk = &vector["chunk"];
    let plaintext_len = hex(chunk, "plaintext_hex").len();
    let chunk_aad = chunk_aad(
        FORMAT_VERSION,
        ALGORITHM_SUITE_ID,
        &file_id,
        &fixed(&vector, "chunk_header_digest_hex"),
        chunk["index"].as_u64().expect("index"),
        plaintext_len,
        plaintext_len + 16,
    )
    .expect("chunk AAD");
    assert_eq!(chunk_aad.as_slice(), hex(chunk, "aad_hex"));

    let nonce = chunk_nonce(
        &fixed(&vector, "nonce_prefix_hex"),
        chunk["index"].as_u64().expect("index"),
    );
    assert_eq!(nonce.as_slice(), hex(chunk, "nonce_hex"));
}

#[test]
fn dek_wrap_matches_independent_vector() {
    let vector = vector();
    let kek = fixed(&vector["kdf"], "kek_hex");
    let dek = fixed(&vector, "dek_hex");
    let nonce = fixed(&vector["wrap"], "nonce_hex");
    let aad: [u8; 66] = hex(&vector["wrap"], "aad_hex")
        .try_into()
        .expect("wrap AAD length");
    let wrapped = wrap_dek_with_nonce(&kek, &dek, &nonce, &aad).expect("wrap");
    assert_eq!(
        wrapped.ciphertext.as_slice(),
        hex(&vector["wrap"], "wrapped_dek_hex")
    );
    let unwrapped = unwrap_dek(&kek, &wrapped, &aad).expect("unwrap");
    assert_eq!(unwrapped.expose_secret().as_slice(), dek);
}

#[test]
fn metadata_aead_matches_independent_vector() {
    let vector = vector();
    let subkeys = derive_subkeys(&fixed(&vector, "dek_hex")).expect("subkeys");
    let metadata = &vector["metadata"];
    let nonce = fixed(metadata, "nonce_hex");
    let aad: [u8; 214] = hex(metadata, "aad_hex")
        .try_into()
        .expect("metadata AAD length");
    let plaintext = hex(metadata, "plaintext_hex");
    let expected = hex(metadata, "ciphertext_hex");
    let ciphertext =
        encrypt_metadata_with_nonce(subkeys.metadata(), &nonce, &aad, &plaintext).expect("encrypt");
    assert_eq!(ciphertext.as_slice(), expected);
    assert_eq!(
        decrypt_metadata(subkeys.metadata(), &nonce, &aad, &expected)
            .expect("decrypt")
            .as_slice(),
        plaintext
    );
}

#[test]
fn chunk_aead_matches_independent_vector() {
    let vector = vector();
    let subkeys = derive_subkeys(&fixed(&vector, "dek_hex")).expect("subkeys");
    let chunk = &vector["chunk"];
    let context = ChunkContext {
        nonce_prefix: fixed(&vector, "nonce_prefix_hex"),
        file_id: fixed(&vector, "file_id_hex"),
        header_digest: fixed(&vector, "chunk_header_digest_hex"),
    };
    let index = chunk["index"].as_u64().expect("index");
    let plaintext = hex(chunk, "plaintext_hex");
    let expected = hex(chunk, "ciphertext_hex");
    let ciphertext = encrypt_chunk(subkeys.chunk(), &context, index, &plaintext).expect("encrypt");
    assert_eq!(ciphertext.as_slice(), expected);
    assert_eq!(
        decrypt_chunk(subkeys.chunk(), &context, index, &expected)
            .expect("decrypt")
            .as_slice(),
        plaintext
    );
}

#[test]
fn header_footer_mac_and_digest_match_independent_vector() {
    let vector = vector();
    let subkeys = derive_subkeys(&fixed(&vector, "dek_hex")).expect("subkeys");
    let header_input = hex(&vector, "header_mac_input_hex");
    let header_mac = hmac_sha256(subkeys.header(), &header_input).expect("header HMAC");
    assert_eq!(header_mac.as_slice(), hex(&vector, "header_mac_hex"));
    verify_hmac_sha256(
        subkeys.header(),
        &header_input,
        &fixed(&vector, "header_mac_hex"),
    )
    .expect("verify header HMAC");

    let full_header = [header_input, header_mac.to_vec()].concat();
    assert_eq!(
        sha256(&full_header).as_slice(),
        hex(&vector, "full_header_digest_hex")
    );

    let footer_input = hex(&vector, "footer_mac_input_hex");
    let footer_mac = hmac_sha256(subkeys.footer(), &footer_input).expect("footer HMAC");
    assert_eq!(footer_mac.as_slice(), hex(&vector, "footer_mac_hex"));
    verify_hmac_sha256(
        subkeys.footer(),
        &footer_input,
        &fixed(&vector, "footer_mac_hex"),
    )
    .expect("verify footer HMAC");
}
