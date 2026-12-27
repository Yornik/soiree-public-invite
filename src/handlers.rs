//! Public HTTP handlers: invitation pages, embedded static assets, `.ics`
//! download, invite code lookup, initial RSVP submission, and passwordless
//! 6-digit email OTP verification for editing existing RSVPs.

use std::{
    net::{IpAddr, Ipv4Addr, SocketAddr},
    sync::atomic::Ordering,
};

use axum::{
    Json,
    body::Body,
    extract::{ConnectInfo, Path, State},
    http::{Extensions, HeaderMap, HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
};
use jiff::Timestamp;
use rust_embed::RustEmbed;
use serde::{Deserialize, Serialize};

use crate::{
    backend::{
        BackendLookupRequest, BackendOtpCreateRequest, BackendOtpVerifyRequest,
        BackendSubmitRsvpRequest, BackendUpdateRsvpRequest,
    },
    email::MailOutcome,
    error::AppError,
    ics,
    models::{
        EventDocument, Guest, GuestReplyInput, Household, PublicCapabilities, PublicEventResponse,
        clean_text, is_rsvp_open, mask_email, normalize_invite_code, redact_event, validate_email,
        validate_guest_inputs, validate_language,
    },
    state::AppState,
};

/// Cookie carrying the short-lived OTP-verified guest edit session over HTTP.
pub const SESSION_COOKIE_NAME: &str = "spi_guest_session";

/// Host-locked session cookie name used whenever `SPI_BASE_URL` uses HTTPS.
pub const HOST_SESSION_COOKIE_NAME: &str = "__Host-spi_guest_session";

/// Embedded frontend assets compiled straight into the static binary.
#[derive(RustEmbed)]
#[folder = "static/"]
struct Assets;

pub async fn healthz() -> &'static str {
    "ok\n"
}

pub async fn readyz(State(state): State<AppState>) -> Result<&'static str, AppError> {
    state.backend.healthz().await.map_err(|error| {
        log::warn!("readiness check failed: {error}");
        AppError::service_unavailable("not_ready", "Soiree internal API is not reachable.")
    })?;
    Ok("ok\n")
}

pub async fn index_page() -> Response {
    serve_embedded("index.html", Some("text/html; charset=utf-8"), false)
}

pub async fn invite_page(Path(_token): Path<String>) -> Response {
    serve_embedded("index.html", Some("text/html; charset=utf-8"), false)
}

pub async fn asset(Path(path): Path<String>) -> Response {
    let clean = path.trim_start_matches('/');
    if clean.is_empty() || clean.contains("..") {
        return StatusCode::NOT_FOUND.into_response();
    }
    let immutable = clean.starts_with("fonts/");
    serve_embedded(clean, None, immutable)
}

fn serve_embedded(path: &str, explicit_mime: Option<&'static str>, immutable: bool) -> Response {
    let Some(file) = Assets::get(path) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let mime = explicit_mime.map_or_else(
        || {
            mime_guess::from_path(path)
                .first_or_octet_stream()
                .to_string()
        },
        str::to_owned,
    );
    let cache = if immutable {
        "public, max-age=31536000, immutable"
    } else if std::path::Path::new(path)
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("html"))
    {
        "no-store"
    } else {
        "public, max-age=300"
    };
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, mime)
        .header(header::CACHE_CONTROL, cache)
        .body(Body::from(file.data.into_owned()))
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}

pub async fn event_ics(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Response, AppError> {
    let doc = state
        .event_cache
        .get_or_fetch(state.backend.as_ref(), &state.metrics)
        .await?;
    if state.config.hide_public_details && session_household(&state, &headers).await?.is_none() {
        return Err(AppError::forbidden(
            "details_hidden",
            "Unlock your invitation first to download the calendar file.",
        ));
    }
    let Some(ics_body) = ics::build_ics(&doc.settings, &state.config.base_url) else {
        return Err(AppError::not_found(
            "date_not_set",
            "No event date has been announced yet.",
        ));
    };
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "text/calendar; charset=utf-8")
        .header(
            header::CONTENT_DISPOSITION,
            "attachment; filename=\"invitation.ics\"",
        )
        .header(header::CACHE_CONTROL, "no-store")
        .body(Body::from(ics_body))
        .map_err(|e| AppError::Internal(e.to_string()))
}

