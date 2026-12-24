# Empaquetado

Qué publica `release.sh` y qué se probó de verdad (2026-12-23, contenedores Docker con Xvfb, sin GPU):

| Formato | Pide | Probado en |
|---|---|---|
| `Waypoint-Explorer-x86_64.AppImage` (GTK 4.12 incluido, 19 MB) | glibc 2.35 o más nueva, y lo que cualquier escritorio ya trae (ver abajo) | Ubuntu 22.04 mínimo, Debian 12, Fedora 42, Arch, openSUSE Tumbleweed: arranca y dibuja la bienvenida |
| `waypoint-explorer_<v>_amd64.deb` | glibc 2.35, GTK 4.12 | instala y arranca (`--version`) en Ubuntu 24.04 y Debian 13; en Debian 12 el gestor lo rechaza por las dependencias, como debe |
| `waypoint-explorer-<v>-1.x86_64.rpm` | glibc 2.35, GTK 4.12 | instala y arranca en Fedora 42, Fedora 44 y openSUSE Tumbleweed |
| `waypoint-explorer-linux-x86_64.tar.gz` + `instalar.sh` | glibc 2.35, GTK 4.12 | es lo que baja el actualizador interno |
| Arch/AUR (`PKGBUILD`, paquete «-bin») | | `makepkg` probado con un tar.gz local (2026-12-23); falta `namcap` y la descarga real |

**Flatpak: no se ofrece.** Un explorador de archivos necesita ver todo el disco y lanzar herramientas del sistema (`7z`, `ffmpeg`,
`plocate`, `git`, terminales); dentro del sandbox no existen y la papelera real tampoco se alcanza. Se retiró el manifiesto.

Todo se arma con `./release.sh` (el AppImage y el `.rpm` piden Docker; `--sin-paquetes` publica solo el tar.gz).
Se firman con minisign el tar.gz y el AppImage si existe `~/.tauri/waypoint-updater.key` (ver `release.sh` y «Firmas»).

## AppImage

```bash
packaging/appimage/build.sh [carpeta-de-salida]     # necesita Docker; no instala nada en el sistema
```

- Se compila en Ubuntu 22.04 (glibc 2.35). La base trae GTK 4.6 y la app pide 4.12, así que el contenedor compila GLib 2.78,
  GTK 4.12.5, Wayland 1.22 / wayland-protocols 1.32 (solo para compilar), dconf 0.40 y un libxml2 sin ICU (con el de Ubuntu el
  paquete pesaba 31 MB por los datos de ICU que arrastraba librsvg). La primera vez tarda unos minutos.
- Lleva el módulo de dconf de GSettings (sin él una GLib propia no ve el tema, los íconos, la letra ni los botones de ventana del
  escritorio) y los cargadores de imágenes de gdk-pixbuf con SVG (íconos simbólicos). `AppRun` arma en cada arranque el caché de
  cargadores con la ruta de esta copia.
- **No lleva** `libwayland-client`, libGL/EGL, libdrm, fontconfig, freetype, harfbuzz, libX11, libxcb ni libc: vienen del sistema.
  Un cliente Wayland viejo dentro del paquete contra un compositor nuevo deja la ventana en negro. Lo que hace falta en un sistema
  mínimo: `libfontconfig1 libfreetype6 libharfbuzz0b libwayland-client0 libwayland-egl1 libx11-6 libxcb1 libxcb-render0 libxcb-shm0 libgl1 libegl1`.
- `appimagetool` va fijo en la 1.9.1 y el runtime en type2-runtime 20251108 (estático, sin libfuse2: Fedora 45 y Ubuntu 26.04 ya no la traen), los dos con su suma SHA-256 (`inside.sh`); si una descarga no coincide, el empaquetado se detiene.
- Se actualiza solo: el actualizador baja `Waypoint-Explorer-x86_64.AppImage` de la release, comprueba suma y firma, comprueba que el nuevo
  arranque y recién entonces lo renombra encima del archivo (si la carpeta es escribible; si no, abre la página de la versión).
- Sin probar: Wayland nativo en un compositor distinto de KWin con el AppImage; integración con `appimaged`/AppImageLauncher.
- Íconos simbólicos: el programa lleva 56 de reserva (Material Design Icons, Apache 2.0, `app/icons-fallback/`, `symbolic_fallback.rs`) que solo se usan si el tema del sistema no trae el suyo, así que tampoco faltan en un sistema con solo hicolor.

## .deb y .rpm

```bash
packaging/native/build.sh [carpeta-de-salida]
```

El `.deb` se arma a mano (ar + tar, sin dpkg); el `.rpm` en un contenedor de Fedora con `rpmbuild`. Instalan en `/usr` (el actualizador interno
ve que lo gestiona el sistema y solo avisa). Piden la misma base que el binario suelto, que se compila con glibc 2.35: Debian 13, Ubuntu 24.04,
Mint 22, Fedora 40, openSUSE Tumbleweed y más nuevos. Para sistemas más viejos, el AppImage.

## Firmas

Las actualizaciones se firman con minisign en el formato de Tauri (`tauri signer`). La clave privada (`~/.tauri/waypoint-updater.key`, o la que indique
`WAYPOINT_UPDATER_KEY`) nunca entra al repositorio; la pública va en `app/updater.pub`. `packaging/sign.sh ARCHIVO CLAVE` firma con `tauri signer`, `minisign` o `rsign`
(la contraseña, si tiene, en `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`). `release.sh` se detiene con un mensaje claro si falta la clave pública o la privada, y `app/build.rs` también
(variable `WAYPOINT_RELEASE`); `WAYPOINT_ALLOW_UNSIGNED=1` lo salta para pruebas. Probado con una clave de prueba hecha con `tauri signer`: el verificador acepta su firma y rechaza un archivo con un byte cambiado.

## Paquetes desde el contenedor

El binario del tar.gz, el .deb y el .rpm sale del mismo contenedor Ubuntu 22.04 que el AppImage (`/out/waypoint-explorer`), así que solo pide glibc 2.35.
`packaging/native/build.sh` recibe ese binario con `WAYPOINT_BIN` y calcula la dependencia de libc6 con `objdump`.

## Windows y macOS

GTK4 existe en ambos (en Windows con MSYS2 o gvsbuild; en macOS con Homebrew), pero no es viable sin un porte real: el núcleo
usa cosas propias de Linux (D-Bus, `xdg-*`, `.desktop`, `/proc`, `/dev/dri`, gio/udisks para unidades, KWin, `plocate`, la papelera
de freedesktop), el aspecto no es nativo (menús, diálogos y selector de archivos de GTK) y el empaquetado (instalador firmado,
notarización en macOS) es trabajo aparte. Hoy no se recomienda.

## Arch / CachyOS (`PKGBUILD`)

Paquete «-bin»: descarga el ejecutable de las releases públicas y lo instala en `/usr/bin` con su `.desktop` y sus iconos.
**`makepkg` probado (paquete y metadatos correctos, tar.gz local); `namcap` no estaba instalado.** Pendiente antes de subirlo al AUR: probar `makepkg` y `namcap`, y decidir la licencia
(hoy dice `custom`; el repo trae MIT). Con la app en `/usr/bin` el actualizador interno no intenta reemplazarse
(se comprueba que el binario sea escribible) y lo dice.
