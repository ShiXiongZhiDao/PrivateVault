//! Bounded, non-extracting CBZ and EPUB readers.
//!
//! ZIP entries are always read through the vault's random-access plaintext reader. Entry names are
//! treated as untrusted data: they are validated, never passed to an extractor or filesystem API.

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::io::{Read, Seek};
use std::sync::Arc;

use quick_xml::events::{BytesStart, Event};
use quick_xml::name::QName;
use vault_security::{Result, VaultError};
use zeroize::Zeroizing;
use zip::ZipArchive;
use zip::result::ZipError;

use crate::preview::VaultReaderSource;
use crate::reader::VaultReader;

pub const MAX_DOCUMENT_ENTRIES: usize = 10_000;
pub const MAX_DOCUMENT_ENTRY_BYTES: u64 = 64 * 1024 * 1024;
pub const MAX_DOCUMENT_TOTAL_BYTES: u64 = 1024 * 1024 * 1024;
const MAX_COMPRESSION_RATIO: u64 = 100;
const MAX_ENTRY_NAME_BYTES: usize = 4096;
const MAX_XML_DEPTH: usize = 64;
const MAX_XML_EVENTS: usize = 100_000;
const CONTAINER_PATH: &str = "META-INF/container.xml";
const EPUB_ENCRYPTION_PATH: &str = "META-INF/encryption.xml";
const ARCHIVE_PREFIX_BYTES: usize = 512;

/// A validated ZIP entry suitable for returning to a caller.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DocumentEntry {
    pub name: String,
    pub compressed_size: u64,
    pub uncompressed_size: u64,
}

/// A CBZ and its naturally ordered image pages.
pub struct CbzDocument {
    backend: DocumentBackend<VaultReaderSource>,
    pages: Vec<DocumentEntry>,
}

impl CbzDocument {
    pub fn pages(&self) -> &[DocumentEntry] {
        &self.pages
    }

    /// Rechecks all limits and returns a zeroizing copy of a page.
    pub fn read_entry(&mut self, entry: &DocumentEntry) -> Result<Zeroizing<Vec<u8>>> {
        if !self.pages.iter().any(|page| page.name == entry.name) {
            return Err(VaultError::ManagerUnsupported);
        }
        self.backend.read_entry(entry)
    }
}

/// An EPUB cover (when advertised) and spine documents in reading order.
pub struct EpubDocument {
    backend: DocumentBackend<VaultReaderSource>,
    cover: Option<DocumentEntry>,
    spine: Vec<DocumentEntry>,
    resources: Vec<DocumentEntry>,
}

impl EpubDocument {
    pub fn cover(&self) -> Option<&DocumentEntry> {
        self.cover.as_ref()
    }

    pub fn spine(&self) -> &[DocumentEntry] {
        &self.spine
    }

    pub fn resources(&self) -> &[DocumentEntry] {
        &self.resources
    }

    /// Rechecks all limits and returns a zeroizing copy of an OPF-whitelisted resource.
    pub fn read_entry(&mut self, entry: &DocumentEntry) -> Result<Zeroizing<Vec<u8>>> {
        let allowed = self.cover.iter().any(|cover| cover.name == entry.name)
            || self.spine.iter().any(|item| item.name == entry.name)
            || self.resources.iter().any(|item| item.name == entry.name);
        if !allowed {
            return Err(VaultError::ManagerUnsupported);
        }
        self.backend.read_entry(entry)
    }
}

/// An automatically detected document. A ZIP containing `META-INF/container.xml` is treated as
/// EPUB; other ZIPs are treated as CBZ.
pub enum Document {
    Cbz(CbzDocument),
    Epub(EpubDocument),
}

impl Document {
    pub fn read_entry(&mut self, entry: &DocumentEntry) -> Result<Zeroizing<Vec<u8>>> {
        match self {
            Self::Cbz(document) => document.read_entry(entry),
            Self::Epub(document) => document.read_entry(entry),
        }
    }
}

pub fn open_document(reader: &Arc<VaultReader>) -> Result<Document> {
    let mut archive =
        ZipArchive::new(VaultReaderSource::new(Arc::clone(reader))).map_err(map_zip_error)?;
    validate_entry_count(archive.len())?;
    let is_epub = match archive.by_name(CONTAINER_PATH) {
        Ok(_) => true,
        Err(ZipError::FileNotFound) => false,
        Err(error) => return Err(map_zip_error(error)),
    };
    if is_epub {
        let (backend, cover, spine, resources) = parse_epub_archive(archive)?;
        Ok(Document::Epub(EpubDocument {
            backend,
            cover,
            spine,
            resources,
        }))
    } else {
        let (backend, pages) = parse_cbz_archive(archive)?;
        Ok(Document::Cbz(CbzDocument { backend, pages }))
    }
}

pub fn open_cbz(reader: &Arc<VaultReader>) -> Result<CbzDocument> {
    let archive =
        ZipArchive::new(VaultReaderSource::new(Arc::clone(reader))).map_err(map_zip_error)?;
    let (backend, pages) = parse_cbz_archive(archive)?;
    Ok(CbzDocument { backend, pages })
}

pub fn open_epub(reader: &Arc<VaultReader>) -> Result<EpubDocument> {
    let archive =
        ZipArchive::new(VaultReaderSource::new(Arc::clone(reader))).map_err(map_zip_error)?;
    let (backend, cover, spine, resources) = parse_epub_archive(archive)?;
    Ok(EpubDocument {
        backend,
        cover,
        spine,
        resources,
    })
}

#[derive(Clone)]
struct EntryInfo {
    index: usize,
    name: String,
    compressed_size: u64,
    uncompressed_size: u64,
    is_dir: bool,
}

