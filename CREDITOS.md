# Créditos y licencia

Waypoint Explorer es software libre y gratuito, publicado bajo la **licencia MIT** (ver el archivo `LICENSE`).

Puedes usarlo, copiarlo, modificarlo, publicarlo y hasta venderlo. La única condición es de crédito:

> Si copias, modificas o publicas este programa o parte de su código (por ejemplo, haciendo un fork),
> debes conservar el aviso de derechos de autor y el texto de la licencia MIT, y dar crédito visible al
> proyecto original: **Waypoint Explorer, de Amariless**, con un enlace al repositorio de origen.

Una forma sencilla de cumplirlo es dejar el archivo `LICENSE` tal cual y poner en tu README una línea como:

> Basado en Waypoint Explorer de Amariless (https://github.com/Amariless/waypoint-explorer-releases).

## Software de terceros

Waypoint Explorer usa bibliotecas de código abierto con licencias permisivas (MIT, Apache 2.0, ISC, Zlib y
similares), entre ellas GTK 4 y relm4 para la interfaz, `syntect` y `two-face` para colorear código, y `trash`,
`notify`, `zip`, `quick-xml` y `ignore` para el trabajo con archivos. Cada una conserva su propia licencia.
La lista completa se obtiene con `cargo metadata` en la carpeta del proyecto.
Algunas funciones usan herramientas externas opcionales que no se distribuyen con el programa (`7z`,
`ffmpeg`, `imagemagick`, `poppler`, etc.), cada una con su propia licencia.
