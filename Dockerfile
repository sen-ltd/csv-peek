# Build stage — compile a static Alpine binary.
FROM rust:1.85-alpine AS build
RUN apk add --no-cache musl-dev
WORKDIR /work

# Cache deps separately from sources. The dummy main.rs lets cargo download
# and compile dependencies from Cargo.toml without invalidating that layer
# whenever the real source changes.
COPY Cargo.toml Cargo.lock ./
RUN mkdir src && echo "fn main() {}" > src/main.rs && \
    cargo build --release --locked && \
    rm -rf src target/release/csv-peek* target/release/deps/csv_peek*

# Real sources.
COPY src/ ./src/
RUN cargo build --release --locked && \
    strip target/release/csv-peek

# Runtime stage — alpine:3.20 with the binary, non-root user.
FROM alpine:3.20
RUN adduser -D -u 10001 csvpeek
COPY --from=build /work/target/release/csv-peek /usr/local/bin/csv-peek
USER csvpeek
WORKDIR /data
ENTRYPOINT ["csv-peek"]
