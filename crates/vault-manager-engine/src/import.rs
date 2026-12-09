#![forbid(unsafe_code)]

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

use sha2::{Digest, Sha256};
use vault_crypto::random_array;
use vault_engine::PvltReader;
use vault_manager_format::{Asset, constants::ZERO_ID, object_file_len};
use vault_manager_media::VaultReaderSource;
use vault_security::{CancellationToken, Result, VaultError};
use zeroize::Zeroizing;

use crate::search::hex_lower;
use crate::session::VaultSession;
use crate::task::{ImportReport, SkippedFile, TaskProgress};

const BLOCK_SIZE: u32 = 1024 * 1024;
const COMMIT_FILES: u64 = 4096;
const COMMIT_BYTES: u64 = 1024 * 1024 * 1024;
const IMPORT_MANIFEST_COPIES: u64 = 3;
const IMPORT_ASSET_MANIFEST_BUDGET: u64 = 4 * 1024;
const IMPORT_FOLDER_MANIFEST_BUDGET: u64 = 4 * 1024;
const IMPORT_TEMP_BUDGET: u64 = 16 * 1024 * 1024;
const IMPORT_THUMBNAIL_BUDGET: u64 = 1024 * 1024 + 105;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ImportOptions {
    pub commit_files: u64,
    pub commit_bytes: u64,
    pub skip_duplicates: bool,
}

