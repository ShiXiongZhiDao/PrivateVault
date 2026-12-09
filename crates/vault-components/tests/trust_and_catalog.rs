#![allow(clippy::expect_used, clippy::unwrap_used)]

mod common;

use common::{APP_VERSION, TestKey, manifest, raw_manifest};
use semver::Version;
use vault_components::{
    COMPONENT_ID, CatalogComponent, CatalogVersion, ComponentCatalog, Error, MpvApi, PackageInfo,
    TrustStore, verify_catalog, verify_document, verify_manifest,
};

fn trust(keys: &[&TestKey]) -> TrustStore {
    TrustStore::new(keys.iter().map(|key| key.trusted()).collect())
}

fn catalog_bytes(sequence: u64) -> Vec<u8> {
    let catalog = ComponentCatalog {
        schema: 1,
        sequence,
        generated_at: "2026-11-28".into(),
        min_supported_version: "1.0.0".parse().unwrap(),
        revoked_versions: Vec::new(),
        revoked_keys: Vec::new(),
        components: vec![CatalogComponent {
            id: COMPONENT_ID.into(),
            versions: vec![CatalogVersion {
                version: "1.0.0".parse().unwrap(),
                app_range: ">=2.0.0, <3.0.0".parse().unwrap(),
                mpv_api: MpvApi {
                    major: 2,
                    min_minor: 3,
                },
                platform: "windows-x64".into(),
                package: PackageInfo {
                    url: "https://example.com/component.pvcomponent".into(),
                    mirrors: vec!["https://mirror.example.com/component.pvcomponent".into()],
                    size: 123,
                    sha256: "ab".repeat(32),
                },
                released_at: "2026-11-28".into(),
                notes_url: None,
            }],
        }],
    };
    serde_json::to_vec_pretty(&catalog).unwrap()
}

#[test]
fn verifies_original_manifest_bytes_and_rejects_tampering() {
    let key = TestKey::generate();
    let (raw, signature) = raw_manifest(&key, &manifest("1.0.0"));
    let verified = verify_manifest(&raw, &signature, &trust(&[&key]), &[]).unwrap();
    assert_eq!(verified.1.key_id, key.id);

    let mut tampered = raw.clone();
    tampered.push(b' ');
    assert!(matches!(
        verify_manifest(&tampered, &signature, &trust(&[&key]), &[]),
        Err(Error::InvalidSignature)
    ));

    let mut invalid_signature = signature;
    let signature_line = invalid_signature
        .iter()
        .position(|byte| *byte == b'\n')
        .unwrap()
        + 1;
    invalid_signature[signature_line + 20] ^= 1;
    assert!(matches!(
        verify_document(&raw, &invalid_signature, &trust(&[&key]), &[]),
        Err(Error::InvalidSignature)
    ));
}

#[test]
fn rejects_untrusted_and_revoked_signing_keys() {
    let official = TestKey::generate();
    let attacker = TestKey::generate();
    let (raw, signature) = raw_manifest(&attacker, &manifest("1.0.0"));
    assert!(matches!(
        verify_document(&raw, &signature, &trust(&[&official]), &[]),
        Err(Error::UntrustedKey(id)) if id == attacker.id
    ));
    assert!(matches!(
        verify_document(&raw, &signature, &trust(&[&attacker]), std::slice::from_ref(&attacker.id)),
        Err(Error::RevokedKey(id)) if id == attacker.id
    ));
}

#[test]
fn catalog_rejects_sequence_rollback_and_self_revoked_key() {
    let key = TestKey::generate();
    let raw = catalog_bytes(1001);
    let signature = key.sign(&raw);
    let (catalog, _) = verify_catalog(&raw, &signature, &trust(&[&key]), 1000).unwrap();
    assert_eq!(catalog.sequence, 1001);
    assert!(matches!(
        verify_catalog(&raw, &signature, &trust(&[&key]), 1001),
        Err(Error::SequenceRollback {
            actual: 1001,
            accepted: 1001
        })
    ));

    let mut value: serde_json::Value = serde_json::from_slice(&raw).unwrap();
    value["revoked_keys"] = serde_json::json!([key.id]);
    let revoked_raw = serde_json::to_vec_pretty(&value).unwrap();
    let revoked_signature = key.sign(&revoked_raw);
    assert!(matches!(
        verify_catalog(&revoked_raw, &revoked_signature, &trust(&[&key]), 0),
        Err(Error::RevokedKey(id)) if id == key.id
    ));
}

#[test]
fn catalog_filters_revoked_and_incompatible_versions() {
    let key = TestKey::generate();
    let app = Version::parse(APP_VERSION).unwrap();
    let raw = catalog_bytes(2);
    let mut value: serde_json::Value = serde_json::from_slice(&raw).unwrap();
    value["revoked_versions"] = serde_json::json!(["1.0.0"]);
    let raw = serde_json::to_vec_pretty(&value).unwrap();
    let catalog = ComponentCatalog::parse(&raw).unwrap();
    assert!(catalog.compatible_versions(&app).is_empty());
    assert!(catalog.is_revoked(COMPONENT_ID, &"1.0.0".parse().unwrap()));
    assert!(verify_catalog(&raw, &key.sign(&raw), &trust(&[&key]), 0).is_ok());
}

#[test]
fn catalog_minimum_component_and_manifest_ranges_are_enforced() {
    let key = TestKey::generate();
    let mut value: serde_json::Value = serde_json::from_slice(&catalog_bytes(1)).unwrap();
    value["min_supported_version"] = serde_json::json!("2.1.0");
    let raw = serde_json::to_vec_pretty(&value).unwrap();
    let (catalog, _) = verify_catalog(&raw, &key.sign(&raw), &trust(&[&key]), 0).unwrap();
    assert!(
        catalog
            .compatible_versions(&Version::parse(APP_VERSION).unwrap())
            .is_empty()
    );

    let incompatible = manifest_with_range_for_test();
    assert!(matches!(
        incompatible.check_application(&Version::parse(APP_VERSION).unwrap()),
        Err(Error::IncompatibleApplication { .. })
    ));
}

fn manifest_with_range_for_test() -> vault_components::ComponentManifest {
    let mut value = manifest("1.0.0");
    value.app_range = ">=3.0.0".parse().unwrap();
    value
}

#[test]
fn mpv_major_and_minor_contract_is_enforced() {
    let manifest = manifest("1.0.0");
    manifest.check_mpv_api(2, 3).unwrap();
    manifest.check_mpv_api(2, 4).unwrap();
    assert!(matches!(
        manifest.check_mpv_api(3, 3),
        Err(Error::IncompatibleMpv { .. })
    ));
    assert!(matches!(
        manifest.check_mpv_api(2, 2),
        Err(Error::IncompatibleMpv { .. })
    ));
}

#[test]
fn catalog_rejects_non_https_download_locations() {
    let mut value: serde_json::Value = serde_json::from_slice(&catalog_bytes(1)).unwrap();
    value["components"][0]["versions"][0]["package"]["mirrors"] =
        serde_json::json!(["http://example.com/insecure"]);
    assert!(matches!(
        ComponentCatalog::parse(&serde_json::to_vec(&value).unwrap()),
        Err(Error::InsecureUrl(_))
    ));
}
