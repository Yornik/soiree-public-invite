//! Environment-only configuration parsed once at startup.
//!
//! Edition 2024 forbids unsafe `std::env::set_var` in this crate, so all
//! parsing runs through the pure [`Config::from_entries`] helper and unit
//! tests pass key-value maps directly.

use std::{collections::BTreeMap, net::SocketAddr, time::Duration};

const DEFAULT_LISTEN_ADDR: &str = "0.0.0.0:8080";
const DEFAULT_METRICS_ADDR: &str = "0.0.0.0:9090";
const DEFAULT_BASE_URL: &str = "http://127.0.0.1:8080";
const DEFAULT_RESEND_API_URL: &str = "https://api.resend.com/emails";
const DEFAULT_EVENT_CACHE_TTL_SECS: u64 = 30;
const MIN_BACKEND_TOKEN_LEN: usize = 16;

/// Validated runtime configuration for `soiree-public-invite`.
#[derive(Debug, Clone)]
pub struct Config {
    pub listen_addr: SocketAddr,
    pub metrics_addr: SocketAddr,
    pub base_url: String,
    pub soiree_internal_url: String,
    pub soiree_api_token: String,
    pub event_cache_ttl: Duration,
    pub resend_api_key: Option<String>,
    pub resend_api_url: String,
    pub email_from: Option<String>,
    pub email_reply_to: Option<String>,
    pub require_invite_code: bool,
    pub hide_public_details: bool,
    pub trust_proxy_headers: bool,
}

impl Config {
    /// Reads configuration from the current process environment.
    pub fn from_env() -> Result<Self, Vec<String>> {
        let entries: BTreeMap<String, String> = std::env::vars().collect();
        Self::from_entries(&entries)
    }

    /// Parses and validates configuration from an explicit map of variables.
    pub fn from_entries(entries: &BTreeMap<String, String>) -> Result<Self, Vec<String>> {
        let mut errors = Vec::new();

        let listen_addr =
            parse_socket_addr(entries, "SPI_LISTEN_ADDR", DEFAULT_LISTEN_ADDR, &mut errors);
        let metrics_addr = parse_socket_addr(
            entries,
            "SPI_METRICS_ADDR",
            DEFAULT_METRICS_ADDR,
            &mut errors,
        );

        let base_url = parse_http_url(
            entries
                .get("SPI_BASE_URL")
                .map(String::as_str)
                .filter(|s| !s.trim().is_empty())
                .unwrap_or(DEFAULT_BASE_URL),
            "SPI_BASE_URL",
            &mut errors,
        );

        let soiree_internal_url = if let Some(url) = non_empty(entries, "SPI_SOIREE_INTERNAL_URL") {
            parse_http_url(&url, "SPI_SOIREE_INTERNAL_URL", &mut errors)
        } else {
            errors.push(
                "SPI_SOIREE_INTERNAL_URL is required (for example http://soiree-internal.soiree.svc.cluster.local:8081)"
                    .to_owned(),
            );
            String::new()
        };

        let soiree_api_token = match non_empty(entries, "SPI_SOIREE_API_TOKEN") {
            Some(token) if token.len() >= MIN_BACKEND_TOKEN_LEN => token,
            Some(_) => {
                errors.push(format!(
                    "SPI_SOIREE_API_TOKEN must be at least {MIN_BACKEND_TOKEN_LEN} characters long"
                ));
                String::new()
            }
            None => {
                errors.push("SPI_SOIREE_API_TOKEN is required".to_owned());
                String::new()
            }
        };

        let event_cache_ttl = parse_u64(
            entries,
            "SPI_EVENT_CACHE_TTL_SECS",
            DEFAULT_EVENT_CACHE_TTL_SECS,
            1,
            3600,
            &mut errors,
        );

        let resend_api_key = non_empty(entries, "SPI_RESEND_API_KEY");
        let resend_api_url = parse_http_url(
            entries
                .get("SPI_RESEND_API_URL")
                .map(String::as_str)
                .filter(|s| !s.trim().is_empty())
                .unwrap_or(DEFAULT_RESEND_API_URL),
            "SPI_RESEND_API_URL",
            &mut errors,
        );

        let email_from = validate_header_opt(
            non_empty(entries, "SPI_EMAIL_FROM"),
            "SPI_EMAIL_FROM",
            &mut errors,
        );
        if resend_api_key.is_some() && email_from.is_none() {
            errors.push(
                "SPI_EMAIL_FROM is required when SPI_RESEND_API_KEY is set (for example Event RSVP <rsvp@example.com>)"
                    .to_owned(),
            );
        }

        let email_reply_to = validate_header_opt(
            non_empty(entries, "SPI_EMAIL_REPLY_TO"),
            "SPI_EMAIL_REPLY_TO",
            &mut errors,
        );
        let require_invite_code = parse_bool(entries, "SPI_REQUIRE_INVITE_CODE", true, &mut errors);
        let hide_public_details =
            parse_bool(entries, "SPI_HIDE_PUBLIC_DETAILS", false, &mut errors);
        let trust_proxy_headers =
            parse_bool(entries, "SPI_TRUST_PROXY_HEADERS", false, &mut errors);

        if !errors.is_empty() {
            return Err(errors);
        }

        Ok(Self {
            listen_addr,
            metrics_addr,
            base_url,
            soiree_internal_url,
            soiree_api_token,
            event_cache_ttl: Duration::from_secs(event_cache_ttl),
            resend_api_key,
            resend_api_url,
            email_from,
            email_reply_to,
            require_invite_code,
            hide_public_details,
            trust_proxy_headers,
        })
    }

