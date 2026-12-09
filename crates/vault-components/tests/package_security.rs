#![allow(clippy::expect_used, clippy::unwrap_used)]

mod common;

use common::{APP_VERSION, ExtraEntry, TestKey, canonical_files, manifest, package};
use semver::Version;
use tempfile::tempdir;
use vault_components::{ComponentStore, Error, InstallLimits, InstallPolicy, TrustStore};

fn store() -> (tempfile::TempDir, ComponentStore, TestKey, TrustStore) {
    let temporary = tempdir().unwrap();
    let root = temporary.path().join("components");
    let store = ComponentStore::open(&root, &[]).unwrap();
    let key = TestKey::generate();
    let trust = TrustStore::new(vec![key.trusted()]);
    (temporary, store, key, trust)
}

fn install_ok(store: &ComponentStore, bytes: &[u8], trust: &TrustStore) {
    store
        .install(
            bytes,
            trust,
            &InstallPolicy::default(),
            &Version::parse(APP_VERSION).unwrap(),
            &InstallLimits::default(),
            |manifest, root| {
                if !manifest.entry.starts_with("payload/") || !root.join(&manifest.entry).is_file()
                {
                    return Err(Error::SelfCheck("entry unavailable".into()));
                }
                manifest.check_mpv_api(2, 3)
            },
        )
        .unwrap();
}

#[test]
fn rejects_zip_slip_drive_unc_and_backslash_paths() {
    for unsafe_name in [
        "/absolute.dll",
        "../escape.dll",
        "payload/../../escape.dll",
        "payload/../escape.dll",
        "C:/absolute.dll",
        "C:relative.dll",
        "\\\\server\\share\\escape.dll",
        "payload\\escape.dll",
        "payload//escape.dll",
    ] {
        let (_temporary, store, key, trust) = store();
        let bytes = package(
            &key,
            &manifest("1.0.0"),
            None,
            vec![ExtraEntry {
                name: unsafe_name.into(),
                bytes: b"escape".to_vec(),
                unix_mode: None,
            }],
        );
        assert!(
            matches!(
                store.install(
                    &bytes,
                    &trust,
                    &InstallPolicy::default(),
                    &Version::parse(APP_VERSION).unwrap(),
                    &InstallLimits::default(),
                    |_, _| Ok(())
                ),
                Err(Error::UnsafePath(_))
            ),
            "accepted unsafe path {unsafe_name}"
        );
        assert!(!store.root().join(common::COMPONENT_ID_FOR_TEST).exists());
    }
}

#[test]
fn rejects_symbolic_links_and_non_regular_entries() {
    for mode in [0o120_777, 0o020_777, 0o010_777] {
        let (_temporary, store, key, trust) = store();
        let bytes = package(
            &key,
            &manifest("1.0.0"),
            None,
            vec![ExtraEntry {
                name: "payload/link.dll".into(),
                bytes: b"target".to_vec(),
                unix_mode: Some(mode),
            }],
        );
        let result = store.install(
            &bytes,
            &trust,
            &InstallPolicy::default(),
            &Version::parse(APP_VERSION).unwrap(),
            &InstallLimits::default(),
            |_, _| Ok(()),
        );
        assert!(
            matches!(&result, Err(Error::UnsafePath(_))),
            "accepted special file mode {mode:o}: {result:?}"
        );
    }
}

#[test]
fn rejects_hash_mismatch_and_unexpected_payload_files() {
    let (_temporary, store, key, trust) = store();
    let mut changed = canonical_files();
    changed.get_mut("payload/libmpv-2.dll").unwrap()[0] ^= 1;
    let bytes = package(&key, &manifest("1.0.0"), Some(changed), Vec::new());
    assert!(matches!(
        store.install(
            &bytes,
            &trust,
            &InstallPolicy::default(),
            &Version::parse(APP_VERSION).unwrap(),
            &InstallLimits::default(),
            |_, _| Ok(())
        ),
        Err(Error::HashMismatch { .. })
    ));

    let bytes = package(
        &key,
        &manifest("1.0.0"),
        None,
        vec![ExtraEntry {
            name: "payload/unlisted.dll".into(),
            bytes: b"unlisted".to_vec(),
            unix_mode: None,
        }],
    );
    assert!(matches!(
        store.install(
            &bytes,
            &trust,
            &InstallPolicy::default(),
            &Version::parse(APP_VERSION).unwrap(),
            &InstallLimits::default(),
            |_, _| Ok(())
        ),
        Err(Error::UnexpectedFile(_))
    ));
}

