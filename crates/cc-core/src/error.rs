use serde::{Deserialize, Serialize};
use thiserror::Error;

pub type CcResult<T> = Result<T, CcError>;

#[derive(Debug, Clone, Serialize, Deserialize, Error)]
#[error("{message}")]
pub struct CcError {
    pub code: String,
    pub message: String,
    pub recovery: Option<String>,
    pub retryable: bool,
}

impl CcError {
    pub fn new(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
            recovery: None,
            retryable: false,
        }
    }

    pub fn with_recovery(mut self, recovery: impl Into<String>) -> Self {
        self.recovery = Some(recovery.into());
        self
    }

    pub fn retryable(mut self) -> Self {
        self.retryable = true;
        self
    }

    pub fn validation(message: impl Into<String>) -> Self {
        Self::new("VALIDATION_ERROR", message)
    }

    pub fn not_found(message: impl Into<String>) -> Self {
        Self::new("NOT_FOUND", message)
    }

    pub fn io(context: &str, error: impl std::fmt::Display) -> Self {
        Self::new("IO_ERROR", format!("{context}: {error}")).retryable()
    }

    pub fn storage(context: &str, error: impl std::fmt::Display) -> Self {
        Self::new("STORAGE_ERROR", format!("{context}: {error}"))
    }
}

