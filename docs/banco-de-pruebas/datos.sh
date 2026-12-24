#!/bin/bash
# Pruebas de lo que puede costar datos: mover y copiar entre discos, disco lleno, cancelar a mitad,
# carpeta dentro de si misma, reemplazar, papelera. Todo ocurre en dos discos de mentira (tmpfs de
# tamano fijo montados en un espacio de nombres propio, sin sudo) y con HOME de prueba: no toca
# ningun dato real.
#
# Uso: docs/banco-de-pruebas/datos.sh        (compila el ejemplo datos_probe si hace falta)
set -u
REPO=$(cd "$(dirname "$0")/../.." && pwd)
PROBE=$REPO/target/release/examples/datos_probe
[ -x "$PROBE" ] || (cd "$REPO" && cargo build --release -p waypoint-core --example datos_probe) || exit 1

if [ -z "${DATOS_DENTRO:-}" ]; then
  export DATOS_DENTRO=1 PROBE
  exec unshare -rm "$0" "$@"
fi

T=$(mktemp -d /tmp/waypoint-datos.XXXXXX)
mkdir -p "$T/home" "$T/A" "$T/B" "$T/C"
# A: disco de origen, con espacio. B: disco de destino chico (se llena). C: tercer disco, con espacio.
declare -A SIZE=([A]=16m [B]=2m [C]=16m)
fresh() { for d in A B C; do mountpoint -q "$T/$d" && umount "$T/$d"; mount -t tmpfs -o size="${SIZE[$d]}" tmpfs "$T/$d"; done; }
fresh
export HOME=$T/home XDG_DATA_HOME=$T/home/.local/share XDG_CONFIG_HOME=$T/home/.config XDG_CACHE_HOME=$T/home/.cache
mkdir -p "$XDG_DATA_HOME"
FAIL=0
ok()   { echo "  ok    $1"; }
bad()  { echo "  FALLA $1"; FAIL=$((FAIL+1)); }
check() { if eval "$2"; then ok "$1"; else bad "$1"; fi; }
sum()  { (cd "$1" && find . -type f -print0 | sort -z | xargs -0 sha256sum 2>/dev/null | sha256sum | cut -d' ' -f1); }
mkbig() { head -c "$2" /dev/urandom > "$1"; }   # archivo de N bytes con contenido al azar

fresh
echo "== 1. Mover entre discos (archivo y carpeta): llega entero y el origen se va"
mkdir -p "$T/A/o1/sub"; mkbig "$T/A/o1/a.bin" 300000; mkbig "$T/A/o1/sub/b.bin" 200000; ln -s a.bin "$T/A/o1/enlace"
H=$(sum "$T/A/o1")
R=$("$PROBE" move "$T/A/o1" "$T/C"); check "mover carpeta A a C responde OK" '[[ "$R" == OK* ]]'
check "contenido identico al origen" '[ "$(sum "$T/C/o1")" = "$H" ]'
check "el origen ya no esta" '[ ! -e "$T/A/o1" ]'
check "el enlace simbolico sigue siendo enlace" '[ -L "$T/C/o1/enlace" ]'

fresh
echo "== 2. Mover entre discos con el destino lleno: no se pierde nada del origen, no queda un archivo a medias"
mkbig "$T/A/grande.bin" 3000000; H=$(sha256sum < "$T/A/grande.bin")
R=$("$PROBE" move "$T/A/grande.bin" "$T/B"); check "responde error" '[[ "$R" == ERR* ]]'
check "el origen sigue entero" '[ "$(sha256sum < "$T/A/grande.bin")" = "$H" ]'
check "no queda un archivo parcial en el destino" '[ -z "$(ls -A "$T/B" | grep -v "^.Trash")" ]'

fresh
echo "== 3. Mover una carpeta entre discos con el destino lleno a mitad"
mkdir -p "$T/A/tree"; for i in 1 2 3 4 5 6; do mkbig "$T/A/tree/f$i.bin" 500000; done
H=$(sum "$T/A/tree")
R=$("$PROBE" move "$T/A/tree" "$T/B"); check "responde error" '[[ "$R" == ERR* ]]'
check "el origen sigue entero" '[ "$(sum "$T/A/tree")" = "$H" ]'
check "no queda una carpeta a medias en el destino" '[ -z "$(ls -A "$T/B" | grep -v "^.Trash")" ]'

