use std::cell::RefCell;
#[cfg(feature = "nsh-controls")]
use std::collections::VecDeque;
use std::ffi::c_void;
use std::fs;
use std::path::PathBuf;
#[cfg(feature = "nsh-controls")]
use std::rc::Rc;
use std::sync::Arc;
#[cfg(feature = "nsh-controls")]
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
#[cfg(feature = "production")]
use vault_manager_media::VaultReader;
use windows_sys::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BLACK_BRUSH, BeginPaint, CreateFontW, CreatePen, CreateRoundRectRgn, CreateSolidBrush,
    DEFAULT_GUI_FONT, DT_CENTER, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, DeleteObject, DrawTextW,
    Ellipse, EndPaint, FillRect, GetMonitorInfoW, GetStockObject, HBRUSH, HDC, HFONT, HGDIOBJ,
    HMONITOR, InvalidateRect, LineTo, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromRect,
    MonitorFromWindow, MoveToEx, NULL_BRUSH, PS_SOLID, Polygon, Rectangle, RedrawWindow, RoundRect,
    ScreenToClient, SelectObject, SetBkMode, SetTextColor, SetWindowRgn, TRANSPARENT, UpdateWindow,
};
#[cfg(feature = "nsh-controls")]
use windows_sys::Win32::Graphics::Gdi::{CombineRgn, CreateRectRgn, HRGN, RGN_OR};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::SystemServices::{SS_CENTER, SS_CENTERIMAGE, SS_LEFT, SS_RIGHT};
use windows_sys::Win32::UI::Controls::{
    DRAWITEMSTRUCT, ICC_BAR_CLASSES, INITCOMMONCONTROLSEX, InitCommonControlsEx, ODS_DISABLED,
    ODS_FOCUS, ODS_HOTLIGHT, ODS_SELECTED, TBM_GETRANGEMAX, TBM_GETRANGEMIN, TBM_SETPOS,
    TBM_SETRANGE, TBM_SETTHUMBLENGTH, TBS_HORZ, TBS_NOTICKS, TBS_TRANSPARENTBKGND,
};
use windows_sys::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForWindow, SetProcessDpiAwarenessContext,
};
#[cfg(feature = "nsh-controls")]
use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetDoubleClickTime;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    EnableWindow, SetFocus, VK_BACK, VK_DOWN, VK_ESCAPE, VK_F, VK_LEFT, VK_M, VK_OEM_4, VK_OEM_6,
    VK_RIGHT, VK_SPACE, VK_UP,
};
use windows_sys::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    ACCEL, BS_NOTIFY, BS_OWNERDRAW, BS_PUSHBUTTON, CS_DBLCLKS, CS_HREDRAW, CS_VREDRAW,
    CreateAcceleratorTableW, CreateIconFromResourceEx, CreateWindowExW, DefWindowProcW,
    DestroyAcceleratorTable, DestroyWindow, DispatchMessageW, FVIRTKEY, GWL_EXSTYLE, GWL_STYLE,
    GetClientRect, GetCursorPos, GetDlgCtrlID, GetMessageW, GetParent, GetSystemMetrics,
    GetWindowLongPtrW, GetWindowRect, GetWindowTextLengthW, GetWindowTextW, HACCEL, HICON,
    HWND_TOP, IDC_ARROW, KillTimer, LWA_ALPHA, LoadCursorW, LoadIconW, MSG, MoveWindow,
    PostMessageW, PostQuitMessage, RegisterClassW, SM_CXSCREEN, SM_CYSCREEN, SW_HIDE, SW_SHOW,
    SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW,
    SendMessageW, SetForegroundWindow, SetLayeredWindowAttributes, SetTimer,
    SetWindowDisplayAffinity, SetWindowLongPtrW, SetWindowPos, SetWindowTextW, ShowWindow,
    TranslateAcceleratorW, TranslateMessage, WDA_EXCLUDEFROMCAPTURE, WM_APP, WM_CLOSE, WM_COMMAND,
    WM_CTLCOLORSTATIC, WM_DESTROY, WM_DPICHANGED, WM_DRAWITEM, WM_ERASEBKGND, WM_HSCROLL,
    WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_MOUSEMOVE, WM_PAINT, WM_SETFOCUS, WM_SETFONT, WM_SIZE,
    WM_TIMER, WM_WINDOWPOSCHANGED, WNDCLASSW, WS_CHILD, WS_CLIPCHILDREN, WS_CLIPSIBLINGS,
    WS_EX_LAYERED, WS_EX_TRANSPARENT, WS_OVERLAPPEDWINDOW, WS_POPUP, WS_VISIBLE, WindowFromPoint,
};
#[cfg(feature = "nsh-controls")]
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumChildWindows, SM_CXDOUBLECLK, SM_CYDOUBLECLK, WM_MOUSEACTIVATE,
};
use windows_sys::core::{PCWSTR, w};

#[cfg(feature = "production")]
use crate::engine::{EngineLock, engine_lock, verify_engine};
#[cfg(feature = "production")]
use crate::mpv::{MpvRuntime, StreamRegistry};
use crate::panel::{PANEL_BOTTOM_GAP, PANEL_HEIGHT, PANEL_SIDE_MARGIN, SPEED_MENU_EXTRA};
#[cfg(feature = "nsh-controls")]
use crate::panel::{SPEED_MENU_BOTTOM, SPEED_MENU_HEIGHT, SPEED_MENU_RIGHT, SPEED_MENU_WIDTH};
#[cfg(feature = "preview")]
use crate::preview::PreviewRuntime;
use crate::runtime::{
    MPV_EVENT_END_FILE, MPV_EVENT_FILE_LOADED, MPV_EVENT_PLAYBACK_RESTART, MPV_EVENT_SHUTDOWN,
    VideoRuntime,
};
use crate::speed::{SPEED_MAX, SPEED_MIN, SPEED_PRESETS, format_speed, speed_command};
#[cfg(feature = "nsh-controls")]
use nsh_engine::HostChannel;
#[cfg(feature = "nsh-controls")]
use nsh_platform_windows::{AppOptions as NshAppOptions, AppView, Root};

const TIMER_ID: usize = 1;
const TIMER_RAISE_ID: usize = 2;
const ID_PLAY: usize = 1001;
const ID_MUTE: usize = 1002;
const ID_SUBTITLE: usize = 1003;
const ID_FULLSCREEN: usize = 1004;
const ID_CLOSE: usize = 1005;
const ID_SEEK: usize = 1101;
const ID_VOLUME: usize = 1102;
const ID_SEEK_LEFT: usize = 1201;
const ID_SEEK_RIGHT: usize = 1202;
const ID_VOLUME_UP: usize = 1203;
const ID_VOLUME_DOWN: usize = 1204;
const ID_ESCAPE: usize = 1205;
const ID_SPEED_DOWN: usize = 1206;
const ID_SPEED_UP: usize = 1207;
const ID_SPEED_RESET: usize = 1208;
#[cfg(feature = "nsh-controls")]
const MENU_PRESERVING_KEYS: [usize; 3] = [ID_SPEED_DOWN, ID_SPEED_UP, ID_SPEED_RESET];
#[cfg(feature = "preview")]
const ID_PREVIEW_NORMAL: usize = 1301;
#[cfg(feature = "preview")]
const ID_PREVIEW_LOADING: usize = 1302;
#[cfg(feature = "preview")]
const ID_PREVIEW_DECODE_ERROR: usize = 1303;
#[cfg(feature = "preview")]
const ID_PREVIEW_PRIVACY_ERROR: usize = 1304;
#[cfg(feature = "preview")]
const ID_PREVIEW_SIZE_1: usize = 1311;
#[cfg(feature = "preview")]
const ID_PREVIEW_SIZE_2: usize = 1312;
#[cfg(feature = "preview")]
const ID_PREVIEW_SIZE_3: usize = 1313;
#[cfg(feature = "preview")]
const ID_PREVIEW_LOCALE: usize = 1321;
const BN_HILIGHT: u16 = 2;
const BN_UNHILIGHT: u16 = 3;
const TB_THUMBPOSITION: u16 = 4;
const TB_THUMBTRACK: u16 = 5;
const TB_ENDTRACK: u16 = 8;
const TBM_GETPOS: u32 = 0x0400;
const WM_APP_EVENT: u32 = WM_APP + 1;
#[cfg(feature = "nsh-controls")]
const WM_APP_NSH_COMMAND: u32 = WM_APP + 2;
#[cfg(feature = "nsh-controls")]
const WM_APP_NSH_POINTER: u32 = WM_APP + 3;
/// ADR-0034：mpv 视频子窗口位于无法改写类样式的 STATIC 窗口内，
/// 子类过程自行判定双击后投递此消息（主窗 wndproc 转成播放/暂停切换）。
#[cfg(feature = "nsh-controls")]
const WM_APP_NSH_DOUBLE_CLICK: u32 = WM_APP + 4;
const PANEL_BORDER: u32 = 0x00_2F_29_26;
const ICON_COLOR: u32 = 0x00_FA_F8_F7;
const MUTED_COLOR: u32 = 0x00_98_91_91;
const DISABLED_COLOR: u32 = 0x00_5F_58_58;
const HOVER_BG: u32 = 0x00_25_1C_1C;
const PRESSED_BG: u32 = 0x00_36_34_34;

/// ADR-0024：播放器皮肤配色（JS 经 open_video_player 传入）；旧 Win32 面板绘制经此读取，nsh 控件经 set_colors 事件。
#[derive(Clone, Copy)]
pub struct UiColors {
    pub panel_bg: u32,
    /// 仅 nsh 控件（nsh-controls 特性）消费，见 send_nsh_snapshot 的 set_colors 推送。
    #[cfg_attr(not(feature = "nsh-controls"), allow(dead_code))]
    pub accent: u32,
    #[cfg_attr(not(feature = "nsh-controls"), allow(dead_code))]
    pub track_bg: u32,
}

/// 播放器默认配色（皮肤色值缺失/解析失败时的回退，与 v3 前的硬编码常量一致）。
pub const DEFAULT_UI_COLORS: UiColors = UiColors {
    panel_bg: 0x00_0B_09_08,
    accent: 0x00_72_A9_F7,
    track_bg: 0x00_4A_42_42,
};

/// ADR-0024：校验并组包 [r, g, b] 通道为 0xRRGGBB（parse_color_string 与 nsh color_from_array 共用）。
pub(crate) fn rgb_pack(r: u32, g: u32, b: u32) -> Option<u32> {
    (r <= 255 && g <= 255 && b <= 255).then_some((r << 16) | (g << 8) | b)
}

static UI_COLORS: std::sync::OnceLock<UiColors> = std::sync::OnceLock::new();

fn ui_colors() -> UiColors {
    *UI_COLORS.get().unwrap_or(&DEFAULT_UI_COLORS)
}

/// ADR-0024：解析前端传入的 "r,g,b" 颜色字符串为 0xRRGGBB；解析失败返回 None（调用方回退默认色）。
pub fn parse_color_string(value: Option<&str>) -> Option<u32> {
    let value = value?;
    let mut parts = value.split(',');
    let r: u32 = parts.next()?.trim().parse().ok()?;
    let g: u32 = parts.next()?.trim().parse().ok()?;
    let b: u32 = parts.next()?.trim().parse().ok()?;
    rgb_pack(r, g, b)
}

const OSD_WIDTH: f64 = 92.0;
const OSD_HEIGHT: f64 = 38.0;
const BASE_ACCELS: [ACCEL; 11] = [
    ACCEL {
        fVirt: FVIRTKEY,
        key: VK_SPACE,
        cmd: ID_PLAY as u16,
    },
    ACCEL {
        fVirt: FVIRTKEY,
        key: VK_LEFT,
        cmd: ID_SEEK_LEFT as u16,
    },
    ACCEL {
        fVirt: FVIRTKEY,
        key: VK_RIGHT,
        cmd: ID_SEEK_RIGHT as u16,
    },
    ACCEL {
        fVirt: FVIRTKEY,
        key: VK_UP,
        cmd: ID_VOLUME_UP as u16,
    },
    ACCEL {
        fVirt: FVIRTKEY,
        key: VK_DOWN,
        cmd: ID_VOLUME_DOWN as u16,
    },
    ACCEL {
        fVirt: FVIRTKEY,
        key: VK_F,
        cmd: ID_FULLSCREEN as u16,
    },
    ACCEL {
        fVirt: FVIRTKEY,
        key: VK_M,
        cmd: ID_MUTE as u16,
    },
    ACCEL {
        fVirt: FVIRTKEY,
        key: VK_ESCAPE,
        cmd: ID_ESCAPE as u16,
    },
    ACCEL {
        fVirt: FVIRTKEY,
        key: VK_OEM_4,
        cmd: ID_SPEED_DOWN as u16,
    },
    ACCEL {
        fVirt: FVIRTKEY,
        key: VK_OEM_6,
        cmd: ID_SPEED_UP as u16,
    },
    ACCEL {
        fVirt: FVIRTKEY,
        key: VK_BACK,
        cmd: ID_SPEED_RESET as u16,
    },
];
// f64::to_bits(1.0)
static SESSION_SPEED_BITS: AtomicU64 = AtomicU64::new(0x3FF0_0000_0000_0000);

fn session_speed() -> f64 {
    f64::from_bits(SESSION_SPEED_BITS.load(Ordering::Relaxed)).clamp(SPEED_MIN, SPEED_MAX)
}

fn store_session_speed(speed: f64) {
    SESSION_SPEED_BITS.store(speed.to_bits(), Ordering::Relaxed);
}

fn snap_speed(speed: f64) -> f64 {
    let mut best = SPEED_PRESETS[0];
    for preset in SPEED_PRESETS {
        if (preset - speed).abs() < (best - speed).abs() {
            best = preset;
        }
    }
    best
}

fn step_speed(current: f64, direction: i32) -> f64 {
    let snapped = snap_speed(current);
    let index = SPEED_PRESETS
        .iter()
        .position(|preset| *preset == snapped)
        .unwrap_or(0) as i32;
    let next = (index + direction).clamp(0, SPEED_PRESETS.len() as i32 - 1);
    SPEED_PRESETS[next as usize]
}

pub(crate) fn log(message: impl AsRef<str>) {
    let path = std::env::temp_dir().join("private-vault-video.log");
    if let Ok(mut file) = fs::OpenOptions::new().create(true).append(true).open(path) {
        use std::io::Write;
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|value| value.as_millis())
            .unwrap_or(0);
        let _ = writeln!(file, "{now} {}", message.as_ref());
    }
}

#[derive(Debug, thiserror::Error)]
pub enum PlayerError {
    #[error("{0}")]
    Engine(String),
    #[error("{0}")]
    Privacy(String),
    #[error("{0}")]
    Window(String),
    #[error("{0}")]
    Mpv(String),
}

#[derive(Clone, Copy, Debug)]
pub enum PlayerLanguage {
    Zh,
    En,
}

impl PlayerLanguage {
    pub fn from_locale(value: &str) -> Self {
        if value.eq_ignore_ascii_case("zh") {
            Self::Zh
        } else {
            Self::En
        }
    }
}

#[derive(Clone, Copy)]
struct Labels {
    title: &'static str,
    play: &'static str,
    pause: &'static str,
    mute: &'static str,
    subtitle: &'static str,
    fullscreen: &'static str,
    close: &'static str,
    back: &'static str,
    privacy_error: &'static str,
    load_timeout: &'static str,
    decode_error: &'static str,
    #[cfg_attr(not(feature = "nsh-controls"), allow(dead_code))]
    seeking: &'static str,
}

impl Labels {
    fn for_language(language: PlayerLanguage) -> Self {
        match language {
            PlayerLanguage::Zh => Self {
                title: "私密视频",
                play: "播放",
                pause: "暂停",
                mute: "静音",
                subtitle: "字幕",
                fullscreen: "全屏",
                close: "关闭",
                back: "返回",
                privacy_error: "无法启用私密播放保护，视频未开始播放。",
                load_timeout: "视频加载超时，请返回列表后重试。",
                decode_error: "无法播放这个视频。请返回列表后重试。",
                seeking: "定位中",
            },
            PlayerLanguage::En => Self {
                title: "Private Video",
                play: "Play",
                pause: "Pause",
                mute: "Mute",
                subtitle: "Subtitles",
                fullscreen: "Fullscreen",
                close: "Close",
                back: "Return",
                privacy_error: "Private playback protection is unavailable. The video was not started.",
                load_timeout: "Video loading timed out. Return to the vault and try again.",
                decode_error: "This video cannot be played. Return to the vault and try again.",
                seeking: "Seeking",
            },
        }
    }
}

