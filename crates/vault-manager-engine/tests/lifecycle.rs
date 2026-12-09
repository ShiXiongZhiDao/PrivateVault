#![cfg(windows)]
#![allow(clippy::unwrap_used)]

use std::fs;
use std::io::Cursor;

use vault_manager_engine::{ManagerService, VaultSettings};
use vault_manager_format::constants::PVO1_BLOCK_1_MIB;
use vault_manager_store::{GenerationKind, VaultStore};
use vault_security::VaultError;

const PASSWORD: &str = "correct horse battery staple";

#[test]
fn lifecycle_password_settings_and_idle_lock() {
    let temp = vault_manager_testkit::fixture::TestDir::new().unwrap();
    let service = ManagerService::new();
    service.create_vault(temp.path(), "Life", PASSWORD).unwrap();
    let path = temp.path().join("Life.pvmvault");
    assert!(!service.get_vault_status().locked);
    assert_eq!(service.get_vault_info().unwrap().vault_name, "Life");
    let before = fs::read(path.join("manifest.00000000000000000001.pvm")).unwrap();

    assert!(matches!(
        service.update_vault_settings(7, 0, 0),
        Err(VaultError::ManagerLimit)
    ));
    service.update_vault_settings(5, 2, 1).unwrap();
    assert_eq!(
        service.get_vault_settings().unwrap(),
        VaultSettings {
            auto_lock_minutes: 5,
            default_sort: 2,
            view_mode: 1
        }
    );
    assert!(!service.lock_if_idle(100).unwrap());
    service.record_activity_at(1_000);
    assert!(!service.should_auto_lock(1_299));
    assert!(service.should_auto_lock(1_300));
    assert!(!service.lock_if_idle(1_299).unwrap());
    assert!(service.lock_if_idle(1_300).unwrap());
    assert!(service.get_vault_status().locked);
    assert!(service.get_vault_info().is_err());
    let status = format!("{:?}", service.get_vault_status());
    assert!(!status.contains("vault_name"));
    assert!(!status.contains("asset_count"));

    assert!(matches!(
        service.open_vault(&path, "wrong"),
        Err(VaultError::ManagerWrongPassword)
    ));
    service.open_vault(&path, PASSWORD).unwrap();
    assert_eq!(service.get_vault_settings().unwrap().default_sort, 2);
    service
        .change_vault_password(PASSWORD, "new password")
        .unwrap();
    assert_eq!(
        fs::read(path.join("manifest.00000000000000000001.pvm")).unwrap(),
        before
    );
    service.lock_vault().unwrap();
    assert!(matches!(
        service.open_vault(&path, PASSWORD),
        Err(VaultError::ManagerWrongPassword)
    ));
    service.open_vault(&path, "new password").unwrap();
    let store = VaultStore::open(&path);
    assert!(matches!(store, Err(VaultError::ManagerLockConflict)));
}

#[test]
fn lock_releases_os_lock_and_disabled_idle_never_locks() {
    let temp = vault_manager_testkit::fixture::TestDir::new().unwrap();
    let service = ManagerService::new();
    service.create_vault(temp.path(), "Idle", PASSWORD).unwrap();
    let path = temp.path().join("Idle.pvmvault");
    service.update_vault_settings(0, 0, 0).unwrap();
    assert!(!service.lock_if_idle(i64::MAX).unwrap());
    service.lock_vault().unwrap();
    VaultStore::open(&path).unwrap();
}

#[test]
fn header_filename_generation_mismatch_is_rejected() {
    let temp = vault_manager_testkit::fixture::TestDir::new().unwrap();
    let service = ManagerService::new();
    service.create_vault(temp.path(), "Gen", PASSWORD).unwrap();
    let path = temp.path().join("Gen.pvmvault");
    service.lock_vault().unwrap();
    let store = VaultStore::open(&path).unwrap();
    assert_eq!(store.latest_generation(GenerationKind::Header).unwrap(), 1);
    drop(store);
    fs::rename(
        path.join("vault.00000000000000000001.header"),
        path.join("vault.00000000000000000002.header"),
    )
    .unwrap();
    let second = ManagerService::new();
    assert!(matches!(
        second.open_vault(&path, PASSWORD),
        Err(VaultError::ManagerCorrupt)
    ));
}

