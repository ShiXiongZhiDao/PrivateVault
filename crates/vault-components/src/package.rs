use std::collections::BTreeSet;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::Path;

use sha2::{Digest, Sha256};
use zeroize::Zeroizing;
use zip::ZipArchive;

use crate::model::{
    ComponentFile, ComponentManifest, MAX_MANIFEST_BYTES, MAX_SIGNATURE_BYTES, PackageInfo,
    validate_archive_path, validate_data_path,
};
use crate::trust::{TrustStore, verify_manifest};
use crate::{Error, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InstallLimits {
    pub max_package_size: u64,
    pub max_extracted_size: u64,
    pub max_file_count: usize,
    pub max_single_file_size: u64,
}

impl Default for InstallLimits {
    fn default() -> Self {
        Self {
            max_package_size: 512 * 1024 * 1024,
            max_extracted_size: 2 * 1024 * 1024 * 1024,
            max_file_count: 4_096,
            max_single_file_size: 512 * 1024 * 1024,
        }
    }
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut output = String::with_capacity(64);
    for byte in digest {
        use std::fmt::Write;
        let _ = write!(&mut output, "{byte:02x}");
    }
    output
}

pub fn verify_package(bytes: &[u8], package: &PackageInfo) -> Result<()> {
    if bytes.len() as u64 != package.size {
        return Err(Error::LimitExceeded(
            "package size does not match catalog".into(),
        ));
    }
    if !sha256_hex(bytes).eq_ignore_ascii_case(&package.sha256) {
        return Err(Error::HashMismatch {
            path: package.url.clone(),
        });
    }
    Ok(())
}

pub(crate) struct ExtractedPackage {
    pub manifest: ComponentManifest,
    pub key_id: String,
}

pub(crate) fn extract_and_verify(
    package: &[u8],
    destination: &Path,
    trust: &TrustStore,
    revoked_keys: &[String],
    app_version: &semver::Version,
    limits: &InstallLimits,
) -> Result<ExtractedPackage> {
    if package.len() as u64 > limits.max_package_size {
        return Err(Error::LimitExceeded("package size".into()));
    }
    let mut archive = ZipArchive::new(std::io::Cursor::new(package))?;
    if archive.len() > limits.max_file_count.saturating_add(64) {
        return Err(Error::LimitExceeded("archive entry count".into()));
    }

    let mut names = BTreeSet::new();
    let mut file_count = 0_usize;
    let mut extracted_size = 0_u64;
    for index in 0..archive.len() {
        let file = archive.by_index(index)?;
        if file.encrypted() {
            return Err(Error::InvalidManifest(
                "encrypted ZIP entries are not allowed".into(),
            ));
        }
        let name = file.name()?.into_owned();
        validate_archive_path(&name)?;
        if !names.insert(name.clone()) {
            return Err(Error::UnexpectedFile(format!("duplicate ZIP entry {name}")));
        }
        validate_package_entry(&name, file.is_dir())?;
        validate_unix_mode(file.unix_mode(), file.is_dir())?;
        if file.is_symlink() {
            return Err(Error::UnsafePath(format!("symbolic link {name}")));
        }
        if file.is_dir() {
            continue;
        }
        file_count += 1;
        if file_count > limits.max_file_count {
            return Err(Error::LimitExceeded("file count".into()));
        }
        if file.size() > limits.max_single_file_size {
            return Err(Error::LimitExceeded(format!("single file {name}")));
        }
        extracted_size = extracted_size
            .checked_add(file.size())
            .ok_or_else(|| Error::LimitExceeded("extracted size".into()))?;
        if extracted_size > limits.max_extracted_size {
            return Err(Error::LimitExceeded("extracted size".into()));
        }
    }

    let manifest_bytes = read_entry(&mut archive, "manifest.json", MAX_MANIFEST_BYTES as u64)?;
    let signature_bytes = read_entry(&mut archive, "manifest.minisig", MAX_SIGNATURE_BYTES as u64)?;
    let (manifest, verified) = verify_manifest(
        manifest_bytes.as_slice(),
        signature_bytes.as_slice(),
        trust,
        revoked_keys,
    )?;
    manifest.check_application(app_version)?;
    validate_file_set(&manifest, &names)?;

    atomic_package_write(
        &destination.join("manifest.json"),
        manifest_bytes.as_slice(),
    )?;
    atomic_package_write(
        &destination.join("manifest.minisig"),
        signature_bytes.as_slice(),
    )?;
    for relative in &manifest.files {
        let target = destination.join(relative.path.replace('/', std::path::MAIN_SEPARATOR_STR));
        create_safe_parent(&target)?;
        let file = archive.by_name(&relative.path)?;
        write_zip_file(file, &target, relative.size, limits.max_single_file_size)?;
    }
    verify_files(&manifest, destination)?;
    Ok(ExtractedPackage {
        manifest,
        key_id: verified.key_id,
    })
}

fn validate_package_entry(name: &str, directory: bool) -> Result<()> {
    if matches!(name, "manifest.json" | "manifest.minisig") && !directory {
        return Ok(());
    }
    if directory
        && (name == "payload/"
            || name == "licenses/"
            || name.starts_with("payload/")
            || name.starts_with("licenses/"))
    {
        return Ok(());
    }
    if !directory && (name.starts_with("payload/") || name.starts_with("licenses/")) {
        validate_data_path(name, false)?;
        return Ok(());
    }
    Err(Error::UnexpectedFile(name.into()))
}

fn validate_unix_mode(mode: Option<u32>, directory: bool) -> Result<()> {
    if let Some(mode) = mode {
        const KIND_MASK: u32 = 0o170_000;
        let kind = mode & KIND_MASK;
        let allowed = if directory { 0o040_000 } else { 0o100_000 };
        if kind != 0 && kind != allowed {
            return Err(Error::UnsafePath("non-regular ZIP entry".into()));
        }
    }
    Ok(())
}

fn read_entry(
    archive: &mut ZipArchive<std::io::Cursor<&[u8]>>,
    name: &str,
    maximum: u64,
) -> Result<Zeroizing<Vec<u8>>> {
    let mut file = archive.by_name(name)?;
    if file.is_dir() || file.size() > maximum {
        return Err(Error::LimitExceeded(name.into()));
    }
    let mut bytes = Zeroizing::new(Vec::with_capacity(file.size() as usize));
    (&mut file)
        .take(maximum + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| Error::io(name, error))?;
    if bytes.len() as u64 > maximum {
        return Err(Error::LimitExceeded(name.into()));
    }
    Ok(bytes)
}

fn validate_file_set(manifest: &ComponentManifest, names: &BTreeSet<String>) -> Result<()> {
    let expected: BTreeSet<&str> = manifest
        .files
        .iter()
        .map(|file| file.path.as_str())
        .collect();
    let actual: BTreeSet<&str> = names
        .iter()
        .filter(|name| name.starts_with("payload/") || name.starts_with("licenses/"))
        .filter(|name| !name.ends_with('/'))
        .map(String::as_str)
        .collect();
    for path in &expected {
        if !actual.contains(path) {
            return Err(Error::MissingFile((*path).into()));
        }
    }
    for path in &actual {
        if !expected.contains(path) {
            return Err(Error::UnexpectedFile((*path).into()));
        }
    }
    Ok(())
}

fn create_safe_parent(target: &Path) -> Result<()> {
    let parent = target
        .parent()
        .ok_or_else(|| Error::UnsafePath(target.display().to_string()))?;
    fs::create_dir_all(parent).map_err(|error| Error::io(parent, error))?;
    ensure_no_reparse(parent)?;
    Ok(())
}

fn ensure_no_reparse(path: &Path) -> Result<()> {
    let metadata = fs::symlink_metadata(path).map_err(|error| Error::io(path, error))?;
    if metadata.file_type().is_symlink() || is_reparse_point(&metadata) {
        return Err(Error::UnsafePath(path.display().to_string()));
    }
    Ok(())
}

fn write_zip_file(mut reader: impl Read, target: &Path, expected: u64, maximum: u64) -> Result<()> {
    if expected > maximum {
        return Err(Error::LimitExceeded(target.display().to_string()));
    }
    let mut output = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(target)
        .map_err(|error| Error::io(target, error))?;
    let mut written = 0_u64;
    let mut buffer = vec![0_u8; 64 * 1024];
    loop {
        let count = reader
            .read(&mut buffer)
            .map_err(|error| Error::io(target, error))?;
        if count == 0 {
            break;
        }
        written = written
            .checked_add(count as u64)
            .ok_or_else(|| Error::LimitExceeded(target.display().to_string()))?;
        if written > expected || written > maximum {
            return Err(Error::LimitExceeded(target.display().to_string()));
        }
        output
            .write_all(&buffer[..count])
            .map_err(|error| Error::io(target, error))?;
    }
    if written != expected {
        return Err(Error::HashMismatch {
            path: target.display().to_string(),
        });
    }
    output
        .sync_all()
        .map_err(|error| Error::io(target, error))?;
    ensure_no_reparse(target)?;
    Ok(())
}

fn atomic_package_write(path: &Path, bytes: &[u8]) -> Result<()> {
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|error| Error::io(path, error))?;
    file.write_all(bytes)
        .map_err(|error| Error::io(path, error))?;
    file.sync_all().map_err(|error| Error::io(path, error))
}