#[derive(Clone)]
pub enum PlayerSource {
    #[cfg(feature = "production")]
    Vault {
        reader: Arc<VaultReader>,
        token: String,
    },
    #[cfg(feature = "preview")]
    Preview,
}

impl PlayerSource {
    pub fn is_preview(&self) -> bool {
        #[cfg(feature = "preview")]
        {
            matches!(self, Self::Preview)
        }
        #[cfg(not(feature = "preview"))]
        {
            false
        }
    }
}

pub struct PlayerConfig {
    pub engine_dll: PathBuf,
    pub settings_path: PathBuf,
    pub source: PlayerSource,
    pub language: PlayerLanguage,
    pub title: Option<String>,
    pub start_position: Option<f64>,
    pub panel_bg: u32,
    pub accent: u32,
    pub track_bg: u32,
}

pub struct PlayerThread {
    hwnd: isize,
    handle: Option<JoinHandle<()>>,
    active: Arc<AtomicBool>,
    position_ms: Arc<AtomicU64>,
    duration_ms: Arc<AtomicU64>,
}

impl PlayerThread {
    pub fn spawn(config: PlayerConfig) -> Result<Self, PlayerError> {
        log("spawn requested");
        #[cfg(feature = "production")]
        let lock = engine_lock();
        #[cfg(feature = "production")]
        if matches!(&config.source, PlayerSource::Vault { .. }) {
            verify_engine(&config.engine_dll, &lock).map_err(PlayerError::Engine)?;
            log("engine hash verified");
        }
        let active = Arc::new(AtomicBool::new(false));
        let position_ms = Arc::new(AtomicU64::new(0));
        let duration_ms = Arc::new(AtomicU64::new(0));
        let thread_active = Arc::clone(&active);
        let thread_position = Arc::clone(&position_ms);
        let thread_duration = Arc::clone(&duration_ms);
        let (ready_tx, ready_rx) = mpsc::channel();
        let handle = thread::Builder::new()
            .name("private-vault-video".into())
            .spawn(move || {
                player_entry(
                    config,
                    thread_active,
                    thread_position,
                    thread_duration,
                    ready_tx,
                )
            })
            .map_err(|error| PlayerError::Window(error.to_string()))?;
        let hwnd = match ready_rx.recv_timeout(Duration::from_secs(30)) {
            Ok(Ok(hwnd)) => hwnd,
            Ok(Err(error)) => {
                let _ = handle.join();
                return Err(error);
            }
            Err(_) => {
                return Err(PlayerError::Window(
                    "video player did not become ready".into(),
                ));
            }
        };
        log("player ready");
        Ok(Self {
            hwnd,
            handle: Some(handle),
            active,
            position_ms,
            duration_ms,
        })
    }

    pub fn is_active(&self) -> bool {
        self.active.load(Ordering::Acquire)
    }

    pub fn is_finished(&self) -> bool {
        self.handle.as_ref().is_some_and(JoinHandle::is_finished)
    }

    pub fn position_ms(&self) -> u64 {
        self.position_ms.load(Ordering::Acquire)
    }

    pub fn duration_ms(&self) -> u64 {
        self.duration_ms.load(Ordering::Acquire)
    }

    pub fn wait(&mut self) {
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }

