---
name: Waypoint Explorer
description: Explorador de archivos de escritorio para Linux, tranquilo y en capas, con un único acento azul.
colors:
  accent-sky: "#27AEEC"
  accent-on: "#FFFFFF"
  desk-dark: "#25272a"
  paper-dark: "#2a2c31"
  surface-dark: "#303237"
  hair-dark: "#3d4046"
  danger-dark: "#ff7b80"
  desk-light: "#EDF0F3"
  paper-light: "#FFFFFF"
  surface-light: "#F6F7F9"
  hair-light: "#DCE1E7"
  danger-light: "#c01c28"
  tag-red: "#e5484d"
  tag-orange: "#f08c3a"
  tag-yellow: "#e8c13a"
  tag-green: "#3fb36b"
  tag-blue: "#3b8eea"
  tag-violet: "#9b6bde"
  tag-gray: "#8a8f98"
typography:
  body:
    fontFamily: "Archivo, sans-serif"
    fontSize: "1em"
    fontWeight: 400
  title:
    fontFamily: "Archivo, sans-serif"
    fontSize: "1.15em"
    fontWeight: 700
  label:
    fontFamily: "Archivo, sans-serif"
    fontSize: "0.9em"
    fontWeight: 600
  caption:
    fontFamily: "Archivo, sans-serif"
    fontSize: "0.83em"
    fontWeight: 400
  path-mono:
    fontFamily: "IBM Plex Mono, monospace"
    fontSize: "0.9em"
    fontWeight: 400
rounded:
  xs: "3px"
  sm: "6px"
  md: "8px"
  card: "14px"
  pill: "999px"
spacing:
  xs: "4px"
  sm: "8px"
  md: "12px"
  lg: "16px"
components:
  toolbar-button:
    backgroundColor: "transparent"
    textColor: "currentColor"
    rounded: "{rounded.sm}"
    padding: "5px 10px"
  toolbar-button-primary:
    backgroundColor: "{colors.accent-sky}"
    textColor: "{colors.accent-on}"
    rounded: "{rounded.sm}"
    padding: "5px 10px"
  file-row-selected:
    backgroundColor: "{colors.accent-sky}"
    rounded: "{rounded.sm}"
  tab-pill:
    rounded: "{rounded.sm}"
    height: "32px"
  toast:
    backgroundColor: "{colors.surface-dark}"
    rounded: "{rounded.card}"
    padding: "12px 12px 12px 14px"
  crumb-bar:
    backgroundColor: "{colors.surface-dark}"
    rounded: "{rounded.sm}"
    padding: "3px 4px"
---

# Design System: Waypoint Explorer

## Overview

**Creative North Star: "El escritorio ordenado"**

La interfaz es un escritorio bien puesto: superficies tranquilas apiladas por tono (fondo, papel, superficie 2), líneas finas para separar y un solo acento azul que marca lo que importa (selección, pestaña activa, acción principal). Los archivos son lo único que debe llamar la atención; la interfaz se queda quieta detrás.

Todo se resuelve con capas de color y no con sombras. Es una aplicación de escritorio nativa (GTK4), así que respeta lo que el sistema ya hace bien (tamaño de letra, tema claro u oscuro, animaciones, idioma) y se descarta cualquier cosa que parezca una página web envuelta. Rechazos confirmados: que parezca un explorador de Windows (cinta enorme, menús apretados), una app web envuelta, un panel de control recargado, o algo que desentone con KDE y el resto de Linux.

**Key Characteristics:**
- Capas por tono, no por sombra; el acento azul es lo único saturado.
- Densidad media: filas compactas pero con aire (Compacta / Normal / Amplia elegible).
- Datos en columnas con cifras de ancho fijo; solo las rutas van en monoespaciada.
- Sin avisos que repitan lo evidente; el color se reserva para estado (selección, error, etiqueta).
- Tema claro y oscuro con la misma estructura, independiente del tema de KDE/GTK del usuario.

## Colors

Paleta fría y casi neutra: grises azulados para las capas y un azul cielo como único acento.

