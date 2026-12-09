#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::fs;
use std::path::{Path, PathBuf};

use vault_crypto::random_array;
use vault_io::{
    CleanupJournal, FilenameMode, TempFile, cleanup_confirmed, output_filename, pending_temp_files,
    safe_restore_filename,
};

struct TestDir(PathBuf);

impl TestDir {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "pvlt-io-test-{}",
            hex(&random_array::<16>().unwrap())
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

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[test]
fn restore_filename_rejects_windows_unsafe_names() {
    let id = [0xab; 16];
    for name in [
        "",
        ".",
        "..",
        "../x",
        "a/b",
        "a\\b",
        "CON",
        "con.txt",
        "LPT9.bin",
        "COM¹.txt",
        "LPT²",
        "CON .txt",
        "trail.",
        "trail ",
        "bad:name",
    ] {
        assert_eq!(
            safe_restore_filename(name, &id),
            format!("decrypted_{}.bin", hex(&id))
        );
    }
    assert_eq!(safe_restore_filename("秘密🔐.txt", &id), "秘密🔐.txt");
}

#[test]
fn output_filename_modes_are_safe_and_distinct() {
    let original = std::ffi::OsStr::new("movie.mp4");
    assert_eq!(
        output_filename(original, FilenameMode::PreserveOriginal).unwrap(),
        PathBuf::from("movie.mp4.pvault")
    );
    let first = output_filename(original, FilenameMode::Random).unwrap();
    let second = output_filename(original, FilenameMode::Random).unwrap();
    assert_ne!(first, second);
    assert_eq!(first.extension().unwrap(), "pvault");
}

#[test]
fn temp_file_publishes_without_overwrite_and_cleans_journal() {
    let dir = TestDir::new();
    let journal = CleanupJournal::open(dir.path().join("cleanup.bin")).unwrap();
    let target = dir.path().join("result.bin");
    let mut temp = TempFile::create(dir.path(), &journal, "task-1").unwrap();
    let temp_path = temp.path().to_owned();
    assert!(temp_path.exists());
    assert_eq!(pending_temp_files(&journal).unwrap().len(), 1);
    std::io::Write::write_all(&mut temp, b"authenticated data").unwrap();
    temp.publish(&target, &vault_security::CancellationToken::default())
        .unwrap();
    assert_eq!(fs::read(&target).unwrap(), b"authenticated data");
    assert!(!temp_path.exists());
    assert!(pending_temp_files(&journal).unwrap().is_empty());
}

#[test]
fn existing_target_is_never_replaced_and_temp_is_cleaned() {
    let dir = TestDir::new();
    let journal = CleanupJournal::open(dir.path().join("cleanup.bin")).unwrap();
    let target = dir.path().join("result.bin");
    fs::write(&target, b"user data").unwrap();
    let mut temp = TempFile::create(dir.path(), &journal, "task-2").unwrap();
    let temp_path = temp.path().to_owned();
    std::io::Write::write_all(&mut temp, b"new data").unwrap();
    assert!(
        temp.publish(&target, &vault_security::CancellationToken::default())
            .is_err()
    );
    assert_eq!(fs::read(&target).unwrap(), b"user data");
    assert!(!temp_path.exists());
    assert!(pending_temp_files(&journal).unwrap().is_empty());
}

fn create_owned_file(path: &Path, contents: &[u8]) {
    let directory = path.parent().unwrap();
    let journal = CleanupJournal::open(directory.join("fixture-cleanup.bin")).unwrap();
    let mut temp = TempFile::create(directory, &journal, "fixture").unwrap();
    std::io::Write::write_all(&mut temp, contents).unwrap();
    temp.publish(path, &vault_security::CancellationToken::default())
        .unwrap();
}

#[test]
fn cleanup_requires_exact_registered_temp_names() {
    let dir = TestDir::new();
    let journal = CleanupJournal::open(dir.path().join("cleanup.bin")).unwrap();
    let valid_name = format!(".pvault-tmp-{}.tmp", "0123456789abcdef0123456789abcdef");
    let invalid_names = [
        ".pvault-tmp-0123456789abcdef0123456789abcde.tmp",
        ".pvault-tmp-0123456789abcdef0123456789abcdef0.tmp",
        ".pvault-tmp-0123456789ABCDEF0123456789ABCDE0.tmp",
        ".pvault-tmp-0123456789abcdef0123456789abcdeg.tmp",
        ".pvault-tmp-0123456789abcdef0123456789abcdef.tmp.extra",
        "prefix-.pvault-tmp-0123456789abcdef0123456789abcdef.tmp",
        ".pvault-tmp-0123456789abcdef0123456789abcdef",
    ];
    let mut entries = Vec::new();
    for (index, name) in invalid_names.into_iter().enumerate() {
        let path = dir.path().join(name);
        create_owned_file(&path, b"keep");
        let entry = vault_io::JournalEntry {
            task_id: format!("invalid-{index}"),
            path,
        };
        journal.register(&entry.task_id, &entry.path).unwrap();
        entries.push(entry);
    }
    let valid_path = dir.path().join(valid_name);
    create_owned_file(&valid_path, b"remove");
    let valid = vault_io::JournalEntry {
        task_id: "valid".to_owned(),
        path: valid_path.clone(),
    };
    journal.register(&valid.task_id, &valid.path).unwrap();
    entries.push(valid.clone());

    assert_eq!(pending_temp_files(&journal).unwrap(), vec![valid.clone()]);
    let remaining = cleanup_confirmed(&journal, &entries).unwrap();
    assert_eq!(remaining, entries[..entries.len() - 1]);
    for entry in &remaining {
        assert_eq!(fs::read(&entry.path).unwrap(), b"keep");
    }
    assert!(!valid_path.exists());
    assert!(pending_temp_files(&journal).unwrap().is_empty());
}

#[test]
fn cleanup_rejects_unregistered_and_non_regular_paths() {
    let dir = TestDir::new();
    let journal = CleanupJournal::open(dir.path().join("cleanup.bin")).unwrap();
    let unregistered = vault_io::JournalEntry {
        task_id: "unregistered".to_owned(),
        path: dir.path().join(format!(
            ".pvault-tmp-{}.tmp",
            "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
        )),
    };
    create_owned_file(&unregistered.path, b"keep");
    let directory = vault_io::JournalEntry {
        task_id: "directory".to_owned(),
        path: dir.path().join(format!(
            ".pvault-tmp-{}.tmp",
            "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"
        )),
    };
    fs::create_dir(&directory.path).unwrap();
    journal
        .register(&directory.task_id, &directory.path)
        .unwrap();
    let entries = [unregistered.clone(), directory.clone()];
    assert_eq!(cleanup_confirmed(&journal, &entries).unwrap(), entries);
    assert_eq!(fs::read(&unregistered.path).unwrap(), b"keep");
    assert!(directory.path.is_dir());
    assert!(pending_temp_files(&journal).unwrap().is_empty());
}

fn create_junction(link: &Path, target: &Path) -> std::io::Result<()> {
    let status = std::process::Command::new("cmd")
        .args(["/D", "/C", "mklink", "/J"])
        .arg(link)
        .arg(target)
        .status()?;
    if status.success() {
        Ok(())
    } else {
        Err(std::io::Error::other("mklink /J failed"))
    }
}

#[test]
fn source_open_rejects_reparse_point() {
    let dir = TestDir::new();
    let outside = TestDir::new();
    let link = dir.path().join("source-junction");
    create_junction(&link, outside.path()).unwrap();

    assert!(vault_io::open_source_file(link.as_os_str()).is_err());
}

#[test]
fn source_open_rejects_ancestor_reparse_point() {
    let dir = TestDir::new();
    let outside = TestDir::new();
    let source = outside.path().join("source.bin");
    fs::write(&source, b"source").unwrap();
    let link = dir.path().join("ancestor-junction");
    create_junction(&link, outside.path()).unwrap();

    assert!(vault_io::open_source_file(link.join("source.bin").as_os_str()).is_err());
    assert_eq!(fs::read(&source).unwrap(), b"source");
}

#[test]
fn temp_creation_rejects_reparse_output_and_traversal() {
    let dir = TestDir::new();
    let outside = TestDir::new();
    let nested = outside.path().join("nested");
    fs::create_dir(&nested).unwrap();
    let link = dir.path().join("junction");
    create_junction(&link, &nested).unwrap();
    let journal = CleanupJournal::open(dir.path().join("cleanup.bin")).unwrap();

    assert!(TempFile::create(&link, &journal, "junction").is_err());
    assert!(TempFile::create(&link.join("nested"), &journal, "traversal").is_err());
    assert!(fs::read_dir(&nested).unwrap().all(|entry| {
        !entry
            .unwrap()
            .file_name()
            .to_string_lossy()
            .starts_with(".pvault-tmp-")
    }));
    assert!(pending_temp_files(&journal).unwrap().is_empty());
}

#[test]
fn publication_rejects_reparse_target_parent() {
    let dir = TestDir::new();
    let outside = TestDir::new();
    let link = dir.path().join("junction");
    create_junction(&link, outside.path()).unwrap();
    let journal = CleanupJournal::open(dir.path().join("cleanup.bin")).unwrap();
    let mut temp = TempFile::create(dir.path(), &journal, "target-junction").unwrap();
    let temp_path = temp.path().to_owned();
    std::io::Write::write_all(&mut temp, b"data").unwrap();
    assert!(
        temp.publish(
            &link.join("result.bin"),
            &vault_security::CancellationToken::default()
        )
        .is_err()
    );
    assert!(!outside.path().join("result.bin").exists());
    assert!(!temp_path.exists());
    assert!(pending_temp_files(&journal).unwrap().is_empty());
}

#[test]
fn cleanup_rejects_reparse_temp_path() {
    let dir = TestDir::new();
    let outside = TestDir::new();
    let victim = outside.path().join("victim.bin");
    fs::write(&victim, b"keep").unwrap();
    let link = dir.path().join(format!(
        ".pvault-tmp-{}.tmp",
        "cccccccccccccccccccccccccccccccc"
    ));
    create_junction(&link, outside.path()).unwrap();
    let journal = CleanupJournal::open(dir.path().join("cleanup.bin")).unwrap();
    let entry = vault_io::JournalEntry {
        task_id: "reparse-temp".to_owned(),
        path: link.clone(),
    };
    journal.register(&entry.task_id, &entry.path).unwrap();
    assert!(pending_temp_files(&journal).unwrap().is_empty());
    assert_eq!(
        cleanup_confirmed(&journal, std::slice::from_ref(&entry)).unwrap(),
        [entry]
    );
    assert_eq!(fs::read(&victim).unwrap(), b"keep");
    assert!(link.is_dir());
}

#[test]
fn cancelled_publication_never_creates_target_and_cleans_temp() {
    let dir = TestDir::new();
    let journal = CleanupJournal::open(dir.path().join("cleanup.bin")).unwrap();
    let target = dir.path().join("result.bin");
    let mut temp = TempFile::create(dir.path(), &journal, "task-cancel").unwrap();
    let temp_path = temp.path().to_owned();
    std::io::Write::write_all(&mut temp, b"data").unwrap();
    let cancel = vault_security::CancellationToken::default();
    cancel.cancel();
    assert!(matches!(
        temp.publish(&target, &cancel),
        Err(vault_security::VaultError::Cancelled)
    ));
    assert!(!target.exists());
    assert!(!temp_path.exists());
    assert!(pending_temp_files(&journal).unwrap().is_empty());
}

#[test]
fn cleanup_journal_is_dpapi_encrypted_and_survives_reopen() {
    let dir = TestDir::new();
    let path = dir.path().join("cleanup.bin");
    let journal = CleanupJournal::open(path.clone()).unwrap();
    let temp = TempFile::create(dir.path(), &journal, "task-3").unwrap();
    let encrypted = fs::read(&path).unwrap();
    assert!(
        !encrypted
            .windows(32)
            .any(|window| window == temp.path().to_string_lossy().as_bytes())
    );
    let reopened = CleanupJournal::open(path).unwrap();
    assert_eq!(pending_temp_files(&reopened).unwrap().len(), 1);
    let entries = pending_temp_files(&reopened).unwrap();
    assert!(cleanup_confirmed(&reopened, &entries).unwrap().is_empty());
    assert!(!temp.path().exists());
    assert!(pending_temp_files(&reopened).unwrap().is_empty());

    let victim = dir.path().join("victim.bin");
    fs::write(&victim, b"keep").unwrap();
    let forged = vault_io::JournalEntry {
        task_id: "forged".to_owned(),
        path: victim.clone(),
    };
    assert_eq!(
        cleanup_confirmed(&reopened, &[forged]).unwrap()[0].path,
        victim
    );
    assert_eq!(fs::read(&victim).unwrap(), b"keep");
    assert!(fs::read_dir(dir.path()).unwrap().all(|entry| {
        !entry
            .unwrap()
            .file_name()
            .to_string_lossy()
            .starts_with(".pvlt-journal-")
    }));
}
