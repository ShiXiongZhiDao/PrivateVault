use vault_security::{Result, VaultError};

pub const FOOTER_LEN: usize = 92;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Footer {
    pub version: u16,
    pub chunk_count: u64,
    pub total_plaintext_length: u64,
    pub header_digest: [u8; 32],
    pub mac: [u8; 32],
}

impl Footer {
    pub fn encode(&self) -> Result<[u8; 92]> {
        self.validate()?;
        let mut bytes = [0u8; FOOTER_LEN];
        bytes[..8].copy_from_slice(b"PVLTFTR1");
        bytes[8..10].copy_from_slice(&self.version.to_be_bytes());
        bytes[12..20].copy_from_slice(&self.chunk_count.to_be_bytes());
        bytes[20..28].copy_from_slice(&self.total_plaintext_length.to_be_bytes());
        bytes[28..60].copy_from_slice(&self.header_digest);
        bytes[60..].copy_from_slice(&self.mac);
        Ok(bytes)
    }

    pub fn parse(bytes: &[u8]) -> Result<Self> {
        if bytes.len() != FOOTER_LEN || &bytes[..8] != b"PVLTFTR1" {
            return Err(VaultError::MalformedContainer);
        }
        let version = u16::from_be_bytes(
            bytes[8..10]
                .try_into()
                .map_err(|_| VaultError::MalformedContainer)?,
        );
        let reserved = u16::from_be_bytes(
            bytes[10..12]
                .try_into()
                .map_err(|_| VaultError::MalformedContainer)?,
        );
        if version != 1 {
            return Err(VaultError::UnsupportedFormat);
        }
        if reserved != 0 {
            return Err(VaultError::MalformedContainer);
        }
        let footer = Self {
            version,
            chunk_count: u64::from_be_bytes(
                bytes[12..20]
                    .try_into()
                    .map_err(|_| VaultError::MalformedContainer)?,
            ),
            total_plaintext_length: u64::from_be_bytes(
                bytes[20..28]
                    .try_into()
                    .map_err(|_| VaultError::MalformedContainer)?,
            ),
            header_digest: bytes[28..60]
                .try_into()
                .map_err(|_| VaultError::MalformedContainer)?,
            mac: bytes[60..92]
                .try_into()
                .map_err(|_| VaultError::MalformedContainer)?,
        };
        footer.validate()?;
        Ok(footer)
    }

    fn validate(&self) -> Result<()> {
        if self.version != 1 {
            return Err(VaultError::UnsupportedFormat);
        }
        if self.chunk_count != crate::chunk_count(self.total_plaintext_length)? {
            return Err(VaultError::MalformedContainer);
        }
        Ok(())
    }
}

pub fn parse_footer(bytes: &[u8]) -> Result<Footer> {
    Footer::parse(bytes)
}
