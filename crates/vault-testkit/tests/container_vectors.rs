#![allow(clippy::expect_used, clippy::unwrap_used)]

use secrecy::zeroize::Zeroizing;
use secrecy::{ExposeSecret, SecretString};
use serde_json::Value;
use vault_crypto::{
    ALGORITHM_SUITE_ID, CHUNK_SIZE, ChunkContext, FORMAT_VERSION, KdfParams,
    MAX_METADATA_PLAINTEXT_LEN, MIN_METADATA_PLAINTEXT_LEN, decrypt_chunk, decrypt_metadata,
    derive_kek, derive_subkeys, hmac_sha256, metadata_aad, normalize_password, sha256, unwrap_dek,
    verify_hmac_sha256, wrap_aad,
};
use vault_security::{Result, VaultError};

const FOOTER_LEN: usize = 92;
const MAX_PLAINTEXT_LEN: u64 = 16 * 1024 * 1024 * 1024 * 1024;

#[derive(Debug)]
struct Header {
    length: usize,
    params: KdfParams,
    salt: [u8; 16],
    file_id: [u8; 16],
    nonce_prefix: [u8; 16],
    wrap_nonce: [u8; 24],
    wrapped_dek: Zeroizing<[u8; 48]>,
    metadata_nonce: [u8; 24],
}

#[derive(Debug)]
struct Footer {
    chunk_count: u64,
    plaintext_len: u64,
    header_digest: [u8; 32],
    mac: [u8; 32],
}

#[derive(Debug)]
struct Verified {
    filename: String,
    plaintext: Vec<u8>,
}

fn malformed() -> VaultError {
    VaultError::MalformedContainer
}

fn take<const N: usize>(bytes: &[u8], offset: usize) -> Result<[u8; N]> {
    let end = offset.checked_add(N).ok_or(malformed())?;
    let slice = bytes.get(offset..end).ok_or(malformed())?;
    slice.try_into().map_err(|_| malformed())
}

fn u16_at(bytes: &[u8], offset: usize) -> Result<u16> {
    Ok(u16::from_be_bytes(take(bytes, offset)?))
}

fn u32_at(bytes: &[u8], offset: usize) -> Result<u32> {
    Ok(u32::from_be_bytes(take(bytes, offset)?))
}

fn u64_at(bytes: &[u8], offset: usize) -> Result<u64> {
    Ok(u64::from_be_bytes(take(bytes, offset)?))
}

fn parse_header(bytes: &[u8]) -> Result<Header> {
    if bytes.len() < 241 + FOOTER_LEN || &bytes[..4] != b"PVLT" {
        return Err(malformed());
    }
    if u16_at(bytes, 4)? != FORMAT_VERSION
        || u16_at(bytes, 10)? != ALGORITHM_SUITE_ID
        || u16_at(bytes, 12)? != 1
    {
        return Err(VaultError::UnsupportedFormat);
    }
    let length = u32_at(bytes, 6)? as usize;
    if !(241..=1264).contains(&length) {
        return Err(malformed());
    }
    let params = KdfParams {
        memory_kib: u32_at(bytes, 14)?,
        iterations: u32_at(bytes, 18)?,
        parallelism: u32_at(bytes, 22)?,
    };
    params.validate()?;
    if u32_at(bytes, 174)? as usize != CHUNK_SIZE {
        return Err(malformed());
    }
    let metadata_len = u32_at(bytes, 170)? as usize;
    if length != 210 + metadata_len
        || !(MIN_METADATA_PLAINTEXT_LEN + 16..=MAX_METADATA_PLAINTEXT_LEN + 16)
            .contains(&metadata_len)
    {
        return Err(malformed());
    }
    Ok(Header {
        length,
        params,
        salt: take(bytes, 26)?,
        file_id: take(bytes, 42)?,
        nonce_prefix: take(bytes, 58)?,
        wrap_nonce: take(bytes, 74)?,
        wrapped_dek: Zeroizing::new(take(bytes, 98)?),
        metadata_nonce: take(bytes, 146)?,
    })
}

