use hkdf::Hkdf;
use hmac::{Hmac, KeyInit, Mac};
use secrecy::{ExposeSecret, SecretBox};
use sha2::Sha256;
use vault_security::{Result, VaultError};
use zeroize::Zeroizing;

use crate::keys::SecretKey;

const CHUNK_LABEL: &[u8] = b"private-vault/pvlt/v1/chunk";
const METADATA_LABEL: &[u8] = b"private-vault/pvlt/v1/metadata";
const HEADER_LABEL: &[u8] = b"private-vault/pvlt/v1/header";
const FOOTER_LABEL: &[u8] = b"private-vault/pvlt/v1/footer";

#[derive(Debug)]
pub struct Subkeys {
    chunk: SecretKey,
    metadata: SecretKey,
    header: SecretKey,
    footer: SecretKey,
}

impl Subkeys {
    pub fn chunk(&self) -> &[u8; 32] {
        self.chunk.expose_secret()
    }

    pub fn metadata(&self) -> &[u8; 32] {
        self.metadata.expose_secret()
    }

    pub fn header(&self) -> &[u8; 32] {
        self.header.expose_secret()
    }

    pub fn footer(&self) -> &[u8; 32] {
        self.footer.expose_secret()
    }
}

/// Derives a 32-byte key using HKDF-SHA256 (RFC 5869).
pub fn hkdf_sha256(
    ikm: &[u8],
    salt: &[u8],
    info: &[u8],
) -> std::result::Result<[u8; 32], VaultError> {
    Ok(*hkdf_sha256_zeroizing(ikm, salt, info)?)
}

pub fn hkdf_sha256_zeroizing(ikm: &[u8], salt: &[u8], info: &[u8]) -> Result<Zeroizing<[u8; 32]>> {
    let hkdf = Hkdf::<Sha256>::new(Some(salt), ikm);
    let mut output = Zeroizing::new([0u8; 32]);
    hkdf.expand(info, output.as_mut_slice())
        .map_err(|_| VaultError::ResourceExhausted)?;
    Ok(output)
}

fn expand<const N: usize>(
    hkdf: &Hkdf<Sha256>,
    label: &[u8],
) -> Result<SecretBox<Zeroizing<[u8; N]>>> {
    let mut output = Zeroizing::new([0u8; N]);
    hkdf.expand(label, output.as_mut_slice())
        .map_err(|_| VaultError::ResourceExhausted)?;
    Ok(SecretBox::new(Box::new(output)))
}

pub fn derive_subkeys(dek: &[u8; 32]) -> Result<Subkeys> {
    let mut prk = Zeroizing::new([0u8; 32]);
    let mut extract = Hmac::<Sha256>::new_from_slice(&[0u8; 32])
        .map_err(|_| VaultError::InvalidInput("invalid HKDF salt"))?;
    extract.update(dek);
    let output = extract.finalize();
    prk.copy_from_slice(output.as_bytes().as_slice());
    let hkdf =
        Hkdf::<Sha256>::from_prk(prk.as_slice()).map_err(|_| VaultError::ResourceExhausted)?;
    Ok(Subkeys {
        chunk: expand::<32>(&hkdf, CHUNK_LABEL)?,
        metadata: expand::<32>(&hkdf, METADATA_LABEL)?,
        header: expand::<32>(&hkdf, HEADER_LABEL)?,
        footer: expand::<32>(&hkdf, FOOTER_LABEL)?,
    })
}
