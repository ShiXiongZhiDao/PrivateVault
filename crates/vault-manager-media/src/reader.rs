#![forbid(unsafe_code)]

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::sync::Arc;
use std::sync::Mutex;
#[cfg(test)]
use std::sync::atomic::AtomicUsize;
use std::sync::atomic::{AtomicBool, Ordering};

use secrecy::ExposeSecret;
use vault_manager_format::{
    FormatError, ObjectFooter, ObjectHeader, block_plaintext_len, decrypt_chunk_with_key,
    derive_chunk_key, object_file_len,
};
use vault_manager_store::VaultStore;
use vault_security::{CancellationToken, Result, VaultError};
use zeroize::Zeroizing;

use crate::cache::BlockCache;

const PVO1_HEADER_LEN: u64 = 180;
const PVO1_FOOTER_LEN: u64 = 92;

pub struct VaultReader {
    file: Mutex<File>,
    header: ObjectHeader,
    header_digest: [u8; 32],
    chunk_key: Zeroizing<[u8; 32]>,
    cache: Arc<BlockCache>,
    invalidated: AtomicBool,
    #[cfg(test)]
    decryptions: AtomicUsize,
}

impl std::fmt::Debug for VaultReader {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("VaultReader")
            .field("object_id", &self.header.object_id)
            .field("plaintext_len", &self.header.plaintext_len)
            .field("block_size", &self.header.block_size)
            .field("invalidated", &self.invalidated.load(Ordering::Relaxed))
            .finish_non_exhaustive()
    }
}

impl VaultReader {
    pub fn open(
        store: &VaultStore,
        vmk: &[u8; 32],
        object_id: &str,
        cache: Arc<BlockCache>,
    ) -> Result<Self> {
        let object_id_bytes = parse_object_id(object_id)?;
        let mut file = store.open_object_file(object_id)?;
        let file_len = file.metadata()?.len();
        let mut header_bytes = [0u8; PVO1_HEADER_LEN as usize];
        read_exact_at(&mut file, 0, &mut header_bytes)?;
        let header = ObjectHeader::decode(&header_bytes).map_err(map_format_error)?;
        if header.object_id != object_id_bytes {
            return Err(VaultError::ManagerCorrupt);
        }
        let dek = header.unwrap_dek(vmk).map_err(map_format_error)?;
        header
            .verify_mac(dek.expose_secret())
            .map_err(map_format_error)?;
        let header_digest = header.digest().map_err(map_format_error)?;
        let expected_len =
            object_file_len(header.plaintext_len, header.block_size).map_err(map_format_error)?;
        if file_len != expected_len {
            return Err(VaultError::ManagerCorrupt);
        }
        let mut footer_bytes = [0u8; PVO1_FOOTER_LEN as usize];
        read_exact_at(&mut file, file_len - PVO1_FOOTER_LEN, &mut footer_bytes)?;
        let footer = ObjectFooter::decode(&footer_bytes).map_err(map_format_error)?;
        footer
            .verify_mac(dek.expose_secret())
            .map_err(map_format_error)?;
        if footer.header_digest != header_digest
            || footer.block_count != header.block_count
            || footer.plaintext_len != header.plaintext_len
        {
            return Err(VaultError::ManagerCorrupt);
        }
        let chunk_key = derive_chunk_key(dek.expose_secret()).map_err(map_format_error)?;
        Ok(Self {
            file: Mutex::new(file),
            header,
            header_digest,
            chunk_key,
            cache,
            invalidated: AtomicBool::new(false),
            #[cfg(test)]
            decryptions: AtomicUsize::new(0),
        })
    }

    pub fn plaintext_size(&self) -> u64 {
        self.header.plaintext_len
    }

    pub fn block_size(&self) -> usize {
        self.header.block_size as usize
    }

    pub fn object_id(&self) -> [u8; 16] {
        self.header.object_id
    }

    pub fn header_digest(&self) -> [u8; 32] {
        self.header_digest
    }

    pub fn is_invalidated(&self) -> bool {
        self.invalidated.load(Ordering::Acquire)
    }

    pub fn read_at(&self, offset: u64, buffer: &mut [u8]) -> Result<usize> {
        let end = offset
            .checked_add(buffer.len() as u64)
            .ok_or(VaultError::InvalidInput("read range overflow"))?;
        if end > self.header.plaintext_len {
            return Err(VaultError::InvalidInput("read range out of bounds"));
        }
        let mut copied = 0usize;
        while copied < buffer.len() {
            let position = offset + copied as u64;
            let index = position / self.header.block_size as u64;
            let block = self.read_block(index)?;
            let block_start = index * self.header.block_size as u64;
            let in_block = (position - block_start) as usize;
            let count = (buffer.len() - copied).min(block.len() - in_block);
            buffer[copied..copied + count].copy_from_slice(&block[in_block..in_block + count]);
            copied += count;
        }
        Ok(copied)
    }

    pub fn read_range(&self, offset: u64, length: u64) -> Result<Zeroizing<Vec<u8>>> {
        let length = usize::try_from(length)
            .map_err(|_| VaultError::InvalidInput("read range too large"))?;
        let mut output = Zeroizing::new(vec![0u8; length]);
        self.read_at(offset, &mut output)?;
        Ok(output)
    }

