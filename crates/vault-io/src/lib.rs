#![allow(unsafe_code)]

mod filename;
mod journal;
mod space;
mod temp;
mod windows;

pub use filename::{FilenameMode, output_filename, safe_restore_filename};
pub use journal::{CleanupJournal, JournalEntry, cleanup_confirmed, pending_temp_files};
pub use space::{available_space, ensure_available};
pub use temp::TempFile;
pub use windows::{
    is_workstation_locked, open_source_file, protect_data, restrict_directory_to_current_user,
    unprotect_data,
};
