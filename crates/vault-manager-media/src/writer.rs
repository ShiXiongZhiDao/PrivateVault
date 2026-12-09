#![forbid(unsafe_code)]

use std::io::{self, Read};

use vault_crypto::random_array;
use vault_manager_format::{
    FormatError, ObjectFooter, ObjectHeader, block_plaintext_len, encrypt_chunk_with_key,
    object_file_len,
};
use vault_manager_store::VaultStore;
use vault_security::{Result, VaultError};
use zeroize::Zeroizing;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ObjectWriteSummary {
    pub object_id: [u8; 16],
    pub plaintext_len: u64,
    pub file_len: u64,
    pub block_size: u32,
}

pub fn write_vault_object<R: Read>(
    store: &VaultStore,
    vmk: &[u8; 32],
    vault_id: [u8; 16],
    object_id: &str,
    block_size: u32,
    expected_plaintext_len: u64,
    source: R,
) -> Result<ObjectWriteSummary> {
    let object_id_bytes = parse_object_id(object_id)?;
    let dek = Zeroizing::new(random_array::<32>()?);
    let nonce_prefix = random_array::<16>()?;
    let wrap_nonce = random_array::<24>()?;
    let header = ObjectHeader::create(
        vmk,
        vault_id,
        object_id_bytes,
        block_size,
        expected_plaintext_len,
        &dek,
        nonce_prefix,
        wrap_nonce,
    )
    .map_err(map_format_error)?;
    let header_digest = header.digest().map_err(map_format_error)?;
    let footer = ObjectFooter::create(
        &dek,
        header_digest,
        header.block_count,
        header.plaintext_len,
    )
    .map_err(map_format_error)?;
    let chunk_key = vault_manager_format::derive_chunk_key(&dek).map_err(map_format_error)?;
    let file_len = object_file_len(expected_plaintext_len, block_size).map_err(map_format_error)?;
    let reader = Pvo1Reader {
        source,
        header: header.clone(),
        header_digest,
        chunk_key,
        expected_plaintext_len,
        plaintext_read: 0,
        next_block: 0,
        pending: Vec::new(),
        pending_pos: 0,
        header_pending: Some(header.encode().map_err(map_format_error)?),
        footer_pending: Some(footer.encode().map_err(map_format_error)?),
        source_checked: false,
    };
    store.publish_object_stream(object_id, file_len, reader)?;
    Ok(ObjectWriteSummary {
        object_id: object_id_bytes,
        plaintext_len: expected_plaintext_len,
        file_len,
        block_size,
    })
}

struct Pvo1Reader<R> {
    source: R,
    header: ObjectHeader,
    header_digest: [u8; 32],
    chunk_key: Zeroizing<[u8; 32]>,
    expected_plaintext_len: u64,
    plaintext_read: u64,
    next_block: u64,
    pending: Vec<u8>,
    pending_pos: usize,
    header_pending: Option<Vec<u8>>,
    footer_pending: Option<Vec<u8>>,
    source_checked: bool,
}

impl<R: Read> Pvo1Reader<R> {
    fn fill_pending(&mut self) -> io::Result<bool> {
        if let Some(header) = self.header_pending.take() {
            self.pending = header;
            self.pending_pos = 0;
            return Ok(true);
        }
        if self.next_block < self.header.block_count {
            let index = self.next_block;
            let block_len =
                block_plaintext_len(self.header.plaintext_len, self.header.block_size, index)
                    .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
            let mut plaintext = Zeroizing::new(vec![0u8; block_len]);
            read_exact_source(&mut self.source, &mut plaintext)?;
            self.plaintext_read = self
                .plaintext_read
                .checked_add(block_len as u64)
                .ok_or_else(|| {
                    io::Error::new(io::ErrorKind::InvalidData, "plaintext length overflow")
                })?;
            let ciphertext = encrypt_chunk_with_key(
                &self.chunk_key,
                &self.header,
                &self.header_digest,
                index,
                &plaintext,
            )
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
            self.next_block += 1;
            self.pending = ciphertext;
            self.pending_pos = 0;
            return Ok(true);
        }
        if !self.source_checked {
            let mut extra = [0u8; 1];
            match self.source.read(&mut extra) {
                Ok(0) => self.source_checked = true,
                Ok(_) => {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "source is longer than the declared plaintext length",
                    ));
                }
                Err(error) => return Err(error),
            }
        }
        if self.plaintext_read != self.expected_plaintext_len {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "source is shorter than the declared plaintext length",
            ));
        }
        if let Some(footer) = self.footer_pending.take() {
            self.pending = footer;
            self.pending_pos = 0;
            return Ok(true);
        }
        Ok(false)
    }
}