    pub fn close(&mut self) {
        log("close requested");
        self.active.store(false, Ordering::Release);
        if self.hwnd != 0 {
            unsafe { PostMessageW(self.hwnd as HWND, WM_CLOSE, 0, 0) };
            self.hwnd = 0;
        }
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for PlayerThread {
    fn drop(&mut self) {
        self.close();
    }
}

fn player_entry(
    config: PlayerConfig,
    active: Arc<AtomicBool>,
    position_ms: Arc<AtomicU64>,
    duration_ms: Arc<AtomicU64>,
    ready: mpsc::Sender<Result<isize, PlayerError>>,
) {
    let result = run_player(config, active, position_ms, duration_ms, &ready);
    if let Err(error) = result {
        log(format!("video player failed: {error}"));
        let _ = ready.send(Err(error));
    }
}

fn run_player(
    config: PlayerConfig,
    active: Arc<AtomicBool>,
    position_ms: Arc<AtomicU64>,
    duration_ms: Arc<AtomicU64>,
    ready: &mpsc::Sender<Result<isize, PlayerError>>,
) -> Result<(), PlayerError> {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    // ADR-0024：写入播放器配色（JS 传入），旧 Win32 面板绘制读取；nsh 控件经 set_colors 事件获取。
    let _ = UI_COLORS.set(UiColors {
        panel_bg: config.panel_bg,
        accent: config.accent,
        track_bg: config.track_bg,
    });
    let labels = Labels::for_language(config.language);
    #[cfg(feature = "preview")]
    let preview = config.source.is_preview();
    #[cfg(not(feature = "preview"))]
    let preview = false;
    #[cfg(feature = "preview")]
    let title = if preview {
        match config.language {
            PlayerLanguage::Zh => "私密视频预览",
            PlayerLanguage::En => "Private Video Preview",
        }
    } else {
        labels.title
    };
    #[cfg(not(feature = "preview"))]
    let title = labels.title;
    let title = config
        .title
        .as_deref()
        .filter(|title| !title.trim().is_empty())
        .unwrap_or(title);
    let hwnd = create_main_window(title, preview)?;
    log("main window created");
    let app = App::new(config, active, position_ms, duration_ms, labels);
    APP.with(|slot| *slot.borrow_mut() = Some(app));
    let init = with_app(|app| -> Result<(), PlayerError> {
        app.hwnd = hwnd;
        app.create_children()?;
        app.load_settings();
        app.apply_initial_rect();
        app.create_accelerators()?;
        app.show();
        log("window shown");
        if app.error.is_some() {
            return Err(PlayerError::Privacy(app.labels.privacy_error.into()));
        }
        app.init_player()?;
        log("player initialized");
        Ok(())
    })
    .unwrap_or_else(|| Err(PlayerError::Window("application state unavailable".into())));
    if let Err(error) = init {
        with_app(|app| app.shutdown());
        unsafe { DestroyWindow(hwnd) };
        return Err(error);
    }
    let _ = ready.send(Ok(hwnd as isize));
    log("message loop starting");
    message_loop(hwnd);
    log("message loop exited");
    APP.with(|slot| {
        if let Some(mut app) = slot.borrow_mut().take() {
            app.shutdown();
        }
    });
    Ok(())
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize)]
struct StoredRect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

impl From<RECT> for StoredRect {
    fn from(value: RECT) -> Self {
        Self {
            left: value.left,
            top: value.top,
            right: value.right,
            bottom: value.bottom,
        }
    }
}

impl From<StoredRect> for RECT {
    fn from(value: StoredRect) -> Self {
        Self {
            left: value.left,
            top: value.top,
            right: value.right,
            bottom: value.bottom,
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
struct StoredSettings {
    rect: Option<StoredRect>,
    volume: Option<f64>,
    muted: Option<bool>,
}

#[derive(Clone, Copy)]
struct ButtonDrawState {
    hover_button: HWND,
    duration_label: HWND,
    panel_brush: HBRUSH,
    show_play: bool,
    muted: bool,
    text_mode: bool,
    back_text: &'static str,
}

thread_local! {
    static BUTTON_DRAW_STATE: RefCell<ButtonDrawState> = const {
        RefCell::new(ButtonDrawState {
            hover_button: std::ptr::null_mut(),
            duration_label: std::ptr::null_mut(),
            panel_brush: std::ptr::null_mut(),
            show_play: false,
            muted: false,
            text_mode: false,
            back_text: "返回",
        })
    };
}

struct App {
    hwnd: HWND,
    video: HWND,
    error_label: HWND,
    control_panel: HWND,
    seek: HWND,
    volume: HWND,
    play: HWND,
    mute: HWND,
    subtitle: HWND,
    fullscreen: HWND,
    close: HWND,
    time_label: HWND,
    duration_label: HWND,
    font: HFONT,
    font_owned: bool,
    time_font: HFONT,
    time_font_owned: bool,
    panel_brush: HBRUSH,
    hover_button: HWND,
    accelerators: HACCEL,
    labels: Labels,
    config: PlayerConfig,
    #[cfg(feature = "production")]
    engine_lock: EngineLock,
    runtime: Option<Arc<dyn VideoRuntime>>,
    event_stop: Option<Arc<AtomicBool>>,
    event_thread: Option<JoinHandle<()>>,
    #[cfg(feature = "preview")]
    preview_runtime: Option<Arc<PreviewRuntime>>,
    #[cfg(feature = "preview")]
    preview_render_stop: Option<Arc<AtomicBool>>,
    #[cfg(feature = "preview")]
    preview_render_thread: Option<JoinHandle<()>>,
    #[cfg(feature = "production")]
    registry: Option<Arc<StreamRegistry>>,
    #[cfg(feature = "production")]
    registry_user_data: Option<*mut Arc<StreamRegistry>>,
    active: Arc<AtomicBool>,
    position_ms: Arc<AtomicU64>,
    duration_ms: Arc<AtomicU64>,
    resume_position: Option<f64>,
    settings_path: PathBuf,
    windowed_rect: RECT,
    saved_style: isize,
    fullscreen_active: bool,
    controls_visible: bool,
    controls_hide_at: Option<Instant>,
    last_controls_reveal: Option<Instant>,
    suppress_reveal_until: Option<Instant>,
    seeking_until: Option<Instant>,
    seek_dragging: bool,
    seek_resume_after_drag: Option<bool>,
    seek_pending: Option<(Instant, bool)>,
    last_seek_emit: Option<Instant>,
    volume_value: f64,
    muted: bool,
    speed: f64,
    osd: HWND,
    osd_deadline: Option<Instant>,
    osd_fade_started: Option<Instant>,
    file_loaded: bool,
    ended: bool,
    #[cfg(feature = "production")]
    fallback_attempted: bool,
    open_started: Instant,
    error: Option<String>,
    shutdown_done: bool,
    decoder_logged: bool,
    #[cfg(feature = "nsh-controls")]
    nsh_view: Option<Rc<AppView>>,
    #[cfg(feature = "nsh-controls")]
    nsh_host: Option<HostChannel>,
    #[cfg(feature = "nsh-controls")]
    nsh_commands: Arc<Mutex<VecDeque<serde_json::Value>>>,
    #[cfg(feature = "nsh-controls")]
    nsh_ready: Arc<AtomicBool>,
    #[cfg(feature = "nsh-controls")]
    nsh_generation: Arc<AtomicU64>,
    #[cfg(feature = "nsh-controls")]
    nsh_revision: u64,
    #[cfg(feature = "nsh-controls")]
    nsh_speed_menu_open: bool,
    #[cfg(feature = "nsh-controls")]
    nsh_colors_sent: bool,
    last_cursor: Option<(i32, i32)>,
}

impl App {
    fn new(
        config: PlayerConfig,
        active: Arc<AtomicBool>,
        position_ms: Arc<AtomicU64>,
        duration_ms: Arc<AtomicU64>,
        labels: Labels,
    ) -> Self {
        let app = Self {
            hwnd: std::ptr::null_mut(),
            video: std::ptr::null_mut(),
            error_label: std::ptr::null_mut(),
            control_panel: std::ptr::null_mut(),
            seek: std::ptr::null_mut(),
            volume: std::ptr::null_mut(),
            play: std::ptr::null_mut(),
            mute: std::ptr::null_mut(),
            subtitle: std::ptr::null_mut(),
            fullscreen: std::ptr::null_mut(),
            close: std::ptr::null_mut(),
            time_label: std::ptr::null_mut(),
            duration_label: std::ptr::null_mut(),
            font: std::ptr::null_mut(),
            font_owned: false,
            time_font: std::ptr::null_mut(),
            time_font_owned: false,
            panel_brush: unsafe { CreateSolidBrush(config.panel_bg) },
            hover_button: std::ptr::null_mut(),
            accelerators: std::ptr::null_mut(),
            labels,
            settings_path: config.settings_path.clone(),
            resume_position: config.start_position,
            config,
            #[cfg(feature = "production")]
            engine_lock: engine_lock(),
            runtime: None,
            event_stop: None,
            event_thread: None,
            #[cfg(feature = "preview")]
            preview_runtime: None,
            #[cfg(feature = "preview")]
            preview_render_stop: None,
            #[cfg(feature = "preview")]
            preview_render_thread: None,
            #[cfg(feature = "production")]
            registry: None,
            #[cfg(feature = "production")]
            registry_user_data: None,
            active,
            position_ms,
            duration_ms,
            windowed_rect: RECT {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            },
            saved_style: 0,
            fullscreen_active: false,
            controls_visible: true,
            controls_hide_at: None,
            last_controls_reveal: None,
            suppress_reveal_until: None,
            seeking_until: None,
            seek_dragging: false,
            seek_resume_after_drag: None,
            seek_pending: None,
            last_seek_emit: None,
            volume_value: 100.0,
            muted: false,
            speed: session_speed(),
            osd: std::ptr::null_mut(),
            osd_deadline: None,
            osd_fade_started: None,
            file_loaded: false,
            ended: false,
            #[cfg(feature = "production")]
            fallback_attempted: false,
            last_cursor: None,
            open_started: Instant::now(),
            error: None,
            shutdown_done: false,
            decoder_logged: false,
            #[cfg(feature = "nsh-controls")]
            nsh_view: None,
            #[cfg(feature = "nsh-controls")]
            nsh_host: None,
            #[cfg(feature = "nsh-controls")]
            nsh_commands: Arc::new(Mutex::new(VecDeque::new())),
            #[cfg(feature = "nsh-controls")]
            nsh_ready: Arc::new(AtomicBool::new(false)),
            #[cfg(feature = "nsh-controls")]
            nsh_generation: Arc::new(AtomicU64::new(
                NSH_SESSION_GENERATION.fetch_add(1, Ordering::Relaxed),
            )),
            #[cfg(feature = "nsh-controls")]
            nsh_revision: 0,
            #[cfg(feature = "nsh-controls")]
            nsh_speed_menu_open: false,
            #[cfg(feature = "nsh-controls")]
            nsh_colors_sent: false,
        };
        app.sync_button_draw_state();
        app
    }

    fn sync_button_draw_state(&self) {
        BUTTON_DRAW_STATE.with(|slot| {
            let mut state = slot.borrow_mut();
            state.hover_button = self.hover_button;
            state.duration_label = self.duration_label;
            state.panel_brush = self.panel_brush;
            state.show_play = control_text(self.play) == self.labels.play;
            state.muted = self.muted;
            state.text_mode = self.error.is_some();
            state.back_text = self.labels.back;
        });
    }

    fn create_children(&mut self) -> Result<(), PlayerError> {
        let hinstance = unsafe { GetModuleHandleW(std::ptr::null()) } as HINSTANCE;
        let controls = INITCOMMONCONTROLSEX {
            dwSize: std::mem::size_of::<INITCOMMONCONTROLSEX>() as u32,
            dwICC: ICC_BAR_CLASSES,
        };
        if unsafe { InitCommonControlsEx(&controls) } == 0 {
            return Err(PlayerError::Window(
                "common controls initialization failed".into(),
            ));
        }
        self.video = create_window(
            self.hwnd,
            w!("STATIC"),
            w!(""),
            WS_CHILD | WS_VISIBLE | WS_CLIPSIBLINGS,
            0,
            0,
            100,
            100,
            0,
            hinstance,
        )?;
        self.error_label = create_window(
            self.hwnd,
            w!("STATIC"),
            w!(""),
            WS_CHILD | SS_CENTER | SS_CENTERIMAGE,
            0,
            0,
            100,
            100,
            0,
            hinstance,
        )?;
        self.control_panel = create_window(
            self.hwnd,
            w!("PrivateVaultVideoControls"),
            w!(""),
            WS_CHILD | WS_VISIBLE | WS_CLIPCHILDREN | WS_CLIPSIBLINGS,
            0,
            0,
            100,
            100,
            0,
            hinstance,
        )?;
        self.play = create_button(self.control_panel, hinstance, self.labels.pause, ID_PLAY)?;
        self.mute = create_button(self.control_panel, hinstance, self.labels.mute, ID_MUTE)?;
        self.subtitle = create_button(
            self.control_panel,
            hinstance,
            self.labels.subtitle,
            ID_SUBTITLE,
        )?;
        self.fullscreen = create_button(
            self.control_panel,
            hinstance,
            self.labels.fullscreen,
            ID_FULLSCREEN,
        )?;
        self.close = create_button(self.control_panel, hinstance, self.labels.close, ID_CLOSE)?;
        self.seek = create_window(
            self.control_panel,
            w!("msctls_trackbar32"),
            w!(""),
            WS_CHILD | WS_VISIBLE | TBS_HORZ | TBS_NOTICKS | TBS_TRANSPARENTBKGND,
            0,
            0,
            100,
            24,
            ID_SEEK,
            hinstance,
        )?;
        self.volume = create_window(
            self.control_panel,
            w!("msctls_trackbar32"),
            w!(""),
            WS_CHILD | WS_VISIBLE | TBS_HORZ | TBS_NOTICKS | TBS_TRANSPARENTBKGND,
            0,
            0,
            100,
            24,
            ID_VOLUME,
            hinstance,
        )?;
        self.time_label = create_window(
            self.control_panel,
            w!("STATIC"),
            w!("00:00"),
            WS_CHILD | WS_VISIBLE | SS_LEFT | SS_CENTERIMAGE,
            0,
            0,
            42,
            14,
            0,
            hinstance,
        )?;
        self.duration_label = create_window(
            self.control_panel,
            w!("STATIC"),
            w!("00:00"),
            WS_CHILD | WS_VISIBLE | SS_RIGHT | SS_CENTERIMAGE,
            0,
            0,
            42,
            14,
            0,
            hinstance,
        )?;
        let osd_scale = dpi_scale(self.hwnd);
        self.osd = create_window(
            self.hwnd,
            w!("STATIC"),
            w!(""),
            WS_CHILD | SS_CENTER | SS_CENTERIMAGE,
            0,
            0,
            px(OSD_WIDTH, osd_scale),
            px(OSD_HEIGHT, osd_scale),
            0,
            hinstance,
        )?;
        unsafe {
            let ex_style = GetWindowLongPtrW(self.osd, GWL_EXSTYLE);
            SetWindowLongPtrW(
                self.osd,
                GWL_EXSTYLE,
                ex_style | WS_EX_LAYERED as isize | WS_EX_TRANSPARENT as isize,
            );
            SetLayeredWindowAttributes(self.osd, 0, 255, LWA_ALPHA);
            let radius = px(10.0, osd_scale).max(2);
            let region = CreateRoundRectRgn(
                0,
                0,
                px(OSD_WIDTH, osd_scale) + 1,
                px(OSD_HEIGHT, osd_scale) + 1,
                radius,
                radius,
            );
            if !region.is_null() {
                SetWindowRgn(self.osd, region, 1);
            }
        }
        let scale = dpi_scale(self.hwnd);
        let font = unsafe {
            CreateFontW(
                -px(16.0, scale).max(12),
                0,
                0,
                0,
                400,
                0,
                0,
                0,
                1,
                0,
                0,
                5,
                0,
                w!("Microsoft YaHei UI"),
            )
        };
        if font.is_null() {
            self.font = unsafe { GetStockObject(DEFAULT_GUI_FONT) } as HFONT;
            self.font_owned = false;
        } else {
            self.font = font;
            self.font_owned = true;
        }
        let time_font = unsafe {
            CreateFontW(
                -px(12.0, scale).max(10),
                0,
                0,
                0,
                400,
                0,
                0,
                0,
                1,
                0,
                0,
                5,
                0,
                w!("Consolas"),
            )
        };
        if time_font.is_null() {
            self.time_font = unsafe { GetStockObject(DEFAULT_GUI_FONT) } as HFONT;
            self.time_font_owned = false;
        } else {
            self.time_font = time_font;
            self.time_font_owned = true;
        }
        for control in [
            self.error_label,
            self.play,
            self.mute,
            self.subtitle,
            self.fullscreen,
            self.close,
            self.seek,
            self.volume,
            self.time_label,
            self.duration_label,
            self.osd,
        ] {
            if !control.is_null() {
                unsafe { SendMessageW(control, WM_SETFONT, self.font as WPARAM, 1) };
            }
        }
        for control in [self.time_label, self.duration_label] {
            unsafe { SendMessageW(control, WM_SETFONT, self.time_font as WPARAM, 1) };
        }
        set_trackbar(&self.seek, 0, 10_000, 0);
        set_trackbar(&self.volume, 0, 100, 100);
        unsafe {
            SendMessageW(self.seek, TBM_SETTHUMBLENGTH, px(10.0, scale) as WPARAM, 0);
            SendMessageW(
                self.volume,
                TBM_SETTHUMBLENGTH,
                px(10.0, scale) as WPARAM,
                0,
            );
            SetWindowSubclass(self.seek, Some(slider_subclass), ID_SEEK, 0);
            SetWindowSubclass(self.volume, Some(slider_subclass), ID_VOLUME, 0);
        }
        #[cfg(feature = "nsh-controls")]
        if let Err(error) = self.create_nsh_view() {
            log(format!(
                "NSH controls unavailable, falling back to GDI: {error}"
            ));
        }
        self.sync_button_draw_state();
        self.layout();
        Ok(())
    }

    #[cfg(feature = "nsh-controls")]
    fn create_nsh_view(&mut self) -> Result<(), String> {
        let parent = nsh_platform_windows::windows::Win32::Foundation::HWND(self.hwnd as *mut _);
        let view = AppView::new(
            Some(parent),
            NshAppOptions {
                app_id: "com.privatevault.video".into(),
                trace: false,
                ..NshAppOptions::default()
            },
        )
        .map_err(|error| error.to_string())?;
        let host = view.host();
        let commands = self.nsh_commands.clone();
        let ready = self.nsh_ready.clone();
        let generation = self.nsh_generation.clone();
        let hwnd_raw = self.hwnd as isize;
        host.handle("ui_ready", {
            let ready = ready.clone();
            move |call| {
                ready.store(true, Ordering::Release);
                if !call.is_post() {
                    call.resolve(serde_json::Value::Null);
                }
            }
        });
        host.handle("command", {
            let commands = commands.clone();
            let generation = generation.clone();
            move |mut call| {
                let data = call.take_data();
                let session = data
                    .get("session_generation")
                    .and_then(serde_json::Value::as_u64)
                    .unwrap_or(0);
                if session != generation.load(Ordering::Acquire) {
                    if !call.is_post() {
                        call.resolve(serde_json::Value::Null);
                    }
                    return;
                }
                if let Ok(mut queue) = commands.lock() {
                    if queue.len() >= 32 {
                        queue.pop_front();
                    }
                    queue.push_back(data);
                }
                unsafe {
                    PostMessageW(hwnd_raw as HWND, WM_APP_NSH_COMMAND, 0, 0);
                }
                if !call.is_post() {
                    call.resolve(serde_json::Value::Null);
                }
            }
        });
        let capabilities = nsh_core::access::Capabilities::from_json(
            &serde_json::json!({ "host": ["ui_ready", "command"] }),
        )?;
        view.load(
            Root::of::<crate::nsh_ui::VideoControls>()
                .capabilities(capabilities)
                .into(),
        );
        unsafe {
            let view_hwnd = view.hwnd().0 as HWND;
            SetWindowSubclass(
                view_hwnd,
                Some(nsh_view_subclass),
                0x4E53,
                self.hwnd as usize,
            );
            for control in [
                self.control_panel,
                self.play,
                self.mute,
                self.subtitle,
                self.fullscreen,
                self.close,
                self.seek,
                self.volume,
                self.time_label,
                self.duration_label,
            ] {
                if !control.is_null() {
                    ShowWindow(control, SW_HIDE);
                }
            }
        }
        self.nsh_view = Some(view);
        self.nsh_host = Some(host);
        if let Some(view) = &self.nsh_view {
            unsafe { ShowWindow(view.hwnd().0 as HWND, SW_SHOW) };
        }
        log("NSH controls created");
        Ok(())
    }

    #[cfg(feature = "nsh-controls")]
    fn install_video_mouse_forwarding(&self) {
        if self.video.is_null() || self.nsh_view.is_none() {
            return;
        }
        unsafe {
            SetWindowSubclass(
                self.video,
                Some(video_mouse_subclass),
                0x4E56,
                self.hwnd as usize,
            );
            EnumChildWindows(
                self.video,
                Some(install_video_mouse_subclass),
                self.hwnd as LPARAM,
            );
        }
    }

    #[cfg(feature = "nsh-controls")]
    fn nsh_layout(&self, client: &RECT, scale: f64) -> bool {
        let Some(view) = &self.nsh_view else {
            return false;
        };
        let width = client.right.max(1);
        let height = client.bottom.max(1);
        let margin = px(PANEL_SIDE_MARGIN, scale);
        let bar_height = px(PANEL_HEIGHT, scale);
        let window_height = bar_height
            + if self.nsh_speed_menu_open {
                px(SPEED_MENU_EXTRA, scale)
            } else {
                0
            };
        let panel_width = (width - margin * 2).max(1);
        let panel_y = (height - window_height - px(PANEL_BOTTOM_GAP, scale)).max(0);
        let view_hwnd = view.hwnd().0 as HWND;
        unsafe {
            MoveWindow(view_hwnd, margin, panel_y, panel_width, window_height, 1);
            let region = nsh_control_region(
                panel_width,
                window_height,
                bar_height,
                self.nsh_speed_menu_open,
                scale,
            );
            if !region.is_null() {
                SetWindowRgn(view_hwnd, region, 1);
            }
            SetWindowPos(
                view_hwnd,
                HWND_TOP,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
            if self.controls_visible {
                ShowWindow(view_hwnd, SW_SHOW);
            } else {
                ShowWindow(view_hwnd, SW_HIDE);
            }
        }
        true
    }

    #[cfg(feature = "nsh-controls")]
    fn send_nsh_snapshot(&mut self) {
        let Some(host) = self.nsh_host.as_ref() else {
            return;
        };
        if !self.nsh_ready.load(Ordering::Acquire) {
            return;
        }
        // ADR-0024：首次快照推送时顺带发送皮肤配色（nsh 控件替换硬编码 PANEL_BG/ACCENT；传 [r, g, b] 数组免字符串往返）。
        if !self.nsh_colors_sent {
            self.nsh_colors_sent = true;
            let colors = ui_colors();
            let channels = |value: u32| [(value >> 16) & 0xff, (value >> 8) & 0xff, value & 0xff];
            let _ = host.send(
                "set_colors",
                serde_json::json!({
                    "panel_bg": channels(colors.panel_bg),
                    "accent": channels(colors.accent),
                    "track_bg": channels(colors.track_bg),
                }),
            );
        }
        let runtime = self.runtime.as_ref();
        let paused = runtime
            .map(|runtime| runtime.property_bool("pause"))
            .unwrap_or(true);
        let duration = runtime
            .and_then(|runtime| runtime.property_f64("duration"))
            .unwrap_or(0.0);
        let position = runtime
            .and_then(|runtime| runtime.property_f64("time-pos"))
            .unwrap_or(0.0);
        let volume = runtime
            .and_then(|runtime| runtime.property_f64("volume"))
            .unwrap_or(self.volume_value);
        let muted = runtime
            .map(|runtime| runtime.property_bool("mute"))
            .unwrap_or(self.muted);
        let subtitle = runtime
            .map(|runtime| runtime.property_bool("sub-visibility"))
            .unwrap_or(false);
        self.nsh_revision = self.nsh_revision.wrapping_add(1);
        let payload = serde_json::json!({
            "session_generation": self.nsh_generation.load(Ordering::Acquire),
            "revision": self.nsh_revision,
            "is_playing": !paused && !self.ended,
            "is_loading": !self.file_loaded && self.error.is_none(),
            "position_ms": (position.max(0.0) * 1000.0).round() as u64,
            "duration_ms": (duration.max(0.0) * 1000.0).round() as u64,
            "volume": volume.round().clamp(0.0, 100.0) as u32,
            "muted": muted,
            "subtitle_visible": subtitle,
            "fullscreen": self.fullscreen_active,
            "seeking": self.seek_pending.is_some(),
            "seeking_label": self.labels.seeking,
            "speed": self.speed,
            "speed_menu_open": self.nsh_speed_menu_open,
            "error": self.error,
        });
        let _ = host.send("snapshot", payload);
    }

    #[cfg(feature = "nsh-controls")]
    fn apply_nsh_commands(&mut self) {
        let drained: Vec<serde_json::Value> = {
            let Ok(mut queue) = self.nsh_commands.lock() else {
                return;
            };
            queue.drain(..).collect()
        };
        for command in drained {
            self.apply_nsh_command(command);
        }
    }

    #[cfg(feature = "nsh-controls")]
    fn apply_nsh_command(&mut self, command: serde_json::Value) {
        let Some(name) = command.get("command").and_then(serde_json::Value::as_str) else {
            return;
        };
        log(format!("NSH command {name}"));
        match name {
            "toggle_play" => self.toggle_pause(),
            "seek" => {
                let position = command
                    .get("position_ms")
                    .and_then(serde_json::Value::as_u64)
                    .unwrap_or(0) as f64
                    / 1000.0;
                let exact = command
                    .get("exact")
                    .and_then(serde_json::Value::as_bool)
                    .unwrap_or(false);
                let dragging = command
                    .get("dragging")
                    .and_then(serde_json::Value::as_bool)
                    .unwrap_or(false);
                if dragging {
                    self.begin_seek_drag();
                }
                if exact {
                    let resume = self.seek_resume_after_drag.take().unwrap_or(false);
                    self.seek_pending = Some((Instant::now(), resume));
                }
                if let Some(runtime) = self.runtime.as_ref() {
                    let _ = runtime.command(&format!(
                        "seek {position:.3} absolute+{}",
                        if exact { "exact" } else { "keyframes" }
                    ));
                    if exact && matches!(self.seek_pending, Some((_, true))) {
                        let _ = runtime.command("set pause no");
                        log("seek drag: resumed");
                    }
                }
                self.seeking_until = Some(Instant::now() + Duration::from_millis(800));
                self.update_ui();
            }
            "set_volume" => {
                let volume = command
                    .get("volume")
                    .and_then(serde_json::Value::as_u64)
                    .unwrap_or(0)
                    .min(100);
                if let Some(runtime) = self.runtime.as_ref() {
                    let _ = runtime.command(&format!("set volume {volume}"));
                }
                self.volume_value = volume as f64;
                self.save_settings();
                self.update_ui();
            }
            "toggle_mute" => self.toggle_mute(),
            "set_subtitle" => {
                let visible = command
                    .get("visible")
                    .and_then(serde_json::Value::as_bool)
                    .unwrap_or(false);
                if let Some(runtime) = self.runtime.as_ref() {
                    let _ = runtime.command(if visible {
                        "set sub-visibility yes"
                    } else {
                        "set sub-visibility no"
                    });
                }
                self.update_ui();
            }
            "toggle_fullscreen" => self.toggle_fullscreen(),
            "close" => self.close_window(),
            "seek_relative" => {
                let seconds = command
                    .get("seconds")
                    .and_then(serde_json::Value::as_f64)
                    .unwrap_or(0.0);
                self.seek_relative(seconds);
            }
            "set_speed" => {
                let value = command
                    .get("value")
                    .and_then(serde_json::Value::as_f64)
                    .unwrap_or(self.speed);
                self.apply_speed(value);
            }
            "speed_menu" => {
                let open = command
                    .get("open")
                    .and_then(serde_json::Value::as_bool)
                    .unwrap_or(false);
                self.set_speed_menu(open);
            }
            _ => {}
        }
        if name != "speed_menu" {
            self.close_speed_menu();
        }
        self.reveal_controls();
    }

    fn load_settings(&mut self) {
        let settings = fs::read(&self.settings_path)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<StoredSettings>(&bytes).ok())
            .unwrap_or_default();
        if let Some(volume) = settings.volume.filter(|value| value.is_finite()) {
            self.volume_value = volume.clamp(0.0, 100.0);
        }
        self.muted = settings.muted.unwrap_or(false);
        let rect = settings
            .rect
            .map(RECT::from)
            .unwrap_or_else(default_window_rect);
        self.windowed_rect = clamp_rect(rect);
    }

    fn apply_initial_rect(&self) {
        let rect = self.windowed_rect;
        unsafe {
            SetWindowPos(
                self.hwnd,
                HWND_TOP,
                rect.left,
                rect.top,
                rect.right - rect.left,
                rect.bottom - rect.top,
                SWP_NOZORDER | SWP_NOACTIVATE,
            )
        };
    }

    fn save_settings(&self) {
        if self.windowed_rect.right <= self.windowed_rect.left
            || self.windowed_rect.bottom <= self.windowed_rect.top
        {
            return;
        }
        let settings = StoredSettings {
            rect: Some(self.windowed_rect.into()),
            volume: Some(self.volume_value),
            muted: Some(self.muted),
        };
        let Ok(text) = serde_json::to_vec_pretty(&settings) else {
            return;
        };
        if let Some(parent) = self.settings_path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let temp = self.settings_path.with_extension("json.tmp");
        if fs::write(&temp, &text).is_ok() {
            let _ = fs::rename(&temp, &self.settings_path);
        } else {
            let _ = fs::write(&self.settings_path, &text);
        }
    }

    fn init_player(&mut self) -> Result<(), PlayerError> {
        match self.config.source.clone() {
            #[cfg(feature = "production")]
            PlayerSource::Vault { reader, token } => self.init_mpv(reader, &token),
            #[cfg(feature = "preview")]
            PlayerSource::Preview => self.init_preview(),
        }
    }

    #[cfg(feature = "production")]
    fn init_mpv(&mut self, reader: Arc<VaultReader>, token: &str) -> Result<(), PlayerError> {
        let runtime = Arc::new(
            MpvRuntime::new(&self.config.engine_dll, self.video, &self.engine_lock)
                .map_err(PlayerError::Mpv)?,
        );
        log("libmpv initialized");
        let registry = StreamRegistry::new(reader, token);
        let registration = Box::into_raw(Box::new(Arc::clone(&registry)));
        if let Err(error) = runtime.register_stream(registration.cast()) {
            unsafe { drop(Box::from_raw(registration)) };
            return Err(PlayerError::Mpv(error));
        }
        let uri = registry.uri();
        let result = (|| -> Result<(), String> {
            runtime.open(&uri)?;
            runtime.command("set pause no")?;
            runtime.command(&format!("set volume {}", self.volume_value))?;
            runtime.command(if self.muted {
                "set mute yes"
            } else {
                "set mute no"
            })?;
            runtime.command(&speed_command(self.speed))?;
            Ok(())
        })();
        if let Err(error) = result {
            unsafe { drop(Box::from_raw(registration)) };
            return Err(PlayerError::Mpv(error));
        }
        if let Err(error) = self.start_event_thread(runtime.clone()) {
            unsafe { drop(Box::from_raw(registration)) };
            return Err(error);
        }
        log("stream callback registered");
        self.registry = Some(registry);
        self.registry_user_data = Some(registration);
        self.finish_player_init();
        Ok(())
    }

    #[cfg(feature = "preview")]
    fn init_preview(&mut self) -> Result<(), PlayerError> {
        let runtime = Arc::new(PreviewRuntime::new(self.volume_value, self.muted));
        runtime
            .command(&format!("set volume {}", self.volume_value))
            .map_err(PlayerError::Mpv)?;
        runtime
            .command(if self.muted {
                "set mute yes"
            } else {
                "set mute no"
            })
            .map_err(PlayerError::Mpv)?;
        runtime
            .command(&speed_command(self.speed))
            .map_err(PlayerError::Mpv)?;
        unsafe { SetWindowSubclass(self.video, Some(crate::preview::video_subclass), 0, 0) };
        let render_stop = Arc::new(AtomicBool::new(false));
        let render_thread =
            crate::preview::start_render_thread(self.video, Arc::clone(&render_stop));
        self.preview_render_stop = Some(render_stop);
        self.preview_render_thread = Some(render_thread);
        self.preview_runtime = Some(Arc::clone(&runtime));
        crate::preview::set_preview_runtime(Arc::clone(&runtime));
        self.start_event_thread(runtime)?;
        self.finish_player_init();
        self.update_preview_title(crate::preview::PreviewMode::Normal);
        Ok(())
    }

    fn start_event_thread(&mut self, runtime: Arc<dyn VideoRuntime>) -> Result<(), PlayerError> {
        let event_stop = Arc::new(AtomicBool::new(false));
        let thread_stop = Arc::clone(&event_stop);
        let event_runtime = runtime.clone();
        let event_hwnd = self.hwnd as isize;
        let event_thread = thread::Builder::new()
            .name("private-vault-video-events".into())
            .spawn(move || {
                log("video event thread starting");
                while !thread_stop.load(Ordering::Acquire) {
                    if let Some(event) = event_runtime.wait_event(0.1) {
                        if thread_stop.load(Ordering::Acquire) {
                            break;
                        }
                        if event.event_id == 0 {
                            continue;
                        }
                        unsafe {
                            PostMessageW(
                                event_hwnd as HWND,
                                WM_APP_EVENT,
                                event.event_id as WPARAM,
                                event.error as LPARAM,
                            )
                        };
                    }
                }
                log("video event thread exiting");
            });
        let event_thread = match event_thread {
            Ok(handle) => handle,
            Err(error) => return Err(PlayerError::Window(error.to_string())),
        };
        self.runtime = Some(runtime);
        self.event_stop = Some(event_stop);
        self.event_thread = Some(event_thread);
        Ok(())
    }

    fn finish_player_init(&mut self) {
        self.raise_control_panel();
        #[cfg(feature = "nsh-controls")]
        self.install_video_mouse_forwarding();
        self.open_started = Instant::now();
        self.active.store(true, Ordering::Release);
        self.set_text(self.play, self.labels.pause);
        set_trackbar(&self.volume, 0, 100, self.volume_value as i32);
    }

    fn create_accelerators(&mut self) -> Result<(), PlayerError> {
        #[cfg_attr(not(feature = "preview"), allow(unused_mut))]
        let mut entries: Vec<ACCEL> = BASE_ACCELS.to_vec();
        #[cfg(feature = "preview")]
        entries.extend([
            ACCEL {
                fVirt: FVIRTKEY,
                key: 0x70,
                cmd: ID_PREVIEW_NORMAL as u16,
            },
            ACCEL {
                fVirt: FVIRTKEY,
                key: 0x71,
                cmd: ID_PREVIEW_LOADING as u16,
            },
            ACCEL {
                fVirt: FVIRTKEY,
                key: 0x72,
                cmd: ID_PREVIEW_DECODE_ERROR as u16,
            },
            ACCEL {
                fVirt: FVIRTKEY,
                key: 0x73,
                cmd: ID_PREVIEW_PRIVACY_ERROR as u16,
            },
            ACCEL {
                fVirt: FVIRTKEY,
                key: 0x31,
                cmd: ID_PREVIEW_SIZE_1 as u16,
            },
            ACCEL {
                fVirt: FVIRTKEY,
                key: 0x32,
                cmd: ID_PREVIEW_SIZE_2 as u16,
            },
            ACCEL {
                fVirt: FVIRTKEY,
                key: 0x33,
                cmd: ID_PREVIEW_SIZE_3 as u16,
            },
            ACCEL {
                fVirt: FVIRTKEY,
                key: 0x4C,
                cmd: ID_PREVIEW_LOCALE as u16,
            },
        ]);
        let mut table = unsafe { CreateAcceleratorTableW(entries.as_ptr(), entries.len() as i32) };
        if table.is_null() {
            let first_error = std::io::Error::last_os_error();
            log(format!(
                "accelerator table attempt failed ({first_error}); retrying"
            ));
            table = unsafe { CreateAcceleratorTableW(entries.as_ptr(), entries.len() as i32) };
            if table.is_null() {
                let error = std::io::Error::last_os_error();
                log(format!("accelerator table creation failed: {error}"));
                return Err(PlayerError::Window(format!(
                    "accelerator table creation failed: {error}"
                )));
            }
        }
        self.accelerators = table;
        Ok(())
    }

    fn show(&mut self) {
        unsafe {
            ShowWindow(self.hwnd, SW_SHOW);
            UpdateWindow(self.hwnd);
            SetForegroundWindow(self.hwnd);
            SetFocus(self.hwnd);
            SetTimer(self.hwnd, TIMER_ID, 200, None);
        }
        if !self.config.source.is_preview()
            && unsafe { SetWindowDisplayAffinity(self.hwnd, WDA_EXCLUDEFROMCAPTURE) } == 0
        {
            self.show_error(self.labels.privacy_error.into());
        }
        self.layout();
    }

    fn raise_control_panel(&self) {
        #[cfg(feature = "nsh-controls")]
        if let Some(view) = &self.nsh_view {
            let hwnd = view.hwnd().0 as HWND;
            unsafe {
                SetWindowPos(
                    hwnd,
                    HWND_TOP,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW,
                );
                InvalidateRect(hwnd, std::ptr::null(), 1);
            }
            return;
        }
        if self.control_panel.is_null() {
            return;
        }
        unsafe {
            SetWindowPos(
                self.control_panel,
                HWND_TOP,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW,
            );
            RedrawWindow(
                self.control_panel,
                std::ptr::null(),
                std::ptr::null_mut(),
                0x0001 | 0x0080 | 0x0100,
            );
        }
    }

    fn layout(&mut self) {
        if self.hwnd.is_null() {
            return;
        }
        let mut client = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        if unsafe { GetClientRect(self.hwnd, &mut client) } == 0 {
            return;
        }
        let scale = dpi_scale(self.hwnd);
        let hide_controls =
            self.fullscreen_active && !self.controls_visible && self.error.is_none();
        let width = client.right.max(1);
        let height = client.bottom.max(1);
        self.layout_osd(width, height, scale);
        if !self.video.is_null() {
            unsafe { MoveWindow(self.video, 0, 0, width, height, 1) };
        }
        if !self.error_label.is_null() {
            unsafe { MoveWindow(self.error_label, 0, 0, width, height, 1) };
        }
        #[cfg(feature = "nsh-controls")]
        if self.nsh_layout(&client, scale) {
            return;
        }
        if self.control_panel.is_null() {
            return;
        }
        let margin = px(PANEL_SIDE_MARGIN, scale);
        let panel_height = px(PANEL_HEIGHT, scale);
        let panel_width = (width - margin * 2).max(1);
        let panel_y = (height - panel_height - px(PANEL_BOTTOM_GAP, scale)).max(0);
        unsafe {
            MoveWindow(
                self.control_panel,
                margin,
                panel_y,
                panel_width,
                panel_height,
                1,
            )
        };
        let radius = px(14.0, scale).max(2);
        let region = unsafe { CreateRoundRectRgn(0, 0, panel_width, panel_height, radius, radius) };
        if !region.is_null() {
            unsafe { SetWindowRgn(self.control_panel, region, 1) };
        }
        if hide_controls {
            return;
        }
        let inner = px(12.0, scale);
        let progress_y = px(10.0, scale);
        let progress_height = px(14.0, scale);
        let time_width = px(42.0, scale);
        let progress_gap = px(8.0, scale);
        if !self.time_label.is_null() {
            unsafe {
                MoveWindow(
                    self.time_label,
                    inner,
                    progress_y,
                    time_width,
                    progress_height,
                    1,
                )
            };
        }
        if !self.duration_label.is_null() {
            unsafe {
                MoveWindow(
                    self.duration_label,
                    panel_width - inner - time_width,
                    progress_y,
                    time_width,
                    progress_height,
                    1,
                )
            };
        }
        if !self.seek.is_null() {
            let seek_x = inner + time_width + progress_gap;
            let seek_width = (panel_width - inner * 2 - time_width * 2 - progress_gap * 2).max(1);
            unsafe {
                MoveWindow(
                    self.seek,
                    seek_x,
                    progress_y,
                    seek_width,
                    progress_height,
                    1,
                )
            };
        }
        let row_y = px(34.0, scale);
        let button_size = px(36.0, scale);
        let button_gap = px(4.0, scale);
        let play_x = inner;
        let mute_x = play_x + button_size + button_gap;
        let volume_x = mute_x + button_size + button_gap;
        let volume_width = px(58.0, scale);
        let close_x = panel_width - inner - button_size;
        let fullscreen_x = close_x - button_size - button_gap;
        let subtitle_x = fullscreen_x - button_size - button_gap;
        for (control, x, width) in [
            (self.play, play_x, button_size),
            (self.mute, mute_x, button_size),
            (self.subtitle, subtitle_x, button_size),
            (self.fullscreen, fullscreen_x, button_size),
            (self.close, close_x, button_size),
        ] {
            if !control.is_null() {
                unsafe { MoveWindow(control, x, row_y, width, button_size, 1) };
            }
        }
        if !self.volume.is_null() {
            unsafe {
                MoveWindow(
                    self.volume,
                    volume_x,
                    row_y + px(6.0, scale),
                    volume_width,
                    px(24.0, scale),
                    1,
                )
            };
        }
        unsafe { InvalidateRect(self.control_panel, std::ptr::null(), 1) };
    }

    fn layout_osd(&self, width: i32, height: i32, scale: f64) {
        if self.osd.is_null() {
            return;
        }
        #[cfg(feature = "nsh-controls")]
        let menu_open = self.nsh_speed_menu_open;
        #[cfg(not(feature = "nsh-controls"))]
        let menu_open = false;
        let osd_width = px(OSD_WIDTH, scale);
        let osd_height = px(OSD_HEIGHT, scale);
        let panel_height = PANEL_HEIGHT + if menu_open { SPEED_MENU_EXTRA } else { 0.0 };
        let x = ((width - osd_width) / 2).max(0);
        let y = (height
            - px(panel_height, scale)
            - px(PANEL_BOTTOM_GAP, scale)
            - osd_height
            - px(10.0, scale))
        .max(0);
        unsafe { MoveWindow(self.osd, x, y, osd_width, osd_height, 1) };
    }

    fn set_controls_visible(&mut self, visible: bool) {
        if self.controls_visible == visible {
            return;
        }
        self.controls_visible = visible;
        if !visible {
            self.suppress_reveal_until = Some(Instant::now() + Duration::from_millis(300));
            self.hover_button = std::ptr::null_mut();
            #[cfg(feature = "nsh-controls")]
            self.close_speed_menu();
        }
        let command = if visible { SW_SHOW } else { SW_HIDE };
        #[cfg(feature = "nsh-controls")]
        let nsh = self.nsh_view.as_ref().map(|view| view.hwnd().0 as HWND);
        #[cfg(not(feature = "nsh-controls"))]
        let nsh: Option<HWND> = None;
        if let Some(nsh) = nsh {
            unsafe { ShowWindow(nsh, command) };
        } else {
            for control in [
                self.control_panel,
                self.play,
                self.mute,
                self.subtitle,
                self.fullscreen,
                self.close,
                self.seek,
                self.volume,
                self.time_label,
                self.duration_label,
            ] {
                if !control.is_null() {
                    unsafe { ShowWindow(control, command) };
                }
            }
        }
        if visible && self.fullscreen_active {
            self.controls_hide_at = Some(Instant::now() + Duration::from_secs(3));
        } else {
            self.controls_hide_at = None;
        }
        self.layout();
    }

    fn reveal_controls(&mut self) {
        if self.fullscreen_active && self.error.is_none() {
            let now = Instant::now();
            if self
                .suppress_reveal_until
                .map(|until| now < until)
                .unwrap_or(false)
            {
                return;
            }
            if self
                .last_controls_reveal
                .map(|last| now.duration_since(last) < Duration::from_millis(500))
                .unwrap_or(false)
            {
                return;
            }
            self.last_controls_reveal = Some(now);
            self.set_controls_visible(true);
            self.controls_hide_at = Some(now + Duration::from_secs(3));
        }
    }

    fn reveal_controls_now(&mut self) {
        if !self.fullscreen_active || self.error.is_some() {
            return;
        }
        self.last_controls_reveal = Some(Instant::now());
        self.set_controls_visible(true);
        self.controls_hide_at = Some(Instant::now() + Duration::from_secs(3));
    }

    fn reveal_controls_from_pointer(&mut self) {
        if !self.fullscreen_active || self.error.is_some() {
            return;
        }
        let mut point = POINT { x: 0, y: 0 };
        if unsafe { GetCursorPos(&mut point) } == 0
            || unsafe { ScreenToClient(self.hwnd, &mut point) } == 0
        {
            return;
        }
        let moved = self.last_cursor != Some((point.x, point.y));
        self.last_cursor = Some((point.x, point.y));
        if moved {
            self.reveal_controls_now();
        }
    }

    fn update_hover(&mut self, candidate: HWND) {
        let hovered = if self.controls_visible
            && [
                self.play,
                self.mute,
                self.subtitle,
                self.fullscreen,
                self.close,
            ]
            .contains(&candidate)
        {
            candidate
        } else {
            std::ptr::null_mut()
        };
        if self.hover_button == hovered {
            return;
        }
        let previous = self.hover_button;
        self.hover_button = hovered;
        self.sync_button_draw_state();
        for control in [previous, hovered] {
            if !control.is_null() {
                unsafe { InvalidateRect(control, std::ptr::null(), 1) };
            }
        }
    }

    fn tick(&mut self) {
        if self.shutdown_done {
            return;
        }
        self.track_cursor_for_controls();
        self.tick_osd();
        let menu_open = {
            #[cfg(feature = "nsh-controls")]
            {
                self.nsh_speed_menu_open
            }
            #[cfg(not(feature = "nsh-controls"))]
            {
                false
            }
        };
        if self.fullscreen_active
            && self.controls_visible
            && !menu_open
            && self.error.is_none()
            && self
                .controls_hide_at
                .map(|deadline| Instant::now() >= deadline)
                .unwrap_or(false)
        {
            self.set_controls_visible(false);
        }
        if self
            .seek_pending
            .is_some_and(|(started, _)| started.elapsed() >= Duration::from_millis(1500))
        {
            self.seek_pending = None;
            log("seek restart timeout");
        }
        if self.file_loaded {
            self.update_ui();
            if !self.decoder_logged {
                let decoder = self
                    .runtime
                    .as_ref()
                    .and_then(|runtime| runtime.property_string("hwdec-current"))
                    .filter(|value| !value.is_empty());
                if let Some(decoder) = decoder {
                    log(format!("decoder: {decoder}"));
                    self.decoder_logged = true;
                }
            }
        } else if !self.config.source.is_preview()
            && self.error.is_none()
            && self.open_started.elapsed() >= Duration::from_secs(15)
        {
            self.show_error(self.labels.load_timeout.into());
        }
        self.update_activity();
        #[cfg(feature = "nsh-controls")]
        self.send_nsh_snapshot();
    }

    fn on_media_event(&mut self, event_id: u32, error: i32) {
        match event_id {
            MPV_EVENT_FILE_LOADED => {
                self.file_loaded = true;
                self.ended = false;
                self.open_started = Instant::now();
                if let Some(position) = self.resume_position.take()
                    && position > 0.5
                {
                    let command = format!("seek {position:.3} absolute+exact");
                    match self
                        .runtime
                        .as_ref()
                        .map(|runtime| runtime.command(&command))
                    {
                        Some(Ok(())) => {
                            log(format!("resume seek: {position:.3}s"));
                            self.seeking_until = Some(Instant::now() + Duration::from_millis(800));
                        }
                        Some(Err(error)) => log(format!("resume seek failed: {error}")),
                        None => log("resume seek skipped: engine not running"),
                    }
                }
                self.raise_control_panel();
            }
            MPV_EVENT_END_FILE => {
                self.seek_pending = None;
                self.seek_resume_after_drag = None;
                let file_error = self
                    .runtime
                    .as_ref()
                    .and_then(|runtime| runtime.property_string("file-error"))
                    .unwrap_or_else(|| "media decode failed".into());
                #[cfg(feature = "production")]
                if error != 0 && !self.fallback_attempted {
                    log(format!("hardware decode failed: {file_error}"));
                    self.fallback_to_software();
                    return;
                }
                if error != 0 {
                    log(format!("media playback failed: {file_error}"));
                    self.show_error(self.labels.decode_error.into());
                    return;
                }
                self.ended = true;
                self.active.store(false, Ordering::Release);
            }
            MPV_EVENT_PLAYBACK_RESTART => {
                if self.seek_pending.take().is_some() {
                    log("seek restart");
                }
            }
            MPV_EVENT_SHUTDOWN => {
                unsafe { PostMessageW(self.hwnd, WM_CLOSE, 0, 0) };
            }
            _ => {}
        }
    }

    #[cfg(feature = "production")]
    fn fallback_to_software(&mut self) {
        log("software fallback started");
        let result = (|| -> Result<(), String> {
            let runtime = self.runtime.as_ref().ok_or("engine not running")?;
            let registry = self.registry.as_ref().ok_or("encrypted source missing")?;
            let resume_at = runtime
                .property_f64("time-pos")
                .filter(|position| *position > 1.0);
            runtime.command("stop")?;
            registry.refresh_stream()?;
            runtime.command("set hwdec no")?;
            let uri = registry.uri();
            runtime.open(&uri)?;
            runtime.command("set pause no")?;
            let _ = runtime.command(&speed_command(self.speed));
            self.resume_position = resume_at;
            Ok(())
        })();
        self.fallback_attempted = true;
        self.decoder_logged = false;
        self.file_loaded = false;
        self.open_started = Instant::now();
        match result {
            Ok(()) => {
                self.error = None;
                self.ended = false;
                self.active.store(true, Ordering::Release);
                unsafe {
                    ShowWindow(self.error_label, SW_HIDE);
                    ShowWindow(self.video, SW_SHOW);
                }
            }
            Err(error) => {
                log(format!("software fallback failed: {error}"));
                self.show_error(self.labels.decode_error.into());
            }
        }
    }

    fn update_ui(&mut self) {
        let Some(runtime) = self.runtime.as_ref() else {
            return;
        };
        let paused = runtime.property_bool("pause");
        let duration = runtime.property_f64("duration").unwrap_or(0.0);
        let position = runtime.property_f64("time-pos").unwrap_or(0.0);
        self.set_text(
            self.play,
            if paused || self.ended {
                self.labels.play
            } else {
                self.labels.pause
            },
        );
        self.set_text(self.time_label, &format_time(position));
        self.set_text(self.duration_label, &format_time(duration));
        let seeking = self
            .seeking_until
            .map(|until| Instant::now() < until)
            .unwrap_or(false);
        if !seeking && duration > 0.0 {
            let pos = ((position / duration) * 10_000.0)
                .round()
                .clamp(0.0, 10_000.0) as isize;
            unsafe { SendMessageW(self.seek, TBM_SETPOS, 1, pos) };
        }
        self.volume_value = runtime.property_f64("volume").unwrap_or(self.volume_value);
        self.muted = runtime.property_bool("mute");
        unsafe {
            SendMessageW(
                self.volume,
                TBM_SETPOS,
                1,
                self.volume_value.clamp(0.0, 100.0) as isize,
            )
        };
        self.sync_button_draw_state();
    }

    fn track_cursor_for_controls(&mut self) {
        let mut point = POINT { x: 0, y: 0 };
        if unsafe { GetCursorPos(&mut point) } == 0 {
            return;
        }
        let mut client = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        if unsafe { GetClientRect(self.hwnd, &mut client) } == 0
            || unsafe { ScreenToClient(self.hwnd, &mut point) } == 0
        {
            return;
        }
        let moved = self.last_cursor != Some((point.x, point.y));
        self.last_cursor = Some((point.x, point.y));
        let inside =
            point.x >= 0 && point.y >= 0 && point.x < client.right && point.y < client.bottom;
        if moved && inside && self.fullscreen_active && !self.controls_visible {
            self.reveal_controls_now();
        }
    }

    fn update_activity(&mut self) {
        if self.error.is_some() || self.shutdown_done {
            self.active.store(false, Ordering::Release);
            return;
        }
        let Some(runtime) = self.runtime.as_ref() else {
            self.active.store(false, Ordering::Release);
            return;
        };
        let loading = !self.file_loaded;
        let playing = !runtime.property_bool("pause") && !self.ended;
        let duration = runtime.property_f64("duration").unwrap_or(0.0);
        let position = runtime.property_f64("time-pos").unwrap_or(0.0);
        self.position_ms.store(
            (position.max(0.0) * 1000.0).round() as u64,
            Ordering::Release,
        );
        self.duration_ms.store(
            (duration.max(0.0) * 1000.0).round() as u64,
            Ordering::Release,
        );
        self.active.store(loading || playing, Ordering::Release);
    }

    fn on_command(&mut self, id: usize) {
        match id {
            ID_PLAY => self.toggle_pause(),
            ID_MUTE => self.toggle_mute(),
            ID_SUBTITLE => self.toggle_subtitle(),
            ID_FULLSCREEN => self.toggle_fullscreen(),
            ID_CLOSE => self.close_window(),
            ID_ESCAPE => self.on_escape(),
            ID_SEEK_LEFT => self.seek_relative(-10.0),
            ID_SEEK_RIGHT => self.seek_relative(10.0),
            ID_VOLUME_UP => self.change_volume(5.0),
            ID_VOLUME_DOWN => self.change_volume(-5.0),
            ID_SPEED_DOWN => self.adjust_speed(-1),
            ID_SPEED_UP => self.adjust_speed(1),
            ID_SPEED_RESET => self.apply_speed(1.0),
            #[cfg(feature = "preview")]
            ID_PREVIEW_NORMAL => self.preview_state(crate::preview::PreviewMode::Normal),
            #[cfg(feature = "preview")]
            ID_PREVIEW_LOADING => self.preview_state(crate::preview::PreviewMode::Loading),
            #[cfg(feature = "preview")]
            ID_PREVIEW_DECODE_ERROR => self.preview_state(crate::preview::PreviewMode::DecodeError),
            #[cfg(feature = "preview")]
            ID_PREVIEW_PRIVACY_ERROR => {
                self.preview_state(crate::preview::PreviewMode::PrivacyError)
            }
            #[cfg(feature = "preview")]
            ID_PREVIEW_SIZE_1 => self.preview_size(1100, 760),
            #[cfg(feature = "preview")]
            ID_PREVIEW_SIZE_2 => self.preview_size(720, 405),
            #[cfg(feature = "preview")]
            ID_PREVIEW_SIZE_3 => self.preview_size(960, 640),
            #[cfg(feature = "preview")]
            ID_PREVIEW_LOCALE => self.preview_toggle_locale(),
            _ => {}
        }
        #[cfg(feature = "nsh-controls")]
        if !MENU_PRESERVING_KEYS.contains(&id) {
            self.close_speed_menu();
        }
        unsafe { SetFocus(self.hwnd) };
        self.reveal_controls();
    }

    #[cfg(feature = "preview")]
    fn preview_state(&mut self, mode: crate::preview::PreviewMode) {
        if let Some(runtime) = &self.preview_runtime {
            runtime.set_mode(mode);
        }
        if let Some(runtime) = &self.runtime {
            let command = match mode {
                crate::preview::PreviewMode::Normal => "preview-state normal",
                crate::preview::PreviewMode::Loading => "preview-state loading",
                crate::preview::PreviewMode::DecodeError => "preview-state decode-error",
                crate::preview::PreviewMode::PrivacyError => "preview-state privacy-error",
            };
            let _ = runtime.command(command);
        }
        self.error = None;
        self.update_preview_title(mode);
        match mode {
            crate::preview::PreviewMode::Normal => {
                self.error = None;
                self.file_loaded = true;
                self.ended = false;
                self.open_started = Instant::now();
                unsafe {
                    ShowWindow(self.video, SW_SHOW);
                    ShowWindow(self.error_label, SW_HIDE);
                    EnableWindow(self.play, 1);
                    EnableWindow(self.seek, 1);
                }
                self.set_text(self.close, self.labels.close);
                self.set_controls_visible(true);
                self.layout();
                self.update_ui();
            }
            crate::preview::PreviewMode::Loading => {
                self.error = None;
                self.file_loaded = false;
                self.open_started = Instant::now();
                unsafe {
                    ShowWindow(self.video, SW_SHOW);
                    ShowWindow(self.error_label, SW_HIDE);
                    EnableWindow(self.play, 1);
                    EnableWindow(self.seek, 1);
                }
                self.set_text(self.close, self.labels.close);
                self.set_controls_visible(true);
            }
            crate::preview::PreviewMode::DecodeError => {
                self.show_error(self.labels.decode_error.into());
            }
            crate::preview::PreviewMode::PrivacyError => {
                self.show_error(self.labels.privacy_error.into());
            }
        }
        self.reveal_controls();
    }

    #[cfg(feature = "preview")]
    fn update_preview_title(&self, mode: crate::preview::PreviewMode) {
        let state = match mode {
            crate::preview::PreviewMode::Normal => "NORMAL",
            crate::preview::PreviewMode::Loading => "LOADING",
            crate::preview::PreviewMode::DecodeError => "DECODE ERROR",
            crate::preview::PreviewMode::PrivacyError => "PRIVACY ERROR",
        };
        let title = match self.config.language {
            PlayerLanguage::Zh => format!("私密视频预览 · {state}"),
            PlayerLanguage::En => format!("Private Video Preview · {state}"),
        };
        let wide: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
        unsafe { SetWindowTextW(self.hwnd, wide.as_ptr()) };
    }

    #[cfg(feature = "preview")]
    fn preview_size(&mut self, width: i32, height: i32) {
        if self.fullscreen_active {
            self.toggle_fullscreen();
        }
        let screen_width = unsafe { GetSystemMetrics(SM_CXSCREEN) };
        let screen_height = unsafe { GetSystemMetrics(SM_CYSCREEN) };
        let width = width.clamp(480, screen_width);
        let height = height.clamp(320, screen_height);
        let left = ((screen_width - width) / 2).max(0);
        let top = ((screen_height - height) / 2).max(0);
        unsafe {
            SetWindowPos(
                self.hwnd,
                HWND_TOP,
                left,
                top,
                width,
                height,
                SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW,
            )
        };
        self.layout();
    }

    #[cfg(feature = "preview")]
    fn preview_toggle_locale(&mut self) {
        self.config.language = match self.config.language {
            PlayerLanguage::Zh => PlayerLanguage::En,
            PlayerLanguage::En => PlayerLanguage::Zh,
        };
        self.labels = Labels::for_language(self.config.language);
        let mode = self
            .preview_runtime
            .as_ref()
            .map(|runtime| runtime.mode())
            .unwrap_or(crate::preview::PreviewMode::Normal);
        self.update_preview_title(mode);
        self.set_text(self.mute, self.labels.mute);
        self.set_text(self.subtitle, self.labels.subtitle);
        self.set_text(self.fullscreen, self.labels.fullscreen);
        self.set_text(
            self.close,
            if self.error.is_some() {
                self.labels.back
            } else {
                self.labels.close
            },
        );
        self.update_ui();
    }

    fn on_scroll(&mut self, control: HWND, code: u16) {
        let Some(runtime) = self.runtime.as_ref() else {
            return;
        };
        if control == self.seek {
            let pos = unsafe { SendMessageW(self.seek, TBM_GETPOS, 0, 0) } as f64;
            let duration = runtime.property_f64("duration").unwrap_or(0.0);
            if duration <= 0.0 {
                return;
            }
            let target = duration * pos / 10_000.0;
            let now = Instant::now();
            let exact = match code {
                TB_THUMBTRACK => {
                    self.seek_dragging = true;
                    let due = self
                        .last_seek_emit
                        .map(|last| now.duration_since(last) >= Duration::from_millis(80))
                        .unwrap_or(true);
                    if due
                        && runtime
                            .command(&format!("seek {target} absolute+keyframes"))
                            .is_ok()
                    {
                        self.last_seek_emit = Some(now);
                    }
                    false
                }
                TB_THUMBPOSITION => {
                    self.seek_dragging = false;
                    true
                }
                TB_ENDTRACK => {
                    let release = self.seek_dragging;
                    self.seek_dragging = false;
                    release
                }
                _ => true,
            };
            if exact
                && runtime
                    .command(&format!("seek {target} absolute+exact"))
                    .is_ok()
            {
                self.last_seek_emit = Some(now);
            }
            self.seeking_until = Some(now + Duration::from_millis(800));
        } else if control == self.volume {
            let pos = unsafe { SendMessageW(self.volume, TBM_GETPOS, 0, 0) } as f64;
            if runtime.command(&format!("set volume {pos}")).is_ok() {
                self.volume_value = pos;
                self.save_settings();
            }
        }
        self.reveal_controls();
    }

    #[cfg(feature = "nsh-controls")]
    fn begin_seek_drag(&mut self) {
        self.seek_pending = None;
        if self.seek_resume_after_drag.is_some() {
            return;
        }
        let Some(runtime) = self.runtime.as_ref() else {
            return;
        };
        let was_playing = !runtime.property_bool("pause") && !self.ended;
        self.seek_resume_after_drag = Some(was_playing);
        if was_playing {
            let _ = runtime.command("set pause yes");
            log("seek drag: paused");
        }
    }

    fn toggle_pause(&mut self) {
        self.seek_resume_after_drag = None;
        self.seek_pending = None;
        if self.error.is_some() {
            return;
        }
        let Some(runtime) = self.runtime.as_ref() else {
            return;
        };
        if self.ended || runtime.property_bool("eof-reached") {
            let _ = runtime.command("seek 0 absolute");
            let _ = runtime.command("set pause no");
            self.ended = false;
        } else if runtime.property_bool("pause") {
            let _ = runtime.command("set pause no");
        } else {
            let _ = runtime.command("set pause yes");
        }
        self.update_ui();
        self.update_activity();
    }

    fn toggle_mute(&mut self) {
        let Some(runtime) = self.runtime.as_ref() else {
            return;
        };
        let _ = runtime.command("cycle mute");
        self.muted = runtime.property_bool("mute");
        self.save_settings();
        self.update_ui();
    }

    fn toggle_subtitle(&mut self) {
        let Some(runtime) = self.runtime.as_ref() else {
            return;
        };
        let _ = runtime.command("cycle sub-visibility");
        self.update_ui();
    }

    fn seek_relative(&mut self, seconds: f64) {
        let Some(runtime) = self.runtime.as_ref() else {
            return;
        };
        let _ = runtime.command(&format!("seek {seconds} relative"));
        self.seeking_until = Some(Instant::now() + Duration::from_millis(400));
        self.reveal_controls();
        self.update_ui();
    }

    fn change_volume(&mut self, delta: f64) {
        let Some(runtime) = self.runtime.as_ref() else {
            return;
        };
        let current = runtime.property_f64("volume").unwrap_or(self.volume_value);
        let target = (current + delta).clamp(0.0, 100.0);
        if runtime.command(&format!("set volume {target}")).is_ok() {
            self.volume_value = target;
            self.save_settings();
        }
        self.reveal_controls();
        self.update_ui();
    }

    fn apply_speed(&mut self, speed: f64) {
        let value = snap_speed(speed);
        self.speed = value;
        store_session_speed(value);
        if let Some(runtime) = self.runtime.as_ref() {
            let _ = runtime.command(&speed_command(value));
        }
        self.show_speed_osd();
        #[cfg(feature = "nsh-controls")]
        self.send_nsh_snapshot();
        self.reveal_controls();
    }

    fn adjust_speed(&mut self, direction: i32) {
        self.apply_speed(step_speed(self.speed, direction));
    }

    #[cfg(feature = "nsh-controls")]
    fn set_speed_menu(&mut self, open: bool) {
        if self.nsh_speed_menu_open == open {
            return;
        }
        self.nsh_speed_menu_open = open;
        if open {
            self.reveal_controls();
        }
        self.layout();
        self.send_nsh_snapshot();
    }

    #[cfg(feature = "nsh-controls")]
    fn close_speed_menu(&mut self) {
        if self.nsh_speed_menu_open {
            self.set_speed_menu(false);
        }
    }

    fn show_speed_osd(&mut self) {
        if self.osd.is_null() || self.shutdown_done {
            return;
        }
        self.set_text(self.osd, &format_speed(self.speed));
        self.osd_deadline = Some(Instant::now() + Duration::from_millis(1000));
        self.osd_fade_started = None;
        unsafe {
            SetLayeredWindowAttributes(self.osd, 0, 255, LWA_ALPHA);
            ShowWindow(self.osd, SW_SHOW);
            SetWindowPos(
                self.osd,
                HWND_TOP,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
    }

    fn tick_osd(&mut self) {
        let Some(deadline) = self.osd_deadline else {
            return;
        };
        let now = Instant::now();
        if let Some(started) = self.osd_fade_started {
            let progress = now.duration_since(started).as_secs_f64() / 0.25;
            if progress >= 1.0 {
                unsafe { ShowWindow(self.osd, SW_HIDE) };
                self.osd_deadline = None;
                self.osd_fade_started = None;
            } else {
                let alpha = ((1.0 - progress).clamp(0.0, 1.0) * 255.0) as u8;
                unsafe { SetLayeredWindowAttributes(self.osd, 0, alpha, LWA_ALPHA) };
            }
        } else if now >= deadline {
            self.osd_fade_started = Some(now);
        }
    }

    fn on_escape(&mut self) {
        #[cfg(feature = "nsh-controls")]
        if self.nsh_speed_menu_open {
            self.close_speed_menu();
            return;
        }
        if self.fullscreen_active {
            self.toggle_fullscreen();
        } else {
            self.close_window();
        }
    }

    fn toggle_fullscreen(&mut self) {
        if self.fullscreen_active {
            unsafe {
                SetWindowLongPtrW(self.hwnd, GWL_STYLE, self.saved_style);
                SetWindowPos(
                    self.hwnd,
                    HWND_TOP,
                    self.windowed_rect.left,
                    self.windowed_rect.top,
                    self.windowed_rect.right - self.windowed_rect.left,
                    self.windowed_rect.bottom - self.windowed_rect.top,
                    SWP_FRAMECHANGED | SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
            }
            self.fullscreen_active = false;
        } else {
            let mut rect = RECT {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            };
            unsafe { GetWindowRect(self.hwnd, &mut rect) };
            self.windowed_rect = rect;
            self.saved_style = unsafe { GetWindowLongPtrW(self.hwnd, GWL_STYLE) };
            let monitor_rect = current_monitor_rect(self.hwnd);
            let style = (self.saved_style & !(WS_OVERLAPPEDWINDOW as isize)) | WS_POPUP as isize;
            unsafe {
                SetWindowLongPtrW(self.hwnd, GWL_STYLE, style);
                SetWindowPos(
                    self.hwnd,
                    HWND_TOP,
                    monitor_rect.left,
                    monitor_rect.top,
                    monitor_rect.right - monitor_rect.left,
                    monitor_rect.bottom - monitor_rect.top,
                    SWP_FRAMECHANGED | SWP_NOZORDER | SWP_SHOWWINDOW,
                );
            }
            self.fullscreen_active = true;
        }
        self.controls_visible = true;
        self.controls_hide_at = self
            .fullscreen_active
            .then(|| Instant::now() + Duration::from_secs(3));
        #[cfg(feature = "nsh-controls")]
        let nsh = self.nsh_view.as_ref().map(|view| view.hwnd().0 as HWND);
        #[cfg(not(feature = "nsh-controls"))]
        let nsh: Option<HWND> = None;
        if let Some(nsh) = nsh {
            unsafe { ShowWindow(nsh, SW_SHOW) };
        } else {
            for control in [
                self.control_panel,
                self.play,
                self.mute,
                self.subtitle,
                self.fullscreen,
                self.close,
                self.seek,
                self.volume,
                self.time_label,
                self.duration_label,
            ] {
                if !control.is_null() {
                    unsafe { ShowWindow(control, SW_SHOW) };
                }
            }
        }
        self.layout();
        self.reveal_controls();
    }

    fn show_error(&mut self, user_message: String) {
        if self.error.is_some() {
            return;
        }
        log(format!("video player error: {user_message}"));
        self.error = Some(user_message.clone());
        self.active.store(false, Ordering::Release);
        #[cfg(feature = "production")]
        if let Some(registry) = &self.registry {
            registry.invalidate();
        }
        if let Some(runtime) = &self.runtime {
            let _ = runtime.command("stop");
        }
        self.set_text(self.error_label, &user_message);
        self.set_text(self.close, self.labels.back);
        self.set_text(self.play, self.labels.play);
        unsafe {
            ShowWindow(self.video, SW_HIDE);
            ShowWindow(self.error_label, SW_SHOW);
            EnableWindow(self.play, 0);
            EnableWindow(self.seek, 0);
        }
        self.set_controls_visible(true);
        self.layout();
        self.update_ui();
        unsafe { SetTimer(self.hwnd, TIMER_RAISE_ID, 50, None) };
    }

    fn close_window(&mut self) {
        unsafe { PostMessageW(self.hwnd, WM_CLOSE, 0, 0) };
    }

    fn shutdown(&mut self) {
        self.seek_resume_after_drag = None;
        self.seek_pending = None;
        if self.shutdown_done {
            return;
        }
        self.shutdown_done = true;
        log("shutdown started");
        #[cfg(feature = "nsh-controls")]
        if let Some(view) = self.nsh_view.take() {
            view.stop();
        }
        self.active.store(false, Ordering::Release);
        unsafe { KillTimer(self.hwnd, TIMER_ID) };
        if let Some(stop) = self.event_stop.take() {
            stop.store(true, Ordering::Release);
        }
        if let Some(handle) = self.event_thread.take() {
            let _ = handle.join();
        }
        #[cfg(feature = "preview")]
        {
            if let Some(stop) = self.preview_render_stop.take() {
                stop.store(true, Ordering::Release);
            }
            if let Some(handle) = self.preview_render_thread.take() {
                let _ = handle.join();
            }
            crate::preview::clear_preview_runtime();
            self.preview_runtime = None;
        }
        #[cfg(feature = "production")]
        {
            if let Some(registry) = &self.registry {
                registry.invalidate();
            }
        }
        if let Some(runtime) = &self.runtime {
            let _ = runtime.command("stop");
            let _ = runtime.command("quit");
        }
        self.runtime.take();
        #[cfg(feature = "production")]
        {
            self.registry.take();
            if let Some(registration) = self.registry_user_data.take() {
                unsafe { drop(Box::from_raw(registration)) };
            }
        }
        self.save_settings();
        log("shutdown complete");
    }

    fn set_text(&self, control: HWND, text: &str) {
        if control.is_null() {
            return;
        }
        let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
        if control == self.play {
            BUTTON_DRAW_STATE.with(|slot| {
                slot.borrow_mut().show_play = text == self.labels.play;
            });
        }
        if control == self.close {
            BUTTON_DRAW_STATE.with(|slot| {
                let mut state = slot.borrow_mut();
                state.text_mode = self.error.is_some();
                state.back_text = self.labels.back;
            });
        }
        unsafe {
            SetWindowTextW(control, wide.as_ptr());
            InvalidateRect(control, std::ptr::null(), 1);
        }
    }
}

impl Drop for App {
    fn drop(&mut self) {
        self.shutdown();
        if !self.accelerators.is_null() {
            unsafe { DestroyAcceleratorTable(self.accelerators) };
            self.accelerators = std::ptr::null_mut();
        }
        if self.font_owned && !self.font.is_null() {
            unsafe { DeleteObject(self.font as HGDIOBJ) };
            self.font = std::ptr::null_mut();
            self.font_owned = false;
        }
        if self.time_font_owned && !self.time_font.is_null() {
            unsafe { DeleteObject(self.time_font as HGDIOBJ) };
            self.time_font = std::ptr::null_mut();
            self.time_font_owned = false;
        }
        if !self.panel_brush.is_null() {
            unsafe { DeleteObject(self.panel_brush as HGDIOBJ) };
            self.panel_brush = std::ptr::null_mut();
        }
    }
}

fn default_window_rect() -> RECT {
    let width = unsafe { GetSystemMetrics(SM_CXSCREEN) };
    let height = unsafe { GetSystemMetrics(SM_CYSCREEN) };
    let window_width = 1100.min((width - 80).max(640));
    let window_height = 760.min((height - 80).max(480));
    RECT {
        left: ((width - window_width) / 2).max(0),
        top: ((height - window_height) / 2).max(0),
        right: ((width - window_width) / 2).max(0) + window_width,
        bottom: ((height - window_height) / 2).max(0) + window_height,
    }
}

fn clamp_rect(rect: RECT) -> RECT {
    let monitor = unsafe { MonitorFromRect(&rect, MONITOR_DEFAULTTONEAREST) };
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        rcMonitor: RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        },
        rcWork: RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        },
        dwFlags: 0,
    };
    let work = if unsafe { GetMonitorInfoW(monitor, &mut info) } != 0 {
        info.rcWork
    } else {
        RECT {
            left: 0,
            top: 0,
            right: unsafe { GetSystemMetrics(SM_CXSCREEN) },
            bottom: unsafe { GetSystemMetrics(SM_CYSCREEN) },
        }
    };
    let work_width = (work.right - work.left).max(1);
    let work_height = (work.bottom - work.top).max(1);
    let width = (rect.right - rect.left).clamp(480.min(work_width), work_width);
    let height = (rect.bottom - rect.top).clamp(320.min(work_height), work_height);
    let left = rect
        .left
        .clamp(work.left, (work.right - width).max(work.left));
    let top = rect
        .top
        .clamp(work.top, (work.bottom - height).max(work.top));
    RECT {
        left,
        top,
        right: left + width,
        bottom: top + height,
    }
}

fn current_monitor_rect(hwnd: HWND) -> RECT {
    let monitor: HMONITOR = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        rcMonitor: RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        },
        rcWork: RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        },
        dwFlags: 0,
    };
    if unsafe { GetMonitorInfoW(monitor, &mut info) } != 0 {
        info.rcMonitor
    } else {
        RECT {
            left: 0,
            top: 0,
            right: unsafe { GetSystemMetrics(SM_CXSCREEN) },
            bottom: unsafe { GetSystemMetrics(SM_CYSCREEN) },
        }
    }
}

fn format_time(seconds: f64) -> String {
    if !seconds.is_finite() || seconds < 0.0 {
        return "00:00".into();
    }
    let total = seconds as u64;
    let hours = total / 3600;
    let minutes = (total % 3600) / 60;
    let seconds = total % 60;
    if hours > 0 {
        format!("{hours:02}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes:02}:{seconds:02}")
    }
}

/// The NSH view is temporarily taller than the control bar to host the speed menu.
/// Keep only the bar and the floating menu visible so the bar itself does not stretch.
#[cfg(feature = "nsh-controls")]
fn nsh_control_region(
    width: i32,
    window_height: i32,
    bar_height: i32,
    menu_open: bool,
    scale: f64,
) -> HRGN {
    let bar_radius = px(14.0, scale).max(2);
    let bar = unsafe {
        CreateRoundRectRgn(
            0,
            window_height - bar_height,
            width + 1,
            window_height + 1,
            bar_radius,
            bar_radius,
        )
    };
    if !menu_open {
        return bar;
    }
    let menu_radius = px(10.0, scale).max(2);
    let menu_right = width - px(SPEED_MENU_RIGHT, scale);
    let menu_bottom = window_height - px(SPEED_MENU_BOTTOM, scale);
    let menu = unsafe {
        CreateRoundRectRgn(
            menu_right - px(SPEED_MENU_WIDTH, scale),
            menu_bottom - px(SPEED_MENU_HEIGHT, scale),
            menu_right,
            menu_bottom,
            menu_radius,
            menu_radius,
        )
    };
    let combined = unsafe { CreateRectRgn(0, 0, 0, 0) };
    if bar.is_null() || menu.is_null() || combined.is_null() {
        unsafe {
            if !bar.is_null() {
                DeleteObject(bar);
            }
            if !menu.is_null() {
                DeleteObject(menu);
            }
            if !combined.is_null() {
                DeleteObject(combined);
            }
        }
        return unsafe {
            CreateRoundRectRgn(0, 0, width + 1, window_height + 1, bar_radius, bar_radius)
        };
    }
    let result = unsafe { CombineRgn(combined, bar, menu, RGN_OR) };
    unsafe {
        DeleteObject(bar);
        DeleteObject(menu);
        if result == 0 {
            DeleteObject(combined);
            return CreateRoundRectRgn(0, 0, width + 1, window_height + 1, bar_radius, bar_radius);
        }
    }
    combined
}

fn dpi_scale(hwnd: HWND) -> f64 {
    let dpi = unsafe { GetDpiForWindow(hwnd) };
    if dpi == 0 { 1.0 } else { dpi as f64 / 96.0 }
}

fn px(value: f64, scale: f64) -> i32 {
    (value * scale).round() as i32
}

#[allow(clippy::too_many_arguments)]
fn create_window(
    parent: HWND,
    class_name: PCWSTR,
    title: PCWSTR,
    style: u32,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    id: usize,
    hinstance: HINSTANCE,
) -> Result<HWND, PlayerError> {
    let hwnd = unsafe {
        CreateWindowExW(
            0,
            class_name,
            title,
            style,
            x,
            y,
            width,
            height,
            parent,
            id as *mut c_void,
            hinstance,
            std::ptr::null(),
        )
    };
    if hwnd.is_null() {
        Err(PlayerError::Window(format!(
            "CreateWindowExW failed: {}",
            std::io::Error::last_os_error()
        )))
    } else {
        Ok(hwnd)
    }
}

fn create_button(
    parent: HWND,
    hinstance: HINSTANCE,
    text: &str,
    id: usize,
) -> Result<HWND, PlayerError> {
    let title: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    let hwnd = unsafe {
        CreateWindowExW(
            0,
            w!("BUTTON"),
            title.as_ptr(),
            WS_CHILD | WS_VISIBLE | BS_PUSHBUTTON as u32 | BS_OWNERDRAW as u32 | BS_NOTIFY as u32,
            0,
            0,
            100,
            30,
            parent,
            id as *mut c_void,
            hinstance,
            std::ptr::null(),
        )
    };
    if hwnd.is_null() {
        Err(PlayerError::Window(format!(
            "CreateWindowExW(BUTTON) failed: {}",
            std::io::Error::last_os_error()
        )))
    } else {
        Ok(hwnd)
    }
}

fn set_trackbar(hwnd: &HWND, min: i32, max: i32, pos: i32) {
    if (*hwnd).is_null() {
        return;
    }
    let range = ((max as u32) << 16) | (min as u16 as u32);
    unsafe {
        SendMessageW(*hwnd, TBM_SETRANGE, 1, range as LPARAM);
        SendMessageW(*hwnd, TBM_SETPOS, 1, pos as LPARAM);
    }
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

#[cfg(feature = "nsh-controls")]
static NSH_SESSION_GENERATION: AtomicU64 = AtomicU64::new(1);

fn with_app<R>(action: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|slot| {
        let mut borrow = slot.try_borrow_mut().ok()?;
        let app = borrow.as_mut()?;
        Some(action(app))
    })
}

unsafe extern "system" fn wndproc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| unsafe {
        wndproc_inner(hwnd, message, wparam, lparam)
    }))
    .unwrap_or(0)
}

