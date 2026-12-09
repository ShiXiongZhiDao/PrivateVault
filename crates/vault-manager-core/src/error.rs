#![forbid(unsafe_code)]

use vault_security::VaultError;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ManagerErrorCategory {
    Locked,
    Busy,
    WrongPassword,
    Unsupported,
    Corrupt,
    Limit,
    PathNotAllowed,
    SessionExpired,
    Io,
    InvalidInput,
}

impl ManagerErrorCategory {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Locked => "locked",
            Self::Busy => "busy",
            Self::WrongPassword => "wrong_password",
            Self::Unsupported => "unsupported",
            Self::Corrupt => "corrupt",
            Self::Limit => "limit",
            Self::PathNotAllowed => "path_not_allowed",
            Self::SessionExpired => "session_expired",
            Self::Io => "io_error",
            Self::InvalidInput => "invalid_input",
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ManagerError {
    pub category: ManagerErrorCategory,
    pub code: u32,
    pub message: &'static str,
}

impl ManagerError {
    pub const fn new(category: ManagerErrorCategory, code: u32, message: &'static str) -> Self {
        Self {
            category,
            code,
            message,
        }
    }

    pub fn category(&self) -> &'static str {
        self.category.as_str()
    }
    pub fn code(&self) -> u32 {
        self.code
    }

    pub fn safe_error(&self) -> vault_security::SafeError {
        vault_security::SafeError {
            category: self.category(),
            code: self.code,
        }
    }
}

impl std::fmt::Display for ManagerError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.message)
    }
}

impl std::error::Error for ManagerError {}

impl From<VaultError> for ManagerError {
    fn from(error: VaultError) -> Self {
        let category = match error.category() {
            "locked" => ManagerErrorCategory::Locked,
            "busy" => ManagerErrorCategory::Busy,
            "wrong_password" => ManagerErrorCategory::WrongPassword,
            "unsupported" => ManagerErrorCategory::Unsupported,
            "corrupt" => ManagerErrorCategory::Corrupt,
            "limit" | "resource_exhausted" => ManagerErrorCategory::Limit,
            "path_not_allowed" => ManagerErrorCategory::PathNotAllowed,
            "session_expired" => ManagerErrorCategory::SessionExpired,
            "io_error" => ManagerErrorCategory::Io,
            _ => ManagerErrorCategory::InvalidInput,
        };
        Self {
            category,
            code: error.code(),
            message: "Manager operation failed",
        }
    }
}

pub type ManagerResult<T> = Result<T, ManagerError>;
