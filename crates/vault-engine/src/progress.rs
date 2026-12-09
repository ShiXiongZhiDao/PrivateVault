use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ProgressStage {
    Authenticating,
    Encrypting,
    Decrypting,
    Verifying,
    Publishing,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Progress {
    pub stage: ProgressStage,
    pub processed_bytes: u64,
    pub total_bytes: u64,
}
