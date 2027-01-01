# syntax=docker/dockerfile:1
# Same Debian release as the runtime stage, or the binary needs a newer glibc.
FROM rust:1.94.0-slim-bookworm AS chef
WORKDIR /usr/src
RUN cargo install cargo-chef --locked

FROM chef AS planner
COPY . .
RUN cargo chef prepare --recipe-path recipe.json

FROM chef AS builder
COPY --from=planner /usr/src/recipe.json recipe.json
# Dependencies only: this layer is reused until Cargo.toml or Cargo.lock changes.
RUN cargo chef cook --release --recipe-path recipe.json
COPY . .
ARG BUILD_SHA=dev
ENV BUILD_SHA=${BUILD_SHA}
RUN cargo build --release --bin thor-cli

FROM debian:bookworm-slim
WORKDIR /usr/app
COPY --from=builder /usr/src/assets assets
COPY --from=builder /usr/src/config config
COPY --from=builder /usr/src/target/release/thor-cli thor-cli
ENV LOCO_ENV=production
USER 10001:10001
EXPOSE 5150
ENTRYPOINT ["/usr/app/thor-cli"]
CMD ["start"]
