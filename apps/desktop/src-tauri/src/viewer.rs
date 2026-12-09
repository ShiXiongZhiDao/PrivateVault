//! ADR-0028：查看器独立窗口（除视频外的可读资产可多窗口查看）。
//!
//! 每个查看器窗口是一个独立 Tauri WebviewWindow（label 以 `viewer-` 开头），绑定单个资产；
//! 同一资产最多一个窗口，全局最多 4 个（播放窗不计入）。窗口标题为文件名，
//! 并启用 `WDA_EXCLUDEFROMCAPTURE` 屏幕捕获排除。

use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};
use vault_core::VaultError;
use vault_manager_media::parse_asset_id;

use crate::{AppState, SafeError};

pub const VIEWER_PREFIX: &str = "viewer-";
const VIEWER_LIMIT: usize = 4;
const CASCADE_OFFSET: f64 = 24.0;
const MIN_WIDTH: f64 = 480.0;
const MIN_HEIGHT: f64 = 360.0;
const DEFAULT_WIDTH: f64 = 900.0;
const DEFAULT_HEIGHT: f64 = 700.0;
const SCREEN_MARGIN: f64 = 8.0;
/// WebView2 内容挂载的最长等待：超时即判定窗口是空壳并销毁，避免留下关不掉的空白窗口。
const PAGE_LOAD_TIMEOUT: Duration = Duration::from_secs(10);

/// 串行化窗口创建：`open_viewer_window` 改为 async 后运行在线程池上，并发调用会同时通过
/// 「按资产去重」与「上限 4 个」检查，导致重复建窗或超限。用进程级互斥锁把
/// 检查 + 建窗 + 登记串成一段；锁内不做任何 IPC 回投，不会阻塞事件循环。
static OPEN_LOCK: Mutex<()> = Mutex::new(());

/// `open_viewer_window` 的返回值：`created = false` 表示该资产已有窗口，本次只做了聚焦。
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ViewerOpenResultDto {
    pub label: String,
    pub created: bool,
}

/// 查看器窗口矩形（逻辑像素），全部窗口共用一份记忆。
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ViewerRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Clone, Debug, Default)]
pub struct ViewerSession {
    pub asset_id: String,
    /// 前端为该窗口申请的 reader ticket token；Rust 主动销毁窗口时用它释放票据。
    pub token: Option<String>,
    /// 前端已进入查看器页（`vault://viewer-ready` 登记）。未就绪的窗口视为空壳：
    /// 关闭请求只由前端发起，空壳没有前端逻辑，必须由 Rust 自行销毁并释放票据。
    pub ready: Arc<AtomicBool>,
    /// 创建时施加的级联偏移（逻辑像素）；保存矩形时减掉它，避免反复开合逐次漂移。
    pub cascade: f64,
}

impl ViewerSession {
    fn new(asset_id: String, cascade: f64) -> Self {
        Self {
            asset_id,
            token: None,
            ready: Arc::new(AtomicBool::new(false)),
            cascade,
        }
    }
}

pub struct ViewerWindowRegistry {
    pub sessions: Mutex<HashMap<String, ViewerSession>>,
}

impl Default for ViewerWindowRegistry {
    fn default() -> Self {
        Self {
            sessions: Mutex::new(HashMap::new()),
        }
    }
}

/// 注册表的读写都收在这里：调用方只关心「哪个资产在哪个窗口」，不必持锁遍历 HashMap。
impl ViewerWindowRegistry {
    fn with_sessions<T>(
        &self,
        action: impl FnOnce(&mut HashMap<String, ViewerSession>) -> T,
    ) -> Option<T> {
        let mut sessions = self.sessions.lock().ok()?;
        Some(action(&mut sessions))
    }

    fn labels(&self) -> Vec<String> {
        self.with_sessions(|sessions| sessions.keys().cloned().collect())
            .unwrap_or_default()
    }

    fn label_for_asset(&self, asset_id: &str) -> Option<String> {
        self.with_sessions(|sessions| {
            sessions
                .iter()
                .find(|(_, session)| session.asset_id == asset_id)
                .map(|(label, _)| label.clone())
        })
        .flatten()
    }

    fn asset_id_of(&self, label: &str) -> Option<String> {
        self.with_sessions(|sessions| sessions.get(label).map(|session| session.asset_id.clone()))
            .flatten()
    }

