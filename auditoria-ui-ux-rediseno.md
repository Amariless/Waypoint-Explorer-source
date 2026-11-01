# Auditoría UI/UX + rediseño — ejecutada (2026-09-25)

Informe completo de hallazgos y propuesta: ver la memoria del proyecto y los
comentarios en el código. Resumen de lo APLICADO en esta pasada:

## Tanda 1 — bugs reportados por el usuario
1. **Sidebar desalineado**: los íconos iban a tamaño natural del archivo
   (`Image::from_file`) y Papelera a 16px (`from_icon_name`), y el texto no
   tenía centrado vertical. Ahora: helper `sidebar_icon()` con área fija
   18x18 (Picture content-fit para íconos de tema personalizado), `valign
   Center` en ícono/label/badge en TODAS las filas.
2. **Sidebar sin scroll** (`set_vscrollbar_policy: Never` cortaba el acceso
   a las últimas filas): de vuelta a `Automatic` (overlay).
3. **Grilla no reacomodaba al achicar**: el tick callback fijaba
   `min_children_per_line = max = cols`; min eleva el ancho MÍNIMO del
   FlowBox y GTK nunca asigna menos que eso → asignación anclada al ancho
   viejo. Ahora min queda fijo en 1 y el cálculo solo toca max; además
   descuenta los márgenes laterales (`GRID_MARGIN_SIDES = 24`).
4. **Apps instaladas (vista simple) con doble caja y apertura a 1 clic**:
   quitado el Button interno (era el hover gris dentro del hover azul del
   FlowBoxChild); ahora la celda es un Box plano y abre con DOBLE clic
   (GestureClick propio, n_press==2 — child_activated no es confiable con
   SelectionMode::None). Menú contextual intacto. Íconos también normalizados
   a 48px fijos con Picture (mismo bug de pixel_size que el sidebar).

## Tanda 2 — pulido (fase A)
- A3: pestañas con ellipsize (max 18 chars) + indicador activo de 2px.
- A4: botones de papelera con texto ("Restaurar"/"Borrar"/"Vaciar"); migas
  de pan con ellipsize (24 chars) + tooltip (ambas ramas de
  rebuild_breadcrumb).
- A5: nombres de carpeta en seminegrita (`.row-name-dir`, post_view en
  entry_row/grid_entry_row). TAMAÑO ya estaba alineado a derecha en fila y
  cabecera (el grep del audit estaba truncado — hallazgo descartado).
- A6: márgenes de grilla simétricos (top 12 / bottom 16 / costados 24).
- A7: estados vacíos con ícono folder-open 64px + "Esta carpeta está vacía"
  (lista y grilla).
- A8: márgenes de diálogos normalizados (dialogs.rs 16→12, prefs 20→16,
  utility inner 6→8).
- A9: fuentes — Archivo e IBM Plex Mono NO estaban instaladas; install.sh
  las descarga (no fatal) a ~/.local/share/fonts/waypoint-explorer + fc-cache.

## Tanda 3 — fluidez barata
- B2: SetCurrentPath ya NO reconstruye el sidebar entero; intercambia la
  clase sidebar-row-active entre fila vieja y nueva (mapa
  `row_buttons: Vec<(String, Button)>` repoblado en cada rebuild).
- B3: cálculo de columnas de la grilla movido de tick callback (cada frame)
  a `connect_notify_local("width")` (solo cuando cambia el ancho real).

## No hecho (fuera de alcance acordado)
- B1: migración a gtk::ListView/GridView — invalidaría el trabajo de gestos
  (mode_defuser atado a FlowBox); sesión propia con validación intermedia.
- Tarjeta sutil `.grid-entry-cell:hover` (A6 parcial): el hover azul ya lo
  pinta el FlowBoxChild global; un fondo adicional se apilaba — se dejó el
  hover existente.

Verificación: cargo check + build + 21 tests OK; instancia de prueba 15s sin
warnings de GTK ni backtraces en /tmp/waypoint-bt.log; build instalada con
`./build.sh --install` (fuentes descargadas OK).
