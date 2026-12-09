use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    CreateFontW, CreatePen, CreateSolidBrush, DeleteObject, Ellipse, FillRect, HGDIOBJ,
    InvalidateRect, LineTo, MoveToEx, PS_SOLID, SelectObject, SetBkMode, SetTextColor, TRANSPARENT,
    TextOutW,
};
use windows_sys::Win32::UI::Shell::DefSubclassProc;
use windows_sys::Win32::UI::WindowsAndMessaging::{GetClientRect, WM_ERASEBKGND, WM_PAINT};

use crate::runtime::{MPV_EVENT_END_FILE, MPV_EVENT_FILE_LOADED, MpvEventView, VideoRuntime};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PreviewMode {
    Normal,
    Loading,
    DecodeError,
    PrivacyError,
}

struct PreviewState {
    position: f64,
    duration: f64,
    paused: bool,
    volume: f64,
    muted: bool,
    speed: f64,
    subtitles: bool,
    ended: bool,
    mode: PreviewMode,
    loaded_event_sent: bool,
    end_event_sent: bool,
    last_tick: Instant,
}

pub(crate) struct PreviewRuntime {
    state: Mutex<PreviewState>,
}

impl PreviewRuntime {
    pub(crate) fn new(volume: f64, muted: bool) -> Self {
        Self {
            state: Mutex::new(PreviewState {
                position: 0.0,
                duration: 95.0,
                paused: false,
                volume,
                muted,
                speed: 1.0,
                subtitles: true,
                ended: false,
                mode: PreviewMode::Normal,
                loaded_event_sent: false,
                end_event_sent: false,
                last_tick: Instant::now(),
            }),
        }
    }

    pub(crate) fn set_mode(&self, mode: PreviewMode) {
        let mut state = self.state.lock().unwrap_or_else(|error| error.into_inner());
        state.mode = mode;
        state.loaded_event_sent = false;
        state.end_event_sent = false;
        state.ended = false;
        state.position = 0.0;
        state.paused = false;
        state.last_tick = Instant::now();
    }

    pub(crate) fn mode(&self) -> PreviewMode {
        self.state
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .mode
    }

    fn advance(state: &mut PreviewState) {
        let now = Instant::now();
        if !state.paused && !state.ended && state.mode == PreviewMode::Normal {
            state.position += now.duration_since(state.last_tick).as_secs_f64() * state.speed;
            if state.position >= state.duration {
                state.position = state.duration;
                state.ended = true;
                state.paused = true;
            }
        }
        state.last_tick = now;
    }
}

impl VideoRuntime for PreviewRuntime {
    fn command(&self, command: &str) -> Result<(), String> {
        let mut state = self.state.lock().unwrap_or_else(|error| error.into_inner());
        match command {
            "set pause no" => {
                state.paused = false;
                if state.ended {
                    state.position = 0.0;
                    state.ended = false;
                    state.end_event_sent = false;
                }
            }
            "set pause yes" => state.paused = true,
            "set mute yes" => state.muted = true,
            "set mute no" => state.muted = false,
            "cycle mute" => state.muted = !state.muted,
            "cycle sub-visibility" => state.subtitles = !state.subtitles,
            "stop" => {
                state.paused = true;
                state.position = 0.0;
                state.ended = false;
            }
            "quit" => state.paused = true,
            "preview-state normal" => {
                state.mode = PreviewMode::Normal;
                state.loaded_event_sent = false;
                state.end_event_sent = false;
                state.ended = false;
                state.position = 0.0;
                state.paused = false;
            }
            "preview-state loading" => {
                state.mode = PreviewMode::Loading;
                state.paused = true;
            }
            "preview-state decode-error" => state.mode = PreviewMode::DecodeError,
            "preview-state privacy-error" => state.mode = PreviewMode::PrivacyError,
            _ if command.starts_with("set volume ") => {
                if let Ok(volume) = command["set volume ".len()..].parse::<f64>() {
                    state.volume = volume.clamp(0.0, 100.0);
                }
            }
            _ if command.starts_with("set speed ") => {
                if let Ok(speed) = command["set speed ".len()..].parse::<f64>() {
                    state.speed = speed.clamp(crate::speed::SPEED_MIN, crate::speed::SPEED_MAX);
                }
            }
            _ if command.starts_with("seek ") => {
                let mut parts = command.split_whitespace();
                let amount = parts
                    .nth(1)
                    .and_then(|value| value.parse::<f64>().ok())
                    .unwrap_or(0.0);
                let relative = parts.next() == Some("relative");
                state.position = if relative {
                    (state.position + amount).clamp(0.0, state.duration)
                } else {
                    amount.clamp(0.0, state.duration)
                };
                state.ended = false;
                state.end_event_sent = false;
            }
            _ => {}
        }
        state.last_tick = Instant::now();
        Ok(())
    }

