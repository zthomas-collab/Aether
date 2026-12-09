FROM rust:1.100.1-slim-bookworm AS build
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY core-rust/ core-rust/
COPY relay-server/ relay-server/
RUN cargo build --locked --release -p mulenet-relay

FROM debian:bookworm-slim
COPY --from=build /src/target/release/mulenet-relay /usr/local/bin/mulenet-relay
USER 65532:65532
EXPOSE 3000
ENTRYPOINT ["/usr/local/bin/mulenet-relay"]