    /// Returns true when public URLs use HTTPS, so session cookies set `Secure`.
    pub fn uses_https(&self) -> bool {
        self.base_url.starts_with("https://")
    }

    /// Returns the canonical ASCII origin (`scheme://host[:port]`) of
    /// `SPI_BASE_URL` for strict same-origin CSRF checks.
    pub fn expected_origin(&self) -> Option<String> {
        let parsed = reqwest::Url::parse(&self.base_url).ok()?;
        let host = parsed.host_str()?;
        let scheme = parsed.scheme();
        match parsed.port() {
            Some(port) => Some(format!("{scheme}://{host}:{port}")),
            None => Some(format!("{scheme}://{host}")),
        }
    }
}

fn non_empty(entries: &BTreeMap<String, String>, key: &str) -> Option<String> {
    entries
        .get(key)
        .map(|v| v.trim().to_owned())
        .filter(|v| !v.is_empty())
}

fn validate_header_opt(
    value: Option<String>,
    key: &str,
    errors: &mut Vec<String>,
) -> Option<String> {
    if let Some(ref v) = value
        && v.chars().any(char::is_control)
    {
        errors.push(format!("{key} must not contain control characters"));
    }
    value
}

fn parse_socket_addr(
    entries: &BTreeMap<String, String>,
    key: &str,
    default: &str,
    errors: &mut Vec<String>,
) -> SocketAddr {
    let raw = entries
        .get(key)
        .map(String::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(default);
    match raw.parse::<SocketAddr>() {
        Ok(addr) => addr,
        Err(err) => {
            errors.push(format!(
                "{key} ({raw:?}) is not a valid socket address: {err}"
            ));
            SocketAddr::from(([0, 0, 0, 0], 8080))
        }
    }
}

fn parse_http_url(raw: &str, key: &str, errors: &mut Vec<String>) -> String {
    let trimmed = raw.trim().trim_end_matches('/').to_owned();
    if trimmed.chars().any(|c| c.is_control() || c.is_whitespace()) {
        errors.push(format!(
            "{key} must not contain whitespace or control characters"
        ));
        return trimmed;
    }
    match reqwest::Url::parse(&trimmed) {
        Ok(parsed) => {
            let scheme = parsed.scheme();
            if scheme != "http" && scheme != "https" {
                errors.push(format!("{key} must use http:// or https://"));
            }
            if parsed.host_str().is_none() {
                errors.push(format!("{key} must include a hostname"));
            }
            if !parsed.username().is_empty() || parsed.password().is_some() {
                errors.push(format!("{key} must not embed credentials"));
            }
        }
        Err(err) => {
            errors.push(format!("{key} is not a valid URL: {err}"));
        }
    }
    trimmed
}

fn parse_bool(
    entries: &BTreeMap<String, String>,
    key: &str,
    default: bool,
    errors: &mut Vec<String>,
) -> bool {
    let Some(raw) = non_empty(entries, key) else {
        return default;
    };
    match raw.to_ascii_lowercase().as_str() {
        "1" | "true" | "yes" | "on" => true,
        "0" | "false" | "no" | "off" => false,
        _ => {
            errors.push(format!(
                "{key} ({raw:?}) must be one of true/false/1/0/yes/no/on/off"
            ));
            default
        }
    }
}

fn parse_u64(
    entries: &BTreeMap<String, String>,
    key: &str,
    default: u64,
    min: u64,
    max: u64,
    errors: &mut Vec<String>,
) -> u64 {
    let Some(raw) = non_empty(entries, key) else {
        return default;
    };
    match raw.parse::<u64>() {
        Ok(v) if (min..=max).contains(&v) => v,
        _ => {
            errors.push(format!(
                "{key} ({raw:?}) must be an integer between {min} and {max}"
            ));
            default
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn valid_entries() -> BTreeMap<String, String> {
        let mut map = BTreeMap::new();
        map.insert(
            "SPI_SOIREE_INTERNAL_URL".to_owned(),
            "http://soiree-internal:8081/".to_owned(),
        );
        map.insert(
            "SPI_SOIREE_API_TOKEN".to_owned(),
            "0123456789abcdef0123456789abcdef".to_owned(),
        );
        map
    }

    #[test]
    fn parses_minimal_valid_config() {
        let cfg = Config::from_entries(&valid_entries()).expect("valid config");
        assert_eq!(cfg.soiree_internal_url, "http://soiree-internal:8081");
        assert!(cfg.require_invite_code);
        assert!(!cfg.hide_public_details);
        assert!(!cfg.trust_proxy_headers);
        assert!(!cfg.uses_https());
        assert_eq!(cfg.event_cache_ttl, Duration::from_secs(30));
    }

    #[test]
    fn rejects_missing_backend_settings() {
        let errs = Config::from_entries(&BTreeMap::new()).expect_err("must fail");
        assert!(errs.iter().any(|e| e.contains("SPI_SOIREE_INTERNAL_URL")));
        assert!(errs.iter().any(|e| e.contains("SPI_SOIREE_API_TOKEN")));
    }

    #[test]
    fn rejects_short_token_and_invalid_bool() {
        let mut map = valid_entries();
        map.insert("SPI_SOIREE_API_TOKEN".to_owned(), "short".to_owned());
        map.insert("SPI_REQUIRE_INVITE_CODE".to_owned(), "maybe".to_owned());
        let errs = Config::from_entries(&map).expect_err("must fail");
        assert!(errs.iter().any(|e| e.contains("at least 16")));
        assert!(errs.iter().any(|e| e.contains("SPI_REQUIRE_INVITE_CODE")));
    }

    #[test]
    fn requires_email_from_when_resend_key_is_present() {
        let mut map = valid_entries();
        map.insert("SPI_RESEND_API_KEY".to_owned(), "re_test_123".to_owned());
        let errs = Config::from_entries(&map).expect_err("must fail");
        assert!(errs.iter().any(|e| e.contains("SPI_EMAIL_FROM")));
    }

    #[test]
    fn rejects_invalid_urls_credentials_and_header_control_chars() {
        let mut map = valid_entries();
        map.insert(
            "SPI_BASE_URL".to_owned(),
            "https://user:pass@rsvp.example.test".to_owned(),
        );
        map.insert(
            "SPI_EMAIL_FROM".to_owned(),
            "Event\r\nBcc: spy@example.test".to_owned(),
        );
        let errs = Config::from_entries(&map).expect_err("must fail");
        assert!(errs.iter().any(|e| e.contains("SPI_BASE_URL")));
        assert!(errs.iter().any(|e| e.contains("SPI_EMAIL_FROM")));
    }

    #[test]
    fn computes_expected_origin_from_base_url() {
        let mut map = valid_entries();
        map.insert(
            "SPI_BASE_URL".to_owned(),
            "https://rsvp.example.test/subpath/".to_owned(),
        );
        let cfg = Config::from_entries(&map).expect("valid config");
        assert_eq!(
            cfg.expected_origin().as_deref(),
            Some("https://rsvp.example.test")
        );
    }
}
