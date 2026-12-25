#!/bin/bash
# KWin virtual aislado: bus privado propio (direccion guardada en vbus.env), socket propio, Xwayland propio
export XDG_RUNTIME_DIR=${XDG_RUNTIME_DIR:-/run/user/1000}
export KWIN_WAYLAND_NO_PERMISSION_CHECKS=1
# HOME y configuracion propios: KWin y los servicios que active su bus reescriben ~/.config
# (salidas, atajos globales); con los reales se tocaria el escritorio de quien prueba.
H=/tmp/claude-1000/kwinhome
mkdir -p $H/.config $H/.local/share $H/.cache
export HOME=$H XDG_CONFIG_HOME=$H/.config XDG_DATA_HOME=$H/.local/share XDG_CACHE_HOME=$H/.cache
unset DISPLAY WAYLAND_DISPLAY
ADDR=$(dbus-daemon --session --fork --print-address)
echo "export DBUS_SESSION_BUS_ADDRESS='$ADDR'" > /tmp/claude-1000/vbus.env
export DBUS_SESSION_BUS_ADDRESS="$ADDR"
exec kwin_wayland --virtual --no-lockscreen --no-global-shortcuts --xwayland --socket wl-vtest --width 1600 --height 1000
