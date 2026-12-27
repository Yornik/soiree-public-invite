# The builder is the official Rust image on Alpine, pinned by digest as well
# as by tag. Renovate moves the tag and the digest in one pull request.
#
# Alpine uses musl so the release binary links statically and the final
# runtime image can be `FROM scratch`.
FROM rust:1.100-alpine@sha256:1906bb6dd3d6de828a5b0707f06fb35c1f1de4e79c3bceb0193df54e7caa6d32 AS build

# ca-certificates ships a system trust store into scratch alongside rustls's
# bundled webpki-roots. musl-dev provides C headers needed by ring.
RUN apk add --no-cache ca-certificates musl-dev

WORKDIR /src

# Build dependencies in a cached layer using an empty library and stub main.
COPY Cargo.toml Cargo.lock ./
RUN mkdir src \
 && printf '' > src/lib.rs \
 && printf 'fn main() {}' > src/main.rs \
 && cargo build --release --locked \
 && rm -rf src

COPY . .

ARG VERSION=dev
ARG COMMIT=none
ENV SPI_BUILD_COMMIT=${COMMIT}

# BuildKit preserves checkout mtimes on COPY, which can be older than the
# stub build artifacts above. Touch crate inputs so cargo always compiles the
# real application, then smoke-run the binary to prove the stub cannot ship.
RUN find src static -type f -exec touch {} + \
 && cargo build --release --locked \
 && ./target/release/soiree-public-invite 2>&1 | grep -q "SPI_SOIREE_INTERNAL_URL is required"

FROM scratch

COPY --from=build /etc/ssl/certs/ca-certificates.crt /etc/ssl/certs/ca-certificates.crt
COPY --from=build /src/target/release/soiree-public-invite /soiree-public-invite
COPY LICENSE /licenses/LICENSE

ARG VERSION=dev
ARG COMMIT=none

LABEL org.opencontainers.image.title="soiree-public-invite" \
      org.opencontainers.image.source="https://github.com/Yornik/soiree-public-invite" \
      org.opencontainers.image.licenses="MIT" \
      org.opencontainers.image.version="${VERSION}" \
      org.opencontainers.image.revision="${COMMIT}"

USER 65532:65532

# 8080 serves the public invitation and RSVP API; 9090 serves internal
# Prometheus metrics. Do not expose 9090 outside the cluster.
EXPOSE 8080 9090
ENV SPI_LISTEN_ADDR=0.0.0.0:8080 \
    SPI_METRICS_ADDR=0.0.0.0:9090

ENTRYPOINT ["/soiree-public-invite"]
