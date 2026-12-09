#![forbid(unsafe_code)]

use vault_crypto::{decrypt_aead_zeroizing, encrypt_aead, hkdf_sha256_zeroizing};
use zeroize::Zeroizing;

use crate::constants::*;
use crate::error::FormatError;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ThumbnailHeader {
    pub vault_id: [u8; 16],
    pub asset_id: [u8; 16],
    pub thumb_id: [u8; 16],
    pub mime: u8,
    pub width: u16,
    pub height: u16,
    pub plain_len: u32,
    pub nonce: [u8; 24],
}

impl ThumbnailHeader {
    #[allow(clippy::too_many_arguments)]
    pub fn create(
        vmk: &[u8; 32],
        vault_id: [u8; 16],
        asset_id: [u8; 16],
        thumb_id: [u8; 16],
        mime: u8,
        width: u16,
        height: u16,
        plaintext: &[u8],
        nonce: [u8; 24],
    ) -> Result<(Self, Vec<u8>), FormatError> {
        let plain_len = u32::try_from(plaintext.len())
            .map_err(|_| FormatError::LimitExceeded("PVT1 plaintext too large"))?;
        if plain_len > PVT1_MAX_PLAINTEXT_LEN {
            return Err(FormatError::LimitExceeded("PVT1 plaintext exceeds 1 MiB"));
        }
        let header = Self {
            vault_id,
            asset_id,
            thumb_id,
            mime,
            width,
            height,
            plain_len,
            nonce,
        };
        header.validate()?;
        let key = derive_key(vmk)?;
        let encoded = header.encode()?;
        let aad = [THUMBNAIL_AAD_PREFIX, &encoded[..65]].concat();
        let ciphertext = encrypt_aead(&key, &nonce, &aad, plaintext)
            .map_err(|_| FormatError::CryptographicOperationFailed)?;
        Ok((header, ciphertext))
    }

