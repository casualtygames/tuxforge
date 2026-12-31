#!/usr/bin/env bash
# Renders site/og/card.html to site/og.png (the image link previews show).
# Uses Playwright's headless Chromium.
set -euo pipefail
cd "$(dirname "$0")"
shell=$(ls -d ~/.cache/ms-playwright/chromium_headless_shell-*/*/chrome-headless-shell 2>/dev/null | sort -V | tail -1)
[[ -x $shell ]] || { echo "og: no headless Chromium; run: bunx playwright install chromium-headless-shell" >&2; exit 1; }
"$shell" --no-sandbox --disable-gpu --hide-scrollbars --allow-file-access-from-files \
    --window-size=1200,630 --screenshot="$PWD/../og.png" "file://$PWD/card.html" 2>/dev/null
echo "Rendered site/og.png"
