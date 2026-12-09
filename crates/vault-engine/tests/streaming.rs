#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::fs;
use std::io::{self, Cursor, Read};
use std::path::{Path, PathBuf};

use secrecy::SecretString;
use vault_engine::{
    CancellationToken, EncryptRequest, FilenameMode, ProgressStage, PvltReader, decrypt_file,
    encrypt_file, encrypt_stream, preflight_decrypt,
};
use vault_io::{CleanupJournal, pending_temp_files};
use vault_security::VaultError;

struct TestDir(PathBuf);

impl TestDir {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "pvlt-stream-test-{}",
            vault_crypto::random_hex::<16>().unwrap()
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
    CleanupJournal::open(dir.path().join("cleanup.journal")).unwrap()
}

fn password() -> SecretString {
    SecretString::from("Stream🔐")
}

fn encrypt_bytes(dir: &TestDir, name: &str, bytes: &[u8]) -> PathBuf {
    encrypt_stream(
        Cursor::new(bytes),
        name,
        bytes.len() as u64,
        dir.path(),
        password(),
        &journal(dir),
        name,
        |_| {},
        &CancellationToken::default(),
    )
    .unwrap()
}

fn read_stream(container: &Path, cancel: &CancellationToken) -> io::Result<Vec<u8>> {
    let mut reader = PvltReader::open(container, password(), None, |_| {}, cancel).unwrap();
    let mut plaintext = Vec::new();
    let mut buffer = [0u8; 17_123];
    loop {
        let count = reader.read(&mut buffer).unwrap();
        if count == 0 {
            break;
        }
        plaintext.extend_from_slice(&buffer[..count]);
    }
    Ok(plaintext)
}

#[test]
fn stream_roundtrip_handles_empty_small_and_multiple_chunks() {
    for (name, size) in [
        ("empty.bin", 0usize),
        ("small.bin", 1_024),
        ("multi.bin", 2 * 4 * 1024 * 1024 + 123),
    ] {
        let dir = TestDir::new();
        let plaintext: Vec<u8> = (0..size).map(|index| (index % 251) as u8).collect();
        let container = encrypt_bytes(&dir, name, &plaintext);
        let mut reader = PvltReader::open(
            &container,
            password(),
            None,
            |_| {},
            &CancellationToken::default(),
        )
        .unwrap();
        assert_eq!(reader.filename(), name);
        assert_eq!(reader.plaintext_len(), size as u64);
        assert_eq!(reader.read_to_end(&mut Vec::new()).unwrap(), size);
        assert_eq!(
            read_stream(&container, &CancellationToken::default()).unwrap(),
            plaintext
        );
        assert_eq!(reader.read(&mut [0u8; 1]).unwrap(), 0);

        let restored_dir = dir.path().join("restored");
        fs::create_dir(&restored_dir).unwrap();
        let restored = decrypt_file(
            preflight_decrypt(
                &container,
                password(),
                None,
                |_| {},
                &CancellationToken::default(),
            )
            .unwrap(),
            &restored_dir,
            &journal(&dir),
            "restore",
            |_| {},
            &CancellationToken::default(),
        )
        .unwrap();
        assert_eq!(fs::read(restored).unwrap(), plaintext);
        assert!(pending_temp_files(&journal(&dir)).unwrap().is_empty());
    }
}

#[test]
fn encrypt_file_and_stream_produce_interoperable_containers() {
    let dir = TestDir::new();
    let plaintext = vec![0xa5; 4 * 1024 * 1024 + 77];
    let source = dir.path().join("shared.bin");
    fs::write(&source, &plaintext).unwrap();
    let output_dir = dir.path().join("file");
    fs::create_dir(&output_dir).unwrap();
    let file_container = encrypt_file(
        EncryptRequest {
            input_path: source,
            output_directory: output_dir.clone(),
            filename_mode: FilenameMode::PreserveOriginal,
            password: password(),
        },
        &journal(&dir),
        "file",
        |_| {},
        &CancellationToken::default(),
    )
    .unwrap();
    let stream_container = encrypt_bytes(&dir, "shared.bin", &plaintext);
    assert_eq!(
        read_stream(&file_container, &CancellationToken::default()).unwrap(),
        plaintext
    );
    assert_eq!(
        read_stream(&stream_container, &CancellationToken::default()).unwrap(),
        plaintext
    );
}

#[test]
fn golden_vectors_match_existing_decrypt_file_output() {
    let dir = TestDir::new();
    for (name, secret, expected_name, expected_size) in [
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
        let container = dir.path().join(format!("{name}.pvault"));
        fs::write(&container, source).unwrap();
        let restored_dir = dir.path().join(name);
        fs::create_dir(&restored_dir).unwrap();
        let restored = decrypt_file(
            preflight_decrypt(
                &container,
                SecretString::from(secret),
                None,
                |_| {},
                &CancellationToken::default(),
            )
            .unwrap(),
            &restored_dir,
            &journal(&dir),
            name,
            |_| {},
            &CancellationToken::default(),
        )
        .unwrap();
        let mut reader = PvltReader::open(
            &container,
            SecretString::from(secret),
            None,
            |_| {},
            &CancellationToken::default(),
        )
        .unwrap();
        assert_eq!(reader.filename(), expected_name);
        assert_eq!(reader.plaintext_len(), expected_size as u64);
        let mut streamed = Vec::new();
        reader.read_to_end(&mut streamed).unwrap();
        assert_eq!(streamed, fs::read(restored).unwrap());
    }
}

