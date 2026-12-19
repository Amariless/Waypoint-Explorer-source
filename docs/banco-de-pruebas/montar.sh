#!/bin/bash
# Arma el banco de pruebas aislado en /tmp/claude-1000 (se borra al reiniciar) y levanta el KWin virtual.
#   bash docs/banco-de-pruebas/montar.sh
set -e
B="$(cd "$(dirname "$0")" && pwd)"
REPO="$(cd "$B/../.." && pwd)"
D=/tmp/claude-1000
mkdir -p $D/vinput $D/xdgdata
cp "$B"/vk.sh "$B"/vt.sh "$B"/vapp.sh $D/
sed -i "s#__REPO_ROOT__#$REPO#" $D/vapp.sh
cp "$B"/vinput.c "$B"/fake-input.xml $D/vinput/
echo "300 180" > $D/vt.origin
if [ ! -x $D/vinput/vinput ]; then
  (cd $D/vinput && wayland-scanner client-header fake-input.xml fake-input-client.h \
    && wayland-scanner private-code fake-input.xml fake-input-code.c \
    && gcc -o vinput vinput.c fake-input-code.c $(pkg-config --cflags --libs wayland-client))
fi
if ! pgrep -f "[k]win_wayland --virtual.*--socket wl-vtest" >/dev/null; then
  (setsid $D/vk.sh >/dev/null 2>&1 &)
  sleep 4
fi
echo "banco listo: $D/vapp.sh <carpeta> y $D/vt.sh"