pub(crate) fn verify_files(manifest: &ComponentManifest, root: &Path) -> Result<()> {
    let expected: BTreeSet<&str> = manifest
        .files
        .iter()
        .map(|file| file.path.as_str())
        .collect();
    let mut actual = BTreeSet::new();
    collect_data_files(&root.join("payload"), "payload", &mut actual)?;
    collect_data_files(&root.join("licenses"), "licenses", &mut actual)?;
    for path in &expected {
        if !actual.contains(*path) {
            return Err(Error::MissingFile((*path).into()));
        }
    }
    for path in &actual {
        if !expected.contains(path.as_str()) {
            return Err(Error::UnexpectedFile(path.clone()));
        }
    }
    for file in &manifest.files {
        verify_file(root, file)?;
    }
    Ok(())
}

fn collect_data_files(directory: &Path, prefix: &str, output: &mut BTreeSet<String>) -> Result<()> {
    let metadata = fs::symlink_metadata(directory).map_err(|error| Error::io(directory, error))?;
    if !metadata.is_dir() || metadata.file_type().is_symlink() || is_reparse_point(&metadata) {
        return Err(Error::InvalidRegistry(format!(
            "unsafe data directory {}",
            directory.display()
        )));
    }
    for entry in fs::read_dir(directory).map_err(|error| Error::io(directory, error))? {
        let entry = entry.map_err(|error| Error::io(directory, error))?;
        let metadata = entry
            .metadata()
            .map_err(|error| Error::io(entry.path(), error))?;
        if metadata.file_type().is_symlink() || is_reparse_point(&metadata) {
            return Err(Error::UnsafePath(entry.path().display().to_string()));
        }
        let name = entry
            .file_name()
            .into_string()
            .map_err(|_| Error::UnsafePath(entry.path().display().to_string()))?;
        let relative = format!("{prefix}/{name}");
        validate_archive_path(&relative)?;
        if metadata.is_dir() {
            collect_data_files(&entry.path(), &relative, output)?;
        } else if metadata.is_file() {
            output.insert(relative);
        } else {
            return Err(Error::UnsafePath(entry.path().display().to_string()));
        }
    }
    Ok(())
}

