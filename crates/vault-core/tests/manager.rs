#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, mpsc};
use std::time::Duration;

use vault_core::{
    CancellationToken, CleanupJournal, EncryptBatchItem, EncryptRequest, FilenameMode, KdfParams,
    ProgressStage, SecretString, TaskEvent, TaskManager, TaskState, TaskType, inspect_container,
    pending_temp_files, random_hex,
};
use vault_engine::{encrypt_file, preflight_decrypt};
use vault_security::VaultError;

// V1 and Manager KDF calls share one process-wide gate, so parallel tests may queue.
const TASK_TIMEOUT: Duration = Duration::from_secs(60);

struct TestDir(PathBuf);

impl TestDir {
    fn new() -> Self {
        let path =
            std::env::temp_dir().join(format!("pvlt-core-test-{}", random_hex::<16>().unwrap()));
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

fn manager(dir: &TestDir) -> TaskManager {
    TaskManager::new(CleanupJournal::open(dir.path().join("cleanup.bin")).unwrap())
}

fn make_callback() -> (vault_core::TaskCallback, mpsc::Receiver<TaskEvent>) {
    let (sender, receiver) = mpsc::channel();
    (
        Arc::new(move |event| {
            let _ = sender.send(event);
        }),
        receiver,
    )
}

fn wait_final(receiver: &mpsc::Receiver<TaskEvent>) -> TaskEvent {
    loop {
        match receiver.recv_timeout(TASK_TIMEOUT).unwrap() {
            event @ (TaskEvent::Completed(_) | TaskEvent::Failed(_) | TaskEvent::Cancelled(_)) => {
                return event;
            }
            TaskEvent::Progress(_) => {}
        }
    }
}

fn create_container(dir: &TestDir, size: usize) -> PathBuf {
    let input = dir.path().join("input.bin");
    fs::write(&input, vec![0x5a; size]).unwrap();
    let journal = CleanupJournal::open(dir.path().join("cleanup.bin")).unwrap();
    encrypt_file(
        EncryptRequest {
            input_path: input,
            output_directory: dir.path().to_owned(),
            filename_mode: FilenameMode::PreserveOriginal,
            password: SecretString::from("Correct🔐"),
        },
        &journal,
        "fixture",
        |_| {},
        &CancellationToken::default(),
    )
    .unwrap()
}

#[test]
fn encrypt_task_emits_progress_completion_and_final_status() {
    let dir = TestDir::new();
    let input = dir.path().join("input.bin");
    fs::write(&input, vec![0x33; 1024]).unwrap();
    let manager = manager(&dir);
    let (callback, receiver) = make_callback();
    let task_id = manager
        .start_encrypt(
            EncryptRequest {
                input_path: input,
                output_directory: dir.path().to_owned(),
                filename_mode: FilenameMode::PreserveOriginal,
                password: SecretString::from("Correct🔐"),
            },
            callback,
        )
        .unwrap();
    let final_event = wait_final(&receiver);
    assert!(
        matches!(&final_event, TaskEvent::Completed(_)),
        "{final_event:?}"
    );
    let status = manager.get_task_status(&task_id).unwrap();
    assert_eq!(status.task_type, TaskType::Encrypt);
    assert_eq!(status.state, TaskState::Completed);
    assert_eq!(
        status.output_path,
        Some(dir.path().join("input.bin.pvault"))
    );
    assert!(dir.path().join("input.bin.pvault").exists());
    assert_eq!(
        inspect_container(&dir.path().join("input.bin.pvault"))
            .unwrap()
            .total_plaintext_length,
        1024
    );
}

#[test]
fn batch_encrypt_completes_with_output_dir_and_full_outcomes() {
    let dir = TestDir::new();
    let mut items = Vec::new();
    for index in 0..3 {
        let input = dir.path().join(format!("input-{index}.bin"));
        fs::write(&input, vec![0x5a; 16]).unwrap();
        items.push(EncryptBatchItem {
            request: EncryptRequest {
                input_path: input,
                output_directory: dir.path().to_owned(),
                filename_mode: FilenameMode::PreserveOriginal,
                password: SecretString::from("Correct🔐"),
            },
            size: 16,
        });
    }
    let manager = manager(&dir);
    let (callback, receiver) = make_callback();
    let task_id = manager.start_batch_encrypt(items, callback).unwrap();
    let final_event = wait_final(&receiver);
    assert!(
        matches!(&final_event, TaskEvent::Completed(_)),
        "{final_event:?}"
    );
    let status = manager.get_task_status(&task_id).unwrap();
    assert_eq!(status.state, TaskState::Completed);
    // 批量回填输出目录，完成页的「打开目录」才有可用路径。
    assert_eq!(status.output_path, Some(dir.path().to_owned()));
    // 最后一个文件的明细也必须进入完成快照（收尾补发终态进度）。
    assert_eq!(status.files_total, 3);
    assert_eq!(status.files_done, 3);
    assert_eq!(status.outcomes.len(), 3);
    assert!(status.outcomes.iter().all(|item| item.status == "success"));
    for index in 0..3 {
        assert!(
            dir.path()
                .join(format!("input-{index}.bin.pvault"))
                .exists()
        );
    }
}

#[test]
fn batch_encrypt_rejects_empty_batch() {
    let dir = TestDir::new();
    let manager = manager(&dir);
    assert!(matches!(
        manager.start_batch_encrypt(Vec::new(), make_callback().0),
        Err(VaultError::InvalidInput("empty batch"))
    ));
    assert!(matches!(
        manager.start_batch_decrypt(Vec::new(), make_callback().0),
        Err(VaultError::InvalidInput("empty batch"))
    ));
}

#[test]
fn batch_encrypt_skips_existing_targets_without_failing_the_batch() {
    let dir = TestDir::new();
    // 先占住第二个文件的目标名，让它成为「已存在」而被跳过。
    fs::write(dir.path().join("input-1.bin.pvault"), b"occupied").unwrap();
    let mut items = Vec::new();
    for index in 0..2 {
        let input = dir.path().join(format!("input-{index}.bin"));
        fs::write(&input, vec![0x5a; 16]).unwrap();
        items.push(EncryptBatchItem {
            request: EncryptRequest {
                input_path: input,
                output_directory: dir.path().to_owned(),
                filename_mode: FilenameMode::PreserveOriginal,
                password: SecretString::from("Correct🔐"),
            },
            size: 16,
        });
    }
    let manager = manager(&dir);
    let (callback, receiver) = make_callback();
    let task_id = manager.start_batch_encrypt(items, callback).unwrap();
    let final_event = wait_final(&receiver);
    assert!(
        matches!(&final_event, TaskEvent::Completed(_)),
        "{final_event:?}"
    );
    let status = manager.get_task_status(&task_id).unwrap();
    assert_eq!(status.state, TaskState::Completed);
    // 有成功也有跳过：属于「部分成功」仍算完成，且跳过项不能被记为失败。
    assert_eq!(status.files_done, 2);
    assert_eq!(status.outcomes.len(), 2);
    assert_eq!(
        status
            .outcomes
            .iter()
            .filter(|item| item.status == "skipped")
            .count(),
        1
    );
    assert_eq!(
        status
            .outcomes
            .iter()
            .filter(|item| item.status == "failed")
            .count(),
        0
    );
}

#[test]
fn batch_encrypt_cancel_reports_cancelled_not_completed() {
    let dir = TestDir::new();
    let mut items = Vec::new();
    for index in 0..3 {
        let input = dir.path().join(format!("large-{index}.bin"));
        fs::write(&input, vec![0x5a; 2 * 4 * 1024 * 1024]).unwrap();
        items.push(EncryptBatchItem {
            request: EncryptRequest {
                input_path: input,
                output_directory: dir.path().to_owned(),
                filename_mode: FilenameMode::PreserveOriginal,
                password: SecretString::from("Correct🔐"),
            },
            size: 2 * 4 * 1024 * 1024,
        });
    }
    let manager = manager(&dir);
    let (callback, receiver) = make_callback();
    let task_id = manager.start_batch_encrypt(items, callback).unwrap();
    // 等到第一个文件真正开始加密再取消，确保中断发生在批次中途。
    loop {
        match receiver.recv_timeout(TASK_TIMEOUT).unwrap() {
            TaskEvent::Progress(event) if event.status.stage == Some(ProgressStage::Encrypting) => {
                break;
            }
            TaskEvent::Progress(_) => {}
            other => panic!("batch finished before cancellation: {other:?}"),
        }
    }
    assert!(manager.cancel_task(&task_id).unwrap());
    // 取消必须转向独立终态，而不是因为「循环结束」被误判为成功。
    assert!(matches!(wait_final(&receiver), TaskEvent::Cancelled(_)));
    let status = manager.get_task_status(&task_id).unwrap();
    assert_eq!(status.state, TaskState::Cancelled);
    // 取消不回填输出目录：完成页不应给出「打开目录」。
    assert_eq!(status.output_path, None);
    assert!(status.files_done < status.files_total);
}

#[test]
fn manager_rejects_second_task_and_cancel_waits_for_worker_cleanup() {
    let dir = TestDir::new();
    let input = dir.path().join("large.bin");
    fs::write(&input, vec![0x5a; 2 * 4 * 1024 * 1024 + 123]).unwrap();
    let manager = manager(&dir);
    let (callback, receiver) = make_callback();
    let task_id = manager
        .start_encrypt(
            EncryptRequest {
                input_path: input,
                output_directory: dir.path().to_owned(),
                filename_mode: FilenameMode::PreserveOriginal,
                password: SecretString::from("Correct🔐"),
            },
            callback,
        )
        .unwrap();
    loop {
        match receiver.recv_timeout(Duration::from_secs(10)).unwrap() {
            TaskEvent::Progress(event) if event.status.stage == Some(ProgressStage::Encrypting) => {
                break;
            }
            TaskEvent::Progress(_) => {}
            _ => panic!("task finished before cancellation"),
        }
    }
    assert!(matches!(
        manager.start_verify(
            dir.path().join("large.bin.pvault"),
            SecretString::from("Correct🔐"),
            None,
            make_callback().0,
        ),
        Err(VaultError::ResourceExhausted)
    ));
    assert!(manager.cancel_task(&task_id).unwrap());
    assert_eq!(
        manager.get_task_status(&task_id).unwrap().state,
        TaskState::Cancelling
    );
    assert!(matches!(wait_final(&receiver), TaskEvent::Cancelled(_)));
    assert_eq!(
        manager.get_task_status(&task_id).unwrap().state,
        TaskState::Cancelled
    );
    assert!(!dir.path().join("large.bin.pvault").exists());
    let journal = CleanupJournal::open(dir.path().join("cleanup.bin")).unwrap();
    assert!(pending_temp_files(&journal).unwrap().is_empty());
}

#[test]
fn preflight_error_preserves_category_and_releases_task_slot() {
    let dir = TestDir::new();
    let container = create_container(&dir, 1024);
    let manager = manager(&dir);
    let (callback, receiver) = make_callback();
    assert!(matches!(
        manager.preflight(
            container.clone(),
            SecretString::from("Wrong🔐"),
            None,
            callback,
        ),
        Err(VaultError::PasswordOrIntegrityFailure)
    ));
    assert!(matches!(wait_final(&receiver), TaskEvent::Failed(_)));
    let (callback, receiver) = make_callback();
    let info = manager
        .preflight(container, SecretString::from("Correct🔐"), None, callback)
        .unwrap();
    assert_eq!(info.restore_filename, "input.bin");
    let final_event = wait_final(&receiver);
    assert!(
        matches!(&final_event, TaskEvent::Completed(_)),
        "{final_event:?}"
    );
    let output_dir = dir.path().join("restored");
    fs::create_dir(&output_dir).unwrap();
    let (callback, receiver) = make_callback();
    let task_id = manager
        .start_decrypt(&info.session_id, output_dir.clone(), None, callback)
        .unwrap();
    let final_event = wait_final(&receiver);
    assert!(
        matches!(&final_event, TaskEvent::Completed(_)),
        "{final_event:?}"
    );
    assert_eq!(
        manager.get_task_status(&task_id).unwrap().state,
        TaskState::Completed
    );
    assert_eq!(
        fs::read(output_dir.join("input.bin")).unwrap(),
        vec![0x5a; 1024]
    );
    assert!(matches!(
        manager.start_decrypt(&info.session_id, output_dir, None, make_callback().0),
        Err(VaultError::InvalidInput("preflight session not found"))
    ));
}

#[test]
fn preflight_session_expires_and_cannot_be_consumed() {
    let dir = TestDir::new();
    let container = create_container(&dir, 1024);
    let manager = TaskManager::with_preflight_ttl(
        CleanupJournal::open(dir.path().join("cleanup.bin")).unwrap(),
        Duration::ZERO,
    );
    let info = manager
        .preflight(
            container,
            SecretString::from("Correct🔐"),
            None,
            make_callback().0,
        )
        .unwrap();
    assert!(matches!(
        manager.start_decrypt(
            &info.session_id,
            dir.path().to_owned(),
            None,
            make_callback().0
        ),
        Err(VaultError::InvalidInput("preflight session not found"))
    ));
}

#[test]
fn verify_task_reports_success_without_output_file() {
    let dir = TestDir::new();
    let container = create_container(&dir, 1024);
    fs::remove_file(dir.path().join("input.bin")).unwrap();
    let manager = manager(&dir);
    let (callback, receiver) = make_callback();
    let task_id = manager
        .start_verify(
            container.clone(),
            SecretString::from("Correct🔐"),
            None,
            callback,
        )
        .unwrap();
    let final_event = wait_final(&receiver);
    assert!(
        matches!(&final_event, TaskEvent::Completed(_)),
        "{final_event:?}"
    );
    let status = manager.get_task_status(&task_id).unwrap();
    assert_eq!(status.task_type, TaskType::Verify);
    assert_eq!(status.state, TaskState::Completed);
    assert!(!dir.path().join("input.bin").exists());
    assert_eq!(
        fs::metadata(&container).unwrap().len(),
        1024 + (210 + 14 + 9 + 16) + 16 + 92
    );
}

#[test]
fn heartbeat_emits_progress_during_kdf() {
    let dir = TestDir::new();
    let input = dir.path().join("input.bin");
    fs::write(&input, b"x").unwrap();
    let manager = manager(&dir);
    let (callback, receiver) = make_callback();
    let task_id = manager
        .start_encrypt(
            EncryptRequest {
                input_path: input,
                output_directory: dir.path().to_owned(),
                filename_mode: FilenameMode::PreserveOriginal,
                password: SecretString::from("Correct🔐"),
            },
            callback,
        )
        .unwrap();
    let mut progress_events = 0usize;
    loop {
        match receiver.recv_timeout(TASK_TIMEOUT).unwrap() {
            TaskEvent::Progress(_) => progress_events += 1,
            TaskEvent::Completed(_) => break,
            other => panic!("unexpected event: {other:?}"),
        }
    }
    assert!(progress_events >= 2);
    assert_eq!(
        manager.get_task_status(&task_id).unwrap().state,
        TaskState::Completed
    );
}

#[test]
fn discarded_preflight_cannot_be_used_to_start_decryption() {
    let dir = TestDir::new();
    let container = create_container(&dir, 17);
    let manager = manager(&dir);
    let preflight = manager
        .preflight(
            container,
            SecretString::from("Correct🔐"),
            None,
            make_callback().0,
        )
        .unwrap();

    manager.discard_preflight(&preflight.session_id).unwrap();

    assert!(
        manager
            .start_decrypt(
                &preflight.session_id,
                dir.path().join("restored"),
                None,
                make_callback().0,
            )
            .is_err()
    );
    assert!(!dir.path().join("restored").exists());
}

#[test]
fn preflight_can_be_cancelled_during_kdf() {
    let dir = TestDir::new();
    let container = create_container(&dir, 1024);
    let mut bytes = fs::read(&container).unwrap();
    let params = KdfParams {
        memory_kib: 131_072,
        iterations: 3,
        parallelism: 1,
    };
    bytes[14..18].copy_from_slice(&params.memory_kib.to_be_bytes());
    let high_kdf = dir.path().join("high-kdf.pvault");
    fs::write(&high_kdf, bytes).unwrap();
    let manager = manager(&dir);
    let (callback, receiver) = make_callback();
    let worker_manager = manager.clone();

    let result = std::thread::scope(|scope| {
        let worker = scope.spawn(move || {
            worker_manager.preflight(
                high_kdf,
                SecretString::from("Correct🔐"),
                Some(params),
                callback,
            )
        });
        loop {
            match receiver.recv_timeout(TASK_TIMEOUT).unwrap() {
                TaskEvent::Progress(event)
                    if event.status.stage == Some(ProgressStage::Authenticating) =>
                {
                    break;
                }
                TaskEvent::Progress(_) => {}
                other => panic!("unexpected preflight event: {other:?}"),
            }
        }
        assert!(manager.cancel_active().unwrap());
        worker.join().unwrap()
    });

    assert!(matches!(result, Err(VaultError::Cancelled)));
}

#[test]
fn stable_core_api_returns_task_handles() {
    let dir = TestDir::new();
    let container = create_container(&dir, 17);
    let manager = manager(&dir);
    let password = SecretString::from("Correct🔐");

    let verify = manager
        .verify_container(container.clone(), password.clone())
        .unwrap();
    wait_for_handle(&verify);

    let second_input = dir.path().join("second.bin");
    fs::write(&second_input, vec![0x33; 1024]).unwrap();
    let encrypt = manager
        .encrypt_file(EncryptRequest {
            input_path: second_input,
            output_directory: dir.path().to_owned(),
            filename_mode: FilenameMode::PreserveOriginal,
            password: password.clone(),
        })
        .unwrap();
    wait_for_handle(&encrypt);

    let preflight = preflight_decrypt(
        &container,
        password,
        None,
        |_| {},
        &CancellationToken::default(),
    )
    .unwrap();
    let output_dir = dir.path().join("restored");
    fs::create_dir(&output_dir).unwrap();
    let decrypt = manager.decrypt_file(preflight, output_dir.clone()).unwrap();
    wait_for_handle(&decrypt);
    assert_eq!(
        fs::read(output_dir.join("input.bin")).unwrap(),
        vec![0x5a; 17]
    );
}

fn wait_for_handle(handle: &vault_core::TaskHandle) {
    let deadline = std::time::Instant::now() + TASK_TIMEOUT;
    loop {
        let status = handle.status().expect("task status");
        if status.state != TaskState::Pending
            && status.state != TaskState::Running
            && status.state != TaskState::Cancelling
        {
            assert_eq!(status.state, TaskState::Completed, "{status:?}");
            return;
        }
        assert!(std::time::Instant::now() < deadline, "task timed out");
        std::thread::sleep(Duration::from_millis(10));
    }
}
