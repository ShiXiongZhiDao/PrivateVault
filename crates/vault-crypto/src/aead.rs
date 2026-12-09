use aead::{AeadInOut, KeyInit, Tag};
use chacha20poly1305::XChaCha20Poly1305;
use secrecy::SecretBox;
use vault_security::{Result, VaultError};
use zeroize::Zeroizing;

use crate::aad::{
    AEAD_TAG_LEN, CHUNK_SIZE, MAX_METADATA_PLAINTEXT_LEN, MIN_METADATA_PLAINTEXT_LEN, chunk_aad,
    chunk_nonce,
};
use crate::keys::SecretKey;
use crate::random::random_array;

fn cipher(key: &[u8; 32]) -> XChaCha20Poly1305 {
    XChaCha20Poly1305::new(key.into())
}

fn parse_nonce<const N: usize>(nonce: &[u8; N]) -> Result<aead::Nonce<XChaCha20Poly1305>> {
    aead::Nonce::<XChaCha20Poly1305>::try_from(nonce.as_slice())
        .map_err(|_| VaultError::InvalidInput("AEAD nonce must be 24 bytes"))
}

/// Encrypts plaintext with XChaCha20Poly1305 and caller-supplied nonce and AAD.
///
/// The returned bytes are ciphertext followed by the 16-byte authentication tag.
/// Callers must never reuse a nonce with the same key.
pub fn encrypt_aead(
    key: &[u8; 32],
    nonce: &[u8; 24],
    aad: &[u8],
    plaintext: &[u8],
) -> std::result::Result<Vec<u8>, VaultError> {
    Ok(encrypt(key, nonce, aad, plaintext, usize::MAX)?.to_vec())
}

/// Decrypts and authenticates ciphertext produced by [`encrypt_aead`].
pub fn decrypt_aead(
    key: &[u8; 32],
    nonce: &[u8; 24],
    aad: &[u8],
    ciphertext: &[u8],
) -> std::result::Result<Vec<u8>, VaultError> {
    Ok(decrypt_aead_zeroizing(key, nonce, aad, ciphertext)?.to_vec())
}

pub fn decrypt_aead_zeroizing(
    key: &[u8; 32],
    nonce: &[u8; 24],
    aad: &[u8],
    ciphertext: &[u8],
) -> Result<Zeroizing<Vec<u8>>> {
    decrypt(key, nonce, aad, ciphertext, usize::MAX)
}

fn encrypt(
    key: &[u8; 32],
    nonce: &[u8; 24],
    aad: &[u8],
    plaintext: &[u8],
    max_plaintext_len: usize,
) -> Result<Zeroizing<Vec<u8>>> {
    if plaintext.len() > max_plaintext_len {
        return Err(VaultError::InvalidInput("plaintext exceeds allowed length"));
    }
    let cipher = cipher(key);
    let nonce = parse_nonce(nonce)?;
    let mut buffer = Zeroizing::new(Vec::new());
    buffer
        .try_reserve_exact(
            plaintext
                .len()
                .checked_add(AEAD_TAG_LEN)
                .ok_or(VaultError::ResourceExhausted)?,
        )
        .map_err(|_| VaultError::ResourceExhausted)?;
    buffer.extend_from_slice(plaintext);
    let tag: Tag<XChaCha20Poly1305> = cipher
        .encrypt_inout_detached(&nonce, aad, buffer.as_mut_slice().into())
        .map_err(|_| VaultError::ResourceExhausted)?;
    buffer.extend_from_slice(&tag);
    Ok(buffer)
}

fn decrypt(
    key: &[u8; 32],
    nonce: &[u8; 24],
    aad: &[u8],
    ciphertext: &[u8],
    max_plaintext_len: usize,
) -> Result<Zeroizing<Vec<u8>>> {
    if ciphertext.len() < AEAD_TAG_LEN || ciphertext.len() - AEAD_TAG_LEN > max_plaintext_len {
        return Err(VaultError::MalformedContainer);
    }
    let cipher = cipher(key);
    let nonce = parse_nonce(nonce)?;
    let mut buffer = Zeroizing::new(Vec::new());
    buffer
        .try_reserve_exact(ciphertext.len())
        .map_err(|_| VaultError::ResourceExhausted)?;
    buffer.extend_from_slice(ciphertext);

    let mut tag_bytes = [0u8; AEAD_TAG_LEN];
    tag_bytes.copy_from_slice(&buffer[ciphertext.len() - AEAD_TAG_LEN..]);
    buffer.truncate(ciphertext.len() - AEAD_TAG_LEN);
    let tag = Tag::<XChaCha20Poly1305>::try_from(tag_bytes.as_slice())
        .map_err(|_| VaultError::InvalidInput("AEAD tag must be 16 bytes"))?;
    cipher
        .decrypt_inout_detached(&nonce, aad, buffer.as_mut_slice().into(), &tag)
        .map_err(|_| VaultError::PasswordOrIntegrityFailure)?;
    Ok(buffer)
}

#[derive(Debug)]
pub struct WrappedDek {
    pub nonce: [u8; 24],
    pub ciphertext: Zeroizing<[u8; 48]>,
}

