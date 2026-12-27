# Security design

This document defines the threat model, trust boundaries, security controls, and residual risks for `soiree-public-invite`.

## Scope and architecture

`soiree-public-invite` is a stateless Rust web service. It renders the public event invitation page and processes guest RSVP replies. It stores no database credentials and holds no persistent state on disk.

The service runs on two network listeners:

- Public HTTP listener (`:8080`): Serves the embedded frontend, calendar export, health probes, and public guest API.
- Internal metrics listener (`:9090`): Serves Prometheus metrics to in-cluster scrapers only. Do not expose `:9090` on any ingress.

All invitation records, guest details, OTP challenges, and guest edit sessions live in the private `soiree` planner backend (`:8081`). `soiree-public-invite` authenticates every call to `:8081` with a shared bearer token (`SPI_SOIREE_API_TOKEN`). No organizer or administrative endpoint exists in this service.

## Trust boundaries

1. **Public internet to edge proxy (Traefik):** Terminates TLS and applies ingress rate limits. Sets `X-Real-IP` and appends the TCP peer IP to `X-Forwarded-For`.
2. **Edge proxy to `:8080`:** Sends untrusted guest input to `soiree-public-invite`. The pod enforces body size limits, request timeouts, bounded concurrency, CSRF origin checks, IP rate limits, and strict response headers.
3. **Pod to `soiree` internal API (`:8081`):** Restricted by Kubernetes NetworkPolicy to in-cluster traffic. Every request carries `SPI_SOIREE_API_TOKEN`. All response reads are capped at 1 MiB.
4. **Pod to Resend API (`api.resend.com`):** Outbound HTTPS only, with redirects disabled, connect and request timeouts, header sanitization, and 64 KiB error response read caps.

## Authentication, OTP, and session controls

- **Passwordless RSVP editing:** Guests verify ownership of their RSVP email address with a single-use 6-digit OTP issued by `soiree`.
- **Non-enumerating OTP requests:** `POST /api/v1/otp/request` returns the same `202 Accepted` body for unknown emails, known emails, and backend per-email `429` limits. Outbound OTP emails run asynchronously behind a bounded semaphore (16 permits) so response timing does not distinguish registered addresses.
- **OTP confidentiality:** OTP emails never place the 6-digit code in the email `Subject:` header. Email copy states the exact 15-minute validity window enforced by `soiree`.
- **Host-locked session cookies:** When `SPI_BASE_URL` uses HTTPS, verified sessions set `__Host-spi_guest_session` with `HttpOnly`, `SameSite=Strict`, `Secure`, and `Path=/`. Over plain HTTP in local development, the cookie uses `spi_guest_session` with `HttpOnly`, `SameSite=Strict`, and `Path=/`.
- **Invite link hygiene:** Deep links (`/i/{token}`) return `Cache-Control: no-store`. The frontend captures the token in memory and immediately replaces the browser URL with `/` via `history.replaceState` so tokens do not persist in the address bar or browser history.
- **Locked post-reply lookup:** Once a household submits an RSVP, unauthenticated `POST /api/v1/invite/lookup` omits guest rows, dietary notes, personal messages, and the invite code. When `SPI_HIDE_PUBLIC_DETAILS=true`, unauthenticated requests also redact `venue_name`, `venue_address`, `venue_city`, `venue_notes`, `contact_email`, `schedule`, and `faq`.

## CSRF and browser isolation

- **Same-origin write guard:** Every `POST`, `PUT`, `PATCH`, and `DELETE` request checks `Sec-Fetch-Site` (allowing only `same-origin` or `none` when present) and exact `Origin` matching against `SPI_BASE_URL`. Cross-site and cross-subdomain writes receive `403 Forbidden`.
- **Zero third-party origins:** All HTML, CSS, JavaScript, SVG graphics, and WOFF2 fonts are compiled into the binary via `rust-embed`. No external CDN or analytics script is loaded.
- **Response security headers:** Every response sets:
  - `Content-Security-Policy: default-src 'none'; script-src 'self'; style-src 'self'; font-src 'self'; connect-src 'self'; img-src 'self'; object-src 'none'; base-uri 'none'; form-action 'self'; frame-ancestors 'none'`
  - `X-Content-Type-Options: nosniff`
  - `X-Frame-Options: DENY`
  - `Referrer-Policy: no-referrer`
  - `Cross-Origin-Opener-Policy: same-origin`
  - `Cross-Origin-Resource-Policy: same-origin`
  - `Permissions-Policy: camera=(), microphone=(), geolocation=()`
  - `Strict-Transport-Security: max-age=31536000; includeSubDomains` when `SPI_BASE_URL` uses HTTPS.
  - `Cache-Control: no-store` on `/api/*`, `/i/*`, `/event.ics`, and HTML responses.

