use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

use vault_engine::{
    BatchKek, CancellationToken, CleanupJournal, DecryptPreflight, EncryptRequest, KdfParams,
    Progress, SecretString, decrypt_file_as, encrypt_file_with_batch,
    preflight_decrypt as engine_preflight, random_hex, verify_container,
};
use vault_security::{Result, VaultError};

use crate::session::{DEFAULT_PREFLIGHT_TTL, PreflightSession, PreflightSessionId, lock};
use crate::{
    DecryptBatchItem, EncryptBatchItem, FileOutcome, PreflightInfo, ProgressTracker,
    TaskCompletion, TaskEvent, TaskFailure, TaskId, TaskProgress, TaskState, TaskStatus, TaskType,
};

pub type TaskCallback = Arc<dyn Fn(TaskEvent) + Send + Sync>;

/// 批量循环的累计结果：取消优先，其次「全部失败」，否则视为完成。
struct BatchTally {
    /// 有文件因为取消而没处理完（循环提前退出）。
    interrupted: bool,
    done_any: bool,
    failed_any: bool,
}

impl BatchTally {
    fn into_result(self, output_dir: Option<PathBuf>) -> Result<Option<PathBuf>> {
        if self.interrupted {
            // ADR-0035 决策 10：取消是独立终态，不回填输出目录、不冒充成功。
            return Err(VaultError::Cancelled);
        }
        if self.failed_any && !self.done_any {
            return Err(VaultError::Io(std::io::Error::other(
                "every file in the batch failed",
            )));
        }
        // 批量没有单个产物路径，回填输出目录，让「打开目录」可用（ADR-0035 决策 13）。
        Ok(output_dir)
    }
}

struct Heartbeat {
    stop: Option<mpsc::Sender<()>>,
    handle: Option<std::thread::JoinHandle<()>>,
}

impl Heartbeat {
    fn start(manager: TaskManager, task_id: TaskId, callback: TaskCallback) -> Result<Self> {
        let (sender, receiver) = mpsc::channel();
        let worker_id = task_id.clone();
        let handle = std::thread::Builder::new()
            .name(format!("pvlt-heartbeat-{task_id}"))
            .spawn(move || {
                loop {
                    match receiver.recv_timeout(Duration::from_millis(100)) {
                        Ok(()) | Err(mpsc::RecvTimeoutError::Disconnected) => break,
                        Err(mpsc::RecvTimeoutError::Timeout) => {
                            manager.emit_current_progress(&worker_id, &callback);
                        }
                    }
                }
            })
            .map_err(|_| VaultError::ResourceExhausted)?;
        Ok(Self {
            stop: Some(sender),
            handle: Some(handle),
        })
    }

