#![cfg(windows)]
#![allow(clippy::unwrap_used)]

use std::fs;
use std::path::Path;

use vault_manager_store::{GenerationKind, VaultLayout, VaultStore, create_vault, open_vault};
use vault_security::VaultError;

fn make_vault(parent: &Path) -> VaultLayout {
    create_vault(parent, "Test", |_| {
        Ok((b"header".to_vec(), b"manifest".to_vec()))
    })
    .unwrap()
}

#[test]
fn create_open_target_exists_and_generation_selection() {
    let temp = vault_manager_testkit::fixture::TestDir::new().unwrap();
    let layout = make_vault(temp.path());
    assert!(layout.header_path(1).unwrap().exists());
    let store = open_vault(layout.root()).unwrap();
    assert_eq!(store.latest_generation(GenerationKind::Header).unwrap(), 1);
    drop(store);
    fs::write(layout.header_path(7).unwrap(), b"seven").unwrap();
    fs::write(layout.manifest_path(3).unwrap(), b"three").unwrap();
    let store = VaultStore::open(layout.root()).unwrap();
    assert_eq!(store.latest_generation(GenerationKind::Header).unwrap(), 7);
    assert_eq!(
        store.latest_generation(GenerationKind::Manifest).unwrap(),
        3
    );
    assert!(matches!(
        create_vault(temp.path(), "Test", |_| Ok((vec![], vec![]))),
        Err(VaultError::ManagerTargetExists)
    ));
}

#[test]
fn no_replace_lock_conflict_and_temp_cleanup() {
    let temp = vault_manager_testkit::fixture::TestDir::new().unwrap();
    let layout = make_vault(temp.path());
    fs::write(layout.temp().join("deadbeef.pvm.tmp"), b"secret").unwrap();
    fs::write(layout.temp().join("keep.txt"), b"not a temp").unwrap();
    let first = VaultStore::open(layout.root()).unwrap();
    assert!(!layout.temp().join("deadbeef.pvm.tmp").exists());
    assert!(layout.temp().join("keep.txt").exists());
    assert!(matches!(
        VaultStore::open(layout.root()),
        Err(VaultError::ManagerLockConflict)
    ));
    first.publish_header(1, b"replacement").unwrap_err();
    drop(first);
    let second = VaultStore::open(layout.root()).unwrap();
    second.publish_header(2, b"new").unwrap();
    assert_eq!(fs::read(layout.header_path(2).unwrap()).unwrap(), b"new");
    assert!(!layout.header_path(1).unwrap().exists());
}

#[test]
fn locked_create_holds_the_os_lock_before_return() {
    let temp = vault_manager_testkit::fixture::TestDir::new().unwrap();
    let created = vault_manager_store::create_vault_locked(temp.path(), "Locked", |_| {
        Ok((b"header".to_vec(), b"manifest".to_vec()))
    })
    .unwrap();
    assert!(matches!(
        VaultStore::open(created.layout.root()),
        Err(VaultError::ManagerLockConflict)
    ));
    drop(created);
    VaultStore::open(&temp.path().join("Locked.pvmvault")).unwrap();
}

#[test]
fn reparse_parent_and_temp_name_are_rejected() {
    let temp = vault_manager_testkit::fixture::TestDir::new().unwrap();
    let real = temp.path().join("real");
    let junction = temp.path().join("junction");
    fs::create_dir(&real).unwrap();
    let status = std::process::Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .arg(&junction)
        .arg(&real)
        .status()
        .unwrap();
    assert!(status.success());
    assert!(matches!(
        create_vault(&junction, "Test", |_| Ok((vec![], vec![]))),
        Err(VaultError::ManagerPathNotAllowed)
    ));
    assert!(matches!(
        create_vault(temp.path(), "../bad", |_| Ok((vec![], vec![]))),
        Err(VaultError::ManagerPathNotAllowed)
    ));
}
