# Roadmap

Este documento separa lo que ya está andando de lo que queda pendiente de
verdad. El entorno real donde corre esta app es **KDE Plasma sobre
Wayland** (Cachy OS) — confirmado a mano (Dolphin instalado,
`systemsettings`/`kbuildsycoca6` presentes, `XDG_CURRENT_DESKTOP=KDE`).
Eso importa porque varios mecanismos de integración son específicos de
GNOME o de KDE — no hay un solo camino que sirva para los dos.

La app se reescribió por completo en GTK4 + relm4 (Rust puro, sin
webview) — la versión original en Tauri 2 + TypeScript se retiró del
repositorio (recuperable del historial de git). Este documento describe
la versión GTK4 actual.

## Ya implementado

**Núcleo**: explorar, pestañas (arrastrables a ventana propia y de
vuelta), atrás/adelante, breadcrumb editable, abrir/eliminar (papelera
real)/renombrar in-line (con confirmación al cambiar la extensión)/
cambiar extensión, propiedades, vista previa, copiar/cortar/pegar
(con atenuado visual de lo cortado), buscar (por nombre y por
contenido), marcadores, unidades montadas, atajos de teclado, carga
progresiva de carpetas grandes (en tandas, sin trabar la ventana).

**Arrastrar y soltar**: arrastrar archivos (lista y grilla, ícono de
arrastre propio) hacia otra carpeta del mismo listado, la barra lateral,
una pestaña, u otra ventana/panel de pantalla dividida — con resaltado
visual solo sobre destinos válidos.

**Selección**: clic simple/Ctrl/Shift + selección "por goma elástica"
(arrastrar desde espacio vacío), en lista y grilla.

**Vista dividida (dual-pane)**: dos paneles lado a lado, cada uno con su
propia navegación, para arrastrar entre carpetas sin ida y vuelta —
implementado (antes listado como pendiente en "Fase 3").

**Notas y organización**: notas por archivo/carpeta, reglas de relación
entre archivos configurables (`.blend`/`.blend1`, texturas PBR) con
agrupamiento visual tipo "fantasma", ocultar archivos a mano + toggle
general, vista simple (toggle global) con la sección de apps/juegos
instalados debajo de Descargas.

**Íconos**: resueltos contra el tema REAL instalado del sistema (Breeze)
vía freedesktop icon naming spec — no categorías propias (implementado,
antes listado como pendiente en "Fase 3"). Miniaturas reales para
imágenes (el archivo se usa directo como ícono, sin generar/cachear
nada aparte). Temas de íconos propios (crear/editar/activar, con tema
"Predeterminado" no borrable). Personalizados de verdad para carpetas
(`.directory`, cross-explorador) y archivos sueltos (sidecar propio).

**Aplicaciones**: listar/renombrar/lanzar apps instaladas (override
local, no toca el paquete), detección de juegos/apps de Steam/Heroic/
Flatpak/AppImage además del resto de apps `.desktop` normales, categorías
colapsables con ícono propio, crear accesos directos.

**Integración con el sistema**: botón para ponerla como explorador
predeterminado (`xdg-mime default ... inode/directory`) que además le
saca a Dolphin el atajo real de KWin Meta+E y se lo asigna a esta app vía
D-Bus (`kglobalaccel`, acción `_launch`) — confirmado de verdad
simulando el atajo.

**Extra**: buscador de duplicados (agrupa por tamaño, hashea sha256),
analizador de espacio en disco, "Abrir terminal acá".

**Build/instalación**: `build.sh` / `install.sh` / `uninstall.sh` —
instalación per-user real (sin sudo), registrada en el menú de
aplicaciones de KDE con ícono propio. Actualizador de desarrollo
integrado (botón ⚙ → "Actualizar desde build…").

## Lo que queda pendiente de verdad

- **Desplegable "Nuevo" con tipos de archivo** (vacío, texto, HTML,
  docx...) reemplazando el actual "Nuevo archivo" simple, más gestión de
  plantillas desde ahí mismo.
- **Color de carpeta predeterminada** en Propiedades (recolor del ícono
  de carpeta base, no un ícono custom entero).
- **Renombrado in-line + F2** para "Apps y juegos instalados" (hoy usa
  todavía un diálogo aparte — esa sección es un sistema de widgets
  distinto al de las filas normales).
- **Caché de miniaturas en disco** (spec de thumbnails freedesktop,
  `~/.cache/thumbnails`) — hoy se decodifica la imagen al vuelo cada vez
  que se dibuja; para carpetas con cientos/miles de fotos, cachear
  evitaría relecturas.
- **Miniaturas de PDF** — necesitan un motor de render aparte (no hay
  forma de mostrar el contenido de un PDF con un simple `set_from_file`
  como sí funciona con imágenes).
- **Etiquetas de color** (tipo Finder) además de las notas de texto.
- **Historial "recientes"** cruzando todas las pestañas.
- **Atajo global para abrir/enfocar la app** (más allá de Meta+E, que ya
  funciona) — pendiente de evaluar un mecanismo real bajo KWin/Wayland.
