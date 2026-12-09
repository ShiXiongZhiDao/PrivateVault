#![forbid(unsafe_code)]

// Stable, UI-independent API surface. Tauri adapters only marshal these DTOs.
pub use vault_io::CleanupJournal;
pub use vault_manager_backup::{
    BackupSummary, CreateReport, RestoreReport, VerificationLevel,
    VerificationReport as BackupVerificationReport,
};
pub use vault_manager_engine::FORMAT_VERSION;
pub use vault_manager_engine::{
    ASSET_CATEGORIES, Asset, AssetPage, AssetQuery, AssetSort, DocumentInfo, DocumentKind,
    DocumentResource, ExportReport, Folder, ImportDuplicateGroup, ImportOptions, ImportPreflight,
    ImportReport, ManagerService, OrphanReport, PurgeReport, ReaderTicket, SkippedFile, Tag,
    TaskProgress, ThumbnailBatchReport, ThumbnailData, ThumbnailResult, VaultInfo, VaultSettings,
    VaultStatus, VerificationIssue, VerificationReport, VerifyMode, asset_category,
};
pub use vault_manager_media::{DocumentEntry, TextEncoding, TextPreview};

pub const MANAGER_ERROR_CODE_BASE: u32 = 8_000;
