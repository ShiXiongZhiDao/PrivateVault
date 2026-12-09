use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, WindowEvent};
use vault_core::VaultResult;
use vault_core::{
    CleanupJournal, FilenameMode, JournalEntry, KdfParams, PreflightInfo, PreflightSessionId,
    SecretString, StructureReport, TaskCallback, TaskCompletion, TaskEvent, TaskId, TaskManager,
    TaskStatus, VaultError, cleanup_confirmed, inspect_container as inspect_core,
    pending_temp_files, random_hex,
};
use vault_manager_core::ManagerService;
use vault_video_player::{PlayerConfig, PlayerError, PlayerThread};

mod autostart;
mod backup;
mod manager;
mod media;
mod rate_limit;
mod registry;
mod tray;
mod video;
mod viewer;

const TASK_PROGRESS: &str = "task://progress";
const TASK_COMPLETED: &str = "task://completed";
const TASK_FAILED: &str = "task://failed";
const TASK_CANCELLED: &str = "task://cancelled";
const OPEN_FILES: &str = "app://open-files";
const VAULT_LOCKED: &str = "vault://locked";
/// 便携版无法就地安装更新时，引导用户去公开 Release 页手动下载（ADR-0040）。
const RELEASE_PAGE: &str = "https://github.com/ShiXiongZhiDao/PrivateVault/releases";
/// 关于页外链只接受白名单 key，前端拼不出任意 URL（ADR-0041）。
const ABOUT_LINKS: &[(&str, &str)] = &[
    ("website", "https://shixiongzhidao.cn"),
    ("github", "https://github.com/ShiXiongZhiDao/PrivateVault"),
    ("gitee", "https://gitee.com/ShiXiongZhiDao/PrivateVault"),
];

