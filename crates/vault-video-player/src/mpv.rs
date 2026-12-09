use std::ffi::{CStr, CString, c_char, c_void};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use libloading::{Library, os::windows::Library as WindowsLibrary};
use vault_manager_media::VaultReader;
use windows_sys::Win32::Foundation::HWND;
use zeroize::Zeroizing;

use crate::engine::EngineLock;
use crate::runtime::{MpvEventView, VideoRuntime};

const MAX_STREAM_READ: u64 = 8 * 1024 * 1024;
const MPV_OPTIONS: &[(&str, &str)] = &[
    ("config", "no"),
    ("load-scripts", "no"),
    ("osc", "no"),
    ("osd-bar", "no"),
    ("input-default-bindings", "no"),
    ("terminal", "no"),
    ("sub-auto", "no"),
    ("sub-visibility", "no"),
    ("audio-file-auto", "no"),
    ("cover-art-auto", "no"),
    ("cache", "yes"),
    ("demuxer-max-bytes", "64MiB"),
    ("demuxer-max-back-bytes", "32MiB"),
    ("keep-open", "yes"),
    ("idle", "yes"),
    ("hwdec", "auto"),
    ("ytdl", "no"),
    ("demuxer-lavf-o", "protocol_whitelist=file"),
    ("msg-level", "all=warn"),
];

const CAPTURE_OPTIONS: &[(&str, &str)] = &[
    ("config", "no"),
    ("load-scripts", "no"),
    ("input-default-bindings", "no"),
    ("terminal", "no"),
    ("audio", "no"),
    ("sub-visibility", "no"),
    ("audio-file-auto", "no"),
    ("cover-art-auto", "no"),
    ("cache", "yes"),
    ("demuxer-max-bytes", "32MiB"),
    ("demuxer-max-back-bytes", "16MiB"),
    ("idle", "yes"),
    ("pause", "yes"),
    ("keep-open", "no"),
    ("hwdec", "no"),
    ("vo", "libmpv"),
    ("ytdl", "no"),
    ("demuxer-lavf-o", "protocol_whitelist=file"),
    ("msg-level", "all=error"),
];

type MpvStreamCbReadFn = unsafe extern "C" fn(*mut c_void, *mut c_char, u64) -> i64;
type MpvStreamCbSeekFn = unsafe extern "C" fn(*mut c_void, i64) -> i64;
type MpvStreamCbSizeFn = unsafe extern "C" fn(*mut c_void) -> i64;
type MpvStreamCbCloseFn = unsafe extern "C" fn(*mut c_void);
type MpvStreamCbCancelFn = unsafe extern "C" fn(*mut c_void);
type MpvStreamCbOpenRoFn =
    unsafe extern "C" fn(*mut c_void, *mut c_char, *mut MpvStreamCbInfo) -> i32;

