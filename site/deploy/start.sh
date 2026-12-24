#!/bin/sh
# One container: the collector and judge write data, the site is regenerated from it, Caddy serves it.
set -eu
export DATA_DIR="${DATA_DIR:-/data/collected}" EXPORT_DIR="${EXPORT_DIR:-/data/export}"
mkdir -p "$DATA_DIR" "$EXPORT_DIR"

generate() {
	next="/srv/build-$(date +%s)"
	if OUT_DIR="$next" node /app/site/scripts/gen.mjs; then
		ln -sfn "$next" /srv/current.new && mv -T /srv/current.new /srv/current
		# Keep the one being served; drop the rest.
		for old in /srv/build-*; do [ "$old" = "$next" ] || rm -rf "$old"; done
	else
		rm -rf "$next"
		return 1
	fi
}

# Publish what is already on the volume before serving.
rankings export
generate

if [ -n "${GITHUB_TOKEN:-}" ]; then
	rankings run &
else
	echo "GITHUB_TOKEN is not set, so nothing is collected" >&2
fi
# Every export writes locations.json last, so regenerate the pages when it changes. A timer of its own
# would run at the same moment as the export and publish the data from the time before.
index="$EXPORT_DIR/api/locations.json"
published="$(stat -c %Y "$index")"
(
	while sleep 15; do
		exported="$(stat -c %Y "$index")" || continue
		[ "$exported" != "$published" ] || continue
		if generate; then published="$exported"; fi
	done
) &
exec caddy run --config /app/site/deploy/Caddyfile --adapter caddyfile
