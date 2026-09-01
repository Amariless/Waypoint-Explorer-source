#!/usr/bin/env bash
# Registra el Explorador como una app instalada de verdad: copia el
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
# El id del .desktop (com.explorador.app.desktop) y el nombre del ícono
# (explorador-gtk) tienen que coincidir EXACTO con lo que espera
# core/src/default_app.rs (DESKTOP_ID) y app/src/app_icon.rs — si alguno
# de los dos cambia, hay que cambiar el otro también.
set -euo pipefail
cd "$(dirname "$0")"

BIN_SRC="target/release/explorador-gtk"
if [[ ! -f "$BIN_SRC" ]]; then
  echo "No encontré '$BIN_SRC'."
  echo "Corré primero: ./build.sh"
  exit 1
fi

BIN_DEST="$HOME/.local/bin/explorador-gtk"
DESKTOP_DEST="$HOME/.local/share/applications/com.explorador.app.desktop"
ICON_THEME_DIR="$HOME/.local/share/icons/hicolor"

mkdir -p "$(dirname "$BIN_DEST")" "$(dirname "$DESKTOP_DEST")"
cp "$BIN_SRC" "$BIN_DEST"
chmod +x "$BIN_DEST"

for size in 32x32 128x128 256x256 512x512; do
  dest_dir="$ICON_THEME_DIR/$size/apps"
  mkdir -p "$dest_dir"
  cp "icons/$size.png" "$dest_dir/explorador-gtk.png"
done

cat > "$DESKTOP_DEST" << EOF
[Desktop Entry]
Type=Application
Name=Explorador
GenericName=Explorador de archivos
Comment=Explorador de archivos con notas, relaciones entre archivos y vista simple de Descargas
Exec=$BIN_DEST %U
Icon=explorador-gtk
Terminal=false
Categories=System;FileTools;Utility;
MimeType=inode/directory;
StartupNotify=true
EOF

# Best-effort: el que no aplique a este entorno (KDE) simplemente no está
# instalado y no hace nada — no es un error real.
update-desktop-database "$HOME/.local/share/applications" 2>/dev/null || true
gtk-update-icon-cache "$ICON_THEME_DIR" 2>/dev/null || true
kbuildsycoca6 2>/dev/null || true

echo
echo "Instalado. 'Explorador' debería aparecer en el menú de aplicaciones en unos"
echo "segundos (si no aparece de entrada, probá buscar de nuevo o cerrar sesión)."
echo
echo "  Binario:   $BIN_DEST"
echo "  Launcher:  $DESKTOP_DEST"
echo
echo "Para ponerlo como explorador predeterminado (Meta+E incluido): abrí la app,"
echo "botón ⚙ de la barra de título > Explorador predeterminado."
echo
echo "Para desinstalar: ./uninstall.sh"
