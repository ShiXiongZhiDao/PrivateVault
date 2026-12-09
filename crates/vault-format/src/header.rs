use vault_crypto::{
    ALGORITHM_SUITE_ID, FORMAT_VERSION, KDF_ID, KdfParams, MAX_METADATA_PLAINTEXT_LEN,
    MIN_METADATA_PLAINTEXT_LEN,
};
use vault_security::{Result, VaultError};

pub const HEADER_CORE_LEN: usize = 178;
pub const HEADER_MAC_LEN: usize = 32;
pub const MIN_HEADER_LEN: usize = 210 + MIN_METADATA_PLAINTEXT_LEN + 16;
pub const MAX_HEADER_LEN: usize = 210 + MAX_METADATA_PLAINTEXT_LEN + 16;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Header {
    pub version: u16,
    pub length: u32,
    pub suite_id: u16,
    pub kdf_id: u16,
    pub params: KdfParams,
    pub salt: [u8; 16],
    pub file_id: [u8; 16],
    pub nonce_prefix: [u8; 16],
    pub wrap_nonce: [u8; 24],
    pub wrapped_dek: [u8; 48],
    pub metadata_nonce: [u8; 24],
    pub metadata_ciphertext: Vec<u8>,
    pub header_mac: [u8; 32],
}

impl Header {
    pub fn core_bytes(&self) -> Result<[u8; HEADER_CORE_LEN]> {
        self.validate_core()?;
        let mut core = [0u8; HEADER_CORE_LEN];
        core[..4].copy_from_slice(b"PVLT");
        core[4..6].copy_from_slice(&self.version.to_be_bytes());
        core[6..10].copy_from_slice(&self.length.to_be_bytes());
        core[10..12].copy_from_slice(&self.suite_id.to_be_bytes());
        core[12..14].copy_from_slice(&self.kdf_id.to_be_bytes());
        core[14..18].copy_from_slice(&self.params.memory_kib.to_be_bytes());
        core[18..22].copy_from_slice(&self.params.iterations.to_be_bytes());
        core[22..26].copy_from_slice(&self.params.parallelism.to_be_bytes());
        core[26..42].copy_from_slice(&self.salt);
        core[42..58].copy_from_slice(&self.file_id);
        core[58..74].copy_from_slice(&self.nonce_prefix);
        core[74..98].copy_from_slice(&self.wrap_nonce);
        core[98..146].copy_from_slice(&self.wrapped_dek);
        core[146..170].copy_from_slice(&self.metadata_nonce);
        core[170..174].copy_from_slice(&(self.metadata_ciphertext.len() as u32).to_be_bytes());
        core[174..178].copy_from_slice(&(crate::CHUNK_SIZE as u32).to_be_bytes());
        Ok(core)
    }

    pub fn encode(&self) -> Result<Vec<u8>> {
        self.validate()?;
        let core = self.core_bytes()?;
        let mut bytes = Vec::new();
        bytes
            .try_reserve_exact(self.length as usize)
            .map_err(|_| VaultError::ResourceExhausted)?;
        bytes.extend_from_slice(&core);
        bytes.extend_from_slice(&self.metadata_ciphertext);
        bytes.extend_from_slice(&self.header_mac);
        if bytes.len() != self.length as usize {
            return Err(VaultError::MalformedContainer);
        }
        Ok(bytes)
    }

    pub fn parse(bytes: &[u8]) -> Result<Self> {
        if bytes.len() < MIN_HEADER_LEN || &bytes[..4] != b"PVLT" {
            return Err(VaultError::MalformedContainer);
        }
        let version = u16_at(bytes, 4)?;
        let length = u32_at(bytes, 6)? as usize;
        let suite_id = u16_at(bytes, 10)?;
        let kdf_id = u16_at(bytes, 12)?;
        if version != FORMAT_VERSION || suite_id != ALGORITHM_SUITE_ID || kdf_id != KDF_ID {
            return Err(VaultError::UnsupportedFormat);
        }
        if !(MIN_HEADER_LEN..=MAX_HEADER_LEN).contains(&length) {
            return Err(VaultError::MalformedContainer);
        }
        let params = KdfParams {
            memory_kib: u32_at(bytes, 14)?,
            iterations: u32_at(bytes, 18)?,
            parallelism: u32_at(bytes, 22)?,
        };
        params.validate()?;
        let metadata_len = u32_at(bytes, 170)? as usize;
        if !(MIN_METADATA_PLAINTEXT_LEN + 16..=MAX_METADATA_PLAINTEXT_LEN + 16)
            .contains(&metadata_len)
        {
            return Err(VaultError::MalformedContainer);
        }
        let expected_length = 210usize
            .checked_add(metadata_len)
            .ok_or(VaultError::MalformedContainer)?;
        if length != expected_length || u32_at(bytes, 174)? as usize != crate::CHUNK_SIZE {
            return Err(VaultError::MalformedContainer);
        }
        let header = Self {
            version,
            length: length as u32,
            suite_id,
            kdf_id,
            params,
            salt: take(bytes, 26)?,
            file_id: take(bytes, 42)?,
            nonce_prefix: take(bytes, 58)?,
            wrap_nonce: take(bytes, 74)?,
            wrapped_dek: take(bytes, 98)?,
            metadata_nonce: take(bytes, 146)?,
            metadata_ciphertext: bytes
                .get(178..length - HEADER_MAC_LEN)
                .ok_or(VaultError::MalformedContainer)?
                .to_vec(),
            header_mac: take(bytes, length - HEADER_MAC_LEN)?,
        };
        header.validate()?;
        Ok(header)
    }

    fn validate_core(&self) -> Result<()> {
        if self.version != FORMAT_VERSION
            || self.suite_id != ALGORITHM_SUITE_ID
            || self.kdf_id != KDF_ID
        {
            return Err(VaultError::UnsupportedFormat);
        }
        self.params.validate()?;
        let expected = 210usize
            .checked_add(self.metadata_ciphertext.len())
            .ok_or(VaultError::MalformedContainer)?;
        if self.length as usize != expected
            || !(MIN_HEADER_LEN..=MAX_HEADER_LEN).contains(&expected)
        {
            return Err(VaultError::MalformedContainer);
        }
        Ok(())
    }

    fn validate(&self) -> Result<()> {
        self.validate_core()
    }
}

pub fn parse_header(bytes: &[u8]) -> Result<Header> {
    Header::parse(bytes)
}

fn take<const N: usize>(bytes: &[u8], offset: usize) -> Result<[u8; N]> {
    let end = offset
        .checked_add(N)
        .ok_or(VaultError::MalformedContainer)?;
    bytes
        .get(offset..end)
        .ok_or(VaultError::MalformedContainer)?
        .try_into()
        .map_err(|_| VaultError::MalformedContainer)
}

fn u16_at(bytes: &[u8], offset: usize) -> Result<u16> {
    Ok(u16::from_be_bytes(take(bytes, offset)?))
}

fn u32_at(bytes: &[u8], offset: usize) -> Result<u32> {
    Ok(u32::from_be_bytes(take(bytes, offset)?))
}