#[repr(C)]
struct MpvStreamCbInfo {
    cookie: *mut c_void,
    read_fn: MpvStreamCbReadFn,
    seek_fn: Option<MpvStreamCbSeekFn>,
    size_fn: Option<MpvStreamCbSizeFn>,
    close_fn: MpvStreamCbCloseFn,
    cancel_fn: Option<MpvStreamCbCancelFn>,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct MpvEvent {
    event_id: u32,
    error: i32,
    reply_userdata: u64,
    data: *mut c_void,
}

const MPV_RENDER_UPDATE_FRAME: u64 = 1;
const MPV_RENDER_PARAM_API_TYPE: i32 = 1;
const MPV_RENDER_PARAM_SW_SIZE: i32 = 17;
const MPV_RENDER_PARAM_SW_FORMAT: i32 = 18;
const MPV_RENDER_PARAM_SW_STRIDE: i32 = 19;
const MPV_RENDER_PARAM_SW_POINTER: i32 = 20;

#[repr(C)]
struct MpvRenderParam {
    param_type: i32,
    data: *mut c_void,
}

type RenderContextCreateFn =
    unsafe extern "C" fn(*mut *mut c_void, *mut c_void, *mut MpvRenderParam) -> i32;
type RenderContextRenderFn = unsafe extern "C" fn(*mut c_void, *mut MpvRenderParam) -> i32;
type RenderContextUpdateFn = unsafe extern "C" fn(*mut c_void) -> u64;
type RenderContextFreeFn = unsafe extern "C" fn(*mut c_void);

struct MpvHandle(*mut c_void);

#[derive(Clone, Copy)]
struct MpvApi {
    client_api_version: unsafe extern "C" fn() -> u64,
    create: unsafe extern "C" fn() -> *mut c_void,
    set_option_string: unsafe extern "C" fn(*mut c_void, *const c_char, *const c_char) -> i32,
    initialize: unsafe extern "C" fn(*mut c_void) -> i32,
    command_string: unsafe extern "C" fn(*mut c_void, *const c_char) -> i32,
    get_property_string: unsafe extern "C" fn(*mut c_void, *const c_char) -> *mut c_char,
    free: unsafe extern "C" fn(*mut c_void),
    wait_event: unsafe extern "C" fn(*mut c_void, f64) -> *mut MpvEvent,
    terminate_destroy: unsafe extern "C" fn(*mut c_void),
    error_string: unsafe extern "C" fn(i32) -> *const c_char,
    stream_cb_add_ro:
        unsafe extern "C" fn(*mut c_void, *const c_char, *mut c_void, MpvStreamCbOpenRoFn) -> i32,
    render_context_create: RenderContextCreateFn,
    render_context_render: RenderContextRenderFn,
    render_context_update: RenderContextUpdateFn,
    render_context_free: RenderContextFreeFn,
}

impl MpvApi {
    unsafe fn load(library: &Library) -> Result<Self, String> {
        macro_rules! load {
            ($name:literal, $ty:ty) => {
                *unsafe { library.get($name) }
                    .map_err(|error| format!("{}: {error}", String::from_utf8_lossy($name)))?
            };
        }

        Ok(Self {
            client_api_version: load!(b"mpv_client_api_version\0", unsafe extern "C" fn() -> u64),
            create: load!(b"mpv_create\0", unsafe extern "C" fn() -> *mut c_void),
            set_option_string: load!(
                b"mpv_set_option_string\0",
                unsafe extern "C" fn(*mut c_void, *const c_char, *const c_char) -> i32
            ),
            initialize: load!(
                b"mpv_initialize\0",
                unsafe extern "C" fn(*mut c_void) -> i32
            ),
            command_string: load!(
                b"mpv_command_string\0",
                unsafe extern "C" fn(*mut c_void, *const c_char) -> i32
            ),
            get_property_string: load!(
                b"mpv_get_property_string\0",
                unsafe extern "C" fn(*mut c_void, *const c_char) -> *mut c_char
            ),
            free: load!(b"mpv_free\0", unsafe extern "C" fn(*mut c_void)),
            wait_event: load!(
                b"mpv_wait_event\0",
                unsafe extern "C" fn(*mut c_void, f64) -> *mut MpvEvent
            ),
            terminate_destroy: load!(
                b"mpv_terminate_destroy\0",
                unsafe extern "C" fn(*mut c_void)
            ),
            error_string: load!(
                b"mpv_error_string\0",
                unsafe extern "C" fn(i32) -> *const c_char
            ),
            stream_cb_add_ro: load!(
                b"mpv_stream_cb_add_ro\0",
                unsafe extern "C" fn(
                    *mut c_void,
                    *const c_char,
                    *mut c_void,
                    MpvStreamCbOpenRoFn,
                ) -> i32
            ),
            render_context_create: load!(
                b"mpv_render_context_create\0",
                unsafe extern "C" fn(*mut *mut c_void, *mut c_void, *mut MpvRenderParam) -> i32
            ),
            render_context_render: load!(
                b"mpv_render_context_render\0",
                unsafe extern "C" fn(*mut c_void, *mut MpvRenderParam) -> i32
            ),
            render_context_update: load!(
                b"mpv_render_context_update\0",
                unsafe extern "C" fn(*mut c_void) -> u64
            ),
            render_context_free: load!(
                b"mpv_render_context_free\0",
                unsafe extern "C" fn(*mut c_void)
            ),
        })
    }
}

pub(crate) struct MpvRuntime {
    // terminate_destroy runs in Drop before the DLL unloads.
    _library: Library,
    api: MpvApi,
    handle: MpvHandle,
}

// libmpv core commands/properties are thread-safe. One dedicated thread calls
// wait_event; the UI thread serializes commands and owns the native window.
unsafe impl Send for MpvRuntime {}
unsafe impl Sync for MpvRuntime {}

impl MpvRuntime {
    fn create_runtime(dll: &Path, lock: &EngineLock) -> Result<Self, String> {
        if !dll.is_absolute() {
            return Err("video engine path must be absolute".into());
        }
        let flags = libloading::os::windows::LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR
            | libloading::os::windows::LOAD_LIBRARY_SEARCH_SYSTEM32;
        let library: Library = unsafe { WindowsLibrary::load_with_flags(dll, flags) }
            .map_err(|error| format!("failed to load verified video engine: {error}"))?
            .into();
        let api = unsafe { MpvApi::load(&library) }?;
        let version = unsafe { (api.client_api_version)() };
        let major = (version >> 16) as u16;
        let minor = (version & 0xffff) as u16;
        if major != lock.mpv_api.major || minor < lock.mpv_api.min_minor {
            return Err(format!(
                "libmpv client API {major}.{minor} is incompatible; expected {}.{}+",
                lock.mpv_api.major, lock.mpv_api.min_minor
            ));
        }
        let handle = MpvHandle(unsafe { (api.create)() });
        if handle.0.is_null() {
            return Err("mpv_create returned null".into());
        }
        Ok(Self {
            _library: library,
            api,
            handle,
        })
    }