impl Default for ImportOptions {
    fn default() -> Self {
        Self {
            commit_files: COMMIT_FILES,
            commit_bytes: COMMIT_BYTES,
            skip_duplicates: false,
        }
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ImportPreflight {
    pub files_total: u64,
    pub bytes_total: u64,
    pub duplicate_groups: Vec<ImportDuplicateGroup>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ImportDuplicateGroup {
    pub hash: String,
    pub name: String,
    pub size: u64,
    pub paths: Vec<PathBuf>,
    pub existing_asset_ids: Vec<[u8; 16]>,
}

#[derive(Clone, Debug)]
struct SourceFile {
    path: PathBuf,
    size: u64,
}

#[derive(Clone, Copy, Debug)]
struct SourceState {
    size: u64,
    modified: SystemTime,
}

impl SourceState {
    fn read(file: &fs::File) -> Result<Self> {
        let metadata = file.metadata()?;
        Ok(Self {
            size: metadata.len(),
            modified: metadata.modified()?,
        })
    }
}

fn verify_source_unchanged(file: &fs::File, before: SourceState) -> Result<()> {
    let after = SourceState::read(file)?;
    if before.size != after.size || before.modified != after.modified {
        return Err(VaultError::InvalidInput("source changed during import"));
    }
    Ok(())
}

#[derive(Default)]
struct ImportDedup {
    imported_hashes: HashSet<[u8; 32]>,
    existing_by_size: HashMap<u64, HashMap<[u8; 32], Vec<[u8; 16]>>>,
}

impl ImportDedup {
    fn is_duplicate(&mut self, session: &VaultSession, size: u64, hash: [u8; 32]) -> Result<bool> {
        if self.imported_hashes.contains(&hash) {
            return Ok(true);
        }
        let existing = match self.existing_by_size.entry(size) {
            std::collections::hash_map::Entry::Occupied(entry) => entry.into_mut(),
            std::collections::hash_map::Entry::Vacant(entry) => {
                entry.insert(session.existing_hashes_by_size(size)?)
            }
        };
        Ok(existing.contains_key(&hash))
    }

    fn record_imported(&mut self, hash: [u8; 32]) {
        self.imported_hashes.insert(hash);
    }
}

impl VaultSession {
    pub(crate) fn import_files(
        &mut self,
        paths: &[PathBuf],
        folder_id: [u8; 16],
        options: ImportOptions,
        progress: &mut impl FnMut(TaskProgress),
        cancel: &CancellationToken,
        mut batch_boundary: impl FnMut(&mut VaultSession) -> Result<()>,
    ) -> Result<ImportReport> {
        self.ensure_import_folder(folder_id)?;
        let (sources, _, directories_total) = collect_source_files(paths);
        let space_sources = if options.skip_duplicates {
            let mut space_dedup = ImportDedup::default();
            let mut filtered = Vec::new();
            for source in &sources {
                let hash = hash_source_file(&source.path, cancel)?;
                if space_dedup.is_duplicate(self, source.size, hash)? {
                    continue;
                }
                space_dedup.record_imported(hash);
                filtered.push(source.clone());
            }
            filtered
        } else {
            sources.clone()
        };
        self.ensure_import_space(&space_sources, directories_total)?;
        let files_total = sources.len() as u64;
        let bytes_total = sources
            .iter()
            .fold(0u64, |total, source| total.saturating_add(source.size));
        let mut report = ImportReport::default();
        let mut pending_files = 0u64;
        let mut pending_bytes = 0u64;
        let mut dirty = false;
        let mut dedup = ImportDedup::default();
        progress(TaskProgress {
            files_total,
            files_done: 0,
            bytes_total,
            bytes_done: 0,
            current_file: None,
        });
        for path in paths {
            if cancel.is_cancelled() {
                report.cancelled = true;
                break;
            }
            let metadata = match fs::symlink_metadata(path) {
                Ok(metadata) => metadata,
                Err(error) => {
                    report.skipped.push(SkippedFile {
                        path: path.clone(),
                        reason: error.to_string(),
                    });
                    continue;
                }
            };
            if is_reparse(&metadata) || is_system_junk(path) {
                report.skipped.push(SkippedFile {
                    path: path.clone(),
                    reason: "symbolic link or system file skipped".to_owned(),
                });
                continue;
            }
            let result = if metadata.is_dir() {
                self.import_folder(
                    path,
                    folder_id,
                    options,
                    progress,
                    cancel,
                    &mut report,
                    &mut pending_files,
                    &mut pending_bytes,
                    &mut dedup,
                    files_total,
                    bytes_total,
                    &mut batch_boundary,
                )
            } else {
                self.import_file(
                    path,
                    folder_id,
                    options,
                    progress,
                    cancel,
                    &mut report,
                    &mut pending_files,
                    &mut pending_bytes,
                    &mut dedup,
                    files_total,
                    bytes_total,
                )
            };
            if let Err(error) = result {
                if error.category() == "cancelled" {
                    report.cancelled = true;
                    break;
                }
                report.skipped.push(SkippedFile {
                    path: path.clone(),
                    reason: error.to_string(),
                });
            } else {
                dirty = true;
            }
            if pending_files >= options.commit_files || pending_bytes >= options.commit_bytes {
                self.commit(|manifest| manifest.touch(crate::lifecycle::unix_now()))?;
                pending_files = 0;
                pending_bytes = 0;
                dirty = false;
                batch_boundary(self)?;
            }
        }
        if dirty {
            self.commit(|manifest| manifest.touch(crate::lifecycle::unix_now()))?;
        }
        Ok(report)
    }

    pub(crate) fn preflight_import(&self, paths: &[PathBuf]) -> Result<ImportPreflight> {
        let (sources, _, _) = collect_source_files(paths);
        let files_total = sources.len() as u64;
        let bytes_total = sources
            .iter()
            .fold(0u64, |total, source| total.saturating_add(source.size));
        let mut grouped = BTreeMap::new();
        for source in sources {
            let hash = hash_source_file(&source.path, &CancellationToken::default())?;
            let group = grouped
                .entry((source.size, hash))
                .or_insert_with(|| (source.path.clone(), Vec::new()));
            group.1.push(source.path);
        }
        let duplicate_groups = self.duplicate_groups(grouped)?;
        Ok(ImportPreflight {
            files_total,
            bytes_total,
            duplicate_groups,
        })
    }

    /// 把「(大小, 明文哈希) → 路径组」整理成重复组：同组多于一个文件（本次选择内重复），
    /// 或与保险箱内未删除资产内容相同（`existing_hashes_by_size`）。
    /// 文件预检与容器预检共用，避免两处判定口径分叉。
    fn duplicate_groups(
        &self,
        grouped: BTreeMap<(u64, [u8; 32]), (PathBuf, Vec<PathBuf>)>,
    ) -> Result<Vec<ImportDuplicateGroup>> {
        let mut existing_by_size = HashMap::new();
        for size in grouped
            .keys()
            .map(|(size, _)| *size)
            .collect::<HashSet<_>>()
        {
            existing_by_size.insert(size, self.existing_hashes_by_size(size)?);
        }
        Ok(grouped
            .into_iter()
            .filter_map(|((size, hash), (name, paths))| {
                let existing_asset_ids = existing_by_size
                    .get(&size)
                    .and_then(|hashes| hashes.get(&hash))
                    .cloned()
                    .unwrap_or_default();
                (paths.len() > 1 || !existing_asset_ids.is_empty()).then(|| ImportDuplicateGroup {
                    hash: hex_lower(&hash),
                    name: name
                        .file_name()
                        .and_then(|name| name.to_str())
                        .unwrap_or("file")
                        .to_owned(),
                    size,
                    paths,
                    existing_asset_ids,
                })
            })
            .collect())
    }

    /// ADR-0036：批量导入 `.pvault` 容器。整批共用一个密码，逐文件独立成败。
    /// `skip_duplicates` 为真时，明文哈希与保险箱内现有资产或本批次较早容器相同的容器
    /// 会被跳过并记入报告（决策 4 修订）。
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn import_pvlt_paths(
        &mut self,
        paths: &[PathBuf],
        password: secrecy::SecretString,
        folder_id: [u8; 16],
        skip_duplicates: bool,
        progress: &mut impl FnMut(TaskProgress),
        cancel: &CancellationToken,
        mut batch_boundary: impl FnMut(&mut VaultSession) -> Result<()>,
    ) -> Result<ImportReport> {
        if paths.is_empty() {
            // 空批次没有可导入的对象，直接拒绝，避免产生「完成但 0 个文件」的假任务。
            return Err(VaultError::InvalidInput("empty batch"));
        }
        self.ensure_import_folder(folder_id)?;
        let files_total = paths.len() as u64;
        let mut report = ImportReport::default();
        let mut dedup = ImportDedup::default();
        progress(TaskProgress {
            files_total,
            files_done: 0,
            bytes_total: 0,
            bytes_done: 0,
            current_file: None,
        });
        for (index, path) in paths.iter().enumerate() {
            if cancel.is_cancelled() {
                report.cancelled = true;
                break;
            }
            let done_before = index as u64;
            let result = self.import_pvlt_file(
                path,
                &password,
                folder_id,
                skip_duplicates,
                &mut dedup,
                progress,
                cancel,
                files_total,
                done_before,
                &mut report,
            );
            match result {
                Ok(true) => {
                    // 每个容器导入后立即落盘，避免大批次长时间不提交而留下孤儿对象。
                    self.commit(|manifest| manifest.touch(crate::lifecycle::unix_now()))?;
                    batch_boundary(self)?;
                }
                // Ok(false) 表示该容器被判为重复而跳过，不需要提交。
                Ok(false) => {}
                Err(error) if error.category() == "cancelled" => {
                    report.cancelled = true;
                    break;
                }
                Err(error) => {
                    // 密码错误/容器损坏只影响该文件，其余继续（ADR-0036 决策 3）。
                    report.skipped.push(SkippedFile {
                        path: path.clone(),
                        reason: error.to_string(),
                    });
                    progress(TaskProgress {
                        files_total,
                        files_done: done_before,
                        bytes_total: 0,
                        bytes_done: report.bytes,
                        current_file: None,
                    });
                }
            }
        }
        progress(TaskProgress {
            files_total,
            files_done: report.imported + report.skipped.len() as u64,
            bytes_total: 0,
            bytes_done: report.bytes,
            current_file: None,
        });
        Ok(report)
    }

    /// ADR-0036 决策 4 修订：容器导入前预检。按解密后的明文 SHA-256 判定重复，
    /// 与「导入文件」的去重语义一致（见 `ImportPreflight`）。
    ///
    /// 预检只是建议性的：单个容器打不开（密码错误、损坏）不连带整批失败，
    /// 它不参与分组、也不计入字节总量，交由导入任务逐容器回报原因。
    pub(crate) fn preflight_import_pvlt(
        &self,
        paths: &[PathBuf],
        password: &secrecy::SecretString,
        cancel: &CancellationToken,
    ) -> Result<ImportPreflight> {
        let mut grouped: BTreeMap<(u64, [u8; 32]), (PathBuf, Vec<PathBuf>)> = BTreeMap::new();
        let mut bytes_total = 0u64;
        for path in paths {
            cancel.check()?;
            let mut reader = match PvltReader::open(path, password.clone(), None, |_| {}, cancel) {
                Ok(reader) => reader,
                Err(error) if error.category() == "cancelled" => return Err(error),
                Err(_) => continue,
            };
            let size = reader.plaintext_len();
            let hash = match hash_reader(CancelReader::new(&mut reader, cancel.clone())) {
                Ok(hash) => hash,
                Err(error) if error.category() == "cancelled" => return Err(error),
                Err(_) => continue,
            };
            bytes_total = bytes_total.saturating_add(size);
            let group = grouped
                .entry((size, hash))
                .or_insert_with(|| (path.clone(), Vec::new()));
            group.1.push(path.clone());
        }
        let duplicate_groups = self.duplicate_groups(grouped)?;
        Ok(ImportPreflight {
            files_total: paths.len() as u64,
            bytes_total,
            duplicate_groups,
        })
    }

    /// 撤销「已写入但尚未提交到清单」的对象。
    ///
    /// 这些对象没有任何清单条目引用，删除失败只会留下孤儿文件（由孤儿扫描发现并清理），
    /// 因此不把错误向上抛出——否则会把「已判定重复、跳过」的容器改写成 I/O 失败。
    fn discard_uncommitted_object(&self, object_id: &[u8; 16]) {
        let _ = self.store.delete_object(&hex_lower(object_id));
    }

    /// 导入单个容器。返回 `Ok(true)` 表示已导入并计入报告，
    /// `Ok(false)` 表示明文与保险箱内已有资产或本批较早容器重复且开启了跳过，未产生资产。
    #[allow(clippy::too_many_arguments)]
    fn import_pvlt_file(
        &mut self,
        path: &Path,
        password: &secrecy::SecretString,
        folder_id: [u8; 16],
        skip_duplicates: bool,
        dedup: &mut ImportDedup,
        progress: &mut impl FnMut(TaskProgress),
        cancel: &CancellationToken,
        files_total: u64,
        done_before: u64,
        report: &mut ImportReport,
    ) -> Result<bool> {
        let reader = PvltReader::open(path, password.clone(), None, |_| {}, cancel)?;
        let source_before = reader.source_state()?;
        let name = reader.filename().to_owned();
        let size = reader.plaintext_len();
        self.ensure_import_space(
            &[SourceFile {
                path: path.to_path_buf(),
                size,
            }],
            0,
        )?;
        let asset_id = random_array::<16>()?;
        let object_id = random_array::<16>()?;
        progress(TaskProgress {
            files_total,
            files_done: done_before,
            bytes_total: 0,
            bytes_done: report.bytes,
            current_file: Some(path.to_path_buf()),
        });
        // 明文只能在解密过程中得到，因此在写入对象时同步计算哈希：
        // 写完后若判定重复，删除刚写入的对象并记为跳过（单次解密的代价）。
        let hasher = Arc::new(std::sync::Mutex::new(Sha256::new()));
        let write_result = self.write_object(
            &hex_lower(&object_id),
            BLOCK_SIZE,
            size,
            PvltImportReader {
                reader,
                cancel: cancel.clone(),
                before: source_before,
                verified: false,
                hasher: Arc::clone(&hasher),
            },
        );
        if let Err(error) = write_result {
            self.discard_uncommitted_object(&object_id);
            return Err(map_write_error(error));
        }
        let hash: [u8; 32] = {
            let mut state = hasher.lock().unwrap_or_else(|error| error.into_inner());
            std::mem::replace(&mut *state, Sha256::new())
                .finalize()
                .into()
        };
        if skip_duplicates && dedup.is_duplicate(self, size, hash)? {
            self.discard_uncommitted_object(&object_id);
            report.skipped.push(SkippedFile {
                path: path.to_path_buf(),
                reason: "duplicate".to_owned(),
            });
            progress(TaskProgress {
                files_total,
                files_done: done_before,
                bytes_total: 0,
                bytes_done: report.bytes,
                current_file: None,
            });
            return Ok(false);
        }
        dedup.record_imported(hash);
        let mime = mime_for_name(&name);
        self.manifest.assets.push(Asset {
            asset_id,
            name: Zeroizing::new(safe_display_name(&name, &asset_id)),
            original_size: size,
            mime: Zeroizing::new(mime.to_owned()),
            folder_id,
            tag_ids: Vec::new(),
            favorite: false,
            imported_at: crate::lifecycle::unix_now(),
            object_id,
            thumb_id: ZERO_ID,
            deleted: false,
            deleted_at: 0,
            trash_group: ZERO_ID,
            progress: Zeroizing::new(String::new()),
            progress_at: 0,
        });
        report.imported += 1;
        report.bytes = report.bytes.saturating_add(size);
        progress(TaskProgress {
            files_total,
            files_done: done_before + 1,
            bytes_total: 0,
            bytes_done: report.bytes,
            current_file: None,
        });
        Ok(true)
    }

    #[allow(clippy::too_many_arguments)]
    fn import_file(
        &mut self,
        path: &Path,
        folder_id: [u8; 16],
        options: ImportOptions,
        progress: &mut impl FnMut(TaskProgress),
        cancel: &CancellationToken,
        report: &mut ImportReport,
        pending_files: &mut u64,
        pending_bytes: &mut u64,
        dedup: &mut ImportDedup,
        files_total: u64,
        bytes_total: u64,
    ) -> Result<()> {
        let mut file = vault_io::open_source_file(path.as_os_str())?;
        let metadata = file.metadata()?;
        if !metadata.is_file() {
            return Err(VaultError::InvalidInput("source is not a regular file"));
        }
        let before_write = SourceState::read(&file)?;
        let size = before_write.size;
        let source_hash = if options.skip_duplicates {
            let before = file.metadata()?;
            let hash = hash_reader(CancelReader::new(&mut file, cancel.clone()))
                .map_err(map_write_error)?;
            let after = file.metadata()?;
            if before.len() != after.len() || before.modified()? != after.modified()? {
                return Err(VaultError::InvalidInput(
                    "source changed during duplicate check",
                ));
            }
            if dedup.is_duplicate(self, size, hash)? {
                report.skipped.push(SkippedFile {
                    path: path.to_path_buf(),
                    reason: "duplicate".to_owned(),
                });
                progress(TaskProgress {
                    files_total,
                    files_done: (report.imported + report.skipped.len() as u64).min(files_total),
                    bytes_total,
                    bytes_done: report.bytes,
                    current_file: None,
                });
                return Ok(());
            }
            file.seek(SeekFrom::Start(0))?;
            Some(hash)
        } else {
            None
        };
        let asset_id = random_array::<16>()?;
        let object_id = random_array::<16>()?;
        let raw_name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("file");
        let name = safe_display_name(raw_name, &asset_id);
        progress(TaskProgress {
            files_total,
            files_done: (report.imported + report.skipped.len() as u64).min(files_total),
            bytes_total,
            bytes_done: report.bytes,
            current_file: Some(path.to_path_buf()),
        });
        let write_result = self
            .write_object(
                &hex_lower(&object_id),
                BLOCK_SIZE,
                size,
                CancelReader::new(&mut file, cancel.clone()),
            )
            .map_err(map_write_error);
        if let Err(error) = write_result {
            let _ = self.store.delete_object(&hex_lower(&object_id));
            return Err(error);
        }
        if let Err(error) = verify_source_unchanged(&file, before_write) {
            let _ = self.store.delete_object(&hex_lower(&object_id));
            return Err(error);
        }
        self.manifest.assets.push(Asset {
            asset_id,
            name: Zeroizing::new(name),
            original_size: size,
            mime: Zeroizing::new(mime_for_name(raw_name).to_owned()),
            folder_id,
            tag_ids: Vec::new(),
            favorite: false,
            imported_at: crate::lifecycle::unix_now(),
            object_id,
            thumb_id: ZERO_ID,
            deleted: false,
            deleted_at: 0,
            trash_group: ZERO_ID,
            progress: Zeroizing::new(String::new()),
            progress_at: 0,
        });
        if let Some(hash) = source_hash {
            dedup.record_imported(hash);
        }
        report.imported += 1;
        report.bytes += size;
        *pending_files += 1;
        *pending_bytes += size;
        progress(TaskProgress {
            files_total,
            files_done: (report.imported + report.skipped.len() as u64).min(files_total),
            bytes_total,
            bytes_done: report.bytes,
            current_file: None,
        });
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn import_folder(
        &mut self,
        path: &Path,
        destination_folder_id: [u8; 16],
        options: ImportOptions,
        progress: &mut impl FnMut(TaskProgress),
        cancel: &CancellationToken,
        report: &mut ImportReport,
        pending_files: &mut u64,
        pending_bytes: &mut u64,
        dedup: &mut ImportDedup,
        files_total: u64,
        bytes_total: u64,
        batch_boundary: &mut impl FnMut(&mut VaultSession) -> Result<()>,
    ) -> Result<()> {
        let metadata = fs::symlink_metadata(path)?;
        if !metadata.is_dir() || is_reparse(&metadata) {
            return Err(VaultError::InvalidInput(
                "source is not a regular directory",
            ));
        }
        let mut entries: Vec<PathBuf> = fs::read_dir(path)?
            .map(|entry| entry.map(|entry| entry.path()))
            .collect::<std::io::Result<Vec<_>>>()?;
        entries.sort();
        for entry in entries {
            if cancel.is_cancelled() {
                return Err(VaultError::Cancelled);
            }
            let metadata = match fs::symlink_metadata(&entry) {
                Ok(metadata) => metadata,
                Err(error) => {
                    report.skipped.push(SkippedFile {
                        path: entry,
                        reason: error.to_string(),
                    });
                    continue;
                }
            };
            if is_reparse(&metadata) || is_system_junk(&entry) {
                report.skipped.push(SkippedFile {
                    path: entry,
                    reason: "symbolic link or system file skipped".to_owned(),
                });
                continue;
            }
            if metadata.is_dir() {
                if self.folder_depth(destination_folder_id)? >= 256 {
                    report.skipped.push(SkippedFile {
                        path: entry,
                        reason: "folder depth limit exceeded".to_owned(),
                    });
                    continue;
                }
                let name = entry
                    .file_name()
                    .and_then(|name| name.to_str())
                    .unwrap_or("folder");
                let child_id = self.create_folder_in_manifest(destination_folder_id, name)?;
                self.commit(|manifest| manifest.touch(crate::lifecycle::unix_now()))?;
                batch_boundary(self)?;
                self.import_folder(
                    &entry,
                    child_id,
                    options,
                    progress,
                    cancel,
                    report,
                    pending_files,
                    pending_bytes,
                    dedup,
                    files_total,
                    bytes_total,
                    batch_boundary,
                )?;
            } else if metadata.is_file()
                && let Err(error) = self.import_file(
                    &entry,
                    destination_folder_id,
                    options,
                    progress,
                    cancel,
                    report,
                    pending_files,
                    pending_bytes,
                    dedup,
                    files_total,
                    bytes_total,
                )
            {
                if error.category() == "cancelled" {
                    return Err(error);
                }
                report.skipped.push(SkippedFile {
                    path: entry,
                    reason: error.to_string(),
                });
            }
            if *pending_files >= options.commit_files || *pending_bytes >= options.commit_bytes {
                self.commit(|manifest| manifest.touch(crate::lifecycle::unix_now()))?;
                *pending_files = 0;
                *pending_bytes = 0;
                batch_boundary(self)?;
            }
        }
        Ok(())
    }

    fn create_folder_in_manifest(&mut self, parent_id: [u8; 16], name: &str) -> Result<[u8; 16]> {
        let id = random_array::<16>()?;
        self.manifest.folders.push(vault_manager_format::Folder {
            id,
            parent_id,
            name: Zeroizing::new(safe_display_name(name, &id)),
            sort_order: self.manifest.folders.len() as u32,
            deleted: false,
            deleted_at: 0,
            trash_group: ZERO_ID,
        });
        Ok(id)
    }

    fn ensure_import_folder(&self, folder_id: [u8; 16]) -> Result<()> {
        if folder_id == ZERO_ID
            || self
                .manifest
                .folders
                .iter()
                .any(|folder| folder.id == folder_id && !folder.deleted)
        {
            Ok(())
        } else {
            Err(VaultError::ManagerCorrupt)
        }
    }

    fn ensure_import_space(&self, sources: &[SourceFile], directories_total: u64) -> Result<()> {
        if sources.is_empty() && directories_total == 0 {
            return Ok(());
        }
        let manifest_len = vault_manager_format::encode_manifest(&self.manifest)
            .map_err(crate::lifecycle::format_error)?
            .len() as u64;
        let required = import_space_required(sources, directories_total, manifest_len)?;
        vault_io::ensure_available(self.store.layout().root(), required)
    }
}

fn import_space_required(
    sources: &[SourceFile],
    directories_total: u64,
    manifest_len: u64,
) -> Result<u64> {
    let files_total = u64::try_from(sources.len()).map_err(|_| VaultError::ResourceExhausted)?;
    let mut required = manifest_len
        .checked_mul(IMPORT_MANIFEST_COPIES)
        .ok_or(VaultError::ResourceExhausted)?;
    let manifest_growth = files_total
        .checked_mul(IMPORT_ASSET_MANIFEST_BUDGET)
        .and_then(|value| {
            directories_total
                .checked_mul(IMPORT_FOLDER_MANIFEST_BUDGET)
                .and_then(|folder| value.checked_add(folder))
        })
        .ok_or(VaultError::ResourceExhausted)?;
    required = required
        .checked_add(
            manifest_growth
                .checked_mul(IMPORT_MANIFEST_COPIES)
                .ok_or(VaultError::ResourceExhausted)?,
        )
        .and_then(|value| value.checked_add(IMPORT_TEMP_BUDGET))
        .ok_or(VaultError::ResourceExhausted)?;
    for source in sources {
        required = required
            .checked_add(
                object_file_len(source.size, BLOCK_SIZE).map_err(crate::lifecycle::format_error)?,
            )
            .ok_or(VaultError::ResourceExhausted)?;
        if source_supports_thumbnail(&source.path) {
            required = required
                .checked_add(IMPORT_THUMBNAIL_BUDGET)
                .ok_or(VaultError::ResourceExhausted)?;
        }
    }
    Ok(required)
}

fn source_supports_thumbnail(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
        return false;
    };
    let Some((_, extension)) = name.rsplit_once('.') else {
        return false;
    };
    matches!(
        extension.to_ascii_lowercase().as_str(),
        "jpg" | "jpeg" | "png" | "webp" | "gif" | "bmp" | "epub" | "cbz"
    )
}

impl VaultSession {
    fn existing_hashes_by_size(&self, size: u64) -> Result<HashMap<[u8; 32], Vec<[u8; 16]>>> {
        let mut hashes = HashMap::new();
        for asset in self
            .manifest
            .assets
            .iter()
            .filter(|asset| !asset.deleted && asset.original_size == size)
        {
            let reader = self.open_reader(&hex_lower(&asset.object_id))?;
            let hash = hash_reader(VaultReaderSource::new(reader))?;
            hashes
                .entry(hash)
                .or_insert_with(Vec::new)
                .push(asset.asset_id);
        }
        for asset_ids in hashes.values_mut() {
            asset_ids.sort_unstable();
            asset_ids.dedup();
        }
        Ok(hashes)
    }
}

fn hash_source_file(path: &Path, cancel: &CancellationToken) -> Result<[u8; 32]> {
    let file = vault_io::open_source_file(path.as_os_str())?;
    let metadata = file.metadata()?;
    if !metadata.is_file() {
        return Err(VaultError::InvalidInput("source is not a regular file"));
    }
    hash_reader(CancelReader::new(file, cancel.clone())).map_err(map_write_error)
}

fn hash_reader(mut reader: impl Read) -> Result<[u8; 32]> {
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; BLOCK_SIZE as usize];
    loop {
        let count = reader.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        hasher.update(&buffer[..count]);
    }
    Ok(hasher.finalize().into())
}

fn collect_source_files(paths: &[PathBuf]) -> (Vec<SourceFile>, Vec<SkippedFile>, u64) {
    let mut files = Vec::new();
    let mut skipped = Vec::new();
    let mut directories_total = 0u64;
    for path in paths {
        collect_source_path(path, 0, &mut files, &mut skipped, &mut directories_total);
    }
    files.sort_by(|left, right| left.path.cmp(&right.path));
    (files, skipped, directories_total)
}

fn collect_source_path(
    path: &Path,
    depth: usize,
    files: &mut Vec<SourceFile>,
    skipped: &mut Vec<SkippedFile>,
    directories_total: &mut u64,
) {
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) => {
            skipped.push(SkippedFile {
                path: path.to_path_buf(),
                reason: error.to_string(),
            });
            return;
        }
    };
    if is_reparse(&metadata) || is_system_junk(path) {
        skipped.push(SkippedFile {
            path: path.to_path_buf(),
            reason: "symbolic link or system file skipped".to_owned(),
        });
        return;
    }
    if metadata.is_dir() {
        *directories_total = directories_total.saturating_add(1);
        if depth >= 256 {
            skipped.push(SkippedFile {
                path: path.to_path_buf(),
                reason: "folder depth limit exceeded".to_owned(),
            });
            return;
        }
        let mut entries = match fs::read_dir(path) {
            Ok(entries) => match entries
                .map(|entry| entry.map(|entry| entry.path()))
                .collect::<std::io::Result<Vec<_>>>()
            {
                Ok(entries) => entries,
                Err(error) => {
                    skipped.push(SkippedFile {
                        path: path.to_path_buf(),
                        reason: error.to_string(),
                    });
                    return;
                }
            },
            Err(error) => {
                skipped.push(SkippedFile {
                    path: path.to_path_buf(),
                    reason: error.to_string(),
                });
                return;
            }
        };
        entries.sort();
        for entry in entries {
            collect_source_path(&entry, depth + 1, files, skipped, directories_total);
        }
    } else if metadata.is_file() {
        files.push(SourceFile {
            path: path.to_path_buf(),
            size: metadata.len(),
        });
    }
}

