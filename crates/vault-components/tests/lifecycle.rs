#![allow(clippy::expect_used, clippy::unwrap_used)]

mod common;

use common::{APP_VERSION, COMPONENT_ID_FOR_TEST, TestKey, manifest, package};
use semver::Version;
use tempfile::tempdir;
use vault_components::{
    ComponentState, ComponentStore, Error, InstallLimits, InstallPolicy, TrustStore,
};

fn setup() -> (tempfile::TempDir, ComponentStore, TestKey, TrustStore) {
    let temporary = tempdir().unwrap();
    let store = ComponentStore::open(temporary.path().join("components"), &[]).unwrap();
    let key = TestKey::generate();
    let trust = TrustStore::new(vec![key.trusted()]);
    (temporary, store, key, trust)
}

fn app() -> Version {
    Version::parse(APP_VERSION).unwrap()
}

fn install(store: &ComponentStore, key: &TestKey, trust: &TrustStore, version: &str) {
    store
        .install(
            &package(key, &manifest(version), None, Vec::new()),
            trust,
            &InstallPolicy::default(),
            &app(),
            &InstallLimits::default(),
            |manifest, _| manifest.check_mpv_api(2, 3),
        )
        .unwrap();
}

fn active(store: &ComponentStore) -> String {
    std::fs::read_to_string(store.root().join(COMPONENT_ID_FOR_TEST).join("active")).unwrap()
}

#[test]
fn install_verify_upgrade_rollback_disable_enable_and_uninstall() {
    let (_temporary, store, key, trust) = setup();
    install(&store, &key, &trust, "1.0.0");
    assert_eq!(active(&store), "1.0.0");
    let manifest = store
        .verify_active(COMPONENT_ID_FOR_TEST, &trust, &app(), &[])
        .unwrap()
        .unwrap();
    assert_eq!(manifest.version.to_string(), "1.0.0");
    assert!(
        store
            .root()
            .join(COMPONENT_ID_FOR_TEST)
            .join("1.0.0/installed.json")
            .is_file()
    );
    assert!(
        store
            .root()
            .join(COMPONENT_ID_FOR_TEST)
            .join("1.0.0/manifest.minisig")
            .is_file()
    );

    install(&store, &key, &trust, "1.1.0");
    assert_eq!(active(&store), "1.1.0");
    assert!(
        store
            .root()
            .join(COMPONENT_ID_FOR_TEST)
            .join("1.0.0")
            .is_dir()
    );
    let status = store
        .status(COMPONENT_ID_FOR_TEST, &trust, &app(), &[])
        .unwrap();
    assert_eq!(status.state, ComponentState::Installed);
    assert_eq!(status.installed_versions.len(), 2);

    store
        .rollback(COMPONENT_ID_FOR_TEST, &trust, &app(), &[])
        .unwrap();
    assert_eq!(active(&store), "1.0.0");
    store.disable(COMPONENT_ID_FOR_TEST).unwrap();
    assert_eq!(
        store
            .status(COMPONENT_ID_FOR_TEST, &trust, &app(), &[])
            .unwrap()
            .state,
        ComponentState::Disabled
    );
    assert!(
        store
            .verify_active(COMPONENT_ID_FOR_TEST, &trust, &app(), &[])
            .unwrap()
            .is_none()
    );
    store
        .enable(
            COMPONENT_ID_FOR_TEST,
            &"1.1.0".parse().unwrap(),
            &trust,
            &app(),
            &[],
        )
        .unwrap();
    assert_eq!(active(&store), "1.1.0");
    store.uninstall(COMPONENT_ID_FOR_TEST).unwrap();
    assert!(!store.root().join(COMPONENT_ID_FOR_TEST).exists());
    assert_eq!(
        store
            .status(COMPONENT_ID_FOR_TEST, &trust, &app(), &[])
            .unwrap()
            .state,
        ComponentState::NotInstalled
    );
}

#[test]
fn failed_self_check_and_revocations_do_not_change_active_version() {
    let (_temporary, store, key, trust) = setup();
    install(&store, &key, &trust, "1.0.0");
    let bytes = package(&key, &manifest("1.1.0"), None, Vec::new());
    assert!(matches!(
        store.install(
            &bytes,
            &trust,
            &InstallPolicy::default(),
            &app(),
            &InstallLimits::default(),
            |_, _| Err(Error::SelfCheck("simulated native failure".into()))
        ),
        Err(Error::SelfCheck(_))
    ));
    assert_eq!(active(&store), "1.0.0");

    let policy = InstallPolicy {
        revoked_versions: vec!["1.1.0".parse().unwrap()],
        ..InstallPolicy::default()
    };
    assert!(matches!(
        store.install(
            &bytes,
            &trust,
            &policy,
            &app(),
            &InstallLimits::default(),
            |_, _| Ok(())
        ),
        Err(Error::RevokedVersion(_))
    ));
    assert_eq!(active(&store), "1.0.0");

    let policy = InstallPolicy {
        revoked_keys: vec![key.id.clone()],
        ..InstallPolicy::default()
    };
    assert!(matches!(
        store.install(
            &bytes,
            &trust,
            &policy,
            &app(),
            &InstallLimits::default(),
            |_, _| Ok(())
        ),
        Err(Error::RevokedKey(_))
    ));
    assert_eq!(active(&store), "1.0.0");
    assert!(
        !store
            .root()
            .join(COMPONENT_ID_FOR_TEST)
            .join("1.1.0")
            .exists()
    );
}

