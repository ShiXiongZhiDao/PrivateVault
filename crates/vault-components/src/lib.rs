#![forbid(unsafe_code)]

//! Signed, data-only runtime components for Private Vault.
//!
//! This crate deliberately has no HTTP or Tauri dependency. The application
//! embeds its trusted minisign public keys, downloads only URLs from a verified
//! [`ComponentCatalog`], and supplies the native runtime self-check to
//! [`ComponentStore::install`]. All signature checks use original file bytes.

pub mod model;
pub mod package;
pub mod paths;
pub mod store;
pub mod trust;

pub use error::{Error, Result};
pub use model::{
    COMPONENT_ID, COMPONENT_KIND, COMPONENT_PLATFORM, CatalogComponent, CatalogVersion,
    ComponentCatalog, ComponentFile, ComponentManifest, ComponentRegistry, ComponentState,
    ComponentStatus, InstalledComponent, License, MAX_CATALOG_BYTES, MAX_SIGNATURE_BYTES, MpvApi,
    PackageInfo, RegisteredComponent, SelfCheck, Upstream,
};
pub use package::{InstallLimits, sha256_hex, verify_package};
pub use paths::ComponentPaths;
pub use store::{ComponentStore, InstallPolicy};
pub use trust::{
    TrustStore, TrustedKey, VerifiedDocument, verify_catalog, verify_document, verify_manifest,
};

mod error;
