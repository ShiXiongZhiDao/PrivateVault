#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::io::Cursor;

use serde_json::Value;
use vault_format::{
    FOOTER_LEN, MAX_HEADER_LEN, MIN_HEADER_LEN, inspect_container, parse_footer, parse_header,
};
use vault_security::VaultError;

fn manifest() -> Value {
    serde_json::from_str(include_str!("../../vault-testkit/vectors/containers.json"))
        .expect("container manifest")
}

fn fixture(name: &str) -> &'static [u8] {
    match name {
        "empty" => include_bytes!("../../vault-testkit/vectors/empty.pvault"),
        "small" => include_bytes!("../../vault-testkit/vectors/small.pvault"),
        "small_b" => include_bytes!("../../vault-testkit/vectors/small_b.pvault"),
        "multi" => include_bytes!("../../vault-testkit/vectors/multi.pvault"),
        _ => panic!("unknown fixture"),
    }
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
fn golden_headers_and_footers_roundtrip_byte_exactly() {
    for name in ["empty", "small", "small_b", "multi"] {
        let bytes = fixture(name);
        let expected_header_len = case(&manifest(), name)["header_length"]
            .as_u64()
            .expect("header length") as usize;
        let header = parse_header(&bytes[..expected_header_len]).expect("header");
        assert_eq!(
            header.encode().expect("encode header"),
            bytes[..expected_header_len]
        );
        let footer = parse_footer(&bytes[bytes.len() - FOOTER_LEN..]).expect("footer");
        assert_eq!(
            footer.encode().expect("encode footer"),
            bytes[bytes.len() - FOOTER_LEN..]
        );
    }
}

#[test]
fn structure_inspection_matches_golden_manifest_without_password() {
    let manifest = manifest();
    for name in ["empty", "small", "small_b", "multi"] {
        let case = case(&manifest, name);
        let bytes = fixture(name);
        let report = inspect_container(&mut Cursor::new(bytes)).expect("inspect");
        assert_eq!(report.format_version, 1);
        assert_eq!(report.algorithm_suite_id, 1);
        assert_eq!(report.kdf_id, 1);
        assert_eq!(
            report.header_length as u64,
            case["header_length"].as_u64().unwrap()
        );
        assert_eq!(report.chunk_count, case["chunk_count"].as_u64().unwrap());
        assert_eq!(
            report.total_plaintext_length,
            case["plaintext_size"].as_u64().unwrap()
        );
        assert_eq!(report.container_length, bytes.len() as u64);
        assert_eq!(report.chunk_size, 4 * 1024 * 1024);
    }
}

#[test]
fn header_boundaries_and_malformed_fields_are_rejected() {
    let small = fixture("small");
    let header_len = case(&manifest(), "small")["header_length"]
        .as_u64()
        .unwrap() as usize;
    let base = parse_header(&small[..header_len]).unwrap();
    for metadata_len in [31usize, 1_054] {
        let mut header = base.clone();
        header.metadata_ciphertext = vec![0; metadata_len];
        header.length = (210 + metadata_len) as u32;
        let encoded = header.encode().unwrap();
        assert_eq!(
            encoded.len(),
            if metadata_len == 31 {
                MIN_HEADER_LEN
            } else {
                MAX_HEADER_LEN
            }
        );
        assert_eq!(parse_header(&encoded).unwrap(), header);
    }
    for bad_len in [MIN_HEADER_LEN - 1, MAX_HEADER_LEN + 1] {
        let mut bytes = small[..header_len].to_vec();
        bytes[6..10].copy_from_slice(&(bad_len as u32).to_be_bytes());
        assert!(matches!(
            parse_header(&bytes),
            Err(VaultError::MalformedContainer)
        ));
    }

    let mutations: [(&str, usize, &[u8]); 6] = [
        ("magic", 0, b"XXXX"),
        ("kdf", 12, &2u16.to_be_bytes()),
        ("metadata length", 170, &u32::MAX.to_be_bytes()),
        ("chunk size", 174, &1u32.to_be_bytes()),
        ("header length", 6, &((header_len + 1) as u32).to_be_bytes()),
        ("version", 4, &2u16.to_be_bytes()),
    ];
    for (name, offset, value) in mutations {
        let mut bytes = small[..header_len].to_vec();
        bytes[offset..offset + value.len()].copy_from_slice(value);
        let result = parse_header(&bytes);
        assert!(result.is_err(), "{name}");
        if name == "version" || name == "kdf" {
            assert!(
                matches!(result, Err(VaultError::UnsupportedFormat)),
                "{name}"
            );
        } else {
            assert!(
                matches!(result, Err(VaultError::MalformedContainer)),
                "{name}"
            );
        }
    }
    assert!(matches!(
        parse_header(&small[..header_len - 1]),
        Err(VaultError::MalformedContainer)
    ));
}

