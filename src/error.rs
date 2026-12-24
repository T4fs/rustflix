//! One error type for the whole server, rendered as `{ "error": code, "message": text }`.

use axum::{
    Json,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde_json::json;

#[derive(Debug, Clone)]
pub enum AppError {
    NotFound(String),
    BadRequest(String),
    Forbidden(String),
    /// The user has not accepted the "add at your own risk" notice yet.
    RiskNotAccepted,
    /// The remote site failed, timed out, or answered with something unusable.
    Upstream(String),
    /// Understood, but not something Rustflix can play (for example DRM-protected streams).
    Unsupported(String),
    /// All transcode slots are taken.
    Busy(String),
    Internal(String),
}

pub type Result<T> = std::result::Result<T, AppError>;

impl AppError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::NotFound(_) => "not_found",
            Self::BadRequest(_) => "bad_request",
            Self::Forbidden(_) => "forbidden",
            Self::RiskNotAccepted => "risk_not_accepted",
            Self::Upstream(_) => "upstream",
            Self::Unsupported(_) => "unsupported",
            Self::Busy(_) => "busy",
            Self::Internal(_) => "internal",
        }
    }

    pub fn status(&self) -> StatusCode {
        match self {
            Self::NotFound(_) => StatusCode::NOT_FOUND,
            Self::BadRequest(_) => StatusCode::BAD_REQUEST,
            Self::Forbidden(_) | Self::RiskNotAccepted => StatusCode::FORBIDDEN,
            Self::Upstream(_) => StatusCode::BAD_GATEWAY,
            Self::Unsupported(_) => StatusCode::UNPROCESSABLE_ENTITY,
            Self::Busy(_) => StatusCode::SERVICE_UNAVAILABLE,
            Self::Internal(_) => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }
}

impl std::fmt::Display for AppError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::RiskNotAccepted => {
                f.write_str("Accept the notice in Settings → Connections before adding an external connection.")
            }
            Self::NotFound(m)
            | Self::BadRequest(m)
            | Self::Forbidden(m)
            | Self::Upstream(m)
            | Self::Unsupported(m)
            | Self::Busy(m)
            | Self::Internal(m) => f.write_str(m),
        }
    }
}

impl std::error::Error for AppError {}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        if matches!(self, Self::Internal(_)) {
            tracing::error!("{self}");
        }
        (self.status(), Json(json!({ "error": self.code(), "message": self.to_string() }))).into_response()
    }
}

impl From<rusqlite::Error> for AppError {
    fn from(e: rusqlite::Error) -> Self {
        match e {
            rusqlite::Error::QueryReturnedNoRows => Self::NotFound("Not found".into()),
            other => Self::Internal(format!("Database error: {other}")),
        }
    }
}

impl From<reqwest::Error> for AppError {
    fn from(e: reqwest::Error) -> Self {
        // `without_url` keeps signed URLs and cookies-in-query out of messages shown on screen.
        let timeout = e.is_timeout();
        let mut msg = e.without_url().to_string();
        if timeout {
            msg = "The site took too long to answer".into();
        }
        Self::Upstream(msg)
    }
}

impl From<serde_json::Error> for AppError {
    fn from(e: serde_json::Error) -> Self {
        Self::BadRequest(format!("Invalid JSON: {e}"))
    }
}

impl From<std::io::Error> for AppError {
    fn from(e: std::io::Error) -> Self {
        if e.kind() == std::io::ErrorKind::NotFound {
            Self::NotFound("File not found".into())
        } else {
            Self::Internal(e.to_string())
        }
    }
}