pub async fn get_public_event(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<PublicEventResponse>, AppError> {
    let now = Timestamp::now();
    let doc = state
        .event_cache
        .get_or_fetch(state.backend.as_ref(), &state.metrics)
        .await?;
    let has_session = session_household(&state, &headers).await?.is_some();
    let redacted = state.config.hide_public_details && !has_session;
    let capabilities = PublicCapabilities {
        require_invite_code: state.config.require_invite_code,
        email_enabled: state.mailer.is_enabled(),
        rsvp_open: is_rsvp_open(&doc.settings.rsvp_deadline, now),
        has_date: !doc.settings.event_date.trim().is_empty(),
        details_redacted: redacted,
    };
    let event = if redacted { redact_event(doc) } else { doc };
    Ok(Json(PublicEventResponse {
        event,
        capabilities,
    }))
}

/// Resolve the venue address string used for geocoding, or `None` when
/// details are redacted or no street address/city is configured.
async fn venue_map_address(
    state: &AppState,
    headers: &HeaderMap,
) -> Result<Option<String>, AppError> {
    let doc = state
        .event_cache
        .get_or_fetch(state.backend.as_ref(), &state.metrics)
        .await?;
    if state.config.hide_public_details && session_household(state, headers).await?.is_none() {
        return Ok(None);
    }
    let parts: Vec<&str> = [
        doc.settings.venue_address.trim(),
        doc.settings.venue_city.trim(),
    ]
    .into_iter()
    .filter(|s| !s.is_empty())
    .collect();
    if parts.is_empty() {
        return Ok(None);
    }
    Ok(Some(parts.join(", ")))
}

pub async fn get_venue_map(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<crate::venue_map::VenueMapMetadata>, AppError> {
    let Some(address) = venue_map_address(&state, &headers).await? else {
        return Err(AppError::not_found(
            "venue_map_unavailable",
            "Venue map is not available.",
        ));
    };
    let Some(meta) = state.venue_map.metadata(&address).await else {
        return Err(AppError::not_found(
            "venue_map_unavailable",
            "Venue map could not be resolved.",
        ));
    };
    Ok(Json(meta))
}

pub async fn get_venue_map_tile(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(idx): Path<usize>,
) -> Result<Response, AppError> {
    if idx >= crate::venue_map::TILE_COUNT {
        return Err(AppError::not_found("tile_not_found", "Tile not found."));
    }
    let Some(address) = venue_map_address(&state, &headers).await? else {
        return Err(AppError::not_found(
            "venue_map_unavailable",
            "Venue map is not available.",
        ));
    };
    let Some(bytes) = state.venue_map.tile(&address, idx).await else {
        return Err(AppError::service_unavailable(
            "tile_unavailable",
            "Map tile could not be loaded.",
        ));
    };
    let cache_control = if state.config.hide_public_details {
        "private, no-store"
    } else {
        "public, max-age=3600"
    };
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "image/png")
        .header(header::CACHE_CONTROL, cache_control)
        .body(Body::from(bytes))
        .map_err(|e| AppError::Internal(e.to_string()))
}

#[derive(Deserialize)]
pub struct LookupRequest {
    #[serde(default)]
    pub code: Option<String>,
    #[serde(default)]
    pub token: Option<String>,
}

/// Guest-safe view of a household before initial reply, or minimal locked view
/// after reply (requiring Email OTP before showing or modifying details).
#[derive(Serialize)]
pub struct LookupResponse {
    pub already_responded: bool,
    pub label: String,
    pub greeting: String,
    pub masked_email: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
    pub language: String,
    pub max_guests: i32,
    pub invited_segments: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub responded_at: Option<Timestamp>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub guests: Option<Vec<Guest>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub invite_code: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub event: Option<EventDocument>,
}

pub async fn lookup_invite(
    State(state): State<AppState>,
    extensions: Extensions,
    headers: HeaderMap,
    Json(req): Json<LookupRequest>,
) -> Result<Json<LookupResponse>, AppError> {
    enforce_rate_limit(&state, "lookup", &headers, &extensions)?;

    let code = req
        .code
        .as_deref()
        .map(normalize_invite_code)
        .filter(|s| !s.is_empty());
    let token = req
        .token
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    if code.is_none() && token.is_none() {
        return Err(AppError::bad_request(
            "invite_code_required",
            "Enter your invite code to open your invitation.",
        ));
    }

    let has_token = token.is_some();
    let household = state
        .backend
        .lookup_invite(&BackendLookupRequest { code, token })
        .await?;
    let event = state
        .event_cache
        .get_or_fetch(state.backend.as_ref(), &state.metrics)
        .await?;
    let masked_email = mask_email(&household.email);

    if household.responded_at.is_some() {
        // Never leak private dietary notes, allergies, or personal messages
        // over an unauthenticated invite link once the household has replied.
        // Also redact venue and schedule details when `SPI_HIDE_PUBLIC_DETAILS`
        // is enabled and the caller does not hold a verified session cookie.
        let event_view = if state.config.hide_public_details
            && session_household(&state, &headers).await?.is_none()
        {
            redact_event(event)
        } else {
            event
        };
        return Ok(Json(LookupResponse {
            already_responded: true,
            label: household.label,
            greeting: household.greeting,
            masked_email,
            email: None,
            language: household.language,
            max_guests: household.max_guests,
            invited_segments: household.invited_segments,
            responded_at: household.responded_at,
            guests: None,
            invite_code: None,
            event: Some(event_view),
        }));
    }

    // Only prefill the unmasked email for a high-entropy `/i/<token>` link
    // before the initial reply, never for short invite codes.
    let email = if has_token && !household.email.trim().is_empty() {
        Some(household.email)
    } else {
        None
    };

    Ok(Json(LookupResponse {
        already_responded: false,
        label: household.label,
        greeting: household.greeting,
        masked_email,
        email,
        language: household.language,
        max_guests: household.max_guests,
        invited_segments: household.invited_segments,
        responded_at: None,
        guests: Some(household.guests),
        invite_code: Some(household.invite_code),
        event: Some(event),
    }))
}

#[derive(Deserialize)]
pub struct SubmitRsvpRequest {
    #[serde(default)]
    pub invite_code: Option<String>,
    #[serde(default)]
    pub invite_token: Option<String>,
    #[serde(default)]
    pub household_label: Option<String>,
    pub email: String,
    #[serde(default = "default_lang")]
    pub language: String,
    pub guests: Vec<GuestReplyInput>,
    #[serde(default)]
    pub song_request: String,
    #[serde(default)]
    pub message: String,
}

fn default_lang() -> String {
    "en".to_owned()
}

#[derive(Serialize)]
pub struct RsvpReceiptResponse {
    pub status: &'static str,
    pub label: String,
    pub masked_email: String,
    pub language: String,
    pub responded_at: Timestamp,
    pub attending_count: usize,
    pub declined_count: usize,
    pub email_sent: bool,
    pub guests: Vec<Guest>,
    pub song_request: String,
    pub message: String,
}

pub async fn submit_initial_rsvp(
    State(state): State<AppState>,
    extensions: Extensions,
    headers: HeaderMap,
    Json(req): Json<SubmitRsvpRequest>,
) -> Result<Json<RsvpReceiptResponse>, AppError> {
    enforce_rate_limit(&state, "rsvp", &headers, &extensions)?;

    let now = Timestamp::now();
    let event = state
        .event_cache
        .get_or_fetch(state.backend.as_ref(), &state.metrics)
        .await?;
    if !is_rsvp_open(&event.settings.rsvp_deadline, now) {
        return Err(AppError::forbidden(
            "rsvp_closed",
            "The RSVP deadline has passed. Contact the organizers directly.",
        ));
    }

    let email = validate_email(&req.email)?;
    let language = validate_language(&req.language)?;
    let song_request = clean_text(&req.song_request, "song_request", 200)?;
    let message = clean_text(&req.message, "message", 1000)?;
    let guests = validate_guest_inputs(&req.guests)?;

    let invite_code = req
        .invite_code
        .as_deref()
        .map(normalize_invite_code)
        .filter(|s| !s.is_empty());
    let invite_token = req
        .invite_token
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);

    let has_code_or_token = invite_code.is_some() || invite_token.is_some();
    if !has_code_or_token && state.config.require_invite_code {
        return Err(AppError::bad_request(
            "invite_code_required",
            "An invite code is required to submit an RSVP.",
        ));
    }

    let household_label = match req
        .household_label
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(raw) => Some(clean_text(raw, "household_label", 120)?),
        None => None,
    };

    let saved = state
        .backend
        .submit_rsvp(&BackendSubmitRsvpRequest {
            invite_code,
            invite_token,
            open_signup: !has_code_or_token && !state.config.require_invite_code,
            household_label,
            email,
            language,
            song_request,
            message,
            guests,
        })
        .await?;

    state.metrics.rsvp_initial.fetch_add(1, Ordering::Relaxed);
    let mail_outcome = state
        .mailer
        .send_rsvp_confirmation(&saved, &event.settings, &state.config.base_url, false)
        .await;
    state.metrics.record_mail("confirm", mail_outcome);

    Ok(Json(receipt_from_household(
        &saved,
        "confirmed",
        mail_outcome == MailOutcome::Sent,
    )))
}