impl EntryInfo {
    fn public_entry(&self) -> DocumentEntry {
        DocumentEntry {
            name: self.name.clone(),
            compressed_size: self.compressed_size,
            uncompressed_size: self.uncompressed_size,
        }
    }
}

struct DocumentBackend<R: Read + Seek> {
    archive: ZipArchive<R>,
    declared_total: u64,
    remaining_uncompressed: u64,
}

impl<R: Read + Seek> DocumentBackend<R> {
    fn read_entry(&mut self, entry: &DocumentEntry) -> Result<Zeroizing<Vec<u8>>> {
        read_archive_entry(
            &mut self.archive,
            &mut self.remaining_uncompressed,
            self.declared_total,
            entry,
        )
    }
}

fn read_archive_entry<R: Read + Seek>(
    archive: &mut ZipArchive<R>,
    remaining_uncompressed: &mut u64,
    declared_total: u64,
    entry: &DocumentEntry,
) -> Result<Zeroizing<Vec<u8>>> {
    validate_entry_name(&entry.name)?;
    reject_nested_archive_name(&entry.name)?;
    validate_entry_count(archive.len())?;
    if declared_total > MAX_DOCUMENT_TOTAL_BYTES {
        return Err(VaultError::ManagerLimit);
    }

    // Look the entry up again rather than trusting sizes or an index supplied by the caller.
    let mut file = archive.by_name(&entry.name).map_err(map_zip_error)?;
    let compressed_size = file.compressed_size();
    let uncompressed_size = file.size();
    validate_entry_metadata(
        file.encrypted(),
        file.is_dir(),
        compressed_size,
        uncompressed_size,
    )?;
    if file.is_dir() {
        return Err(VaultError::ManagerCorrupt);
    }
    if uncompressed_size > *remaining_uncompressed {
        return Err(VaultError::ManagerLimit);
    }

    let mut output = Zeroizing::new(Vec::new());
    let mut bounded =
        BudgetReader::new(&mut file, MAX_DOCUMENT_ENTRY_BYTES, remaining_uncompressed);
    let read_result = bounded.read_to_end(&mut output);
    if bounded.limit_exceeded {
        return Err(VaultError::ManagerLimit);
    }
    read_result.map_err(map_zip_read_error)?;
    // Recheck the ratio against bytes actually produced, not only untrusted central-directory
    // sizes. A forged size must not bypass the compression-ratio policy.
    validate_entry_metadata(false, false, compressed_size, output.len() as u64)?;
    if output.len() as u64 != uncompressed_size {
        return Err(VaultError::ManagerCorrupt);
    }
    if has_nested_archive_magic(&output) {
        return Err(VaultError::ManagerUnsupported);
    }
    Ok(output)
}

fn parse_cbz_archive<R: Read + Seek>(
    mut archive: ZipArchive<R>,
) -> Result<(DocumentBackend<R>, Vec<DocumentEntry>)> {
    let (entries, declared_total, remaining) = validate_archive(&mut archive)?;
    let mut pages: Vec<DocumentEntry> = entries
        .values()
        .filter(|entry| !entry.is_dir && is_cbz_image(&entry.name))
        .map(EntryInfo::public_entry)
        .collect();
    if pages.is_empty() {
        return Err(VaultError::ManagerUnsupported);
    }
    pages.sort_by(|left, right| {
        natural_compare(file_name(&left.name), file_name(&right.name))
            .then_with(|| left.name.cmp(&right.name))
    });
    Ok((
        DocumentBackend {
            archive,
            declared_total,
            remaining_uncompressed: remaining,
        },
        pages,
    ))
}

type ParsedEpub<R> = (
    DocumentBackend<R>,
    Option<DocumentEntry>,
    Vec<DocumentEntry>,
    Vec<DocumentEntry>,
);

#[cfg(test)]
fn open_cbz_archive<R: Read + Seek>(archive: ZipArchive<R>) -> Result<CbzDocumentForTest<R>> {
    let (backend, pages) = parse_cbz_archive(archive)?;
    Ok(CbzDocumentForTest { backend, pages })
}

// This test-only wrapper lets the same production parser run over an in-memory ZIP.
#[cfg(test)]
struct CbzDocumentForTest<R: Read + Seek> {
    backend: DocumentBackend<R>,
    pages: Vec<DocumentEntry>,
}

fn parse_epub_archive<R: Read + Seek>(mut archive: ZipArchive<R>) -> Result<ParsedEpub<R>> {
    let (entries, declared_total, remaining) = validate_archive(&mut archive)?;
    if entries.contains_key(EPUB_ENCRYPTION_PATH) {
        return Err(VaultError::ManagerUnsupported);
    }
    let mut remaining = remaining;
    let container_info = entries
        .get(CONTAINER_PATH)
        .ok_or(VaultError::ManagerCorrupt)?;
    let container = read_archive_entry(
        &mut archive,
        &mut remaining,
        declared_total,
        &container_info.public_entry(),
    )?;
    let opf_name = parse_container(container.as_slice())?;
    let opf = read_archive_entry(
        &mut archive,
        &mut remaining,
        declared_total,
        &DocumentEntry {
            name: opf_name.clone(),
            compressed_size: 0,
            uncompressed_size: 0,
        },
    )?;
    let parsed = parse_package(opf.as_slice(), &opf_name, &entries)?;

    let cover = parsed
        .cover
        .and_then(|index| parsed.items.get(index))
        .and_then(|item| entries.get(&item.name))
        .map(EntryInfo::public_entry);
    let spine = parsed
        .spine
        .iter()
        .map(|index| {
            let item = parsed.items.get(*index).ok_or(VaultError::ManagerCorrupt)?;
            if !is_epub_document_media_type(&item.media_type) {
                return Err(VaultError::ManagerUnsupported);
            }
            entries
                .get(&item.name)
                .map(EntryInfo::public_entry)
                .ok_or(VaultError::ManagerCorrupt)
        })
        .collect::<Result<Vec<_>>>()?;
    let resources = parsed
        .items
        .iter()
        .filter(|item| is_epub_resource_media_type(&item.media_type))
        .filter_map(|item| entries.get(&item.name))
        .map(EntryInfo::public_entry)
        .collect();
    Ok((
        DocumentBackend {
            archive,
            declared_total,
            remaining_uncompressed: remaining,
        },
        cover,
        spine,
        resources,
    ))
}

