# Banco de pruebas aislado (clics, arrastres, teclado, capturas)

Permite probar la app de verdad sin tocar el escritorio real del usuario: un
KWin virtual con su propio bus de mensajes, una app de depuracion con datos
propios y un inyector de mouse/teclado que habla solo con ese KWin.

Piezas (todas esperan vivir en /tmp/claude-1000, ajustar rutas si cambia):
- Ni el KWin ni la app usan tu carpeta personal: `vk.sh` y `vapp.sh` arrancan con `HOME` y
  `XDG_*` propios dentro de `/tmp/claude-1000`.
- `vk.sh`: levanta `kwin_wayland --virtual` (socket `wl-vtest`, 1600x1000) con
  bus propio; deja la direccion en `vbus.env`. IMPORTANTE: no usar `pkill -f` con
  el texto "kwin_wayland --virtual" dentro del mismo comando bash (se mata a si mismo);
  usar el truco `pkill -f "[k]win_wayland --virtual"` en una llamada aparte.
- `vinput.c` + `fake-input.xml`: cliente del protocolo org_kde_kwin_fake_input
  (el KWin virtual se arranca con KWIN_WAYLAND_NO_PERMISSION_CHECKS=1).
  Compilar: `wayland-scanner client-header fake-input.xml fake-input-client.h &&
  wayland-scanner private-code fake-input.xml fake-input-code.c && gcc -o vinput
  vinput.c fake-input-code.c $(pkg-config --cflags --libs wayland-client)`.
  Comandos: `M x y` mover, `C` clic, `R` clic derecho, `D`/`U` apretar/soltar,
  `K code 1|0` tecla (codigos evdev: Ctrl 29, Shift 42, Esc 1, F2 60, Supr 111,
  Retroceso 14, A 30, X 45), `W n` rueda (+ abajo), `S ms` espera.
- `vapp.sh <carpeta>`: corre `target/debug/waypoint-explorer` en el KWin virtual con
  `XDG_DATA_HOME=/tmp/claude-1000/xdgdata` (prefs aisladas: editar ahi
  `gtk_app_prefs.json` para view_mode/icon_size/open_tabs/simple_mode).
- `vt.sh`: ayudante con coordenadas relativas a la ventana (origen en
  `vt.origin`, tipicamente "300 180"): click, dclick, cclick, sclick, rclick,
  drag, cdrag, wheel N x y delta, key, shot NOMBRE (captura con spectacle contra
  el bus privado y recorta la ventana a 1000x640).
- Probar rendimiento: carpeta con 20.000 archivos (`/tmp/bigdir`) y
  `WAYPOINT_DEBUG_TIMING=1`.

Notas: xdotool NO sirve (XTEST no mueve el puntero del KWin virtual). El
arrastre y soltar solo es fiable con el backend Wayland nativo (GDK_BACKEND=wayland).

## Escenarios repetibles (`escenarios.sh`)

`./docs/banco-de-pruebas/escenarios.sh [nombre ...]` (sin nombres corre todos) arma una carpeta
conocida en `/tmp/claude-1000/esc/work`, hace clics y teclas reales en el KWin virtual y comprueba
el resultado EN EL DISCO, no en pixeles. Escenarios: panel_dividido, copiar_pegar, arrastrar_enlace,
arrastrar_a_carpeta, renombrar, borrar_a_papelera, goma_elastica, menu_contextual. Cada uno deja una
captura en `/tmp/claude-1000/esc/<nombre>.png`. Requiere `vk.sh` corriendo, `vinput` compilado y
`cargo build` hecho. Para agregar uno: una funcion `esc_<nombre>` y sumarlo a `todos`.
Ojo: las capturas con `spectacle` a veces devuelven la imagen anterior si el comando falla en
silencio; mirar la fecha del archivo.
