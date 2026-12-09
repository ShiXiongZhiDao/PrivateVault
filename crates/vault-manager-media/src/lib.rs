#![forbid(unsafe_code)]

pub mod cache;
pub mod document;
pub mod preview;
pub mod progress;
pub mod protocol;
pub mod range;
pub mod reader;
pub mod sanitize;
pub mod thumbnail;
pub mod writer;

pub use cache::BlockCache;
pub use document::{CbzDocument, Document, DocumentEntry, EpubDocument, open_document};
pub use preview::{
    GeneratedThumbnail, ImageInfo, MAX_TEXT_PREVIEW_BYTES, TextEncoding, TextPreview,
    VaultReaderSource, generate_image_thumbnail, inspect_image, read_text_preview,
};
pub use protocol::{
    MediaPath, MediaResource, document_content_type, parse_asset_id, parse_media_path,
};
pub use range::ByteRange;
pub use reader::VaultReader;
pub use sanitize::{sanitize_epub_css, sanitize_epub_html};
pub use writer::{ObjectWriteSummary, write_vault_object};
