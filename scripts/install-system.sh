#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

echo "==> Installing system dependencies (requires sudo)..."
sudo apt-get update
sudo DEBIAN_FRONTEND=noninteractive apt-get install -y \
  build-essential curl libgtk-3-dev \
  libayatana-appindicator3-dev librsvg2-dev libssl-dev libx11-dev \
  libxfixes-dev patchelf pkg-config ydotool

if [[ -f "$HOME/.cargo/env" ]]; then
  # shellcheck disable=SC1091
  source "$HOME/.cargo/env"
fi

echo "==> Building ClipnPaste..."
"$ROOT/scripts/build-deb.sh"

DEB="$(find "$ROOT/src-tauri/target/release/bundle/deb" -maxdepth 1 -name '*.deb' -printf '%T@ %p\n' | sort -nr | head -1 | cut -d' ' -f2-)"
echo "==> Installing $DEB (requires sudo)..."
sudo dpkg -i "$DEB"
sudo apt-get install -f -y

echo ""
echo "ClipnPaste installed system-wide."
echo "  Run: clipnpaste"
echo "  Hotkeys: Super+V (clipboard), Super+Shift+S (screenshot), Super+; (emoji)"
echo ""
echo "If hotkeys conflict with Cinnamon, remove them in:"
echo "  System Settings -> Keyboard -> Shortcuts"
