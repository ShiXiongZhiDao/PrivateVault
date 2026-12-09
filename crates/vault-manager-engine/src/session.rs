#![forbid(unsafe_code)]

use std::collections::HashMap;
use std::io::Read;
use std::sync::{Arc, Mutex, Weak};

use vault_manager_format::{Manifest, decrypt_manifest, encrypt_manifest};
use vault_manager_media::{BlockCache, ObjectWriteSummary, VaultReader, write_vault_object};
use vault_security::{Result, VaultError};
use zeroize::Zeroizing;

use crate::lifecycle::{format_error, unix_now};

#[derive(Clone)]
pub struct VaultSession {
    pub(crate) store: vault_manager_store::VaultStore,
    pub(crate) vmk: Zeroizing<[u8; 32]>,
    pub(crate) manifest: Manifest,
    pub(crate) vault_id: [u8; 16],
    pub(crate) manifest_generation: u64,
    pub(crate) last_activity: i64,
    pub(crate) recovery_unlock: bool,
    cache: Arc<BlockCache>,
    readers: Arc<Mutex<Vec<Weak<VaultReader>>>>,
    previews: Arc<Mutex<HashMap<String, PreviewEntry>>>,
}

struct PreviewEntry {
    asset_id: [u8; 16],
    reader: Arc<VaultReader>,
    /// ADR-0028 第 10 条：查看器窗口取票为 quiet——该票据上的媒体读取不重置自动锁定时钟。
    quiet: bool,
}

impl VaultSession {
    pub(crate) fn new(
        store: vault_manager_store::VaultStore,
        vmk: Zeroizing<[u8; 32]>,
        manifest: Manifest,
        vault_id: [u8; 16],
        manifest_generation: u64,
        now: i64,
        recovery_unlock: bool,
    ) -> Self {
        Self {
            store,
            vmk,
            manifest,
            vault_id,
            manifest_generation,
            last_activity: now,
            recovery_unlock,
            cache: Arc::new(BlockCache::new(256 * 1024 * 1024, 4)),
            readers: Arc::new(Mutex::new(Vec::new())),
            previews: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    pub(crate) fn vmk(&self) -> &[u8; 32] {
        &self.vmk
    }
    pub(crate) fn manifest_generation(&self) -> u64 {
        self.manifest_generation
    }
    pub(crate) fn last_activity(&self) -> i64 {
        self.last_activity
    }
    pub(crate) fn record_activity(&mut self, now: i64) {
        self.last_activity = now;
    }

    pub(crate) fn write_object<R: Read>(
        &self,
        object_id: &str,
        block_size: u32,
        expected_plaintext_len: u64,
        source: R,
    ) -> Result<ObjectWriteSummary> {
        write_vault_object(
            &self.store,
            &self.vmk,
            self.vault_id,
            object_id,
            block_size,
            expected_plaintext_len,
            source,
        )
    }

    pub(crate) fn open_reader(&self, object_id: &str) -> Result<Arc<VaultReader>> {
        self.open_reader_with_cache(object_id, Arc::clone(&self.cache))
    }

    pub(crate) fn open_reader_with_cache(
        &self,
        object_id: &str,
        cache: Arc<BlockCache>,
    ) -> Result<Arc<VaultReader>> {
        let reader = Arc::new(VaultReader::open(&self.store, &self.vmk, object_id, cache)?);
        let mut readers = self
            .readers
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        readers.retain(|reader| reader.strong_count() > 0);
        readers.push(Arc::downgrade(&reader));
        Ok(reader)
    }

    pub(crate) fn register_preview(
        &self,
        token: String,
        asset_id: [u8; 16],
        reader: Arc<VaultReader>,
        quiet: bool,
    ) {
        self.previews
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .insert(
                token,
                PreviewEntry {
                    asset_id,
                    reader,
                    quiet,
                },
            );
    }

    /// ADR-0028 第 10 条：该票据是否为 quiet（后台行为不计活动）。
    pub(crate) fn preview_is_quiet(&self, token: &str) -> Result<bool> {
        self.previews
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .get(token)
            .map(|entry| entry.quiet)
            .ok_or(VaultError::ManagerSessionExpired)
    }

    pub(crate) fn preview_asset_id(&self, token: &str) -> Result<[u8; 16]> {
        self.previews
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .get(token)
            .map(|entry| entry.asset_id)
            .ok_or(VaultError::ManagerSessionExpired)
    }

    pub(crate) fn preview_reader(&self, token: &str) -> Result<Arc<VaultReader>> {
        let reader = self
            .previews
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .get(token)
            .map(|entry| Arc::clone(&entry.reader))
            .ok_or(VaultError::ManagerSessionExpired)?;
        if reader.is_invalidated() {
            return Err(VaultError::ManagerSessionExpired);
        }
        Ok(reader)
    }

    pub(crate) fn close_preview(&self, token: &str) -> Result<()> {
        let reader = self
            .previews
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .remove(token)
            .map(|entry| entry.reader)
            .ok_or(VaultError::ManagerSessionExpired)?;
        reader.close();
        Ok(())
    }

    pub(crate) fn invalidate_all_readers(&self) {
        let previews = {
            let mut previews = self
                .previews
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            previews
                .drain()
                .map(|(_, entry)| entry.reader)
                .collect::<Vec<_>>()
        };
        for reader in previews {
            reader.invalidate();
        }
        let mut readers = self
            .readers
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        for reader in readers.drain(..).filter_map(|reader| reader.upgrade()) {
            reader.invalidate();
        }
        drop(readers);
        self.cache.clear();
    }

    pub(crate) fn commit(&mut self, update: impl FnOnce(&mut Manifest)) -> Result<()> {
        let current = self.manifest_generation;
        let next = current.checked_add(1).ok_or(VaultError::ManagerLimit)?;
        let mut candidate = self.manifest.clone();
        update(&mut candidate);
        candidate.folders.sort_by_key(|folder| folder.id);
        candidate.tags.sort_by_key(|tag| tag.id);
        candidate.assets.sort_by_key(|asset| asset.asset_id);
        for asset in &mut candidate.assets {
            asset.tag_ids.sort_unstable();
        }
        let nonce = vault_crypto::random_array::<24>()?;
        let bytes = encrypt_manifest(&candidate, &self.vmk, self.vault_id, next, nonce)
            .map_err(format_error)?;
        let (verified, metadata) = decrypt_manifest(&bytes, &self.vmk).map_err(format_error)?;
        if metadata.vault_id != self.vault_id
            || metadata.generation != next
            || verified != candidate
        {
            return Err(VaultError::ManagerCorrupt);
        }
        self.store.publish_manifest(next, &bytes)?;
        self.manifest = candidate;
        self.manifest_generation = next;
        self.last_activity = unix_now();
        Ok(())
    }
}