#[cfg(test)]
fn open_epub_archive<R: Read + Seek>(archive: ZipArchive<R>) -> Result<EpubDocumentForTest<R>> {
    let (backend, cover, spine, resources) = parse_epub_archive(archive)?;
    Ok(EpubDocumentForTest {
        _backend: backend,
        cover,
        spine,
        _resources: resources,
    })
}

#[cfg(test)]
struct EpubDocumentForTest<R: Read + Seek> {
    _backend: DocumentBackend<R>,
    cover: Option<DocumentEntry>,
    spine: Vec<DocumentEntry>,
    _resources: Vec<DocumentEntry>,
}

fn validate_archive<R: Read + Seek>(
    archive: &mut ZipArchive<R>,
) -> Result<(HashMap<String, EntryInfo>, u64, u64)> {
    validate_entry_count(archive.len())?;
    let mut entries = HashMap::with_capacity(archive.len());
    let mut names = HashSet::with_capacity(archive.len());
    let mut declared_total = 0_u64;

    for index in 0..archive.len() {
        let file = archive.by_index(index).map_err(map_zip_error)?;
        let name = file.name().map_err(map_zip_error)?.into_owned();
        validate_entry_name(&name)?;
        if !names.insert(name.clone()) {
            return Err(VaultError::ManagerCorrupt);
        }
        reject_nested_archive_name(&name)?;
        if let Some(mode) = file.unix_mode() {
            let file_type = mode & 0o170000;
            if file_type == 0o120000 {
                return Err(VaultError::ManagerUnsupported);
            }
            if file_type != 0 && file_type != 0o100000 && !(file.is_dir() && file_type == 0o040000)
            {
                return Err(VaultError::ManagerUnsupported);
            }
        }
        let is_dir = file.is_dir();
        let compressed_size = file.compressed_size();
        let uncompressed_size = file.size();
        validate_entry_metadata(file.encrypted(), is_dir, compressed_size, uncompressed_size)?;
        declared_total = checked_total(declared_total, uncompressed_size)?;
        entries.insert(
            name.clone(),
            EntryInfo {
                index,
                name,
                compressed_size,
                uncompressed_size,
                is_dir,
            },
        );
    }

    let mut remaining = MAX_DOCUMENT_TOTAL_BYTES;
    // Check content signatures as well as extensions, so a renamed nested archive is rejected.
    // Prefix decompression is charged to the same budget as complete entry reads.
    for info in entries.values() {
        if info.is_dir {
            continue;
        }
        let mut file = archive.by_index(info.index).map_err(map_zip_error)?;
        let prefix = read_prefix(&mut file, &mut remaining)?;
        if has_nested_archive_magic(&prefix) {
            return Err(VaultError::ManagerUnsupported);
        }
    }
    Ok((entries, declared_total, remaining))
}

fn read_prefix<R: Read>(reader: &mut R, remaining: &mut u64) -> Result<Zeroizing<Vec<u8>>> {
    let mut prefix = Zeroizing::new(Vec::new());
    let mut bounded = BudgetReader::new(
        reader.take(ARCHIVE_PREFIX_BYTES as u64),
        u64::MAX,
        remaining,
    );
    bounded
        .read_to_end(&mut prefix)
        .map_err(map_zip_read_error)?;
    if bounded.limit_exceeded {
        return Err(VaultError::ManagerLimit);
    }
    Ok(prefix)
}

fn validate_entry_count(count: usize) -> Result<()> {
    if count > MAX_DOCUMENT_ENTRIES {
        Err(VaultError::ManagerLimit)
    } else {
        Ok(())
    }
}

fn validate_entry_metadata(
    encrypted: bool,
    is_dir: bool,
    compressed_size: u64,
    uncompressed_size: u64,
) -> Result<()> {
    if encrypted {
        return Err(VaultError::ManagerUnsupported);
    }
    if is_dir {
        return if uncompressed_size == 0 {
            Ok(())
        } else {
            Err(VaultError::ManagerCorrupt)
        };
    }
    if uncompressed_size > MAX_DOCUMENT_ENTRY_BYTES {
        return Err(VaultError::ManagerLimit);
    }
    // A nonzero payload with no compressed bytes has an unbounded ratio. Use checked arithmetic
    // rather than floating point so boundary values such as exactly 100:1 remain accepted.
    if compressed_size == 0 {
        if uncompressed_size != 0 {
            return Err(VaultError::ManagerLimit);
        }
    } else if uncompressed_size > compressed_size.saturating_mul(MAX_COMPRESSION_RATIO) {
        return Err(VaultError::ManagerLimit);
    }
    Ok(())
}

fn checked_total(current: u64, additional: u64) -> Result<u64> {
    current
        .checked_add(additional)
        .filter(|total| *total <= MAX_DOCUMENT_TOTAL_BYTES)
        .ok_or(VaultError::ManagerLimit)
}

