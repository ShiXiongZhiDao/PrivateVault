#![cfg(windows)]

#[cfg(feature = "production")]
mod engine;
#[cfg(feature = "production")]
mod mpv;
#[cfg(feature = "nsh-controls")]
mod nsh_ui;
mod panel;
mod player;
#[cfg(feature = "preview")]
mod preview;
mod runtime;
mod speed;

pub use player::{
    DEFAULT_UI_COLORS, PlayerConfig, PlayerError, PlayerLanguage, PlayerSource, PlayerThread,
    parse_color_string,
};

#[cfg(feature = "production")]
pub use mpv::next_token;

#[cfg(feature = "production")]
pub struct CapturedFrame {
    pub width: u32,
    pub height: u32,
    pub rgb0: Vec<u8>,
}

#[cfg(feature = "production")]
pub fn capture_frame(
    engine_dll: &std::path::Path,
    reader: std::sync::Arc<vault_manager_media::VaultReader>,
    token: &str,
    max_width: u32,
) -> Result<CapturedFrame, String> {
    let lock = engine::engine_lock();
    engine::verify_engine(engine_dll, &lock)?;
    mpv::capture_frame(engine_dll, &lock, reader, token, max_width).map(|frame| CapturedFrame {
        width: frame.width,
        height: frame.height,
        rgb0: frame.rgb0,
    })
}

#[cfg(feature = "production")]
pub fn engine_version() -> String {
    let lock = engine::engine_lock();
    format!(
        "{} · libmpv {} · FFmpeg {}",
        lock.version, lock.libmpv_version, lock.ffmpeg_version
    )
}

pub fn diagnostic_log(message: impl AsRef<str>) {
    player::log(message);
}
