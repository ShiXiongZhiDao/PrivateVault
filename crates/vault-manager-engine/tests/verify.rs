#![cfg(windows)]
#![allow(clippy::unwrap_used)]

use std::fs;

use vault_manager_engine::{AssetQuery, ImportOptions, ManagerService, VerifyMode};
use vault_security::CancellationToken;

#[test]
fn verification_detects_object_tampering_and_structure_works_locked() {
    let temp = vault_manager_testkit::fixture::TestDir::new().unwrap();
    let source = temp.path().join("verify.bin");
    fs::write(&source, b"verify me").unwrap();
    let service = ManagerService::new();
    service
        .create_vault(temp.path(), "Verify", "correct horse battery staple")
        .unwrap();
    service
        .import_files(
            std::slice::from_ref(&source),
            [0; 16],
            ImportOptions::default(),
            &mut |_| {},
            &CancellationToken::default(),
        )
        .unwrap();
    let asset = service
        .list_assets(&AssetQuery {
            limit: 10,
            ..AssetQuery::default()
        })
        .unwrap()
        .assets[0]
        .clone();
    let mut progress = Vec::new();
    let report = service
        .verify_vault(
            VerifyMode::Full,
            &CancellationToken::default(),
            &mut |value| progress.push(value),
        )
        .unwrap();
    assert_eq!(report.checked_objects, 1);
    assert!(report.issues.is_empty());
    assert!(progress.iter().any(|value| value.files_total == 1));
    assert_eq!(progress.last().unwrap().files_done, 1);

    let object_id = asset
        .object_id
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    let path = service
        .get_vault_status()
        .path
        .unwrap()
        .join("objects")
        .join(&object_id[..2])
        .join(&object_id[2..4])
        .join(format!("{object_id}.pvo"));
    let mut bytes = fs::read(&path).unwrap();
    bytes[180] ^= 1;
    fs::write(&path, bytes).unwrap();
    let report = service
        .verify_vault(VerifyMode::Full, &CancellationToken::default(), &mut |_| {})
        .unwrap();
    assert!(report.issues.iter().any(|issue| issue.id == object_id));

    service.lock_vault().unwrap();
    let report = service
        .verify_vault(
            VerifyMode::Structure,
            &CancellationToken::default(),
            &mut |_| {},
        )
        .unwrap();
    assert_eq!(report.mode, VerifyMode::Structure);
    assert!(report.issues.is_empty());
}

#[test]
fn verification_honors_cancellation() {
    let temp = vault_manager_testkit::fixture::TestDir::new().unwrap();
    let source = temp.path().join("cancel.bin");
    fs::write(&source, b"cancel me").unwrap();
    let service = ManagerService::new();
    service
        .create_vault(temp.path(), "CancelVerify", "correct horse battery staple")
        .unwrap();
    service
        .import_files(
            std::slice::from_ref(&source),
            [0; 16],
            ImportOptions::default(),
            &mut |_| {},
            &CancellationToken::default(),
        )
        .unwrap();
    let cancel = CancellationToken::default();
    cancel.cancel();
    assert!(matches!(
        service.verify_vault(VerifyMode::Full, &cancel, &mut |_| {}),
        Err(vault_security::VaultError::Cancelled)
    ));
}