fn validate_entry_name(name: &str) -> Result<()> {
    if name.is_empty() || name.len() > MAX_ENTRY_NAME_BYTES {
        return Err(VaultError::ManagerLimit);
    }
    if name.starts_with('/')
        || name.starts_with('\\')
        || name.contains('\\')
        || name.contains(':')
        || name.chars().any(char::is_control)
    {
        return Err(VaultError::ManagerCorrupt);
    }
    let path = name.strip_suffix('/').unwrap_or(name);
    if path.is_empty()
        || path
            .split('/')
            .any(|component| component.is_empty() || component == "." || component == "..")
    {
        return Err(VaultError::ManagerCorrupt);
    }
    Ok(())
}

fn reject_nested_archive_name(name: &str) -> Result<()> {
    let lower = name.to_ascii_lowercase();
    let nested = [
        ".zip", ".cbz", ".epub", ".rar", ".7z", ".tar", ".gz", ".tgz", ".bz2", ".tbz2", ".xz",
        ".txz", ".zst", ".z", ".ar", ".cab", ".iso", ".dmg", ".jar", ".war", ".apk", ".docx",
        ".xlsx", ".pptx", ".odt", ".ods", ".odp",
    ];
    if nested.iter().any(|extension| lower.ends_with(extension)) {
        return Err(VaultError::ManagerUnsupported);
    }
    Ok(())
}

fn has_nested_archive_magic(prefix: &[u8]) -> bool {
    starts_with(prefix, b"PK\x03\x04")
        || starts_with(prefix, b"PK\x05\x06")
        || starts_with(prefix, b"PK\x07\x08")
        || starts_with(prefix, b"Rar!\x1a\x07")
        || starts_with(prefix, b"7z\xbc\xaf\x27\x1c")
        || starts_with(prefix, b"\x1f\x8b")
        || starts_with(prefix, b"\x1f\x9d")
        || starts_with(prefix, b"BZh")
        || starts_with(prefix, b"\xfd7zXZ\x00")
        || starts_with(prefix, b"\x28\xb5\x2f\xfd")
        || starts_with(prefix, b"!<arch>\n")
        || starts_with(prefix, b"MSCF")
        || (prefix.len() >= 262 && &prefix[257..262] == b"ustar")
}

fn starts_with(bytes: &[u8], signature: &[u8]) -> bool {
    bytes.len() >= signature.len() && &bytes[..signature.len()] == signature
}

fn is_cbz_image(name: &str) -> bool {
    let Some((_, extension)) = file_name(name).rsplit_once('.') else {
        return false;
    };
    ["jpg", "jpeg", "png", "webp", "gif", "bmp"]
        .iter()
        .any(|allowed| extension.eq_ignore_ascii_case(allowed))
}

fn file_name(name: &str) -> &str {
    name.rsplit_once('/').map_or(name, |(_, name)| name)
}

fn natural_compare(left: &str, right: &str) -> Ordering {
    let left = left.as_bytes();
    let right = right.as_bytes();
    let mut li = 0;
    let mut ri = 0;
    while li < left.len() && ri < right.len() {
        if left[li].is_ascii_digit() && right[ri].is_ascii_digit() {
            let left_start = li;
            let right_start = ri;
            while li < left.len() && left[li].is_ascii_digit() {
                li += 1;
            }
            while ri < right.len() && right[ri].is_ascii_digit() {
                ri += 1;
            }
            let left_digits = trim_leading_zeroes(&left[left_start..li]);
            let right_digits = trim_leading_zeroes(&right[right_start..ri]);
            let order = left_digits
                .len()
                .cmp(&right_digits.len())
                .then_with(|| left_digits.cmp(right_digits));
            if order != Ordering::Equal {
                return order;
            }
        } else {
            let order = left[li]
                .to_ascii_lowercase()
                .cmp(&right[ri].to_ascii_lowercase());
            if order != Ordering::Equal {
                return order;
            }
            li += 1;
            ri += 1;
        }
    }
    (left.len() - li)
        .cmp(&(right.len() - ri))
        .then_with(|| left.cmp(right))
}

fn trim_leading_zeroes(mut digits: &[u8]) -> &[u8] {
    while digits.first() == Some(&b'0') {
        digits = &digits[1..];
    }
    digits
}

struct BudgetReader<'a, R> {
    inner: R,
    entry_remaining: u64,
    total_remaining: &'a mut u64,
    limit_exceeded: bool,
}

impl<'a, R> BudgetReader<'a, R> {
    fn new(inner: R, entry_limit: u64, total_remaining: &'a mut u64) -> Self {
        Self {
            inner,
            entry_remaining: entry_limit,
            total_remaining,
            limit_exceeded: false,
        }
    }
}

impl<R: Read> Read for BudgetReader<'_, R> {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        if buffer.is_empty() {
            return Ok(0);
        }
        let available = self.entry_remaining.min(*self.total_remaining);
        if available == 0 {
            // Distinguish a clean EOF exactly at the limit from one more decompressed byte.
            let mut extra = Zeroizing::new([0_u8; 1]);
            if self.inner.read(&mut *extra)? == 0 {
                return Ok(0);
            }
            self.limit_exceeded = true;
            return Ok(0);
        }
        let allowed = available.min(buffer.len() as u64) as usize;
        let count = self.inner.read(&mut buffer[..allowed])?;
        self.entry_remaining -= count as u64;
        *self.total_remaining -= count as u64;
        Ok(count)
    }
}

