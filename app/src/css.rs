/// Paleta propia de la app ('Un lugar para cada cosa' — la propuesta
/// visual que se venía pidiendo aplicar de verdad). Hasta ahora el CSS de
/// más abajo solo APILABA polish (esquinas redondeadas, chips de color por
/// tipo de archivo, franja de pestaña activa…) arriba de los colores que
/// ya traía el tema GTK/Breeze del sistema (@window_bg_color,
/// @waypoint_accent heredados tal cual) — lo cual, bajo un Breeze bastante
/// neutro, terminaba viéndose CASI IGUAL que antes (pedido real, después
/// de varias vueltas: "sigue igual que antes del cambio"). Esto le da a la
/// app su propia identidad de superficies, fija, independiente del tema
/// de ventana activo: fondo frío recesado detrás del listado, "papel"
/// claro/oscuro para la barra de título/herramientas/lateral (quedan como
/// tarjetas elevadas, no todo un solo gris plano). El acento SÍ sigue
/// viniendo del sistema (@waypoint_accent) — eso sí queremos que respete
/// el color de acento que el usuario ya eligió en KDE, no una marca fija.
pub(crate) fn theme_prefix(dark: bool) -> String {
    // Papel más separado del fondo en oscuro que en la primera pasada
    // (#1B1F24 quedaba a solo ~8 unidades de #14171B — confirmado por
    // captura real: chrome y contenido se fundían en un solo gris, no se
    // notaba NINGUNA tarjeta elevada). #262B32 se banca la distancia sin
    // volverse gris claro ni desentonar con Breeze oscuro.
    // Valores oscuros EXACTOS pasados por el usuario (comparando captura
    // real vs. propuesta) — antes eran #14171B/#262B32, mucho más oscuros
    // y con más contraste entre sí de lo que realmente se pidió.
    // surface2: tercer tono, para "fichas anidadas" dentro de la barra
    // de herramientas (grupo lista/grilla, grupo atrás/adelante/subir,
    // barra de búsqueda, migas de pan) — mismo --mw-surface-2 de la
    // maqueta, un paso más chico que @waypoint_paper (nunca tocado a
    // mano por el usuario todavía, así que sale directo de la maqueta en
    // los dos modos — en oscuro, escalado desde el mismo {paper} que el
    // usuario SÍ corrigió a mano, para no desentonar con esa corrección).
    let (bg, paper, hair, surface2) = if dark {
        ("#25272a", "#2a2c31", "#3d4046", "#303237")
    } else {
        ("#EDF0F3", "#FFFFFF", "#DCE1E7", "#F6F7F9")
    };
    // En claro, el gris del tema quedaba en un contraste de 3:1 sobre el fondo.
    let dim = if dark { 0.65 } else { 0.76 };
    // En claro, los archivos van sobre blanco: sobre el gris, los íconos de texto casi no se veían.
    let content = if dark { bg } else { "#FFFFFF" };
    let font_rule = if crate::preferences::load().ui_font == "archivo" { "window { font-family: 'Archivo', sans-serif; }" } else { "" };
    // «Colores del sistema»: fondo, superficie y acento del escritorio (ver syscolors.rs).
    let sys = (crate::preferences::load().theme == "colors")
        .then(|| crate::preferences::system_palette(dark))
        .flatten();
    let (bg, paper, hair, surface2, content) = match &sys {
        Some(p) => (p.bg.as_str(), p.paper.as_str(), p.hair.as_str(), p.surface2.as_str(), p.content.as_str()),
        None => (bg, paper, hair, surface2, content),
    };
    let accent = sys.as_ref().and_then(|p| p.accent.clone()).unwrap_or_else(|| "#27AEEC".to_string());
    let accent_fg = sys.as_ref().and_then(|p| p.accent_fg.clone()).unwrap_or_else(|| "#0b2230".to_string());
    let danger = if dark { "#ff7b80" } else { "#c01c28" };
    // Marcas de Git como texto: sobre blanco los colores claros no llegan a 4,5:1.
    let git_text = if dark {
        ""
    } else {
        "window .git-mark.git-modified { color: #9a5408; } window .git-mark.git-new { color: #1f7a3a; } window .git-mark.git-staged { color: #2368c4; } window .git-mark.git-conflict { color: #c42b31; }"
    };
    format!(
        "
        .dim-label {{ opacity: {dim}; }}
        {git_text}
        @define-color waypoint_bg {bg};
        @define-color waypoint_paper {paper};
        @define-color waypoint_hair {hair};
        @define-color waypoint_surface2 {surface2};
        @define-color waypoint_content {content};
        @define-color waypoint_danger {danger};
        .content-surface {{ background-color: @waypoint_content; }}
        .sidebar-paned > separator {{ background-color: @waypoint_content; }}
        /* Acento FIJO de la propuesta (hsl(199,84%,54%) en la maqueta) —
        antes esto usaba @waypoint_accent del sistema para 'respetar' el
        acento que el usuario tenga elegido en KDE, pero eso significaba
        que el acento NUNCA se parecía al de la maqueta si el usuario no
        tenía elegido justo ese azul — pedido real, después de la
        captura: 'todos los colores son distintos'. Ahora es el mismo
        azul fijo en claro y en oscuro, como en la maqueta. */
        @define-color waypoint_accent {accent};
        @define-color waypoint_accent_fg {accent_fg};

        /* Fondo recesado detrás de TODO — se ve donde list/flowbox son
        transparentes (regla más abajo) y en cualquier margen alrededor de
        las tarjetas de abajo. Reemplaza el @window_bg_color del tema de
        turno, que es lo que hacía que 'aplicar el tema' no cambiara nada
        a simple vista. */
        window, .background {{ background-color: @waypoint_bg; }}
        /* Letra: la del sistema (gtk-font-name) salvo que se elija Archivo en Preferencias. */
        {font_rule}
        "
    )
}

/// Listas que no se pulsan (o donde el ratón mueve la propia elección): pasar por encima no marca
/// nada. Va al final de la hoja principal y de la del estilo de resaltado, que manda sobre ella.
pub const PLAIN_LISTS: &str = "
.no-hover > row:hover:not(:selected):not(.vlist-footer) { background-color: transparent; }
.boxed-list.no-hover > row, .boxed-list.no-hover > row:hover:not(:selected):not(.vlist-footer) { background-color: @theme_base_color; border-radius: 0; }
";