fn parse_footer(bytes: &[u8]) -> Result<Footer> {
    let start = bytes.len().checked_sub(FOOTER_LEN).ok_or(malformed())?;
    let footer = bytes.get(start..).ok_or(malformed())?;
    if &footer[..8] != b"PVLTFTR1" || u16_at(footer, 8)? != 1 || u16_at(footer, 10)? != 0 {
        return Err(malformed());
    }
    Ok(Footer {
        chunk_count: u64_at(footer, 12)?,
        plaintext_len: u64_at(footer, 20)?,
        header_digest: take(footer, 28)?,
        mac: take(footer, 60)?,
    })
}

fn validate_structure(bytes: &[u8], header: &Header, footer: &Footer) -> Result<()> {
    if footer.plaintext_len > MAX_PLAINTEXT_LEN {
        return Err(VaultError::ResourceExhausted);
    }
    let expected_chunks = footer.plaintext_len.div_ceil(CHUNK_SIZE as u64);
    if footer.chunk_count != expected_chunks {
        return Err(malformed());
    }
    let tags = footer.chunk_count.checked_mul(16).ok_or(malformed())?;
    let expected_len = (header.length as u64)
        .checked_add(footer.plaintext_len)
        .and_then(|value| value.checked_add(tags))
        .and_then(|value| value.checked_add(FOOTER_LEN as u64))
        .ok_or(malformed())?;
    if expected_len != bytes.len() as u64 {
        return Err(malformed());
    }
    Ok(())
}

fn parse_metadata(plaintext: &[u8]) -> Result<(String, u64)> {
    if !(MIN_METADATA_PLAINTEXT_LEN..=MAX_METADATA_PLAINTEXT_LEN).contains(&plaintext.len()) {
        return Err(malformed());
    }
    if u16_at(plaintext, 0)? != 1 || u16_at(plaintext, 2)? != 0 {
        return Err(VaultError::UnsupportedFormat);
    }
    let name_len = u16_at(plaintext, 4)? as usize;
    if name_len == 0 || plaintext.len() != 14 + name_len {
        return Err(malformed());
    }
    let size = u64_at(plaintext, 6)?;
    let name = std::str::from_utf8(plaintext.get(14..).ok_or(malformed())?)
        .map_err(|_| malformed())?
        .to_owned();
    Ok((name, size))
}

fn verify_container(bytes: &[u8], password: &str) -> Result<Verified> {
    let header = parse_header(bytes)?;
    let footer = parse_footer(bytes)?;
    validate_structure(bytes, &header, &footer)?;

    let kek = derive_kek(SecretString::from(password), header.params, &header.salt)?;
    let wrap = wrap_aad(
        FORMAT_VERSION,
        ALGORITHM_SUITE_ID,
        1,
        header.params,
        &header.salt,
        &header.file_id,
    );
    let wrapped = vault_crypto::WrappedDek {
        nonce: header.wrap_nonce,
        ciphertext: Zeroizing::new(*header.wrapped_dek),
    };
    let dek = unwrap_dek(kek.expose_secret(), &wrapped, &wrap)?;
    let subkeys = derive_subkeys(dek.expose_secret())?;

    verify_hmac_sha256(
        subkeys.header(),
        &bytes[..header.length - 32],
        &take::<32>(bytes, header.length - 32)?,
    )?;
    let metadata_aad = metadata_aad(
        FORMAT_VERSION,
        ALGORITHM_SUITE_ID,
        &header.file_id,
        &bytes[..178],
    )?;
    let metadata = decrypt_metadata(
        subkeys.metadata(),
        &header.metadata_nonce,
        &metadata_aad,
        bytes.get(178..header.length - 32).ok_or(malformed())?,
    )?;
    let (filename, metadata_size) = parse_metadata(&metadata)?;

    let footer_start = bytes.len() - FOOTER_LEN;
    verify_hmac_sha256(
        subkeys.footer(),
        &bytes[footer_start..footer_start + 60],
        &footer.mac,
    )?;
    if sha256(&bytes[..header.length]) != footer.header_digest {
        return Err(VaultError::PasswordOrIntegrityFailure);
    }
    if metadata_size != footer.plaintext_len {
        return Err(malformed());
    }
    validate_structure(bytes, &header, &footer)?;

    let context = ChunkContext {
        nonce_prefix: header.nonce_prefix,
        file_id: header.file_id,
        header_digest: footer.header_digest,
    };
    let mut plaintext = Vec::new();
    plaintext
        .try_reserve_exact(usize::try_from(footer.plaintext_len).map_err(|_| malformed())?)
        .map_err(|_| VaultError::ResourceExhausted)?;
    let mut offset = header.length;
    let mut processed = 0u64;
    for index in 0..footer.chunk_count {
        let remaining = footer.plaintext_len - processed;
        let plaintext_len = if index + 1 == footer.chunk_count {
            usize::try_from(remaining).map_err(|_| malformed())?
        } else {
            CHUNK_SIZE
        };
        let ciphertext_len = plaintext_len.checked_add(16).ok_or(malformed())?;
        let ciphertext = bytes
            .get(offset..offset + ciphertext_len)
            .ok_or(malformed())?;
        let chunk = decrypt_chunk(subkeys.chunk(), &context, index, ciphertext)?;
        plaintext.extend_from_slice(&chunk);
        processed = processed
            .checked_add(plaintext_len as u64)
            .ok_or(malformed())?;
        offset = offset.checked_add(ciphertext_len).ok_or(malformed())?;
    }
    if offset != footer_start || plaintext.len() as u64 != footer.plaintext_len {
        return Err(malformed());
    }
    Ok(Verified {
        filename,
        plaintext,
    })
}

