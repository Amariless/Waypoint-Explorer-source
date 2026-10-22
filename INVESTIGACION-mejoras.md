# Investigación de mejoras (2026-10)

Resultado de tres pedidos: librerías útiles, revisión realista de UI/UX y funciones que faltan frente a otros exploradores. Está escrito desde el código real de esta app; lo que no pude verificar con fuentes en la web (la búsqueda trajo poco) lo marco como "criterio propio".

## 1. Librerías y proyectos que valen la pena

Criterio: que no le quiten rendimiento y que funcionen con GTK4 + relm4 + Rust puro.

### Alto impacto

| Qué | Para qué | Costo / riesgo |
|---|---|---|
| **`GtkListView` / `GtkGridView` (en vez de `GtkListBox`/`GtkFlowBox`)** | Listas *virtualizadas*: solo crean widgets para lo que se ve. Es la causa raíz de casi todos los problemas de carpetas grandes (demora al entrar, parpadeo al repoblar, "..." por layout diferido, portadas que no cargan todas). Con un `gio::ListStore` se puede agregar/quitar una fila sin reconstruir nada. | Es una reescritura grande de `entry_row`/`grid_entry_row` y de la selección (`GtkMultiSelection`). Es lo más valioso a mediano plazo. |
| **`glycin` (crate)** | Cargador de imágenes moderno de GNOME (reemplaza a gdk-pixbuf), con sandbox: AVIF, HEIC, WebP, JXL, SVG, etc. Resolvería de raíz que este sistema no tenga ningún módulo de pixbuf. | Necesita `glycin-loaders` instalado y `bwrap`. Hoy se resuelve con ffmpeg/ImageMagick/rsvg-convert, que funciona pero lanza procesos. |
| **`ignore` / `jwalk`** | Recorrido de directorios paralelo (el motor de ripgrep). Búsqueda recursiva y tamaño de carpeta mucho más rápidos que `walkdir` secuencial. | Bajo. |
| **`nucleo`** (matcher del editor Helix) | Búsqueda difusa (fuzzy) rapidísima para "ir a carpeta" o filtrar al escribir. | Bajo. |
| **`rayon`** | Paralelizar tamaño de carpeta y generación de miniaturas. | Bajo. |
| **`zbus`** | Implementar `org.freedesktop.FileManager1` (que otras apps te pidan "mostrar en carpeta" con este explorador) y hablar con KDE (portapapeles de archivos, `kglobalaccel` sin shellear a `busctl`). | Medio. |
| **`ashpd`** (xdg-desktop-portal) | Diálogos de archivos y "abrir con" nativos de KDE cuando la app corra como Flatpak. | Solo si se empaqueta. |

### Útiles / joyas chicas

