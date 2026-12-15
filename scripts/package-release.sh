#!/usr/bin/env bash
set -euo pipefail

REPO_DIR="$(cd "$(dirname "$0")/.." && pwd)"
cd "$REPO_DIR"

VERSION="0.1.2"
TARGET_DIR="${CARGO_TARGET_DIR:-/mnt/hdd/home/mukti/.cache/rustgravity-build/target}"
OUT_DIR="/mnt/hdd/home/mukti/.cache/rustgravity-build/release-assets"
if [ ! -d "/mnt/hdd/home/mukti" ]; then
  OUT_DIR="$REPO_DIR/dist-release"
fi

BIN_SRC="$TARGET_DIR/release/rustgravity"
if [ "${SKIP_BUILD:-0}" != "1" ] || [ ! -f "$BIN_SRC" ]; then
  ./scripts/env-hdd.sh npm run build
  ./scripts/env-hdd.sh cargo build --offline --release --features custom-protocol --manifest-path src-tauri/Cargo.toml
fi

rm -rf "$OUT_DIR"
mkdir -p "$OUT_DIR"

# 1. Build portable .tar.gz archive
STAGE_TAR="$OUT_DIR/rustgravity-${VERSION}-linux-x86_64"
mkdir -p "$STAGE_TAR"
install -m 0755 "$BIN_SRC" "$STAGE_TAR/rustgravity"
install -m 0644 "$REPO_DIR/src-tauri/icons/icon.png" "$STAGE_TAR/rustgravity.png"
install -m 0644 "$REPO_DIR/LICENSE" "$STAGE_TAR/LICENSE"
install -m 0644 "$REPO_DIR/README.md" "$STAGE_TAR/README.md"
tar -C "$OUT_DIR" -czf "$OUT_DIR/rustgravity-${VERSION}-linux-x86_64.tar.gz" "rustgravity-${VERSION}-linux-x86_64"
rm -rf "$STAGE_TAR"

# 2. Build Debian/Ubuntu/BANYUX .deb package
DEB_ROOT="$OUT_DIR/deb-root"
mkdir -p "$DEB_ROOT/DEBIAN" \
         "$DEB_ROOT/usr/bin" \
         "$DEB_ROOT/usr/share/applications" \
         "$DEB_ROOT/usr/share/icons/hicolor/256x256/apps" \
         "$DEB_ROOT/usr/share/doc/rustgravity"

install -m 0755 "$BIN_SRC" "$DEB_ROOT/usr/bin/rustgravity"
install -m 0644 "$REPO_DIR/src-tauri/icons/icon.png" \
  "$DEB_ROOT/usr/share/icons/hicolor/256x256/apps/rustgravity.png"
install -m 0644 "$REPO_DIR/README.md" "$DEB_ROOT/usr/share/doc/rustgravity/README.md"
install -m 0644 "$REPO_DIR/LICENSE" "$DEB_ROOT/usr/share/doc/rustgravity/copyright"

cat > "$DEB_ROOT/usr/share/applications/rustgravity.desktop" <<'EOF'
[Desktop Entry]
Type=Application
Name=RustGravity
Comment=Unofficial lightweight desktop UI for Google Antigravity CLI (agy)
Exec=/usr/bin/rustgravity
Icon=rustgravity
Terminal=false
Categories=Development;Utility;
StartupWMClass=rustgravity
EOF

INSTALLED_KB=$(du -sk "$DEB_ROOT/usr" | awk '{print $1}')
cat > "$DEB_ROOT/DEBIAN/control" <<EOF
Package: rustgravity
Version: ${VERSION}
Section: devel
Priority: optional
Architecture: amd64
Installed-Size: ${INSTALLED_KB}
Depends: libc6 (>= 2.38), libwebkit2gtk-4.1-0, libgtk-3-0
Maintainer: Mukti <support@mukutist.my.id>
Homepage: https://github.com/muktiaji13/rustgravity
Description: Unofficial lightweight desktop UI client for Google Antigravity CLI (agy)
 Built with Rust and Tauri v2 with an Antigravity 2.0 dark matte interface,
 frame-batched streaming, project management, and HDD-friendly local caching.
EOF

if command -v dpkg-deb >/dev/null 2>&1; then
  dpkg-deb --root-owner-group --build "$DEB_ROOT" "$OUT_DIR/rustgravity_${VERSION}_amd64.deb"
elif [ -x "/mnt/hdd/usr/bin/dpkg-deb" ]; then
  chroot_rel="${DEB_ROOT#/mnt/hdd}"
  out_rel="${OUT_DIR#/mnt/hdd}"
  sudo chroot /mnt/hdd dpkg-deb --root-owner-group --build "$chroot_rel" "${out_rel}/rustgravity_${VERSION}_amd64.deb"
  sudo chown "$(id -u):$(id -g)" "$OUT_DIR/rustgravity_${VERSION}_amd64.deb"
fi
rm -rf "$DEB_ROOT"

(
  cd "$OUT_DIR"
  sha256sum rustgravity* > SHA256SUMS.txt
)

ls -lh "$OUT_DIR"