#[derive(Deserialize)]
pub struct RequestOtpInput {
    #[serde(default)]
    pub email: Option<String>,
    #[serde(default)]
    pub invite_token: Option<String>,
    #[serde(default)]
    pub language: Option<String>,
}

#[derive(Serialize)]
pub struct OtpRequestResponse {
    pub accepted: bool,
    pub message: String,
    pub email_enabled: bool,
}

/// Request a 6-digit email OTP to edit an existing RSVP.
///
/// Always returns `202 Accepted` with the same message when an email address
/// does not exist so callers cannot enumerate invited guests.
pub async fn request_otp(
    State(state): State<AppState>,
    extensions: Extensions,
    headers: HeaderMap,
    Json(req): Json<RequestOtpInput>,
) -> Result<(StatusCode, Json<OtpRequestResponse>), AppError> {
    enforce_rate_limit(&state, "otp", &headers, &extensions)?;
    state.metrics.otp_requested.fetch_add(1, Ordering::Relaxed);

    if !state.mailer.is_enabled() {
        return Err(AppError::service_unavailable(
            "email_unavailable",
            "Email verification is not configured on this server. Contact the organizers to edit your RSVP.",
        ));
    }

    let invite_token = req
        .invite_token
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    let email = if invite_token.is_none() {
        match req.email.as_deref() {
            Some(raw) => Some(validate_email(raw)?),
            None => {
                return Err(AppError::bad_request(
                    "email_required",
                    "Enter the email address you used when replying.",
                ));
            }
        }
    } else {
        None
    };

    // Fetch the cached event settings before calling `create_otp` so cache-miss
    // error paths never diverge based on whether an email exists.
    let event = state
        .event_cache
        .get_or_fetch(state.backend.as_ref(), &state.metrics)
        .await?;

    let issued = match state
        .backend
        .create_otp(&BackendOtpCreateRequest {
            email,
            invite_token,
        })
        .await
    {
        Ok(res) => Some(res),
        Err(AppError::TooManyRequests { .. }) => {
            // Do not distinguish an existing rate-limited email from an unknown
            // email; both return the identical 202 Accepted response.
            state.metrics.record_rate_limited("otp");
            log::info!("suppressed backend per-email OTP rate limit to prevent email enumeration");
            None
        }
        Err(err) => return Err(err),
    };

    if let Some(issued) = issued
        && issued.issued
        && !issued.email.is_empty()
        && !issued.code.is_empty()
    {
        let lang = req
            .language
            .as_deref()
            .and_then(|l| validate_language(l).ok())
            .or_else(|| validate_language(&issued.language).ok())
            .unwrap_or_else(|| "en".to_owned());

        // Dispatch OTP delivery asynchronously behind a bounded semaphore so
        // HTTP response latency does not leak whether the address exists.
        if let Some(permit) = state.mailer.try_acquire_otp_permit() {
            let mailer = state.mailer.clone();
            let metrics = state.metrics.clone();
            let settings = event.settings;
            tokio::spawn(async move {
                let _permit = permit;
                let outcome = mailer
                    .send_otp(&issued.email, &issued.code, &lang, &settings)
                    .await;
                metrics.record_mail("otp", outcome);
            });
        } else {
            log::warn!("dropping OTP email dispatch: concurrency semaphore saturated");
            state.metrics.record_mail("otp", MailOutcome::Failed);
        }
    }

    Ok((
        StatusCode::ACCEPTED,
        Json(OtpRequestResponse {
            accepted: true,
            message: "If we have a reply for that email address, a 6-digit code is on its way."
                .to_owned(),
            email_enabled: true,
        }),
    ))
}