unsafe fn wndproc_inner(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match message {
        WM_SIZE => {
            with_app(|app| app.layout());
            0
        }
        WM_DPICHANGED => {
            let suggested = lparam as *const RECT;
            if !suggested.is_null() {
                let rect = unsafe { *suggested };
                unsafe {
                    SetWindowPos(
                        hwnd,
                        HWND_TOP,
                        rect.left,
                        rect.top,
                        rect.right - rect.left,
                        rect.bottom - rect.top,
                        SWP_NOZORDER | SWP_NOACTIVATE,
                    )
                };
            }
            with_app(|app| app.layout());
            0
        }
        WM_TIMER => {
            if wparam == TIMER_RAISE_ID {
                unsafe { KillTimer(hwnd, TIMER_RAISE_ID) };
                with_app(|app| app.raise_control_panel());
            } else {
                with_app(|app| app.tick());
            }
            0
        }
        WM_APP_EVENT => {
            with_app(|app| app.on_media_event(wparam as u32, lparam as i32));
            0
        }
        #[cfg(feature = "nsh-controls")]
        WM_APP_NSH_COMMAND => {
            with_app(|app| app.apply_nsh_commands());
            0
        }
        #[cfg(feature = "nsh-controls")]
        WM_APP_NSH_POINTER => {
            let pressed = wparam != 0;
            with_app(|app| {
                if pressed {
                    app.close_speed_menu();
                }
                app.reveal_controls_from_pointer();
            });
            0
        }
        #[cfg(feature = "nsh-controls")]
        WM_APP_NSH_DOUBLE_CLICK => {
            with_app(|app| app.toggle_pause());
            0
        }
        WM_COMMAND => {
            let id = wparam & 0xffff;
            let notification = ((wparam >> 16) & 0xffff) as u16;
            if notification == BN_HILIGHT || notification == BN_UNHILIGHT {
                let hovered = if notification == BN_HILIGHT {
                    lparam as HWND
                } else {
                    std::ptr::null_mut()
                };
                with_app(|app| app.update_hover(hovered));
                return 0;
            }
            if lparam != 0 && notification != 0 {
                return 0;
            }
            with_app(|app| app.on_command(id));
            0
        }
        WM_DRAWITEM => {
            if lparam == 0 {
                return 0;
            }
            let item = unsafe { &*(lparam as *const DRAWITEMSTRUCT) };
            let Ok(state) = BUTTON_DRAW_STATE.with(|slot| slot.try_borrow().map(|state| *state))
            else {
                return 0;
            };
            draw_owner_button(
                item,
                state.hover_button == item.hwndItem,
                state.show_play,
                state.muted,
                state.text_mode && item.CtlID as usize == ID_CLOSE,
                state.back_text,
            )
        }
        WM_CTLCOLORSTATIC => {
            let hdc = wparam as HDC;
            let child = lparam as HWND;
            let Ok(state) = BUTTON_DRAW_STATE.with(|slot| slot.try_borrow().map(|state| *state))
            else {
                return 0;
            };
            let color = if child == state.duration_label {
                MUTED_COLOR
            } else {
                ICON_COLOR
            };
            unsafe {
                SetTextColor(hdc, color);
                SetBkMode(hdc, TRANSPARENT as i32);
                if state.panel_brush.is_null() {
                    GetStockObject(BLACK_BRUSH) as LRESULT
                } else {
                    state.panel_brush as LRESULT
                }
            }
        }
        WM_HSCROLL => {
            with_app(|app| app.on_scroll(lparam as HWND, (wparam & 0xffff) as u16));
            0
        }
        WM_MOUSEMOVE => {
            let mut point = POINT { x: 0, y: 0 };
            unsafe { GetCursorPos(&mut point) };
            let hovered = unsafe { WindowFromPoint(point) };
            with_app(|app| {
                app.update_hover(hovered);
                app.reveal_controls_from_pointer();
            });
            unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
        }
        WM_SETFOCUS => {
            with_app(|app| app.reveal_controls());
            unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
        }
        WM_LBUTTONDOWN => {
            with_app(|app| app.reveal_controls_now());
            unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
        }
        // ADR-0034：双击画面切换播放/暂停；单击仍只唤出控制条。
        WM_LBUTTONDBLCLK => {
            with_app(|app| {
                app.reveal_controls_now();
                app.toggle_pause();
            });
            0
        }
        WM_WINDOWPOSCHANGED => {
            with_app(|app| {
                if !app.fullscreen_active {
                    let mut rect = RECT {
                        left: 0,
                        top: 0,
                        right: 0,
                        bottom: 0,
                    };
                    unsafe { GetWindowRect(hwnd, &mut rect) };
                    app.windowed_rect = rect;
                }
            });
            unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
        }
        WM_CLOSE => {
            with_app(|app| app.shutdown());
            unsafe { DestroyWindow(hwnd) };
            0
        }
        WM_DESTROY => {
            unsafe { PostQuitMessage(0) };
            0
        }
        _ => unsafe { DefWindowProcW(hwnd, message, wparam, lparam) },
    }
}

