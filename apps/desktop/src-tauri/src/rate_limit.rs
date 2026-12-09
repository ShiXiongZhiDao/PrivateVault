#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use vault_core::VaultError;

const APP_BUCKET: &str = "__app__";

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
struct Bucket {
    failures: u32,
    lockout_until: u64,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct State {
    buckets: BTreeMap<String, Bucket>,
}

pub struct RateLimiter {
    path: PathBuf,
    state: Mutex<State>,
}

impl RateLimiter {
    pub fn open(path: PathBuf) -> Self {
        let state = load(&path).unwrap_or_default();
        Self {
            path,
            state: Mutex::new(state),
        }
    }

    pub fn check(&self, key: &str) -> Result<(), VaultError> {
        let remaining = self.remaining(key);
        if remaining > 0 {
            Err(VaultError::ManagerRateLimited)
        } else {
            Ok(())
        }
    }

    pub fn failure(&self, key: &str) {
        let mut state = self.state.lock().unwrap_or_else(|error| error.into_inner());
        let now = unix_now();
        let mut failures = 0u32;
        for bucket_key in [key, APP_BUCKET] {
            let bucket = state.buckets.entry(bucket_key.to_owned()).or_default();
            bucket.failures = bucket.failures.saturating_add(1);
            failures = failures.max(bucket.failures);
        }
        let cooldown = cooldown_seconds(failures);
        if cooldown > 0 {
            let until = now.saturating_add(cooldown);
            for bucket_key in [key, APP_BUCKET] {
                state
                    .buckets
                    .entry(bucket_key.to_owned())
                    .or_default()
                    .lockout_until = until;
            }
        }
        persist(&self.path, &state);
    }

    pub fn success(&self, key: &str) {
        let mut state = self.state.lock().unwrap_or_else(|error| error.into_inner());
        state.buckets.remove(key);
        state.buckets.remove(APP_BUCKET);
        persist(&self.path, &state);
    }

    pub fn remaining(&self, key: &str) -> u64 {
        let state = self.state.lock().unwrap_or_else(|error| error.into_inner());
        let now = unix_now();
        [key, APP_BUCKET]
            .into_iter()
            .filter_map(|bucket_key| state.buckets.get(bucket_key))
            .map(|bucket| bucket.lockout_until.saturating_sub(now))
            .max()
            .unwrap_or(0)
    }
}

fn cooldown_seconds(failures: u32) -> u64 {
    if failures >= 15 {
        3_600
    } else if failures >= 10 {
        300
    } else if failures >= 5 {
        30
    } else {
        0
    }
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|value| value.as_secs())
        .unwrap_or(0)
}

fn load(path: &PathBuf) -> Option<State> {
    let encrypted = match fs::read(path) {
        Ok(value) => value,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return None,
        Err(error) => {
            eprintln!("rate limit state could not be read; resetting: {error}");
            return None;
        }
    };
    let plaintext = match vault_io::unprotect_data(&encrypted) {
        Ok(value) => value,
        Err(error) => {
            eprintln!("rate limit state could not be decrypted; resetting: {error}");
            return None;
        }
    };
    match serde_json::from_slice(&plaintext) {
        Ok(value) => Some(value),
        Err(error) => {
            eprintln!("rate limit state is malformed; resetting: {error}");
            None
        }
    }
}

fn persist(path: &PathBuf, state: &State) {
    let Ok(plaintext) = serde_json::to_vec(state) else {
        return;
    };
    let Ok(encrypted) = vault_io::protect_data(&plaintext) else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    // This is non-vault app state: loss is fail-open per ADR-0015, so a
    // remove+rename replacement is acceptable here (ADR-0003 governs vault data).
    let temporary = path.with_extension("tmp");
    let Ok(mut file) = fs::File::create(&temporary) else {
        return;
    };
    if file.write_all(&encrypted).is_err() || file.sync_all().is_err() {
        let _ = fs::remove_file(&temporary);
        return;
    }
    drop(file);
    let _ = fs::remove_file(path);
    let _ = fs::rename(&temporary, path);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cooldown_tiers_cap_at_one_hour() {
        assert_eq!(cooldown_seconds(4), 0);
        assert_eq!(cooldown_seconds(5), 30);
        assert_eq!(cooldown_seconds(9), 30);
        assert_eq!(cooldown_seconds(10), 300);
        assert_eq!(cooldown_seconds(14), 300);
        assert_eq!(cooldown_seconds(15), 3_600);
        assert_eq!(cooldown_seconds(200), 3_600);
    }
}
