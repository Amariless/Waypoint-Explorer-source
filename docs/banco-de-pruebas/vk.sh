#!/bin/bash
# KWin virtual aislado: bus privado propio (direccion guardada en vbus.env), socket propio, Xwayland propio
export XDG_RUNTIME_DIR=${XDG_RUNTIME_DIR:-/run/user/1000}
export KWIN_WAYLAND_NO_PERMISSION_CHECKS=1
ADDR=$(dbus-daemon --session --fork --print-address)
echo "export DBUS_SESSION_BUS_ADDRESS='$ADDR'" > /tmp/claude-1000/vbus.env
export DBUS_SESSION_BUS_ADDRESS="$ADDR"
exec kwin_wayland --virtual --no-lockscreen --no-global-shortcuts --xwayland --socket wl-vtest --width 1600 --height 1000
