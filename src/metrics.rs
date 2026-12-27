//! Prometheus metrics exposition on a dedicated internal listener (`:9090`).

use std::{
    sync::{Arc, atomic::Ordering},
    time::Duration,
};

use axum::{
    Router,
    extract::{Request, State},
    http::{StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::get,
};
use tokio::sync::Semaphore;
use tower_http::limit::RequestBodyLimitLayer;

use crate::{
    models::SummaryCounts,
    state::{AppState, Metrics},
};

const MAX_METRICS_BODY_BYTES: usize = 4 * 1024;
const MAX_CONCURRENT_SCRAPES: usize = 16;
const METRICS_TIMEOUT: Duration = Duration::from_secs(5);

pub fn metrics_router(state: AppState) -> Router {
    let concurrency = Arc::new(Semaphore::new(MAX_CONCURRENT_SCRAPES));
    Router::new()
        .route("/metrics", get(serve_metrics))
        .layer(RequestBodyLimitLayer::new(MAX_METRICS_BODY_BYTES))
        .layer(middleware::from_fn(metrics_timeout))
        .layer(middleware::from_fn_with_state(
            concurrency,
            metrics_concurrency,
        ))
        .with_state(state)
}

async fn metrics_concurrency(
    State(semaphore): State<Arc<Semaphore>>,
    request: Request,
    next: Next,
) -> Response {
    let Ok(_permit) = semaphore.try_acquire_owned() else {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    };
    next.run(request).await
}

async fn metrics_timeout(request: Request, next: Next) -> Response {
    match tokio::time::timeout(METRICS_TIMEOUT, next.run(request)).await {
        Ok(resp) => resp,
        Err(_) => StatusCode::GATEWAY_TIMEOUT.into_response(),
    }
}

async fn serve_metrics(State(state): State<AppState>) -> Response {
    let summary = match state.backend.get_summary().await {
        Ok(s) => s,
        Err(error) => {
            log::warn!("metrics summary fetch failed: {error}");
            SummaryCounts {
                households_total: -1,
                households_responded: -1,
                guests_attending: -1,
                guests_declined: -1,
                guests_pending: -1,
            }
        }
    };

    let body = render_prometheus(&summary, &state.metrics);
    Response::builder()
        .status(StatusCode::OK)
        .header(
            header::CONTENT_TYPE,
            "text/plain; version=0.0.4; charset=utf-8",
        )
        .body(axum::body::Body::from(body))
        .unwrap_or_else(|error| {
            log::error!("metrics response build failed: {error}");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        })
}

fn render_prometheus(summary: &SummaryCounts, m: &Metrics) -> String {
    format!(
        concat!(
            "# HELP spi_build_info Build information for soiree-public-invite.\n",
            "# TYPE spi_build_info gauge\n",
            "spi_build_info{{version=\"{version}\",commit=\"{commit}\"}} 1\n",
            "# HELP spi_households_total Invited households stored in Soiree.\n",
            "# TYPE spi_households_total gauge\n",
            "spi_households_total {hh_total}\n",
            "# HELP spi_households_responded Households that have submitted an RSVP.\n",
            "# TYPE spi_households_responded gauge\n",
            "spi_households_responded {hh_resp}\n",
            "# HELP spi_guests Guests by attendance status.\n",
            "# TYPE spi_guests gauge\n",
            "spi_guests{{status=\"attending\"}} {g_att}\n",
            "spi_guests{{status=\"declined\"}} {g_dec}\n",
            "spi_guests{{status=\"pending\"}} {g_pend}\n",
            "# HELP spi_rsvp_submissions_total RSVP replies processed by kind.\n",
            "# TYPE spi_rsvp_submissions_total counter\n",
            "spi_rsvp_submissions_total{{kind=\"initial\"}} {rsvp_initial}\n",
            "spi_rsvp_submissions_total{{kind=\"update\"}} {rsvp_update}\n",
            "# HELP spi_otp_requests_total Email OTP codes requested.\n",
            "# TYPE spi_otp_requests_total counter\n",
            "spi_otp_requests_total {otp_req}\n",
            "# HELP spi_otp_verifications_total Email OTP verification outcomes.\n",
            "# TYPE spi_otp_verifications_total counter\n",
            "spi_otp_verifications_total{{result=\"ok\"}} {otp_ok}\n",
            "spi_otp_verifications_total{{result=\"invalid\"}} {otp_inv}\n",
            "spi_otp_verifications_total{{result=\"locked\"}} {otp_lock}\n",
            "# HELP spi_emails_sent_total Outbound Resend email attempts by kind and outcome.\n",
            "# TYPE spi_emails_sent_total counter\n",
            "spi_emails_sent_total{{kind=\"otp\",result=\"ok\"}} {e_otp_ok}\n",
            "spi_emails_sent_total{{kind=\"otp\",result=\"error\"}} {e_otp_err}\n",
            "spi_emails_sent_total{{kind=\"otp\",result=\"skipped\"}} {e_otp_skip}\n",
            "spi_emails_sent_total{{kind=\"confirm\",result=\"ok\"}} {e_conf_ok}\n",
            "spi_emails_sent_total{{kind=\"confirm\",result=\"error\"}} {e_conf_err}\n",
            "spi_emails_sent_total{{kind=\"confirm\",result=\"skipped\"}} {e_conf_skip}\n",
            "# HELP spi_backend_requests_total Calls to the private Soiree internal API by outcome.\n",
            "# TYPE spi_backend_requests_total counter\n",
            "spi_backend_requests_total{{result=\"ok\"}} {be_ok}\n",
            "spi_backend_requests_total{{result=\"error\"}} {be_err}\n",
            "# HELP spi_event_cache_total Public event document cache lookups.\n",
            "# TYPE spi_event_cache_total counter\n",
            "spi_event_cache_total{{result=\"hit\"}} {c_hit}\n",
            "spi_event_cache_total{{result=\"miss\"}} {c_miss}\n",
            "spi_event_cache_total{{result=\"stale\"}} {c_stale}\n",
            "# HELP spi_rate_limited_total Requests blocked by the edge IP rate limiter.\n",
            "# TYPE spi_rate_limited_total counter\n",
            "spi_rate_limited_total{{scope=\"lookup\"}} {rl_lookup}\n",
            "spi_rate_limited_total{{scope=\"rsvp\"}} {rl_rsvp}\n",
            "spi_rate_limited_total{{scope=\"otp\"}} {rl_otp}\n"
        ),
        version = env!("CARGO_PKG_VERSION"),
        commit = option_env!("SPI_BUILD_COMMIT").unwrap_or("none"),
        hh_total = summary.households_total,
        hh_resp = summary.households_responded,
        g_att = summary.guests_attending,
        g_dec = summary.guests_declined,
        g_pend = summary.guests_pending,
        rsvp_initial = m.rsvp_initial.load(Ordering::Relaxed),
        rsvp_update = m.rsvp_update.load(Ordering::Relaxed),
        otp_req = m.otp_requested.load(Ordering::Relaxed),
        otp_ok = m.otp_verified_ok.load(Ordering::Relaxed),
        otp_inv = m.otp_verified_invalid.load(Ordering::Relaxed),
        otp_lock = m.otp_verified_locked.load(Ordering::Relaxed),
        e_otp_ok = m.email_otp_ok.load(Ordering::Relaxed),
        e_otp_err = m.email_otp_err.load(Ordering::Relaxed),
        e_otp_skip = m.email_otp_skipped.load(Ordering::Relaxed),
        e_conf_ok = m.email_confirm_ok.load(Ordering::Relaxed),
        e_conf_err = m.email_confirm_err.load(Ordering::Relaxed),
        e_conf_skip = m.email_confirm_skipped.load(Ordering::Relaxed),
        be_ok = m.backend_ok.load(Ordering::Relaxed),
        be_err = m.backend_err.load(Ordering::Relaxed),
        c_hit = m.cache_hit.load(Ordering::Relaxed),
        c_miss = m.cache_miss.load(Ordering::Relaxed),
        c_stale = m.cache_stale.load(Ordering::Relaxed),
        rl_lookup = m.rate_limited_lookup.load(Ordering::Relaxed),
        rl_rsvp = m.rate_limited_rsvp.load(Ordering::Relaxed),
        rl_otp = m.rate_limited_otp.load(Ordering::Relaxed),
    )
}