fn default_auto_check_updates() -> bool {
    true
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SafeError {
    pub category: String,
    pub code: u32,
}

impl From<VaultError> for SafeError {
    fn from(error: VaultError) -> Self {
        Self {
            category: error.category().to_owned(),
            code: error.code(),
        }
    }
}

impl From<vault_security::SafeError> for SafeError {
    fn from(error: vault_security::SafeError) -> Self {
        Self {
            category: error.category.to_owned(),
            code: error.code,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeSetting {
    System,
    Light,
    Dark,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum LanguageSetting {
    System,
    Zh,
    En,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum FilenameSetting {
    Original,
    Random,
}

/// 应用启动默认进入的页面。
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum StartupPageSetting {
    #[default]
    Manager,
    Home,
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    pub theme: ThemeSetting,
    pub language: LanguageSetting,
    pub open_folder_after: bool,
    pub filename_mode: FilenameSetting,
    /// 启动默认进入「保险箱」或「加密解密页」；缺省字段（旧 settings.json）回退为「保险箱」。
    #[serde(default)]
    pub startup_page: StartupPageSetting,
    /// 上次成功解锁的保险箱 ID（hex）；用于启动直达其解锁界面。
    #[serde(default)]
    pub last_vault_id: Option<String>,
    /// 启动后是否自动检查更新；缺省字段（旧 settings.json）回退为开启（ADR-0040）。
    #[serde(default = "default_auto_check_updates")]
    pub auto_check_updates: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            theme: ThemeSetting::System,
            language: LanguageSetting::System,
            open_folder_after: true,
            filename_mode: FilenameSetting::Original,
            startup_page: StartupPageSetting::Manager,
            last_vault_id: None,
            auto_check_updates: true,
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileInfo {
    pub name: String,
    pub size: u64,
    pub is_file: bool,
}

pub struct AppState {
    pub manager: TaskManager,
    pub vault_manager: ManagerService,
    pub manager_tasks: manager::ManagerTasks,
    pub journal: CleanupJournal,
    pub settings: Mutex<AppSettings>,
    pub settings_path: PathBuf,
    pub registry: registry::VaultRegistry,
    pub rate_limiter: Arc<rate_limit::RateLimiter>,
    pub last_output: Mutex<Option<PathBuf>>,
    open_paths: Mutex<Vec<String>>,
    video_player: Mutex<Option<VideoSession>>,
    video_lifecycle: Mutex<()>,
    /// ADR-0028：查看器窗口注册表（label → 资产）与共享窗口矩形记忆路径。
    viewer_windows: viewer::ViewerWindowRegistry,
    viewer_rect_path: PathBuf,
    /// ADR-0042：托盘菜单文案语言（前端推送的生效语言：zh / en）。
    tray_language: Mutex<String>,
    /// ADR-0042：托盘「退出」已经把关闭语义改成真正退出，关闭事件不再拦截。
    exiting: AtomicBool,
}

struct VideoSession {
    thread: PlayerThread,
    asset_id: [u8; 16],
}

fn video_progress_json(position_ms: u64, duration_ms: u64) -> Option<String> {
    if duration_ms == 0 {
        return None;
    }
    if position_ms < 1_000 || position_ms.saturating_add(5_000) >= duration_ms {
        return Some(String::new());
    }
    Some(
        serde_json::json!({
            "v": 1,
            "type": "video",
            "currentTime": position_ms as f64 / 1000.0,
        })
        .to_string(),
    )
}

#[cfg(test)]
mod video_progress_tests {
    use super::video_progress_json;

    #[test]
    fn saves_mid_video_progress_and_clears_edges() {
        let value: serde_json::Value =
            serde_json::from_str(&video_progress_json(42_500, 300_000).unwrap()).unwrap();
        assert_eq!(value["v"], 1);
        assert_eq!(value["type"], "video");
        assert_eq!(value["currentTime"], 42.5);
        assert_eq!(video_progress_json(0, 300_000), Some(String::new()));
        assert_eq!(video_progress_json(500, 300_000), Some(String::new()));
        assert_eq!(video_progress_json(299_000, 300_000), Some(String::new()));
        assert_eq!(video_progress_json(42_500, 0), None);
    }
}

impl Drop for AppState {
    fn drop(&mut self) {
        self.close_video_player();
    }
}
impl AppState {
    fn load(app: &AppHandle) -> VaultResult<Self> {
        let directory = app
            .path()
            .app_config_dir()
            .map_err(|error| VaultError::Io(io::Error::other(error.to_string())))?;
        std::fs::create_dir_all(&directory).map_err(VaultError::from)?;
        let security = directory.join("security");
        std::fs::create_dir_all(&security).map_err(VaultError::from)?;
        let journal = CleanupJournal::open(directory.join("cleanup.journal"))?;
        let settings_path = directory.join("settings.json");
        let settings = load_settings(&settings_path);
        let open_paths = Mutex::new(Vec::new());
        Ok(Self {
            manager: TaskManager::new(journal.clone()),
            vault_manager: ManagerService::new(),
            manager_tasks: manager::ManagerTasks::default(),
            journal,
            settings: Mutex::new(settings),
            settings_path,
            registry: registry::VaultRegistry::open(directory.join("vaults.json")),
            rate_limiter: Arc::new(rate_limit::RateLimiter::open(
                security.join("rate_limit.dat"),
            )),
            last_output: Mutex::new(None),
            open_paths,
            video_player: Mutex::new(None),
            video_lifecycle: Mutex::new(()),
            viewer_windows: viewer::ViewerWindowRegistry::default(),
            viewer_rect_path: directory.join("viewer-window.json"),
            tray_language: Mutex::new("zh".to_owned()),
            exiting: AtomicBool::new(false),
        })
    }

    fn tray_language(&self) -> String {
        self.tray_language
            .lock()
            .map(|language| language.clone())
            .unwrap_or_else(|_| "zh".to_owned())
    }

    fn set_tray_language(&self, language: &str) {
        if let Ok(mut current) = self.tray_language.lock() {
            *current = if language == "en" { "en" } else { "zh" }.to_owned();
        }
    }

    fn mark_exiting(&self) {
        self.exiting.store(true, Ordering::SeqCst);
    }

    fn is_exiting(&self) -> bool {
        self.exiting.load(Ordering::SeqCst)
    }

    fn save_settings(&self, settings: &AppSettings) -> VaultResult<()> {
        let mut current = self
            .settings
            .lock()
            .map_err(|_| VaultError::ResourceExhausted)?;
        write_settings(&self.settings_path, settings)?;
        *current = settings.clone();
        Ok(())
    }

    fn record_output(&self, path: PathBuf) {
        if let Ok(mut output) = self.last_output.lock() {
            *output = Some(path);
        }
    }

    fn close_video_player_locked(&self) {
        let session = self
            .video_player
            .lock()
            .ok()
            .and_then(|mut slot| slot.take());
        if let Some(mut session) = session {
            session.thread.close();
        }
    }

    pub fn close_video_player(&self) {
        let _lifecycle = self.video_lifecycle.lock().map_err(|_| ());
        self.save_video_progress();
        self.close_video_player_locked();
    }

    pub fn video_player_active(&self) -> bool {
        self.video_player
            .lock()
            .ok()
            .and_then(|slot| slot.as_ref().map(|session| session.thread.is_active()))
            .unwrap_or(false)
    }

    pub fn video_player_finished(&self) -> bool {
        self.video_player
            .lock()
            .ok()
            .and_then(|slot| slot.as_ref().map(|session| session.thread.is_finished()))
            .unwrap_or(false)
    }

    pub fn save_video_progress(&self) {
        if self.vault_manager.get_vault_status().locked {
            return;
        }
        let Some((asset_id, position_ms, duration_ms)) =
            self.video_player.lock().ok().and_then(|slot| {
                slot.as_ref().map(|session| {
                    (
                        session.asset_id,
                        session.thread.position_ms(),
                        session.thread.duration_ms(),
                    )
                })
            })
        else {
            return;
        };
        let Some(progress) = video_progress_json(position_ms, duration_ms) else {
            return;
        };
        if let Err(error) = self
            .vault_manager
            .save_reading_progress(&asset_id, &progress)
        {
            vault_video_player::diagnostic_log(format!("save video progress failed: {error}"));
        }
    }

    pub fn replace_video_player(
        &self,
        config: PlayerConfig,
        asset_id: [u8; 16],
    ) -> Result<(), PlayerError> {
        let _lifecycle = match self.video_lifecycle.lock() {
            Ok(guard) => guard,
            Err(_) => {
                self.close_video_player_locked();
                return Err(PlayerError::Window(
                    "video player lifecycle poisoned".into(),
                ));
            }
        };
        if self.vault_manager.get_vault_status().locked {
            return Err(PlayerError::Window("vault is locked".into()));
        }
        self.save_video_progress();
        self.close_video_player_locked();
        let player = PlayerThread::spawn(config)?;
        let mut slot = self
            .video_player
            .lock()
            .map_err(|_| PlayerError::Window("video player state poisoned".into()))?;
        *slot = Some(VideoSession {
            thread: player,
            asset_id,
        });
        Ok(())
    }

    pub fn lock_vault(&self) -> Result<(), VaultError> {
        let _lifecycle = match self.video_lifecycle.lock() {
            Ok(guard) => guard,
            Err(_) => {
                self.close_video_player_locked();
                return Err(VaultError::ResourceExhausted);
            }
        };
        self.save_video_progress();
        self.close_video_player_locked();
        self.manager_tasks.cancel_all();
        self.vault_manager.lock_vault()
    }

    fn queue_open_paths(&self, paths: impl IntoIterator<Item = PathBuf>) -> Vec<String> {
        let accepted: Vec<String> = paths
            .into_iter()
            .filter(|path| is_pvault_file(path))
            .take(1)
            .map(|path| path.to_string_lossy().into_owned())
            .collect();
        if let Ok(mut queued) = self.open_paths.lock() {
            queued.extend(accepted.iter().cloned());
        }
        accepted
    }

    fn take_open_paths(&self) -> Vec<String> {
        self.open_paths
            .lock()
            .map(|mut paths| std::mem::take(&mut *paths))
            .unwrap_or_default()
    }
}

fn is_pvault_file(path: &Path) -> bool {
    path.is_file()
        && path
            .extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| extension.eq_ignore_ascii_case("pvault"))
}

fn load_settings(path: &Path) -> AppSettings {
    fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

fn write_settings(path: &Path, settings: &AppSettings) -> VaultResult<()> {
    let bytes = serde_json::to_vec_pretty(settings).map_err(|_| VaultError::ResourceExhausted)?;
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let filename = path
        .file_name()
        .ok_or(VaultError::InvalidInput("invalid settings path"))?;
    let (temp_path, mut file) = loop {
        let suffix = random_hex::<16>()?;
        let temp_path = parent.join(format!(".{}.{}.tmp", filename.to_string_lossy(), suffix));
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp_path)
        {
            Ok(file) => break (temp_path, file),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(VaultError::from(error)),
        }
    };

    let write_result = (|| -> VaultResult<()> {
        file.write_all(&bytes).map_err(VaultError::from)?;
        file.sync_all().map_err(VaultError::from)
    })();
    drop(file);
    let result = write_result.and_then(|()| fs::rename(&temp_path, path).map_err(VaultError::from));
    if result.is_err() {
        let _ = fs::remove_file(&temp_path);
    }
    result
}

type CommandResult<T> = std::result::Result<T, SafeError>;

fn callback(app: AppHandle) -> TaskCallback {
    std::sync::Arc::new(move |event| {
        app.state::<AppState>().record_completion(&event);
        match event {
            TaskEvent::Progress(event) => {
                let _ = app.emit(TASK_PROGRESS, event);
            }
            TaskEvent::Completed(event) => {
                let _ = app.emit(TASK_COMPLETED, event);
            }
            TaskEvent::Failed(event) => {
                let _ = app.emit(TASK_FAILED, event);
            }
            TaskEvent::Cancelled(event) => {
                let _ = app.emit(TASK_CANCELLED, event);
            }
        }
    })
}

impl AppState {
    fn record_completion(&self, event: &TaskEvent) {
        match event {
            TaskEvent::Completed(TaskCompletion {
                output_path: Some(path),
                ..
            }) => self.record_output(path.clone()),
            // 取消/失败没有产物：清空上一次的路径，避免完成页引用别的任务的目录。
            TaskEvent::Cancelled(_) | TaskEvent::Failed(_) => {
                if let Ok(mut output) = self.last_output.lock() {
                    *output = None;
                }
            }
            _ => {}
        }
    }
}

#[tauri::command]
async fn select_input_file(app: AppHandle) -> CommandResult<Option<String>> {
    let selected = tauri::async_runtime::spawn_blocking(move || {
        tauri_plugin_dialog::DialogExt::dialog(&app)
            .file()
            .blocking_pick_file()
    })
    .await
    .map_err(|_| SafeError::from(VaultError::ResourceExhausted))?;
    let path = match selected {
        Some(path) => Some(
            path.into_path()
                .map_err(|error| VaultError::Io(io::Error::other(error.to_string())))?
                .to_string_lossy()
                .into_owned(),
        ),
        None => None,
    };
    Ok(path)
}

#[tauri::command]
async fn select_input_files(app: AppHandle) -> CommandResult<Vec<String>> {
    let selected = tauri::async_runtime::spawn_blocking(move || {
        tauri_plugin_dialog::DialogExt::dialog(&app)
            .file()
            .blocking_pick_files()
    })
    .await
    .map_err(|_| SafeError::from(VaultError::ResourceExhausted))?;
    let mut paths = Vec::new();
    if let Some(selected) = selected {
        for path in selected {
            paths.push(
                path.into_path()
                    .map_err(|error| VaultError::Io(io::Error::other(error.to_string())))?
                    .to_string_lossy()
                    .into_owned(),
            );
        }
    }
    Ok(paths)
}

#[tauri::command]
async fn select_output_directory(app: AppHandle) -> CommandResult<Option<String>> {
    let selected = tauri::async_runtime::spawn_blocking(move || {
        tauri_plugin_dialog::DialogExt::dialog(&app)
            .file()
            .blocking_pick_folder()
    })
    .await
    .map_err(|_| SafeError::from(VaultError::ResourceExhausted))?;
    let path = match selected {
        Some(path) => Some(
            path.into_path()
                .map_err(|error| VaultError::Io(io::Error::other(error.to_string())))?
                .to_string_lossy()
                .into_owned(),
        ),
        None => None,
    };
    Ok(path)
}

#[tauri::command]
fn get_file_info(path: String) -> CommandResult<FileInfo> {
    let path = Path::new(&path);
    let metadata = std::fs::metadata(path).map_err(VaultError::from)?;
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or(VaultError::InvalidInput("filename is not UTF-8"))?
        .to_owned();
    Ok(FileInfo {
        name,
        size: metadata.len(),
        is_file: metadata.is_file(),
    })
}

#[tauri::command]
fn target_exists(path: String) -> CommandResult<bool> {
    Ok(Path::new(&path).exists())
}

#[tauri::command]
fn inspect_container(path: String) -> CommandResult<StructureReport> {
    inspect_core(Path::new(&path)).map_err(SafeError::from)
}

#[tauri::command]
async fn preflight_decrypt(
    app: AppHandle,
    path: String,
    password: String,
    confirmed_kdf: Option<KdfParams>,
) -> CommandResult<PreflightInfo> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        state
            .manager
            .preflight(
                PathBuf::from(path),
                SecretString::from(password),
                confirmed_kdf,
                std::sync::Arc::new(|_| {}),
            )
            .map_err(SafeError::from)
    })
    .await
    .map_err(|_| SafeError::from(VaultError::ResourceExhausted))?
}

#[tauri::command]
fn start_encrypt(
    app: AppHandle,
    input_path: String,
    output_directory: String,
    filename_mode: String,
    password: String,
) -> CommandResult<TaskId> {
    let mode = match filename_mode.as_str() {
        "original" => FilenameMode::PreserveOriginal,
        "random" => FilenameMode::Random,
        _ => {
            return Err(SafeError::from(VaultError::InvalidInput(
                "invalid filename mode",
            )));
        }
    };
    app.state::<AppState>()
        .manager
        .start_encrypt(
            vault_core::EncryptRequest {
                input_path: PathBuf::from(input_path),
                output_directory: PathBuf::from(output_directory),
                filename_mode: mode,
                password: SecretString::from(password),
            },
            callback(app.clone()),
        )
        .map_err(SafeError::from)
}

#[tauri::command]
fn start_decrypt(
    app: AppHandle,
    session_id: String,
    output_directory: String,
    restore_filename: Option<String>,
) -> CommandResult<TaskId> {
    let session_id = PreflightSessionId::from_str(&session_id)?;
    app.state::<AppState>()
        .manager
        .start_decrypt(
            &session_id,
            PathBuf::from(output_directory),
            restore_filename,
            callback(app.clone()),
        )
        .map_err(SafeError::from)
}

#[tauri::command]
fn start_verify(
    app: AppHandle,
    path: String,
    password: String,
    confirmed_kdf: Option<KdfParams>,
) -> CommandResult<TaskId> {
    app.state::<AppState>()
        .manager
        .start_verify(
            PathBuf::from(path),
            SecretString::from(password),
            confirmed_kdf,
            callback(app.clone()),
        )
        .map_err(SafeError::from)
}

/// ADR-0035：批量加密的单文件输入（命令层 DTO）。
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct BatchEncryptItemDto {
    input_path: String,
    size: u64,
}

/// ADR-0035：批量解密的单文件输入（命令层 DTO）。
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct BatchDecryptItemDto {
    path: String,
    size: u64,
    restore_filename: Option<String>,
    /// 该容器自己的确认参数；引擎要求与 Header 完全一致，故不能整批共用一个。
    confirmed_kdf: Option<KdfParams>,
}

/// ADR-0035：批量加密。整批共用一个密码与同一输出目录/文件名模式。
#[tauri::command]
fn start_batch_encrypt(
    app: AppHandle,
    items: Vec<BatchEncryptItemDto>,
    output_directory: String,
    filename_mode: String,
    password: String,
) -> CommandResult<TaskId> {
    let mode = match filename_mode.as_str() {
        "original" => FilenameMode::PreserveOriginal,
        "random" => FilenameMode::Random,
        _ => {
            return Err(SafeError::from(VaultError::InvalidInput(
                "invalid filename mode",
            )));
        }
    };
    let output_directory = PathBuf::from(output_directory);
    let password = SecretString::from(password);
    let items = items
        .into_iter()
        .map(|item| vault_core::EncryptBatchItem {
            request: vault_core::EncryptRequest {
                input_path: PathBuf::from(item.input_path),
                output_directory: output_directory.clone(),
                filename_mode: mode,
                password: password.clone(),
            },
            size: item.size,
        })
        .collect();
    app.state::<AppState>()
        .manager
        .start_batch_encrypt(items, callback(app.clone()))
        .map_err(SafeError::from)
}

/// ADR-0035：批量解密。整批共用一个密码与同一输出目录。
#[tauri::command]
fn start_batch_decrypt(
    app: AppHandle,
    items: Vec<BatchDecryptItemDto>,
    output_directory: String,
    password: String,
) -> CommandResult<TaskId> {
    let output_directory = PathBuf::from(output_directory);
    let password = SecretString::from(password);
    let items = items
        .into_iter()
        .map(|item| vault_core::DecryptBatchItem {
            path: PathBuf::from(item.path),
            password: password.clone(),
            confirmed_kdf: item.confirmed_kdf,
            output_directory: output_directory.clone(),
            restore_filename: item.restore_filename,
            size: item.size,
        })
        .collect();
    app.state::<AppState>()
        .manager
        .start_batch_decrypt(items, callback(app.clone()))
        .map_err(SafeError::from)
}

#[tauri::command]
fn cancel_task(app: AppHandle, task_id: String) -> CommandResult<bool> {
    let task_id = TaskId::from_str(&task_id)?;
    app.state::<AppState>()
        .manager
        .cancel_task(&task_id)
        .map_err(SafeError::from)
}

#[tauri::command]
fn cancel_active(app: AppHandle) -> CommandResult<bool> {
    app.state::<AppState>()
        .manager
        .cancel_active()
        .map_err(SafeError::from)
}

#[tauri::command]
fn get_task_status(app: AppHandle, task_id: String) -> CommandResult<Option<TaskStatus>> {
    let task_id = TaskId::from_str(&task_id)?;
    Ok(app.state::<AppState>().manager.get_task_status(&task_id))
}

#[tauri::command]
fn take_startup_paths(app: AppHandle) -> Vec<String> {
    app.state::<AppState>().take_open_paths()
}

#[tauri::command]
fn open_output_directory(app: AppHandle) -> CommandResult<()> {
    let path = app
        .state::<AppState>()
        .last_output
        .lock()
        .map_err(|_| VaultError::ResourceExhausted)?
        .clone()
        .ok_or(VaultError::InvalidInput("no completed output"))?;
    let directory = if path.is_dir() {
        path.as_path()
    } else {
        path.parent()
            .ok_or(VaultError::InvalidInput("invalid output path"))?
    };
    tauri_plugin_opener::open_path(directory, None::<&str>)
        .map_err(|error| match error {
            tauri_plugin_opener::Error::Io(error) => VaultError::from(error),
            other => VaultError::Io(io::Error::other(other.to_string())),
        })
        .map_err(SafeError::from)
}

#[tauri::command]
fn get_settings(app: AppHandle) -> CommandResult<AppSettings> {
    app.state::<AppState>()
        .settings
        .lock()
        .map(|settings| settings.clone())
        .map_err(|_| VaultError::ResourceExhausted)
        .map_err(SafeError::from)
}

#[tauri::command]
fn update_settings(app: AppHandle, settings: AppSettings) -> CommandResult<AppSettings> {
    let state = app.state::<AppState>();
    state.save_settings(&settings).map_err(SafeError::from)?;
    Ok(settings)
}

/// ADR-0042：开机自启的当前状态，以注册表为准（不写进 settings.json）。
#[tauri::command]
fn get_autostart_status() -> bool {
    autostart::is_enabled()
}

/// ADR-0042：开启/关闭开机自启，返回写入后的真实状态。
#[tauri::command]
fn set_autostart(enabled: bool) -> Result<bool, String> {
    autostart::set_enabled(enabled)?;
    Ok(autostart::is_enabled())
}

/// ADR-0042：前端把生效语言推给托盘菜单（启动与切换语言时各一次）。
#[tauri::command]
fn set_tray_language(app: AppHandle, language: String) {
    app.state::<AppState>().set_tray_language(&language);
    let _ = tray::refresh_menu(&app);
}

#[cfg(target_os = "windows")]
const INSTALL_EXE_NAME: &str = "privatevault.exe";

/// 读取 HKCU 卸载键的 `InstallLocation`；读不到返回 `None`。
#[cfg(target_os = "windows")]
fn read_hkcu_install_location() -> Option<String> {
    use windows::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE, REG_VALUE_TYPE, RegCloseKey, RegOpenKeyExW,
        RegQueryValueExW,
    };
    use windows::core::HSTRING;

    const UNINSTALL_KEY: &str =
        r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Private Vault";

    unsafe {
        let mut key = HKEY::default();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            &HSTRING::from(UNINSTALL_KEY),
            Some(0),
            KEY_QUERY_VALUE,
            &mut key,
        )
        .is_err()
        {
            return None;
        }

        let name = HSTRING::from("InstallLocation");
        let mut kind = REG_VALUE_TYPE::default();
        let mut len: u32 = 0;
        let probe = RegQueryValueExW(key, &name, None, Some(&mut kind), None, Some(&mut len));
        if probe.is_err() || len == 0 {
            let _ = RegCloseKey(key);
            return None;
        }

        let mut buffer = vec![0u8; len as usize];
        let read = RegQueryValueExW(
            key,
            &name,
            None,
            Some(&mut kind),
            Some(buffer.as_mut_ptr()),
            Some(&mut len),
        );
        let _ = RegCloseKey(key);
        if read.is_err() {
            return None;
        }

        let units: Vec<u16> = buffer
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u16::from_le_bytes(*pair))
            .take_while(|unit| *unit != 0)
            .collect();
        Some(String::from_utf16_lossy(&units))
    }
}

