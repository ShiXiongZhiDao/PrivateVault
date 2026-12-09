use std::path::PathBuf;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("I/O error at {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("invalid JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("invalid semantic version: {0}")]
    Semver(#[from] semver::Error),
    #[error("invalid semantic version requirement: {0}")]
    VersionReq(semver::Error),
    #[error("invalid ZIP package: {0}")]
    Zip(#[from] zip::result::ZipError),
    #[error("invalid minisign data: {0}")]
    SignatureEncoding(#[from] minisign_verify::Error),
    #[error("signature verification failed")]
    InvalidSignature,
    #[error("signing key {0} is not trusted")]
    UntrustedKey(String),
    #[error("signing key {0} is revoked")]
    RevokedKey(String),
    #[error("component version {0} is revoked")]
    RevokedVersion(String),
    #[error("catalog sequence {actual} is not newer than {accepted}")]
    SequenceRollback { actual: u64, accepted: u64 },
    #[error("application {actual} is older than minimum supported version {minimum}")]
    ApplicationTooOld { actual: String, minimum: String },
    #[error("application {actual} is incompatible with component range {range}")]
    IncompatibleApplication { actual: String, range: String },
    #[error("component requires mpv API {required}, runtime reports {actual}")]
    IncompatibleMpv { required: String, actual: String },
    #[error("unsupported component platform {0}")]
    UnsupportedPlatform(String),
    #[error("invalid manifest: {0}")]
    InvalidManifest(String),
    #[error("invalid catalog: {0}")]
    InvalidCatalog(String),
    #[error("unsafe package path: {0}")]
    UnsafePath(String),
    #[error("SHA-256 mismatch for {path}")]
    HashMismatch { path: String },
    #[error("invalid SHA-256 value for {0}")]
    InvalidHash(String),
    #[error("missing package file {0}")]
    MissingFile(String),
    #[error("unexpected package file {0}")]
    UnexpectedFile(String),
    #[error("package exceeds the configured limit: {0}")]
    LimitExceeded(String),
    #[error("component {id} version {version} is already installed")]
    AlreadyInstalled { id: String, version: String },
    #[error("component {id} version {version} is not installed")]
    NotInstalled { id: String, version: String },
    #[error("component {0} is not installed")]
    ComponentNotInstalled(String),
    #[error("no previous version of {0} is available")]
    NoPreviousVersion(String),
    #[error("invalid installed registry: {0}")]
    InvalidRegistry(String),
    #[error("runtime self-check failed: {0}")]
    SelfCheck(String),
    #[error("component root must not be inside a vault: {0}")]
    InsideVault(PathBuf),
    #[error("invalid date {0}; expected YYYY-MM-DD")]
    InvalidDate(String),
    #[error("download URL must use HTTPS: {0}")]
    InsecureUrl(String),
    #[error("invalid component identifier: {0}")]
    InvalidId(String),
}

impl Error {
    pub(crate) fn io(path: impl Into<PathBuf>, source: std::io::Error) -> Self {
        Self::Io {
            path: path.into(),
            source,
        }
    }
}
