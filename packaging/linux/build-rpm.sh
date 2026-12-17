#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$ROOT_DIR"

echo "==> Compilando Remote Access Manager (--release)..."
cargo build --release

TOPDIR="$ROOT_DIR/target/rpmbuild"
rm -rf "$TOPDIR"
mkdir -p "$TOPDIR"/{BUILD,RPMS,SOURCES,SPECS,SRPMS} "$ROOT_DIR/dist"

cp "$ROOT_DIR/target/release/remote-access-manager" "$TOPDIR/SOURCES/remote-access-manager"
cp "$ROOT_DIR/packaging/linux/remote-access-manager.desktop" "$TOPDIR/SOURCES/"
cp "$ROOT_DIR/packaging/assets/remote-access-manager.svg" "$TOPDIR/SOURCES/"
cp "$ROOT_DIR/packaging/assets/remote-access-manager-48.png" "$TOPDIR/SOURCES/"
cp "$ROOT_DIR/packaging/assets/remote-access-manager-128.png" "$TOPDIR/SOURCES/"
cp "$ROOT_DIR/packaging/assets/remote-access-manager-256.png" "$TOPDIR/SOURCES/"
cp "$ROOT_DIR/README.md" "$TOPDIR/SOURCES/"
cp "$ROOT_DIR/packaging/linux/remote-access-manager.spec" "$TOPDIR/SPECS/"

echo "==> Empacotando .rpm..."
rpmbuild --define "_topdir $TOPDIR" -bb "$TOPDIR/SPECS/remote-access-manager.spec"

RPM_FILE="$(find "$TOPDIR/RPMS" -name '*.rpm' -type f | head -n 1)"
if [[ -z "$RPM_FILE" ]]; then
  echo "Erro: arquivo .rpm não gerado." >&2
  exit 1
fi

cp -f "$RPM_FILE" "$ROOT_DIR/dist/"
OUT_RPM="$ROOT_DIR/dist/$(basename "$RPM_FILE")"

echo ""
echo "==> Pacote RPM gerado com sucesso:"
echo "    $OUT_RPM"
echo ""
echo "==> Conteúdo do pacote:"
rpm -qp --list "$OUT_RPM"
echo ""
echo "==> Dependências do pacote:"
rpm -qp --requires "$OUT_RPM"
