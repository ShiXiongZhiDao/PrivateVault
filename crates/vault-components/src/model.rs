use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

use crate::{Error, Result};

pub const COMPONENT_ID: &str = "vault-media-engine";
pub const COMPONENT_KIND: &str = "native-runtime";
pub const COMPONENT_PLATFORM: &str = "windows-x64";
pub const SCHEMA: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MpvApi {
    pub major: u32,
    pub min_minor: u32,
}

impl MpvApi {
    pub fn supports(&self, runtime_major: u32, runtime_minor: u32) -> bool {
        self.major == runtime_major && runtime_minor >= self.min_minor
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ComponentFile {
    pub path: String,
    pub size: u64,
    pub sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Upstream {
    pub libmpv_version: String,
    pub ffmpeg_version: String,
    pub build_id: String,
    pub source_url: String,
    pub fetched_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct License {
    pub name: String,
    pub path: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ComponentManifest {
    pub schema: u32,
    pub id: String,
    pub name: String,
    pub version: semver::Version,
    pub kind: String,
    pub platform: String,
    pub entry: String,
    pub app_range: semver::VersionReq,
    pub mpv_api: MpvApi,
    pub capabilities: Vec<String>,
    pub files: Vec<ComponentFile>,
    pub upstream: Upstream,
    pub licenses: Vec<License>,
    pub released_at: String,
}

impl ComponentManifest {
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        if bytes.len() > MAX_MANIFEST_BYTES {
            return Err(Error::LimitExceeded("manifest.json".into()));
        }
        let manifest: Self = serde_json::from_slice(bytes)?;
        manifest.validate()?;
        Ok(manifest)
    }

    pub fn validate(&self) -> Result<()> {
        if self.schema != SCHEMA {
            return Err(Error::InvalidManifest(format!(
                "unsupported schema {}",
                self.schema
            )));
        }
        validate_id(&self.id)?;
        if self.id != COMPONENT_ID
            || self.kind != COMPONENT_KIND
            || self.platform != COMPONENT_PLATFORM
        {
            return Err(Error::InvalidManifest(
                "V1 only supports the official Windows media runtime".into(),
            ));
        }
        if self.name.trim().is_empty() {
            return Err(Error::InvalidManifest("name is empty".into()));
        }
        validate_data_path(&self.entry, true)?;
        validate_date(&self.released_at)?;
        validate_date(&self.upstream.fetched_at)?;
        require_https(&self.upstream.source_url)?;
        if self.upstream.libmpv_version.is_empty()
            || self.upstream.ffmpeg_version.is_empty()
            || self.upstream.build_id.is_empty()
        {
            return Err(Error::InvalidManifest(
                "upstream build metadata is incomplete".into(),
            ));
        }

        let mut paths = BTreeSet::new();
        let mut total = 0_u64;
        for file in &self.files {
            validate_data_path(&file.path, false)?;
            if !paths.insert(file.path.clone()) {
                return Err(Error::InvalidManifest(format!(
                    "duplicate file {}",
                    file.path
                )));
            }
            validate_hash(&file.sha256)?;
            total = total
                .checked_add(file.size)
                .ok_or_else(|| Error::LimitExceeded("declared extracted size".into()))?;
        }
        if !paths.contains(&self.entry) {
            return Err(Error::InvalidManifest("entry is absent from files".into()));
        }
        for license in &self.licenses {
            validate_data_path(&license.path, false)?;
            if license.path.is_empty() || license.name.trim().is_empty() {
                return Err(Error::InvalidManifest("license is incomplete".into()));
            }
            if !paths.contains(&license.path) {
                return Err(Error::InvalidManifest(format!(
                    "license {} is absent from files",
                    license.path
                )));
            }
        }
        let _ = total;
        Ok(())
    }

    pub fn check_application(&self, app_version: &semver::Version) -> Result<()> {
        if self.platform != COMPONENT_PLATFORM {
            return Err(Error::UnsupportedPlatform(self.platform.clone()));
        }
        if !self.app_range.matches(app_version) {
            return Err(Error::IncompatibleApplication {
                actual: app_version.to_string(),
                range: self.app_range.to_string(),
            });
        }
        Ok(())
    }

    pub fn check_mpv_api(&self, major: u32, minor: u32) -> Result<()> {
        if !self.mpv_api.supports(major, minor) {
            return Err(Error::IncompatibleMpv {
                required: format!("{}.{}", self.mpv_api.major, self.mpv_api.min_minor),
                actual: format!("{major}.{minor}"),
            });
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PackageInfo {
    pub url: String,
    #[serde(default)]
    pub mirrors: Vec<String>,
    pub size: u64,
    pub sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CatalogVersion {
    pub version: semver::Version,
    pub app_range: semver::VersionReq,
    pub mpv_api: MpvApi,
    pub platform: String,
    pub package: PackageInfo,
    pub released_at: String,
    #[serde(default)]
    pub notes_url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CatalogComponent {
    pub id: String,
    pub versions: Vec<CatalogVersion>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ComponentCatalog {
    pub schema: u32,
    pub sequence: u64,
    pub generated_at: String,
    pub min_supported_version: semver::Version,
    pub revoked_versions: Vec<semver::Version>,
    pub revoked_keys: Vec<String>,
    pub components: Vec<CatalogComponent>,
}

impl ComponentCatalog {
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        if bytes.len() > MAX_CATALOG_BYTES {
            return Err(Error::LimitExceeded("components.json".into()));
        }
        let catalog: Self = serde_json::from_slice(bytes)?;
        catalog.validate()?;
        Ok(catalog)
    }

    pub fn validate(&self) -> Result<()> {
        if self.schema != SCHEMA {
            return Err(Error::InvalidCatalog(format!(
                "unsupported schema {}",
                self.schema
            )));
        }
        validate_date(&self.generated_at)?;
        let mut ids = BTreeSet::new();
        let mut keys = BTreeSet::new();
        for key in &self.revoked_keys {
            validate_key_id(key)?;
            if !keys.insert(key.clone()) {
                return Err(Error::InvalidCatalog("duplicate revoked key".into()));
            }
        }
        for component in &self.components {
            validate_id(&component.id)?;
            if !ids.insert(&component.id) {
                return Err(Error::InvalidCatalog(format!(
                    "duplicate component {}",
                    component.id
                )));
            }
            let mut versions = BTreeSet::new();
            for version in &component.versions {
                if !versions.insert(&version.version) {
                    return Err(Error::InvalidCatalog(format!(
                        "duplicate component version {}",
                        version.version
                    )));
                }
                if version.platform != COMPONENT_PLATFORM {
                    return Err(Error::UnsupportedPlatform(version.platform.clone()));
                }
                validate_date(&version.released_at)?;
                validate_hash(&version.package.sha256)?;
                require_https(&version.package.url)?;
                for mirror in &version.package.mirrors {
                    require_https(mirror)?;
                }
                if let Some(url) = &version.notes_url {
                    require_https(url)?;
                }
            }
        }
        Ok(())
    }

    pub fn is_revoked(&self, component_id: &str, version: &semver::Version) -> bool {
        component_id == COMPONENT_ID && self.revoked_versions.contains(version)
    }

    pub fn check_rollback(&self, accepted_sequence: u64) -> Result<()> {
        if self.sequence <= accepted_sequence {
            return Err(Error::SequenceRollback {
                actual: self.sequence,
                accepted: accepted_sequence,
            });
        }
        Ok(())
    }

    pub fn compatible_versions(&self, app_version: &semver::Version) -> Vec<&CatalogVersion> {
        self.components
            .iter()
            .filter(|component| component.id == COMPONENT_ID)
            .flat_map(|component| &component.versions)
            .filter(|version| {
                version.platform == COMPONENT_PLATFORM
                    && version.app_range.matches(app_version)
                    && version.version >= self.min_supported_version
                    && !self.is_revoked(COMPONENT_ID, &version.version)
            })
            .collect()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SelfCheck {
    Passed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InstalledComponent {
    pub schema: u32,
    pub id: String,
    pub version: semver::Version,
    pub installed_at: String,
    pub key_id: String,
    pub installer_version: String,
    pub self_check: SelfCheck,
}

impl InstalledComponent {
    pub(crate) fn validate(&self) -> Result<()> {
        if self.schema != SCHEMA {
            return Err(Error::InvalidRegistry(
                "unsupported installed.json schema".into(),
            ));
        }
        validate_id(&self.id)?;
        validate_key_id(&self.key_id)?;
        validate_timestamp(&self.installed_at)?;
        if self.installer_version.is_empty() || self.self_check != SelfCheck::Passed {
            return Err(Error::InvalidRegistry(
                "installation did not complete its self-check".into(),
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RegisteredComponent {
    pub active_version: Option<semver::Version>,
    pub enabled: bool,
    pub installed_versions: Vec<semver::Version>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ComponentRegistry {
    pub schema: u32,
    pub last_catalog_sequence: u64,
    pub updated_at: String,
    pub components: BTreeMap<String, RegisteredComponent>,
}

impl ComponentRegistry {
    pub(crate) fn empty(sequence: u64) -> Self {
        Self {
            schema: SCHEMA,
            last_catalog_sequence: sequence,
            updated_at: utc_timestamp(),
            components: BTreeMap::new(),
        }
    }

    pub(crate) fn validate(&self) -> Result<()> {
        if self.schema != SCHEMA {
            return Err(Error::InvalidRegistry("unsupported registry schema".into()));
        }
        validate_timestamp(&self.updated_at)?;
        for (id, component) in &self.components {
            validate_id(id)?;
            let mut versions = BTreeSet::new();
            for version in &component.installed_versions {
                if !versions.insert(version) {
                    return Err(Error::InvalidRegistry(format!(
                        "duplicate version {version}"
                    )));
                }
            }
            if component.enabled != component.active_version.is_some() {
                return Err(Error::InvalidRegistry(format!(
                    "inconsistent active state for {id}"
                )));
            }
            if component
                .active_version
                .as_ref()
                .is_some_and(|active| !versions.contains(active))
            {
                return Err(Error::InvalidRegistry(format!(
                    "active version is not installed for {id}"
                )));
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ComponentState {
    NotInstalled,
    Installed,
    Disabled,
    Damaged,
    Incompatible,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ComponentStatus {
    pub id: String,
    pub state: ComponentState,
    pub active_version: Option<semver::Version>,
    pub installed_versions: Vec<semver::Version>,
    pub detail: Option<String>,
}

pub const MAX_MANIFEST_BYTES: usize = 1024 * 1024;
pub const MAX_CATALOG_BYTES: usize = 8 * 1024 * 1024;
pub const MAX_SIGNATURE_BYTES: usize = 64 * 1024;

pub(crate) fn validate_id(id: &str) -> Result<()> {
    if id.is_empty()
        || id.len() > 64
        || !id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
    {
        return Err(Error::InvalidId(id.into()));
    }
    Ok(())
}

pub(crate) fn validate_key_id(id: &str) -> Result<()> {
    if id.len() != 16 || !id.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(Error::InvalidManifest(format!(
            "invalid signing key ID {id}"
        )));
    }
    Ok(())
}

pub(crate) fn validate_hash(hash: &str) -> Result<()> {
    if hash.len() != 64 || !hash.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(Error::InvalidHash(hash.into()));
    }
    Ok(())
}

pub(crate) fn require_https(url: &str) -> Result<()> {
    if !url.starts_with("https://") || url.len() <= "https://".len() {
        return Err(Error::InsecureUrl(url.into()));
    }
    Ok(())
}

pub(crate) fn validate_data_path(path: &str, require_payload: bool) -> Result<()> {
    validate_archive_path(path)?;
    let mut parts = path.split('/');
    let top = parts.next().unwrap_or_default();
    if (require_payload && top != "payload")
        || (!require_payload && top != "payload" && top != "licenses")
    {
        return Err(Error::UnsafePath(path.into()));
    }
    if parts.next().is_none() {
        return Err(Error::UnsafePath(path.into()));
    }
    Ok(())
}

/// Validate before joining any path. ZIPs must use `/`, never platform separators.
pub(crate) fn validate_archive_path(path: &str) -> Result<()> {
    if path.is_empty() || path.contains('\0') || path.contains('\\') || path.contains(':') {
        return Err(Error::UnsafePath(path.into()));
    }
    let trimmed = path.strip_suffix('/').unwrap_or(path);
    if trimmed.is_empty() || trimmed.starts_with('/') {
        return Err(Error::UnsafePath(path.into()));
    }
    for part in trimmed.split('/') {
        if part.is_empty() || part == "." || part == ".." {
            return Err(Error::UnsafePath(path.into()));
        }
    }
    Ok(())
}

pub(crate) fn validate_date(date: &str) -> Result<()> {
    let bytes = date.as_bytes();
    if bytes.len() != 10
        || bytes[4] != b'-'
        || bytes[7] != b'-'
        || !bytes
            .iter()
            .enumerate()
            .all(|(i, b)| i == 4 || i == 7 || b.is_ascii_digit())
    {
        return Err(Error::InvalidDate(date.into()));
    }
    let year = date[0..4]
        .parse::<u32>()
        .map_err(|_| Error::InvalidDate(date.into()))?;
    let month = date[5..7]
        .parse::<u32>()
        .map_err(|_| Error::InvalidDate(date.into()))?;
    let day = date[8..10]
        .parse::<u32>()
        .map_err(|_| Error::InvalidDate(date.into()))?;
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return Err(Error::InvalidDate(date.into())),
    };
    if day == 0 || day > days {
        return Err(Error::InvalidDate(date.into()));
    }
    Ok(())
}

pub(crate) fn validate_timestamp(timestamp: &str) -> Result<()> {
    if timestamp.len() != 20 || !timestamp.ends_with('Z') || timestamp.as_bytes()[10] != b'T' {
        return Err(Error::InvalidRegistry(format!(
            "invalid timestamp {timestamp}"
        )));
    }
    validate_date(&timestamp[..10])?;
    let time = &timestamp[11..19];
    if time.as_bytes()[2] != b':'
        || time.as_bytes()[5] != b':'
        || !time
            .bytes()
            .filter(|b| *b != b':')
            .all(|b| b.is_ascii_digit())
    {
        return Err(Error::InvalidRegistry(format!(
            "invalid timestamp {timestamp}"
        )));
    }
    Ok(())
}

pub(crate) fn utc_timestamp() -> String {
    let seconds = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64;
    let days = seconds.div_euclid(86_400);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let mut year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = mp + if mp < 10 { 3 } else { -9 };
    year += i64::from(month <= 2);
    let time = seconds.rem_euclid(86_400);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        time / 3_600,
        (time % 3_600) / 60,
        time % 60
    )
}
