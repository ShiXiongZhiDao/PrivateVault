#![forbid(unsafe_code)]

use vault_manager_format::constants::{PVO1_BLOCK_1_MIB, THUMBNAIL_MIME_JPEG};
use vault_manager_format::{
    Manifest, ObjectFooter, ObjectHeader, ThumbnailHeader, decode_manifest, encode_manifest,
};

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ManagerMutationReport {
    pub cases: usize,
    pub api_calls: usize,
    pub rejected: usize,
    pub accepted: usize,
    pub failures: Vec<String>,
}

impl ManagerMutationReport {
    pub fn passed(&self) -> bool {
        self.failures.is_empty()
    }
}

pub fn run_manager_mutation_suite() -> ManagerMutationReport {
    let mut report = ManagerMutationReport::default();
    let fixtures = (|| {
        let header = ObjectHeader::create(
            &[0x11; 32],
            [0x22; 16],
            [0x33; 16],
            PVO1_BLOCK_1_MIB,
            4096,
            &[0x44; 32],
            [0x55; 16],
            [0x66; 24],
        )?;
        let digest = header.digest()?;
        let header_bytes = header.encode()?;
        let footer = ObjectFooter::create(&[0x44; 32], digest, 1, 4096)?.encode()?;
        let thumbnail = ThumbnailHeader::create(
            &[0x11; 32],
            [0x22; 16],
            [0x33; 16],
            [0x44; 16],
            THUMBNAIL_MIME_JPEG,
            320,
            240,
            b"jpeg",
            [0x55; 24],
        )?;
        let mut thumbnail_bytes = thumbnail.0.encode()?;
        thumbnail_bytes.extend_from_slice(&thumbnail.1);
        let manifest = encode_manifest(&Manifest::empty("Mutation".to_owned(), 1))?;
        Ok::<_, vault_manager_format::FormatError>((
            header_bytes,
            footer,
            thumbnail_bytes,
            manifest,
        ))
    })();
    let Ok((header_bytes, footer, thumbnail_bytes, manifest)) = fixtures else {
        report.failures.push("fixture generation failed".to_owned());
        return report;
    };

    mutate_decode(
        &mut report,
        "pvo1-header",
        &header_bytes,
        ObjectHeader::decode,
    );
    mutate_decode(&mut report, "pvo1-footer", &footer, ObjectFooter::decode);
    mutate_decode(
        &mut report,
        "pvt1-header",
        &thumbnail_bytes[..89],
        ThumbnailHeader::decode,
    );
    mutate_decode(&mut report, "pvm1-payload", &manifest, decode_manifest);

    let mut bad_schema = manifest.clone();
    bad_schema[0..2].copy_from_slice(&2u16.to_le_bytes());
    require_rejected(
        &mut report,
        "pvm1-schema-version",
        &bad_schema,
        decode_manifest,
    );
    let mut bad_magic = header_bytes;
    bad_magic[0] ^= 1;
    require_rejected(&mut report, "pvo1-magic", &bad_magic, ObjectHeader::decode);
    let mut bad_thumbnail_mime = thumbnail_bytes[..89].to_vec();
    bad_thumbnail_mime[56] = 2;
    require_rejected(
        &mut report,
        "pvt1-mime",
        &bad_thumbnail_mime,
        ThumbnailHeader::decode,
    );
    report
}

fn mutate_decode<T>(
    report: &mut ManagerMutationReport,
    label: &str,
    valid: &[u8],
    decode: impl Fn(&[u8]) -> Result<T, vault_manager_format::FormatError>,
) {
    if decode(valid).is_err() {
        report
            .failures
            .push(format!("{label}: valid baseline rejected"));
    }
    for end in 0..valid.len() {
        observe(
            report,
            &format!("{label}: truncated at {end}"),
            &valid[..end],
            &decode,
        );
    }
    let mut appended = valid.to_vec();
    appended.push(0);
    observe(report, &format!("{label}: appended"), &appended, &decode);
    for offset in 0..valid.len() {
        let mut changed = valid.to_vec();
        changed[offset] ^= 1;
        observe(
            report,
            &format!("{label}: bit flip at {offset}"),
            &changed,
            &decode,
        );
    }
}

fn require_rejected<T>(
    report: &mut ManagerMutationReport,
    label: &str,
    bytes: &[u8],
    decode: impl Fn(&[u8]) -> Result<T, vault_manager_format::FormatError>,
) {
    if decode(bytes).is_ok() {
        report
            .failures
            .push(format!("{label}: malformed value accepted"));
    }
}

fn observe<T>(
    report: &mut ManagerMutationReport,
    _label: &str,
    bytes: &[u8],
    decode: impl Fn(&[u8]) -> Result<T, vault_manager_format::FormatError>,
) {
    report.cases += 1;
    report.api_calls += 1;
    if decode(bytes).is_ok() {
        report.accepted += 1;
    } else {
        report.rejected += 1;
    }
}
