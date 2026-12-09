#![forbid(unsafe_code)]

use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};

use secrecy::ExposeSecret;
use vault_crypto::random_array;
use vault_io::CleanupJournal;
use vault_manager_format::{
    Asset, Folder, FormatError, Manifest, RecoveryCode, Tag, VaultHeader, decrypt_manifest,
    encrypt_manifest,
};
use vault_manager_media::{
    ObjectWriteSummary, TextEncoding, TextPreview, VaultReader, read_text_preview,
};
use vault_manager_store::{
    GenerationKind, OrphanReport, create_vault_locked, open_vault as open_store,
    open_vault_unlocked as open_store_unlocked,
};
use vault_security::{CancellationToken, Result, VaultError};
use zeroize::Zeroizing;

use crate::import::{ImportOptions, ImportPreflight};
use crate::search::{AssetPage, AssetQuery};
use crate::session::VaultSession;
use crate::task::{ExportReport, ImportReport, TaskProgress};
use crate::trash::PurgeReport;

#[derive(Default)]
pub struct ManagerService {
    state: Mutex<ServiceState>,
    writer: WriterGate,
}

#[derive(Default)]
struct ServiceState {
    path: Option<PathBuf>,
    session: Option<VaultSession>,
    pending_recovery: Option<RecoveryCode>,
}

#[derive(Default)]
struct WriterState {
    active: bool,
    lock_waiting: bool,
}

#[derive(Default)]
struct WriterGate {
    state: Mutex<WriterState>,
    ready: Condvar,
}

struct WriterGuard<'a> {
    gate: &'a WriterGate,
}

impl Drop for WriterGuard<'_> {
    fn drop(&mut self) {
        let mut state = self
            .gate
            .state
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        state.active = false;
        self.gate.ready.notify_all();
    }
}

impl WriterGate {
    fn acquire(&self) -> WriterGuard<'_> {
        let mut state = self.state.lock().unwrap_or_else(|error| error.into_inner());
        while state.active || state.lock_waiting {
            state = self
                .ready
                .wait(state)
                .unwrap_or_else(|error| error.into_inner());
        }
        state.active = true;
        WriterGuard { gate: self }
    }

    fn acquire_priority(&self) -> WriterGuard<'_> {
        let mut state = self.state.lock().unwrap_or_else(|error| error.into_inner());
        state.lock_waiting = true;
        while state.active {
            state = self
                .ready
                .wait(state)
                .unwrap_or_else(|error| error.into_inner());
        }
        state.lock_waiting = false;
        state.active = true;
        WriterGuard { gate: self }
    }
}

