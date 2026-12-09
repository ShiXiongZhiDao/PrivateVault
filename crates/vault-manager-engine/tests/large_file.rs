#![cfg(windows)]
#![allow(clippy::unwrap_used)]

use std::io::{self, Read};

use sha2::{Digest, Sha256};
use vault_manager_engine::ManagerService;
use vault_manager_format::constants::PVO1_BLOCK_1_MIB;

struct PatternReader {
    remaining: u64,
    position: u64,
}

impl Read for PatternReader {
    fn read(&mut self, output: &mut [u8]) -> io::Result<usize> {
        if output.is_empty() || self.remaining == 0 {
            return Ok(0);
        }
        let count = output.len().min(self.remaining as usize);
        for (index, byte) in output[..count].iter_mut().enumerate() {
            *byte = ((self.position + index as u64) % 251) as u8;
        }
        self.position += count as u64;
        self.remaining -= count as u64;
        Ok(count)
    }
}

struct HashingReader<R> {
    inner: R,
    hasher: Sha256,
}

impl<R> HashingReader<R> {
    fn new(inner: R) -> Self {
        Self {
            inner,
            hasher: Sha256::new(),
        }
    }

    fn finish(self) -> [u8; 32] {
        self.hasher.finalize().into()
    }
}

impl<R: Read> Read for HashingReader<R> {
    fn read(&mut self, output: &mut [u8]) -> io::Result<usize> {
        let count = self.inner.read(output)?;
        self.hasher.update(&output[..count]);
        Ok(count)
    }
}

#[test]
#[ignore = "10 GiB streaming acceptance; run explicitly with --ignored"]
fn ten_gib_stream_roundtrip_sha256() {
    let temp = vault_manager_testkit::fixture::TestDir::new().unwrap();
    let service = ManagerService::new();
    service
        .create_vault(temp.path(), "Large", "correct horse battery staple")
        .unwrap();
    let total = 10u64 * 1024 * 1024 * 1024;
    let object_id = "88888888888888888888888888888888";
    let mut source = HashingReader::new(PatternReader {
        remaining: total,
        position: 0,
    });
    let summary = service
        .write_object(object_id, PVO1_BLOCK_1_MIB, total, &mut source)
        .unwrap();
    let expected = source.finish();
    assert_eq!(summary.plaintext_len, total);

    let reader = service.open_object_reader(object_id).unwrap();
    let mut actual = Sha256::new();
    let mut buffer = vec![0u8; 4 * 1024 * 1024];
    let mut read = 0u64;
    while read < total {
        let count = reader.read_at(read, &mut buffer).unwrap();
        assert!(count > 0);
        actual.update(&buffer[..count]);
        read += count as u64;
    }
    assert_eq!(read, total);
    assert_eq!(actual.finalize().as_slice(), expected);
}
