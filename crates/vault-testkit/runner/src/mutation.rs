//! Deterministic, in-memory malformed-container regression mutations.
//!
//! This is a small fixed corpus, not a proof of parser safety. A structurally
//! accepted mutation is not necessarily authenticated; `inspect_container` does
//! not verify a password, MAC, AEAD tag, or header digest.

use std::io::Cursor;

use vault_format::{
    CHUNK_SIZE, FOOTER_LEN, MAX_PLAINTEXT_LEN, Metadata, chunk_ciphertext_len, chunk_count,
    chunk_plaintext_len, expected_container_length, inspect_container, parse_footer, parse_header,
};
use vault_security::VaultError;

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct MutationReport {
    pub cases: usize,
    pub api_calls: usize,
    pub structurally_accepted: usize,
    pub rejected: usize,
    pub length_checks: usize,
    pub failures: Vec<String>,
}

impl MutationReport {
    pub fn passed(&self) -> bool {
        self.failures.is_empty()
    }
}

#[derive(Default)]
struct Runner {
    report: MutationReport,
}

impl Runner {
    fn observe(&mut self, _label: &str, bytes: &[u8]) -> bool {
        self.report.cases += 1;
        self.report.api_calls += 3;
        let _ = parse_header(bytes);
        let footer_start = bytes.len().saturating_sub(FOOTER_LEN);
        let _ = parse_footer(bytes.get(footer_start..).unwrap_or_default());
        match inspect_container(&mut Cursor::new(bytes)) {
            Ok(_) => {
                self.report.structurally_accepted += 1;
                true
            }
            Err(_) => {
                self.report.rejected += 1;
                false
            }
        }
    }

    fn require_rejected(&mut self, label: &str, bytes: &[u8]) {
        if self.observe(label, bytes) {
            self.report
                .failures
                .push(format!("{label}: malformed structure was accepted"));
        }
    }

    fn metadata(&mut self, bytes: &[u8]) -> bool {
        self.report.cases += 1;
        self.report.api_calls += 1;
        match Metadata::parse(bytes) {
            Ok(_) => {
                self.report.structurally_accepted += 1;
                true
            }
            Err(_) => {
                self.report.rejected += 1;
                false
            }
        }
    }

    fn require_metadata_rejected(&mut self, label: &str, bytes: &[u8]) {
        if self.metadata(bytes) {
            self.report
                .failures
                .push(format!("{label}: malformed metadata was accepted"));
        }
    }

    fn failure(&mut self, label: impl Into<String>) {
        self.report.failures.push(label.into());
    }
}

const FIXTURES: [(&str, &[u8]); 4] = [
    ("empty", include_bytes!("../../vectors/empty.pvault")),
    ("small", include_bytes!("../../vectors/small.pvault")),
    ("small_b", include_bytes!("../../vectors/small_b.pvault")),
    ("multi", include_bytes!("../../vectors/multi.pvault")),
];

fn header_length(bytes: &[u8]) -> usize {
    u32::from_be_bytes(
        bytes
            .get(6..10)
            .unwrap_or_default()
            .try_into()
            .unwrap_or_default(),
    ) as usize
}

fn flipped(bytes: &[u8], offset: usize, mask: u8) -> Vec<u8> {
    let mut changed = bytes.to_vec();
    if let Some(byte) = changed.get_mut(offset) {
        *byte ^= mask;
    }
    changed
}

fn put_u16(bytes: &mut [u8], offset: usize, value: u16) {
    if let Some(field) = bytes.get_mut(offset..offset + 2) {
        field.copy_from_slice(&value.to_be_bytes());
    }
}

fn put_u32(bytes: &mut [u8], offset: usize, value: u32) {
    if let Some(field) = bytes.get_mut(offset..offset + 4) {
        field.copy_from_slice(&value.to_be_bytes());
    }
}

fn put_u64(bytes: &mut [u8], offset: usize, value: u64) {
    if let Some(field) = bytes.get_mut(offset..offset + 8) {
        field.copy_from_slice(&value.to_be_bytes());
    }
}

