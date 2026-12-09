#![allow(clippy::unwrap_used, clippy::expect_used, dead_code)]

use std::collections::BTreeMap;
use std::io::Write;

use base64::Engine;
use blake2::{Blake2b512, Digest};
use ed25519_dalek::{Signer, SigningKey};
use vault_components::{
    COMPONENT_ID, CatalogComponent, CatalogVersion, ComponentCatalog, ComponentFile,
    ComponentManifest, License, MpvApi, PackageInfo, TrustStore, TrustedKey, Upstream,
    VerifiedDocument,
};

pub const COMPONENT_ID_FOR_TEST: &str = COMPONENT_ID;

pub const APP_VERSION: &str = "2.0.0";

#[derive(Clone)]
pub struct TestKey {
    signing: SigningKey,
    key_id: [u8; 8],
    pub id: String,
    pub public_text: String,
}

impl TestKey {
    pub fn generate() -> Self {
        let mut seed = [0_u8; 32];
        getrandom::fill(&mut seed).unwrap();
        let signing = SigningKey::from_bytes(&seed);
        let public = signing.verifying_key().to_bytes();
        let mut key_id_bytes = [0_u8; 8];
        getrandom::fill(&mut key_id_bytes).unwrap();
        let id = key_id_bytes
            .iter()
            .map(|byte| format!("{byte:02X}"))
            .collect::<String>();
        let mut encoded = vec![b'E', b'd'];
        encoded.extend_from_slice(&key_id_bytes);
        encoded.extend_from_slice(&public);
        let public_text = format!(
            "untrusted comment: test public key {id}\n{}",
            base64::engine::general_purpose::STANDARD.encode(encoded)
        );
        Self {
            signing,
            key_id: key_id_bytes,
            id,
            public_text,
        }
    }

    pub fn trusted(&self) -> TrustedKey {
        TrustedKey::new(&self.id, &self.public_text).unwrap()
    }

    fn key_id_bytes(&self) -> [u8; 8] {
        self.key_id
    }

    pub fn sign(&self, bytes: &[u8]) -> Vec<u8> {
        let digest = Blake2b512::digest(bytes);
        let signature = self.signing.sign(&digest);
        let trusted_comment = "timestamp:1794000000\tfile:test";
        let mut global_input = signature.to_bytes().to_vec();
        global_input.extend_from_slice(trusted_comment.as_bytes());
        let global = self.signing.sign(&global_input);
        let mut first = vec![b'E', b'D'];
        first.extend_from_slice(&self.key_id_bytes());
        first.extend_from_slice(&signature.to_bytes());
        format!(
            "untrusted comment: test signature\n{}\ntrusted comment: {}\n{}\n",
            base64::engine::general_purpose::STANDARD.encode(first),
            trusted_comment,
            base64::engine::general_purpose::STANDARD.encode(global.to_bytes())
        )
        .into_bytes()
    }
}

pub fn canonical_files() -> BTreeMap<String, Vec<u8>> {
    BTreeMap::from([
        (
            "payload/libmpv-2.dll".to_string(),
            b"test native runtime".to_vec(),
        ),
        (
            "licenses/COPYING.GPL-3.0".to_string(),
            b"test license and GPL source offer".to_vec(),
        ),
    ])
}

pub fn manifest(version: &str) -> ComponentManifest {
    manifest_with_range(version, ">=2.0.0, <3.0.0")
}

