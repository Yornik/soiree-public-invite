//! Lightweight bounded in-memory sliding-window rate limiter per client IP.
//!
//! Works alongside Traefik `fail2ban` at the ingress edge and `soiree`'s
//! database-backed per-email OTP throttle so abusive floods cannot reach the
//! private `:8081` planner API or exhaust pod memory.

use std::{
    collections::{HashMap, VecDeque},
    sync::Mutex,
    time::{Duration, Instant},
};

/// Maximum tracked keys per limiter bucket to bound RAM under IP spoofing.
const MAX_TRACKED_KEYS: usize = 10_000;

/// Fixed-window-pruned sliding-window rate limiter.
pub struct RateLimiter {
    window: Duration,
    max_requests: usize,
    buckets: Mutex<HashMap<String, VecDeque<Instant>>>,
}

impl RateLimiter {
    pub fn new(window: Duration, max_requests: usize) -> Self {
        Self {
            window,
            max_requests,
            buckets: Mutex::new(HashMap::new()),
        }
    }

    /// Records a request for `key`. Returns `Ok(())` when allowed or
    /// `Err(retry_after_secs)` when the limit is exceeded.
    pub fn check(&self, key: &str) -> Result<(), u64> {
        let now = Instant::now();
        let Ok(mut guard) = self.buckets.lock() else {
            return Ok(());
        };

        if guard.len() >= MAX_TRACKED_KEYS && !guard.contains_key(key) {
            guard.retain(|_, times| {
                while times
                    .front()
                    .is_some_and(|t| now.saturating_duration_since(*t) >= self.window)
                {
                    times.pop_front();
                }
                !times.is_empty()
            });
            if guard.len() >= MAX_TRACKED_KEYS {
                // Hard cap under an active flood: fail closed for new keys.
                return Err(self.window.as_secs().max(1));
            }
        }

        let entries = guard.entry(key.to_owned()).or_default();
        while entries
            .front()
            .is_some_and(|t| now.saturating_duration_since(*t) >= self.window)
        {
            entries.pop_front();
        }

        if entries.len() >= self.max_requests {
            let retry_after = entries
                .front()
                .map_or(self.window.as_secs().max(1), |oldest| {
                    let elapsed = now.saturating_duration_since(*oldest);
                    self.window.saturating_sub(elapsed).as_secs().max(1)
                });
            return Err(retry_after);
        }

        entries.push_back(now);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enforces_max_requests_within_window() {
        let limiter = RateLimiter::new(Duration::from_secs(60), 2);
        assert!(limiter.check("203.0.113.10").is_ok());
        assert!(limiter.check("203.0.113.10").is_ok());
        assert!(limiter.check("203.0.113.10").is_err());
        assert!(limiter.check("203.0.113.11").is_ok());
    }
}