#[cfg(feature = "nsh-controls")]
unsafe extern "system" fn video_mouse_subclass(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    parent: usize,
) -> LRESULT {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| unsafe {
        video_mouse_subclass_inner(hwnd, message, wparam, lparam, parent)
    }))
    .unwrap_or(0)
}

#[cfg(feature = "nsh-controls")]
thread_local! {
    /// ADR-0034：mpv 视频子窗口上一次左键点击的目标窗口、时间与屏幕坐标，用于双击判定。
    static VIDEO_LAST_CLICK: RefCell<Option<LastClick>> = const { RefCell::new(None) };
}

/// 上一次左键点击（双击判定的比较基准）。
#[cfg(feature = "nsh-controls")]
#[derive(Clone, Copy)]
struct LastClick {
    target: usize,
    at: Instant,
    point: POINT,
}

#[cfg(feature = "nsh-controls")]
unsafe fn video_mouse_subclass_inner(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    parent: usize,
) -> LRESULT {
    match message {
        WM_LBUTTONDOWN => {
            unsafe { PostMessageW(parent as HWND, WM_APP_NSH_POINTER, 1, 0) };
            if unsafe { video_click_is_double(hwnd) } {
                unsafe { PostMessageW(parent as HWND, WM_APP_NSH_DOUBLE_CLICK, 0, 0) };
            }
        }
        WM_MOUSEMOVE => {
            unsafe { PostMessageW(parent as HWND, WM_APP_NSH_POINTER, 0, 0) };
        }
        _ => {}
    }
    unsafe { DefSubclassProc(hwnd, message, wparam, lparam) }
}

