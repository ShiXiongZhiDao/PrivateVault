use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use std::fmt;
use vault_engine::{DecryptPreflight, KdfParams};
use vault_security::{Result, VaultError};

use crate::TaskId;

pub const DEFAULT_PREFLIGHT_TTL: Duration = Duration::from_secs(5 * 60);

pub(crate) struct PreflightSession {
    pub created_at: Instant,
    pub preflight: Mutex<Option<DecryptPreflight>>,
}

impl PreflightSession {
    pub fn take(&self, ttl: Duration) -> Result<DecryptPreflight> {
        if self.created_at.elapsed() > ttl {
            return Err(VaultError::InvalidInput("preflight session expired"));
        }
        self.preflight
            .lock()
            .map_err(|_| VaultError::ResourceExhausted)?
            .take()
            .ok_or(VaultError::InvalidInput("preflight session already used"))
    }
}

pub(crate) fn lock<T>(mutex: &Mutex<T>) -> Result<MutexGuard<'_, T>> {
    mutex.lock().map_err(|_| VaultError::ResourceExhausted)
}

#[derive(Clone, Debug, Deserialize, Eq, Hash, PartialEq, Serialize)]
#[serde(transparent)]
pub struct PreflightSessionId(TaskId);

impl PreflightSessionId {
    pub(crate) fn new(value: TaskId) -> Self {
        Self(value)
    }

    pub fn as_str(&self) -> &str {
        self.0.as_str()
    }
}

impl std::str::FromStr for PreflightSessionId {
    type Err = VaultError;

    fn from_str(value: &str) -> Result<Self> {
        Ok(Self(value.parse()?))
    }
}

impl fmt::Display for PreflightSessionId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(formatter)
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreflightInfo {
    pub session_id: PreflightSessionId,
    pub restore_filename: String,
    pub original_file_length: u64,
    pub kdf_params: KdfParams,
}
