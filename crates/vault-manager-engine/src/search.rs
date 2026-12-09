#![forbid(unsafe_code)]

use std::collections::{HashMap, HashSet};

use vault_manager_format::Asset;
use vault_security::{Result, VaultError};

use crate::session::VaultSession;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum AssetSort {
    #[default]
    Name,
    ImportedAt,
    Size,
    Type,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct AssetQuery {
    pub text: String,
    pub folder_id: Option<[u8; 16]>,
    pub tag_ids: Vec<[u8; 16]>,
    pub favorite_only: bool,
    pub tagged_only: bool,
    pub trash: bool,
    pub category: Option<String>,
    pub recent: bool,
    pub descending: Option<bool>,
    pub sort: AssetSort,
    pub offset: usize,
    pub limit: usize,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AssetPage {
    pub assets: Vec<Asset>,
    pub total: usize,
    pub snapshot_generation: u64,
}

pub const ASSET_CATEGORIES: [&str; 8] = [
    "image", "video", "audio", "novel", "comic", "document", "archive", "other",
];

pub fn asset_category(asset: &Asset) -> &'static str {
    let extension = asset
        .name
        .rsplit_once('.')
        .map(|(_, extension)| extension.to_ascii_lowercase())
        .unwrap_or_default();
    match extension.as_str() {
        "jpg" | "jpeg" | "png" | "webp" | "gif" | "bmp" => "image",
        "mp4" | "m4v" | "webm" | "mkv" | "mov" | "avi" | "wmv" => "video",
        "mp3" | "aac" | "flac" | "wav" | "ogg" | "m4a" => "audio",
        "epub" => "novel",
        "cbz" => "comic",
        "pdf" | "doc" | "docx" | "xls" | "xlsx" | "ppt" | "pptx" | "txt" => "document",
        "zip" | "rar" | "7z" | "tar" | "gz" => "archive",
        _ => "other",
    }
}

impl VaultSession {
    pub(crate) fn list_assets(&self, query: &AssetQuery) -> Result<AssetPage> {
        let manifest = &self.manifest;
        let folder_names: HashMap<[u8; 16], String> = manifest
            .folders
            .iter()
            .map(|folder| (folder.id, folder.name.to_lowercase()))
            .collect();
        let tag_names: HashMap<[u8; 16], String> = manifest
            .tags
            .iter()
            .map(|tag| (tag.id, tag.name.to_lowercase()))
            .collect();
        let needle = query.text.trim().to_lowercase();
        let mut matched: Vec<&Asset> = manifest
            .assets
            .iter()
            .filter(|asset| asset.deleted == query.trash)
            .filter(|asset| {
                query
                    .folder_id
                    .is_none_or(|folder_id| asset.folder_id == folder_id)
            })
            .filter(|asset| !query.favorite_only || asset.favorite)
            .filter(|asset| !query.tagged_only || !asset.tag_ids.is_empty())
            .filter(|asset| {
                query
                    .category
                    .as_ref()
                    .is_none_or(|category| asset_category(asset) == category)
            })
            .filter(|asset| {
                query
                    .tag_ids
                    .iter()
                    .all(|tag_id| asset.tag_ids.contains(tag_id))
            })
            .filter(|asset| {
                if needle.is_empty() {
                    return true;
                }
                let mut haystack = format!(
                    "{} {} {}",
                    asset.name.to_lowercase(),
                    asset.mime.to_lowercase(),
                    folder_names
                        .get(&asset.folder_id)
                        .map(String::as_str)
                        .unwrap_or_default()
                );
                for tag_id in &asset.tag_ids {
                    if let Some(name) = tag_names.get(tag_id) {
                        haystack.push(' ');
                        haystack.push_str(name);
                    }
                }
                haystack.contains(&needle)
            })
            .collect();

        let sort = if query.recent {
            AssetSort::ImportedAt
        } else {
            query.sort
        };
        let descending = query
            .descending
            .unwrap_or(matches!(sort, AssetSort::ImportedAt | AssetSort::Size));
        matched.sort_by(|left, right| {
            let ordering = match sort {
                AssetSort::Name => left
                    .name
                    .to_lowercase()
                    .cmp(&right.name.to_lowercase())
                    .then_with(|| left.asset_id.cmp(&right.asset_id)),
                AssetSort::ImportedAt => left
                    .imported_at
                    .cmp(&right.imported_at)
                    .then_with(|| left.asset_id.cmp(&right.asset_id)),
                AssetSort::Size => left
                    .original_size
                    .cmp(&right.original_size)
                    .then_with(|| left.asset_id.cmp(&right.asset_id)),
                AssetSort::Type => left
                    .mime
                    .to_lowercase()
                    .cmp(&right.mime.to_lowercase())
                    .then_with(|| left.name.to_lowercase().cmp(&right.name.to_lowercase()))
                    .then_with(|| left.asset_id.cmp(&right.asset_id)),
            };
            if descending {
                ordering.reverse()
            } else {
                ordering
            }
        });

        let total = matched.len();
        let assets = matched
            .into_iter()
            .skip(query.offset)
            .take(query.limit)
            .cloned()
            .collect();
        Ok(AssetPage {
            assets,
            total,
            snapshot_generation: self.manifest_generation(),
        })
    }

    pub(crate) fn get_asset(&self, asset_id: &[u8; 16]) -> Result<Asset> {
        self.manifest
            .assets
            .iter()
            .find(|asset| &asset.asset_id == asset_id)
            .cloned()
            .ok_or(VaultError::ManagerCorrupt)
    }

    pub(crate) fn referenced_object_ids(&self) -> HashSet<String> {
        self.manifest
            .assets
            .iter()
            .map(|asset| hex_lower(&asset.object_id))
            .collect()
    }

    pub(crate) fn referenced_thumbnail_ids(&self) -> HashSet<String> {
        self.manifest
            .assets
            .iter()
            .filter(|asset| asset.thumb_id != [0; 16])
            .map(|asset| hex_lower(&asset.thumb_id))
            .collect()
    }
}

pub(crate) fn hex_lower(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}
