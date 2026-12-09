use std::fs::File;
use std::io::Read;
use std::path::Path;

use serde::Deserialize;
use sha2::{Digest, Sha256};

#[derive(Debug, Deserialize)]
pub(crate) struct EngineLock {
    pub version: String,
    pub entry_size: u64,
    pub entry_sha256: String,
    pub mpv_api: EngineApi,
    pub libmpv_version: String,
    pub ffmpeg_version: String,
}

#[derive(Debug, Deserialize)]
pub(crate) struct EngineApi {
    pub major: u16,
    pub min_minor: u16,
}

pub(crate) fn engine_lock() -> EngineLock {
    match serde_json::from_str(include_str!("../engine.lock.json")) {
        Ok(lock) => lock,
        Err(error) => panic!("engine.lock.json is invalid: {error}"),
    }
}

fn sha256_file(path: &Path) -> Result<String, String> {
    let mut file = File::open(path).map_err(|error| format!("{}: {error}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0_u8; 1024 * 1024];
    loop {
        let read = file.read(&mut buffer).map_err(|error| error.to_string())?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

pub(crate) fn verify_engine(dll: &Path, lock: &EngineLock) -> Result<(), String> {
    let metadata = std::fs::metadata(dll)
        .map_err(|error| format!("video engine missing {}: {error}", dll.display()))?;
    if metadata.len() != lock.entry_size {
        return Err(format!(
            "video engine size mismatch: {} != {}",
            metadata.len(),
            lock.entry_size
        ));
    }
    let digest = sha256_file(dll)?;
    if digest != lock.entry_sha256 {
        return Err("video engine SHA-256 mismatch".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pinned_engine_contract_is_valid() {
        let lock = engine_lock();
        assert_eq!(lock.version, "1.0.0");
        assert_eq!(lock.entry_size, 121_789_952);
        assert_eq!(lock.entry_sha256.len(), 64);
        assert_eq!(lock.mpv_api.major, 2);
        assert!(lock.mpv_api.min_minor >= 6);
    }
}
