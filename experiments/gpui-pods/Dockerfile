FROM node:24-trixie-slim AS npm
WORKDIR /app
COPY package.json package-lock.json ./
RUN npm ci --no-audit --no-fund

FROM rust:1.100.1-trixie AS browser-tools
WORKDIR /app
RUN rustup target add wasm32-unknown-unknown
COPY --from=npm /usr/local/ /usr/local/
COPY scripts/ci-tool.mjs scripts/
RUN node scripts/ci-tool.mjs wasm-bindgen
COPY Cargo.toml Cargo.lock ./
COPY --from=npm /app/ ./
COPY crates crates
COPY src-tauri src-tauri
COPY policy/dependencies.json policy/dependencies.json

# Build the hosted binary against musl so the runtime needs no shared C libraries.
FROM rust:1.100.1-alpine AS workspace
WORKDIR /app

FROM workspace AS server-tools
RUN cargo install cargo-auditable --locked --version '=0.7.8'
COPY Cargo.toml Cargo.lock ./
COPY crates crates
COPY src-tauri src-tauri

FROM gcr.io/distroless/static-debian13:nonroot@sha256:8ce6dd87e9823c5b48dcfb2c8604714ccb351ce59607327bcc4957448da279b5 AS upstream

# Keep the six media-types files in intermediate layers only. A whiteout
# in the final image would still distribute the original package.
FROM workspace AS filtered
COPY --from=upstream / /runtime/
RUN cd /runtime && rm etc/mime.types usr/share/bug/media-types/presubj \
    usr/share/doc/media-types/changelog.gz usr/share/doc/media-types/copyright \
    var/lib/dpkg/status.d/media-types var/lib/dpkg/status.d/media-types.md5sums \
    && rmdir usr/share/bug/media-types usr/share/bug usr/share/doc/media-types

# Local development only. Build from the repository root.
FROM browser-tools AS gpui-web
COPY scripts/build-gpui.mjs scripts/
COPY vite.config.runtime.ts tsconfig.json LICENSE ./
COPY src/host.ts src/webTransport.ts src/stream.ts src/volumeWeb.ts src/volumeInfo.ts src/timestamp.ts src/port-side.svg src/
COPY experiments/gpui-pods experiments/gpui-pods
ENV PATH="/app/target/tools/bin:${PATH}"
RUN npm run build:gpui -- web --full

FROM server-tools AS gpui-server
COPY --from=gpui-web /app/dist/gpui dist/gpui
RUN cargo auditable build --locked --release -p kubecmdr-server --bin kubecmdr-server --features gpui-only

FROM scratch AS gpui-preview
COPY --from=filtered /runtime/ /
ENV SSL_CERT_FILE=/etc/ssl/certs/ca-certificates.crt
WORKDIR /home/nonroot
COPY --from=gpui-server /app/target/release/kubecmdr-server /kubecmdr-server
USER 65532:65532
EXPOSE 8080
ENTRYPOINT ["/kubecmdr-server", "hosted", "--config", "/etc/kubecmdr/hosted.toml"]
