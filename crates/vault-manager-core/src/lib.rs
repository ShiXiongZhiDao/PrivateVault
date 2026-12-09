#![forbid(unsafe_code)]

pub mod api;
pub mod error;

pub use api::FORMAT_VERSION;
pub use api::{
    ASSET_CATEGORIES, Asset, AssetPage, AssetQuery, AssetSort, BackupSummary,
    BackupVerificationReport, CleanupJournal, CreateReport, DocumentEntry, DocumentInfo,
    DocumentKind, DocumentResource, ExportReport, Folder, ImportDuplicateGroup, ImportOptions,
    ImportPreflight, ImportReport, MANAGER_ERROR_CODE_BASE, ManagerService, OrphanReport,
    PurgeReport, ReaderTicket, RestoreReport, SkippedFile, Tag, TaskProgress, TextEncoding,
    TextPreview, ThumbnailBatchReport, ThumbnailData, ThumbnailResult, VaultInfo, VaultSettings,
    VaultStatus, VerificationIssue, VerificationLevel, VerificationReport, VerifyMode,
    asset_category,
};
pub use error::{ManagerError, ManagerErrorCategory, ManagerResult};