    pub(crate) fn new(dll: &Path, video_hwnd: HWND, lock: &EngineLock) -> Result<Self, String> {
        let runtime = Self::create_runtime(dll, lock)?;
        for &(name, value) in MPV_OPTIONS {
            runtime.set_option(name, value)?;
        }
        runtime.set_option("wid", &(video_hwnd as isize).to_string())?;
        let result = unsafe { (runtime.api.initialize)(runtime.handle.0) };
        if result < 0 {
            return Err(runtime.error_string(result));
        }
        Ok(runtime)
    }

    pub(crate) fn new_capture(dll: &Path, lock: &EngineLock) -> Result<Self, String> {
        let runtime = Self::create_runtime(dll, lock)?;
        for &(name, value) in CAPTURE_OPTIONS {
            runtime.set_option(name, value)?;
        }
        let result = unsafe { (runtime.api.initialize)(runtime.handle.0) };
        if result < 0 {
            return Err(runtime.error_string(result));
        }
        Ok(runtime)
    }

    fn property_f64(&self, name: &str) -> Option<f64> {
        self.property_string(name)?.parse().ok()
    }

    fn property_u32(&self, name: &str) -> Option<u32> {
        self.property_string(name)?.parse().ok()
    }

    fn set_option(&self, name: &str, value: &str) -> Result<(), String> {
        let name = CString::new(name).map_err(|error| error.to_string())?;
        let value = CString::new(value).map_err(|error| error.to_string())?;
        let result =
            unsafe { (self.api.set_option_string)(self.handle.0, name.as_ptr(), value.as_ptr()) };
        if result < 0 {
            let option = name.to_string_lossy();
            Err(format!("{option}: {}", self.error_string(result)))
        } else {
            Ok(())
        }
    }

