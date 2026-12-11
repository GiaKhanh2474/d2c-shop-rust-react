# Backend image: build with the Rust toolchain, run as a non-root user on a slim Debian base.
# The container serves plain HTTP on the private compose network only; nginx terminates HTTPS.

FROM rust:1-bookworm AS build
WORKDIR /app
# Cache dependencies separately from the source.
COPY Cargo.toml Cargo.lock ./
RUN mkdir src && echo "fn main() {}" > src/main.rs && echo "" > src/lib.rs \
    && cargo build --release --locked \
    && rm -rf src target/release/deps/backend* target/release/deps/libbackend* target/release/.fingerprint/backend-*
COPY migrations ./migrations
COPY src ./src
RUN cargo build --release --locked

FROM debian:bookworm-slim AS runtime
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates curl \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --system --uid 10001 --no-create-home app
COPY --from=build /app/target/release/backend /usr/local/bin/backend
USER app
ENV BIND_ADDR=0.0.0.0:8080
EXPOSE 8080
HEALTHCHECK --interval=10s --timeout=3s --start-period=30s --retries=5 \
    CMD curl -fsS http://127.0.0.1:8080/api/v1/health/ready || exit 1
ENTRYPOINT ["/usr/local/bin/backend"]