/// 当前 exe 是否由 NSIS 安装器安装。
///
/// NSIS 把安装目录写进 HKCU 卸载键的 `InstallLocation`（允许用户改目录），
/// 所以以这里为准，而不是猜默认路径。便携版（解压即用）一律为 false，
/// 前端据此只提供「打开下载页」，不显示「下载并安装」（ADR-0040）。
#[cfg(target_os = "windows")]
fn installed_build() -> bool {
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let exe_text = exe.to_string_lossy();
    let matches = |directory: &str| {
        let directory = directory.trim().trim_matches('"').trim();
        !directory.is_empty()
            && exe_text.eq_ignore_ascii_case(
                &PathBuf::from(directory)
                    .join(INSTALL_EXE_NAME)
                    .to_string_lossy(),
            )
    };

    if read_hkcu_install_location().is_some_and(|location| matches(&location)) {
        return true;
    }

    // 卸载键缺失或不匹配时，退回 Tauri currentUser 的默认安装位置。
    std::env::var_os("LOCALAPPDATA")
        .map(|root| {
            PathBuf::from(root)
                .join("Private Vault")
                .join(INSTALL_EXE_NAME)
        })
        .is_some_and(|installed| exe_text.eq_ignore_ascii_case(&installed.to_string_lossy()))
}

