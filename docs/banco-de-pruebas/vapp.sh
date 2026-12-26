#!/bin/bash
# app de depuracion en el KWin virtual (Wayland nativo), con datos aislados
cd "__REPO_ROOT__"
source /tmp/claude-1000/vbus.env
H=/tmp/claude-1000/apphome
mkdir -p $H/.config $H/.cache
export HOME=$H XDG_CONFIG_HOME=$H/.config XDG_CACHE_HOME=$H/.cache
# Las carpetas de siempre y el tema Breeze: los clics de escenarios.sh cuentan con ese panel
# lateral y esos tamaños.
: > $H/.config/user-dirs.dirs
for par in DESKTOP:Escritorio DOWNLOAD:Descargas DOCUMENTS:Documentos PICTURES:Imágenes MUSIC:Música VIDEOS:Vídeos; do
  mkdir -p "$H/${par#*:}"; echo "XDG_${par%:*}_DIR=\"\$HOME/${par#*:}\"" >> $H/.config/user-dirs.dirs
done
mkdir -p $H/.config/gtk-4.0
printf '[Settings]\ngtk-theme-name=Breeze\ngtk-font-name=Noto Sans,  10\ngtk-icon-theme-name=breeze\n' > $H/.config/gtk-4.0/settings.ini
unset DISPLAY
export GDK_BACKEND=wayland WAYLAND_DISPLAY=wl-vtest XDG_DATA_HOME=/tmp/claude-1000/xdgdata WAYPOINT_DEBUG_TIMING=1 WAYPOINT_DEBUG_VLIST=1
# Los discos de quien prueba quedan tapados: sin esto la app de prueba ve sus papeleras
# (.Trash-UID en cada disco) y un clic en Vaciar borraria archivos de verdad.
exec bwrap --dev-bind / / --tmpfs /mnt --tmpfs /run/media -- ./target/debug/waypoint-explorer "$@" > /tmp/claude-1000/vapp.log 2>&1
