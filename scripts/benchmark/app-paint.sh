#!/bin/bash
# Mide la aplicacion completa (no solo el nucleo): cuanto pasa desde que arranca la carga de una
# carpeta hasta que la lista esta pintada en la ventana, y la RAM del proceso con la carpeta abierta.
#
# Corre la app en un KWin virtual (sin tocar tu escritorio) con HOME y bus de mensajes de prueba,
# asi que no usa tus preferencias, notas ni etiquetas. Necesita kwin_wayland y dbus-daemon.
#
# Uso: scripts/benchmark/app-paint.sh [RAIZ_DE_CARPETAS] [REPETICIONES] [TAMANOS separados por coma]
#   RAIZ_DE_CARPETAS: la que genero run.py (por defecto ~/.cache/waypoint-explorer-bench)
set -u
export LC_ALL=C
ROOT=${1:-$HOME/.cache/waypoint-explorer-bench}
REPS=${2:-7}
SIZES=${3:-1000,10000,50000}
REPO=$(cd "$(dirname "$0")/../.." && pwd)
BIN=$REPO/target/release/waypoint-explorer
[ -x "$BIN" ] || { echo "Falta $BIN (cargo build --release)"; exit 1; }
python3 -I "$REPO/scripts/benchmark/make_folders.py" "$ROOT" ${SIZES//,/ } >/dev/null || exit 1

T=$(mktemp -d /tmp/waypoint-bench-app.XXXXXX)
SOCK=wl-bench-$$
mkdir -p "$T/home" "$T/data" "$T/config" "$T/cache"
export XDG_RUNTIME_DIR=${XDG_RUNTIME_DIR:-/run/user/$(id -u)}
dbus-daemon --session --fork --print-address=3 --print-pid=4 3>"$T/addr" 4>"$T/pid"
ADDR=$(cat "$T/addr"); DBUSPID=$(cat "$T/pid")
KWIN_WAYLAND_NO_PERMISSION_CHECKS=1 DBUS_SESSION_BUS_ADDRESS="$ADDR" \
  kwin_wayland --virtual --no-lockscreen --no-global-shortcuts --socket "$SOCK" --width 1600 --height 1000 >"$T/kwin.log" 2>&1 &
KWINPID=$!
for _ in $(seq 50); do [ -S "$XDG_RUNTIME_DIR/$SOCK" ] && break; sleep 0.2; done

median() { sort -n | awk '{a[NR]=$1} END{ if(NR==0){print "-"} else if(NR%2){print a[(NR+1)/2]} else {print (a[NR/2]+a[NR/2+1])/2} }'; }
trap 'kill $KWINPID 2>/dev/null; [ -n "$DBUSPID" ] && kill $DBUSPID 2>/dev/null; rm -rf "$T"' EXIT

echo "Renderizador: ${GSK_RENDERER:-automatico (GL por defecto; cairo si no hay GPU)}   Sistema de archivos de las carpetas: $(findmnt -no FSTYPE -T "$ROOT")"
echo "App: $("$BIN" --version)   Repeticiones: $REPS (mediana)   Cache del sistema: caliente"
echo "(la fila 0 es una carpeta vacia: lo que cuesta la ventana sola)"
echo "| Archivos | Lista pintada desde que empieza la carga (ms) | RSS de la app con la carpeta abierta (MB) | PSS (MB) | RSS pico (MB) |"
echo "|---|---|---|---|---|"
mkdir -p "$T/vacia"
for n in 0 ${SIZES//,/ }; do
  FOLDER=$ROOT/$n-archivos; [ "$n" = 0 ] && FOLDER=$T/vacia
  paints=(); rss=(); hwm=(); pss=()
  for r in $(seq "$REPS"); do
    LOG=$T/app.log; : > "$LOG"
    env HOME="$T/home" XDG_DATA_HOME="$T/data" XDG_CONFIG_HOME="$T/config" XDG_CACHE_HOME="$T/cache" \
        DBUS_SESSION_BUS_ADDRESS="$ADDR" GDK_BACKEND=wayland WAYLAND_DISPLAY="$SOCK" WAYPOINT_DEBUG_TIMING=1 \
        "$BIN" "$FOLDER" >"$LOG" 2>&1 &
    APP=$!
    for _ in $(seq 300); do grep -q "lista pintada" "$LOG" && break; sleep 0.1; done
    sleep 2   # que termine de dibujar iconos y miniaturas antes de mirar la RAM
    ms=$(grep "lista pintada" "$LOG" | tail -1 | sed -E 's/.*a los ([0-9.]+)(ms|s|µs).*/\1 \2/' | awk '{ if($2=="s") print $1*1000; else if($2=="µs") print $1/1000; else print $1 }')
    [ -n "$ms" ] && paints+=("$ms")
    rss+=("$(awk '/VmRSS/{printf "%.0f", $2/1024}' /proc/$APP/status 2>/dev/null)")
    pss+=("$(awk '/^Pss:/{printf "%.0f", $2/1024}' /proc/$APP/smaps_rollup 2>/dev/null)")
    hwm+=("$(awk '/VmHWM/{printf "%.0f", $2/1024}' /proc/$APP/status 2>/dev/null)")
    kill "$APP" 2>/dev/null; wait "$APP" 2>/dev/null
  done
  printf "| %s | %.0f (%.0f-%.0f) | %s | %s | %s |\n" "$n" \
    "$(printf '%s\n' "${paints[@]}" | median)" "$(printf '%s\n' "${paints[@]}" | sort -n | head -1)" "$(printf '%s\n' "${paints[@]}" | sort -n | tail -1)" \
    "$(printf '%s\n' "${rss[@]}" | median)" "$(printf '%s\n' "${pss[@]}" | median)" "$(printf '%s\n' "${hwm[@]}" | median)"
done
