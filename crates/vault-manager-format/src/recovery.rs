#![forbid(unsafe_code)]

use secrecy::SecretBox;
use vault_crypto::{SecretKey, hkdf_sha256, random_array, sha256};
use zeroize::Zeroizing;

use crate::constants::{
    RECOVERY_CHECKSUM_CHARS, RECOVERY_CODE_CHARS, RECOVERY_ENTROPY_LEN, RECOVERY_TOTAL_CHARS,
    RECOVERY_WRAP_LABEL,
};
use crate::error::FormatError;

const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/// 160-bit recovery code encoded as 32 Crockford Base32 characters plus a
/// 4-character checksum. The entropy is wiped on drop.
pub struct RecoveryCode {
    entropy: Zeroizing<[u8; RECOVERY_ENTROPY_LEN]>,
}

impl RecoveryCode {
    pub fn generate() -> Result<Self, FormatError> {
        let entropy = Zeroizing::new(
            random_array::<RECOVERY_ENTROPY_LEN>().map_err(|_| FormatError::ResourceExhausted)?,
        );
        Ok(Self { entropy })
    }

    #[cfg(test)]
    pub fn from_entropy(entropy: [u8; RECOVERY_ENTROPY_LEN]) -> Self {
        Self {
            entropy: Zeroizing::new(entropy),
        }
    }

    pub fn parse(input: &str) -> Result<Self, FormatError> {
        let normalized = normalize(input);
        if normalized.chars().count() != RECOVERY_TOTAL_CHARS {
            return Err(FormatError::InvalidRecoveryCode);
        }
        let (body, checksum) = normalized.split_at(RECOVERY_CODE_CHARS);
        let entropy = decode_chars(body)?;
        let provided = decode_checksum(checksum)?;
        if provided != checksum_bits(&entropy) {
            return Err(FormatError::InvalidRecoveryCode);
        }
        Ok(Self {
            entropy: Zeroizing::new(entropy),
        })
    }

    /// Canonical 36-character form without separators.
    pub fn canonical(&self) -> String {
        let mut value = encode_chars(&self.entropy[..]);
        value.push_str(&encode_checksum(checksum_bits(&self.entropy)));
        value
    }

    /// Human-readable form: nine groups of four characters.
    pub fn display(&self) -> String {
        let canonical = self.canonical();
        let mut output = String::with_capacity(RECOVERY_TOTAL_CHARS + 8);
        for (index, character) in canonical.chars().enumerate() {
            if index > 0 && index % 4 == 0 {
                output.push('-');
            }
            output.push(character);
        }
        output
    }

    pub fn derive_kek(&self) -> Result<SecretKey, FormatError> {
        let key = hkdf_sha256(self.entropy.as_slice(), &[0u8; 32], RECOVERY_WRAP_LABEL)
            .map_err(|_| FormatError::CryptographicOperationFailed)?;
        Ok(SecretBox::new(Box::new(Zeroizing::new(key))))
    }

    #[cfg(test)]
    pub fn entropy(&self) -> &[u8; RECOVERY_ENTROPY_LEN] {
        &self.entropy
    }
}

impl std::fmt::Debug for RecoveryCode {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("RecoveryCode(redacted)")
    }
}

fn normalize(input: &str) -> String {
    input
        .chars()
        .filter(|character| !matches!(character, '-' | ' ' | '\t' | '\r' | '\n' | '_'))
        .map(|character| character.to_ascii_uppercase())
        .collect()
}

fn encode_chars(bytes: &[u8]) -> String {
    let mut output = String::with_capacity(RECOVERY_CODE_CHARS);
    let mut buffer: u32 = 0;
    let mut bits: u32 = 0;
    for byte in bytes {
        buffer = (buffer << 8) | u32::from(*byte);
        bits += 8;
        while bits >= 5 {
            bits -= 5;
            output.push(ALPHABET[((buffer >> bits) & 0x1f) as usize] as char);
        }
    }
    output
}

