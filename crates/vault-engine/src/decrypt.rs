use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use secrecy::zeroize::Zeroizing;
use secrecy::{ExposeSecret, SecretString};
use vault_crypto::{
    ALGORITHM_SUITE_ID, ChunkContext, FORMAT_VERSION, KdfParams, Subkeys, decrypt_chunk,
    decrypt_metadata, derive_kek, derive_subkeys, metadata_aad, sha256, unwrap_dek,
    verify_hmac_sha256, wrap_aad,
};
use vault_format::{
    FOOTER_LEN, Header, Metadata, expected_container_length, inspect_container, parse_footer,
    parse_header,
};
use vault_io::{CleanupJournal, TempFile, ensure_available, safe_restore_filename};
use vault_security::{Result, VaultError};

use crate::{CancellationToken, Progress, ProgressStage};

pub struct DecryptPreflight {
    source: File,
    header: Header,
    footer: vault_format::Footer,
    authenticated_header: Vec<u8>,
    authenticated_footer: [u8; FOOTER_LEN],
    subkeys: Subkeys,
    metadata: Metadata,
}

impl DecryptPreflight {
    pub fn filename(&self) -> String {
        safe_restore_filename(&self.metadata.original_filename, &self.header.file_id)
    }

    pub fn original_file_length(&self) -> u64 {
        self.metadata.original_file_length
    }

    pub fn file_id(&self) -> &[u8; 16] {
        &self.header.file_id
    }

    pub fn kdf_params(&self) -> KdfParams {
        self.header.params
    }

    pub(crate) fn source_mut(&mut self) -> &mut File {
        &mut self.source
    }

    pub(crate) fn nonce_prefix(&self) -> [u8; 16] {
        self.header.nonce_prefix
    }

    pub(crate) fn header_digest(&self) -> [u8; 32] {
        self.footer.header_digest
    }

    pub(crate) fn header_length(&self) -> usize {
        self.header.length as usize
    }

    pub(crate) fn chunk_count(&self) -> u64 {
        self.footer.chunk_count
    }

    pub(crate) fn chunk_key(&self) -> &[u8; 32] {
        self.subkeys.chunk()
    }
}

pub fn preflight_decrypt(
    path: &Path,
    password: SecretString,
    confirmed_kdf: Option<KdfParams>,
    progress: impl FnMut(Progress),
    cancel: &CancellationToken,
) -> Result<DecryptPreflight> {
    cancel.check()?;
    let source = vault_io::open_source_file(path.as_os_str()).map_err(VaultError::from)?;
    preflight_decrypt_from_file(source, password, confirmed_kdf, progress, cancel)
}

