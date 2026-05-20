FROM rust:1.89-bookworm AS builder

WORKDIR /app
COPY Cargo.toml Cargo.lock ./
COPY src ./src
COPY frontend-wasm ./frontend-wasm
RUN rustup target add wasm32-unknown-unknown
RUN cargo build --release
RUN cargo build --release --target wasm32-unknown-unknown --manifest-path frontend-wasm/Cargo.toml

FROM debian:bookworm-slim

RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/*

WORKDIR /app
COPY --from=builder /app/target/release/luckypay /usr/local/bin/luckypay
COPY --from=builder /app/frontend-wasm/target/wasm32-unknown-unknown/release/luckypay_frontend.wasm /app/public/luckypay_frontend.wasm

ENV LUCKYPAY_BIND=0.0.0.0:3100
ENV LUCKYPAY_DATABASE_URL=sqlite:///data/luckypay.db?mode=rwc

VOLUME ["/data"]
EXPOSE 3100
CMD ["luckypay"]