    pub fn verify(&self) -> Result<()> {
        self.verify_with_cancel(&CancellationToken::default())
    }

    pub fn verify_with_cancel(&self, cancel: &CancellationToken) -> Result<()> {
        for index in 0..self.header.block_count {
            cancel.check()?;
            let _ = self.read_block_from_disk(index)?;
        }
        Ok(())
    }

    pub fn invalidate(&self) {
        self.invalidated.store(true, Ordering::Release);
        self.cache
            .remove_object_keep_flights(&self.header.object_id);
    }

    pub fn close(&self) {
        self.invalidate();
    }

    fn read_block(&self, index: u64) -> Result<Zeroizing<Vec<u8>>> {
        if self.is_invalidated() {
            return Err(VaultError::ManagerSessionExpired);
        }
        let bytes = self.cache.get_or_load(&self.header.object_id, index, || {
            self.read_block_from_disk(index)
        })?;
        if self.is_invalidated() {
            return Err(VaultError::ManagerSessionExpired);
        }
        Ok(bytes)
    }

    fn read_block_from_disk(&self, index: u64) -> Result<Zeroizing<Vec<u8>>> {
        if self.is_invalidated() {
            return Err(VaultError::ManagerSessionExpired);
        }
        let plain_len =
            block_plaintext_len(self.header.plaintext_len, self.header.block_size, index)
                .map_err(map_format_error)?;
        let ciphertext_len = plain_len + 16;
        let offset = PVO1_HEADER_LEN
            .checked_add(
                index
                    .checked_mul(self.header.block_size as u64 + 16)
                    .ok_or(VaultError::ManagerCorrupt)?,
            )
            .ok_or(VaultError::ManagerCorrupt)?;
        let mut ciphertext = Zeroizing::new(vec![0u8; ciphertext_len]);
        {
            let mut file = self.file.lock().unwrap_or_else(|error| error.into_inner());
            read_exact_at(&mut file, offset, &mut ciphertext)?;
        }
        #[cfg(test)]
        self.decryptions.fetch_add(1, Ordering::SeqCst);
        let plaintext = decrypt_chunk_with_key(
            &self.chunk_key,
            &self.header,
            &self.header_digest,
            index,
            &ciphertext,
        )
        .map_err(map_format_error)?;
        if self.is_invalidated() {
            return Err(VaultError::ManagerSessionExpired);
        }
        Ok(plaintext)
    }
}