fn wrap_dek_impl(
    kek: &[u8; 32],
    dek: &[u8; 32],
    nonce: &[u8; 24],
    aad: &[u8; 66],
) -> Result<WrappedDek> {
    let encrypted = encrypt(kek, nonce, aad, dek, 32)?;
    let mut ciphertext = Zeroizing::new([0u8; 48]);
    ciphertext.copy_from_slice(&encrypted);
    Ok(WrappedDek {
        nonce: *nonce,
        ciphertext,
    })
}

#[cfg(any(test, feature = "testkit"))]
pub fn wrap_dek_with_nonce(
    kek: &[u8; 32],
    dek: &[u8; 32],
    nonce: &[u8; 24],
    aad: &[u8; 66],
) -> Result<WrappedDek> {
    wrap_dek_impl(kek, dek, nonce, aad)
}

pub fn wrap_dek(kek: &[u8; 32], dek: &[u8; 32], aad: &[u8; 66]) -> Result<WrappedDek> {
    wrap_dek_impl(kek, dek, &random_array::<24>()?, aad)
}

pub fn unwrap_dek(kek: &[u8; 32], wrapped: &WrappedDek, aad: &[u8; 66]) -> Result<SecretKey> {
    let plaintext = decrypt(kek, &wrapped.nonce, aad, wrapped.ciphertext.as_slice(), 32)?;
    let mut dek = Zeroizing::new([0u8; 32]);
    dek.copy_from_slice(&plaintext);
    Ok(SecretBox::new(Box::new(dek)))
}

fn encrypt_metadata_impl(
    key: &[u8; 32],
    nonce: &[u8; 24],
    aad: &[u8; 214],
    plaintext: &[u8],
) -> Result<Zeroizing<Vec<u8>>> {
    if plaintext.len() < MIN_METADATA_PLAINTEXT_LEN || plaintext.len() > MAX_METADATA_PLAINTEXT_LEN
    {
        return Err(VaultError::InvalidInput("invalid metadata length"));
    }
    encrypt(key, nonce, aad, plaintext, MAX_METADATA_PLAINTEXT_LEN)
}

pub fn encrypt_metadata_with_nonce(
    key: &[u8; 32],
    nonce: &[u8; 24],
    aad: &[u8; 214],
    plaintext: &[u8],
) -> Result<Zeroizing<Vec<u8>>> {
    encrypt_metadata_impl(key, nonce, aad, plaintext)
}

pub fn encrypt_metadata(
    key: &[u8; 32],
    aad: &[u8; 214],
    plaintext: &[u8],
) -> Result<(Zeroizing<Vec<u8>>, [u8; 24])> {
    let nonce = random_array::<24>()?;
    let ciphertext = encrypt_metadata_impl(key, &nonce, aad, plaintext)?;
    Ok((ciphertext, nonce))
}

pub fn decrypt_metadata(
    key: &[u8; 32],
    nonce: &[u8; 24],
    aad: &[u8; 214],
    ciphertext: &[u8],
) -> Result<Zeroizing<Vec<u8>>> {
    if ciphertext.len() < MIN_METADATA_PLAINTEXT_LEN + AEAD_TAG_LEN
        || ciphertext.len() > MAX_METADATA_PLAINTEXT_LEN + AEAD_TAG_LEN
    {
        return Err(VaultError::MalformedContainer);
    }
    decrypt(key, nonce, aad, ciphertext, MAX_METADATA_PLAINTEXT_LEN)
}

#[derive(Clone, Copy, Debug)]
pub struct ChunkContext {
    pub nonce_prefix: [u8; 16],
    pub file_id: [u8; 16],
    pub header_digest: [u8; 32],
}

pub fn encrypt_chunk(
    key: &[u8; 32],
    context: &ChunkContext,
    chunk_index: u64,
    plaintext: &[u8],
) -> Result<Zeroizing<Vec<u8>>> {
    if plaintext.is_empty() {
        return Err(VaultError::InvalidInput("empty chunks are not allowed"));
    }
    let ciphertext_len = plaintext
        .len()
        .checked_add(AEAD_TAG_LEN)
        .ok_or(VaultError::ResourceExhausted)?;
    let aad = chunk_aad(
        crate::FORMAT_VERSION,
        crate::ALGORITHM_SUITE_ID,
        &context.file_id,
        &context.header_digest,
        chunk_index,
        plaintext.len(),
        ciphertext_len,
    )?;
    let nonce = chunk_nonce(&context.nonce_prefix, chunk_index);
    encrypt(key, &nonce, &aad, plaintext, CHUNK_SIZE)
}

pub fn decrypt_chunk(
    key: &[u8; 32],
    context: &ChunkContext,
    chunk_index: u64,
    ciphertext: &[u8],
) -> Result<Zeroizing<Vec<u8>>> {
    if ciphertext.len() <= AEAD_TAG_LEN || ciphertext.len() > CHUNK_SIZE + AEAD_TAG_LEN {
        return Err(VaultError::MalformedContainer);
    }
    let plaintext_len = ciphertext.len() - AEAD_TAG_LEN;
    let aad = chunk_aad(
        crate::FORMAT_VERSION,
        crate::ALGORITHM_SUITE_ID,
        &context.file_id,
        &context.header_digest,
        chunk_index,
        plaintext_len,
        ciphertext.len(),
    )?;
    let nonce = chunk_nonce(&context.nonce_prefix, chunk_index);
    decrypt(key, &nonce, &aad, ciphertext, CHUNK_SIZE)
}