fn manifest() -> Value {
    serde_json::from_str(include_str!("../vectors/containers.json")).expect("container manifest")
}

fn fixture(name: &str) -> &'static [u8] {
    match name {
        "empty" => include_bytes!("../vectors/empty.pvault"),
        "small" => include_bytes!("../vectors/small.pvault"),
        "small_b" => include_bytes!("../vectors/small_b.pvault"),
        "multi" => include_bytes!("../vectors/multi.pvault"),
        _ => panic!("unknown fixture"),
    }
}

fn hex(value: &Value, key: &str) -> Vec<u8> {
    hex::decode(value[key].as_str().expect("hex")).expect("valid hex")
}

fn case<'a>(manifest: &'a Value, name: &str) -> &'a Value {
    manifest["cases"]
        .as_array()
        .expect("cases")
        .iter()
        .find(|case| case["name"] == name)
        .expect("case")
}

#[test]
fn golden_containers_match_independent_hashes_and_fully_authenticate() {
    let manifest = manifest();
    for name in ["empty", "small", "small_b", "multi"] {
        let case = case(&manifest, name);
        let bytes = fixture(name);
        assert_eq!(sha256(bytes).as_slice(), hex(case, "container_sha256"));
        let verified = verify_container(bytes, case["password"].as_str().expect("password"))
            .unwrap_or_else(|error| panic!("{name}: {error}"));
        assert_eq!(
            verified.filename,
            case["filename"].as_str().expect("filename")
        );
        assert_eq!(
            verified.plaintext.len() as u64,
            case["plaintext_size"].as_u64().expect("size")
        );
        assert_eq!(
            sha256(&verified.plaintext).as_slice(),
            hex(case, "plaintext_sha256")
        );
    }
}

#[test]
fn wrong_password_never_returns_plaintext() {
    let manifest = manifest();
    let small = case(&manifest, "small");
    assert!(matches!(
        verify_container(fixture("small"), "wrong password"),
        Err(VaultError::PasswordOrIntegrityFailure)
    ));
    assert!(
        verify_container(
            fixture("small"),
            small["password"].as_str().expect("password")
        )
        .is_ok()
    );
}