    fn cascade_of(&self, label: &str) -> f64 {
        self.with_sessions(|sessions| sessions.get(label).map(|session| session.cascade))
            .flatten()
            .unwrap_or(0.0)
    }

    fn insert(&self, label: String, session: ViewerSession) {
        self.with_sessions(|sessions| {
            sessions.insert(label, session);
        });
    }

    /// 移除并返回该窗口的会话（含待释放的 ticket token）。
    fn take(&self, label: &str) -> Option<ViewerSession> {
        self.with_sessions(|sessions| sessions.remove(label))
            .flatten()
    }

    fn mark_ready(&self, label: &str) {
        self.with_sessions(|sessions| {
            if let Some(session) = sessions.get_mut(label) {
                session.ready.store(true, Ordering::Release);
            }
        });
    }

    fn set_token(&self, label: &str, token: String) {
        self.with_sessions(|sessions| {
            if let Some(session) = sessions.get_mut(label) {
                session.token = Some(token);
            }
        });
    }
}

/// 与前端 `utils/assets.ts::readerKind` 的 unsupported 名单保持一致（两处必须同步改动）。
fn reader_unsupported(name: &str) -> bool {
    let extension = name
        .rsplit_once('.')
        .map(|(_, extension)| extension.to_ascii_lowercase())
        .unwrap_or_default();
    [
        "cbr", "rar", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "odt", "ods", "odp", "svg",
    ]
    .contains(&extension.as_str())
}

fn read_rect(path: &Path) -> Option<ViewerRect> {
    let bytes = fs::read(path).ok()?;
    let rect: ViewerRect = serde_json::from_slice(&bytes).ok()?;
    (rect.width >= MIN_WIDTH && rect.height >= MIN_HEIGHT).then_some(rect)
}

fn write_rect(path: &Path, rect: ViewerRect) {
    if let Ok(bytes) = serde_json::to_vec_pretty(&rect) {
        let _ = fs::write(path, bytes);
    }
}

fn logical_rect_of(window: &WebviewWindow) -> Option<ViewerRect> {
    let scale = window.scale_factor().ok()?;
    let position = window.outer_position().ok()?.to_logical::<f64>(scale);
    let size = window.outer_size().ok()?.to_logical::<f64>(scale);
    Some(ViewerRect {
        x: position.x,
        y: position.y,
        width: size.width,
        height: size.height,
    })
}

/// 显示器工作区（逻辑像素）。origin/size 的 DPI 换算是 `clamp_to_screen` 里反复出现的
/// 同一段计算，收成一处避免两处算法漂移。
fn monitor_bounds(monitor: &tauri::Monitor) -> ViewerRect {
    let scale = monitor.scale_factor();
    let origin = monitor.position().to_logical::<f64>(scale);
    let size = monitor.size().to_logical::<f64>(scale);
    ViewerRect {
        x: origin.x,
        y: origin.y,
        width: size.width,
        height: size.height,
    }
}

/// 把矩形夹到可见显示器工作区：优先保留矩形中心所在显示器，该显示器已消失时回主屏。
fn clamp_to_screen(app: &AppHandle, rect: ViewerRect) -> ViewerRect {
    let monitors = app.available_monitors().unwrap_or_default();
    let pick = |monitor: &tauri::Monitor| {
        let bounds = monitor_bounds(monitor);
        ViewerRect {
            x: rect.x.clamp(
                bounds.x + SCREEN_MARGIN,
                (bounds.x + bounds.width - rect.width - SCREEN_MARGIN)
                    .max(bounds.x + SCREEN_MARGIN),
            ),
            y: rect.y.clamp(
                bounds.y + SCREEN_MARGIN,
                (bounds.y + bounds.height - rect.height - SCREEN_MARGIN)
                    .max(bounds.y + SCREEN_MARGIN),
            ),
            ..rect
        }
    };
    let center_x = rect.x + rect.width / 2.0;
    let center_y = rect.y + rect.height / 2.0;
    if let Some(monitor) = monitors.iter().find(|monitor| {
        let bounds = monitor_bounds(monitor);
        center_x >= bounds.x
            && center_x <= bounds.x + bounds.width
            && center_y >= bounds.y
            && center_y <= bounds.y + bounds.height
    }) {
        return pick(monitor);
    }
    match app.primary_monitor().ok().flatten() {
        Some(monitor) => pick(&monitor),
        None => rect,
    }
}

