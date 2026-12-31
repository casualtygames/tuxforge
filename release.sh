#!/usr/bin/env bash
# Builds, signs and publishes a TuxForge AppImage release on GitHub and
# downloads.casualty.games, where the app updates from.
#
#   bash release.sh 0.2.0 [notes.md]
#
# Release notes come from the notes file if given, else from the
# "## Unreleased" section of CHANGELOG.md (which then gets this version's
# heading, with a fresh empty Unreleased above it), else from the commits
# since the last release. Needs:
#   - the signing key at ~/.config/tuxforge-release/signing.pem
#     (or TUXFORGE_SIGNING_KEY); its public half is in selfupdate.rs
#   - a GitHub token for the repo with Contents read and write, in GITHUB_TOKEN
#     or stored with secret-tool (see github-release.sh)
set -euo pipefail
cd "$(dirname "$0")"

die() { echo "release: $*" >&2; exit 1; }
version=${1:-}
notes_file=${2:-}
[[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || die "usage: bash release.sh X.Y.Z [notes.md]"
key=${TUXFORGE_SIGNING_KEY:-$HOME/.config/tuxforge-release/signing.pem}
asset=TuxForge-$version-x86_64.AppImage

# Refuse before changing anything.
[[ -z $(git status --porcelain) ]] || die "commit or stash your changes first"
[[ $(git branch --show-current) == main ]] || die "release from main"
git rev-parse -q --verify "refs/tags/v$version" >/dev/null && die "tag v$version already exists"
current=$(sed -n 's/^version *= *"\(.*\)"/\1/p' src-tauri/Cargo.toml | head -1)
[[ $(printf '%s\n%s\n' "$current" "$version" | sort -V | tail -1) == "$version" && $current != "$version" ]] ||
    die "$version must be newer than $current"
[[ -r $key ]] || die "signing key not found at $key"
public=$(openssl pkey -in "$key" -pubout -outform DER | tail -c 32 | od -An -tx1 | tr -d ' \n')
grep -q "\"$public\"" src-tauri/src/selfupdate.rs ||
    die "signing key doesn't match PUBLIC_KEY in selfupdate.rs"
[[ -n ${GITHUB_TOKEN:-$(secret-tool lookup service github.com purpose tuxforge-release 2>/dev/null || true)} ]] ||
    die "no GitHub token (set GITHUB_TOKEN or store one with secret-tool)"
[[ -z $notes_file || -r $notes_file ]] || die "can't read $notes_file"

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

# The "## Unreleased" section of the changelog, without blank edge lines.
awk '/^## /{on = ($0 == "## Unreleased"); next} on' CHANGELOG.md 2>/dev/null |
    sed -e '/./,$!d' | tac | sed -e '/./,$!d' | tac > "$work/unreleased" || true
changelog=false
if [[ -n $notes_file ]]; then
    cp "$notes_file" "$work/notes"
elif [[ -s $work/unreleased ]]; then
    cp "$work/unreleased" "$work/notes"
    changelog=true
else
    echo "release: CHANGELOG.md has no Unreleased notes; using the commit list" >&2
    last=$(git describe --tags --abbrev=0 2>/dev/null || true)
    git log --no-merges --pretty='- %s' ${last:+"$last"..}HEAD > "$work/notes"
fi

echo "Releasing $current -> $version"
sed -i "s/^version *= *\"$current\"/version=\"$version\"/" src-tauri/Cargo.toml
sed -i "s/\"version\": \"$current\"/\"version\": \"$version\"/" src-tauri/tauri.conf.json
# The lockfile records the package version too; --locked builds need it to match.
awk -v v="$version" 'prev ~ /^name = "tuxforge"$/ && /^version = / { $0 = "version = \"" v "\"" } { print; prev = $0 }' \
    src-tauri/Cargo.lock > "$work/Cargo.lock" && cp "$work/Cargo.lock" src-tauri/Cargo.lock

if $changelog; then
    sed -i "0,/^## Unreleased$/s//## Unreleased\n\n## $version/" CHANGELOG.md
fi

bash build-linux.sh
built=src-tauri/target/release/bundle/appimage/TuxForge_${version}_amd64.AppImage
[[ -f $built ]] || die "build produced no AppImage at $built"
cp "$built" "$work/$asset"
sha=$(sha256sum "$work/$asset" | cut -d' ' -f1)
# Must match selfupdate::message exactly: no trailing newline. The format is
# from before the rename, so older installs can verify it too.
printf 'foreverforge %s %s' "$version" "$sha" > "$work/message"
openssl pkeyutl -sign -inkey "$key" -rawin -in "$work/message" -out "$work/$asset.sig"
openssl pkey -in "$key" -pubout -out "$work/public.pem"
openssl pkeyutl -verify -pubin -inkey "$work/public.pem" -rawin -in "$work/message" \
    -sigfile "$work/$asset.sig" >/dev/null || die "signature check failed"

git commit -qam "Release v$version"
git tag -a "v$version" -m "TuxForge $version"
git push -q origin main "v$version"

bash github-release.sh "$version" "$work/notes" "$work/$asset" "$work/$asset.sig" ||
    die "the GitHub release failed; rerun: bash github-release.sh $version <notes> <AppImage> <signature>"

# Failures from here on leave the release itself as it is.
warn() { echo "release: $*" >&2; }
# Every version is also kept on downloads.casualty.games (R2), where the app
# updates from and the website's download comes from.
bash site/downloads.sh "$version" "$work/$asset" "$work/$asset.sig" "$work/notes" ||
    warn "the R2 upload failed; run: bash site/downloads.sh $version <AppImage> <signature> <notes>"
# The website shows the latest release.
bash site/deploy.sh || warn "the website wasn't updated; run bash site/deploy.sh"
echo "Install it here with Gear Lever, or: bash install-user.sh"
