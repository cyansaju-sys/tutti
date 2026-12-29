#!/usr/bin/env bash
# Empaqueta Tutti para Windows x86_64 en `target/windows/dist/`: el instalador (con su propio Node y el puente) y
# el `latest.yml` con el que la app Electron anterior se actualiza a esta. No publica nada.
#
# Se ejecuta en Windows con Git Bash. Necesita NSIS (`makensis`, o MAKENSIS con su ruta) e ImageMagick (`magick`).
set -euo pipefail

NODE_VERSION="${NODE_VERSION:-24.22.1}"
MAKENSIS="${MAKENSIS:-makensis}"

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
WORK="$ROOT/target/windows"
CACHE="$WORK/cache"
APP="$WORK/app"
DIST="$WORK/dist"
VERSION="$(sed -n 's/^version = "\([^"]*\)".*/\1/p' "$ROOT/Cargo.toml" | head -n 1)"
NAME="Tutti-Setup-$VERSION.exe"
NODE="node-v$NODE_VERSION-win-x64"

say() { printf '==> %s\n' "$*"; }
fail() { printf 'error: %s\n' "$*" >&2; exit 1; }
command -v cygpath >/dev/null 2>&1 || fail "solo en Windows (Git Bash)"
command -v "$MAKENSIS" >/dev/null 2>&1 || fail "falta NSIS (makensis)"
command -v magick >/dev/null 2>&1 || fail "falta ImageMagick (magick)"

mkdir -p "$CACHE"
rm -rf "$APP" "$DIST"
mkdir -p "$APP/bin" "$APP/bridge" "$DIST"

say "Compilando $VERSION"
cargo build --release --locked --manifest-path "$ROOT/Cargo.toml"

say "Node $NODE_VERSION"
if [ ! -f "$CACHE/$NODE/node.exe" ]; then
  curl -fsSL "https://nodejs.org/dist/v$NODE_VERSION/$NODE.zip" -o "$CACHE/$NODE.zip"
  curl -fsSL "https://nodejs.org/dist/v$NODE_VERSION/SHASUMS256.txt" -o "$CACHE/SHASUMS256.txt"
  (cd "$CACHE" && tr -d '\r' < SHASUMS256.txt | grep " $NODE.zip\$" | sha256sum -c -)
  # Git Bash no trae `unzip`: `tar` de Windows (bsdtar) o PowerShell lo sustituyen.
  if command -v unzip >/dev/null 2>&1; then
    unzip -q -o "$CACHE/$NODE.zip" -d "$CACHE"
  elif command -v powershell.exe >/dev/null 2>&1; then
    powershell.exe -NoProfile -Command "Expand-Archive -Force -LiteralPath '$(cygpath -w "$CACHE/$NODE.zip")' -DestinationPath '$(cygpath -w "$CACHE")'"
  else
    "$(cygpath -u "${SYSTEMROOT:-C:\\Windows}")/System32/tar.exe" -xf "$(cygpath -w "$CACHE/$NODE.zip")" -C "$(cygpath -w "$CACHE")"
  fi
fi

say "Montando la carpeta de la app"
cp "$ROOT/target/release/tutti.exe" "$APP/"
cp "$CACHE/$NODE/node.exe" "$APP/"
cp "$CACHE/$NODE/LICENSE" "$APP/node.LICENSE"
cp "$ROOT/LICENSE" "$ROOT/NOTICE" "$APP/"
cp "$ROOT/resources/bin/tutti.cmd" "$APP/bin/"
cp "$ROOT"/bridge/*.mjs "$ROOT/bridge/package.json" "$ROOT/bridge/package-lock.json" "$APP/bridge/"
(cd "$APP/bridge" && PATH="$CACHE/$NODE:$PATH" "$CACHE/$NODE/npm.cmd" ci --omit=optional --omit=dev --no-audit --no-fund)
magick "$ROOT/resources/icon.png" -define icon:auto-resize=256,64,48,32,16 "$APP/tutti.ico"

say "Creando $NAME"
# Con `-D` y no `/D`: Git Bash tomaría `/D…` por una ruta.
"$MAKENSIS" -V2 "-DVERSION=$VERSION" "-DSOURCE=$(cygpath -w "$APP")" "-DOUTPUT=$(cygpath -w "$DIST/$NAME")" \
  "-DICON=$(cygpath -w "$APP/tutti.ico")" "$(cygpath -w "$ROOT/scripts/installer.nsi")"

# Lo que lee el actualizador de la app Electron.
SHA512="$(openssl dgst -sha512 -binary "$DIST/$NAME" | base64 -w0)"
SIZE="$(stat -c %s "$DIST/$NAME")"
cat > "$DIST/latest.yml" <<YML
version: $VERSION
files:
  - url: $NAME
    sha512: $SHA512
    size: $SIZE
path: $NAME
sha512: $SHA512
releaseDate: '$(date -u +%Y-%m-%dT%H:%M:%S.000Z)'
YML

say "Listo en $DIST"
ls -lh "$DIST"
