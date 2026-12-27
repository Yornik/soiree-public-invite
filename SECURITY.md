# Security policy

## Supported versions

This project supports only the newest release tag.
Update to the newest release before you report an issue.

## Report a vulnerability

Use GitHub Security Advisories at https://github.com/Yornik/soiree-public-invite/security/advisories to send a private report.
Do not open a public issue for a security vulnerability.

## Threat model

This service sits on the public edge and proxies guest actions to `soiree` over an internal network.

### Trust boundaries

- **Public HTTP (`8080`):** Serves embedded assets and guest RSVP routes behind a TLS-terminating reverse proxy.
- **Internal `soiree` API (`8081`):** Connects only to a ClusterIP service using a scoped bearer token. Network policies block all other callers.
- **Metrics listener (`9090`):** Serves aggregate Prometheus counters and gauges. Do not expose port `9090` on an ingress.
- **Outbound email (Resend):** Sends confirmation emails and 6-digit one-time edit codes over HTTPS.

### Controls

- **Zero organizer surface:** This service contains no admin routes, no database driver, and no organizer credentials.
- **Passwordless guest editing:** Guests verify email ownership with a 6-digit one-time code. `soiree` stores only salted hashes of codes and session tokens.
- **No email enumeration:** `POST /api/v1/otp/request` returns HTTP `202 Accepted` for unknown emails, known emails, and per-email backend throttles, and dispatches outbound email asynchronously behind a bounded semaphore.
- **Session cookies and CSRF:** Over HTTPS, guest sessions set `__Host-spi_guest_session` with `HttpOnly`, `SameSite=Strict`, `Secure`, `Path=/`, and `Cache-Control: no-store`. Mutating requests enforce `Sec-Fetch-Site` and exact `Origin` matching against `SPI_BASE_URL`.
- **Rate limiting and request limits:** Public routes cap request bodies at 64 KiB, enforce concurrency and timeout limits, and apply bounded in-memory sliding windows keyed by `IpAddr` (with IPv6 `/64` collapsing and rightmost proxy IP extraction).
- **Strict browser headers:** Responses set a strict Content-Security-Policy (`object-src 'none'`, no `unsafe-inline`, zero third-party origins), `X-Frame-Options: DENY`, `Cross-Origin-Resource-Policy: same-origin`, and `Strict-Transport-Security` over HTTPS.
- **Minimal runtime image:** The container image uses `FROM scratch` and runs as unprivileged UID and GID `65532` with a read-only root filesystem.

See [docs/security-design.md](docs/security-design.md) for the full threat model and control inventory.

### Out of scope

- Volumetric DDoS mitigation belongs at the edge proxy and DNS provider.
- Guests who share their email inbox or one-time code grant access to their household RSVP.