/// ADR-0034：视频画面双击判定。mpv 子窗口是 STATIC 类，无法通过类样式获得 `CS_DBLCLKS`，
/// 因此按系统双击时限（`GetDoubleClickTime`）与双击矩形（`SM_CXDOUBLECLK`/`SM_CYDOUBLECLK`）自行判定。
/// 系统指标本身已是物理像素，不再按 DPI 二次缩放。
/// 返回 true 表示本次点击构成一次双击；判定命中后清空记录，连续第三击需重新计时。
#[cfg(feature = "nsh-controls")]
unsafe fn video_click_is_double(hwnd: HWND) -> bool {
    let mut point = POINT { x: 0, y: 0 };
    unsafe { GetCursorPos(&mut point) };
    let tolerance_x = unsafe { GetSystemMetrics(SM_CXDOUBLECLK) } / 2;
    let tolerance_y = unsafe { GetSystemMetrics(SM_CYDOUBLECLK) } / 2;
    let timeout = Duration::from_millis(unsafe { GetDoubleClickTime() } as u64);
    VIDEO_LAST_CLICK.with(|slot| {
        let Ok(mut slot) = slot.try_borrow_mut() else {
            return false;
        };
        let now = Instant::now();
        let double = slot
            .filter(|last: &LastClick| {
                last.target == hwnd as usize
                    && now.duration_since(last.at) <= timeout
                    && (point.x - last.point.x).abs() <= tolerance_x
                    && (point.y - last.point.y).abs() <= tolerance_y
            })
            .is_some();
        // 命中双击立即清空，避免第三击被判成第二次双击（三击只切换一次播放/暂停）。
        *slot = if double {
            None
        } else {
            Some(LastClick {
                target: hwnd as usize,
                at: now,
                point,
            })
        };
        double
    })
}