    pub(crate) fn command(&self, command: &str) -> Result<(), String> {
        let command = CString::new(command).map_err(|error| error.to_string())?;
        let result = unsafe { (self.api.command_string)(self.handle.0, command.as_ptr()) };
        if result < 0 {
            Err(self.error_string(result))
        } else {
            Ok(())
        }
    }

    pub(crate) fn property_string(&self, name: &str) -> Option<String> {
        let name = CString::new(name).ok()?;
        let value = unsafe { (self.api.get_property_string)(self.handle.0, name.as_ptr()) };
        if value.is_null() {
            return None;
        }
        let text = unsafe { CStr::from_ptr(value) }
            .to_string_lossy()
            .into_owned();
        unsafe { (self.api.free)(value.cast()) };
        Some(text)
    }

    fn error_string(&self, code: i32) -> String {
        let pointer = unsafe { (self.api.error_string)(code) };
        if pointer.is_null() {
            format!("libmpv error {code}")
        } else {
            unsafe { CStr::from_ptr(pointer) }
                .to_string_lossy()
                .into_owned()
        }
    }

    pub(crate) fn open(&self, path: &str) -> Result<(), String> {
        let escaped = path.replace('\\', "\\\\").replace('"', "\\\"");
        self.command(&format!("loadfile \"{escaped}\""))
    }

    pub(crate) fn register_stream(&self, user_data: *mut c_void) -> Result<(), String> {
        let protocol = CString::new(STREAM_PROTOCOL).map_err(|error| error.to_string())?;
        let result = unsafe {
            (self.api.stream_cb_add_ro)(self.handle.0, protocol.as_ptr(), user_data, stream_open)
        };
        if result < 0 {
            Err(self.error_string(result))
        } else {
            Ok(())
        }
    }

    pub(crate) fn wait_event(&self, timeout: f64) -> Option<MpvEventView> {
        let event = unsafe { (self.api.wait_event)(self.handle.0, timeout) };
        if event.is_null() {
            return None;
        }
        let event = unsafe { *event };
        Some(MpvEventView {
            event_id: event.event_id,
            error: event.error,
        })
    }

    fn destroy(&mut self) {
        if !self.handle.0.is_null() {
            unsafe { (self.api.terminate_destroy)(self.handle.0) };
            self.handle.0 = std::ptr::null_mut();
        }
    }
}

impl Drop for MpvRuntime {
    fn drop(&mut self) {
        self.destroy();
    }
}

impl VideoRuntime for MpvRuntime {
    fn command(&self, command: &str) -> Result<(), String> {
        MpvRuntime::command(self, command)
    }

    fn open(&self, path: &str) -> Result<(), String> {
        MpvRuntime::open(self, path)
    }

    fn property_string(&self, name: &str) -> Option<String> {
        MpvRuntime::property_string(self, name)
    }

    fn wait_event(&self, timeout: f64) -> Option<MpvEventView> {
        MpvRuntime::wait_event(self, timeout)
    }
}

pub(crate) struct StreamRegistry {
    original: Mutex<Option<Arc<VaultReader>>>,
    uri: Mutex<String>,
    invalidated: AtomicBool,
}

impl StreamRegistry {
    pub(crate) fn new(reader: Arc<VaultReader>, token: &str) -> Arc<Self> {
        Arc::new(Self {
            original: Mutex::new(Some(reader)),
            uri: Mutex::new(format!("{STREAM_PROTOCOL}://session/{token}")),
            invalidated: AtomicBool::new(false),
        })
    }

    pub(crate) fn uri(&self) -> String {
        self.uri
            .lock()
            .map(|value| value.clone())
            .unwrap_or_default()
    }

    pub(crate) fn invalidate(&self) {
        self.invalidated.store(true, Ordering::Release);
    }