fn parse_container(bytes: &[u8]) -> Result<String> {
    let mut xml = XmlReader::new(bytes);
    let mut in_rootfiles = false;
    let mut package_opf = None;
    let mut fallback_opf = None;
    while let Some(event) = xml.next()? {
        match event {
            Event::Start(element) => {
                let name = element.name();
                if xml.depth == 1 {
                    if !is_xml_name(&name, "container") {
                        return Err(VaultError::ManagerCorrupt);
                    }
                } else if is_xml_name(&name, "rootfiles") && xml.depth == 2 {
                    in_rootfiles = true;
                } else if is_xml_name(&name, "rootfile") && xml.depth == 3 && in_rootfiles {
                    let value = required_attribute(&element, "full-path")?;
                    let normalized = resolve_reference("", &value)?;
                    if optional_attribute(&element, "media-type")?.as_deref()
                        == Some("application/oebps-package+xml")
                    {
                        if package_opf.is_none() {
                            package_opf = Some(normalized);
                        }
                    } else if fallback_opf.is_none() {
                        fallback_opf = Some(normalized);
                    }
                }
            }
            Event::End(element) => {
                if is_xml_name(&element.name(), "rootfiles") && xml.depth == 1 {
                    in_rootfiles = false;
                }
            }
            Event::DocType(_) => {
                return Err(VaultError::ManagerUnsupported);
            }
            _ => {}
        }
    }
    package_opf
        .or(fallback_opf)
        .ok_or(VaultError::ManagerCorrupt)
}

#[derive(Debug)]
struct ManifestItem {
    name: String,
    media_type: String,
}

#[derive(Default)]
struct ParsedPackage {
    items: Vec<ManifestItem>,
    item_indexes: HashMap<String, usize>,
    spine: Vec<usize>,
    cover: Option<usize>,
}

fn parse_package(
    bytes: &[u8],
    opf_name: &str,
    entries: &HashMap<String, EntryInfo>,
) -> Result<ParsedPackage> {
    let opf_directory = parent_directory(opf_name);
    let mut xml = XmlReader::new(bytes);
    let mut parsed = ParsedPackage::default();
    let mut in_metadata = false;
    let mut in_manifest = false;
    let mut in_spine = false;
    let mut metadata_cover = None;

    while let Some(event) = xml.next()? {
        match event {
            Event::Start(element) => {
                let name = element.name();
                if xml.depth == 1 {
                    if !is_xml_name(&name, "package") {
                        return Err(VaultError::ManagerCorrupt);
                    }
                } else if xml.depth == 2 {
                    in_metadata = is_xml_name(&name, "metadata");
                    in_manifest = is_xml_name(&name, "manifest");
                    in_spine = is_xml_name(&name, "spine");
                } else if xml.depth == 3 && in_manifest && is_xml_name(&name, "item") {
                    let id = required_attribute(&element, "id")?;
                    if id.chars().any(char::is_whitespace) {
                        return Err(VaultError::ManagerCorrupt);
                    }
                    let href = required_attribute(&element, "href")?;
                    let media_type = required_attribute(&element, "media-type")?;
                    let name = resolve_reference(opf_directory, &href)?;
                    if !entries.contains_key(&name) {
                        return Err(VaultError::ManagerCorrupt);
                    }
                    if media_type.to_ascii_lowercase().contains("encrypted")
                        || media_type == "application/vnd.adobe.adept+xml"
                    {
                        return Err(VaultError::ManagerUnsupported);
                    }
                    if parsed
                        .item_indexes
                        .insert(id.clone(), parsed.items.len())
                        .is_some()
                    {
                        return Err(VaultError::ManagerCorrupt);
                    }
                    let cover_image =
                        optional_attribute(&element, "properties")?.is_some_and(|properties| {
                            properties
                                .split_ascii_whitespace()
                                .any(|value| value == "cover-image")
                        });
                    if cover_image && parsed.cover.is_none() && is_cover_media_type(&media_type) {
                        parsed.cover = Some(parsed.items.len());
                    }
                    parsed.items.push(ManifestItem { name, media_type });
                    if parsed.items.len() > MAX_DOCUMENT_ENTRIES {
                        return Err(VaultError::ManagerLimit);
                    }
                } else if xml.depth == 3 && in_spine && is_xml_name(&name, "itemref") {
                    let idref = required_attribute(&element, "idref")?;
                    let linear = optional_attribute(&element, "linear")?;
                    if linear.as_deref() == Some("no") {
                        continue;
                    }
                    let index = parsed
                        .item_indexes
                        .get(&idref)
                        .copied()
                        .ok_or(VaultError::ManagerCorrupt)?;
                    parsed.spine.push(index);
                    if parsed.spine.len() > MAX_DOCUMENT_ENTRIES {
                        return Err(VaultError::ManagerLimit);
                    }
                } else if xml.depth == 3
                    && in_metadata
                    && is_xml_name(&name, "meta")
                    && optional_attribute(&element, "name")?.as_deref() == Some("cover")
                {
                    metadata_cover = Some(required_attribute(&element, "content")?);
                }
            }
            Event::End(element) => {
                let name = element.name();
                if xml.depth == 1 {
                    if is_xml_name(&name, "metadata") {
                        in_metadata = false;
                    } else if is_xml_name(&name, "manifest") {
                        in_manifest = false;
                    } else if is_xml_name(&name, "spine") {
                        in_spine = false;
                    }
                }
            }
            Event::DocType(_) => {
                return Err(VaultError::ManagerUnsupported);
            }
            _ => {}
        }
    }
    if parsed.items.is_empty() || parsed.spine.is_empty() {
        return Err(VaultError::ManagerCorrupt);
    }
    if let Some(id) = metadata_cover {
        let index = parsed
            .item_indexes
            .get(&id)
            .copied()
            .ok_or(VaultError::ManagerCorrupt)?;
        if !is_cover_media_type(&parsed.items[index].media_type) {
            return Err(VaultError::ManagerCorrupt);
        }
        parsed.cover = Some(index);
    }
    Ok(parsed)
}

fn is_cover_media_type(media_type: &str) -> bool {
    matches!(
        media_type,
        "image/jpeg" | "image/png" | "image/webp" | "image/gif" | "image/bmp"
    )
}

