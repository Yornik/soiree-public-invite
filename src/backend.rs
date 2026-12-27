//! Typed HTTP client for `soiree`'s private `:8081` internal invite API, plus
//! a short-TTL in-memory event cache (with stale-on-error fallback) and an
//! in-memory test double for integration tests.

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use async_trait::async_trait;
use reqwest::{Client, StatusCode};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use tokio::sync::RwLock;

use crate::{
    config::Config,
    error::AppError,
    models::{
        EventDocument, GuestReplyInput, Household, OtpIssueResult, OtpVerifyResult, SummaryCounts,
    },
    state::Metrics,
};

/// Request forwarded to `POST /internal/v1/invite/lookup`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackendLookupRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token: Option<String>,
}

/// Request forwarded to `POST /internal/v1/rsvp`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackendSubmitRsvpRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub invite_code: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub invite_token: Option<String>,
    pub open_signup: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub household_label: Option<String>,
    pub email: String,
    pub language: String,
    pub song_request: String,
    pub message: String,
    pub guests: Vec<GuestReplyInput>,
}

/// Request forwarded to `POST /internal/v1/otp/create`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackendOtpCreateRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub invite_token: Option<String>,
}

/// Request forwarded to `POST /internal/v1/otp/verify`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackendOtpVerifyRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub invite_token: Option<String>,
    pub code: String,
}

/// Request forwarded to `PUT /internal/v1/session/rsvp`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackendUpdateRsvpRequest {
    pub session_token: String,
    pub language: String,
    pub song_request: String,
    pub message: String,
    pub guests: Vec<GuestReplyInput>,
}

/// Backend contract implemented by [`HttpSoireeBackend`] and in-memory test
/// doubles.
#[async_trait]
pub trait SoireeBackend: Send + Sync {
    async fn healthz(&self) -> Result<(), AppError>;
    async fn get_event(&self) -> Result<EventDocument, AppError>;
    async fn lookup_invite(&self, req: &BackendLookupRequest) -> Result<Household, AppError>;
    async fn submit_rsvp(&self, req: &BackendSubmitRsvpRequest) -> Result<Household, AppError>;
    async fn create_otp(&self, req: &BackendOtpCreateRequest) -> Result<OtpIssueResult, AppError>;
    async fn verify_otp(&self, req: &BackendOtpVerifyRequest) -> Result<OtpVerifyResult, AppError>;
    async fn get_session_household(
        &self,
        session_token: &str,
    ) -> Result<Option<Household>, AppError>;
    async fn update_session_rsvp(
        &self,
        req: &BackendUpdateRsvpRequest,
    ) -> Result<Household, AppError>;
    async fn logout_session(&self, session_token: &str) -> Result<(), AppError>;
    async fn get_summary(&self) -> Result<SummaryCounts, AppError>;
}

/// Cached copy of the public [`EventDocument`] so the invitation page stays
/// readable during brief `soiree` restarts.
#[derive(Clone)]
pub struct CachedEvent {
    ttl: Duration,
    inner: Arc<RwLock<Option<(EventDocument, Instant)>>>,
}

impl CachedEvent {
    pub fn new(ttl: Duration) -> Self {
        Self {
            ttl,
            inner: Arc::new(RwLock::new(None)),
        }
    }

    /// Returns a fresh cached copy when within TTL; otherwise refreshes from
    /// `backend` and falls back to stale cache if the backend is temporarily
    /// unreachable.
    pub async fn get_or_fetch(
        &self,
        backend: &dyn SoireeBackend,
        metrics: &Metrics,
    ) -> Result<EventDocument, AppError> {
        let now = Instant::now();
        {
            let guard = self.inner.read().await;
            if let Some((doc, fetched_at)) = guard.as_ref()
                && now.saturating_duration_since(*fetched_at) < self.ttl
            {
                metrics.record_cache("hit");
                return Ok(doc.clone());
            }
        }

        match backend.get_event().await {
            Ok(doc) => {
                metrics.record_cache("miss");
                let mut guard = self.inner.write().await;
                *guard = Some((doc.clone(), Instant::now()));
                Ok(doc)
            }
            Err(err) => {
                let guard = self.inner.read().await;
                if let Some((stale, _)) = guard.as_ref() {
                    log::warn!(
                        "serving stale cached event document while soiree is unavailable: {err}"
                    );
                    metrics.record_cache("stale");
                    return Ok(stale.clone());
                }
                Err(err)
            }
        }
    }
}

