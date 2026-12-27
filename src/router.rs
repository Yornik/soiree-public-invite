//! Public HTTP router assembly, body size limits, CSRF protection, request
//! timeouts, bounded concurrency, and strict security headers.
//!
//! No organizer or administrative endpoints exist on this listener. All
//! organizer management happens in `soiree`.

use std::{sync::Arc, time::Duration};

use axum::{
    Router,
    extract::{Request, State},
    http::{HeaderName, HeaderValue, Method, StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use tokio::sync::Semaphore;
use tower_http::limit::RequestBodyLimitLayer;

use crate::{error::AppError, handlers, state::AppState};

/// 64 KiB JSON request ceiling — ample for a household RSVP while rejecting
/// abusive payload floods on the public internet.
const MAX_BODY_BYTES: usize = 64 * 1024;

/// Maximum concurrent in-flight requests on the public `:8080` listener.
const MAX_CONCURRENT_REQUESTS: usize = 128;

/// End-to-end handler timeout on the public `:8080` listener.
const PUBLIC_REQUEST_TIMEOUT: Duration = Duration::from_secs(15);

pub fn app(state: AppState) -> Router {
    let concurrency = Arc::new(Semaphore::new(MAX_CONCURRENT_REQUESTS));
    Router::new()
        .route("/", get(handlers::index_page))
        .route("/i/{token}", get(handlers::invite_page))
        .route("/assets/{*path}", get(handlers::asset))
        .route("/event.ics", get(handlers::event_ics))
        .route("/healthz", get(handlers::healthz))
        .route("/readyz", get(handlers::readyz))
        // Public guest API
        .route("/api/v1/event", get(handlers::get_public_event))
        .route("/api/v1/venue-map", get(handlers::get_venue_map))
        .route(
            "/api/v1/venue-map/tile/{idx}",
            get(handlers::get_venue_map_tile),
        )
        .route("/api/v1/invite/lookup", post(handlers::lookup_invite))
        .route("/api/v1/rsvp", post(handlers::submit_initial_rsvp))
        .route("/api/v1/otp/request", post(handlers::request_otp))
        .route("/api/v1/otp/verify", post(handlers::verify_otp))
        .route(
            "/api/v1/rsvp/me",
            get(handlers::get_my_rsvp).put(handlers::update_my_rsvp),
        )
        .route("/api/v1/rsvp/logout", post(handlers::logout_rsvp))
        .layer(RequestBodyLimitLayer::new(MAX_BODY_BYTES))
        .layer(middleware::from_fn_with_state(
            state.clone(),
            csrf_origin_guard,
        ))
        .layer(middleware::from_fn(request_timeout))
        .layer(middleware::from_fn_with_state(
            concurrency,
            concurrency_limit,
        ))
        .layer(middleware::from_fn_with_state(
            state.clone(),
            security_headers,
        ))
        .with_state(state)
}

/// Rejects cross-origin and cross-subdomain browser writes using modern Fetch
/// metadata (`Sec-Fetch-Site`) and exact `Origin` matching against
/// `SPI_BASE_URL`.
async fn csrf_origin_guard(
    State(state): State<AppState>,
    request: Request,
    next: Next,
) -> Response {
    let method = request.method();
    if matches!(method, &Method::GET | &Method::HEAD | &Method::OPTIONS) {
        return next.run(request).await;
    }

    let headers = request.headers();
    if let Some(sfs) = headers
        .get("sec-fetch-site")
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        && !sfs.eq_ignore_ascii_case("same-origin")
        && !sfs.eq_ignore_ascii_case("none")
    {
        return AppError::forbidden(
            "cross_origin_forbidden",
            "Cross-origin requests are not allowed.",
        )
        .into_response();
    }

    if let Some(origin) = headers
        .get(header::ORIGIN)
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let expected = state.config.expected_origin();
        if !expected
            .as_deref()
            .is_some_and(|exp| origin.eq_ignore_ascii_case(exp))
        {
            return AppError::forbidden(
                "cross_origin_forbidden",
                "Cross-origin requests are not allowed.",
            )
            .into_response();
        }
    }

    next.run(request).await
}

/// Bounds concurrent in-flight HTTP requests so slowloris or flood bursts
/// fail fast with `503` instead of exhausting the 64 MiB pod memory limit.
async fn concurrency_limit(
    State(semaphore): State<Arc<Semaphore>>,
    request: Request,
    next: Next,
) -> Response {
    let Ok(_permit) = semaphore.try_acquire_owned() else {
        return AppError::service_unavailable(
            "server_busy",
            "The server is busy. Try again in a moment.",
        )
        .into_response();
    };
    next.run(request).await
}

/// Enforces an end-to-end deadline on every public HTTP request.
async fn request_timeout(request: Request, next: Next) -> Response {
    match tokio::time::timeout(PUBLIC_REQUEST_TIMEOUT, next.run(request)).await {
        Ok(resp) => resp,
        Err(_) => (
            StatusCode::REQUEST_TIMEOUT,
            "Request timed out. Try again in a moment.",
        )
            .into_response(),
    }
}

/// Strict security headers on every response.
///
/// The CSP forbids `'unsafe-inline'` scripts and styles, plugins, and all
/// third-party origins: fonts, stylesheets, scripts, and graphics are embedded
/// and served from `'self'`.
async fn security_headers(State(state): State<AppState>, request: Request, next: Next) -> Response {
    let path = request.uri().path().to_owned();
    let mut response = next.run(request).await;
    let headers = response.headers_mut();
    headers.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(
            "default-src 'none'; script-src 'self'; style-src 'self'; font-src 'self'; \
             connect-src 'self'; img-src 'self'; object-src 'none'; base-uri 'none'; \
             form-action 'self'; frame-ancestors 'none'",
        ),
    );
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    headers.insert(
        HeaderName::from_static("cross-origin-opener-policy"),
        HeaderValue::from_static("same-origin"),
    );
    headers.insert(
        HeaderName::from_static("cross-origin-resource-policy"),
        HeaderValue::from_static("same-origin"),
    );
    headers.insert(
        HeaderName::from_static("permissions-policy"),
        HeaderValue::from_static("camera=(), microphone=(), geolocation=()"),
    );
    if state.config.uses_https() {
        headers.insert(
            header::STRICT_TRANSPORT_SECURITY,
            HeaderValue::from_static("max-age=31536000; includeSubDomains"),
        );
    }
    if path.starts_with("/api/") || path.starts_with("/i/") || path == "/event.ics" {
        headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    }
    response
}
