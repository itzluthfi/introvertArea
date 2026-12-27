FROM rust:1.85-alpine AS builder
RUN apk add --no-cache musl-dev
WORKDIR /app
COPY Cargo.toml Cargo.lock* ./
COPY src ./src
COPY static ./static
RUN cargo build --release

FROM alpine:3.21
RUN apk add --no-cache ca-certificates
WORKDIR /app
COPY --from=builder /app/target/release/manhwaxanime-hub /usr/local/bin/manhwaxanime-hub
ENV PORT=3000
EXPOSE 3000
CMD ["manhwaxanime-hub"]
