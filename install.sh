#!/usr/bin/env bash
# Registra Waypoint Explorer como una app instalada de verdad: copia el
# binario release a ~/.local/bin, un ícono a la ubicación estándar del
# tema de íconos, y un .desktop a ~/.local/share/applications — con eso
# aparece en el menú de aplicaciones de KDE (Kickoff), buscable por
# nombre, con su ícono propio, como cualquier otra app instalada.
#
# Instalación "per-user": no pide sudo ni toca nada fuera de tu carpeta de
# usuario. CachyOS es Arch y esto no es un paquete pacman — este es el
# camino real más simple para que quede "registrada en el sistema" sin
# depender de un gestor de paquetes que esta distro no usa.
#
# El id del .desktop (com.waypoint.explorer.desktop) y el nombre del ícono
# (waypoint-explorer) tienen que coincidir EXACTO con lo que espera
# core/src/default_app.rs (DESKTOP_ID) y app/src/app_icon.rs — si alguno
# de los dos cambia, hay que cambiar el otro también.
set -euo pipefail
cd "$(dirname "$0")"

BIN_SRC="target/release/waypoint-explorer"
if [[ ! -f "$BIN_SRC" ]]; then
  echo "No encontré '$BIN_SRC'."
  echo "Corré primero: ./build.sh"
  exit 1
fi

BIN_DEST="$HOME/.local/bin/waypoint-explorer"
DESKTOP_DEST="$HOME/.local/share/applications/com.waypoint.explorer.desktop"
ICON_THEME_DIR="$HOME/.local/share/icons/hicolor"

mkdir -p "$(dirname "$BIN_DEST")" "$(dirname "$DESKTOP_DEST")"
# rm primero, no "cp" directo sobre un binario que puede seguir corriendo
# ("Actualizar desde build…" o una copia instalada abierta ahora mismo):
# `cp` escribe/trunca el archivo EXISTENTE en el lugar, y eso falla con
# "Text file busy" (ETXTBSY) si el kernel lo tiene mapeado en ejecución.
# Borrando el nombre antes, el proceso viejo se queda con su propio inode
# (sigue corriendo sin problema) y "waypoint-explorer" queda libre para el
# binario nuevo — el próximo lanzamiento ya toma la versión actualizada.
rm -f "$BIN_DEST"
cp "$BIN_SRC" "$BIN_DEST"
chmod +x "$BIN_DEST"

for size in 32x32 128x128 256x256 512x512; do
  dest_dir="$ICON_THEME_DIR/$size/apps"
  mkdir -p "$dest_dir"
  cp "icons/$size.png" "$dest_dir/waypoint-explorer.png"
done

cat > "$DESKTOP_DEST" << EOF
[Desktop Entry]
Type=Application
Name=Waypoint Explorer
GenericName=Explorador de archivos
Comment=Explorador de archivos con notas, relaciones entre archivos y vista simple de Descargas
Keywords=explorador;archivos;carpetas;files;file manager;waypoint;
StartupWMClass=com.waypoint.explorer
Exec=$BIN_DEST %U
Icon=waypoint-explorer
Terminal=false
Categories=System;FileTools;Utility;
MimeType=inode/directory;
StartupNotify=true
EOF

# Renombre "Explorador" -> "Waypoint Explorer": se retiran los archivos con el
# nombre viejo (un proceso viejo que siga abierto conserva su binario en
# memoria, no se rompe) y la propia app migra datos, cachés, el predeterminado
# de carpetas y Meta+E (si estaban puestos en la versión vieja).
rm -f "$HOME/.local/bin/explorador-gtk" "$HOME/.local/share/applications/com.explorador.app.desktop"
for size in 32x32 128x128 256x256 512x512; do
  rm -f "$ICON_THEME_DIR/$size/apps/explorador-gtk.png"
done
if [[ -d "$HOME/.local/share/fonts/explorador" && ! -e "$HOME/.local/share/fonts/waypoint-explorer" ]]; then
  mv "$HOME/.local/share/fonts/explorador" "$HOME/.local/share/fonts/waypoint-explorer"
fi
"$BIN_DEST" --migrate-legacy || true

# Best-effort: el que no aplique a este entorno (KDE) simplemente no está
# instalado y no hace nada — no es un error real.
update-desktop-database "$HOME/.local/share/applications" 2>/dev/null || true
gtk-update-icon-cache "$ICON_THEME_DIR" 2>/dev/null || true
kbuildsycoca6 2>/dev/null || true

# Fuentes tipográficas de la UI (Archivo = texto, IBM Plex Mono = datos
# tabulares) — el CSS de la app las nombra pero casi ninguna distro las
# trae; sin ellas todo cae a la fuente genérica del sistema y se pierde el
# look pensado. Descarga no fatal: sin red (o si falla) la app sigue
# funcionando igual con el fallback de siempre.
FONT_DIR="$HOME/.local/share/fonts/waypoint-explorer"
mkdir -p "$FONT_DIR"
fetch_font() {
  local dest="$1" url="$2"
  if [[ -f "$dest" ]]; then return 0; fi
  curl -fsSL --max-time 30 -o "$dest" "$url" 2>/dev/null || {
    rm -f "$dest"; return 1; }
}
# URLs: repo google/fonts (oficial, raw estático).
fetch_font "$FONT_DIR/Archivo-VariableFont_wght.ttf" "https://raw.githubusercontent.com/google/fonts/main/ofl/archivo/Archivo%5Bwdth%2Cwght%5D.ttf" || true
fetch_font "$FONT_DIR/IBMPlexMono-Regular.ttf" "https://raw.githubusercontent.com/google/fonts/main/ofl/ibmplexmono/IBMPlexMono-Regular.ttf" || true
fetch_font "$FONT_DIR/IBMPlexMono-Medium.ttf" "https://raw.githubusercontent.com/google/fonts/main/ofl/ibmplexmono/IBMPlexMono-Medium.ttf" || true
if ls "$FONT_DIR"/*.ttf >/dev/null 2>&1; then
  fc-cache -f "$FONT_DIR" >/dev/null 2>&1 || true
  echo "Fuentes tipográficas instaladas en ~/.local/share/fonts/waypoint-explorer."
else
  echo "Aviso: no pude descargar las fuentes tipográficas (¿sin red?). La app"
  echo "funciona igual con la fuente del sistema; la próxima instalación lo reintenta."
fi

echo
echo "Instalado. 'Waypoint Explorer' debería aparecer en el menú de aplicaciones en unos"
echo "segundos (si no aparece de entrada, probá buscar de nuevo o cerrar sesión)."
echo
echo "  Binario:   $BIN_DEST"
echo "  Launcher:  $DESKTOP_DEST"
echo
echo "Para ponerlo como explorador predeterminado (Meta+E incluido): abrí la app,"
echo "botón ⚙ de la barra de título > Waypoint Explorer predeterminado."
echo
echo "Para desinstalar: ./uninstall.sh"
