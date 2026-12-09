#![no_main]

use libfuzzer_sys::fuzz_target;
use vault_manager_format::{
    ObjectFooter, ObjectHeader, ThumbnailHeader, VaultHeader, decode_manifest, encode_manifest,
};

fuzz_target!(|data: &[u8]| {
    let Some((kind, payload)) = data.split_first() else {
        return;
    };
    match kind % 6 {
        0 => {
            let _ = VaultHeader::decode(payload);
        }
        1 => {
            let _ = ObjectHeader::decode(payload);
        }
        2 => {
            let _ = ObjectFooter::decode(payload);
        }
        3 => {
            let _ = ThumbnailHeader::decode(payload);
        }
        4 => {
            let _ = decode_manifest(payload);
        }
        _ => {
            if let Ok(text) = std::str::from_utf8(payload) {
                let manifest = vault_manager_format::Manifest::empty(text.to_owned(), 0);
                let _ = encode_manifest(&manifest);
            }
        }
    }
});