enum UnlockCredential<'a> {
    Password(&'a str),
    Recovery(&'a str),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VaultStatus {
    pub path: Option<PathBuf>,
    pub locked: bool,
    pub format_version: u16,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VaultInfo {
    pub vault_name: String,
    pub asset_count: usize,
    pub folder_count: usize,
    pub tag_count: usize,
    pub total_bytes: u64,
    pub format_version: u16,
    pub manifest_generation: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct VaultSettings {
    pub auto_lock_minutes: u32,
    pub default_sort: u8,
    pub view_mode: u8,
}

impl Default for VaultSettings {
    fn default() -> Self {
        Self {
            auto_lock_minutes: 10,
            default_sort: 0,
            view_mode: 0,
        }
    }
}

impl VaultSettings {
    pub fn validate(self) -> Result<Self> {
        if !matches!(self.auto_lock_minutes, 0 | 5 | 10 | 30)
            || self.default_sort > 3
            || self.view_mode > 1
        {
            return Err(VaultError::ManagerLimit);
        }
        Ok(self)
    }
}

/// 两个保险箱路径是否指向同一位置；规范化失败时按大小写不敏感字符串比较。
fn same_path(left: &Path, right: &Path) -> bool {
    if let (Ok(a), Ok(b)) = (left.canonicalize(), right.canonicalize()) {
        return a == b;
    }
    left.to_string_lossy()
        .eq_ignore_ascii_case(&right.to_string_lossy())
}

impl ManagerService {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn create_vault(
        &self,
        parent_dir: impl AsRef<Path>,
        name: &str,
        password: &str,
    ) -> Result<()> {
        let _writer = self.writer()?;
        let mut state = self.state();
        if state.session.is_some() {
            return Err(VaultError::ManagerBusy);
        }
        let vmk = Zeroizing::new(random_array::<32>()?);
        let vault_id = random_array::<16>()?;
        let created_at = unix_now();
        let header = VaultHeader::new_with_password(&vmk, password, 1, vault_id)
            .map_err(format_error)?
            .encode()
            .map_err(format_error)?;
        let verified_header = VaultHeader::decode(&header).map_err(format_error)?;
        let verified_vmk = verified_header
            .unwrap_vmk_with_password(password)
            .map_err(format_error)?;
        if **verified_vmk.expose_secret() != *vmk {
            return Err(VaultError::ManagerCorrupt);
        }
        let manifest = Manifest::empty(name.to_owned(), created_at);
        let nonce = random_array::<24>()?;
        let encrypted =
            encrypt_manifest(&manifest, &vmk, vault_id, 1, nonce).map_err(format_error)?;
        let (verified_manifest, _) = decrypt_manifest(&encrypted, &vmk).map_err(format_error)?;
        if verified_manifest != manifest {
            return Err(VaultError::ManagerCorrupt);
        }
        let created = create_vault_locked(parent_dir, name, |_| Ok((header, encrypted)))?;
        let path = created.layout.root().to_path_buf();
        let store = created.store;

        state.path = Some(path);
        state.session = Some(VaultSession::new(
            store,
            vmk,
            manifest,
            vault_id,
            1,
            unix_now(),
            false,
        ));
        Ok(())
    }

    pub fn open_vault(&self, path: impl AsRef<Path>, password: &str) -> Result<()> {
        self.open_vault_inner(path, UnlockCredential::Password(password), None)
    }

    pub fn open_vault_with_recovery(
        &self,
        path: impl AsRef<Path>,
        recovery_code: &str,
    ) -> Result<()> {
        self.open_vault_inner(path, UnlockCredential::Recovery(recovery_code), None)
    }

    pub fn open_vault_with_header_generation(
        &self,
        path: impl AsRef<Path>,
        password: &str,
        header_generation: u64,
    ) -> Result<()> {
        if header_generation == 0 {
            return Err(VaultError::ManagerLimit);
        }
        self.open_vault_inner(
            path,
            UnlockCredential::Password(password),
            Some(header_generation),
        )
    }

    /// Explicit crash-residue fallback: retries the previous header generation.
    pub fn open_vault_previous_header(&self, path: impl AsRef<Path>, password: &str) -> Result<()> {
        let path = path.as_ref();
        let store = open_store(path)?;
        let latest = store.latest_generation(GenerationKind::Header)?;
        drop(store);
        if latest <= 1 {
            return Err(VaultError::ManagerCorrupt);
        }
        self.open_vault_with_header_generation(path, password, latest - 1)
    }

    fn open_vault_inner(
        &self,
        path: impl AsRef<Path>,
        credential: UnlockCredential<'_>,
        header_generation: Option<u64>,
    ) -> Result<()> {
        let _writer = self.writer()?;
        let mut state = self.state();
        if state.session.is_some() {
            return Err(VaultError::ManagerBusy);
        }
        let path = path.as_ref().to_path_buf();
        let store = open_store(&path)?;
        let generation = match header_generation {
            Some(generation) => generation,
            None => store.latest_generation(GenerationKind::Header)?,
        };
        let header_bytes = store.read_header(generation)?;
        let header = VaultHeader::decode(&header_bytes).map_err(format_error)?;
        if header.generation != generation {
            return Err(VaultError::ManagerCorrupt);
        }
        let (vmk, recovery_unlock) = match credential {
            UnlockCredential::Password(password) => (
                Zeroizing::new(
                    **header
                        .unwrap_vmk_with_password(password)
                        .map_err(format_error)?
                        .expose_secret(),
                ),
                false,
            ),
            UnlockCredential::Recovery(code) => (
                Zeroizing::new(
                    **header
                        .unwrap_vmk_with_recovery(code)
                        .map_err(format_error)?
                        .expose_secret(),
                ),
                true,
            ),
        };
        let manifest_generation = store.latest_generation(GenerationKind::Manifest)?;
        let manifest_bytes = store.read_manifest(manifest_generation)?;
        let (manifest, manifest_header) =
            decrypt_manifest(&manifest_bytes, &vmk).map_err(format_error)?;
        if manifest_header.vault_id != header.vault_id
            || manifest_header.generation != manifest_generation
        {
            return Err(VaultError::ManagerCorrupt);
        }
        state.path = Some(path);
        state.session = Some(VaultSession::new(
            store,
            vmk,
            manifest,
            header.vault_id,
            manifest_generation,
            unix_now(),
            recovery_unlock,
        ));
        Ok(())
    }

    pub fn write_object<R: Read>(
        &self,
        object_id: &str,
        block_size: u32,
        expected_plaintext_len: u64,
        source: R,
    ) -> Result<ObjectWriteSummary> {
        let _writer = self.writer()?;
        let session = self
            .state()
            .session
            .clone()
            .ok_or(VaultError::ManagerLocked)?;
        session.write_object(object_id, block_size, expected_plaintext_len, source)
    }

    pub fn open_object_reader(&self, object_id: &str) -> Result<Arc<VaultReader>> {
        let state = self.state();
        let session = state.session.as_ref().ok_or(VaultError::ManagerLocked)?;
        session.open_reader(object_id)
    }

    pub fn open_object_reader_with_cache(
        &self,
        object_id: &str,
        cache: Arc<vault_manager_media::BlockCache>,
    ) -> Result<Arc<VaultReader>> {
        let state = self.state();
        let session = state.session.as_ref().ok_or(VaultError::ManagerLocked)?;
        session.open_reader_with_cache(object_id, cache)
    }

    pub fn open_asset_reader(&self, asset_id: &[u8; 16]) -> Result<crate::preview::ReaderTicket> {
        let mut state = self.state();
        let session = state.session.as_mut().ok_or(VaultError::ManagerLocked)?;
        let ticket = session.open_preview(asset_id, false)?;
        session.record_activity(unix_now());
        Ok(ticket)
    }

    /// ADR-0028：查看器窗口取票为 quiet——取票与其后的媒体读取均不重置自动锁定时钟。
    pub fn open_asset_reader_quiet(
        &self,
        asset_id: &[u8; 16],
    ) -> Result<crate::preview::ReaderTicket> {
        let mut state = self.state();
        let session = state.session.as_mut().ok_or(VaultError::ManagerLocked)?;
        session.open_preview(asset_id, true)
    }

    pub fn close_asset_reader(&self, token: &str) -> Result<()> {
        let state = self.state();
        let session = state.session.as_ref().ok_or(VaultError::ManagerLocked)?;
        session.close_preview(token)
    }

    pub fn read_asset_reader_range(
        &self,
        token: &str,
        offset: u64,
        length: u64,
    ) -> Result<Zeroizing<Vec<u8>>> {
        let reader = {
            let mut state = self.state();
            let session = state.session.as_mut().ok_or(VaultError::ManagerLocked)?;
            let reader = session.preview_reader(token)?;
            if !session.preview_is_quiet(token)? {
                session.record_activity(unix_now());
            }
            reader
        };
        reader.read_range(offset, length)
    }

    pub fn validate_asset_reader(&self, token: &str, asset_id: [u8; 16]) -> Result<()> {
        let mut state = self.state();
        let session = state.session.as_mut().ok_or(VaultError::ManagerLocked)?;
        if session.preview_asset_id(token)? != asset_id {
            return Err(VaultError::ManagerSessionExpired);
        }
        if !session.preview_is_quiet(token)? {
            session.record_activity(unix_now());
        }
        Ok(())
    }

    pub fn read_asset_reader_range_for_asset(
        &self,
        token: &str,
        asset_id: [u8; 16],
        offset: u64,
        length: u64,
    ) -> Result<Zeroizing<Vec<u8>>> {
        let reader = {
            let mut state = self.state();
            let session = state.session.as_mut().ok_or(VaultError::ManagerLocked)?;
            if session.preview_asset_id(token)? != asset_id {
                return Err(VaultError::ManagerSessionExpired);
            }
            let reader = session.preview_reader(token)?;
            if !session.preview_is_quiet(token)? {
                session.record_activity(unix_now());
            }
            reader
        };
        reader.read_range(offset, length)
    }

    pub fn read_text_preview(
        &self,
        token: &str,
        encoding: Option<TextEncoding>,
    ) -> Result<TextPreview> {
        let reader = {
            let mut state = self.state();
            let session = state.session.as_mut().ok_or(VaultError::ManagerLocked)?;
            let reader = session.preview_reader(token)?;
            if !session.preview_is_quiet(token)? {
                session.record_activity(unix_now());
            }
            reader
        };
        read_text_preview(&reader, encoding)
    }

    pub fn save_reading_progress(&self, asset_id: &[u8; 16], progress: &str) -> Result<()> {
        let _writer = self.writer()?;
        let mut state = self.state();
        let session = state.session.as_mut().ok_or(VaultError::ManagerLocked)?;
        session.save_reading_progress(asset_id, progress)
    }

    pub fn generate_thumbnail(
        &self,
        asset_id: &[u8; 16],
    ) -> Result<crate::thumbnail::ThumbnailResult> {
        let _writer = self.writer()?;
        let mut working = self
            .state()
            .session
            .clone()
            .ok_or(VaultError::ManagerLocked)?;
        let result = working.generate_thumbnail(asset_id);
        self.merge_session(&working);
        result
    }

    pub fn store_thumbnail_jpeg(
        &self,
        asset_id: &[u8; 16],
        jpeg: &[u8],
    ) -> Result<crate::thumbnail::ThumbnailResult> {
        let _writer = self.writer()?;
        let mut working = self
            .state()
            .session
            .clone()
            .ok_or(VaultError::ManagerLocked)?;
        let result = working.store_thumbnail_jpeg(asset_id, jpeg);
        self.merge_session(&working);
        result
    }

    pub fn generate_thumbnails(
        &self,
        asset_ids: &[[u8; 16]],
    ) -> Result<crate::thumbnail::ThumbnailBatchReport> {
        let _writer = self.writer()?;
        let mut working = self
            .state()
            .session
            .clone()
            .ok_or(VaultError::ManagerLocked)?;
        let result = working.generate_thumbnails(asset_ids);
        self.merge_session(&working);
        result
    }

    pub fn get_asset_thumbnail(
        &self,
        asset_id: &[u8; 16],
    ) -> Result<crate::thumbnail::ThumbnailData> {
        let state = self.state();
        let session = state.session.as_ref().ok_or(VaultError::ManagerLocked)?;
        session.read_thumbnail(asset_id)
    }

    pub fn get_asset_document(&self, asset_id: &[u8; 16]) -> Result<crate::document::DocumentInfo> {
        let state = self.state();
        let session = state.session.as_ref().ok_or(VaultError::ManagerLocked)?;
        session.open_asset_document(asset_id)
    }

    pub fn get_asset_document_for_reader(
        &self,
        token: &str,
        asset_id: [u8; 16],
    ) -> Result<crate::document::DocumentInfo> {
        let mut state = self.state();
        let session = state.session.as_mut().ok_or(VaultError::ManagerLocked)?;
        if session.preview_asset_id(token)? != asset_id {
            return Err(VaultError::ManagerSessionExpired);
        }
        if !session.preview_is_quiet(token)? {
            session.record_activity(unix_now());
        }
        session.open_preview_document(token, asset_id)
    }

    pub fn read_asset_document_resource(
        &self,
        asset_id: &[u8; 16],
        path: &str,
    ) -> Result<crate::document::DocumentResource> {
        let state = self.state();
        let session = state.session.as_ref().ok_or(VaultError::ManagerLocked)?;
        session.read_asset_document_resource(asset_id, path)
    }

    pub fn read_asset_document_resource_for_reader(
        &self,
        token: &str,
        asset_id: [u8; 16],
        path: &str,
    ) -> Result<crate::document::DocumentResource> {
        let mut state = self.state();
        let session = state.session.as_mut().ok_or(VaultError::ManagerLocked)?;
        if session.preview_asset_id(token)? != asset_id {
            return Err(VaultError::ManagerSessionExpired);
        }
        if !session.preview_is_quiet(token)? {
            session.record_activity(unix_now());
        }
        session.read_preview_document_resource(token, asset_id, path)
    }

    pub fn get_asset_thumbnail_for_reader(
        &self,
        token: &str,
        asset_id: [u8; 16],
    ) -> Result<crate::thumbnail::ThumbnailData> {
        let mut state = self.state();
        let session = state.session.as_mut().ok_or(VaultError::ManagerLocked)?;
        if session.preview_asset_id(token)? != asset_id {
            return Err(VaultError::ManagerSessionExpired);
        }
        if !session.preview_is_quiet(token)? {
            session.record_activity(unix_now());
        }
        session.read_thumbnail(&asset_id)
    }

    pub fn list_assets(&self, query: &AssetQuery) -> Result<AssetPage> {
        let state = self.state();
        let session = state.session.as_ref().ok_or(VaultError::ManagerLocked)?;
        session.list_assets(query)
    }

    pub fn get_asset_detail(&self, asset_id: &[u8; 16]) -> Result<Asset> {
        let state = self.state();
        let session = state.session.as_ref().ok_or(VaultError::ManagerLocked)?;
        session.get_asset(asset_id)
    }

    pub fn update_asset_metadata(
        &self,
        asset_id: &[u8; 16],
        name: Option<&str>,
        favorite: Option<bool>,
    ) -> Result<()> {
        let _writer = self.writer()?;
        let mut state = self.state();
        let session = state.session.as_mut().ok_or(VaultError::ManagerLocked)?;
        session.update_asset_metadata(asset_id, name, favorite)
    }

    pub fn rename_asset(&self, asset_id: &[u8; 16], name: &str) -> Result<()> {
        let _writer = self.writer()?;
        let mut state = self.state();
        let session = state.session.as_mut().ok_or(VaultError::ManagerLocked)?;
        session.rename_asset(asset_id, name)
    }

    pub fn set_favorite(&self, asset_id: &[u8; 16], favorite: bool) -> Result<()> {
        let _writer = self.writer()?;
        let mut state = self.state();
        let session = state.session.as_mut().ok_or(VaultError::ManagerLocked)?;
        session.set_favorite(asset_id, favorite)
    }

    pub fn move_assets(&self, asset_ids: &[[u8; 16]], folder_id: [u8; 16]) -> Result<()> {
        let _writer = self.writer()?;
        let mut state = self.state();
        let session = state.session.as_mut().ok_or(VaultError::ManagerLocked)?;
        session.move_assets(asset_ids, folder_id)
    }

    pub fn create_folder(&self, parent_id: [u8; 16], name: &str) -> Result<[u8; 16]> {
        let _writer = self.writer()?;
        let mut state = self.state();
        let session = state.session.as_mut().ok_or(VaultError::ManagerLocked)?;
        session.create_folder(parent_id, name)
    }

    pub fn rename_folder(&self, folder_id: [u8; 16], name: &str) -> Result<()> {
        let _writer = self.writer()?;
        let mut state = self.state();
        let session = state.session.as_mut().ok_or(VaultError::ManagerLocked)?;
        session.rename_folder(folder_id, name)
    }

    pub fn move_folder(&self, folder_id: [u8; 16], parent_id: [u8; 16]) -> Result<()> {
        let _writer = self.writer()?;
        let mut state = self.state();
        let session = state.session.as_mut().ok_or(VaultError::ManagerLocked)?;
        session.move_folder(folder_id, parent_id)
    }

    pub fn delete_folder(&self, folder_id: [u8; 16]) -> Result<[u8; 16]> {
        let _writer = self.writer()?;
        let mut state = self.state();
        let session = state.session.as_mut().ok_or(VaultError::ManagerLocked)?;
        session.delete_folder(folder_id)
    }

    pub fn list_folders(&self) -> Result<Vec<Folder>> {
        let state = self.state();
        let session = state.session.as_ref().ok_or(VaultError::ManagerLocked)?;
        Ok(session.list_folders())
    }

    pub fn create_tag(&self, name: &str) -> Result<[u8; 16]> {
        let _writer = self.writer()?;
        let mut state = self.state();
        let session = state.session.as_mut().ok_or(VaultError::ManagerLocked)?;
        session.create_tag(name)
    }

    pub fn rename_tag(&self, tag_id: [u8; 16], name: &str) -> Result<()> {
        let _writer = self.writer()?;
        let mut state = self.state();
        let session = state.session.as_mut().ok_or(VaultError::ManagerLocked)?;
        session.rename_tag(tag_id, name)
    }

    pub fn delete_tag(&self, tag_id: [u8; 16]) -> Result<()> {
        let _writer = self.writer()?;
        let mut state = self.state();
        let session = state.session.as_mut().ok_or(VaultError::ManagerLocked)?;
        session.delete_tag(tag_id)
    }

    pub fn list_tags(&self) -> Result<Vec<Tag>> {
        let state = self.state();
        let session = state.session.as_ref().ok_or(VaultError::ManagerLocked)?;
        Ok(session.list_tags())
    }

    pub fn assign_tags(&self, asset_ids: &[[u8; 16]], tag_ids: &[[u8; 16]]) -> Result<()> {
        let _writer = self.writer()?;
        let mut state = self.state();
        let session = state.session.as_mut().ok_or(VaultError::ManagerLocked)?;
        session.assign_tags(asset_ids, tag_ids)
    }

    pub fn remove_tags(&self, asset_ids: &[[u8; 16]], tag_ids: &[[u8; 16]]) -> Result<()> {
        let _writer = self.writer()?;
        let mut state = self.state();
        let session = state.session.as_mut().ok_or(VaultError::ManagerLocked)?;
        session.remove_tags(asset_ids, tag_ids)
    }

    pub fn soft_delete_assets(&self, asset_ids: &[[u8; 16]]) -> Result<[u8; 16]> {
        let _writer = self.writer()?;
        let mut state = self.state();
        let session = state.session.as_mut().ok_or(VaultError::ManagerLocked)?;
        session.soft_delete_assets(asset_ids)
    }

    pub fn restore_trash(&self, groups: &[[u8; 16]]) -> Result<()> {
        let _writer = self.writer()?;
        let mut state = self.state();
        let session = state.session.as_mut().ok_or(VaultError::ManagerLocked)?;
        session.restore_trash(groups)
    }

    pub fn purge_trash(&self, groups: &[[u8; 16]]) -> Result<PurgeReport> {
        let _writer = self.writer()?;
        let mut state = self.state();
        let session = state.session.as_mut().ok_or(VaultError::ManagerLocked)?;
        session.purge_trash(groups)
    }

    pub fn scan_orphans(&self) -> Result<OrphanReport> {
        let state = self.state();
        let session = state.session.as_ref().ok_or(VaultError::ManagerLocked)?;
        session.scan_orphans()
    }

    pub fn verify_vault(
        &self,
        mode: crate::verify::VerifyMode,
        cancel: &CancellationToken,
        progress: &mut impl FnMut(TaskProgress),
    ) -> Result<crate::verify::VerificationReport> {
        if mode == crate::verify::VerifyMode::Structure {
            let state = self.state();
            let store = if let Some(session) = state.session.as_ref() {
                session.store.clone()
            } else {
                open_store(state.path.as_ref().ok_or(VaultError::ManagerCorrupt)?)?
            };
            return crate::verify::verify_structure(&store);
        }
        let _writer = self.writer()?;
        let session = self
            .state()
            .session
            .clone()
            .ok_or(VaultError::ManagerLocked)?;
        session.verify(mode, cancel, progress)
    }

    pub fn purge_orphans(&self, report: &OrphanReport) -> Result<PurgeReport> {
        let _writer = self.writer()?;
        let state = self.state();
        let session = state.session.as_ref().ok_or(VaultError::ManagerLocked)?;
        session.purge_orphans(report)
    }

    pub fn preflight_import(&self, paths: &[PathBuf]) -> Result<ImportPreflight> {
        let session = self
            .state()
            .session
            .clone()
            .ok_or(VaultError::ManagerLocked)?;
        session.preflight_import(paths)
    }

    pub fn import_files(
        &self,
        paths: &[PathBuf],
        folder_id: [u8; 16],
        options: ImportOptions,
        progress: &mut impl FnMut(TaskProgress),
        cancel: &CancellationToken,
    ) -> Result<ImportReport> {
        let mut writer = Some(self.writer()?);
        let mut working = self
            .state()
            .session
            .clone()
            .ok_or(VaultError::ManagerLocked)?;
        let result = working.import_files(paths, folder_id, options, progress, cancel, |working| {
            self.merge_session(working);
            writer.take();
            writer = Some(self.writer()?);
            let state = self.state();
            let latest = state.session.as_ref().ok_or(VaultError::Cancelled)?;
            working.manifest = latest.manifest.clone();
            working.manifest_generation = latest.manifest_generation;
            working.last_activity = latest.last_activity;
            Ok(())
        });
        self.merge_session(&working);
        result
    }

    pub fn import_pvlt(
        &self,
        path: &Path,
        password: secrecy::SecretString,
        folder_id: [u8; 16],
        progress: &mut impl FnMut(TaskProgress),
        cancel: &CancellationToken,
    ) -> Result<ImportReport> {
        self.import_pvlt_paths(
            &[path.to_path_buf()],
            password,
            folder_id,
            false,
            progress,
            cancel,
        )
    }

    /// ADR-0036：批量导入 `.pvault` 容器，整批共用一个密码。`skip_duplicates` 为真时按
    /// 明文哈希跳过保险箱内已存在或批内重复的容器。
    #[allow(clippy::too_many_arguments)]
    pub fn import_pvlt_paths(
        &self,
        paths: &[PathBuf],
        password: secrecy::SecretString,
        folder_id: [u8; 16],
        skip_duplicates: bool,
        progress: &mut impl FnMut(TaskProgress),
        cancel: &CancellationToken,
    ) -> Result<ImportReport> {
        let mut writer = Some(self.writer()?);
        let mut working = self
            .state()
            .session
            .clone()
            .ok_or(VaultError::ManagerLocked)?;
        let result = working.import_pvlt_paths(
            paths,
            password,
            folder_id,
            skip_duplicates,
            progress,
            cancel,
            |working| {
                self.merge_session(working);
                writer.take();
                writer = Some(self.writer()?);
                let state = self.state();
                let latest = state.session.as_ref().ok_or(VaultError::Cancelled)?;
                working.manifest = latest.manifest.clone();
                working.manifest_generation = latest.manifest_generation;
                working.last_activity = latest.last_activity;
                Ok(())
            },
        );
        self.merge_session(&working);
        result
    }

    /// ADR-0036 决策 4 修订：容器导入前预检，用于「发现重复」提示。
    pub fn preflight_import_pvlt(
        &self,
        paths: &[PathBuf],
        password: &secrecy::SecretString,
        cancel: &CancellationToken,
    ) -> Result<ImportPreflight> {
        let session = self
            .state()
            .session
            .clone()
            .ok_or(VaultError::ManagerLocked)?;
        session.preflight_import_pvlt(paths, password, cancel)
    }

    pub fn export_assets_plain(
        &self,
        asset_ids: &[[u8; 16]],
        destination: &Path,
        journal: &CleanupJournal,
        progress: &mut impl FnMut(TaskProgress),
        cancel: &CancellationToken,
    ) -> Result<ExportReport> {
        let session = self
            .state()
            .session
            .clone()
            .ok_or(VaultError::ManagerLocked)?;
        session.export_assets_plain(asset_ids, destination, journal, progress, cancel)
    }

    pub fn export_assets_pvlt(
        &self,
        asset_ids: &[[u8; 16]],
        password: secrecy::SecretString,
        destination: &Path,
        journal: &CleanupJournal,
        progress: &mut impl FnMut(TaskProgress),
        cancel: &CancellationToken,
    ) -> Result<ExportReport> {
        let session = self
            .state()
            .session
            .clone()
            .ok_or(VaultError::ManagerLocked)?;
        session.export_assets_pvlt(asset_ids, password, destination, journal, progress, cancel)
    }

    pub fn lock_vault(&self) -> Result<()> {
        let _writer = self.writer.acquire_priority();
        let mut state = self.state();
        if let Some(session) = state.session.as_ref() {
            session.invalidate_all_readers();
        }
        state.session = None;
        state.pending_recovery = None;
        Ok(())
    }

    /// 凭据验证（不进入会话）：密码或恢复码任选其一。
    pub fn verify_credential(
        &self,
        path: impl AsRef<Path>,
        password: Option<&str>,
        recovery_code: Option<&str>,
    ) -> Result<()> {
        if password.is_some() == recovery_code.is_some() {
            return Err(VaultError::InvalidInput("provide exactly one credential"));
        }
        let store = open_store_unlocked(path.as_ref())?;
        let generation = store.latest_generation(GenerationKind::Header)?;
        let header = VaultHeader::decode(&store.read_header(generation)?).map_err(format_error)?;
        if header.generation != generation {
            return Err(VaultError::ManagerCorrupt);
        }
        match (password, recovery_code) {
            (Some(password), None) => {
                let vmk = header
                    .unwrap_vmk_with_password(password)
                    .map_err(format_error)?;
                let _ = vmk; // 仅验证，立即丢弃
            }
            (None, Some(code)) => {
                let vmk = header
                    .unwrap_vmk_with_recovery(code)
                    .map_err(format_error)?;
                let _ = vmk; // 仅验证，立即丢弃
            }
            _ => unreachable!("credential exclusivity checked above"),
        }
        Ok(())
    }

    /// 删除保险箱：凭据验证通过后物理删除目录。
    /// 若删除的是当前已解锁的保险箱，先锁定会话再删除。
    pub fn delete_vault(
        &self,
        path: impl AsRef<Path>,
        password: Option<&str>,
        recovery_code: Option<&str>,
    ) -> Result<()> {
        self.verify_credential(path.as_ref(), password, recovery_code)?;
        let _writer = self.writer()?;
        let mut state = self.state();
        let target = path.as_ref();
        if state
            .path
            .as_deref()
            .is_some_and(|current| same_path(current, target))
        {
            if let Some(session) = state.session.as_ref() {
                session.invalidate_all_readers();
            }
            state.session = None;
            state.pending_recovery = None;
            state.path = None;
        }
        std::fs::remove_dir_all(target).map_err(VaultError::from)?;
        Ok(())
    }

    /// 重命名保险箱（解锁态）：更新 Manifest 显示名，返回当前目录路径。
    pub fn rename_vault(&self, new_name: &str) -> Result<PathBuf> {
        vault_manager_store::validate_relative_name(new_name)?;
        let _writer = self.writer()?;
        let mut state = self.state();
        let session = state.session.as_mut().ok_or(VaultError::ManagerLocked)?;
        session.commit(|manifest| {
            manifest.vault_name = Zeroizing::new(new_name.to_owned());
            manifest.touch(unix_now());
        })?;
        state.path.clone().ok_or(VaultError::ManagerLocked)
    }

    /// 重命名保险箱目录（解锁态）：释放旧锁 → 移动目录 → 获取新锁 → 更新状态路径。
    /// Windows 不允许移动含打开句柄的目录，因此必须先在无锁窗口内重命名。
    pub fn rename_vault_directory(&self, new_name: &str) -> Result<PathBuf> {
        vault_manager_store::validate_relative_name(new_name)?;
        let _writer = self.writer()?;
        let mut state = self.state();
        let old_path = state.path.clone().ok_or(VaultError::ManagerLocked)?;
        let parent = old_path
            .parent()
            .ok_or(VaultError::InvalidInput("invalid vault path"))?;
        let new_path = parent.join(format!(
            "{new_name}.{}",
            vault_manager_store::VAULT_EXTENSION
        ));
        if new_path.exists() {
            return Err(VaultError::ManagerTargetExists);
        }
        let session = state.session.as_mut().ok_or(VaultError::ManagerLocked)?;
        // 移出旧 store 并释放锁。
        let placeholder = vault_manager_store::VaultStore::detached(
            vault_manager_store::VaultLayout::new(PathBuf::new()),
        );
        let old_store = std::mem::replace(&mut session.store, placeholder);
        let (old_layout, old_lock) = old_store.into_layout_and_lock();
        drop(old_lock);
        if let Err(error) = std::fs::rename(&old_path, &new_path) {
            // 恢复旧锁与会话布局，整体回滚由调用方（命令层）负责 Manifest 与注册表。
            let restored = vault_manager_store::ExclusiveLock::acquire(&old_layout.lock_file())?;
            session.store =
                vault_manager_store::VaultStore::from_layout_and_lock(old_layout, restored);
            return Err(VaultError::from(error));
        }
        let relocated = open_store(&new_path)?;
        session.store = relocated;
        state.path = Some(new_path.clone());
        Ok(new_path)
    }

    pub fn change_vault_password(&self, old: &str, new: &str) -> Result<()> {
        let _writer = self.writer()?;
        let mut state = self.state();
        let session = state.session.as_mut().ok_or(VaultError::ManagerLocked)?;
        let header_generation = session.store.latest_generation(GenerationKind::Header)?;
        let header = VaultHeader::decode(&session.store.read_header(header_generation)?)
            .map_err(format_error)?;
        if header.generation != header_generation {
            return Err(VaultError::ManagerCorrupt);
        }
        let verified_vmk = header.unwrap_vmk_with_password(old).map_err(format_error)?;
        if **verified_vmk.expose_secret() != *session.vmk() {
            return Err(VaultError::ManagerWrongPassword);
        }
        let next = header_generation
            .checked_add(1)
            .ok_or(VaultError::ManagerLimit)?;
        let replacement = header
            .rewrap_password(session.vmk(), new, next)
            .map_err(format_error)?;
        let encoded = replacement.encode().map_err(format_error)?;
        let decoded = VaultHeader::decode(&encoded).map_err(format_error)?;
        let verified = decoded
            .unwrap_vmk_with_password(new)
            .map_err(format_error)?;
        if **verified.expose_secret() != *session.vmk() || decoded.generation != next {
            return Err(VaultError::ManagerCorrupt);
        }
        session.store.publish_header(next, &encoded)?;
        let _ = session.store.remove_header(header_generation);
        Ok(())
    }

    /// Rewraps the password slot for an already-unlocked session without the old
    /// password. Used only by the recovery-code unlock flow.
    pub fn reset_vault_password(&self, new_password: &str) -> Result<()> {
        let _writer = self.writer()?;
        let mut state = self.state();
        let session = state.session.as_mut().ok_or(VaultError::ManagerLocked)?;
        if !session.recovery_unlock {
            return Err(VaultError::InvalidInput(
                "password reset requires a recovery-code unlock",
            ));
        }
        let generation = session.store.latest_generation(GenerationKind::Header)?;
        let header =
            VaultHeader::decode(&session.store.read_header(generation)?).map_err(format_error)?;
        let next = generation.checked_add(1).ok_or(VaultError::ManagerLimit)?;
        let replacement = header
            .rewrap_password(session.vmk(), new_password, next)
            .map_err(format_error)?;
        let encoded = replacement.encode().map_err(format_error)?;
        let decoded = VaultHeader::decode(&encoded).map_err(format_error)?;
        let verified = decoded
            .unwrap_vmk_with_password(new_password)
            .map_err(format_error)?;
        if **verified.expose_secret() != *session.vmk() || decoded.generation != next {
            return Err(VaultError::ManagerCorrupt);
        }
        session.store.publish_header(next, &encoded)?;
        let _ = session.store.remove_header(generation);
        session.recovery_unlock = false;
        Ok(())
    }

    pub fn has_recovery_slot(&self) -> Result<bool> {
        let state = self.state();
        let session = state.session.as_ref().ok_or(VaultError::ManagerLocked)?;
        let generation = session.store.latest_generation(GenerationKind::Header)?;
        let header =
            VaultHeader::decode(&session.store.read_header(generation)?).map_err(format_error)?;
        Ok(header.has_recovery_slot())
    }

    /// Generates a recovery code and holds it in memory until `commit_recovery_setup`.
    /// `current_password` must match the password slot when provided.
    pub fn begin_recovery_setup(&self, current_password: &str) -> Result<String> {
        let _writer = self.writer()?;
        let mut state = self.state();
        let session = state.session.clone().ok_or(VaultError::ManagerLocked)?;
        if state.pending_recovery.is_some() {
            return Err(VaultError::ManagerBusy);
        }
        let generation = session.store.latest_generation(GenerationKind::Header)?;
        let header =
            VaultHeader::decode(&session.store.read_header(generation)?).map_err(format_error)?;
        let vmk = header
            .unwrap_vmk_with_password(current_password)
            .map_err(format_error)?;
        if **vmk.expose_secret() != *session.vmk() {
            return Err(VaultError::ManagerWrongPassword);
        }
        let code = RecoveryCode::generate().map_err(format_error)?;
        let display = code.display();
        state.pending_recovery = Some(code);
        Ok(display)
    }

    pub fn commit_recovery_setup(&self) -> Result<()> {
        let _writer = self.writer()?;
        let mut state = self.state();
        let session = state.session.clone().ok_or(VaultError::ManagerLocked)?;
        let code = state
            .pending_recovery
            .as_ref()
            .ok_or(VaultError::InvalidInput("no pending recovery code"))?;
        let generation = session.store.latest_generation(GenerationKind::Header)?;
        let header =
            VaultHeader::decode(&session.store.read_header(generation)?).map_err(format_error)?;
        let next = generation.checked_add(1).ok_or(VaultError::ManagerLimit)?;
        let replacement = header
            .with_recovery_slot(session.vmk(), code, next)
            .map_err(format_error)?;
        let encoded = replacement.encode().map_err(format_error)?;
        let decoded = VaultHeader::decode(&encoded).map_err(format_error)?;
        let verified = decoded
            .unwrap_vmk_with_recovery(&code.canonical())
            .map_err(format_error)?;
        if **verified.expose_secret() != *session.vmk() || decoded.generation != next {
            return Err(VaultError::ManagerCorrupt);
        }
        session.store.publish_header(next, &encoded)?;
        let _ = session.store.remove_header(generation);
        state.pending_recovery = None;
        Ok(())
    }

    pub fn cancel_recovery_setup(&self) -> Result<()> {
        let mut state = self.state();
        state.pending_recovery = None;
        Ok(())
    }

    pub fn peek_vault_id(&self, path: impl AsRef<Path>) -> Result<[u8; 16]> {
        let store = open_store_unlocked(path.as_ref())?;
        let generation = store.latest_generation(GenerationKind::Header)?;
        let header = VaultHeader::decode(&store.read_header(generation)?).map_err(format_error)?;
        Ok(header.vault_id)
    }

    pub fn current_vault_id(&self) -> Result<[u8; 16]> {
        let state = self.state();
        state
            .session
            .as_ref()
            .map(|session| session.vault_id)
            .ok_or(VaultError::ManagerLocked)
    }

    pub fn get_vault_status(&self) -> VaultStatus {
        let state = self.state();
        VaultStatus {
            path: state.path.clone(),
            locked: state.session.is_none(),
            format_version: vault_manager_store::FORMAT_VERSION,
        }
    }

    pub fn get_vault_info(&self) -> Result<VaultInfo> {
        let state = self.state();
        let session = state.session.as_ref().ok_or(VaultError::ManagerLocked)?;
        Ok(VaultInfo {
            vault_name: session.manifest.vault_name.to_string(),
            asset_count: session.asset_count(),
            folder_count: session.manifest.folders.len(),
            tag_count: session.manifest.tags.len(),
            total_bytes: session.total_bytes(),
            format_version: vault_manager_store::FORMAT_VERSION,
            manifest_generation: session.manifest_generation(),
        })
    }

    pub fn get_vault_settings(&self) -> Result<VaultSettings> {
        let state = self.state();
        let session = state.session.as_ref().ok_or(VaultError::ManagerLocked)?;
        Ok(VaultSettings {
            auto_lock_minutes: session.manifest.auto_lock_minutes,
            default_sort: session.manifest.default_sort,
            view_mode: session.manifest.view_mode,
        })
    }

    pub fn update_vault_settings(
        &self,
        auto_lock_minutes: u32,
        default_sort: u8,
        view_mode: u8,
    ) -> Result<()> {
        VaultSettings {
            auto_lock_minutes,
            default_sort,
            view_mode,
        }
        .validate()?;
        let _writer = self.writer()?;
        let mut state = self.state();
        let session = state.session.as_mut().ok_or(VaultError::ManagerLocked)?;
        session.commit(|manifest| {
            manifest.auto_lock_minutes = auto_lock_minutes;
            manifest.default_sort = default_sort;
            manifest.view_mode = view_mode;
            manifest.touch(unix_now());
        })
    }

    pub fn record_activity(&self) {
        self.record_activity_at(unix_now());
    }

    #[doc(hidden)]
    pub fn record_activity_at(&self, now: i64) {
        if let Ok(mut state) = self.state.lock()
            && let Some(session) = state.session.as_mut()
        {
            session.record_activity(now);
        }
    }

    pub fn should_auto_lock(&self, now: i64) -> bool {
        let state = self.state();
        let Some(session) = state.session.as_ref() else {
            return false;
        };
        let minutes = u64::from(session.manifest.auto_lock_minutes);
        minutes != 0 && now.saturating_sub(session.last_activity()) >= (minutes * 60) as i64
    }

    pub fn lock_if_idle(&self, now: i64) -> Result<bool> {
        let _writer = self.writer.acquire_priority();
        let mut state = self.state();
        let Some(session) = state.session.as_mut() else {
            return Ok(false);
        };
        let minutes = u64::from(session.manifest.auto_lock_minutes);
        if minutes == 0 {
            return Ok(false);
        }
        if now.saturating_sub(session.last_activity()) < (minutes * 60) as i64 {
            return Ok(false);
        }
        if let Some(session) = state.session.as_ref() {
            session.invalidate_all_readers();
        }
        state.session = None;
        Ok(true)
    }

    fn writer(&self) -> Result<WriterGuard<'_>> {
        Ok(self.writer.acquire())
    }

    fn merge_session(&self, working: &VaultSession) {
        let mut state = self.state();
        if let Some(session) = state.session.as_mut() {
            session.manifest = working.manifest.clone();
            session.manifest_generation = working.manifest_generation;
            session.last_activity = working.last_activity;
        }
    }

    fn state(&self) -> MutexGuard<'_, ServiceState> {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

impl Drop for ManagerService {
    fn drop(&mut self) {
        if let Ok(state) = self.state.lock()
            && let Some(session) = state.session.as_ref()
        {
            session.invalidate_all_readers();
        }
    }
}

pub(crate) fn format_error(error: FormatError) -> VaultError {
    match error {
        FormatError::AuthenticationFailed => VaultError::ManagerWrongPassword,
        FormatError::InvalidPassword => VaultError::InvalidInput("invalid password"),
        FormatError::InvalidRecoveryCode => VaultError::InvalidInput("invalid recovery code"),
        FormatError::HeaderMacFailed => VaultError::ManagerCorrupt,
        FormatError::UnsupportedFormat | FormatError::UnsupportedKdfParameters => {
            VaultError::ManagerUnsupported
        }
        FormatError::ResourceExhausted => VaultError::ManagerLimit,
        FormatError::LimitExceeded(_) => VaultError::ManagerLimit,
        FormatError::Malformed(_) => VaultError::ManagerCorrupt,
        FormatError::CryptographicOperationFailed => VaultError::ManagerCorrupt,
    }
}

pub(crate) fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|value| i64::try_from(value.as_secs()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use std::fs;
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    #[test]
    fn pending_lock_blocks_new_writers_and_wakes_after_active_batch() {
        let gate = Arc::new(WriterGate::default());
        let active = gate.acquire();
        let (started_tx, started_rx) = mpsc::channel();
        let (acquired_tx, acquired_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        let priority_gate = Arc::clone(&gate);
        let priority = std::thread::spawn(move || {
            started_tx.send(()).unwrap();
            let guard = priority_gate.acquire_priority();
            acquired_tx.send(()).unwrap();
            release_rx.recv().unwrap();
            drop(guard);
        });
        started_rx.recv_timeout(Duration::from_secs(2)).unwrap();
        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            let state = gate.state.lock().unwrap_or_else(|error| error.into_inner());
            if state.lock_waiting {
                break;
            }
            drop(state);
            assert!(Instant::now() < deadline, "lock request did not start");
            std::thread::yield_now();
        }
        let (normal_tx, normal_rx) = mpsc::channel();
        let normal_gate = Arc::clone(&gate);
        std::thread::spawn(move || {
            let _guard = normal_gate.acquire();
            normal_tx.send(()).unwrap();
        });
        assert!(normal_rx.recv_timeout(Duration::from_millis(50)).is_err());
        drop(active);
        assert!(acquired_rx.recv_timeout(Duration::from_secs(2)).is_ok());
        assert!(normal_rx.recv_timeout(Duration::from_millis(50)).is_err());
        release_tx.send(()).unwrap();
        assert!(normal_rx.recv_timeout(Duration::from_secs(2)).is_ok());
        priority.join().unwrap();
    }

    #[test]
    fn import_batches_release_writer_and_pending_lock_preempts() {
        let temp = vault_manager_testkit::fixture::TestDir::new().unwrap();
        let paths = (0..3)
            .map(|index| {
                let path = temp.path().join(format!("batch-{index}.bin"));
                fs::write(&path, b"batch").unwrap();
                path
            })
            .collect::<Vec<_>>();
        let service = Arc::new(ManagerService::new());
        service
            .create_vault(temp.path(), "BatchLock", "correct horse battery staple")
            .unwrap();
        let (progress_tx, progress_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        let (lock_started_tx, lock_started_rx) = mpsc::channel();
        let (lock_done_tx, lock_done_rx) = mpsc::channel();
        let import_service = Arc::clone(&service);
        let import_paths = paths.clone();
        let import = std::thread::spawn(move || {
            let mut first_batch = true;
            import_service.import_files(
                &import_paths,
                [0; 16],
                ImportOptions {
                    commit_files: 1,
                    ..ImportOptions::default()
                },
                &mut |progress| {
                    if first_batch && progress.files_done == 1 {
                        first_batch = false;
                        progress_tx.send(()).unwrap();
                        release_rx.recv().unwrap();
                    }
                },
                &CancellationToken::default(),
            )
        });
        progress_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        let lock_service = Arc::clone(&service);
        let lock = std::thread::spawn(move || {
            lock_started_tx.send(()).unwrap();
            let result = lock_service.lock_vault();
            lock_done_tx.send(result).unwrap();
        });
        lock_started_rx
            .recv_timeout(Duration::from_secs(2))
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            let state = service
                .writer
                .state
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            if state.lock_waiting {
                break;
            }
            drop(state);
            assert!(Instant::now() < deadline, "lock request did not start");
            std::thread::yield_now();
        }
        release_tx.send(()).unwrap();
        lock_done_rx
            .recv_timeout(Duration::from_secs(5))
            .unwrap()
            .unwrap();
        assert!(matches!(import.join().unwrap(), Err(VaultError::Cancelled)));
        assert!(service.get_vault_status().locked);
        let vault_path = service.get_vault_status().path.unwrap();
        service
            .open_vault(vault_path, "correct horse battery staple")
            .unwrap();
        assert_eq!(service.get_vault_info().unwrap().asset_count, 1);
        lock.join().unwrap();
    }

    #[test]
    fn recovery_code_unlocks_and_resets_password() {
        let temp = vault_manager_testkit::fixture::TestDir::new().unwrap();
        let service = ManagerService::new();
        let password = "correct horse battery staple";
        service
            .create_vault(temp.path(), "Recovery", password)
            .unwrap();
        let vault_path = service.get_vault_status().path.unwrap();
        assert!(!service.has_recovery_slot().unwrap());

        let code = service.begin_recovery_setup(password).unwrap();
        service.commit_recovery_setup().unwrap();
        assert!(service.has_recovery_slot().unwrap());
        service.lock_vault().unwrap();

        assert!(matches!(
            service.open_vault_with_recovery(&vault_path, "not-a-code"),
            Err(VaultError::InvalidInput(_))
        ));
        service
            .open_vault_with_recovery(&vault_path, &code)
            .unwrap();
        service.reset_vault_password("new password").unwrap();
        service.lock_vault().unwrap();

        assert!(service.open_vault(&vault_path, password).is_err());
        service.open_vault(&vault_path, "new password").unwrap();
        service.lock_vault().unwrap();
        service
            .open_vault_with_recovery(&vault_path, &code)
            .unwrap();

        service.begin_recovery_setup("new password").unwrap();
        service.commit_recovery_setup().unwrap();
        service.lock_vault().unwrap();
        assert!(
            service
                .open_vault_with_recovery(&vault_path, &code)
                .is_err()
        );
    }

    #[test]
    fn verify_credential_accepts_password_and_recovery_without_session() {
        let temp = vault_manager_testkit::fixture::TestDir::new().unwrap();
        let service = ManagerService::new();
        let password = "correct horse battery staple";
        service
            .create_vault(temp.path(), "Verify", password)
            .unwrap();
        let vault_path = service.get_vault_status().path.unwrap();

        // 创建后会话已解锁：验证不因锁文件冲突而失败，也不影响现有会话。
        assert!(
            service
                .verify_credential(&vault_path, Some(password), None)
                .is_ok()
        );
        assert!(
            service
                .verify_credential(&vault_path, None, Some("wrong"))
                .is_err()
        );
        assert!(
            service
                .verify_credential(&vault_path, Some("wrong"), None)
                .is_err()
        );
        assert!(matches!(
            service.verify_credential(&vault_path, None, None),
            Err(VaultError::InvalidInput(_))
        ));
        assert!(!service.get_vault_status().locked);

        let code = service.begin_recovery_setup(password).unwrap();
        service.commit_recovery_setup().unwrap();
        service.lock_vault().unwrap();
        assert!(service.get_vault_status().locked);
        assert!(
            service
                .verify_credential(&vault_path, None, Some(&code))
                .is_ok()
        );
        assert!(
            service
                .verify_credential(&vault_path, Some(password), None)
                .is_ok()
        );
    }

    #[test]
    fn delete_vault_removes_directory_and_locks_current_session() {
        let temp = vault_manager_testkit::fixture::TestDir::new().unwrap();
        let service = ManagerService::new();
        let password = "correct horse battery staple";
        service
            .create_vault(temp.path(), "DeleteMe", password)
            .unwrap();
        let vault_path = service.get_vault_status().path.unwrap();
        assert!(vault_path.exists());

        // 删除当前已解锁的保险箱：需重输密码，删除后会话被锁定、目录被移除。
        assert!(
            service
                .delete_vault(&vault_path, None, Some("bad"))
                .is_err()
        );
        service
            .delete_vault(&vault_path, Some(password), None)
            .unwrap();
        assert!(!vault_path.exists());
        assert!(service.get_vault_status().locked);
        assert_eq!(service.get_vault_status().path, None);
    }

    #[test]
    fn delete_locked_vault_requires_credential_and_removes_directory() {
        let temp = vault_manager_testkit::fixture::TestDir::new().unwrap();
        let service = ManagerService::new();
        let password = "correct horse battery staple";
        service
            .create_vault(temp.path(), "DeleteLocked", password)
            .unwrap();
        let vault_path = service.get_vault_status().path.unwrap();
        service.lock_vault().unwrap();

        assert!(
            service
                .delete_vault(&vault_path, Some("wrong"), None)
                .is_err()
        );
        assert!(vault_path.exists());
        service
            .delete_vault(&vault_path, Some(password), None)
            .unwrap();
        assert!(!vault_path.exists());
    }

    #[test]
    fn rename_vault_updates_manifest_and_keeps_vault_id() {
        let temp = vault_manager_testkit::fixture::TestDir::new().unwrap();
        let service = ManagerService::new();
        let password = "correct horse battery staple";
        service
            .create_vault(temp.path(), "OldName", password)
            .unwrap();
        let vault_path = service.get_vault_status().path.unwrap();
        let vault_id = service.current_vault_id().unwrap();

        assert!(service.rename_vault("NewName").is_ok());
        assert_eq!(service.get_vault_info().unwrap().vault_name, "NewName");
        assert_eq!(service.current_vault_id().unwrap(), vault_id);
        assert_eq!(service.get_vault_status().path, Some(vault_path.clone()));
        service.lock_vault().unwrap();
        service.open_vault(&vault_path, password).unwrap();
        assert_eq!(service.get_vault_info().unwrap().vault_name, "NewName");

        assert!(service.rename_vault("Bad/Name").is_err());
    }

    #[test]
    fn rename_then_relocate_keeps_session_writable_at_new_path() {
        let temp = vault_manager_testkit::fixture::TestDir::new().unwrap();
        let service = ManagerService::new();
        let password = "correct horse battery staple";
        service
            .create_vault(temp.path(), "MoveMe", password)
            .unwrap();
        let old_path = service.get_vault_status().path.unwrap();
        let parent = old_path.parent().unwrap().to_path_buf();

        // 目录改名（释放锁 → 移动 → 新锁）后，会话仍可提交 Manifest（写入新路径）。
        let new_path = service.rename_vault_directory("Moved").unwrap();
        assert_eq!(new_path, parent.join("Moved.pvmvault"));
        assert_eq!(service.get_vault_status().path, Some(new_path.clone()));
        service.update_vault_settings(5, 1, 0).unwrap();
        service.lock_vault().unwrap();
        service.open_vault(&new_path, password).unwrap();
        assert_eq!(service.get_vault_info().unwrap().vault_name, "MoveMe");
        assert_eq!(service.get_vault_settings().unwrap().auto_lock_minutes, 5);
        assert!(!old_path.exists());

        // 目标路径已存在时拒绝，且会话不受影响。
        service.lock_vault().unwrap();
        std::fs::create_dir(parent.join("Taken.pvmvault")).unwrap();
        service.open_vault(&new_path, password).unwrap();
        assert!(matches!(
            service.rename_vault_directory("Taken"),
            Err(VaultError::ManagerTargetExists)
        ));
        assert_eq!(service.get_vault_status().path, Some(new_path.clone()));
    }

    #[test]
    fn unchanged_reading_progress_skips_manifest_generation_bump() {
        // ADR-0028：多窗口 30 秒周期保存依赖「未变化不写」避免空写放大。
        let temp = vault_manager_testkit::fixture::TestDir::new().unwrap();
        let service = ManagerService::new();
        let password = "correct horse battery staple";
        service
            .create_vault(temp.path(), "Progress", password)
            .unwrap();
        let source = temp.path().join("note.txt");
        std::fs::write(&source, b"hello progress").unwrap();
        let paths = vec![source];
        service
            .import_files(
                &paths,
                [0; 16],
                ImportOptions::default(),
                &mut |_| {},
                &CancellationToken::default(),
            )
            .unwrap();
        let assets = service
            .list_assets(&AssetQuery {
                limit: 10,
                ..AssetQuery::default()
            })
            .unwrap()
            .assets;
        let asset_id = assets.first().unwrap().asset_id;

        let progress = r#"{"v":1,"type":"text","chapter":0,"ratio":0.5}"#;
        service.save_reading_progress(&asset_id, progress).unwrap();
        let before = service.get_asset_detail(&asset_id).unwrap().progress;
        // 相同进度再次保存：不提交新一代 Manifest。
        service.save_reading_progress(&asset_id, progress).unwrap();
        let after = service.get_asset_detail(&asset_id).unwrap().progress;
        assert_eq!(before.as_str(), after.as_str());
        assert_eq!(before.as_str(), progress);
        // 新内容仍会提交。
        service
            .save_reading_progress(&asset_id, r#"{"v":1,"type":"text","chapter":1,"ratio":0}"#)
            .unwrap();
        assert_ne!(
            service
                .get_asset_detail(&asset_id)
                .unwrap()
                .progress
                .as_str(),
            progress
        );
    }
}
