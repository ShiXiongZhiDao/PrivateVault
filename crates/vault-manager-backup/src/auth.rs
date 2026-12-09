#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::{self, BufReader, Read, Seek, SeekFrom, Write};

use secrecy::ExposeSecret;
use vault_crypto::SecretKey;
use vault_manager_format::constants::{
    MAX_MANIFEST_CIPHERTEXT_LEN, PVMH_MAX_LEN, PVMH_MIN_LEN, PVO1_FOOTER_LEN, PVO1_HEADER_LEN,
    PVT1_HEADER_LEN,
};
use vault_manager_format::{
    FormatError, ObjectFooter, ObjectHeader, ThumbnailHeader, VaultHeader, block_plaintext_len,
    decrypt_chunk_with_key, decrypt_manifest, derive_chunk_key, object_file_len,
};
use vault_security::{Result, VaultError};

use crate::BackupCredential;
use crate::format::{self, BackupHeader, Entry, EntryKind, visit_backup};

pub(crate) struct Preflight {
    pub(crate) reader: BufReader<File>,
    pub(crate) header: BackupHeader,
    pub(crate) auth: Option<AuthenticatedVault>,
}

pub(crate) fn preflight(
    path: &std::path::Path,
    credential: Option<BackupCredential<'_>>,
) -> Result<Preflight> {
    preflight_file(vault_io::open_source_file(path.as_os_str())?, credential)
}

pub(crate) fn preflight_file(
    file: File,
    credential: Option<BackupCredential<'_>>,
) -> Result<Preflight> {
    let mut reader = BufReader::new(file);
    let mut metadata = Metadata::default();
    let header = visit_backup(&mut reader, |entry, data| metadata.collect(entry, data))?;
    let auth = match credential {
        Some(credential) => Some(AuthenticatedVault::from_metadata(
            &metadata, &header, credential,
        )?),
        None => None,
    };
    reader.seek(SeekFrom::Start(0))?;
    Ok(Preflight {
        reader,
        header,
        auth,
    })
}

#[derive(Default)]
struct Metadata {
    header: Option<Vec<u8>>,
    header_generation: Option<u64>,
    manifest: Option<Vec<u8>>,
    manifest_generation: Option<u64>,
}

impl Metadata {
    fn collect(&mut self, entry: &Entry, data: &mut dyn Read) -> Result<()> {
        match entry.kind()? {
            EntryKind::Header(generation) => {
                if self.header.is_some()
                    || !(PVMH_MIN_LEN as u64..=PVMH_MAX_LEN as u64).contains(&entry.file_len)
                {
                    return Err(VaultError::ManagerCorrupt);
                }
                self.header = Some(read_bounded(entry.file_len, data, &mut None)?);
                self.header_generation = Some(generation);
            }
            EntryKind::Manifest(generation) => {
                if self.manifest.is_some()
                    || entry.file_len > MAX_MANIFEST_CIPHERTEXT_LEN as u64 + 64
                {
                    return Err(VaultError::ManagerLimit);
                }
                self.manifest = Some(read_bounded(entry.file_len, data, &mut None)?);
                self.manifest_generation = Some(generation);
            }
            EntryKind::Object(_) | EntryKind::Thumbnail(_) => consume(data)?,
        }
        Ok(())
    }
}

pub(crate) struct AuthenticatedVault {
    vmk: SecretKey,
    vault_id: [u8; 16],
    object_sizes: BTreeMap<[u8; 16], u64>,
    thumb_assets: BTreeMap<[u8; 16], [u8; 16]>,
    required: BTreeSet<String>,
    metadata_paths: BTreeSet<String>,
    seen: BTreeSet<String>,
}