#[derive(Deserialize)]
pub struct VerifyOtpInput {
    #[serde(default)]
    pub email: Option<String>,
    #[serde(default)]
    pub invite_token: Option<String>,
    pub code: String,
}

#[derive(Serialize)]
pub struct EditableRsvpResponse {
    pub household: EditableHouseholdView,
    pub event: EventDocument,
    pub rsvp_open: bool,
}

#[derive(Serialize)]
pub struct EditableHouseholdView {
    pub id: String,
    pub label: String,
    pub greeting: String,
    pub email: String,
    pub language: String,
    pub max_guests: i32,
    pub invited_segments: Vec<String>,
    pub song_request: String,
    pub message: String,
    pub responded_at: Option<Timestamp>,
    pub guests: Vec<Guest>,
}

impl From<Household> for EditableHouseholdView {
    fn from(h: Household) -> Self {
        Self {
            id: h.id,
            label: h.label,
            greeting: h.greeting,
            email: h.email,
            language: h.language,
            max_guests: h.max_guests,
            invited_segments: h.invited_segments,
            song_request: h.song_request,
            message: h.message,
            responded_at: h.responded_at,
            guests: h.guests,
        }
    }
}

pub async fn verify_otp(
    State(state): State<AppState>,
    extensions: Extensions,
    headers: HeaderMap,
    Json(req): Json<VerifyOtpInput>,
) -> Result<Response, AppError> {
    enforce_rate_limit(&state, "otp", &headers, &extensions)?;

    let code: String = req.code.chars().filter(char::is_ascii_digit).collect();
    if code.len() != 6 {
        return Err(AppError::bad_request(
            "invalid_otp_format",
            "Enter the 6-digit verification code from your email.",
        ));
    }

    let invite_token = req
        .invite_token
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    let email = if invite_token.is_none() {
        match req.email.as_deref() {
            Some(raw) => Some(validate_email(raw)?),
            None => {
                return Err(AppError::bad_request(
                    "email_required",
                    "Enter the email address you requested the code for.",
                ));
            }
        }
    } else {
        None
    };

    let verified = match state
        .backend
        .verify_otp(&BackendOtpVerifyRequest {
            email,
            invite_token,
            code,
        })
        .await
    {
        Ok(res) => {
            state
                .metrics
                .otp_verified_ok
                .fetch_add(1, Ordering::Relaxed);
            res
        }
        Err(err) => {
            match &err {
                AppError::TooManyRequests { .. }
                | AppError::Unauthorized {
                    code: "otp_locked", ..
                } => {
                    state
                        .metrics
                        .otp_verified_locked
                        .fetch_add(1, Ordering::Relaxed);
                }
                AppError::Unauthorized { .. } => {
                    state
                        .metrics
                        .otp_verified_invalid
                        .fetch_add(1, Ordering::Relaxed);
                }
                _ => {}
            }
            return Err(err);
        }
    };

    let event = state
        .event_cache
        .get_or_fetch(state.backend.as_ref(), &state.metrics)
        .await?;
    let rsvp_open = is_rsvp_open(&event.settings.rsvp_deadline, Timestamp::now());
    let payload = EditableRsvpResponse {
        household: EditableHouseholdView::from(verified.household),
        event,
        rsvp_open,
    };

    let ttl = verified.ttl_seconds.clamp(60, 86_400);
    let cookie = build_session_cookie(&verified.session_token, ttl, state.config.uses_https());
    let mut response = Json(payload).into_response();
    if let Ok(val) = HeaderValue::from_str(&cookie) {
        response.headers_mut().insert(header::SET_COOKIE, val);
    }
    Ok(response)
}