#[cfg(feature = "nsh-controls")]
unsafe extern "system" fn install_video_mouse_subclass(hwnd: HWND, parent: LPARAM) -> i32 {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| unsafe {
        SetWindowSubclass(hwnd, Some(video_mouse_subclass), 0x4E56, parent as usize);
    }))
    .map(|()| 1)
    .unwrap_or(0)
}

#[cfg(feature = "nsh-controls")]
unsafe extern "system" fn nsh_view_subclass(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    parent: usize,
) -> LRESULT {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| unsafe {
        nsh_view_subclass_inner(hwnd, message, wparam, lparam, parent)
    }))
    .unwrap_or(0)
}

#[cfg(feature = "nsh-controls")]
unsafe fn nsh_view_subclass_inner(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    parent: usize,
) -> LRESULT {
    match message {
        WM_MOUSEMOVE | WM_LBUTTONDOWN => {
            unsafe { PostMessageW(parent as HWND, WM_APP_NSH_POINTER, 0, 0) };
        }
        WM_MOUSEACTIVATE => return 3,
        WM_SETFOCUS => {
            unsafe { SetFocus(parent as HWND) };
        }
        _ => {}
    }
    unsafe { DefSubclassProc(hwnd, message, wparam, lparam) }
}

unsafe extern "system" fn control_panel_wndproc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| unsafe {
        control_panel_wndproc_inner(hwnd, message, wparam, lparam)
    }))
    .unwrap_or(0)
}

unsafe fn control_panel_wndproc_inner(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_PAINT => {
            paint_control_panel(hwnd);
            0
        }
        WM_ERASEBKGND => 1,
        WM_COMMAND | WM_HSCROLL | WM_DRAWITEM | WM_CTLCOLORSTATIC => {
            let parent = unsafe { GetParent(hwnd) };
            if parent.is_null() {
                unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
            } else {
                unsafe { SendMessageW(parent, message, wparam, lparam) }
            }
        }
        _ => unsafe { DefWindowProcW(hwnd, message, wparam, lparam) },
    }
}

fn paint_control_panel(hwnd: HWND) {
    let mut paint = unsafe { std::mem::zeroed() };
    let hdc = unsafe { BeginPaint(hwnd, &mut paint) };
    let mut rect = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    unsafe { GetClientRect(hwnd, &mut rect) };
    let brush = unsafe { CreateSolidBrush(ui_colors().panel_bg) };
    unsafe { FillRect(hdc, &rect, brush) };
    let pen = unsafe { CreatePen(PS_SOLID, 1, PANEL_BORDER) };
    let old_pen = unsafe { SelectObject(hdc, pen) };
    let old_brush = unsafe { SelectObject(hdc, GetStockObject(NULL_BRUSH)) };
    let radius = px(14.0, dpi_scale(hwnd)).max(2);
    unsafe {
        RoundRect(
            hdc,
            0,
            0,
            rect.right - 1,
            rect.bottom - 1,
            radius * 2,
            radius * 2,
        )
    };
    unsafe {
        SelectObject(hdc, old_brush);
        SelectObject(hdc, old_pen);
        DeleteObject(pen as HGDIOBJ);
        DeleteObject(brush as HGDIOBJ);
        EndPaint(hwnd, &paint);
    }
}

fn draw_owner_button(
    item: &DRAWITEMSTRUCT,
    hovered: bool,
    show_play: bool,
    muted: bool,
    text_mode: bool,
    back_text: &str,
) -> LRESULT {
    let hdc = item.hDC;
    let rect = item.rcItem;
    let disabled = item.itemState & ODS_DISABLED != 0;
    let selected = item.itemState & ODS_SELECTED != 0;
    let focused = item.itemState & ODS_FOCUS != 0;
    let color = if disabled { DISABLED_COLOR } else { ICON_COLOR };
    let background = unsafe { CreateSolidBrush(ui_colors().panel_bg) };
    unsafe { FillRect(hdc, &rect, background) };
    unsafe { DeleteObject(background as HGDIOBJ) };
    let highlighted = item.itemState & ODS_HOTLIGHT != 0;
    if !disabled && (hovered || selected || highlighted) {
        let fill = if selected { PRESSED_BG } else { HOVER_BG };
        let brush = unsafe { CreateSolidBrush(fill) };
        let pen = unsafe { CreatePen(PS_SOLID, 1, fill) };
        let old_pen = unsafe { SelectObject(hdc, pen) };
        let old_brush = unsafe { SelectObject(hdc, brush) };
        let radius = px(8.0, dpi_scale(item.hwndItem)).max(2);
        unsafe {
            RoundRect(
                hdc,
                rect.left + 1,
                rect.top + 1,
                rect.right - 1,
                rect.bottom - 1,
                radius * 2,
                radius * 2,
            )
        };
        unsafe {
            SelectObject(hdc, old_brush);
            SelectObject(hdc, old_pen);
            DeleteObject(pen as HGDIOBJ);
            DeleteObject(brush as HGDIOBJ);
        }
    }
    if focused && !disabled {
        let pen = unsafe { CreatePen(PS_SOLID, 1, MUTED_COLOR) };
        let old_pen = unsafe { SelectObject(hdc, pen) };
        let old_brush = unsafe { SelectObject(hdc, GetStockObject(NULL_BRUSH)) };
        unsafe {
            RoundRect(
                hdc,
                rect.left + 2,
                rect.top + 2,
                rect.right - 2,
                rect.bottom - 2,
                14,
                14,
            )
        };
        unsafe {
            SelectObject(hdc, old_brush);
            SelectObject(hdc, old_pen);
            DeleteObject(pen as HGDIOBJ);
        }
    }
    if text_mode {
        draw_text_center(hdc, &rect, back_text, color);
        return 1;
    }
    let scale = dpi_scale(item.hwndItem);
    let size = px(20.0, scale).max(14);
    let icon_rect = RECT {
        left: (rect.left + rect.right - size) / 2,
        top: (rect.top + rect.bottom - size) / 2,
        right: (rect.left + rect.right + size) / 2,
        bottom: (rect.top + rect.bottom + size) / 2,
    };
    match item.CtlID as usize {
        ID_PLAY => draw_play_icon(hdc, &icon_rect, color, show_play),
        ID_MUTE => draw_volume_icon(hdc, &icon_rect, color, muted),
        ID_SUBTITLE => draw_text_center(hdc, &rect, "CC", color),
        ID_FULLSCREEN => draw_fullscreen_icon(hdc, &icon_rect, color),
        ID_CLOSE => draw_close_icon(hdc, &icon_rect, color),
        _ => {}
    }
    1
}

fn draw_text_center(hdc: HDC, rect: &RECT, text: &str, color: u32) {
    let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    let mut draw_rect = *rect;
    unsafe {
        SetTextColor(hdc, color);
        SetBkMode(hdc, TRANSPARENT as i32);
        DrawTextW(
            hdc,
            wide.as_ptr(),
            -1,
            &mut draw_rect,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        )
    };
}