## Rate limiting and availability controls

- **Edge IP rate limiter:** Separate sliding-window limiters guard `lookup` (30/min), `rsvp` (12/min), and `otp` (8/15 min).
- **Spoofing-resistant client IP extraction:** When `SPI_TRUST_PROXY_HEADERS=true`, the service prefers `X-Real-IP` parsed as an `IpAddr` and otherwise reads the rightmost valid `IpAddr` from `X-Forwarded-For`. Leftmost attacker-injected tokens are ignored.
- **IPv6 `/64` prefix collapsing:** IPv6 addresses are masked to `/64` before keying so one residential allocation shares one rate-limit bucket.
- **Bounded memory without global lockout:** Each limiter holds at most 10,000 fixed-size `IpAddr` keys. At capacity, expired buckets are pruned first and the stalest active bucket is evicted rather than failing closed globally.
- **Request limits:** Public `:8080` enforces a 64 KiB JSON body ceiling, 128 maximum concurrent requests (`503` when saturated), and a 15-second request timeout (`408`). Metrics `:9090` enforces a 4 KiB body ceiling, 16 maximum concurrent scrapes, and a 5-second timeout.

## Input validation, output encoding, and error mapping

- **Strict startup validation:** `SPI_BASE_URL`, `SPI_SOIREE_INTERNAL_URL`, and `SPI_RESEND_API_URL` must parse as `http://` or `https://` URLs with a hostname, no whitespace or control characters, and no embedded credentials. `SPI_EMAIL_FROM` and `SPI_EMAIL_REPLY_TO` reject control characters.
- **DOM XSS prevention:** `static/app.js` renders all untrusted event and guest data through `textContent`, never `innerHTML` or template injection.
- **Calendar export (`.ics`) hardening:** Text fields escape RFC 5545 delimiters and strip ASCII control characters. `URL:` strips whitespace and control characters without mangling valid URI delimiters.
- **Error sanitization:** Backend errors from `soiree` map through an explicit code allowlist onto fixed client-facing messages. Raw upstream strings are logged server-side at `debug` level only. Resend error responses are stripped of control characters and truncated to 256 characters before logging.

## Supply chain and continuous security verification

- **Minimal runtime image:** The container builds a static musl binary and runs in `FROM scratch` as non-root UID/GID `65532:65532` with only CA certificates and `LICENSE`.
- **Compile-time safety:** `Cargo.toml` forbids `unsafe` code (`unsafe_code = "forbid"`) and denies `unwrap`, `expect`, `panic`, and unchecked indexing under `clippy -D warnings`.
- **Automated security scanning (`.github/workflows/scan.yml`):** Runs on every pull request, push to `main`, manual dispatch, and twice weekly on schedule:
  - `cargo-deny --locked check` for RustSec advisories, banned crates, licenses, and sources.
  - Trivy `HIGH`/`CRITICAL` scans on `Cargo.lock` and the container image (uploading SARIF to GitHub Code Scanning).
  - CodeQL `security-extended` analysis for Rust and JavaScript.
  - `actionlint` and `zizmor` auditing of every GitHub Actions workflow.
- **Release gating (`.github/workflows/release.yml`):** Image publication and keyless Cosign signing depend on `.github/workflows/checks.yml`, which also verifies Rust minor-version alignment across `Cargo.toml`, `rust-toolchain.toml`, and `Dockerfile`.

## Residual risks

- **Single-hop proxy assumption:** Rightmost `X-Forwarded-For` extraction assumes one trusted edge reverse proxy (Traefik) sits in front of the pod. If a second trusted proxy or CDN is placed in front of Traefik, configure `X-Real-IP` at the edge or update trusted hop depth.
- **Per-replica in-memory rate limits:** Edge IP rate limiters live in pod memory and reset on pod restart. If scaled beyond one replica, rely on Traefik ingress rate limits and `soiree`'s database-backed OTP throttles as the shared enforcement layer.
- **Static shared bearer token to `soiree`:** Compromising the `soiree-public-invite` pod grants access to `soiree`'s scoped `:8081` invite endpoints, not organizer endpoints (`:8080`). Rotate `SPI_SOIREE_API_TOKEN` in SOPS if the pod secret is exposed.
