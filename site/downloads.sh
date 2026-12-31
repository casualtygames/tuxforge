#!/usr/bin/env bash
# Uploads a release to the R2 bucket behind downloads.casualty.games, where
# every version is kept:
#   bash site/downloads.sh VERSION APPIMAGE SIGNATURE NOTES
# tuxforge/latest.json then names the newest version, for the website:
# { version, date, appimage, sig, size, sha256, notes }.
#
# Needs the Cloudflare token site/deploy.sh uses, with R2 edit on the account.
set -euo pipefail
cd "$(dirname "$0")/.."

die() { echo "downloads: $*" >&2; exit 1; }
(( $# == 4 )) || die "usage: bash site/downloads.sh VERSION APPIMAGE SIGNATURE NOTES"
version=$1 appimage=$2 sig=$3 notes=$4
[[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || die "bad version $version"
for f in "$appimage" "$sig" "$notes"; do [[ -r $f ]] || die "can't read $f"; done

bucket=tuxforge
prefix=tuxforge
host=https://downloads.casualty.games
zone_name=casualty.games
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
r2() {
    CLOUDFLARE_API_TOKEN=$token CLOUDFLARE_ACCOUNT_ID=$account WRANGLER_HIDE_BANNER=true \
        bunx --bun wrangler@4 r2 object "$@" --remote
}

name=TuxForge-$version-x86_64.AppImage
r2 put "$bucket/$prefix/$name" --file "$appimage" --content-type application/octet-stream >/dev/null
r2 put "$bucket/$prefix/$name.sig" --file "$sig" --content-type application/octet-stream >/dev/null
echo "Uploaded $name and its signature"

jq -n --arg version "$version" --arg date "$(date -u +%Y-%m-%dT%H:%M:%SZ)" \
    --arg appimage "$host/$prefix/$name" --arg sig "$host/$prefix/$name.sig" \
    --argjson size "$(stat -c %s "$appimage")" --arg sha256 "$(sha256sum "$appimage" | cut -d' ' -f1)" \
    --rawfile notes "$notes" \
    '{version: $version, date: $date, appimage: $appimage, sig: $sig, size: $size, sha256: $sha256, notes: $notes}' \
    > "$work/latest.json"
# Short cache, so the website sees a new release within a minute.
r2 put "$bucket/$prefix/latest.json" --file "$work/latest.json" \
    --content-type application/json --cache-control "max-age=60" >/dev/null
echo "Updated $host/$prefix/latest.json"
# Installs of 1.8.0, when the app was called ForeverAnvil, look here.
r2 put "$bucket/foreveranvil/latest.json" --file "$work/latest.json" \
    --content-type application/json --cache-control "max-age=60" >/dev/null
echo "Updated $host/foreveranvil/latest.json for 1.8.0 installs"

