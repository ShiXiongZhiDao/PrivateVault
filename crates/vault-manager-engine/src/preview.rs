#![forbid(unsafe_code)]

use vault_crypto::random_hex;
use vault_manager_format::constants::MAX_PROGRESS_BYTES;
use vault_manager_media::inspect_image;
use vault_manager_media::protocol::{stream_url, thumbnail_url};
use vault_security::{Result, VaultError};
use zeroize::Zeroizing;

use crate::search::{asset_category, hex_lower};
use crate::session::VaultSession;

#[derive(Clone)]
pub struct ReaderTicket {
    pub token: String,
    pub stream_url: String,
    pub thumb_url: Option<String>,
    pub mime: String,
    pub size: u64,
    pub has_thumbnail: bool,
    pub progress: Zeroizing<String>,
}

impl VaultSession {
    /// ADR-0028：`quiet = true` 用于查看器窗口——该票据上的媒体读取属后台行为，
    /// 不得重置自动锁定时钟（静止窗口播放音频不应让锁定永久失效）。
    pub(crate) fn open_preview(&self, asset_id: &[u8; 16], quiet: bool) -> Result<ReaderTicket> {
        let asset = self.get_asset(asset_id)?;
        if asset.deleted {
            return Err(VaultError::InvalidInput("asset is in Trash"));
        }
        let reader = self.open_reader(&hex_lower(&asset.object_id))?;
        if asset_category(&asset) == "image" {
            inspect_image(&reader)?;
        }
        let token = random_hex::<32>()?;
        let stream_url = stream_url(&token, asset.asset_id);
        let thumb_url = (asset.thumb_id != [0; 16]).then(|| thumbnail_url(&token, asset.asset_id));
        self.register_preview(token.clone(), asset.asset_id, reader, quiet);
        Ok(ReaderTicket {
            token,
            stream_url,
            thumb_url,
            mime: asset.mime.to_string(),
            size: asset.original_size,
            has_thumbnail: asset.thumb_id != [0; 16],
            progress: asset.progress,
        })
    }

    pub(crate) fn save_reading_progress(
        &mut self,
        asset_id: &[u8; 16],
        progress: &str,
    ) -> Result<()> {
        if progress.len() > MAX_PROGRESS_BYTES {
            return Err(VaultError::ManagerLimit);
        }
        let now = crate::lifecycle::unix_now();
        let asset = self
            .manifest
            .assets
            .iter()
            .find(|asset| &asset.asset_id == asset_id)
            .ok_or(VaultError::ManagerCorrupt)?;
        if asset.deleted {
            return Err(VaultError::InvalidInput("asset is in Trash"));
        }
        // ADR-0028：进度未变化时跳过写入，避免多窗口 30 秒周期保存放大全量 Manifest 重写。
        if asset.progress.as_str() == progress {
            return Ok(());
        }
        self.commit(|manifest| {
            if let Some(asset) = manifest
                .assets
                .iter_mut()
                .find(|asset| &asset.asset_id == asset_id)
            {
                asset.progress = Zeroizing::new(progress.to_owned());
                asset.progress_at = if progress.is_empty() { 0 } else { now };
            }
            manifest.touch(now);
        })
    }
}
