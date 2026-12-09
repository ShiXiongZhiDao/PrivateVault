#![forbid(unsafe_code)]

mod manager;
mod progress;
mod session;
mod types;

pub use manager::{TaskCallback, TaskHandle, TaskManager};
pub use progress::ProgressTracker;
pub use session::{DEFAULT_PREFLIGHT_TTL, PreflightInfo, PreflightSessionId};
pub use types::{
    DecryptBatchItem, EncryptBatchItem, FileOutcome, TaskCompletion, TaskEvent, TaskFailure,
    TaskId, TaskProgress, TaskState, TaskStatus, TaskType,
};
pub use vault_engine::{
    BatchKek, CancellationToken, CleanupJournal, DecryptPreflight, EncryptRequest, FilenameMode,
    JournalEntry, KdfParams, Progress, ProgressStage, SecretString, StructureReport, VaultError,
    cleanup_confirmed, inspect_container as inspect_stream, pending_temp_files, random_hex,
};
pub use vault_security::Result as VaultResult;

pub fn inspect_container(path: &std::path::Path) -> VaultResult<StructureReport> {
    let mut file = vault_engine::open_source_file(path.as_os_str()).map_err(VaultError::from)?;
    inspect_stream(&mut file)
}
