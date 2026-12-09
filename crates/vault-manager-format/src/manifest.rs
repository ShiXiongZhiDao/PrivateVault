#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};
use vault_crypto::{decrypt_aead_zeroizing, encrypt_aead, hkdf_sha256_zeroizing};
use zeroize::Zeroizing;

use crate::constants::{
    AEAD_TAG_LEN, ALGORITHM_SUITE_ID, FORMAT_VERSION, MANIFEST_AAD_PREFIX, MANIFEST_HEADER_LEN,
    MANIFEST_KDF_LABEL, MAX_ASSET_COUNT, MAX_FOLDER_COUNT, MAX_FOLDER_DEPTH,
    MAX_MANIFEST_PLAINTEXT_LEN, MAX_MIME_BYTES, MAX_NAME_BYTES, MAX_PROGRESS_BYTES, MAX_TAG_COUNT,
    MAX_TAG_NAME_BYTES, MAX_TAGS_PER_ASSET, MAX_VAULT_NAME_BYTES, PVM1_MAGIC, ZERO_ID,
};
use crate::encoding::{Decoder, Encoder, validate_plaintext_length};
use crate::error::FormatError;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Manifest {
    pub schema_version: u16,
    pub vault_name: Zeroizing<String>,
    pub created_at: i64,
    pub updated_at: i64,
    pub auto_lock_minutes: u32,
    pub default_sort: u8,
    pub view_mode: u8,
    pub folders: Vec<Folder>,
    pub tags: Vec<Tag>,
    pub assets: Vec<Asset>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Folder {
    pub id: [u8; 16],
    pub parent_id: [u8; 16],
    pub name: Zeroizing<String>,
    pub sort_order: u32,
    pub deleted: bool,
    pub deleted_at: i64,
    pub trash_group: [u8; 16],
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Tag {
    pub id: [u8; 16],
    pub name: Zeroizing<String>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Asset {
    pub asset_id: [u8; 16],
    pub name: Zeroizing<String>,
    pub original_size: u64,
    pub mime: Zeroizing<String>,
    pub folder_id: [u8; 16],
    pub tag_ids: Vec<[u8; 16]>,
    pub favorite: bool,
    pub imported_at: i64,
    pub object_id: [u8; 16],
    pub thumb_id: [u8; 16],
    pub deleted: bool,
    pub deleted_at: i64,
    pub trash_group: [u8; 16],
    pub progress: Zeroizing<String>,
    pub progress_at: i64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ManifestHeader {
    pub vault_id: [u8; 16],
    pub generation: u64,
    pub nonce: [u8; 24],
    pub payload_len: u64,
}

impl Manifest {
    pub fn empty(vault_name: String, created_at: i64) -> Self {
        Self {
            schema_version: 1,
            vault_name: Zeroizing::new(vault_name),
            created_at,
            updated_at: created_at,
            auto_lock_minutes: 10,
            default_sort: 0,
            view_mode: 0,
            folders: Vec::new(),
            tags: Vec::new(),
            assets: Vec::new(),
        }
    }

    pub fn touch(&mut self, now: i64) {
        self.updated_at = now;
    }
}

pub fn encode_manifest(manifest: &Manifest) -> Result<Vec<u8>, FormatError> {
    validate_manifest(manifest)?;
    let mut encoder = Encoder::new(MAX_MANIFEST_PLAINTEXT_LEN);
    encoder.put_u16(manifest.schema_version)?;
    encoder.put_string(&manifest.vault_name, MAX_VAULT_NAME_BYTES, false)?;
    encoder.put_i64(manifest.created_at)?;
    encoder.put_i64(manifest.updated_at)?;
    encoder.put_u32(manifest.auto_lock_minutes)?;
    encoder.put_u8(manifest.default_sort)?;
    encoder.put_u8(manifest.view_mode)?;

    let mut folders: Vec<&Folder> = manifest.folders.iter().collect();
    folders.sort_unstable_by_key(|folder| folder.id);
    encoder.put_u32(
        u32::try_from(folders.len())
            .map_err(|_| FormatError::LimitExceeded("folder count exceeds u32"))?,
    )?;
    for folder in folders {
        encoder.put_id(&folder.id)?;
        encoder.put_id(&folder.parent_id)?;
        encoder.put_string(&folder.name, MAX_NAME_BYTES, false)?;
        encoder.put_u32(folder.sort_order)?;
        encoder.put_u8(u8::from(folder.deleted))?;
        encoder.put_i64(folder.deleted_at)?;
        encoder.put_id(&folder.trash_group)?;
    }

    let mut tags: Vec<&Tag> = manifest.tags.iter().collect();
    tags.sort_unstable_by_key(|tag| tag.id);
    encoder.put_u32(
        u32::try_from(tags.len())
            .map_err(|_| FormatError::LimitExceeded("tag count exceeds u32"))?,
    )?;
    for tag in tags {
        encoder.put_id(&tag.id)?;
        encoder.put_string(&tag.name, MAX_TAG_NAME_BYTES, false)?;
    }

    let mut assets: Vec<&Asset> = manifest.assets.iter().collect();
    assets.sort_unstable_by_key(|asset| asset.asset_id);
    encoder.put_u32(
        u32::try_from(assets.len())
            .map_err(|_| FormatError::LimitExceeded("asset count exceeds u32"))?,
    )?;
    for asset in assets {
        encoder.put_id(&asset.asset_id)?;
        encoder.put_string(&asset.name, MAX_NAME_BYTES, false)?;
        encoder.put_u64(asset.original_size)?;
        encoder.put_string(&asset.mime, MAX_MIME_BYTES, true)?;
        encoder.put_id(&asset.folder_id)?;
        let mut tag_ids = asset.tag_ids.clone();
        tag_ids.sort_unstable();
        encoder.put_u16(
            u16::try_from(tag_ids.len())
                .map_err(|_| FormatError::LimitExceeded("tags per asset exceeds u16"))?,
        )?;
        for tag_id in tag_ids {
            encoder.put_id(&tag_id)?;
        }
        encoder.put_u8(u8::from(asset.favorite))?;
        encoder.put_i64(asset.imported_at)?;
        encoder.put_id(&asset.object_id)?;
        encoder.put_id(&asset.thumb_id)?;
        encoder.put_u8(u8::from(asset.deleted))?;
        encoder.put_i64(asset.deleted_at)?;
        encoder.put_id(&asset.trash_group)?;
        encoder.put_string(&asset.progress, MAX_PROGRESS_BYTES, true)?;
        encoder.put_i64(asset.progress_at)?;
    }
    Ok(encoder.finish())
}

pub fn decode_manifest(bytes: &[u8]) -> Result<Manifest, FormatError> {
    validate_plaintext_length(bytes.len())?;
    let mut decoder = Decoder::new(bytes);
    let schema_version = decoder.read_u16()?;
    if schema_version != 1 {
        return Err(FormatError::UnsupportedFormat);
    }
    let vault_name = Zeroizing::new(decoder.read_string(MAX_VAULT_NAME_BYTES, false)?);
    let created_at = decoder.read_i64()?;
    let updated_at = decoder.read_i64()?;
    let auto_lock_minutes = decoder.read_u32()?;
    let default_sort = decoder.read_u8()?;
    let view_mode = decoder.read_u8()?;

    let folder_count = decoder.read_count(MAX_FOLDER_COUNT, "folder count")?;
    let mut folders = Vec::new();
    folders
        .try_reserve_exact(folder_count)
        .map_err(|_| FormatError::ResourceExhausted)?;
    for _ in 0..folder_count {
        folders.push(Folder {
            id: decoder.read_id()?,
            parent_id: decoder.read_id()?,
            name: Zeroizing::new(decoder.read_string(MAX_NAME_BYTES, false)?),
            sort_order: decoder.read_u32()?,
            deleted: decoder.read_bool()?,
            deleted_at: decoder.read_i64()?,
            trash_group: decoder.read_id()?,
        });
    }

    let tag_count = decoder.read_count(MAX_TAG_COUNT, "tag count")?;
    let mut tags = Vec::new();
    tags.try_reserve_exact(tag_count)
        .map_err(|_| FormatError::ResourceExhausted)?;
    for _ in 0..tag_count {
        tags.push(Tag {
            id: decoder.read_id()?,
            name: Zeroizing::new(decoder.read_string(MAX_TAG_NAME_BYTES, false)?),
        });
    }

    let asset_count = decoder.read_count(MAX_ASSET_COUNT, "asset count")?;
    let mut assets = Vec::new();
    assets
        .try_reserve_exact(asset_count)
        .map_err(|_| FormatError::ResourceExhausted)?;
    for _ in 0..asset_count {
        let asset_id = decoder.read_id()?;
        let name = Zeroizing::new(decoder.read_string(MAX_NAME_BYTES, false)?);
        let original_size = decoder.read_u64()?;
        let mime = Zeroizing::new(decoder.read_string(MAX_MIME_BYTES, true)?);
        let folder_id = decoder.read_id()?;
        let tag_count = decoder.read_u16()? as usize;
        if tag_count > MAX_TAGS_PER_ASSET {
            return Err(FormatError::LimitExceeded("tags per asset"));
        }
        let mut tag_ids = Vec::new();
        tag_ids
            .try_reserve_exact(tag_count)
            .map_err(|_| FormatError::ResourceExhausted)?;
        for _ in 0..tag_count {
            tag_ids.push(decoder.read_id()?);
        }
        assets.push(Asset {
            asset_id,
            name,
            original_size,
            mime,
            folder_id,
            tag_ids,
            favorite: decoder.read_bool()?,
            imported_at: decoder.read_i64()?,
            object_id: decoder.read_id()?,
            thumb_id: decoder.read_id()?,
            deleted: decoder.read_bool()?,
            deleted_at: decoder.read_i64()?,
            trash_group: decoder.read_id()?,
            progress: Zeroizing::new(decoder.read_string(MAX_PROGRESS_BYTES, true)?),
            progress_at: decoder.read_i64()?,
        });
    }
    decoder.finish()?;

    let manifest = Manifest {
        schema_version,
        vault_name,
        created_at,
        updated_at,
        auto_lock_minutes,
        default_sort,
        view_mode,
        folders,
        tags,
        assets,
    };
    validate_manifest(&manifest)?;
    validate_canonical_order(&manifest)?;
    Ok(manifest)
}

fn validate_canonical_order(manifest: &Manifest) -> Result<(), FormatError> {
    if !manifest
        .folders
        .windows(2)
        .all(|pair| pair[0].id < pair[1].id)
        || !manifest.tags.windows(2).all(|pair| pair[0].id < pair[1].id)
        || !manifest
            .assets
            .windows(2)
            .all(|pair| pair[0].asset_id < pair[1].asset_id)
    {
        return Err(FormatError::Malformed("non-canonical Manifest ID order"));
    }
    if manifest
        .assets
        .iter()
        .any(|asset| !asset.tag_ids.windows(2).all(|pair| pair[0] < pair[1]))
    {
        return Err(FormatError::Malformed("non-canonical asset tag order"));
    }
    Ok(())
}

pub fn encrypt_manifest(
    manifest: &Manifest,
    vmk: &[u8; 32],
    vault_id: [u8; 16],
    generation: u64,
    nonce: [u8; 24],
) -> Result<Vec<u8>, FormatError> {
    let payload = Zeroizing::new(encode_manifest(manifest)?);
    let payload_len = u64::try_from(payload.len()).map_err(|_| FormatError::ResourceExhausted)?;
    let header = encode_manifest_header(vault_id, generation, nonce, payload_len);
    let aad = manifest_aad(&header)?;
    let key = derive_manifest_key(vmk)?;
    let ciphertext = encrypt_aead(&key, &nonce, &aad, &payload)
        .map_err(|_| FormatError::CryptographicOperationFailed)?;
    let expected_ciphertext_len = payload
        .len()
        .checked_add(AEAD_TAG_LEN)
        .ok_or(FormatError::ResourceExhausted)?;
    if ciphertext.len() != expected_ciphertext_len {
        return Err(FormatError::CryptographicOperationFailed);
    }
    let output_len = MANIFEST_HEADER_LEN
        .checked_add(ciphertext.len())
        .ok_or(FormatError::ResourceExhausted)?;
    let mut output = Vec::new();
    output
        .try_reserve_exact(output_len)
        .map_err(|_| FormatError::ResourceExhausted)?;
    output.extend_from_slice(&header);
    output.extend_from_slice(&ciphertext);
    Ok(output)
}

pub fn decrypt_manifest(
    file: &[u8],
    vmk: &[u8; 32],
) -> Result<(Manifest, ManifestHeader), FormatError> {
    if file.len() < MANIFEST_HEADER_LEN + AEAD_TAG_LEN {
        return Err(FormatError::Malformed("truncated PVM1 file"));
    }
    if take::<4>(file, 0)? != *PVM1_MAGIC {
        return Err(FormatError::Malformed("invalid PVM1 magic"));
    }
    if read_u16(file, 4)? != FORMAT_VERSION || read_u16(file, 6)? != ALGORITHM_SUITE_ID {
        return Err(FormatError::UnsupportedFormat);
    }
    let header = ManifestHeader {
        vault_id: take::<16>(file, 8)?,
        generation: read_u64(file, 24)?,
        nonce: take::<24>(file, 32)?,
        payload_len: read_u64(file, 56)?,
    };
    let payload_len = usize::try_from(header.payload_len)
        .map_err(|_| FormatError::LimitExceeded("manifest payload length"))?;
    validate_plaintext_length(payload_len)?;
    let expected_len = MANIFEST_HEADER_LEN
        .checked_add(payload_len)
        .and_then(|length| length.checked_add(AEAD_TAG_LEN))
        .ok_or(FormatError::Malformed("PVM1 length overflow"))?;
    if file.len() != expected_len {
        return Err(FormatError::Malformed("PVM1 length mismatch"));
    }
    let header_bytes = encode_manifest_header(
        header.vault_id,
        header.generation,
        header.nonce,
        header.payload_len,
    );
    let aad = manifest_aad(&header_bytes)?;
    let key = derive_manifest_key(vmk)?;
    let ciphertext = file
        .get(MANIFEST_HEADER_LEN..)
        .ok_or(FormatError::Malformed("truncated PVM1 ciphertext"))?;
    let plaintext = decrypt_aead_zeroizing(&key, &header.nonce, &aad, ciphertext)
        .map_err(|_| FormatError::AuthenticationFailed)?;
    if plaintext.len() != payload_len {
        return Err(FormatError::Malformed("PVM1 plaintext length mismatch"));
    }
    let manifest = decode_manifest(&plaintext)?;
    Ok((manifest, header))
}

fn derive_manifest_key(vmk: &[u8; 32]) -> Result<Zeroizing<[u8; 32]>, FormatError> {
    hkdf_sha256_zeroizing(vmk, &[0; 32], MANIFEST_KDF_LABEL)
        .map_err(|_| FormatError::CryptographicOperationFailed)
}

fn encode_manifest_header(
    vault_id: [u8; 16],
    generation: u64,
    nonce: [u8; 24],
    payload_len: u64,
) -> [u8; MANIFEST_HEADER_LEN] {
    let mut header = [0; MANIFEST_HEADER_LEN];
    header[0..4].copy_from_slice(PVM1_MAGIC);
    header[4..6].copy_from_slice(&FORMAT_VERSION.to_le_bytes());
    header[6..8].copy_from_slice(&ALGORITHM_SUITE_ID.to_le_bytes());
    header[8..24].copy_from_slice(&vault_id);
    header[24..32].copy_from_slice(&generation.to_le_bytes());
    header[32..56].copy_from_slice(&nonce);
    header[56..64].copy_from_slice(&payload_len.to_le_bytes());
    header
}

fn manifest_aad(header: &[u8; MANIFEST_HEADER_LEN]) -> Result<Vec<u8>, FormatError> {
    let mut aad = Vec::new();
    aad.try_reserve_exact(MANIFEST_AAD_PREFIX.len() + header.len())
        .map_err(|_| FormatError::ResourceExhausted)?;
    aad.extend_from_slice(MANIFEST_AAD_PREFIX);
    aad.extend_from_slice(header);
    Ok(aad)
}

fn validate_manifest(manifest: &Manifest) -> Result<(), FormatError> {
    if manifest.schema_version != 1 {
        return Err(FormatError::UnsupportedFormat);
    }
    validate_string(&manifest.vault_name, MAX_VAULT_NAME_BYTES, false)?;
    if !matches!(manifest.auto_lock_minutes, 0 | 5 | 10 | 30) {
        return Err(FormatError::Malformed("invalid auto-lock value"));
    }
    if manifest.default_sort > 3 {
        return Err(FormatError::Malformed("invalid default sort value"));
    }
    if manifest.view_mode > 1 {
        return Err(FormatError::Malformed("invalid view mode value"));
    }
    if manifest.folders.len() > MAX_FOLDER_COUNT {
        return Err(FormatError::LimitExceeded("folder count"));
    }
    if manifest.tags.len() > MAX_TAG_COUNT {
        return Err(FormatError::LimitExceeded("tag count"));
    }
    if manifest.assets.len() > MAX_ASSET_COUNT {
        return Err(FormatError::LimitExceeded("asset count"));
    }

    let mut folders = BTreeMap::new();
    for folder in &manifest.folders {
        if folders.insert(folder.id, folder).is_some() {
            return Err(FormatError::Malformed("duplicate folder ID"));
        }
        validate_string(&folder.name, MAX_NAME_BYTES, false)?;
        validate_trash_state(folder.deleted, folder.deleted_at, &folder.trash_group)?;
    }

    let mut tags = BTreeSet::new();
    for tag in &manifest.tags {
        if !tags.insert(tag.id) {
            return Err(FormatError::Malformed("duplicate tag ID"));
        }
        validate_string(&tag.name, MAX_TAG_NAME_BYTES, false)?;
    }

    for folder in &manifest.folders {
        if folder.parent_id != ZERO_ID && !folders.contains_key(&folder.parent_id) {
            return Err(FormatError::Malformed("folder parent does not exist"));
        }
        validate_folder_depth(folder, &folders)?;
    }

    let mut asset_ids = BTreeSet::new();
    let mut object_ids = BTreeSet::new();
    let mut group_times = BTreeMap::new();
    let mut group_folders: BTreeMap<[u8; 16], BTreeSet<[u8; 16]>> = BTreeMap::new();
    let mut group_assets: BTreeMap<[u8; 16], Vec<&Asset>> = BTreeMap::new();

    for asset in &manifest.assets {
        if !asset_ids.insert(asset.asset_id) {
            return Err(FormatError::Malformed("duplicate asset ID"));
        }
        validate_string(&asset.name, MAX_NAME_BYTES, false)?;
        validate_string(&asset.mime, MAX_MIME_BYTES, true)?;
        validate_string(&asset.progress, MAX_PROGRESS_BYTES, true)?;
        if asset.folder_id != ZERO_ID && !folders.contains_key(&asset.folder_id) {
            return Err(FormatError::Malformed("asset folder does not exist"));
        }
        if asset.tag_ids.len() > MAX_TAGS_PER_ASSET {
            return Err(FormatError::LimitExceeded("tags per asset"));
        }
        let mut seen_tags = BTreeSet::new();
        for tag_id in &asset.tag_ids {
            if !tags.contains(tag_id) {
                return Err(FormatError::Malformed("asset tag does not exist"));
            }
            if !seen_tags.insert(*tag_id) {
                return Err(FormatError::Malformed("duplicate tag reference"));
            }
        }
        if !object_ids.insert(asset.object_id) {
            return Err(FormatError::Malformed("duplicate object reference"));
        }
        if asset.thumb_id != ZERO_ID && !object_ids.insert(asset.thumb_id) {
            return Err(FormatError::Malformed("duplicate thumbnail reference"));
        }
        validate_trash_state(asset.deleted, asset.deleted_at, &asset.trash_group)?;
        if asset.deleted {
            insert_group_time(&mut group_times, asset.trash_group, asset.deleted_at)?;
            group_assets
                .entry(asset.trash_group)
                .or_default()
                .push(asset);
        }
    }

    for folder in &manifest.folders {
        if folder.deleted {
            insert_group_time(&mut group_times, folder.trash_group, folder.deleted_at)?;
            group_folders
                .entry(folder.trash_group)
                .or_default()
                .insert(folder.id);
        }
    }

    for (group, folders_in_group) in &group_folders {
        let mut roots = 0usize;
        for folder_id in folders_in_group {
            let folder = folders
                .get(folder_id)
                .ok_or(FormatError::Malformed("missing trash-group folder"))?;
            if !folders_in_group.contains(&folder.parent_id) {
                roots += 1;
            }
        }
        if roots != 1 {
            return Err(FormatError::Malformed(
                "trash group must contain one connected folder tree",
            ));
        }
        if let Some(assets_in_group) = group_assets.get(group) {
            for asset in assets_in_group {
                if !has_ancestor_in(asset.folder_id, folders_in_group, &folders)? {
                    return Err(FormatError::Malformed(
                        "trash-group asset is outside the folder tree",
                    ));
                }
            }
        }
    }

    for folder in &manifest.folders {
        if !folder.deleted && has_deleted_ancestor(folder.parent_id, &folders)? {
            return Err(FormatError::Malformed(
                "undeleted folder has a deleted ancestor",
            ));
        }
    }
    for asset in &manifest.assets {
        if !asset.deleted && has_deleted_ancestor(asset.folder_id, &folders)? {
            return Err(FormatError::Malformed(
                "undeleted asset has a deleted folder ancestor",
            ));
        }
    }
    Ok(())
}

fn validate_string(value: &str, max_bytes: usize, allow_empty: bool) -> Result<(), FormatError> {
    if value.len() > max_bytes || (!allow_empty && value.is_empty()) {
        Err(FormatError::LimitExceeded("string length"))
    } else {
        Ok(())
    }
}

fn validate_trash_state(
    deleted: bool,
    deleted_at: i64,
    trash_group: &[u8; 16],
) -> Result<(), FormatError> {
    if deleted {
        if deleted_at == 0 || *trash_group == ZERO_ID {
            Err(FormatError::Malformed("incomplete deleted-item state"))
        } else {
            Ok(())
        }
    } else if deleted_at == 0 && *trash_group == ZERO_ID {
        Ok(())
    } else {
        Err(FormatError::Malformed("undeleted item has trash metadata"))
    }
}

fn insert_group_time(
    group_times: &mut BTreeMap<[u8; 16], i64>,
    group: [u8; 16],
    deleted_at: i64,
) -> Result<(), FormatError> {
    if let Some(existing) = group_times.insert(group, deleted_at)
        && existing != deleted_at
    {
        return Err(FormatError::Malformed("trash-group deletion times differ"));
    }
    Ok(())
}

fn validate_folder_depth(
    folder: &Folder,
    folders: &BTreeMap<[u8; 16], &Folder>,
) -> Result<(), FormatError> {
    let mut current = folder;
    let mut depth = 1usize;
    let mut seen = BTreeSet::new();
    loop {
        if !seen.insert(current.id) {
            return Err(FormatError::Malformed("folder cycle"));
        }
        if current.parent_id == ZERO_ID {
            return Ok(());
        }
        current = folders
            .get(&current.parent_id)
            .ok_or(FormatError::Malformed("folder parent does not exist"))?;
        depth += 1;
        if depth > MAX_FOLDER_DEPTH {
            return Err(FormatError::LimitExceeded("folder depth"));
        }
    }
}

fn has_ancestor_in(
    mut folder_id: [u8; 16],
    candidates: &BTreeSet<[u8; 16]>,
    folders: &BTreeMap<[u8; 16], &Folder>,
) -> Result<bool, FormatError> {
    let mut steps = 0usize;
    while folder_id != ZERO_ID {
        if candidates.contains(&folder_id) {
            return Ok(true);
        }
        folder_id = folders
            .get(&folder_id)
            .ok_or(FormatError::Malformed("folder parent does not exist"))?
            .parent_id;
        steps += 1;
        if steps > MAX_FOLDER_DEPTH {
            return Err(FormatError::LimitExceeded("folder depth"));
        }
    }
    Ok(false)
}

fn has_deleted_ancestor(
    mut folder_id: [u8; 16],
    folders: &BTreeMap<[u8; 16], &Folder>,
) -> Result<bool, FormatError> {
    let mut steps = 0usize;
    while folder_id != ZERO_ID {
        let folder = folders
            .get(&folder_id)
            .ok_or(FormatError::Malformed("folder parent does not exist"))?;
        if folder.deleted {
            return Ok(true);
        }
        folder_id = folder.parent_id;
        steps += 1;
        if steps > MAX_FOLDER_DEPTH {
            return Err(FormatError::LimitExceeded("folder depth"));
        }
    }
    Ok(false)
}

fn take<const N: usize>(bytes: &[u8], offset: usize) -> Result<[u8; N], FormatError> {
    let end = offset
        .checked_add(N)
        .ok_or(FormatError::Malformed("PVM1 offset overflow"))?;
    let source = bytes
        .get(offset..end)
        .ok_or(FormatError::Malformed("truncated PVM1 header"))?;
    let mut output = [0; N];
    output.copy_from_slice(source);
    Ok(output)
}

fn read_u16(bytes: &[u8], offset: usize) -> Result<u16, FormatError> {
    Ok(u16::from_le_bytes(take(bytes, offset)?))
}

fn read_u64(bytes: &[u8], offset: usize) -> Result<u64, FormatError> {
    Ok(u64::from_le_bytes(take(bytes, offset)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ok<T, E: std::fmt::Display>(result: Result<T, E>) -> T {
        match result {
            Ok(value) => value,
            Err(error) => panic!("{error}"),
        }
    }

    fn full_manifest() -> Manifest {
        let root = [1; 16];
        let child = [2; 16];
        let tag_a = [3; 16];
        let tag_b = [4; 16];
        let mut manifest = Manifest::empty("Test Vault".to_owned(), 1_700_000_000);
        manifest.updated_at = 1_700_000_100;
        manifest.default_sort = 1;
        manifest.view_mode = 1;
        manifest.folders = vec![
            Folder {
                id: child,
                parent_id: root,
                name: Zeroizing::new("Child".to_owned()),
                sort_order: 2,
                deleted: false,
                deleted_at: 0,
                trash_group: ZERO_ID,
            },
            Folder {
                id: root,
                parent_id: ZERO_ID,
                name: Zeroizing::new("Root".to_owned()),
                sort_order: 1,
                deleted: false,
                deleted_at: 0,
                trash_group: ZERO_ID,
            },
        ];
        manifest.tags = vec![
            Tag {
                id: tag_b,
                name: Zeroizing::new("Beta".to_owned()),
            },
            Tag {
                id: tag_a,
                name: Zeroizing::new("Alpha".to_owned()),
            },
        ];
        manifest.assets = vec![
            Asset {
                asset_id: [6; 16],
                name: Zeroizing::new("deleted.txt".to_owned()),
                original_size: 4,
                mime: Zeroizing::new("text/plain".to_owned()),
                folder_id: ZERO_ID,
                tag_ids: vec![tag_a],
                favorite: false,
                imported_at: 1_700_000_010,
                object_id: [8; 16],
                thumb_id: ZERO_ID,
                deleted: true,
                deleted_at: 1_700_000_090,
                trash_group: [9; 16],
                progress: Zeroizing::new(String::new()),
                progress_at: 0,
            },
            Asset {
                asset_id: [5; 16],
                name: Zeroizing::new("photo.jpg".to_owned()),
                original_size: 1234,
                mime: Zeroizing::new("image/jpeg".to_owned()),
                folder_id: child,
                tag_ids: vec![tag_b, tag_a],
                favorite: true,
                imported_at: 1_700_000_020,
                object_id: [7; 16],
                thumb_id: [10; 16],
                deleted: false,
                deleted_at: 0,
                trash_group: ZERO_ID,
                progress: Zeroizing::new("pdf/v1:page=3".to_owned()),
                progress_at: 1_700_000_080,
            },
        ];
        manifest
    }

    #[test]
    fn empty_manifest_roundtrips_with_exact_payload() {
        let manifest = Manifest::empty("Vault".to_owned(), 42);
        let payload = ok(encode_manifest(&manifest));
        let mut expected = Vec::new();
        expected.extend_from_slice(&1u16.to_le_bytes());
        expected.extend_from_slice(&5u16.to_le_bytes());
        expected.extend_from_slice(b"Vault");
        expected.extend_from_slice(&42i64.to_le_bytes());
        expected.extend_from_slice(&42i64.to_le_bytes());
        expected.extend_from_slice(&10u32.to_le_bytes());
        expected.push(0);
        expected.push(0);
        expected.extend_from_slice(&0u32.to_le_bytes());
        expected.extend_from_slice(&0u32.to_le_bytes());
        expected.extend_from_slice(&0u32.to_le_bytes());
        assert_eq!(payload, expected);
        assert_eq!(ok(decode_manifest(&payload)), manifest);
    }

    #[test]
    fn touch_updates_timestamp() {
        let mut manifest = Manifest::empty("Vault".to_owned(), 10);
        manifest.touch(20);
        assert_eq!(manifest.updated_at, 20);
    }

    #[test]
    fn full_manifest_roundtrips_and_encoding_is_canonical() {
        let manifest = full_manifest();
        let encoded = ok(encode_manifest(&manifest));
        let decoded = ok(decode_manifest(&encoded));
        assert_eq!(decoded.folders[0].id, [1; 16]);
        assert_eq!(decoded.folders[1].id, [2; 16]);
        assert_eq!(decoded.tags[0].id, [3; 16]);
        assert_eq!(decoded.tags[1].id, [4; 16]);
        assert_eq!(decoded.assets[0].asset_id, [5; 16]);
        assert_eq!(decoded.assets[0].tag_ids, vec![[3; 16], [4; 16]]);
        assert_eq!(decoded.assets[1].asset_id, [6; 16]);

        let mut reordered = manifest.clone();
        reordered.folders.reverse();
        reordered.tags.reverse();
        reordered.assets.reverse();
        reordered.assets[0].tag_ids.reverse();
        assert_eq!(ok(encode_manifest(&reordered)), encoded);
    }

    #[test]
    fn canonical_order_and_auto_lock_are_enforced() {
        let mut manifest = full_manifest();
        manifest.folders.swap(0, 1);
        assert!(validate_canonical_order(&manifest).is_err());

        let mut manifest = full_manifest();
        manifest.assets[0].tag_ids.reverse();
        assert!(validate_canonical_order(&manifest).is_err());

        let mut manifest = full_manifest();
        manifest.auto_lock_minutes = 7;
        assert!(encode_manifest(&manifest).is_err());
    }

    #[test]
    fn pvm1_header_and_aead_roundtrip() {
        let manifest = full_manifest();
        let vmk = [0xab; 32];
        let vault_id = [0xcd; 16];
        let nonce = [0xef; 24];
        let file = ok(encrypt_manifest(&manifest, &vmk, vault_id, 99, nonce));
        assert_eq!(&file[0..4], b"PVM1");
        assert_eq!(&file[4..6], &1u16.to_le_bytes());
        assert_eq!(&file[6..8], &1u16.to_le_bytes());
        assert_eq!(&file[8..24], &vault_id);
        assert_eq!(&file[24..32], &99u64.to_le_bytes());
        assert_eq!(&file[32..56], &nonce);
        let payload_len = u64::from_le_bytes(ok(file[56..64].try_into()));
        assert_eq!(payload_len as usize, ok(encode_manifest(&manifest)).len());
        assert_eq!(
            file.len(),
            MANIFEST_HEADER_LEN + payload_len as usize + AEAD_TAG_LEN
        );

        let key = ok(hkdf_sha256_zeroizing(
            &vmk,
            &[0; 32],
            b"private-vault/pvmv/v1/manifest",
        ));
        let mut aad = b"PVMV/v1/manifest".to_vec();
        aad.extend_from_slice(&file[..MANIFEST_HEADER_LEN]);
        let payload = ok(decrypt_aead_zeroizing(
            &key,
            &nonce,
            &aad,
            &file[MANIFEST_HEADER_LEN..],
        ));
        let encoded = ok(encode_manifest(&manifest));
        assert_eq!(&*payload, encoded.as_slice());

        let (decoded, header) = ok(decrypt_manifest(&file, &vmk));
        assert_eq!(header.vault_id, vault_id);
        assert_eq!(header.generation, 99);
        assert_eq!(header.nonce, nonce);
        assert_eq!(header.payload_len, payload_len);
        assert_eq!(
            decoded,
            ok(decode_manifest(&ok(encode_manifest(&manifest))))
        );
    }

    #[test]
    fn pvm1_rejects_tamper_truncation_append_and_wrong_key() {
        let manifest = full_manifest();
        let vmk = [0x11; 32];
        let file = ok(encrypt_manifest(&manifest, &vmk, [2; 16], 1, [3; 24]));

        let mut tampered = file.clone();
        tampered[MANIFEST_HEADER_LEN] ^= 1;
        assert!(decrypt_manifest(&tampered, &vmk).is_err());
        assert!(decrypt_manifest(&file[..file.len() - 1], &vmk).is_err());
        let mut appended = file.clone();
        appended.push(0);
        assert!(decrypt_manifest(&appended, &vmk).is_err());
        assert!(decrypt_manifest(&file, &[0x11; 32].map(|byte| byte ^ 0xff)).is_err());

        let mut header_tampered = file;
        header_tampered[24] ^= 1;
        assert!(decrypt_manifest(&header_tampered, &vmk).is_err());
    }

    #[test]
    fn manifest_rejects_id_reference_cycle_and_object_errors() {
        let mut manifest = full_manifest();
        manifest.folders[1].id = manifest.folders[0].id;
        assert!(encode_manifest(&manifest).is_err());

        let mut manifest = full_manifest();
        manifest.folders[0].parent_id = [0xff; 16];
        assert!(encode_manifest(&manifest).is_err());

        let mut manifest = full_manifest();
        manifest.folders[0].parent_id = manifest.folders[1].id;
        manifest.folders[1].parent_id = manifest.folders[0].id;
        assert!(encode_manifest(&manifest).is_err());

        let mut manifest = full_manifest();
        manifest.assets[0].tag_ids = vec![[0xff; 16]];
        assert!(encode_manifest(&manifest).is_err());

        let mut manifest = full_manifest();
        manifest.assets[0].tag_ids = vec![[3; 16], [3; 16]];
        assert!(encode_manifest(&manifest).is_err());

        let mut manifest = full_manifest();
        manifest.assets[1].object_id = manifest.assets[0].object_id;
        assert!(encode_manifest(&manifest).is_err());

        let mut manifest = full_manifest();
        manifest.assets[1].thumb_id = manifest.assets[0].object_id;
        assert!(encode_manifest(&manifest).is_err());
    }

    #[test]
    fn folder_trash_group_roundtrips() {
        let mut manifest = full_manifest();
        manifest.folders[0].deleted = true;
        manifest.folders[0].deleted_at = 1_700_000_090;
        manifest.folders[0].trash_group = [9; 16];
        manifest.assets[0].folder_id = manifest.folders[0].id;
        manifest.assets[1].folder_id = manifest.folders[1].id;
        let encoded = ok(encode_manifest(&manifest));
        let decoded = ok(decode_manifest(&encoded));
        assert_eq!(ok(encode_manifest(&decoded)), encoded);
    }

    #[test]
    fn manifest_rejects_invalid_trash_groups() {
        let mut manifest = full_manifest();
        manifest.assets[0].deleted = false;
        assert!(encode_manifest(&manifest).is_err());

        let mut manifest = full_manifest();
        manifest.assets[0].trash_group = ZERO_ID;
        assert!(encode_manifest(&manifest).is_err());

        let mut manifest = full_manifest();
        let mut second = manifest.assets[0].clone();
        second.asset_id = [0x21; 16];
        second.object_id = [0x22; 16];
        second.deleted_at += 1;
        manifest.assets.push(second);
        assert!(encode_manifest(&manifest).is_err());

        let mut manifest = full_manifest();
        manifest.folders[0].deleted = true;
        manifest.folders[0].deleted_at = 100;
        manifest.folders[0].trash_group = [9; 16];
        assert!(encode_manifest(&manifest).is_err());

        let mut manifest = full_manifest();
        manifest.folders[0].deleted = true;
        manifest.folders[0].deleted_at = 100;
        manifest.folders[0].trash_group = [9; 16];
        manifest.assets[0].folder_id = manifest.folders[0].id;
        assert!(encode_manifest(&manifest).is_err());
    }

    #[test]
    fn manifest_rejects_field_and_count_limits() {
        let manifest = Manifest::empty("x".repeat(257), 0);
        assert!(encode_manifest(&manifest).is_err());

        let mut manifest = full_manifest();
        manifest.folders[0].name = Zeroizing::new("x".repeat(1025));
        assert!(encode_manifest(&manifest).is_err());

        let mut manifest = full_manifest();
        manifest.tags[0].name = Zeroizing::new("x".repeat(257));
        assert!(encode_manifest(&manifest).is_err());

        let mut manifest = full_manifest();
        manifest.assets[0].mime = Zeroizing::new("x".repeat(129));
        assert!(encode_manifest(&manifest).is_err());

        let mut manifest = full_manifest();
        manifest.assets[0].progress = Zeroizing::new("x".repeat(4_097));
        assert!(encode_manifest(&manifest).is_err());

        let mut manifest = full_manifest();
        manifest.assets[0].tag_ids = vec![[3; 16]; 65];
        assert!(encode_manifest(&manifest).is_err());

        let mut manifest = full_manifest();
        manifest.default_sort = 4;
        assert!(encode_manifest(&manifest).is_err());

        let mut manifest = full_manifest();
        manifest.view_mode = 2;
        assert!(encode_manifest(&manifest).is_err());
    }

    #[test]
    fn decode_rejects_trailing_bytes_invalid_utf8_and_bad_schema() {
        let manifest = Manifest::empty("Vault".to_owned(), 1);
        let payload = ok(encode_manifest(&manifest));
        let mut trailing = payload.clone();
        trailing.push(0);
        assert!(decode_manifest(&trailing).is_err());

        let mut invalid_utf8 = payload.clone();
        invalid_utf8[4] = 0xff;
        assert!(decode_manifest(&invalid_utf8).is_err());

        let mut bad_schema = payload;
        bad_schema[0..2].copy_from_slice(&2u16.to_le_bytes());
        assert!(decode_manifest(&bad_schema).is_err());
    }
}