struct CancelReader<R> {
    inner: R,
    cancel: CancellationToken,
}

impl<R> CancelReader<R> {
    fn new(inner: R, cancel: CancellationToken) -> Self {
        Self { inner, cancel }
    }
}

impl<R: Read> Read for CancelReader<R> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let count = self.inner.read(buffer)?;
        self.cancel
            .check()
            .map_err(|error| io::Error::new(io::ErrorKind::Interrupted, error.to_string()))?;
        Ok(count)
    }
}

struct PvltImportReader {
    reader: PvltReader,
    cancel: CancellationToken,
    before: (u64, std::time::SystemTime),
    verified: bool,
    /// 导入的同时累积明文 SHA-256，用于去重判定（避免二次解密）。
    hasher: Arc<std::sync::Mutex<Sha256>>,
}

impl Read for PvltImportReader {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let count = self.reader.read(buffer)?;
        if count == 0 && !self.verified {
            self.reader
                .verify_source_unchanged(self.before)
                .map_err(|error| io::Error::new(io::ErrorKind::InvalidInput, error.to_string()))?;
            self.verified = true;
        }
        if count > 0 {
            // 与 `import_pvlt_file` 收尾读哈希的容错一致：锁中毒（此前已 panic）时仍取出内部值，
            // 不能让哈希静默缺失——否则去重会误判为「不重复」。
            self.hasher
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .update(&buffer[..count]);
        }
        self.cancel
            .check()
            .map_err(|error| io::Error::new(io::ErrorKind::Interrupted, error.to_string()))?;
        Ok(count)
    }
}