/// Resto del CSS de la app — estático, no depende de claro/oscuro (los
/// tokens @waypoint_* de arriba ya resuelven eso). Separado en su
/// propia constante (en vez de vivir pegado al `load_from_data` de más
/// abajo) para poder reconstruir el CSS completo — prefijo + esto — cada
/// vez que cambia el modo claro/oscuro en caliente, sin duplicar este
/// bloque grande dos veces en el código.
pub(crate) const APP_CSS: &str = "
            /* Separadores (menús, barra lateral, ventanas de diálogo) —
            antes dependían del color que Breeze calculara solo para SU
            propio fondo de sistema; contra las superficies propias de
            acá (@waypoint_paper) ese cálculo quedaba casi invisible —
            pedido real, con captura: 'los separadores no se ven'. Ahora
            usan @waypoint_hair — el mismo tono pensado para que se note
            contra el papel propio, en claro Y en oscuro. */
            separator {
                background-color: @waypoint_hair;
                min-height: 1px; min-width: 1px;
            }
            /* Pedido real: 'ese círculo es casi del mismo tamaño del
            ícono, tapándolo completamente' (en modo lista) — el
            min-width/min-height de acá actúa como un PISO igual que
            width_request en Rust (ver entry_row.rs/grid_entry_row.rs,
            que ahora sí escalan la medalla según icon_size) — dejarlo
            fijo en 14px ganaba SIEMPRE contra ese escalado en íconos
            chicos. Bajado a un piso mínimo de verdad (8px, solo para que
            nunca desaparezca del todo con un ícono microscópico) — el
            tamaño real de todos los días lo decide el width_request de
            cada fila/celda. */
            .relation-badge {
                background: @waypoint_accent; color: @waypoint_accent_fg;
                border-radius: 999px; min-width: 8px; min-height: 8px;
                font-size: 0.68em; padding: 0 3px; margin: 2px;
            }
            /* Círculo de fondo del triangulito de 'play' sobre las
            miniaturas de video — pedido real: 'añade algo para poder
            diferenciar si es un video o una imagen'. Fondo oscuro fijo
            (no @waypoint_paper — tiene que leerse igual de bien
            encima de CUALQUIER foto/frame de video, no depende del tema
            claro/oscuro de la app) con el triángulo en blanco, mismo
            criterio que YouTube/cualquier galería. */
            .video-play-badge {
                background-color: alpha(#000000, 0.55);
                border-radius: 999px;
                padding: 3px;
                color: #ffffff;
            }
            /* Pedido real, con captura y colores exactos: la barra de
            título se veía de un tono DISTINTO al resto del papel (sidebar/
            toolbar/statusbar), pese a que las cuatro superficies apuntan
            al mismo @waypoint_paper — el nodo 'headerbar' plano (sin la
            clase) se agrega acá también por si acaso Breeze le está
            pintando el fondo a ESE nodo en vez de a donde cuelga la
            clase. background-image: none de más, por si el tema le puso
            un degradé encima del color sólido. */
            headerbar, .waypoint-headerbar {
                /* Pedido real: 'añade un poquito de espacio vacío arriba
                de las pestañas, para poder arrastrar la ventana en caso
                de tener muchas' — con muchas pestañas abiertas, la fila
                de pestañas ocupa TODO el ancho del headerbar, sin dejar
                ningún fondo vacío a los costados donde agarrar para
                arrastrar. Más padding arriba que abajo dentro del MISMO
                headerbar deja una franja fina de fondo vacío (sigue
                siendo parte del headerbar — GTK arrastra la ventana solo
                con tocar CUALQUIER fondo vacío suyo) sin que se note
                como un hueco raro. 8px no alcanzaba — confirmado con una
                captura real (spectacle), la franja quedaba casi pegada
                al borde de la ventana; subido a 14px y compensado
                achicando la pestaña misma (ver select_lbl/close_btn más
                abajo) para no engordar el headerbar entero. */
                padding: 6px 8px 0; box-shadow: none; min-height: 0;
                background-color: @waypoint_paper;
                background-image: none;
                border-bottom: 1px solid @waypoint_hair;
            }
            /* Menús/popovers (clic derecho, botón '⋮', Abrir con...) — pedido
            real, con captura: 'los popups no son cajas perfectas, se ve
            fondo de más a los lados/arriba y abajo tapa el ícono de al
            lado, como si la caja de atrás fuera más grande que el menú
            visible'. Nunca había CSS propio para 'popover' — quedaba
            enteramente a criterio del tema Breeze/KDE de turno. GTK4
            arma un popover con TRES nodos por separado (el de afuera,
            'contents' adentro con el fondo/borde real, y 'arrow' para la
            flechita) — si el nodo de AFUERA (el que reserva espacio para
            sombra + flecha) queda con algún fondo/sombra propio del tema
            que no coincide con las esquinas redondeadas de 'contents',
            se ve exactamente este síntoma: una caja de color sólido más
            grande que el menú, asomando por los bordes. Mismo criterio
            que .waypoint-headerbar más arriba: nodo de afuera
            transparente del todo, todo el fondo/borde/sombra de verdad
            vive en 'contents'. */
            popover, popover.background {
                background-color: transparent;
                background-image: none;
                box-shadow: none;
                border: none;
            }
            popover > contents {
                background-color: @waypoint_paper;
                border: 1px solid @waypoint_hair;
                border-radius: 8px;
                box-shadow: 0 2px 10px alpha(black, 0.35);
                padding: 0;
                /* Colgadas de una fila activa heredaban su negrita. */
                font-weight: normal;
            }
            /* Pedido real: 'me gustaría que estuviera otra vez el
            triangulito que marcaba a dónde estaba el archivo' — al
            apagar TODO el nodo de afuera de un saque (arriba) para
            sacar la caja de más, la flecha (que es OTRO nodo, 'arrow',
            hijo del de afuera, no de 'contents') se apagó de rebote
            también. Mismo fondo/borde que 'contents' para que la
            flecha se vea como parte de la misma caja, sin sombra propia
            (la sombra de 'contents' ya se nota igual). */
            popover > arrow {
                background-color: @waypoint_paper;
                border: 1px solid @waypoint_hair;
                box-shadow: none;
            }
            /* Cierre de los desplegables: la caja, la flecha y el contenido son tres nodos y cada
            uno traia su propia transicion de opacidad del tema (mas el fundido del compositor), asi
            que al cerrar se apagaban a destiempo y se veia raro y lento. Sin transiciones en los
            tres: el cierre es de un solo golpe. 'Reducir animaciones' ya lo apaga el resto. */
            popover, popover > contents, popover > arrow, popover contents * {
                transition: none;
                animation: none;
            }
            /* Botón del ícono de la app — se probó con caja/borde SIEMPRE
            visible y se sacó: pedido real, con captura comparando contra
            la propuesta: 'todavía tiene una caja atrás, quítasela'. Igual
            que .mw-appicon de la maqueta de verdad: transparente en
            reposo, un fondo sutil SOLO al pasar el mouse. */
            .app-icon-btn, .app-icon-btn > button {
                background-color: transparent;
                background-image: none;
                border: none;
                box-shadow: none;
                border-radius: 6px;
                min-width: 30px; min-height: 30px;
                padding: 0;
            }
            /* Bug real reportado (dos veces): 'todavía tiene una caja
            atrás, quítasela' — la regla de arriba sola nunca alcanzaba
            porque .app-icon-btn está en el MenuButton de AFUERA, pero el
            fondo que de verdad se ve lo pinta el button de ADENTRO que
            GTK arma solo para cualquier menubutton (nodo propio,
            button, con el estilo default del tema aplicado a ÉL, no al
            menubutton que lo envuelve) — mismo motivo que ya obligó a
            '.toolbar-bar > menubutton > button' más abajo para los
            demás botones de la barra. */
            .app-icon-btn:hover, .app-icon-btn > button:hover { background-color: alpha(currentColor, 0.10); }
            /* Segmentados del popover de Preferencias (Apariencia /
            Botones de ventana) — mismo criterio que .mw-seg2 de la
            maqueta: grupo con fondo propio, la opción activa se levanta
            en una píldora blanca/oscura encima. */
            /* Tarjetas de la ventana de Preferencias: filas con título +
            descripción agrupadas, separadas por líneas finas. */
            /* Ventana de Preferencias */
            window.prefs-window { background-color: @waypoint_paper; }
.picker-list, .picker-list row:not(:selected):not(:hover) { background-color: transparent; background-image: none; border-color: transparent; box-shadow: none; }
.picker-list row { border-radius: 6px; }
.similar-note { opacity: 0.8; }
            .prefs-nav-box { background-color: @waypoint_surface2; border-right: 1px solid @waypoint_hair; }
            /* El logo de Acerca de quedaba del tamaño de un ícono de menú. */
            window.aboutdialog image.large-icons { -gtk-icon-size: 64px; }
            .prefs-nav { background-color: transparent; padding-top: 4px; }
            /* La sección elegida se marca como en el panel lateral (según el estilo de resaltado
            elegido): la rayita azul propia quedaba pegada al borde y cortada. */
            .prefs-nav row { padding: 8px 10px; margin: 1px 6px; border-radius: 6px; }
            .prefs-nav row:not(:selected) { background-color: transparent; background-image: none; }
            .prefs-nav row:not(:selected):hover { background-color: alpha(currentColor, 0.06); }
            .prefs-nav row:selected label { font-weight: 600; }
            .prefs-title { font-weight: 600; }
            /* Interruptores, checks y campos de texto de la app. */
            switch {
                min-width: 40px; min-height: 22px; border-radius: 999px; border: none; box-shadow: none; outline: none;
                background-image: none; background-color: mix(@waypoint_paper, #808080, 0.45); padding: 0;
            }
            switch:checked { background-image: none; background-color: @waypoint_accent; }
            /* Boton principal con el acento de Waypoint, no el del tema de GTK (en Yaru sale verde, en
            otros temas sin relleno). Con el tema 'colores del sistema' el acento ya es el del sistema. */
            button.suggested-action {
                background-image: none; background-color: @waypoint_accent; color: @waypoint_accent_fg;
                border: 1px solid shade(@waypoint_accent, 0.82); box-shadow: none; text-shadow: none;
            }
            button.suggested-action:hover { background-color: shade(@waypoint_accent, 1.07); }
            button.suggested-action:active, button.suggested-action:checked { background-color: shade(@waypoint_accent, 0.9); }
            /* Apagado va en gris: con el acento a media opacidad, en oscuro la letra no se leia. */
            button.suggested-action:disabled {
                background-color: alpha(@theme_fg_color, 0.08); border-color: transparent; color: alpha(@theme_fg_color, 0.5);
            }
            button.suggested-action:disabled label { color: alpha(@theme_fg_color, 0.5); }
            button.suggested-action:backdrop { opacity: 0.85; }
            /* Borrar: sigue rojo con el ratón encima (el tema lo dejaba como un botón cualquiera). */
            button.destructive-action {
                background-image: none; background-color: alpha(@waypoint_danger, 0.12); color: @waypoint_danger;
                border-color: alpha(@waypoint_danger, 0.45); box-shadow: none;
            }
            button.destructive-action:hover { background-color: alpha(@waypoint_danger, 0.22); border-color: @waypoint_danger; }
            button.destructive-action:active { background-color: alpha(@waypoint_danger, 0.32); }
            button.destructive-action:disabled { opacity: 0.5; }
            /* Deslizadores (zoom): algunos temas (Yaru) les dan margenes negativos y GTK avisa 'slider reported min width -2'. */
            scale slider { min-width: 14px; min-height: 14px; }
            switch slider {
                min-width: 16px; min-height: 16px; margin: 3px; border-radius: 999px; border: none;
                background-image: none; background-color: #FFFFFF; box-shadow: 0 1px 2px alpha(#000000, 0.35);
            }
            check, radio {
                min-width: 16px; min-height: 16px; border: 1.5px solid #868d96;
                background-image: none; background-color: transparent; box-shadow: none; color: #FFFFFF;
            }
            check { border-radius: 4px; }
            radio { border-radius: 999px; }
            check:checked, radio:checked, check:indeterminate { background-color: @waypoint_accent; border-color: @waypoint_accent; }
            entry, spinbutton {
                background-image: none; background-color: alpha(currentColor, 0.06); border: 1px solid @waypoint_hair;
                border-radius: 6px; box-shadow: none; padding: 5px 10px; min-height: 22px;
            }
            entry:focus-within, spinbutton:focus-within { border-color: @waypoint_accent; background-color: alpha(currentColor, 0.09); }
            .prefs-window button:not(.flat):not(.pill):not(.titlebutton):not(.seg-btn) {
                background-image: none; background-color: alpha(currentColor, 0.09); border: none; box-shadow: none;
                border-radius: 6px; padding: 6px 12px; min-height: 0;
            }
            .prefs-window button:not(.flat):not(.pill):not(.seg-btn):hover { background-color: alpha(currentColor, 0.16); }
            .prefs-group {
                background-color: alpha(currentColor, 0.045);
                border: 1px solid @waypoint_hair; border-radius: 8px;
            }
            .prefs-row { padding: 11px 14px; }
            .prefs-seg-label {
                font-size: 0.9em; font-weight: 600; color: alpha(currentColor, 0.7);
            }
            .prefs-seg {
                background-color: alpha(currentColor, 0.07);
                border-radius: 6px; padding: 2px;
            }
            .prefs-seg button {
                border: 1px solid transparent; background-image: none; background-color: transparent; box-shadow: none;
                font-size: 0.90em; padding: 5px 10px; border-radius: 6px; transition: background-color .15s;
            }
            .prefs-seg button:hover { background-color: alpha(currentColor, 0.08); }
            /* La opción activa va con el color de acento: con un gris más, no se distinguía. */
            .prefs-seg button:checked, .prefs-seg button:checked:hover {
                background-image: none; background-color: alpha(@waypoint_accent, 0.30);
                border: 1px solid @waypoint_accent; font-weight: 600;
            }
            /* Filas del menu de los tres puntos: interruptores a la derecha y
            filas que despliegan un panel a su lado. */
            .tag-dot { min-width: 9px; min-height: 9px; border-radius: 5px; border: 1px solid alpha(#000000, 0.35); }
            .tag-dot.tag-Rojo { background-color: #e5484d; }
            .tag-dot.tag-Naranja { background-color: #f08c3a; }
            .tag-dot.tag-Amarillo { background-color: #e8c13a; }
            .tag-dot.tag-Verde { background-color: #3fb36b; }
            .tag-dot.tag-Azul { background-color: #3b8eea; }
            .tag-dot.tag-Violeta { background-color: #9b6bde; }
            .tag-dot.tag-Gris { background-color: #8a8f98; }
            .tree-panel-host { border-right: 1px solid @waypoint_hair; background-color: @waypoint_paper; }
            textview.code-dark, textview.code-dark text { background-color: #282c34; color: #abb2bf; font-size: 0.95em; }
            textview.code-light, textview.code-light text { background-color: #fafafa; color: #383a42; font-size: 0.95em; }
            textview.doc-paper, textview.doc-paper text { background-color: #ffffff; color: #1d1d1f; font-size: 1.05em; }
            .doc-table-paper .doc-cell { color: #1d1d1f; background-color: #ffffff; border: 1px solid #c4c4c4; padding: 4px 9px; margin: 0 -1px -1px 0; }
            .doc-table-paper .doc-cell-head { background-color: #ececec; font-weight: bold; }
            .doc-table .doc-cell { border: 1px solid alpha(currentColor, 0.28); padding: 4px 9px; margin: 0 -1px -1px 0; }
            .doc-table .doc-cell-head { background-color: alpha(currentColor, 0.1); font-weight: bold; }
            .doc-table .doc-cell.cell-selected, .doc-table-paper .doc-cell.cell-selected { background-color: alpha(#3daee9, 0.38); }
            .video-surface { background-color: #000000; }
            .info-panel-host { border-left: 1px solid @waypoint_hair; background-color: @waypoint_paper; }
            .context-menu button { min-height: 0; padding-top: 5px; padding-bottom: 5px; }
            /* El menú de la pestaña no lleva íconos: sin esto salía más apretado que los demás. */
            .context-menu button.menu-text-item { padding: 4px 10px; }
            /* Eliminar: en rojo, pero sin caja hasta que se pasa por encima. */
            .context-menu button.destructive-action {
                background-image: none; background-color: transparent; border-color: transparent; box-shadow: none; color: @waypoint_danger;
            }
            .context-menu button.destructive-action:hover { background-color: alpha(@waypoint_danger, 0.16); }
            /* Una sola fila marcada en menus y ventanitas (ver popmenu.rs). Con el raton el foco no se
            dibuja; con el teclado (.kbd-menu) solo se dibuja el foco y no lo que quedo bajo el puntero. */
            popover:not(.kbd-menu) button.flat:focus:not(:hover):not(.submenu-open),
            popover:not(.kbd-menu) checkbutton.menu-radio:focus:not(:hover) {
                background-color: transparent; background-image: none; border-color: transparent; box-shadow: none; outline: none;
            }
            popover:not(.kbd-menu) button.swatch:focus:not(:hover):not(.chosen) { box-shadow: none; outline: none; }
            popover:not(.kbd-menu) switch:focus { outline: none; }
            popover.kbd-menu button.flat:hover:not(:focus),
            popover.kbd-menu checkbutton.menu-radio:hover:not(:focus),
            popover.kbd-menu .menu-switch-row:hover:not(:focus-within) {
                background-color: transparent; background-image: none; border-color: transparent; box-shadow: none; outline: none;
            }
            popover.kbd-menu button.swatch:hover:not(:focus):not(.chosen) { box-shadow: none; }
            popover.kbd-menu button.flat:focus, popover.kbd-menu checkbutton.menu-radio:focus, popover.kbd-menu .menu-switch-row:focus-within {
                background-color: alpha(currentColor, 0.10); border-color: transparent;
            }
            popover.kbd-menu button.destructive-action:focus { background-color: alpha(@waypoint_danger, 0.16); }
            /* Listas de datos seleccionables: texto suelto, sin fondo de cuadro de texto. */
            textview.field-list, textview.field-list text { background: transparent; background-color: transparent; }
            /* Sus barras nunca se ven, pero su tamano minimo le sumaba aire a las listas de un renglon. */
            .field-scroll scrollbar, .field-scroll scrollbar trough, .field-scroll scrollbar range, .field-scroll scrollbar slider {
                min-width: 0; min-height: 0; margin: 0; padding: 0; border: none; opacity: 0;
            }
            /* Ventana de propiedades. */
            .prop-header { padding: 14px 16px 12px 16px; }
            button.prop-icon { padding: 4px; min-height: 0; min-width: 0; }
            .prop-name { font-size: 1.25em; font-weight: 600; }
            .prop-tabs { margin-bottom: 2px; }
            .prop-card {
                background-color: alpha(currentColor, 0.045); border: 1px solid alpha(currentColor, 0.10);
                border-radius: 10px; padding: 12px 14px;
            }
            .prop-title { font-weight: 600; }
            .note-editor-frame { border: 1px solid alpha(currentColor, 0.18); border-radius: 6px; }
            .note-editor-frame:focus-within { border-color: @theme_selected_bg_color; }
            textview.note-editor, textview.note-editor text { background: transparent; background-color: transparent; }
            .note-placeholder { margin: 9px 11px; }
            .prop-card.icon-grid { padding: 0; }
            .info-name { font-size: 1.15em; font-weight: 600; }
            .file-tip { padding: 4px 5px; }
            .file-tip-name { font-weight: 600; font-size: 1.05em; }
            /* La nota se distingue del resto de los datos. */
            .note-box {
                background-color: alpha(#f2bc1f, 0.12); border: 1px solid alpha(#f2bc1f, 0.35);
                border-left: 3px solid #f2bc1f; border-radius: 6px; padding: 8px 10px;
            }
            .note-title { font-weight: 600; font-size: 0.9em; color: #d9a514; }
            /* El mismo resaltado con el mouse encima y mientras su submenu esta abierto: al
            abrirse el submenu el boton pierde el 'hover' un instante y parpadeaba. */
            /* Igual en todas las ventanitas: en la barra salía el borde azul del tema. */
            popover button.flat:hover, popover button.flat.submenu-open,
            .context-menu button.flat:hover, .context-menu button.submenu-open {
                background-image: none; background-color: alpha(currentColor, 0.10); border-color: transparent; box-shadow: none;
            }
            /* Muestras de color de carpeta. */
            button.swatch {
                min-width: 22px; min-height: 22px; padding: 0; border-radius: 99px; background-image: none;
                border: 1px solid alpha(#000000, 0.30); box-shadow: none; transition: box-shadow 100ms ease-out;
            }
            button.swatch:hover { box-shadow: 0 0 0 2px alpha(currentColor, 0.45); }
            button.swatch.chosen { box-shadow: 0 0 0 2px currentColor; }
            button.swatch.swatch-none { background-color: alpha(currentColor, 0.08); }
            .menu-switch-row { padding: 5px 8px; border-radius: 6px; min-width: 220px; }
            .menu-switch-row:hover { background-color: alpha(currentColor, 0.08); }
            .menu-switch-row switch { background-image: none; background-color: mix(@waypoint_paper, #808080, 0.45); min-width: 40px; min-height: 22px; border-radius: 11px; border: none; padding: 0; }
            .menu-switch-row switch:checked { background-image: none; background-color: @waypoint_accent; }
            .menu-switch-row switch slider { background-color: #ffffff; background-image: none; min-width: 18px; min-height: 18px; margin: 2px; border-radius: 9px; border: none; }
            /* Pestañas más redondeadas arriba (como una lengüeta de
            carpeta de verdad, no un rectángulo) — solo las esquinas de
            arriba, las de abajo quedan rectas contra la línea del
            acento de la pestaña activa. */
            .tab-pill {
                border-radius: 6px 6px 0 0; padding: 0; margin: 0; border-bottom: 2px solid transparent; min-height: 32px;
                background-color: mix(@waypoint_paper, currentColor, 0.05);
            }
            .tab-pill button { border-radius: 6px; padding: 1px; min-height: 0; min-width: 0; margin: 0; }
            /* Pestaña que aparece/desaparece: el fundido va con el deslizamiento. */
            .tab-pill { transition: opacity 170ms ease-out; }
            .tab-pill.tab-entering { opacity: 0; }
            .tab-pill button.tab-close { min-width: 20px; min-height: 20px; padding: 0; border-radius: 5px; }
            .tab-pill:hover { background-color: mix(@waypoint_paper, currentColor, 0.10); }
            .tab-pill.active-tab { background-color: mix(@waypoint_paper, currentColor, 0.14); }
            /* Difuminado del final de un nombre largo (en vez de '...'): un
            degradé del color de fondo de la pestaña, encima de la etiqueta. */
            .tab-fade { background-image: linear-gradient(to right, alpha(mix(@waypoint_paper, currentColor, 0.05), 0), mix(@waypoint_paper, currentColor, 0.05)); }
            .tab-pill:hover .tab-fade { background-image: linear-gradient(to right, alpha(mix(@waypoint_paper, currentColor, 0.10), 0), mix(@waypoint_paper, currentColor, 0.10)); }
            .tab-pill.active-tab .tab-fade { background-image: linear-gradient(to right, alpha(mix(@waypoint_paper, currentColor, 0.14), 0), mix(@waypoint_paper, currentColor, 0.14)); }
            /* Segunda fila: barra de comandos. */
            .command-bar-host { background-color: @waypoint_paper; border-bottom: 1px solid @waypoint_hair; }
            .command-bar { padding: 3px 10px 5px; }
            .command-bar image { -gtk-icon-size: 1.35em; }
            image { -gtk-icon-size: 1.2em; }
            .command-bar > button:not(.has-text), .command-bar > menubutton > button { min-width: 30px; }
            .command-bar > button, .command-bar > menubutton > button {
                background-image: none; background-color: transparent; border: none; box-shadow: none;
                padding: 3px 8px; min-height: 28px; min-width: 0; border-radius: 6px;
            }
            .command-bar > button:hover, .command-bar > menubutton > button:hover { background-color: alpha(currentColor, 0.10); }
            .command-bar > button:disabled, .command-bar > menubutton > button:disabled { opacity: 1; color: alpha(currentColor, 0.45); }
            .command-bar > button:disabled image, .command-bar > button:disabled label, .command-bar > menubutton > button:disabled image { opacity: 0.8; }
            .command-bar > menubutton > button:checked { background-color: alpha(currentColor, 0.16); }
            .command-bar > menubutton.cmd-primary > button { background-color: alpha(@waypoint_accent, 0.20); font-weight: 600; }
            .command-bar > menubutton.cmd-primary > button:hover { background-color: alpha(@waypoint_accent, 0.32); }
            .cmd-sep { margin: 4px 6px; }
            .tab-add-btn { min-width: 22px; min-height: 22px; padding: 2px; border-radius: 6px; }
            /* Antes era un fondo azul sólido, igual al resaltado de
            selección de archivos — pedido real: 'las pestañas no deberían
            seleccionarse con ese highlight azul como tienen los archivos'.
            Ahora es solo una línea abajo + negrita, se nota cuál es la
            pestaña activa sin parecerse a 'archivo seleccionado'. */
            /* La línea de la pestaña activa la dibuja .tab-indicator (se desliza). */
            .tab-scroll-btn { min-width: 20px; min-height: 20px; padding: 0 4px; border-radius: 6px; margin: 0 1px; }
            .tab-hidden-count { font-size: 0.83em; font-weight: 600; color: @waypoint_accent; }
            .tab-indicator { background-color: @waypoint_accent; border-radius: 2px 2px 0 0; }
            .tab-pill label { opacity: 0.72; }
            .tab-pill.active-tab label, .tab-pill:hover label { opacity: 1; }
            /* Ventana sin foco: las pestañas se apagan como el resto de la ventana. */
            .tab-indicator:backdrop { background-color: alpha(currentColor, 0.30); }
            .tab-hidden-count:backdrop { color: alpha(currentColor, 0.45); }
            .tab-pill label:backdrop { opacity: 0.56; }
            .tab-pill.active-tab label:backdrop { opacity: 0.60; }
            .tab-pill image:backdrop { filter: grayscale(1) opacity(0.55); }
            /* Rectángulo de selección 'por goma elástica' (arrastrar
            desde una zona vacía) — semitransparente, con el color de
            acento, para que se note pero sin tapar lo que hay debajo. */
            .rubber-band {
                background-color: alpha(@waypoint_accent, 0.25);
                border: 1px solid @waypoint_accent;
            }
            /* Avisos flotantes de abajo (error_revealer / notice_revealer): tarjeta opaca con el
            icono en un circulo de color. Rojo y verde fijos, no el color de acento del tema. */
            .toast {
                background-color: @waypoint_surface2;
                border: 1px solid @waypoint_hair;
                border-radius: 14px;
                padding: 12px 12px 12px 14px;
                margin: 6px 16px 14px 16px;
                box-shadow: 0 5px 18px alpha(black, 0.32);
            }
            .toast label { padding: 2px 0; }
            .toast-icon { padding: 8px; border-radius: 999px; }
            .toast-error { border-color: alpha(#e01b24, 0.6); }
            .toast-error .toast-icon { background-color: alpha(#e01b24, 0.18); color: #e8464e; }
            .toast-ok { border-color: alpha(#26a269, 0.6); }
            .toast-ok .toast-icon { background-color: alpha(#26a269, 0.18); color: #2cae72; }
            .toast-close { min-width: 28px; min-height: 28px; padding: 2px; border-radius: 999px; }
            .toast-update { border-color: alpha(@waypoint_accent, 0.6); padding: 14px; }
            .toast-update .toast-icon { background-color: alpha(@waypoint_accent, 0.18); color: @waypoint_accent; }
            /* Bienvenida (welcome.rs): panel de marca a la izquierda, un paso por pagina a la derecha. */
            .welcome-window { background-color: @waypoint_paper; }
            .wp-brand { background-color: @waypoint_surface2; border-right: 1px solid @waypoint_hair; padding: 28px 24px 24px 28px; }
            .wp-name { font-size: 1.35em; font-weight: 700; }
            .wp-step { padding: 6px 0; opacity: 0.55; }
            .wp-step.current { opacity: 1; font-weight: 600; }
            .wp-step.done { opacity: 0.8; }
            .wp-dot { min-width: 10px; min-height: 10px; border-radius: 999px; border: 2px solid alpha(currentColor, 0.5); }
            .wp-step.current .wp-dot { background-color: @waypoint_accent; border-color: @waypoint_accent; }
            .wp-step.done .wp-dot { background-color: alpha(currentColor, 0.5); }
            .wp-page { padding: 32px 36px 8px 36px; }
            .wp-title { font-size: 1.6em; font-weight: 700; }
            .wp-nav { padding: 12px 24px 20px 24px; }
            .wp-card {
                background-image: none; background-color: @waypoint_surface2; border: 2px solid @waypoint_hair;
                border-radius: 14px; padding: 12px; box-shadow: none;
            }
            .wp-card:hover { border-color: alpha(@waypoint_accent, 0.6); }
            .wp-card:checked { border-color: @waypoint_accent; background-color: alpha(@waypoint_accent, 0.12); }
            .wp-card-title { font-weight: 600; }
            .wp-lang { padding: 14px 16px; }
            .wp-option { background-color: @waypoint_surface2; border: 1px solid @waypoint_hair; border-radius: 12px; padding: 12px 14px; }
            .wp-error { color: @waypoint_danger; }
            .update-title { font-weight: 600; }
            /* Manijas de resize de columna: sin resaltado al pasar el
            mouse (pedido real) — el único indicio es que el cursor
            cambia a una flecha de resize (ver set_cursor_from_name). */
            .col-resize-handle, .col-resize-handle:hover { background: transparent; }
            /* Pedido real: 'sigue estando el slider del panel
            izquierdo' — no es ninguna scrollbar de verdad (esa ya se
            apagó, ver sidebar.rs, set_vscrollbar_policy Never); es la
            manija de arrastre del GtkPaned que separa la barra lateral
            del panel principal, que en el tema instalado (Breeze) se
            pinta con un relieve/textura de 'agarre' bien visible — se
            sigue pudiendo arrastrar exactamente igual (el cursor de
            resize no depende de esto), solo se le saca el dibujo. */
            paned > separator {
                background: transparent;
                background-image: none;
                border: none;
                box-shadow: none;
                min-width: 8px;
                min-height: 8px;
            }
            /* Botones de cabecera de columna: mismo padding que una
            Label suelta (0), para que el texto quede arriba de su
            columna de verdad y no corrido por el padding que trae un
            botón normal (pedido real: 'los títulos de las columnas no
            están arriba de su respectiva columna'). */
            .column-header-btn { padding: 2px 0; }
            /* Al pasar el mouse, el mismo fondo suave que el resto de los botones (el tema les
            dibujaba un recuadro azul que parecia un foco pegado). */
            .column-header-btn:hover, .column-header-btn:active {
                background-image: none;
                background-color: alpha(currentColor, 0.07);
                border-color: transparent;
                box-shadow: none;
            }
            /* Pedido real: 'todavía está la caja negra donde están los
            archivos'. GtkListBox/GtkFlowBox traen su propio nodo CSS
            'view'/'background' que en algunos temas se pinta con un
            color fijo (a veces negro) en vez de heredar el fondo real de
            la ventana — forzarlo a transparente hace que se vea la MISMA
            superficie que el resto de la app detrás (el fondo recesado
            propio del tema, ver .waypoint_bg más arriba). */
            list, flowbox { background-color: transparent; }
            /* Breeze pinta CADA fila de una lista con el color de fondo de los campos (más oscuro):
            en la Papelera y en las ventanas con listas salían como bloques. Va en la raíz para todas;
            el paso del ratón y la selección ganan porque sus reglas son más específicas. */
            list > row { background-color: transparent; }
            /* Las sugerencias al escribir una ruta: su lista traía el fondo oscuro de los campos. */
            popover.entry-completion treeview.view:not(:selected):not(:hover) { background-color: transparent; }
            /* Pedido real: 'que se muestre un mini fondo gris donde sería
            la caja del archivo al pasar el mouse por encima'. Se pone a
            mano en vez de confiar en el hover que ya trae el tema (Breeze
            lo dejaba demasiado sutil como para notarse). :not(:selected)
            es clave acá — bug real reportado: 'el azul de seleccionado se
            sobreescribe por el gris de hover, parece que el primer clic
            no hace nada'. Sin eso, esta regla (cargada a prioridad
            APPLICATION, más alta que la del tema) le ganaba SIEMPRE al
            azul de :selected del tema en cualquier fila que estuviera
            seleccionada Y con el mouse encima — que es prácticamente
            cualquier fila que acabás de clickear. */
            /* Fila 'pie' de la lista virtualizada (apps instaladas): sin resalte de fila. */
            row.vlist-footer, row.vlist-footer:hover:not(:selected), row.vlist-footer:selected {
                background: none; border-color: transparent; padding: 0; margin: 0; box-shadow: none;
            }
            row:hover:not(:selected):not(.vlist-footer), flowboxchild:hover:not(:selected), gridview > child:hover:not(:selected) {
                background-color: alpha(@waypoint_accent, 0.14); border-radius: 6px;
                transition: background-color 120ms ease;
            }
            /* Un poco más de aire vertical en cada fila — antes quedaba
            todo muy apretado contra la maqueta (pedido real, con
            captura: 'se ve apretado'). SOLO arriba/abajo, nada de padding
            horizontal acá — el cálculo de ancho de columnas (icon_size +
            10, ver el comentario grande sobre alineación en main.rs)
            asume que la fila arranca sin relleno propio a los costados;
            tocar el horizontal desalinearía las cabeceras NOMBRE/
            MODIFICADO/TIPO/TAMAÑO contra el contenido real de cada fila. */
            /* border transparente acá TAMBIÉN en reposo (no solo en
            :selected, ver más abajo) — mismo motivo que ya se pisó con
            la línea de selección de la barra lateral (sidebar-row):
            si :selected agrega un border que el estado normal no
            reserva, la fila SELECCIONADA queda un par de píxeles más
            grande que las demás y empuja al resto de la lista — pedido
            real: 'un archivo seleccionado es más grande que uno que no,
            por lo que cuando lo selecciono hace la caja más grande y
            mueve la UI'. Con el mismo ancho de border siempre (0.28 acá,
            0 alpha allá), solo el COLOR cambia — nunca el tamaño. */
            row, flowboxchild, gridview > child { padding: 3px 0; border: 1px solid transparent; }
            /* Pedido real: 'pon algo de espacio vacío entre archivos
            (modo lista y grilla), pero no mucha, y permite crear el
            espacio de selección en esos espacios también'. margin (no
            padding) es lo que hace falta acá — a diferencia del padding
            de la regla de arriba (adentro del propio resaltado de cada
            fila), esto deja un hueco de verdad ENTRE una fila y la
            siguiente, que no pertenece a NINGUNA de las dos — un
            arrastre que empieza justo ahí no cae 'sobre' ninguna fila
            (row_at_y/child_at_pos no encuentran nada en ese hueco), así
            que la goma elástica puede arrancar tranquila. En grilla el
            espacio entre columnas/filas lo pone directo el FlowBox (ver
            set_row_spacing/set_column_spacing en main.rs) — acá solo
            hace falta el de lista.
            */
            row { margin: 1px 0; }
            /* Padding del CONTENIDO de cada fila/celda (clase puesta en
            entry_row.rs/grid_entry_row.rs) — tiene que ser padding CSS y NO
            set_margin_*: el margin queda FUERA del área de hit del widget, así
            que un press en ese anillo tenía como target el GtkListBoxRow/
            GtkFlowBoxChild y NINGUNO de los gestos de la fila (DragSource,
            GestureClick de selección, DropTarget) se enteraba — de ahí los
            bugs reales: arrastrar 'cerca de un archivo' en grilla sacaba la
            goma de selección nativa (web-like) en vez de arrastrarlo, y en
            lista directamente no hacía nada. El padding SÍ es parte del
            border-box del widget. Mismos números que los margins que
            reemplazan, para no mover ni un píxel el layout. */
            .entry-row-cell { padding: 4px 8px; }
            .density-compact .entry-row-cell { padding: 0px 8px; }
            .density-roomy .entry-row-cell { padding: 9px 8px; }
            .grid-entry-cell { padding: 8px; }
            gridview > child { margin: 3px; }
            /* En las listas de archivos el aire va DENTRO de la caja del archivo, no en la fila que
            la envuelve: el relleno de la fila no cuenta como archivo y un clic en el borde de lo
            resaltado deseleccionaba en vez de seleccionar. Tampoco puede tener borde: ese pixel se
            seleccionaba y deseleccionaba en el mismo clic (de ahi los selectores con :selected, que le
            ganan a la regla general de mas abajo). Mismas medidas totales que antes. */
            .file-view > row, .file-view > row:selected, .file-view > row:selected:hover,
            .file-view > child, .file-view > child:selected, .file-view > child:selected:hover { padding: 0; border-width: 0; }
            .file-view .entry-row-cell { padding: 8px 9px; }
            .density-compact .file-view .entry-row-cell { padding: 4px 9px; }
            .density-roomy .file-view .entry-row-cell { padding: 13px 9px; }
            .file-view .grid-entry-cell { padding: 12px 9px; }
            /* Las listas virtualizadas traen fondo propio (color 'view' del tema): se saca, el fondo es el de la ventana. */
            listview, gridview, listview > row, gridview > child { background-color: transparent; background-image: none; }
            listview, gridview { background: none; }
            /* El texto elegido de un desplegable es una fila: sin esto arrastraba un recuadro oscuro. */
            dropdown > button row, dropdown > button row:hover, dropdown > button row:selected { background: none; box-shadow: none; }
            /* La lista que se despliega: aire a los lados (el texto tocaba el borde) y una sola marca. La
            seleccion ya sigue al raton y a las flechas, asi que el paso del raton no pinta aparte. */
            dropdown popover listview > row { padding: 6px 10px; margin: 1px 4px; border-radius: 6px; }
            dropdown popover listview > row:hover:not(:selected):not(.vlist-footer) { background-color: transparent; }
            /* Pedido real, con captura: 'al seleccionar un archivo... por
            un segundo se ve un delineado blanco'. Es el anillo de foco
            nativo de Breeze (una fila ListBox/FlowBox agarra el foco de
            teclado sola al clickearla) — nuestra fila ya tiene su propio
            lenguaje visual clarísimo para 'esta es la actual' (el fondo +
            borde de acento de abajo), así que el anillo genérico de foco
            encima sobra y es justo lo que se alcanza a ver un instante
            antes de que el fondo de :selected termine de pintarse. Se
            apaga PUNTUAL acá (fila/celda nada más) — el resto de la app
            (botones, campos de texto) conserva su anillo de foco normal,
            esto no es un apagado global de accesibilidad. */
            row:focus, flowboxchild:focus, gridview > child:focus,
            row:focus-visible, flowboxchild:focus-visible, gridview > child:focus-visible {
                outline: none; outline-width: 0; box-shadow: none;
            }
            /* La fila SELECCIONADA en sí — hasta ahora esto nunca se
            había tocado, así que cualquier archivo/carpeta clickeado
            seguía mostrando la barra sólida de selección de Breeze de
            siempre, esquinas rectas — la interacción MÁS habitual de
            toda la app, sin nada de la propuesta visual encima. Acá sí
            se pinta con el mismo criterio que la maqueta ('Un lugar para
            cada cosa'): fondo suave del acento (no sólido) + un borde
            fino del mismo acento, esquinas redondeadas a tono con el
            resto de la fila (chips, hover). */
            /* Pedido real, con captura: 'la carpeta seleccionada solo
            debe tener el relleno, no el contorno' — el borde de acento
            que tenía se saca, solo queda el fondo. */
            row:selected, flowboxchild:selected, gridview > child:selected {
                background-color: alpha(@waypoint_accent, 0.28);
                background-image: none;
                border: 1px solid transparent;
                border-radius: 6px;
                box-shadow: none;
                color: inherit;
                transition: background-color 120ms ease;
            }
            row:selected:hover, flowboxchild:selected:hover, gridview > child:selected:hover {
                background-color: alpha(@waypoint_accent, 0.36);
            }
            /* Pedido real: 'al arrastrar un archivo sobre otro al que no
            lo puedo meter, que no consiga una caja verde también'. La
            fila/celda de cada EntryRow/GridEntryRow directamente NO
            declara ningún tipo aceptado en su DropTarget si no es
            carpeta (ver set_types ahí) — sin tipos, GTK ni la considera
            candidata para SOLTAR ahí. Pero el resaltado VISUAL nativo de
            GTK (':drop(active)') es otra cosa aparte: se prende igual en
            cualquier fila-carpeta válida, pintado con el color de acento
            del tema — en un tema con acento verde, eso ES la 'caja
            verde' (pedido real, con captura: 'así se ve ahora mismo' —
            un recuadro verde alrededor de SOLO la carpeta, nada en el
            archivo de al lado). Van dos intentos previos de apagar esto
            por CSS que no funcionaron por apuntar al nodo equivocado
            ('row', después 'box') — acá se prueba con el comodín '*' para
            no tener que adivinar el nombre exacto del nodo, y con
            propiedades explícitas (no los atajos 'background'/'border',
            que puede que este motor de CSS no soporte igual que un
            navegador) por si el resaltado se pinta con alguna de éstas
            en vez de otra. */
            *:drop(active) {
                background-color: transparent;
                background-image: none;
                border-color: transparent;
                border-width: 0;
                box-shadow: none;
                outline-width: 0;
            }
            /* Pedido real: 'ahora ya no muestra nada, ahora pon que se
            marque la CAJA (no el texto) con el blanco de antes'. Con el
            nativo apagado del todo (arriba) no queda NINGÚN indicio de
            que una carpeta acepta el archivo — se prende esto a mano, en
            el color del texto (no el de acento, para no depender del tema de
            turno; el blanco fijo de antes no se veía en tema claro). Se
            aplica sobre la fila o celda entera, no sobre el nombre solo. */
            /* outline, no border — pedido real: 'eso cambia el tamaño de
            la caja, haciendo que salten las cajas alrededor'. Un border
            de verdad ocupa espacio y empuja el layout; un outline se
            pinta ENCIMA sin reservar espacio propio, así que prenderlo/
            apagarlo no mueve nada alrededor. outline-offset negativo lo
            mete un poco para adentro para que no se salga del borde de
            la fila. */
            .drop-ok { background-color: alpha(currentColor, 0.10); outline: 2px solid alpha(currentColor, 0.7); outline-offset: -2px; border-radius: 6px; }
            /* Los avisos al pasar el ratón también son '.background': sin esto toman el fondo de la
            ventana y, en temas con letra blanca (Adwaita), no se leen. */
            tooltip.background { background-color: @waypoint_paper; border: 1px solid @waypoint_hair; box-shadow: none; }
            tooltip.background, tooltip.background label { color: @theme_fg_color; }
            /* Lo que se arrastra: con fondo propio, o el nombre queda del color del fondo de atrás. */
            .drag-chip {
                background-color: @waypoint_paper; color: @theme_fg_color;
                border: 1px solid @waypoint_hair; border-radius: 8px; padding: 4px 8px;
            }
            /* Pedido real (revisión de comodidad): 'no hay ninguna
            señal de cuál panel está activo en pantalla dividida' — un
            borde izquierdo del color de acento en el panel con el foco
            de teclado de verdad (dónde va a actuar Ctrl+C/Cortar/etc).
            Anidado bajo '.split-active' (ver content_paned más abajo en
            el view!) a propósito: fuera de pantalla dividida hay un
            solo panel — no hay ambigüedad que resolver, así que el
            borde no se prende nunca ahí, aunque .pane-active se
            prenda/apague igual (EventControllerFocus no sabe nada de
            split_view). */
            .split-active .pane-active { border-left: 3px solid @waypoint_accent; }
            /* Barra de uso de cada unidad en la barra lateral (ver
            sidebar.rs) — GtkLevelBar sin esto queda bastante más alta de
            lo que hace falta para una fila chica de sidebar. */
            /* Barrita de la carpeta activa en la barra lateral (se desliza, ver
            sidebar.rs update_indicator): pegada al borde, esquinas redondeadas a la derecha. */
            .sidebar-indicator {
                background-color: @waypoint_accent;
                border-radius: 0 3px 3px 0;
            }
            .drive-usage-bar { min-height: 6px; margin-top: 4px; margin-bottom: 2px; }
            .drive-usage-bar trough { min-height: 6px; border-radius: 3px; background-color: alpha(currentColor, 0.12); background-image: none; border: none; padding: 0; }
            .drive-usage-bar block { min-height: 6px; border: none; background-image: none; }
            .drive-usage-bar block.filled { border-radius: 3px; background-color: @waypoint_accent; transition: background-color 200ms ease; }
            .drive-usage-bar block.filled.drive-warn { background-color: #E8A23D; }
            .drive-usage-bar block.filled.drive-full { background-color: #E5484D; }
            .drive-usage-bar block.empty { background-color: transparent; }
            /* Botones de ventana 'Personalizado' — pedido real: que los
            botones de la barra de título se puedan sobreescribir en vez
            de seguir siempre el tema de ventana del sistema. Por default
            (sin la clase custom-winbtns en el headerbar) esto no pinta
            nada — el símbolo normal del tema instalado (Breeze u otro)
            se ve intacto. Con la clase puesta: el botón entero se pinta
            como un puntito de color, mismo criterio que macOS/GNOME.
            Bug real reportado, con captura: 'son 3 líneas... no parecen
            botones' — el ícono ahora se esconde de VERDAD (set_visible
            en Rust, no opacity acá) y el botón pide un tamaño cuadrado
            explícito (ver set_width_request/set_height_request en el
            view!) — antes el ícono seguía reservando su ancho aunque
            fuera invisible, y el ancho NATURAL de un botón de título
            (más ancho que alto en el tema instalado) daba un óvalo/línea
            en vez de un punto al redondearlo. min-width/min-height acá
            quedan como piso de más, por si el tamaño explícito de Rust
            no alcanzara a cargar todavía. */
            .waypoint-headerbar.custom-winbtns .winbtn-close,
            .waypoint-headerbar.custom-winbtns .winbtn-maximize,
            .waypoint-headerbar.custom-winbtns .winbtn-minimize {
                min-width: 13px; min-height: 13px; border-radius: 999px; padding: 0; margin: 0 3px;
            }
            .waypoint-headerbar.custom-winbtns .winbtn-close { background-color: #E5484D; }
            .waypoint-headerbar.custom-winbtns .winbtn-maximize { background-color: #3FAE5B; }
            .waypoint-headerbar.custom-winbtns .winbtn-minimize { background-color: #E8B23D; }
            .waypoint-headerbar.custom-winbtns .winbtn-close:hover,
            .waypoint-headerbar.custom-winbtns .winbtn-maximize:hover,
            .waypoint-headerbar.custom-winbtns .winbtn-minimize:hover { opacity: 0.85; }
            /* Fila activa de la barra lateral — pedido real: que se note
            dónde estás parado, con una transición suave al cambiar de
            carpeta (no un salto seco). El transition va en la clase base
            (siempre puesta), no en -active, para que tanto prender como
            apagar el resaltado animen igual. */
            .sidebar-row {
                transition: background-color 200ms ease, font-weight 200ms ease, border-color 200ms ease;
                border-radius: 6px;
                padding: 4px 8px;
                /* min-height: 0 — auditoría 2ª vuelta: el tema (Breeze)
                   impone un min-height a TODOS los botones; con contenido
                   de ~26px el botón quedaba más alto que eso y el bloque
                   ícono+texto se veía descentrado (el hijo no siempre se
                   centra solo). Con min-height 0 el botón abraza a su
                   contenido — no hay espacio extra donde descentrarse — y
                   el alto cómodo lo da el padding. */
                min-height: 0;
                /* Bug real reportado: 'la línea a la izquierda de la
                carpeta seleccionada va separada de la caja, y se anima
                independiente al cambiar de carpeta'. Causa: antes el
                borde izquierdo entraba/salía CAMBIANDO DE ANCHO (1px
                transparente a 3px de acento, con padding-left
                compensando para que el texto no saltara) — el ANCHO no
                estaba en la lista de transition, así que saltaba de
                golpe, mientras el COLOR sí se desvanecía suave — dos
                velocidades distintas para lo que debería ser UNA sola
                línea, y por eso se sentía separada, con vida propia.
                Ahora el borde es SIEMPRE 3px (transparente en reposo) —
                ancho constante, así solo queda por animar el color
                (que ya estaba en la lista), sin padding que compensar ni
                salto de ancho de por medio. */
                border-left: 3px solid transparent;
            }
            .sidebar-row:hover:not(.sidebar-row-active) { background-color: alpha(@waypoint_accent, 0.12); }
            /* Una sola marca por fila: sin el borde de acento del tema al pasar o al hacer clic.
            El anillo de foco queda solo para quien navega con el teclado. */
            .sidebar-row:hover, .sidebar-row:focus:not(:focus-visible), .sidebar-row:active {
                border-top-color: transparent; border-right-color: transparent; border-bottom-color: transparent; box-shadow: none;
            }
            .sidebar-row:focus:not(:focus-visible) { outline: none; }
            /* 0.16 → 0.32 + borde propio: a 0.16 sobre el papel oscuro
            nuevo (@waypoint_paper) seguía sin notarse nada — confirmado
            por captura real, 'Inicio' solo se distinguía por la negrita,
            ni un resto de fondo visible. Con más alpha Y un borde del
            mismo acento (no solo el relleno) queda una píldora de verdad,
            no una sombra apenas perceptible. */
            .sidebar-row-active {
                background-color: alpha(@waypoint_accent, 0.32);
                /* Sin barrita propia en el borde: la marca de carpeta activa ahora es la
                barrita animada de la barra lateral (.sidebar-indicator, ver sidebar.rs). */
                font-weight: 600;
            }
            .sidebar-row-active:hover { background-color: alpha(@waypoint_accent, 0.4); }
            /* Superficies propias para sidebar y barra de herramientas —
            'papel' fijo (claro/oscuro según @waypoint_paper, ver
            theme_prefix) en vez del mismo fondo plano que el panel de
            archivos — quedan como tarjetas elevadas encima del fondo
            recesado (@waypoint_bg), separadas por una línea fina
            (@waypoint_hair) en vez de un tinte de currentColor que
            dependía del tema/acento de turno y terminaba casi invisible
            contra Breeze (bug real: con alpha 0.025/0.035 no se notaba
            NADA contra Breeze oscuro). */
            .sidebar-panel {
                background-color: @waypoint_paper;
                border-right: 1px solid @waypoint_hair;
            }
            /* Barra de punta a punta, como en la maqueta (mw-toolbar) —
            antes era una tarjeta redondeada con margen alrededor (más
            angosta que la ventana entera). Sin border-radius/margen acá,
            solo una línea divisoria abajo — mismo criterio que
            .waypoint-headerbar arriba. */
            /* Opciones de los menus Ordenar y Ver: mismo aire que el resto de las filas. */
            .menu-radio { padding: 6px 8px; border-radius: 6px; }
            .menu-radio:hover { background-color: alpha(currentColor, 0.08); }
            /* Papelera: barra de acciones, aviso de archivos sueltos y cabecera de columnas. */
            .command-scroll scrollbar, .command-scroll scrollbar slider { min-width: 0; min-height: 0; margin: 0; padding: 0; border: none; opacity: 0; }
            .filter-flow > child, .filter-flow > child:hover, .filter-flow > child:focus { padding: 0; margin: 0; border: none; background: none; }
            .filter-flow button { min-height: 0; padding: 3px 8px; font-size: 0.9em; }
            .trash-actions { padding: 10px 16px; border-bottom: 1px solid @waypoint_hair; }
            .trash-actions button { padding: 6px 14px; }
            .trash-actions button:disabled { opacity: 1; color: alpha(currentColor, 0.5); border-color: alpha(currentColor, 0.18); }
            .trash-actions button:disabled image, .trash-actions button:disabled label { opacity: 0.85; }
            .trash-note { padding: 8px 16px; background-color: alpha(#e5a50a, 0.14); border-bottom: 1px solid @waypoint_hair; }
            .trash-head { margin: 8px 16px 0 16px; }
            .trash-empty-title { font-size: 1.25em; font-weight: 600; }
            .toolbar-bar {
                background-color: @waypoint_paper;
                border-bottom: 1px solid @waypoint_hair;
                padding: 7px 10px;
            }
            /* Barra de estado — misma idea que .waypoint-headerbar/
            .toolbar-bar: tarjeta de punta a punta, con su propia línea
            divisoria (arriba, en vez de abajo — está pegada al piso de
            la ventana). Antes esto era solo texto suelto sin ningún
            fondo/borde propio. */
            .statusbar {
                background-color: @waypoint_paper;
                border-top: 1px solid @waypoint_hair;
                padding: 6px 14px;
            }
            .statusbar label { font-size: 0.86em; }
            /* Fondo de color detrás de cada ícono, según tipo de archivo
            — ver entry_row::icon_chip_class. Se probó y se sacó: pedido
            real, con captura comparando de verdad contra la propuesta:
            'todos los archivos tienen un fondo sólido atrás, quita eso'.
            Las clases (chip-folder, chip-blend, etc.) se dejan puestas en
            Rust sin tocar — total esto abajo no pinta nada — para no
            arriesgar otro cambio de más en entry_row.rs/grid_entry_row.rs
            por algo puramente visual. */
            .chip-folder, .chip-blend, .chip-image, .chip-doc, .chip-sheet,
            .chip-txt, .chip-audio, .chip-video, .chip-zip, .chip-app, .chip-generic {
                background-color: transparent;
            }
            /* Datos en columnas (fecha, tamaño, barra de estado): letra normal con cifras de ancho
            fijo, que alinean sin dar aspecto de terminal. La ruta sí va monoespaciada. */
            .tabular-data { font-feature-settings: 'tnum'; }
            .path-entry-mono { font-family: monospace; }
            /* Chip 'cortado' explícito junto al nombre — antes el único
            indicio de un archivo marcado para Cortar era la fila entera
            atenuada (opacity), pedido real de la maqueta: una etiqueta
            de texto aparte, con look de 'estado temporal' (borde
            punteado, no sólido). */
            .cut-chip {
                font-family: monospace; font-size: 0.75em;
                color: alpha(currentColor, 0.7);
                border: 1px dashed alpha(currentColor, 0.35);
                border-radius: 999px; padding: 0 6px;
            }
            /* Migas de pan de la barra de dirección (ver rebuild_breadcrumb
            en main.rs) — superficie propia adentro de .toolbar-bar (mismo
            criterio que la maqueta: dos tintes de superficie anidados,
            no uno solo), monoespaciada como el resto de los datos. */
            .crumb-bar {
                background-color: @waypoint_surface2;
                border-radius: 6px; padding: 3px 4px;
            }
            .crumb-btn { padding: 2px 6px; min-height: 0; }
            /* La letra va en el texto de la miga y no en el botón: su menú de subcarpetas cuelga de
            él y salía diminuto y en monoespaciada. */
            .crumb-btn > label, .crumb-btn > box > label { font-family: monospace; font-size: 0.90em; }
            /* Mismo alto en modo migas y modo edición (pedido real: la caja
            saltaba de tamaño al hacer clic) — la Entry se aplana adentro de
            la barra y comparte min-height con los botones de miga. */
            .crumb-bar { min-height: 24px; }
            .crumb-btn { min-height: 24px; }
            .crumb-bar entry.path-entry-mono {
                min-height: 24px; padding: 0 6px; margin: 0; font-size: 0.90em;
                background: transparent; border: none; box-shadow: none; outline: none;
            }
            .crumb-btn:hover { background-color: alpha(currentColor, 0.08); }
            .crumb-btn-last > label, label.crumb-btn-last { font-weight: 600; }
            .crumb-sep { padding: 0 1px; }
            .crumb-sep > label { color: alpha(currentColor, 0.35); font-size: 0.83em; }
            /* Renombrado/creación in-line — rename_entry vive como hijo
            de gtk::Overlay, posicionado pixel a pixel sobre el Label del
            nombre (ver start_rename en main.rs), no un Popover (que por
            diseño no podía quedar ENCIMA del texto, solo adyacente). Acá
            solo hace falta apagarle el recuadro de 'campo de
            formulario' default y darle un resaltado suave del acento,
            mismo lenguaje visual que la fila SELECCIONADA (row:selected
            más arriba) — para que se sienta como 'el nombre, ahora
            editable' y no un formulario aparte. */
            /* Pedido real, con captura: 'al dejar de tener todo
            seleccionado, es como que el texto se duplica sobre sí
            mismo'. Causa real: el Label ORIGINAL de la fila sigue ahí
            abajo (nunca se esconde) — con fondo semi-transparente
            (alpha), se alcanzaba a ver A TRAVÉS del Entry, dando ese
            efecto de 'doble texto' apenas dejaba de estar toda la
            selección cubriéndolo con su propio resaltado. Fondo
            OPACO (@waypoint_paper — el mismo papel de toda la app, no
            un color nuevo) tapa el Label de abajo del todo, sin
            excepción, quede lo que quede seleccionado. */
            .rename-entry {
                background-color: @waypoint_paper;
                background-image: none;
                border: 1px solid @waypoint_accent;
                border-radius: 6px;
                box-shadow: none;
                padding: 1px 4px;
                min-height: 0;
            }
            .rename-scroller overshoot, .rename-scroller undershoot {
                background-image: none; background-color: transparent; box-shadow: none; border: none;
            }
            /* Botones sueltos de la barra de herramientas (grupo de
            navegación, alternador lista/grilla, pantalla dividida, '⋮')
            — antes cada uno quedaba con lo que sea que el tema del
            sistema les diera por default, algunos con caja visible y
            otros sin nada (pedido real: 'los ... no tienen un fondo de
            caja') — mismo criterio unificado que .mw-icon-btn de la
            maqueta: transparentes en reposo, una caja redondeada sutil
            al pasar el mouse, TODOS iguales entre sí. */
            .toolbar-bar button, .toolbar-bar > menubutton > button {
                min-width: 26px; min-height: 26px;
                border-radius: 6px;
                /* Pedido real (repetido): 'los botones aun tienen la
                outline del botón individual' — la regla de acá arriba
                nunca apagó el FONDO ni el BORDE que el tema (Breeze) le
                pone a un botón normal en reposo, solo la imagen de
                fondo y la sombra — por eso cada botón seguía viéndose
                con su propia caja aunque .view-seg/.nav-group más abajo
                ya tuvieran su fondo de GRUPO. Mismo criterio que ya
                usa .app-icon-btn (ver ese comentario grande, mismo tipo
                de bug). */
                background-color: transparent;
                border: none;
                background-image: none;
                box-shadow: none;
                padding: 0;
            }
            .toolbar-bar button:hover, .toolbar-bar > menubutton > button:hover {
                background-color: alpha(currentColor, 0.08);
            }
            /* Corrección real (pedido explícito, esta vez comparado de
            nuevo contra la maqueta — .mw-navgroup/.mw-viewseg SÍ
            tienen fondo propio de GRUPO ahí): 'la caja en los botones de
            arriba están mal, la caja debería de agrupar los botones, no
            que haya una caja individual, lo que debería de haber
            individual es cuando se seleccionan'. El GRUPO entero
            (.view-seg/.nav-group, el Box que los envuelve) lleva
            @waypoint_surface2 de fondo — un tercer tono, más chico que
            @waypoint_paper, para la ficha anidada (mismo --mw-
            surface-2 de la maqueta: barra de búsqueda, migas de pan,
            estos grupos). Los botones de ADENTRO siguen transparentes en
            reposo (ver .toolbar-bar button más arriba) — solo el que
            está ACTIVO (:checked, ej. la vista de lista/grilla actual)
            se levanta con su propia caja @waypoint_paper encima. */
            .view-seg, .nav-group {
                background-color: @waypoint_surface2;
                border-radius: 6px;
                padding: 2px;
            }
            .view-seg button {
                border-radius: 6px; min-width: 24px; min-height: 24px;
            }
            .view-seg button:checked {
                background-color: @waypoint_paper;
                box-shadow: none;
            }
            .nav-group button { min-width: 24px; min-height: 24px; }
            /* Barra de búsqueda ('Buscar en esta carpeta...') — pedido
            real: 'la barra es de un color muy distinto al resto de la
            UI'. gtk::SearchEntry comparte el mismo nodo CSS que
            cualquier Entry ('entry') pero con la clase '.search' propia
            del tema (Breeze la pinta bien distinta, blanca/con más
            contraste que el resto). Mismo @waypoint_surface2 que ya
            declara el comentario de acá arriba para 'barra de búsqueda,
            migas de pan, estos grupos' — antes solo se había aplicado a
            los otros dos. */
            entry.search {
                background-color: @waypoint_surface2;
                background-image: none;
                border: none;
                border-radius: 6px;
                box-shadow: none;
                color: inherit;
            }
            /* Cabeceras de columna y títulos de sección de la barra lateral: chicos y en negrita,
            con mayúscula solo al principio (en versalitas se leían peor). */
            .col-head-label { font-size: 0.88em; font-weight: 600; }
            .sidebar-section-title { font-weight: 600; }
            /* Encabezado de grupo en la lista (Agrupar por) */
            .group-header { font-weight: 600; font-size: 0.9em; opacity: 0.75; padding: 10px 40px 4px 40px; }
            /* Nombres de CARPETA en seminegrita (lista y grilla) —
               auditoría UI/UX (A5): diferenciación sutil entre carpetas y
               archivos sin colores nuevos. La clase la agrega post_view de
               entry_row.rs/grid_entry_row.rs solo si la entrada es_dir. */
            .row-name-dir { font-weight: 500; }
            /* Marcas de Git. En la grilla van en una esquina del icono, con fondo para que se
               lean sobre una miniatura. */
            .git-mark { font-weight: bold; min-width: 14px; }
            .git-mark.git-modified { color: #e0862c; }
            .git-mark.git-new { color: #2fa34f; }
            .git-mark.git-staged { color: #3b8eea; }
            .git-mark.git-conflict { color: #e5484d; }
            .git-mark.git-corner { color: #ffffff; border-radius: 999px; min-width: 17px; min-height: 17px; font-size: 0.8em; }
            .git-mark.git-corner.git-modified { background-color: #e0862c; color: transparent; }
            .git-mark.git-corner.git-new { background-color: #1f7a3a; color: #ffffff; }
            .git-mark.git-corner.git-staged { background-color: #2368c4; color: #ffffff; }
            .git-mark.git-corner.git-conflict { background-color: #cf2f35; color: #ffffff; }
            .git-ignored { opacity: 0.5; }
            /* Nombres de la GRILLA: alto reservado de 3 renglones (~52px a
               13px de cuerpo) — pedido real: los nombres todavía se ven
               afectados al cambiar el tamaño (al menos uno por fila). El
               ancho ya está fijado (width_chars/max_width_chars = 14), pero
               un nombre que envuelve a 2-3 renglones junto a vecinos de 1
               renglón hace filas desparejas, y al redimensionar los
               vecindarios se rebarajan: parecía que el nombre cambia. Con
               el alto reservado, TODAS las celdas son idénticas siempre — el
               único efecto de redimensionar la ventana es cuántas entran por
               fila. */
            .grid-name-label { min-height: 52px; }

            /* Sin el cuadrado de foco que Breeze dibuja alrededor de un botón después de
            hacer clic (o al pasar con Tab): pedido real, 'botones que quedan con un resaltado
            de la caja feo'. Solo se apaga el contorno; los estados hover/checked siguen. */
            button:focus, button:focus-visible, menubutton:focus, menubutton > button:focus,
            menubutton > button:focus-visible, togglebutton:focus, togglebutton:focus-visible,
            .flat:focus, .flat:focus-visible {
                outline: none; outline-width: 0; outline-color: transparent;
            }
            /* Quien navega con Tab SÍ necesita ver dónde está: anillo propio del acento, solo con teclado
            (el clic del mouse no activa focus-visible). */
            .kbd-nav button:focus, .kbd-nav menubutton > button:focus, .kbd-nav togglebutton:focus, .kbd-nav .flat:focus {
                outline: 2px solid @waypoint_accent; outline-offset: -2px;
            }
            /* El tema pinta ademas un borde de foco en los botones planos: sin teclado (al cerrar
            un menu, GTK devuelve el foco) quedaba un recuadro pegado. */
            window:not(.kbd-nav) button.flat:focus:not(:hover):not(:checked) {
                border-top-color: transparent; border-right-color: transparent; border-bottom-color: transparent; box-shadow: none;
            }
            window:not(.kbd-nav) button.flat:focus:not(:hover):not(:checked):not(.sidebar-row-active) { border-left-color: transparent; }
            /* Fila con el cursor del teclado pero sin seleccionar (Ctrl+flechas): contorno fino. */
            .kbd-nav row:focus:not(:selected), .kbd-nav flowboxchild:focus:not(:selected), .kbd-nav gridview > child:focus:not(:selected) {
                outline: 1px solid alpha(@waypoint_accent, 0.9); outline-offset: -2px;
            }
            ";

/// CSS completo — prefijo de tema (claro/oscuro) + el resto, estático.
/// Reconstruir esto y volver a cargarlo en el mismo `CssProvider` es lo
/// que permite que la app cambie de paleta EN VIVO cuando cambia
/// claro/oscuro (ver el `connect_notify_local` sobre
/// 'gtk-application-prefer-dark-theme' en la creación de la ventana) sin
/// tener que reiniciar nada.
pub(crate) fn full_css(dark: bool) -> String {
    // Muestras de color de carpeta: salen de la misma tabla que pinta los íconos.
    let swatches: String = waypoint_core::folder_colors::COLORS.iter().map(|(id, _, hex)| format!(".swatch.swatch-{id} {{ background-color: {hex}; }}\n")).collect();
    format!("{}{}{}{}", theme_prefix(dark), APP_CSS, swatches, PLAIN_LISTS)
}
