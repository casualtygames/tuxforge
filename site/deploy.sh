#!/usr/bin/env bash
# Publishes casualty.games/foreverforge on Cloudflare Pages.
#
# The page shows the latest release from Codeberg: its version, size, date,
# download link and notes. Run it after each release (release.sh does).
#
# Needs a Cloudflare API token with DNS edit and Zone read on casualty.games
# and Cloudflare Pages edit on the account, in CLOUDFLARE_API_TOKEN or the
# keyring:
#   secret-tool store --label="Cloudflare ForeverForge" service cloudflare.com purpose foreverforge
set -euo pipefail
cd "$(dirname "$0")/.."

die() { echo "site: $*" >&2; exit 1; }
zone_name=casualty.games
project=casualty-games
repo=casualty/forever-forge
ua="ForeverForge site (+https://codeberg.org/$repo)"
cf=https://api.cloudflare.com/client/v4

token=${CLOUDFLARE_API_TOKEN:-$(secret-tool lookup service cloudflare.com purpose foreverforge 2>/dev/null || true)}
[[ -n $token ]] || die "no Cloudflare token (set CLOUDFLARE_API_TOKEN or store one with secret-tool)"

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
# The token goes to curl in a file, so it never shows in the process list.
(umask 077; printf 'Authorization: Bearer %s\n' "$token" > "$work/auth")
api() { curl -fsS -H @"$work/auth" -H 'Content-Type: application/json' "$@"; }

zone=$(api "$cf/zones?name=$zone_name" | jq -r '.result[0].id // empty')
account=$(api "$cf/zones/$zone" | jq -r '.result.account.id // empty')
[[ -n $zone && -n $account ]] || die "the token can't see $zone_name"

# The latest release, as the app's self-update sees it.
curl -fsS -A "$ua" "https://codeberg.org/api/v1/repos/$repo/releases/latest" > "$work/release.json"

out=$work/dist
mkdir -p "$out/foreverforge/img"
cp site/site.css "$out/foreverforge/"
cp public/forge.png "$out/foreverforge/"
cp docs/screenshots/* "$out/foreverforge/img/"
# casualty.games itself has nothing else yet.
printf '/ /foreverforge/ 302\n' > "$out/_redirects"
python3 - "$work/release.json" site/foreverforge.html "$out/foreverforge/index.html" <<'EOF'
import html, json, re, sys
from datetime import datetime
release = json.load(open(sys.argv[1]))
app = next(a for a in release["assets"] if a["name"].endswith(".AppImage"))
def inline(text):
    text = html.escape(text, quote=False)
    text = re.sub(r"\*\*(.+?)\*\*", r"<b>\1</b>", text)
    text = re.sub(r"`(.+?)`", r"<code>\1</code>", text)
    return re.sub(r"\[(.+?)\]\((https?://[^)\s]+)\)", r'<a href="\2">\1</a>', text)
items = [l[2:] for l in release["body"].splitlines() if l.startswith("- ")]
notes = "<ul>" + "".join(f"<li>{inline(i)}</li>" for i in items) + "</ul>"
date = datetime.fromisoformat(release["published_at"]).strftime("%B %-d, %Y")
page = open(sys.argv[2]).read()
for key, value in {
    "VERSION": release["tag_name"].lstrip("v"),
    "DOWNLOAD": html.escape(app["browser_download_url"]),
    "SIZE": f'{app["size"] / 1048576:.0f} MB',
    "DATE": date,
    "NOTES": notes,
}.items():
    page = page.replace("{{" + key + "}}", value)
assert "{{" not in page, "unfilled placeholder"
open(sys.argv[3], "w").write(page)
EOF

# The Pages project, once.
if ! api "$cf/accounts/$account/pages/projects/$project" >/dev/null 2>&1; then
    api -X POST "$cf/accounts/$account/pages/projects" \
        -d "{\"name\":\"$project\",\"production_branch\":\"main\"}" >/dev/null
    echo "Created Pages project $project"
fi

CLOUDFLARE_API_TOKEN=$token CLOUDFLARE_ACCOUNT_ID=$account \
    bunx --bun wrangler@4 pages deploy "$out" --project-name "$project" --branch main --commit-dirty=true

# The domains, once: each is a Pages custom domain and a proxied CNAME.
for name in "$zone_name" "www.$zone_name"; do
    if ! api "$cf/accounts/$account/pages/projects/$project/domains/$name" >/dev/null 2>&1; then
        api -X POST "$cf/accounts/$account/pages/projects/$project/domains" -d "{\"name\":\"$name\"}" >/dev/null
        echo "Added $name to $project"
    fi
    if [[ -z $(api "$cf/zones/$zone/dns_records?name=$name&type=CNAME" | jq -r '.result[0].id // empty') ]]; then
        api -X POST "$cf/zones/$zone/dns_records" \
            -d "{\"type\":\"CNAME\",\"name\":\"$name\",\"content\":\"$project.pages.dev\",\"proxied\":true}" >/dev/null
        echo "Pointed $name at $project.pages.dev"
    fi
done
echo "Published https://$zone_name/foreverforge/"
