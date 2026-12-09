#![forbid(unsafe_code)]

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};
use vault_core::{CancellationToken, CleanupJournal, SecretString, VaultError, random_hex};
use vault_manager_core::{
    Asset, AssetPage, AssetQuery, AssetSort, ExportReport, Folder, ImportDuplicateGroup,
    ImportOptions, ImportPreflight, ImportReport, OrphanReport, PurgeReport, Tag, TaskProgress,
    ThumbnailResult, VaultInfo, VaultSettings, VaultStatus, VerificationIssue, VerificationReport,
    VerifyMode, asset_category,
};
use vault_manager_media::parse_asset_id;
use vault_manager_store::{VAULT_EXTENSION, validate_relative_name};

use crate::registry::{RegistryEntry, VaultRegistry};
use crate::{AppState, SafeError};

pub const MANAGER_TASK_EVENT: &str = "manager://task";
static NEXT_TASK_ID: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VaultStatusDto {
    pub path: Option<String>,
    pub locked: bool,
    pub format_version: u16,
}

impl From<VaultStatus> for VaultStatusDto {
    fn from(value: VaultStatus) -> Self {
        Self {
            path: value.path.map(|path| path.to_string_lossy().into_owned()),
            locked: value.locked,
            format_version: value.format_version,
        }
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VaultInfoDto {
    pub vault_name: String,
    pub asset_count: usize,
    pub folder_count: usize,
    pub tag_count: usize,
    pub total_bytes: u64,
    pub format_version: u16,
    pub manifest_generation: u64,
}

impl From<VaultInfo> for VaultInfoDto {
    fn from(value: VaultInfo) -> Self {
        Self {
            vault_name: value.vault_name,
            asset_count: value.asset_count,
            folder_count: value.folder_count,
            tag_count: value.tag_count,
            total_bytes: value.total_bytes,
            format_version: value.format_version,
            manifest_generation: value.manifest_generation,
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VaultSettingsDto {
    pub auto_lock_minutes: u32,
    pub default_sort: u8,
    pub view_mode: u8,
}

impl From<VaultSettings> for VaultSettingsDto {
    fn from(value: VaultSettings) -> Self {
        Self {
            auto_lock_minutes: value.auto_lock_minutes,
            default_sort: value.default_sort,
            view_mode: value.view_mode,
        }
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AssetDto {
    pub asset_id: String,
    pub name: String,
    pub original_size: u64,
    pub mime: String,
    pub folder_id: String,
    pub tag_ids: Vec<String>,
    pub favorite: bool,
    pub imported_at: i64,
    pub object_id: String,
    pub thumb_id: String,
    pub deleted: bool,
    pub deleted_at: i64,
    pub trash_group: String,
    pub progress: String,
    pub progress_at: i64,
    pub category: &'static str,
}

impl From<Asset> for AssetDto {
    fn from(value: Asset) -> Self {
        Self {
            asset_id: hex(&value.asset_id),
            name: value.name.to_string(),
            original_size: value.original_size,
            mime: value.mime.to_string(),
            folder_id: hex(&value.folder_id),
            tag_ids: value.tag_ids.iter().map(hex).collect(),
            favorite: value.favorite,
            imported_at: value.imported_at,
            object_id: hex(&value.object_id),
            thumb_id: hex(&value.thumb_id),
            deleted: value.deleted,
            deleted_at: value.deleted_at,
            trash_group: hex(&value.trash_group),
            progress: value.progress.to_string(),
            progress_at: value.progress_at,
            category: asset_category(&value),
        }
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FolderDto {
    pub id: String,
    pub parent_id: String,
    pub name: String,
    pub sort_order: u32,
    pub deleted: bool,
    pub deleted_at: i64,
    pub trash_group: String,
}

impl From<Folder> for FolderDto {
    fn from(value: Folder) -> Self {
        Self {
            id: hex(&value.id),
            parent_id: hex(&value.parent_id),
            name: value.name.to_string(),
            sort_order: value.sort_order,
            deleted: value.deleted,
            deleted_at: value.deleted_at,
            trash_group: hex(&value.trash_group),
        }
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TagDto {
    pub id: String,
    pub name: String,
}

impl From<Tag> for TagDto {
    fn from(value: Tag) -> Self {
        Self {
            id: hex(&value.id),
            name: value.name.to_string(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AssetSortDto {
    #[default]
    Name,
    ImportedAt,
    Size,
    Type,
}

impl From<AssetSortDto> for AssetSort {
    fn from(value: AssetSortDto) -> Self {
        match value {
            AssetSortDto::Name => Self::Name,
            AssetSortDto::ImportedAt => Self::ImportedAt,
            AssetSortDto::Size => Self::Size,
            AssetSortDto::Type => Self::Type,
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AssetQueryDto {
    #[serde(default)]
    pub text: String,
    pub folder_id: Option<String>,
    #[serde(default)]
    pub tag_ids: Vec<String>,
    #[serde(default)]
    pub favorite_only: bool,
    #[serde(default)]
    pub tagged_only: bool,
    #[serde(default)]
    pub trash: bool,
    pub category: Option<String>,
    #[serde(default)]
    pub recent: bool,
    pub descending: Option<bool>,
    #[serde(default)]
    pub sort: AssetSortDto,
    #[serde(default)]
    pub offset: usize,
    #[serde(default = "default_limit")]
    pub limit: usize,
}

fn default_limit() -> usize {
    100
}

impl TryFrom<AssetQueryDto> for AssetQuery {
    type Error = VaultError;

    fn try_from(value: AssetQueryDto) -> Result<Self, Self::Error> {
        if value
            .category
            .as_deref()
            .is_some_and(|category| !vault_manager_core::ASSET_CATEGORIES.contains(&category))
        {
            return Err(VaultError::InvalidInput("invalid asset category"));
        }
        Ok(Self {
            text: value.text,
            folder_id: value.folder_id.as_deref().map(parse_id).transpose()?,
            tag_ids: parse_ids(&value.tag_ids)?,
            favorite_only: value.favorite_only,
            tagged_only: value.tagged_only,
            trash: value.trash,
            category: value.category,
            recent: value.recent,
            descending: value.descending,
            sort: value.sort.into(),
            offset: value.offset,
            limit: value.limit,
        })
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AssetPageDto {
    pub assets: Vec<AssetDto>,
    pub total: usize,
    pub snapshot_generation: u64,
}

impl From<AssetPage> for AssetPageDto {
    fn from(value: AssetPage) -> Self {
        Self {
            assets: value.assets.into_iter().map(Into::into).collect(),
            total: value.total,
            snapshot_generation: value.snapshot_generation,
        }
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PurgeReportDto {
    pub assets: u64,
    pub folders: u64,
    pub objects_deleted: u64,
    pub thumbnails_deleted: u64,
    pub failures: Vec<String>,
}

impl From<PurgeReport> for PurgeReportDto {
    fn from(value: PurgeReport) -> Self {
        Self {
            assets: value.assets,
            folders: value.folders,
            objects_deleted: value.objects_deleted,
            thumbnails_deleted: value.thumbnails_deleted,
            failures: value.failures,
        }
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OrphanReportDto {
    pub objects: Vec<String>,
    pub thumbnails: Vec<String>,
}

impl From<OrphanReport> for OrphanReportDto {
    fn from(value: OrphanReport) -> Self {
        Self {
            objects: value.objects,
            thumbnails: value.thumbnails,
        }
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ThumbnailResultDto {
    pub asset_id: String,
    pub thumb_id: String,
    pub width: u16,
    pub height: u16,
    pub replaced: bool,
}

impl From<ThumbnailResult> for ThumbnailResultDto {
    fn from(value: ThumbnailResult) -> Self {
        Self {
            asset_id: hex(&value.asset_id),
            thumb_id: hex(&value.thumb_id),
            width: value.width,
            height: value.height,
            replaced: value.replaced,
        }
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SkippedFileDto {
    pub path: String,
    pub reason: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileTaskReportDto {
    pub processed: u64,
    pub bytes: u64,
    pub cancelled: bool,
    pub skipped: Vec<SkippedFileDto>,
}

impl From<ImportReport> for FileTaskReportDto {
    fn from(value: ImportReport) -> Self {
        Self {
            processed: value.imported,
            bytes: value.bytes,
            cancelled: value.cancelled,
            skipped: value
                .skipped
                .into_iter()
                .map(|value| SkippedFileDto {
                    path: value.path.to_string_lossy().into_owned(),
                    reason: value.reason,
                })
                .collect(),
        }
    }
}

impl From<ExportReport> for FileTaskReportDto {
    fn from(value: ExportReport) -> Self {
        Self {
            processed: value.exported,
            bytes: value.bytes,
            cancelled: value.cancelled,
            skipped: value
                .skipped
                .into_iter()
                .map(|value| SkippedFileDto {
                    path: value.path.to_string_lossy().into_owned(),
                    reason: value.reason,
                })
                .collect(),
        }
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ManagerTaskStatusDto {
    pub task_id: String,
    pub task_type: String,
    pub state: String,
    pub files_total: u64,
    pub files_done: u64,
    pub bytes_total: u64,
    pub bytes_done: u64,
    pub bytes_per_second: u64,
    pub eta_seconds: Option<u64>,
    pub current_file: Option<String>,
    pub error_category: Option<String>,
    pub error_code: Option<u32>,
    pub report: Option<FileTaskReportDto>,
    pub verification: Option<VerificationReportDto>,
}

#[derive(Clone)]
pub struct ManagerTaskEntry {
    pub cancel: CancellationToken,
    pub status: Arc<Mutex<ManagerTaskStatusDto>>,
    started_at: Instant,
}

#[derive(Default)]
pub struct ManagerTasks {
    inner: Mutex<HashMap<String, ManagerTaskEntry>>,
}

impl ManagerTasks {
    pub(crate) fn start(&self, task_type: &str) -> (String, ManagerTaskEntry) {
        let task_id = random_hex::<16>().unwrap_or_else(|_| {
            format!(
                "manager-task-{}",
                NEXT_TASK_ID.fetch_add(1, Ordering::Relaxed)
            )
        });
        let entry = ManagerTaskEntry {
            cancel: CancellationToken::default(),
            status: Arc::new(Mutex::new(ManagerTaskStatusDto {
                task_id: task_id.clone(),
                task_type: task_type.to_owned(),
                state: "running".to_owned(),
                files_total: 0,
                files_done: 0,
                bytes_total: 0,
                bytes_done: 0,
                bytes_per_second: 0,
                eta_seconds: None,
                current_file: None,
                error_category: None,
                error_code: None,
                report: None,
                verification: None,
            })),
            started_at: Instant::now(),
        };
        self.inner
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .insert(task_id.clone(), entry.clone());
        (task_id, entry)
    }

    fn get(&self, task_id: &str) -> Option<ManagerTaskEntry> {
        self.inner
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .get(task_id)
            .cloned()
    }

    fn list(&self) -> Vec<ManagerTaskStatusDto> {
        self.inner
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .values()
            .map(|entry| snapshot(&entry.status))
            .collect()
    }

    pub(crate) fn cancel_all(&self) {
        let entries: Vec<_> = self
            .inner
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .values()
            .cloned()
            .collect();
        for entry in entries {
            entry.cancel.cancel();
        }
    }
}

fn snapshot(status: &Mutex<ManagerTaskStatusDto>) -> ManagerTaskStatusDto {
    status
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .clone()
}

pub(crate) fn emit_status(app: &AppHandle, status: &Mutex<ManagerTaskStatusDto>) {
    let _ = app.emit(MANAGER_TASK_EVENT, snapshot(status));
}

fn apply_progress(entry: &ManagerTaskEntry, progress: TaskProgress) {
    let now = Instant::now();
    let speed = {
        let elapsed = now.duration_since(entry.started_at).as_secs_f64();
        if elapsed > 0.0 {
            (progress.bytes_done as f64 / elapsed) as u64
        } else {
            0
        }
    };
    let eta_seconds = (speed > 0 && progress.bytes_total > progress.bytes_done).then(|| {
        progress
            .bytes_total
            .saturating_sub(progress.bytes_done)
            .div_ceil(speed)
    });
    let mut status = entry
        .status
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    status.files_total = progress.files_total;
    status.files_done = progress.files_done;
    status.bytes_total = progress.bytes_total;
    status.bytes_done = progress.bytes_done;
    status.bytes_per_second = speed;
    status.eta_seconds = eta_seconds;
    status.current_file = progress
        .current_file
        .map(|path| path.to_string_lossy().into_owned());
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VerificationIssueDto {
    pub kind: &'static str,
    pub id: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VerificationReportDto {
    pub mode: String,
    pub checked_objects: usize,
    pub checked_thumbnails: usize,
    pub issues: Vec<VerificationIssueDto>,
}

impl From<VerificationReport> for VerificationReportDto {
    fn from(value: VerificationReport) -> Self {
        Self {
            mode: match value.mode {
                VerifyMode::Structure => "structure",
                VerifyMode::Manifest => "manifest",
                VerifyMode::Full => "full",
            }
            .to_owned(),
            checked_objects: value.checked_objects,
            checked_thumbnails: value.checked_thumbnails,
            issues: value
                .issues
                .into_iter()
                .map(|value| VerificationIssueDto {
                    kind: value.kind,
                    id: value.id,
                })
                .collect(),
        }
    }
}

impl From<VerificationIssue> for VerificationIssueDto {
    fn from(value: VerificationIssue) -> Self {
        Self {
            kind: value.kind,
            id: value.id,
        }
    }
}

#[tauri::command]
pub fn verify_vault(app: AppHandle, mode: String) -> Result<String, SafeError> {
    let mode = match mode.as_str() {
        "structure" => VerifyMode::Structure,
        "manifest" => VerifyMode::Manifest,
        "full" => VerifyMode::Full,
        _ => return Err(VaultError::InvalidInput("invalid verification mode").into()),
    };
    let (task_id, entry) = app.state::<AppState>().manager_tasks.start("verify");
    let task_app = app.clone();
    let status = Arc::clone(&entry.status);
    let cancel = entry.cancel.clone();
    std::thread::spawn(move || {
        emit_status(&task_app, &status);
        let mut progress = |value| {
            apply_progress(&entry, value);
            emit_status(&task_app, &status);
        };
        let result =
            task_app
                .state::<AppState>()
                .vault_manager
                .verify_vault(mode, &cancel, &mut progress);
        let mut task_status = status.lock().unwrap_or_else(|error| error.into_inner());
        match result {
            Ok(report) => {
                task_status.state = "completed".to_owned();
                task_status.verification = Some(report.into());
            }
            Err(error) => {
                task_status.state = if error.category() == "cancelled" {
                    "cancelled".to_owned()
                } else {
                    "failed".to_owned()
                };
                let safe = error.safe_error();
                task_status.error_category = Some(safe.category.to_owned());
                task_status.error_code = Some(safe.code);
            }
        }
        drop(task_status);
        emit_status(&task_app, &status);
    });
    Ok(task_id)
}

#[tauri::command]
pub fn create_vault(
    app: AppHandle,
    parent_dir: String,
    name: String,
    password: String,
) -> Result<VaultInfoDto, SafeError> {
    app.state::<AppState>()
        .vault_manager
        .create_vault(PathBuf::from(parent_dir), &name, &password)
        .map_err(SafeError::from)?;
    let status = app.state::<AppState>().vault_manager.get_vault_status();
    if let Some(path) = status.path {
        let key = app
            .state::<AppState>()
            .vault_manager
            .peek_vault_id(&path)
            .ok()
            .map(|vault_id| hex_id(&vault_id));
        if let Some(vault_id) = key {
            let display_name = app
                .state::<AppState>()
                .vault_manager
                .get_vault_info()
                .map(|info| info.vault_name)
                .unwrap_or(name);
            // 注册表写入失败不应让创建失败：best-effort。
            let _ = touch_registry_after_unlock(&app, &path, &vault_id, display_name);
        }
    }
    app.state::<AppState>()
        .vault_manager
        .get_vault_info()
        .map(Into::into)
        .map_err(SafeError::from)
}

#[tauri::command]
pub fn open_vault(
    app: AppHandle,
    path: String,
    password: Option<String>,
    recovery_code: Option<String>,
    register: Option<bool>,
) -> Result<VaultInfoDto, SafeError> {
    if password.is_some() == recovery_code.is_some() {
        return Err(VaultError::InvalidInput("provide exactly one credential").into());
    }
    let vault_path = PathBuf::from(path);
    let key = app
        .state::<AppState>()
        .vault_manager
        .peek_vault_id(&vault_path)
        .ok()
        .map(|vault_id| hex_id(&vault_id));
    if let Some(key) = key.as_deref() {
        app.state::<AppState>()
            .rate_limiter
            .check(key)
            .map_err(SafeError::from)?;
    }
    let result = match (password.as_deref(), recovery_code.as_deref()) {
        (Some(password), None) => app
            .state::<AppState>()
            .vault_manager
            .open_vault(&vault_path, password),
        (None, Some(recovery)) => app
            .state::<AppState>()
            .vault_manager
            .open_vault_with_recovery(&vault_path, recovery),
        _ => Err(VaultError::InvalidInput("provide exactly one credential")),
    };
    match result {
        Ok(()) => {
            record_rate_limit_success(&app, key.as_deref());
            if let Some(vault_id) = key.as_deref()
                && register.unwrap_or(true)
            {
                // 默认登记到注册表；register=false 表示用户选择「不注册」（仅手动解锁）。
                let name = app
                    .state::<AppState>()
                    .vault_manager
                    .get_vault_info()
                    .map(|info| info.vault_name)
                    .unwrap_or_default();
                // 注册表写入失败不应让解锁失败：best-effort。
                let _ = touch_registry_after_unlock(&app, &vault_path, vault_id, name);
            }
        }
        Err(error) => {
            record_rate_limit_failure(&app, key.as_deref(), &error);
            return Err(error.into());
        }
    }
    app.state::<AppState>()
        .vault_manager
        .get_vault_info()
        .map(Into::into)
        .map_err(SafeError::from)
}

#[tauri::command]
pub fn reset_vault_password(app: AppHandle, new_password: String) -> Result<(), SafeError> {
    app.state::<AppState>()
        .vault_manager
        .reset_vault_password(&new_password)
        .map_err(SafeError::from)
}

#[tauri::command]
pub fn open_vault_previous_generation(
    app: AppHandle,
    path: String,
    password: String,
    register: Option<bool>,
) -> Result<VaultInfoDto, SafeError> {
    let vault_path = PathBuf::from(&path);
    let key = app
        .state::<AppState>()
        .vault_manager
        .peek_vault_id(&vault_path)
        .ok()
        .map(|vault_id| hex_id(&vault_id));
    if let Some(key) = key.as_deref() {
        app.state::<AppState>()
            .rate_limiter
            .check(key)
            .map_err(SafeError::from)?;
    }
    match app
        .state::<AppState>()
        .vault_manager
        .open_vault_previous_header(&vault_path, &password)
    {
        Ok(()) => {
            record_rate_limit_success(&app, key.as_deref());
            if let Some(vault_id) = key.as_deref()
                && register.unwrap_or(true)
            {
                let name = app
                    .state::<AppState>()
                    .vault_manager
                    .get_vault_info()
                    .map(|info| info.vault_name)
                    .unwrap_or_default();
                let _ = touch_registry_after_unlock(&app, &vault_path, vault_id, name);
            }
        }
        Err(error) => {
            record_rate_limit_failure(&app, key.as_deref(), &error);
            return Err(error.into());
        }
    }
    app.state::<AppState>()
        .vault_manager
        .get_vault_info()
        .map(Into::into)
        .map_err(SafeError::from)
}

#[tauri::command]
pub fn get_rate_limit_status(app: AppHandle, path: Option<String>) -> u64 {
    let key = path
        .and_then(|path| {
            app.state::<AppState>()
                .vault_manager
                .peek_vault_id(PathBuf::from(path))
                .ok()
        })
        .map(|vault_id| hex_id(&vault_id))
        .unwrap_or_default();
    app.state::<AppState>().rate_limiter.remaining(&key)
}

#[tauri::command]
pub fn get_recovery_status(app: AppHandle) -> Result<bool, SafeError> {
    app.state::<AppState>()
        .vault_manager
        .has_recovery_slot()
        .map_err(SafeError::from)
}

#[tauri::command]
pub fn begin_recovery_setup(app: AppHandle, current_password: String) -> Result<String, SafeError> {
    let key = app
        .state::<AppState>()
        .vault_manager
        .current_vault_id()
        .ok()
        .map(|vault_id| hex_id(&vault_id));
    if let Some(key) = key.as_deref() {
        app.state::<AppState>()
            .rate_limiter
            .check(key)
            .map_err(SafeError::from)?;
    }
    match app
        .state::<AppState>()
        .vault_manager
        .begin_recovery_setup(&current_password)
    {
        Ok(code) => {
            record_rate_limit_success(&app, key.as_deref());
            Ok(code)
        }
        Err(error) => {
            record_rate_limit_failure(&app, key.as_deref(), &error);
            Err(error.into())
        }
    }
}

#[tauri::command]
pub fn commit_recovery_setup(app: AppHandle) -> Result<(), SafeError> {
    app.state::<AppState>()
        .vault_manager
        .commit_recovery_setup()
        .map_err(SafeError::from)
}

#[tauri::command]
pub fn cancel_recovery_setup(app: AppHandle) -> Result<(), SafeError> {
    app.state::<AppState>()
        .vault_manager
        .cancel_recovery_setup()
        .map_err(SafeError::from)
}

pub(crate) fn hex_id(value: &[u8]) -> String {
    value.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs() as i64)
        .unwrap_or(0)
}

/// 凭据校验成功后清零失败计数（无 vault_id 时无事可做）。
fn record_rate_limit_success(app: &AppHandle, key: Option<&str>) {
    if let Some(key) = key {
        app.state::<AppState>().rate_limiter.success(key);
    }
}

/// 凭据错误（密码错误或容器损坏）时累计失败计数；其余错误不参与限速。
fn record_rate_limit_failure(app: &AppHandle, key: Option<&str>, error: &VaultError) {
    if let Some(key) = key
        && matches!(error.category(), "wrong_password" | "corrupt")
    {
        app.state::<AppState>().rate_limiter.failure(key);
    }
}

/// 解锁成功后更新注册表条目（显示名、最后使用时间）并记住上次保险箱。
fn touch_registry_after_unlock(
    app: &AppHandle,
    path: &Path,
    vault_id_hex: &str,
    name: String,
) -> Result<(), SafeError> {
    let state = app.state::<AppState>();
    let path_text = path.to_string_lossy().into_owned();
    let now = unix_now();
    let mut entries = state.registry.load();
    let created_at = entries
        .iter()
        .find(|entry| entry.path == path_text)
        .map(|entry| entry.created_at)
        .unwrap_or(now);
    VaultRegistry::upsert(
        &mut entries,
        RegistryEntry {
            vault_id: vault_id_hex.to_owned(),
            name,
            path: path_text,
            created_at,
            last_used_at: now,
        },
    );
    state.registry.save(&entries).map_err(SafeError::from)?;
    set_last_vault_id(app, vault_id_hex)
}

/// 更新全局设置中的上次保险箱 ID；未变化时不写盘。
fn set_last_vault_id(app: &AppHandle, vault_id_hex: &str) -> Result<(), SafeError> {
    let state = app.state::<AppState>();
    let settings = {
        let guard = state
            .settings
            .lock()
            .map_err(|_| VaultError::ResourceExhausted)?;
        let mut cloned = guard.clone();
        if cloned.last_vault_id.as_deref() == Some(vault_id_hex) {
            return Ok(());
        }
        cloned.last_vault_id = Some(vault_id_hex.to_owned());
        cloned
    };
    state.save_settings(&settings).map_err(SafeError::from)
}

/// 若注册表中被移除条目的 vault_id 正是上次保险箱，则清空该字段。
fn clear_last_vault_if(app: &AppHandle, vault_id_hex: &str) -> Result<(), SafeError> {
    let state = app.state::<AppState>();
    let settings = {
        let guard = state
            .settings
            .lock()
            .map_err(|_| VaultError::ResourceExhausted)?;
        if guard.last_vault_id.as_deref() != Some(vault_id_hex) {
            return Ok(());
        }
        let mut cloned = guard.clone();
        cloned.last_vault_id = None;
        cloned
    };
    state.save_settings(&settings).map_err(SafeError::from)
}

#[tauri::command]
pub fn lock_vault(app: AppHandle) -> Result<VaultStatusDto, SafeError> {
    app.state::<AppState>()
        .lock_vault()
        .map_err(SafeError::from)?;
    // ADR-0028：锁定即关闭全部查看器窗口。
    crate::viewer::close_all(&app);
    Ok(app
        .state::<AppState>()
        .vault_manager
        .get_vault_status()
        .into())
}

/// 读取保险箱注册表（明文索引，解锁前可读）。
#[tauri::command]
pub fn list_vaults(app: AppHandle) -> Result<Vec<RegistryEntry>, SafeError> {
    Ok(app.state::<AppState>().registry.load())
}

/// 将已有 `.pvmvault` 目录加入注册表；路径已注册时更新而非新增。
#[tauri::command]
pub fn register_vault(app: AppHandle, path: String) -> Result<RegistryEntry, SafeError> {
    let vault_path = PathBuf::from(&path);
    let vault_id = app
        .state::<AppState>()
        .vault_manager
        .peek_vault_id(&vault_path)
        .map_err(SafeError::from)?;
    let display_name = vault_path
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_else(|| vault_path.to_string_lossy().into_owned());
    let now = unix_now();
    let state = app.state::<AppState>();
    let mut entries = state.registry.load();
    let created_at = entries
        .iter()
        .find(|entry| entry.path == path)
        .map(|entry| entry.created_at)
        .unwrap_or(now);
    let entry = RegistryEntry {
        vault_id: hex_id(&vault_id),
        name: display_name,
        path,
        created_at,
        last_used_at: now,
    };
    VaultRegistry::upsert(&mut entries, entry.clone());
    state.registry.save(&entries).map_err(SafeError::from)?;
    Ok(entry)
}

/// 从注册表移除条目（只删注册、不删保险箱目录）；若是上次保险箱则清空。
#[tauri::command]
pub fn unregister_vault(app: AppHandle, path: String) -> Result<(), SafeError> {
    let state = app.state::<AppState>();
    let mut entries = state.registry.load();
    let removed_vault_id = entries
        .iter()
        .find(|entry| entry.path == path)
        .map(|entry| entry.vault_id.clone());
    if VaultRegistry::remove_by_path(&mut entries, &path) {
        state.registry.save(&entries).map_err(SafeError::from)?;
    }
    if let Some(vault_id) = removed_vault_id {
        clear_last_vault_if(&app, &vault_id)?;
    }
    Ok(())
}

/// 删除保险箱：密码或恢复码验证 + 物理删除目录 + 移除注册；不可恢复。
#[tauri::command]
pub fn delete_vault(
    app: AppHandle,
    path: String,
    password: Option<String>,
    recovery_code: Option<String>,
) -> Result<(), SafeError> {
    if password.is_some() == recovery_code.is_some() {
        return Err(VaultError::InvalidInput("provide exactly one credential").into());
    }
    let vault_path = PathBuf::from(&path);
    let key = app
        .state::<AppState>()
        .vault_manager
        .peek_vault_id(&vault_path)
        .ok()
        .map(|vault_id| hex_id(&vault_id));
    if let Some(key) = key.as_deref() {
        app.state::<AppState>()
            .rate_limiter
            .check(key)
            .map_err(SafeError::from)?;
    }
    let result = app.state::<AppState>().vault_manager.delete_vault(
        &vault_path,
        password.as_deref(),
        recovery_code.as_deref(),
    );
    match result {
        Ok(()) => {
            record_rate_limit_success(&app, key.as_deref());
            let state = app.state::<AppState>();
            let mut entries = state.registry.load();
            let removed_vault_id = entries
                .iter()
                .find(|entry| entry.path == path)
                .map(|entry| entry.vault_id.clone());
            VaultRegistry::remove_by_path(&mut entries, &path);
            state.registry.save(&entries).map_err(SafeError::from)?;
            if let Some(vault_id) = removed_vault_id {
                clear_last_vault_if(&app, &vault_id)?;
            }
            Ok(())
        }
        Err(error) => {
            record_rate_limit_failure(&app, key.as_deref(), &error);
            Err(error.into())
        }
    }
}

/// 重命名保险箱（解锁态）：目标路径冲突检查 → Manifest 显示名 → 注册表 → 目录名 + 会话重定位；任一步失败向前回滚。
#[tauri::command]
pub fn rename_vault(app: AppHandle, new_name: String) -> Result<VaultInfoDto, SafeError> {
    let trimmed = new_name.trim();
    validate_relative_name(trimmed).map_err(SafeError::from)?;
    let state = app.state::<AppState>();
    let old_info = state
        .vault_manager
        .get_vault_info()
        .map_err(SafeError::from)?;
    if trimmed == old_info.vault_name {
        return Ok(old_info.into());
    }
    // 冲突检查放在最前：目标路径已存在则拒绝，避免无谓的 Manifest 提交。
    let old_path = state
        .vault_manager
        .get_vault_status()
        .path
        .ok_or(VaultError::InvalidInput("invalid vault path"))?;
    let parent = old_path
        .parent()
        .ok_or(VaultError::InvalidInput("invalid vault path"))?;
    let new_path = parent.join(format!("{trimmed}.{VAULT_EXTENSION}"));
    if new_path.exists() {
        return Err(VaultError::ManagerTargetExists.into());
    }
    let old_path_text = old_path.to_string_lossy().into_owned();
    let new_path_text = new_path.to_string_lossy().into_owned();
    // ① 写 Manifest 新一代（显示名）。
    state
        .vault_manager
        .rename_vault(trimmed)
        .map_err(SafeError::from)?;
    // ② 原子更新注册表：移除旧路径条目、写入新路径条目，避免同路径去重追加造成重复。
    let mut entries = state.registry.load();
    let old_entry = entries
        .iter()
        .find(|entry| entry.path == old_path_text)
        .cloned();
    let mut updated_entry = old_entry.clone();
    if let Some(entry) = updated_entry.as_mut() {
        entry.name = trimmed.to_owned();
        entry.path = new_path_text.clone();
        entry.last_used_at = unix_now();
    }
    VaultRegistry::remove_by_path(&mut entries, &old_path_text);
    if let Some(entry) = updated_entry.as_ref() {
        VaultRegistry::upsert(&mut entries, entry.clone());
    }
    state.registry.save(&entries).map_err(SafeError::from)?;
    // ③ 重命名目录：引擎内释放旧锁 → 移动目录 → 获取新锁（Windows 不允许移动含打开句柄的目录）。
    if let Err(error) = state.vault_manager.rename_vault_directory(trimmed) {
        // 目录改名失败：回滚 Manifest 显示名与注册表。
        let _ = state.vault_manager.rename_vault(&old_info.vault_name);
        rollback_registry(&state, &new_path_text, old_entry);
        return Err(error.into());
    }
    app.state::<AppState>()
        .vault_manager
        .get_vault_info()
        .map(Into::into)
        .map_err(SafeError::from)
}

/// 回滚注册表：移除新路径条目，恢复旧路径条目。
fn rollback_registry(state: &AppState, new_path_text: &str, old_entry: Option<RegistryEntry>) {
    let mut rollback = state.registry.load();
    VaultRegistry::remove_by_path(&mut rollback, new_path_text);
    if let Some(entry) = old_entry {
        VaultRegistry::upsert(&mut rollback, entry);
    }
    let _ = state.registry.save(&rollback);
}

#[tauri::command]
pub fn record_activity(app: AppHandle) {
    app.state::<AppState>().vault_manager.record_activity();
}

#[tauri::command]
pub fn get_vault_status(app: AppHandle) -> VaultStatusDto {
    app.state::<AppState>()
        .vault_manager
        .get_vault_status()
        .into()
}

#[tauri::command]
pub fn get_vault_info(app: AppHandle) -> Result<VaultInfoDto, SafeError> {
    app.state::<AppState>()
        .vault_manager
        .get_vault_info()
        .map(Into::into)
        .map_err(SafeError::from)
}

#[tauri::command]
pub fn get_vault_settings(app: AppHandle) -> Result<VaultSettingsDto, SafeError> {
    app.state::<AppState>()
        .vault_manager
        .get_vault_settings()
        .map(Into::into)
        .map_err(SafeError::from)
}

#[tauri::command]
pub fn update_vault_settings(
    app: AppHandle,
    settings: VaultSettingsDto,
) -> Result<VaultSettingsDto, SafeError> {
    app.state::<AppState>()
        .vault_manager
        .update_vault_settings(
            settings.auto_lock_minutes,
            settings.default_sort,
            settings.view_mode,
        )
        .map_err(SafeError::from)?;
    app.state::<AppState>()
        .vault_manager
        .get_vault_settings()
        .map(Into::into)
        .map_err(SafeError::from)
}

#[tauri::command]
pub fn change_vault_password(
    app: AppHandle,
    old_password: String,
    new_password: String,
) -> Result<(), SafeError> {
    let key = app
        .state::<AppState>()
        .vault_manager
        .current_vault_id()
        .ok()
        .map(|vault_id| hex_id(&vault_id));
    let result = app
        .state::<AppState>()
        .vault_manager
        .change_vault_password(&old_password, &new_password);
    match result {
        Ok(()) => {
            record_rate_limit_success(&app, key.as_deref());
            Ok(())
        }
        Err(error) => {
            record_rate_limit_failure(&app, key.as_deref(), &error);
            Err(error.into())
        }
    }
}

#[tauri::command]
pub fn list_assets(app: AppHandle, query: AssetQueryDto) -> Result<AssetPageDto, SafeError> {
    let query = AssetQuery::try_from(query).map_err(SafeError::from)?;
    app.state::<AppState>()
        .vault_manager
        .list_assets(&query)
        .map(Into::into)
        .map_err(SafeError::from)
}

#[tauri::command]
pub fn get_asset_detail(app: AppHandle, asset_id: String) -> Result<AssetDto, SafeError> {
    app.state::<AppState>()
        .vault_manager
        .get_asset_detail(&parse_id(&asset_id).map_err(SafeError::from)?)
        .map(Into::into)
        .map_err(SafeError::from)
}

#[tauri::command]
pub fn update_asset_metadata(
    app: AppHandle,
    asset_id: String,
    name: Option<String>,
    favorite: Option<bool>,
) -> Result<(), SafeError> {
    app.state::<AppState>()
        .vault_manager
        .update_asset_metadata(
            &parse_id(&asset_id).map_err(SafeError::from)?,
            name.as_deref(),
            favorite,
        )
        .map_err(SafeError::from)?;
    // ADR-0028：资产改名后同步查看器窗口标题。
    if let Some(name) = name {
        crate::viewer::refresh_titles(&app, &asset_id, &name);
    }
    Ok(())
}

#[tauri::command]
pub fn move_assets(
    app: AppHandle,
    asset_ids: Vec<String>,
    folder_id: String,
) -> Result<(), SafeError> {
    app.state::<AppState>()
        .vault_manager
        .move_assets(
            &parse_ids(&asset_ids).map_err(SafeError::from)?,
            parse_id(&folder_id).map_err(SafeError::from)?,
        )
        .map_err(SafeError::from)
}

#[tauri::command]
pub fn soft_delete_assets(app: AppHandle, asset_ids: Vec<String>) -> Result<String, SafeError> {
    let result = app
        .state::<AppState>()
        .vault_manager
        .soft_delete_assets(&parse_ids(&asset_ids).map_err(SafeError::from)?)
        .map(|id| hex(&id))
        .map_err(SafeError::from)?;
    // ADR-0028：资产被移入回收站时关闭其查看器窗口。
    crate::viewer::close_viewers_for_assets(&app, &asset_ids);
    Ok(result)
}

#[tauri::command]
pub fn restore_trash(app: AppHandle, groups: Vec<String>) -> Result<(), SafeError> {
    app.state::<AppState>()
        .vault_manager
        .restore_trash(&parse_ids(&groups).map_err(SafeError::from)?)
        .map_err(SafeError::from)
}

#[tauri::command]
pub fn purge_trash(app: AppHandle, groups: Vec<String>) -> Result<PurgeReportDto, SafeError> {
    let result = app
        .state::<AppState>()
        .vault_manager
        .purge_trash(&parse_ids(&groups).map_err(SafeError::from)?)
        .map(Into::into)
        .map_err(SafeError::from)?;
    // ADR-0028：彻底删除后校正已失效资产的查看器窗口。
    crate::viewer::reconcile(&app);
    Ok(result)
}

#[tauri::command]
pub fn create_folder(app: AppHandle, parent_id: String, name: String) -> Result<String, SafeError> {
    app.state::<AppState>()
        .vault_manager
        .create_folder(parse_id(&parent_id).map_err(SafeError::from)?, &name)
        .map(|id| hex(&id))
        .map_err(SafeError::from)
}

#[tauri::command]
pub fn rename_folder(app: AppHandle, folder_id: String, name: String) -> Result<(), SafeError> {
    app.state::<AppState>()
        .vault_manager
        .rename_folder(parse_id(&folder_id).map_err(SafeError::from)?, &name)
        .map_err(SafeError::from)
}

#[tauri::command]
pub fn move_folder(app: AppHandle, folder_id: String, parent_id: String) -> Result<(), SafeError> {
    app.state::<AppState>()
        .vault_manager
        .move_folder(
            parse_id(&folder_id).map_err(SafeError::from)?,
            parse_id(&parent_id).map_err(SafeError::from)?,
        )
        .map_err(SafeError::from)
}

#[tauri::command]
pub fn delete_folder(app: AppHandle, folder_id: String) -> Result<String, SafeError> {
    let result = app
        .state::<AppState>()
        .vault_manager
        .delete_folder(parse_id(&folder_id).map_err(SafeError::from)?)
        .map(|id| hex(&id))
        .map_err(SafeError::from)?;
    // ADR-0028：删除文件夹会把子资产批量移入回收站，需关闭已失效资产的查看器窗口。
    crate::viewer::reconcile(&app);
    Ok(result)
}

#[tauri::command]
pub fn list_folders(app: AppHandle) -> Result<Vec<FolderDto>, SafeError> {
    app.state::<AppState>()
        .vault_manager
        .list_folders()
        .map(|values| values.into_iter().map(Into::into).collect())
        .map_err(SafeError::from)
}

#[tauri::command]
pub fn create_tag(app: AppHandle, name: String) -> Result<String, SafeError> {
    app.state::<AppState>()
        .vault_manager
        .create_tag(&name)
        .map(|id| hex(&id))
        .map_err(SafeError::from)
}

#[tauri::command]
pub fn rename_tag(app: AppHandle, tag_id: String, name: String) -> Result<(), SafeError> {
    app.state::<AppState>()
        .vault_manager
        .rename_tag(parse_id(&tag_id).map_err(SafeError::from)?, &name)
        .map_err(SafeError::from)
}

#[tauri::command]
pub fn delete_tag(app: AppHandle, tag_id: String) -> Result<(), SafeError> {
    app.state::<AppState>()
        .vault_manager
        .delete_tag(parse_id(&tag_id).map_err(SafeError::from)?)
        .map_err(SafeError::from)
}

#[tauri::command]
pub fn list_tags(app: AppHandle) -> Result<Vec<TagDto>, SafeError> {
    app.state::<AppState>()
        .vault_manager
        .list_tags()
        .map(|values| values.into_iter().map(Into::into).collect())
        .map_err(SafeError::from)
}

#[tauri::command]
pub fn assign_tags(
    app: AppHandle,
    asset_ids: Vec<String>,
    tag_ids: Vec<String>,
) -> Result<(), SafeError> {
    app.state::<AppState>()
        .vault_manager
        .assign_tags(
            &parse_ids(&asset_ids).map_err(SafeError::from)?,
            &parse_ids(&tag_ids).map_err(SafeError::from)?,
        )
        .map_err(SafeError::from)
}

#[tauri::command]
pub fn remove_tags(
    app: AppHandle,
    asset_ids: Vec<String>,
    tag_ids: Vec<String>,
) -> Result<(), SafeError> {
    app.state::<AppState>()
        .vault_manager
        .remove_tags(
            &parse_ids(&asset_ids).map_err(SafeError::from)?,
            &parse_ids(&tag_ids).map_err(SafeError::from)?,
        )
        .map_err(SafeError::from)
}

#[tauri::command]
pub fn scan_orphans(app: AppHandle) -> Result<OrphanReportDto, SafeError> {
    app.state::<AppState>()
        .vault_manager
        .scan_orphans()
        .map(Into::into)
        .map_err(SafeError::from)
}

#[tauri::command]
pub fn purge_orphans(
    app: AppHandle,
    objects: Vec<String>,
    thumbnails: Vec<String>,
) -> Result<PurgeReportDto, SafeError> {
    app.state::<AppState>()
        .vault_manager
        .purge_orphans(&OrphanReport {
            objects,
            thumbnails,
        })
        .map(Into::into)
        .map_err(SafeError::from)
}

#[tauri::command]
pub async fn generate_thumbnail(
    app: AppHandle,
    asset_id: String,
) -> Result<ThumbnailResultDto, SafeError> {
    let id = parse_id(&asset_id).map_err(SafeError::from)?;
    tauri::async_runtime::spawn_blocking(move || {
        app.state::<AppState>()
            .vault_manager
            .generate_thumbnail(&id)
            .map(Into::into)
            .map_err(SafeError::from)
    })
    .await
    .map_err(|_| SafeError::from(VaultError::ManagerBusy))?
}

#[tauri::command]
pub async fn store_asset_thumbnail(
    app: AppHandle,
    asset_id: String,
    jpeg: Vec<u8>,
) -> Result<ThumbnailResultDto, SafeError> {
    tauri::async_runtime::spawn_blocking(move || {
        app.state::<AppState>()
            .vault_manager
            .store_thumbnail_jpeg(&parse_id(&asset_id).map_err(SafeError::from)?, &jpeg)
            .map(Into::into)
            .map_err(SafeError::from)
    })
    .await
    .map_err(|_| SafeError::from(VaultError::ManagerBusy))?
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportOptionsDto {
    pub commit_files: u64,
    pub commit_bytes: u64,
    #[serde(default)]
    pub skip_duplicates: bool,
}

impl From<ImportOptionsDto> for ImportOptions {
    fn from(value: ImportOptionsDto) -> Self {
        Self {
            commit_files: value.commit_files,
            commit_bytes: value.commit_bytes,
            skip_duplicates: value.skip_duplicates,
        }
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportDuplicateGroupDto {
    pub hash: String,
    pub name: String,
    pub size: u64,
    pub paths: Vec<String>,
    pub existing_asset_ids: Vec<String>,
}

impl From<ImportDuplicateGroup> for ImportDuplicateGroupDto {
    fn from(value: ImportDuplicateGroup) -> Self {
        Self {
            hash: value.hash,
            name: value.name,
            size: value.size,
            paths: value
                .paths
                .into_iter()
                .map(|path| path.to_string_lossy().into_owned())
                .collect(),
            existing_asset_ids: value.existing_asset_ids.iter().map(hex).collect(),
        }
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportPreflightDto {
    pub files_total: u64,
    pub bytes_total: u64,
    pub duplicates: Vec<ImportDuplicateGroupDto>,
}

impl From<ImportPreflight> for ImportPreflightDto {
    fn from(value: ImportPreflight) -> Self {
        Self {
            files_total: value.files_total,
            bytes_total: value.bytes_total,
            duplicates: value.duplicate_groups.into_iter().map(Into::into).collect(),
        }
    }
}

#[tauri::command]
pub async fn preflight_import(
    app: AppHandle,
    paths: Vec<String>,
) -> Result<ImportPreflightDto, SafeError> {
    let paths: Vec<PathBuf> = paths.into_iter().map(PathBuf::from).collect();
    tauri::async_runtime::spawn_blocking(move || {
        app.state::<AppState>()
            .vault_manager
            .preflight_import(&paths)
            .map(Into::into)
            .map_err(SafeError::from)
    })
    .await
    .map_err(|_| SafeError::from(VaultError::ManagerBusy))?
}

#[tauri::command]
pub fn import_files(
    app: AppHandle,
    paths: Vec<String>,
    folder_id: String,
    options: Option<ImportOptionsDto>,
) -> Result<String, SafeError> {
    let paths: Vec<PathBuf> = paths.into_iter().map(PathBuf::from).collect();
    let folder_id = parse_id(&folder_id).map_err(SafeError::from)?;
    let options = options.map(Into::into).unwrap_or_default();
    let (task_id, entry) = app.state::<AppState>().manager_tasks.start("import");
    let task_app = app.clone();
    let status = Arc::clone(&entry.status);
    let cancel = entry.cancel.clone();
    std::thread::spawn(move || {
        emit_status(&task_app, &status);
        let mut progress = |value| {
            apply_progress(&entry, value);
            emit_status(&task_app, &status);
        };
        let result = task_app.state::<AppState>().vault_manager.import_files(
            &paths,
            folder_id,
            options,
            &mut progress,
            &cancel,
        );
        finish_file_task(&task_app, &status, result.map(Into::into));
    });
    Ok(task_id)
}

/// ADR-0036：批量导入 `.pvault`/`.pvlt` 容器（整批共用一个密码；单容器即长度 1 的批次）。
#[tauri::command]
pub async fn preflight_import_pvlt(
    app: AppHandle,
    paths: Vec<String>,
    password: String,
) -> Result<ImportPreflightDto, SafeError> {
    let paths: Vec<PathBuf> = paths.into_iter().map(PathBuf::from).collect();
    let password = SecretString::from(password);
    tauri::async_runtime::spawn_blocking(move || {
        app.state::<AppState>()
            .vault_manager
            .preflight_import_pvlt(&paths, &password, &CancellationToken::default())
            .map(Into::into)
            .map_err(SafeError::from)
    })
    .await
    .map_err(|_| SafeError::from(VaultError::ManagerBusy))?
}

#[tauri::command]
pub fn import_pvlt_batch(
    app: AppHandle,
    paths: Vec<String>,
    password: String,
    folder_id: String,
    skip_duplicates: Option<bool>,
) -> Result<String, SafeError> {
    let paths: Vec<PathBuf> = paths.into_iter().map(PathBuf::from).collect();
    let password = SecretString::from(password);
    let folder_id = parse_id(&folder_id).map_err(SafeError::from)?;
    let skip_duplicates = skip_duplicates.unwrap_or(false);
    if paths.is_empty() {
        // ADR-0036 决策 5：空批次直接拒绝，且不占用任务槽（早于 manager_tasks.start）。
        return Err(SafeError::from(VaultError::InvalidInput("empty batch")));
    }
    let (task_id, entry) = app.state::<AppState>().manager_tasks.start("import-pvlt");
    let task_app = app.clone();
    let status = Arc::clone(&entry.status);
    let cancel = entry.cancel.clone();
    std::thread::spawn(move || {
        emit_status(&task_app, &status);
        let mut progress = |value| {
            apply_progress(&entry, value);
            emit_status(&task_app, &status);
        };
        let result = task_app
            .state::<AppState>()
            .vault_manager
            .import_pvlt_paths(
                &paths,
                password,
                folder_id,
                skip_duplicates,
                &mut progress,
                &cancel,
            );
        finish_file_task(&task_app, &status, result.map(Into::into));
    });
    Ok(task_id)
}

#[tauri::command]
pub fn export_assets_plain(
    app: AppHandle,
    asset_ids: Vec<String>,
    destination: String,
) -> Result<String, SafeError> {
    start_export(app, asset_ids, destination, false, String::new())
}

#[tauri::command]
pub fn export_assets_pvlt(
    app: AppHandle,
    asset_ids: Vec<String>,
    password: String,
    destination: String,
) -> Result<String, SafeError> {
    start_export(app, asset_ids, destination, true, password)
}

fn start_export(
    app: AppHandle,
    asset_ids: Vec<String>,
    destination: String,
    pvlt: bool,
    password: String,
) -> Result<String, SafeError> {
    let asset_ids = parse_ids(&asset_ids).map_err(SafeError::from)?;
    let destination = PathBuf::from(destination);
    let task_type = if pvlt { "export-pvlt" } else { "export-plain" };
    let (task_id, entry) = app.state::<AppState>().manager_tasks.start(task_type);
    let task_app = app.clone();
    let status = Arc::clone(&entry.status);
    let cancel = entry.cancel.clone();
    std::thread::spawn(move || {
        emit_status(&task_app, &status);
        let mut progress = |value| {
            apply_progress(&entry, value);
            emit_status(&task_app, &status);
        };
        let result = {
            let state = task_app.state::<AppState>();
            let journal: CleanupJournal = state.journal.clone();
            if pvlt {
                state.vault_manager.export_assets_pvlt(
                    &asset_ids,
                    SecretString::from(password),
                    &destination,
                    &journal,
                    &mut progress,
                    &cancel,
                )
            } else {
                state.vault_manager.export_assets_plain(
                    &asset_ids,
                    &destination,
                    &journal,
                    &mut progress,
                    &cancel,
                )
            }
        };
        finish_file_task(&task_app, &status, result.map(Into::into));
    });
    Ok(task_id)
}

/// ADR-0036 决策 3：容器批次「一个都没成功 → failed」。
/// 去重跳过是用户在提示里主动选择的结果，不算失败；只有真实失败（密码错误、容器损坏、I/O）
/// 且没有任何容器导入成功时才判失败。
fn all_failed_batch(task_type: &str, report: &FileTaskReportDto) -> bool {
    task_type == "import-pvlt"
        && report.processed == 0
        && !report.skipped.is_empty()
        && report
            .skipped
            .iter()
            .any(|skipped| skipped.reason != "duplicate")
}

fn finish_file_task(
    app: &AppHandle,
    status: &Mutex<ManagerTaskStatusDto>,
    result: Result<FileTaskReportDto, VaultError>,
) {
    let (state, error_category, error_code) = match result {
        Ok(report) => {
            let task_type = status
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .task_type
                .clone();
            let state = if report.cancelled {
                "cancelled"
            } else if all_failed_batch(&task_type, &report) {
                // ADR-0036 决策 3：一个都没成功 → failed。跳过重复是用户的选择，不算失败。
                "failed"
            } else {
                "completed"
            };
            let mut status = status.lock().unwrap_or_else(|error| error.into_inner());
            status.report = Some(report);
            (state.to_owned(), None, None)
        }
        Err(error) => {
            let state = if error.category() == "cancelled" {
                "cancelled"
            } else {
                "failed"
            };
            let safe = error.safe_error();
            (
                state.to_owned(),
                Some(safe.category.to_owned()),
                Some(safe.code),
            )
        }
    };
    {
        let mut status = status.lock().unwrap_or_else(|error| error.into_inner());
        status.state = state;
        status.error_category = error_category;
        status.error_code = error_code;
    }
    emit_status(app, status);
}

#[tauri::command]
pub fn list_manager_tasks(app: AppHandle) -> Vec<ManagerTaskStatusDto> {
    app.state::<AppState>().manager_tasks.list()
}

#[tauri::command]
pub fn get_manager_task_status(app: AppHandle, task_id: String) -> Option<ManagerTaskStatusDto> {
    app.state::<AppState>()
        .manager_tasks
        .get(&task_id)
        .map(|entry| snapshot(&entry.status))
}

#[tauri::command]
pub fn cancel_manager_task(app: AppHandle, task_id: String) -> bool {
    let Some(entry) = app.state::<AppState>().manager_tasks.get(&task_id) else {
        return false;
    };
    entry.cancel.cancel();
    true
}

fn parse_id(value: &str) -> Result<[u8; 16], VaultError> {
    parse_asset_id(value).map_err(|_| VaultError::InvalidInput("invalid id"))
}

fn parse_ids(values: &[String]) -> Result<Vec<[u8; 16]>, VaultError> {
    values.iter().map(|value| parse_id(value)).collect()
}

fn hex(value: &[u8; 16]) -> String {
    hex_id(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report(processed: u64, reasons: &[&str]) -> FileTaskReportDto {
        FileTaskReportDto {
            processed,
            bytes: 0,
            cancelled: false,
            skipped: reasons
                .iter()
                .map(|reason| SkippedFileDto {
                    path: format!("container-{reason}.pvlt"),
                    reason: (*reason).to_owned(),
                })
                .collect(),
        }
    }

    #[test]
    fn pvlt_batch_is_failed_only_when_nothing_imported_and_a_real_failure_exists() {
        // 全部因重复被跳过：这是用户在提示里主动选的，算完成。
        assert!(!all_failed_batch(
            "import-pvlt",
            &report(0, &["duplicate", "duplicate"])
        ));
        // 全部因密码错误失败：没有任何容器成功 → 失败。
        assert!(all_failed_batch(
            "import-pvlt",
            &report(0, &["password error"])
        ));
        // 混合：重复 + 真实失败仍是一个都没成功。
        assert!(all_failed_batch(
            "import-pvlt",
            &report(0, &["duplicate", "corrupt"])
        ));
        // 有成功导入的容器 → 完成（部分成功）。
        assert!(!all_failed_batch("import-pvlt", &report(1, &["corrupt"])));
        // 其他任务类型不受该规则影响。
        assert!(!all_failed_batch(
            "export-plain",
            &report(0, &["target already exists"])
        ));
    }
}
