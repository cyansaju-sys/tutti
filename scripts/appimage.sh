#!/usr/bin/env bash
# Empaqueta Tutti para Linux x86_64 en `target/appimage/dist/`: el AppImage (con su propio Node y el puente),
# el `latest-linux.yml` con el que la app Electron anterior se actualiza a esta, y `install.sh`. No publica nada.
#
# Necesita `appimagetool` (en el PATH o en la variable APPIMAGETOOL) y `desktop-file-validate`.
# Para publicar hay que compilar en un Linux antiguo (Ubuntu 22.04, por ejemplo): lo compilado exige al menos
# la glibc del equipo donde se compila.
set -euo pipefail

NODE_VERSION="${NODE_VERSION:-24.22.1}"
TOOL="${APPIMAGETOOL:-appimagetool}"

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
WORK="$ROOT/target/appimage"
CACHE="$WORK/cache"
APPDIR="$WORK/Tutti.AppDir"
DIST="$WORK/dist"
VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' "$ROOT/Cargo.toml" | head -n 1)"
NAME="Tutti-$VERSION-x86_64.AppImage"
NODE="node-v$NODE_VERSION-linux-x64"

say() { printf '==> %s\n' "$*"; }
fail() { printf 'error: %s\n' "$*" >&2; exit 1; }
[ "$(uname -sm)" = "Linux x86_64" ] || fail "solo en Linux x86_64"
command -v "$TOOL" >/dev/null 2>&1 || fail "falta appimagetool (https://github.com/AppImage/appimagetool/releases)"
command -v desktop-file-validate >/dev/null 2>&1 || fail "falta desktop-file-validate (paquete desktop-file-utils)"

mkdir -p "$CACHE"
rm -rf "$APPDIR" "$DIST"
mkdir -p "$APPDIR/usr/bin/bridge" "$DIST"

say "Compilando $VERSION"
cargo build --release --locked --manifest-path "$ROOT/Cargo.toml"

say "Node $NODE_VERSION"
if [ ! -x "$CACHE/$NODE/bin/node" ]; then
  curl -fsSL "https://nodejs.org/dist/v$NODE_VERSION/$NODE.tar.xz" -o "$CACHE/$NODE.tar.xz"
  curl -fsSL "https://nodejs.org/dist/v$NODE_VERSION/SHASUMS256.txt" -o "$CACHE/SHASUMS256.txt"
  (cd "$CACHE" && grep " $NODE.tar.xz\$" SHASUMS256.txt | sha256sum -c -)
  tar -xJf "$CACHE/$NODE.tar.xz" -C "$CACHE"
fi

say "Montando la carpeta de la app"
install -m 755 "$ROOT/target/release/tutti" "$APPDIR/usr/bin/tutti"
install -m 755 "$CACHE/$NODE/bin/node" "$APPDIR/usr/bin/node"
cp "$CACHE/$NODE/LICENSE" "$APPDIR/usr/bin/node.LICENSE"
cp "$ROOT/LICENSE" "$ROOT/NOTICE" "$APPDIR/usr/bin/"
cp "$ROOT"/bridge/*.mjs "$ROOT/bridge/package.json" "$ROOT/bridge/package-lock.json" "$APPDIR/usr/bin/bridge/"
(cd "$APPDIR/usr/bin/bridge" && PATH="$CACHE/$NODE/bin:$PATH" npm ci --omit=optional --omit=dev --no-audit --no-fund)

ln -s usr/bin/tutti "$APPDIR/AppRun"
cp "$ROOT/assets/logo.svg" "$APPDIR/tutti.svg"
cat > "$APPDIR/tutti.desktop" <<ENTRY
[Desktop Entry]
Type=Application
Name=Tutti
Comment=Panel para trabajar con varios agentes de programación
Exec=tutti
Icon=tutti
Terminal=false
Categories=Development;
StartupWMClass=tutti
X-AppImage-Version=$VERSION
ENTRY

say "Creando $NAME"
ARCH=x86_64 "$TOOL" --no-appstream "$APPDIR" "$DIST/$NAME"

# Lo que lee el actualizador de la app Electron.
SHA512="$(openssl dgst -sha512 -binary "$DIST/$NAME" | base64 -w0)"
SIZE="$(stat -c %s "$DIST/$NAME")"
cat > "$DIST/latest-linux.yml" <<YML
version: $VERSION
files:
  - url: $NAME
    sha512: $SHA512
    size: $SIZE
path: $NAME
sha512: $SHA512
releaseDate: '$(date -u +%Y-%m-%dT%H:%M:%S.000Z)'
YML
cp "$ROOT/install.sh" "$DIST/install.sh"

say "Listo en $DIST"
ls -lh "$DIST"
