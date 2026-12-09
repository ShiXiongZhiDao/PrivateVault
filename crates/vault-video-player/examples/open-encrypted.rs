#![cfg(windows)]

use std::path::PathBuf;

use vault_manager_engine::{AssetQuery, ManagerService};
use vault_video_player::{
    DEFAULT_UI_COLORS, PlayerConfig, PlayerLanguage, PlayerSource, PlayerThread,
};

fn main() -> Result<(), String> {
    let _ = env_logger::Builder::from_env(
        env_logger::Env::default().default_filter_or("nsh=debug,nsh_engine=debug"),
    )
    .try_init();
    let vault_path = std::env::var_os("PV_TEST_VAULT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"F:/temp/fluttertmp/Private Vault Perf.pvmvault"));
    let password = std::env::var("PV_TEST_VAULT_PASSWORD")
        .map_err(|_| "PV_TEST_VAULT_PASSWORD is required".to_string())?;
    let engine_dll = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../apps/desktop/src-tauri/resources/engine/libmpv-2.dll");
    let engine_dll =
        std::fs::canonicalize(&engine_dll).map_err(|error| format!("engine DLL: {error}"))?;
    let service = ManagerService::new();
    service
        .open_vault(&vault_path, &password)
        .map_err(|error| format!("open vault: {error}"))?;
    let page = service
        .list_assets(&AssetQuery {
            limit: 100,
            ..AssetQuery::default()
        })
        .map_err(|error| format!("list assets: {error}"))?;
    let asset = page
        .assets
        .into_iter()
        .filter(|asset| asset.mime.starts_with("video/"))
        .max_by_key(|asset| asset.original_size)
        .ok_or_else(|| "no video asset in test vault".to_string())?;
    let object_id: String = asset
        .object_id
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    let reader = service
        .open_object_reader(&object_id)
        .map_err(|error| format!("open encrypted reader: {error}"))?;
    let settings_path = std::env::temp_dir().join("private-vault-nsh-e2e.json");
    let _ = std::fs::remove_file(&settings_path);
    let mut player = PlayerThread::spawn(PlayerConfig {
        engine_dll,
        settings_path,
        source: PlayerSource::Vault {
            reader,
            token: "nsh-e2e".into(),
        },
        language: PlayerLanguage::Zh,
        title: Some(asset.name.to_string()),
        start_position: std::env::var("PV_TEST_START_SECONDS")
            .ok()
            .and_then(|value| value.parse().ok()),
        panel_bg: DEFAULT_UI_COLORS.panel_bg,
        accent: DEFAULT_UI_COLORS.accent,
        track_bg: DEFAULT_UI_COLORS.track_bg,
    })
    .map_err(|error| format!("spawn player: {error}"))?;
    eprintln!(
        "NSH encrypted player ready: {} ({} bytes)",
        asset.name.as_str(),
        asset.original_size
    );
    player.wait();
    player.close();
    service
        .lock_vault()
        .map_err(|error| format!("lock vault: {error}"))?;
    Ok(())
}
