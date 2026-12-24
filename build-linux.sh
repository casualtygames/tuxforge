#!/usr/bin/env bash
# Builds and tests ForeverForge in a disposable container, then packages it as
# an AppImage. Nothing is installed on the host. Outputs:
#   src-tauri/target/release/foreverforge                     (plain binary)
#   src-tauri/target/release/bundle/appimage/*.AppImage       (release file)
set -euo pipefail
cd "$(dirname "$0")"
bun run build
# The host's Bun (pinned in .prototools) runs Tauri's bundler in the container.
bun_bin=$(bun -e 'console.log(process.execPath)')
podman run --rm --security-opt label=disable \
    -v "$PWD:/work:rw" -v "$bun_bin:/usr/local/bin/bun:ro" \
    -w /work/src-tauri docker.io/library/rust:bookworm bash -ec '
  apt-get update
  apt-get install -y --no-install-recommends libwebkit2gtk-4.1-dev libgtk-3-dev librsvg2-dev libayatana-appindicator3-dev file xdg-utils
  cargo test --locked
  cd /work
  # linuxdeploy is itself an AppImage; the container has no FUSE.
  APPIMAGE_EXTRACT_AND_RUN=1 bun run tauri build --bundles appimage -- --locked
'
