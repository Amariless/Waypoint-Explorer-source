# Explorador

Explorador de archivos de escritorio para Linux (KDE Plasma / Cachy OS),
hecho con Tauri 2 (backend en Rust) + frontend en TypeScript **sin
framework** (DOM manual, mismo enfoque que el proyecto Sonora).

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
npm install
npm run tauri dev
```

Esta máquina necesita `WEBKIT_DISABLE_DMABUF_RENDERER=1` para que el
webview de Tauri no crashee (bug conocido WebKitGTK + NVIDIA + Wayland):

```bash
WEBKIT_DISABLE_DMABUF_RENDERER=1 npm run tauri dev
```

## Build e instalación

```bash
./build.sh                     # tipos + build completa (bundles .deb/AppImage)
./build.sh --no-bundle         # ídem pero solo el binario, sin empaquetar (más rápido)
./install.sh                   # registra la app instalada: menú de aplicaciones, ícono, .desktop
./build.sh --install           # las dos cosas de una
./uninstall.sh                 # deshace exactamente lo que hizo install.sh
```

`install.sh` es una instalación "per-user" (sin sudo, todo adentro de
`~/.local/`) — copia el binario a `~/.local/bin/explorador`, un ícono a
cada tamaño del tema de íconos, y un `.desktop` a
`~/.local/share/applications/`. CachyOS es Arch y Tauri no genera paquetes
pacman (solo .deb/.rpm/AppImage), así que este es el camino real para que
"Explorador" aparezca en el menú de aplicaciones de KDE con su ícono,
buscable por nombre — no depende de ningún gestor de paquetes que esta
distro no tenga.

Una vez instalada, la propia app tiene un botón para actualizarse sin
pasar por la terminal: barra de título → ⚙ Preferencias → "Actualizar
desde desarrollo…" (compila esta carpeta y se reinicia sola con el
binario nuevo — ver `src-tauri/src/dev_updater.rs`).

Verificar tipos sin compilar nada:

```bash
npx tsc --noEmit
cd src-tauri && cargo check
```

## Estructura

- `src-tauri/src/fs_ops.rs` — núcleo: listar, propiedades, renombrar,
  copiar/mover, papelera (real, vía spec XDG — `trash` crate), búsqueda,
  unidades montadas.
- `src-tauri/src/sidecar.rs` — almacenamiento JSON en
  `~/.local/share/explorador/` para todo lo que Linux no tiene forma nativa
  de pegar al archivo: notas, ocultos propios de la app, marcadores. Se
  indexa por ruta absoluta canónica — ver el comentario grande ahí sobre la
  limitación de mover/renombrar desde AFUERA de esta app.
- `src-tauri/src/relations.rs` + `src/lib/relations-store.ts` — reglas de
  agrupamiento (CRUD en Rust, el cálculo del agrupamiento en sí corre en el
  frontend sobre la lista que `list_dir` ya trajo).
- `src-tauri/src/apps.rs` — apps instaladas vía `.desktop` (listar,
  renombrar con un override local en `~/.local/share/applications`, crear
  accesos directos, ícono custom de carpeta).
- `src-tauri/src/downloads_view.rs` — detección de juegos/apps de
  Steam/Heroic/Flatpak/AppImage para la sección que aparece debajo de
  Descargas cuando el toggle "vista simple" está prendido.
- `src-tauri/src/dev_updater.rs` — "Actualizar desde desarrollo": hash del
  código fuente + build + relanzar, para el botón de Preferencias.
- `src/lib/store.ts` — estado central (pestañas, selección, portapapeles,
  `showHidden`, `simpleMode`), pub/sub a mano, sin framework.
- `src/components/` — UI armada a mano (`createXxx(): HTMLElement`).

## Roadmap

Ver [ROADMAP.md](ROADMAP.md) — todo lo de integración con el shell del
sistema (reemplazar Dolphin como explorador default, atajo tipo "Meta+E",
diálogos "Abrir archivo" de otras apps) quedó para una siguiente ronda,
documentado ahí con lo que es realista vs. lo que no.
