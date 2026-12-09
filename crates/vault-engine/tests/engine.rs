#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::fs::{self, File};
use std::path::{Path, PathBuf};

use secrecy::{ExposeSecret, SecretString};
use vault_crypto::KdfParams;
use vault_engine::{
    CancellationToken, EncryptRequest, ProgressStage, decrypt_file, decrypt_file_as, encrypt_file,
    preflight_decrypt, verify_container,
};
use vault_io::{CleanupJournal, FilenameMode, pending_temp_files};
use vault_security::VaultError;

struct TestDir(PathBuf);

impl TestDir {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "pvlt-engine-test-{}",
            hex(&vault_crypto::random_array::<16>().unwrap())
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

fn journal(dir: &TestDir) -> CleanupJournal {
    CleanupJournal::open(dir.path().join("cleanup.bin")).unwrap()
}

fn write_input(dir: &TestDir, name: &str, bytes: &[u8]) -> PathBuf {
    let path = dir.path().join(name);
    fs::write(&path, bytes).unwrap();
    path
}

fn restore_dir(dir: &TestDir, name: &str) -> PathBuf {
    let path = dir.path().join(name);
    fs::create_dir(&path).unwrap();
    path
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn encrypt(input: &Path, dir: &TestDir, password: &str, task_id: &str) -> PathBuf {
    encrypt_file(
        EncryptRequest {
            input_path: input.to_owned(),
            output_directory: dir.path().to_owned(),
            filename_mode: FilenameMode::PreserveOriginal,
            password: SecretString::from(password),
        },
        &journal(dir),
        task_id,
        |_| {},
        &CancellationToken::default(),
    )
    .unwrap()
}

#[test]
fn roundtrip_empty_small_and_multi_chunk_files() {
    for (name, size) in [
        ("empty.bin", 0usize),
        ("small.bin", 1_024),
        ("multi.bin", 2 * 4 * 1024 * 1024 + 123),
    ] {
        let dir = TestDir::new();
        let plaintext: Vec<u8> = (0..size).map(|index| (index % 251) as u8).collect();
        let input = write_input(&dir, name, &plaintext);
        let container = encrypt(&input, &dir, "Round🔐", name);
        assert_eq!(fs::read(&input).unwrap(), plaintext);
        verify_container(
            &container,
            SecretString::from("Round🔐"),
            None,
            |_| {},
            &CancellationToken::default(),
        )
        .unwrap();
        let preflight = preflight_decrypt(
            &container,
            SecretString::from("Round🔐"),
            None,
            |_| {},
            &CancellationToken::default(),
        )
        .unwrap();
        assert_eq!(preflight.filename(), name);
        let output_dir = restore_dir(&dir, "restored");
        let restored = decrypt_file(
            preflight,
            &output_dir,
            &journal(&dir),
            "decrypt",
            |_| {},
            &CancellationToken::default(),
        )
        .unwrap();
        assert_eq!(restored, output_dir.join(name));
        assert_eq!(fs::read(&restored).unwrap(), plaintext);
        assert!(pending_temp_files(&journal(&dir)).unwrap().is_empty());
    }
}

#[test]
fn independent_golden_containers_decrypt_with_engine() {
    let dir = TestDir::new();
    for (name, password, expected_name, expected_size) in [
        ("empty", "Empty🔐", "empty.bin", 0usize),
        ("small", "Small🔐", "秘密🔐.txt", 1_024usize),
        ("multi", "Multi🔐", "movie.bin", 2 * 4 * 1024 * 1024 + 123),
    ] {
        let source = match name {
            "empty" => include_bytes!("../../vault-testkit/vectors/empty.pvault").as_slice(),
            "small" => include_bytes!("../../vault-testkit/vectors/small.pvault").as_slice(),
            "multi" => include_bytes!("../../vault-testkit/vectors/multi.pvault").as_slice(),
            _ => unreachable!(),
        };
        let container = write_input(&dir, &format!("{name}.pvault"), source);
        let preflight = preflight_decrypt(
            &container,
            SecretString::from(password),
            None,
            |_| {},
            &CancellationToken::default(),
        )
        .unwrap();
        assert_eq!(preflight.filename(), expected_name);
        assert_eq!(preflight.original_file_length(), expected_size as u64);
        let output = decrypt_file(
            preflight,
            dir.path(),
            &journal(&dir),
            name,
            |_| {},
            &CancellationToken::default(),
        )
        .unwrap();
        assert_eq!(fs::metadata(&output).unwrap().len(), expected_size as u64);
        fs::remove_file(&output).unwrap();
    }
}

#[test]
fn above_default_kdf_requires_exact_confirmation_before_derivation() {
    let dir = TestDir::new();
    let input = write_input(&dir, "secret.bin", b"private payload");
    let container = encrypt(&input, &dir, "Correct🔐", "encrypt");
    let mut bytes = fs::read(&container).unwrap();
    bytes[14..18].copy_from_slice(&131_072u32.to_be_bytes());
    let container = write_input(&dir, "high-kdf.pvault", &bytes);
    let password = || SecretString::from("Correct🔐");

    assert!(matches!(
        preflight_decrypt(
            &container,
            password(),
            None,
            |_| {},
            &CancellationToken::default()
        ),
        Err(VaultError::KdfConfirmationRequired)
    ));
    assert!(matches!(
        verify_container(
            &container,
            password(),
            None,
            |_| {},
            &CancellationToken::default()
        ),
        Err(VaultError::KdfConfirmationRequired)
    ));
    assert!(matches!(
        preflight_decrypt(
            &container,
            password(),
            Some(KdfParams {
                memory_kib: 65_536,
                iterations: 3,
                parallelism: 1
            }),
            |_| {},
            &CancellationToken::default(),
        ),
        Err(VaultError::KdfConfirmationRequired)
    ));
    assert!(matches!(
        preflight_decrypt(
            &container,
            password(),
            Some(KdfParams {
                memory_kib: 131_072,
                iterations: 3,
                parallelism: 1
            }),
            |_| {},
            &CancellationToken::default(),
        ),
        Err(VaultError::PasswordOrIntegrityFailure)
    ));
    assert_eq!(fs::read(&input).unwrap(), b"private payload");
}

#[test]
fn wrong_password_and_tampered_chunk_never_publish_plaintext() {
    let dir = TestDir::new();
    let input = write_input(&dir, "secret.bin", b"private payload");
    let container = encrypt(&input, &dir, "Correct🔐", "encrypt");
    assert!(matches!(
        preflight_decrypt(
            &container,
            SecretString::from("Wrong🔐"),
            None,
            |_| {},
            &CancellationToken::default(),
        ),
        Err(VaultError::PasswordOrIntegrityFailure)
    ));

    let mut bytes = fs::read(&container).unwrap();
    let header_len = u32::from_be_bytes(bytes[6..10].try_into().unwrap()) as usize;
    bytes[header_len] ^= 1;
    let tampered = write_input(&dir, "tampered.pvault", &bytes);
    let preflight = preflight_decrypt(
        &tampered,
        SecretString::from("Correct🔐"),
        None,
        |_| {},
        &CancellationToken::default(),
    )
    .unwrap();
    let output_dir = restore_dir(&dir, "restored");
    assert!(
        decrypt_file(
            preflight,
            &output_dir,
            &journal(&dir),
            "tampered",
            |_| {},
            &CancellationToken::default(),
        )
        .is_err()
    );
    assert!(fs::read(&container).is_ok());
    assert_eq!(fs::read(&input).unwrap(), b"private payload");
    assert!(!output_dir.join("secret.bin").exists());
    assert!(pending_temp_files(&journal(&dir)).unwrap().is_empty());
}

#[test]
fn existing_restore_target_is_not_overwritten() {
    let dir = TestDir::new();
    let input = write_input(&dir, "secret.bin", b"private payload");
    let container = encrypt(&input, &dir, "Correct🔐", "encrypt");
    fs::write(dir.path().join("secret.bin"), b"user data").unwrap();
    let preflight = preflight_decrypt(
        &container,
        SecretString::from("Correct🔐"),
        None,
        |_| {},
        &CancellationToken::default(),
    )
    .unwrap();
    assert!(
        decrypt_file(
            preflight,
            dir.path(),
            &journal(&dir),
            "decrypt",
            |_| {},
            &CancellationToken::default(),
        )
        .is_err()
    );
    assert_eq!(
        fs::read(dir.path().join("secret.bin")).unwrap(),
        b"user data"
    );
    assert!(pending_temp_files(&journal(&dir)).unwrap().is_empty());
}

#[test]
fn explicit_restore_name_resolves_conflict_without_replacing_original() {
    let dir = TestDir::new();
    let input = write_input(&dir, "secret.bin", b"private payload");
    let container = encrypt(&input, &dir, "Correct🔐", "encrypt");
    fs::write(dir.path().join("secret.bin"), b"user data").unwrap();
    let preflight = preflight_decrypt(
        &container,
        SecretString::from("Correct🔐"),
        None,
        |_| {},
        &CancellationToken::default(),
    )
    .unwrap();

    let restored = decrypt_file_as(
        preflight,
        dir.path(),
        Some("renamed.bin".to_owned()),
        &journal(&dir),
        "rename",
        |_| {},
        &CancellationToken::default(),
    )
    .unwrap();

    assert_eq!(restored, dir.path().join("renamed.bin"));
    assert_eq!(fs::read(&restored).unwrap(), b"private payload");
    assert_eq!(
        fs::read(dir.path().join("secret.bin")).unwrap(),
        b"user data"
    );
}

#[test]
fn cancellation_during_streaming_cleans_temp_and_allows_fresh_retry() {
    let dir = TestDir::new();
    let input = write_input(&dir, "large.bin", &vec![0x5a; 2 * 4 * 1024 * 1024 + 123]);
    let cancel = CancellationToken::default();
    let callback_cancel = cancel.clone();
    let cleanup_journal = journal(&dir);
    let result = encrypt_file(
        EncryptRequest {
            input_path: input.clone(),
            output_directory: dir.path().to_owned(),
            filename_mode: FilenameMode::PreserveOriginal,
            password: SecretString::from("Correct🔐"),
        },
        &cleanup_journal,
        "cancel",
        |progress| {
            if progress.stage == ProgressStage::Encrypting && progress.processed_bytes > 0 {
                callback_cancel.cancel();
            }
        },
        &cancel,
    );
    assert!(matches!(result, Err(VaultError::Cancelled)));
    assert!(!dir.path().join("large.bin.pvault").exists());
    assert!(pending_temp_files(&journal(&dir)).unwrap().is_empty());

    let retry = encrypt(&input, &dir, "Correct🔐", "retry");
    assert!(retry.exists());
    assert!(pending_temp_files(&journal(&dir)).unwrap().is_empty());
}

#[test]
fn cancellation_at_publishing_prevents_final_output() {
    let dir = TestDir::new();
    let input = write_input(&dir, "secret.bin", b"private payload");
    let cancel = CancellationToken::default();
    let callback_cancel = cancel.clone();
    let result = encrypt_file(
        EncryptRequest {
            input_path: input,
            output_directory: dir.path().to_owned(),
            filename_mode: FilenameMode::PreserveOriginal,
            password: SecretString::from("Correct🔐"),
        },
        &journal(&dir),
        "publish-cancel",
        |progress| {
            if progress.stage == ProgressStage::Publishing {
                callback_cancel.cancel();
            }
        },
        &cancel,
    );
    assert!(matches!(result, Err(VaultError::Cancelled)));
    assert!(!dir.path().join("secret.bin.pvault").exists());
    assert!(pending_temp_files(&journal(&dir)).unwrap().is_empty());
}

#[test]
fn repeated_encryption_uses_fresh_container_bytes() {
    let dir = TestDir::new();
    let input = write_input(&dir, "same.bin", b"same plaintext");
    let first = encrypt(&input, &dir, "Correct🔐", "first");
    let first_bytes = fs::read(&first).unwrap();
    fs::remove_file(&first).unwrap();
    let second = encrypt(&input, &dir, "Correct🔐", "second");
    assert_ne!(first_bytes, fs::read(&second).unwrap());
}

#[test]
fn preflight_retained_handle_is_not_redirected_by_path_replacement() {
    let dir = TestDir::new();
    let input = write_input(&dir, "secret.bin", b"original payload");
    let container = encrypt(&input, &dir, "Correct🔐", "encrypt");
    let preflight = preflight_decrypt(
        &container,
        SecretString::from("Correct🔐"),
        None,
        |_| {},
        &CancellationToken::default(),
    )
    .unwrap();
    assert!(fs::remove_file(&container).is_err());
    assert!(fs::write(&container, b"malicious replacement").is_err());
    let output_dir = restore_dir(&dir, "restored");
    let output = decrypt_file(
        preflight,
        &output_dir,
        &journal(&dir),
        "decrypt",
        |_| {},
        &CancellationToken::default(),
    )
    .unwrap();
    assert_eq!(fs::read(&output).unwrap(), b"original payload");
}

#[test]
fn preflight_denies_in_place_source_mutation() {
    let dir = TestDir::new();
    let input = write_input(&dir, "secret.bin", b"original payload");
    let container = encrypt(&input, &dir, "Correct🔐", "encrypt");
    let preflight = preflight_decrypt(
        &container,
        SecretString::from("Correct🔐"),
        None,
        |_| {},
        &CancellationToken::default(),
    )
    .unwrap();
    assert!(File::options().write(true).open(&container).is_err());
    let output_dir = restore_dir(&dir, "restored");
    let output = decrypt_file(
        preflight,
        &output_dir,
        &journal(&dir),
        "decrypt",
        |_| {},
        &CancellationToken::default(),
    )
    .unwrap();
    assert_eq!(fs::read(output).unwrap(), b"original payload");
    assert!(pending_temp_files(&journal(&dir)).unwrap().is_empty());
}

#[test]
fn secret_key_debug_is_redacted() {
    let key = vault_crypto::generate_dek().unwrap();
    assert!(format!("{key:?}").contains("[REDACTED]"));
    assert_eq!(key.expose_secret().len(), 32);
}