#[test]
fn explicit_header_generation_fallback_never_happens_silently() {
    let temp = vault_manager_testkit::fixture::TestDir::new().unwrap();
    let service = ManagerService::new();
    service
        .create_vault(temp.path(), "Fallback", PASSWORD)
        .unwrap();
    let path = temp.path().join("Fallback.pvmvault");
    service.lock_vault().unwrap();

    let first = path.join("vault.00000000000000000001.header");
    let second = path.join("vault.00000000000000000002.header");
    let mut bytes = fs::read(&first).unwrap();
    // PVMH 布局：magic 4 + version 2 + suite 2，generation 从偏移 8 开始。
    bytes[8..16].copy_from_slice(&2u64.to_le_bytes());
    bytes[86] ^= 1;
    fs::write(&second, bytes).unwrap();

    let automatic = ManagerService::new();
    let normal_open = automatic.open_vault(&path, PASSWORD);
    assert!(matches!(normal_open, Err(VaultError::ManagerWrongPassword)));
    assert!(matches!(
        automatic.open_vault_with_header_generation(&path, PASSWORD, 0),
        Err(VaultError::ManagerLimit)
    ));
    automatic
        .open_vault_with_header_generation(&path, PASSWORD, 1)
        .unwrap();
    assert_eq!(automatic.get_vault_info().unwrap().vault_name, "Fallback");
}

#[test]
fn object_roundtrip_and_lock_invalidates_reader() {
    let temp = vault_manager_testkit::fixture::TestDir::new().unwrap();
    let service = ManagerService::new();
    service
        .create_vault(temp.path(), "Objects", PASSWORD)
        .unwrap();
    let plaintext: Vec<u8> = (0..PVO1_BLOCK_1_MIB as usize + 4096)
        .map(|index| (index % 251) as u8)
        .collect();
    let object_id = "77777777777777777777777777777777";
    let summary = service
        .write_object(
            object_id,
            PVO1_BLOCK_1_MIB,
            plaintext.len() as u64,
            Cursor::new(&plaintext),
        )
        .unwrap();
    assert_eq!(summary.plaintext_len, plaintext.len() as u64);
    let reader = service.open_object_reader(object_id).unwrap();
    assert_eq!(
        &*reader.read_range(0, plaintext.len() as u64).unwrap(),
        &plaintext
    );
    service.lock_vault().unwrap();
    assert!(matches!(
        reader.read_range(0, 1),
        Err(VaultError::ManagerSessionExpired)
    ));
    assert!(matches!(
        service.write_object(object_id, PVO1_BLOCK_1_MIB, 1, Cursor::new(&b"x"[..])),
        Err(VaultError::ManagerLocked)
    ));
}

#[test]
fn idle_lock_also_invalidates_open_readers() {
    let temp = vault_manager_testkit::fixture::TestDir::new().unwrap();
    let service = ManagerService::new();
    service
        .create_vault(temp.path(), "IdleReader", PASSWORD)
        .unwrap();
    let object_id = "99999999999999999999999999999999";
    service
        .write_object(object_id, PVO1_BLOCK_1_MIB, 4, Cursor::new(&b"data"[..]))
        .unwrap();
    let reader = service.open_object_reader(object_id).unwrap();
    service.update_vault_settings(5, 0, 0).unwrap();
    service.record_activity_at(1_000);
    assert!(service.lock_if_idle(1_300).unwrap());
    assert!(matches!(
        reader.read_range(0, 1),
        Err(VaultError::ManagerSessionExpired)
    ));
}

#[test]
fn manifest_bytes_survive_password_change() {
    let temp = vault_manager_testkit::fixture::TestDir::new().unwrap();
    let service = ManagerService::new();
    service
        .create_vault(temp.path(), "Bytes", PASSWORD)
        .unwrap();
    let path = temp.path().join("Bytes.pvmvault");
    let manifest = path.join("manifest.00000000000000000001.pvm");
    let original = fs::read(&manifest).unwrap();
    service
        .change_vault_password(PASSWORD, "replacement")
        .unwrap();
    assert_eq!(fs::read(manifest).unwrap(), original);
    assert!(!path.join("vault.00000000000000000001.header").exists());
    assert!(path.join("vault.00000000000000000002.header").exists());
}
