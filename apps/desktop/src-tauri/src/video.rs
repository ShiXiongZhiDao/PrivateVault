use std::path::PathBuf;

use image::{ExtendedColorType, ImageEncoder, codecs::jpeg::JpegEncoder};
use tauri::{AppHandle, Manager};
use vault_core::VaultError;
use vault_manager_media::parse_asset_id;
use vault_video_player::{PlayerConfig, PlayerError, PlayerLanguage, PlayerSource};

use crate::AppState;
use crate::SafeError;
use crate::manager::ThumbnailResultDto;

pub(crate) fn tr(language: PlayerLanguage, zh: &str, en: &str) -> String {
    match language {
        PlayerLanguage::Zh => zh.into(),
        PlayerLanguage::En => en.into(),
    }
}

/// 视频判定（扩展名/ MIME）；查看器窗口（ADR-0028）拒绝视频时复用同一判定。
pub(crate) fn is_video_asset(name: &str, mime: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    mime.starts_with("video/")
        || [
            "mp4", "m4v", "mov", "mkv", "avi", "webm", "wmv", "hevc", "h265",
        ]
        .iter()
        .any(|extension| lower.ends_with(&format!(".{extension}")))
}

fn engine_path(app: &AppHandle, language: PlayerLanguage) -> Result<PathBuf, String> {
    let mut bases = Vec::new();
    if let Ok(directory) = app.path().resource_dir() {
        bases.push(directory);
    }
    #[cfg(debug_assertions)]
    bases.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")));
    for base in bases {
        for relative in [
            "resources/engine/libmpv-2.dll",
            "engine/libmpv-2.dll",
            "libmpv-2.dll",
        ] {
            let candidate = base.join(relative);
            if candidate.is_file() {
                return Ok(candidate);
            }
        }
    }
    Err(tr(
        language,
        "视频引擎不可用，请重新安装 Private Vault。",
        "The video engine is unavailable. Reinstall Private Vault.",
    ))
}

fn resume_position(progress: &str) -> Option<f64> {
    let value: serde_json::Value = serde_json::from_str(progress).ok()?;
    if value.get("type").and_then(serde_json::Value::as_str) != Some("video") {
        return None;
    }
    let seconds = value
        .get("currentTime")
        .and_then(serde_json::Value::as_f64)?;
    (seconds >= 1.0).then_some(seconds)
}

fn safe_player_error(error: PlayerError, language: PlayerLanguage) -> String {
    vault_video_player::diagnostic_log(format!("native video player error: {error}"));
    match (error, language) {
        (PlayerError::Engine(_), PlayerLanguage::Zh) => {
            "视频引擎不可用，请重新安装 Private Vault。".into()
        }
        (PlayerError::Engine(_), PlayerLanguage::En) => {
            "The video engine is unavailable. Reinstall Private Vault.".into()
        }
        (PlayerError::Privacy(message), _) => message,
        (PlayerError::Window(_), PlayerLanguage::Zh) => "无法打开视频播放器。".into(),
        (PlayerError::Window(_), PlayerLanguage::En) => {
            "The video player could not be opened.".into()
        }
        (PlayerError::Mpv(_), PlayerLanguage::Zh) => "无法启动视频解码器。".into(),
        (PlayerError::Mpv(_), PlayerLanguage::En) => {
            "The video decoder could not be started.".into()
        }
    }
}

