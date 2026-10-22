#!/bin/bash
# Pruebas en el KWin virtual. Coordenadas RELATIVAS a la ventana.
#  vt.sh click X Y | dclick X Y | cclick X Y | sclick X Y | rclick X Y | drag X1 Y1 X2 Y2 | cdrag ... | wheel N | key "K code st.." | shot NAME [crop]
VI=/tmp/claude-1000/vinput/vinput
source /tmp/claude-1000/vbus.env
OX=$(cut -d' ' -f1 /tmp/claude-1000/vt.origin 2>/dev/null || echo 0)
OY=$(cut -d' ' -f2 /tmp/claude-1000/vt.origin 2>/dev/null || echo 0)
cmd=$1; shift
CTRL=29; SHIFT=42
case $cmd in
  click)  $VI M $((OX+$1)) $((OY+$2)) S 150 C S 250;;
  dclick) $VI M $((OX+$1)) $((OY+$2)) S 150 C S 90 C S 400;;
  cclick) $VI M $((OX+$1)) $((OY+$2)) S 150 K $CTRL 1 C K $CTRL 0 S 250;;
  sclick) $VI M $((OX+$1)) $((OY+$2)) S 150 K $SHIFT 1 C K $SHIFT 0 S 250;;
  rclick) $VI M $((OX+$1)) $((OY+$2)) S 150 R S 400;;
  drag)   $VI M $((OX+$1)) $((OY+$2)) S 150 D S 120 M $((OX+$1+6)) $((OY+$2+4)) S 60 M $((OX+($1+$3)/2)) $((OY+($2+$4)/2)) S 60 M $((OX+$3)) $((OY+$4)) S 250 U S 500;;
  cdrag)  $VI M $((OX+$1)) $((OY+$2)) S 150 K $CTRL 1 D S 120 M $((OX+$1+6)) $((OY+$2+4)) S 60 M $((OX+($1+$3)/2)) $((OY+($2+$4)/2)) S 60 M $((OX+$3)) $((OY+$4)) S 250 U K $CTRL 0 S 500;;
  move)   $VI M $((OX+$1)) $((OY+$2)) S 200;;
  wheel)  A="M $((OX+${2:-500})) $((OY+${3:-300})) S 100"; for i in $(seq 1 ${1}); do A="$A W ${4:-5} S 60"; done; $VI $A S 300;;
  key)    $VI "$@" S 300;;
  shot)   sleep 0.4; WAYLAND_DISPLAY=wl-vtest timeout 25 spectacle -b -n -f -o /tmp/claude-1000/full_v.png >/dev/null 2>&1; magick /tmp/claude-1000/full_v.png -crop 1000x640+$OX+$OY +repage /tmp/claude-1000/$1.png;;
esac
