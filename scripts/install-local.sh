#!/usr/bin/env bash
set -euo pipefail

REPO_DIR="$(cd "$(dirname "$0")/.." && pwd)"
cd "$REPO_DIR"

echo "[1/3] Building frontend production bundle..."
./scripts/env-hdd.sh npm run build

echo "[2/3] Compiling optimized release binary on HDD (with embedded custom-protocol assets)..."
./scripts/env-hdd.sh cargo build --offline --release --features custom-protocol --manifest-path src-tauri/Cargo.toml

TARGET_DIR="${CARGO_TARGET_DIR:-/mnt/hdd/home/mukti/.cache/rustgravity-build/target}"
if [ ! -f "$TARGET_DIR/release/rustgravity" ] && [ -f "$REPO_DIR/src-tauri/target/release/rustgravity" ]; then
  TARGET_DIR="$REPO_DIR/src-tauri/target"
fi

BIN_SRC="$TARGET_DIR/release/rustgravity"
if [ ! -f "$BIN_SRC" ]; then
  echo "Error: release binary not found at $BIN_SRC" >&2
  exit 1
fi

echo "[3/3] Installing launcher to ~/.local/bin/rustgravity..."
mkdir -p "$HOME/.local/bin" \
         "$HOME/.local/share/applications" \
         "$HOME/.local/share/icons/hicolor/256x256/apps"

install -m 0755 "$BIN_SRC" "$HOME/.local/bin/rustgravity"
if [ -x "$HOME/.gemini/bin/agy" ] && [ ! -e "$HOME/.local/bin/agy" ]; then
  ln -sf "$HOME/.gemini/bin/agy" "$HOME/.local/bin/agy"
fi
install -m 0644 "$REPO_DIR/src-tauri/icons/icon.png" \
  "$HOME/.local/share/icons/hicolor/256x256/apps/rustgravity.png"

cat > "$HOME/.local/share/applications/rustgravity.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=RustGravity
Comment=Unofficial lightweight desktop UI for Google Antigravity CLI (agy)
Exec=$HOME/.local/bin/rustgravity
Icon=rustgravity
Terminal=false
Categories=Development;Utility;
StartupWMClass=rustgravity
EOF

echo "Installed successfully: $HOME/.local/bin/rustgravity"

if [ -d "/mnt/hdd/home/mukti" ] && [ -w "/mnt/hdd/home/mukti" ] && [ "$HOME" != "/mnt/hdd/home/mukti" ]; then
  mkdir -p /mnt/hdd/home/mukti/.local/bin \
           /mnt/hdd/home/mukti/.local/share/applications \
           /mnt/hdd/home/mukti/.local/share/icons/hicolor/256x256/apps
  install -m 0755 "$BIN_SRC" /mnt/hdd/home/mukti/.local/bin/rustgravity
  install -m 0644 "$REPO_DIR/src-tauri/icons/icon.png" \
    /mnt/hdd/home/mukti/.local/share/icons/hicolor/256x256/apps/rustgravity.png
  cat > /mnt/hdd/home/mukti/.local/share/applications/rustgravity.desktop <<HDD_EOF
[Desktop Entry]
Type=Application
Name=RustGravity
Comment=Unofficial lightweight desktop UI for Google Antigravity CLI (agy)
Exec=/home/mukti/.local/bin/rustgravity
Icon=rustgravity
Terminal=false
Categories=Development;Utility;
StartupWMClass=rustgravity
HDD_EOF
  echo "Synced launcher onto HDD home: /mnt/hdd/home/mukti/.local/bin/rustgravity"
fi