fn mime_for_name(name: &str) -> &'static str {
    let extension = name
        .rsplit_once('.')
        .map(|(_, extension)| extension.to_ascii_lowercase())
        .unwrap_or_default();
    match extension.as_str() {
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "bmp" => "image/bmp",
        "txt" | "md" => "text/plain",
        "epub" => "application/epub+zip",
        "cbz" => "application/vnd.comicbook+zip",
        "pdf" => "application/pdf",
        "mp4" | "m4v" => "video/mp4",
        "webm" => "video/webm",
        "mkv" => "video/x-matroska",
        "mp3" => "audio/mpeg",
        "aac" => "audio/aac",
        "flac" => "audio/flac",
        "wav" => "audio/wav",
        "ogg" => "audio/ogg",
        "zip" => "application/zip",
        "rar" => "application/vnd.rar",
        "7z" => "application/x-7z-compressed",
        _ => "application/octet-stream",
    }
}

fn safe_display_name(name: &str, fallback_id: &[u8; 16]) -> String {
    if name.is_empty() || name == "." || name == ".." {
        return format!("file-{}", hex_lower(fallback_id));
    }
    name.to_owned()
}

fn map_write_error(error: VaultError) -> VaultError {
    if let VaultError::Io(source) = &error {
        if source.kind() == io::ErrorKind::Interrupted {
            return VaultError::Cancelled;
        }
        if source.kind() == io::ErrorKind::InvalidInput {
            return VaultError::InvalidInput("source changed during import");
        }
    }
    error
}