fn verify_file(root: &Path, file: &ComponentFile) -> Result<()> {
    let path = root.join(file.path.replace('/', std::path::MAIN_SEPARATOR_STR));
    let metadata = fs::symlink_metadata(&path).map_err(|error| Error::io(&path, error))?;
    if !metadata.is_file() || metadata.file_type().is_symlink() || is_reparse_point(&metadata) {
        return Err(Error::UnsafePath(file.path.clone()));
    }
    if metadata.len() != file.size {
        return Err(Error::HashMismatch {
            path: file.path.clone(),
        });
    }
    let mut input = File::open(&path).map_err(|error| Error::io(&path, error))?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0_u8; 64 * 1024];
    loop {
        let count = input
            .read(&mut buffer)
            .map_err(|error| Error::io(&path, error))?;
        if count == 0 {
            break;
        }
        hasher.update(&buffer[..count]);
    }
    let digest = hasher.finalize();
    let mut hash = String::with_capacity(64);
    for byte in digest {
        use std::fmt::Write;
        let _ = write!(&mut hash, "{byte:02x}");
    }
    if !hash.eq_ignore_ascii_case(&file.sha256) {
        return Err(Error::HashMismatch {
            path: file.path.clone(),
        });
    }
    Ok(())
}

pub(crate) fn is_reparse_point(metadata: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
    }
    #[cfg(not(windows))]
    {
        let _ = metadata;
        false
    }
}
