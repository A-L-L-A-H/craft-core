//! Error types for the domain core.

use thiserror::Error;

/// Result alias used throughout the core.
pub type CoreResult<T> = Result<T, CoreError>;

#[derive(Debug, Error)]
pub enum CoreError {
    #[error("unknown collection: {0}")]
    UnknownCollection(String),

    #[error("unknown field `{field}` on collection `{collection}`")]
    UnknownField { collection: String, field: String },

    #[error("field `{0}` is required")]
    MissingField(String),

    #[error("field `{0}` has an invalid value")]
    InvalidField(String),

    #[error("record not found")]
    NotFound,

    #[error("the request is not scoped to a tenant")]
    Unscoped,

    #[error("database error: {0}")]
    Database(String),

    #[error("serialization error: {0}")]
    Serialization(String),
}

impl From<sea_orm::DbErr> for CoreError {
    fn from(value: sea_orm::DbErr) -> Self {
        Self::Database(value.to_string())
    }
}

impl From<serde_json::Error> for CoreError {
    fn from(value: serde_json::Error) -> Self {
        Self::Serialization(value.to_string())
    }
}
