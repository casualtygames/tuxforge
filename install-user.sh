#!/usr/bin/env bash
# Installs the locally built AppImage for this user, with a menu entry.
# For releases from Codeberg, opening the .AppImage with Gear Lever does the
# same; use one or the other, or you'll get two menu entries.
set -euo pipefail
cd "$(dirname "$0")"
version=$(sed -n 's/^version *= *"\(.*\)"/\1/p' src-tauri/Cargo.toml | head -1)
built=src-tauri/target/release/bundle/appimage/ForeverAnvil_${version}_amd64.AppImage
if [[ ! -f "$built" ]]; then
    echo "Build ForeverAnvil first with bash build-linux.sh" >&2
    exit 1
fi
data=${XDG_DATA_HOME:-"$HOME/.local/share"}
app="$HOME/AppImages/ForeverAnvil.AppImage"
launcher="$data/applications/io.foreveranvil.desktop"
icon="$data/icons/hicolor/512x512/apps/io.foreveranvil-flame.png"
tmp=$(mktemp -d)
trap 'rm -f "$tmp/io.foreveranvil.desktop"; rmdir "$tmp"' EXIT
cat > "$tmp/io.foreveranvil.desktop" <<ENTRY
[Desktop Entry]
Type=Application
Name=ForeverAnvil
GenericName=WoW Forever Addon Manager
Comment=Manage World of Warcraft Forever addons and backups
Exec="$app"
Icon=io.foreveranvil-flame
Terminal=false
Categories=Game;
Keywords=WoW;Warcraft;CurseForge;Addons;
ENTRY
if command -v desktop-file-validate >/dev/null; then
    desktop-file-validate "$tmp/io.foreveranvil.desktop"
fi
install -Dm755 "$built" "$app"
install -Dm644 src-tauri/icons/forge.png "$icon"
install -Dm644 "$tmp/io.foreveranvil.desktop" "$launcher"
cmp "$built" "$app"
# The menu entry and icon from before the rename.
for old in "$data/applications/io.foreverforge.desktop" "$data/icons/hicolor/512x512/apps/io.foreverforge-flame.png"; do
    if [[ -f $old ]]; then
        rm "$old"
        echo "Removed the old $old"
    fi
done
# Earlier versions installed a plain binary here.
if [[ -f "$HOME/.local/bin/foreveranvil" ]]; then
    rm "$HOME/.local/bin/foreveranvil"
    echo "Removed the old $HOME/.local/bin/foreveranvil"
fi
if command -v kbuildsycoca6 >/dev/null; then
    kbuildsycoca6 || echo "Sign out and back in to refresh the KDE menu." >&2
fi
echo "Installed $app ($version) and $launcher"
