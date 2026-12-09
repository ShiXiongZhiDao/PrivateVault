#![forbid(unsafe_code)]

use crate::constants::MAX_MANIFEST_PLAINTEXT_LEN;
use crate::error::FormatError;

pub(crate) struct Encoder {
    bytes: Vec<u8>,
    limit: usize,
}

impl Encoder {
    pub(crate) fn new(limit: usize) -> Self {
        Self {
            bytes: Vec::new(),
            limit,
        }
    }

    pub(crate) fn put_u8(&mut self, value: u8) -> Result<(), FormatError> {
        self.put_slice(&[value])
    }

    pub(crate) fn put_u16(&mut self, value: u16) -> Result<(), FormatError> {
        self.put_slice(&value.to_le_bytes())
    }

    pub(crate) fn put_u32(&mut self, value: u32) -> Result<(), FormatError> {
        self.put_slice(&value.to_le_bytes())
    }

    pub(crate) fn put_u64(&mut self, value: u64) -> Result<(), FormatError> {
        self.put_slice(&value.to_le_bytes())
    }

    pub(crate) fn put_i64(&mut self, value: i64) -> Result<(), FormatError> {
        self.put_slice(&value.to_le_bytes())
    }

    pub(crate) fn put_id(&mut self, value: &[u8; 16]) -> Result<(), FormatError> {
        self.put_slice(value)
    }

    pub(crate) fn put_string(
        &mut self,
        value: &str,
        max_bytes: usize,
        allow_empty: bool,
    ) -> Result<(), FormatError> {
        let length = value.len();
        if length > max_bytes || (!allow_empty && length == 0) {
            return Err(FormatError::LimitExceeded("string length"));
        }
        let encoded_length = u16::try_from(length)
            .map_err(|_| FormatError::LimitExceeded("string length exceeds u16 length prefix"))?;
        self.put_u16(encoded_length)?;
        self.put_slice(value.as_bytes())
    }

    pub(crate) fn finish(self) -> Vec<u8> {
        self.bytes
    }

    fn put_slice(&mut self, value: &[u8]) -> Result<(), FormatError> {
        if value.len() > self.limit.saturating_sub(self.bytes.len()) {
            return Err(FormatError::LimitExceeded("manifest plaintext length"));
        }
        self.bytes
            .try_reserve(value.len())
            .map_err(|_| FormatError::ResourceExhausted)?;
        self.bytes.extend_from_slice(value);
        Ok(())
    }
}

pub(crate) struct Decoder<'a> {
    bytes: &'a [u8],
    position: usize,
}

impl<'a> Decoder<'a> {
    pub(crate) fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, position: 0 }
    }

    pub(crate) fn read_u8(&mut self) -> Result<u8, FormatError> {
        let [value] = self.read_array::<1>()?;
        Ok(value)
    }

    pub(crate) fn read_u16(&mut self) -> Result<u16, FormatError> {
        let bytes = self.read_array::<2>()?;
        Ok(u16::from_le_bytes(bytes))
    }

    pub(crate) fn read_u32(&mut self) -> Result<u32, FormatError> {
        let bytes = self.read_array::<4>()?;
        Ok(u32::from_le_bytes(bytes))
    }

    pub(crate) fn read_u64(&mut self) -> Result<u64, FormatError> {
        let bytes = self.read_array::<8>()?;
        Ok(u64::from_le_bytes(bytes))
    }

    pub(crate) fn read_i64(&mut self) -> Result<i64, FormatError> {
        let bytes = self.read_array::<8>()?;
        Ok(i64::from_le_bytes(bytes))
    }

    pub(crate) fn read_id(&mut self) -> Result<[u8; 16], FormatError> {
        self.read_array::<16>()
    }

    pub(crate) fn read_count(
        &mut self,
        maximum: usize,
        label: &'static str,
    ) -> Result<usize, FormatError> {
        let count = self.read_u32()? as usize;
        if count > maximum {
            return Err(FormatError::LimitExceeded(label));
        }
        Ok(count)
    }

    pub(crate) fn read_string(
        &mut self,
        max_bytes: usize,
        allow_empty: bool,
    ) -> Result<String, FormatError> {
        let length = self.read_u16()? as usize;
        if length > max_bytes || (!allow_empty && length == 0) {
            return Err(FormatError::LimitExceeded("string length"));
        }
        let bytes = self.read_slice(length)?;
        let value = std::str::from_utf8(bytes)
            .map_err(|_| FormatError::Malformed("invalid UTF-8 string"))?;
        let mut output = String::new();
        output
            .try_reserve_exact(length)
            .map_err(|_| FormatError::ResourceExhausted)?;
        output.push_str(value);
        Ok(output)
    }

    pub(crate) fn read_bool(&mut self) -> Result<bool, FormatError> {
        match self.read_u8()? {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err(FormatError::Malformed("invalid boolean value")),
        }
    }

    pub(crate) fn finish(self) -> Result<(), FormatError> {
        if self.position == self.bytes.len() {
            Ok(())
        } else {
            Err(FormatError::Malformed("trailing manifest payload bytes"))
        }
    }

    fn read_array<const N: usize>(&mut self) -> Result<[u8; N], FormatError> {
        let bytes = self.read_slice(N)?;
        let mut output = [0; N];
        output.copy_from_slice(bytes);
        Ok(output)
    }

    fn read_slice(&mut self, length: usize) -> Result<&'a [u8], FormatError> {
        let end = self
            .position
            .checked_add(length)
            .ok_or(FormatError::Malformed("length overflow"))?;
        let value = self
            .bytes
            .get(self.position..end)
            .ok_or(FormatError::Malformed("truncated manifest payload"))?;
        self.position = end;
        Ok(value)
    }
}

pub(crate) fn validate_plaintext_length(length: usize) -> Result<(), FormatError> {
    if length > MAX_MANIFEST_PLAINTEXT_LEN {
        Err(FormatError::LimitExceeded("manifest plaintext length"))
    } else {
        Ok(())
    }
}
