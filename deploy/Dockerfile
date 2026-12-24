# Everybody Paid: one image with the service and the app. Built on the machine that runs it (arm64 or
# amd64), from the repository root:  docker compose -f deploy/compose.yaml build
FROM node:24-bookworm-slim AS web
WORKDIR /src/app
COPY app/package.json app/package-lock.json ./
RUN npm ci --no-audit --no-fund
COPY app/ ./
RUN npm run build

FROM rust:1.99.1-slim-bookworm AS service
WORKDIR /src/service
COPY service/ ./
RUN cargo build --locked --release && mkdir -p /out/data /out/backup

# No shell, no package manager, no root (uid 65532).
FROM gcr.io/distroless/cc-debian12:nonroot
COPY --from=service /src/service/target/release/holdback /app/holdback
COPY --from=web /src/app/dist /app/web
COPY LICENSE NOTICE THIRD_PARTY_NOTICES.md /app/
COPY --from=service --chown=65532:65532 /out/data /data
COPY --from=service --chown=65532:65532 /out/backup /backup
ENV HOLDBACK_DATA=/data HOLDBACK_BACKUP=/backup HOLDBACK_APP=/app/web HOLDBACK_LISTEN=0.0.0.0:8787
WORKDIR /app
VOLUME ["/data", "/backup"]
EXPOSE 8787
HEALTHCHECK --interval=30s --timeout=6s --start-period=30s --retries=3 CMD ["/app/holdback", "health"]
ENTRYPOINT ["/app/holdback"]
CMD ["serve"]
