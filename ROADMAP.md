# Roadmap

Este documento separa lo que ya está andando de lo que queda pendiente de
verdad. El entorno real donde corre esta app es **KDE Plasma sobre
Wayland** (Cachy OS) — confirmado a mano (Dolphin instalado,
`systemsettings`/`kbuildsycoca6` presentes, `XDG_CURRENT_DESKTOP=KDE`).
Eso importa porque varios mecanismos de integración son específicos de
GNOME o de KDE — no hay un solo camino que sirva para los dos.

## Ya implementado

**Núcleo**: explorar, pestañas, atrás/adelante, breadcrumb editable (clic
para escribir/pegar una ruta), abrir/eliminar (papelera real)/renombrar/
cambiar extensión, propiedades con permisos editables, vista previa
(imagen/audio/video/PDF/texto), copiar/cortar/pegar, buscar, marcadores,
unidades montadas (deduplicadas por dispositivo — no una por cada
subvolumen Btrfs), atajos de teclado, auto-refresh por filesystem watch.

**Notas y organización**: notas por archivo (tooltip) y carpeta (banner),
reglas de relación entre archivos configurables (`.blend`/`.blend1`,
texturas PBR) con agrupamiento visual tipo "fantasma", ocultar archivos a
mano + toggle general, vista simple (toggle global, no una pestaña
aparte) que decluttera cualquier carpeta y agrega la sección de apps/
juegos instalados debajo de Descargas.

**Íconos**: por extensión (categorías propias, no el tema del sistema —
ver "Fase 3" el porqué), especiales para Descargas/Escritorio/Imágenes/
Música/Vídeos, miniaturas reales para imágenes, y **personalizados de
verdad** tanto para carpetas (`.directory`, cross-explorador) como para
archivos sueltos (sidecar propio — Linux no tiene un mecanismo estándar
tipo `desktop.ini` para archivos individuales, así que ese caso solo se
ve dentro de esta app, está documentado en el propio menú).

**Aplicaciones**: listar, renombrar y cambiar el ícono de apps instaladas
(override local, no toca el paquete), lanzarlas con un clic, organizarlas
en **carpetas propias** (Preferencias → Aplicaciones instaladas — esta es
la alternativa real y funcionando a "reemplazar el menú de Windows", ver
el porqué de no tocar Kickoff más abajo), crear accesos directos.

**Integración con el sistema, como acciones explícitas** (nunca se
aplican solas al arrancar — las dispara el usuario a mano desde
Preferencias, porque cambian algo fuera de la ventana de la app):
- Atajo global configurable para abrir/enfocar la app (default
  `Ctrl+Alt+E`, el equivalente a "Win+E" — KDE reserva Meta sola para
  Kickoff, no se puede interceptar de forma segura, ver más abajo).
- Botón para ponerla como explorador de archivos predeterminado del
  sistema (`xdg-mime default ... inode/directory` — con esto, tanto
  "Abrir con" de Dolphin como cualquier app que pida abrir una carpeta
  usan esta app).

**Extra**: buscador de archivos duplicados (agrupa por tamaño, hashea
sha256 en streaming), "Abrir terminal acá" en el menú contextual.

**Build/instalación**: `build.sh` / `install.sh` / `uninstall.sh` —
instalación per-user real (sin sudo), registrada en el menú de
aplicaciones de KDE con ícono propio. Actualizador de desarrollo integrado
(Preferencias → "Actualizar desde desarrollo…").

## Lo que queda pendiente de verdad

### Diálogos "Abrir archivo" de otras apps

Es real y tiene nombre: **xdg-desktop-portal**. Las apps que lo respetan
(todo lo empaquetado como Flatpak, la mayoría de las apps GTK4/Qt6
modernas) piden el diálogo de archivo a través de un backend de portal
registrado en el sistema — hoy en KDE eso es `xdg-desktop-portal-kde`.
Implementar un backend propio (`org.freedesktop.impl.portal.FileChooser`
sobre D-Bus) y registrarlo es factible pero es un **proyecto aparte**, no
una función más de esta app: un servicio D-Bus corriendo siempre en
segundo plano, con su propio ciclo de vida, independiente de si esta
ventana está abierta o no. **Riesgo: medio** — un backend de portal roto
puede hacer que CUALQUIER app que pida abrir/guardar un archivo se
cuelgue hasta reiniciar el servicio, así que hay que probarlo con mucho
cuidado antes de confiar en él para el uso diario. **Límite real, no
evitable**: apps que arman su propio diálogo nativo sin pasar por el
portal (mucho software Qt5/GTK3 viejo, la mayoría del software con
licencia propietaria) nunca van a usar esta app, no importa qué tan bien
esté implementado el backend.

### Reemplazar el menú de "Windows" (Kickoff/launcher de KDE) — literal

Esto sigue **sin recomendarse** tal como se pidió originalmente: KDE no
tiene un mecanismo soportado para que una app de terceros reemplace
Kickoff al apretar la tecla Meta — los reemplazos que existen se instalan
como *widget de Plasma* (`plasmoid`, QML/C++ sobre las APIs de Plasma),
un tipo de proyecto totalmente distinto a esta app Tauri. Lo que SÍ se
armó y cumple el espíritu del pedido sin tocar el shell del sistema: la
vista de "Aplicaciones instaladas" (Preferencias) con carpetas propias +
lanzar apps con un clic, más el atajo global configurable — juntos hacen
de "menú personalizado" sin pisar Kickoff.

## Fase 3 — ideas no pedidas explícitamente, quedan anotadas

- **Analizador de espacio en disco** (treemap tipo Baobab/WizTree).
- **Vista dividida (dual-pane)**: dos paneles lado a lado para arrastrar
  entre carpetas sin ida y vuelta, tipo Total Commander.
- **Íconos reales del tema del sistema (Breeze)** en vez de las
  categorías propias actuales — resolver por mimetype vía freedesktop
  icon naming spec. Evaluado y pospuesto a propósito: requiere mapear
  mimetype → nombre de ícono genérico (spec de shared-mime-info) y
  resolverlo contra el tema instalado, con fallbacks que pueden fallar o
  verse inconsistentes entre sí — el set actual (por categoría, siempre
  consistente) cubre el pedido original ("detectar la extensión y poner
  su ícono") sin ese riesgo. Si en algún momento se nota que Explorador
  se ve "distinto" al resto de las apps KDE, retomar esto.
- **Caché de miniaturas en disco** (spec de thumbnails freedesktop,
  `~/.cache/thumbnails`) — hoy las miniaturas de imagen se recalculan al
  listar la carpeta; para carpetas con cientos/miles de fotos, cachear
  evitaría releerlas cada vez.
- **Etiquetas de color** (tipo Finder) además de las notas de texto.
- **Historial "recientes"** cruzando todas las pestañas.
- **Sistema de plugins**: la mayoría de los módulos de Rust ya están
  separados por responsabilidad (`fs_ops`, `relations`, `apps`,
  `downloads_view`, `duplicates`...) — un plugin system real requeriría
  definir una interfaz estable antes de que crezca más, vale la pena
  pensarlo temprano si esto va a seguir creciendo.