    #[cfg(feature = "production")]
    fn open(&self, _path: &str) -> Result<(), String> {
        Ok(())
    }

    fn property_string(&self, name: &str) -> Option<String> {
        let mut state = self.state.lock().unwrap_or_else(|error| error.into_inner());
        Self::advance(&mut state);
        Some(match name {
            "pause" => if state.paused { "yes" } else { "no" }.into(),
            "duration" => state.duration.to_string(),
            "time-pos" => state.position.to_string(),
            "volume" => state.volume.to_string(),
            "speed" => state.speed.to_string(),
            "mute" => if state.muted { "yes" } else { "no" }.into(),
            "sub-visibility" => if state.subtitles { "yes" } else { "no" }.into(),
            "eof-reached" => if state.ended { "yes" } else { "no" }.into(),
            "hwdec-current" => "preview".into(),
            "current-vo" => "preview".into(),
            "paused-for-cache" => "no".into(),
            "video-fps" | "display-fps" => "30".into(),
            "file-error" => "preview decode error".into(),
            _ => return None,
        })
    }

    fn wait_event(&self, timeout: f64) -> Option<MpvEventView> {
        thread::sleep(Duration::from_secs_f64(timeout.clamp(0.0, 0.05)));
        let mut state = self.state.lock().unwrap_or_else(|error| error.into_inner());
        Self::advance(&mut state);
        if state.mode == PreviewMode::Normal && !state.loaded_event_sent {
            state.loaded_event_sent = true;
            return Some(MpvEventView {
                event_id: MPV_EVENT_FILE_LOADED,
                error: 0,
            });
        }
        if state.ended && !state.end_event_sent {
            state.end_event_sent = true;
            return Some(MpvEventView {
                event_id: MPV_EVENT_END_FILE,
                error: 0,
            });
        }
        None
    }
}

thread_local! {
    static PREVIEW_RUNTIME: RefCell<Option<Arc<PreviewRuntime>>> = const { RefCell::new(None) };
}

pub(crate) fn set_preview_runtime(runtime: Arc<PreviewRuntime>) {
    PREVIEW_RUNTIME.with(|slot| *slot.borrow_mut() = Some(runtime));
}

pub(crate) fn clear_preview_runtime() {
    PREVIEW_RUNTIME.with(|slot| *slot.borrow_mut() = None);
}

pub(crate) unsafe extern "system" fn video_subclass(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _subclass_id: usize,
    _ref_data: usize,
) -> LRESULT {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| unsafe {
        video_subclass_inner(hwnd, message, wparam, lparam)
    }))
    .unwrap_or(0)
}

unsafe fn video_subclass_inner(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_PAINT => {
            paint_preview(hwnd);
            0
        }
        WM_ERASEBKGND => 1,
        _ => unsafe { DefSubclassProc(hwnd, message, wparam, lparam) },
    }
}

pub(crate) fn start_render_thread(hwnd: HWND, stop: Arc<AtomicBool>) -> JoinHandle<()> {
    let hwnd_value = hwnd as isize;
    thread::spawn(move || {
        while !stop.load(Ordering::Acquire) {
            unsafe { InvalidateRect(hwnd_value as HWND, std::ptr::null(), 1) };
            thread::sleep(Duration::from_millis(33));
        }
    })
}

fn paint_preview(hwnd: HWND) {
    let mut paint = unsafe { std::mem::zeroed() };
    let hdc = unsafe { windows_sys::Win32::Graphics::Gdi::BeginPaint(hwnd, &mut paint) };
    let mut rect = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    unsafe { GetClientRect(hwnd, &mut rect) };
    let runtime = PREVIEW_RUNTIME.with(|slot| slot.borrow().clone());
    if let Some(runtime) = runtime {
        draw_frame(hdc, &rect, &runtime);
    }
    unsafe { windows_sys::Win32::Graphics::Gdi::EndPaint(hwnd, &paint) };
}

