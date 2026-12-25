# Compiles one C++ source. Everything it reads and writes goes through the launcher.

# rust:1.99.1-alpine3.24, published 2026-11-06
FROM rust@sha256:44819b27be4c97b0e4d7203bd2e02c4820f97700211b6a37fb4c246a2de59383 AS launcher
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY protocol protocol
COPY launcher launcher
COPY runner runner
RUN cargo build --release --locked --package sandbox-launcher

# gcc:16.2, published 2026-12-05
FROM gcc@sha256:05005d4d1cb504925eb8241930b9fb8c8ade4b09d031b14943781391d6086cde
COPY --from=launcher /src/target/release/launcher /launcher
WORKDIR /work
ENTRYPOINT ["/launcher"]