/// Production HTTP client targeting `soiree`'s internal `:8081` `ClusterIP` API.
#[derive(Clone)]
pub struct HttpSoireeBackend {
    client: Client,
    base_url: String,
    token: String,
    metrics: Arc<Metrics>,
}

#[derive(Deserialize)]
struct BackendErrorBody {
    #[serde(default)]
    error: String,
    #[serde(default)]
    message: String,
}

#[derive(Serialize)]
struct SessionTokenBody<'a> {
    session_token: &'a str,
}

#[derive(Deserialize)]
struct SessionHouseholdBody {
    household: Household,
}

/// Hard upper bound on any HTTP response body read from `soiree` `:8081` so an
/// unexpected payload cannot OOM the 64 MiB public pod.
const MAX_BACKEND_RESPONSE_BYTES: usize = 1024 * 1024;

async fn read_capped_bytes(
    mut resp: reqwest::Response,
    max_bytes: usize,
) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    while let Some(chunk) = resp.chunk().await.map_err(|e| e.to_string())? {
        if out.len().saturating_add(chunk.len()) > max_bytes {
            return Err(format!("response exceeded {max_bytes} byte limit"));
        }
        out.extend_from_slice(&chunk);
    }
    Ok(out)
}

impl HttpSoireeBackend {
    pub fn from_config(config: &Config, metrics: Arc<Metrics>) -> Result<Self, reqwest::Error> {
        let client = Client::builder()
            .connect_timeout(Duration::from_secs(2))
            .timeout(Duration::from_secs(8))
            .redirect(reqwest::redirect::Policy::none())
            .user_agent(concat!("soiree-public-invite/", env!("CARGO_PKG_VERSION")))
            .build()?;
        Ok(Self {
            client,
            base_url: config.soiree_internal_url.clone(),
            token: config.soiree_api_token.clone(),
            metrics,
        })
    }

    async fn decode_json<T: DeserializeOwned>(
        &self,
        op: &'static str,
        resp: reqwest::Response,
    ) -> Result<T, AppError> {
        let status = resp.status();
        if status.is_success() {
            let bytes = read_capped_bytes(resp, MAX_BACKEND_RESPONSE_BYTES)
                .await
                .map_err(|e| {
                    self.metrics.record_backend(op, false);
                    AppError::Backend(format!("{op} body read: {e}"))
                })?;
            let parsed = serde_json::from_slice::<T>(&bytes).map_err(|e| {
                self.metrics.record_backend(op, false);
                AppError::Backend(format!("{op} invalid json: {e}"))
            })?;
            self.metrics.record_backend(op, true);
            return Ok(parsed);
        }

        let body_bytes = read_capped_bytes(resp, MAX_BACKEND_RESPONSE_BYTES)
            .await
            .unwrap_or_default();
        let body_text = String::from_utf8_lossy(&body_bytes);
        if status.is_server_error() {
            self.metrics.record_backend(op, false);
        } else {
            // 4xx outcomes (not found, invalid OTP, conflict) are expected domain
            // responses rather than backend availability failures.
            self.metrics.record_backend(op, true);
        }

        if let Ok(parsed) = serde_json::from_str::<BackendErrorBody>(&body_text) {
            return Err(AppError::from_backend_status(
                status,
                &parsed.error,
                &parsed.message,
            ));
        }
        Err(AppError::from_backend_status(
            status,
            "backend_error",
            &format!("Backend rejected request with status {status}."),
        ))
    }

    fn url(&self, path: &str) -> String {
        format!("{}{path}", self.base_url)
    }
}

#[async_trait]
impl SoireeBackend for HttpSoireeBackend {
    async fn healthz(&self) -> Result<(), AppError> {
        let resp = self
            .client
            .get(self.url("/internal/v1/healthz"))
            .bearer_auth(&self.token)
            .send()
            .await
            .map_err(|e| {
                self.metrics.record_backend("healthz", false);
                AppError::Backend(format!("healthz transport: {e}"))
            })?;
        if resp.status().is_success() {
            self.metrics.record_backend("healthz", true);
            Ok(())
        } else {
            self.metrics.record_backend("healthz", false);
            Err(AppError::Backend(format!(
                "healthz returned {}",
                resp.status()
            )))
        }
    }

    async fn get_event(&self) -> Result<EventDocument, AppError> {
        let resp = self
            .client
            .get(self.url("/internal/v1/event"))
            .bearer_auth(&self.token)
            .send()
            .await
            .map_err(|e| {
                self.metrics.record_backend("event", false);
                AppError::Backend(format!("event transport: {e}"))
            })?;
        self.decode_json("event", resp).await
    }