fn draw_frame(hdc: windows_sys::Win32::Graphics::Gdi::HDC, rect: &RECT, runtime: &PreviewRuntime) {
    let width = (rect.right - rect.left).max(1);
    let height = (rect.bottom - rect.top).max(1);
    let background = unsafe { CreateSolidBrush(0x000A0705) };
    unsafe { FillRect(hdc, rect, background) };
    unsafe { DeleteObject(background as HGDIOBJ) };

    let position = runtime.property_f64("time-pos").unwrap_or(0.0);
    let mode = runtime.mode();
    let paused = runtime.property_bool("pause");
    let colors = [0x003256C7, 0x000CA56E, 0x00D9A314, 0x00C73A32];
    for (index, color) in colors.iter().enumerate() {
        let index = index as i32;
        let count = colors.len() as i32;
        let left = rect.left + width * index / count;
        let right = rect.left + width * (index + 1) / count;
        let bar = RECT {
            left,
            top: rect.top,
            right,
            bottom: rect.top + height / 4,
        };
        let brush = unsafe { CreateSolidBrush(*color) };
        unsafe { FillRect(hdc, &bar, brush) };
        unsafe { DeleteObject(brush as HGDIOBJ) };
    }

    let grid_pen = unsafe { CreatePen(PS_SOLID, 1, 0x003A2E2E) };
    let old_pen = unsafe { SelectObject(hdc, grid_pen) };
    for x in (rect.left..rect.right).step_by(80) {
        unsafe {
            MoveToEx(hdc, x, rect.top + height / 4, std::ptr::null_mut());
            LineTo(hdc, x, rect.bottom);
        }
    }
    for y in (rect.top + height / 4..rect.bottom).step_by(80) {
        unsafe {
            MoveToEx(hdc, rect.left, y, std::ptr::null_mut());
            LineTo(hdc, rect.right, y);
        }
    }
    unsafe {
        SelectObject(hdc, old_pen);
        DeleteObject(grid_pen as HGDIOBJ);
    }

    let radius = (width.min(height) / 8).max(24);
    let cx = rect.left + width / 2 + ((position * 42.0).sin() * width as f64 * 0.28) as i32;
    let cy = rect.top + height / 2 + ((position * 31.0).cos() * height as f64 * 0.16) as i32;
    let circle_pen = unsafe { CreatePen(PS_SOLID, 2, 0x00F8FAFC) };
    let circle_brush = unsafe { CreateSolidBrush(0x001E293B) };
    let old_pen = unsafe { SelectObject(hdc, circle_pen) };
    let old_brush = unsafe { SelectObject(hdc, circle_brush) };
    unsafe { Ellipse(hdc, cx - radius, cy - radius, cx + radius, cy + radius) };
    unsafe {
        SelectObject(hdc, old_brush);
        SelectObject(hdc, old_pen);
        DeleteObject(circle_pen as HGDIOBJ);
        DeleteObject(circle_brush as HGDIOBJ);
    }

    let font = unsafe {
        CreateFontW(
            -18,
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
            windows_sys::core::w!("Microsoft YaHei UI"),
        )
    };
    let old_font = unsafe { SelectObject(hdc, font) };
    draw_text_line(
        hdc,
        rect.left + 24,
        rect.top + 24,
        "PREVIEW · SYNTHETIC SOURCE",
        0x00F8FAFC,
    );
    draw_text_line(
        hdc,
        rect.left + 24,
        rect.top + 52,
        match mode {
            PreviewMode::Normal => "NORMAL",
            PreviewMode::Loading => "LOADING",
            PreviewMode::DecodeError => "DECODE ERROR",
            PreviewMode::PrivacyError => "PRIVACY ERROR",
        },
        0x00F8FAFC,
    );
    draw_text_line(
        hdc,
        rect.left + 24,
        rect.top + 80,
        if paused { "PAUSED" } else { "PLAYING" },
        0x00CBD5E1,
    );
    draw_text_line(
        hdc,
        rect.left + 24,
        rect.bottom - 190,
        "Space play/pause · F fullscreen · 1/2/3 size · F1–F4 state · L locale · [ ] speed",
        0x00CBD5E1,
    );
    unsafe {
        SelectObject(hdc, old_font);
        if !font.is_null() {
            DeleteObject(font as HGDIOBJ);
        }
    }
}

fn draw_text_line(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    x: i32,
    y: i32,
    text: &str,
    color: u32,
) {
    let wide: Vec<u16> = text.encode_utf16().collect();
    unsafe {
        SetTextColor(hdc, color);
        SetBkMode(hdc, TRANSPARENT as i32);
        TextOutW(hdc, x, y, wide.as_ptr(), wide.len() as i32);
    }
}
