#![forbid(unsafe_code)]

use std::fs::File;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use vault_security::{CancellationToken, Result, VaultError};

use crate::windows::{self, OutputDirectory};

#[derive(Debug)]
pub struct TempFile {
    path: PathBuf,
    file: Option<File>,
    directory: OutputDirectory,
    journal: crate::CleanupJournal,
    published: bool,
}

impl TempFile {
    pub fn create(
        directory: &Path,
        journal: &crate::CleanupJournal,
        task_id: &str,
    ) -> Result<Self> {
        let directory = OutputDirectory::open(directory).map_err(VaultError::from)?;
        let (path, file) = loop {
            let name = format!(".pvault-tmp-{}.tmp", vault_crypto::random_hex::<16>()?);
            match windows::create_private_file_in(&directory, std::ffi::OsStr::new(&name)) {
                Ok(file) => break (directory.path().join(name), file),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(VaultError::from(error)),
            }
        };
        if let Err(error) = journal.register(task_id, &path) {
            let _ = windows::delete_owned_file(&file);
            return Err(error);
        }
        Ok(Self {
            path,
            file: Some(file),
            directory,
            journal: journal.clone(),
            published: false,
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn file_mut(&mut self) -> io::Result<&mut File> {
        self.file
            .as_mut()
            .ok_or_else(|| io::Error::other("temp file is closed"))
    }

    pub fn sync(&self) -> Result<()> {
        self.file
            .as_ref()
            .ok_or(VaultError::Io(io::Error::other("temp file is closed")))?
            .sync_all()
            .map_err(VaultError::from)
    }

    pub fn publish(mut self, target: &Path, cancel: &CancellationToken) -> Result<()> {
        let file = self
            .file
            .as_ref()
            .ok_or(VaultError::Io(io::Error::other("temp file is closed")))?;
        file.sync_all().map_err(VaultError::from)?;
        cancel.commit(|| {
            windows::rename_no_replace(file, target, &self.directory).map_err(|error| {
                if error.kind() == io::ErrorKind::AlreadyExists {
                    VaultError::AlreadyExists
                } else {
                    VaultError::from(error)
                }
            })
        })?;
        self.published = true;
        let _ = self.journal.unregister(&self.path);
        Ok(())
    }
}

impl Drop for TempFile {
    fn drop(&mut self) {
        if !self.published
            && let Some(file) = self.file.take()
            && windows::delete_owned_file(&file).is_ok()
        {
            let _ = self.journal.unregister(&self.path);
        }
    }
}

impl Write for TempFile {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        self.file_mut()?.write(buffer)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file_mut()?.flush()
    }
}