pub fn preflight_decrypt_from_file(
    mut source: File,
    password: SecretString,
    confirmed_kdf: Option<KdfParams>,
    mut progress: impl FnMut(Progress),
    cancel: &CancellationToken,
) -> Result<DecryptPreflight> {
    cancel.check()?;
    let report = inspect_container(&mut source)?;
    progress(Progress {
        stage: ProgressStage::Authenticating,
        processed_bytes: 0,
        total_bytes: report.total_plaintext_length,
    });

    source.seek(SeekFrom::Start(0)).map_err(VaultError::from)?;
    let mut header_bytes = vec![0u8; report.header_length];
    source
        .read_exact(&mut header_bytes)
        .map_err(map_container_io)?;
    let header = parse_header(&header_bytes)?;
    source
        .seek(SeekFrom::Start(report.container_length - FOOTER_LEN as u64))
        .map_err(VaultError::from)?;
    let mut footer_bytes = [0u8; FOOTER_LEN];
    source
        .read_exact(&mut footer_bytes)
        .map_err(map_container_io)?;
    let footer = parse_footer(&footer_bytes)?;
    if header.params.is_above_default() && confirmed_kdf != Some(header.params) {
        return Err(VaultError::KdfConfirmationRequired);
    }

    let kek = derive_kek(password, header.params, &header.salt)?;
    cancel.check()?;
    let wrap = wrap_aad(
        FORMAT_VERSION,
        ALGORITHM_SUITE_ID,
        1,
        header.params,
        &header.salt,
        &header.file_id,
    );
    let wrapped = vault_crypto::WrappedDek {
        nonce: header.wrap_nonce,
        ciphertext: Zeroizing::new(header.wrapped_dek),
    };
    let dek = unwrap_dek(kek.expose_secret(), &wrapped, &wrap)?;
    let subkeys = derive_subkeys(dek.expose_secret())?;

    verify_hmac_sha256(
        subkeys.header(),
        &header_bytes[..header.length as usize - 32],
        &header.header_mac,
    )?;
    let metadata_aad = metadata_aad(
        FORMAT_VERSION,
        ALGORITHM_SUITE_ID,
        &header.file_id,
        &header_bytes[..178],
    )?;
    let metadata_plaintext = decrypt_metadata(
        subkeys.metadata(),
        &header.metadata_nonce,
        &metadata_aad,
        &header.metadata_ciphertext,
    )?;
    let metadata = Metadata::parse(&metadata_plaintext)?;

    verify_hmac_sha256(subkeys.footer(), &footer_bytes[..60], &footer.mac)?;
    if sha256(&header_bytes) != footer.header_digest {
        return Err(VaultError::PasswordOrIntegrityFailure);
    }
    if metadata.original_file_length != footer.total_plaintext_length
        || expected_container_length(
            header.length as usize,
            footer.total_plaintext_length,
            footer.chunk_count,
        )? != report.container_length
    {
        return Err(VaultError::MalformedContainer);
    }
    cancel.check()?;
    progress(Progress {
        stage: ProgressStage::Authenticating,
        processed_bytes: report.total_plaintext_length,
        total_bytes: report.total_plaintext_length,
    });

    Ok(DecryptPreflight {
        source,
        header,
        footer,
        authenticated_header: header_bytes,
        authenticated_footer: footer_bytes,
        subkeys,
        metadata,
    })
}

pub struct PvltReader {
    preflight: DecryptPreflight,
    filename: String,
    plaintext_len: u64,
    context: ChunkContext,
    next_chunk: u64,
    processed_bytes: u64,
    buffer: Zeroizing<Vec<u8>>,
    buffer_offset: usize,
    eof_verified: bool,
    failed: bool,
    progress: Box<dyn FnMut(Progress) + 'static>,
    cancel: CancellationToken,
}

impl PvltReader {
    pub fn open(
        path: &Path,
        password: SecretString,
        confirmed_kdf: Option<KdfParams>,
        mut progress: impl FnMut(Progress) + 'static,
        cancel: &CancellationToken,
    ) -> Result<Self> {
        let preflight = preflight_decrypt(path, password, confirmed_kdf, &mut progress, cancel)?;
        Self::from_preflight(preflight, Box::new(progress), cancel.clone())
    }

    pub fn filename(&self) -> &str {
        &self.filename
    }

    pub fn plaintext_len(&self) -> u64 {
        self.plaintext_len
    }

    pub fn source_state(&self) -> Result<(u64, SystemTime)> {
        let metadata = self.preflight.source.metadata()?;
        Ok((metadata.len(), metadata.modified()?))
    }

    pub fn verify_source_unchanged(&self, before: (u64, SystemTime)) -> Result<()> {
        let after = self.source_state()?;
        if before != after {
            return Err(VaultError::InvalidInput("source changed during import"));
        }
        Ok(())
    }

    fn from_preflight(
        mut preflight: DecryptPreflight,
        progress: Box<dyn FnMut(Progress) + 'static>,
        cancel: CancellationToken,
    ) -> Result<Self> {
        cancel.check()?;
        let filename = preflight.filename();
        let plaintext_len = preflight.metadata.original_file_length;
        let context = ChunkContext {
            nonce_prefix: preflight.header.nonce_prefix,
            file_id: preflight.header.file_id,
            header_digest: preflight.footer.header_digest,
        };
        preflight
            .source
            .seek(SeekFrom::Start(preflight.header.length as u64))
            .map_err(VaultError::from)?;
        Ok(Self {
            preflight,
            filename,
            plaintext_len,
            context,
            next_chunk: 0,
            processed_bytes: 0,
            buffer: Zeroizing::new(Vec::new()),
            buffer_offset: 0,
            eof_verified: false,
            failed: false,
            progress,
            cancel,
        })
    }

