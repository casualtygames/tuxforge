#!/usr/bin/env bash
# Puts the download counter (site/counter/worker.js) in front of
# downloads.casualty.games. Run it again after changing the worker.
#
# Needs the Cloudflare token site/deploy.sh uses, with Workers Scripts edit
# and D1 edit on the account and Workers Routes edit on casualty.games.
# The counter's hash key lives in the keyring (made on the first run):
#   service cloudflare.com purpose tuxforge-counter
set -euo pipefail
cd "$(dirname "$0")/.."

die() { echo "counter: $*" >&2; exit 1; }
zone_name=casualty.games
db=tuxforge-downloads
cf=https://api.cloudflare.com/client/v4

token=${CLOUDFLARE_API_TOKEN:-$(secret-tool lookup service cloudflare.com purpose tuxforge 2>/dev/null || true)}
[[ -n $token ]] || die "no Cloudflare token (set CLOUDFLARE_API_TOKEN or store one with secret-tool)"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
(umask 077; printf 'Authorization: Bearer %s\n' "$token" > "$work/auth")
api() { curl -fsS -H @"$work/auth" "$@"; }
zone=$(api "$cf/zones?name=$zone_name" | jq -r '.result[0].id // empty')
account=$(api "$cf/zones/$zone" | jq -r '.result.account.id // empty')
[[ -n $account ]] || die "the token can't see $zone_name"
wr() {
    CLOUDFLARE_API_TOKEN=$token CLOUDFLARE_ACCOUNT_ID=$account WRANGLER_HIDE_BANNER=true \
        bunx --bun wrangler@4 "$@"
}

id=$(wr d1 list --json | jq -r --arg n "$db" '.[] | select(.name == $n) | .uuid')
if [[ -z $id ]]; then
    wr d1 create "$db" >/dev/null
    id=$(wr d1 list --json | jq -r --arg n "$db" '.[] | select(.name == $n) | .uuid')
    [[ -n $id ]] || die "couldn't create the $db database"
    echo "Created D1 database $db"
fi
wr d1 execute "$db" --remote --command \
    "CREATE TABLE IF NOT EXISTS downloads (at TEXT, path TEXT, version TEXT, status INTEGER, range TEXT, country TEXT, asn INTEGER, org TEXT, ua TEXT, who TEXT)" >/dev/null

salt=$(secret-tool lookup service cloudflare.com purpose tuxforge-counter 2>/dev/null || true)
if [[ -z $salt ]]; then
    salt=$(openssl rand -hex 32)
    printf %s "$salt" | secret-tool store --label="TuxForge download counter" service cloudflare.com purpose tuxforge-counter
fi

cp site/counter/worker.js "$work/"
cat > "$work/wrangler.toml" <<TOML
name = "tuxforge-downloads"
main = "worker.js"
compatibility_date = "2026-12-01"
workers_dev = false
routes = [{ pattern = "downloads.$zone_name/*", zone_name = "$zone_name" }]

[[d1_databases]]
binding = "DB"
database_name = "$db"
database_id = "$id"
TOML
wr deploy --config "$work/wrangler.toml"
printf %s "$salt" | wr secret put SALT --config "$work/wrangler.toml" >/dev/null
# Past the free plan's daily request limit, downloads skip the counter
# instead of failing.
route=$(api "$cf/zones/$zone/workers/routes" | jq -r --arg p "downloads.$zone_name/*" '.result[] | select(.pattern == $p) | .id')
[[ -n $route ]] || die "the worker's route is missing"
api -X PUT -H 'Content-Type: application/json' "$cf/zones/$zone/workers/routes/$route" \
    -d "{\"pattern\":\"downloads.$zone_name/*\",\"script\":\"tuxforge-downloads\",\"request_limit_fail_open\":true}" >/dev/null
echo "Counting downloads on downloads.$zone_name"