fn save_window_rect(state: &AppState, window: &WebviewWindow, cascade: f64) {
    if let Some(mut rect) = logical_rect_of(window) {
        // 减掉创建时的级联偏移：共享矩形内存的是「用户摆放的基准位置」，
        // 否则每次开窗都在上次偏移上再叠加 24px，反复开合会一路漂到屏幕角落。
        rect.x -= cascade;
        rect.y -= cascade;
        write_rect(&state.viewer_rect_path, rect);
    }
}

fn remove_session(app: &AppHandle, label: &str) {
    let registry = &app.state::<AppState>().viewer_windows;
    let token = registry.take(label).and_then(|session| session.token);
    // 释放该窗口持有的 reader ticket，避免销毁窗口后票据滞留到锁定。
    if let Some(token) = token {
        let _ = app
            .state::<AppState>()
            .vault_manager
            .close_asset_reader(&token);
    }
}

fn live_viewer_labels(app: &AppHandle) -> Vec<String> {
    app.state::<AppState>().viewer_windows.labels()
}

fn focus_existing(app: &AppHandle, label: &str) -> bool {
    let Some(window) = app.get_webview_window(label) else {
        return false;
    };
    let _ = window.show();
    let _ = window.unminimize();
    let _ = window.set_focus();
    true
}

