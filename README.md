# soiree-public-invite

[![CI](https://github.com/Yornik/soiree-public-invite/actions/workflows/ci.yml/badge.svg)](https://github.com/Yornik/soiree-public-invite/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/Yornik/soiree-public-invite?sort=semver&display_name=tag)](https://github.com/Yornik/soiree-public-invite/releases)
[![License: MIT](https://img.shields.io/github/license/Yornik/soiree-public-invite)](LICENSE)
[![Rust](https://img.shields.io/badge/rust-1.100+-orange?logo=rust)](Cargo.toml)
[![Container](https://img.shields.io/badge/ghcr.io-soiree--public--invite-blue?logo=docker)](https://github.com/Yornik/soiree-public-invite/pkgs/container/soiree-public-invite)
[![Signed with Cosign](https://img.shields.io/badge/signed-cosign-0f766e)](docs/verifying-releases.md)
[![Renovate](https://img.shields.io/badge/renovate-enabled-brightgreen?logo=renovatebot)](.github/renovate.json)

Stateless public invitation and RSVP frontend for `soiree`.

## Screenshots

All screenshots below show synthetic sample data (`Bram & Raka`). GitHub selects the dark or light image automatically from your theme. A **Paper / Ink** toggle in the header lets each guest switch theme at any time.

### Invitation

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/invitation-dark.png">
  <source media="(prefers-color-scheme: light)" srcset="docs/screenshots/invitation-light.png">
  <img alt="Public invitation broadsheet showing the event header, venue details, Order of the Day schedule, Practical Notes FAQ, and Reply Register" src="docs/screenshots/invitation-light.png">
</picture>

### Household RSVP

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/rsvp-dark.png">
  <source media="(prefers-color-scheme: light)" srcset="docs/screenshots/rsvp-light.png">
  <img alt="Household RSVP form showing per-guest attendance toggles, dietary tags, email address, song request, and submit action" src="docs/screenshots/rsvp-light.png">
</picture>

### Passwordless Email OTP Edit

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/otp-dark.png">
  <source media="(prefers-color-scheme: light)" srcset="docs/screenshots/otp-light.png">
  <img alt="Edit existing reply panel showing the 6-digit email one-time code request and verification steps" src="docs/screenshots/otp-light.png">
</picture>

## Architecture

This service holds no database and exposes no organizer endpoints.
`soiree` owns all event data, guest records, RSVP responses, one-time codes, and guest sessions.
This service talks to `soiree` over an internal ClusterIP listener on port `8081` with a scoped bearer token.

- Guests view the public invitation in English (`en`), Dutch (`nl`), or Indonesian (`id`).
- Guests submit an initial RSVP and receive a confirmation email through Resend.
- Returning guests edit their RSVP with a 6-digit email one-time code.
- Guests use no password and no passkey.
- When `soiree` sets a machine-parseable event date, `GET /api/v1/event.ics` serves an RFC 5545 calendar file.
- An in-memory cache stores public event metadata for `SPI_EVENT_CACHE_TTL_SECS` seconds and serves the cached copy during short backend outages.
- A bounded in-memory sliding-window rate limiter guards lookup, RSVP submit, and one-time code endpoints per client IP.
- Static HTML, CSS, JavaScript, and WOFF2 fonts compile into the binary. The web interface makes zero third-party network requests.

## Endpoints

### Public listener (`SPI_LISTEN_ADDR`, default `0.0.0.0:8080`)

| Method | Path | Purpose |
| --- | --- | --- |
| `GET` | `/` | Embedded invitation web interface |
| `GET` | `/assets/*` | Embedded CSS, JavaScript, and WOFF2 fonts |
| `GET` | `/healthz` | Process liveness probe |
| `GET` | `/readyz` | Backend readiness check against `soiree` |
| `GET` | `/api/v1/event` | Public event information, schedule, FAQ, and capabilities |
| `GET` | `/api/v1/event.ics` | RFC 5545 calendar download (`404` when no date exists) |
| `POST` | `/api/v1/invite/lookup` | Check an optional household invite code |
| `POST` | `/api/v1/rsvp` | Submit an initial household RSVP |
| `POST` | `/api/v1/otp/request` | Request a 6-digit edit code by email |
| `POST` | `/api/v1/otp/verify` | Verify a 6-digit code and set the `spi_guest_session` cookie |
| `GET` | `/api/v1/rsvp/me` | Read the signed-in household RSVP |
| `PUT` | `/api/v1/rsvp/me` | Update the signed-in household RSVP |
| `POST` | `/api/v1/rsvp/logout` | Revoke the guest session and clear the cookie |

### Metrics listener (`SPI_METRICS_ADDR`, default `0.0.0.0:9090`)

| Method | Path | Purpose |
| --- | --- | --- |
| `GET` | `/metrics` | Prometheus text exposition format |

Do not expose port `9090` outside the cluster.

## Configuration

| Variable | Required | Default | Description |
| --- | --- | --- | --- |
| `SPI_SOIREE_INTERNAL_URL` | Yes | - | Base URL of the private `soiree` port `8081` service |
| `SPI_SOIREE_API_TOKEN` | Yes | - | Shared bearer token (minimum 16 characters) for `soiree` |
| `SPI_LISTEN_ADDR` | No | `0.0.0.0:8080` | Public HTTP bind address |
| `SPI_METRICS_ADDR` | No | `0.0.0.0:9090` | Internal Prometheus bind address |
| `SPI_BASE_URL` | No | `http://127.0.0.1:8080` | Canonical external URL for links and cookie `Secure` detection |
| `SPI_EVENT_CACHE_TTL_SECS` | No | `30` | Public event cache TTL in seconds (`0` disables caching) |
| `SPI_RESEND_API_KEY` | No | - | Resend API key for confirmation and one-time code emails |
| `SPI_RESEND_API_URL` | No | `https://api.resend.com/emails` | Resend endpoint override for local testing |
| `SPI_EMAIL_FROM` | If Resend key set | - | Verified sender address in Resend |
| `SPI_EMAIL_REPLY_TO` | No | - | Optional Reply-To address for outbound emails |
| `SPI_REQUIRE_INVITE_CODE` | No | `false` | Require a pre-issued invite code before RSVP submission |
| `SPI_HIDE_PUBLIC_DETAILS` | No | `false` | Hide venue, schedule, and FAQ until a guest unlocks an invite code |

## Build and verify locally

With Rust 1.100 or later installed, run the full local check gate:

```sh
cargo fmt --all --check
cargo clippy --locked --all-targets --all-features -- -D warnings
cargo test --locked --all-targets --all-features
RUSTDOCFLAGS="-D warnings" cargo doc --locked --no-deps
cargo deny --locked check
```

## Security and releases

Read [SECURITY.md](SECURITY.md) for the threat model and reporting path.
Read [docs/verifying-releases.md](docs/verifying-releases.md) to verify signed container images and SPDX SBOM assets.