    pub(crate) fn refresh_stream(&self) -> Result<(), String> {
        let reader = self
            .original
            .lock()
            .map_err(|_| "reader registry poisoned")?
            .clone()
            .ok_or("encrypted reader not available")?;
        let token = next_token();
        *self.uri.lock().map_err(|_| "uri registry poisoned")? =
            format!("{STREAM_PROTOCOL}://session/{token:x}");
        drop(reader);
        self.invalidated.store(false, Ordering::Release);
        Ok(())
    }
}

struct StreamState {
    registry: Arc<StreamRegistry>,
    reader: Arc<VaultReader>,
    len: u64,
    pos: Mutex<u64>,
    invalidated: AtomicBool,
}

const STREAM_PROTOCOL: &str = "vault-video";

unsafe extern "C" fn stream_open(
    user_data: *mut c_void,
    uri: *mut c_char,
    info: *mut MpvStreamCbInfo,
) -> i32 {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| unsafe {
        stream_open_inner(user_data, uri, info)
    }))
    .unwrap_or(-1)
}

unsafe fn stream_open_inner(
    user_data: *mut c_void,
    uri: *mut c_char,
    info: *mut MpvStreamCbInfo,
) -> i32 {
    if user_data.is_null() || uri.is_null() || info.is_null() {
        return -1;
    }
    let registry = unsafe { &*user_data.cast::<Arc<StreamRegistry>>() };
    let requested = unsafe { CStr::from_ptr(uri) }.to_string_lossy();
    let expected = registry.uri();
    if expected != requested || registry.invalidated.load(Ordering::Acquire) {
        return -1;
    }
    let reader = registry
        .original
        .lock()
        .ok()
        .and_then(|value| value.clone())
        .ok_or(-1);
    let Ok(reader) = reader else { return -1 };
    let state = Box::new(StreamState {
        registry: Arc::clone(registry),
        len: reader.plaintext_size(),
        reader,
        pos: Mutex::new(0),
        invalidated: AtomicBool::new(false),
    });
    unsafe {
        (*info).cookie = Box::into_raw(state).cast();
        (*info).read_fn = stream_read;
        (*info).seek_fn = Some(stream_seek);
        (*info).size_fn = Some(stream_size);
        (*info).close_fn = stream_close;
        (*info).cancel_fn = Some(stream_cancel);
    }
    0
}

unsafe extern "C" fn stream_read(cookie: *mut c_void, buffer: *mut c_char, count: u64) -> i64 {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| unsafe {
        stream_read_inner(cookie, buffer, count)
    }))
    .unwrap_or(-1)
}

unsafe fn stream_read_inner(cookie: *mut c_void, buffer: *mut c_char, count: u64) -> i64 {
    if cookie.is_null() || (buffer.is_null() && count != 0) {
        return -1;
    }
    if count == 0 {
        return 0;
    }
    let state = unsafe { &*cookie.cast::<StreamState>() };
    if state.invalidated.load(Ordering::Acquire)
        || state.registry.invalidated.load(Ordering::Acquire)
    {
        return -1;
    }
    let Ok(mut pos) = state.pos.lock() else {
        return -1;
    };
    if *pos >= state.len {
        return 0;
    }
    let count = count.min(state.len - *pos).min(MAX_STREAM_READ);
    let Ok(count) = usize::try_from(count) else {
        return -1;
    };
    let mut bytes = Zeroizing::new(vec![0_u8; count]);
    let read = match state.reader.read_at(*pos, &mut bytes) {
        Ok(read) => read,
        Err(_) => return -1,
    };
    if read == 0 {
        return 0;
    }
    unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), buffer.cast::<u8>(), read) };
    *pos += read as u64;
    read as i64
}

unsafe extern "C" fn stream_seek(cookie: *mut c_void, offset: i64) -> i64 {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| unsafe {
        stream_seek_inner(cookie, offset)
    }))
    .unwrap_or(-1)
}

unsafe fn stream_seek_inner(cookie: *mut c_void, offset: i64) -> i64 {
    if cookie.is_null() || offset < 0 {
        return -1;
    }
    let state = unsafe { &*cookie.cast::<StreamState>() };
    if state.invalidated.load(Ordering::Acquire)
        || state.registry.invalidated.load(Ordering::Acquire)
    {
        return -1;
    }
    let offset = offset as u64;
    if offset > state.len {
        return -1;
    }
    if let Ok(mut pos) = state.pos.lock() {
        *pos = offset;
        return offset as i64;
    }
    -1
}