impl AuthenticatedVault {
    fn from_metadata(
        metadata: &Metadata,
        backup: &BackupHeader,
        credential: BackupCredential<'_>,
    ) -> Result<Self> {
        let header_bytes = metadata
            .header
            .as_deref()
            .ok_or(VaultError::ManagerCorrupt)?;
        let manifest_bytes = metadata
            .manifest
            .as_deref()
            .ok_or(VaultError::ManagerCorrupt)?;
        let header_generation = metadata
            .header_generation
            .ok_or(VaultError::ManagerCorrupt)?;
        let manifest_generation = metadata
            .manifest_generation
            .ok_or(VaultError::ManagerCorrupt)?;
        let header = VaultHeader::decode(header_bytes).map_err(map_metadata_error)?;
        if header.generation != header_generation || header.vault_id != backup.vault_id {
            return Err(VaultError::ManagerCorrupt);
        }
        let vmk = match credential {
            BackupCredential::Password(password) => header.unwrap_vmk_with_password(password),
            BackupCredential::Recovery(code) => header.unwrap_vmk_with_recovery(code),
        }
        .map_err(|error| match error {
            FormatError::AuthenticationFailed | FormatError::InvalidPassword => {
                VaultError::ManagerWrongPassword
            }
            FormatError::InvalidRecoveryCode => VaultError::InvalidInput("invalid recovery code"),
            FormatError::HeaderMacFailed => VaultError::ManagerCorrupt,
            other => map_metadata_error(other),
        })?;
        let (manifest, manifest_header) =
            decrypt_manifest(manifest_bytes, vmk.expose_secret()).map_err(map_metadata_error)?;
        if manifest_header.vault_id != header.vault_id
            || manifest_header.generation != manifest_generation
        {
            return Err(VaultError::ManagerCorrupt);
        }
        let mut object_sizes = BTreeMap::new();
        let mut thumb_assets = BTreeMap::new();
        let mut required = BTreeSet::new();
        for asset in &manifest.assets {
            object_sizes.insert(asset.object_id, asset.original_size);
            required.insert(format::object_path(&asset.object_id));
            if asset.thumb_id != [0; 16] {
                thumb_assets.insert(asset.thumb_id, asset.asset_id);
                required.insert(format::thumbnail_path(&asset.thumb_id));
            }
        }
        let metadata_paths = BTreeSet::from([
            format!("vault.{header_generation:020}.header"),
            format!("manifest.{manifest_generation:020}.pvm"),
        ]);
        Ok(Self {
            vmk,
            vault_id: header.vault_id,
            object_sizes,
            thumb_assets,
            required,
            metadata_paths,
            seen: BTreeSet::new(),
        })
    }

    pub(crate) fn process_entry(
        &mut self,
        entry: &Entry,
        data: &mut dyn Read,
        mut output: Option<&mut dyn Write>,
    ) -> Result<()> {
        match entry.kind()? {
            EntryKind::Header(_) | EntryKind::Manifest(_) => copy_data(data, &mut output)?,
            EntryKind::Object(object_id) => {
                self.process_object(entry, object_id, data, output)?;
            }
            EntryKind::Thumbnail(thumb_id) => {
                self.process_thumbnail(entry, thumb_id, data, output)?;
            }
        }
        self.seen.insert(entry.path.clone());
        Ok(())
    }

    pub(crate) fn finish(&self) -> Result<()> {
        if !self.metadata_paths.is_subset(&self.seen) || !self.required.is_subset(&self.seen) {
            return Err(VaultError::ManagerCorrupt);
        }
        Ok(())
    }

    fn process_object(
        &self,
        entry: &Entry,
        object_id: [u8; 16],
        data: &mut dyn Read,
        mut output: Option<&mut dyn Write>,
    ) -> Result<()> {
        let header_bytes = read_exact::<PVO1_HEADER_LEN>(data, &mut output)?;
        let header = ObjectHeader::decode(&header_bytes).map_err(map_content_error)?;
        if header.vault_id != self.vault_id || header.object_id != object_id {
            return Err(VaultError::ManagerCorrupt);
        }
        if self
            .object_sizes
            .get(&object_id)
            .is_some_and(|size| *size != header.plaintext_len)
        {
            return Err(VaultError::ManagerCorrupt);
        }
        let expected_len =
            object_file_len(header.plaintext_len, header.block_size).map_err(map_content_error)?;
        if entry.file_len != expected_len {
            return Err(VaultError::ManagerCorrupt);
        }
        let dek = header
            .unwrap_dek(self.vmk.expose_secret())
            .map_err(map_content_error)?;
        header
            .verify_mac(dek.expose_secret())
            .map_err(map_content_error)?;
        let digest = header.digest().map_err(map_content_error)?;
        let chunk_key = derive_chunk_key(dek.expose_secret()).map_err(map_content_error)?;
        for index in 0..header.block_count {
            let plain_len = block_plaintext_len(header.plaintext_len, header.block_size, index)
                .map_err(map_content_error)?;
            let ciphertext_len = plain_len.checked_add(16).ok_or(VaultError::ManagerLimit)?;
            let ciphertext = read_bounded(ciphertext_len as u64, data, &mut output)?;
            let _plaintext =
                decrypt_chunk_with_key(&chunk_key, &header, &digest, index, &ciphertext)
                    .map_err(map_content_error)?;
        }
        let footer_bytes = read_exact::<PVO1_FOOTER_LEN>(data, &mut output)?;
        let footer = ObjectFooter::decode(&footer_bytes).map_err(map_content_error)?;
        footer
            .verify_mac(dek.expose_secret())
            .map_err(map_content_error)?;
        if footer.header_digest != digest
            || footer.block_count != header.block_count
            || footer.plaintext_len != header.plaintext_len
        {
            return Err(VaultError::ManagerCorrupt);
        }
        Ok(())
    }

