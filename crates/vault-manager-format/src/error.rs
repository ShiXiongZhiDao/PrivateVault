#![forbid(unsafe_code)]

use std::fmt;

/// Errors produced by Manager format encoding, decoding, and validation.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum FormatError {
    Malformed(&'static str),
    UnsupportedFormat,
    UnsupportedKdfParameters,
    InvalidPassword,
    InvalidRecoveryCode,
    HeaderMacFailed,
    AuthenticationFailed,
    LimitExceeded(&'static str),
    ResourceExhausted,
    CryptographicOperationFailed,
}

impl fmt::Display for FormatError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Malformed(reason) => write!(formatter, "malformed Manager format: {reason}"),
            Self::UnsupportedFormat => formatter.write_str("unsupported Manager format"),
            Self::UnsupportedKdfParameters => formatter.write_str("unsupported KDF parameters"),
            Self::InvalidPassword => formatter.write_str("invalid password"),
            Self::InvalidRecoveryCode => formatter.write_str("invalid recovery code"),
            Self::HeaderMacFailed => formatter.write_str("vault header authentication failed"),
            Self::AuthenticationFailed => {
                formatter.write_str("password or integrity verification failed")
            }
            Self::LimitExceeded(limit) => write!(formatter, "format limit exceeded: {limit}"),
            Self::ResourceExhausted => formatter.write_str("insufficient system resources"),
            Self::CryptographicOperationFailed => {
                formatter.write_str("cryptographic operation failed")
            }
        }
    }
}

impl std::error::Error for FormatError {}
