#!/usr/bin/env bash
# Installs the locally built AppImage for this user, with a menu entry.
# For releases from Codeberg, opening the .AppImage with Gear Lever does the
# same; use one or the other, or you'll get two menu entries.
set -euo pipefail
cd "$(dirname "$0")"
version=$(sed -n 's/^version *= *"\(.*\)"/\1/p' src-tauri/Cargo.toml | head -1)
built=src-tauri/target/release/bundle/appimage/ForeverForge_${version}_amd64.AppImage
if [[ ! -f "$built" ]]; then
    echo "Build ForeverForge first with bash build-linux.sh" >&2
    exit 1
fi
data=${XDG_DATA_HOME:-"$HOME/.local/share"}
app="$HOME/AppImages/ForeverForge.AppImage"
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
install -Dm755 "$built" "$app"
install -Dm644 src-tauri/icons/forge.png "$icon"
install -Dm644 "$tmp/io.foreverforge.desktop" "$launcher"
cmp "$built" "$app"
# Earlier versions installed a plain binary here.
if [[ -f "$HOME/.local/bin/foreverforge" ]]; then
    rm "$HOME/.local/bin/foreverforge"
    echo "Removed the old $HOME/.local/bin/foreverforge"
fi
if command -v kbuildsycoca6 >/dev/null; then
    kbuildsycoca6 || echo "Sign out and back in to refresh the KDE menu." >&2
fi
echo "Installed $app ($version) and $launcher"
