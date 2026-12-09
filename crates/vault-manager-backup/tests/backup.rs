#![cfg(windows)]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use sha2::{Digest, Sha256};
use vault_manager_backup::{
    BackupCredential, ClosedVaultLock, CreateReport, VerificationLevel, create_backup,
    inspect_backup, restore_backup_to, verify_backup,
};
use vault_manager_format::constants::{PVO1_BLOCK_1_MIB, PVO1_HEADER_LEN, THUMBNAIL_MIME_JPEG};
use vault_manager_format::{
    Asset, Manifest, ObjectFooter, ObjectHeader, ThumbnailHeader, VaultHeader, encrypt_chunk,
    encrypt_manifest,
};
use vault_manager_store::{ExclusiveLock, VaultStore, create_vault, open_vault};
use vault_security::{CancellationToken, VaultError};

const PASSWORD: &str = "correct horse battery staple";
static NEXT: AtomicU64 = AtomicU64::new(0);

struct TestDir(PathBuf);

impl TestDir {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "pvbackup-test-{}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed),
            vault_crypto::random_hex::<8>().unwrap()
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn test_header(vmk: &[u8; 32], vault_id: [u8; 16]) -> Vec<u8> {
    VaultHeader::new_with_password(vmk, PASSWORD, 1, vault_id)
        .unwrap()
        .encode()
        .unwrap()
}

struct Fixture {
    _dir: TestDir,
    path: PathBuf,
    object_id: [u8; 16],
    thumb_id: [u8; 16],
    object_bytes: Vec<u8>,
    thumb_bytes: Vec<u8>,
}

impl Fixture {
    fn new() -> Self {
        let dir = TestDir::new();
        let vmk = [0x11; 32];
        let vault_id = [0x22; 16];
        let object_id = [0x33; 16];
        let thumb_id = [0x44; 16];
        let asset_id = [0x55; 16];
        let header = test_header(&vmk, vault_id);
        let empty = Manifest::empty("Fixture".to_owned(), 1);
        let manifest = encrypt_manifest(&empty, &vmk, vault_id, 1, [0x66; 24]).unwrap();
        let layout = create_vault(dir.path(), "Fixture", |_| Ok((header, manifest))).unwrap();
        let path = layout.root().to_path_buf();
        let store = VaultStore::open(&path).unwrap();

        let plaintext = vec![0x5a; PVO1_BLOCK_1_MIB as usize + 17];
        let object_header = ObjectHeader::create(
            &vmk,
            vault_id,
            object_id,
            PVO1_BLOCK_1_MIB,
            plaintext.len() as u64,
            &[0x77; 32],
            [0x88; 16],
            [0x99; 24],
        )
        .unwrap();
        let digest = object_header.digest().unwrap();
        let mut object_bytes = object_header.encode().unwrap();
        object_bytes.extend(
            encrypt_chunk(
                &[0x77; 32],
                &object_header,
                &digest,
                0,
                &plaintext[..PVO1_BLOCK_1_MIB as usize],
            )
            .unwrap(),
        );
        object_bytes.extend(
            encrypt_chunk(
                &[0x77; 32],
                &object_header,
                &digest,
                1,
                &plaintext[PVO1_BLOCK_1_MIB as usize..],
            )
            .unwrap(),
        );
        object_bytes.extend(
            ObjectFooter::create(
                &[0x77; 32],
                digest,
                object_header.block_count,
                object_header.plaintext_len,
            )
            .unwrap()
            .encode()
            .unwrap(),
        );
        store
            .publish_object(
                &vault_manager_backup::format::hex_id(&object_id),
                &object_bytes,
            )
            .unwrap();

        let (thumb_header, ciphertext) = ThumbnailHeader::create(
            &vmk,
            vault_id,
            asset_id,
            thumb_id,
            THUMBNAIL_MIME_JPEG,
            320,
            240,
            b"jpeg bytes",
            [0xaa; 24],
        )
        .unwrap();
        let mut thumb_bytes = thumb_header.encode().unwrap();
        thumb_bytes.extend(ciphertext);
        store
            .publish_thumbnail(
                &vault_manager_backup::format::hex_id(&thumb_id),
                &thumb_bytes,
            )
            .unwrap();

        let mut manifest = Manifest::empty("Fixture".to_owned(), 1);
        manifest.assets.push(Asset {
            asset_id,
            name: manifest.vault_name.clone(),
            original_size: plaintext.len() as u64,
            mime: Default::default(),
            folder_id: [0; 16],
            tag_ids: Vec::new(),
            favorite: false,
            imported_at: 1,
            object_id,
            thumb_id,
            deleted: false,
            deleted_at: 0,
            trash_group: [0; 16],
            progress: Default::default(),
            progress_at: 0,
        });
        let encrypted = encrypt_manifest(&manifest, &vmk, vault_id, 2, [0xbb; 24]).unwrap();
        store.publish_manifest(2, &encrypted).unwrap();
        drop(store);
        Self {
            _dir: dir,
            path,
            object_id,
            thumb_id,
            object_bytes,
            thumb_bytes,
        }
    }

