#![allow(clippy::unwrap_used)]

use serde_json::Value;
use vault_crypto::sha256;
use vault_manager_format::{
    ObjectFooter, ObjectHeader, ThumbnailHeader, derive_chunk_key, encrypt_chunk_with_key,
};

fn hex_decode(value: &str) -> Vec<u8> {
    value
        .as_bytes()
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| {
            let text = std::str::from_utf8(pair).unwrap();
            u8::from_str_radix(text, 16).unwrap()
        })
        .collect()
}

fn hex_encode(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn array<const N: usize>(value: &Value) -> [u8; N] {
    let bytes = hex_decode(value.as_str().unwrap());
    bytes.try_into().unwrap()
}

fn plaintext_for(vector: &Value) -> Vec<u8> {
    let inputs = &vector["inputs"];
    if let Some(value) = inputs["plaintext_hex"].as_str() {
        return hex_decode(value);
    }
    let length = inputs["plaintext_len"].as_u64().unwrap() as usize;
    let bytes: Vec<u8> = (0..length).map(|index| (index % 251) as u8).collect();
    assert_eq!(
        hex_encode(&sha256(&bytes)),
        inputs["plaintext_sha256"].as_str().unwrap()
    );
    bytes
}

#[test]
fn independent_pvo1_vectors_match() {
    let json: Value = serde_json::from_slice(include_bytes!("../vectors/manager-v1.json")).unwrap();
    assert_eq!(json["schema_version"], 1);
    for vector in json["vectors"].as_array().unwrap() {
        if vector["format"] != "PVO1" {
            continue;
        }
        let inputs = &vector["inputs"];
        let expected = &vector["expected"];
        let vmk = array::<32>(&inputs["vmk_hex"]);
        let vault_id = array::<16>(&inputs["vault_id_hex"]);
        let object_id = array::<16>(&inputs["object_id_hex"]);
        let dek = array::<32>(&inputs["dek_hex"]);
        let nonce_prefix = array::<16>(&inputs["nonce_prefix_hex"]);
        let wrap_nonce = array::<24>(&inputs["wrap_nonce_hex"]);
        let block_size = inputs["block_size"].as_u64().unwrap() as u32;
        let plaintext = plaintext_for(vector);
        let header = ObjectHeader::create(
            &vmk,
            vault_id,
            object_id,
            block_size,
            plaintext.len() as u64,
            &dek,
            nonce_prefix,
            wrap_nonce,
        )
        .unwrap();
        let header_bytes = header.encode().unwrap();
        assert_eq!(
            hex_encode(&header_bytes),
            expected["header_hex"].as_str().unwrap(),
            "{}",
            vector["id"]
        );
        assert_eq!(
            hex_encode(&header.digest().unwrap()),
            expected["header_digest_hex"].as_str().unwrap(),
            "{}",
            vector["id"]
        );

        let chunk_key = derive_chunk_key(&dek).unwrap();
        let mut file = header_bytes;
        for (index, chunk) in expected["chunk_hex"]
            .as_array()
            .into_iter()
            .flatten()
            .enumerate()
        {
            let start = index * block_size as usize;
            let end = ((index + 1) * block_size as usize).min(plaintext.len());
            let ciphertext = encrypt_chunk_with_key(
                &chunk_key,
                &header,
                &header.digest().unwrap(),
                index as u64,
                &plaintext[start..end],
            )
            .unwrap();
            assert_eq!(
                hex_encode(&ciphertext),
                chunk.as_str().unwrap(),
                "{}",
                vector["id"]
            );
            file.extend_from_slice(&ciphertext);
        }
        if let Some(chunks) = expected["chunk_sha256"].as_array() {
            for (index, expected_hash) in chunks.iter().enumerate() {
                let start = index * block_size as usize;
                let end = ((index + 1) * block_size as usize).min(plaintext.len());
                let ciphertext = encrypt_chunk_with_key(
                    &chunk_key,
                    &header,
                    &header.digest().unwrap(),
                    index as u64,
                    &plaintext[start..end],
                )
                .unwrap();
                assert_eq!(
                    hex_encode(&sha256(&ciphertext)),
                    expected_hash.as_str().unwrap(),
                    "{}",
                    vector["id"]
                );
                file.extend_from_slice(&ciphertext);
            }
        }
        let footer = ObjectFooter::create(
            &dek,
            header.digest().unwrap(),
            header.block_count,
            header.plaintext_len,
        )
        .unwrap();
        let footer_bytes = footer.encode().unwrap();
        assert_eq!(
            hex_encode(&footer_bytes),
            expected["footer_hex"].as_str().unwrap(),
            "{}",
            vector["id"]
        );
        file.extend_from_slice(&footer_bytes);
        assert_eq!(
            hex_encode(&sha256(&file)),
            expected["file_sha256"].as_str().unwrap(),
            "{}",
            vector["id"]
        );
        if let Some(file_hex) = expected["file_hex"].as_str() {
            assert_eq!(hex_encode(&file), file_hex, "{}", vector["id"]);
        }
    }
}

#[test]
fn independent_pvt1_vector_matches() {
    let json: Value = serde_json::from_slice(include_bytes!("../vectors/manager-v1.json")).unwrap();
    let vector = json["vectors"]
        .as_array()
        .unwrap()
        .iter()
        .find(|vector| vector["format"] == "PVT1")
        .unwrap();
    let inputs = &vector["inputs"];
    let expected = &vector["expected"];
    let vmk = array::<32>(&inputs["vmk_hex"]);
    let vault_id = array::<16>(&inputs["vault_id_hex"]);
    let asset_id = array::<16>(&inputs["asset_id_hex"]);
    let thumb_id = array::<16>(&inputs["thumb_id_hex"]);
    let nonce = array::<24>(&inputs["nonce_hex"]);
    let plaintext = hex_decode(inputs["plaintext_hex"].as_str().unwrap());
    let (header, ciphertext) = ThumbnailHeader::create(
        &vmk,
        vault_id,
        asset_id,
        thumb_id,
        inputs["mime"].as_u64().unwrap() as u8,
        inputs["width"].as_u64().unwrap() as u16,
        inputs["height"].as_u64().unwrap() as u16,
        &plaintext,
        nonce,
    )
    .unwrap();
    assert_eq!(
        hex_encode(&header.encode().unwrap()),
        expected["header_hex"].as_str().unwrap()
    );
    assert_eq!(
        hex_encode(&ciphertext),
        expected["ciphertext_hex"].as_str().unwrap()
    );
    let file = [header.encode().unwrap(), ciphertext].concat();
    assert_eq!(hex_encode(&file), expected["file_hex"].as_str().unwrap());
    assert_eq!(
        hex_encode(&sha256(&file)),
        expected["file_sha256"].as_str().unwrap()
    );
}
