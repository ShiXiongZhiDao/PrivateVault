#![forbid(unsafe_code)]

use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use vault_crypto::random_hex;
use vault_engine::encrypt_stream;
use vault_io::{CleanupJournal, TempFile, safe_restore_filename};
use vault_manager_media::VaultReaderSource;
use vault_security::{CancellationToken, Result, VaultError};

use crate::session::VaultSession;
use crate::task::{ExportReport, SkippedFile, TaskProgress};

const EXPORT_BLOCK_SIZE: usize = 64 * 1024;

impl VaultSession {
    pub(crate) fn export_assets_plain(
        &self,
        asset_ids: &[[u8; 16]],
        destination: &Path,
        journal: &CleanupJournal,
        progress: &mut impl FnMut(TaskProgress),
        cancel: &CancellationToken,
    ) -> Result<ExportReport> {
        fs::create_dir_all(destination)?;
        let mut report = ExportReport::default();
        let files_total = asset_ids.len() as u64;
        let bytes_total = asset_ids
            .iter()
            .filter_map(|id| self.get_asset(id).ok())
            .map(|asset| asset.original_size)
            .sum();
        for asset_id in asset_ids {
            cancel.check()?;
            let asset = match self.get_asset(asset_id) {
                Ok(asset) => asset,
                Err(error) => {
                    report.skipped.push(SkippedFile {
                        path: PathBuf::new(),
                        reason: error.to_string(),
                    });
                    continue;
                }
            };
            if asset.deleted {
                report.skipped.push(SkippedFile {
                    path: PathBuf::new(),
                    reason: "asset is in Trash".to_owned(),
                });
                continue;
            }
            let filename = safe_restore_filename(&asset.name, &asset.asset_id);
            let target = destination.join(&filename);
            if target.exists() {
                report.skipped.push(SkippedFile {
                    path: target,
                    reason: "target already exists".to_owned(),
                });
                continue;
            }
            let reader = self.open_reader(&crate::search::hex_lower(&asset.object_id))?;
            let task_id = random_hex::<16>()?;
            let mut temp = TempFile::create(destination, journal, &task_id)?;
            let mut source = VaultReaderSource::new(reader);
            let copied = copy_plaintext_cancellable(
                &mut source,
                &mut temp,
                asset.original_size,
                cancel,
                &mut |done| {
                    progress(TaskProgress {
                        files_total,
                        files_done: report.exported,
                        bytes_total,
                        bytes_done: report.bytes + done,
                        current_file: Some(target.clone()),
                    });
                },
            )?;
            temp.sync()?;
            temp.publish(&target, cancel)?;
            report.exported += 1;
            report.bytes += copied;
            progress(TaskProgress {
                files_total,
                files_done: report.exported,
                bytes_total,
                bytes_done: report.bytes,
                current_file: None,
            });
        }
        Ok(report)
    }

    pub(crate) fn export_assets_pvlt(
        &self,
        asset_ids: &[[u8; 16]],
        password: secrecy::SecretString,
        destination: &Path,
        journal: &CleanupJournal,
        progress: &mut impl FnMut(TaskProgress),
        cancel: &CancellationToken,
    ) -> Result<ExportReport> {
        fs::create_dir_all(destination)?;
        let mut report = ExportReport::default();
        for asset_id in asset_ids {
            cancel.check()?;
            let asset = match self.get_asset(asset_id) {
                Ok(asset) => asset,
                Err(error) => {
                    report.skipped.push(SkippedFile {
                        path: PathBuf::new(),
                        reason: error.to_string(),
                    });
                    continue;
                }
            };
            if asset.deleted {
                report.skipped.push(SkippedFile {
                    path: PathBuf::new(),
                    reason: "asset is in Trash".to_owned(),
                });
                continue;
            }
            let reader = self.open_reader(&crate::search::hex_lower(&asset.object_id))?;
            let source = VaultReaderSource::new(reader);
            let task_id = random_hex::<16>()?;
            let result = encrypt_stream(
                source,
                &asset.name,
                asset.original_size,
                destination,
                password.clone(),
                journal,
                &task_id,
                |_| {},
                cancel,
            );
            match result {
                Ok(_) => {
                    report.exported += 1;
                    report.bytes += asset.original_size;
                }
                Err(error) => {
                    if error.category() == "cancelled" {
                        report.cancelled = true;
                        break;
                    }
                    report.skipped.push(SkippedFile {
                        path: destination.join(format!("{}.pvault", asset.name.as_str())),
                        reason: error.to_string(),
                    });
                }
            }
            progress(TaskProgress {
                files_total: asset_ids.len() as u64,
                files_done: report.exported,
                bytes_total: asset_ids
                    .iter()
                    .filter_map(|id| self.get_asset(id).ok())
                    .map(|asset| asset.original_size)
                    .sum(),
                bytes_done: report.bytes,
                current_file: None,
            });
        }
        Ok(report)
    }
}