    fn backup(&self, dir: &TestDir) -> CreateReport {
        let lock = ClosedVaultLock::acquire(&self.path).unwrap();
        let report = create_backup(
            &self.path,
            &dir.path().join("snapshot.pvbackup"),
            &lock,
            &CancellationToken::default(),
        )
        .unwrap();
        drop(lock);
        report
    }
}

#[test]
fn normal_roundtrip_and_authenticated_restore() {
    let dir = TestDir::new();
    let fixture = Fixture::new();
    let report = fixture.backup(&dir);
    assert_eq!(report.entry_count, 4);
    let summary = inspect_backup(&report.path).unwrap();
    assert!(
        summary
            .entries
            .windows(2)
            .all(|pair| pair[0].path < pair[1].path)
    );
    assert!(
        summary
            .entries
            .iter()
            .all(|entry| entry.path != ".lock" && !entry.path.contains(".tmp"))
    );
    assert!(
        !summary
            .entries
            .iter()
            .any(|entry| entry.path.ends_with("00000000000000000001.pvm"))
    );

    let structural = verify_backup(&report.path, None).unwrap();
    assert_eq!(structural.level, VerificationLevel::StructureAndSha256Only);
    let authenticated =
        verify_backup(&report.path, Some(BackupCredential::Password(PASSWORD))).unwrap();
    assert_eq!(authenticated.level, VerificationLevel::FullyAuthenticated);

    let target = dir.path().join("Restored.pvmvault");
    restore_backup_to(
        &report.path,
        BackupCredential::Password(PASSWORD),
        &target,
        &CancellationToken::default(),
    )
    .unwrap();
    let store = open_vault(&target).unwrap();
    let object_path = store
        .object_path(&vault_manager_backup::format::hex_id(&fixture.object_id))
        .unwrap();
    let thumb_path = store
        .thumb_path(&vault_manager_backup::format::hex_id(&fixture.thumb_id))
        .unwrap();
    assert_eq!(fs::read(object_path).unwrap(), fixture.object_bytes);
    assert_eq!(fs::read(thumb_path).unwrap(), fixture.thumb_bytes);
    assert_eq!(
        store
            .latest_generation(vault_manager_store::GenerationKind::Header)
            .unwrap(),
        1
    );
    assert_eq!(
        store
            .latest_generation(vault_manager_store::GenerationKind::Manifest)
            .unwrap(),
        2
    );
}

#[test]
fn clean_directory_media_copy_restore() {
    let fixture = Fixture::new();
    let backup_dir = TestDir::new();
    let report = fixture.backup(&backup_dir);
    let media_dir = TestDir::new();
    let copied = media_dir.path().join("copied.pvbackup");
    fs::copy(&report.path, &copied).unwrap();

    let restore_dir = TestDir::new();
    let target = restore_dir.path().join("CleanRestore.pvmvault");
    restore_backup_to(
        &copied,
        BackupCredential::Password(PASSWORD),
        &target,
        &CancellationToken::default(),
    )
    .unwrap();
    assert_eq!(
        verify_backup(&copied, Some(BackupCredential::Password(PASSWORD)))
            .unwrap()
            .level,
        VerificationLevel::FullyAuthenticated
    );
    let store = open_vault(&target).unwrap();
    assert_eq!(
        fs::read(
            store
                .object_path(&vault_manager_backup::format::hex_id(&fixture.object_id))
                .unwrap()
        )
        .unwrap(),
        fixture.object_bytes
    );
}

#[test]
fn wrong_password_is_rejected_and_restore_does_not_publish() {
    let dir = TestDir::new();
    let fixture = Fixture::new();
    let report = fixture.backup(&dir);
    assert!(matches!(
        verify_backup(&report.path, Some(BackupCredential::Password("wrong"))),
        Err(VaultError::ManagerWrongPassword)
    ));
    let target = dir.path().join("Wrong.pvmvault");
    let error = restore_backup_to(
        &report.path,
        BackupCredential::Password("wrong"),
        &target,
        &CancellationToken::default(),
    )
    .unwrap_err();
    assert!(matches!(error.source(), VaultError::ManagerWrongPassword));
    assert!(!target.exists());
}

#[test]
fn sha_tamper_truncation_and_append_are_rejected() {
    let dir = TestDir::new();
    let fixture = Fixture::new();
    let report = fixture.backup(&dir);
    let original = fs::read(&report.path).unwrap();
    let summary = inspect_backup(&report.path).unwrap();
    let first = &summary.entries[0];
    let payload = vault_manager_backup::format::HEADER_LEN + 2 + first.path.len() + 8 + 32;
    let mut tampered = original.clone();
    tampered[payload] ^= 1;
    fs::write(&report.path, &tampered).unwrap();
    assert!(matches!(
        verify_backup(&report.path, None),
        Err(VaultError::ManagerCorrupt)
    ));
    let target = dir.path().join("Tampered.pvmvault");
    assert!(
        restore_backup_to(
            &report.path,
            BackupCredential::Password(PASSWORD),
            &target,
            &CancellationToken::default()
        )
        .is_err()
    );
    assert!(!target.exists());

    fs::write(&report.path, &original[..original.len() - 1]).unwrap();
    assert!(verify_backup(&report.path, None).is_err());
    let mut appended = original;
    appended.push(0);
    fs::write(&report.path, appended).unwrap();
    assert!(verify_backup(&report.path, None).is_err());
}

#[test]
fn pvbk_vault_id_mismatch_requires_password_authentication() {
    let dir = TestDir::new();
    let fixture = Fixture::new();
    let report = fixture.backup(&dir);
    let mut bytes = fs::read(&report.path).unwrap();
    bytes[8] ^= 1;
    fs::write(&report.path, bytes).unwrap();
    assert!(verify_backup(&report.path, None).is_ok());
    assert!(matches!(
        verify_backup(&report.path, Some(BackupCredential::Password(PASSWORD))),
        Err(VaultError::ManagerCorrupt)
    ));
    let target = dir.path().join("CrossVault.pvmvault");
    assert!(
        restore_backup_to(
            &report.path,
            BackupCredential::Password(PASSWORD),
            &target,
            &CancellationToken::default()
        )
        .is_err()
    );
    assert!(!target.exists());
}

#[test]
fn cryptographic_tamper_with_valid_sha_fails_without_publication() {
    let dir = TestDir::new();
    let fixture = Fixture::new();
    let object_path = fixture
        .path
        .join("objects")
        .join("33")
        .join("33")
        .join(format!(
            "{}.pvo",
            vault_manager_backup::format::hex_id(&fixture.object_id)
        ));
    let mut object = fs::read(&object_path).unwrap();
    object[PVO1_HEADER_LEN] ^= 1;
    fs::write(object_path, object).unwrap();
    let report = fixture.backup(&dir);
    assert!(verify_backup(&report.path, None).is_ok());
    assert!(matches!(
        verify_backup(&report.path, Some(BackupCredential::Password(PASSWORD))),
        Err(VaultError::ManagerCorrupt)
    ));
    let target = dir.path().join("BadCrypto.pvmvault");
    let error = restore_backup_to(
        &report.path,
        BackupCredential::Password(PASSWORD),
        &target,
        &CancellationToken::default(),
    )
    .unwrap_err();
    assert!(!target.exists());
    if let Some(temp) = error.temporary_path() {
        let _ = fs::remove_dir_all(temp);
    }
}

#[test]
fn path_traversal_is_rejected_before_any_target_is_created() {
    let dir = TestDir::new();
    let backup = dir.path().join("traversal.pvbackup");
    fs::write(&backup, raw_backup("../escape", b"bad")).unwrap();
    assert!(matches!(
        verify_backup(&backup, None),
        Err(VaultError::ManagerPathNotAllowed)
    ));
    let target = dir.path().join("Traversal.pvmvault");
    let error = restore_backup_to(
        &backup,
        BackupCredential::Password(PASSWORD),
        &target,
        &CancellationToken::default(),
    )
    .unwrap_err();
    assert!(matches!(error.source(), VaultError::ManagerPathNotAllowed));
    assert!(!target.exists());
    assert!(!dir.path().join("escape").exists());
}

#[test]
fn existing_targets_are_never_overwritten() {
    let dir = TestDir::new();
    let fixture = Fixture::new();
    let report = fixture.backup(&dir);
    let target = dir.path().join("Existing.pvmvault");
    fs::create_dir(&target).unwrap();
    fs::write(target.join("marker"), b"keep").unwrap();
    let error = restore_backup_to(
        &report.path,
        BackupCredential::Password(PASSWORD),
        &target,
        &CancellationToken::default(),
    )
    .unwrap_err();
    assert!(matches!(error.source(), VaultError::ManagerTargetExists));
    assert_eq!(fs::read(target.join("marker")).unwrap(), b"keep");

    let destination = dir.path().join("existing.pvbackup");
    fs::write(&destination, b"keep backup").unwrap();
    let lock = ClosedVaultLock::acquire(&fixture.path).unwrap();
    let error = create_backup(
        &fixture.path,
        &destination,
        &lock,
        &CancellationToken::default(),
    )
    .unwrap_err();
    assert!(matches!(error.source(), VaultError::ManagerTargetExists));
    assert_eq!(fs::read(destination).unwrap(), b"keep backup");
}

#[test]
fn closed_lock_rejects_active_sessions_and_binds_the_source() {
    let dir = TestDir::new();
    let fixture = Fixture::new();
    let active = ExclusiveLock::acquire(fixture.path.join(".lock").as_path()).unwrap();
    assert!(matches!(
        ClosedVaultLock::acquire(&fixture.path),
        Err(VaultError::ManagerLockConflict)
    ));
    drop(active);

    let other = Fixture::new();
    let wrong_source_lock = ClosedVaultLock::acquire(&other.path).unwrap();
    let error = create_backup(
        &fixture.path,
        &dir.path().join("wrong-source.pvbackup"),
        &wrong_source_lock,
        &CancellationToken::default(),
    )
    .unwrap_err();
    assert!(matches!(error.source(), VaultError::ManagerPathNotAllowed));
    assert!(!dir.path().join("wrong-source.pvbackup").exists());
}

#[test]
fn cancellation_cleans_staging_and_does_not_publish() {
    let dir = TestDir::new();
    let fixture = Fixture::new();
    let destination = dir.path().join("cancelled.pvbackup");
    let cancel = CancellationToken::default();
    cancel.cancel();
    let lock = ClosedVaultLock::acquire(&fixture.path).unwrap();
    let error = create_backup(&fixture.path, &destination, &lock, &cancel).unwrap_err();
    assert!(matches!(error.source(), VaultError::Cancelled));
    assert!(!destination.exists());
    assert!(fs::read_dir(dir.path()).unwrap().all(|entry| {
        !entry
            .unwrap()
            .file_name()
            .to_string_lossy()
            .starts_with(".pvbackup-")
    }));
}

#[test]
fn junction_in_source_is_rejected() {
    let dir = TestDir::new();
    let fixture = Fixture::new();
    let outside = TestDir::new();
    let junction = fixture.path.join("objects").join("junction");
    let status = std::process::Command::new("cmd")
        .args(["/D", "/C", "mklink", "/J"])
        .arg(&junction)
        .arg(outside.path())
        .status()
        .unwrap();
    assert!(status.success());
    let lock = ClosedVaultLock::acquire(&fixture.path).unwrap();
    let error = create_backup(
        &fixture.path,
        &dir.path().join("junction.pvbackup"),
        &lock,
        &CancellationToken::default(),
    )
    .unwrap_err();
    assert!(matches!(error.source(), VaultError::ManagerPathNotAllowed));
    assert!(!dir.path().join("junction.pvbackup").exists());
}

fn raw_backup(path: &str, data: &[u8]) -> Vec<u8> {
    let mut bytes = Vec::new();
    bytes.extend_from_slice(b"PVBK");
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&0u16.to_le_bytes());
    bytes.extend_from_slice(&[0u8; 16]);
    bytes.extend_from_slice(&1i64.to_le_bytes());
    bytes.extend_from_slice(&1u64.to_le_bytes());
    bytes.extend_from_slice(&(data.len() as u64).to_le_bytes());
    bytes.extend_from_slice(&(path.len() as u16).to_le_bytes());
    bytes.extend_from_slice(path.as_bytes());
    bytes.extend_from_slice(&(data.len() as u64).to_le_bytes());
    bytes.extend_from_slice(&Sha256::digest(data));
    bytes.extend_from_slice(data);
    bytes.extend_from_slice(b"PVBKEND1");
    bytes.extend_from_slice(&1u64.to_le_bytes());
    bytes.extend_from_slice(&(data.len() as u64).to_le_bytes());
    bytes
}
