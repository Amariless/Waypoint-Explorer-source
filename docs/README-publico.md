# Waypoint Explorer

Waypoint Explorer es un explorador de archivos para Linux, hecho con GTK4 y Rust. Pensado para KDE Plasma sobre Wayland, aunque funciona en otros escritorios que tengan GTK4.

Este repositorio solo contiene los ejecutables. En la pestaña **Releases** está siempre la última versión.

## Qué hace

**Navegación**
- Pestañas de ancho parejo, con ícono de carpeta, que se pueden arrastrar a una ventana propia y volver a unir.
- Las pestañas se animan al abrirse y cerrarse, y se reparten el ancho disponible.
- Dos filas de herramientas: arriba atrás, adelante, subir, actualizar, la ruta y el buscador; debajo una barra de comandos con Nuevo, cortar, copiar, pegar, renombrar, enviar, eliminar, extraer, Ordenar, Ver y un menú con más opciones. La barra se puede personalizar o reemplazar por el diseño de una sola fila.
- Vista de lista y de grilla, con zoom usando Ctrl y la rueda del mouse. Cada carpeta puede recordar su propia vista, orden y zoom.
- Pantalla dividida con dos paneles independientes.
- Barra de ruta con migas de pan que se puede editar escribiendo o pegando una ruta.
- Barra lateral con carpetas del usuario, favoritos, marcadores, etiquetas, carpetas recientes, unidades montadas y lugares de red. Las secciones se pueden reordenar y esconder.
- Panel de carpetas en árbol (F7) y panel de información con vista previa y datos del archivo (F11).
- Conexión a servidores sftp, ftp, smb y webdav, y apertura de carpetas como administrador.
- Vista compacta, y agrupar por tipo, fecha o tamaño.
- Búsqueda por nombre y por contenido, en la carpeta actual o en subcarpetas, con filtros de tipo, tamaño y fecha, y en todo el equipo si tienes `plocate`. Ignora mayúsculas y acentos, acepta varias palabras y comodines como `*.png`. Las búsquedas se pueden guardar en la barra lateral.

**Archivos**
- Copiar, cortar, pegar y arrastrar y soltar, con barra de progreso y botón para cancelar. Al comprimir y extraer también se ve el avance.
- Papelera real, con restaurar (recrea la carpeta original si ya no existe) y vaciado automático por antigüedad.
- Confirmación de borrado según el caso: solo pregunta cuando son muchos archivos, una carpeta grande o algo que no pasa por la papelera.
- Al dejar el mouse sobre un archivo se ve un resumen: tipo, tamaño o cantidad de elementos, fechas de creación y modificación y datos propios del tipo.
- Renombrado en el mismo lugar, renombrado en lote y deshacer de la última acción.
- Selección múltiple con Ctrl, Shift y arrastrando sobre el espacio vacío, también mientras se desplaza la lista.
- Comprimidos (zip, 7z, tar y otros) que se recorren como carpetas.
- Detección de carpetas sin permiso, marcadas con un candado. Los enlaces simbólicos llevan una flecha sobre el ícono.
- Etiquetas de color (también compatibles con otras aplicaciones del escritorio), "Enviar a...", "Abrir con" con las aplicaciones recientes y comparación de dos archivos o dos carpetas.
- Si un archivo tiene en el nombre caracteres que no son válidos (pasa con zips viejos o discos de Windows), el clic derecho ofrece "Corregir nombre".
- Copias que se pueden pausar, cola de operaciones y verificación opcional de lo copiado.

**Organización**
- Notas en cualquier archivo o carpeta.
- Archivos relacionados agrupados bajo uno principal, por ejemplo un `.blend` con sus copias de seguridad o un mapa de texturas con su base. Las reglas se pueden editar.
- Ocultar archivos y carpetas sin cambiar su nombre.
- Vista simple, que esconde lo que no hace falta ver en Descargas. Aparte se puede activar la sección de aplicaciones y juegos instalados de Steam, Heroic, Flatpak y AppImage que se muestra debajo de Descargas.
- Renombrar los accesos de aplicaciones instaladas sin tocar el paquete original.
- Iconos propios por carpeta o archivo, y temas de iconos editables. Vienen varios temas incluidos: carpetas de colores e iconos de Breeze y Adwaita.

**Vista previa y detalles**
- Miniaturas de imágenes, videos, documentos (PDF y similares), portadas de audio y archivos de Blender.
- Imágenes AVIF, WebP, HEIC, SVG, RAW de cámara y muchos otros formatos, si están instaladas las herramientas opcionales.
- Vista previa rápida con la barra espaciadora: imágenes, video (clic para pausar), música con reproductor, PDF por páginas, documentos (docx, odt, xlsx, pptx, rtf, markdown, csv) con su formato y código con colores según el lenguaje.
- Propiedades en pestañas: general, permisos (también para todo el contenido de una carpeta, con los permisos extendidos si los hay), sumas de verificación y detalles propios de cada tipo de archivo. Con varios elementos seleccionados muestra el total.

