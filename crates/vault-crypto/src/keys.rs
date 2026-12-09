#![forbid(unsafe_code)]

use secrecy::SecretBox;
use zeroize::Zeroizing;

pub type SecretKey = SecretBox<Zeroizing<[u8; 32]>>;
