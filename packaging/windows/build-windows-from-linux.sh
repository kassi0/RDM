#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$ROOT_DIR"

missing=()
command -v x86_64-w64-mingw32-gcc >/dev/null 2>&1 || missing+=("mingw64-gcc")
command -v makensis >/dev/null 2>&1 || missing+=("mingw64-nsis")

if (( ${#missing[@]} > 0 )); then
  echo "Ferramentas necessárias não encontradas: ${missing[*]}"
  echo "Instale no Fedora com:"
  echo "  sudo dnf install -y mingw64-gcc mingw64-nsis"
  exit 1
fi

if ! rustup target list --installed | grep -qx "x86_64-pc-windows-gnu"; then
  echo "==> Adicionando target Rust x86_64-pc-windows-gnu..."
  rustup target add x86_64-pc-windows-gnu
fi

echo "==> Compilando executável Windows (x86_64-pc-windows-gnu)..."
export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=x86_64-w64-mingw32-gcc
cargo build --release --target x86_64-pc-windows-gnu

mkdir -p "$ROOT_DIR/dist"
EXE_PATH="$ROOT_DIR/dist/remote-access-manager.exe"
cp -f "$ROOT_DIR/target/x86_64-pc-windows-gnu/release/remote-access-manager.exe" "$EXE_PATH"

echo "==> Gerando instalador Windows (.exe) via NSIS..."
makensis \
  -DSOURCE_EXE="$EXE_PATH" \
  -DSOURCE_ICON="$ROOT_DIR/packaging/assets/remote-access-manager.ico" \
  -DSOURCE_README="$ROOT_DIR/README.md" \
  -DOUT_FILE="$ROOT_DIR/dist/RemoteAccessManager-0.1.0-Setup.exe" \
  "$ROOT_DIR/packaging/windows/installer.nsi"

echo ""
echo "==> Arquivos Windows gerados em $ROOT_DIR/dist:"
ls -lh "$EXE_PATH" "$ROOT_DIR/dist/RemoteAccessManager-0.1.0-Setup.exe"