#[cfg(not(target_os = "windows"))]
fn installed_build() -> bool {
    false
}

#[tauri::command]
fn is_installed_build() -> bool {
    installed_build()
}

#[tauri::command]
fn open_release_page() -> CommandResult<()> {
    tauri_plugin_opener::open_url(RELEASE_PAGE, None::<&str>)
        .map_err(|error| match error {
            tauri_plugin_opener::Error::Io(error) => VaultError::from(error),
            other => VaultError::Io(io::Error::other(other.to_string())),
        })
        .map_err(SafeError::from)
}

#[tauri::command]
fn open_about_link(key: String) -> CommandResult<()> {
    let url = ABOUT_LINKS
        .iter()
        .find(|(name, _)| *name == key)
        .map(|(_, url)| *url)
        .ok_or(VaultError::InvalidInput("unknown about link"))?;
    tauri_plugin_opener::open_url(url, None::<&str>)
        .map_err(|error| match error {
            tauri_plugin_opener::Error::Io(error) => VaultError::from(error),
            other => VaultError::Io(io::Error::other(other.to_string())),
        })
        .map_err(SafeError::from)
}

#[tauri::command]
fn discard_preflight(app: AppHandle, session_id: String) -> CommandResult<()> {
    let session_id = PreflightSessionId::from_str(&session_id)?;
    app.state::<AppState>()
        .manager
        .discard_preflight(&session_id)
        .map_err(SafeError::from)
}