fn is_epub_document_media_type(media_type: &str) -> bool {
    matches!(media_type, "application/xhtml+xml" | "text/html")
}

fn is_epub_resource_media_type(media_type: &str) -> bool {
    is_epub_document_media_type(media_type)
        || matches!(
            media_type,
            "text/css"
                | "image/jpeg"
                | "image/png"
                | "image/webp"
                | "image/gif"
                | "image/bmp"
                | "font/woff"
                | "font/woff2"
                | "font/ttf"
                | "font/otf"
                | "application/font-woff"
                | "application/font-woff2"
                | "application/x-font-ttf"
                | "application/x-font-opentype"
        )
}

fn optional_attribute(element: &BytesStart<'_>, wanted: &str) -> Result<Option<String>> {
    let mut found = None;
    for attribute in element.attributes() {
        let attribute = attribute.map_err(|_| VaultError::ManagerCorrupt)?;
        if attribute.key.local_name().as_ref() == wanted.as_bytes() {
            if found.is_some() {
                return Err(VaultError::ManagerCorrupt);
            }
            let raw = String::from_utf8(attribute.value.into_owned())
                .map_err(|_| VaultError::ManagerCorrupt)?;
            found = Some(
                quick_xml::escape::unescape(&raw)
                    .map(|value| value.into_owned())
                    .map_err(|_| VaultError::ManagerCorrupt)?,
            );
        }
    }
    Ok(found)
}

fn required_attribute(element: &BytesStart<'_>, wanted: &str) -> Result<String> {
    optional_attribute(element, wanted)?
        .filter(|value| !value.is_empty())
        .ok_or(VaultError::ManagerCorrupt)
}

fn is_xml_name(name: &QName<'_>, wanted: &str) -> bool {
    name.local_name().as_ref() == wanted.as_bytes()
}

fn parent_directory(name: &str) -> &str {
    name.rsplit_once('/').map_or("", |(directory, _)| directory)
}

/// Resolves an EPUB URI reference without touching the filesystem. Internal `..` components are
/// allowed only when they remain inside the archive; absolute URIs and escapes are rejected.
fn resolve_reference(base: &str, reference: &str) -> Result<String> {
    let without_suffix = reference
        .split(['#', '?'])
        .next()
        .ok_or(VaultError::ManagerCorrupt)?;
    let decoded = percent_decode(without_suffix)?;
    if decoded.starts_with('/')
        || decoded.starts_with('\\')
        || decoded.contains('\\')
        || decoded.contains(':')
        || decoded.chars().any(char::is_control)
    {
        return Err(VaultError::ManagerCorrupt);
    }
    let mut components: Vec<&str> = base
        .split('/')
        .filter(|component| !component.is_empty())
        .collect();
    for component in decoded.split('/') {
        match component {
            "" | "." => {}
            ".." => {
                if components.pop().is_none() {
                    return Err(VaultError::ManagerCorrupt);
                }
            }
            value => components.push(value),
        }
    }
    if components.is_empty() {
        return Err(VaultError::ManagerCorrupt);
    }
    let name = components.join("/");
    validate_entry_name(&name)?;
    reject_nested_archive_name(&name)?;
    Ok(name)
}

fn percent_decode(value: &str) -> Result<String> {
    let bytes = value.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            if index + 2 >= bytes.len() {
                return Err(VaultError::ManagerCorrupt);
            }
            let high = hex_value(bytes[index + 1]).ok_or(VaultError::ManagerCorrupt)?;
            let low = hex_value(bytes[index + 2]).ok_or(VaultError::ManagerCorrupt)?;
            decoded.push((high << 4) | low);
            index += 3;
        } else {
            decoded.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8(decoded).map_err(|_| VaultError::ManagerCorrupt)
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

struct XmlReader<'a> {
    reader: quick_xml::Reader<&'a [u8]>,
    depth: usize,
    events: usize,
    root_seen: bool,
}

impl<'a> XmlReader<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        let mut reader = quick_xml::Reader::from_reader(bytes);
        reader.config_mut().expand_empty_elements = true;
        Self {
            reader,
            depth: 0,
            events: 0,
            root_seen: false,
        }
    }

    fn next(&mut self) -> Result<Option<Event<'a>>> {
        if self.depth == 0 && self.root_seen {
            // Consume the real EOF so trailing second roots or garbage cannot be hidden.
            loop {
                self.events = self
                    .events
                    .checked_add(1)
                    .filter(|events| *events <= MAX_XML_EVENTS)
                    .ok_or(VaultError::ManagerLimit)?;
                match self.reader.read_event() {
                    Ok(Event::Eof) => return Ok(None),
                    Ok(Event::Text(text))
                        if text
                            .iter()
                            .all(|byte| matches!(*byte, b' ' | b'\t' | b'\r' | b'\n')) =>
                    {
                        continue;
                    }
                    Ok(Event::Comment(_) | Event::PI(_)) => continue,
                    _ => return Err(VaultError::ManagerCorrupt),
                }
            }
        }
        self.events = self
            .events
            .checked_add(1)
            .filter(|events| *events <= MAX_XML_EVENTS)
            .ok_or(VaultError::ManagerLimit)?;
        let event = self
            .reader
            .read_event()
            .map_err(|_| VaultError::ManagerCorrupt)?;
        match &event {
            Event::Start(_) => {
                self.depth = self.depth.checked_add(1).ok_or(VaultError::ManagerLimit)?;
                if self.depth > MAX_XML_DEPTH {
                    return Err(VaultError::ManagerLimit);
                }
                if self.depth == 1 {
                    if self.root_seen {
                        return Err(VaultError::ManagerCorrupt);
                    }
                    self.root_seen = true;
                }
            }
            Event::End(_) => {
                self.depth = self
                    .depth
                    .checked_sub(1)
                    .ok_or(VaultError::ManagerCorrupt)?;
            }
            Event::Eof => {
                if self.depth != 0 || !self.root_seen {
                    return Err(VaultError::ManagerCorrupt);
                }
                return Ok(None);
            }
            _ => {}
        }
        Ok(Some(event))
    }
}