    fn process_thumbnail(
        &self,
        entry: &Entry,
        thumb_id: [u8; 16],
        data: &mut dyn Read,
        mut output: Option<&mut dyn Write>,
    ) -> Result<()> {
        let header_bytes = read_exact::<PVT1_HEADER_LEN>(data, &mut output)?;
        let header = ThumbnailHeader::decode(&header_bytes).map_err(map_content_error)?;
        if header.vault_id != self.vault_id || header.thumb_id != thumb_id {
            return Err(VaultError::ManagerCorrupt);
        }
        if self
            .thumb_assets
            .get(&thumb_id)
            .is_some_and(|asset_id| *asset_id != header.asset_id)
        {
            return Err(VaultError::ManagerCorrupt);
        }
        let ciphertext_len = (header.plain_len as usize)
            .checked_add(16)
            .ok_or(VaultError::ManagerLimit)?;
        if entry.file_len != (PVT1_HEADER_LEN + ciphertext_len) as u64 {
            return Err(VaultError::ManagerCorrupt);
        }
        let ciphertext = read_bounded(ciphertext_len as u64, data, &mut output)?;
        let _plaintext = header
            .decrypt(self.vmk.expose_secret(), &ciphertext)
            .map_err(map_content_error)?;
        Ok(())
    }
}

fn read_exact<const N: usize>(
    data: &mut dyn Read,
    output: &mut Option<&mut dyn Write>,
) -> Result<[u8; N]> {
    let mut bytes = [0u8; N];
    data.read_exact(&mut bytes).map_err(map_read_error)?;
    if let Some(output) = output.as_deref_mut() {
        output.write_all(&bytes)?;
    }
    Ok(bytes)
}

fn read_bounded(
    len: u64,
    data: &mut dyn Read,
    output: &mut Option<&mut dyn Write>,
) -> Result<Vec<u8>> {
    let len = usize::try_from(len).map_err(|_| VaultError::ManagerLimit)?;
    let mut bytes = Vec::new();
    bytes
        .try_reserve_exact(len)
        .map_err(|_| VaultError::ResourceExhausted)?;
    bytes.resize(len, 0);
    data.read_exact(&mut bytes).map_err(map_read_error)?;
    if let Some(output) = output.as_deref_mut() {
        output.write_all(&bytes)?;
    }
    Ok(bytes)
}
fn consume(data: &mut dyn Read) -> Result<()> {
    io::copy(data, &mut io::sink())?;
    Ok(())
}

fn copy_data(data: &mut dyn Read, output: &mut Option<&mut dyn Write>) -> Result<()> {
    match output.as_deref_mut() {
        Some(output) => {
            io::copy(data, output)?;
        }
        None => {
            io::copy(data, &mut io::sink())?;
        }
    }
    Ok(())
}

fn map_read_error(error: io::Error) -> VaultError {
    if error.kind() == io::ErrorKind::UnexpectedEof {
        VaultError::ManagerCorrupt
    } else {
        error.into()
    }
}

fn map_metadata_error(error: FormatError) -> VaultError {
    match error {
        FormatError::AuthenticationFailed => VaultError::ManagerCorrupt,
        FormatError::InvalidPassword => VaultError::ManagerWrongPassword,
        FormatError::InvalidRecoveryCode => VaultError::InvalidInput("invalid recovery code"),
        FormatError::HeaderMacFailed => VaultError::ManagerCorrupt,
        FormatError::UnsupportedFormat | FormatError::UnsupportedKdfParameters => {
            VaultError::ManagerUnsupported
        }
        FormatError::LimitExceeded(_) | FormatError::ResourceExhausted => VaultError::ManagerLimit,
        FormatError::Malformed(_) | FormatError::CryptographicOperationFailed => {
            VaultError::ManagerCorrupt
        }
    }
}

fn map_content_error(error: FormatError) -> VaultError {
    match error {
        FormatError::UnsupportedFormat | FormatError::UnsupportedKdfParameters => {
            VaultError::ManagerUnsupported
        }
        FormatError::LimitExceeded(_) | FormatError::ResourceExhausted => VaultError::ManagerLimit,
        _ => VaultError::ManagerCorrupt,
    }
}
