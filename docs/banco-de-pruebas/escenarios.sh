#!/bin/bash
# Escenarios repetibles del banco de pruebas: cada uno arma una carpeta conocida, hace
# clics/teclas reales en el KWin virtual y comprueba el resultado EN EL DISCO (no en capturas),
# asi que no dependen del tema ni de pixeles. Requisitos: vk.sh corriendo (KWin virtual),
# vinput compilado y `cargo build` hecho. Uso: ./escenarios.sh [nombre ...]  (sin nombres = todos)
# Cada escenario deja una captura en /tmp/claude-1000/esc/<nombre>.png para mirar si falla.
T=/tmp/claude-1000
W=$T/esc/work
fail=0; pass=0

# Los clics usan coordenadas fijas de la vista de lista: se fuerzan esas preferencias (en los datos
# aislados del banco) y al terminar se dejan como estaban.
PREFS=$T/xdgdata/waypoint-explorer/gtk_app_prefs.json
mkdir -p "$(dirname "$PREFS")" $T/esc
[ -f "$PREFS" ] && cp "$PREFS" $T/prefs.antes-de-escenarios
trap '[ -f $T/prefs.antes-de-escenarios ] && mv $T/prefs.antes-de-escenarios "$PREFS"' EXIT
python3 -I - "$PREFS" <<'PY'
import json, os, sys
p = sys.argv[1]
d = json.load(open(p)) if os.path.exists(p) else {}
d.update(view_mode="list", icon_size=20, open_tabs=[], show_hidden=False, group_by="", density="", single_click_open=False, tree_panel=False, info_panel=False)
json.dump(d, open(p, "w"))
PY

# Carpeta de trabajo: carpeta/ (con x.txt), a.txt, b.txt, c.txt. En lista, filas a y=183,221,259,297,...
preparar() {
  rm -rf "$W"; mkdir -p "$W/carpeta"
  for f in a b c; do echo "contenido $f" > "$W/$f.txt"; done
  echo x > "$W/carpeta/x.txt"
  pkill -f "[t]arget/debug/waypoint-explorer" 2>/dev/null; sleep 1
  ( nohup $T/vapp.sh "$W" >/dev/null 2>&1 & )
  sleep 5
}
# Tambien cierra lo que se haya abierto desde la carpeta de prueba (un editor encima tapa la ventana).
cerrar() { pkill -f "[t]arget/debug/waypoint-explorer" 2>/dev/null; pkill -f "[c]laude-1000/esc/work/" 2>/dev/null; sleep 1; }
tecla() { $T/vt.sh key K "$1" 1 K "$1" 0; }
con_ctrl() { $T/vt.sh key K 29 1 K "$1" 1 K "$1" 0 K 29 0; }
ok() { if eval "$2"; then echo "  ok   $1"; pass=$((pass+1)); else echo "  FALLA $1"; fail=$((fail+1)); fi; }

# Paleta de comandos: Ctrl+Shift+P, escribir "con lo", Enter.
paleta_juntar() {
  $T/vt.sh key K 29 1 K 42 1 K 25 1 K 25 0 K 42 0 K 29 0
  sleep 1.2
  $T/vt.sh key K 46 1 K 46 0 K 24 1 K 24 0 K 49 1 K 49 0 K 57 1 K 57 0 K 38 1 K 38 0 K 24 1 K 24 0
  sleep 0.8
}

esc_juntar_en_carpeta() {
  preparar
  $T/vt.sh click 400 221        # a.txt
  $T/vt.sh sclick 400 259       # hasta b.txt
  paleta_juntar
  $T/vt.sh shot esc/paleta
  tecla 28                      # Enter
  sleep 2.5
  ok "a y b quedaron en la carpeta nueva" '[ -f "$W/Carpeta nueva/a.txt" ] && [ -f "$W/Carpeta nueva/b.txt" ] && [ ! -f "$W/a.txt" ]'
  $T/vt.sh shot esc/juntar
  tecla 1                       # Esc: salir del renombrado
  sleep 0.5
  con_ctrl 44                   # Ctrl+Z
  sleep 2
  ok "deshacer devuelve a y b y quita la carpeta" '[ -f "$W/a.txt" ] && [ -f "$W/b.txt" ] && [ ! -e "$W/Carpeta nueva" ]'
}

