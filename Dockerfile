# syntax=docker/dockerfile:1

# --- The web app
FROM node:22-slim@sha256:c88745c2d38bc82ba20d2bdfdb18423b1d2b8968dbcfc6dbae140044ed14b31e AS frontend
WORKDIR /frontend
COPY frontend/package.json frontend/package-lock.json ./
RUN npm ci
COPY frontend/ ./
RUN npm run build

# --- The program. Raise this version together with rust-toolchain.toml.
FROM rust:1.101-slim@sha256:80ef3a39857119e38e07dec5b547e64e0834a0454a94786fd3b4addf82d18f97 AS backend
# The NUC builds this beside the live app, so leave it some room.
ARG CARGO_BUILD_JOBS=2
ENV CARGO_BUILD_JOBS=$CARGO_BUILD_JOBS SQLX_OFFLINE=true
WORKDIR /build
# The crates in a layer of their own, built around an empty program: they take minutes and seldom
# change. rust-toolchain.toml stays out, or rustup would fetch a second toolchain.
COPY Cargo.toml Cargo.lock ./
RUN mkdir -p backend/src \
    && touch backend/src/lib.rs \
    && echo 'fn main() {}' | tee build.rs > backend/src/main.rs \
    && cargo build --release --locked --bin darkroom
COPY build.rs ./
COPY .sqlx ./.sqlx
COPY backend/ ./backend/
# Cargo goes by dates, and these files may be older than the empty ones they replace.
RUN touch build.rs backend/src/lib.rs backend/src/main.rs \
    && cargo build --release --locked --bin darkroom

# --- What runs
FROM debian:stable-slim@sha256:09afc6087a444deec19abd798c3329eb75ced50e45e37455e4fe638ef4bc84db
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --system --uid 1000 darkroom
COPY --from=backend /build/target/release/darkroom /usr/local/bin/
COPY --from=frontend /frontend/dist /srv/frontend/dist
ENV FRONTEND_DIST=/srv/frontend/dist
WORKDIR /srv
USER darkroom
EXPOSE 8000
# Not an ENTRYPOINT: the deploy script also runs `darkroom migrate --to N` in this image.
CMD ["darkroom", "serve"]