#[test]
fn wrong_password_is_rejected_before_streaming() {
    let dir = TestDir::new();
    let container = encrypt_bytes(&dir, "secret.bin", b"private payload");
    assert!(matches!(
        PvltReader::open(
            &container,
            SecretString::from("Wrong🔐"),
            None,
            |_| {},
            &CancellationToken::default()
        ),
        Err(VaultError::PasswordOrIntegrityFailure)
    ));
}

#[test]
fn truncation_and_chunk_tamper_fail_without_plaintext_output_files() {
    let dir = TestDir::new();
    let plaintext = vec![0x5a; 4 * 1024 * 1024 + 31];
    let container = encrypt_bytes(&dir, "secret.bin", &plaintext);
    let bytes = fs::read(&container).unwrap();
    let truncated = dir.path().join("truncated.pvault");
    fs::write(&truncated, &bytes[..bytes.len() - 1]).unwrap();
    assert!(matches!(
        PvltReader::open(
            &truncated,
            password(),
            None,
            |_| {},
            &CancellationToken::default()
        ),
        Err(VaultError::MalformedContainer)
    ));

    let mut tampered_bytes = bytes.clone();
    let header_len = u32::from_be_bytes(tampered_bytes[6..10].try_into().unwrap()) as usize;
    tampered_bytes[header_len + 4 * 1024 * 1024 + 16] ^= 1;
    let tampered = dir.path().join("tampered.pvault");
    fs::write(&tampered, tampered_bytes).unwrap();
    let mut reader = PvltReader::open(
        &tampered,
        password(),
        None,
        |_| {},
        &CancellationToken::default(),
    )
    .unwrap();
    let mut first = vec![0u8; 128];
    assert_eq!(reader.read(&mut first).unwrap(), first.len());
    let mut rest_of_chunk = vec![0u8; 4 * 1024 * 1024 - first.len()];
    reader.read_exact(&mut rest_of_chunk).unwrap();
    let error = reader.read(&mut first).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::InvalidData);
    assert_eq!(fs::read(&container).unwrap(), bytes);
    assert!(fs::read(dir.path().join("secret.bin")).is_err());
}

#[test]
fn source_length_mismatches_do_not_publish() {
    let dir = TestDir::new();
    for (declared, actual) in [(10usize, 4usize), (4, 10)] {
        let result = encrypt_stream(
            Cursor::new(vec![0x33; actual]),
            "mismatch.bin",
            declared as u64,
            dir.path(),
            password(),
            &journal(&dir),
            "mismatch",
            |_| {},
            &CancellationToken::default(),
        );
        assert!(matches!(
            result,
            Err(VaultError::Io(error)) if error.kind() == io::ErrorKind::InvalidData
        ));
        assert!(!dir.path().join("mismatch.bin.pvault").exists());
        assert!(pending_temp_files(&journal(&dir)).unwrap().is_empty());
    }
}

#[test]
fn cancellation_is_observed_per_chunk_in_both_directions() {
    let dir = TestDir::new();
    let plaintext = vec![0x7c; 2 * 4 * 1024 * 1024 + 9];
    let cancel = CancellationToken::default();
    let callback_cancel = cancel.clone();
    let result = encrypt_stream(
        Cursor::new(&plaintext),
        "cancel.bin",
        plaintext.len() as u64,
        dir.path(),
        password(),
        &journal(&dir),
        "encrypt-cancel",
        |progress| {
            if progress.stage == ProgressStage::Encrypting && progress.processed_bytes > 0 {
                callback_cancel.cancel();
            }
        },
        &cancel,
    );
    assert!(matches!(result, Err(VaultError::Cancelled)));
    assert!(!dir.path().join("cancel.bin.pvault").exists());
    assert!(pending_temp_files(&journal(&dir)).unwrap().is_empty());

    let container = encrypt_bytes(&dir, "read.bin", &plaintext);
    let cancel = CancellationToken::default();
    let callback_cancel = cancel.clone();
    let mut reader = PvltReader::open(
        &container,
        password(),
        None,
        move |progress| {
            if progress.stage == ProgressStage::Decrypting && progress.processed_bytes > 0 {
                callback_cancel.cancel();
            }
        },
        &cancel,
    )
    .unwrap();
    let mut buffer = [0u8; 128];
    assert_eq!(reader.read(&mut buffer).unwrap(), buffer.len());
    let mut rest_of_chunk = vec![0u8; 4 * 1024 * 1024 - buffer.len()];
    reader.read_exact(&mut rest_of_chunk).unwrap();
    assert_eq!(
        reader.read(&mut buffer).unwrap_err().kind(),
        io::ErrorKind::Interrupted
    );
}