/// 打开（或聚焦）一个查看器窗口。
///
/// 必须是 `async` 命令：Tauri 同步命令在 IPC 回调栈内执行，此时调用 `WebviewWindowBuilder::build`
/// 会在主线程内联创建 WebView2 并嵌套消息泵，重入 WebView2 回调导致内容永远不挂载（表现为空白窗口）。
/// 异步命令在运行时线程池执行，`build` 经 proxy 投递到事件循环，脱离 IPC 栈后正常挂载。
#[tauri::command]
pub async fn open_viewer_window(
    app: AppHandle,
    asset_id: String,
) -> Result<ViewerOpenResultDto, SafeError> {
    let state = app.state::<AppState>();
    if state.vault_manager.get_vault_status().locked {
        return Err(SafeError::from(VaultError::ManagerLocked));
    }
    let id = parse_asset_id(&asset_id)
        .map_err(|_| SafeError::from(VaultError::InvalidInput("invalid asset id")))?;
    let asset = state
        .vault_manager
        .get_asset_detail(&id)
        .map_err(SafeError::from)?;
    if asset.deleted {
        return Err(SafeError::from(VaultError::ManagerUnsupported));
    }
    let name = asset.name.to_string();
    if crate::video::is_video_asset(&name, &asset.mime) || reader_unsupported(&name) {
        return Err(SafeError::from(VaultError::ManagerUnsupported));
    }

    let asset_hex = crate::manager::hex_id(&id);

    // 串行化「去重检查 + 上限检查 + 建窗 + 登记」：async 命令并发进入时先排队，
    // 避免同一个资产被建出两个窗口，或第 5 个窗口同时挤过上限检查。
    let _open_guard = OPEN_LOCK.lock().unwrap_or_else(|error| error.into_inner());

    // 按资产去重：已有窗口则聚焦。
    let existing = state.viewer_windows.label_for_asset(&asset_hex);
    if let Some(label) = existing {
        if focus_existing(&app, &label) {
            return Ok(ViewerOpenResultDto {
                label,
                created: false,
            });
        }
        close_label(&app, &label);
    }

    let open_count = live_viewer_labels(&app).len();
    if open_count >= VIEWER_LIMIT {
        // 复用既有 SafeError 类别（V2.0 §16.6 规定 Tauri 层只做映射，不得新增类别）；
        // 「上限/隐私」的查看器专属文案由前端调用点据类别翻译。
        return Err(SafeError::from(VaultError::ManagerLimit));
    }

    let base = read_rect(&state.viewer_rect_path).unwrap_or(ViewerRect {
        width: DEFAULT_WIDTH,
        height: DEFAULT_HEIGHT,
        ..ViewerRect::default()
    });
    // 上次关闭时若处于全屏，保存的矩形会铺满工作区；新窗口夹回常规尺寸，避免继承全屏尺寸。
    let base = ViewerRect {
        width: base.width.min(DEFAULT_WIDTH),
        height: base.height.min(DEFAULT_HEIGHT),
        ..base
    };
    let cascade = CASCADE_OFFSET * open_count as f64;
    let rect = clamp_to_screen(
        &app,
        ViewerRect {
            x: base.x + cascade,
            y: base.y + cascade,
            width: base.width,
            height: base.height,
        },
    );

    let label = format!(
        "{VIEWER_PREFIX}{}",
        vault_core::random_hex::<8>().map_err(SafeError::from)?
    );
    // Hash 路由在页面脚本（main.ts）之前写入，保证 Vue Router 首帧即进入查看器页。
    let init_script = format!("window.location.hash = '#/viewer/{asset_hex}';");
    // 先登记会话，再创建窗口：查看器页可能在 `build()` 返回前就调用 `mark_viewer_ready`，
    // 若会话在窗口之后插入，这次登记会被丢弃，看门狗随后把正常窗口误判为空壳销毁。
    let session = ViewerSession::new(asset_hex.clone(), cascade);
    let ready = Arc::clone(&session.ready);
    state.viewer_windows.insert(label.clone(), session);

    let window = match WebviewWindowBuilder::new(&app, &label, WebviewUrl::App("index.html".into()))
        .title(name.clone())
        .inner_size(rect.width, rect.height)
        .position(rect.x, rect.y)
        .min_inner_size(MIN_WIDTH, MIN_HEIGHT)
        .focused(true)
        .initialization_script(&init_script)
        .build()
    {
        Ok(window) => window,
        Err(_) => {
            remove_session(&app, &label);
            return Err(SafeError::from(VaultError::ResourceExhausted));
        }
    };

    if !apply_capture_exclusion(&window) {
        let _ = window.destroy();
        remove_session(&app, &label);
        // ADR-0028 Consequences：捕获排除失败按隐私错误处理。复用既有 `unsupported`
        // 类别（V2.0 §16.6 不允许 Tauri 层新增类别），前端调用点据此翻译为隐私提示。
        return Err(SafeError::from(VaultError::ManagerUnsupported));
    }
    #[cfg(target_os = "windows")]
    crate::disable_native_context_menus(&window);

    let close_app = app.clone();
    let close_label = label.clone();
    let close_ready = Arc::clone(&ready);
    window.on_window_event(move |event| {
        let tauri::WindowEvent::CloseRequested { api, .. } = event else {
            return;
        };
        let state = close_app.state::<AppState>();
        if let Some(window) = close_app.get_webview_window(&close_label) {
            save_window_rect(
                &state,
                &window,
                state.viewer_windows.cascade_of(&close_label),
            );
        }
        // 用户点原生关闭：前端 `onCloseRequested` 会先保存进度再调 close_viewer_window。
        // 但空壳窗口（前端从未进入查看器页）没有这段逻辑，且 Tauri 只在
        // preventClose 被调用时中止默认关闭；这里必须拦截后主动销毁，否则窗口永远关不掉。
        if !close_ready.load(Ordering::Acquire) {
            api.prevent_close();
            close_label_now(&close_app, &close_label);
        }
    });

    spawn_viewer_load_watchdog(app.clone(), label.clone(), asset_hex, Arc::clone(&ready));

    Ok(ViewerOpenResultDto {
        label,
        created: true,
    })
}

/// 空壳自愈：窗口创建后前端应尽快进入查看器页并登记 ready。
/// 超时仍未登记，说明 WebView2 内容没有挂载（页面空白且无任何关闭逻辑），主动销毁并释放票据。
fn spawn_viewer_load_watchdog(
    app: AppHandle,
    label: String,
    asset_id: String,
    ready: Arc<AtomicBool>,
) {
    thread::spawn(move || {
        let deadline = Instant::now() + PAGE_LOAD_TIMEOUT;
        loop {
            thread::sleep(Duration::from_millis(250));
            // 先看就绪：窗口可能在超时前一刻才完成挂载。
            if ready.load(Ordering::Acquire) {
                return;
            }
            if app.get_webview_window(&label).is_none() {
                return;
            }
            if Instant::now() >= deadline {
                eprintln!("viewer window {label} ({asset_id}) did not load; destroying shell");
                close_label_now(&app, &label);
                return;
            }
        }
    });
}