    pub fn encode(&self) -> Result<Vec<u8>, FormatError> {
        self.validate()?;
        let mut bytes = Vec::new();
        bytes
            .try_reserve_exact(PVT1_HEADER_LEN)
            .map_err(|_| FormatError::ResourceExhausted)?;
        bytes.extend_from_slice(PVT1_MAGIC);
        bytes.extend_from_slice(&FORMAT_VERSION.to_le_bytes());
        bytes.extend_from_slice(&ALGORITHM_SUITE_ID.to_le_bytes());
        bytes.extend_from_slice(&self.vault_id);
        bytes.extend_from_slice(&self.asset_id);
        bytes.extend_from_slice(&self.thumb_id);
        bytes.push(self.mime);
        bytes.extend_from_slice(&self.width.to_le_bytes());
        bytes.extend_from_slice(&self.height.to_le_bytes());
        bytes.extend_from_slice(&self.plain_len.to_le_bytes());
        bytes.extend_from_slice(&self.nonce);
        Ok(bytes)
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, FormatError> {
        if bytes.len() != PVT1_HEADER_LEN {
            return Err(FormatError::Malformed("PVT1 Header length must be 89"));
        }
        if &bytes[..4] != PVT1_MAGIC {
            return Err(FormatError::Malformed("invalid PVT1 magic"));
        }
        if read_u16(bytes, 4)? != FORMAT_VERSION || read_u16(bytes, 6)? != ALGORITHM_SUITE_ID {
            return Err(FormatError::UnsupportedFormat);
        }
        let header = Self {
            vault_id: take::<16>(bytes, 8)?,
            asset_id: take::<16>(bytes, 24)?,
            thumb_id: take::<16>(bytes, 40)?,
            mime: bytes[56],
            width: read_u16(bytes, 57)?,
            height: read_u16(bytes, 59)?,
            plain_len: read_u32(bytes, 61)?,
            nonce: take::<24>(bytes, 65)?,
        };
        header.validate()?;
        Ok(header)
    }

    pub fn decrypt(
        &self,
        vmk: &[u8; 32],
        ciphertext: &[u8],
    ) -> Result<Zeroizing<Vec<u8>>, FormatError> {
        self.validate()?;
        if ciphertext.len() != self.plain_len as usize + AEAD_TAG_LEN {
            return Err(FormatError::Malformed("PVT1 ciphertext length mismatch"));
        }
        let key = derive_key(vmk)?;
        let encoded = self.encode()?;
        let aad = [THUMBNAIL_AAD_PREFIX, &encoded[..65]].concat();
        decrypt_aead_zeroizing(&key, &self.nonce, &aad, ciphertext)
            .map_err(|_| FormatError::AuthenticationFailed)
    }

    fn validate(&self) -> Result<(), FormatError> {
        if self.mime != THUMBNAIL_MIME_JPEG {
            return Err(FormatError::UnsupportedFormat);
        }
        if self.width == 0 || self.height == 0 {
            return Err(FormatError::Malformed("PVT1 dimensions must be non-zero"));
        }
        if self.plain_len > PVT1_MAX_PLAINTEXT_LEN {
            return Err(FormatError::LimitExceeded("PVT1 plaintext exceeds 1 MiB"));
        }
        Ok(())
    }
}

fn derive_key(vmk: &[u8; 32]) -> Result<Zeroizing<[u8; 32]>, FormatError> {
    hkdf_sha256_zeroizing(vmk, &[0; 32], THUMBNAIL_LABEL)
        .map_err(|_| FormatError::CryptographicOperationFailed)
}

fn take<const N: usize>(bytes: &[u8], offset: usize) -> Result<[u8; N], FormatError> {
    let end = offset
        .checked_add(N)
        .ok_or(FormatError::Malformed("PVT1 offset overflow"))?;
    let source = bytes
        .get(offset..end)
        .ok_or(FormatError::Malformed("truncated PVT1"))?;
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

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn thumbnail_roundtrip_and_tamper() {
        let plaintext = b"jpeg bytes";
        let (header, ciphertext) = ThumbnailHeader::create(
            &[0x11; 32],
            [0x22; 16],
            [0x33; 16],
            [0x44; 16],
            THUMBNAIL_MIME_JPEG,
            320,
            240,
            plaintext,
            [0x55; 24],
        )
        .unwrap();
        let encoded = header.encode().unwrap();
        assert_eq!(encoded.len(), 89);
        assert_eq!(ThumbnailHeader::decode(&encoded).unwrap(), header);
        assert_eq!(
            &*header.decrypt(&[0x11; 32], &ciphertext).unwrap(),
            plaintext
        );
        assert!(header.decrypt(&[0x12; 32], &ciphertext).is_err());
        let mut tampered = ciphertext.clone();
        tampered[0] ^= 1;
        assert!(header.decrypt(&[0x11; 32], &tampered).is_err());
    }

    #[test]
    fn thumbnail_rejects_bad_mime_dimensions_and_size() {
        assert!(
            ThumbnailHeader::create(
                &[0x11; 32],
                [0x22; 16],
                [0x33; 16],
                [0x44; 16],
                2,
                320,
                240,
                b"x",
                [0x55; 24],
            )
            .is_err()
        );
        assert!(
            ThumbnailHeader::create(
                &[0x11; 32],
                [0x22; 16],
                [0x33; 16],
                [0x44; 16],
                THUMBNAIL_MIME_JPEG,
                0,
                240,
                b"x",
                [0x55; 24],
            )
            .is_err()
        );
        assert!(
            ThumbnailHeader::create(
                &[0x11; 32],
                [0x22; 16],
                [0x33; 16],
                [0x44; 16],
                THUMBNAIL_MIME_JPEG,
                320,
                240,
                &vec![0u8; PVT1_MAX_PLAINTEXT_LEN as usize + 1],
                [0x55; 24],
            )
            .is_err()
        );
    }
}
