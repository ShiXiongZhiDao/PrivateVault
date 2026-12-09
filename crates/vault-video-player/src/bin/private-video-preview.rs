use std::path::PathBuf;

use vault_video_player::{
    DEFAULT_UI_COLORS, PlayerConfig, PlayerLanguage, PlayerSource, PlayerThread,
};

fn main() {
    let language = if std::env::args().any(|argument| argument == "--en") {
        PlayerLanguage::En
    } else {
        PlayerLanguage::Zh
    };
    let settings_path = std::env::temp_dir().join("private-vault-video-preview.json");
    let mut player = match PlayerThread::spawn(PlayerConfig {
        engine_dll: PathBuf::new(),
        settings_path,
        source: PlayerSource::Preview,
        language,
        title: None,
        start_position: None,
        // ADR-0024：预览窗用默认配色
        panel_bg: DEFAULT_UI_COLORS.panel_bg,
        accent: DEFAULT_UI_COLORS.accent,
        track_bg: DEFAULT_UI_COLORS.track_bg,
    }) {
        Ok(player) => player,
        Err(error) => {
            eprintln!("failed to start video preview: {error}");
            std::process::exit(1);
        }
    };
    player.wait();
    player.close();
}