pub async fn get_my_rsvp(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<EditableRsvpResponse>, AppError> {
    let (_, household) = require_session(&state, &headers).await?;
    let event = state
        .event_cache
        .get_or_fetch(state.backend.as_ref(), &state.metrics)
        .await?;
    let rsvp_open = is_rsvp_open(&event.settings.rsvp_deadline, Timestamp::now());
    Ok(Json(EditableRsvpResponse {
        household: EditableHouseholdView::from(household),
        event,
        rsvp_open,
    }))
}

#[derive(Deserialize)]
pub struct UpdateMyRsvpRequest {
    #[serde(default = "default_lang")]
    pub language: String,
    pub guests: Vec<GuestReplyInput>,
    #[serde(default)]
    pub song_request: String,
    #[serde(default)]
    pub message: String,
}

pub async fn update_my_rsvp(
    State(state): State<AppState>,
    extensions: Extensions,
    headers: HeaderMap,
    Json(req): Json<UpdateMyRsvpRequest>,
) -> Result<Json<RsvpReceiptResponse>, AppError> {
    enforce_rate_limit(&state, "rsvp", &headers, &extensions)?;

    let (session_token, _) = require_session(&state, &headers).await?;
    let now = Timestamp::now();
    let event = state
        .event_cache
        .get_or_fetch(state.backend.as_ref(), &state.metrics)
        .await?;
    if !is_rsvp_open(&event.settings.rsvp_deadline, now) {
        return Err(AppError::forbidden(
            "rsvp_closed",
            "The RSVP deadline has passed. Contact the organizers directly.",
        ));
    }

    let language = validate_language(&req.language)?;
    let song_request = clean_text(&req.song_request, "song_request", 200)?;
    let message = clean_text(&req.message, "message", 1000)?;
    let guests = validate_guest_inputs(&req.guests)?;

    let saved = state
        .backend
        .update_session_rsvp(&BackendUpdateRsvpRequest {
            session_token,
            language,
            song_request,
            message,
            guests,
        })
        .await?;

    state.metrics.rsvp_update.fetch_add(1, Ordering::Relaxed);
    let mail_outcome = state
        .mailer
        .send_rsvp_confirmation(&saved, &event.settings, &state.config.base_url, true)
        .await;
    state.metrics.record_mail("confirm", mail_outcome);

    Ok(Json(receipt_from_household(
        &saved,
        "updated",
        mail_outcome == MailOutcome::Sent,
    )))
}

pub async fn logout_rsvp(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Response, AppError> {
    let secure = state.config.uses_https();
    if let Some(raw) = extract_session_cookie(&headers, secure) {
        let _ = state.backend.logout_session(&raw).await;
    }
    let clear = build_session_cookie("", 0, secure);
    let mut response = StatusCode::NO_CONTENT.into_response();
    if let Ok(val) = HeaderValue::from_str(&clear) {
        response.headers_mut().append(header::SET_COOKIE, val);
    }
    if secure && extract_cookie(&headers, SESSION_COOKIE_NAME).is_some() {
        let legacy_clear = build_named_cookie(SESSION_COOKIE_NAME, "", 0, true);
        if let Ok(val) = HeaderValue::from_str(&legacy_clear) {
            response.headers_mut().append(header::SET_COOKIE, val);
        }
    }
    Ok(response)
}

fn enforce_rate_limit(
    state: &AppState,
    scope: &'static str,
    headers: &HeaderMap,
    extensions: &Extensions,
) -> Result<(), AppError> {
    let ip = client_ip(headers, extensions, state.config.trust_proxy_headers);
    let limiter = match scope {
        "lookup" => &state.limiters.lookup,
        "rsvp" => &state.limiters.rsvp,
        _ => &state.limiters.otp,
    };
    if let Err(retry_after) = limiter.check(ip) {
        state.metrics.record_rate_limited(scope);
        return Err(AppError::too_many_requests(
            "rate_limited",
            "Too many requests. Wait a moment and try again.",
            Some(retry_after),
        ));
    }
    Ok(())
}

/// Extract the client IP address for rate limiting.
///
/// When `SPI_TRUST_PROXY_HEADERS` is enabled behind a single trusted reverse
/// proxy (Traefik), prefer `X-Real-IP` (overwritten from the TCP peer by the
/// edge proxy) and otherwise take the rightmost valid [`IpAddr`] across all
/// `X-Forwarded-For` header values so attacker-supplied leftmost tokens cannot
/// spoof a fresh rate-limit key.
fn client_ip(headers: &HeaderMap, extensions: &Extensions, trust_proxy_headers: bool) -> IpAddr {
    if trust_proxy_headers {
        if let Some(ip) = headers
            .get("x-real-ip")
            .and_then(|v| v.to_str().ok())
            .map(str::trim)
            .and_then(|s| s.parse::<IpAddr>().ok())
        {
            return ip;
        }
        let mut rightmost_xff: Option<IpAddr> = None;
        for value in headers.get_all("x-forwarded-for") {
            let Ok(raw) = value.to_str() else {
                continue;
            };
            for token in raw.split(',') {
                if let Ok(ip) = token.trim().parse::<IpAddr>() {
                    rightmost_xff = Some(ip);
                }
            }
        }
        if let Some(ip) = rightmost_xff {
            return ip;
        }
    }
    extensions
        .get::<ConnectInfo<SocketAddr>>()
        .map_or(IpAddr::V4(Ipv4Addr::LOCALHOST), |c| c.0.ip())
}

fn receipt_from_household(
    household: &Household,
    status: &'static str,
    email_sent: bool,
) -> RsvpReceiptResponse {
    let attending_count = household
        .guests
        .iter()
        .filter(|g| g.status == "attending")
        .count();
    let declined_count = household
        .guests
        .iter()
        .filter(|g| g.status == "declined")
        .count();
    RsvpReceiptResponse {
        status,
        label: household.label.clone(),
        masked_email: mask_email(&household.email),
        language: household.language.clone(),
        responded_at: household.responded_at.unwrap_or_else(Timestamp::now),
        attending_count,
        declined_count,
        email_sent,
        guests: household.guests.clone(),
        song_request: household.song_request.clone(),
        message: household.message.clone(),
    }
}

async fn session_household(
    state: &AppState,
    headers: &HeaderMap,
) -> Result<Option<Household>, AppError> {
    let Some(raw) = extract_session_cookie(headers, state.config.uses_https()) else {
        return Ok(None);
    };
    state.backend.get_session_household(&raw).await
}

async fn require_session(
    state: &AppState,
    headers: &HeaderMap,
) -> Result<(String, Household), AppError> {
    let Some(raw) = extract_session_cookie(headers, state.config.uses_https()) else {
        return Err(AppError::unauthorized(
            "session_required",
            "Verify your email with a 6-digit code to edit your RSVP.",
        ));
    };
    let Some(household) = state.backend.get_session_household(&raw).await? else {
        return Err(AppError::unauthorized(
            "session_required",
            "Verify your email with a 6-digit code to edit your RSVP.",
        ));
    };
    Ok((raw, household))
}

fn extract_session_cookie(headers: &HeaderMap, secure: bool) -> Option<String> {
    if secure && let Some(host_val) = extract_cookie(headers, HOST_SESSION_COOKIE_NAME) {
        return Some(host_val);
    }
    extract_cookie(headers, SESSION_COOKIE_NAME)
}

fn extract_cookie(headers: &HeaderMap, name: &str) -> Option<String> {
    for value in headers.get_all(header::COOKIE) {
        let Ok(raw) = value.to_str() else {
            continue;
        };
        for pair in raw.split(';') {
            let trimmed = pair.trim();
            if let Some((k, v)) = trimmed.split_once('=')
                && k.trim() == name
                && !v.trim().is_empty()
            {
                return Some(v.trim().to_owned());
            }
        }
    }
    None
}

fn build_session_cookie(value: &str, max_age_secs: i64, secure: bool) -> String {
    let name = if secure {
        HOST_SESSION_COOKIE_NAME
    } else {
        SESSION_COOKIE_NAME
    };
    build_named_cookie(name, value, max_age_secs, secure)
}

fn build_named_cookie(name: &str, value: &str, max_age_secs: i64, secure: bool) -> String {
    let mut cookie =
        format!("{name}={value}; HttpOnly; SameSite=Strict; Path=/; Max-Age={max_age_secs}");
    if secure {
        cookie.push_str("; Secure");
    }
    cookie
}
