# mostactivedevs.com: the collector and judge (Rust), the site generator (Vite+) and Caddy.
FROM rust:1.97-slim-trixie AS rust
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY src src
COPY tests tests
RUN cargo build --release --locked -p rankings

# The SpaceCorps design system, built from its public repository at a pinned commit, so no registry
# token is needed. Change design-system.ref to pick up library changes.
FROM node:24-trixie-slim AS design-system
RUN apt-get update && apt-get install -y --no-install-recommends git ca-certificates && rm -rf /var/lib/apt/lists/*
RUN corepack enable
# Patient with a slow registry; the store is cached, so a retried build resumes.
ENV pnpm_config_fetch_timeout=300000 pnpm_config_fetch_retries=6 pnpm_config_store_dir=/pnpm/store
WORKDIR /app/.design-system
COPY design-system.ref /tmp/
RUN git init --quiet . \
 && git fetch --quiet --depth 1 https://github.com/SpaceCorps/storybook.git "$(cat /tmp/design-system.ref)" \
 && git checkout --quiet FETCH_HEAD
RUN --mount=type=cache,target=/pnpm/store pnpm install --frozen-lockfile && pnpm exec vp pack

FROM node:24-trixie-slim AS site
RUN corepack enable
ENV pnpm_config_fetch_timeout=300000 pnpm_config_fetch_retries=6 pnpm_config_store_dir=/pnpm/store
WORKDIR /app/site
COPY --from=design-system /app/.design-system/package.json /app/.design-system/
COPY --from=design-system /app/.design-system/dist /app/.design-system/dist
COPY --from=design-system /app/.design-system/src/styles /app/.design-system/src/styles
COPY site/package.json site/pnpm-lock.yaml site/pnpm-workspace.yaml ./
RUN --mount=type=cache,target=/pnpm/store pnpm install --frozen-lockfile
COPY site .
RUN pnpm exec vp build --ssr && pnpm exec vp build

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
