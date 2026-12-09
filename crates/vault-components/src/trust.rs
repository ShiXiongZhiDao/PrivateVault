use minisign_verify::{PublicKey, Signature};

use crate::model::{ComponentCatalog, ComponentManifest, MAX_SIGNATURE_BYTES, validate_key_id};
use crate::{Error, Result};

#[derive(Debug, Clone)]
pub struct TrustedKey {
    key_id: String,
    public_key: PublicKey,
}

impl TrustedKey {
    /// `public_key` is the complete two-line minisign.pub content. The explicit ID
    /// is checked by minisign during verification, so a mismatched ID fails closed.
    pub fn new(key_id: &str, public_key: &str) -> Result<Self> {
        validate_key_id(key_id)?;
        let key_id = key_id.to_ascii_uppercase();
        let public_key = PublicKey::decode(public_key).map_err(|_| Error::InvalidSignature)?;
        Ok(Self { key_id, public_key })
    }

    pub fn key_id(&self) -> &str {
        &self.key_id
    }
}

#[derive(Debug, Clone, Default)]
pub struct TrustStore {
    keys: Vec<TrustedKey>,
}

impl TrustStore {
    pub fn new(keys: Vec<TrustedKey>) -> Self {
        Self { keys }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedDocument {
    pub key_id: String,
}

/// Verify the exact bytes supplied by the caller. No parsing or serialization is
/// performed until the detached signature has been accepted.
pub fn verify_document(
    bytes: &[u8],
    signature_bytes: &[u8],
    trust: &TrustStore,
    revoked_keys: &[String],
) -> Result<VerifiedDocument> {
    if signature_bytes.len() > MAX_SIGNATURE_BYTES {
        return Err(Error::LimitExceeded("signature".into()));
    }
    let signature_text =
        std::str::from_utf8(signature_bytes).map_err(|_| Error::InvalidSignature)?;
    let signature = Signature::decode(signature_text).map_err(|_| Error::InvalidSignature)?;
    let key_id = signature_key_id(signature_text)?;
    if revoked_keys
        .iter()
        .any(|revoked| revoked.eq_ignore_ascii_case(&key_id))
    {
        return Err(Error::RevokedKey(key_id));
    }
    let key = trust
        .keys
        .iter()
        .find(|candidate| candidate.key_id.eq_ignore_ascii_case(&key_id))
        .ok_or_else(|| Error::UntrustedKey(key_id.clone()))?;
    key.public_key
        .verify(bytes, &signature, false)
        .map_err(|_| Error::InvalidSignature)?;
    Ok(VerifiedDocument { key_id })
}

pub fn verify_manifest(
    bytes: &[u8],
    signature_bytes: &[u8],
    trust: &TrustStore,
    revoked_keys: &[String],
) -> Result<(ComponentManifest, VerifiedDocument)> {
    let verified = verify_document(bytes, signature_bytes, trust, revoked_keys)?;
    let manifest = ComponentManifest::parse(bytes)?;
    Ok((manifest, verified))
}

pub fn verify_catalog(
    bytes: &[u8],
    signature_bytes: &[u8],
    trust: &TrustStore,
    accepted_sequence: u64,
) -> Result<(ComponentCatalog, VerifiedDocument)> {
    let verified = verify_document(bytes, signature_bytes, trust, &[])?;
    let catalog = ComponentCatalog::parse(bytes)?;
    if catalog
        .revoked_keys
        .iter()
        .any(|key| key.eq_ignore_ascii_case(&verified.key_id))
    {
        return Err(Error::RevokedKey(verified.key_id));
    }
    catalog.check_rollback(accepted_sequence)?;
    Ok((catalog, verified))
}

fn signature_key_id(text: &str) -> Result<String> {
    let encoded = text.lines().nth(1).ok_or(Error::InvalidSignature)?;
    // Signature::decode has already validated the complete base64 line. Only
    // the algorithm and eight-byte key ID prefix is needed here.
    let decoded = decode_base64_prefix(encoded.get(..16).ok_or(Error::InvalidSignature)?, 12)?;
    if !matches!((decoded[0], decoded[1]), (b'E', b'D') | (b'E', b'd')) {
        return Err(Error::InvalidSignature);
    }
    let mut id = String::with_capacity(16);
    for byte in &decoded[2..10] {
        use std::fmt::Write;
        write!(&mut id, "{byte:02X}").map_err(|_| Error::InvalidSignature)?;
    }
    Ok(id)
}

fn decode_base64_prefix(input: &str, output_len: usize) -> Result<Vec<u8>> {
    if input.len() != (output_len * 4).div_ceil(3) {
        return Err(Error::InvalidSignature);
    }
    let mut output = Vec::with_capacity(output_len);
    let mut accumulator = 0_u32;
    let mut bits = 0_u8;
    for byte in input.bytes().take(output_len * 4 / 3 * 3) {
        let value = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return Err(Error::InvalidSignature),
        };
        accumulator = (accumulator << 6) | u32::from(value);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            output.push((accumulator >> bits) as u8);
        }
    }
    output.truncate(output_len);
    Ok(output)
}
