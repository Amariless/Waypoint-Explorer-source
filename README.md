# Explorador

Explorador de archivos de escritorio para Linux (KDE Plasma / Cachy OS,
Wayland), hecho con Tauri 2 + TypeScript en su origen, reescrito por
completo en GTK4 + relm4 (Rust) — la versión Tauri se retiró del
repositorio (recuperable del historial de git si hiciera falta).

## Por qué existe

Reemplazo personal de Dolphin con funciones que un explorador "de fábrica"
no trae: notas por archivo/carpeta, agrupamiento automático de archivos
relacionados (`.blend`/`.blend1`, mapas de textura PBR), ocultar
archivos/carpetas a mano sin tocar la convención de punto-archivo de Unix,
una "vista simple" para la carpeta de Descargas y las apps/juegos que
Steam/Heroic/Flatpak van instalando por su cuenta, y renombrado de accesos
de aplicaciones instaladas para diferenciar lanzadores confusos.

## Correr en desarrollo

```bash
cargo run
```

Esta máquina necesita `WEBKIT_DISABLE_DMABUF_RENDERER=1` (bug conocido
WebKitGTK + NVIDIA + Wayland — aplica aunque esta app ya no use WebKit
para su UI, algún componente de GTK todavía lo toca):

```bash
WEBKIT_DISABLE_DMABUF_RENDERER=1 cargo run
```

Verificar tipos sin compilar nada:

```bash
cargo check
```

## Build e instalación

```bash
./build.sh                     # cargo check + build release
./install.sh                   # registra la app instalada: menú de aplicaciones, ícono, .desktop
./build.sh --install           # las dos cosas de una
./uninstall.sh                 # deshace exactamente lo que hizo install.sh
```

`install.sh` es una instalación "per-user" (sin sudo, todo adentro de
`~/.local/`) — copia el binario a `~/.local/bin/explorador-gtk`, un ícono a
cada tamaño del tema de íconos, y un `.desktop` a
`~/.local/share/applications/`. CachyOS es Arch y esto no es un paquete
pacman, así que este es el camino real para que "Explorador" aparezca en
el menú de aplicaciones de KDE con su ícono, buscable por nombre — no
depende de ningún gestor de paquetes que esta distro no tenga.

Una vez instalada, la propia app tiene un botón para actualizarse sin
pasar por la terminal: barra de título → ⚙ → "Actualizar desde build…"
(apunta a la carpeta del checkout, compila ahí y se reinicia sola con el
binario nuevo — ver `app/src/preferences.rs::show_dev_updater`). Pensado
para usarlo desde la copia YA INSTALADA, no desde una sesión de
`cargo run` (ahí los cambios ya se ven recompilando a mano).

Para ponerla como explorador predeterminado (incluye el atajo Meta+E bajo
KDE/KWin): dentro de la app, botón ⚙ → "Explorador predeterminado / Meta+E…".

## Estructura

- `core/` — núcleo de sistema de archivos, sin nada de UI: listar,
  propiedades, renombrar, copiar/mover, papelera (real, vía spec XDG —
  `trash` crate), búsqueda, unidades montadas, notas, marcadores, reglas
  de agrupamiento, apps `.desktop`, detección de juegos/apps de
  Steam/Heroic/Flatpak/AppImage, temas de íconos.
- `core/src/sidecar.rs` — almacenamiento JSON en
  `~/.local/share/explorador/` para todo lo que Linux no tiene forma
  nativa de pegar al archivo: notas, ocultos propios de la app,
  marcadores. Se indexa por ruta absoluta canónica — ver el comentario
  grande ahí sobre la limitación de mover/renombrar desde AFUERA de esta
  app.
- `app/` — interfaz GTK4 + relm4 sobre `core/`. `app/src/main.rs` es el
  componente principal (ventana, pestañas, listado, menús); el resto son
  diálogos/paneles propios (`preferences.rs`, `icon_theme_dialog.rs`,
  `rules_dialog.rs`, `sidebar.rs`, `split_pane.rs`...).

## Roadmap

Ver [ROADMAP.md](ROADMAP.md).