/// ADR-0024：皮肤配色（前端 "r,g,b"），解析失败回退默认蓝黑（解析逻辑统一走 vault-video-player 的 parse_color_string）。
#[tauri::command]
pub fn open_video_player(
    app: AppHandle,
    asset_id: String,
    locale: String,
    panel_bg: Option<String>,
    accent: Option<String>,
    track_bg: Option<String>,
) -> Result<String, String> {
    vault_video_player::diagnostic_log("open_video_player command entered");
    let language = PlayerLanguage::from_locale(&locale);
    let state = app.state::<AppState>();
    if state.vault_manager.get_vault_status().locked {
        return Err(tr(language, "保险箱已锁定。", "The vault is locked."));
    }
    let asset_id = parse_asset_id(&asset_id).map_err(|_| {
        tr(
            language,
            "视频资产标识无效。",
            "The video asset identifier is invalid.",
        )
    })?;
    let asset = state
        .vault_manager
        .get_asset_detail(&asset_id)
        .map_err(|_| {
            tr(
                language,
                "无法读取视频资产。",
                "The video asset could not be read.",
            )
        })?;
    vault_video_player::diagnostic_log("video asset detail loaded");
    if !is_video_asset(&asset.name, &asset.mime) {
        return Err(tr(
            language,
            "这个资产不是视频。",
            "This asset is not a video.",
        ));
    }
    let object_id: String = asset
        .object_id
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    let reader = state
        .vault_manager
        .open_object_reader(&object_id)
        .map_err(|_| {
            tr(
                language,
                "无法打开加密视频流。",
                "The encrypted video stream could not be opened.",
            )
        })?;
    vault_video_player::diagnostic_log("encrypted reader opened");
    let settings_path = app
        .path()
        .app_config_dir()
        .map_err(|_| {
            tr(
                language,
                "无法读取应用设置目录。",
                "The application settings directory could not be read.",
            )
        })?
        .join("video-player.json");
    let token = format!("{:x}", vault_video_player::next_token());
    let engine_dll = engine_path(&app, language)?;
    vault_video_player::diagnostic_log("engine resource path resolved");
    state.vault_manager.record_activity();
    let start_position = resume_position(asset.progress.as_str());
    state
        .replace_video_player(
            PlayerConfig {
                engine_dll,
                settings_path,
                source: PlayerSource::Vault {
                    reader,
                    token: token.clone(),
                },
                language,
                title: Some(asset.name.to_string()),
                start_position,
                // ADR-0024：皮肤配色（前端 "r,g,b"），解析失败回退默认配色（DEFAULT_UI_COLORS）。
                panel_bg: vault_video_player::parse_color_string(panel_bg.as_deref())
                    .unwrap_or(vault_video_player::DEFAULT_UI_COLORS.panel_bg),
                accent: vault_video_player::parse_color_string(accent.as_deref())
                    .unwrap_or(vault_video_player::DEFAULT_UI_COLORS.accent),
                track_bg: vault_video_player::parse_color_string(track_bg.as_deref())
                    .unwrap_or(vault_video_player::DEFAULT_UI_COLORS.track_bg),
            },
            asset_id,
        )
        .map_err(|error| safe_player_error(error, language))?;
    vault_video_player::diagnostic_log("native player stored in app state");
    Ok(token)
}

#[tauri::command]
pub fn get_video_player_active(app: AppHandle) -> bool {
    app.state::<AppState>().video_player_active()
}

#[tauri::command]
pub async fn generate_video_thumbnail(
    app: AppHandle,
    asset_id: String,
) -> Result<ThumbnailResultDto, SafeError> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        if state.vault_manager.get_vault_status().locked {
            return Err(SafeError::from(VaultError::ManagerLocked));
        }
        let id = parse_asset_id(&asset_id)
            .map_err(|_| SafeError::from(VaultError::ManagerUnsupported))?;
        let asset = state
            .vault_manager
            .get_asset_detail(&id)
            .map_err(SafeError::from)?;
        if !is_video_asset(&asset.name, &asset.mime) {
            return Err(SafeError::from(VaultError::ManagerUnsupported));
        }
        let object_id: String = asset
            .object_id
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        let reader = state
            .vault_manager
            .open_object_reader(&object_id)
            .map_err(SafeError::from)?;
        let engine_dll = engine_path(&app, PlayerLanguage::Zh).map_err(|error| {
            vault_video_player::diagnostic_log(format!("video thumbnail engine: {error}"));
            SafeError::from(VaultError::ManagerUnsupported)
        })?;
        let token = format!("{:x}", vault_video_player::next_token());
        let frame = vault_video_player::capture_frame(&engine_dll, reader, &token, 640).map_err(
            |error| {
                vault_video_player::diagnostic_log(format!("video thumbnail capture: {error}"));
                SafeError::from(VaultError::ManagerUnsupported)
            },
        )?;
        let mut rgb = Vec::with_capacity(frame.width as usize * frame.height as usize * 3);
        for row in frame.rgb0.chunks(frame.width as usize * 4) {
            for pixel in row.chunks(4) {
                if let Some(channels) = pixel.get(..3) {
                    rgb.extend_from_slice(channels);
                }
            }
        }
        let mut jpeg = Vec::new();
        JpegEncoder::new_with_quality(&mut jpeg, 85)
            .write_image(&rgb, frame.width, frame.height, ExtendedColorType::Rgb8)
            .map_err(|error| {
                vault_video_player::diagnostic_log(format!("video thumbnail encode: {error}"));
                SafeError::from(VaultError::ManagerUnsupported)
            })?;
        state
            .vault_manager
            .store_thumbnail_jpeg(&id, &jpeg)
            .map(Into::into)
            .map_err(SafeError::from)
    })
    .await
    .map_err(|_| SafeError::from(VaultError::ManagerBusy))?
}

#[tauri::command]
pub fn get_video_engine_version() -> String {
    vault_video_player::engine_version()
}

#[cfg(test)]
mod tests {
    use super::resume_position;

    #[test]
    fn resumes_only_video_progress_after_one_second() {
        assert_eq!(
            resume_position(r#"{"v":1,"type":"video","currentTime":42.5}"#),
            Some(42.5)
        );
        assert_eq!(
            resume_position(r#"{"v":1,"type":"video","currentTime":0.4}"#),
            None
        );
        assert_eq!(
            resume_position(r#"{"v":1,"type":"audio","currentTime":42.5}"#),
            None
        );
        assert_eq!(resume_position("not json"), None);
        assert_eq!(resume_position(""), None);
    }
}
