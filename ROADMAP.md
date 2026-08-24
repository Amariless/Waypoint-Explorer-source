# Roadmap

Este documento separa lo que ya está andando (v1, "núcleo") de lo que
queda para rondas siguientes. El entorno real donde corre esta app es
**KDE Plasma sobre Wayland** (Cachy OS) — confirmado a mano (Dolphin
instalado, `systemsettings`/`kbuildsycoca6` presentes, `XDG_CURRENT_DESKTOP=KDE`).
Eso importa porque varios mecanismos de integración son específicos de
GNOME o de KDE — no hay un solo camino que sirva para los dos.

## v1 — ya implementado

- Explorar archivos/carpetas, pestañas, atrás/adelante, breadcrumb.
- Abrir / eliminar (papelera real) / renombrar / cambiar extensión.
- Propiedades (dueño, grupo, permisos editables, tamaño, fechas).
- Vista previa (imagen, audio, video, PDF, texto) — botón dedicado y barra
  espaciadora, no solo doble click.
- Notas por archivo (tooltip al pasar el mouse) y por carpeta (banner
  arriba al entrar).
- Detección de relaciones con reglas configurables (`.blend`/`.blend1`,
  mapas de textura PBR) — agrupamiento visual con "fantasma" que sigue al
  archivo principal mientras la operación (mover/eliminar) pase por esta
  app.
- Ocultar archivos/carpetas a mano (independiente de la convención `.`) +
  toggle general para mostrarlos en gris.
- Vista simple de Descargas + detección de apps/juegos de
  Steam/Heroic/Flatpak/AppImage.
- Accesos directos (`.desktop`), renombrado de apps instaladas (override
  local, no toca el paquete), ícono custom de carpeta (`.directory` +
  intento de `gio` por si hay Nautilus de por medio).
- Papelera real (listar/restaurar, spec XDG vía crate `trash`).
- Copiar/cortar/pegar, buscar, marcadores, unidades montadas, atajos de
  teclado (Ctrl+T/W/H/C/X/V/A, Alt+flechas, F5, Supr, Espacio).
- Auto-refresh cuando algo cambia en la carpeta abierta (crate `notify`).

## Fase 2 — integración con el sistema (KDE Plasma)

Nada de esto está implementado todavía. Se separa a propósito porque toca
configuración del sistema del usuario — hay que probarlo con cuidado en la
máquina real antes de confiar en que no rompe nada.

### Reemplazar Dolphin como explorador default

Sí es posible y no es invasivo — es el mecanismo estándar freedesktop:

```bash
xdg-mime default explorador.desktop inode/directory
```

Requiere que el `.desktop` de esta app esté instalado (lo arma
`tauri build` con el bundle `.deb`/AppImage) y declare
`MimeType=inode/directory;`. Con eso, tanto "Abrir con" del propio Dolphin
como cualquier app que pida abrir una carpeta usan esta app. **Riesgo:
bajo** — es reversible con el mismo comando apuntando a
`org.kde.dolphin.desktop`.

### Atajo tipo "Meta+E"

KDE no deja interceptar la tecla Meta sola sin reemplazar el launcher
completo (ver más abajo), pero SÍ se puede registrar un atajo global
convencional (ej. `Meta+E` o `Ctrl+Alt+E`) que lance esta app, vía
`kwriteconfig6` sobre `kglobalshortcutsrc`, o más simple: que el usuario lo
arme una vez a mano desde Configuración del Sistema → Atajos, apuntando al
`.desktop` de la app. **Riesgo: bajo**, pero conviene que lo confirme el
usuario a mano la primera vez en vez de escribirle el `kglobalshortcutsrc`
por código (un atajo mal armado puede pisar uno existente).

### Diálogos "Abrir archivo" de otras apps

Es real y tiene nombre: **xdg-desktop-portal**. Las apps que lo respetan
(todo lo empaquetado como Flatpak, la mayoría de las apps GTK4/Qt6
modernas) piden el diálogo de archivo a través de un backend de portal
registrado en el sistema — hoy en KDE eso es `xdg-desktop-portal-kde`.
Implementar un backend propio (`org.freedesktop.impl.portal.FileChooser`
sobre D-Bus) y registrarlo es factible pero es un módulo grande aparte
(servicio D-Bus corriendo siempre en segundo plano, no parte de la app
Tauri en sí). **Riesgo: medio** — un backend de portal roto puede hacer que
CUALQUIER app que pida abrir/guardar un archivo se cuelgue hasta reiniciar
el servicio. **Límite real, no evitable**: apps que arman su propio diálogo
nativo sin pasar por el portal (mucho software Qt5/GTK3 viejo, la mayoría
del software con licencia propietaria) nunca van a usar esta app, no
importa qué tan bien esté implementado el backend.

### Reemplazar el menú de "Windows" (Kickoff/launcher de KDE)

Esto es lo más invasivo de toda la lista y **no se recomienda** tal como
está planteado: KDE no tiene un mecanismo soportado para que una app de
terceros reemplace Kickoff al apretar la tecla Meta — los reemplazos que
existen (ej. otros launchers alternativos) se instalan como *widget de
Plasma* (`plasmoid`) que reemplaza el botón del panel, un tipo de proyecto
totalmente distinto a esta app (Tauri no aplica, sería QML/C++ o Python
sobre las APIs de Plasma). Alternativa razonable que si entra en el espíritu
del pedido sin tocar el shell del sistema: una vista/modal DENTRO de esta
app ("Aplicaciones", ya armada en v1 para renombrar) que el usuario abre
con su propio atajo global de KDE, organiza en carpetas propias, y lanza
apps desde ahí — sin pisar el Meta real ni reemplazar Kickoff.

## Fase 3 — ideas no pedidas explícitamente, quedan anotadas

- **Buscador de duplicados**: hash (sha256, ya hay un patrón para esto en
  Sonora con `sha2`) sobre una carpeta para encontrar archivos idénticos.
- **Analizador de espacio en disco** (treemap tipo Baobab/WizTree).
- **Vista dividida (dual-pane)**: dos paneles lado a lado para arrastrar
  entre carpetas sin ida y vuelta, tipo Total Commander.
- **Íconos reales del tema del sistema** en vez de los genéricos por
  categoría de v1 — usar el icon theme de KDE (Breeze) resuelto por mimetype
  vía freedesktop icon naming spec, no lucide.
- **Miniaturas reales** (thumbnail de la imagen/video en vez del ícono
  genérico) — spec de thumbnails freedesktop, cachear en
  `~/.cache/thumbnails`.
- **Etiquetas de color** (tipo Finder) además de las notas de texto.
- **Terminal embebida** / "Abrir terminal acá".
- **Historial "recientes"** cruzando todas las pestañas.
- **Sistema de plugins**: la mayoría de los módulos de Rust ya están
  separados por responsabilidad (`fs_ops`, `relations`, `apps`,
  `downloads_view`) — un plugin system real requeriría definir una interfaz
  estable antes de que crezca más, vale la pena pensarlo temprano si esto va
  a seguir creciendo.