    async fn lookup_invite(&self, req: &BackendLookupRequest) -> Result<Household, AppError> {
        let resp = self
            .client
            .post(self.url("/internal/v1/invite/lookup"))
            .bearer_auth(&self.token)
            .json(req)
            .send()
            .await
            .map_err(|e| {
                self.metrics.record_backend("lookup", false);
                AppError::Backend(format!("lookup transport: {e}"))
            })?;
        self.decode_json("lookup", resp).await
    }

    async fn submit_rsvp(&self, req: &BackendSubmitRsvpRequest) -> Result<Household, AppError> {
        let resp = self
            .client
            .post(self.url("/internal/v1/rsvp"))
            .bearer_auth(&self.token)
            .json(req)
            .send()
            .await
            .map_err(|e| {
                self.metrics.record_backend("rsvp", false);
                AppError::Backend(format!("rsvp transport: {e}"))
            })?;
        self.decode_json("rsvp", resp).await
    }

    async fn create_otp(&self, req: &BackendOtpCreateRequest) -> Result<OtpIssueResult, AppError> {
        let resp = self
            .client
            .post(self.url("/internal/v1/otp/create"))
            .bearer_auth(&self.token)
            .json(req)
            .send()
            .await
            .map_err(|e| {
                self.metrics.record_backend("otp_create", false);
                AppError::Backend(format!("otp_create transport: {e}"))
            })?;
        self.decode_json("otp_create", resp).await
    }

    async fn verify_otp(&self, req: &BackendOtpVerifyRequest) -> Result<OtpVerifyResult, AppError> {
        let resp = self
            .client
            .post(self.url("/internal/v1/otp/verify"))
            .bearer_auth(&self.token)
            .json(req)
            .send()
            .await
            .map_err(|e| {
                self.metrics.record_backend("otp_verify", false);
                AppError::Backend(format!("otp_verify transport: {e}"))
            })?;
        self.decode_json("otp_verify", resp).await
    }

    async fn get_session_household(
        &self,
        session_token: &str,
    ) -> Result<Option<Household>, AppError> {
        let resp = self
            .client
            .post(self.url("/internal/v1/session/me"))
            .bearer_auth(&self.token)
            .json(&SessionTokenBody { session_token })
            .send()
            .await
            .map_err(|e| {
                self.metrics.record_backend("session_me", false);
                AppError::Backend(format!("session_me transport: {e}"))
            })?;
        if resp.status() == StatusCode::UNAUTHORIZED {
            self.metrics.record_backend("session_me", true);
            return Ok(None);
        }
        let body: SessionHouseholdBody = self.decode_json("session_me", resp).await?;
        Ok(Some(body.household))
    }

    async fn update_session_rsvp(
        &self,
        req: &BackendUpdateRsvpRequest,
    ) -> Result<Household, AppError> {
        let resp = self
            .client
            .put(self.url("/internal/v1/session/rsvp"))
            .bearer_auth(&self.token)
            .json(req)
            .send()
            .await
            .map_err(|e| {
                self.metrics.record_backend("session_rsvp", false);
                AppError::Backend(format!("session_rsvp transport: {e}"))
            })?;
        self.decode_json("session_rsvp", resp).await
    }

    async fn logout_session(&self, session_token: &str) -> Result<(), AppError> {
        let resp = self
            .client
            .post(self.url("/internal/v1/session/logout"))
            .bearer_auth(&self.token)
            .json(&SessionTokenBody { session_token })
            .send()
            .await
            .map_err(|e| {
                self.metrics.record_backend("session_logout", false);
                AppError::Backend(format!("session_logout transport: {e}"))
            })?;
        if resp.status().is_success() || resp.status() == StatusCode::UNAUTHORIZED {
            self.metrics.record_backend("session_logout", true);
            Ok(())
        } else {
            self.metrics.record_backend("session_logout", false);
            Err(AppError::Backend(format!(
                "session_logout returned {}",
                resp.status()
            )))
        }
    }

    async fn get_summary(&self) -> Result<SummaryCounts, AppError> {
        let resp = self
            .client
            .get(self.url("/internal/v1/summary"))
            .bearer_auth(&self.token)
            .send()
            .await
            .map_err(|e| {
                self.metrics.record_backend("summary", false);
                AppError::Backend(format!("summary transport: {e}"))
            })?;
        self.decode_json("summary", resp).await
    }
}
