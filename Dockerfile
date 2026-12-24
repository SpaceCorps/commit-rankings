# mostactivedevs.com: the collector and judge (Rust), the site generator (Vite+) and Caddy.
FROM rust:1.97-slim-trixie AS rust
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY crates crates
RUN cargo build --release --locked -p rankings

FROM node:24-trixie-slim AS site
RUN corepack enable
WORKDIR /app/site
COPY site/package.json site/pnpm-lock.yaml ./
RUN pnpm install --frozen-lockfile
COPY site .
RUN pnpm exec vp build

FROM node:24-trixie-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates && rm -rf /var/lib/apt/lists/*
COPY --from=caddy:2 /usr/bin/caddy /usr/local/bin/caddy
COPY --from=rust /src/target/release/rankings /usr/local/bin/rankings
WORKDIR /app
COPY --from=site /app/site/build site/build
COPY site/scripts site/scripts
COPY site/public site/public
COPY site/deploy site/deploy
COPY site/package.json site/
RUN mkdir /data && chown -R node /data /srv
USER node
ENV XDG_CONFIG_HOME=/tmp XDG_DATA_HOME=/tmp
EXPOSE 8080
CMD ["sh", "/app/site/deploy/start.sh"]
