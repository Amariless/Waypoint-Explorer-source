#!/bin/bash
# Prueba de punta a punta de «Sí, usar Waypoint» + Meta+E de la bienvenida, sin tocar nada del usuario:
# HOME y XDG_* temporales, bus de mensajes privado con un kglobalaccel de mentira, KWin virtual propio.
#   bash docs/banco-de-pruebas/predeterminado.sh [ruta-del-binario]     (por defecto target/release/waypoint-explorer)
# Comprueba: mimeapps.list con inode/directory -> com.waypoint.explorer.desktop, servicio D-Bus de
# FileManager1 del usuario, y que Meta+E pasa de Dolphin a Waypoint en el kglobalaccel de mentira.
set -u
B="$(cd "$(dirname "$0")" && pwd)"; REPO="$(cd "$B/../.." && pwd)"
BIN="$(realpath "${1:-$REPO/target/release/waypoint-explorer}")"
D=/tmp/claude-1000/e2e-default; fusermount3 -uz "$D/run/gvfs" "$D/run/doc" 2>/dev/null; rm -rf "$D"; mkdir -p "$D/home/.local/share/applications" "$D/home/.config" "$D/home/.cache" "$D/run"; chmod 700 "$D/run"
VI=/tmp/claude-1000/vinput/vinput
[ -x "$VI" ] || { echo "falta $VI (ver docs/banco-de-pruebas/LEEME.md)"; exit 2; }
export HOME="$D/home" XDG_DATA_HOME="$D/home/.local/share" XDG_CONFIG_HOME="$D/home/.config" XDG_CACHE_HOME="$D/home/.cache" XDG_RUNTIME_DIR="$D/run"
export XDG_CURRENT_DESKTOP=KDE KWIN_WAYLAND_NO_PERMISSION_CHECKS=1
SOCK=wl-vtest   # vinput solo conecta a este nombre; el socket vive en el XDG_RUNTIME_DIR propio de la prueba, no choca con otros bancos
# «Instalada»: el .desktop del paquete, con la ruta del binario a probar.
sed "s#^Exec=.*#Exec=$BIN %U#" "$REPO/packaging/com.waypoint.explorer.desktop" > "$HOME/.local/share/applications/com.waypoint.explorer.desktop"
ADDR=$(dbus-daemon --session --fork --print-address); export DBUS_SESSION_BUS_ADDRESS="$ADDR"
BUSPID=$(pgrep -f "dbus-daemon --session --fork --print-address" | head -1)
python3 "$B/fake_kglobalaccel.py" "$D/accel.json" & ACCEL=$!
kwin_wayland --virtual --no-lockscreen --no-global-shortcuts --socket $SOCK --width 1366 --height 768 > "$D/kwin.log" 2>&1 & KWIN=$!
sleep 4
GDK_BACKEND=wayland WAYLAND_DISPLAY=$SOCK WAYPOINT_WELCOME_STEP=4 "$BIN" > "$D/app.log" 2>&1 & APP=$!
sleep 6
shot() { WAYLAND_DISPLAY=$SOCK timeout 25 spectacle -b -n -f -o "$D/$1.png" >/dev/null 2>&1; }
shot paso4
echo "capturas en $D (paso4.png: elegir; despues.png: tras Terminar)"
if [ "${MANUAL:-0}" = 1 ]; then echo "MANUAL: dejo todo corriendo (kwin $KWIN, app $APP, accel $ACCEL)"; exit 0; fi
# Clics (ventana 1366x768, la ventana de la app queda en 183..1183 x 64..704): «Sí, usar Waypoint», el
# interruptor de Meta+E y «Terminar».
$VI M 622 395 S 200 C S 400 M 1110 523 S 200 C S 500 >/dev/null
shot elegido
$VI M 1110 638 S 200 C S 800 >/dev/null
sleep 2; shot despues
echo "--- mimeapps.list:"; cat "$HOME/.config/mimeapps.list" 2>/dev/null
echo "--- servicio D-Bus del usuario:"; cat "$HOME/.local/share/dbus-1/services/org.freedesktop.FileManager1.service" 2>/dev/null
echo "--- xdg-mime query:"; xdg-mime query default inode/directory
echo "--- kglobalaccel (de mentira):"; python3 -c "import json;s=json.load(open('$D/accel.json'));print({k:v for k,v in s.items() if k!='calls' and ('waypoint' in k or 'dolphin' in k)})"
kill $APP $ACCEL $KWIN $BUSPID 2>/dev/null
sleep 1; pkill -f "gvfsd-fuse $D/run" 2>/dev/null; true