/// 前端进入查看器页后登记就绪；未登记的窗口被看门狗视为空壳并销毁。
#[tauri::command]
pub fn mark_viewer_ready(app: AppHandle, label: String) -> Result<(), SafeError> {
    app.state::<AppState>().viewer_windows.mark_ready(&label);
    Ok(())
}

/// 登记查看器窗口持有的 reader ticket，供 Rust 主动销毁窗口时释放（ADR-0028 第 9 条）。
#[tauri::command]
pub fn register_viewer_ticket(
    app: AppHandle,
    label: String,
    token: String,
) -> Result<(), SafeError> {
    app.state::<AppState>()
        .viewer_windows
        .set_token(&label, token);
    Ok(())
}

#[tauri::command]
pub fn close_viewer_window(app: AppHandle, label: String) -> Result<(), SafeError> {
    close_label(&app, &label);
    Ok(())
}

/// 关闭查看器窗口的统一入口。`save_rect = false` 用于两种场景：
/// 窗口从未挂载内容（矩形是默认值，写回会污染共享记忆），
/// 或正在 `CloseRequested` 回调内（矩形刚已保存，且 `destroy` 必须绕过前端的 `preventDefault`）。
fn close_viewer(app: &AppHandle, label: &str, save_rect: bool) {
    if let Some(window) = app.get_webview_window(label) {
        if save_rect {
            let state = app.state::<AppState>();
            save_window_rect(&state, &window, state.viewer_windows.cascade_of(label));
        }
        // destroy 不走 CloseRequested：close 会先发可被前端拦截的关闭请求，锁定流程不能等前端。
        let _ = window.destroy();
    }
    remove_session(app, label);
}

fn close_label(app: &AppHandle, label: &str) {
    close_viewer(app, label, true);
}

fn close_label_now(app: &AppHandle, label: &str) {
    close_viewer(app, label, false);
}

#[cfg(target_os = "windows")]
fn apply_capture_exclusion(window: &WebviewWindow) -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{
        SetWindowDisplayAffinity, WDA_EXCLUDEFROMCAPTURE,
    };
    let Ok(hwnd) = window.hwnd() else {
        return false;
    };
    unsafe { SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE).is_ok() }
}

#[cfg(not(target_os = "windows"))]
fn apply_capture_exclusion(_window: &WebviewWindow) -> bool {
    true
}

/// 保险箱锁定 / 退出 / 主窗口关闭时关闭全部查看器窗口。
pub fn close_all(app: &AppHandle) {
    for label in live_viewer_labels(app) {
        close_label(app, &label);
    }
}

/// 资产被移入回收站时关闭对应窗口。
pub fn close_viewers_for_assets(app: &AppHandle, asset_ids: &[String]) {
    let state = app.state::<AppState>();
    for label in state.viewer_windows.labels() {
        let matches = state
            .viewer_windows
            .asset_id_of(&label)
            .is_some_and(|asset| asset_ids.iter().any(|id| id == &asset));
        if matches {
            close_label(app, &label);
        }
    }
}

/// 彻底删除后校正：资产已不存在或已标记删除的窗口关闭。
pub fn reconcile(app: &AppHandle) {
    let labels = app.state::<AppState>().viewer_windows.labels();
    let state = app.state::<AppState>();
    for label in labels {
        let Some(asset_id) = state.viewer_windows.asset_id_of(&label) else {
            continue;
        };
        let alive = parse_asset_id(&asset_id)
            .ok()
            .and_then(|id| state.vault_manager.get_asset_detail(&id).ok())
            .is_some_and(|asset| !asset.deleted);
        if !alive {
            close_label(app, &label);
        }
    }
}

/// 资产改名后更新窗口标题。
pub fn refresh_titles(app: &AppHandle, asset_id: &str, name: &str) {
    let registry = &app.state::<AppState>().viewer_windows;
    let label = registry.label_for_asset(asset_id);
    if let Some(label) = label
        && let Some(window) = app.get_webview_window(&label)
    {
        let _ = window.set_title(name);
    }
}
