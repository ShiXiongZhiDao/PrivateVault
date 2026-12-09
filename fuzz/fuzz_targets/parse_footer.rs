#![no_main]

use libfuzzer_sys::fuzz_target;
use vault_format::parse_footer;

fuzz_target!(|data: &[u8]| {
    let _ = parse_footer(data);
});
