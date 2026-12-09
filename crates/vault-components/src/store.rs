use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize, de::DeserializeOwned};

use crate::model::{
    CatalogVersion, ComponentCatalog, ComponentManifest, ComponentRegistry, ComponentState,
    ComponentStatus, InstalledComponent, MAX_MANIFEST_BYTES, RegisteredComponent, SCHEMA,
    SelfCheck, utc_timestamp,
};
use crate::package::{InstallLimits, extract_and_verify, verify_files, verify_package};
use crate::paths::{absolute_normalized, ensure_outside_vaults, ensure_safe_directory};
use crate::trust::{TrustStore, VerifiedDocument, verify_manifest};
use crate::{Error, Result};

static OPERATION_LOCK: OnceLock<Mutex<()>> = OnceLock::new();
static TEMP_COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

#[derive(Debug, Clone, Default)]
pub struct InstallPolicy {
    pub revoked_versions: Vec<semver::Version>,
    pub revoked_keys: Vec<String>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct CatalogState {
    sequence: u64,
    revoked_versions: Vec<semver::Version>,
    revoked_keys: Vec<String>,
}

/// Filesystem-backed official component manager. `vault_roots` must contain every
/// active vault directory; installation is rejected at or below any of those roots.
pub struct ComponentStore {
    root: PathBuf,
}

impl ComponentStore {
    pub fn open(root: impl Into<PathBuf>, vault_roots: &[PathBuf]) -> Result<Self> {
        let root = absolute_normalized(&root.into())?;
        ensure_outside_vaults(&root, vault_roots)?;
        ensure_safe_directory(&root)?;
        ensure_safe_directory(&root.join(".tmp").join("extract"))?;
        Ok(Self { root })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn registry(&self) -> Result<ComponentRegistry> {
        let _guard = lock();
        self.load_registry()
    }

    pub fn last_catalog_sequence(&self) -> Result<u64> {
        let _guard = lock();
        Ok(self.read_catalog_state()?.sequence)
    }

    pub fn install_policy(&self) -> Result<InstallPolicy> {
        let _guard = lock();
        let state = self.read_catalog_state()?;
        Ok(InstallPolicy {
            revoked_versions: state.revoked_versions,
            revoked_keys: state.revoked_keys,
        })
    }

    /// Record a catalog only after `verify_catalog` returned `verified`. Sequence
    /// and revocation policy share one atomic file so corruption cannot reset either.
    pub fn accept_catalog(
        &self,
        catalog: &ComponentCatalog,
        verified: &VerifiedDocument,
    ) -> Result<()> {
        let _guard = lock();
        if catalog
            .revoked_keys
            .iter()
            .any(|key| key.eq_ignore_ascii_case(&verified.key_id))
        {
            return Err(Error::RevokedKey(verified.key_id.clone()));
        }
        let accepted = self.read_catalog_state()?.sequence;
        if catalog.sequence <= accepted {
            return Err(Error::SequenceRollback {
                actual: catalog.sequence,
                accepted,
            });
        }
        atomic_json(
            &self.root.join("catalog-state.json"),
            &CatalogState {
                sequence: catalog.sequence,
                revoked_versions: catalog.revoked_versions.clone(),
                revoked_keys: catalog.revoked_keys.clone(),
            },
        )?;
        let mut registry = self.load_registry()?;
        registry.last_catalog_sequence = catalog.sequence;
        registry.updated_at = utc_timestamp();
        atomic_json(&self.registry_path(), &registry)
    }

    pub fn install(
        &self,
        package: &[u8],
        trust: &TrustStore,
        policy: &InstallPolicy,
        app_version: &semver::Version,
        limits: &InstallLimits,
        self_check: impl FnOnce(&ComponentManifest, &Path) -> Result<()>,
    ) -> Result<InstalledComponent> {
        self.install_inner(
            package,
            trust,
            policy,
            app_version,
            limits,
            None,
            self_check,
        )
    }

    /// Local import is allowed, but the catalog hash still binds the bytes to the
    /// signed version entry. The app layer owns downloading and mirror selection.
    #[allow(clippy::too_many_arguments)]
    pub fn install_catalog_package(
        &self,
        package: &[u8],
        catalog_version: &crate::CatalogVersion,
        trust: &TrustStore,
        policy: &InstallPolicy,
        app_version: &semver::Version,
        limits: &InstallLimits,
        self_check: impl FnOnce(&ComponentManifest, &Path) -> Result<()>,
    ) -> Result<InstalledComponent> {
        verify_package(package, &catalog_version.package)?;
        self.install_inner(
            package,
            trust,
            policy,
            app_version,
            limits,
            Some(catalog_version),
            self_check,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn install_inner(
        &self,
        package: &[u8],
        trust: &TrustStore,
        policy: &InstallPolicy,
        app_version: &semver::Version,
        limits: &InstallLimits,
        expected: Option<&CatalogVersion>,
        self_check: impl FnOnce(&ComponentManifest, &Path) -> Result<()>,
    ) -> Result<InstalledComponent> {
        let _guard = lock();
        let mut staging = TemporaryDirectory::create(&self.root.join(".tmp").join("extract"))?;
        let extracted = extract_and_verify(
            package,
            staging.path(),
            trust,
            &policy.revoked_keys,
            app_version,
            limits,
        )?;
        if policy
            .revoked_versions
            .contains(&extracted.manifest.version)
        {
            return Err(Error::RevokedVersion(
                extracted.manifest.version.to_string(),
            ));
        }
        if let Some(expected) = expected
            && (extracted.manifest.version != expected.version
                || extracted.manifest.app_range != expected.app_range
                || extracted.manifest.mpv_api != expected.mpv_api
                || extracted.manifest.platform != expected.platform)
        {
            return Err(Error::InvalidManifest(
                "manifest does not match its catalog version".into(),
            ));
        }

        // No active pointer or registry state is touched until extraction, all
        // hashes, compatibility, and the app-provided native self-check succeed.
        self_check(&extracted.manifest, staging.path())?;
        let installed = InstalledComponent {
            schema: SCHEMA,
            id: extracted.manifest.id.clone(),
            version: extracted.manifest.version.clone(),
            installed_at: utc_timestamp(),
            key_id: extracted.key_id,
            installer_version: env!("CARGO_PKG_VERSION").to_string(),
            self_check: SelfCheck::Passed,
        };
        atomic_json(&staging.path().join("installed.json"), &installed)?;

        let component_root = self.component_root(&installed.id)?;
        let destination = component_root.join(installed.version.to_string());
        if fs::symlink_metadata(&destination).is_ok() {
            return Err(Error::AlreadyInstalled {
                id: installed.id.clone(),
                version: installed.version.to_string(),
            });
        }
        let previous_pointer = self.read_active_pointer(&installed.id)?;
        fs::rename(staging.path(), &destination).map_err(|error| Error::io(&destination, error))?;
        staging.keep();

        let mut registry = self.load_registry()?;
        let entry =
            registry
                .components
                .entry(installed.id.clone())
                .or_insert(RegisteredComponent {
                    active_version: None,
                    enabled: false,
                    installed_versions: Vec::new(),
                });
        if !entry.installed_versions.contains(&installed.version) {
            entry.installed_versions.push(installed.version.clone());
            entry.installed_versions.sort();
        }
        entry.active_version = Some(installed.version.clone());
        entry.enabled = true;
        registry.updated_at = utc_timestamp();
        if let Err(error) = self.activate_inner(&installed.id, &installed.version, registry) {
            let _ = restore_pointer(
                &self.active_path(&installed.id),
                previous_pointer
                    .map(|version| version.to_string())
                    .as_deref(),
            );
            return Err(error);
        }
        Ok(installed)
    }

    pub fn verify_installed(
        &self,
        id: &str,
        version: &semver::Version,
        trust: &TrustStore,
        app_version: &semver::Version,
        revoked_keys: &[String],
    ) -> Result<ComponentManifest> {
        let _guard = lock();
        let directory = self.version_directory(id, version)?;
        let installed = self.read_installed(&directory)?;
        if installed.id != id || &installed.version != version {
            return Err(Error::InvalidRegistry(
                "installed.json identity mismatch".into(),
            ));
        }
        let manifest_bytes =
            read_bounded(&directory.join("manifest.json"), MAX_MANIFEST_BYTES as u64)?;
        let signature = read_bounded(&directory.join("manifest.minisig"), 64 * 1024)?;
        let (manifest, verified) =
            verify_manifest(manifest_bytes.as_slice(), &signature, trust, revoked_keys)?;
        if manifest.id != id || manifest.version != *version {
            return Err(Error::InvalidManifest("manifest identity mismatch".into()));
        }
        if !installed.key_id.eq_ignore_ascii_case(&verified.key_id) {
            return Err(Error::UntrustedKey(verified.key_id));
        }
        manifest.check_application(app_version)?;
        verify_files(&manifest, &directory)?;
        Ok(manifest)
    }

    pub fn verify_active(
        &self,
        id: &str,
        trust: &TrustStore,
        app_version: &semver::Version,
        revoked_keys: &[String],
    ) -> Result<Option<ComponentManifest>> {
        let _guard = lock();
        let registry = self.load_registry()?;
        let Some(active) = registry
            .components
            .get(id)
            .and_then(|entry| entry.active_version.clone())
        else {
            return Ok(None);
        };
        self.verify_installed_unlocked(id, &active, trust, app_version, revoked_keys)
            .map(Some)
    }

    pub fn enable(
        &self,
        id: &str,
        version: &semver::Version,
        trust: &TrustStore,
        app_version: &semver::Version,
        revoked_keys: &[String],
    ) -> Result<()> {
        let _guard = lock();
        self.verify_installed_unlocked(id, version, trust, app_version, revoked_keys)?;
        let mut registry = self.load_registry()?;
        let entry = registry
            .components
            .get_mut(id)
            .ok_or_else(|| Error::ComponentNotInstalled(id.into()))?;
        entry.active_version = Some(version.clone());
        entry.enabled = true;
        registry.updated_at = utc_timestamp();
        self.activate_inner(id, version, registry)
    }

    pub fn disable(&self, id: &str) -> Result<()> {
        let _guard = lock();
        let mut registry = self.load_registry()?;
        let entry = registry
            .components
            .get_mut(id)
            .ok_or_else(|| Error::ComponentNotInstalled(id.into()))?;
        let previous = self.read_active_pointer(id)?;
        let active_path = self.active_path(id);
        if active_path.exists() {
            fs::remove_file(&active_path).map_err(|error| Error::io(&active_path, error))?;
        }
        entry.active_version = None;
        entry.enabled = false;
        registry.updated_at = utc_timestamp();
        if let Err(error) = atomic_json(&self.registry_path(), &registry) {
            let _ = restore_pointer(
                &active_path,
                previous.map(|version| version.to_string()).as_deref(),
            );
            return Err(error);
        }
        Ok(())
    }

    pub fn rollback(
        &self,
        id: &str,
        trust: &TrustStore,
        app_version: &semver::Version,
        revoked_keys: &[String],
    ) -> Result<()> {
        let _guard = lock();
        let registry = self.load_registry()?;
        let entry = registry
            .components
            .get(id)
            .ok_or_else(|| Error::ComponentNotInstalled(id.into()))?;
        let current = entry
            .active_version
            .clone()
            .ok_or_else(|| Error::ComponentNotInstalled(id.into()))?;
        let previous = entry
            .installed_versions
            .iter()
            .filter(|version| **version < current)
            .max()
            .cloned()
            .ok_or_else(|| Error::NoPreviousVersion(id.into()))?;
        self.verify_installed_unlocked(id, &previous, trust, app_version, revoked_keys)?;
        let mut registry = self.load_registry()?;
        let entry = registry
            .components
            .get_mut(id)
            .ok_or_else(|| Error::ComponentNotInstalled(id.into()))?;
        entry.active_version = Some(previous.clone());
        entry.enabled = true;
        registry.updated_at = utc_timestamp();
        self.activate_inner(id, &previous, registry)
    }

    pub fn uninstall(&self, id: &str) -> Result<()> {
        let _guard = lock();
        let component_root = self.component_root(id)?;
        if !component_root.exists() {
            return Err(Error::ComponentNotInstalled(id.into()));
        }
        let metadata = fs::symlink_metadata(&component_root)
            .map_err(|error| Error::io(&component_root, error))?;
        if metadata.file_type().is_symlink()
            || crate::package::is_reparse_point(&metadata)
            || !metadata.is_dir()
        {
            return Err(Error::UnsafePath(component_root.display().to_string()));
        }
        let mut registry = self.load_registry()?;
        let active_path = self.active_path(id);
        if active_path.exists() {
            fs::remove_file(&active_path).map_err(|error| Error::io(&active_path, error))?;
        }
        registry.components.remove(id);
        registry.updated_at = utc_timestamp();
        atomic_json(&self.registry_path(), &registry)?;
        fs::remove_dir_all(&component_root).map_err(|error| Error::io(component_root, error))?;
        // If removal fails after registry publication, recovery conservatively
        // reports the files as disabled instead of making them loadable.
        Ok(())
    }

    pub fn status(
        &self,
        id: &str,
        trust: &TrustStore,
        app_version: &semver::Version,
        revoked_keys: &[String],
    ) -> Result<ComponentStatus> {
        let _guard = lock();
        let registry = self.load_registry()?;
        let Some(entry) = registry.components.get(id) else {
            return Ok(ComponentStatus {
                id: id.into(),
                state: ComponentState::NotInstalled,
                active_version: None,
                installed_versions: Vec::new(),
                detail: None,
            });
        };
        let base = ComponentStatus {
            id: id.into(),
            state: if entry.enabled {
                ComponentState::Installed
            } else {
                ComponentState::Disabled
            },
            active_version: entry.active_version.clone(),
            installed_versions: entry.installed_versions.clone(),
            detail: None,
        };
        let Some(active) = entry.active_version.clone() else {
            return Ok(base);
        };
        match self.verify_installed_unlocked(id, &active, trust, app_version, revoked_keys) {
            Ok(_) => Ok(base),
            Err(error) => {
                let state = match error {
                    Error::IncompatibleApplication { .. }
                    | Error::UnsupportedPlatform(_)
                    | Error::IncompatibleMpv { .. } => ComponentState::Incompatible,
                    _ => ComponentState::Damaged,
                };
                Ok(ComponentStatus {
                    state,
                    detail: Some(error.to_string()),
                    ..base
                })
            }
        }
    }

    /// Rebuild missing/invalid registry metadata and a missing active pointer,
    /// then re-verify the active payload. Damaged files are never replaced implicitly.
    pub fn repair(
        &self,
        id: &str,
        trust: &TrustStore,
        app_version: &semver::Version,
        revoked_keys: &[String],
    ) -> Result<ComponentStatus> {
        let _guard = lock();
        let registry = self.load_registry()?;
        let Some(entry) = registry.components.get(id) else {
            return Ok(ComponentStatus {
                id: id.into(),
                state: ComponentState::NotInstalled,
                active_version: None,
                installed_versions: Vec::new(),
                detail: None,
            });
        };
        if let Some(active) = &entry.active_version
            && !self.active_path(id).exists()
        {
            atomic_write(&self.active_path(id), active.to_string().as_bytes())?;
        }
        let base = ComponentStatus {
            id: id.into(),
            state: if entry.enabled {
                ComponentState::Installed
            } else {
                ComponentState::Disabled
            },
            active_version: entry.active_version.clone(),
            installed_versions: entry.installed_versions.clone(),
            detail: None,
        };
        let Some(active) = entry.active_version.clone() else {
            return Ok(base);
        };
        match self.verify_installed_unlocked(id, &active, trust, app_version, revoked_keys) {
            Ok(_) => Ok(base),
            Err(error) => {
                let state = match error {
                    Error::IncompatibleApplication { .. }
                    | Error::UnsupportedPlatform(_)
                    | Error::IncompatibleMpv { .. } => ComponentState::Incompatible,
                    _ => ComponentState::Damaged,
                };
                Ok(ComponentStatus {
                    state,
                    detail: Some(error.to_string()),
                    ..base
                })
            }
        }
    }

    pub fn cleanup_temporary(&self) -> Result<()> {
        let _guard = lock();
        let temporary = self.root.join(".tmp");
        if !temporary.exists() {
            return Ok(());
        }
        for entry in fs::read_dir(&temporary).map_err(|error| Error::io(&temporary, error))? {
            let entry = entry.map_err(|error| Error::io(&temporary, error))?;
            let path = entry.path();
            let metadata = entry.metadata().map_err(|error| Error::io(&path, error))?;
            if metadata.file_type().is_symlink() || crate::package::is_reparse_point(&metadata) {
                return Err(Error::UnsafePath(path.display().to_string()));
            }
            if metadata.is_dir() {
                fs::remove_dir_all(&path).map_err(|error| Error::io(path, error))?;
            } else {
                fs::remove_file(&path).map_err(|error| Error::io(path, error))?;
            }
        }
        Ok(())
    }

    fn verify_installed_unlocked(
        &self,
        id: &str,
        version: &semver::Version,
        trust: &TrustStore,
        app_version: &semver::Version,
        revoked_keys: &[String],
    ) -> Result<ComponentManifest> {
        let directory = self.version_directory(id, version)?;
        let installed = self.read_installed(&directory)?;
        if installed.id != id || &installed.version != version {
            return Err(Error::InvalidRegistry(
                "installed.json identity mismatch".into(),
            ));
        }
        let manifest_bytes =
            read_bounded(&directory.join("manifest.json"), MAX_MANIFEST_BYTES as u64)?;
        let signature = read_bounded(&directory.join("manifest.minisig"), 64 * 1024)?;
        let (manifest, verified) =
            verify_manifest(manifest_bytes.as_slice(), &signature, trust, revoked_keys)?;
        if manifest.id != id
            || manifest.version != *version
            || !installed.key_id.eq_ignore_ascii_case(&verified.key_id)
        {
            return Err(Error::InvalidRegistry(
                "installed identity or signing key mismatch".into(),
            ));
        }
        manifest.check_application(app_version)?;
        verify_files(&manifest, &directory)?;
        Ok(manifest)
    }

    fn activate_inner(
        &self,
        id: &str,
        version: &semver::Version,
        registry: ComponentRegistry,
    ) -> Result<()> {
        atomic_write(&self.active_path(id), version.to_string().as_bytes())?;
        atomic_json(&self.registry_path(), &registry)
    }

    fn load_registry(&self) -> Result<ComponentRegistry> {
        let sequence = self.read_catalog_state()?.sequence;
        let persisted = match read_json::<ComponentRegistry>(&self.registry_path(), 1024 * 1024) {
            Ok(registry) => {
                registry.validate()?;
                Some(registry)
            }
            Err(Error::Io { source, .. }) if source.kind() == std::io::ErrorKind::NotFound => None,
            Err(Error::Json(_)) | Err(Error::InvalidRegistry(_)) => None,
            Err(error) => return Err(error),
        };
        let prior_active: BTreeMap<String, Option<semver::Version>> = persisted
            .as_ref()
            .map(|registry| {
                registry
                    .components
                    .iter()
                    .map(|(id, entry)| (id.clone(), entry.active_version.clone()))
                    .collect()
            })
            .unwrap_or_default();
        let mut discovered = self.scan_installations()?;
        let mut registry = persisted.unwrap_or_else(|| ComponentRegistry::empty(sequence));
        registry.last_catalog_sequence = sequence;

        let ids: BTreeSet<String> = registry
            .components
            .keys()
            .cloned()
            .chain(discovered.keys().cloned())
            .collect();
        for id in ids {
            let versions = discovered.remove(&id).unwrap_or_default();
            if versions.is_empty() {
                registry.components.remove(&id);
                continue;
            }
            let entry = registry
                .components
                .entry(id.clone())
                .or_insert(RegisteredComponent {
                    active_version: None,
                    enabled: false,
                    installed_versions: Vec::new(),
                });
            entry.installed_versions = versions.into_keys().collect();
            let pointer = self.read_active_pointer(&id)?;
            let pointer_missing = pointer.is_none();
            let prior = prior_active.get(&id).cloned().flatten();
            entry.active_version = pointer
                .or(prior)
                .filter(|version| entry.installed_versions.contains(version));
            entry.enabled = entry.active_version.is_some();
            if entry.enabled
                && pointer_missing
                && let Some(active) = &entry.active_version
            {
                atomic_write(&self.active_path(&id), active.to_string().as_bytes())?;
            }
        }
        registry.updated_at = utc_timestamp();
        // Reconciliation is itself recoverable and uses the same atomic publication path.
        atomic_json(&self.registry_path(), &registry)?;
        Ok(registry)
    }

    fn scan_installations(
        &self,
    ) -> Result<BTreeMap<String, BTreeMap<semver::Version, InstalledComponent>>> {
        let mut output: BTreeMap<String, BTreeMap<semver::Version, InstalledComponent>> =
            BTreeMap::new();
        let entries = match fs::read_dir(&self.root) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(output),
            Err(error) => return Err(Error::io(&self.root, error)),
        };
        for entry in entries {
            let entry = entry.map_err(|error| Error::io(&self.root, error))?;
            let metadata = entry
                .metadata()
                .map_err(|error| Error::io(entry.path(), error))?;
            if metadata.file_type().is_symlink()
                || crate::package::is_reparse_point(&metadata)
                || !metadata.is_dir()
            {
                continue;
            }
            let id = entry.file_name().to_string_lossy().into_owned();
            if id.starts_with('.') || crate::model::validate_id(&id).is_err() {
                continue;
            }
            let mut versions = BTreeMap::new();
            for version_entry in
                fs::read_dir(entry.path()).map_err(|error| Error::io(entry.path(), error))?
            {
                let version_entry =
                    version_entry.map_err(|error| Error::io(entry.path(), error))?;
                let metadata = version_entry
                    .metadata()
                    .map_err(|error| Error::io(version_entry.path(), error))?;
                if metadata.file_type().is_symlink()
                    || crate::package::is_reparse_point(&metadata)
                    || !metadata.is_dir()
                {
                    continue;
                }
                let Ok(version) = version_entry
                    .file_name()
                    .to_string_lossy()
                    .parse::<semver::Version>()
                else {
                    continue;
                };
                match self.read_installed(&version_entry.path()) {
                    Ok(installed) if installed.id == id && installed.version == version => {
                        versions.insert(version, installed);
                    }
                    Ok(_)
                    | Err(Error::Json(_))
                    | Err(Error::InvalidRegistry(_))
                    | Err(Error::Io { .. }) => {}
                    Err(error) => return Err(error),
                }
            }
            if !versions.is_empty() {
                output.insert(id, versions);
            }
        }
        Ok(output)
    }

    fn read_installed(&self, directory: &Path) -> Result<InstalledComponent> {
        let metadata =
            fs::symlink_metadata(directory).map_err(|error| Error::io(directory, error))?;
        if metadata.file_type().is_symlink()
            || crate::package::is_reparse_point(&metadata)
            || !metadata.is_dir()
        {
            return Err(Error::UnsafePath(directory.display().to_string()));
        }
        let installed =
            read_json::<InstalledComponent>(&directory.join("installed.json"), 64 * 1024)?;
        installed.validate()?;
        Ok(installed)
    }

    fn read_catalog_state(&self) -> Result<CatalogState> {
        match read_json::<CatalogState>(&self.root.join("catalog-state.json"), 64 * 1024) {
            Ok(state) => Ok(state),
            Err(Error::Io { source, .. }) if source.kind() == std::io::ErrorKind::NotFound => {
                Ok(CatalogState::default())
            }
            Err(Error::Json(_)) => Err(Error::InvalidRegistry("catalog state is malformed".into())),
            Err(error) => Err(error),
        }
    }

    fn read_active_pointer(&self, id: &str) -> Result<Option<semver::Version>> {
        let path = self.active_path(id);
        let bytes = match read_bounded(&path, 128) {
            Ok(bytes) => bytes,
            Err(Error::Io { source, .. }) if source.kind() == std::io::ErrorKind::NotFound => {
                return Ok(None);
            }
            Err(error) => return Err(error),
        };
        let text = std::str::from_utf8(&bytes)
            .map_err(|_| Error::InvalidRegistry("active pointer is not UTF-8".into()))?;
        text.trim()
            .parse::<semver::Version>()
            .map(Some)
            .map_err(Error::Semver)
    }

    fn component_root(&self, id: &str) -> Result<PathBuf> {
        crate::model::validate_id(id)?;
        let path = self.root.join(id);
        ensure_safe_directory(&path)?;
        Ok(path)
    }

    fn version_directory(&self, id: &str, version: &semver::Version) -> Result<PathBuf> {
        let path = self.component_root(id)?.join(version.to_string());
        let metadata = fs::symlink_metadata(&path).map_err(|error| Error::io(&path, error))?;
        if metadata.file_type().is_symlink()
            || crate::package::is_reparse_point(&metadata)
            || !metadata.is_dir()
        {
            return Err(Error::UnsafePath(path.display().to_string()));
        }
        Ok(path)
    }

    fn active_path(&self, id: &str) -> PathBuf {
        self.root.join(id).join("active")
    }

    fn registry_path(&self) -> PathBuf {
        self.root.join("registry.json")
    }
}

fn lock() -> MutexGuard<'static, ()> {
    OPERATION_LOCK
        .get_or_init(|| Mutex::new(()))
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn read_bounded(path: &Path, maximum: u64) -> Result<Vec<u8>> {
    let metadata = fs::symlink_metadata(path).map_err(|error| Error::io(path, error))?;
    if metadata.file_type().is_symlink()
        || crate::package::is_reparse_point(&metadata)
        || !metadata.is_file()
    {
        return Err(Error::UnsafePath(path.display().to_string()));
    }
    if metadata.len() > maximum {
        return Err(Error::LimitExceeded(path.display().to_string()));
    }
    let mut file = File::open(path).map_err(|error| Error::io(path, error))?;
    let mut bytes = Vec::with_capacity(metadata.len() as usize);
    (&mut file)
        .take(maximum + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| Error::io(path, error))?;
    if bytes.len() as u64 > maximum {
        return Err(Error::LimitExceeded(path.display().to_string()));
    }
    Ok(bytes)
}

fn read_json<T: DeserializeOwned>(path: &Path, maximum: u64) -> Result<T> {
    serde_json::from_slice(&read_bounded(path, maximum)?).map_err(Error::from)
}

fn atomic_json<T: serde::Serialize>(path: &Path, value: &T) -> Result<()> {
    let bytes = serde_json::to_vec_pretty(value)?;
    atomic_write(path, &bytes)
}

fn atomic_write(path: &Path, bytes: &[u8]) -> Result<()> {
    let parent = path
        .parent()
        .ok_or_else(|| Error::UnsafePath(path.display().to_string()))?;
    ensure_safe_directory(parent)?;
    for _ in 0..100 {
        let temporary = parent.join(format!(
            ".{}.{}.{}.tmp",
            path.file_name().unwrap_or_default().to_string_lossy(),
            std::process::id(),
            TEMP_COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        let mut file = match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)
        {
            Ok(file) => file,
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(Error::io(temporary, error)),
        };
        let result = (|| {
            file.write_all(bytes)
                .map_err(|error| Error::io(&temporary, error))?;
            file.sync_all()
                .map_err(|error| Error::io(&temporary, error))?;
            // std::fs::rename uses replace-existing semantics on Windows and an
            // atomic same-filesystem rename on Unix.
            fs::rename(&temporary, path).map_err(|error| Error::io(path, error))?;
            #[cfg(not(windows))]
            if let Ok(directory) = File::open(parent) {
                directory
                    .sync_all()
                    .map_err(|error| Error::io(parent, error))?;
            }
            Ok(())
        })();
        if result.is_err() {
            let _ = fs::remove_file(&temporary);
        }
        return result;
    }
    Err(Error::LimitExceeded("atomic temporary file retries".into()))
}

fn restore_pointer(path: &Path, previous: Option<&str>) -> Result<()> {
    match previous {
        Some(version) => atomic_write(path, version.as_bytes()),
        None => match fs::remove_file(path) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(Error::io(path, error)),
        },
    }
}

struct TemporaryDirectory {
    path: PathBuf,
    keep: bool,
}

impl TemporaryDirectory {
    fn create(parent: &Path) -> Result<Self> {
        ensure_safe_directory(parent)?;
        for _ in 0..100 {
            let nonce = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos();
            let path = parent.join(format!(
                "component-{}-{nonce}-{}",
                std::process::id(),
                TEMP_COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            ));
            match fs::create_dir(&path) {
                Ok(()) => return Ok(Self { path, keep: false }),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(Error::io(path, error)),
            }
        }
        Err(Error::LimitExceeded("temporary directory retries".into()))
    }

    fn path(&self) -> &Path {
        &self.path
    }

    fn keep(&mut self) {
        self.keep = true;
    }
}

impl Drop for TemporaryDirectory {
    fn drop(&mut self) {
        if !self.keep {
            let _ = fs::remove_dir_all(&self.path);
        }
    }
}