#[test]
fn enforces_package_extracted_count_and_single_file_limits() {
    let limits = [
        InstallLimits {
            max_package_size: 1,
            ..InstallLimits::default()
        },
        InstallLimits {
            max_extracted_size: 1,
            ..InstallLimits::default()
        },
        InstallLimits {
            max_file_count: 1,
            ..InstallLimits::default()
        },
        InstallLimits {
            max_single_file_size: 1,
            ..InstallLimits::default()
        },
    ];
    for limit in limits {
        let (_temporary, store, key, trust) = store();
        let bytes = package(&key, &manifest("1.0.0"), None, Vec::new());
        assert!(
            matches!(
                store.install(
                    &bytes,
                    &trust,
                    &InstallPolicy::default(),
                    &Version::parse(APP_VERSION).unwrap(),
                    &limit,
                    |_, _| Ok(())
                ),
                Err(Error::LimitExceeded(_))
            ),
            "limit {limit:?}"
        );
    }
}

#[test]
fn signed_but_incompatible_package_is_rejected_before_activation() {
    let (_temporary, store, key, trust) = store();
    let mut incompatible = manifest("1.0.0");
    incompatible.app_range = ">=3.0.0".parse().unwrap();
    let bytes = package(&key, &incompatible, None, Vec::new());
    assert!(matches!(
        store.install(
            &bytes,
            &trust,
            &InstallPolicy::default(),
            &Version::parse(APP_VERSION).unwrap(),
            &InstallLimits::default(),
            |_, _| Ok(())
        ),
        Err(Error::IncompatibleApplication { .. })
    ));
    assert_eq!(store.registry().unwrap().components.len(), 0);
}

#[test]
fn catalog_hash_binds_imported_package() {
    let (_temporary, store, key, trust) = store();
    let bytes = package(&key, &manifest("1.0.0"), None, Vec::new());
    let mut info = common::catalog_version("1.0.0");
    info.package.size = bytes.len() as u64;
    info.package.sha256 = vault_components::sha256_hex(&bytes);
    store
        .install_catalog_package(
            &bytes,
            &info,
            &trust,
            &InstallPolicy::default(),
            &Version::parse(APP_VERSION).unwrap(),
            &InstallLimits::default(),
            |_, _| Ok(()),
        )
        .unwrap();
    let mut tampered = bytes.clone();
    tampered.push(0);
    assert!(matches!(
        store.install_catalog_package(
            &tampered,
            &info,
            &trust,
            &InstallPolicy::default(),
            &Version::parse(APP_VERSION).unwrap(),
            &InstallLimits::default(),
            |_, _| Ok(())
        ),
        Err(Error::LimitExceeded(_))
    ));
}

#[test]
fn missing_manifest_file_is_rejected() {
    let (_temporary, store, key, trust) = store();
    let mut value = manifest("1.0.0");
    value
        .files
        .retain(|file| file.path != "payload/libmpv-2.dll");
    value.entry = "payload/missing.dll".into();
    let bytes = package(&key, &value, None, Vec::new());
    assert!(matches!(
        store.install(
            &bytes,
            &trust,
            &InstallPolicy::default(),
            &Version::parse(APP_VERSION).unwrap(),
            &InstallLimits::default(),
            |_, _| Ok(())
        ),
        Err(Error::InvalidManifest(_))
    ));
}

#[test]
fn extracted_files_are_regular_and_hash_verified() {
    let (_temporary, store, key, trust) = store();
    install_ok(
        &store,
        &package(&key, &manifest("1.0.0"), None, Vec::new()),
        &trust,
    );
    let path = store
        .root()
        .join(common::COMPONENT_ID_FOR_TEST)
        .join("1.0.0/payload/libmpv-2.dll");
    let metadata = std::fs::symlink_metadata(&path).unwrap();
    assert!(metadata.is_file());
    assert_eq!(metadata.len(), b"test native runtime".len() as u64);
}

#[test]
fn verification_runs_with_a_small_stack() {
    let (_temporary, store, key, trust) = store();
    let mut files = canonical_files();
    let large = vec![0x5a; 2 * 1024 * 1024];
    files.insert("payload/libmpv-2.dll".into(), large.clone());
    let mut value = manifest("1.0.0");
    let file = value
        .files
        .iter_mut()
        .find(|file| file.path == "payload/libmpv-2.dll")
        .unwrap();
    file.size = large.len() as u64;
    file.sha256 = vault_components::sha256_hex(&large);
    let bytes = package(&key, &value, Some(files), Vec::new());
    std::thread::Builder::new()
        .name("component-small-stack".into())
        .stack_size(512 * 1024)
        .spawn(move || install_ok(&store, &bytes, &trust))
        .unwrap()
        .join()
        .unwrap();
}