fn truncation_points(length: usize) -> Vec<usize> {
    let mut points: Vec<usize> = (0..=length.min(256)).collect();
    for boundary in [241, 1264, length.saturating_sub(FOOTER_LEN)] {
        for delta in -16i64..=16 {
            let point = (boundary as i64 + delta).clamp(0, length as i64) as usize;
            points.push(point);
        }
    }
    points.sort_unstable();
    points.dedup();
    points
}

fn bit_flip_offsets(bytes: &[u8]) -> Vec<usize> {
    // Exhaust every byte of the small fixtures. For the 8 MiB fixture, cover all
    // header/footer bytes, both data edges, and 256 evenly spaced data offsets.
    if bytes.len() <= 2_048 {
        return (0..bytes.len()).collect();
    }
    let header_end = header_length(bytes);
    let footer_start = bytes.len() - FOOTER_LEN;
    let mut offsets: Vec<usize> = (0..header_end).collect();
    offsets.extend(footer_start..bytes.len());
    offsets.extend(0..16);
    offsets.extend(bytes.len().saturating_sub(16)..bytes.len());
    if footer_start > header_end + 16 {
        for index in 0..256 {
            offsets.push(header_end + (footer_start - header_end - 1) * index / 255);
        }
    }
    offsets.sort_unstable();
    offsets.dedup();
    offsets
}

fn check_boundaries(runner: &mut Runner) {
    let header_lengths = [241usize, 1264];
    let lengths = [
        0u64,
        1,
        CHUNK_SIZE as u64 - 1,
        CHUNK_SIZE as u64,
        CHUNK_SIZE as u64 + 1,
        MAX_PLAINTEXT_LEN,
    ];
    for total in lengths {
        for header in header_lengths {
            runner.report.cases += 1;
            runner.report.length_checks += 1;
            runner.report.api_calls += 4;
            let count = chunk_count(total);
            if count.is_err() {
                runner.failure(format!("chunk_count rejected valid length {total}"));
                continue;
            }
            let count = count.unwrap_or_default();
            let expected = u64::try_from(header)
                .ok()
                .and_then(|value| value.checked_add(total))
                .and_then(|value| value.checked_add(count * 16))
                .and_then(|value| value.checked_add(FOOTER_LEN as u64));
            let actual = expected_container_length(header, total, count);
            if !expected.map_or_else(
                || actual.is_err(),
                |length| matches!(actual, Ok(value) if value == length),
            ) {
                runner.failure(format!(
                    "checked length mismatch: header={header}, total={total}, chunks={count}"
                ));
            }
            if count > 0
                && (chunk_plaintext_len(total, count - 1).is_err()
                    || chunk_ciphertext_len(total, count - 1).is_err())
            {
                runner.failure(format!("valid final chunk rejected: total={total}"));
            }
            if chunk_plaintext_len(total, count).is_ok()
                || chunk_ciphertext_len(total, count).is_ok()
            {
                runner.failure(format!("out-of-range chunk accepted: total={total}"));
            }
        }
    }

    for total in [MAX_PLAINTEXT_LEN + 1, u64::MAX] {
        runner.report.cases += 1;
        runner.report.length_checks += 1;
        runner.report.api_calls += 4;
        if !matches!(chunk_count(total), Err(VaultError::ResourceExhausted)) {
            runner.failure(format!("oversize length was not resource-limited: {total}"));
        }
        if !matches!(
            chunk_plaintext_len(total, 0),
            Err(VaultError::ResourceExhausted)
        ) || !matches!(
            chunk_ciphertext_len(total, 0),
            Err(VaultError::ResourceExhausted)
        ) {
            runner.failure(format!("oversize chunk was not resource-limited: {total}"));
        }
        if expected_container_length(241, total, 0).is_ok() {
            runner.failure(format!("oversize container length accepted: {total}"));
        }
    }

    runner.report.cases += 1;
    runner.report.length_checks += 1;
    runner.report.api_calls += 2;
    if expected_container_length(241, 0, u64::MAX).is_ok()
        || expected_container_length(usize::MAX, MAX_PLAINTEXT_LEN, 4_194_305).is_ok()
    {
        runner.failure("inconsistent count or overflowing length sum was accepted");
    }
}

