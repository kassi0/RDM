#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$ROOT_DIR"

VERSION="$(grep -E '^version\s*=' Cargo.toml | head -n 1 | sed -E 's/.*"([^"]+)".*/\1/')"
if [[ -z "$VERSION" ]]; then
  echo "Erro: não foi possível extrair a versão do Cargo.toml." >&2
  exit 1
fi

HOST_ARCH="$(uname -m)"
case "$HOST_ARCH" in
  x86_64|amd64) DEB_ARCH="amd64" ;;
  aarch64|arm64) DEB_ARCH="arm64" ;;
  *) DEB_ARCH="$HOST_ARCH" ;;
esac

echo "==> Compilando Remote Access Manager (--release)..."
cargo build --release

TOPDIR="$ROOT_DIR/target/debbuild"
PKG_DIR="$TOPDIR/pkg"
rm -rf "$TOPDIR"
mkdir -p "$PKG_DIR/DEBIAN" \
  "$PKG_DIR/usr/bin" \
  "$PKG_DIR/usr/share/applications" \
  "$PKG_DIR/usr/share/icons/hicolor/scalable/apps" \
  "$PKG_DIR/usr/share/icons/hicolor/48x48/apps" \
  "$PKG_DIR/usr/share/icons/hicolor/128x128/apps" \
  "$PKG_DIR/usr/share/icons/hicolor/256x256/apps" \
  "$PKG_DIR/usr/share/pixmaps" \
  "$PKG_DIR/usr/share/doc/remote-access-manager" \
  "$ROOT_DIR/dist"

install -Dm755 "$ROOT_DIR/target/release/remote-access-manager" "$PKG_DIR/usr/bin/remote-access-manager"
install -Dm644 "$ROOT_DIR/packaging/linux/remote-access-manager.desktop" "$PKG_DIR/usr/share/applications/remote-access-manager.desktop"
install -Dm644 "$ROOT_DIR/packaging/assets/remote-access-manager.svg" "$PKG_DIR/usr/share/icons/hicolor/scalable/apps/remote-access-manager.svg"
install -Dm644 "$ROOT_DIR/packaging/assets/remote-access-manager-48.png" "$PKG_DIR/usr/share/icons/hicolor/48x48/apps/remote-access-manager.png"
install -Dm644 "$ROOT_DIR/packaging/assets/remote-access-manager-128.png" "$PKG_DIR/usr/share/icons/hicolor/128x128/apps/remote-access-manager.png"
install -Dm644 "$ROOT_DIR/packaging/assets/remote-access-manager-256.png" "$PKG_DIR/usr/share/icons/hicolor/256x256/apps/remote-access-manager.png"
install -Dm644 "$ROOT_DIR/packaging/assets/remote-access-manager-128.png" "$PKG_DIR/usr/share/pixmaps/remote-access-manager.png"
install -Dm644 "$ROOT_DIR/README.md" "$PKG_DIR/usr/share/doc/remote-access-manager/README.md"

INSTALLED_SIZE="$(du -sk "$PKG_DIR/usr" | awk '{print $1}')"

cat > "$PKG_DIR/DEBIAN/control" <<EOF
Package: remote-access-manager
Version: $VERSION
Section: net
Priority: optional
Architecture: $DEB_ARCH
Installed-Size: $INSTALLED_SIZE
Maintainer: Remote Access Manager Maintainers <dev@localhost>
Depends: libc6, libxkbcommon0, libfontconfig1, libwayland-client0, libx11-6, libegl1, libvulkan1
Recommends: freerdp3-x11 | freerdp2-x11, tigervnc-viewer, xdg-desktop-portal
Description: Gerenciador de conexoes remotas (RDP, SSH, SFTP, VNC) em Rust
 Remote Access Manager e um gerenciador nativo de conexoes remotas escrito em
 Rust com interface grafica iced. Suporta SSH (terminal embutido), SFTP
 (navegador de arquivos embutido), RDP e VNC, importacao do Devolutions RDM,
 cofre local separado e sincronizacao criptografada (Argon2id + AES-256-GCM)
 no Google Drive via login Gmail.
EOF

cat > "$PKG_DIR/DEBIAN/postinst" <<'EOF'
#!/bin/sh
set -e
if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database /usr/share/applications >/dev/null 2>&1 || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
  gtk-update-icon-cache -f -t /usr/share/icons/hicolor >/dev/null 2>&1 || true
fi
exit 0
EOF

cat > "$PKG_DIR/DEBIAN/postrm" <<'EOF'
#!/bin/sh
set -e
if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database /usr/share/applications >/dev/null 2>&1 || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
  gtk-update-icon-cache -f -t /usr/share/icons/hicolor >/dev/null 2>&1 || true
fi
exit 0
EOF

chmod 0755 "$PKG_DIR/DEBIAN/postinst" "$PKG_DIR/DEBIAN/postrm"

OUT_DEB="$ROOT_DIR/dist/remote-access-manager_${VERSION}_${DEB_ARCH}.deb"
rm -f "$OUT_DEB"

echo "==> Empacotando .deb..."
if command -v dpkg-deb >/dev/null 2>&1; then
  dpkg-deb --root-owner-group --build "$PKG_DIR" "$OUT_DEB"
else
  WORK_AR="$TOPDIR/arwork"
  mkdir -p "$WORK_AR"
  printf '2.0\n' > "$WORK_AR/debian-binary"
  (cd "$PKG_DIR/DEBIAN" && tar --owner=0 --group=0 -czf "$WORK_AR/control.tar.gz" .)
  (cd "$PKG_DIR" && tar --owner=0 --group=0 -cJf "$WORK_AR/data.tar.xz" usr)
  (cd "$WORK_AR" && ar rcs "$OUT_DEB" debian-binary control.tar.gz data.tar.xz)
fi

echo ""
echo "==> Pacote DEB gerado com sucesso:"
echo "    $OUT_DEB"
echo ""
if command -v dpkg-deb >/dev/null 2>&1; then
  dpkg-deb -I "$OUT_DEB"
  echo ""
  dpkg-deb -c "$OUT_DEB"
else
  ar t "$OUT_DEB"
fi
