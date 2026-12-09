#![forbid(unsafe_code)]

use std::collections::HashSet;

use vault_crypto::random_array;
use vault_manager_format::constants::ZERO_ID;
use vault_manager_store::OrphanReport;
use vault_security::{Result, VaultError};

use crate::session::VaultSession;

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct PurgeReport {
    pub assets: u64,
    pub folders: u64,
    pub objects_deleted: u64,
    pub thumbnails_deleted: u64,
    pub failures: Vec<String>,
}

impl VaultSession {
    pub(crate) fn soft_delete_assets(&mut self, asset_ids: &[[u8; 16]]) -> Result<[u8; 16]> {
        let group = random_array::<16>()?;
        let now = crate::lifecycle::unix_now();
        let mut changed = false;
        for asset in &mut self.manifest.assets {
            if asset_ids.contains(&asset.asset_id) && !asset.deleted {
                asset.deleted = true;
                asset.deleted_at = now;
                asset.trash_group = group;
                changed = true;
            }
        }
        if !changed {
            return Err(VaultError::ManagerCorrupt);
        }
        self.commit(|manifest| manifest.touch(now))?;
        Ok(group)
    }

    pub(crate) fn restore_trash(&mut self, groups: &[[u8; 16]]) -> Result<()> {
        let group_set: HashSet<[u8; 16]> = groups.iter().copied().collect();
        let now = crate::lifecycle::unix_now();
        let restored_folders: Vec<[u8; 16]> = self
            .manifest
            .folders
            .iter()
            .filter(|folder| folder.deleted && group_set.contains(&folder.trash_group))
            .map(|folder| folder.id)
            .collect();
        for folder in &mut self.manifest.folders {
            if folder.deleted && group_set.contains(&folder.trash_group) {
                folder.deleted = false;
                folder.deleted_at = 0;
                folder.trash_group = ZERO_ID;
            }
        }
        for asset in &mut self.manifest.assets {
            if asset.deleted && group_set.contains(&asset.trash_group) {
                asset.deleted = false;
                asset.deleted_at = 0;
                asset.trash_group = ZERO_ID;
            }
        }
        for folder_id in restored_folders {
            self.restore_folder_chain(folder_id)?;
        }
        self.commit(|manifest| manifest.touch(now))
    }

    pub(crate) fn purge_trash(&mut self, groups: &[[u8; 16]]) -> Result<PurgeReport> {
        let group_set: HashSet<[u8; 16]> = groups.iter().copied().collect();
        let mut remove_folders = HashSet::new();
        for folder in &self.manifest.folders {
            if group_set.contains(&folder.trash_group) {
                remove_folders.insert(folder.id);
            }
        }
        let mut changed = true;
        while changed {
            changed = false;
            for folder in &self.manifest.folders {
                if remove_folders.contains(&folder.parent_id) && remove_folders.insert(folder.id) {
                    changed = true;
                }
            }
        }
        let mut object_ids = HashSet::new();
        let mut thumb_ids = HashSet::new();
        let mut assets = 0u64;
        let mut folders = 0u64;
        self.manifest.assets.retain(|asset| {
            if remove_folders.contains(&asset.folder_id) || group_set.contains(&asset.trash_group) {
                object_ids.insert(crate::search::hex_lower(&asset.object_id));
                if asset.thumb_id != ZERO_ID {
                    thumb_ids.insert(crate::search::hex_lower(&asset.thumb_id));
                }
                assets += 1;
                false
            } else {
                true
            }
        });
        self.manifest.folders.retain(|folder| {
            if remove_folders.contains(&folder.id) {
                folders += 1;
                false
            } else {
                true
            }
        });
        if assets == 0 && folders == 0 {
            return Ok(PurgeReport::default());
        }
        self.commit(|manifest| manifest.touch(crate::lifecycle::unix_now()))?;
        let mut report = PurgeReport {
            assets,
            folders,
            ..PurgeReport::default()
        };
        for object_id in object_ids {
            match self.store.delete_object(&object_id) {
                Ok(()) => report.objects_deleted += 1,
                Err(error) => report.failures.push(format!("object {object_id}: {error}")),
            }
        }
        for thumb_id in thumb_ids {
            match self.store.delete_thumbnail(&thumb_id) {
                Ok(()) => report.thumbnails_deleted += 1,
                Err(error) => report
                    .failures
                    .push(format!("thumbnail {thumb_id}: {error}")),
            }
        }
        Ok(report)
    }

    pub(crate) fn scan_orphans(&self) -> Result<OrphanReport> {
        self.store.find_orphans(
            &self.referenced_object_ids(),
            &self.referenced_thumbnail_ids(),
        )
    }

    pub(crate) fn purge_orphans(&self, report: &OrphanReport) -> Result<PurgeReport> {
        let mut output = PurgeReport::default();
        for object_id in &report.objects {
            match self.store.delete_object(object_id) {
                Ok(()) => output.objects_deleted += 1,
                Err(error) => output.failures.push(format!("object {object_id}: {error}")),
            }
        }
        for thumb_id in &report.thumbnails {
            match self.store.delete_thumbnail(thumb_id) {
                Ok(()) => output.thumbnails_deleted += 1,
                Err(error) => output
                    .failures
                    .push(format!("thumbnail {thumb_id}: {error}")),
            }
        }
        Ok(output)
    }

    fn restore_folder_chain(&mut self, folder_id: [u8; 16]) -> Result<()> {
        let Some(folder) = self
            .manifest
            .folders
            .iter()
            .find(|folder| folder.id == folder_id)
        else {
            return Ok(());
        };
        let parent_id = folder.parent_id;
        if parent_id == ZERO_ID {
            return Ok(());
        }
        if let Some(parent) = self
            .manifest
            .folders
            .iter_mut()
            .find(|folder| folder.id == parent_id && folder.deleted)
        {
            parent.deleted = false;
            parent.deleted_at = 0;
            parent.trash_group = ZERO_ID;
        }
        self.restore_folder_chain(parent_id)
    }
}