fresh
echo "== 4. Copiar con el destino lleno"
mkdir -p "$T/A/tree"; for i in 1 2 3 4 5 6; do mkbig "$T/A/tree/f$i.bin" 500000; done; H=$(sum "$T/A/tree")
R=$("$PROBE" copy "$T/A/tree" "$T/B"); check "responde error" '[[ "$R" == ERR* ]]'
check "el origen sigue entero" '[ "$(sum "$T/A/tree")" = "$H" ]'
check "no queda una carpeta a medias en el destino" '[ -z "$(ls -A "$T/B" | grep -v "^.Trash")" ]'

fresh
echo "== 5. Cancelar a mitad (archivo grande entre discos, con WAYPOINT_DEBUG_SLOW_COPY_MS)"
mkbig "$T/A/enorme.bin" 12000000; H=$(sha256sum < "$T/A/enorme.bin")
R=$(WAYPOINT_DEBUG_SLOW_COPY_MS=60 "$PROBE" move-cancel "$T/A/enorme.bin" "$T/C" 200); check "responde Cancelado" '[[ "$R" == *Cancelado* ]]'
check "el origen sigue entero" '[ "$(sha256sum < "$T/A/enorme.bin")" = "$H" ]'
check "no queda el archivo a medias" '[ ! -e "$T/C/enorme.bin" ]'
fresh
echo "== 5b. Cancelar a mitad una carpeta"
mkdir -p "$T/A/cc"; for i in 1 2 3 4 5 6 7 8; do mkbig "$T/A/cc/f$i.bin" 1000000; done; H=$(sum "$T/A/cc")
R=$(WAYPOINT_DEBUG_SLOW_COPY_MS=60 "$PROBE" move-cancel "$T/A/cc" "$T/C" 300); check "responde Cancelado" '[[ "$R" == *Cancelado* ]]'
check "el origen sigue entero" '[ "$(sum "$T/A/cc")" = "$H" ]'
check "no queda una carpeta a medias en el destino" '[ ! -e "$T/C/cc" ]'

fresh
echo "== 6. Una carpeta no se puede copiar ni mover adentro de si misma"
mkdir -p "$T/A/yo/hijo"; mkbig "$T/A/yo/x.bin" 1000; H=$(sum "$T/A/yo")
R=$(timeout 20 "$PROBE" copy "$T/A/yo" "$T/A/yo"); check "copiar a si misma responde error" '[[ "$R" == ERR* ]]'
check "no se creo un arbol infinito" '[ ! -e "$T/A/yo/yo" ]'
R=$(timeout 20 "$PROBE" move "$T/A/yo" "$T/A/yo/hijo"); check "mover a su propia subcarpeta responde error" '[[ "$R" == ERR* ]]'
check "la carpeta sigue donde estaba" '[ "$(sum "$T/A/yo")" = "$H" ]'

fresh
echo "== 7. Reemplazar: lo reemplazado va a la papelera, no se pierde"
echo viejo > "$T/C/doc.txt"; echo nuevo > "$T/A/doc.txt"
R=$("$PROBE" copy "$T/A/doc.txt" "$T/C" overwrite); check "copiar reemplazando responde OK" '[[ "$R" == OK* ]]'
check "el destino tiene lo nuevo" '[ "$(cat "$T/C/doc.txt")" = nuevo ]'
check "lo viejo esta en una papelera" 'grep -rl viejo "$T/C"/.Trash-*/files "$XDG_DATA_HOME/Trash/files" 2>/dev/null | grep -q .'

fresh
echo "== 8. Papelera de un disco aparte"
echo x > "$T/C/borrar.txt"
R=$("$PROBE" trash "$T/C/borrar.txt"); check "responde OK" '[[ "$R" == OK* ]]'
check "ya no esta en su lugar" '[ ! -e "$T/C/borrar.txt" ]'
check "esta en la papelera del disco" 'ls "$T/C"/.Trash-*/files/borrar.txt >/dev/null 2>&1 || ls "$XDG_DATA_HOME/Trash/files/borrar.txt" >/dev/null 2>&1'

fresh
echo "== 9. Carpeta de destino sin permiso de escritura"
if true; then
  echo d > "$T/A/dato.txt"
  # En este espacio de nombres somos 'root', que ignora los permisos: se prueba con un montaje de solo lectura.
  mkdir -p "$T/RO"; mount --bind "$T/RO" "$T/RO"; mount -o remount,bind,ro "$T/RO"
  R=$("$PROBE" move "$T/A/dato.txt" "$T/RO"); check "mover a un disco de solo lectura responde error" '[[ "$R" == ERR* ]]'
  check "el origen sigue ahi" '[ "$(cat "$T/A/dato.txt")" = d ]'
fi

echo
[ "$FAIL" = 0 ] && echo "TODO BIEN" || echo "$FAIL comprobacion(es) fallaron"
cd /; exit "$FAIL"