    fn stop(&mut self) {
        if let Some(sender) = self.stop.take() {
            let _ = sender.send(());
        }
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for Heartbeat {
    fn drop(&mut self) {
        self.stop();
    }
}

struct ActiveTask {
    id: TaskId,
    cancel: CancellationToken,
}

#[derive(Default)]
struct ManagerState {
    active: Option<ActiveTask>,
    statuses: HashMap<String, TaskStatus>,
    trackers: HashMap<String, ProgressTracker>,
    preflights: HashMap<PreflightSessionId, PreflightSession>,
}

#[derive(Clone)]
pub struct TaskManager {
    journal: CleanupJournal,
    state: Arc<Mutex<ManagerState>>,
    preflight_ttl: Duration,
}

#[derive(Clone)]
pub struct TaskHandle {
    manager: TaskManager,
    task_id: TaskId,
}

impl TaskHandle {
    pub fn id(&self) -> &TaskId {
        &self.task_id
    }

    pub fn cancel(&self) -> Result<bool> {
        self.manager.cancel_task(&self.task_id)
    }

    pub fn status(&self) -> Option<TaskStatus> {
        self.manager.get_task_status(&self.task_id)
    }
}

fn noop_callback() -> TaskCallback {
    Arc::new(|_| {})
}

impl TaskManager {
    pub fn new(journal: CleanupJournal) -> Self {
        Self::with_preflight_ttl(journal, DEFAULT_PREFLIGHT_TTL)
    }

    pub fn with_preflight_ttl(journal: CleanupJournal, preflight_ttl: Duration) -> Self {
        Self {
            journal,
            state: Arc::new(Mutex::new(ManagerState::default())),
            preflight_ttl,
        }
    }

    pub fn inspect_container(&self, path: &std::path::Path) -> Result<crate::StructureReport> {
        crate::inspect_container(path)
    }

    pub fn preflight_decrypt(
        &self,
        path: PathBuf,
        password: SecretString,
    ) -> Result<PreflightInfo> {
        self.preflight(path, password, None, noop_callback())
    }

    pub fn encrypt_file(&self, request: EncryptRequest) -> Result<TaskHandle> {
        let task_id = self.start_encrypt(request, noop_callback())?;
        Ok(TaskHandle {
            manager: self.clone(),
            task_id,
        })
    }

    pub fn verify_container(&self, path: PathBuf, password: SecretString) -> Result<TaskHandle> {
        let task_id = self.start_verify(path, password, None, noop_callback())?;
        Ok(TaskHandle {
            manager: self.clone(),
            task_id,
        })
    }

    pub fn start_encrypt(&self, request: EncryptRequest, callback: TaskCallback) -> Result<TaskId> {
        let total = std::fs::metadata(&request.input_path)
            .map(|metadata| metadata.len())
            .unwrap_or(0);
        let task_id = self.reserve(TaskType::Encrypt, total)?;
        let manager = self.clone();
        let worker_callback = callback.clone();
        let worker_id = task_id.clone();
        let spawn = std::thread::Builder::new()
            .name(format!("pvlt-encrypt-{task_id}"))
            .spawn(move || {
                let cancel = manager.active_cancel(&worker_id);
                manager.emit_start(&worker_id, &worker_callback);
                let mut heartbeat = match Heartbeat::start(
                    manager.clone(),
                    worker_id.clone(),
                    worker_callback.clone(),
                ) {
                    Ok(heartbeat) => heartbeat,
                    Err(error) => {
                        let _ = manager.finish(
                            worker_id,
                            TaskType::Encrypt,
                            Err(error),
                            worker_callback,
                        );
                        return;
                    }
                };
                let progress_manager = manager.clone();
                let progress_callback = worker_callback.clone();
                let progress_id = worker_id.clone();
                let result = encrypt_file_with_batch(
                    request,
                    &manager.journal,
                    worker_id.as_str(),
                    None,
                    move |progress| {
                        progress_manager.emit_progress(
                            &progress_id,
                            TaskType::Encrypt,
                            progress,
                            &progress_callback,
                        )
                    },
                    &cancel,
                );
                heartbeat.stop();
                let _ = manager.finish(
                    worker_id,
                    TaskType::Encrypt,
                    result.map(Some),
                    worker_callback,
                );
            });
        if let Err(error) = spawn {
            let failure = VaultError::ResourceExhausted;
            let _ = self.finish(task_id, TaskType::Encrypt, Err(failure), callback);
            return Err(VaultError::Io(error));
        }
        Ok(task_id)
    }

    pub fn preflight(
        &self,
        path: PathBuf,
        password: SecretString,
        confirmed_kdf: Option<KdfParams>,
        callback: TaskCallback,
    ) -> Result<PreflightInfo> {
        let session_id = PreflightSessionId::new(TaskId::new(new_id()?));
        let task_id = self.reserve(TaskType::Decrypt, 0)?;
        self.emit_start(&task_id, &callback);
        let mut heartbeat = match Heartbeat::start(self.clone(), task_id.clone(), callback.clone())
        {
            Ok(heartbeat) => heartbeat,
            Err(error) => {
                return match self.finish(task_id, TaskType::Decrypt, Err(error), callback) {
                    Err(error) => Err(error),
                    Ok(_) => Err(VaultError::ResourceExhausted),
                };
            }
        };
        let cancel = self.active_cancel(&task_id);
        let progress_manager = self.clone();
        let progress_callback = callback.clone();
        let progress_id = task_id.clone();
        let result = engine_preflight(
            &path,
            password,
            confirmed_kdf,
            move |progress| {
                progress_manager.emit_progress(
                    &progress_id,
                    TaskType::Decrypt,
                    progress,
                    &progress_callback,
                )
            },
            &cancel,
        );
        let preflight = match result {
            Ok(preflight) => preflight,
            Err(error) => {
                heartbeat.stop();
                return match self.finish(task_id, TaskType::Decrypt, Err(error), callback) {
                    Err(error) => Err(error),
                    Ok(_) => Err(VaultError::ResourceExhausted),
                };
            }
        };
        let info = PreflightInfo {
            session_id,
            restore_filename: preflight.filename(),
            original_file_length: preflight.original_file_length(),
            kdf_params: preflight.kdf_params(),
        };
        let stored = {
            let mut state = lock(&self.state)?;
            purge_expired(&mut state, self.preflight_ttl);
            state.preflights.insert(
                info.session_id.clone(),
                PreflightSession {
                    created_at: Instant::now(),
                    preflight: Mutex::new(Some(preflight)),
                },
            )
        };
        if stored.is_some() {
            heartbeat.stop();
            let error = VaultError::ResourceExhausted;
            return match self.finish(task_id, TaskType::Decrypt, Err(error), callback) {
                Err(error) => Err(error),
                Ok(_) => Err(VaultError::ResourceExhausted),
            };
        }
        if let Err(error) = self.schedule_expiry(info.session_id.clone()) {
            if let Ok(mut state) = lock(&self.state) {
                state.preflights.remove(&info.session_id);
            }
            heartbeat.stop();
            return match self.finish(task_id, TaskType::Decrypt, Err(error), callback) {
                Err(error) => Err(error),
                Ok(_) => Err(VaultError::ResourceExhausted),
            };
        }
        heartbeat.stop();
        self.finish(task_id, TaskType::Decrypt, Ok(None), callback)?;
        Ok(info)
    }

    pub fn decrypt_file(
        &self,
        preflight: DecryptPreflight,
        output_directory: PathBuf,
    ) -> Result<TaskHandle> {
        let total = preflight.original_file_length();
        let task_id = self.reserve(TaskType::Decrypt, total)?;
        self.run_decrypt(
            task_id.clone(),
            preflight,
            output_directory,
            None,
            noop_callback(),
        )?;
        Ok(TaskHandle {
            manager: self.clone(),
            task_id,
        })
    }

    pub fn start_decrypt(
        &self,
        session_id: &PreflightSessionId,
        output_directory: PathBuf,
        restore_filename: Option<String>,
        callback: TaskCallback,
    ) -> Result<TaskId> {
        let (task_id, preflight) = {
            let mut state = lock(&self.state)?;
            if state.active.is_some() {
                return Err(VaultError::ResourceExhausted);
            }
            purge_expired(&mut state, self.preflight_ttl);
            let session = state
                .preflights
                .remove(session_id)
                .ok_or(VaultError::InvalidInput("preflight session not found"))?;
            let preflight = session.take(self.preflight_ttl)?;
            let total = preflight.original_file_length();
            let task_id = reserve_locked(&mut state, TaskType::Decrypt, total)?;
            (task_id, preflight)
        };
        self.run_decrypt(
            task_id.clone(),
            preflight,
            output_directory,
            restore_filename,
            callback,
        )?;
        Ok(task_id)
    }

    fn run_decrypt(
        &self,
        task_id: TaskId,
        preflight: DecryptPreflight,
        output_directory: PathBuf,
        restore_filename: Option<String>,
        callback: TaskCallback,
    ) -> Result<()> {
        let manager = self.clone();
        let worker_callback = callback.clone();
        let worker_id = task_id.clone();
        let spawn = std::thread::Builder::new()
            .name(format!("pvlt-decrypt-{task_id}"))
            .spawn(move || {
                let cancel = manager.active_cancel(&worker_id);
                manager.emit_start(&worker_id, &worker_callback);
                let mut heartbeat = match Heartbeat::start(
                    manager.clone(),
                    worker_id.clone(),
                    worker_callback.clone(),
                ) {
                    Ok(heartbeat) => heartbeat,
                    Err(error) => {
                        let _ = manager.finish(
                            worker_id,
                            TaskType::Decrypt,
                            Err(error),
                            worker_callback,
                        );
                        return;
                    }
                };
                let progress_manager = manager.clone();
                let progress_callback = worker_callback.clone();
                let progress_id = worker_id.clone();
                let result = decrypt_file_as(
                    preflight,
                    &output_directory,
                    restore_filename,
                    &manager.journal,
                    worker_id.as_str(),
                    move |progress| {
                        progress_manager.emit_progress(
                            &progress_id,
                            TaskType::Decrypt,
                            progress,
                            &progress_callback,
                        )
                    },
                    &cancel,
                );
                heartbeat.stop();
                let _ = manager.finish(
                    worker_id,
                    TaskType::Decrypt,
                    result.map(Some),
                    worker_callback,
                );
            });
        if let Err(error) = spawn {
            let _ = self.finish(
                task_id,
                TaskType::Decrypt,
                Err(VaultError::ResourceExhausted),
                callback,
            );
            return Err(VaultError::Io(error));
        }
        Ok(())
    }

    pub fn start_verify(
        &self,
        path: PathBuf,
        password: SecretString,
        confirmed_kdf: Option<KdfParams>,
        callback: TaskCallback,
    ) -> Result<TaskId> {
        let task_id = self.reserve(TaskType::Verify, 0)?;
        let manager = self.clone();
        let worker_callback = callback.clone();
        let worker_id = task_id.clone();
        let spawn = std::thread::Builder::new()
            .name(format!("pvlt-verify-{task_id}"))
            .spawn(move || {
                let cancel = manager.active_cancel(&worker_id);
                manager.emit_start(&worker_id, &worker_callback);
                let mut heartbeat = match Heartbeat::start(
                    manager.clone(),
                    worker_id.clone(),
                    worker_callback.clone(),
                ) {
                    Ok(heartbeat) => heartbeat,
                    Err(error) => {
                        let _ = manager.finish(
                            worker_id,
                            TaskType::Verify,
                            Err(error),
                            worker_callback,
                        );
                        return;
                    }
                };
                let progress_manager = manager.clone();
                let progress_callback = worker_callback.clone();
                let progress_id = worker_id.clone();
                let result = verify_container(
                    &path,
                    password,
                    confirmed_kdf,
                    move |progress| {
                        progress_manager.emit_progress(
                            &progress_id,
                            TaskType::Verify,
                            progress,
                            &progress_callback,
                        )
                    },
                    &cancel,
                );
                heartbeat.stop();
                let _ = manager.finish(
                    worker_id,
                    TaskType::Verify,
                    result.map(|()| None),
                    worker_callback,
                );
            });
        if let Err(error) = spawn {
            let _ = self.finish(
                task_id,
                TaskType::Verify,
                Err(VaultError::ResourceExhausted),
                callback,
            );
            return Err(VaultError::Io(error));
        }
        Ok(task_id)
    }

    pub fn discard_preflight(&self, session_id: &PreflightSessionId) -> Result<()> {
        let mut state = lock(&self.state)?;
        state.preflights.remove(session_id);
        Ok(())
    }

    /// ADR-0035：批量加密。整批算一个任务，共用一次 KDF 派生，逐文件独立成败。
    pub fn start_batch_encrypt(
        &self,
        items: Vec<EncryptBatchItem>,
        callback: TaskCallback,
    ) -> Result<TaskId> {
        let files_total = items.len() as u64;
        let total: u64 = items.iter().map(|item| item.size).sum();
        let password = items
            .first()
            .map(|item| item.request.password.clone())
            .ok_or(VaultError::InvalidInput("empty batch"))?;
        let task_id = self.reserve_files(TaskType::Encrypt, total, files_total)?;
        let manager = self.clone();
        let worker_callback = callback.clone();
        let worker_id = task_id.clone();
        let spawn = std::thread::Builder::new()
            .name(format!("pvlt-batch-encrypt-{task_id}"))
            .spawn(move || {
                let cancel = manager.active_cancel(&worker_id);
                manager.emit_start(&worker_id, &worker_callback);
                let kek = match BatchKek::derive(password) {
                    Ok(kek) => kek,
                    Err(error) => {
                        let _ = manager.finish(
                            worker_id,
                            TaskType::Encrypt,
                            Err(error),
                            worker_callback,
                        );
                        return;
                    }
                };
                let progress_manager = manager.clone();
                let progress_callback = worker_callback.clone();
                let progress_id = worker_id.clone();
                let output_dir = items
                    .first()
                    .map(|item| item.request.output_directory.clone());
                let mut tally = BatchTally {
                    interrupted: false,
                    done_any: false,
                    failed_any: false,
                };
                for item in items {
                    // 尚未开始的文件不计入结果；一旦看到取消就整批进入 cancelled。
                    if cancel.is_cancelled() {
                        tally.interrupted = true;
                        break;
                    }
                    let name = file_name_of(&item.request.input_path);
                    manager.begin_batch_file(&worker_id, &name);
                    let result = encrypt_file_with_batch(
                        item.request,
                        &manager.journal,
                        worker_id.as_str(),
                        Some(&kek),
                        |progress| {
                            progress_manager.emit_progress(
                                &progress_id,
                                TaskType::Encrypt,
                                progress,
                                &progress_callback,
                            )
                        },
                        &cancel,
                    );
                    // 只有真的被取消打断的文件才算中断；刚好跑完的文件照常计入结果。
                    if matches!(result, Err(VaultError::Cancelled)) {
                        tally.interrupted = true;
                        break;
                    }
                    let outcome = manager.classify_outcome(&name, result.map(|_| ()));
                    let is_failed = outcome.status == "failed";
                    manager.finish_batch_file(&worker_id, outcome);
                    tally.done_any |= !is_failed;
                    tally.failed_any |= is_failed;
                }
                // 最后一份逐文件明细在循环内没有对应的进度事件，补发一次终态快照。
                manager.emit_current_progress(&worker_id, &worker_callback);
                let result = tally.into_result(output_dir);
                let _ = manager.finish(worker_id, TaskType::Encrypt, result, worker_callback);
            });
        if let Err(error) = spawn {
            let _ = self.finish(
                task_id,
                TaskType::Encrypt,
                Err(VaultError::ResourceExhausted),
                callback,
            );
            return Err(VaultError::Io(error));
        }
        Ok(task_id)
    }

    /// ADR-0035：批量解密。逐文件按各自 Header 的 salt 与参数派生 KDF，无法摊销。
    pub fn start_batch_decrypt(
        &self,
        items: Vec<DecryptBatchItem>,
        callback: TaskCallback,
    ) -> Result<TaskId> {
        let files_total = items.len() as u64;
        if files_total == 0 {
            // 空批次没有可回填的输出目录，直接拒绝，避免产生「完成但 0 个文件」的假任务。
            return Err(VaultError::InvalidInput("empty batch"));
        }
        let total: u64 = items.iter().map(|item| item.size).sum();
        let task_id = self.reserve_files(TaskType::Decrypt, total, files_total)?;
        let manager = self.clone();
        let worker_callback = callback.clone();
        let worker_id = task_id.clone();
        let spawn = std::thread::Builder::new()
            .name(format!("pvlt-batch-decrypt-{task_id}"))
            .spawn(move || {
                let cancel = manager.active_cancel(&worker_id);
                manager.emit_start(&worker_id, &worker_callback);
                let progress_manager = manager.clone();
                let progress_callback = worker_callback.clone();
                let progress_id = worker_id.clone();
                let mut tally = BatchTally {
                    interrupted: false,
                    done_any: false,
                    failed_any: false,
                };
                let mut output_dir = None;
                for item in items {
                    output_dir.get_or_insert_with(|| item.output_directory.clone());
                    // 尚未开始的文件不计入结果；一旦看到取消就整批进入 cancelled。
                    if cancel.is_cancelled() {
                        tally.interrupted = true;
                        break;
                    }
                    let name = file_name_of(&item.path);
                    manager.begin_batch_file(&worker_id, &name);
                    let result = (|| -> Result<()> {
                        let preflight = engine_preflight(
                            &item.path,
                            item.password.clone(),
                            item.confirmed_kdf,
                            |progress| {
                                progress_manager.emit_progress(
                                    &progress_id,
                                    TaskType::Decrypt,
                                    progress,
                                    &progress_callback,
                                )
                            },
                            &cancel,
                        )?;
                        decrypt_file_as(
                            preflight,
                            &item.output_directory,
                            item.restore_filename,
                            &manager.journal,
                            worker_id.as_str(),
                            |progress| {
                                progress_manager.emit_progress(
                                    &progress_id,
                                    TaskType::Decrypt,
                                    progress,
                                    &progress_callback,
                                )
                            },
                            &cancel,
                        )?;
                        Ok(())
                    })();
                    // 只有真的被取消打断的文件才算中断；刚好跑完的文件照常计入结果。
                    if matches!(result, Err(VaultError::Cancelled)) {
                        tally.interrupted = true;
                        break;
                    }
                    let outcome = manager.classify_outcome(&name, result);
                    let is_failed = outcome.status == "failed";
                    manager.finish_batch_file(&worker_id, outcome);
                    tally.done_any |= !is_failed;
                    tally.failed_any |= is_failed;
                }
                // 最后一份逐文件明细在循环内没有对应的进度事件，补发一次终态快照。
                manager.emit_current_progress(&worker_id, &worker_callback);
                let result = tally.into_result(output_dir);
                let _ = manager.finish(worker_id, TaskType::Decrypt, result, worker_callback);
            });
        if let Err(error) = spawn {
            let _ = self.finish(
                task_id,
                TaskType::Decrypt,
                Err(VaultError::ResourceExhausted),
                callback,
            );
            return Err(VaultError::Io(error));
        }
        Ok(task_id)
    }

    /// 保留任务槽并为批量任务写入初始文件计数。
    fn reserve_files(&self, task_type: TaskType, total: u64, files_total: u64) -> Result<TaskId> {
        let task_id = self.reserve(task_type, total)?;
        let mut state = lock(&self.state)?;
        if let Some(tracker) = state.trackers.get_mut(task_id.as_str()) {
            tracker.set_files_total(files_total);
        }
        if let Some(status) = state.statuses.get_mut(task_id.as_str()) {
            status.files_total = files_total.max(1);
        }
        Ok(task_id)
    }

    fn begin_batch_file(&self, task_id: &TaskId, name: &str) {
        if let Ok(mut state) = lock(&self.state)
            && let Some(tracker) = state.trackers.get_mut(task_id.as_str())
        {
            tracker.begin_file(name);
            let status = tracker.status();
            state.statuses.insert(task_id.as_str().to_owned(), status);
        }
    }

    fn finish_batch_file(&self, task_id: &TaskId, outcome: FileOutcome) {
        if let Ok(mut state) = lock(&self.state)
            && let Some(tracker) = state.trackers.get_mut(task_id.as_str())
        {
            tracker.finish_file(outcome);
            let status = tracker.status();
            state.statuses.insert(task_id.as_str().to_owned(), status);
        }
    }

    /// 把单文件结果转为批量明细：目标已存在记为「跳过」，其余错误记为「失败」。
    fn classify_outcome(&self, name: &str, result: Result<()>) -> FileOutcome {
        let status = match &result {
            Ok(()) => "success",
            Err(VaultError::AlreadyExists) => "skipped",
            Err(_) => "failed",
        };
        FileOutcome {
            name: name.to_owned(),
            status,
            reason: match &result {
                Ok(()) => None,
                Err(VaultError::AlreadyExists) => Some("target already exists".to_owned()),
                Err(error) => Some(error.category().to_owned()),
            },
        }
    }

    pub fn cancel_active(&self) -> Result<bool> {
        self.cancel_matching(None)
    }

    pub fn cancel_task(&self, task_id: &TaskId) -> Result<bool> {
        self.cancel_matching(Some(task_id))
    }

    fn cancel_matching(&self, task_id: Option<&TaskId>) -> Result<bool> {
        let mut state = lock(&self.state)?;
        let Some(active) = state.active.as_ref() else {
            return Ok(false);
        };
        if task_id.is_some_and(|requested| active.id != *requested) {
            return Ok(false);
        }
        let active_id = active.id.clone();
        active.cancel.cancel();
        if let Some(tracker) = state.trackers.get_mut(active_id.as_str()) {
            tracker.cancelling();
        }
        let updated = state
            .trackers
            .get(active_id.as_str())
            .map(|tracker| tracker.status());
        if let Some(updated) = updated {
            state
                .statuses
                .insert(active_id.as_str().to_owned(), updated);
        }
        Ok(true)
    }

    pub fn get_task_status(&self, task_id: &TaskId) -> Option<TaskStatus> {
        lock(&self.state)
            .ok()?
            .statuses
            .get(task_id.as_str())
            .cloned()
    }

    fn reserve(&self, task_type: TaskType, total: u64) -> Result<TaskId> {
        let mut state = lock(&self.state)?;
        reserve_locked(&mut state, task_type, total)
    }

    fn active_cancel(&self, task_id: &TaskId) -> CancellationToken {
        lock(&self.state)
            .ok()
            .and_then(|state| {
                state
                    .active
                    .as_ref()
                    .filter(|active| active.id == *task_id)
                    .map(|active| active.cancel.clone())
            })
            .unwrap_or_default()
    }

    fn emit_start(&self, task_id: &TaskId, callback: &TaskCallback) {
        if let Some(status) = self.get_task_status(task_id) {
            callback(TaskEvent::Progress(TaskProgress { status }));
        }
    }

    fn emit_progress(
        &self,
        task_id: &TaskId,
        task_type: TaskType,
        progress: Progress,
        callback: &TaskCallback,
    ) {
        let event = {
            let mut state = match lock(&self.state) {
                Ok(state) => state,
                Err(_) => return,
            };
            let Some(tracker) = state.trackers.get_mut(task_id.as_str()) else {
                return;
            };
            let _ = task_type;
            tracker.update(
                progress.stage,
                progress.processed_bytes,
                progress.total_bytes,
            );
            let status = tracker.status();
            state
                .statuses
                .insert(task_id.as_str().to_owned(), status.clone());
            TaskEvent::Progress(TaskProgress { status })
        };
        callback(event);
    }

    fn emit_current_progress(&self, task_id: &TaskId, callback: &TaskCallback) {
        let event = {
            let state = match lock(&self.state) {
                Ok(state) => state,
                Err(_) => return,
            };
            if state
                .active
                .as_ref()
                .is_none_or(|active| active.id != *task_id)
            {
                return;
            }
            let Some(tracker) = state.trackers.get(task_id.as_str()) else {
                return;
            };
            TaskEvent::Progress(TaskProgress {
                status: tracker.status(),
            })
        };
        callback(event);
    }

    fn schedule_expiry(&self, session_id: PreflightSessionId) -> Result<()> {
        let manager = self.clone();
        let ttl = self.preflight_ttl;
        std::thread::Builder::new()
            .name("pvlt-preflight-expiry".to_owned())
            .spawn(move || {
                std::thread::sleep(ttl);
                if let Ok(mut state) = lock(&manager.state) {
                    state.preflights.remove(&session_id);
                }
            })
            .map_err(|_| VaultError::ResourceExhausted)?;
        Ok(())
    }

    fn finish(
        &self,
        task_id: TaskId,
        task_type: TaskType,
        result: Result<Option<PathBuf>>,
        callback: TaskCallback,
    ) -> Result<Option<PathBuf>> {
        let event = {
            let mut state = lock(&self.state)?;
            if state
                .active
                .as_ref()
                .is_some_and(|active| active.id == task_id)
            {
                state.active = None;
            }
            state.trackers.remove(task_id.as_str());
            let (event_state, output_path, error_category, error_code) = match &result {
                Ok(output) => (TaskState::Completed, output.clone(), None, None),
                Err(error) if error.category() == "cancelled" => {
                    (TaskState::Cancelled, None, None, None)
                }
                Err(error) => (
                    TaskState::Failed,
                    None,
                    Some(error.category()),
                    Some(error.code()),
                ),
            };
            if let Some(status) = state.statuses.get_mut(task_id.as_str()) {
                status.state = event_state;
                status.error_category = error_category;
                status.error_code = error_code;
                status.output_path = output_path.clone();
            }
            match event_state {
                TaskState::Completed => TaskEvent::Completed(TaskCompletion {
                    task_id: task_id.clone(),
                    task_type,
                    output_path,
                }),
                TaskState::Cancelled => TaskEvent::Cancelled(TaskCompletion {
                    task_id: task_id.clone(),
                    task_type,
                    output_path: None,
                }),
                TaskState::Failed => TaskEvent::Failed(TaskFailure {
                    task_id: task_id.clone(),
                    task_type,
                    error_category: error_category.unwrap_or("io_error"),
                    error_code: error_code.unwrap_or(4_000),
                }),
                _ => unreachable!(),
            }
        };
        callback(event);
        result
    }
}

fn reserve_locked(state: &mut ManagerState, task_type: TaskType, total: u64) -> Result<TaskId> {
    if state.active.is_some() {
        return Err(VaultError::ResourceExhausted);
    }
    let id = TaskId::new(new_id()?);
    let cancel = CancellationToken::default();
    state.active = Some(ActiveTask {
        id: id.clone(),
        cancel,
    });
    let mut tracker = ProgressTracker::new(id.as_str().to_owned(), task_type, total);
    tracker.start();
    let status = tracker.status();
    state.statuses.insert(id.as_str().to_owned(), status);
    state.trackers.insert(id.as_str().to_owned(), tracker);
    trim_statuses(state);
    Ok(id)
}

fn purge_expired(state: &mut ManagerState, ttl: Duration) {
    state
        .preflights
        .retain(|_, session| session.created_at.elapsed() <= ttl);
}

fn new_id() -> Result<String> {
    random_hex::<16>()
}

/// 取文件名单一组件名，用于批量任务的「当前文件名」展示。
fn file_name_of(path: &std::path::Path) -> String {
    path.file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("file")
        .to_owned()
}

fn trim_statuses(state: &mut ManagerState) {
    const MAX_STATUSES: usize = 32;
    if state.statuses.len() <= MAX_STATUSES {
        return;
    }
    let active = state.active.as_ref().map(|active| active.id.as_str());
    let key = state
        .statuses
        .keys()
        .find(|key| active.is_none_or(|active| key.as_str() != active))
        .cloned();
    if let Some(key) = key {
        state.statuses.remove(&key);
        state.trackers.remove(&key);
    }
}
