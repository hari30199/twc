FROM rust:1-bookworm AS builder
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY crates crates
COPY migrations migrations
COPY benchmarks benchmarks
COPY tests tests
RUN cargo build --locked --release -p twc-api -p twc-worker --bins

FROM debian:bookworm-slim
COPY --from=builder /src/target/release/twc-api /src/target/release/twc-worker /usr/local/bin/
USER 65532:65532
ENV TWC_ADDR=0.0.0.0:8080
EXPOSE 8080
CMD ["twc-api"]