fn mutate(name: &str, manifest: &Value) -> Vec<u8> {
    let negative = manifest["negative_cases"]
        .as_array()
        .expect("negative cases")
        .iter()
        .find(|case| case["name"] == name)
        .expect("negative case");
    let source = negative["source"].as_str().expect("source");
    let original = fixture(source);
    let header_len = case(manifest, source)["header_length"]
        .as_u64()
        .expect("header len") as usize;
    let full_chunk_len = CHUNK_SIZE + 16;
    match name {
        "header_magic_bit" | "wrapped_dek_bit" | "metadata_bit" | "chunk_bit"
        | "footer_mac_bit" => {
            let offset = match name {
                "header_magic_bit" => 0,
                "wrapped_dek_bit" => 98,
                "metadata_bit" => 178,
                "chunk_bit" => header_len,
                _ => original.len() - 1,
            };
            let mut changed = original.to_vec();
            changed[offset] ^= 1;
            changed
        }
        "truncated_footer" => original[..original.len() - 1].to_vec(),
        "appended_byte" => [original, &[0]].concat(),
        "reordered_chunks" => {
            let first_end = header_len + full_chunk_len;
            let second_end = first_end + full_chunk_len;
            [
                &original[..header_len],
                &original[first_end..second_end],
                &original[header_len..first_end],
                &original[second_end..],
            ]
            .concat()
        }
        "duplicated_chunk" => {
            let first_end = header_len + full_chunk_len;
            let second_end = first_end + full_chunk_len;
            [
                &original[..first_end],
                &original[header_len..first_end],
                &original[second_end..],
            ]
            .concat()
        }
        "missing_chunk" => {
            let first_end = header_len + full_chunk_len;
            let second_end = first_end + full_chunk_len;
            [&original[..first_end], &original[second_end..]].concat()
        }
        "cross_file_chunk" => {
            let donor = fixture("small_b");
            let chunk_len = case(manifest, "small")["chunk_ciphertext_lengths"][0]
                .as_u64()
                .expect("chunk len") as usize;
            [
                &original[..header_len],
                &donor[header_len..header_len + chunk_len],
                &original[original.len() - FOOTER_LEN..],
            ]
            .concat()
        }
        _ => panic!("unknown mutation"),
    }
}

#[test]
fn negative_vectors_match_independent_hashes_and_fail_authentication() {
    let manifest = manifest();
    let cases = manifest["negative_cases"]
        .as_array()
        .expect("negative cases");
    for negative in cases {
        let name = negative["name"].as_str().expect("name");
        let mutated = mutate(name, &manifest);
        assert_eq!(
            sha256(&mutated).as_slice(),
            hex(negative, "sha256"),
            "{name}"
        );
        let password = case(&manifest, negative["source"].as_str().expect("source"))["password"]
            .as_str()
            .expect("password");
        let result = verify_container(&mutated, password);
        assert!(result.is_err(), "{name} unexpectedly verified");
        match negative["expected_error"].as_str().expect("expected") {
            "malformed_container" => assert!(
                matches!(result, Err(VaultError::MalformedContainer)),
                "{name}"
            ),
            "authentication_failure" => assert!(
                matches!(result, Err(VaultError::PasswordOrIntegrityFailure)),
                "{name}: {result:?}"
            ),
            "authentication_or_structure_failure" => {}
            _ => panic!("unknown expected error"),
        }
    }
}

#[test]
fn unicode_18_official_nfc_cases_match_rust_normalization() {
    let vector: Value = serde_json::from_str(include_str!("../vectors/unicode18-nfc.json"))
        .expect("Unicode vector JSON");
    assert_eq!(vector["source"]["unicode_version"], "18.0.0");
    let cases = vector["cases"].as_array().expect("cases");
    assert_eq!(
        cases.len() as u64,
        vector["case_count"].as_u64().expect("count")
    );
    for (index, case) in cases.iter().enumerate() {
        let decode = |key| {
            let bytes = hex::decode(case[key].as_str().expect("hex")).expect("valid hex");
            String::from_utf8(bytes).expect("valid UTF-8")
        };
        let source = decode("source_hex");
        let nfd = decode("nfd_hex");
        let expected = decode("nfc_hex").into_bytes();
        assert_eq!(
            normalize_password(&source)
                .expect("source normalization")
                .as_slice(),
            expected,
            "case {index}"
        );
        assert_eq!(
            normalize_password(&nfd)
                .expect("NFD normalization")
                .as_slice(),
            expected,
            "NFD case {index}"
        );
    }
}

#[test]
fn metadata_vector_uses_normative_filename_length_field() {
    let vector: Value =
        serde_json::from_str(include_str!("../vectors/pvlt-v1.json")).expect("primitive vector");
    let plaintext = hex(&vector["metadata"], "plaintext_hex");
    let name_len = u16_at(&plaintext, 4).expect("name length") as usize;
    assert_eq!(name_len, "秘密🔐.txt".len());
    assert_eq!(plaintext.len(), 14 + name_len);
    assert_eq!(
        parse_metadata(&plaintext).expect("metadata").0,
        "秘密🔐.txt"
    );
}

#[test]
fn hmac_helper_rejects_non_32_byte_keys() {
    assert!(matches!(
        hmac_sha256(&[0; 31], b"data"),
        Err(VaultError::InvalidInput("HMAC key must be 32 bytes"))
    ));
}
