#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$ROOT_DIR"

VERSION="$(grep -E '^version\s*=' Cargo.toml | head -n 1 | sed -E 's/.*"([^"]+)".*/\1/')"
if [[ -z "$VERSION" ]]; then
  echo "Erro: não foi possível extrair a versão do Cargo.toml." >&2
  exit 1
fi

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
export CC_x86_64_pc_windows_gnu=x86_64-w64-mingw32-gcc
export AR_x86_64_pc_windows_gnu=x86_64-w64-mingw32-ar
cargo build --release --target x86_64-pc-windows-gnu

mkdir -p "$ROOT_DIR/dist"
EXE_PATH="$ROOT_DIR/dist/remote-access-manager.exe"
cp -f "$ROOT_DIR/target/x86_64-pc-windows-gnu/release/remote-access-manager.exe" "$EXE_PATH"

NSIS_ENV=()
NSIS_EXTRA_ARGS=()
if [[ ! -f /usr/share/nsis/Stubs/zlib-x86-unicode && -f /usr/share/nsis/Stubs/zlib-amd64-unicode ]]; then
  NSIS_TMP="$ROOT_DIR/target/nsis-amd64"
  rm -rf "$NSIS_TMP"
  mkdir -p "$NSIS_TMP/Stubs"
  for d in Bin Contrib Include Plugins; do
    [[ -e "/usr/share/nsis/$d" ]] && ln -s "/usr/share/nsis/$d" "$NSIS_TMP/$d"
  done
  for s in /usr/share/nsis/Stubs/*; do
    ln -s "$s" "$NSIS_TMP/Stubs/$(basename "$s")"
  done
  ln -s /usr/share/nsis/Stubs/zlib-amd64-unicode "$NSIS_TMP/Stubs/zlib-x86-unicode"
  NSIS_ENV=(env "NSISDIR=$NSIS_TMP")
  NSIS_EXTRA_ARGS=(-X"Target amd64-unicode")
fi

echo "==> Gerando instalador Windows (.exe) via NSIS..."
"${NSIS_ENV[@]}" makensis \
  "${NSIS_EXTRA_ARGS[@]}" \
  -DSOURCE_EXE="$EXE_PATH" \
  -DSOURCE_ICON="$ROOT_DIR/packaging/assets/remote-access-manager.ico" \
  -DSOURCE_README="$ROOT_DIR/README.md" \
  -DOUT_FILE="$ROOT_DIR/dist/RemoteAccessManager-${VERSION}-Setup.exe" \
  "$ROOT_DIR/packaging/windows/installer.nsi"

echo ""
echo "==> Arquivos Windows gerados em $ROOT_DIR/dist:"
ls -lh "$EXE_PATH" "$ROOT_DIR/dist/RemoteAccessManager-${VERSION}-Setup.exe"
