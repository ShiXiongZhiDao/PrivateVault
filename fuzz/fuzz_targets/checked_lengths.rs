#![no_main]

use libfuzzer_sys::fuzz_target;
use std::mem::size_of;
use vault_format::{
    chunk_ciphertext_len, chunk_count, chunk_plaintext_len, expected_container_length,
};

fuzz_target!(|data: &[u8]| {
    // Fixed-width little-endian extraction makes the tuple reproducible on both
    // 32-bit and 64-bit targets without an additional arbitrary dependency.
    let word = |start: usize, width: usize| -> u64 {
        let end = start.saturating_add(width).min(data.len());
        let mut value = 0u64;
        for (index, byte) in data.get(start..end).unwrap_or_default().iter().enumerate() {
            value |= u64::from(*byte) << (index * 8);
        }
        value
    };
    let header_length = word(0, size_of::<usize>()) as usize;
    let total_length = word(8, 8);
    let chunks = word(16, 8);
    let index = word(24, 8);

    let _ = chunk_count(total_length);
    let _ = chunk_plaintext_len(total_length, index);
    let _ = chunk_ciphertext_len(total_length, index);
    let _ = expected_container_length(header_length, total_length, chunks);
});
