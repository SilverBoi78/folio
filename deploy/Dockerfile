ARG BINARY=source

FROM rust:1-alpine AS source
RUN apk add --no-cache musl-dev
WORKDIR /src
COPY . .
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/target \
    cargo build --release --locked -p folio-server \
    && mkdir /out && cp target/release/folio-server /out/folio-server

FROM scratch AS prebuilt
ARG TARGETARCH
COPY dist/folio-server-${TARGETARCH} /out/folio-server

FROM ${BINARY} AS binary

FROM alpine:3
RUN adduser -D -H -u 10001 folio && mkdir /data && chown folio:folio /data
COPY --from=binary --chmod=755 /out/folio-server /usr/local/bin/folio-server
USER folio
ENV FOLIO_DATA=/data \
    FOLIO_LISTEN=0.0.0.0:8080
VOLUME /data
EXPOSE 8080
HEALTHCHECK --interval=30s --timeout=3s --start-period=5s \
    CMD wget -qO /dev/null http://127.0.0.1:8080/api/v1/server || exit 1
ENTRYPOINT ["folio-server"]
CMD ["serve"]
