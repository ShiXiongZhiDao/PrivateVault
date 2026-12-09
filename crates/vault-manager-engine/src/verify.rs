#![forbid(unsafe_code)]

use vault_manager_format::constants::{PVMH_MAX_LEN, PVMH_MIN_LEN};
use vault_manager_store::{GenerationKind, VaultStore};
use vault_security::{CancellationToken, Result, VaultError};

use crate::search::hex_lower;
use crate::session::VaultSession;
use crate::task::TaskProgress;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum VerifyMode {
    Structure,
    Manifest,
    Full,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VerificationIssue {
    pub kind: &'static str,
    pub id: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VerificationReport {
    pub mode: VerifyMode,
    pub checked_objects: usize,
    pub checked_thumbnails: usize,
    pub issues: Vec<VerificationIssue>,
}

impl VaultSession {
    pub(crate) fn verify(
        &self,
        mode: VerifyMode,
        cancel: &CancellationToken,
        progress: &mut impl FnMut(TaskProgress),
    ) -> Result<VerificationReport> {
        if mode == VerifyMode::Structure {
            return Err(VaultError::InvalidInput(
                "structure verification needs no session",
            ));
        }
        let mut report = VerificationReport {
            mode,
            checked_objects: 0,
            checked_thumbnails: 0,
            issues: Vec::new(),
        };
        let files_total = self.manifest.assets.len()
            + self
                .manifest
                .assets
                .iter()
                .filter(|asset| asset.thumb_id != [0; 16])
                .count();
        let bytes_total = if mode == VerifyMode::Full {
            self.manifest
                .assets
                .iter()
                .map(|asset| asset.original_size)
                .sum()
        } else {
            0
        };
        let mut files_done = 0usize;
        let mut bytes_done = 0u64;
        progress(TaskProgress {
            files_total: files_total as u64,
            files_done: 0,
            bytes_total,
            bytes_done: 0,
            current_file: None,
        });
        for asset in &self.manifest.assets {
            cancel.check()?;
            let object_id = hex_lower(&asset.object_id);
            match self.open_reader(&object_id) {
                Ok(reader) => {
                    report.checked_objects += 1;
                    if mode == VerifyMode::Full {
                        if let Err(error) = reader.verify_with_cancel(cancel) {
                            if error.category() == "cancelled" {
                                return Err(error);
                            }
                            report.issues.push(VerificationIssue {
                                kind: if error.category() == "corrupt" {
                                    "object_authentication"
                                } else {
                                    "object_read"
                                },
                                id: object_id.clone(),
                            });
                        } else {
                            bytes_done = bytes_done.saturating_add(asset.original_size);
                        }
                        progress(TaskProgress {
                            files_total: files_total as u64,
                            files_done: files_done as u64,
                            bytes_total,
                            bytes_done,
                            current_file: Some(object_id.clone().into()),
                        });
                    }
                }
                Err(_) => report.issues.push(VerificationIssue {
                    kind: "object_missing_or_invalid",
                    id: object_id.clone(),
                }),
            }
            files_done += 1;
            progress(TaskProgress {
                files_total: files_total as u64,
                files_done: files_done as u64,
                bytes_total,
                bytes_done,
                current_file: None,
            });
            if asset.thumb_id != [0; 16] {
                cancel.check()?;
                report.checked_thumbnails += 1;
                if let Err(error) = self.read_thumbnail_record(asset) {
                    report.issues.push(VerificationIssue {
                        kind: if error.category() == "corrupt" {
                            "thumbnail_authentication"
                        } else {
                            "thumbnail_missing"
                        },
                        id: hex_lower(&asset.thumb_id),
                    });
                }
                files_done += 1;
                progress(TaskProgress {
                    files_total: files_total as u64,
                    files_done: files_done as u64,
                    bytes_total,
                    bytes_done,
                    current_file: None,
                });
            }
        }
        Ok(report)
    }
}

pub(crate) fn verify_structure(store: &VaultStore) -> Result<VerificationReport> {
    let header_generation = store.latest_generation(GenerationKind::Header)?;
    let manifest_generation = store.latest_generation(GenerationKind::Manifest)?;
    let header = store.read_header(header_generation)?;
    let manifest = store.read_manifest(manifest_generation)?;
    let mut issues = Vec::new();
    // PVMH v2 头长度随凭据槽数量变化（1 槽 168、2 槽 270）；
    // 旧实现硬编码 v1 的 134，会把所有 v2 保险箱误报为 header_length。
    if !(PVMH_MIN_LEN..=PVMH_MAX_LEN).contains(&header.len()) {
        issues.push(VerificationIssue {
            kind: "header_length",
            id: header_generation.to_string(),
        });
    }
    if manifest.len() < 80 {
        issues.push(VerificationIssue {
            kind: "manifest_length",
            id: manifest_generation.to_string(),
        });
    }
    let objects = store.list_object_ids()?;
    let thumbnails = store.list_thumbnail_ids()?;
    Ok(VerificationReport {
        mode: VerifyMode::Structure,
        checked_objects: objects.len(),
        checked_thumbnails: thumbnails.len(),
        issues,
    })
}