    fn read_chunk(&mut self) -> Result<()> {
        self.cancel.check()?;
        let ciphertext_len =
            vault_format::chunk_ciphertext_len(self.plaintext_len, self.next_chunk)?;
        let mut ciphertext = vec![0u8; ciphertext_len];
        self.preflight
            .source
            .read_exact(&mut ciphertext)
            .map_err(map_container_io)?;
        let plaintext = decrypt_chunk(
            self.preflight.subkeys.chunk(),
            &self.context,
            self.next_chunk,
            &ciphertext,
        )?;
        self.processed_bytes = self
            .processed_bytes
            .checked_add(plaintext.len() as u64)
            .ok_or(VaultError::MalformedContainer)?;
        (self.progress)(Progress {
            stage: ProgressStage::Decrypting,
            processed_bytes: self.processed_bytes,
            total_bytes: self.plaintext_len,
        });
        self.buffer = plaintext;
        self.buffer_offset = 0;
        self.next_chunk += 1;
        Ok(())
    }
}

impl std::io::Read for PvltReader {
    fn read(&mut self, output: &mut [u8]) -> std::io::Result<usize> {
        if output.is_empty() {
            return Ok(0);
        }
        if self.failed {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "PVLT stream previously failed",
            ));
        }
        match self.read_into(output) {
            Ok(count) => Ok(count),
            Err(error) => {
                self.failed = true;
                Err(stream_error(error))
            }
        }
    }
}

impl PvltReader {
    fn read_into(&mut self, output: &mut [u8]) -> Result<usize> {
        if self.buffer_offset == self.buffer.len() {
            if self.next_chunk == self.preflight.footer.chunk_count {
                if !self.eof_verified {
                    self.cancel.check()?;
                    verify_source_unchanged(&mut self.preflight)?;
                    self.eof_verified = true;
                }
                return Ok(0);
            }
            self.read_chunk()?;
        }
        let count = output.len().min(self.buffer.len() - self.buffer_offset);
        output[..count]
            .copy_from_slice(&self.buffer[self.buffer_offset..self.buffer_offset + count]);
        self.buffer_offset += count;
        Ok(count)
    }
}

fn stream_error(error: VaultError) -> std::io::Error {
    match error {
        VaultError::Cancelled => std::io::Error::new(
            std::io::ErrorKind::Interrupted,
            VaultError::Cancelled.to_string(),
        ),
        VaultError::PasswordOrIntegrityFailure => std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            VaultError::PasswordOrIntegrityFailure.to_string(),
        ),
        VaultError::MalformedContainer => std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            VaultError::MalformedContainer.to_string(),
        ),
        other => std::io::Error::other(other.to_string()),
    }
}

pub fn decrypt_filename(preflight: &DecryptPreflight) -> String {
    preflight.filename()
}

pub fn decrypt_file(
    preflight: DecryptPreflight,
    output_directory: &Path,
    journal: &CleanupJournal,
    task_id: &str,
    progress: impl FnMut(Progress),
    cancel: &CancellationToken,
) -> Result<PathBuf> {
    decrypt_file_as(
        preflight,
        output_directory,
        None,
        journal,
        task_id,
        progress,
        cancel,
    )
}

