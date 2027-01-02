#!/bin/bash
# Runs the addon's tests with Lua 5.1 in a container: bash run.sh
set -e
cd "$(dirname "$0")"
cp ../TuxForge.lua ../UI.lua .
trap 'rm -f TuxForge.lua UI.lua' EXIT
podman run --rm --security-opt label=disable -v "$PWD:/t:rw" -w /t docker.io/library/debian:bookworm bash -ec '
  apt-get update -qq >/dev/null; apt-get install -y -qq lua5.1 >/dev/null 2>&1
  luac5.1 -p TuxForge.lua UI.lua
  for t in *_test.lua; do echo "== $t"; lua5.1 "$t"; done'
