# Créditos y licencia

Waypoint Explorer es software libre y gratuito, publicado bajo la **licencia MIT** (ver el archivo `LICENSE`).

Puedes usarlo, copiarlo, modificarlo, publicarlo y hasta venderlo. La única condición es de crédito:

> Si copias, modificas o publicas este programa o parte de su código (por ejemplo, haciendo un fork),
> debes conservar el aviso de derechos de autor y el texto de la licencia MIT, y dar crédito visible al
> proyecto original: **Waypoint Explorer, de Amariless**, con un enlace al repositorio de origen.

Una forma sencilla de cumplirlo es dejar el archivo `LICENSE` tal cual y poner en tu README una línea como:

> Basado en Waypoint Explorer de Amariless (https://github.com/Amariless/Waypoint-Explorer).

## Software de terceros

Waypoint Explorer usa bibliotecas de código abierto con licencias permisivas (MIT, Apache 2.0, ISC, Zlib y
similares), entre ellas GTK 4 y relm4 para la interfaz, `syntect` y `two-face` para colorear código, y `trash`,
`notify`, `zip`, `quick-xml` y `ignore` para el trabajo con archivos. Cada una conserva su propia licencia.
La lista completa se obtiene con `cargo metadata` en la carpeta del proyecto.
Algunas funciones usan herramientas externas opcionales que no se distribuyen con el programa (`7z`,
`ffmpeg`, `imagemagick`, `poppler`, etc.), cada una con su propia licencia.

## Tipografía, íconos y firmas

- **Archivo** (tipografía opcional que va dentro del programa): Omnibus-Type, licencia SIL Open Font License 1.1
  (`app/fonts/OFL-Archivo.txt`).
- **Papirus** (paquete de íconos que el usuario puede descargar desde Preferencias o la bienvenida): Papirus Development Team,
  GPL-3.0. No viaja con el programa: se baja aparte de su repositorio oficial (`github.com/PapirusDevelopmentTeam/papirus-icon-theme`),
  con una versión fija y su suma SHA-256 comprobada, y se guarda con su `LICENSE` y `AUTHORS`.
- **Material Design Icons** (íconos simbólicos de reserva que viajan con el programa, `app/icons-fallback/`): Pictogrammers, licencia Apache 2.0
  (`app/icons-fallback/LICENSE-Apache-2.0.txt`, origen y lista en `ORIGEN.txt`). Solo se usan cuando el tema de íconos del sistema no trae el suyo.
- **minisign-verify** (comprobar la firma de las actualizaciones): Frank Denis, licencia MIT.
- **appimagetool** (solo al empaquetar, no va dentro): proyecto AppImage, licencia MIT.

## El AppImage

El AppImage incluye bibliotecas de terceros con sus propias licencias, entre ellas GTK 4, GLib, Pango, Cairo, gdk-pixbuf y
librsvg (LGPL 2.1 o posterior), libxml2, libpng, libjpeg-turbo y otras (MIT o similares). Su código fuente está en los
proyectos de origen; las versiones exactas son las del `Dockerfile` de `packaging/appimage/`.
