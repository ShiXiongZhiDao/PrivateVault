#![forbid(unsafe_code)]

mod chunk;
mod footer;
mod header;
mod inspect;
mod metadata;

pub use chunk::{
    CHUNK_SIZE, MAX_PLAINTEXT_LEN, chunk_ciphertext_len, chunk_count, chunk_plaintext_len,
    expected_container_length,
};
pub use footer::{FOOTER_LEN, Footer, parse_footer};
pub use header::{
    HEADER_CORE_LEN, HEADER_MAC_LEN, Header, MAX_HEADER_LEN, MIN_HEADER_LEN, parse_header,
};
pub use inspect::{StructureReport, inspect_container};
pub use metadata::{MAX_FILENAME_BYTES, MAX_METADATA_LEN, MIN_METADATA_LEN, Metadata};
