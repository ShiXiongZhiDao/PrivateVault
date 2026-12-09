use getrandom::fill;
use secrecy::SecretBox;
use vault_security::{Result, VaultError};
use zeroize::Zeroizing;

use crate::keys::SecretKey;

pub fn random_array<const N: usize>() -> Result<[u8; N]> {
    let mut bytes = [0u8; N];
    fill(&mut bytes).map_err(|_| VaultError::ResourceExhausted)?;
    Ok(bytes)
}

pub fn hex_lower(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut output = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        output.push(HEX[(byte >> 4) as usize] as char);
        output.push(HEX[(byte & 0x0f) as usize] as char);
    }
    output
}

pub fn random_hex<const N: usize>() -> Result<String> {
    Ok(hex_lower(&random_array::<N>()?))
}

pub fn generate_dek() -> Result<SecretKey> {
    Ok(SecretBox::new(Box::new(Zeroizing::new(
        random_array::<32>()?,
    ))))
}