#[test]
fn registry_recovers_from_version_directories_and_preserves_sequence() {
    let (_temporary, store, key, trust) = setup();
    install(&store, &key, &trust, "1.0.0");
    install(&store, &key, &trust, "1.1.0");
    let catalog = common::catalog(3, &key);
    store.accept_catalog(&catalog.0, &catalog.1).unwrap();
    std::fs::write(store.root().join("registry.json"), b"{corrupt").unwrap();

    let registry = store.registry().unwrap();
    assert_eq!(registry.last_catalog_sequence, 3);
    assert_eq!(
        registry.components[COMPONENT_ID_FOR_TEST]
            .installed_versions
            .len(),
        2
    );
    assert_eq!(active(&store), "1.1.0");
    assert_eq!(
        store
            .status(COMPONENT_ID_FOR_TEST, &trust, &app(), &[])
            .unwrap()
            .state,
        ComponentState::Installed
    );
}

#[test]
fn catalog_revocation_policy_survives_restart_and_registry_damage() {
    let (temporary, store, key, trust) = setup();
    install(&store, &key, &trust, "1.0.0");
    let mut catalog = common::catalog(4, &key).0;
    catalog.revoked_versions = vec!["1.0.0".parse().unwrap()];
    catalog.revoked_keys = vec!["AAAAAAAAAAAAAAAA".into()];
    let raw = serde_json::to_vec_pretty(&catalog).unwrap();
    let (catalog, verified) =
        vault_components::verify_catalog(&raw, &key.sign(&raw), &trust, 3).unwrap();
    store.accept_catalog(&catalog, &verified).unwrap();
    std::fs::write(store.root().join("registry.json"), b"{corrupt").unwrap();
    drop(store);

    let store = ComponentStore::open(temporary.path().join("components"), &[]).unwrap();
    let policy = store.install_policy().unwrap();
    assert_eq!(policy.revoked_versions, vec!["1.0.0".parse().unwrap()]);
    assert_eq!(policy.revoked_keys, vec!["AAAAAAAAAAAAAAAA".to_string()]);
    assert_eq!(store.last_catalog_sequence().unwrap(), 4);
    assert!(matches!(
        store.install(
            &package(&key, &manifest("1.0.0"), None, Vec::new()),
            &trust,
            &policy,
            &app(),
            &InstallLimits::default(),
            |_, _| Ok(())
        ),
        Err(Error::RevokedVersion(_))
    ));
}

#[test]
fn repair_restores_missing_pointer_and_reports_payload_damage() {
    let (_temporary, store, key, trust) = setup();
    install(&store, &key, &trust, "1.0.0");
    let payload = store
        .root()
        .join(COMPONENT_ID_FOR_TEST)
        .join("1.0.0/payload/libmpv-2.dll");
    let original = std::fs::read(&payload).unwrap();
    std::fs::write(&payload, b"corrupt").unwrap();
    assert_eq!(
        store
            .status(COMPONENT_ID_FOR_TEST, &trust, &app(), &[])
            .unwrap()
            .state,
        ComponentState::Damaged
    );
    assert_eq!(
        store
            .repair(COMPONENT_ID_FOR_TEST, &trust, &app(), &[])
            .unwrap()
            .state,
        ComponentState::Damaged
    );
    std::fs::write(&payload, original).unwrap();
    std::fs::remove_file(store.root().join(COMPONENT_ID_FOR_TEST).join("active")).unwrap();
    assert_eq!(
        store
            .repair(COMPONENT_ID_FOR_TEST, &trust, &app(), &[])
            .unwrap()
            .state,
        ComponentState::Installed
    );
    assert_eq!(active(&store), "1.0.0");
}

#[test]
fn missing_registry_and_pointer_recovers_disabled_fail_closed() {
    let (_temporary, store, key, trust) = setup();
    install(&store, &key, &trust, "1.0.0");
    std::fs::remove_file(store.root().join("registry.json")).unwrap();
    std::fs::remove_file(store.root().join(COMPONENT_ID_FOR_TEST).join("active")).unwrap();
    let registry = store.registry().unwrap();
    assert_eq!(
        registry.components[COMPONENT_ID_FOR_TEST]
            .installed_versions
            .len(),
        1
    );
    assert!(!registry.components[COMPONENT_ID_FOR_TEST].enabled);
    assert_eq!(
        store
            .status(COMPONENT_ID_FOR_TEST, &trust, &app(), &[])
            .unwrap()
            .state,
        ComponentState::Disabled
    );
}

#[test]
fn component_root_inside_vault_is_rejected_and_portable_paths_are_selected() {
    let temporary = tempdir().unwrap();
    let vault = temporary.path().join("user.pvmvault");
    std::fs::create_dir(&vault).unwrap();
    assert!(matches!(
        ComponentStore::open(vault.join("components"), std::slice::from_ref(&vault)),
        Err(Error::InsideVault(_))
    ));
    assert!(ComponentStore::open(temporary.path().join("other/components"), &[vault]).is_ok());

    let executable = temporary.path().join("app");
    std::fs::create_dir(&executable).unwrap();
    let local = temporary.path().join("local");
    let paths = vault_components::ComponentPaths::resolve(&executable, &local).unwrap();
    assert_eq!(paths.components_root, local.join("PrivateVault/components"));
    assert!(!paths.portable);
    std::fs::write(executable.join("portable.flag"), b"").unwrap();
    let paths = vault_components::ComponentPaths::resolve(&executable, &local).unwrap();
    assert_eq!(paths.components_root, executable.join("components"));
    assert!(paths.portable);
}

#[test]
fn cleanup_removes_abandoned_temporary_directories() {
    let (_temporary, store, _key, _trust) = setup();
    let abandoned = store.root().join(".tmp/extract/abandoned");
    std::fs::create_dir_all(&abandoned).unwrap();
    std::fs::write(abandoned.join("partial"), b"partial").unwrap();
    store.cleanup_temporary().unwrap();
    assert!(!abandoned.exists());
}