pub fn manifest_with_range(version: &str, app_range: &str) -> ComponentManifest {
    let files = canonical_files();
    ComponentManifest {
        schema: 1,
        id: COMPONENT_ID.into(),
        name: "视频组件".into(),
        version: version.parse().unwrap(),
        kind: "native-runtime".into(),
        platform: "windows-x64".into(),
        entry: "payload/libmpv-2.dll".into(),
        app_range: app_range.parse().unwrap(),
        mpv_api: MpvApi {
            major: 2,
            min_minor: 3,
        },
        capabilities: vec!["video.play".into(), "video.seek".into()],
        files: files
            .iter()
            .map(|(path, bytes)| ComponentFile {
                path: path.clone(),
                size: bytes.len() as u64,
                sha256: vault_components::sha256_hex(bytes),
            })
            .collect(),
        upstream: Upstream {
            libmpv_version: "0.40.0".into(),
            ffmpeg_version: "8.0".into(),
            build_id: "test-build".into(),
            source_url: "https://example.com/source".into(),
            fetched_at: "2026-11-28".into(),
        },
        licenses: vec![License {
            name: "GPL-3.0".into(),
            path: "licenses/COPYING.GPL-3.0".into(),
        }],
        released_at: "2026-11-28".into(),
    }
}

#[derive(Clone)]
pub struct ExtraEntry {
    pub name: String,
    pub bytes: Vec<u8>,
    pub unix_mode: Option<u32>,
}

pub fn package(
    key: &TestKey,
    manifest: &ComponentManifest,
    actual_files: Option<BTreeMap<String, Vec<u8>>>,
    extras: Vec<ExtraEntry>,
) -> Vec<u8> {
    let files = actual_files.unwrap_or_else(canonical_files);
    let mut output = std::io::Cursor::new(Vec::new());
    let mut zip = zip::ZipWriter::new(&mut output);
    let options = || {
        zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated)
    };
    let manifest_bytes = serde_json::to_vec_pretty(manifest).unwrap();
    zip.start_file("manifest.json", options()).unwrap();
    zip.write_all(&manifest_bytes).unwrap();
    zip.start_file("manifest.minisig", options()).unwrap();
    zip.write_all(&key.sign(&manifest_bytes)).unwrap();
    for (path, bytes) in files {
        zip.start_file(path, options()).unwrap();
        zip.write_all(&bytes).unwrap();
    }
    for extra in extras {
        let mut entry_options = options();
        if let Some(mode) = extra.unix_mode {
            entry_options = entry_options
                .system(zip::System::Unix)
                .external_attributes(mode << 16);
        }
        zip.start_file(extra.name, entry_options).unwrap();
        zip.write_all(&extra.bytes).unwrap();
    }
    zip.finish().unwrap();
    output.into_inner()
}

pub fn catalog_version(version: &str) -> CatalogVersion {
    CatalogVersion {
        version: version.parse().unwrap(),
        app_range: ">=2.0.0, <3.0.0".parse().unwrap(),
        mpv_api: MpvApi {
            major: 2,
            min_minor: 3,
        },
        platform: "windows-x64".into(),
        package: PackageInfo {
            url: "https://example.com/component.pvcomponent".into(),
            mirrors: Vec::new(),
            size: 0,
            sha256: "00".repeat(32),
        },
        released_at: "2026-11-28".into(),
        notes_url: None,
    }
}

pub fn catalog(sequence: u64, key: &TestKey) -> (ComponentCatalog, VerifiedDocument) {
    let value = ComponentCatalog {
        schema: 1,
        sequence,
        generated_at: "2026-11-28".into(),
        min_supported_version: "1.0.0".parse().unwrap(),
        revoked_versions: Vec::new(),
        revoked_keys: Vec::new(),
        components: vec![CatalogComponent {
            id: COMPONENT_ID.into(),
            versions: vec![catalog_version("1.0.0")],
        }],
    };
    let raw = serde_json::to_vec_pretty(&value).unwrap();
    let signature = key.sign(&raw);
    let trust = TrustStore::new(vec![key.trusted()]);
    vault_components::verify_catalog(&raw, &signature, &trust, sequence - 1).unwrap()
}

pub fn raw_manifest(key: &TestKey, manifest: &ComponentManifest) -> (Vec<u8>, Vec<u8>) {
    let bytes = serde_json::to_vec_pretty(manifest).unwrap();
    (bytes.clone(), key.sign(&bytes))
}
