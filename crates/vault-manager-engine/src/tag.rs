#![forbid(unsafe_code)]

use vault_crypto::random_array;
use vault_manager_format::Tag;
use vault_security::{Result, VaultError};
use zeroize::Zeroizing;

use crate::session::VaultSession;

impl VaultSession {
    pub(crate) fn create_tag(&mut self, name: &str) -> Result<[u8; 16]> {
        validate_tag_name(name)?;
        let id = random_array::<16>()?;
        self.manifest.tags.push(Tag {
            id,
            name: Zeroizing::new(name.to_owned()),
        });
        self.commit(|manifest| manifest.touch(crate::lifecycle::unix_now()))?;
        Ok(id)
    }

    pub(crate) fn rename_tag(&mut self, tag_id: [u8; 16], name: &str) -> Result<()> {
        validate_tag_name(name)?;
        let tag = self
            .manifest
            .tags
            .iter_mut()
            .find(|tag| tag.id == tag_id)
            .ok_or(VaultError::ManagerCorrupt)?;
        tag.name = Zeroizing::new(name.to_owned());
        self.commit(|manifest| manifest.touch(crate::lifecycle::unix_now()))
    }

    pub(crate) fn delete_tag(&mut self, tag_id: [u8; 16]) -> Result<()> {
        if !self.manifest.tags.iter().any(|tag| tag.id == tag_id) {
            return Err(VaultError::ManagerCorrupt);
        }
        self.manifest.tags.retain(|tag| tag.id != tag_id);
        for asset in &mut self.manifest.assets {
            asset.tag_ids.retain(|id| *id != tag_id);
        }
        self.commit(|manifest| manifest.touch(crate::lifecycle::unix_now()))
    }

    pub(crate) fn assign_tags(
        &mut self,
        asset_ids: &[[u8; 16]],
        tag_ids: &[[u8; 16]],
    ) -> Result<()> {
        for tag_id in tag_ids {
            if !self.manifest.tags.iter().any(|tag| tag.id == *tag_id) {
                return Err(VaultError::ManagerCorrupt);
            }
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
            for tag_id in tag_ids {
                if !asset.tag_ids.contains(tag_id) {
                    asset.tag_ids.push(*tag_id);
                }
            }
            asset.tag_ids.sort_unstable();
            if asset.tag_ids.len() > 64 {
                return Err(VaultError::ManagerLimit);
            }
        }
        self.commit(|manifest| manifest.touch(crate::lifecycle::unix_now()))
    }

    pub(crate) fn remove_tags(
        &mut self,
        asset_ids: &[[u8; 16]],
        tag_ids: &[[u8; 16]],
    ) -> Result<()> {
        for asset_id in asset_ids {
            let asset = self
                .manifest
                .assets
                .iter_mut()
                .find(|asset| &asset.asset_id == asset_id)
                .ok_or(VaultError::ManagerCorrupt)?;
            asset.tag_ids.retain(|id| !tag_ids.contains(id));
        }
        self.commit(|manifest| manifest.touch(crate::lifecycle::unix_now()))
    }

    pub(crate) fn list_tags(&self) -> Vec<Tag> {
        let mut tags = self.manifest.tags.clone();
        tags.sort_by(|left, right| {
            left.name
                .to_lowercase()
                .cmp(&right.name.to_lowercase())
                .then_with(|| left.id.cmp(&right.id))
        });
        tags
    }
}

fn validate_tag_name(name: &str) -> Result<()> {
    if name.is_empty() || name.len() > 256 {
        return Err(VaultError::InvalidInput("invalid tag name"));
    }
    Ok(())
}
