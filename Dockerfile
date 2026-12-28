FROM oven/bun:1.5.0-slim AS web
WORKDIR /web
COPY web/package.json web/bun.lock ./
RUN bun install --frozen-lockfile
COPY web .
RUN bun run build

FROM rust:1.100.1-bookworm AS server
WORKDIR /short
COPY rust-toolchain.toml Cargo.toml Cargo.lock build.rs ./
# The dependencies alone, so that a change to the code does not build
# them again.
RUN mkdir src web && echo 'fn main() {}' > src/main.rs && touch src/lib.rs \
    && cargo build --release --locked && rm -r src
COPY src src
COPY migrations migrations
COPY --from=web /web/dist web/dist
# What --version says, such as 1.2.3.
ARG SHORT_VERSION=dev
ENV SHORT_VERSION=$SHORT_VERSION
RUN touch src/main.rs src/lib.rs && cargo build --release --locked && mkdir /data

FROM gcr.io/distroless/cc-debian12:nonroot
COPY --from=server /short/target/release/short /usr/local/bin/short
COPY --from=server --chown=nonroot:nonroot /data /data
ENV DATA_DIR=/data
VOLUME /data
EXPOSE 8080
ENTRYPOINT ["/usr/local/bin/short"]