fn decode_chars(text: &str) -> Result<[u8; RECOVERY_ENTROPY_LEN], FormatError> {
    let mut output = [0u8; RECOVERY_ENTROPY_LEN];
    let mut buffer: u32 = 0;
    let mut bits: u32 = 0;
    let mut index = 0;
    for character in text.chars() {
        let value = decode_char(character).ok_or(FormatError::InvalidRecoveryCode)?;
        buffer = (buffer << 5) | u32::from(value);
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            if index >= output.len() {
                return Err(FormatError::InvalidRecoveryCode);
            }
            output[index] = ((buffer >> bits) & 0xff) as u8;
            index += 1;
        }
    }
    if index != output.len() || bits != 0 {
        return Err(FormatError::InvalidRecoveryCode);
    }
    Ok(output)
}

fn checksum_bits(entropy: &[u8; RECOVERY_ENTROPY_LEN]) -> u32 {
    let digest = sha256(entropy);
    (u32::from(digest[0]) << 12) | (u32::from(digest[1]) << 4) | (u32::from(digest[2]) >> 4)
}

fn encode_checksum(value: u32) -> String {
    let mut output = String::with_capacity(RECOVERY_CHECKSUM_CHARS);
    for shift in [15, 10, 5, 0] {
        output.push(ALPHABET[((value >> shift) & 0x1f) as usize] as char);
    }
    output
}

fn decode_checksum(text: &str) -> Result<u32, FormatError> {
    let mut value = 0u32;
    for character in text.chars() {
        value = (value << 5)
            | u32::from(decode_char(character).ok_or(FormatError::InvalidRecoveryCode)?);
    }
    Ok(value)
}

fn decode_char(character: char) -> Option<u8> {
    match character.to_ascii_uppercase() {
        '0' | 'O' => Some(0),
        '1' | 'I' | 'L' => Some(1),
        '2'..='9' => Some(character as u8 - b'0'),
        'A' => Some(10),
        'B' => Some(11),
        'C' => Some(12),
        'D' => Some(13),
        'E' => Some(14),
        'F' => Some(15),
        'G' => Some(16),
        'H' => Some(17),
        'J' => Some(18),
        'K' => Some(19),
        'M' => Some(20),
        'N' => Some(21),
        'P' => Some(22),
        'Q' => Some(23),
        'R' => Some(24),
        'S' => Some(25),
        'T' => Some(26),
        'V' => Some(27),
        'W' => Some(28),
        'X' => Some(29),
        'Y' => Some(30),
        'Z' => Some(31),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used, clippy::unwrap_used)]

    use super::*;

    #[test]
    fn recovery_code_round_trips() {
        let code = RecoveryCode::from_entropy([0x42; RECOVERY_ENTROPY_LEN]);
        let display = code.display();
        assert_eq!(display.len(), RECOVERY_TOTAL_CHARS + 8);
        assert_eq!(display.matches('-').count(), 8);
        let parsed = RecoveryCode::parse(&display).expect("parse");
        assert_eq!(parsed.entropy(), code.entropy());
        let lower = display.to_ascii_lowercase().replace('-', " ");
        assert_eq!(
            RecoveryCode::parse(&lower).expect("parse lower").entropy(),
            code.entropy()
        );
    }

    #[test]
    fn recovery_code_rejects_checksum_typo() {
        let code = RecoveryCode::from_entropy([0x24; RECOVERY_ENTROPY_LEN]);
        let canonical = code.canonical();
        let mut chars: Vec<char> = canonical.chars().collect();
        chars[0] = if chars[0] == '0' { '2' } else { '0' };
        let tampered: String = chars.into_iter().collect();
        assert!(matches!(
            RecoveryCode::parse(&tampered),
            Err(FormatError::InvalidRecoveryCode)
        ));
        assert!(matches!(
            RecoveryCode::parse("too-short"),
            Err(FormatError::InvalidRecoveryCode)
        ));
    }

    #[test]
    fn recovery_code_normalizes_ambiguous_characters() {
        let code = RecoveryCode::from_entropy([0x11; RECOVERY_ENTROPY_LEN]);
        let canonical = code.canonical();
        let mut ambiguous = String::new();
        for character in canonical.chars() {
            match character {
                '0' => ambiguous.push('O'),
                '1' => ambiguous.push('l'),
                other => ambiguous.push(other),
            }
        }
        assert_eq!(
            RecoveryCode::parse(&ambiguous).expect("parse").entropy(),
            code.entropy()
        );
    }
}
