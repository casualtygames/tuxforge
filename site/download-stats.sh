#!/usr/bin/env bash
# Shows how often TuxForge has been downloaded, from the counter that
# site/counter.sh puts in front of downloads.casualty.games. Your own
# downloads (from the network you run this on) are left out.
#   bash site/download-stats.sh          totals and the last 25
#   bash site/download-stats.sh 100      totals and the last 100
set -euo pipefail
cd "$(dirname "$0")/.."

die() { echo "stats: $*" >&2; exit 1; }
recent=${1:-25}
[[ $recent =~ ^[0-9]+$ ]] || die "usage: bash site/download-stats.sh [how many recent]"
zone_name=casualty.games
cf=https://api.cloudflare.com/client/v4

token=${CLOUDFLARE_API_TOKEN:-$(secret-tool lookup service cloudflare.com purpose tuxforge 2>/dev/null || true)}
[[ -n $token ]] || die "no Cloudflare token (set CLOUDFLARE_API_TOKEN or store one with secret-tool)"
salt=$(secret-tool lookup service cloudflare.com purpose tuxforge-counter 2>/dev/null || true)
[[ -n $salt ]] || die "no counter key in the keyring; run site/counter.sh first"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
(umask 077; printf 'Authorization: Bearer %s\n' "$token" > "$work/auth"; printf %s "$salt" > "$work/salt")
api() { curl -fsS -H @"$work/auth" "$@"; }
zone=$(api "$cf/zones?name=$zone_name" | jq -r '.result[0].id // empty')
account=$(api "$cf/zones/$zone" | jq -r '.result.account.id // empty')
[[ -n $account ]] || die "the token can't see $zone_name"

CLOUDFLARE_API_TOKEN=$token CLOUDFLARE_ACCOUNT_ID=$account WRANGLER_HIDE_BANNER=true \
    bunx --bun wrangler@4 d1 execute tuxforge-downloads --remote --json \
    --command "SELECT at, version, status, range, country, asn, org, ua, who FROM downloads ORDER BY at" > "$work/rows.json"
# Where you are now, so your own downloads can be told apart.
{ curl -4 -fsS https://cloudflare.com/cdn-cgi/trace || true; curl -6 -fsS https://cloudflare.com/cdn-cgi/trace || true; } 2>/dev/null |
    sed -n 's/^ip=//p' > "$work/me"

python3 - "$work/rows.json" "$work/salt" "$work/me" "$recent" <<'EOF'
import hashlib, hmac, ipaddress, json, re, sys
from collections import defaultdict

rows = json.load(open(sys.argv[1]))[0]["results"]
salt = open(sys.argv[2]).read().encode()
recent = int(sys.argv[4])

def network(ip):  # as worker.js does it
    a = ipaddress.ip_address(ip)
    if a.version == 4:
        return str(a)
    return ":".join(format(int(p, 16), "x") for p in a.exploded.split(":")[:4])
me = {hmac.new(salt, network(ip).encode(), hashlib.sha256).hexdigest()[:16]
      for ip in open(sys.argv[3]).read().split()}

# Data centres: crawlers, link checkers and scanners, not people.
HOSTING = {13335, 14061, 14618, 15169, 16276, 16509, 20473, 24940, 31898, 36352,
           37963, 45090, 45102, 63949, 132203, 135377, 396982, 8075, 8068, 16591}
BOT = re.compile(r"bot|crawl|spider|slurp|preview|scan|python|go-http|headless|curl|wget", re.I)

def kind(r):
    if r["who"] in me:
        return "you"
    if not r["ua"]:
        return "in-app update"
    if BOT.search(r["ua"]) or (r["asn"] or 0) in HOSTING:
        return "bot or server"
    return "person"

for r in rows:
    r["kind"] = kind(r)

# Pieces of one download (range requests) from one place count once a day.
seen, total = set(), defaultdict(lambda: defaultdict(int))
for r in rows:
    key = (r["version"], r["who"] or r["at"], r["at"][:10], r["kind"])
    if key not in seen:
        seen.add(key)
        total[r["version"]][r["kind"]] += 1

def ver(v): return tuple(map(int, v.split(".")))
cols = ["person", "in-app update", "bot or server", "you"]
print(f"{'version':<10}" + "".join(f"{c:>16}" for c in cols))
for v in sorted(total, key=ver, reverse=True):
    print(f"{v:<10}" + "".join(f"{total[v][c]:>16}" for c in cols))
if not total:
    print("(no downloads counted yet)")
print(f"\n{sum(t['person'] for t in total.values())} downloads by people, "
      f"{sum(t['in-app update'] for t in total.values())} in-app updates, since {rows[0]['at'][:10] if rows else 'now'}")

shown = [r for r in rows if r["kind"] != "you"][-recent:]
if shown:
    print(f"\nLast {len(shown)} (not counting you):")
    for r in shown:
        part = f" {r['range']}" if r["range"] else ""
        who = r["org"] or ""
        ua = re.sub(r"\s+", " ", r["ua"] or "TuxForge")[:60]
        print(f"  {r['at'][:16].replace('T', ' ')}  {r['version']:<7} {r['country'] or '--'}  {r['kind']:<14} {who[:28]:<28} {ua}{part}")
EOF
