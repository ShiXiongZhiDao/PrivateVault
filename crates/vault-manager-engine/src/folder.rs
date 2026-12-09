#![forbid(unsafe_code)]

use std::collections::HashSet;

use vault_crypto::random_array;
use vault_manager_format::{Folder, constants::ZERO_ID};
use vault_security::{Result, VaultError};
use zeroize::Zeroizing;

use crate::session::VaultSession;

impl VaultSession {
    pub(crate) fn create_folder(&mut self, parent_id: [u8; 16], name: &str) -> Result<[u8; 16]> {
        validate_folder_name(name)?;
        if parent_id != ZERO_ID {
            let parent = self
                .manifest
                .folders
                .iter()
                .find(|folder| folder.id == parent_id && !folder.deleted)
                .ok_or(VaultError::ManagerCorrupt)?;
            if self.folder_depth(parent.id)? >= 256 {
                return Err(VaultError::ManagerLimit);
            }
        }
        let id = random_array::<16>()?;
        self.manifest.folders.push(Folder {
            id,
            parent_id,
            name: Zeroizing::new(name.to_owned()),
            sort_order: self.manifest.folders.len() as u32,
            deleted: false,
            deleted_at: 0,
            trash_group: ZERO_ID,
        });
        self.commit(|manifest| manifest.touch(crate::lifecycle::unix_now()))?;
        Ok(id)
    }

    pub(crate) fn rename_folder(&mut self, folder_id: [u8; 16], name: &str) -> Result<()> {
        validate_folder_name(name)?;
        let folder = self
            .manifest
            .folders
            .iter_mut()
            .find(|folder| folder.id == folder_id)
            .ok_or(VaultError::ManagerCorrupt)?;
        if folder.deleted {
            return Err(VaultError::InvalidInput("folder is in Trash"));
        }
        folder.name = Zeroizing::new(name.to_owned());
        self.commit(|manifest| manifest.touch(crate::lifecycle::unix_now()))
    }

    pub(crate) fn move_folder(
        &mut self,
        folder_id: [u8; 16],
        new_parent_id: [u8; 16],
    ) -> Result<()> {
        if folder_id == new_parent_id || self.is_descendant(folder_id, new_parent_id)? {
            return Err(VaultError::InvalidInput(
                "folder cannot be moved into itself",
            ));
        }
        if new_parent_id != ZERO_ID
            && !self
                .manifest
                .folders
                .iter()
                .any(|folder| folder.id == new_parent_id && !folder.deleted)
        {
            return Err(VaultError::ManagerCorrupt);
        }
        let subtree_depth = self.folder_subtree_depth(folder_id)?;
        let parent_depth = if new_parent_id == ZERO_ID {
            0
        } else {
            self.folder_depth(new_parent_id)?
        };
        if parent_depth + subtree_depth > 256 {
            return Err(VaultError::ManagerLimit);
        }
        let folder = self
            .manifest
            .folders
            .iter_mut()
            .find(|folder| folder.id == folder_id)
            .ok_or(VaultError::ManagerCorrupt)?;
        if folder.deleted {
            return Err(VaultError::InvalidInput("folder is in Trash"));
        }
        if folder.parent_id == new_parent_id {
            return Ok(());
        }
        folder.parent_id = new_parent_id;
        self.commit(|manifest| manifest.touch(crate::lifecycle::unix_now()))
    }

    pub(crate) fn delete_folder(&mut self, folder_id: [u8; 16]) -> Result<[u8; 16]> {
        if !self
            .manifest
            .folders
            .iter()
            .any(|folder| folder.id == folder_id)
        {
            return Err(VaultError::ManagerCorrupt);
        }
        let group = random_array::<16>()?;
        let now = crate::lifecycle::unix_now();
        let mut folder_ids = HashSet::new();
        self.collect_subtree_folder_ids(folder_id, &mut folder_ids)?;
        for folder in &mut self.manifest.folders {
            if folder_ids.contains(&folder.id) && !folder.deleted {
                folder.deleted = true;
                folder.deleted_at = now;
                folder.trash_group = group;
            }
        }
        for asset in &mut self.manifest.assets {
            if folder_ids.contains(&asset.folder_id) && !asset.deleted {
                asset.deleted = true;
                asset.deleted_at = now;
                asset.trash_group = group;
            }
        }
        self.commit(|manifest| manifest.touch(now))?;
        Ok(group)
    }

    pub(crate) fn list_folders(&self) -> Vec<Folder> {
        let mut folders = self.manifest.folders.clone();
        folders.sort_by(|left, right| {
            left.sort_order
                .cmp(&right.sort_order)
                .then_with(|| left.name.to_lowercase().cmp(&right.name.to_lowercase()))
                .then_with(|| left.id.cmp(&right.id))
        });
        folders
    }

    pub(crate) fn folder_depth(&self, folder_id: [u8; 16]) -> Result<usize> {
        let mut depth = 1usize;
        let mut current = folder_id;
        let mut seen = HashSet::new();
        loop {
            if current == ZERO_ID {
                return Ok(depth.saturating_sub(1));
            }
            if !seen.insert(current) {
                return Err(VaultError::ManagerCorrupt);
            }
            let folder = self
                .manifest
                .folders
                .iter()
                .find(|folder| folder.id == current)
                .ok_or(VaultError::ManagerCorrupt)?;
            current = folder.parent_id;
            depth += 1;
            if depth > 257 {
                return Err(VaultError::ManagerLimit);
            }
        }
    }

    pub(crate) fn is_descendant(&self, ancestor_id: [u8; 16], folder_id: [u8; 16]) -> Result<bool> {
        let mut current = folder_id;
        let mut seen = HashSet::new();
        while current != ZERO_ID {
            if current == ancestor_id {
                return Ok(true);
            }
            if !seen.insert(current) {
                return Err(VaultError::ManagerCorrupt);
            }
            current = self
                .manifest
                .folders
                .iter()
                .find(|folder| folder.id == current)
                .ok_or(VaultError::ManagerCorrupt)?
                .parent_id;
        }
        Ok(false)
    }

    fn folder_subtree_depth(&self, folder_id: [u8; 16]) -> Result<usize> {
        let mut max_depth = 1usize;
        for folder in &self.manifest.folders {
            if self.is_descendant(folder_id, folder.id)? {
                max_depth = max_depth
                    .max(self.folder_depth(folder.id)? - self.folder_depth(folder_id)? + 1);
            }
        }
        Ok(max_depth)
    }

    fn collect_subtree_folder_ids(
        &self,
        folder_id: [u8; 16],
        output: &mut HashSet<[u8; 16]>,
    ) -> Result<()> {
        if !output.insert(folder_id) {
            return Ok(());
        }
        for folder in &self.manifest.folders {
            if folder.parent_id == folder_id {
                self.collect_subtree_folder_ids(folder.id, output)?;
            }
        }
        Ok(())
    }
}

fn validate_folder_name(name: &str) -> Result<()> {
    if name.is_empty() || name.len() > 1024 {
        return Err(VaultError::InvalidInput("invalid folder name"));
    }
    Ok(())
}