fn is_reparse(metadata: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        metadata.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        metadata.file_type().is_symlink()
    }
}

fn is_system_junk(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
        return false;
    };
    matches!(
        name.to_ascii_lowercase().as_str(),
        "desktop.ini" | "thumbs.db" | ".ds_store" | "ehthumbs.db" | "icon\r"
    )
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    struct CancellingSource {
        cancel: CancellationToken,
        first: bool,
    }

    impl Read for CancellingSource {
        fn read(&mut self, _output: &mut [u8]) -> io::Result<usize> {
            if self.first {
                self.first = false;
                self.cancel.cancel();
            }
            Ok(1)
        }
    }

    #[test]
    fn cancel_reader_interrupts_the_stream() {
        let cancel = CancellationToken::default();
        let mut reader = CancelReader::new(
            CancellingSource {
                cancel: cancel.clone(),
                first: true,
            },
            cancel,
        );
        let mut output = [0u8; 1];
        let error = reader.read(&mut output).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::Interrupted);
    }

    #[test]
    fn source_state_rejects_size_and_mtime_changes() {
        let temp = vault_manager_testkit::fixture::TestDir::new().unwrap();
        let path = temp.path().join("source.bin");
        fs::write(&path, b"before").unwrap();
        let file = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(&path)
            .unwrap();
        let before = SourceState::read(&file).unwrap();
        fs::write(&path, b"after-longer").unwrap();
        assert!(verify_source_unchanged(&file, before).is_err());

        fs::write(&path, b"before").unwrap();
        let before = SourceState::read(&file).unwrap();
        fs::write(&path, b"after!").unwrap();
        let times =
            fs::FileTimes::new().set_modified(before.modified + std::time::Duration::from_secs(2));
        file.set_times(times).unwrap();
        assert!(verify_source_unchanged(&file, before).is_err());
    }

    #[test]
    fn import_space_budget_includes_objects_manifest_and_thumbnails() {
        let sources = [SourceFile {
            path: PathBuf::from("photo.jpg"),
            size: 1024,
        }];
        let required = import_space_required(&sources, 2, 100).unwrap();
        let manifest_growth = IMPORT_ASSET_MANIFEST_BUDGET + 2 * IMPORT_FOLDER_MANIFEST_BUDGET;
        let expected = 100 * IMPORT_MANIFEST_COPIES
            + manifest_growth * IMPORT_MANIFEST_COPIES
            + IMPORT_TEMP_BUDGET
            + object_file_len(1024, BLOCK_SIZE).unwrap()
            + IMPORT_THUMBNAIL_BUDGET;
        assert_eq!(required, expected);
        assert!(
            import_space_required(
                &[SourceFile {
                    path: PathBuf::from("huge.bin"),
                    size: u64::MAX,
                }],
                0,
                0,
            )
            .is_err()
        );
    }
}
