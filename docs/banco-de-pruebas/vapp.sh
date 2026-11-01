#!/bin/bash
# app de depuracion en el KWin virtual (Wayland nativo), con datos aislados
cd "/home/usuario/Documentos/Mis apps/Explorador de archivos"
source /tmp/claude-1000/vbus.env
export GDK_BACKEND=wayland WAYLAND_DISPLAY=wl-vtest XDG_DATA_HOME=/tmp/claude-1000/xdgdata EXPLORADOR_DEBUG_TIMING=1 EXPLORADOR_DEBUG_VLIST=1 EXPLORADOR_DEBUG_DND=1
exec ./target/debug/explorador-gtk "$@" > /tmp/claude-1000/vapp.log 2>&1