### Primary
- **Cielo de Acento** (#27AEEC): selección de archivos (a 28 % de opacidad), pestaña activa, acción principal de la barra, casillas, interruptores, goma elástica. Fijo en claro y oscuro; no se toma del acento del sistema.

### Neutral
- **Escritorio** (#25272a oscuro, #EDF0F3 claro): fondo recesado detrás de todo; también el fondo de la lista en oscuro.
- **Papel** (#2a2c31 / #FFFFFF): barra de título, barra de herramientas y panel lateral, como tarjetas elevadas por tono.
- **Superficie 2** (#303237 / #F6F7F9): fichas anidadas (migas, búsqueda, grupos de botones, avisos).
- **Pelo** (#3d4046 / #DCE1E7): separadores y bordes de 1 px.
- **Peligro** (#ff7b80 / #c01c28): acciones destructivas y errores.
- **Etiquetas** (rojo #e5484d, naranja #f08c3a, amarillo #e8c13a, verde #3fb36b, azul #3b8eea, violeta #9b6bde, gris #8a8f98): únicos colores de contenido; los pone el usuario.

### Named Rules
**La Regla del Acento Único.** Solo el azul cielo es acento. Los demás colores son de estado (error, éxito) o los elige el usuario (etiquetas, colores de carpeta).

**La Regla de las Capas.** La jerarquía se logra cambiando de tono entre Escritorio, Papel y Superficie 2, nunca agregando bordes gruesos ni sombras.

## Typography

**Texto de la interfaz:** Archivo (si no está instalada, cae a la sans-serif del sistema). **Rutas y datos técnicos:** IBM Plex Mono.

### Hierarchy
- **Título** (700, 1.15em): encabezados de diálogos y secciones.
- **Cuerpo** (400, 1em): nombres de archivo y texto general; el tamaño base lo da el sistema y todo lo demás va en `em`.
- **Etiqueta** (600, 0.9em): botones, cabeceras de columna, grupos.
- **Pie** (400, 0.83em): barra de estado, tooltips, textos secundarios; los datos usan cifras tabulares (`tnum`).
- **Ruta** (mono, 0.9em): migas y campo de ruta.

## Layout

Ventana con panel lateral a la izquierda, listado al centro, paneles opcionales (árbol F7, información F11) a la derecha y un segundo panel de pantalla dividida. Barra de título propia con pestañas, barra de ruta y barra de comandos (una o dos filas). Ritmo base de 4 px (4, 8, 12, 16). Filas de lista con 8 px de relleno interno (4 en compacta, 13 en amplia); celdas de grilla con 12 px. Debajo de 1150 px de ancho los paneles laterales se afinan; el mínimo de la barra de comandos es 620 px. El tamaño de ventana guardado se respeta.

## Elevation & Depth

Plano con capas de color: la profundidad es de tono. Solo flotan los menús y los avisos.

### Shadow Vocabulary
- **Aviso** (`0 5px 18px alpha(black, 0.32)`): tarjetas flotantes de abajo.
- **Menú** (`0 2px 10px alpha(black, 0.35)`): menús contextuales y desplegables.
- **Insignia** (`0 1px 2px alpha(#000, 0.35)`): puntos de etiqueta sobre fondos variables.

**La Regla de lo Quieto.** Una sombra solo aparece en algo que flota sobre el contenido y se puede descartar; nunca en barras, paneles ni filas.

## Shapes

Esquinas de 6 px para botones, filas, campos y migas; 8 px para menús y paneles; 14 px para los avisos flotantes; píldora (999 px) para insignias, interruptores, etiquetas y puntos. Selección con relleno suave y sin contorno. Un píxel transparente siempre reservado en el borde de filas y botones para que seleccionar nunca cambie su tamaño.

## Components

### Botones de la barra
Sin fondo en reposo; al pasar el ratón un velo de `currentColor` al 8 %; activos al 16 %. El botón principal (Nuevo) lleva el acento al 20 % y peso 600. Deshabilitados: iconos y texto al 80 % de opacidad, nunca invisibles.

### Fila de archivo
Fila sin relleno propio (el aire va en la celda interior). Hover: acento al 14 %; seleccionada: acento al 28 % (36 % con el ratón encima), esquinas 6 px, sin contorno. Cortada: se atenúa y lleva una etiqueta punteada «cortado».

### Pestañas
Pastillas de 32 px con una sola línea de acento deslizante debajo de la activa; la activa va en peso mayor, las demás al 72 % de opacidad; sin ventana activa se apagan.

### Avisos flotantes
Tarjeta opaca de superficie 2 con borde de pelo, esquinas de 14 px, icono en círculo de color (rojo error, verde éxito) y una X en su sitio; solo para errores, actualizaciones o la única respuesta a algo pedido.

### Menús
Popover con botones planos; los menús largos se desplazan y los submenús se abren al pasar el ratón. Foco visible por teclado en la primera entrada.

### Campos y migas
Migas dentro de una ficha de superficie 2 de 24 px de alto; el campo de ruta se aplana y mantiene el mismo alto al editar. Casillas e interruptores con colores explícitos para verse también apagados.

## Do's and Don'ts

### Do:
- **Do** usar los tokens `@waypoint_*` (fondo, papel, pelo, superficie 2, acento, peligro) y `alpha(currentColor, …)` para velos.
- **Do** medir tamaños de letra e iconos en `em` y anchos de columna con `uiscale::px()`.
- **Do** dejar siempre un borde de 1 px transparente en filas y botones para que el estado no mueva el diseño.
- **Do** darle nombre accesible (tooltip) a todo botón de solo icono.
- **Do** probar cada cambio visual en tema claro y oscuro.

### Don't:
- **Don't** usar comillas dobles en el CSS (vive dentro de un string de Rust).
- **Don't** agregar sombras a barras, paneles o filas.
- **Don't** pintar un segundo color de acento; los estados usan rojo y verde fijos.
- **Don't** parentar popovers directamente a la lista o a la grilla.
- **Don't** poner relleno en la fila que envuelve a un archivo (rompe el área de clic y la goma elástica).
- **Don't** mostrar un aviso para confirmar algo que ya se ve en pantalla.