fn draw_line(hdc: HDC, x1: i32, y1: i32, x2: i32, y2: i32, color: u32, width: i32) {
    let pen = unsafe { CreatePen(PS_SOLID, width.max(1), color) };
    let old_pen = unsafe { SelectObject(hdc, pen) };
    unsafe {
        MoveToEx(hdc, x1, y1, std::ptr::null_mut());
        LineTo(hdc, x2, y2);
        SelectObject(hdc, old_pen);
        DeleteObject(pen as HGDIOBJ);
    }
}

fn fill_polygon(hdc: HDC, points: &[POINT], color: u32) {
    let pen = unsafe { CreatePen(PS_SOLID, 1, color) };
    let brush = unsafe { CreateSolidBrush(color) };
    let old_pen = unsafe { SelectObject(hdc, pen) };
    let old_brush = unsafe { SelectObject(hdc, brush) };
    unsafe { Polygon(hdc, points.as_ptr(), points.len() as i32) };
    unsafe {
        SelectObject(hdc, old_brush);
        SelectObject(hdc, old_pen);
        DeleteObject(pen as HGDIOBJ);
        DeleteObject(brush as HGDIOBJ);
    }
}

fn fill_rectangle(hdc: HDC, rect: &RECT, color: u32) {
    let pen = unsafe { CreatePen(PS_SOLID, 1, color) };
    let brush = unsafe { CreateSolidBrush(color) };
    let old_pen = unsafe { SelectObject(hdc, pen) };
    let old_brush = unsafe { SelectObject(hdc, brush) };
    unsafe { Rectangle(hdc, rect.left, rect.top, rect.right, rect.bottom) };
    unsafe {
        SelectObject(hdc, old_brush);
        SelectObject(hdc, old_pen);
        DeleteObject(pen as HGDIOBJ);
        DeleteObject(brush as HGDIOBJ);
    }
}

fn fill_ellipse(hdc: HDC, rect: &RECT, color: u32) {
    let pen = unsafe { CreatePen(PS_SOLID, 1, color) };
    let brush = unsafe { CreateSolidBrush(color) };
    let old_pen = unsafe { SelectObject(hdc, pen) };
    let old_brush = unsafe { SelectObject(hdc, brush) };
    unsafe { Ellipse(hdc, rect.left, rect.top, rect.right, rect.bottom) };
    unsafe {
        SelectObject(hdc, old_brush);
        SelectObject(hdc, old_pen);
        DeleteObject(pen as HGDIOBJ);
        DeleteObject(brush as HGDIOBJ);
    }
}

fn draw_play_icon(hdc: HDC, rect: &RECT, color: u32, show_play: bool) {
    let cx = (rect.left + rect.right) / 2;
    let cy = (rect.top + rect.bottom) / 2;
    if show_play {
        fill_polygon(
            hdc,
            &[
                POINT {
                    x: cx - 4,
                    y: cy - 7,
                },
                POINT { x: cx + 7, y: cy },
                POINT {
                    x: cx - 4,
                    y: cy + 7,
                },
            ],
            color,
        );
    } else {
        fill_rectangle(
            hdc,
            &RECT {
                left: cx - 6,
                top: cy - 7,
                right: cx - 2,
                bottom: cy + 7,
            },
            color,
        );
        fill_rectangle(
            hdc,
            &RECT {
                left: cx + 2,
                top: cy - 7,
                right: cx + 6,
                bottom: cy + 7,
            },
            color,
        );
    }
}

fn draw_volume_icon(hdc: HDC, rect: &RECT, color: u32, muted: bool) {
    let cx = (rect.left + rect.right) / 2;
    let cy = (rect.top + rect.bottom) / 2;
    fill_polygon(
        hdc,
        &[
            POINT {
                x: cx - 8,
                y: cy - 4,
            },
            POINT {
                x: cx - 4,
                y: cy - 4,
            },
            POINT { x: cx, y: cy - 8 },
            POINT { x: cx, y: cy + 8 },
            POINT {
                x: cx - 4,
                y: cy + 4,
            },
            POINT {
                x: cx - 8,
                y: cy + 4,
            },
        ],
        color,
    );
    if muted {
        draw_line(hdc, cx + 2, cy - 7, cx + 9, cy + 7, color, 2);
    } else {
        draw_line(hdc, cx + 3, cy - 5, cx + 6, cy - 7, color, 2);
        draw_line(hdc, cx + 6, cy - 7, cx + 9, cy - 7, color, 2);
        draw_line(hdc, cx + 3, cy + 5, cx + 6, cy + 7, color, 2);
        draw_line(hdc, cx + 6, cy + 7, cx + 9, cy + 7, color, 2);
    }
}

fn draw_fullscreen_icon(hdc: HDC, rect: &RECT, color: u32) {
    let left = rect.left + 2;
    let right = rect.right - 2;
    let top = rect.top + 2;
    let bottom = rect.bottom - 2;
    let arm = 6;
    for (x1, y1, x2, y2) in [
        (left, top + arm, left, top),
        (left, top, left + arm, top),
        (right - arm, top, right, top),
        (right, top, right, top + arm),
        (right, bottom - arm, right, bottom),
        (right, bottom, right - arm, bottom),
        (left + arm, bottom, left, bottom),
        (left, bottom, left, bottom - arm),
    ] {
        draw_line(hdc, x1, y1, x2, y2, color, 2);
    }
}

fn draw_close_icon(hdc: HDC, rect: &RECT, color: u32) {
    let left = rect.left + 4;
    let right = rect.right - 4;
    let top = rect.top + 4;
    let bottom = rect.bottom - 4;
    draw_line(hdc, left, top, right, bottom, color, 2);
    draw_line(hdc, right, top, left, bottom, color, 2);
}

unsafe extern "system" fn slider_subclass(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _subclass_id: usize,
    _ref_data: usize,
) -> LRESULT {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| unsafe {
        slider_subclass_inner(hwnd, message, wparam, lparam)
    }))
    .unwrap_or(0)
}

unsafe fn slider_subclass_inner(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_PAINT => {
            paint_slider(hwnd);
            0
        }
        WM_ERASEBKGND => 1,
        _ => unsafe { DefSubclassProc(hwnd, message, wparam, lparam) },
    }
}

fn paint_slider(hwnd: HWND) {
    let mut paint = unsafe { std::mem::zeroed() };
    let hdc = unsafe { BeginPaint(hwnd, &mut paint) };
    let mut rect = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    unsafe { GetClientRect(hwnd, &mut rect) };
    let brush = unsafe { CreateSolidBrush(ui_colors().panel_bg) };
    unsafe { FillRect(hdc, &rect, brush) };
    unsafe { DeleteObject(brush as HGDIOBJ) };
    let control_id = unsafe { GetDlgCtrlID(hwnd) } as usize;
    draw_trackbar(hdc, hwnd, control_id == ID_SEEK);
    unsafe { EndPaint(hwnd, &paint) };
}

fn draw_trackbar(hdc: HDC, hwnd: HWND, seek: bool) {
    let mut rect = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    unsafe { GetClientRect(hwnd, &mut rect) };
    let scale = dpi_scale(hwnd);
    let pos = unsafe { SendMessageW(hwnd, TBM_GETPOS, 0, 0) } as f64;
    let min = unsafe { SendMessageW(hwnd, TBM_GETRANGEMIN, 0, 0) } as f64;
    let max = unsafe { SendMessageW(hwnd, TBM_GETRANGEMAX, 0, 0) } as f64;
    let ratio = if max > min {
        ((pos - min) / (max - min)).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let left = rect.left + px(6.0, scale);
    let right = rect.right - px(6.0, scale);
    let cy = (rect.top + rect.bottom) / 2;
    let width = px(3.0, scale).max(2);
    draw_line(hdc, left, cy, right, cy, ui_colors().track_bg, width);
    let end = left + ((right - left) as f64 * ratio).round() as i32;
    draw_line(hdc, left, cy, end, cy, ICON_COLOR, width);
    if seek {
        let radius = px(4.0, scale).max(3);
        fill_ellipse(
            hdc,
            &RECT {
                left: end - radius,
                top: cy - radius,
                right: end + radius,
                bottom: cy + radius,
            },
            ICON_COLOR,
        );
    }
}

fn control_text(hwnd: HWND) -> String {
    if hwnd.is_null() {
        return String::new();
    }
    let length = unsafe { GetWindowTextLengthW(hwnd) };
    if length <= 0 {
        return String::new();
    }
    let mut buffer = vec![0_u16; length as usize + 1];
    let copied = unsafe { GetWindowTextW(hwnd, buffer.as_mut_ptr(), buffer.len() as i32) };
    String::from_utf16_lossy(&buffer[..copied.max(0) as usize])
}

fn load_window_icon(hinstance: HINSTANCE) -> HICON {
    let embedded = load_embedded_icon(32);
    if !embedded.is_null() {
        return embedded;
    }
    let icon = unsafe { LoadIconW(hinstance, 32512 as PCWSTR) };
    if icon.is_null() {
        unsafe { LoadIconW(std::ptr::null_mut(), 32512 as PCWSTR) }
    } else {
        icon
    }
}

fn load_embedded_icon(size: u32) -> HICON {
    const ICON: &[u8] = include_bytes!("../assets/icon.ico");
    if ICON.len() < 6 {
        return std::ptr::null_mut();
    }
    let count = u16::from_le_bytes([ICON[4], ICON[5]]) as usize;
    let mut fallback = None;
    for index in 0..count {
        let entry = 6 + index * 16;
        if entry + 16 > ICON.len() {
            break;
        }
        let width = ICON[entry] as u32;
        let height = ICON[entry + 1] as u32;
        let bytes = u32::from_le_bytes([
            ICON[entry + 8],
            ICON[entry + 9],
            ICON[entry + 10],
            ICON[entry + 11],
        ]) as usize;
        let offset = u32::from_le_bytes([
            ICON[entry + 12],
            ICON[entry + 13],
            ICON[entry + 14],
            ICON[entry + 15],
        ]) as usize;
        if bytes == 0 || offset + bytes > ICON.len() {
            continue;
        }
        let candidate = (width, height, offset, bytes);
        if width == size && height == size {
            return icon_from_resource(&ICON[offset..offset + bytes], size);
        }
        if fallback.is_none() {
            fallback = Some(candidate);
        }
    }
    fallback
        .map(|(width, _, offset, bytes)| {
            icon_from_resource(&ICON[offset..offset + bytes], width.max(1))
        })
        .unwrap_or(std::ptr::null_mut())
}

fn icon_from_resource(bytes: &[u8], size: u32) -> HICON {
    unsafe {
        CreateIconFromResourceEx(
            bytes.as_ptr(),
            bytes.len() as u32,
            1,
            0x0003_0000,
            size as i32,
            size as i32,
            0,
        )
    }
}

fn create_main_window(title: &str, preview: bool) -> Result<HWND, PlayerError> {
    let hinstance = unsafe { GetModuleHandleW(std::ptr::null()) } as HINSTANCE;
    let panel_class_name = w!("PrivateVaultVideoControls");
    let panel_class = WNDCLASSW {
        // ADR-0034：面板自身没有双击语义，保持基线样式（避免无处理器的 CS_DBLCLKS）。
        style: CS_HREDRAW | CS_VREDRAW,
        lpfnWndProc: Some(control_panel_wndproc),
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: hinstance,
        hIcon: load_window_icon(hinstance),
        hCursor: unsafe { LoadCursorW(std::ptr::null_mut(), IDC_ARROW) },
        hbrBackground: std::ptr::null_mut(),
        lpszMenuName: std::ptr::null(),
        lpszClassName: panel_class_name,
    };
    unsafe { RegisterClassW(&panel_class) };
    #[cfg(feature = "preview")]
    let class_name = if preview {
        w!("PrivateVaultVideoPreview")
    } else {
        w!("PrivateVaultVideoPlayer")
    };
    #[cfg(not(feature = "preview"))]
    let class_name = {
        let _ = preview;
        w!("PrivateVaultVideoPlayer")
    };
    let window_class = WNDCLASSW {
        // ADR-0034：主窗需要 CS_DBLCLKS 才能收到 WM_LBUTTONDBLCLK（双击画面切换播放/暂停）。
        style: CS_HREDRAW | CS_VREDRAW | CS_DBLCLKS,
        lpfnWndProc: Some(wndproc),
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: hinstance,
        hIcon: load_window_icon(hinstance),
        hCursor: unsafe { LoadCursorW(std::ptr::null_mut(), IDC_ARROW) },
        hbrBackground: unsafe { GetStockObject(BLACK_BRUSH) } as HBRUSH,
        lpszMenuName: std::ptr::null(),
        lpszClassName: class_name,
    };
    unsafe { RegisterClassW(&window_class) };
    let title: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
    let hwnd = unsafe {
        CreateWindowExW(
            0,
            class_name,
            title.as_ptr(),
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            100,
            100,
            1100,
            760,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            hinstance,
            std::ptr::null(),
        )
    };
    if hwnd.is_null() {
        Err(PlayerError::Window(format!(
            "CreateWindowExW failed: {}",
            std::io::Error::last_os_error()
        )))
    } else {
        Ok(hwnd)
    }
}

fn message_loop(hwnd: HWND) {
    let accelerators = with_app(|app| app.accelerators).unwrap_or(std::ptr::null_mut());
    let mut message: MSG = unsafe { std::mem::zeroed() };
    loop {
        let result = unsafe { GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) };
        if result == 0 || result == -1 {
            break;
        }
        if !accelerators.is_null()
            && unsafe { TranslateAcceleratorW(hwnd, accelerators, &message) } != 0
        {
            continue;
        }
        unsafe {
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offscreen_window_rect_is_clamped_to_a_visible_monitor() {
        let rect = clamp_rect(RECT {
            left: -100_000,
            top: -100_000,
            right: -90_000,
            bottom: -90_000,
        });
        let screen_width = unsafe { GetSystemMetrics(SM_CXSCREEN) };
        let screen_height = unsafe { GetSystemMetrics(SM_CYSCREEN) };
        assert!(rect.left >= 0);
        assert!(rect.top >= 0);
        assert!(rect.right <= screen_width);
        assert!(rect.bottom <= screen_height);
        assert!(rect.right > rect.left);
        assert!(rect.bottom > rect.top);
    }

    #[test]
    fn time_format_handles_hours_and_invalid_values() {
        assert_eq!(format_time(0.0), "00:00");
        assert_eq!(format_time(65.0), "01:05");
        assert_eq!(format_time(3661.0), "01:01:01");
        assert_eq!(format_time(f64::NAN), "00:00");
    }

    #[test]
    fn speed_steps_follow_the_preset_sequence_and_clamp_at_the_ends() {
        assert_eq!(step_speed(1.0, 1), 1.25);
        assert_eq!(step_speed(1.0, -1), 0.75);
        assert_eq!(step_speed(2.0, 1), 2.0);
        assert_eq!(step_speed(0.5, -1), 0.5);
        assert_eq!(step_speed(1.5, 1), 2.0);
    }

    #[test]
    fn speed_snapping_and_formatting_match_the_menu_presets() {
        assert_eq!(snap_speed(1.1), 1.0);
        assert_eq!(snap_speed(1.4), 1.5);
        assert_eq!(snap_speed(0.1), 0.5);
        assert_eq!(snap_speed(9.0), 2.0);
        assert_eq!(format_speed(1.0), "1.0×");
        assert_eq!(format_speed(0.75), "0.75×");
        assert_eq!(format_speed(1.5), "1.5×");
        assert_eq!(format_speed(2.0), "2.0×");
    }

    fn accelerator_table_is_created(entries: &[ACCEL]) -> bool {
        let table = unsafe { CreateAcceleratorTableW(entries.as_ptr(), entries.len() as i32) };
        if table.is_null() {
            return false;
        }
        unsafe { DestroyAcceleratorTable(table) };
        true
    }

    #[test]
    fn base_accelerator_table_is_accepted_by_windows() {
        let heap = BASE_ACCELS.to_vec();
        assert!(
            accelerator_table_is_created(&heap),
            "heap table rejected: {}",
            std::io::Error::last_os_error()
        );
        assert!(
            accelerator_table_is_created(&BASE_ACCELS),
            "const table rejected: {}",
            std::io::Error::last_os_error()
        );
    }

    #[test]
    fn speed_command_formats_three_decimals() {
        assert_eq!(speed_command(1.0), "set speed 1.000");
        assert_eq!(speed_command(1.5), "set speed 1.500");
        assert_eq!(speed_command(0.75), "set speed 0.750");
    }
}
