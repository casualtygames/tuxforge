#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
bun run build
podman run --rm --security-opt label=disable -v "$PWD:/work:rw" -w /work/src-tauri docker.io/library/rust:bookworm bash -ec '
  apt-get update
  apt-get install -y --no-install-recommends libwebkit2gtk-4.1-dev libgtk-3-dev librsvg2-dev
  cargo test --locked
  cargo build --locked --release --features custom-protocol
'