impl<R: Read> Read for Pvo1Reader<R> {
    fn read(&mut self, output: &mut [u8]) -> io::Result<usize> {
        if output.is_empty() {
            return Ok(0);
        }
        loop {
            if self.pending_pos < self.pending.len() {
                let count = (self.pending.len() - self.pending_pos).min(output.len());
                output[..count]
                    .copy_from_slice(&self.pending[self.pending_pos..self.pending_pos + count]);
                self.pending_pos += count;
                return Ok(count);
            }
            if !self.fill_pending()? {
                return Ok(0);
            }
        }
    }
}

fn read_exact_source<R: Read>(source: &mut R, buffer: &mut [u8]) -> io::Result<()> {
    let mut filled = 0usize;
    while filled < buffer.len() {
        let count = source.read(&mut buffer[filled..])?;
        if count == 0 {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "source ended inside a PVO1 block",
            ));
        }
        filled += count;
    }
    Ok(())
}

fn parse_object_id(value: &str) -> Result<[u8; 16]> {
    if value.len() != 32
        || !value
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
    {
        return Err(VaultError::ManagerPathNotAllowed);
    }
    let mut output = [0u8; 16];
    for (index, byte) in output.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&value[index * 2..index * 2 + 2], 16)
            .map_err(|_| VaultError::ManagerPathNotAllowed)?;
    }
    Ok(output)
}

fn map_format_error(error: FormatError) -> VaultError {
    match error {
        FormatError::AuthenticationFailed => VaultError::ManagerCorrupt,
        FormatError::InvalidPassword => VaultError::InvalidInput("invalid password"),
        FormatError::InvalidRecoveryCode => VaultError::InvalidInput("invalid recovery code"),
        FormatError::HeaderMacFailed => VaultError::ManagerCorrupt,
        FormatError::UnsupportedFormat | FormatError::UnsupportedKdfParameters => {
            VaultError::ManagerUnsupported
        }
        FormatError::ResourceExhausted | FormatError::LimitExceeded(_) => VaultError::ManagerLimit,
        FormatError::Malformed(_) | FormatError::CryptographicOperationFailed => {
            VaultError::ManagerCorrupt
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use std::io::Cursor;
    use std::sync::Arc;

    use vault_manager_format::constants::PVO1_BLOCK_1_MIB;
    use vault_manager_store::create_vault;

    use super::*;
    use crate::{BlockCache, VaultReader};

    #[test]
    fn streamed_object_roundtrips_and_rejects_bad_lengths() {
        let temp = vault_manager_testkit::fixture::TestDir::new().unwrap();
        let layout = create_vault(temp.path(), "Writer", |_| {
            Ok((b"header".to_vec(), b"manifest".to_vec()))
        })
        .unwrap();
        let store = VaultStore::open(layout.root()).unwrap();
        let plaintext: Vec<u8> = (0..PVO1_BLOCK_1_MIB as usize * 2 + 17)
            .map(|index| (index % 251) as u8)
            .collect();
        let object_id = "44444444444444444444444444444444";
        let summary = write_vault_object(
            &store,
            &[0x11; 32],
            [0x22; 16],
            object_id,
            PVO1_BLOCK_1_MIB,
            plaintext.len() as u64,
            Cursor::new(&plaintext),
        )
        .unwrap();
        assert_eq!(summary.plaintext_len, plaintext.len() as u64);
        let reader = VaultReader::open(
            &store,
            &[0x11; 32],
            object_id,
            Arc::new(BlockCache::new(256 * 1024 * 1024, 4)),
        )
        .unwrap();
        assert_eq!(
            &*reader.read_range(0, plaintext.len() as u64).unwrap(),
            &plaintext
        );
        reader.verify().unwrap();

        assert!(
            write_vault_object(
                &store,
                &[0x11; 32],
                [0x22; 16],
                "55555555555555555555555555555555",
                PVO1_BLOCK_1_MIB,
                10,
                Cursor::new(&b"short"[..]),
            )
            .is_err()
        );
        assert!(
            write_vault_object(
                &store,
                &[0x11; 32],
                [0x22; 16],
                "66666666666666666666666666666666",
                PVO1_BLOCK_1_MIB,
                2,
                Cursor::new(&b"longer"[..]),
            )
            .is_err()
        );
        assert!(
            !store
                .object_path("55555555555555555555555555555555")
                .unwrap()
                .exists()
        );
        assert!(
            !store
                .object_path("66666666666666666666666666666666")
                .unwrap()
                .exists()
        );
    }
}