fn map_zip_error(error: ZipError) -> VaultError {
    match error {
        ZipError::InvalidPassword | ZipError::UnsupportedArchive(_) => {
            VaultError::ManagerUnsupported
        }
        _ => VaultError::ManagerCorrupt,
    }
}

fn map_zip_read_error(error: std::io::Error) -> VaultError {
    if matches!(
        error.kind(),
        std::io::ErrorKind::InvalidInput | std::io::ErrorKind::Unsupported
    ) {
        VaultError::ManagerUnsupported
    } else {
        VaultError::ManagerCorrupt
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use std::io::{Cursor, Read, Write};

    use zip::CompressionMethod;
    use zip::write::SimpleFileOptions;
    use zip::write::ZipWriter;

    use super::*;

    fn zip_bytes(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        for (name, bytes) in entries {
            writer.start_file(*name, options).unwrap();
            writer.write_all(bytes).unwrap();
        }
        writer.finish().unwrap().into_inner()
    }

    fn parse_cbz(bytes: Vec<u8>) -> Result<CbzDocumentForTest<Cursor<Vec<u8>>>> {
        open_cbz_archive(ZipArchive::new(Cursor::new(bytes)).unwrap())
    }

    fn parse_epub(bytes: Vec<u8>) -> Result<EpubDocumentForTest<Cursor<Vec<u8>>>> {
        open_epub_archive(ZipArchive::new(Cursor::new(bytes)).unwrap())
    }

    fn central_directory_offset(bytes: &[u8]) -> usize {
        bytes
            .windows(4)
            .position(|signature| signature == b"PK\x01\x02")
            .unwrap()
    }

    fn patch_central_sizes(bytes: &mut [u8], compressed_size: u32, uncompressed_size: u32) {
        let offset = central_directory_offset(bytes);
        bytes[offset + 20..offset + 24].copy_from_slice(&compressed_size.to_le_bytes());
        bytes[offset + 24..offset + 28].copy_from_slice(&uncompressed_size.to_le_bytes());
    }

    fn patch_all_central_sizes(bytes: &mut [u8], compressed_size: u32, uncompressed_size: u32) {
        let offsets: Vec<usize> = bytes
            .windows(4)
            .enumerate()
            .filter_map(|(offset, signature)| (signature == b"PK\x01\x02").then_some(offset))
            .collect();
        for offset in offsets {
            bytes[offset + 20..offset + 24].copy_from_slice(&compressed_size.to_le_bytes());
            bytes[offset + 24..offset + 28].copy_from_slice(&uncompressed_size.to_le_bytes());
        }
    }

    #[test]
    fn cbz_filters_images_and_sorts_naturally() {
        let bytes = zip_bytes(&[
            ("vol/page10.JPG", b"ten"),
            ("vol/page2.png", b"two"),
            ("vol/page1.webp", b"one"),
            ("vol/notes.txt", b"ignored"),
            ("vol/page01.gif", b"zero one"),
            ("vol/page100000000000000000000.jpg", b"huge"),
        ]);
        let mut document = parse_cbz(bytes).unwrap();
        let names: Vec<_> = document
            .pages
            .iter()
            .map(|entry| entry.name.as_str())
            .collect();
        assert_eq!(
            names,
            [
                "vol/page01.gif",
                "vol/page1.webp",
                "vol/page2.png",
                "vol/page10.JPG",
                "vol/page100000000000000000000.jpg",
            ]
        );
        assert_eq!(
            document
                .backend
                .read_entry(&document.pages[2])
                .unwrap()
                .as_slice(),
            b"two"
        );
    }

    #[test]
    fn malicious_entry_paths_are_rejected() {
        for name in [
            "../evil.jpg",
            "/absolute.jpg",
            "..\\evil.jpg",
            "C:/evil.jpg",
            "a/./b.jpg",
        ] {
            let bytes = zip_bytes(&[(name, b"data")]);
            assert!(
                matches!(parse_cbz(bytes), Err(VaultError::ManagerCorrupt)),
                "{name}"
            );
        }
    }

    #[test]
    fn nested_archives_are_rejected_by_name_and_magic() {
        let named = zip_bytes(&[("nested.zip", b"not reached")]);
        assert!(matches!(
            parse_cbz(named),
            Err(VaultError::ManagerUnsupported)
        ));
        let renamed = zip_bytes(&[("page1.jpg", b"PK\x03\x04disguised")]);
        assert!(matches!(
            parse_cbz(renamed),
            Err(VaultError::ManagerUnsupported)
        ));
    }

    #[test]
    fn forged_entry_sizes_are_rejected_before_decompression() {
        let mut oversized = zip_bytes(&[("page1.jpg", b"x")]);
        patch_central_sizes(&mut oversized, 1, (MAX_DOCUMENT_ENTRY_BYTES + 1) as u32);
        assert!(matches!(
            parse_cbz(oversized),
            Err(VaultError::ManagerLimit)
        ));

        let mut high_ratio = zip_bytes(&[("page1.jpg", b"x")]);
        patch_central_sizes(&mut high_ratio, 1, 101);
        assert!(matches!(
            parse_cbz(high_ratio),
            Err(VaultError::ManagerLimit)
        ));
    }

    #[test]
    fn forged_total_size_is_rejected() {
        let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        for index in 0..17 {
            writer
                .start_file(format!("page{index}.jpg"), options)
                .unwrap();
            writer.write_all(b"x").unwrap();
        }
        let mut bytes = writer.finish().unwrap().into_inner();
        patch_all_central_sizes(&mut bytes, 1, MAX_DOCUMENT_ENTRY_BYTES as u32);
        assert!(matches!(parse_cbz(bytes), Err(VaultError::ManagerLimit)));
    }

    #[test]
    fn declared_and_streaming_limits_are_enforced() {
        assert!(validate_entry_count(MAX_DOCUMENT_ENTRIES).is_ok());
        assert!(matches!(
            validate_entry_count(MAX_DOCUMENT_ENTRIES + 1),
            Err(VaultError::ManagerLimit)
        ));
        assert!(matches!(
            validate_entry_metadata(false, false, 1, MAX_DOCUMENT_ENTRY_BYTES + 1),
            Err(VaultError::ManagerLimit)
        ));
        assert!(matches!(
            validate_entry_metadata(false, false, 1, 101),
            Err(VaultError::ManagerLimit)
        ));
        assert!(matches!(
            validate_entry_metadata(false, false, 0, 1),
            Err(VaultError::ManagerLimit)
        ));
        assert!(validate_entry_metadata(false, false, 1, 100).is_ok());
        assert!(validate_entry_metadata(true, false, 100, 1).is_err());
        assert!(matches!(
            checked_total(MAX_DOCUMENT_TOTAL_BYTES, 1),
            Err(VaultError::ManagerLimit)
        ));

        let mut remaining = 4;
        let limit_exceeded = {
            let mut reader = BudgetReader::new(Cursor::new(b"abcdef"), 6, &mut remaining);
            let mut output = Vec::new();
            reader.read_to_end(&mut output).unwrap();
            assert_eq!(output, b"abcd");
            reader.limit_exceeded
        };
        assert_eq!(remaining, 0);
        assert!(limit_exceeded);
    }

    #[test]
    fn epub_uses_manifest_cover_and_spine_order() {
        let container = br#"<?xml version="1.0"?>
<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
  <rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles>
</container>"#;
        let opf = br#"<?xml version="1.0"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="book-id">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:identifier id="book-id">id</dc:identifier>
    <meta name="cover" content="cover-id"/></metadata>
  <manifest>
    <item id="ch2" href="Text/ch2.xhtml" media-type="application/xhtml+xml"/>
    <item id="cover-id" href="Images/cover.jpg" media-type="image/jpeg"/>
    <item id="ch1" href="Text/ch1.xhtml" media-type="application/xhtml+xml"/>
  </manifest>
  <spine><itemref idref="ch1"/><itemref idref="ch2"/></spine>
</package>"#;
        let bytes = zip_bytes(&[
            (CONTAINER_PATH, container),
            ("OEBPS/content.opf", opf),
            ("OEBPS/Text/ch1.xhtml", b"<html/>"),
            ("OEBPS/Text/ch2.xhtml", b"<html/>"),
            ("OEBPS/Images/cover.jpg", b"jpeg"),
            ("mimetype", b"application/epub+zip"),
        ]);
        let document = parse_epub(bytes).unwrap();
        assert_eq!(document.cover.unwrap().name, "OEBPS/Images/cover.jpg");
        assert_eq!(
            document
                .spine
                .iter()
                .map(|entry| entry.name.as_str())
                .collect::<Vec<_>>(),
            ["OEBPS/Text/ch1.xhtml", "OEBPS/Text/ch2.xhtml"]
        );
    }

    #[test]
    fn epub_cover_property_and_uri_escaping_work() {
        let container =
            br#"<container><rootfiles><rootfile full-path="book.opf"/></rootfiles></container>"#;
        let opf = br#"<package><manifest>
<item id="cover" href="Images/my%20cover.png" media-type="image/png" properties="cover-image"/>
<item id="chapter" href="chapter.xhtml" media-type="application/xhtml+xml"/>
</manifest><spine><itemref idref="chapter"/></spine></package>"#;
        let bytes = zip_bytes(&[
            (CONTAINER_PATH, container),
            ("book.opf", opf),
            ("Images/my cover.png", b"png"),
            ("chapter.xhtml", b"html"),
        ]);
        let document = parse_epub(bytes).unwrap();
        assert_eq!(document.cover.unwrap().name, "Images/my cover.png");
    }

    #[test]
    fn epub_rejects_traversal_unknown_spine_and_doctype() {
        let container = br#"<container><rootfiles><rootfile full-path="OEBPS/book.opf"/></rootfiles></container>"#;
        let traversal = br#"<package><manifest><item id="x" href="../../escape.xhtml" media-type="application/xhtml+xml"/></manifest><spine><itemref idref="x"/></spine></package>"#;
        let bytes = zip_bytes(&[(CONTAINER_PATH, container), ("OEBPS/book.opf", traversal)]);
        assert!(matches!(parse_epub(bytes), Err(VaultError::ManagerCorrupt)));

        let unknown = br#"<package><manifest><item id="x" href="x.xhtml" media-type="application/xhtml+xml"/></manifest><spine><itemref idref="missing"/></spine></package>"#;
        let bytes = zip_bytes(&[
            (CONTAINER_PATH, container),
            ("OEBPS/book.opf", unknown),
            ("OEBPS/x.xhtml", b"html"),
        ]);
        assert!(matches!(parse_epub(bytes), Err(VaultError::ManagerCorrupt)));

        let doctype = br#"<!DOCTYPE package [<!ENTITY x SYSTEM "file:///etc/passwd">]><package><manifest/><spine/></package>"#;
        assert!(matches!(
            parse_package(doctype, "book.opf", &HashMap::new()),
            Err(VaultError::ManagerUnsupported)
        ));
    }
}
