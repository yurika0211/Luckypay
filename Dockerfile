FROM rust:1.89-bookworm AS builder

WORKDIR /app
COPY Cargo.toml Cargo.lock ./
COPY src ./src
RUN cargo build --release

FROM debian:bookworm-slim

RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/*

WORKDIR /app
COPY --from=builder /app/target/release/luckypay /usr/local/bin/luckypay

ENV LUCKYPAY_BIND=0.0.0.0:3100
ENV LUCKYPAY_DATABASE_URL=sqlite:///data/luckypay.db?mode=rwc

VOLUME ["/data"]
EXPOSE 3100
CMD ["luckypay"]
