#!/usr/bin/env bash
# Publishes casualty.games/tuxforge on Cloudflare Pages.
#
# The page shows the latest release on downloads.casualty.games (R2): its
# version, size, date, download link and notes, from latest.json, which
# site/downloads.sh writes. casualty.games/tuxforge/download always leads
# to the newest AppImage. Run it after each release (release.sh does).
#
# Needs a Cloudflare API token with DNS edit and Zone read on casualty.games
# and Cloudflare Pages edit on the account, in CLOUDFLARE_API_TOKEN or the
# keyring:
#   secret-tool store --label="Cloudflare TuxForge" service cloudflare.com purpose tuxforge
set -euo pipefail
cd "$(dirname "$0")/.."

die() { echo "site: $*" >&2; exit 1; }
zone_name=casualty.games
project=casualty-games
ua="TuxForge site (+https://github.com/casualtygames/tuxforge)"
cf=https://api.cloudflare.com/client/v4

token=${CLOUDFLARE_API_TOKEN:-$(secret-tool lookup service cloudflare.com purpose tuxforge 2>/dev/null || true)}
[[ -n $token ]] || die "no Cloudflare token (set CLOUDFLARE_API_TOKEN or store one with secret-tool)"

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
# The token goes to curl in a file, so it never shows in the process list.
(umask 077; printf 'Authorization: Bearer %s\n' "$token" > "$work/auth")
api() { curl -fsS -H @"$work/auth" -H 'Content-Type: application/json' "$@"; }

zone=$(api "$cf/zones?name=$zone_name" | jq -r '.result[0].id // empty')
account=$(api "$cf/zones/$zone" | jq -r '.result.account.id // empty')
[[ -n $zone && -n $account ]] || die "the token can't see $zone_name"

# The latest release on R2, not a cached copy.
curl -fsS -H 'Cache-Control: no-cache' "https://downloads.casualty.games/tuxforge/latest.json?$(date +%s)" > "$work/release.json" ||
    die "no tuxforge/latest.json on downloads.casualty.games"

out=$work/dist
mkdir -p "$out/tuxforge/img"
cp site/site.css site/og.png "$out/tuxforge/"
cp public/forge.png "$out/tuxforge/"
cp docs/screenshots/* "$out/tuxforge/img/"
# casualty.games itself has nothing else yet. /tuxforge/download is a
# link to the newest AppImage that never changes.
{
    printf '/ /tuxforge/ 301\n'
    printf '/tuxforge/download %s 302\n' "$(jq -r .appimage "$work/release.json")"
    # The page's addresses under the app's earlier names keep working.
    printf '/foreverforge/download %s 302\n' "$(jq -r .appimage "$work/release.json")"
    printf '/foreveranvil/download %s 302\n' "$(jq -r .appimage "$work/release.json")"
    for old in foreverforge foreveranvil; do
        printf '/%s /tuxforge/ 301\n/%s/* /tuxforge/:splat 301\n' "$old" "$old"
    done
} > "$out/_redirects"
python3 - "$work/release.json" site/tuxforge.html "$out/tuxforge/index.html" site/site.css <<'EOF'
import hashlib, html, json, re, sys
from datetime import datetime
release = json.load(open(sys.argv[1]))
def inline(text):
    text = html.escape(text, quote=False)
    text = re.sub(r"\*\*(.+?)\*\*", r"<b>\1</b>", text)
    text = re.sub(r"`(.+?)`", r"<code>\1</code>", text)
    return re.sub(r"\[(.+?)\]\((https?://[^)\s]+)\)", r'<a href="\2">\1</a>', text)
items = [l[2:] for l in release["notes"].splitlines() if l.startswith("- ")]
notes = "<ul>" + "".join(f"<li>{inline(i)}</li>" for i in items) + "</ul>"
date = datetime.fromisoformat(release["date"].replace("Z", "+00:00")).strftime("%B %-d, %Y")
page = open(sys.argv[2]).read()
for key, value in {
    "VERSION": release["version"],
    "DOWNLOAD": "/tuxforge/download",
    "SIZE": f'{release["size"] / 1048576:.0f} MB',
    "DATE": date,
    "DATE_ISO": release["date"][:10],
    "DOWNLOAD_URL": html.escape(release["appimage"]),
    "NOTES": notes,
}.items():
    page = page.replace("{{" + key + "}}", value)
assert "{{" not in page, "unfilled placeholder"
# Browsers keep site.css for hours, but always fetch the page: a new
# stylesheet gets a new address, so the page never meets an old one.
css = hashlib.sha256(open(sys.argv[4], "rb").read()).hexdigest()[:12]
assert page.count('href="site.css"') == 1, "stylesheet link"
page = page.replace('href="site.css"', f'href="site.css?v={css}"')
open(sys.argv[3], "w").write(page)
EOF

# For search engines: everything may be crawled, and the sitemap lists the page.
printf 'User-agent: *\nAllow: /\n\nSitemap: https://%s/sitemap.xml\n' "$zone_name" > "$out/robots.txt"
cat > "$out/sitemap.xml" <<XML
<?xml version="1.0" encoding="UTF-8"?>
<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">
  <url>
    <loc>https://$zone_name/tuxforge/</loc>
    <lastmod>$(jq -r '.date[0:10]' "$work/release.json")</lastmod>
  </url>
</urlset>
XML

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
echo "Published https://$zone_name/tuxforge/"