fn read_exact_at(file: &mut File, offset: u64, buffer: &mut [u8]) -> Result<()> {
    file.seek(SeekFrom::Start(offset))?;
    file.read_exact(buffer)?;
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

    use std::sync::Arc;
    use std::sync::mpsc;
    use std::thread;
    use std::time::{Duration, Instant};

    use vault_manager_format::{
        ObjectFooter, ObjectHeader, constants::PVO1_BLOCK_1_MIB, encrypt_chunk, object_file_len,
    };
    use vault_manager_store::create_vault;

    use super::*;

    const TEST_TIMEOUT: Duration = Duration::from_secs(5);

    fn wait_for_flight(cache: &BlockCache, object_id: &[u8; 16], waiters: Option<usize>) {
        let deadline = Instant::now() + TEST_TIMEOUT;
        loop {
            if cache.in_flight_waiters(object_id, 0) == waiters {
                return;
            }
            assert!(
                Instant::now() < deadline,
                "timed out waiting for read flight"
            );
            thread::yield_now();
        }
    }

    struct Fixture {
        _temp: vault_manager_testkit::fixture::TestDir,
        store: VaultStore,
        vmk: [u8; 32],
        object_id: String,
        plaintext: Vec<u8>,
    }

    fn fixture(size: usize) -> Fixture {
        let temp = vault_manager_testkit::fixture::TestDir::new().unwrap();
        let layout = create_vault(temp.path(), "Reader", |_| {
            Ok((b"header".to_vec(), b"manifest".to_vec()))
        })
        .unwrap();
        let store = VaultStore::open(layout.root()).unwrap();
        let vmk = [0x11; 32];
        let object_id = "33333333333333333333333333333333".to_owned();
        let plaintext: Vec<u8> = (0..size).map(|index| (index % 251) as u8).collect();
        let dek = [0x44; 32];
        let header = ObjectHeader::create(
            &vmk,
            [0x22; 16],
            [0x33; 16],
            PVO1_BLOCK_1_MIB,
            plaintext.len() as u64,
            &dek,
            [0x55; 16],
            [0x66; 24],
        )
        .unwrap();
        let digest = header.digest().unwrap();
        let mut bytes = header.encode().unwrap();
        for index in 0..header.block_count {
            let start = index as usize * PVO1_BLOCK_1_MIB as usize;
            let end = ((index + 1) as usize * PVO1_BLOCK_1_MIB as usize).min(plaintext.len());
            bytes.extend_from_slice(
                &encrypt_chunk(&dek, &header, &digest, index, &plaintext[start..end]).unwrap(),
            );
        }
        let footer =
            ObjectFooter::create(&dek, digest, header.block_count, header.plaintext_len).unwrap();
        bytes.extend_from_slice(&footer.encode().unwrap());
        assert_eq!(
            bytes.len() as u64,
            object_file_len(plaintext.len() as u64, PVO1_BLOCK_1_MIB).unwrap()
        );
        store.publish_object(&object_id, &bytes).unwrap();
        Fixture {
            _temp: temp,
            store,
            vmk,
            object_id,
            plaintext,
        }
    }

    impl VaultReader {
        fn open_for_test(store: &VaultStore, vmk: &[u8; 32], object_id: &str) -> Result<Self> {
            Self::open(
                store,
                vmk,
                object_id,
                Arc::new(BlockCache::new(256 * 1024 * 1024, 4)),
            )
        }
    }

    #[test]
    fn random_reads_cross_blocks_and_verify() {
        let fixture = fixture(PVO1_BLOCK_1_MIB as usize * 2 + 4096);
        let reader =
            VaultReader::open_for_test(&fixture.store, &fixture.vmk, &fixture.object_id).unwrap();
        assert_eq!(reader.plaintext_size(), fixture.plaintext.len() as u64);
        let start = PVO1_BLOCK_1_MIB as usize - 2048;
        let bytes = reader.read_range(start as u64, 4096).unwrap();
        assert_eq!(&*bytes, &fixture.plaintext[start..start + 4096]);
        reader.verify().unwrap();
        reader.invalidate();
        assert!(reader.read_range(0, 1).is_err());
    }

    #[test]
    fn truncated_and_tampered_objects_are_rejected() {
        let fixture = fixture(4096);
        let path = fixture.store.object_path(&fixture.object_id).unwrap();
        let original = std::fs::read(&path).unwrap();
        std::fs::write(&path, &original[..original.len() - 1]).unwrap();
        assert!(
            VaultReader::open_for_test(&fixture.store, &fixture.vmk, &fixture.object_id).is_err()
        );
        std::fs::write(&path, &original).unwrap();
        let mut tampered = original.clone();
        tampered[180] ^= 1;
        std::fs::write(&path, &tampered).unwrap();
        let reader =
            VaultReader::open_for_test(&fixture.store, &fixture.vmk, &fixture.object_id).unwrap();
        assert!(reader.verify().is_err());
    }

    #[test]
    fn concurrent_misses_decrypt_once_and_share_plaintext() {
        let fixture = fixture(4096);
        let cache = Arc::new(BlockCache::new(1024 * 1024, 4));
        let reader = Arc::new(
            VaultReader::open(
                &fixture.store,
                &fixture.vmk,
                &fixture.object_id,
                cache.clone(),
            )
            .unwrap(),
        );
        let file_guard = reader.file.lock().unwrap();

        thread::scope(|scope| {
            let first = scope.spawn(|| reader.read_range(0, 4096));
            wait_for_flight(&cache, &reader.header.object_id, Some(0));
            let mut waiters = Vec::new();
            for _ in 0..3 {
                waiters.push(scope.spawn(|| reader.read_range(0, 4096)));
            }
            wait_for_flight(&cache, &reader.header.object_id, Some(3));

            drop(file_guard);
            let first = first.join().unwrap().unwrap();
            assert_eq!(&*first, &fixture.plaintext);
            for waiter in waiters {
                let bytes = waiter.join().unwrap().unwrap();
                assert_eq!(&*bytes, &fixture.plaintext);
            }
        });

        assert_eq!(reader.decryptions.load(Ordering::SeqCst), 1);
        assert_eq!(cache.resident_bytes(), fixture.plaintext.len());
    }

    #[test]
    fn invalidation_wakes_waiting_reads() {
        let fixture = fixture(4096);
        let cache = Arc::new(BlockCache::new(1024 * 1024, 4));
        let reader = Arc::new(
            VaultReader::open(
                &fixture.store,
                &fixture.vmk,
                &fixture.object_id,
                cache.clone(),
            )
            .unwrap(),
        );
        let file_guard = reader.file.lock().unwrap();
        let (waiter_tx, waiter_rx) = mpsc::channel();

        thread::scope(|scope| {
            let first = scope.spawn(|| reader.read_range(0, 4096));
            wait_for_flight(&cache, &reader.header.object_id, Some(0));
            let second = scope.spawn(|| {
                let result = reader.read_range(0, 4096);
                waiter_tx.send(result).unwrap();
            });
            wait_for_flight(&cache, &reader.header.object_id, Some(1));

            reader.invalidate();
            drop(file_guard);
            let first = first.join().unwrap().unwrap_err();
            assert_eq!(
                first.safe_error(),
                VaultError::ManagerSessionExpired.safe_error()
            );
            let waiter = waiter_rx.recv_timeout(TEST_TIMEOUT).unwrap().unwrap_err();
            assert_eq!(
                waiter.safe_error(),
                VaultError::ManagerSessionExpired.safe_error()
            );
            second.join().unwrap();
        });

        assert!(reader.is_invalidated());
        assert_eq!(cache.resident_bytes(), 0);
    }
}