unsafe extern "C" fn stream_size(cookie: *mut c_void) -> i64 {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| unsafe {
        stream_size_inner(cookie)
    }))
    .unwrap_or(-1)
}

unsafe fn stream_size_inner(cookie: *mut c_void) -> i64 {
    if cookie.is_null() {
        return -1;
    }
    let state = unsafe { &*cookie.cast::<StreamState>() };
    if state.invalidated.load(Ordering::Acquire)
        || state.registry.invalidated.load(Ordering::Acquire)
    {
        return -1;
    }
    i64::try_from(state.len).unwrap_or(-1)
}

unsafe extern "C" fn stream_close(cookie: *mut c_void) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| unsafe {
        if !cookie.is_null() {
            drop(Box::from_raw(cookie.cast::<StreamState>()));
        }
    }));
}

unsafe extern "C" fn stream_cancel(cookie: *mut c_void) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| unsafe {
        if !cookie.is_null() {
            (*cookie.cast::<StreamState>())
                .invalidated
                .store(true, Ordering::Release);
        }
    }));
}

pub fn next_token() -> u128 {
    static COUNTER: AtomicU64 = AtomicU64::new(1);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|value| value.as_nanos())
        .unwrap_or(0);
    let counter = COUNTER.fetch_add(1, Ordering::Relaxed) as u128;
    (nanos << 16) ^ counter
}

pub(crate) struct CapturedFrame {
    pub width: u32,
    pub height: u32,
    pub rgb0: Vec<u8>,
}

struct RenderContext {
    api: MpvApi,
    context: *mut c_void,
}

impl RenderContext {
    fn create_sw(runtime: &MpvRuntime) -> Result<Self, String> {
        let mut api_type = *b"sw\0";
        let mut params = [
            MpvRenderParam {
                param_type: MPV_RENDER_PARAM_API_TYPE,
                data: api_type.as_mut_ptr().cast(),
            },
            MpvRenderParam {
                param_type: 0,
                data: std::ptr::null_mut(),
            },
        ];
        let mut context: *mut c_void = std::ptr::null_mut();
        let result = unsafe {
            (runtime.api.render_context_create)(&mut context, runtime.handle.0, params.as_mut_ptr())
        };
        if result < 0 || context.is_null() {
            return Err(format!("render context: {}", runtime.error_string(result)));
        }
        Ok(Self {
            api: runtime.api,
            context,
        })
    }

    fn update(&self) -> u64 {
        unsafe { (self.api.render_context_update)(self.context) }
    }

    fn render_rgb0(&self, width: u32, height: u32, buffer: &mut [u8]) -> Result<(), String> {
        let mut size = [width as i32, height as i32];
        let mut stride = width as usize * 4;
        let format = b"rgb0\0";
        let mut params = [
            MpvRenderParam {
                param_type: MPV_RENDER_PARAM_SW_SIZE,
                data: size.as_mut_ptr().cast(),
            },
            MpvRenderParam {
                param_type: MPV_RENDER_PARAM_SW_FORMAT,
                data: format.as_ptr().cast_mut().cast(),
            },
            MpvRenderParam {
                param_type: MPV_RENDER_PARAM_SW_STRIDE,
                data: std::ptr::from_mut(&mut stride).cast(),
            },
            MpvRenderParam {
                param_type: MPV_RENDER_PARAM_SW_POINTER,
                data: buffer.as_mut_ptr().cast(),
            },
            MpvRenderParam {
                param_type: 0,
                data: std::ptr::null_mut(),
            },
        ];
        let result = unsafe { (self.api.render_context_render)(self.context, params.as_mut_ptr()) };
        if result < 0 {
            return Err(format!("render frame failed ({result})"));
        }
        Ok(())
    }
}

