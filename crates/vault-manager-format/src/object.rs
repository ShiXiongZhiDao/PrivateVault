#![forbid(unsafe_code)]

use vault_crypto::{
    SecretKey, decrypt_aead_zeroizing, encrypt_aead, hkdf_sha256_zeroizing, hmac_sha256, sha256,
    verify_hmac_sha256,
};
use zeroize::Zeroizing;

use crate::constants::*;
use crate::error::FormatError;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ObjectHeader {
    pub vault_id: [u8; 16],
    pub object_id: [u8; 16],
    pub block_size: u32,
    pub plaintext_len: u64,
    pub block_count: u64,
    pub nonce_prefix: [u8; 16],
    pub wrap_nonce: [u8; 24],
    pub wrapped_dek: [u8; 48],
    pub header_mac: [u8; 32],
}

impl ObjectHeader {
    #[allow(clippy::too_many_arguments)]
    pub fn create(
        vmk: &[u8; 32],
        vault_id: [u8; 16],
        object_id: [u8; 16],
        block_size: u32,
        plaintext_len: u64,
        dek: &[u8; 32],
        nonce_prefix: [u8; 16],
        wrap_nonce: [u8; 24],
    ) -> Result<Self, FormatError> {
        validate_object_parameters(block_size, plaintext_len)?;
        let block_count = block_count(plaintext_len, block_size)?;
        let wrap_key = derive_key(vmk, OBJECT_WRAP_LABEL)?;
        let aad = dek_wrap_aad(&vault_id, &object_id, &wrap_nonce);
        let wrapped = encrypt_aead(&wrap_key, &wrap_nonce, &aad, dek)
            .map_err(|_| FormatError::CryptographicOperationFailed)?;
        let wrapped_dek: [u8; 48] = wrapped
            .try_into()
            .map_err(|_| FormatError::CryptographicOperationFailed)?;
        let mut header = Self {
            vault_id,
            object_id,
            block_size,
            plaintext_len,
            block_count,
            nonce_prefix,
            wrap_nonce,
            wrapped_dek,
            header_mac: [0; 32],
        };
        let header_key = derive_key(dek, OBJECT_HEADER_LABEL)?;
        let encoded = header.encode()?;
        header.header_mac = hmac_sha256(header_key.as_slice(), &encoded[..148])
            .map_err(|_| FormatError::CryptographicOperationFailed)?;
        Ok(header)
    }

