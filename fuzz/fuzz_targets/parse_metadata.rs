#![no_main]

use libfuzzer_sys::fuzz_target;
use vault_format::Metadata;

fuzz_target!(|data: &[u8]| {
    // Metadata::parse is the public V1 plaintext metadata parser. Encryption and
    // AEAD authentication are separate layers and are outside this target.
    let _ = Metadata::parse(data);
});
