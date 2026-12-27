//! Public HTTP router assembly, body size limits, and strict security headers.
//!
//! No organizer or administrative endpoints exist on this listener. All
//! organizer management happens in `soiree`.

use axum::{
    Router,
    extract::Request,
    http::{HeaderName, HeaderValue, header},
    middleware::{self, Next},
    response::Response,
    routing::{get, post},
};
use tower_http::limit::RequestBodyLimitLayer;

use crate::{handlers, state::AppState};

/// 64 KiB JSON request ceiling — ample for a household RSVP while rejecting
/// abusive payload floods on the public internet.
const MAX_BODY_BYTES: usize = 64 * 1024;

pub fn app(state: AppState) -> Router {
    Router::new()
        .route("/", get(handlers::index_page))
        .route("/i/{token}", get(handlers::invite_page))
        .route("/assets/{*path}", get(handlers::asset))
        .route("/event.ics", get(handlers::event_ics))
        .route("/healthz", get(handlers::healthz))
        .route("/readyz", get(handlers::readyz))
        // Public guest API
        .route("/api/v1/event", get(handlers::get_public_event))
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
        .layer(middleware::from_fn(security_headers))
        .with_state(state)
}

/// Strict security headers on every response.
///
/// The CSP forbids `'unsafe-inline'` scripts and styles and all third-party
/// origins: fonts, stylesheets, scripts, and graphics are embedded and served
/// from `'self'`.
async fn security_headers(request: Request, next: Next) -> Response {
    let path = request.uri().path().to_owned();
    let mut response = next.run(request).await;
    let headers = response.headers_mut();
    headers.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(
            "default-src 'none'; script-src 'self'; style-src 'self'; font-src 'self'; \
             connect-src 'self'; img-src 'self'; base-uri 'none'; form-action 'self'; \
             frame-ancestors 'none'",
        ),
    );
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    headers.insert(
        HeaderName::from_static("cross-origin-opener-policy"),
        HeaderValue::from_static("same-origin"),
    );
    headers.insert(
        HeaderName::from_static("permissions-policy"),
        HeaderValue::from_static("camera=(), microphone=(), geolocation=()"),
    );
    if path.starts_with("/api/") || path.starts_with("/i/") || path == "/event.ics" {
        headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    }
    response
}
