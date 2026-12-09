#![no_main]

use libfuzzer_sys::fuzz_target;
use std::io::Cursor;
use vault_format::inspect_container;

fuzz_target!(|data: &[u8]| {
    // Inspection is deliberately password-free. Structural acceptance does not
    // authenticate the header, footer, metadata, or ciphertext.
    let _ = inspect_container(&mut Cursor::new(data));
});
