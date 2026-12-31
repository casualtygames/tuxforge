#!/usr/bin/env bash
# Installs the locally built AppImage for this user, with a menu entry.
# For releases from GitHub or the website, opening the .AppImage with Gear Lever does the
# same; use one or the other, or you'll get two menu entries.
set -euo pipefail
cd "$(dirname "$0")"
version=$(sed -n 's/^version *= *"\(.*\)"/\1/p' src-tauri/Cargo.toml | head -1)
built=src-tauri/target/release/bundle/appimage/TuxForge_${version}_amd64.AppImage
if [[ ! -f "$built" ]]; then
    echo "Build TuxForge first with bash build-linux.sh" >&2
    exit 1
fi
data=${XDG_DATA_HOME:-"$HOME/.local/share"}
app="$HOME/AppImages/TuxForge.AppImage"
launcher="$data/applications/io.tuxforge.desktop"
icon="$data/icons/hicolor/512x512/apps/io.tuxforge-flame.png"
tmp=$(mktemp -d)
trap 'rm -f "$tmp/io.tuxforge.desktop"; rmdir "$tmp"' EXIT
cat > "$tmp/io.tuxforge.desktop" <<ENTRY
[Desktop Entry]
Type=Application
Name=TuxForge
GenericName=WoW Forever Addon Manager
Comment=Manage World of Warcraft Forever addons and backups
Exec="$app"
Icon=io.tuxforge-flame
Terminal=false
Categories=Game;
Keywords=WoW;Warcraft;CurseForge;Addons;
ENTRY
if command -v desktop-file-validate >/dev/null; then
    desktop-file-validate "$tmp/io.tuxforge.desktop"
fi
install -Dm755 "$built" "$app"
install -Dm644 src-tauri/icons/forge.png "$icon"
install -Dm644 "$tmp/io.tuxforge.desktop" "$launcher"
cmp "$built" "$app"
# Menu entries and icons from the app's earlier names.
for old in "$data/applications/io.foreverforge.desktop" "$data/icons/hicolor/512x512/apps/io.foreverforge-flame.png" \
    "$data/applications/io.foreveranvil.desktop" "$data/icons/hicolor/512x512/apps/io.foreveranvil-flame.png"; do
    if [[ -f $old ]]; then
        rm "$old"
        echo "Removed the old $old"
    fi
done
# Earlier versions installed a plain binary here.
if [[ -f "$HOME/.local/bin/tuxforge" ]]; then
    rm "$HOME/.local/bin/tuxforge"
    echo "Removed the old $HOME/.local/bin/tuxforge"
fi
if command -v kbuildsycoca6 >/dev/null; then
    kbuildsycoca6 || echo "Sign out and back in to refresh the KDE menu." >&2
fi
echo "Installed $app ($version) and $launcher"
