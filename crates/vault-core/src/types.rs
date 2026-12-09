use serde::{Deserialize, Serialize};
use std::fmt;
use std::path::PathBuf;

use vault_engine::ProgressStage;

#[derive(Clone, Debug, Deserialize, Eq, Hash, PartialEq, Serialize)]
#[serde(transparent)]
pub struct TaskId(String);

impl TaskId {
    pub(crate) fn new(value: String) -> Self {
        Self(value)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::str::FromStr for TaskId {
    type Err = vault_security::VaultError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        if value.len() == 32 && value.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            Ok(Self(value.to_owned()))
        } else {
            Err(vault_security::VaultError::InvalidInput("invalid task ID"))
        }
    }
}

impl fmt::Display for TaskId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum TaskType {
    Encrypt,
    Decrypt,
    Verify,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum TaskState {
    Pending,
    Running,
    Cancelling,
    Completed,
    Failed,
    Cancelled,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskStatus {
    pub task_id: TaskId,
    pub task_type: TaskType,
    pub state: TaskState,
    pub stage: Option<ProgressStage>,
    pub processed_bytes: u64,
    pub total_bytes: u64,
    pub bytes_per_second: u64,
    pub eta_seconds: Option<u64>,
    pub error_category: Option<&'static str>,
    pub error_code: Option<u32>,
    pub output_path: Option<PathBuf>,
    /// ADR-0035：批量任务的文件计数；单文件任务恒为 1。
    pub files_total: u64,
    pub files_done: u64,
    /// 当前正在处理的文件名（仅文件名，不含目录）；空闲或单文件已结束时为 None。
    pub current_file: Option<String>,
    /// 逐文件结果（成功 / 跳过 / 失败 + 原因）。单文件任务为空。
    pub outcomes: Vec<FileOutcome>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileOutcome {
    pub name: String,
    /// `success` / `skipped` / `failed`。
    pub status: &'static str,
    pub reason: Option<String>,
}

/// ADR-0035：批量加密的单文件输入。一批共用一个密码（取首项），逐项携带自己的输出配置。
pub struct EncryptBatchItem {
    pub request: vault_engine::EncryptRequest,
    pub size: u64,
}

/// ADR-0035：批量解密的单文件输入。
pub struct DecryptBatchItem {
    pub path: PathBuf,
    pub password: vault_engine::SecretString,
    pub confirmed_kdf: Option<vault_engine::KdfParams>,
    pub output_directory: PathBuf,
    pub restore_filename: Option<String>,
    pub size: u64,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskProgress {
    pub status: TaskStatus,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskCompletion {
    pub task_id: TaskId,
    pub task_type: TaskType,
    pub output_path: Option<PathBuf>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskFailure {
    pub task_id: TaskId,
    pub task_type: TaskType,
    pub error_category: &'static str,
    pub error_code: u32,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(tag = "type", content = "payload", rename_all = "lowercase")]
pub enum TaskEvent {
    Progress(TaskProgress),
    Completed(TaskCompletion),
    Failed(TaskFailure),
    Cancelled(TaskCompletion),
}
