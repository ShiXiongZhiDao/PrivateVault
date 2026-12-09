use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use secrecy::SecretString;
use vault_crypto::{ChunkContext, KdfParams, decrypt_chunk};
use vault_format::chunk_ciphertext_len;
use vault_security::Result;

use crate::{
    CancellationToken, DecryptPreflight, Progress, ProgressStage, preflight_decrypt_from_file,
};

pub fn verify_container(
    path: &Path,
    password: SecretString,
    confirmed_kdf: Option<KdfParams>,
    progress: impl FnMut(Progress),
    cancel: &CancellationToken,
) -> Result<()> {
    let source =
        vault_io::open_source_file(path.as_os_str()).map_err(vault_security::VaultError::from)?;
    verify_open_container(source, password, confirmed_kdf, progress, cancel)
}

pub fn verify_open_container(
    source: File,
    password: SecretString,
    confirmed_kdf: Option<KdfParams>,
    mut progress: impl FnMut(Progress),
    cancel: &CancellationToken,
) -> Result<()> {
    let mut preflight =
        preflight_decrypt_from_file(source, password, confirmed_kdf, &mut progress, cancel)?;
    crate::decrypt::verify_source_unchanged(&mut preflight)?;
    verify_preflight(&mut preflight, &mut progress, cancel)
}

pub fn verify_preflight(
    preflight: &mut DecryptPreflight,
    mut progress: impl FnMut(Progress),
    cancel: &CancellationToken,
) -> Result<()> {
    let context = ChunkContext {
        nonce_prefix: preflight.nonce_prefix(),
        file_id: *preflight.file_id(),
        header_digest: preflight.header_digest(),
    };
    let header_length = preflight.header_length() as u64;
    preflight
        .source_mut()
        .seek(SeekFrom::Start(header_length))
        .map_err(vault_security::VaultError::Io)?;
    let mut processed = 0u64;
    for index in 0..preflight.chunk_count() {
        cancel.check()?;
        let ciphertext_len = chunk_ciphertext_len(preflight.original_file_length(), index)?;
        let mut ciphertext = vec![0u8; ciphertext_len];
        preflight
            .source_mut()
            .read_exact(&mut ciphertext)
            .map_err(map_container_io)?;
        let plaintext = decrypt_chunk(preflight.chunk_key(), &context, index, &ciphertext)?;
        processed = processed
            .checked_add(plaintext.len() as u64)
            .ok_or(vault_security::VaultError::MalformedContainer)?;
        progress(Progress {
            stage: ProgressStage::Verifying,
            processed_bytes: processed,
            total_bytes: preflight.original_file_length(),
        });
    }
    cancel.check()?;
    Ok(())
}

fn map_container_io(error: std::io::Error) -> vault_security::VaultError {
    if error.kind() == std::io::ErrorKind::UnexpectedEof {
        vault_security::VaultError::MalformedContainer
    } else {
        vault_security::VaultError::from(error)
    }
}