#[tauri::command]
fn list_pending_temp_files(app: AppHandle) -> CommandResult<Vec<JournalEntry>> {
    pending_temp_files(&app.state::<AppState>().journal).map_err(SafeError::from)
}

#[tauri::command]
fn cleanup_temp_files(
    app: AppHandle,
    entries: Vec<JournalEntry>,
) -> CommandResult<Vec<JournalEntry>> {
    cleanup_confirmed(&app.state::<AppState>().journal, &entries).map_err(SafeError::from)
}

#[tauri::command]
#[cfg_attr(not(debug_assertions), allow(unused_variables))]
fn open_devtools(window: tauri::WebviewWindow) {
    #[cfg(debug_assertions)]
    window.open_devtools();
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
            let paths = app
                .state::<AppState>()
                .queue_open_paths(argv.into_iter().skip(1).map(PathBuf::from));
            if !paths.is_empty() {
                let _ = app.emit(OPEN_FILES, paths);
            }
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.show();
                let _ = window.unminimize();
                let _ = window.set_focus();
            }
        }))
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .setup(|app| {
            app.manage(AppState::load(app.handle())?);
            // ADR-0042：托盘常驻；创建失败只记日志，关闭窗口回退为旧的「关闭即退出」。
            if let Err(error) = tray::install(app.handle()) {
                eprintln!("Private Vault: 托盘创建失败，关闭窗口将直接退出：{error}");
            }
            // ADR-0042：自启启动（--background）只驻留托盘，不弹主窗口。
            let background_launch =
                autostart::is_background_launch(&std::env::args().collect::<Vec<_>>());
            if let Some(window) = app.get_webview_window("main") {
                #[cfg(target_os = "windows")]
                disable_native_context_menus(&window);
                #[cfg(target_os = "windows")]
                apply_round_region(&window);
                if !background_launch {
                    let _ = window.show();
                }
                let close_app = app.handle().clone();
                let region_window = window.clone();
                window.on_window_event(move |event| {
                    if let WindowEvent::CloseRequested { api, .. } = event {
                        if close_app.state::<AppState>().is_exiting() {
                            return;
                        }
                        // 有托盘：关闭只是隐藏（进程与保险箱会话继续）；
                        // 没有托盘：保持旧的「关闭即退出」，避免隐藏后无处唤回。
                        if close_app.tray_by_id(tray::TRAY_ID).is_some() {
                            api.prevent_close();
                            close_app.state::<AppState>().close_video_player();
                            // ADR-0028：主窗口关闭即关闭全部查看器窗口。
                            viewer::close_all(&close_app);
                            if let Some(window) = close_app.get_webview_window("main") {
                                let _ = window.hide();
                            }
                        }
                    }
                    #[cfg(target_os = "windows")]
                    if matches!(event, WindowEvent::Resized(_)) {
                        apply_round_region(&region_window);
                    }
                });
            }
            // ADR-0042：已开启自启时把注册表命令行刷新为当前 exe（升级/换目录后自愈）。
            autostart::sync_command_line();
            let startup_paths = std::env::args_os().skip(1).map(PathBuf::from);
            app.state::<AppState>().queue_open_paths(startup_paths);
            let auto_lock_app = app.handle().clone();
            std::thread::spawn(move || {
                let mut last_tick = Instant::now();
                let mut was_video_active = false;
                let mut last_progress_save = Instant::now();
                loop {
                    std::thread::sleep(Duration::from_secs(1));
                    let tick = Instant::now();
                    let resumed = tick.duration_since(last_tick) > Duration::from_secs(30);
                    last_tick = tick;
                    let now = SystemTime::now()
                        .duration_since(UNIX_EPOCH)
                        .map(|value| i64::try_from(value.as_secs()).unwrap_or(i64::MAX))
                        .unwrap_or(0);
                    let workstation_locked = vault_io::is_workstation_locked().unwrap_or(false);
                    let locked = {
                        let state = auto_lock_app.state::<AppState>();
                        let was_locked = state.vault_manager.get_vault_status().locked;
                        let video_active = state.video_player_active();
                        if video_active {
                            state.vault_manager.record_activity();
                            if last_progress_save.elapsed() >= Duration::from_secs(30) {
                                state.save_video_progress();
                                last_progress_save = Instant::now();
                            }
                        } else if was_video_active {
                            state.save_video_progress();
                        }
                        was_video_active = video_active;
                        if state.video_player_finished() {
                            state.save_video_progress();
                            state.close_video_player();
                        }
                        let should_lock = workstation_locked
                            || resumed
                            || state.vault_manager.should_auto_lock(now);
                        if should_lock {
                            if was_locked {
                                state.close_video_player();
                                false
                            } else {
                                let locked = state.lock_vault().is_ok();
                                if locked {
                                    // ADR-0028：自动锁定同样关闭全部查看器窗口。
                                    viewer::close_all(&auto_lock_app);
                                }
                                locked
                            }
                        } else {
                            false
                        }
                    };
                    if locked {
                        let _ = auto_lock_app.emit(VAULT_LOCKED, ());
                    }
                }
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            select_input_file,
            select_input_files,
            select_output_directory,
            get_file_info,
            target_exists,
            inspect_container,
            preflight_decrypt,
            start_encrypt,
            start_decrypt,
            start_verify,
            start_batch_encrypt,
            start_batch_decrypt,
            cancel_task,
            cancel_active,
            get_task_status,
            take_startup_paths,
            open_output_directory,
            get_settings,
            update_settings,
            get_autostart_status,
            set_autostart,
            set_tray_language,
            is_installed_build,
            open_release_page,
            open_about_link,
            discard_preflight,
            list_pending_temp_files,
            cleanup_temp_files,
            open_devtools,
            media::open_asset_reader,
            media::get_asset_document,
            media::close_asset_reader,
            media::read_text_preview,
            media::save_reading_progress,
            media::open_viewer_asset_reader,
            manager::create_vault,
            manager::open_vault,
            manager::open_vault_previous_generation,
            manager::lock_vault,
            manager::get_vault_status,
            manager::record_activity,
            manager::list_vaults,
            manager::register_vault,
            manager::unregister_vault,
            manager::delete_vault,
            manager::rename_vault,
            video::open_video_player,
            video::get_video_player_active,
            video::get_video_engine_version,
            video::generate_video_thumbnail,
            viewer::open_viewer_window,
            viewer::close_viewer_window,
            viewer::register_viewer_ticket,
            viewer::mark_viewer_ready,
            manager::get_vault_info,
            manager::get_vault_settings,
            manager::update_vault_settings,
            manager::change_vault_password,
            manager::reset_vault_password,
            manager::get_rate_limit_status,
            manager::get_recovery_status,
            manager::begin_recovery_setup,
            manager::commit_recovery_setup,
            manager::cancel_recovery_setup,
            manager::verify_vault,
            manager::list_assets,
            manager::get_asset_detail,
            manager::update_asset_metadata,
            manager::move_assets,
            manager::soft_delete_assets,
            manager::restore_trash,
            manager::purge_trash,
            manager::create_folder,
            manager::rename_folder,
            manager::move_folder,
            manager::delete_folder,
            manager::list_folders,
            manager::create_tag,
            manager::rename_tag,
            manager::delete_tag,
            manager::list_tags,
            manager::assign_tags,
            manager::remove_tags,
            manager::scan_orphans,
            manager::purge_orphans,
            manager::generate_thumbnail,
            manager::store_asset_thumbnail,
            manager::preflight_import,
            manager::import_files,
            manager::preflight_import_pvlt,
            manager::import_pvlt_batch,
            manager::export_assets_plain,
            manager::export_assets_pvlt,
            manager::list_manager_tasks,
            manager::get_manager_task_status,
            manager::cancel_manager_task,
            backup::create_backup,
            backup::inspect_backup,
            backup::verify_backup,
            backup::restore_backup
        ])
        .register_asynchronous_uri_scheme_protocol(
            "vault-media",
            move |context, request, responder| {
                let app = context.app_handle().clone();
                std::thread::spawn(move || {
                    responder.respond(media::handle_media_request(&app, &request));
                });
            },
        )
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TestDirectory(PathBuf);

    impl Drop for TestDirectory {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn test_directory() -> VaultResult<TestDirectory> {
        loop {
            let path = std::env::temp_dir().join(format!(
                "privatevault-settings-test-{}",
                random_hex::<16>()?
            ));
            match fs::create_dir(&path) {
                Ok(()) => return Ok(TestDirectory(path)),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(VaultError::from(error)),
            }
        }
    }

    fn custom_settings() -> AppSettings {
        AppSettings {
            theme: ThemeSetting::Dark,
            language: LanguageSetting::En,
            open_folder_after: false,
            filename_mode: FilenameSetting::Random,
            startup_page: StartupPageSetting::Manager,
            last_vault_id: Some("aabbccdd".to_owned()),
            auto_check_updates: false,
        }
    }

    #[test]
    fn missing_corrupt_or_unreadable_settings_use_defaults() -> VaultResult<()> {
        let directory = test_directory()?;
        let path = directory.0.join("settings.json");

        assert_eq!(load_settings(&path), AppSettings::default());
        fs::write(
            &path,
            serde_json::to_vec(&custom_settings()).map_err(|_| VaultError::ResourceExhausted)?,
        )?;
        assert_eq!(load_settings(&path), custom_settings());
        fs::write(&path, b"{corrupt")?;
        assert_eq!(load_settings(&path), AppSettings::default());
        fs::remove_file(&path)?;
        fs::create_dir(&path)?;
        assert_eq!(load_settings(&path), AppSettings::default());
        Ok(())
    }

    #[test]
    fn legacy_settings_without_new_fields_fall_back_to_defaults() -> VaultResult<()> {
        let directory = test_directory()?;
        let path = directory.0.join("settings.json");
        fs::write(
            &path,
            serde_json::to_vec(&serde_json::json!({
                "theme": "dark",
                "language": "en",
                "openFolderAfter": false,
                "filenameMode": "random"
            }))
            .map_err(|_| VaultError::ResourceExhausted)?,
        )?;
        let settings = load_settings(&path);
        assert_eq!(settings.theme, ThemeSetting::Dark);
        assert_eq!(settings.language, LanguageSetting::En);
        assert_eq!(settings.startup_page, StartupPageSetting::Manager);
        assert_eq!(settings.last_vault_id, None);
        assert!(settings.auto_check_updates);
        Ok(())
    }

    #[test]
    fn settings_save_replaces_existing_file_and_leaves_no_temp() -> VaultResult<()> {
        let directory = test_directory()?;
        let path = directory.0.join("settings.json");
        let settings = custom_settings();
        fs::write(&path, b"old settings")?;

        write_settings(&path, &settings)?;

        let saved: AppSettings = serde_json::from_slice(&fs::read(&path)?)
            .map_err(|_| VaultError::MalformedContainer)?;
        assert_eq!(saved, settings);
        assert_eq!(fs::read_dir(&directory.0)?.count(), 1);
        Ok(())
    }

    #[test]
    fn failed_settings_save_cleans_up_temp_file() -> VaultResult<()> {
        let directory = test_directory()?;
        let path = directory.0.join("settings.json");
        fs::create_dir(&path)?;

        assert!(write_settings(&path, &custom_settings()).is_err());

        let entries: Vec<_> = fs::read_dir(&directory.0)?.collect();
        assert_eq!(entries.len(), 1);
        let entry = entries
            .into_iter()
            .next()
            .ok_or(VaultError::ResourceExhausted)??;
        assert_eq!(entry.path(), path);
        Ok(())
    }

    #[test]
    fn startup_and_second_instance_paths_accept_one_existing_pvault_file() -> VaultResult<()> {
        let directory = test_directory()?;
        let journal = CleanupJournal::open(directory.0.join("cleanup.journal"))?;
        let state = AppState {
            manager: TaskManager::new(journal.clone()),
            vault_manager: ManagerService::new(),
            manager_tasks: manager::ManagerTasks::default(),
            journal,
            settings: Mutex::new(AppSettings::default()),
            settings_path: directory.0.join("settings.json"),
            registry: registry::VaultRegistry::open(directory.0.join("vaults.json")),
            rate_limiter: Arc::new(rate_limit::RateLimiter::open(
                directory.0.join("rate_limit.dat"),
            )),
            last_output: Mutex::new(None),
            open_paths: Mutex::new(Vec::new()),
            video_player: Mutex::new(None),
            video_lifecycle: Mutex::new(()),
            viewer_windows: viewer::ViewerWindowRegistry::default(),
            viewer_rect_path: directory.0.join("viewer-window.json"),
            tray_language: Mutex::new("zh".to_owned()),
            exiting: AtomicBool::new(false),
        };
        let container = directory.0.join("secret.PVAULT");
        let unrelated = directory.0.join("notes.txt");
        fs::write(&container, b"fixture")?;
        fs::write(&unrelated, b"fixture")?;

        let accepted = state.queue_open_paths([
            directory.0.join("missing.pvault"),
            unrelated,
            container.clone(),
            directory.0.join("second.pvault"),
        ]);

        assert_eq!(accepted, vec![container.to_string_lossy().into_owned()]);
        assert_eq!(state.take_open_paths(), accepted);
        assert!(state.take_open_paths().is_empty());
        Ok(())
    }

    #[test]
    fn concurrent_settings_saves_leave_disk_and_memory_consistent() -> VaultResult<()> {
        let directory = test_directory()?;
        let journal = CleanupJournal::open(directory.0.join("cleanup.journal"))?;
        let state = AppState {
            manager: TaskManager::new(journal.clone()),
            vault_manager: ManagerService::new(),
            manager_tasks: manager::ManagerTasks::default(),
            journal,
            settings: Mutex::new(AppSettings::default()),
            settings_path: directory.0.join("settings.json"),
            registry: registry::VaultRegistry::open(directory.0.join("vaults.json")),
            rate_limiter: Arc::new(rate_limit::RateLimiter::open(
                directory.0.join("rate_limit.dat"),
            )),
            last_output: Mutex::new(None),
            open_paths: Mutex::new(Vec::new()),
            video_player: Mutex::new(None),
            video_lifecycle: Mutex::new(()),
            viewer_windows: viewer::ViewerWindowRegistry::default(),
            viewer_rect_path: directory.0.join("viewer-window.json"),
            tray_language: Mutex::new("zh".to_owned()),
            exiting: AtomicBool::new(false),
        };

        let state = &state;
        std::thread::scope(|scope| {
            let handles: Vec<_> = (0..8)
                .map(|index| {
                    let settings = AppSettings {
                        theme: if index % 2 == 0 {
                            ThemeSetting::Dark
                        } else {
                            ThemeSetting::Light
                        },
                        ..custom_settings()
                    };
                    scope.spawn(move || state.save_settings(&settings))
                })
                .collect();
            for handle in handles {
                handle.join().map_err(|_| VaultError::ResourceExhausted)??;
            }
            Ok::<_, VaultError>(())
        })?;

        let current = state
            .settings
            .lock()
            .map_err(|_| VaultError::ResourceExhausted)?;
        let saved: AppSettings = serde_json::from_slice(&fs::read(&state.settings_path)?)
            .map_err(|_| VaultError::MalformedContainer)?;
        assert_eq!(*current, saved);
        Ok(())
    }
}

#[cfg(target_os = "windows")]
pub(crate) fn disable_native_context_menus(window: &tauri::WebviewWindow) {
    if let Err(error) = window.with_webview(|webview| unsafe {
        if let Ok(core) = webview.controller().CoreWebView2()
            && let Ok(settings) = core.Settings()
        {
            let _ = settings.SetAreDefaultContextMenusEnabled(false);
        }
    }) {
        eprintln!("failed to disable native context menus: {error}");
    }
}

#[cfg(target_os = "windows")]
const SHELL_RADIUS: f64 = 10.0; // keep in sync with the CSS shell border-radius

#[cfg(target_os = "windows")]
fn apply_round_region(window: &tauri::WebviewWindow) {
    // GDI region clipping avoids the DWM transparent-window pitfalls entirely:
    // on Windows 10 a transparent frameless window loses its rounded alpha when
    // system transparency is off (black corners), and DWM still draws a 1px frame.
    use windows::Win32::Graphics::Gdi::{
        CreateRectRgn, CreateRoundRectRgn, DeleteObject, SetWindowRgn,
    };
    let Ok(hwnd) = window.hwnd() else { return };
    let maximized = window.is_maximized().unwrap_or(false);
    let Ok(size) = window.outer_size() else {
        return;
    };
    if size.width == 0 || size.height == 0 {
        return;
    }
    let scale = window.scale_factor().unwrap_or(1.0);
    let r = if maximized {
        0
    } else {
        (SHELL_RADIUS * scale).round().max(1.0) as i32
    };
    unsafe {
        let region = if maximized {
            CreateRectRgn(0, 0, size.width as i32 + 1, size.height as i32 + 1)
        } else {
            CreateRoundRectRgn(
                0,
                0,
                size.width as i32 + 1,
                size.height as i32 + 1,
                r * 2,
                r * 2,
            )
        };
        if region.is_invalid() {
            return;
        }
        // On success the region belongs to the system; only free it on failure.
        if SetWindowRgn(hwnd, Some(region), true) == 0 {
            let _ = DeleteObject(region.into());
        }
    }
}