    pub fn encode(&self) -> Result<Vec<u8>, FormatError> {
        validate_object_parameters(self.block_size, self.plaintext_len)?;
        if self.block_count != block_count(self.plaintext_len, self.block_size)? {
            return Err(FormatError::Malformed("PVO1 block count mismatch"));
        }
        let mut bytes = Vec::new();
        bytes
            .try_reserve_exact(PVO1_HEADER_LEN)
            .map_err(|_| FormatError::ResourceExhausted)?;
        bytes.extend_from_slice(PVO1_MAGIC);
        bytes.extend_from_slice(&FORMAT_VERSION.to_le_bytes());
        bytes.extend_from_slice(&ALGORITHM_SUITE_ID.to_le_bytes());
        bytes.extend_from_slice(&self.vault_id);
        bytes.extend_from_slice(&self.object_id);
        bytes.extend_from_slice(&self.block_size.to_le_bytes());
        bytes.extend_from_slice(&self.plaintext_len.to_le_bytes());
        bytes.extend_from_slice(&self.block_count.to_le_bytes());
        bytes.extend_from_slice(&self.nonce_prefix);
        bytes.extend_from_slice(&self.wrap_nonce);
        bytes.extend_from_slice(&self.wrapped_dek);
        bytes.extend_from_slice(&self.header_mac);
        Ok(bytes)
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, FormatError> {
        if bytes.len() != PVO1_HEADER_LEN {
            return Err(FormatError::Malformed("PVO1 Header length must be 180"));
        }
        if &bytes[..4] != PVO1_MAGIC {
            return Err(FormatError::Malformed("invalid PVO1 magic"));
        }
        if read_u16(bytes, 4)? != FORMAT_VERSION || read_u16(bytes, 6)? != ALGORITHM_SUITE_ID {
            return Err(FormatError::UnsupportedFormat);
        }
        let header = Self {
            vault_id: take::<16>(bytes, 8)?,
            object_id: take::<16>(bytes, 24)?,
            block_size: read_u32(bytes, 40)?,
            plaintext_len: read_u64(bytes, 44)?,
            block_count: read_u64(bytes, 52)?,
            nonce_prefix: take::<16>(bytes, 60)?,
            wrap_nonce: take::<24>(bytes, 76)?,
            wrapped_dek: take::<48>(bytes, 100)?,
            header_mac: take::<32>(bytes, 148)?,
        };
        validate_object_parameters(header.block_size, header.plaintext_len)?;
        if header.block_count != block_count(header.plaintext_len, header.block_size)? {
            return Err(FormatError::Malformed("PVO1 block count mismatch"));
        }
        Ok(header)
    }

    pub fn digest(&self) -> Result<[u8; 32], FormatError> {
        Ok(sha256(&self.encode()?))
    }

    pub fn unwrap_dek(&self, vmk: &[u8; 32]) -> Result<SecretKey, FormatError> {
        let wrap_key = derive_key(vmk, OBJECT_WRAP_LABEL)?;
        let aad = dek_wrap_aad(&self.vault_id, &self.object_id, &self.wrap_nonce);
        let plaintext =
            decrypt_aead_zeroizing(&wrap_key, &self.wrap_nonce, &aad, &self.wrapped_dek)
                .map_err(|_| FormatError::AuthenticationFailed)?;
        if plaintext.len() != 32 {
            return Err(FormatError::AuthenticationFailed);
        }
        let mut dek = Zeroizing::new([0u8; 32]);
        dek.copy_from_slice(&plaintext);
        Ok(SecretKey::from(Box::new(dek)))
    }

    pub fn verify_mac(&self, dek: &[u8; 32]) -> Result<(), FormatError> {
        let key = derive_key(dek, OBJECT_HEADER_LABEL)?;
        verify_hmac_sha256(key.as_slice(), &self.encode()?[..148], &self.header_mac)
            .map_err(|_| FormatError::AuthenticationFailed)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ObjectFooter {
    pub block_count: u64,
    pub plaintext_len: u64,
    pub header_digest: [u8; 32],
    pub footer_mac: [u8; 32],
}

impl ObjectFooter {
    pub fn create(
        dek: &[u8; 32],
        header_digest: [u8; 32],
        block_count: u64,
        plaintext_len: u64,
    ) -> Result<Self, FormatError> {
        let mut footer = Self {
            block_count,
            plaintext_len,
            header_digest,
            footer_mac: [0; 32],
        };
        let key = derive_key(dek, OBJECT_FOOTER_LABEL)?;
        let encoded = footer.encode()?;
        footer.footer_mac = hmac_sha256(
            key.as_slice(),
            &[OBJECT_FOOTER_AAD_PREFIX, &encoded[..60]].concat(),
        )
        .map_err(|_| FormatError::CryptographicOperationFailed)?;
        Ok(footer)
    }

    pub fn encode(&self) -> Result<Vec<u8>, FormatError> {
        let mut bytes = Vec::new();
        bytes
            .try_reserve_exact(PVO1_FOOTER_LEN)
            .map_err(|_| FormatError::ResourceExhausted)?;
        bytes.extend_from_slice(PVO1_FOOTER_MAGIC);
        bytes.extend_from_slice(&FORMAT_VERSION.to_le_bytes());
        bytes.extend_from_slice(&0u16.to_le_bytes());
        bytes.extend_from_slice(&self.block_count.to_le_bytes());
        bytes.extend_from_slice(&self.plaintext_len.to_le_bytes());
        bytes.extend_from_slice(&self.header_digest);
        bytes.extend_from_slice(&self.footer_mac);
        Ok(bytes)
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, FormatError> {
        if bytes.len() != PVO1_FOOTER_LEN {
            return Err(FormatError::Malformed("PVO1 Footer length must be 92"));
        }
        if &bytes[..8] != PVO1_FOOTER_MAGIC {
            return Err(FormatError::Malformed("invalid PVO1 Footer magic"));
        }
        if read_u16(bytes, 8)? != FORMAT_VERSION || read_u16(bytes, 10)? != 0 {
            return Err(FormatError::UnsupportedFormat);
        }
        Ok(Self {
            block_count: read_u64(bytes, 12)?,
            plaintext_len: read_u64(bytes, 20)?,
            header_digest: take::<32>(bytes, 28)?,
            footer_mac: take::<32>(bytes, 60)?,
        })
    }

    pub fn verify_mac(&self, dek: &[u8; 32]) -> Result<(), FormatError> {
        let key = derive_key(dek, OBJECT_FOOTER_LABEL)?;
        let encoded = self.encode()?;
        verify_hmac_sha256(
            key.as_slice(),
            &[OBJECT_FOOTER_AAD_PREFIX, &encoded[..60]].concat(),
            &self.footer_mac,
        )
        .map_err(|_| FormatError::AuthenticationFailed)
    }
}

pub fn block_count(plaintext_len: u64, block_size: u32) -> Result<u64, FormatError> {
    validate_block_size(block_size)?;
    if plaintext_len == 0 {
        return Ok(0);
    }
    let block_size = u64::from(block_size);
    plaintext_len
        .checked_add(block_size - 1)
        .map(|value| value / block_size)
        .ok_or(FormatError::LimitExceeded("PVO1 block count overflow"))
}

pub fn block_plaintext_len(
    plaintext_len: u64,
    block_size: u32,
    index: u64,
) -> Result<usize, FormatError> {
    let count = block_count(plaintext_len, block_size)?;
    if index >= count {
        return Err(FormatError::Malformed("PVO1 block index out of bounds"));
    }
    let block_size = u64::from(block_size);
    let start = index
        .checked_mul(block_size)
        .ok_or(FormatError::Malformed("PVO1 block offset overflow"))?;
    let remaining = plaintext_len
        .checked_sub(start)
        .ok_or(FormatError::Malformed("PVO1 block offset overflow"))?;
    usize::try_from(remaining.min(block_size))
        .map_err(|_| FormatError::LimitExceeded("PVO1 block too large"))
}

pub fn object_file_len(plaintext_len: u64, block_size: u32) -> Result<u64, FormatError> {
    let count = block_count(plaintext_len, block_size)?;
    let data_len = plaintext_len
        .checked_add(
            count
                .checked_mul(16)
                .ok_or(FormatError::LimitExceeded("PVO1 tag length overflow"))?,
        )
        .ok_or(FormatError::LimitExceeded("PVO1 file length overflow"))?;
    data_len
        .checked_add(PVO1_HEADER_LEN as u64 + PVO1_FOOTER_LEN as u64)
        .ok_or(FormatError::LimitExceeded("PVO1 file length overflow"))
}

pub fn chunk_nonce(nonce_prefix: &[u8; 16], index: u64) -> [u8; 24] {
    let mut nonce = [0u8; 24];
    nonce[..16].copy_from_slice(nonce_prefix);
    nonce[16..].copy_from_slice(&index.to_be_bytes());
    nonce
}

pub fn chunk_aad(
    header: &ObjectHeader,
    header_digest: &[u8; 32],
    index: u64,
    block_plaintext_len: usize,
    ciphertext_len: usize,
) -> Result<Vec<u8>, FormatError> {
    let block_len = u32::try_from(block_plaintext_len)
        .map_err(|_| FormatError::LimitExceeded("PVO1 block too large"))?;
    let cipher_len = u32::try_from(ciphertext_len)
        .map_err(|_| FormatError::LimitExceeded("PVO1 ciphertext too large"))?;
    let mut aad = Vec::new();
    aad.try_reserve_exact(113)
        .map_err(|_| FormatError::ResourceExhausted)?;
    aad.extend_from_slice(OBJECT_CHUNK_AAD_PREFIX);
    aad.extend_from_slice(&FORMAT_VERSION.to_le_bytes());
    aad.extend_from_slice(&ALGORITHM_SUITE_ID.to_le_bytes());
    aad.extend_from_slice(&header.vault_id);
    aad.extend_from_slice(&header.object_id);
    aad.extend_from_slice(header_digest);
    aad.extend_from_slice(&index.to_le_bytes());
    aad.extend_from_slice(&header.plaintext_len.to_le_bytes());
    aad.extend_from_slice(&block_len.to_le_bytes());
    aad.extend_from_slice(&cipher_len.to_le_bytes());
    Ok(aad)
}

pub fn encrypt_chunk(
    dek: &[u8; 32],
    header: &ObjectHeader,
    header_digest: &[u8; 32],
    index: u64,
    plaintext: &[u8],
) -> Result<Vec<u8>, FormatError> {
    let key = derive_key(dek, OBJECT_CHUNK_LABEL)?;
    encrypt_chunk_with_key(&key, header, header_digest, index, plaintext)
}

pub fn encrypt_chunk_with_key(
    key: &[u8; 32],
    header: &ObjectHeader,
    header_digest: &[u8; 32],
    index: u64,
    plaintext: &[u8],
) -> Result<Vec<u8>, FormatError> {
    let expected = block_plaintext_len(header.plaintext_len, header.block_size, index)?;
    if plaintext.len() != expected {
        return Err(FormatError::Malformed(
            "PVO1 plaintext block length mismatch",
        ));
    }
    let aad = chunk_aad(
        header,
        header_digest,
        index,
        plaintext.len(),
        plaintext.len() + 16,
    )?;
    encrypt_aead(
        key,
        &chunk_nonce(&header.nonce_prefix, index),
        &aad,
        plaintext,
    )
    .map_err(|_| FormatError::CryptographicOperationFailed)
}

pub fn decrypt_chunk(
    dek: &[u8; 32],
    header: &ObjectHeader,
    header_digest: &[u8; 32],
    index: u64,
    ciphertext: &[u8],
) -> Result<Zeroizing<Vec<u8>>, FormatError> {
    let key = derive_key(dek, OBJECT_CHUNK_LABEL)?;
    decrypt_chunk_with_key(&key, header, header_digest, index, ciphertext)
}

pub fn decrypt_chunk_with_key(
    key: &[u8; 32],
    header: &ObjectHeader,
    header_digest: &[u8; 32],
    index: u64,
    ciphertext: &[u8],
) -> Result<Zeroizing<Vec<u8>>, FormatError> {
    let expected = block_plaintext_len(header.plaintext_len, header.block_size, index)?;
    if ciphertext.len() != expected + 16 {
        return Err(FormatError::Malformed(
            "PVO1 ciphertext block length mismatch",
        ));
    }
    let aad = chunk_aad(header, header_digest, index, expected, ciphertext.len())?;
    decrypt_aead_zeroizing(
        key,
        &chunk_nonce(&header.nonce_prefix, index),
        &aad,
        ciphertext,
    )
    .map_err(|_| FormatError::AuthenticationFailed)
}

pub fn derive_chunk_key(dek: &[u8; 32]) -> Result<Zeroizing<[u8; 32]>, FormatError> {
    derive_key(dek, OBJECT_CHUNK_LABEL)
}

fn derive_key(key: &[u8; 32], label: &[u8]) -> Result<Zeroizing<[u8; 32]>, FormatError> {
    hkdf_sha256_zeroizing(key, &[0; 32], label)
        .map_err(|_| FormatError::CryptographicOperationFailed)
}

fn dek_wrap_aad(vault_id: &[u8; 16], object_id: &[u8; 16], wrap_nonce: &[u8; 24]) -> Vec<u8> {
    let mut aad = Vec::with_capacity(OBJECT_DEK_AAD_PREFIX.len() + 16 + 16 + 24);
    aad.extend_from_slice(OBJECT_DEK_AAD_PREFIX);
    aad.extend_from_slice(vault_id);
    aad.extend_from_slice(object_id);
    aad.extend_from_slice(wrap_nonce);
    aad
}

fn validate_object_parameters(block_size: u32, plaintext_len: u64) -> Result<(), FormatError> {
    validate_block_size(block_size)?;
    if plaintext_len > PVO1_MAX_PLAINTEXT_LEN {
        return Err(FormatError::LimitExceeded("PVO1 plaintext exceeds 16 TiB"));
    }
    Ok(())
}

fn validate_block_size(block_size: u32) -> Result<(), FormatError> {
    if block_size != PVO1_BLOCK_1_MIB && block_size != PVO1_BLOCK_4_MIB {
        return Err(FormatError::UnsupportedFormat);
    }
    Ok(())
}

fn take<const N: usize>(bytes: &[u8], offset: usize) -> Result<[u8; N], FormatError> {
    let end = offset
        .checked_add(N)
        .ok_or(FormatError::Malformed("PVO1 offset overflow"))?;
    let source = bytes
        .get(offset..end)
        .ok_or(FormatError::Malformed("truncated PVO1"))?;
    let mut output = [0u8; N];
    output.copy_from_slice(source);
    Ok(output)
}

fn read_u16(bytes: &[u8], offset: usize) -> Result<u16, FormatError> {
    Ok(u16::from_le_bytes(take(bytes, offset)?))
}

fn read_u32(bytes: &[u8], offset: usize) -> Result<u32, FormatError> {
    Ok(u32::from_le_bytes(take(bytes, offset)?))
}

fn read_u64(bytes: &[u8], offset: usize) -> Result<u64, FormatError> {
    Ok(u64::from_le_bytes(take(bytes, offset)?))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use secrecy::ExposeSecret;

    use super::*;

    fn header(block_size: u32, plaintext_len: u64) -> ObjectHeader {
        ObjectHeader::create(
            &[0x11; 32],
            [0x22; 16],
            [0x33; 16],
            block_size,
            plaintext_len,
            &[0x44; 32],
            [0x55; 16],
            [0x66; 24],
        )
        .unwrap()
    }

    #[test]
    fn object_header_and_footer_roundtrip() {
        let header = header(PVO1_BLOCK_1_MIB, 3 * 1024 * 1024 + 17);
        let encoded = header.encode().unwrap();
        assert_eq!(encoded.len(), 180);
        assert_eq!(ObjectHeader::decode(&encoded).unwrap(), header);
        let dek = header.unwrap_dek(&[0x11; 32]).unwrap();
        header.verify_mac(dek.expose_secret()).unwrap();
        let digest = header.digest().unwrap();
        let footer = ObjectFooter::create(
            dek.expose_secret(),
            digest,
            header.block_count,
            header.plaintext_len,
        )
        .unwrap();
        let footer_bytes = footer.encode().unwrap();
        assert_eq!(footer_bytes.len(), 92);
        let decoded = ObjectFooter::decode(&footer_bytes).unwrap();
        assert_eq!(decoded, footer);
        decoded.verify_mac(dek.expose_secret()).unwrap();
    }

    #[test]
    fn chunk_roundtrip_cross_block_and_tamper() {
        let header = header(PVO1_BLOCK_1_MIB, 1024 * 1024 + 4096);
        let dek = header.unwrap_dek(&[0x11; 32]).unwrap();
        let digest = header.digest().unwrap();
        let first = vec![0x5a; 1024 * 1024];
        let second = vec![0xa5; 4096];
        let first_ct = encrypt_chunk(dek.expose_secret(), &header, &digest, 0, &first).unwrap();
        let second_ct = encrypt_chunk(dek.expose_secret(), &header, &digest, 1, &second).unwrap();
        assert_eq!(
            &*decrypt_chunk(dek.expose_secret(), &header, &digest, 0, &first_ct).unwrap(),
            &first
        );
        assert_eq!(
            &*decrypt_chunk(dek.expose_secret(), &header, &digest, 1, &second_ct).unwrap(),
            &second
        );
        let mut tampered = first_ct.clone();
        tampered[0] ^= 1;
        assert!(decrypt_chunk(dek.expose_secret(), &header, &digest, 0, &tampered).is_err());
    }

    #[test]
    fn empty_object_has_no_blocks_and_exact_length() {
        let header = header(PVO1_BLOCK_4_MIB, 0);
        assert_eq!(header.block_count, 0);
        assert_eq!(object_file_len(0, PVO1_BLOCK_4_MIB).unwrap(), 272);
        assert!(block_plaintext_len(0, PVO1_BLOCK_4_MIB, 0).is_err());
    }
}
