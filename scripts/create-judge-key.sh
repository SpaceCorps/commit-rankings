#!/usr/bin/env bash
# Creates the judge's virtual key on the SpaceCorps LiteLLM proxy and stores it in
# ~/.spacecorps-litellm/judge-key.txt. Run this yourself: it uses the master key. It never prints a key.
#
#   bash scripts/create-judge-key.sh https://<proxy address>
#
# JUDGE_BUDGET is the spend limit in USD per 30 days. The proxy refuses more than its own upper bound
# (upperbound_key_generate_params in litellm-proxy's config.yaml, 20 at the time of writing).
set -euo pipefail

BASE="${1:?give the proxy address}"
DIR="${SPACECORPS_LITELLM_DIR:-$HOME/.spacecorps-litellm}"
BUDGET="${JUDGE_BUDGET:-20}"
[ -s "$DIR/master-key.txt" ] || { echo "Needs master-key.txt in $DIR (litellm-proxy/scripts/set-secrets.sh)" >&2; exit 1; }

umask 077
curl -fsS -X POST "${BASE%/}/key/generate" \
  -H "Authorization: Bearer $(cat "$DIR/master-key.txt")" \
  -H "Content-Type: application/json" \
  -d "{\"key_alias\":\"mostactivedevs-judge\",\"models\":[\"claude-haiku-5-5\"],\"max_budget\":$BUDGET,\"budget_duration\":\"30d\",\"rpm_limit\":60,\"max_parallel_requests\":4}" |
  python3 -c 'import sys, json; open(sys.argv[1], "w").write(json.load(sys.stdin)["key"])' "$DIR/judge-key.txt"
echo "Key stored in $DIR/judge-key.txt. Set it as LITELLM_API_KEY on the site service."
