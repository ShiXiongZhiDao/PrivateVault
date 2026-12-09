#![no_main]

use libfuzzer_sys::fuzz_target;
use vault_format::parse_header;

fuzz_target!(|data: &[u8]| {
    // The public parser owns all length checks and allocations. Do not pre-trim
    // inputs: short headers and inconsistent declared lengths are the oracle.
    let _ = parse_header(data);
});