fn copy_plaintext_cancellable(
    source: &mut impl Read,
    output: &mut impl Write,
    len: u64,
    cancel: &CancellationToken,
    progress: &mut impl FnMut(u64),
) -> Result<u64> {
    let mut copied = 0u64;
    let mut buffer = vec![0u8; EXPORT_BLOCK_SIZE];
    while copied < len {
        cancel.check()?;
        let remaining = len - copied;
        let read_len = remaining.min(buffer.len() as u64) as usize;
        let count = read_cancellable(source, &mut buffer[..read_len], cancel)?;
        cancel.check()?;
        if count == 0 {
            break;
        }

        let mut written = 0usize;
        while written < count {
            cancel.check()?;
            let amount = write_cancellable(output, &buffer[written..count], cancel)?;
            if amount == 0 {
                return Err(VaultError::Io(io::Error::new(
                    io::ErrorKind::WriteZero,
                    "plaintext export write made no progress",
                )));
            }
            written += amount;
            cancel.check()?;
        }

        copied = copied
            .checked_add(count as u64)
            .ok_or(VaultError::ManagerLimit)?;
        progress(copied);
    }
    cancel.check()?;
    if copied != len {
        return Err(VaultError::ManagerCorrupt);
    }
    Ok(copied)
}

fn read_cancellable(
    source: &mut impl Read,
    buffer: &mut [u8],
    cancel: &CancellationToken,
) -> Result<usize> {
    loop {
        cancel.check()?;
        match source.read(buffer) {
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            result => {
                cancel.check()?;
                return Ok(result?);
            }
        }
    }
}

fn write_cancellable(
    output: &mut impl Write,
    buffer: &[u8],
    cancel: &CancellationToken,
) -> Result<usize> {
    loop {
        cancel.check()?;
        match output.write(buffer) {
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            result => {
                cancel.check()?;
                return Ok(result?);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use std::io::Cursor;

    struct CancelAfterRead {
        cancel: CancellationToken,
        first: bool,
    }

    impl Read for CancelAfterRead {
        fn read(&mut self, output: &mut [u8]) -> io::Result<usize> {
            if self.first {
                self.first = false;
                output[0] = 1;
                self.cancel.cancel();
                Ok(1)
            } else {
                Ok(0)
            }
        }
    }

    #[test]
    fn plaintext_copy_is_exact() {
        let cancel = CancellationToken::default();
        let mut output = Vec::new();
        let copied = copy_plaintext_cancellable(
            &mut Cursor::new(b"plaintext".to_vec()),
            &mut output,
            9,
            &cancel,
            &mut |_| {},
        )
        .unwrap();
        assert_eq!(copied, 9);
        assert_eq!(output, b"plaintext");
    }

    #[test]
    fn plaintext_copy_stops_at_the_next_read_boundary() {
        let cancel = CancellationToken::default();
        let source_cancel = cancel.clone();
        let mut source = CancelAfterRead {
            cancel: source_cancel,
            first: true,
        };
        let mut output = Vec::new();
        let error = copy_plaintext_cancellable(&mut source, &mut output, 1, &cancel, &mut |_| {})
            .unwrap_err();
        assert_eq!(error.category(), "cancelled");
        assert!(output.is_empty());
    }
}
