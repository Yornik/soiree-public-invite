//! Structured HTTP error type mapped into JSON responses.
//!
//! Internal transport details are logged server-side and never returned to
//! browser clients.

use axum::{
    Json,
    http::{HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
};
use serde::Serialize;

/// Unified error type returned by handlers and backend calls.
#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("{message}")]
    BadRequest { code: &'static str, message: String },

    #[error("{message}")]
    Unauthorized { code: &'static str, message: String },

    #[error("{message}")]
    Forbidden { code: &'static str, message: String },

    #[error("{message}")]
    NotFound { code: &'static str, message: String },

    #[error("{message}")]
    Conflict { code: &'static str, message: String },

    #[error("{message}")]
    TooManyRequests {
        code: &'static str,
        message: String,
        retry_after_secs: Option<u64>,
    },

    #[error("{message}")]
    ServiceUnavailable { code: &'static str, message: String },

    #[error("backend error: {0}")]
    Backend(String),

    #[error("internal error: {0}")]
    Internal(String),
}

impl AppError {
    pub fn bad_request(code: &'static str, message: impl Into<String>) -> Self {
        Self::BadRequest {
            code,
            message: message.into(),
        }
    }

    pub fn unauthorized(code: &'static str, message: impl Into<String>) -> Self {
        Self::Unauthorized {
            code,
            message: message.into(),
        }
    }

    pub fn forbidden(code: &'static str, message: impl Into<String>) -> Self {
        Self::Forbidden {
            code,
            message: message.into(),
        }
    }

    pub fn not_found(code: &'static str, message: impl Into<String>) -> Self {
        Self::NotFound {
            code,
            message: message.into(),
        }
    }

    pub fn conflict(code: &'static str, message: impl Into<String>) -> Self {
        Self::Conflict {
            code,
            message: message.into(),
        }
    }

    pub fn too_many_requests(
        code: &'static str,
        message: impl Into<String>,
        retry_after_secs: Option<u64>,
    ) -> Self {
        Self::TooManyRequests {
            code,
            message: message.into(),
            retry_after_secs,
        }
    }

    pub fn service_unavailable(code: &'static str, message: impl Into<String>) -> Self {
        Self::ServiceUnavailable {
            code,
            message: message.into(),
        }
    }

    /// Maps an error returned by `soiree`'s internal `:8081` API onto a safe
    /// client-facing [`AppError`].
    pub fn from_backend_status(status: StatusCode, code: &str, message: String) -> Self {
        let stable_code = map_known_code(code);
        match status {
            StatusCode::BAD_REQUEST => Self::bad_request(stable_code, message),
            StatusCode::UNAUTHORIZED => Self::unauthorized(stable_code, message),
            StatusCode::FORBIDDEN => Self::forbidden(stable_code, message),
            StatusCode::NOT_FOUND => Self::not_found(stable_code, message),
            StatusCode::CONFLICT => Self::conflict(stable_code, message),
            StatusCode::TOO_MANY_REQUESTS => {
                Self::too_many_requests(stable_code, message, Some(60))
            }
            StatusCode::SERVICE_UNAVAILABLE => Self::service_unavailable(stable_code, message),
            _ => Self::Backend(format!("unexpected status {status}: {code} {message}")),
        }
    }
}

fn map_known_code(raw: &str) -> &'static str {
    match raw {
        "invite_not_found" => "invite_not_found",
        "invite_code_required" => "invite_code_required",
        "already_responded" => "already_responded",
        "rsvp_closed" => "rsvp_closed",
        "guests_required" => "guests_required",
        "too_many_guests" => "too_many_guests",
        "guest_name_required" => "guest_name_required",
        "invalid_email" => "invalid_email",
        "invalid_language" => "invalid_language",
        "invalid_status" => "invalid_status",
        "invalid_dietary_tag" => "invalid_dietary_tag",
        "invalid_otp" => "invalid_otp",
        "otp_expired" => "otp_expired",
        "otp_locked" => "otp_locked",
        "otp_rate_limited" => "otp_rate_limited",
        "session_required" => "session_required",
        _ => "backend_error",
    }
}

#[derive(Serialize)]
struct ErrorBody<'a> {
    code: &'a str,
    error: String,
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let mut retry_after = None;
        let (status, code, message) = match self {
            Self::BadRequest { code, message } => (StatusCode::BAD_REQUEST, code, message),
            Self::Unauthorized { code, message } => (StatusCode::UNAUTHORIZED, code, message),
            Self::Forbidden { code, message } => (StatusCode::FORBIDDEN, code, message),
            Self::NotFound { code, message } => (StatusCode::NOT_FOUND, code, message),
            Self::Conflict { code, message } => (StatusCode::CONFLICT, code, message),
            Self::TooManyRequests {
                code,
                message,
                retry_after_secs,
            } => {
                retry_after = retry_after_secs;
                (StatusCode::TOO_MANY_REQUESTS, code, message)
            }
            Self::ServiceUnavailable { code, message } => {
                (StatusCode::SERVICE_UNAVAILABLE, code, message)
            }
            Self::Backend(detail) => {
                log::error!("soiree backend error: {detail}");
                (
                    StatusCode::BAD_GATEWAY,
                    "backend_unavailable",
                    "The invitation service is temporarily unavailable. Try again in a moment."
                        .to_owned(),
                )
            }
            Self::Internal(detail) => {
                log::error!("internal server error: {detail}");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "internal_error",
                    "An internal error occurred.".to_owned(),
                )
            }
        };

        let mut response = (
            status,
            Json(ErrorBody {
                code,
                error: message,
            }),
        )
            .into_response();
        if let Some(secs) = retry_after
            && let Ok(val) = HeaderValue::from_str(&secs.to_string())
        {
            response.headers_mut().insert(header::RETRY_AFTER, val);
        }
        response
    }
}