#[test]
fn structure_inspection_rejects_truncation_append_and_missing_chunk() {
    let small = fixture("small");
    let header_len = case(&manifest(), "small")["header_length"]
        .as_u64()
        .unwrap() as usize;
    assert!(matches!(
        inspect_container(&mut Cursor::new(&small[..header_len + FOOTER_LEN - 1])),
        Err(VaultError::MalformedContainer)
    ));
    assert!(matches!(
        inspect_container(&mut Cursor::new(&small[..small.len() - 1])),
        Err(VaultError::MalformedContainer)
    ));
    assert!(matches!(
        inspect_container(&mut Cursor::new([small, &[0]].concat())),
        Err(VaultError::MalformedContainer)
    ));

    let multi = fixture("multi");
    let header_len = case(&manifest(), "multi")["header_length"]
        .as_u64()
        .unwrap() as usize;
    let full_chunk_len = 4 * 1024 * 1024 + 16;
    let missing = [
        &multi[..header_len + full_chunk_len],
        &multi[header_len + 2 * full_chunk_len..],
    ]
    .concat();
    assert!(matches!(
        inspect_container(&mut Cursor::new(missing)),
        Err(VaultError::MalformedContainer)
    ));
}

#[test]
fn structure_inspection_rejects_unknown_versions_and_unsafe_kdf() {
    let small = fixture("small").to_vec();
    let mut version = small.clone();
    version[4..6].copy_from_slice(&2u16.to_be_bytes());
    assert!(matches!(
        inspect_container(&mut Cursor::new(version)),
        Err(VaultError::UnsupportedFormat)
    ));

    let mut suite = small.clone();
    suite[10..12].copy_from_slice(&2u16.to_be_bytes());
    assert!(matches!(
        inspect_container(&mut Cursor::new(suite)),
        Err(VaultError::UnsupportedFormat)
    ));

    let mut memory = small.clone();
    memory[14..18].copy_from_slice(&262_145u32.to_be_bytes());
    assert!(matches!(
        inspect_container(&mut Cursor::new(memory)),
        Err(VaultError::UnsupportedKdfParameters)
    ));
}

#[test]
fn footer_rejects_inconsistent_count_and_unknown_reserved_bits() {
    let small = fixture("small");
    let mut footer = small[small.len() - FOOTER_LEN..].to_vec();
    footer[10..12].copy_from_slice(&1u16.to_be_bytes());
    assert!(matches!(
        parse_footer(&footer),
        Err(VaultError::MalformedContainer)
    ));
    footer[10..12].copy_from_slice(&0u16.to_be_bytes());
    footer[8..10].copy_from_slice(&2u16.to_be_bytes());
    assert!(matches!(
        parse_footer(&footer),
        Err(VaultError::UnsupportedFormat)
    ));
    footer[8..10].copy_from_slice(&1u16.to_be_bytes());
    footer[12..20].copy_from_slice(&2u64.to_be_bytes());
    assert!(matches!(
        parse_footer(&footer),
        Err(VaultError::MalformedContainer)
    ));
}