**Herramientas**
- Atajos de teclado para casi todo (F1 muestra la lista), por ejemplo Ctrl+N para una ventana nueva y Ctrl+Mayús+C para copiar la ruta.
- Buscador de archivos duplicados.
- Analizador de espacio en disco.
- Abrir una terminal en la carpeta actual.
- Si es tu explorador predeterminado, la opción "Mostrar en la carpeta" de otras aplicaciones (navegadores, Discord, Steam y similares) abre una pestaña en Explorador.
- Preferencias para el idioma (español, inglés, portugués, francés y alemán), el tema claro u oscuro, el estilo del resaltado de lo seleccionado (neutro, suave, contorno o acento), el diseño de las barras, la carpeta de inicio, las confirmaciones de borrado y la búsqueda.

## Requisitos

- Linux de 64 bits con GTK 4.12 o más nuevo y glibc 2.39 o más nueva. Eso incluye Arch y derivadas (CachyOS, Manjaro, EndeavourOS), Ubuntu 24.04 y posteriores, Linux Mint 22, Debian 13, Fedora 40 y posteriores y openSUSE Tumbleweed. En distribuciones más viejas (Ubuntu 22.04, Debian 12) no arranca por la versión de las bibliotecas del sistema.
- Funciona en Wayland y en X11, con cualquier escritorio que tenga GTK 4. Los íconos usan el tema del sistema (KDE, GNOME y otros).
- Meta+E como atajo global solo se puede asignar en KDE Plasma; en otros escritorios se asigna a mano desde la configuración de atajos del sistema.

Herramientas opcionales. Si faltan, la función correspondiente simplemente no aparece:

| Herramienta | Para qué sirve |
|---|---|
| `p7zip` o `7zip` (`7z`, `7zz`, `7za`) | Recorrer y modificar comprimidos |
| `ffmpeg`, `ffmpegthumbnailer` | Miniaturas de video y de formatos de imagen poco comunes |
| `imagemagick` | Miniaturas de PSD, TIFF, RAW y otros |
| `librsvg` (`rsvg-convert`) | Miniaturas de SVG |
| `libavif` (`avifdec`) | Miniaturas de AVIF |
| `exiv2` | Datos EXIF de fotos |
| `poppler` (`pdfinfo`) | Datos de archivos PDF |

En Arch y derivadas:

```bash
sudo pacman -S p7zip ffmpeg ffmpegthumbnailer imagemagick librsvg libavif exiv2 poppler
```

## Instalación

1. Descarga `waypoint-explorer-linux-x86_64.tar.gz` desde la última release.
2. Extráelo y ejecuta el instalador:

```bash
mkdir waypoint-explorer && tar -xzf waypoint-explorer-linux-x86_64.tar.gz -C waypoint-explorer
cd waypoint-explorer
./instalar.sh
```

El instalador no pide permisos de administrador. Copia el programa a `~/.local/bin`, registra el ícono y agrega "Waypoint Explorer" al menú de aplicaciones.

Para usarlo como explorador predeterminado y con el atajo Meta+E (solo KDE Plasma), abre el menú de tres puntos de la barra de comandos, **Preferencias, Sistema, Waypoint Explorer predeterminado y Meta+E**.

## Actualizar

Al abrir la app, si hay una versión nueva aparece un aviso con el botón **Instalar y reiniciar**. Para eso la app consulta GitHub; se puede apagar en **Preferencias, Sistema, Avisar cuando haya una versión nueva**.

También se puede buscar a mano en **Preferencias, Sistema, Buscar actualizaciones**, o desde una terminal:

```bash
waypoint-explorer --update
```

## Desinstalar

Desde la carpeta extraída:

```bash
./desinstalar.sh
```

Los datos de la app (notas, marcadores, preferencias) quedan en `~/.local/share/waypoint-explorer`. Puedes borrar esa carpeta si no los quieres conservar.

## Licencia

Waypoint Explorer es software libre y gratuito, con licencia MIT (archivo `LICENSE`). Puedes usarlo, modificarlo y compartirlo. Si haces un fork o reutilizas parte del código, debes conservar el aviso de derechos de autor y dar crédito al proyecto original, con un enlace a este repositorio. Los detalles están en `CREDITOS.md`.

## Problemas y sugerencias

Se pueden abrir desde la pestaña **Issues** de este repositorio.
