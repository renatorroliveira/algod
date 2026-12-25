# Runs one compiled program. The launcher is the only file in this image.

# rust:1.99.1-alpine3.24, published 2026-11-06
FROM rust@sha256:44819b27be4c97b0e4d7203bd2e02c4820f97700211b6a37fb4c246a2de59383 AS launcher
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY protocol protocol
COPY launcher launcher
COPY runner runner
RUN cargo build --release --locked --package sandbox-launcher

FROM scratch
COPY --from=launcher /src/target/release/launcher /launcher
ENTRYPOINT ["/launcher"]
