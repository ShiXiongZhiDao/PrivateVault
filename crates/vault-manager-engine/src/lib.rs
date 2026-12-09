#![forbid(unsafe_code)]

pub use document::{DocumentInfo, DocumentKind, DocumentResource};
pub use import::{ImportDuplicateGroup, ImportOptions, ImportPreflight};
pub use lifecycle::{ManagerService, VaultInfo, VaultSettings, VaultStatus};
pub use preview::ReaderTicket;
pub use search::{ASSET_CATEGORIES, AssetPage, AssetQuery, AssetSort, asset_category};
pub use task::{ExportReport, ImportReport, SkippedFile, TaskProgress};
pub use thumbnail::{ThumbnailBatchReport, ThumbnailData, ThumbnailResult};
pub use trash::PurgeReport;
pub use vault_manager_format::{Asset, Folder, Tag};
pub use vault_manager_media::{TextEncoding, TextPreview};
pub use vault_manager_store::{FORMAT_VERSION, OrphanReport};
pub use verify::{VerificationIssue, VerificationReport, VerifyMode};

pub mod asset;
pub mod document;
pub mod export;
pub mod folder;
pub mod import;
pub mod lifecycle;
pub mod preview;
pub mod search;
pub mod session;
pub mod tag;
pub mod task;
pub mod thumbnail;
pub mod trash;
pub mod verify;