/// Run the complete deterministic suite in memory. Panics fail the run; the
/// returned failures identify violated parser expectations, not security proofs.
pub fn run_mutation_suite() -> MutationReport {
    let mut runner = Runner::default();

    for (name, bytes) in FIXTURES {
        if !runner.observe(&format!("{name}: baseline"), bytes) {
            runner.failure(format!("{name}: valid baseline rejected"));
        }
        for end in truncation_points(bytes.len()) {
            if end == bytes.len() {
                continue;
            }
            runner.require_rejected(&format!("{name}: truncated at {end}"), &bytes[..end]);
        }
        let mut appended = bytes.to_vec();
        appended.push(0);
        runner.require_rejected(&format!("{name}: appended byte"), &appended);
        for offset in bit_flip_offsets(bytes) {
            runner.observe(
                &format!("{name}: bit flip at {offset}"),
                &flipped(bytes, offset, 1),
            );
        }
    }

    let small = FIXTURES[1].1;
    for (label, offset, value) in [
        ("header length zero", 6, 0u32),
        ("header length below minimum", 6, 240),
        ("header length above maximum", 6, 1265),
        ("header length overflow", 6, u32::MAX),
        ("metadata length zero", 170, 0),
        ("metadata length above maximum", 170, 1055),
        ("chunk size zero", 174, 0),
    ] {
        let mut changed = small.to_vec();
        put_u32(&mut changed, offset, value);
        runner.require_rejected(label, &changed);
    }
    for (label, offset, value) in [("header version", 4, 2), ("suite", 10, 2), ("KDF", 12, 2)] {
        let mut changed = small.to_vec();
        put_u16(&mut changed, offset, value);
        runner.require_rejected(label, &changed);
    }
    runner.require_rejected("header magic", &flipped(small, 0, 1));

    for (label, offset, value) in [
        ("footer chunk count mismatch", 12, u64::MAX),
        ("footer plaintext above limit", 20, MAX_PLAINTEXT_LEN + 1),
        ("footer plaintext maximum", 20, u64::MAX),
    ] {
        let mut changed = small.to_vec();
        let footer_start = changed.len() - FOOTER_LEN;
        put_u64(&mut changed, footer_start + offset, value);
        runner.require_rejected(label, &changed);
    }
    for (label, offset, value) in [("footer version", 8, 2u16), ("footer reserved", 10, 1)] {
        let mut changed = small.to_vec();
        let footer_start = changed.len() - FOOTER_LEN;
        put_u16(&mut changed, footer_start + offset, value);
        runner.require_rejected(label, &changed);
    }

    let metadata = Metadata::new("秘密🔐.txt".to_owned(), 7)
        .map(|value| value.encode())
        .and_then(|value| value);
    match metadata {
        Ok(valid) => {
            if !runner.metadata(&valid) {
                runner.failure("valid metadata baseline rejected");
            }
            for end in 0..valid.len() {
                runner.require_metadata_rejected(
                    &format!("metadata truncated at {end}"),
                    &valid[..end],
                );
            }
            for offset in 0..valid.len() {
                runner.metadata(&flipped(&valid, offset, 1));
            }
            let mut extra = valid.clone();
            extra.push(0);
            runner.require_metadata_rejected("metadata appended byte", &extra);
            let mut bad_flags = valid.clone();
            put_u16(&mut bad_flags, 2, 1);
            runner.require_metadata_rejected("metadata flags", &bad_flags);
            let mut bad_version = valid;
            put_u16(&mut bad_version, 0, 2);
            runner.require_metadata_rejected("metadata version", &bad_version);
        }
        Err(error) => runner.failure(format!("metadata baseline construction failed: {error}")),
    }

    // Every short input is relevant because all public parsers are total over
    // arbitrary byte slices. This also exercises non-UTF-8 and extreme lengths.
    for length in 0..=1_054usize {
        let bytes: Vec<u8> = (0..length).map(|index| index as u8).collect();
        runner.metadata(&bytes);
    }

    check_boundaries(&mut runner);
    runner.report
}

#[cfg(test)]
mod tests {
    use super::run_mutation_suite;

    #[test]
    fn deterministic_regressions_pass() {
        let first = run_mutation_suite();
        let second = run_mutation_suite();
        assert_eq!(first, second, "mutation suite must be deterministic");
        assert!(first.cases > 5_000, "corpus unexpectedly small: {first:?}");
        assert!(first.passed(), "{}", first.failures.join("\n"));
    }
}
