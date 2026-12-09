#![forbid(unsafe_code)]

use std::collections::HashSet;
use std::io::Cursor;

use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use image::{DynamicImage, ExtendedColorType, ImageReader, Limits};
use vault_crypto::random_array;
use vault_manager_format::{Asset, ThumbnailHeader, constants::THUMBNAIL_MIME_JPEG};
use vault_manager_media::generate_image_thumbnail;
use vault_security::{Result, VaultError};
use zeroize::Zeroizing;

use crate::lifecycle::{format_error, unix_now};
use crate::search::{asset_category, hex_lower};
use crate::session::VaultSession;

const THUMBNAIL_COMMIT_BATCH: usize = 256;
const THUMBNAIL_MAX_EDGE: u32 = 480;
const THUMBNAIL_IMAGE_MAX_WIDTH: u32 = 8192;
const THUMBNAIL_IMAGE_MAX_HEIGHT: u32 = 8192;
const THUMBNAIL_IMAGE_MAX_PIXELS: u64 = 100_000_000;
const THUMBNAIL_IMAGE_MAX_ALLOC: u64 = 128 * 1024 * 1024;

pub struct ThumbnailData {
    pub mime: &'static str,
    pub width: u16,
    pub height: u16,
    pub jpeg: Zeroizing<Vec<u8>>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ThumbnailResult {
    pub asset_id: [u8; 16],
    pub thumb_id: [u8; 16],
    pub width: u16,
    pub height: u16,
    pub replaced: bool,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ThumbnailBatchReport {
    pub generated: usize,
    pub failed: Vec<[u8; 16]>,
    pub thumbnails: Vec<ThumbnailResult>,
}

struct PreparedThumbnail {
    result: ThumbnailResult,
    old_thumb_id: [u8; 16],
}

impl VaultSession {
    pub(crate) fn generate_thumbnail(&mut self, asset_id: &[u8; 16]) -> Result<ThumbnailResult> {
        let prepared = self.prepare_thumbnail(asset_id)?;
        self.commit_prepared_thumbnail(prepared)
    }

    pub(crate) fn store_thumbnail_jpeg(
        &mut self,
        asset_id: &[u8; 16],
        jpeg: &[u8],
    ) -> Result<ThumbnailResult> {
        if jpeg.len() < 4 || jpeg.len() > 2 * 1024 * 1024 || !jpeg.starts_with(&[0xff, 0xd8]) {
            return Err(VaultError::ManagerUnsupported);
        }
        let (jpeg, width, height) = encode_thumbnail_jpeg(jpeg)?;
        let prepared = self.prepare_thumbnail_bytes(asset_id, jpeg, width, height)?;
        self.commit_prepared_thumbnail(prepared)
    }

    fn commit_prepared_thumbnail(
        &mut self,
        prepared: PreparedThumbnail,
    ) -> Result<ThumbnailResult> {
        let result = prepared.result.clone();
        let old_thumb_id = prepared.old_thumb_id;
        if let Err(error) = self.commit(|manifest| {
            if let Some(asset) = manifest
                .assets
                .iter_mut()
                .find(|asset| asset.asset_id == result.asset_id)
            {
                asset.thumb_id = result.thumb_id;
            }
            manifest.touch(unix_now());
        }) {
            let _ = self.store.delete_thumbnail(&hex_lower(&result.thumb_id));
            return Err(error);
        }
        if old_thumb_id != [0; 16] {
            let _ = self.store.delete_thumbnail(&hex_lower(&old_thumb_id));
        }
        Ok(result)
    }

    pub(crate) fn generate_thumbnails(
        &mut self,
        asset_ids: &[[u8; 16]],
    ) -> Result<ThumbnailBatchReport> {
        let mut seen = HashSet::new();
        let unique: Vec<[u8; 16]> = asset_ids
            .iter()
            .copied()
            .filter(|asset_id| seen.insert(*asset_id))
            .collect();
        let mut report = ThumbnailBatchReport::default();
        for chunk in unique.chunks(THUMBNAIL_COMMIT_BATCH) {
            let mut prepared = Vec::new();
            for asset_id in chunk {
                match self.prepare_thumbnail(asset_id) {
                    Ok(value) => prepared.push(value),
                    Err(_) => report.failed.push(*asset_id),
                }
            }
            if prepared.is_empty() {
                continue;
            }
            let updates: Vec<([u8; 16], [u8; 16])> = prepared
                .iter()
                .map(|value| (value.result.asset_id, value.result.thumb_id))
                .collect();
            if let Err(error) = self.commit(|manifest| {
                for (asset_id, thumb_id) in &updates {
                    if let Some(asset) = manifest
                        .assets
                        .iter_mut()
                        .find(|asset| &asset.asset_id == asset_id)
                    {
                        asset.thumb_id = *thumb_id;
                    }
                }
                manifest.touch(unix_now());
            }) {
                for value in &prepared {
                    let _ = self
                        .store
                        .delete_thumbnail(&hex_lower(&value.result.thumb_id));
                }
                return Err(error);
            }
            for value in prepared {
                if value.old_thumb_id != [0; 16] {
                    let _ = self.store.delete_thumbnail(&hex_lower(&value.old_thumb_id));
                }
                report.generated += 1;
                report.thumbnails.push(value.result);
            }
        }
        Ok(report)
    }

    pub(crate) fn read_thumbnail(&self, asset_id: &[u8; 16]) -> Result<ThumbnailData> {
        let asset = self.get_asset(asset_id)?;
        if asset.deleted {
            return Err(VaultError::InvalidInput("asset is in Trash"));
        }
        self.read_thumbnail_record(&asset)
    }

    pub(crate) fn read_thumbnail_record(&self, asset: &Asset) -> Result<ThumbnailData> {
        if asset.thumb_id == [0; 16] {
            return Err(VaultError::ManagerUnsupported);
        }
        let bytes = self.store.read_thumbnail(&hex_lower(&asset.thumb_id))?;
        if bytes.len() < 89 {
            return Err(VaultError::ManagerCorrupt);
        }
        let header = ThumbnailHeader::decode(&bytes[..89]).map_err(format_error)?;
        if bytes.len() != 89 + header.plain_len as usize + 16 {
            return Err(VaultError::ManagerCorrupt);
        }
        if header.vault_id != self.vault_id
            || header.asset_id != asset.asset_id
            || header.thumb_id != asset.thumb_id
            || header.mime != THUMBNAIL_MIME_JPEG
        {
            return Err(VaultError::ManagerCorrupt);
        }
        let jpeg = header
            .decrypt(self.vmk(), &bytes[89..])
            .map_err(format_error)?;
        Ok(ThumbnailData {
            mime: "image/jpeg",
            width: header.width,
            height: header.height,
            jpeg,
        })
    }

    fn prepare_thumbnail(&self, asset_id: &[u8; 16]) -> Result<PreparedThumbnail> {
        let asset = self.get_asset(asset_id)?;
        if asset.deleted {
            return Err(VaultError::InvalidInput("asset is in Trash"));
        }
        match asset_category(&asset) {
            "image" => {
                let reader = self.open_reader(&hex_lower(&asset.object_id))?;
                let generated = generate_image_thumbnail(&reader)?;
                drop(reader);
                self.prepare_thumbnail_bytes(
                    asset_id,
                    generated.jpeg.to_vec(),
                    generated.width.into(),
                    generated.height.into(),
                )
            }
            "comic" | "novel" => {
                let image = self.read_asset_document_thumbnail_image(asset_id)?;
                let (jpeg, width, height) = encode_thumbnail_jpeg(&image)?;
                self.prepare_thumbnail_bytes(asset_id, jpeg, width, height)
            }
            _ => Err(VaultError::ManagerUnsupported),
        }
    }

    fn prepare_thumbnail_bytes(
        &self,
        asset_id: &[u8; 16],
        jpeg: Vec<u8>,
        width: u32,
        height: u32,
    ) -> Result<PreparedThumbnail> {
        let asset = self.get_asset(asset_id)?;
        if asset.deleted {
            return Err(VaultError::InvalidInput("asset is in Trash"));
        }
        if !matches!(
            asset_category(&asset),
            "image" | "video" | "comic" | "novel"
        ) {
            return Err(VaultError::ManagerUnsupported);
        }
        let width = u16::try_from(width).map_err(|_| VaultError::ManagerLimit)?;
        let height = u16::try_from(height).map_err(|_| VaultError::ManagerLimit)?;
        let thumb_id = random_array::<16>()?;
        let nonce = random_array::<24>()?;
        let (header, ciphertext) = ThumbnailHeader::create(
            self.vmk(),
            self.vault_id,
            asset.asset_id,
            thumb_id,
            THUMBNAIL_MIME_JPEG,
            width,
            height,
            &jpeg,
            nonce,
        )
        .map_err(format_error)?;
        let mut bytes = header.encode().map_err(format_error)?;
        bytes.extend_from_slice(&ciphertext);
        self.store
            .publish_thumbnail(&hex_lower(&thumb_id), &bytes)?;
        if let Err(error) = self.verify_thumbnail(&asset, thumb_id, &jpeg, &bytes) {
            let _ = self.store.delete_thumbnail(&hex_lower(&thumb_id));
            return Err(error);
        }
        Ok(PreparedThumbnail {
            result: ThumbnailResult {
                asset_id: asset.asset_id,
                thumb_id,
                width,
                height,
                replaced: asset.thumb_id != [0; 16],
            },
            old_thumb_id: asset.thumb_id,
        })
    }

    fn verify_thumbnail(
        &self,
        asset: &Asset,
        thumb_id: [u8; 16],
        jpeg: &[u8],
        bytes: &[u8],
    ) -> Result<()> {
        let stored = self.store.read_thumbnail(&hex_lower(&thumb_id))?;
        if stored != bytes || stored.len() < 89 {
            return Err(VaultError::ManagerCorrupt);
        }
        let header = ThumbnailHeader::decode(&stored[..89]).map_err(format_error)?;
        if stored.len() != 89 + header.plain_len as usize + 16 {
            return Err(VaultError::ManagerCorrupt);
        }
        if header.vault_id != self.vault_id
            || header.asset_id != asset.asset_id
            || header.thumb_id != thumb_id
        {
            return Err(VaultError::ManagerCorrupt);
        }
        let verified = header
            .decrypt(self.vmk(), &stored[89..])
            .map_err(format_error)?;
        if verified.as_slice() != jpeg {
            return Err(VaultError::ManagerCorrupt);
        }
        Ok(())
    }
}

fn encode_thumbnail_jpeg(bytes: &[u8]) -> Result<(Vec<u8>, u32, u32)> {
    let mut reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|_| VaultError::ManagerUnsupported)?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(THUMBNAIL_IMAGE_MAX_WIDTH);
    limits.max_image_height = Some(THUMBNAIL_IMAGE_MAX_HEIGHT);
    limits.max_alloc = Some(THUMBNAIL_IMAGE_MAX_ALLOC);
    reader.limits(limits);
    let decoded = reader.decode().map_err(|error| match error {
        image::ImageError::Limits(_) => VaultError::ManagerLimit,
        _ => VaultError::ManagerUnsupported,
    })?;
    let source_width = decoded.width();
    let source_height = decoded.height();
    if source_width == 0
        || source_height == 0
        || u64::from(source_width) * u64::from(source_height) > THUMBNAIL_IMAGE_MAX_PIXELS
    {
        return Err(VaultError::ManagerLimit);
    }
    let scale = THUMBNAIL_MAX_EDGE as f64 / source_width.max(source_height) as f64;
    let width = ((source_width as f64 * scale).round() as u32).clamp(1, THUMBNAIL_MAX_EDGE);
    let height = ((source_height as f64 * scale).round() as u32).clamp(1, THUMBNAIL_MAX_EDGE);
    let resized: DynamicImage = decoded.resize_exact(width, height, FilterType::Triangle);
    let rgb = resized.to_rgb8();
    let mut cursor = Cursor::new(Vec::new());
    JpegEncoder::new_with_quality(&mut cursor, 82)
        .encode(rgb.as_raw(), width, height, ExtendedColorType::Rgb8)
        .map_err(|_| VaultError::ManagerUnsupported)?;
    let jpeg = cursor.into_inner();
    if jpeg.is_empty() || jpeg.len() > 1024 * 1024 {
        return Err(VaultError::ManagerLimit);
    }
    Ok((jpeg, width, height))
}
