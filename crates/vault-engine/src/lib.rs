#![forbid(unsafe_code)]

mod decrypt;
mod encrypt;
mod progress;
mod verify;

pub use decrypt::{
    DecryptPreflight, PvltReader, decrypt_file, decrypt_file_as, decrypt_filename,
    preflight_decrypt, preflight_decrypt_from_file,
};
pub use encrypt::{
    BatchKek, EncryptRequest, encrypt_file, encrypt_file_with_batch, encrypt_stream,
    encrypt_stream_with_batch,
};
pub use progress::{Progress, ProgressStage};
pub use secrecy::SecretString;
pub use vault_crypto::{KdfParams, random_array, random_hex};
pub use vault_format::{StructureReport, inspect_container};
pub use vault_io::{
    CleanupJournal, FilenameMode, JournalEntry, cleanup_confirmed, open_source_file,
    pending_temp_files,
};
pub use vault_security::{CancellationToken, Result as VaultResult, VaultError};
pub use verify::{verify_container, verify_open_container};