pub fn decrypt_file_as(
    mut preflight: DecryptPreflight,
    output_directory: &Path,
    restore_filename: Option<String>,
    journal: &CleanupJournal,
    task_id: &str,
    mut progress: impl FnMut(Progress),
    cancel: &CancellationToken,
) -> Result<PathBuf> {
    cancel.check()?;
    let filename = restore_filename
        .as_deref()
        .map(|name| vault_io::safe_restore_filename(name, preflight.file_id()))
        .unwrap_or_else(|| preflight.filename());
    let target = output_directory.join(filename);
    if target.exists() {
        return Err(VaultError::AlreadyExists);
    }
    ensure_available(output_directory, preflight.footer.total_plaintext_length)?;
    let mut temp = TempFile::create(output_directory, journal, task_id)?;
    verify_source_unchanged(&mut preflight)?;

    let context = ChunkContext {
        nonce_prefix: preflight.header.nonce_prefix,
        file_id: preflight.header.file_id,
        header_digest: preflight.footer.header_digest,
    };
    preflight
        .source
        .seek(SeekFrom::Start(preflight.header.length as u64))
        .map_err(VaultError::from)?;
    let mut processed = 0u64;
    for index in 0..preflight.footer.chunk_count {
        cancel.check()?;
        let ciphertext_len =
            vault_format::chunk_ciphertext_len(preflight.footer.total_plaintext_length, index)?;
        let mut ciphertext = vec![0u8; ciphertext_len];
        preflight
            .source
            .read_exact(&mut ciphertext)
            .map_err(map_container_io)?;
        let plaintext = decrypt_chunk(preflight.subkeys.chunk(), &context, index, &ciphertext)?;
        std::io::Write::write_all(&mut temp, &plaintext).map_err(VaultError::from)?;
        processed = processed
            .checked_add(plaintext.len() as u64)
            .ok_or(VaultError::MalformedContainer)?;
        progress(Progress {
            stage: ProgressStage::Decrypting,
            processed_bytes: processed,
            total_bytes: preflight.footer.total_plaintext_length,
        });
    }
    cancel.check()?;
    progress(Progress {
        stage: ProgressStage::Publishing,
        processed_bytes: processed,
        total_bytes: processed,
    });
    verify_source_unchanged(&mut preflight)?;
    temp.publish(&target, cancel)?;
    Ok(target)
}

pub(crate) fn verify_source_unchanged(preflight: &mut DecryptPreflight) -> Result<()> {
    preflight
        .source
        .seek(SeekFrom::Start(0))
        .map_err(VaultError::from)?;
    let mut header = vec![0u8; preflight.authenticated_header.len()];
    preflight
        .source
        .read_exact(&mut header)
        .map_err(map_container_io)?;
    if header != preflight.authenticated_header {
        return Err(VaultError::PasswordOrIntegrityFailure);
    }
    let length = preflight
        .source
        .seek(SeekFrom::End(0))
        .map_err(VaultError::from)?;
    let footer_start = length
        .checked_sub(FOOTER_LEN as u64)
        .ok_or(VaultError::MalformedContainer)?;
    preflight
        .source
        .seek(SeekFrom::Start(footer_start))
        .map_err(VaultError::from)?;
    let mut footer = [0u8; FOOTER_LEN];
    preflight
        .source
        .read_exact(&mut footer)
        .map_err(map_container_io)?;
    if footer != preflight.authenticated_footer {
        return Err(VaultError::PasswordOrIntegrityFailure);
    }
    Ok(())
}

fn map_container_io(error: std::io::Error) -> VaultError {
    if error.kind() == std::io::ErrorKind::UnexpectedEof {
        VaultError::MalformedContainer
    } else {
        VaultError::Io(error)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used, clippy::unwrap_used)]

    use super::*;
    use std::fs;

    #[test]
    fn reader_verifies_authenticated_source_at_eof() {
        let directory = std::env::temp_dir().join(format!(
            "pvlt-reader-eof-{}",
            vault_crypto::random_hex::<16>().unwrap()
        ));
        fs::create_dir(&directory).unwrap();
        let journal = CleanupJournal::open(directory.join("cleanup.journal")).unwrap();
        let cancel = CancellationToken::default();
        let plaintext = b"authenticated plaintext";
        let container = crate::encrypt_stream(
            std::io::Cursor::new(plaintext),
            "eof.bin",
            plaintext.len() as u64,
            &directory,
            SecretString::from("Eof🔐"),
            &journal,
            "eof",
            |_| {},
            &cancel,
        )
        .unwrap();
        let preflight = preflight_decrypt(
            &container,
            SecretString::from("Eof🔐"),
            None,
            |_| {},
            &cancel,
        )
        .unwrap();
        let mut reader = PvltReader::from_preflight(preflight, Box::new(|_| {}), cancel).unwrap();
        reader.preflight.authenticated_header[0] ^= 1;
        let mut plaintext = Vec::new();
        std::io::Read::read_to_end(&mut reader, &mut plaintext).unwrap_err();
        assert!(plaintext.starts_with(b"authenticated plaintext"));
        drop(reader);
        fs::remove_dir_all(directory).unwrap();
    }
}
