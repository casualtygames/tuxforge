#!/usr/bin/env bash
# Builds, signs and publishes a ForeverAnvil AppImage release on Codeberg,
# GitHub and downloads.casualty.games, where the app updates from.
#
#   bash release.sh 0.2.0 [notes.md]
#
# Release notes come from the notes file if given, else from the
# "## Unreleased" section of CHANGELOG.md (which then gets this version's
# heading, with a fresh empty Unreleased above it), else from the commits
# since the last release. Needs:
#   - the signing key at ~/.config/foreveranvil-release/signing.pem
#     (or FOREVERANVIL_SIGNING_KEY); its public half is in selfupdate.rs
#   - a Codeberg token with write:repository, in CODEBERG_TOKEN or stored with
#     secret-tool store --label="ForeverAnvil releases" service codeberg.org purpose foreveranvil-release
set -euo pipefail
cd "$(dirname "$0")"

die() { echo "release: $*" >&2; exit 1; }
version=${1:-}
notes_file=${2:-}
[[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || die "usage: bash release.sh X.Y.Z [notes.md]"
repo=casualty/forever-anvil
api=https://codeberg.org/api/v1/repos/$repo
key=${FOREVERANVIL_SIGNING_KEY:-$HOME/.config/foreveranvil-release/signing.pem}
asset=ForeverAnvil-$version-x86_64.AppImage
# Installs from before the rename (1.7.2 and older) update from Codeberg's
# latest release, and look for this name there. The newest release carries
# a copy under it.
legacy=ForeverForge-$version-x86_64.AppImage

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
token=${CODEBERG_TOKEN:-$(secret-tool lookup service codeberg.org purpose foreveranvil-release 2>/dev/null || true)}
[[ -n $token ]] || die "no Codeberg token (set CODEBERG_TOKEN or store one with secret-tool)"
[[ -z $notes_file || -r $notes_file ]] || die "can't read $notes_file"

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
# The token goes to curl in a file, so it never shows in the process list.
(umask 077; printf 'Authorization: token %s\n' "$token" > "$work/auth")
curl -fsS -H @"$work/auth" "$api" >/dev/null || die "the token can't access $repo"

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
awk -v v="$version" 'prev ~ /^name = "foreveranvil"$/ && /^version = / { $0 = "version = \"" v "\"" } { print; prev = $0 }' \
    src-tauri/Cargo.lock > "$work/Cargo.lock" && cp "$work/Cargo.lock" src-tauri/Cargo.lock

if $changelog; then
    sed -i "0,/^## Unreleased$/s//## Unreleased\n\n## $version/" CHANGELOG.md
fi

bash build-linux.sh
built=src-tauri/target/release/bundle/appimage/ForeverAnvil_${version}_amd64.AppImage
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
git tag -a "v$version" -m "ForeverAnvil $version"
git push -q origin main "v$version"
# Mirror to GitHub when that remote is set up; a failure there only warns.
if git remote get-url github >/dev/null 2>&1; then
    git push -q github main "v$version" || echo "warning: pushing to GitHub failed" >&2
fi

body=$(jq -n --arg tag "v$version" --arg name "ForeverAnvil $version" --rawfile notes "$work/notes" \
    '{tag_name: $tag, name: $name, body: $notes}')
id=$(curl -fsS -H @"$work/auth" -H 'Content-Type: application/json' -d "$body" "$api/releases" | jq -r .id)
[[ $id =~ ^[0-9]+$ ]] || die "creating the release failed"
ln "$work/$asset" "$work/$legacy"
ln "$work/$asset.sig" "$work/$legacy.sig"
for f in "$asset" "$asset.sig" "$legacy" "$legacy.sig"; do
    curl -fsS -H @"$work/auth" -F "attachment=@$work/$f" "$api/releases/$id/assets?name=$f" >/dev/null ||
        die "uploading $f failed; finish the release at https://codeberg.org/$repo/releases"
done
echo "Published https://codeberg.org/$repo/releases/tag/v$version"

# Failures from here on leave the release itself as it is.
warn() { echo "release: $*" >&2; }
# GitHub hosts every release too.
bash github-release.sh "$version" "$work/notes" "$work/$asset" "$work/$asset.sig" ||
    warn "the GitHub release failed; run: bash github-release.sh $version <notes> <AppImage> <signature>"
# Every version is also kept on downloads.casualty.games (R2), where the
# website's download comes from.
bash site/downloads.sh "$version" "$work/$asset" "$work/$asset.sig" "$work/notes" ||
    warn "the R2 upload failed; run: bash site/downloads.sh $version <AppImage> <signature> <notes>"
# Codeberg's storage is limited: only the newest $codeberg_keep releases keep
# their files there. The app only ever updates to the latest one.
codeberg_keep=5
curl -fsS -H @"$work/auth" "$api/releases?limit=50" |
    jq -r '.[] | select(.assets | length > 0) | "\(.tag_name | ltrimstr("v")) \(.id)"' |
    sort -V -r | tail -n +$((codeberg_keep + 1)) | while read -r old id; do
        curl -fsS -H @"$work/auth" "$api/releases/$id" | jq -r '.assets[].id' | while read -r a; do
            curl -fsS -X DELETE -H @"$work/auth" "$api/releases/$id/assets/$a" || warn "couldn't remove a file of v$old"
        done
        echo "Removed the files of v$old from Codeberg (still on downloads.casualty.games)"
    done || warn "clearing old Codeberg files failed"
# Only the newest release needs the copy for older installs.
curl -fsS -H @"$work/auth" "$api/releases?limit=50" |
    jq -r --arg v "v$version" '.[] | select(.tag_name != $v) | .id as $r | .assets[]
        | select(.name | startswith("ForeverForge-")) | select(.name | test("^ForeverForge-1\\.[0-7]\\.") | not)
        | "\($r) \(.id) \(.name)"' |
    while read -r r a name; do
        curl -fsS -X DELETE -H @"$work/auth" "$api/releases/$r/assets/$a" && echo "Removed the older copy $name" ||
            warn "couldn't remove $name"
    done || warn "removing older copies failed"
# The website shows the latest release.
bash site/deploy.sh || warn "the website wasn't updated; run bash site/deploy.sh"
echo "Install it here with Gear Lever, or: bash install-user.sh"
