# Waypoint Explorer

Explorador de archivos de escritorio para Linux (KDE Plasma / Cachy OS,
Wayland), hecho con GTK4 + relm4 (Rust). Nació como una app Tauri 2 +
TypeScript que se retiró del repositorio (recuperable del historial de git).
La interfaz está en español, inglés, portugués, francés y alemán (Preferencias, Apariencia, Idioma).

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
`~/.local/`) — copia el binario a `~/.local/bin/waypoint-explorer`, un ícono a
cada tamaño del tema de íconos, y un `.desktop` a
`~/.local/share/applications/`. CachyOS es Arch y esto no es un paquete
pacman, así que este es el camino real para que "Waypoint Explorer" aparezca en
el menú de aplicaciones de KDE con su ícono, buscable por nombre — no
depende de ningún gestor de paquetes que esta distro no tenga.

La app tiene dos formas de actualizarse desde adentro:

- **Preferencias, Sistema, Buscar actualizaciones**: consulta la última
  release del repo público (ver "Repositorios" más abajo), la descarga y
  reemplaza su propio binario. Ver `app/src/updater.rs`.
- **Preferencias, Herramientas, Actualizar desde build…**: solo para
  desarrollo. Compila una carpeta de código fuente y se relanza con ese
  binario (`app/src/preferences.rs::show_dev_updater`).

Para ponerla como explorador predeterminado (incluye el atajo Meta+E bajo
KDE/KWin): dentro de la app, menú "…" de la barra de comandos → Preferencias →
Sistema → "Waypoint Explorer predeterminado y Meta+E".

## Estructura

- `core/` — núcleo de sistema de archivos, sin nada de UI: listar,
  propiedades, renombrar, copiar/mover, papelera (real, vía spec XDG —
  `trash` crate), búsqueda, unidades montadas, notas, marcadores, reglas
  de agrupamiento, apps `.desktop`, detección de juegos/apps de
  Steam/Heroic/Flatpak/AppImage, temas de íconos.
- `core/src/sidecar.rs` — almacenamiento JSON en
  `~/.local/share/waypoint-explorer/` para todo lo que Linux no tiene forma
  nativa de pegar al archivo: notas, ocultos propios de la app,
  marcadores. Se indexa por ruta absoluta canónica — ver el comentario
  grande ahí sobre la limitación de mover/renombrar desde AFUERA de esta
  app.
- `app/` — interfaz GTK4 + relm4 sobre `core/`. `app/src/main.rs` es el
  componente principal (ventana, barra de título con pestañas, listado,
  menús); el resto son módulos propios: `commandbar.rs` (segunda fila de
  herramientas), `vlist.rs` (listas virtualizadas de lista/grilla),
  `preferences_window.rs`, `i18n.rs` (traducciones, archivos en
  `app/i18n/`), `icon_theme_dialog.rs`, `rules_dialog.rs`, `sidebar.rs`,
  `split_pane.rs`...
- `docs/banco-de-pruebas/` — banco aislado (KWin virtual + inyector de
  mouse/teclado) para probar la interfaz sin tocar el escritorio real.

## Idiomas

El texto original está en español. `tr("...")` (en `app/src/i18n.rs`)
devuelve la traducción, y los textos armados con `format!` se traducen al
mostrarse con `tr_dyn`, usando plantillas con `{}` en el archivo del idioma.
Cada idioma es `app/i18n/<código>.txt`, una línea `español<TAB>traducción`.
Para sumar uno: crear el archivo y registrarlo en `LANGUAGES` y `table_for`.
Las plantillas con varios huecos pueden usar `{1}`, `{2}`... en la traducción para elegir el hueco por posición
(sirve cuando el orden de las palabras cambia). Si dos plantillas encajan con un texto, gana la que tiene más texto fijo.
Los archivos `pt.txt`, `fr.txt` y `de.txt` se armaron a partir de `en.txt`: al agregar una frase nueva hay que sumarla a los cinco.

## Repositorios y publicación

- **Código fuente** (privado): `Amariless/waypoint-explorer`. Este repositorio.
- **Ejecutables y código fuente** (público): `Amariless/waypoint-explorer-releases`. Solo tiene un
  README y las releases. Cada release lleva el binario y `waypoint-explorer-source.tar.gz`
  (una copia del código sin historial, armada por `source-package.sh` con una lista fija de
  archivos; las notas de trabajo, el banco de pruebas y `CLAUDE.md` no salen). La fuente de verdad
  del README público (en inglés) es `docs/README-publico.md`; si cambia, hay que copiarlo a mano al repo
  público. El README del paquete de código es `docs/README-codigo-fuente.md`.

La versión es la de `app/Cargo.toml` (y `core/Cargo.toml`, que va igual) y la etiqueta de cada release
es `vX.Y.Z`. El actualizador de la app compara su versión contra la de la última release. Hasta la
v0.2.0 las etiquetas eran `build-<número>` (la hora Unix de la compilación, `app/build.rs`, que se
sigue calculando para fechar la copia en «Acerca de»); la app entiende las dos.

Para publicar una versión nueva: subir `version` en `app/Cargo.toml` y `core/Cargo.toml`, y

```bash
./release.sh "Notas de esta versión"
```

La primera release con este esquema se publica con `./release.sh --puente "notas"`: sale titulada
`v0.2.0` pero con una etiqueta `build-<número>`, para que las copias anteriores (que no entienden
`vX.Y.Z`) puedan actualizarse una última vez.

El script compila en release, arma `waypoint-explorer-linux-x86_64.tar.gz`
(binario, íconos, `instalar.sh` y `desinstalar.sh`) y lo sube con `gh`.

## Contexto para retomar el proyecto en otra sesión

- [CLAUDE.md](CLAUDE.md): entorno real, ciclo de desarrollo obligatorio,
  mapa del código y todos los gotchas ya pisados (gestos de GTK, CSS,
  timing de layout). Leer primero.
- [ROADMAP.md](ROADMAP.md): lo implementado y lo pendiente.
- [INVESTIGACION-mejoras.md](INVESTIGACION-mejoras.md): librerías
  recomendadas, revisión de UI y UX, funciones que faltan.
- [auditoria-ui-ux-rediseno.md](auditoria-ui-ux-rediseno.md): auditoría de
  diseño anterior.
- [docs/notas-de-sesion/](docs/notas-de-sesion/): copia de las notas de
  trabajo de las sesiones anteriores (bugs reportados, qué se arregló, qué
  quedó abierto).
- `graphify-out/`: grafo de conocimiento del código (`GRAPH_REPORT.md`,
  `graph.json`).

## Roadmap

Ver [ROADMAP.md](ROADMAP.md).

## Licencia

MIT, libre y gratuita (ver [LICENSE](LICENSE)). Si lo bifurcas o redistribuyes hay que
conservar el aviso de copyright y dar crédito visible a "Waypoint Explorer, de Amariless"
(detalle en [CREDITOS.md](CREDITOS.md)).