- **`allmytoes`**: generador de miniaturas con la caché estándar de freedesktop, como biblioteca. Podría reemplazar parte de `icon_resolve.rs` (fuente: [rust-digger](https://rust-digger.code-maven.com/crates/allmytoes)).
- **`fast_image_resize`**: achicar imágenes con SIMD, mucho mejor calidad que el vecino más cercano que se usa hoy en portadas.
- **`blake3`**: hashes para "buscar duplicados" varias veces más rápidos que sha1/sha256.
- **`sevenz-rust2` + `zip` + `tar`**: manejar comprimidos sin shellear a `7z`.
- **`gio` (ya viene con gtk4-rs)**: GVfs da montajes de red (smb, sftp, mtp) y "Conectar a servidor" casi gratis.
- **`tracing`**: reemplazar los `eprintln!` por logs con niveles y tiempos (hoy hay un `EXPLORADOR_DEBUG_TIMING` casero).
- **`relm4-icons`**: set de íconos simbólicos embebidos, para no depender del tema instalado.
- **`libadwaita` (`AdwTimedAnimation`, `AdwSpringAnimation`, `AdwToast`)**: animaciones de resorte y avisos. Ojo: arrastra el estilo de GNOME y choca con Breeze; solo conviene si se acepta rediseñar el tema. Sin libadwaita, `GtkRevealer`, `GtkStack` con transiciones y `transition:` en CSS cubren el 90 % (fuente: [GtkRevealer](https://docs.gtk.org/gtk4/property.Revealer.transition-type.html)).
- **`gtk::Inscription`**: etiqueta liviana pensada para listas grandes (más barata que `Label`).

### Lo que NO recomiendo
- Motores web embebidos (WebKit) para la interfaz: ya se sacó a propósito.
- Cambiar de toolkit (Slint, iced, egui): se pierde integración con el tema de KDE y la accesibilidad.

### Ya adoptado (2026-10-22)

- **`ignore`**: recorrido paralelo en el tamaño de carpetas (unas 5 veces más rápido en una medición con caché caliente: 0,4 s contra 2,1 s en `$HOME`) y en la búsqueda.
- **`fast_image_resize`**: reducción de portadas y miniaturas con filtro CatmullRom en vez de vecino más cercano.
- **Animación**: la franja de progreso de copias entra y sale con `GtkRevealer`.
- Pendientes de esta lista: `GtkListView`/`GtkGridView`, `glycin`/`allmytoes`, `nucleo`, `zbus`, `blake3`.

## 2. Revisión realista de UI/UX

### Lo que está bien
- Carga progresiva, relaciones entre archivos, vista simple, undo de un nivel, pestañas, panel dividido.

### Problemas reales (ordenados por impacto)
1. **Listas no virtualizadas.** Cualquier carpeta grande cuesta (ver arriba). Es la deuda técnica número uno.
2. **Demasiados caminos de selección hechos a mano** (`entry_row`, `grid_entry_row`, goma elástica, `mode_defuser`): cada arreglo de gestos abre otro caso borde. Con `GtkListView` + `GtkMultiSelection` + `GtkGestureDrag` propio se simplifica mucho.
3. **Panel dividido** solo en lista y sin las columnas: le faltan grilla, barra de ruta y atajos al nivel del principal.
4. **Preferencias**: eran 3 pestañas sueltas con opciones mezcladas; ya se reorganizó en General / Apariencia / Archivos / Búsqueda / Sistema / Herramientas. Faltan: densidad (compacta/cómoda), tamaño de miniaturas, límite de tamaño para miniaturas, formato de fecha, un clic vs doble clic para abrir.
5. **Papelera**: tiene un modo aparte con su propia lista y reglas; conviene tratarla como una carpeta virtual más (misma lista, misma barra, mismo menú) con acciones propias (restaurar, vaciar, "eliminada el…").
6. **Línea azul a la izquierda del panel seleccionado** (pedido tuyo): hoy marca el panel activo con `pane-active` pero no cambia nada de comportamiento; o se le da función (el panel activo recibe atajos/pegar) o se saca.
7. **Barra de estado**: mezcla estado de carpeta y de selección; la de progreso ahora es una franja aparte.
8. **Diálogos**: cada uno arma su estructura a mano; conviene un helper común (título propio, botones consistentes) — ya lo hacen Propiedades y Preferencias.
9. **Descubribilidad**: reglas de relación, temas de íconos y analizador de disco están dentro de Preferencias; podrían tener un menú "Herramientas" propio en la barra de título.
10. **Accesibilidad**: faltan etiquetas accesibles en botones de solo ícono y navegación completa por teclado de la barra de pestañas.

## 3. Funciones que tienen otros exploradores y a esta le faltan

(Criterio propio contrastado con Dolphin, Nautilus, Nemo, Thunar; ver comparativas como [GeekFlare](https://geekflare.com/dev/file-managers-for-linux/).)

**Alta utilidad**
- Barra de progreso con **cola de operaciones** (hoy hay una sola, con cancelar; falta pausar y ver varias a la vez) y **velocidad / tiempo restante**.
- **Vista de árbol** en la lista (expandir carpetas en el lugar) y **vista compacta**.
- **Vista previa en panel lateral** (como Dolphin F11) y vista previa de más tipos con Espacio (video, PDF).
- **Etiquetas / colores** en archivos (y buscar por etiqueta).
- **Marcadores con atajo** y carpetas recientes / más usadas (ya anotado como pendiente).
- **Montajes de red**: "Conectar a servidor" (smb/sftp/ftp/webdav) vía GVfs.
- **Abrir como administrador** (polkit) y **abrir terminal aquí** ya existe.
- **Selección por patrón** (`*.png`), invertir selección, "seleccionar iguales".
- **Renombrado en lote avanzado** (buscar/reemplazar, numeración con relleno, mayúsculas/minúsculas, fecha) con vista previa.
- **Búsqueda guardada** y filtros (tipo, tamaño, fecha) combinables; búsqueda indexada (`plocate`) para "todo el equipo".

**Media**
- Arrastrar con Ctrl para copiar (hay un intento revertido: hace falta leer el modificador en vivo).
- Mover/copiar con **resolución de conflictos por archivo** (reemplazar si es más nuevo, aplicar a todos).
- **Comparar carpetas** / sincronizar.
- Historial de ubicaciones recientes en un menú del botón Atrás.
- Soporte de **archivos ocultos por `.hidden`** (ya hay `hidden.rs` propio) y de **`.directory`** para ícono/nombre de carpeta (parcial).
- Integración con **KDE Connect / Share** (ya hay compartir por KDE Connect).

**Baja**
- Scripts / acciones personalizadas en el menú contextual (como "Acciones de Nautilus"/"Service menus" de Dolphin).
- Modo "doble panel" tipo Midnight Commander con atajos F5/F6.

## 4. Orden sugerido

1. Virtualizar las listas (`GtkListView`/`GtkGridView`) — arregla de raíz demora, parpadeo y portadas.
2. Reemplazar `walkdir` por `ignore`/`jwalk` en búsqueda y tamaños (+ `rayon`).
3. Miniaturas: `glycin` o `allmytoes`, con carga diferida por lo visible.
4. Cola de operaciones con velocidad y pausa.
5. Preferencias: densidad, miniaturas, formato de fecha.
6. Papelera como carpeta virtual.
7. Etiquetas, vista de árbol, montajes de red.
