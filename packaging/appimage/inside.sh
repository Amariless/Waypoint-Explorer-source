#!/usr/bin/env bash
# Corre DENTRO del contenedor (lo llama build.sh).
set -euo pipefail
export CARGO_TARGET_DIR=/work/target
cd /src
cargo build --release --locked --manifest-path app/Cargo.toml
BIN=/work/target/release/waypoint-explorer
APPDIR=/work/AppDir
rm -rf "$APPDIR"; mkdir -p "$APPDIR/usr/bin" "$APPDIR/usr/lib" "$APPDIR/usr/share/glib-2.0/schemas"
cp "$BIN" "$APPDIR/usr/bin/"

# Librerias: todo lo que pide el binario, MENOS lo que tiene que venir del sistema (libc, graficos,
# Wayland, tipografias). libwayland-client NO va dentro: un cliente de Wayland viejo contra un
# compositor nuevo deja la ventana en negro.
EXCLUDE='^(linux-vdso|ld-linux|libc\.|libm\.|libdl|libpthread|librt|libresolv|libutil|libnsl|libcrypt\.|libanl|libBrokenLocale|libthread_db|libmvec|libGL\.|libGLX|libGLdispatch|libOpenGL|libEGL|libgbm|libdrm|libwayland-|libfontconfig|libfreetype|libharfbuzz|libz\.|libasound|libudev|libgpg-error|libxcb|libX11|libXau|libXdmcp|libstdc\+\+|libgcc_s)'
copy_deps() {
  ldd "$1" | awk '/=>/ {print $3}' | while read -r lib; do
    [ -f "$lib" ] || continue
    name="$(basename "$lib")"
    echo "$name" | grep -Eq "$EXCLUDE" && continue
    [ -e "$APPDIR/usr/lib/$name" ] || { cp -L "$lib" "$APPDIR/usr/lib/$name"; copy_deps "$lib"; }
  done
}
copy_deps "$BIN"

# Modulo dconf de GSettings (lee la configuracion del escritorio) y cargadores de imagenes (SVG: iconos).
mkdir -p "$APPDIR/usr/lib/gio/modules" "$APPDIR/usr/lib/gdk-pixbuf-2.0/loaders"
DCONF_MOD="$(find /opt/gtk -name libdconfsettings.so | head -1)"
cp "$DCONF_MOD" "$APPDIR/usr/lib/gio/modules/"; copy_deps "$DCONF_MOD"
PIXBUF_DIR="$(pkg-config --variable=gdk_pixbuf_moduledir gdk-pixbuf-2.0)"
cp "$PIXBUF_DIR"/*.so "$APPDIR/usr/lib/gdk-pixbuf-2.0/loaders/"
for m in "$APPDIR"/usr/lib/gdk-pixbuf-2.0/loaders/*.so; do copy_deps "$m"; done
command -v gdk-pixbuf-query-loaders >/dev/null || { apt-get update -qq && apt-get install -y -qq --no-install-recommends libgdk-pixbuf2.0-bin >/dev/null; }
QUERY="$(command -v gdk-pixbuf-query-loaders || ls /usr/lib/x86_64-linux-gnu/gdk-pixbuf-2.0/gdk-pixbuf-query-loaders)"
GDK_PIXBUF_MODULEDIR="$APPDIR/usr/lib/gdk-pixbuf-2.0/loaders" "$QUERY" > "$APPDIR/usr/lib/gdk-pixbuf-2.0/loaders.cache"
sed -i "s|$APPDIR|@APPDIR@|g" "$APPDIR/usr/lib/gdk-pixbuf-2.0/loaders.cache"

# libxml2 propio sin ICU en lugar del de Ubuntu (y fuera los libicu* que arrastraba).
rm -f "$APPDIR"/usr/lib/libicu*.so*
cp -L /opt/xml2/lib/libxml2.so.2 "$APPDIR/usr/lib/libxml2.so.2"

# Datos de GLib/GTK (esquemas de gsettings) y el icono/desktop.
cp /opt/gtk/share/glib-2.0/schemas/*.xml "$APPDIR/usr/share/glib-2.0/schemas/" 2>/dev/null || true
glib-compile-schemas "$APPDIR/usr/share/glib-2.0/schemas"
cp /src/icons/512x512.png "$APPDIR/waypoint-explorer.png"
cp /src/icons/512x512.png "$APPDIR/.DirIcon"
cp /src/packaging/com.waypoint.explorer.desktop "$APPDIR/com.waypoint.explorer.desktop"
cp /src/packaging/appimage/AppRun "$APPDIR/AppRun"; chmod +x "$APPDIR/AppRun"
# El binario tal cual (glibc 2.35, sin rutas propias): lo usan el tar.gz, el .deb y el .rpm de release.sh.
cp "$BIN" /out/waypoint-explorer
strip --strip-unneeded /out/waypoint-explorer 2>/dev/null || true
# Ni rutas de compilacion ni simbolos de depuracion dentro.
patchelf --set-rpath '$ORIGIN/../lib' "$APPDIR/usr/bin/waypoint-explorer"
strip --strip-unneeded "$APPDIR"/usr/lib/*.so* "$APPDIR/usr/bin/waypoint-explorer" 2>/dev/null || true

# appimagetool fijo en una version, con su suma: lo que se descarga tiene que ser exactamente lo revisado.
APPIMAGETOOL_VERSION=1.9.1
APPIMAGETOOL_SHA256=ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0
curl -fsSL -o /tmp/appimagetool "https://github.com/AppImage/appimagetool/releases/download/${APPIMAGETOOL_VERSION}/appimagetool-x86_64.AppImage"
echo "${APPIMAGETOOL_SHA256}  /tmp/appimagetool" | sha256sum -c -
chmod +x /tmp/appimagetool
# Runtime estatico de type2-runtime (version fija, con suma): no depende de libfuse2, que Fedora 45 y
# Ubuntu 26.04 ya no traen (un AppImage con el runtime viejo no abre ahi).
RUNTIME_VERSION=20251108
RUNTIME_SHA256=2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d
curl -fsSL -o /tmp/runtime-x86_64 "https://github.com/AppImage/type2-runtime/releases/download/${RUNTIME_VERSION}/runtime-x86_64"
echo "${RUNTIME_SHA256}  /tmp/runtime-x86_64" | sha256sum -c -
ARCH=x86_64 /tmp/appimagetool --appimage-extract-and-run --no-appstream --runtime-file /tmp/runtime-x86_64 "$APPDIR" /out/Waypoint-Explorer-x86_64.AppImage
cp -r "$APPDIR" /out/AppDir
# Que lo generado quede a nombre de quien lo pidio (no de root).
[ -n "${HOST_UID:-}" ] && chown -R "$HOST_UID:${HOST_GID:-$HOST_UID}" /out || true
