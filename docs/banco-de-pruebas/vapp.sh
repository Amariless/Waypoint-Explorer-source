#!/bin/bash
# app de depuracion en el KWin virtual (Wayland nativo), con datos aislados
cd "/home/usuario/Documentos/Mis apps/Explorador de archivos"
source /tmp/claude-1000/vbus.env
export GDK_BACKEND=wayland WAYLAND_DISPLAY=wl-vtest XDG_DATA_HOME=/tmp/claude-1000/xdgdata WAYPOINT_DEBUG_TIMING=1 WAYPOINT_DEBUG_VLIST=1
exec ./target/debug/waypoint-explorer "$@" > /tmp/claude-1000/vapp.log 2>&1
