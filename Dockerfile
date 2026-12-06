# Multi-stage Dockerfile for PoR (Path of Rust — PoE2 Engine, Discord Bot & Web UI)
FROM rust:1.85-slim-bookworm AS builder

WORKDIR /app
RUN apt-get update && apt-get install -y --no-install-recommends pkg-config ca-certificates && rm -rf /var/lib/apt/lists/*

COPY Cargo.toml ./
COPY crates ./crates

RUN cargo build --release --bin por --bin por-bot --bin por-web

FROM debian:bookworm-slim AS runtime

RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates && rm -rf /var/lib/apt/lists/*
WORKDIR /app

COPY --from=builder /app/target/release/por /usr/local/bin/por
COPY --from=builder /app/target/release/por-bot /usr/local/bin/por-bot
COPY --from=builder /app/target/release/por-web /usr/local/bin/por-web

ENV POR_DATA_DIR=/app/data_cache
ENV RUST_LOG=por_bot=info,por_data=info

ENV POR_WEB_ADDR=0.0.0.0:8080
EXPOSE 8080

# Sync PoB2 passive tree + RePoE data (incl. item art index) on first start if not mounted,
# then run the given binary (por-bot by default; `por-web` for the web UI).
ENTRYPOINT ["sh", "-c", "if [ ! -f \"$POR_DATA_DIR/tree.json\" ]; then por --data-dir \"$POR_DATA_DIR\" sync --tree-version 0_5 || true; fi; exec \"$@\"", "--"]
CMD ["por-bot"]
