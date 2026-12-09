#![forbid(unsafe_code)]

use std::path::PathBuf;

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct TaskProgress {
    pub files_total: u64,
    pub files_done: u64,
    pub bytes_total: u64,
    pub bytes_done: u64,
    pub current_file: Option<PathBuf>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SkippedFile {
    pub path: PathBuf,
    pub reason: String,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ImportReport {
    pub imported: u64,
    pub bytes: u64,
    pub cancelled: bool,
    pub skipped: Vec<SkippedFile>,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ExportReport {
    pub exported: u64,
    pub bytes: u64,
    pub cancelled: bool,
    pub skipped: Vec<SkippedFile>,
}
