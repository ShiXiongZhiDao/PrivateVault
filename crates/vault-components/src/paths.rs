use std::fs;
use std::path::{Component, Path, PathBuf};

use crate::{Error, Result};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComponentPaths {
    pub install_base: PathBuf,
    pub components_root: PathBuf,
    pub portable: bool,
}

impl ComponentPaths {
    pub fn resolve(executable_dir: &Path, local_app_data: &Path) -> Result<Self> {
        let portable = executable_dir.join("portable.flag").is_file();
        let install_base = if portable {
            executable_dir.to_path_buf()
        } else {
            local_app_data.join("PrivateVault")
        };
        Ok(Self {
            components_root: install_base.join("components"),
            install_base,
            portable,
        })
    }

    pub fn for_current_process() -> Result<Self> {
        let executable =
            std::env::current_exe().map_err(|error| Error::io("current executable", error))?;
        let executable_dir = executable.parent().ok_or_else(|| Error::Io {
            path: executable.clone(),
            source: std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "executable has no parent",
            ),
        })?;
        let local_app_data = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .ok_or_else(|| Error::Io {
                path: PathBuf::from("LOCALAPPDATA"),
                source: std::io::Error::new(
                    std::io::ErrorKind::NotFound,
                    "LOCALAPPDATA is not set",
                ),
            })?;
        Self::resolve(executable_dir, &local_app_data)
    }
}

pub(crate) fn absolute_normalized(path: &Path) -> Result<PathBuf> {
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .map_err(|error| Error::io(path, error))?
            .join(path)
    };
    let mut output = PathBuf::new();
    for component in absolute.components() {
        match component {
            Component::Prefix(prefix) => output.push(prefix.as_os_str()),
            Component::RootDir => output.push(Path::new(std::path::MAIN_SEPARATOR_STR)),
            Component::CurDir => {}
            Component::ParentDir => {
                output.pop();
            }
            Component::Normal(part) => output.push(part),
        }
    }
    Ok(output)
}

pub(crate) fn comparable_path(path: &Path) -> String {
    let value = path.to_string_lossy();
    #[cfg(windows)]
    {
        value.to_lowercase()
    }
    #[cfg(not(windows))]
    {
        value.into_owned()
    }
}

pub(crate) fn resolved_for_compare(path: &Path) -> Result<PathBuf> {
    let absolute = absolute_normalized(path)?;
    if let Ok(resolved) = fs::canonicalize(&absolute) {
        return Ok(resolved);
    }
    let mut suffix = Vec::new();
    let mut ancestor = absolute.as_path();
    while !ancestor.exists() {
        let name = ancestor.file_name().ok_or_else(|| Error::Io {
            path: absolute.clone(),
            source: std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "path has no existing ancestor",
            ),
        })?;
        suffix.push(name.to_os_string());
        ancestor = ancestor.parent().ok_or_else(|| Error::Io {
            path: absolute.clone(),
            source: std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "path has no existing ancestor",
            ),
        })?;
    }
    let mut resolved = fs::canonicalize(ancestor).map_err(|error| Error::io(ancestor, error))?;
    for part in suffix.into_iter().rev() {
        resolved.push(part);
    }
    Ok(resolved)
}

pub(crate) fn ensure_outside_vaults(root: &Path, vault_roots: &[PathBuf]) -> Result<()> {
    let root = resolved_for_compare(root)?;
    if root.ancestors().any(|ancestor| {
        ancestor.extension().is_some_and(|extension| {
            extension.eq_ignore_ascii_case("pvmvault") || extension.eq_ignore_ascii_case("pvault")
        })
    }) {
        return Err(Error::InsideVault(root));
    }
    let key = comparable_path(&root);
    for vault in vault_roots {
        let vault = resolved_for_compare(vault)?;
        if key.starts_with(&comparable_path(&vault)) {
            return Err(Error::InsideVault(root));
        }
    }
    Ok(())
}

pub(crate) fn ensure_safe_directory(path: &Path) -> Result<()> {
    let mut pending = Vec::new();
    let mut current = path;
    loop {
        match fs::symlink_metadata(current) {
            Ok(metadata) => {
                if metadata.file_type().is_symlink()
                    || crate::package::is_reparse_point(&metadata)
                    || !metadata.is_dir()
                {
                    return Err(Error::UnsafePath(current.display().to_string()));
                }
                break;
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                pending.push(current);
                current = current.parent().ok_or_else(|| Error::io(path, error))?;
            }
            Err(error) => return Err(Error::io(current, error)),
        }
    }
    for directory in pending.into_iter().rev() {
        fs::create_dir(directory).map_err(|source| Error::io(directory, source))?;
        let metadata =
            fs::symlink_metadata(directory).map_err(|source| Error::io(directory, source))?;
        if metadata.file_type().is_symlink() || crate::package::is_reparse_point(&metadata) {
            return Err(Error::UnsafePath(directory.display().to_string()));
        }
    }
    Ok(())
}
