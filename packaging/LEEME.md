# Empaquetado

Estado de cada formato (lo que se probó de verdad y lo que no):

| Formato | Estado | Dónde |
|---|---|---|
| Binario suelto + `install.sh` | Es lo que publica `release.sh`. Pide GTK 4.12 o más nuevo y glibc 2.39 en el sistema | raíz del repo |
| AppImage con GTK4 incluido | Construido y arrancado en un contenedor limpio de Ubuntu 22.04 (hasta `--version`) y con ventana en el banco del portátil | `appimage/` |
| Flatpak | Manifiesto escrito, **sin compilar** (no hay `flatpak-builder` en esta máquina y no se instalan paquetes) | `flatpak/` |
| Arch/AUR (`-bin`) | `PKGBUILD` sin probar con `makepkg` | `PKGBUILD` |

## AppImage

```bash
packaging/appimage/build.sh [carpeta-de-salida]     # necesita Docker; no instala nada en el sistema
```

- Se compila en Ubuntu 22.04 (glibc 2.35): corre en cualquier sistema con glibc 2.35 o más nuevo (Mint 21,
  Ubuntu 22.04, Debian 12 y posteriores). La base trae GTK 4.6 y la app pide 4.12, así que el contenedor
  compila GLib 2.78 y GTK 4.12.5 (y Wayland 1.22 / wayland-protocols 1.32, solo para compilar). La primera
  vez tarda unos minutos; las siguientes reutilizan la caché de Docker.
- **No lleva `libwayland-client.so.0`** (ni libGL/EGL, libdrm, fontconfig, freetype, harfbuzz, libX11, libxcb ni libc):
  vienen del sistema. Un cliente Wayland viejo dentro del paquete contra un compositor nuevo deja la ventana en negro.
- El sistema que lo ejecute necesita lo que cualquier escritorio ya trae: fontconfig, freetype, harfbuzz, libwayland-client,
  libwayland-egl, libX11, libxcb (+ render y shm), libGL/libEGL. En un Ubuntu 22.04 mínimo se comprobó con:
  `libfontconfig1 libfreetype6 libharfbuzz0b libwayland-client0 libwayland-egl1 libx11-6 libxcb1 libxcb-render0 libxcb-shm0 libgl1 libegl1`.
- Tamaño: unos 15 MB comprimido (39 MB abierto).
- `appimagetool` se descarga de su release `continuous` dentro del contenedor (no queda en el sistema).
  Para un paquete que se vaya a publicar, conviene fijar esa descarga a una versión y comprobar su suma.
- Dentro de un AppImage el actualizador interno no reemplaza nada (el archivo es de solo lectura): muestra el motivo y
  abre la página de la versión. Para actualizar se baja el AppImage nuevo.
- Sin probar: otras distribuciones reales aparte de la máquina de desarrollo y el contenedor; Wayland nativo en un
  compositor distinto de KWin; la opción de integrar con `appimaged`/AppImageLauncher.
- No se agrega a `release.sh` a propósito: publicar un segundo artefacto es una decisión aparte.

## Flatpak

`flatpak/com.waypoint.explorer.yml` (runtime GNOME 47, que ya trae GTK 4.16). Un explorador de archivos tiene que ver todo
el disco, así que pide `--filesystem=host`: **no es una app aislada** y por eso Flathub puede no aceptarla tal cual
(las apps con acceso total necesitan justificación). Qué se pierde o cambia dentro del sandbox:

- Los comandos del sistema que la app lanza (`7z`, `ffmpeg`, `pdftoppm`, `plocate`, `git`, `xdg-mime`, `busctl`, terminales,
  LibreOffice) **no existen** en el sandbox: comprimir/extraer, miniaturas de documentos, vista previa de audio/PDF/Office,
  búsqueda indexada, estado de Git y «Abrir en terminal» dejan de funcionar salvo que se empaqueten dentro.
- Abrir con otras aplicaciones y la sección de apps instaladas ven solo las del Flatpak; no las del sistema.
- Poner Waypoint como explorador predeterminado y Meta+E (KDE) no se pueden hacer desde adentro.
- La papelera: la app usa `$XDG_DATA_HOME/Trash`, que en el sandbox apunta a `~/.var/app/com.waypoint.explorer`, no a la papelera real
  del usuario. Habría que redirigirla; sin eso, «borrar» no llega a la papelera de verdad. Es lo más grave y no se verificó.
- Notas, etiquetas y ajustes se guardan en `~/.var/app/com.waypoint.explorer/`, separados de una instalación normal.
- El actualizador interno se apaga (lo detecta `FLATPAK_ID`).
- Para Flathub hay que compilar sin red: generar `cargo-sources.json` con `flatpak-cargo-generator` (el manifiesto actual
  permite la red solo para pruebas locales).

Recomendación: el AppImage cubre mejor el caso «mi distro es vieja»; el Flatpak solo vale la pena si se acepta perder las funciones de la lista.

## Windows y macOS

GTK4 existe en ambos (en Windows con MSYS2 o gvsbuild; en macOS con Homebrew), pero no es viable sin un porte real: el núcleo
usa cosas propias de Linux (D-Bus, `xdg-*`, `.desktop`, `/proc`, `/dev/dri`, gio/udisks para unidades, KWin, `plocate`, la papelera
de freedesktop), el aspecto no es nativo (menús, diálogos y selector de archivos de GTK) y el empaquetado (instalador firmado,
notarización en macOS) es trabajo aparte. Hoy no se recomienda.

## Arch / CachyOS (`PKGBUILD`)

Paquete «-bin»: descarga el ejecutable de las releases públicas y lo instala en `/usr/bin` con su `.desktop` y sus iconos.
**Sin probar con `makepkg`.** Pendiente antes de subirlo al AUR: probar `makepkg` y `namcap`, y decidir la licencia
(hoy dice `custom`; el repo trae MIT). Con la app en `/usr/bin` el actualizador interno no intenta reemplazarse
(se comprueba que el binario sea escribible) y lo dice.