esc_pegar_texto() {
  preparar
  ( source $T/vbus.env; printf 'hola desde fuera' | WAYLAND_DISPLAY=wl-vtest timeout 20 wl-copy -f >/dev/null 2>&1 ) &
  sleep 1.5
  $T/vt.sh click 400 450        # vacio
  con_ctrl 47                   # Ctrl+V
  sleep 2.5
  ok "el texto pegado queda en un archivo" 'grep -q "hola desde fuera" "$W/Texto pegado.txt" 2>/dev/null'
  $T/vt.sh shot esc/pegar_texto
}

# F3, el panel derecho entra en carpeta y a.txt se copia desde el izquierdo con el clic derecho.
esc_copiar_al_otro_panel() {
  preparar
  tecla 61                      # F3
  sleep 1.5
  $T/vt.sh dclick 686 187       # carpeta, en el panel derecho
  sleep 1.5
  $T/vt.sh rclick 312 221       # a.txt, en el izquierdo
  $T/vt.sh click 396 201        # "Copiar al otro panel"
  sleep 2
  ok "a.txt se copio a la carpeta del otro panel" '[ -f "$W/carpeta/a.txt" ] && [ -f "$W/a.txt" ]'
  $T/vt.sh shot esc/otro_panel
}

# Con «Nueva carpeta» cambiada a F8: F8 la crea y el atajo de fabrica ya no hace nada.
poner_atajos() { python3 -I -c 'import json,sys; p=sys.argv[1]; d=json.load(open(p)); d["shortcuts"]=json.loads(sys.argv[2]); json.dump(d,open(p,"w"))' "$PREFS" "$1"; }

esc_atajo_cambiado() {
  poner_atajos '{"new_folder": ["F8"]}'
  preparar
  $T/vt.sh click 400 450        # vacio
  $T/vt.sh key K 29 1 K 42 1 K 49 1 K 49 0 K 42 0 K 29 0   # Ctrl+Shift+N
  sleep 2
  ok "el atajo de fabrica ya no crea carpeta" '[ ! -e "$W/Carpeta nueva" ]'
  tecla 66                      # F8
  sleep 2
  ok "F8 crea la carpeta" '[ -d "$W/Carpeta nueva" ]'
  $T/vt.sh shot esc/atajo
  poner_atajos '{}'
}

esc_copiar_pegar() {
  preparar
  $T/vt.sh click 400 221        # a.txt
  con_ctrl 46                   # Ctrl+C
  sleep 0.5
  con_ctrl 47                   # Ctrl+V (misma carpeta: "a 1.txt")
  sleep 2
  ok "copiar y pegar crea 'a 1.txt'" '[ -f "$W/a 1.txt" ]'
  ok "el original sigue" '[ -f "$W/a.txt" ]'
  $T/vt.sh shot esc/copiar_pegar
}

esc_arrastrar_a_carpeta() {
  preparar
  $T/vt.sh drag 400 259 400 183 # b.txt sobre la carpeta (fila 1)
  sleep 2
  ok "b.txt quedo dentro de carpeta" '[ -f "$W/carpeta/b.txt" ] && [ ! -f "$W/b.txt" ]'
  $T/vt.sh shot esc/arrastrar
  con_ctrl 44                   # Ctrl+Z
  sleep 2
  ok "deshacer devuelve b.txt" '[ -f "$W/b.txt" ] && [ ! -e "$W/carpeta/b.txt" ]'
}