impl Drop for RenderContext {
    fn drop(&mut self) {
        if !self.context.is_null() {
            unsafe { (self.api.render_context_free)(self.context) };
            self.context = std::ptr::null_mut();
        }
    }
}

pub(crate) fn capture_frame(
    dll: &Path,
    lock: &EngineLock,
    reader: Arc<VaultReader>,
    token: &str,
    max_width: u32,
) -> Result<CapturedFrame, String> {
    struct Registration(*mut c_void);
    impl Drop for Registration {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe { drop(Box::from_raw(self.0.cast::<Arc<StreamRegistry>>())) };
            }
        }
    }

    let registry = StreamRegistry::new(reader, token);
    let registration = Box::into_raw(Box::new(Arc::clone(&registry)));
    let _guard = Registration(registration.cast());
    let runtime = MpvRuntime::new_capture(dll, lock)?;
    runtime.register_stream(registration.cast())?;
    let render = RenderContext::create_sw(&runtime)?;
    runtime.open(&registry.uri())?;

    let deadline = Instant::now() + Duration::from_secs(12);
    let (mut width, mut height) = (0_u32, 0_u32);
    while Instant::now() < deadline {
        if let (Some(w), Some(h)) = (
            runtime.property_u32("video-params/w"),
            runtime.property_u32("video-params/h"),
        ) && w > 0
            && h > 0
        {
            width = w;
            height = h;
            break;
        }
        if let Some(event) = runtime.wait_event(0.1)
            && event.event_id == crate::runtime::MPV_EVENT_END_FILE
        {
            return Err("video decode failed".into());
        }
    }
    if width == 0 || height == 0 {
        return Err("video frame unavailable".into());
    }

    let duration = runtime
        .property_f64("duration")
        .filter(|value| value.is_finite())
        .unwrap_or(0.0);
    let target = if duration > 2.0 {
        (duration * 0.1).clamp(0.5, 3.0)
    } else {
        0.0
    };
    if target > 0.0 {
        runtime.command(&format!("seek {target} absolute+exact"))?;
    }

    let max_width = max_width.clamp(64, 1920);
    let scale = (f64::from(max_width) / f64::from(width)).min(1.0);
    let out_width = ((f64::from(width) * scale).round() as u32).max(2);
    let out_height = ((f64::from(height) * scale).round() as u32).max(2);
    let mut buffer = vec![0_u8; out_width as usize * out_height as usize * 4];

    let render_deadline = Instant::now() + Duration::from_secs(8);
    while Instant::now() < render_deadline {
        if render.update() & MPV_RENDER_UPDATE_FRAME == 0 {
            runtime.wait_event(0.02);
            continue;
        }
        render.render_rgb0(out_width, out_height, &mut buffer)?;
        let position = runtime.property_f64("time-pos").unwrap_or(0.0);
        let seeking = runtime.property_string("seeking").as_deref() == Some("yes");
        if !seeking && position + 0.15 >= target {
            return Ok(CapturedFrame {
                width: out_width,
                height: out_height,
                rgb0: buffer,
            });
        }
    }
    Err("video frame capture timed out".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stream_tokens_are_unique() {
        let first = next_token();
        let second = next_token();
        assert_ne!(first, second);
    }

    #[test]
    fn defaults_enable_hardware_decode_and_read_cache() {
        let option = |name| {
            MPV_OPTIONS
                .iter()
                .find_map(|&(key, value)| (key == name).then_some(value))
        };
        assert_eq!(option("osc"), Some("no"));
        assert_eq!(option("osd-bar"), Some("no"));
        assert_eq!(option("hwdec"), Some("auto"));
        assert_eq!(option("cache"), Some("yes"));
        assert_eq!(option("demuxer-max-bytes"), Some("64MiB"));
        assert_eq!(option("ytdl"), Some("no"));
        assert_eq!(option("demuxer-lavf-o"), Some("protocol_whitelist=file"));
    }
}
