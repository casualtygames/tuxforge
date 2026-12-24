#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
binary=src-tauri/target/release/foreverforge
if [[ ! -x "$binary" ]]; then
    echo "Build ForeverForge first with bash build-linux.sh" >&2
    exit 1
fi
data=${XDG_DATA_HOME:-"$HOME/.local/share"}
app="$HOME/.local/bin/foreverforge"
launcher="$data/applications/io.foreverforge.desktop"
icon="$data/icons/hicolor/512x512/apps/io.foreverforge-flame.png"
tmp=$(mktemp -d)
trap 'rm -f "$tmp/io.foreverforge.desktop"; rmdir "$tmp"' EXIT
cat > "$tmp/io.foreverforge.desktop" <<ENTRY
[Desktop Entry]
Type=Application
Name=ForeverForge
GenericName=WoW Forever Addon Manager
Comment=Manage World of Warcraft Forever addons and backups
Exec="$app"
Icon=io.foreverforge-flame
Terminal=false
Categories=Game;
Keywords=WoW;Warcraft;CurseForge;Addons;
ENTRY
if command -v desktop-file-validate >/dev/null; then
    desktop-file-validate "$tmp/io.foreverforge.desktop"
fi
install -Dm755 "$binary" "$app"
install -Dm644 src-tauri/icons/forge.png "$icon"
install -Dm644 "$tmp/io.foreverforge.desktop" "$launcher"
cmp "$binary" "$app"
if command -v kbuildsycoca6 >/dev/null; then
    kbuildsycoca6 || echo "Sign out and back in to refresh the KDE menu." >&2
fi
echo "Installed $app and $launcher"
