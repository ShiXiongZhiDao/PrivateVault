use vault_crypto::{MAX_METADATA_PLAINTEXT_LEN, MIN_METADATA_PLAINTEXT_LEN};
use vault_security::{Result, VaultError};

pub const MAX_FILENAME_BYTES: usize = 1_024;
pub const MIN_METADATA_LEN: usize = MIN_METADATA_PLAINTEXT_LEN;
pub const MAX_METADATA_LEN: usize = MAX_METADATA_PLAINTEXT_LEN;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Metadata {
    pub version: u16,
    pub flags: u16,
    pub original_filename: String,
    pub original_file_length: u64,
}

impl Metadata {
    pub fn new(original_filename: String, original_file_length: u64) -> Result<Self> {
        let metadata = Self {
            version: 1,
            flags: 0,
            original_filename,
            original_file_length,
        };
        metadata.validate()?;
        Ok(metadata)
    }

    pub fn encode(&self) -> Result<Vec<u8>> {
        self.validate()?;
        let filename = self.original_filename.as_bytes();
        let mut bytes = Vec::new();
        bytes
            .try_reserve_exact(14 + filename.len())
            .map_err(|_| VaultError::ResourceExhausted)?;
        bytes.extend_from_slice(&self.version.to_be_bytes());
        bytes.extend_from_slice(&self.flags.to_be_bytes());
        bytes.extend_from_slice(&(filename.len() as u16).to_be_bytes());
        bytes.extend_from_slice(&self.original_file_length.to_be_bytes());
        bytes.extend_from_slice(filename);
        Ok(bytes)
    }

    pub fn parse(bytes: &[u8]) -> Result<Self> {
        if !(MIN_METADATA_LEN..=MAX_METADATA_LEN).contains(&bytes.len()) {
            return Err(VaultError::MalformedContainer);
        }
        let version = u16::from_be_bytes(
            bytes[0..2]
                .try_into()
                .map_err(|_| VaultError::MalformedContainer)?,
        );
        let flags = u16::from_be_bytes(
            bytes[2..4]
                .try_into()
                .map_err(|_| VaultError::MalformedContainer)?,
        );
        if version != 1 {
            return Err(VaultError::UnsupportedFormat);
        }
        if flags != 0 {
            return Err(VaultError::MalformedContainer);
        }
        let filename_len = u16::from_be_bytes(
            bytes[4..6]
                .try_into()
                .map_err(|_| VaultError::MalformedContainer)?,
        ) as usize;
        if filename_len == 0
            || filename_len > MAX_FILENAME_BYTES
            || bytes.len() != 14 + filename_len
        {
            return Err(VaultError::MalformedContainer);
        }
        let original_file_length = u64::from_be_bytes(
            bytes[6..14]
                .try_into()
                .map_err(|_| VaultError::MalformedContainer)?,
        );
        let original_filename = std::str::from_utf8(&bytes[14..])
            .map_err(|_| VaultError::MalformedContainer)?
            .to_owned();
        let metadata = Self {
            version,
            flags,
            original_filename,
            original_file_length,
        };
        metadata.validate()?;
        Ok(metadata)
    }

    fn validate(&self) -> Result<()> {
        if self.version != 1 {
            return Err(VaultError::UnsupportedFormat);
        }
        if self.flags != 0 {
            return Err(VaultError::MalformedContainer);
        }
        let filename_len = self.original_filename.len();
        if filename_len == 0 || filename_len > MAX_FILENAME_BYTES {
            return Err(VaultError::MalformedContainer);
        }
        if self.original_file_length > crate::MAX_PLAINTEXT_LEN {
            return Err(VaultError::ResourceExhausted);
        }
        Ok(())
    }
}
