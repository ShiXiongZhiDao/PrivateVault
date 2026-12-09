#![forbid(unsafe_code)]

use vault_security::{Result, VaultError};
use zeroize::Zeroizing;

use crate::session::VaultSession;

impl VaultSession {
    pub(crate) fn update_asset_metadata(
        &mut self,
        asset_id: &[u8; 16],
        name: Option<&str>,
        favorite: Option<bool>,
    ) -> Result<()> {
        if let Some(name) = name {
            validate_asset_name(name)?;
        }
        let asset = self
            .manifest
            .assets
            .iter_mut()
            .find(|asset| &asset.asset_id == asset_id)
            .ok_or(VaultError::ManagerCorrupt)?;
        if asset.deleted {
            return Err(VaultError::InvalidInput("asset is in Trash"));
        }
        if let Some(name) = name {
            asset.name = Zeroizing::new(name.to_owned());
        }
        if let Some(favorite) = favorite {
            asset.favorite = favorite;
        }
        self.commit(|manifest| manifest.touch(crate::lifecycle::unix_now()))
    }

    pub(crate) fn rename_asset(&mut self, asset_id: &[u8; 16], name: &str) -> Result<()> {
        self.update_asset_metadata(asset_id, Some(name), None)
    }

    pub(crate) fn set_favorite(&mut self, asset_id: &[u8; 16], favorite: bool) -> Result<()> {
        self.update_asset_metadata(asset_id, None, Some(favorite))
    }

    pub(crate) fn move_assets(
        &mut self,
        asset_ids: &[[u8; 16]],
        folder_id: [u8; 16],
    ) -> Result<()> {
        if folder_id != [0; 16]
            && !self
                .manifest
                .folders
                .iter()
                .any(|folder| folder.id == folder_id && !folder.deleted)
        {
            return Err(VaultError::ManagerCorrupt);
        }
        for asset_id in asset_ids {
            let asset = self
                .manifest
                .assets
                .iter_mut()
                .find(|asset| &asset.asset_id == asset_id)
                .ok_or(VaultError::ManagerCorrupt)?;
            if asset.deleted {
                return Err(VaultError::InvalidInput("asset is in Trash"));
            }
            asset.folder_id = folder_id;
        }
        self.commit(|manifest| manifest.touch(crate::lifecycle::unix_now()))
    }

    pub(crate) fn asset_count(&self) -> usize {
        self.manifest.assets.len()
    }

    pub(crate) fn total_bytes(&self) -> u64 {
        self.manifest
            .assets
            .iter()
            .map(|asset| asset.original_size)
            .sum()
    }
}

pub(crate) fn validate_asset_name(name: &str) -> Result<()> {
    if name.is_empty() || name.len() > 1024 {
        return Err(VaultError::InvalidInput("invalid asset name"));
    }
    Ok(())
}
