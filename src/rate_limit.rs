//! Lightweight bounded in-memory sliding-window rate limiter per client IP.
//!
//! Works alongside Traefik `fail2ban` at the ingress edge and `soiree`'s
//! database-backed per-email OTP throttle so abusive floods cannot reach the
//! private `:8081` planner API or exhaust pod memory.
//!
//! Keys are fixed-size [`IpAddr`] values with IPv6 addresses collapsed to `/64`
//! so a single residential `/64` allocation cannot multiply buckets. When the
//! table reaches `MAX_TRACKED_KEYS`, expired buckets are pruned first and
//! then the oldest active bucket is evicted instead of failing closed globally.

use std::{
    collections::{HashMap, VecDeque},
    net::{IpAddr, Ipv6Addr},
    sync::{Mutex, PoisonError},
    time::{Duration, Instant},
};

/// Maximum tracked keys per limiter bucket to bound RAM under IP floods.
const MAX_TRACKED_KEYS: usize = 10_000;

/// Normalize client IP addresses before keying: IPv4 stays `/32` and IPv6 is
/// masked to its `/64` network prefix.
pub fn normalize_ip(ip: IpAddr) -> IpAddr {
    match ip {
        IpAddr::V4(v4) => IpAddr::V4(v4),
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return IpAddr::V4(v4);
            }
            let bits = u128::from(v6) & (!0_u128 << 64);
            IpAddr::V6(Ipv6Addr::from(bits))
        }
    }
}

/// Fixed-window-pruned sliding-window rate limiter.
pub struct RateLimiter {
    window: Duration,
    max_requests: usize,
    max_keys: usize,
    buckets: Mutex<HashMap<IpAddr, VecDeque<Instant>>>,
}

impl RateLimiter {
    pub fn new(window: Duration, max_requests: usize) -> Self {
        Self::with_capacity(window, max_requests, MAX_TRACKED_KEYS)
    }

    pub fn with_capacity(window: Duration, max_requests: usize, max_keys: usize) -> Self {
        Self {
            window,
            max_requests,
            max_keys: max_keys.max(1),
            buckets: Mutex::new(HashMap::new()),
        }
    }

    /// Records a request for `ip`. Returns `Ok(())` when allowed or
    /// `Err(retry_after_secs)` when the limit is exceeded.
    pub fn check(&self, ip: IpAddr) -> Result<(), u64> {
        let key = normalize_ip(ip);
        let now = Instant::now();
        let mut guard = self.buckets.lock().unwrap_or_else(PoisonError::into_inner);

        if guard.len() >= self.max_keys && !guard.contains_key(&key) {
            guard.retain(|_, times| {
                while times
                    .front()
                    .is_some_and(|t| now.saturating_duration_since(*t) >= self.window)
                {
                    times.pop_front();
                }
                !times.is_empty()
            });
            if guard.len() >= self.max_keys {
                // Evict the bucket with the stalest last-seen timestamp so a
                // rotating-IP flood cannot lock out legitimate guests globally.
                let oldest_key = guard
                    .iter()
                    .min_by_key(|(_, times)| times.back().copied())
                    .map(|(k, _)| *k);
                if let Some(evict) = oldest_key {
                    guard.remove(&evict);
                }
            }
        }

        let entries = guard.entry(key).or_default();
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
    use std::net::{Ipv4Addr, Ipv6Addr};

    use super::*;

    #[test]
    fn enforces_max_requests_within_window() {
        let limiter = RateLimiter::new(Duration::from_secs(60), 2);
        let ip_a = IpAddr::V4(Ipv4Addr::new(203, 0, 113, 10));
        let ip_b = IpAddr::V4(Ipv4Addr::new(203, 0, 113, 11));
        assert!(limiter.check(ip_a).is_ok());
        assert!(limiter.check(ip_a).is_ok());
        assert!(limiter.check(ip_a).is_err());
        assert!(limiter.check(ip_b).is_ok());
    }

    #[test]
    fn collapses_ipv6_addresses_to_slash_64() {
        let limiter = RateLimiter::new(Duration::from_secs(60), 2);
        let host_1 = IpAddr::V6(Ipv6Addr::new(0x2001, 0x0db8, 0xabcd, 0x1234, 0, 0, 0, 1));
        let host_2 = IpAddr::V6(Ipv6Addr::new(
            0x2001, 0x0db8, 0xabcd, 0x1234, 0, 0, 0, 0x9999,
        ));
        let host_3 = IpAddr::V6(Ipv6Addr::new(
            0x2001, 0x0db8, 0xabcd, 0x1234, 0xffff, 0, 0, 2,
        ));
        let other_net = IpAddr::V6(Ipv6Addr::new(0x2001, 0x0db8, 0xabcd, 0x1235, 0, 0, 0, 1));

        assert!(limiter.check(host_1).is_ok());
        assert!(limiter.check(host_2).is_ok());
        assert!(limiter.check(host_3).is_err());
        assert!(limiter.check(other_net).is_ok());
    }

    #[test]
    fn evicts_oldest_bucket_on_saturation_instead_of_global_lockout() {
        let limiter = RateLimiter::with_capacity(Duration::from_secs(60), 2, 2);
        let ip_1 = IpAddr::V4(Ipv4Addr::new(198, 51, 100, 1));
        let ip_2 = IpAddr::V4(Ipv4Addr::new(198, 51, 100, 2));
        let ip_3 = IpAddr::V4(Ipv4Addr::new(198, 51, 100, 3));

        assert!(limiter.check(ip_1).is_ok());
        assert!(limiter.check(ip_2).is_ok());
        // Table is at capacity; a legitimate new guest must still be admitted.
        assert!(limiter.check(ip_3).is_ok());
    }
}
