//! Shared application state, atomic Prometheus counters, and per-IP rate
//! limiters.

use std::{
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};

use crate::{
    backend::{CachedEvent, SoireeBackend},
    config::Config,
    email::{MailOutcome, Mailer},
    rate_limit::RateLimiter,
    venue_map::VenueMapService,
};

/// Monotonic counters exposed on the internal `/metrics` listener.
#[derive(Default)]
pub struct Metrics {
    pub rsvp_initial: AtomicU64,
    pub rsvp_update: AtomicU64,
    pub otp_requested: AtomicU64,
    pub otp_verified_ok: AtomicU64,
    pub otp_verified_invalid: AtomicU64,
    pub otp_verified_locked: AtomicU64,
    pub email_otp_ok: AtomicU64,
    pub email_otp_err: AtomicU64,
    pub email_otp_skipped: AtomicU64,
    pub email_confirm_ok: AtomicU64,
    pub email_confirm_err: AtomicU64,
    pub email_confirm_skipped: AtomicU64,
    pub backend_ok: AtomicU64,
    pub backend_err: AtomicU64,
    pub cache_hit: AtomicU64,
    pub cache_miss: AtomicU64,
    pub cache_stale: AtomicU64,
    pub rate_limited_lookup: AtomicU64,
    pub rate_limited_rsvp: AtomicU64,
    pub rate_limited_otp: AtomicU64,
}

impl Metrics {
    pub fn record_mail(&self, kind: &str, outcome: MailOutcome) {
        let counter = match (kind, outcome) {
            ("otp", MailOutcome::Sent) => &self.email_otp_ok,
            ("otp", MailOutcome::Failed) => &self.email_otp_err,
            ("otp", MailOutcome::Skipped) => &self.email_otp_skipped,
            (_, MailOutcome::Sent) => &self.email_confirm_ok,
            (_, MailOutcome::Failed) => &self.email_confirm_err,
            (_, MailOutcome::Skipped) => &self.email_confirm_skipped,
        };
        counter.fetch_add(1, Ordering::Relaxed);
    }

    pub fn record_backend(&self, _op: &str, ok: bool) {
        if ok {
            self.backend_ok.fetch_add(1, Ordering::Relaxed);
        } else {
            self.backend_err.fetch_add(1, Ordering::Relaxed);
        }
    }

    pub fn record_cache(&self, result: &str) {
        let counter = match result {
            "hit" => &self.cache_hit,
            "stale" => &self.cache_stale,
            _ => &self.cache_miss,
        };
        counter.fetch_add(1, Ordering::Relaxed);
    }

    pub fn record_rate_limited(&self, scope: &str) {
        let counter = match scope {
            "lookup" => &self.rate_limited_lookup,
            "rsvp" => &self.rate_limited_rsvp,
            _ => &self.rate_limited_otp,
        };
        counter.fetch_add(1, Ordering::Relaxed);
    }
}

/// Edge per-IP rate limiters protecting `soiree`'s internal `:8081` API.
pub struct EdgeRateLimiters {
    pub lookup: RateLimiter,
    pub rsvp: RateLimiter,
    pub otp: RateLimiter,
}

impl Default for EdgeRateLimiters {
    fn default() -> Self {
        Self {
            // 30 invite code lookups per 5 minutes per IP.
            lookup: RateLimiter::new(Duration::from_mins(5), 30),
            // 15 RSVP submissions or edits per 15 minutes per IP.
            rsvp: RateLimiter::new(Duration::from_mins(15), 15),
            // 10 OTP requests or verification attempts per 15 minutes per IP.
            otp: RateLimiter::new(Duration::from_mins(15), 10),
        }
    }
}

/// Shared state cloned across Axum handlers.
#[derive(Clone)]
pub struct AppState {
    pub config: Arc<Config>,
    pub backend: Arc<dyn SoireeBackend>,
    pub event_cache: CachedEvent,
    pub mailer: Mailer,
    pub metrics: Arc<Metrics>,
    pub limiters: Arc<EdgeRateLimiters>,
    pub venue_map: VenueMapService,
}
