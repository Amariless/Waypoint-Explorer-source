#!/usr/bin/env bash
# Paquetes .deb y .rpm a partir del binario release ya compilado (target/release/waypoint-explorer).
# Uso: packaging/native/build.sh [carpeta-de-salida]     (por defecto: ./dist-native)
#
# - El .deb se arma a mano (ar + tar), sin dpkg en la maquina.
# - El .rpm se arma en un contenedor de Fedora con rpmbuild (necesita Docker; no instala nada aqui).
# Ambos instalan en /usr (el actualizador interno ve que lo gestiona el sistema y no se toca).
# Piden GTK 4.12 o mas nuevo y la glibc que pide el binario (2.35 si sale del contenedor de packaging/appimage).
set -euo pipefail
root="$(cd "$(dirname "$0")/../.." && pwd)"
out="$(realpath -m "${1:-$root/dist-native}")"
cd "$root"
BIN="${WAYPOINT_BIN:-target/release/waypoint-explorer}"
[ -x "$BIN" ] || { echo "Falta $BIN: compila antes con cargo build --release (o indica WAYPOINT_BIN)" >&2; exit 1; }
# glibc minima que pide ESTE binario (la del contenedor de packaging/appimage es la 2.35).
GLIBC_MIN=$(objdump -T "$BIN" | grep -o 'GLIBC_[0-9.]*' | sed 's/GLIBC_//' | sort -uV | tail -1)
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' app/Cargo.toml | head -1)
mkdir -p "$out"
TMP=$(mktemp -d); trap 'rm -rf "$TMP"' EXIT

# Arbol de archivos comun (lo que va a /usr).
ROOT="$TMP/root"
mkdir -p "$ROOT/usr/bin" "$ROOT/usr/share/applications" "$ROOT/usr/share/doc/waypoint-explorer"
cp "$BIN" "$ROOT/usr/bin/waypoint-explorer"; strip --strip-unneeded "$ROOT/usr/bin/waypoint-explorer"
chmod 755 "$ROOT/usr/bin/waypoint-explorer"
cp packaging/com.waypoint.explorer.desktop "$ROOT/usr/share/applications/"
for size in 32x32 128x128 256x256 512x512; do
  mkdir -p "$ROOT/usr/share/icons/hicolor/$size/apps"
  cp "icons/$size.png" "$ROOT/usr/share/icons/hicolor/$size/apps/waypoint-explorer.png"
done
cp LICENSE CREDITOS.md "$ROOT/usr/share/doc/waypoint-explorer/"
find "$ROOT" -type d -exec chmod 755 {} +; find "$ROOT" -type f ! -perm -u+x -exec chmod 644 {} +
SIZE_KB=$(du -sk "$ROOT" | cut -f1)

# ---- .deb ----
DEB="$TMP/deb"; mkdir -p "$DEB"
echo "2.0" > "$DEB/debian-binary"
cat > "$DEB/control" <<CTL
Package: waypoint-explorer
Version: $VERSION
Architecture: amd64
Maintainer: Waypoint Explorer <noreply@users.noreply.github.com>
Installed-Size: $SIZE_KB
Depends: libc6 (>= $GLIBC_MIN), libgtk-4-1 (>= 4.12), libglib2.0-0t64 | libglib2.0-0, libpango-1.0-0, libgdk-pixbuf-2.0-0, libcairo2, libgraphene-1.0-0, librsvg2-common
Recommends: p7zip-full | 7zip, plocate, poppler-utils, ffmpeg, git
Section: utils
Priority: optional
Homepage: https://github.com/Amariless/Waypoint-Explorer
Description: File manager with notes, file relations and a simple Downloads view
 Waypoint Explorer is a desktop file manager for Linux written in Rust with GTK 4.
 It follows the system theme, fonts and icons and works on Wayland and X11.
CTL
( cd "$ROOT" && find usr -type f -print0 | sort -z | xargs -0 md5sum ) > "$DEB/md5sums"
cat > "$DEB/postinst" <<'PI'
#!/bin/sh
set -e
if [ "$1" = configure ]; then
  command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database -q /usr/share/applications || true
  command -v gtk-update-icon-cache >/dev/null 2>&1 && gtk-update-icon-cache -q -t -f /usr/share/icons/hicolor || true
fi
exit 0
PI
cp "$DEB/postinst" "$DEB/postrm"; sed -i 's/configure/remove/' "$DEB/postrm"
chmod 755 "$DEB/postinst" "$DEB/postrm"
tar --owner=0 --group=0 --numeric-owner -C "$DEB" -czf "$DEB/control.tar.gz" ./control ./md5sums ./postinst ./postrm
tar --owner=0 --group=0 --numeric-owner -C "$ROOT" -czf "$DEB/data.tar.gz" .
DEB_NAME="waypoint-explorer_${VERSION}_amd64.deb"
rm -f "$out/$DEB_NAME"
( cd "$DEB" && ar rcs "$out/$DEB_NAME" debian-binary control.tar.gz data.tar.gz )

# ---- .rpm ----
RPMDIR="$TMP/rpm"; mkdir -p "$RPMDIR"
cat > "$RPMDIR/waypoint-explorer.spec" <<SPEC
Name: waypoint-explorer
Version: $VERSION
Release: 1
Summary: File manager with notes, file relations and a simple Downloads view
License: MIT
URL: https://github.com/Amariless/Waypoint-Explorer
BuildArch: x86_64
Requires: (gtk4 >= 4.12 or libgtk-4-1 >= 4.12)
# Fedora: los iconos SVG necesitan librsvg2. La condicion la limita a Fedora (en openSUSE no existe ese nombre).
Requires: (librsvg2 if gdk-pixbuf2)
Recommends: p7zip-plugins
Recommends: plocate
Recommends: poppler-utils
%global debug_package %{nil}
%global __strip /bin/true
%description
Waypoint Explorer is a desktop file manager for Linux written in Rust with GTK 4.
It follows the system theme, fonts and icons and works on Wayland and X11.
%install
mkdir -p %{buildroot}
cp -a /root-tree/usr %{buildroot}/usr
%files
/usr/bin/waypoint-explorer
/usr/share/applications/com.waypoint.explorer.desktop
/usr/share/icons/hicolor/*/apps/waypoint-explorer.png
%license /usr/share/doc/waypoint-explorer/LICENSE
%doc /usr/share/doc/waypoint-explorer/CREDITOS.md
%post
update-desktop-database -q /usr/share/applications >/dev/null 2>&1 || :
gtk-update-icon-cache -q -t -f /usr/share/icons/hicolor >/dev/null 2>&1 || :
SPEC
docker run --rm -v "$ROOT":/root-tree:ro -v "$RPMDIR":/spec -v "$out":/out fedora:42 bash -c \
  'dnf -y -q install rpm-build >/dev/null && rpmbuild -bb --define "_topdir /tmp/rpmtop" --define "_rpmdir /out" /spec/waypoint-explorer.spec >/dev/null && cp /out/x86_64/*.rpm /out/ && rm -rf /out/x86_64 && chown '"$(id -u)"':'"$(id -g)"' /out/*.rpm'