esc_renombrar() {
  preparar
  $T/vt.sh click 400 297        # c.txt
  tecla 60                      # F2
  sleep 0.6
  tecla 44                      # z
  tecla 28                      # Enter
  sleep 1.5
  ok "c.txt pasa a z.txt" '[ -f "$W/z.txt" ] && [ ! -f "$W/c.txt" ]'
  $T/vt.sh shot esc/renombrar
}

esc_borrar_a_papelera() {
  preparar
  $T/vt.sh click 400 221        # a.txt
  tecla 111                     # Supr
  sleep 2
  ok "a.txt ya no esta en la carpeta" '[ ! -f "$W/a.txt" ]'
  ok "b.txt sigue" '[ -f "$W/b.txt" ]'
  $T/vt.sh shot esc/borrar
}

esc_goma_elastica() {
  preparar
  # Goma desde el vacio de la derecha sobre las tres filas, luego borrar lo seleccionado.
  $T/vt.sh drag 960 330 960 205
  sleep 0.5
  tecla 111
  sleep 2
  n=$(ls "$W"/*.txt 2>/dev/null | wc -l)
  ok "la goma selecciono y borro varias filas (quedan menos de 3 .txt)" '[ "$n" -lt 3 ]'
  $T/vt.sh shot esc/goma
}

esc_menu_contextual() {
  preparar
  $T/vt.sh rclick 400 221
  sleep 0.6
  $T/vt.sh shot esc/menu
  # el menu debe poder cerrarse con Esc sin tocar nada
  tecla 1
  sleep 0.5
  ok "abrir y cerrar el menu no toca archivos" '[ -f "$W/a.txt" ] && [ -f "$W/b.txt" ]'
}

# El color de un punto de la captura (coordenadas relativas a la ventana).
color() { magick "$T/esc/$1.png" -crop 1x1+$2+$3 txt:- | tail -1 | awk '{print $3}'; }

# Una sola fila marcada en los menus: ni al abrir con el raton, ni al pasar por otra, ni con flechas.
# x=590 es el borde derecho del menu (sin texto); filas: Abrir 41, Abrir con 74, Cortar 114, Copiar 147.
esc_menu_una_marca() {
  preparar
  $T/vt.sh rclick 420 221
  sleep 0.8
  $T/vt.sh shot esc/menu_abierto
  ok "al abrir no hay ninguna fila marcada" '[ $(color menu_abierto 590 41) = $(color menu_abierto 590 114) ]'
  $T/vt.sh move 488 72; $T/vt.sh move 495 75; sleep 0.4
  $T/vt.sh shot esc/menu_puntero
  ok "con el raton solo se marca la de debajo" '[ $(color menu_puntero 590 41) = $(color menu_puntero 590 114) ] && [ $(color menu_puntero 590 74) != $(color menu_puntero 590 114) ]'
  tecla 108
  sleep 0.4
  $T/vt.sh shot esc/menu_flecha
  ok "con la flecha la marca pasa a la siguiente" '[ $(color menu_flecha 590 74) = $(color menu_flecha 590 147) ] && [ $(color menu_flecha 590 114) != $(color menu_flecha 590 147) ]'
  tecla 1
  sleep 0.5
}

esc_arrastrar_enlace() {
  preparar
  source $T/vbus.env
  OX=300; OY=180
  # Ctrl+Mayus apretados durante el arrastre de b.txt sobre carpeta: se crea un enlace simbolico.
  $T/vinput/vinput M $((OX+400)) $((OY+259)) S 150 K 29 1 K 42 1 D S 120 M $((OX+406)) $((OY+255)) S 60 M $((OX+410)) $((OY+220)) S 60 M $((OX+400)) $((OY+183)) S 250 U K 42 0 K 29 0 S 600
  sleep 2
  ok "carpeta/b.txt es un enlace simbolico" '[ -L "$W/carpeta/b.txt" ]'
  ok "b.txt original sigue en su lugar" '[ -f "$W/b.txt" ] && [ ! -L "$W/b.txt" ]'
  $T/vt.sh shot esc/enlace
}

esc_panel_dividido() {
  preparar
  tecla 61                      # F3: pantalla dividida (derecha: la misma carpeta)
  sleep 2
  # a.txt del panel izquierdo sobre "carpeta" del panel derecho
  $T/vt.sh drag 320 221 673 187
  sleep 2
  ok "a.txt llego a carpeta desde el panel izquierdo" '[ -f "$W/carpeta/a.txt" ] && [ ! -f "$W/a.txt" ]'
  # b.txt del panel derecho (ya sin a.txt: carpeta, b, c) al vacio del panel izquierdo
  $T/vt.sh click 683 225        # b.txt en el panel derecho
  tecla 60                      # F2 renombra la fila elegida de ESE panel
  sleep 0.6
  tecla 44                      # z
  tecla 28
  sleep 1.5
  ok "renombrar en el panel derecho actua sobre su fila" '[ -f "$W/z.txt" ] && [ ! -f "$W/b.txt" ]'
  $T/vt.sh shot esc/panel_dividido
  con_ctrl 44                   # Ctrl+Z
  sleep 2
  ok "deshacer el renombrado del panel derecho" '[ -f "$W/b.txt" ] && [ ! -e "$W/z.txt" ]'
  con_ctrl 44
  sleep 2
  ok "deshacer lo arrastrado al panel derecho" '[ -f "$W/a.txt" ] && [ ! -e "$W/carpeta/a.txt" ]'
}

esc_arrastrar_a_papelera() {
  preparar
  $T/vt.sh drag 400 221 100 392 # a.txt sobre Papelera, en el panel lateral
  sleep 2
  ok "a.txt se fue a la papelera" '[ ! -e "$W/a.txt" ]'
  $T/vt.sh shot esc/papelera_lateral
  con_ctrl 44                   # Ctrl+Z
  sleep 2
  ok "deshacer lo devuelve" '[ -f "$W/a.txt" ]'
}

# Abre la paleta, escribe (códigos de tecla) y Enter.
paleta() {
  $T/vt.sh key K 29 1 K 42 1 K 25 1 K 25 0 K 42 0 K 29 0
  sleep 1.2
  for k in "$@"; do $T/vt.sh key K "$k" 1 K "$k" 0; done
  sleep 0.8
  tecla 28
}

esc_comprimir_extraer() {
  preparar
  $T/vt.sh click 400 221        # a.txt
  paleta 46 24 50 25 19 23      # compri
  sleep 3
  ok "se crea a.zip" '[ -f "$W/a.zip" ]'
  con_ctrl 44                   # Ctrl+Z
  sleep 2
  ok "deshacer quita el zip" '[ ! -e "$W/a.zip" ]'
  $T/vt.sh click 400 221
  paleta 46 24 50 25 19 23
  sleep 3
  $T/vt.sh click 400 259        # a.zip
  paleta 18 45 20 19 30 18 19   # extraer
  sleep 3
  ok "se extrae en la carpeta a" '[ -f "$W/a/a.txt" ]'
  $T/vt.sh shot esc/extraer
  con_ctrl 44
  sleep 2
  ok "deshacer quita la carpeta extraida" '[ ! -e "$W/a" ] && [ -f "$W/a.zip" ]'
}

# Pegar encima eligiendo «Reemplazar» y deshacer: vuelve el archivo que estaba.
esc_reemplazar_y_deshacer() {
  preparar
  echo viejo > "$W/carpeta/a.txt"
  $T/vt.sh click 400 221        # a.txt
  con_ctrl 46                   # Ctrl+C
  sleep 0.5
  $T/vt.sh dclick 400 183       # carpeta
  sleep 2
  con_ctrl 47                   # Ctrl+V
  sleep 2
  $T/vt.sh click 697 331        # «Mantener los dos»
  sleep 1
  $T/vt.sh click 667 368        # «Reemplazar»
  sleep 1
  $T/vt.sh click 738 400        # «Continuar»
  sleep 3
  ok "queda el contenido nuevo" 'grep -q "contenido a" "$W/carpeta/a.txt"'
  con_ctrl 44                   # Ctrl+Z
  sleep 3
  ok "deshacer devuelve el reemplazado" 'grep -q viejo "$W/carpeta/a.txt" && [ -f "$W/a.txt" ]'
  $T/vt.sh shot esc/reemplazar
}

# Copiar y cortar a la izquierda, pegar a la derecha (dentro de carpeta), deshacer cada uno.
esc_pegar_en_panel_derecho() {
  preparar
  tecla 61                      # F3
  sleep 1.5
  $T/vt.sh dclick 686 187       # carpeta, en el panel derecho
  sleep 1.5
  $T/vt.sh click 312 221        # a.txt, en el izquierdo
  con_ctrl 46                   # Ctrl+C
  sleep 0.5
  $T/vt.sh click 683 187        # x.txt: el teclado pasa al panel derecho
  con_ctrl 47                   # Ctrl+V
  sleep 2
  ok "pegar en el panel derecho copia" '[ -f "$W/carpeta/a.txt" ] && [ -f "$W/a.txt" ]'
  $T/vt.sh shot esc/pegar_derecho
  con_ctrl 44                   # Ctrl+Z
  sleep 2
  ok "deshacer quita la copia" '[ ! -e "$W/carpeta/a.txt" ] && [ -f "$W/a.txt" ]'
  $T/vt.sh click 312 259        # b.txt, en el izquierdo
  con_ctrl 45                   # Ctrl+X
  sleep 0.5
  $T/vt.sh click 683 187
  con_ctrl 47
  sleep 2
  ok "cortar y pegar en el panel derecho mueve" '[ -f "$W/carpeta/b.txt" ] && [ ! -e "$W/b.txt" ]'
  con_ctrl 44
  sleep 2
  ok "deshacer lo devuelve" '[ -f "$W/b.txt" ] && [ ! -e "$W/carpeta/b.txt" ]'
}

# Renombra la fila a la altura Y a «LETRA.md» (LETRA como código de tecla).
renombrar_a_md() {
  $T/vt.sh click 400 "$1"
  tecla 60                      # F2
  sleep 0.6
  con_ctrl 30                   # Ctrl+A: nombre y extensión
  $T/vt.sh key K "$2" 1 K "$2" 0 K 52 1 K 52 0 K 50 1 K 50 0 K 32 1 K 32 0
  tecla 28
  sleep 1.5
}

# La pregunta al cambiar la extensión: cancelar, aceptar, la casilla y que vuelva al reabrir.
esc_cambiar_extension() {
  preparar
  renombrar_a_md 221 44         # a.txt -> z.md
  $T/vt.sh shot esc/extension
  $T/vt.sh click 560 371        # Cancelar
  sleep 1
  ok "cancelar deja el nombre como estaba" '[ -f "$W/a.txt" ] && [ ! -e "$W/z.md" ]'
  renombrar_a_md 221 44
  $T/vt.sh click 634 371        # Cambiar
  sleep 1.5
  ok "aceptar cambia la extension" '[ -f "$W/z.md" ] && [ ! -e "$W/a.txt" ]'
  renombrar_a_md 221 21         # b.txt -> y.md
  ok "sin la casilla vuelve a preguntar" '[ -f "$W/b.txt" ]'
  $T/vt.sh click 345 331        # casilla
  $T/vt.sh click 634 371
  sleep 1.5
  ok "con la casilla marcada cambia" '[ -f "$W/y.md" ]'
  renombrar_a_md 221 45         # c.txt -> x.md
  ok "despues ya no pregunta" '[ -f "$W/x.md" ] && [ ! -e "$W/c.txt" ]'
  cerrar
  preparar
  renombrar_a_md 221 44
  ok "al abrir de nuevo la app vuelve a preguntar" '[ -f "$W/a.txt" ] && [ ! -e "$W/z.md" ]'
}

poner_prefs() { python3 -I -c 'import json,sys; p=sys.argv[1]; d=json.load(open(p)); d.update(json.loads(sys.argv[2])); json.dump(d,open(p,"w"))' "$PREFS" "$1"; }

# Muchos archivos y una carpeta con mas de 50: seleccionar todo y Supr.
borrar_todo() {
  preparar
  mkdir -p "$W/grande"
  for i in $(seq 1 60); do echo $i > "$W/grande/$i"; done
  for i in $(seq 1 15); do echo $i > "$W/n$i.txt"; done
  sleep 2
  $T/vt.sh click 400 183
  con_ctrl 30
  sleep 0.5
  tecla 111
  sleep 3
}

esc_borrar_mucho() {
  # Quien venia con el valor de fabrica anterior ya no ve la pregunta.
  poner_prefs '{"confirm_delete_mode": "smart", "trash_confirm_migrated": false}'
  borrar_todo
  ok "borrar muchas cosas no pregunta" '[ -z "$(ls "$W")" ]'
  cerrar
  # Quien la elige a proposito la conserva.
  poner_prefs '{"confirm_delete_mode": "smart", "trash_confirm_migrated": true}'
  borrar_todo
  ok "elegida en Preferencias, sigue preguntando" '[ -d "$W/grande" ] && [ -f "$W/n1.txt" ]'
  $T/vt.sh shot esc/borrar_mucho
  poner_prefs '{"confirm_delete_mode": "never"}'
}

# Carpeta vacia: Shift+Supr no pregunta (no se pierde nada). Con contenido si pregunta.
esc_borrar_carpeta_vacia() {
  preparar
  mkdir "$W/vacia"              # queda en la fila 2, debajo de "carpeta"
  sleep 1.5
  $T/vt.sh click 400 221        # vacia
  $T/vt.sh key K 42 1 K 111 1 K 111 0 K 42 0
  sleep 2
  ok "la carpeta vacia se elimino sin preguntar" '[ ! -e "$W/vacia" ]'
  $T/vt.sh click 400 183        # carpeta (tiene x.txt)
  $T/vt.sh key K 42 1 K 111 1 K 111 0 K 42 0
  sleep 1.5
  ok "la que tiene archivos pregunta antes" '[ -f "$W/carpeta/x.txt" ]'
  $T/vt.sh shot esc/borrar_vacia
  tecla 1
}

# Lo pegado queda seleccionado: Supr justo despues quita la copia, no el original.
esc_pegado_seleccionado() {
  preparar
  $T/vt.sh click 400 221        # a.txt
  con_ctrl 46; sleep 0.5; con_ctrl 47
  sleep 2.5
  tecla 111
  sleep 2
  ok "Supr tras pegar quita la copia y deja el original" '[ ! -e "$W/a 1.txt" ] && [ -f "$W/a.txt" ]'
}

# La carpeta abierta se borra desde fuera: la app pasa a la de arriba (la carpeta nueva sale ahi).
esc_carpeta_borrada_fuera() {
  preparar
  $T/vt.sh dclick 400 183       # entra en carpeta
  sleep 1.5
  rm -rf "$W/carpeta"
  sleep 2.5
  $T/vt.sh key K 29 1 K 42 1 K 49 1 K 49 0 K 42 0 K 29 0   # Ctrl+Shift+N
  sleep 2
  ok "tras borrarla desde fuera se sigue trabajando en la de arriba" '[ -d "$W/Carpeta nueva" ]'
  $T/vt.sh shot esc/borrada_fuera
  tecla 1
}

# En la Papelera los atajos no tocan la carpeta de antes: Ctrl+Shift+N no crea nada en ella y
# Supr sin nada elegido no borra lo que estaba seleccionado alli.
esc_atajos_en_papelera() {
  preparar
  $T/vt.sh click 400 221        # a.txt queda seleccionado
  $T/vt.sh click 72 392         # Papelera
  sleep 1.5
  tecla 111
  $T/vt.sh key K 29 1 K 42 1 K 49 1 K 49 0 K 42 0 K 29 0
  sleep 1.5
  ok "nada cambia en la carpeta" '[ -f "$W/a.txt" ] && [ ! -e "$W/Carpeta nueva" ] && [ ! -e "$T/apphome/Papelera" ]'
  $T/vt.sh shot esc/atajos_papelera
}

# Con el foco en el panel derecho, las teclas son de ese panel: Shift+Supr pregunta (no manda a
# la papelera), Ctrl+Shift+N crea en SU carpeta y Retroceso sube SU carpeta.
esc_teclas_del_panel_derecho() {
  preparar
  tecla 61                      # F3
  sleep 2
  $T/vt.sh dclick 683 187       # entra en carpeta, a la derecha
  sleep 1.5
  $T/vt.sh click 683 187        # x.txt
  $T/vt.sh key K 42 1 K 111 1 K 111 0 K 42 0
  sleep 1.5
  ok "Shift+Supr en el panel derecho pregunta antes" '[ -f "$W/carpeta/x.txt" ]'
  tecla 1
  sleep 0.8
  $T/vt.sh key K 29 1 K 42 1 K 49 1 K 49 0 K 42 0 K 29 0   # Ctrl+Shift+N
  sleep 1.2
  tecla 28
  sleep 2
  ok "Ctrl+Shift+N crea en la carpeta del panel derecho" '[ -d "$W/carpeta/Carpeta nueva" ] && [ ! -e "$W/Carpeta nueva" ]'
  tecla 14                      # Retroceso
  sleep 1.5
  $T/vt.sh key K 29 1 K 42 1 K 49 1 K 49 0 K 42 0 K 29 0
  sleep 1.2
  tecla 28
  sleep 2
  ok "Retroceso sube en el panel derecho" '[ -d "$W/Carpeta nueva" ]'
  $T/vt.sh shot esc/panel_derecho
}

# Una pestana de etiqueta vuelve al reabrir, y ahi no se crea ni se pega nada.
esc_vista_de_etiqueta() {
  preparar
  cerrar
  printf '{"%s/a.txt":["Rojo"]}' "$W" > "$T/xdgdata/waypoint-explorer/tags.json"
  poner_prefs '{"restore_tabs": true, "open_tabs": ["etiqueta:Rojo"], "active_tab_index": 0}'
  ( nohup $T/vapp.sh >/dev/null 2>&1 & )
  sleep 5
  $T/vt.sh key K 29 1 K 42 1 K 49 1 K 49 0 K 42 0 K 29 0   # Ctrl+Shift+N
  con_ctrl 47                   # Ctrl+V
  sleep 1.5
  ok "en la etiqueta no se crea nada" '[ "$(ls "$W" | wc -l)" = 4 ] && [ ! -e "etiqueta:Rojo" ]'
  $T/vt.sh shot esc/etiqueta
  $T/vt.sh click 400 183        # a.txt, el unico con la etiqueta
  tecla 111
  sleep 2
  ok "la pestana de la etiqueta volvio y Supr actua sobre lo que se ve" '[ ! -e "$W/a.txt" ]'
  rm -f "$T/xdgdata/waypoint-explorer/tags.json"
  poner_prefs '{"restore_tabs": false, "open_tabs": []}'
}

# Lo escrito en la barra de ruta no se borra con los refrescos (el espacio libre, cada 10 s).
esc_ruta_escrita_a_mano() {
  preparar
  con_ctrl 38                   # Ctrl+L
  sleep 1
  tecla 106                     # derecha: el cursor al final, sin seleccion
  $T/vt.sh key K 42 1 K 8 1 K 8 0 K 42 0                    # /
  for k in 46 30 19 25 18 20 30; do tecla $k; done          # carpeta
  sleep 11.5
  tecla 28
  sleep 1.5
  $T/vt.sh key K 29 1 K 42 1 K 49 1 K 49 0 K 42 0 K 29 0
  sleep 2
  ok "lo escrito seguia ahi y Enter lo abrio" '[ -d "$W/carpeta/Carpeta nueva" ]'
  $T/vt.sh shot esc/ruta
  tecla 1
}

# Una imagen vacia o danada lleva el icono generico, no un hueco.
esc_imagen_rota() {
  preparar
  rm -rf "$W/carpeta" "$W"/?.txt; : > "$W/vacia.png"
  sleep 2
  $T/vt.sh move 600 560; $T/vt.sh shot esc/imagen_rota
  ok "la imagen vacia tiene icono" '[ "$(magick $T/esc/imagen_rota.png -crop 18x18+270+174 -format %k info:)" -gt 3 ]'
  # La misma ruta con otro contenido: la miniatura se pone al dia sin reabrir.
  magick -size 64x64 'xc:#ff0000' "$W/vacia.png"; sleep 2
  $T/vt.sh shot esc/imagen_roja
  ok "al completarse el archivo sale la imagen" '[ "$(color imagen_roja 279 183)" = "#FF0000" ]'
  sleep 1; magick -size 64x64 'xc:#00ff00' "$W/vacia.png"; sleep 2
  $T/vt.sh shot esc/imagen_verde
  ok "al editarla cambia la miniatura" '[ "$(color imagen_verde 279 183)" = "#00FF00" ]'
}

# Si borrar para siempre falla, el aviso se ve (antes la recarga de la Papelera lo borraba).
esc_papelera_fallo_visible() {
  local tr=$T/xdgdata/Trash
  [ -d "$tr/files/atascada" ] && chmod -R u+w "$tr/files/atascada"
  rm -rf "$T/xdgdata/Trash"
  mkdir -p "$tr/files/atascada/dentro" "$tr/info"; echo x > "$tr/files/atascada/dentro/x"; chmod 500 "$tr/files/atascada/dentro"
  printf '[Trash Info]\nPath=%s\nDeletionDate=2026-12-26T12:00:00\n' "$T/atascada" > "$tr/info/atascada.trashinfo"
  preparar
  $T/vt.sh click 72 392         # Papelera
  sleep 1.5
  $T/vt.sh click 400 204; tecla 111; sleep 1
  $T/vt.sh click 590 353        # Eliminar para siempre
  sleep 1.5
  $T/vt.sh shot esc/papelera_fallo
  ok "el aviso de error se ve" '[ "$(color papelera_fallo 312 567)" = "#F67400" ]'
  chmod -R u+w "$tr/files/atascada"; rm -rf "$T/xdgdata/Trash"
}

todos="papelera_fallo_visible imagen_rota teclas_del_panel_derecho vista_de_etiqueta ruta_escrita_a_mano atajos_en_papelera pegado_seleccionado carpeta_borrada_fuera borrar_carpeta_vacia panel_dividido pegar_en_panel_derecho arrastrar_a_papelera comprimir_extraer reemplazar_y_deshacer copiar_pegar arrastrar_enlace arrastrar_a_carpeta renombrar borrar_a_papelera goma_elastica menu_contextual menu_una_marca juntar_en_carpeta pegar_texto copiar_al_otro_panel atajo_cambiado cambiar_extension borrar_mucho"
lista=${*:-$todos}
for e in $lista; do
  echo "== $e"
  "esc_$e"
  cerrar
done
echo "Resultado: $pass bien, $fail con falla"
[ "$fail" -eq 0 ]
