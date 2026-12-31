#!/usr/bin/env bash
# Publishes a release on GitHub (thomasdye/forever-anvil) for an existing
# tag, with its notes and files. release.sh runs it for each release.
#
#   bash github-release.sh VERSION NOTES [FILE...]
#
# RELEASE_NAME sets the title (default "ForeverAnvil VERSION").
# A release that already exists keeps its notes; files it already has are
# skipped. Needs a fine-grained token for the repo with Contents read and
# write, in GITHUB_TOKEN or stored with
#   secret-tool store --label="ForeverAnvil GitHub releases" service github.com purpose foreveranvil-release
set -euo pipefail
cd "$(dirname "$0")"

die() { echo "github: $*" >&2; exit 1; }
(( $# >= 2 )) || die "usage: bash github-release.sh VERSION NOTES [FILE...]"
version=$1 notes=$2
shift 2
[[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || die "bad version $version"
[[ -r $notes ]] || die "can't read $notes"
for f in "$@"; do [[ -r $f ]] || die "can't read $f"; done
repo=thomasdye/forever-anvil
api=https://api.github.com/repos/$repo
token=${GITHUB_TOKEN:-$(secret-tool lookup service github.com purpose foreveranvil-release 2>/dev/null || true)}
[[ -n $token ]] || die "no GitHub token (set GITHUB_TOKEN or store one with secret-tool)"

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
# The token goes to curl in a file, so it never shows in the process list.
(umask 077; printf 'Authorization: Bearer %s\nAccept: application/vnd.github+json\nX-GitHub-Api-Version: 2022-11-28\n' "$token" > "$work/headers")
gh() { curl -fsS -H @"$work/headers" "$@"; }

if ! gh "$api/releases/tags/v$version" > "$work/release.json" 2>/dev/null; then
    body=$(jq -n --arg tag "v$version" --arg name "${RELEASE_NAME:-ForeverAnvil $version}" --rawfile notes "$notes" \
        '{tag_name: $tag, name: $name, body: $notes}')
    gh -H 'Content-Type: application/json' -d "$body" "$api/releases" > "$work/release.json" ||
        die "creating the release for v$version failed (is the tag pushed?)"
    echo "Created https://github.com/$repo/releases/tag/v$version"
fi
id=$(jq -r .id "$work/release.json")
[[ $id =~ ^[0-9]+$ ]] || die "no release id for v$version"
for f in "$@"; do
    name=$(basename "$f")
    if jq -e --arg n "$name" '.assets[] | select(.name == $n)' "$work/release.json" >/dev/null; then
        echo "v$version already has $name"
        continue
    fi
    gh -H 'Content-Type: application/octet-stream' --data-binary @"$f" \
        "https://uploads.github.com/repos/$repo/releases/$id/assets?name=$name" >/dev/null ||
        die "uploading $name to v$version failed"
    echo "Uploaded $name to v$version"
done
