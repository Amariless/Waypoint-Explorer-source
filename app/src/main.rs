#![allow(deprecated)]
// Ventana real (no el piso de prueba anterior): barra lateral navegable a
// la izquierda + listado de archivos a la derecha, con un `Gtk::Paned` de
// verdad en el medio (arrastrable, a diferencia del ancho fijo que tiene
// hoy la barra lateral de la versión web — ver la conversación sobre la
// migración). Papelera todavía no tiene vista propia: por ahora muestra un
// aviso en vez de inventar contenido.
mod a11y;
mod app_icon;
mod commandbar;
mod dbus_filemanager;
mod dnd;
mod dialogs;
mod entry_row;
mod format;
mod grid_entry_row;
mod i18n;
mod icon_theme_dialog;
mod info_panel;
mod installed_apps;
mod pathbar;
mod taskbar;
mod preferences;
mod preferences_window;
mod preview_dialog;
mod rich_view;
mod rules_dialog;
mod sidebar;
mod split_pane;
mod sysclip;
mod trash_row;
mod tree_panel;
mod uiscale;
mod updater;
mod utility_dialogs;
mod vlist;

use entry_row::ColumnWidths;
use split_pane::SplitPaneModel;
use waypoint_core::fs_ops::{self, EntryMeta, TrashEntry};
use gtk::prelude::*;
use relm4::factory::FactoryVecDeque;
use relm4::prelude::*;
use sidebar::{SidebarModel, SidebarOutput};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use trash_row::{TrashRow, TrashRowOutput};

// Restos de descargas a medio bajar — vista simple los esconde en
// CUALQUIER carpeta, no solo en Descargas (mismo criterio que la
// versión web). pub(crate): split_pane.rs aplica el mismo filtro (el
// panel dividido comparte la vista simple).
pub(crate) const NOISE_EXTENSIONS: &[&str] = &["part", "crdownload", "download"];
// Espacio real (no CSS) entre celdas de la grilla — pedido real: "pon
// algo de espacio vacío entre archivos... permite crear el espacio de
// selección en esos espacios también". El tick callback que recalcula
// columnas (ver "model.grid_widget = ...") tiene que conocer este mismo
// número para no pasarse de columnas.
/// Margen lateral izquierdo+derecho del FlowBox de la grilla (el mismo
/// valor va en set_margin_start/set_margin_end del view!) — el cálculo de
/// columnas del callback de resize lo descuenta de `flow.width()`.
const GRID_MARGIN_SIDES: i32 = 24;
// Umbral compartido entre handle_dir_load_batch (deja de repoblar en
// cada tanda arriba de esto) y handle_dir_load_done (suaviza con
// opacidad la repoblación FINAL arriba de esto) — ver los comentarios
// grandes en cada uno.
const PROGRESSIVE_RENDER_LIMIT: usize = 300;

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
fn theme_prefix(dark: bool) -> String {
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
    format!(
        "
        @define-color waypoint_bg {bg};
        @define-color waypoint_paper {paper};
        @define-color waypoint_hair {hair};
        @define-color waypoint_surface2 {surface2};
        /* Acento FIJO de la propuesta (hsl(199,84%,54%) en la maqueta) —
        antes esto usaba @waypoint_accent del sistema para 'respetar' el
        acento que el usuario tenga elegido en KDE, pero eso significaba
        que el acento NUNCA se parecía al de la maqueta si el usuario no
        tenía elegido justo ese azul — pedido real, después de la
        captura: 'todos los colores son distintos'. Ahora es el mismo
        azul fijo en claro y en oscuro, como en la maqueta. */
        @define-color waypoint_accent #27AEEC;
        @define-color waypoint_accent_fg #FFFFFF;

        /* Fondo recesado detrás de TODO — se ve donde list/flowbox son
        transparentes (regla más abajo) y en cualquier margen alrededor de
        las tarjetas de abajo. Reemplaza el @window_bg_color del tema de
        turno, que es lo que hacía que 'aplicar el tema' no cambiara nada
        a simple vista. */
        window, .background {{ background-color: @waypoint_bg; }}
        /* Tipografía de la propuesta ('Archivo' para el texto de la UI en
        general) — con degradación agraciada: si el usuario no tiene la
        fuente instalada (no viene con ningún Linux por default), esto cae
        solo a la pila de siempre sin romper nada, igual que en CSS de
        navegador. */
        window {{ font-family: 'Archivo', -apple-system, 'Segoe UI', sans-serif; }}
        "
    )
}

/// Resto del CSS de la app — estático, no depende de claro/oscuro (los
/// tokens @waypoint_* de arriba ya resuelven eso). Separado en su
/// propia constante (en vez de vivir pegado al `load_from_data` de más
/// abajo) para poder reconstruir el CSS completo — prefijo + esto — cada
/// vez que cambia el modo claro/oscuro en caliente, sin duplicar este
/// bloque grande dos veces en el código.
const APP_CSS: &str = "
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
            .prefs-nav-box { background-color: @waypoint_surface2; border-right: 1px solid @waypoint_hair; }
            .prefs-nav { background-color: transparent; }
            .prefs-nav row { border-radius: 0; padding: 9px 16px; border-left: 3px solid transparent; }
            .prefs-nav row:hover { background-color: alpha(currentColor, 0.06); }
            .prefs-nav row:selected { background-color: alpha(@waypoint_accent, 0.14); border-left-color: @waypoint_accent; color: inherit; }
            .prefs-nav row:selected label { font-weight: 600; }
            .prefs-title { font-weight: 600; }
            /* Interruptores, checks y campos de texto de la app. */
            switch {
                min-width: 40px; min-height: 22px; border-radius: 999px; border: none; box-shadow: none; outline: none;
                background-image: none; background-color: alpha(currentColor, 0.30); padding: 0;
            }
            switch:checked { background-color: @waypoint_accent; }
            switch slider {
                min-width: 16px; min-height: 16px; margin: 3px; border-radius: 999px; border: none;
                background-image: none; background-color: #FFFFFF; box-shadow: 0 1px 2px alpha(#000000, 0.35);
            }
            check, radio {
                min-width: 16px; min-height: 16px; border: 1.5px solid alpha(currentColor, 0.5);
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
            .prefs-window button:not(.flat):not(.pill):not(.titlebutton) {
                background-image: none; background-color: alpha(currentColor, 0.09); border: none; box-shadow: none;
                border-radius: 6px; padding: 6px 12px; min-height: 0;
            }
            .prefs-window button:not(.flat):not(.pill):hover { background-color: alpha(currentColor, 0.16); }
            .prefs-group {
                background-color: alpha(currentColor, 0.045);
                border: 1px solid @waypoint_hair; border-radius: 8px;
            }
            .prefs-row { padding: 11px 14px; }
            .prefs-seg-label {
                font-size: 0.79em; text-transform: uppercase; letter-spacing: .06em;
                font-weight: 700; color: alpha(currentColor, 0.55);
            }
            .prefs-seg {
                background-color: alpha(currentColor, 0.07);
                border-radius: 6px; padding: 2px;
            }
            .prefs-seg button {
                border: none; background: none; box-shadow: none; font-size: 0.90em;
                padding: 5px 8px; border-radius: 6px; transition: background-color .15s;
            }
            .prefs-seg button:checked {
                background-color: alpha(currentColor, 0.2); font-weight: 700;
                box-shadow: 0 1px 2px alpha(#000000, 0.18);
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
            .video-surface { background-color: #000000; }
            .info-panel-host { border-left: 1px solid @waypoint_hair; background-color: @waypoint_paper; }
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
            .command-bar > button:disabled, .command-bar > menubutton > button:disabled { opacity: 0.35; }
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
            .tab-hidden-count { font-size: 0.83em; font-weight: 700; color: @waypoint_accent; }
            .tab-indicator { background-color: @waypoint_accent; border-radius: 2px 2px 0 0; }
            .tab-pill.active-tab label { font-weight: bold; }
            /* Rectángulo de selección 'por goma elástica' (arrastrar
            desde una zona vacía) — semitransparente, con el color de
            acento, para que se note pero sin tapar lo que hay debajo. */
            .rubber-band {
                background-color: alpha(@waypoint_accent, 0.25);
                border: 1px solid @waypoint_accent;
            }
            /* Banner de error (ver error_revealer en main.rs) — rojo fijo
            (no el color de acento, que puede ser CUALQUIER cosa según el
            tema del usuario) para que se lea inequívocamente como error
            en cualquier tema claro/oscuro. */
            .error-banner {
                background-color: alpha(#e01b24, 0.15);
                border: 1px solid alpha(#e01b24, 0.4);
                border-radius: 6px;
            }
            .error-banner label { color: #e01b24; }
            /* Aviso positivo (ver notice_revealer) — verde fijo, mismo
            criterio que error-banner (no el color de acento del tema). */
            .notice-banner {
                background-color: alpha(#26a269, 0.15);
                border: 1px solid alpha(#26a269, 0.4);
                border-radius: 6px;
            }
            .notice-banner label { color: #26a269; }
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
                min-width: 4px;
                min-height: 4px;
            }
            /* Botones de cabecera de columna: mismo padding que una
            Label suelta (0), para que el texto quede arriba de su
            columna de verdad y no corrido por el padding que trae un
            botón normal (pedido real: 'los títulos de las columnas no
            están arriba de su respectiva columna'). */
            .column-header-btn { padding: 2px 0; }
            /* Pedido real: 'todavía está la caja negra donde están los
            archivos'. GtkListBox/GtkFlowBox traen su propio nodo CSS
            'view'/'background' que en algunos temas se pinta con un
            color fijo (a veces negro) en vez de heredar el fondo real de
            la ventana — forzarlo a transparente hace que se vea la MISMA
            superficie que el resto de la app detrás (el fondo recesado
            propio del tema, ver .waypoint_bg más arriba). */
            list, flowbox { background-color: transparent; }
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
            row:hover:not(:selected), flowboxchild:hover:not(:selected), gridview > child:hover:not(:selected) {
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
            /* Las listas virtualizadas traen fondo propio (color 'view' del tema): se saca, el fondo es el de la ventana. */
            listview, gridview, listview > row, gridview > child { background-color: transparent; background-image: none; }
            listview, gridview { background: none; }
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
            que una carpeta acepta el archivo — se prende esto a mano en
            vez, en blanco fijo (no @waypoint_accent — así no vuelve a
            depender de qué color de acento tenga el tema de turno). Se
            aplica sobre el row/flowboxchild — el 'botón seleccionable'
            entero, la CAJA — no sobre el Label del nombre solo. Ver
            connect_enter/leave en entry_row.rs/grid_entry_row.rs. */
            /* outline, no border — pedido real: 'eso cambia el tamaño de
            la caja, haciendo que salten las cajas alrededor'. Un border
            de verdad ocupa espacio y empuja el layout; un outline se
            pinta ENCIMA sin reservar espacio propio, así que prenderlo/
            apagarlo no mueve nada alrededor. outline-offset negativo lo
            mete un poco para adentro para que no se salga del borde de
            la fila. */
            .drop-ok { background-color: alpha(#ffffff, 0.18); outline: 2px solid #ffffff; outline-offset: -2px; border-radius: 6px; }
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
            .drive-usage-bar trough { min-height: 6px; border-radius: 3px; background-color: alpha(currentColor, 0.12); border: none; padding: 0; }
            .drive-usage-bar block { min-height: 6px; border: none; }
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
                font-weight: 700;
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
            /* Tipografía monoespaciada para datos tabulares (fecha/tipo/
            tamaño de cada fila, y la ruta de la barra de navegación) —
            mismo criterio que la maqueta: los números/extensiones quedan
            alineados entre sí en vez de bailar según el ancho de cada
            carácter. 'IBM Plex Mono' primero (como en la maqueta), con
            degradación a la familia genérica 'monospace' si no está
            instalada — GTK siempre puede resolver esa última. */
            .tabular-data, .path-entry-mono { font-family: 'IBM Plex Mono', ui-monospace, monospace; }
            /* Chip 'cortado' explícito junto al nombre — antes el único
            indicio de un archivo marcado para Cortar era la fila entera
            atenuada (opacity), pedido real de la maqueta: una etiqueta
            de texto aparte, con look de 'estado temporal' (borde
            punteado, no sólido). */
            .cut-chip {
                font-family: 'IBM Plex Mono', ui-monospace, monospace; font-size: 0.75em;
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
            .crumb-btn {
                padding: 2px 6px; min-height: 0;
                font-family: 'IBM Plex Mono', ui-monospace, monospace; font-size: 0.90em;
            }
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
            .crumb-btn-last { font-weight: 700; }
            .crumb-sep { color: alpha(currentColor, 0.35); font-size: 0.83em; padding: 0 1px; }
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
            /* Cabeceras de columna (NOMBRE/MODIFICADO/TIPO/TAMAÑO) y
            títulos de sección de la barra lateral (MARCADORES/UNIDADES)
            — versalita chica con tracking, como en la maqueta, en vez de
            texto normal. El paso a mayúscula va en Rust (label.to_
            uppercase()/labels ya en mayúscula) porque GTK CSS no tiene
            text-transform — acá solo el tracking/tamaño/peso.
            letter-spacing SÍ lo soporta el motor de CSS de GTK. */
            .col-head-label { font-size: 0.83em; font-weight: 700; letter-spacing: 0.06em; }
            .sidebar-section-title { letter-spacing: 0.08em; }
            /* Nombres de CARPETA en seminegrita (lista y grilla) —
               auditoría UI/UX (A5): diferenciación sutil entre carpetas y
               archivos sin colores nuevos. La clase la agrega post_view de
               entry_row.rs/grid_entry_row.rs solo si la entrada es_dir. */
            .row-name-dir { font-weight: 600; }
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
            ";

/// CSS completo — prefijo de tema (claro/oscuro) + el resto, estático.
/// Reconstruir esto y volver a cargarlo en el mismo `CssProvider` es lo
/// que permite que la app cambie de paleta EN VIVO cuando cambia
/// claro/oscuro (ver el `connect_notify_local` sobre
/// 'gtk-application-prefer-dark-theme' en la creación de la ventana) sin
/// tener que reiniciar nada.
fn full_css(dark: bool) -> String {
    format!("{}{}", theme_prefix(dark), APP_CSS)
}

/// Carpetas de sistema en "/" que la vista simple esconde.
const SYSTEM_ROOT_DIRS: &[&str] = &[
    "bin", "boot", "dev", "etc", "lib", "lib32", "lib64", "libx32", "lost+found", "proc", "root", "run", "sbin", "srv", "sys", "usr", "var", "sysroot", "efi",
];

/// Abre `submenu` al pasar el mouse por `trigger` y quedarse un ratito
/// (no al instante) — pedido real: "los desplegables que requieren poner
/// el mouse encima son demasiado sensibles, deberían de esperar a que el
/// mouse esté por encima de ellos por un momento antes de abrirse solos".
/// Un generación (hover_gen) evita que un temporizador VIEJO (de un paso
/// del mouse anterior que ya se fue) abra el submenú de todos modos —
/// connect_leave lo invalida apenas el mouse se va, sea cual sea el
/// motivo (se fue del todo, entró al submenú, lo que sea).

fn wire_hover_open_submenu(trigger: &impl IsA<gtk::Widget>, submenu: &gtk::Popover) {
    const HOVER_OPEN_DELAY_MS: u64 = 350;
    let hover = gtk::EventControllerMotion::new();
    let hover_gen: Rc<Cell<u32>> = Rc::new(Cell::new(0));
    {
        let submenu = submenu.clone();
        let hover_gen = hover_gen.clone();
        hover.connect_enter(move |_, _, _| {
            let my_gen = hover_gen.get().wrapping_add(1);
            hover_gen.set(my_gen);
            let submenu = submenu.clone();
            let hover_gen = hover_gen.clone();
            gtk::glib::timeout_add_local_once(std::time::Duration::from_millis(HOVER_OPEN_DELAY_MS), move || {
                if hover_gen.get() == my_gen {
                    submenu.popup();
                }
            });
        });
    }
    hover.connect_leave(move |_| {
        hover_gen.set(hover_gen.get().wrapping_add(1));
    });
    trigger.add_controller(hover);
}

/// true si `w` es (o vive adentro de) la fila de un archivo de la lista
/// principal (la caja con la clase "entry-row-cell", ver vlist.rs). Los
/// gestos del panel lo usan para no robarle el clic a la fila.
fn within_file_row(w: &gtk::Widget) -> bool {
    let mut cur = Some(w.clone());
    while let Some(widget) = cur {
        if widget.has_css_class("entry-row-cell") {
            return true;
        }
        cur = widget.parent();
    }
    false
}

/// true si `w` es (o vive adentro de) una celda de la grilla principal (la
/// caja con la clase "grid-entry-cell", ver vlist.rs).
fn within_grid_cell(w: &gtk::Widget) -> bool {
    let mut cur = Some(w.clone());
    while let Some(widget) = cur {
        if widget.has_css_class("grid-entry-cell") {
            return true;
        }
        cur = widget.parent();
    }
    false
}


/// true si `w` vive adentro de la sección de "apps y juegos instalados"
/// (marcada con la clase "installed-apps-section" en installed_apps.rs).
/// Los gestos del envoltorio del panel (goma elástica, menú de fondo)
/// chequean esto para no robarle los clics a NADA de la sección: sus
/// headers de categoría son Boxes (no Buttons) — el chequeo viejo
/// "¿hay un Button ancestro?" no los cubría y el claim de espacio vacío
/// cancelaba (::cancel) el GestureClick del header: las categorías no
/// contraían (bug real reportado: "no puedo contraer las pestañas como
/// 'apps y juegos instalados', 'steam'").
fn in_installed_apps_section(w: &gtk::Widget) -> bool {
    let mut cur = Some(w.clone());
    while let Some(widget) = cur {
        if widget.has_css_class("installed-apps-section") {
            return true;
        }
        cur = widget.parent();
    }
    false
}

/// Aplica un ESTADO de selección al Entry de renombrado (pedido real:
/// "que al presionar F2 se active el renombrar con el nombre seleccionado
/// (ya está), si se vuelve a presionar, se cambia la selección a solo la
/// extensión, si se vuelve a presionar se selecciona todo, y si se vuelve
/// a presionar vuelve al inicio"). Estados: 0 = solo el nombre (sin
/// extensión — el comportamiento que ya tenía la primera F2), 1 = solo la
/// extensión (el punto incluido), 2 = todo. Sin punto (o punto inicial,
/// tipo .bashrc) no hay extensión que seleccionar: los estados 0 y 1 caen
/// a selección completa.
fn rename_select(buffer: &gtk::TextBuffer, state: u8) {
    let text = buffer.text(&buffer.start_iter(), &buffer.end_iter(), false).to_string();
    let n = text.chars().count() as i32;
    let dot = text
        .char_indices()
        .rev()
        .find(|(i, c)| *c == '.' && *i > 0)
        .map(|(i, _)| i as i32);
    let (from, to) = match state {
        0 => (0, dot.unwrap_or(n)),
        1 => match dot {
            Some(d) => (d, n),
            None => (0, n),
        },
        _ => (0, n),
    };
    let mut a = buffer.start_iter();
    a.forward_chars(from);
    let mut b = buffer.start_iter();
    b.forward_chars(to);
    buffer.select_range(&a, &b);
}

/// Una columna de datos de la vista de lista (Modificado/Tipo/Tamaño) —
/// promovido a nivel de módulo (antes vivía adentro de `init()`) para
/// poder guardar `Rc<Vec<ColumnHandle>>` como campo de AppModel
/// (`column_handles`) y así reusarlo tanto para el resize en vivo (ya
/// existía) como para esconder/mostrar la columna entera (pedido real:
/// "no se pueden ocultar columnas en vista de lista").
struct ColumnHandle {
    widget: gtk::Box,
    header_btn: gtk::Button,
    // Clase CSS que marca el Label de esta columna en CADA fila (ver
    // entry_row.rs: row-col-date/row-col-kind/row-col-size) — hace falta
    // para actualizarlas TODAS directo, sin pasar por relm4/mensajes (ver
    // el comentario grande en connect_drag_update, mismo motivo).
    row_css_class: &'static str,
    get: fn((i32, i32, i32)) -> i32,
    set: fn(&mut (i32, i32, i32), i32),
    min: i32,
    max: i32,
}

/// Si hace falta confirmar antes de borrar esta selección. Real (afuera
/// de cualquier comprimido): solo si hay alguna carpeta CON CONTENIDO —
/// ver el pedido real citado en AppMsg::DeleteSelected. Adentro de un
/// comprimido: SIEMPRE — ahí `7z d` borra la entrada de una, sin
/// papelera de por medio (ni siquiera un archivo suelto tiene esa red de
/// seguridad), así que no vale aplicar el mismo criterio relajado.
/// rename_path, pero también sabe renombrar una entrada que está ADENTRO
/// de un comprimido (ver archive::rename_entry) — `path` puede ser una
/// ruta real o una ruta virtual "archivo.zip!/carpeta/nombre.ext",
/// `new_name` es SOLO el nombre nuevo (sin ruta), igual que ya esperaba
/// fs_ops::rename_path.
fn rename_path_maybe_virtual(path: String, new_name: String) -> Result<String, String> {
    match waypoint_core::archive::parse_virtual_path(&path) {
        Some((archive_path, internal)) => {
            let new_internal = match internal.rfind('/') {
                Some(i) => format!("{}/{new_name}", &internal[..i]),
                None => new_name,
            };
            waypoint_core::archive::rename_entry(&archive_path, &internal, &new_internal)?;
            Ok(format!("{archive_path}{}{new_internal}", waypoint_core::archive::VIRTUAL_SEP))
        }
        None => fs_ops::rename_path(path, new_name),
    }
}

/// ¿Esta carpeta/archivo es "mucho"? Recorre el árbol con tope: más de 50 archivos,
/// 1 GiB o un árbol enorme cuentan como mucho (ante la duda, preguntar).
fn is_big_delete(path: &std::path::Path) -> bool {
    const MAX_FILES: usize = 50;
    const MAX_BYTES: u64 = 1 << 30;
    const MAX_VISITED: usize = 5000;
    let (mut files, mut bytes, mut visited) = (0usize, 0u64, 0usize);
    let mut stack = vec![path.to_path_buf()];
    while let Some(p) = stack.pop() {
        let Ok(meta) = std::fs::symlink_metadata(&p) else { continue };
        if meta.is_dir() {
            let Ok(rd) = std::fs::read_dir(&p) else { continue };
            for e in rd.flatten() {
                visited += 1;
                if visited > MAX_VISITED {
                    return true;
                }
                stack.push(e.path());
            }
        } else {
            files += 1;
            bytes += meta.len();
            if files > MAX_FILES || bytes >= MAX_BYTES {
                return true;
            }
        }
    }
    false
}

/// Reglas de confirmación al eliminar (modo "smart", el predeterminado, parecido a
/// Windows con papelera): a la papelera se va sin preguntar mientras sea poco y
/// liviano (se recupera y además está Ctrl+Z); se pregunta si son 10 o más ítems, si
/// hay una carpeta con más de 50 archivos o la selección pasa 1 GiB, si el tipo está
/// en la lista del usuario, o siempre que no haya papelera de por medio.
fn needs_delete_confirmation(paths: &[String]) -> bool {
    let prefs = preferences::load();
    if paths.first().is_some_and(|p| waypoint_core::archive::parse_virtual_path(p).is_some()) {
        return prefs.confirm_delete_in_archives;
    }
    let listed_extension = paths.iter().any(|p| {
        let ext = std::path::Path::new(p).extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        !ext.is_empty() && prefs.confirm_delete_extensions.iter().any(|x| *x == ext)
    });
    if listed_extension {
        return true;
    }
    match prefs.confirm_delete_mode.as_str() {
        "never" => false,
        "always" => true,
        _ => paths.len() >= 10 || paths.iter().any(|p| is_big_delete(std::path::Path::new(p))),
    }
}

#[derive(PartialEq, Eq, Clone, Copy, Debug)]
enum Mode {
    Folder,
    Trash,
}

#[derive(PartialEq, Eq, Clone, Copy, Debug)]
enum ViewMode {
    List,
    Grid,
}

/// Goma elástica de selección anclada al CONTENIDO: el punto donde se empezó a arrastrar se queda
/// pegado al archivo (no a la pantalla), así que al hacer scroll con la rueda, o al acercar el mouse
/// al borde (se desplaza solo), se seleccionan también los que ya salieron de la vista.
#[derive(Clone)]
struct Band(std::rc::Rc<BandInner>);

struct BandInner {
    grid: bool,
    active: std::cell::Cell<bool>,
    start: std::cell::Cell<(f64, f64)>,
    start_scroll: std::cell::Cell<f64>,
    offset: std::cell::Cell<(f64, f64)>,
    tick: std::cell::RefCell<Option<gtk::glib::SourceId>>,
    wrap: std::cell::RefCell<Option<gtk::Widget>>,
    rect: std::cell::RefCell<Option<gtk::Widget>>,
    list: std::cell::RefCell<Option<vlist::FileList>>,
}

impl Band {
    fn new(grid: bool) -> Self {
        Band(std::rc::Rc::new(BandInner {
            grid,
            active: Default::default(),
            start: Default::default(),
            start_scroll: Default::default(),
            offset: Default::default(),
            tick: Default::default(),
            wrap: Default::default(),
            rect: Default::default(),
            list: Default::default(),
        }))
    }

    /// Se llama una vez armada la ventana: la caja envoltura (donde está el gesto), el rectángulo
    /// visible de la goma y la lista/grilla.
    fn attach(&self, wrap: &impl IsA<gtk::Widget>, rect: &impl IsA<gtk::Widget>, list: &vlist::FileList) {
        *self.0.wrap.borrow_mut() = Some(wrap.clone().upcast());
        *self.0.rect.borrow_mut() = Some(rect.clone().upcast());
        *self.0.list.borrow_mut() = Some(list.clone());
        if let Some(adj) = list.vadjustment() {
            let me = self.clone();
            adj.connect_value_changed(move |_| {
                if me.0.active.get() {
                    me.refresh();
                }
            });
        }
    }

    fn scroll_now(&self) -> f64 {
        self.0.list.borrow().as_ref().and_then(|l| l.vadjustment()).map(|a| a.value()).unwrap_or(0.0)
    }

    fn begin(&self, x: f64, y: f64) {
        self.0.active.set(true);
        self.0.start.set((x, y));
        self.0.offset.set((0.0, 0.0));
        self.0.start_scroll.set(self.scroll_now());
        // Desplazamiento automático mientras el mouse esté cerca (o más allá) del borde de arriba/abajo.
        let me = self.clone();
        let id = gtk::glib::timeout_add_local(std::time::Duration::from_millis(16), move || {
            if !me.0.active.get() {
                return gtk::glib::ControlFlow::Break;
            }
            let Some(wrap) = me.0.wrap.borrow().clone() else { return gtk::glib::ControlFlow::Continue };
            let bh = wrap.height() as f64;
            let y = me.0.start.get().1 - (me.scroll_now() - me.0.start_scroll.get());
            let _ = y; // el mouse real se calcula con el offset guardado
            let (_, sy0) = me.0.start.get();
            let pointer_y = sy0 + me.0.offset.get().1;
            let zone = 36.0;
            let dy = if pointer_y < zone {
                -((zone - pointer_y) * 0.45).clamp(2.0, 45.0)
            } else if pointer_y > bh - zone {
                ((pointer_y - (bh - zone)) * 0.45).clamp(2.0, 45.0)
            } else {
                0.0
            };
            if dy != 0.0 {
                if let Some(adj) = me.0.list.borrow().as_ref().and_then(|l| l.vadjustment()) {
                    let max = (adj.upper() - adj.page_size()).max(0.0);
                    adj.set_value((adj.value() + dy).clamp(0.0, max));
                }
            }
            gtk::glib::ControlFlow::Continue
        });
        *self.0.tick.borrow_mut() = Some(id);
    }

    fn update(&self, ox: f64, oy: f64) {
        self.0.offset.set((ox, oy));
        self.refresh();
    }

    fn end(&self) {
        self.0.active.set(false);
        if let Some(id) = self.0.tick.borrow_mut().take() {
            id.remove();
        }
        if let Some(r) = self.0.rect.borrow().as_ref() {
            r.set_visible(false);
        }
    }

    fn refresh(&self) {
        let (Some(wrap), Some(rect), Some(list)) = (self.0.wrap.borrow().clone(), self.0.rect.borrow().clone(), self.0.list.borrow().clone()) else { return };
        let (bw, bh) = (wrap.width() as f64, wrap.height() as f64);
        let (sx, sy0) = self.0.start.get();
        let (ox, oy) = self.0.offset.get();
        let scroll = self.scroll_now();
        let sy = sy0 - (scroll - self.0.start_scroll.get()); // dónde cae hoy el punto de partida en la pantalla
        let cx = (sx + ox).clamp(0.0, bw);
        let cy = (sy0 + oy).clamp(0.0, bh);
        // Rectángulo visible (recortado a lo que se ve).
        let (vy0, vy1) = (sy.clamp(0.0, bh), cy);
        let (left, w) = (sx.min(cx), (cx - sx).abs());
        let (top, h) = (vy0.min(vy1), (vy1 - vy0).abs());
        rect.set_margin_start(left as i32);
        rect.set_margin_top(top as i32);
        rect.set_size_request(w as i32, h as i32);
        rect.set_visible(true);
        // Selección: en coordenadas de CONTENIDO, sin recortar el punto de partida.
        let Some((vx, vy)) = wrap.translate_coordinates(list.widget(), 0.0, 0.0) else { return };
        let (yc_start, yc_cur) = (sy0 + vy + self.0.start_scroll.get(), cy + vy + scroll);
        if self.0.grid {
            let hits = list.indices_in_content_rect(left + vx, left + w + vx, yc_start, yc_cur);
            list.select_only(&hits);
        } else if let (Some(a), Some(b)) = (list.index_at_content_y(yc_start), list.index_at_content_y(yc_cur)) {
            list.select_range(a.min(b) as i32, a.max(b) as i32);
        }
    }
}

/// Campo por el que ordena la vista de lista — clic en la cabecera de
/// columna correspondiente (ver rebuild de la cabecera en el view!).
#[derive(PartialEq, Eq, Clone, Copy, Debug)]
enum SortField {
    Name,
    Modified,
    Kind,
    Size,
}

/// Filtros de la barra de resultados de búsqueda. Los tres índices son los de sus desplegables
/// (0 = sin filtro).
fn search_filters_match(e: &EntryMeta, ftype: u32, fsize: u32, fdate: u32, now_ms: i64) -> bool {
    let mime = e.mime.as_deref().unwrap_or("");
    let ext = e.extension.as_deref().map(str::to_lowercase).unwrap_or_default();
    let type_ok = match ftype {
        1 => e.is_dir,
        2 => !e.is_dir && mime.starts_with("image/"),
        3 => {
            !e.is_dir
                && (mime.starts_with("text/")
                    || mime == "application/pdf"
                    || mime.contains("officedocument")
                    || mime.contains("opendocument")
                    || mime.contains("msword")
                    || mime.contains("ms-excel")
                    || mime.contains("ms-powerpoint")
                    || matches!(ext.as_str(), "md" | "txt" | "doc" | "docx" | "odt" | "pdf" | "rtf" | "epub"))
        }
        4 => !e.is_dir && mime.starts_with("audio/"),
        5 => !e.is_dir && mime.starts_with("video/"),
        6 => !e.is_dir && waypoint_core::archive::is_archive_extension(&e.path),
        _ => true,
    };
    if !type_ok {
        return false;
    }
    let min_size: u64 = match fsize {
        1 => 1 << 20,
        2 => 100 << 20,
        3 => 1 << 30,
        _ => 0,
    };
    if min_size > 0 && (e.is_dir || e.size < min_size) {
        return false;
    }
    let max_age_days: i64 = match fdate {
        1 => 1,
        2 => 7,
        3 => 30,
        4 => 365,
        _ => 0,
    };
    max_age_days == 0 || e.modified >= now_ms - max_age_days * 86_400_000
}

/// Carpeta de `path` relativa a `base` ("sub/dir"), o None si está directamente en `base`.
fn relative_parent(base: &str, path: &str) -> Option<String> {
    let parent = std::path::Path::new(path).parent()?;
    let rel = parent.strip_prefix(base).ok()?;
    let rel = rel.to_string_lossy().to_string();
    (!rel.is_empty()).then_some(rel)
}

fn sort_field_name(f: SortField) -> &'static str {
    match f {
        SortField::Name => "name",
        SortField::Modified => "modified",
        SortField::Kind => "kind",
        SortField::Size => "size",
    }
}

fn sort_field_from_name(name: &str) -> SortField {
    match name {
        "modified" => SortField::Modified,
        "kind" => SortField::Kind,
        "size" => SortField::Size,
        _ => SortField::Name,
    }
}

#[derive(Clone, Copy, Debug)]
enum ClipMode {
    Copy,
    Cut,
}

/// Pedido real (revisión a fondo): "no hay ningún mecanismo de undo" —
/// Ctrl+Z de UN SOLO nivel (deshace la última acción, no hay historial
/// ni rehacer) sobre las acciones más comunes y de verdad reversibles:
/// renombrar (una o en lote), mover (Cortar+Pegar, con ConflictMode::
/// AutoRename — Overwrite mandó algo a la papelera de por medio, no se
/// puede revertir limpio con este diseño así que esas no se graban),
/// eliminar (restaura de la papelera) y crear (manda lo creado a la
/// papelera). A propósito AFUERA de este alcance: Copiar (no hay nada
/// que "deshacer" de verdad salvo borrar la copia, no tan claramente
/// esperado), arrastrar y soltar, cualquier operación adentro de un
/// comprimido, y el panel de pantalla dividida (tiene sus propias
/// operaciones, con su propio historial de deshacer si algún día hace
/// falta). ACTUALIZADO: es una pila (hasta MAX_UNDO acciones, Ctrl+Z deshace
/// la última primero) y también cubre Copiar (las copias van a la papelera)
/// y arrastrar y soltar sobre el panel o una pestaña. Todavía sin rehacer.
#[derive(Clone, Debug)]
enum UndoAction {
    Rename { old_path: String, new_path: String },
    BatchRename(Vec<(String, String)>),
    // (ruta original, a dónde terminó moviéndose) — el destino real
    // puede diferir del ingenuo "carpeta + mismo nombre" si hubo que
    // auto-renombrar por un choque, por eso hace falta que move_paths
    // devuelva esto en vez de reconstruirlo a mano acá.
    Move(Vec<(String, String)>),
    // (nombre, carpeta padre ORIGINAL) de cada ítem — alcanza para
    // pedirle a restore_trash_item que lo traiga de vuelta.
    Delete(Vec<(String, String)>),
    Create { path: String },
    // Copias creadas (se mandan a la papelera al deshacer).
    Copy(Vec<String>),
}

fn name_and_parent(path: &str) -> Result<(String, String), String> {
    let p = std::path::Path::new(path);
    let name = p.file_name().ok_or("Ruta inválida")?.to_string_lossy().to_string();
    let parent = p.parent().ok_or("Ruta inválida")?.to_string_lossy().to_string();
    Ok((name, parent))
}

/// Revierte una `UndoAction` de verdad — función libre (no método de AppModel) porque corre en un
/// hilo de fondo (ver AppMsg::Undo), sin acceso a `self`. Devuelve la acción INVERSA: la que, al
/// revertirse a su vez, vuelve a aplicar lo que se acaba de revertir (así Rehacer es lo mismo que
/// Deshacer sobre la otra pila). Mismo criterio "mejor esfuerzo" que el resto de la app: si una
/// parte de un lote falla, se corta ahí.
fn perform_undo(action: UndoAction) -> Result<UndoAction, String> {
    match action {
        UndoAction::Rename { old_path, new_path } => {
            let name = std::path::Path::new(&old_path).file_name().ok_or("Ruta inválida")?.to_string_lossy().to_string();
            fs_ops::rename_path(new_path.clone(), name)?;
            Ok(UndoAction::Rename { old_path: new_path, new_path: old_path })
        }
        UndoAction::BatchRename(pairs) => {
            for (old_path, new_path) in &pairs {
                let name = std::path::Path::new(old_path).file_name().ok_or("Ruta inválida")?.to_string_lossy().to_string();
                fs_ops::rename_path(new_path.clone(), name)?;
            }
            Ok(UndoAction::BatchRename(pairs.into_iter().map(|(o, n)| (n, o)).collect()))
        }
        UndoAction::Move(pairs) => {
            // Una a una (cada ítem puede volver a una carpeta distinta y puede haberse
            // auto-renombrado al volver); así se sabe dónde quedó cada uno para rehacer.
            let mut inverse = Vec::new();
            for (original, moved_to) in pairs {
                let parent = std::path::Path::new(&original).parent().ok_or("Ruta inválida")?.to_string_lossy().to_string();
                let done = fs_ops::move_paths(vec![moved_to.clone()], parent, fs_ops::ConflictMode::AutoRename)?;
                let back = done.into_iter().next().map(|(_, to)| to).unwrap_or(original);
                inverse.push((moved_to, back));
            }
            Ok(UndoAction::Move(inverse))
        }
        UndoAction::Delete(items) => {
            let mut restored = Vec::new();
            for (name, parent) in items {
                let _ = fs_ops::restore_trash_item(name.clone(), parent.clone())?;
                restored.push(std::path::Path::new(&parent).join(&name).to_string_lossy().to_string());
            }
            Ok(UndoAction::Copy(restored))
        }
        UndoAction::Create { path } => {
            fs_ops::delete_to_trash(vec![path.clone()])?;
            Ok(UndoAction::Delete(vec![name_and_parent(&path)?]))
        }
        UndoAction::Copy(copies) => {
            fs_ops::delete_to_trash(copies.clone())?;
            let items: Result<Vec<_>, String> = copies.iter().map(|c| name_and_parent(c)).collect();
            Ok(UndoAction::Delete(items?))
        }
    }
}

/// Estado propio de UNA pestaña — se guarda/restaura entero al cambiar de
/// pestaña. La UI (listado, popover, atajos...) es UNA sola compartida por
/// todas las pestañas, que se repinta con el estado de la que esté activa
/// — no hay N copias de todo el árbol de widgets, solo N registros de
/// "dónde estaba parada cada una". Pantalla dividida (dos pestañas visibles
/// A LA VEZ, lado a lado) queda pendiente — esto es "pestañas" en el
/// sentido de Windows Explorer/Dolphin, cambiables de a una.
#[derive(Clone, Debug)]
struct TabState {
    path: String,
    back: Vec<String>,
    forward: Vec<String>,
}

struct AppModel {
    sidebar: Controller<SidebarModel>,
    current_path: String,
    error: Option<String>,
    // Aviso positivo/neutral de corta duración ("Extraído con éxito" y
    // similares) — pedido real: "no hay nada de feedback de que un
    // archivo comprimido se ha extraído con éxito". A diferencia de
    // `error` (se queda hasta que el usuario lo cierra a mano), esto se
    // borra solo después de unos segundos — notice_gen evita que un
    // temporizador VIEJO borre un aviso más NUEVO que ya lo reemplazó
    // (mismo patrón que hover_gen en otros lados de este archivo).
    notice: Option<String>,
    // Pedido real (revisión de comodidad): "copiar/mover/pegar no da
    // ninguna señal mientras corre en segundo plano" — a diferencia de
    // `notice` (que se auto-cierra a los 3 segundos, pensado para avisos
    // cortos de "ya terminó"), esto se queda prendido mientras la
    // operación siga corriendo de verdad — lo apaga el propio handler de
    // *Done cuando el hilo termina, nunca un timer.
    busy_label: Option<String>,
    // Mismo estado que busy_label, pero en un Rc<Cell<>> compartido con
    // el closure de connect_close_request (armado en init(), sin acceso
    // a &self) — pedido real: "cerrar la ventana a mitad de una copia la
    // mata en silencio, dejando una copia a medias". Se pisa junto con
    // busy_label en cada sitio que lo toca.
    busy_flag: Rc<Cell<bool>>,
    // Mismo motivo que busy_flag: connect_close_request (armado en
    // init(), sin acceso a &self) necesita leer "cuáles son las pestañas
    // abiertas ahora mismo" para guardarlas al cerrar — pedido real: "las
    // pestañas abiertas no se restauran entre sesiones". Se actualiza al
    // final de load() (que ya corre en CADA navegación), no hace falta
    // tocarlo en cada handler que muta self.tabs por separado.
    open_tabs_snapshot: Rc<RefCell<(Vec<String>, usize)>>,
    notice_gen: std::rc::Rc<std::cell::Cell<u32>>,
    // Reflejan preferences::AppPrefs — se leen una vez al arrancar y se
    // actualizan en vivo al tocar los segmentados del popover de
    // Preferencias (ver AppMsg::SetTheme/SetWindowButtonStyle). Guardados
    // acá (no re-leídos de disco en cada render) para que el popover
    // pinte cuál opción está activa sin abrir el sidecar cada vez.
    theme_pref: String,
    winbtn_pref: String,
    // Historial de verdad (no solo sidebar): atrás/adelante como cualquier
    // explorador. `back` guarda las carpetas anteriores, `forward` las que
    // se "deshacen" al ir para atrás — navegar a algo nuevo (no por
    // atrás/adelante) vacía `forward`, como en cualquier navegador.
    back: Vec<String>,
    forward: Vec<String>,
    tabs: Vec<TabState>,
    /// Rutas de las pestañas cerradas en esta ventana (la última al final):
    /// Ctrl+Shift+T reabre la más reciente.
    closed_tabs: Vec<String>,
    active_tab: usize,
    tab_bar_host: gtk::Box,
    /// Índice de la pestaña que se está cerrando (para animar su salida).
    tab_close_hint: Cell<Option<usize>>,
    tab_indicator: gtk::Box,
    /// (x, ancho) actuales de la línea de pestaña activa; NAN = sin posicionar.
    tab_ind_pos: Rc<Cell<(f64, f64)>>,
    tab_ind_gen: Rc<Cell<u32>>,
    // Migas de pan clicables (ver rebuild_breadcrumb) — se ven por
    // default; path_entry (la barra de dirección de siempre, editable)
    // se esconde detrás y solo se muestra en modo edición.
    breadcrumb_host: gtk::Box,
    path_entry_widget: gtk::Entry,
    path_edit_mode: bool,
    // Ver el mismo criterio que path_entry_widget — guardado para poder
    // enfocarlo desde código (Ctrl+F, ver el atajo global más abajo).
    search_entry_widget: gtk::SearchEntry,
    // Menú de clic derecho: se arma UNA vez (no uno por fila) y se
    // reposiciona/rellena cada vez — `context_idx` es sobre qué fila del
    // listado actual se hizo clic derecho la última vez.
    context_popover: gtk::Popover,
    /// Menús del historial (clic derecho en Atrás / Adelante).
    back_menu: gtk::Popover,
    fwd_menu: gtk::Popover,
    context_idx: Option<i32>,
    secondary_menu_host: gtk::Box,
    // "Abrir en pestaña nueva" solo tiene sentido para carpetas — se
    // esconde/muestra a mano en ContextMenuAt según el tipo de la fila
    // clickeada (este menú se arma una sola vez en init(), no hay
    // #[watch] reactivo posible acá como en el view! declarativo).
    context_new_tab_btn: gtk::Button,
    // "Extraer" solo se ofrece sobre comprimidos (se decide en ContextMenuAt).
    context_extract_btn: gtk::Button,
    context_compare_btn: gtk::Button,
    /// Opciones del menú contextual que el usuario puede esconder desde Preferencias (id, botón).
    context_optional: Vec<(&'static str, gtk::Button)>,
    context_reveal_btn: gtk::Button,
    // Acciones de los menús de servicio de KDE (ver core/service_menus.rs): se
    // rellenan en cada clic derecho según lo seleccionado (o la carpeta actual).
    service_host: gtk::Box,
    bg_service_host: gtk::Box,
    // Se reconstruye cada vez ("Abrir con…" depende del mimetype de CADA
    // entrada) pero el Popover en sí es el mismo de siempre — evita ir
    // creando y desechando Popovers reales cada clic.
    open_with_popover: gtk::Popover,
    // Menú de clic derecho en el FONDO (ningún archivo puntual) — Nueva
    // carpeta/archivo/plantilla, Pegar, Actualizar. Separado del de arriba
    // porque las opciones no tienen nada que ver con un ítem concreto.
    background_popover: gtk::Popover,
    context_pos: (f64, f64),
    // Última posición de clic derecho en FONDO (no en un archivo) — usada
    // para posicionar open_with_popover cuando se abre desde "Abrir
    // carpeta con…" del menú de fondo (ver BackgroundOpenWith).
    background_pos: (f64, f64),
    // Clon del mismo widget que ya tiene `entries` (GObject: clonarlo es
    // barato, es una referencia con conteo, no una copia de verdad) — así
    // `update()` puede preguntar "¿qué fila está seleccionada ahora?" para
    // Supr sin tener que ir arrastrando el índice a mano por mensajes.
    list_widget: vlist::FileList,
    // Mismo motivo que list_widget — hace falta como referencia para
    // reparentar los popovers de clic derecho (contextual y de fondo)
    // contra el widget que esté REALMENTE visible ahora (ver
    // reparent_popovers_for_view), así su posición sale bien tanto en
    // lista como en grilla.
    grid_list: vlist::FileList,
    view_mode: ViewMode,
    // En el mismo orden que `entries`/`grid_entries` — el grupo de la fila
    // `i` es `groups[i]` (mismo índice que ya usan EntryActivatedIndex/
    // ContextMenuAt). Filas SIN nada agrupado igual tienen su FileGroup
    // acá (con `secondary` vacío), no solo las agrupadas.
    groups: Vec<waypoint_core::relations::FileGroup>,
    // Lista PLANA (sin agrupar) de todo lo que llegó de la carpeta actual
    // hasta ahora, durante la carga progresiva — pedido real: "que las
    // relaciones se apliquen antes de verlo en la interfaz, especialmente
    // para los elementos que se ven en la primera vista (una canción +
    // lyrics, que las junte automáticamente antes de mostrar las 2
    // separadas)". Antes, compute_groups (relations::compute_groups) solo
    // corría UNA vez al final de toda la carga (handle_dir_load_done) —
    // durante la carga progresiva cada archivo se empujaba a self.groups
    // como su propio FileGroup suelto, así que un par que debía agruparse
    // se veía SEPARADO durante toda la carga y recién se unía al final.
    // Esta lista paralela guarda los EntryMeta crudos (no agrupados) que
    // sí acumulan bien tanda a tanda — self.groups en cambio se
    // RECALCULA de acá con compute_groups en cada repoblado (ver
    // handle_dir_load_batch), así que puede tener MENOS elementos que
    // esta lista (un grupo por cada archivo "principal", los agrupados
    // viven adentro de su `secondary`).
    load_flat_entries: Vec<EntryMeta>,
    // Tamaño recursivo real de la carpeta actual (suma TODO lo que hay
    // adentro, subcarpetas incluidas) — pedido real: "la info del peso
    // dentro de una carpeta debería contar también el peso de las
    // carpetas hijas, no solo los archivos directos". None mientras se
    // calcula en background (ver load()) — la barra de estado muestra
    // "calculando…" hasta que llega el resultado, nunca bloquea la UI
    // esperándolo (una carpeta grande puede tardar segundos en recorrerse
    // entera).
    recursive_total_size: Option<u64>,
    // Pantalla dividida: panel navegable propio (no comparte estado con
    // el principal). Se crea UNA sola vez al arrancar (no cada vez que se
    // prende el toggle) — así su navegación no se pierde al apagar y
    // volver a prender el split.
    split_pane: Controller<SplitPaneModel>,
    split_view: bool,
    // Referencia al Paned de verdad — hace falta para centrar la manija a
    // la mitad exacta al prender la pantalla dividida (ver ToggleSplitView
    // en update()); pedido real: "debería ocupar la mitad exacto".
    content_paned: gtk::Paned,
    mode: Mode,
    trash_entries: FactoryVecDeque<TrashRow>,
    // Ventana raíz — hace falta como "padre" de los diálogos modales
    // (renombrar, nueva carpeta, propiedades, confirmar borrado).
    window: gtk::Window,
    // Barra de título real — hace falta para prender/apagar en vivo el
    // estilo "Personalizado" de los botones de ventana (ver
    // preferences::apply_window_buttons) sin cerrar y reabrir la app.
    headerbar: gtk::Box,
    show_hidden: bool,
    simple_mode: bool,
    /// Lista de apps/juegos instalados visible en Descargas sin vista
    /// simple — ver preferences::AppPrefs::show_installed_apps.
    show_installed_apps: bool,
    /// Diseño de dos filas: barra de dirección + barra de comandos debajo.
    two_rows: bool,
    command_bar: commandbar::CommandBar,
    command_bar_hidden: Vec<String>,
    sel_count: usize,
    sel_extractable: bool,
    downloads_dir: Option<String>,
    installed_apps_host: gtk::Box,
    installed_apps_host_grid: gtk::Box,
    // Pedido real: "se demora un momento al abrir la carpeta de
    // descargas con la vista simple activa, haz que también carguen las
    // cosas de manera progresiva". get_simple_view() (Steam/Heroic/
    // Flatpak/apps del sistema) shellea a `flatpak list` y reparsea
    // TODOS los .desktop del sistema — nada de eso es instantáneo.
    // Contador de generación, mismo patrón que load_gen — descarta un
    // resultado que termina de escanear DESPUÉS de que el usuario ya
    // navegó a otro lado (o dejó vista simple), para no mostrar apps de
    // la carpeta vieja.
    installed_apps_gen: u64,
    /// Carpeta para la que la sección de apps está armada (o armándose); None = sin sección.
    /// Si no cambia, recargar la carpeta (un archivo nuevo, el watcher) no toca la sección.
    installed_apps_for: Option<String>,
    // Ver el comentario grande en smooth_repopulate — token compartido
    // para que un repoblado NUEVO (que oculta la lista de nuevo) no se
    // pise con la revelación programada de uno VIEJO que ya quedó
    // obsoleto.
    // Portapapeles PROPIO de la app (no el del sistema) — mismo criterio
    // que la versión web: cortar/copiar archivos es un estado interno,
    // "copiar ruta" (texto) sí usa el portapapeles real del sistema.
    clipboard: Option<(ClipMode, Vec<String>)>,
    // Pila de Ctrl+Z (la última acción al final) — ver el comentario grande en UndoAction.
    undo_stack: Vec<UndoAction>,
    info_panel: Rc<info_panel::InfoPanel>,
    tree_panel: Rc<tree_panel::TreePanel>,
    tree_visible: bool,
    info_visible: bool,
    redo_stack: Vec<UndoAction>,
    // Vacío = sin buscar. Sin campo de widget guardado en el modelo (no
    // hace falta arrastrarlo a mano como `list_widget`/`context_popover` —
    // este SÍ se puede declarar 100% dentro del view!, no necesita que
    // `update()` le pregunte nada al widget en sí).
    search_query: String,
    // Debounce de la búsqueda (ver AppMsg::SearchSettled) — Rc<Cell> porque
    // hace falta leerlo desde adentro del timer de glib.
    search_gen: std::rc::Rc<std::cell::Cell<u64>>,
    // Pedido real (revisión de comodidad): "no hay autocompletado por
    // letra en la lista" — buffer de las últimas teclas escritas con el
    // foco en la lista/grilla, para saltar al primer archivo que empiece
    // así (como Dolphin/Nautilus/Finder). Se reinicia solo si pasó más
    // de TYPE_AHEAD_TIMEOUT desde la última tecla (ver AppMsg::TypeAhead)
    // — no hace falta un timer de verdad, alcanza con comparar contra la
    // hora de la tecla actual cada vez que llega una nueva.
    type_ahead_buffer: String,
    type_ahead_last: Option<std::time::Instant>,
    // Anti-doble-apertura: (momento, ruta) de la ÚLTIMA activación — si
    // llega otra de la MISMA ruta dentro de la ventana, se ignora. Es la
    // red de seguridad para clics de 3+ presiones (cada press con
    // n_press>=2 dispara el Activated de la fila) y para cualquier otro
    // camino que pudiera emitir dos activaciones seguidas del mismo
    // ítem: "abrir una imagen la abre 3 veces" / "cierro el juego y se
    // abre solo" eran dos/three lanzamientos en fila por este camino.
    last_activation: Option<(std::time::Instant, String)>,
    /// Contador de cambios de selección de la papelera — ver
    /// AppMsg::TrashSelectionChanged.
    trash_sel_gen: u64,
    // Pedido real (revisión a fondo de UX): "buscar siempre es recursivo
    // y la búsqueda por contenido ya existe en el motor pero no está
    // conectada a ningún checkbox" — antes fs_ops::search_dir se llamaba
    // siempre con recursive=true, search_content=false fijos en load().
    // Default true/false = mismo comportamiento de siempre, para no
    // sorprender a nadie que ya se acostumbró — son dos checkboxes nuevos
    // en "⋮" (ver ToggleSearchRecursive/ToggleSearchContent).
    search_recursive: bool,
    // Filtros de resultados de búsqueda (índices de los desplegables de la barra de filtros).
    filter_type: u32,
    filter_size: u32,
    filter_date: u32,
    search_content: bool,
    /// Buscar en todo el equipo con el índice de plocate (en vez de solo en la carpeta actual).
    search_global: bool,
    /// Opciones de la búsqueda por nombre: distinguir mayúsculas y expresión regular.
    search_case: bool,
    search_regex: bool,
    compact_grid: bool,
    /// Columna extra de la lista elegida por el usuario y si cabe en el ancho actual.
    extra_kind: String,
    extra_shown: bool,
    // Optimización: leer una carpeta (list_dir/search_dir — I/O real,
    // sniffing de mimetype, resolución de íconos por archivo) corre en un
    // hilo aparte para no trabar la ventana mientras tanto. `load_gen` es
    // el mismo truco "requestId" que ya usaba la versión web: si el
    // usuario navegó a otro lado antes de que termine una lectura vieja,
    // esa respuesta llega igual pero se descarta (compara contra el
    // generation que tenía en el momento de pedirse).
    load_gen: u64,
    // Debounce de Ctrl+rueda (ver AppMsg::ZoomStep) — bug real reportado:
    // "hacer zoom in/out con ctrl + Scroll lagea bastante". Reconstruir
    // TODA la factory (populate_active_factory) en CADA muesca de la
    // rueda era carísimo — un solo gesto de zoom dispara muchas muescas
    // seguidas en poco tiempo. Rc<Cell<...>> (no un campo simple) porque
    // hace falta leerlo desde ADENTRO de un timeout de glib, sin pedir
    // prestado el modelo entero ahí.
    zoom_gen: Rc<Cell<u64>>,
    // Debounce de los avisos del filesystem watcher (ver
    // AppMsg::ExternalChangeDetected/load()) — mismo criterio que
    // zoom_gen: un solo evento externo (una descarga terminando, por
    // ejemplo) puede disparar varios avisos seguidos del watcher en muy
    // poco tiempo, esto colapsa esa ráfaga en UNA sola recarga real.
    watch_gen: Rc<Cell<u64>>,
    // true mientras hay una lectura en curso (ver el Spinner al lado de
    // la barra de dirección) — desde que se pide hasta DirLoadDone.
    loading: bool,
    // Qué generación ya tuvo su primera tanda (y por lo tanto ya limpió
    // el listado VIEJO) — evita limpiar de nuevo en cada tanda siguiente,
    // y evita limpiar antes de que llegue la primera (así el listado
    // anterior se ve hasta último momento en vez de un parpadeo a vacío).
    load_gen_cleared: u64,
    // Última vez que se repobló la factory de verdad durante una carga
    // progresiva — ver el comentario grande en handle_dir_load_batch.
    last_batch_render: std::time::Instant,
    // Qué carpeta empujar al historial cuando termine la carga que se
    // acaba de pedir — None para una recarga común (mismo path, no es
    // "navegar" a nada nuevo). navigate() lo deja seteado, load() por su
    // cuenta (refrescos internos) lo deja en None.
    pending_history_push: Option<String>,
    /// Carpeta en la que se estaba ANTES de la carga en curso: si entrar a la nueva falla
    /// (permisos, no existe), se vuelve acá en vez de dejar la dirección y la lista desfasadas.
    load_prev_path: Option<String>,
    /// Claves de las filas que hoy están en la factory activa, para repoblar por diferencias
    /// (borrar un archivo quita su fila sin reconstruir todas: sin parpadeo).
    rendered_view: Option<ViewMode>,
    /// load() sobre la MISMA carpeta ya mostrada (borrar/pegar/F5): no se pinta ninguna tanda
    /// parcial, la lista visible se queda tal cual hasta tener el resultado completo.
    reloading_same_path: bool,
    /// Rutas actuales de cada pestaña (las pastillas las leen al empezar a arrastrar).
    tab_paths: Rc<RefCell<Vec<String>>>,
    /// Hay que reconstruir las pastillas aunque la cantidad no cambie (después de reordenar).
    force_tab_rebuild: Rc<Cell<bool>>,
    /// Un arrastre de pestaña terminó reordenando acá mismo (no hay que cerrarla al soltar).
    tab_reordered: bool,
    /// La pestaña arrastrada se soltó sobre esta misma ventana (sin reordenar).
    tab_dropped_here: bool,
    /// Solo para medir (WAYPOINT_DEBUG_TIMING=1): cuándo arrancó la carga en curso.
    load_started: std::time::Instant,
    /// Archivos secundarios que el usuario puso temporalmente como principal de su grupo
    /// (se olvida al cambiar de carpeta).
    swapped_primaries: std::collections::HashSet<String>,
    folders_first: bool,
    /// Copia/movida larga en curso: la barra de progreso lee de acá.
    op_progress: Option<std::sync::Arc<fs_ops::OpProgress>>,
    /// Operaciones largas (copiar, mover, comprimir, extraer) que esperan su turno: se hacen de a
    /// una, en el orden en que se pidieron.
    op_queue: std::collections::VecDeque<Box<dyn FnOnce(&mut AppModel, &ComponentSender<AppModel>)>>,
    op_sender: ComponentSender<AppModel>,
    thumb_flush_pending: Rc<Cell<bool>>,
    /// Generación de carga vigente, visible desde los hilos de búsqueda para cancelarse solos.
    search_cancel_gen: std::sync::Arc<std::sync::atomic::AtomicU64>,
    // Orden de la vista de lista — clic en una cabecera de columna
    // cambia esto y reordena self.groups sin releer la carpeta.
    sort_field: SortField,
    sort_ascending: bool,
    // Ancho de las columnas Modificado/Tipo/Tamaño — Rc compartido de
    // verdad con cada EntryRow (ver entry_row::ColumnWidths) y con las
    // manijas de arrastre de la cabecera (en el view!, más abajo).
    column_widths: ColumnWidths,
    // Pedido real (revisión a fondo de UX): "no se pueden ocultar
    // columnas en vista de lista" — Modificado/Tipo/Tamaño, en ese orden.
    // Mismo patrón "tomado una sola vez, sin #[watch]" que column_widths
    // (ver el comentario grande ahí) para el valor INICIAL de cada fila
    // nueva; togglear un checkbox existente actualiza las filas YA
    // creadas a mano, vía column_handles, igual que el resize en vivo.
    column_visible: std::rc::Rc<std::cell::Cell<(bool, bool, bool)>>,
    /// Lo que el usuario eligió mostrar; `column_visible` es lo que de verdad entra en el ancho disponible.
    column_pref: Cell<(bool, bool, bool)>,
    // Cabecera + manija de resize + clase CSS de cada columna — mismos 3
    // handles que arma init() para el resize en vivo, guardados acá para
    // poder reusarlos también al esconder/mostrar (ver
    // AppMsg::ToggleColModified/Kind/Size). Vacío hasta que init() los
    // arma de verdad (después de que existan los widgets de la cabecera).
    column_handles: std::rc::Rc<Vec<ColumnHandle>>,
    // Ancla de Shift+clic para selección de rango — ver el comentario
    // grande en entry_row::EntryInit::selection_anchor. Un solo Rc
    // compartido entre TODAS las filas de lista Y de grilla (solo una de
    // las dos está visible/interactiva a la vez, así que no hace falta
    // uno por vista).
    selection_anchor: Rc<Cell<Option<i32>>>,
    // Mantienen a la cabecera y a las filas de la columna Fecha/Tipo/
    // Tamaño con el MISMO ancho, en vivo, sin código propio — bug real
    // reportado (dos veces seguidas, con dos enfoques distintos a
    // mensajes de relm4 que no lo arreglaron del todo): "la info se
    // queda atrás" al arrastrar una manija. Causa real: avisarle a cada
    // fila que actualice su ancho pasa por su PROPIO canal async interno
    // de relm4 (uno por archivo) — con muchos archivos, esa cola se
    // atrasa. GtkSizeGroup no tiene ESE problema: es el motor de layout
    // de GTK mismo el que fuerza a todos los miembros al mismo ancho,
    // sincrónico, en la misma pasada donde se recalcula la cabecera — ni
    // un mensaje de relm4 de por medio. La cabecera (el botón) es el
    // único miembro con un ancho pedido explícito (`set_width_request`);
    // las filas se suman sin pedir nada (ver entry_row.rs), así que el
    // grupo entero sigue lo que diga la cabecera.
    date_size_group: gtk::SizeGroup,
    kind_size_group: gtk::SizeGroup,
    size_size_group: gtk::SizeGroup,
    // Tamaño de ícono "continuo" — Ctrl+rueda lo mueve de a pasos; a
    // partir de cierto umbral cambia solo entre lista/grilla (pedido
    // real: "entrar/salir del modo lista si llego al tamaño mínimo").
    icon_size: i32,
    // Puente del desarme de la goma nativa de la grilla (ver el
    // EventControllerLegacy `mode_defuser` en init y el comentario en
    // EntryInit): rutas seleccionadas al momento del press, re-seleccionadas
    // por la celda/el arrastre propio después del pase a SINGLE.
    /// Estado del ciclo de selección de F2 dentro del renombrado:
    /// 0 = solo el nombre (sin extensión), 1 = solo la extensión,
    /// 2 = todo. F2 avanza el ciclo (ver el EventControllerKey del
    /// rename_entry en init()); start_rename lo resetea a 0.
    rename_sel_state: std::rc::Rc<std::cell::Cell<u8>>,
    /// Label del nombre que quedó OCULTO mientras el Entry de renombrado
    /// lo reemplaza — se restaura (visible de nuevo) al cancelar o al
    /// confirmar. En nombres que envuelven a 2-3 renglones, las líneas
    /// debajo de la caja de una línea seguían mostrando el nombre viejo.
    rename_hidden_label: std::rc::Rc<std::cell::RefCell<Option<gtk::Widget>>>,
    // Box envoltorio de la vista de lista y de la grilla — los popovers de
    // clic derecho se parentan ACÁ (nunca a entry_list/grid_widget: ver el
    // comentario en el view!).
    list_wrap_box: gtk::Box,
    grid_wrap_box: gtk::Box,
    // Renombrado/creación in-line — pedido real (varias veces, con
    // captura): "no quiero que se cree una nueva caja para poner el
    // nombre, quiero editar en el mismo nombre que ya estaba ahí, no
    // abajo de él". Un gtk::Popover NUNCA iba a lograr esto — por diseño
    // SIEMPRE se posiciona ADYACENTE a su "pointing_to" (típicamente
    // debajo), nunca ENCIMA — es justamente el "sale una caja nueva
    // abajo" que se seguía reportando pese a aplanarle el CSS. rename_
    // entry ahora es un hijo de OVERLAY de verdad (ver list_overlay/
    // grid_overlay), reposicionado a mano con margin_start/margin_top +
    // size_request pixel a pixel sobre el Label real (ver start_rename)
    // — mismo mecanismo que ya usa el rectángulo de la goma elástica.
    /// Editor de renombrado in-line — ahora un TextView MULTI-LÍNEA
    /// (pedido real: "quiero que sea idéntico a como se está mostrando el
    /// nombre normal; si está en varias líneas, que así sea"): un Entry es
    /// siempre de una línea y la caja "saltaba" respecto del nombre.
    rename_entry: gtk::TextView,
    /// Marco de tamaño EXACTO del editor (el overlay lo hospeda a él, no al TextView): el
    /// alto natural del TextView quedaba pegado al del nombre anterior y la caja salía
    /// demasiado alta (ver start_rename).
    rename_scroller: gtk::ScrolledWindow,
    /// Rectángulo EXACTO donde debe ir el editor (calculado sobre el Label
    /// real en el tick de start_rename) — lo aplica el signal
    /// get-child-position de los overlays (única forma de forzarle a un
    /// hijo de Overlay un tamaño exacto: su default es el natural, y el
    /// natural de un editor de texto es el texto completo sin cortar).

    // Overlay que envuelve la lista/grilla — hace falta guardarlos para
    // poder mover rename_entry entre los dos según la vista activa (ver
    // reparent_rename_entry_to_active_view).
    list_overlay: gtk::Overlay,
    grid_overlay: gtk::Overlay,
    renaming_path: Option<String>,
    // Para no pedir confirmación de "cambiar extensión" al renombrar una
    // CARPETA (Path::extension() igual detecta un punto en su nombre,
    // pero ahí no significa nada — la confirmación es solo para archivos).
    renaming_is_dir: bool,
    // Ruta a la que hay que entrar en renombrado in-line apenas termine de
    // cargar la carpeta — usado por Nueva carpeta/Nuevo archivo/plantilla,
    // que ahora crean con un nombre ya único y dejan que el usuario lo
    // termine de poner ahí mismo (ver handle_dir_load_done). None el
    // resto del tiempo.
    pending_rename_after_load: Option<String>,
    // Mismo patrón que pending_rename_after_load, para seleccionar (no
    // renombrar) un archivo apenas termine de cargar la carpeta —
    // pedido real: escribir la ruta de un archivo en la barra de
    // dirección navega a su carpeta contenedora y lo deja seleccionado
    // ahí (ver AppMsg::Navigate).
    pending_select_after_load: Option<String>,
    // Mismo patrón, por ÍNDICE en vez de ruta — el archivo eliminado ya
    // no existe en la carpeta recargada, así que no hay ninguna ruta que
    // reseleccionar; lo que sí tiene sentido es dejar seleccionado
    // cualquiera que haya quedado en el MISMO lugar de la lista (mismo
    // criterio que Windows Explorer/Nautilus: borrar no debería dejarte
    // sin ningún punto de referencia). Pedido real: "la app pierde muy
    // fácil el foco de qué carpeta/archivo estaba seleccionada... al
    // eliminar archivos".
    pending_select_index_after_load: Option<i32>,
}

#[derive(Debug, Clone)]
enum AppMsg {
    // Pedido real: "no hay un protocolo para cuando una dirección no es
    // válida" — hasta ahora self.error SÍ se llenaba en varios lugares
    // (navegar a una ruta inválida, borrar/mover/renombrar que falla,
    // etc.) pero el único lugar que lo mostraba era el texto de la barra
    // de dirección, que se ESCONDE apenas se confirma con Enter (ver
    // ExitPathEditMode, mandado justo después de Navigate) — el mensaje
    // de error quedaba guardado en el modelo pero invisible en la
    // práctica. Ahora hay un banner de verdad (ver error_revealer en la
    // vista) que lee model.error directo, sin importar el modo — este
    // mensaje solo lo cierra a mano con la X.
    // No hace nada por sí solo — bug real reportado: "la barra de estado
    // con archivos seleccionados... siempre dice ningún elemento
    // seleccionado, no importa qué". Causa real: el label de abajo lee
    // `model.selection_status_text()` bajo `#[watch]`, pero `#[watch]`
    // en relm4 solo reevalúa la vista cuando `update()` corre — un clic
    // nativo de GTK sobre una fila (ListBox/FlowBox) cambia la selección
    // SIN pasar por ningún AppMsg, así que el label nunca se refrescaba
    // por sí solo. Este mensaje se manda desde
    // `connect_selected_rows_changed`/`connect_selected_children_changed`
    // (ver cerca de "model.grid_widget = grid_widget.clone()") solo para
    // forzar esa reevaluación.
    SelectionChanged,
    DismissError,
    // Aviso positivo de corta duración (ver el campo `notice`) — el u32
    // es la generación que armó el temporizador de auto-cierre, para que
    // un timer viejo no se lleve puesto un aviso más nuevo.
    ShowNotice(String),
    ClearNoticeGen(u32),
    Navigate(String),
    OpenTrash,
    // "Vaciar papelera" — ConfirmEmptyTrash pide confirmación (es
    // irreversible de verdad, a diferencia de mandar algo a la papelera)
    // antes de mandar PerformEmptyTrash.
    ConfirmEmptyTrash,
    PerformEmptyTrash,
    // Resultado del vaciado — corre en un hilo aparte porque purgar una
    // papelera de varios GB puede tardar mucho y esto corría en el hilo de
    // GTK con la ventana entera congelada.
    EmptyTrashDone(Result<(), String>),
    // Pedido real (revisión de comodidad): "la papelera no tiene selección
    // múltiple ni borrado permanente por ítem". RestoreSelectedTrash no
    // pide confirmación (restaurar nunca es destructivo); el borrado
    // definitivo sí, vía Confirm.../Perform... mismo criterio que
    // ConfirmEmptyTrash/PerformEmptyTrash de arriba.
    RestoreSelectedTrash,
    // Resultado del lote de restauraciones (corre en un hilo aparte:
    // restaurar muchos ítems de la papelera era sincrónico en el handler) —
    // (cantidad restaurada en total, si alguna falló).
    RestoreSelectedTrashDone(usize, bool),
    ConfirmDeleteSelectedTrashForever,
    PerformDeleteSelectedTrashForever(Vec<(String, String)>),
    EntryActivatedIndex(i32),
    // Doble clic desde una celda de la grilla — la activación nativa
    // (child_activated) está bloqueada junto con todo el manejo nativo de
    // botón 1 del FlowBox (ver el EventControllerLegacy en init), así que
    // la celda detecta el doble clic y manda su ruta.
    /// La selección de la papelera cambió a mano (clic en una fila o en el
    /// fondo) — solo empuja un update del modelo para que el #[watch] de
    /// la barra de estado re-evalúe lo que hay seleccionado AHORA.
    TrashSelectionChanged,
    GoBack,
    GoForward,
    GoUp,
    ContextMenuAt(i32, f64, f64),
    BackgroundMenuAt(f64, f64),
    OpenSecondary(String),
    /// Poner un archivo relacionado como el principal de su grupo (temporal), o volver al original.
    SwapPrimary(String),
    ContextOpen,
    ContextOpenInNewTab,
    ContextRevealInFolder,
    ContextDelete,
    Refresh,
    /// Repoblado puntual sin recargar la carpeta — a diferencia de
    /// Refresh (relee del disco), esto solo rearma las filas de la
    /// factory con self.groups tal cual está. Usado al agarrar una
    /// manija de resize de columna (ver connect_resize en init()), para
    /// que el ancho "de arranque" de cada fila no quede desactualizado
    /// entre un arrastre y el siguiente.
    PopulateActiveFactory,
    DeleteSelected,
    /// Shift+Supr: borrar de verdad (sin pasar por la papelera), siempre con confirmación.
    DeleteSelectedPermanent,
    ServiceFailed(String),
    GoHome,
    PropertiesSelected,
    ReopenClosedTab,
    CloseOtherTabs(usize),
    CloseTabsRight(usize),
    RestoreTrashItem(TrashEntry),
    PerformDelete(Vec<String>),
    /// El lugar no tiene papelera: pide confirmar el borrado definitivo.
    DeleteNoTrash(Vec<String>),
    DeleteNoTrashAsk(Vec<String>),
    PerformDeletePermanent(Vec<String>),
    ContextRename,
    ContextCopy,
    ContextCut,
    ContextOpenWith,
    OpenWithApp(String, String),
    SetDefaultAppForMime(String, String),
    ContextProperties,
    TogglePreview,
    TypeAhead(char),
    RenameSelected,
    PerformBatchRename(Vec<String>, fs_ops::BatchRule),
    NewFolder,
    NewFile,
    // Pedido real: "faltan las opciones de crear nuevo... cosas como
    // archivos de texto, word, html, etc." — mismo mecanismo que NewFile
    // (nombre único + entra directo en renombrado in-line) pero con un
    // nombre base/extensión elegidos, para los tipos comunes que
    // cualquier explorador de archivos ofrece de una sin que el usuario
    // tenga que armar su propia plantilla primero.
    NewFileWithName(&'static str),
    // Ítems nuevos del menú de fondo (ver el pedido real grande en
    // init(), junto a bg_box) — actúan sobre la carpeta ACTUAL, no sobre
    // un archivo puntual (a diferencia de ContextOpenWith/ContextProperties).
    BackgroundOpenWith,
    BackgroundOpenTerminal,
    BackgroundCompress,
    ContextCompress,
    ContextCompressOptions,
    CompareSelected,
    CompareDone(String, Result<(String, bool), String>),
    CompressWith(Vec<String>, String, waypoint_core::archive::CompressOptions),
    // Pedido real (revisión a fondo): comprimir/extraer corrían
    // SINCRÓNICO en el hilo de GTK — en un archivo/carpeta grande la
    // ventana entera se quedaba trabada un rato largo, sin ningún
    // indicio de qué estaba pasando (el spinner de carga es de OTRA
    // cosa, la lista de archivos). Ahora corren en un hilo aparte, mismo
    // criterio que load()/list_dir_progressive — estos dos mensajes
    // llegan con el resultado ya listo.
    CompressDone(Result<String, String>),
    ExtractDone(Result<String, String>),
    // Pegar de verdad (real→real, ya sin ambigüedad de si hay conflicto
    // o no) — separado de AppMsg::Paste porque primero hay que preguntar
    // (ver find_paste_conflicts) y recién con la respuesta se sabe qué
    // ConflictMode usar. Corre en un hilo aparte (revisión a fondo:
    // pegar algo grande trababa la ventana entera).
    PerformPasteReal(ClipMode, Vec<(String, fs_ops::ConflictMode)>, String),
    /// El último dato: si algún archivo se REEMPLAZÓ (entonces no se ofrece deshacer).
    PasteRealDone(Result<Vec<(String, String)>, String>, ClipMode, bool),
    VerifyDone(Result<u64, String>),
    // Mismo criterio que PasteRealDone, para los 3 casos de Pegar que
    // involucran un comprimido (real<->archivo, archivo<->archivo) — acá
    // el bool ya viene resuelto (si había que limpiar el portapapeles),
    // cada caso lo calcula distinto (ver AppMsg::Paste).
    PasteArchiveDone(Result<(), String>, bool),
    DeleteDone(Result<(), String>, Option<i32>, Vec<(String, String)>),
    // Soltar un archivo arrastrado desde el panel de pantalla dividida o
    // sobre una pestaña — antes se tragaba el error en silencio
    // (.is_ok() sin más) además de correr sincrónico.
    DropMoveDone(Result<dnd::Done, String>),
    BackgroundProperties,
    PerformNewFromTemplate(String, String),
    ContextCreateShortcut,
    ToggleHidden,
    ToggleSimpleMode,
    /// Interruptor de Preferencias: mostrar la sección de apps/juegos
    /// instalados en Descargas sin necesidad de la vista simple.
    SetShowInstalledApps(bool),
    ToggleSearchRecursive,
    SetSearchFilter(u8, u32),
    ToggleSearchContent,
    ToggleSearchGlobal,
    ToggleCompact,
    SetExtraColumn(String),
    ToggleSearchCase,
    ToggleSearchRegex,
    SaveSearchPrompt,
    RunSavedSearch(String),
    ToggleColModified,
    ToggleColKind,
    ToggleColSize,
    Undo,
    Redo,
    ToggleInfoPanel,
    ToggleTreePanel,
    /// Diálogo "Conectar a servidor".
    ConnectServer,
    ContextToggleTag(&'static str),
    ContextClearTags,
    /// Abre la carpeta actual con permisos de administrador (GVfs `admin://`, pide la contraseña con polkit).
    OpenAsAdmin,
    /// Montar un lugar (smb://, sftp://, admin:///...) y abrirlo.
    MountAndOpen(String),
    /// El área de archivos cambió de ancho (ventana, panel de información...).
    ContentResized,
    /// Resultado de deshacer/rehacer: la acción inversa y si fue un rehacer.
    UndoDone(Result<UndoAction, String>, bool),
    SetViewMode(ViewMode),
    ToggleSplitView,
    DroppedFromSplit(String),
    DroppedOnTab(usize, String),
    /// Clic derecho en Atrás (false) o Adelante (true): muestra el historial.
    HistoryMenu(bool),
    /// Saltar N pasos hacia atrás (false) o adelante (true) de una vez.
    GoHistory(bool, usize),
    /// Archivos soltados sobre una miga de la barra de dirección (carpeta destino, carga).
    DroppedOnPath(String, String),
    CopySelected,
    CutSelected,
    Paste,
    /// Pega lo que haya en `self.clipboard` (ver AppMsg::Paste, que primero
    /// revisa el portapapeles del sistema).
    PasteInternal,
    /// Archivos que vinieron del portapapeles del sistema (Escritorio,
    /// Dolphin, otra ventana): (¿es Cortar?, rutas).
    PasteFromSystem(bool, Vec<String>),
    SearchChanged(String),
    // Recién cuando el usuario deja de tipear (debounce de 300 ms, mismo
    // criterio "generación" que zoom_gen) se lanza la búsqueda de verdad —
    // antes CADA tecla lanzaba un search_dir recursivo completo (con "también
    // en el contenido" eso era una búsqueda de archivos entera por letra).
    SearchSettled,
    /// TEMPORAL (WAYPOINT_DEBUG_MENU): dispara el renombrado del índice
    /// dado programáticamente para medir el posicionamiento de la caja
    /// (un índice profundo fuerza el caso "archivo con scroll").
    DebugTriggerRename(usize),
    ContextAddBookmark,
    ContextExtract,
    ExtractSelected,
    CompressSelected,
    /// 0 correo, 1 Bluetooth, 2 KDE Connect — sobre lo seleccionado.
    ShareSelected(u8),
    SetIconSize(i32),
    ToggleViewMode,
    SetSortAscending(bool),
    ToggleInstalledApps,
    ToggleCommandBarItem(String),
    ToggleTwoRowLayout,
    SetTwoRowLayout(bool),
    ContextShareEmail,
    ContextShareBluetooth,
    ContextShareKdeConnect,
    OpenIconThemes,
    OpenDiskUsage,
    OpenDuplicates,
    // El botón ⚙ de la barra de título abre esto directo (ver
    // preferences_window.rs) — Apariencia/Botones de ventana/
    // Explorador predeterminado/herramientas, todo organizado en
    // pestañas, en vez del Popover chico de antes.
    OpenPreferencesWindow,
    SetTheme(String),
    // Carpeta donde arranca la app SIN argumento — vacío = Inicio. Ver
    // preferences_window.rs y AppModel::init (start_path).
    SetStartupFolder(String),
    /// Se cambió un ajuste en la ventana de Preferencias: releer lo que la app cachea.
    PrefsChanged,
    SetWindowButtonStyle(String),
    OpenDefaultAppSettings,
    OpenShortcuts,
    QuickGo,
    OpenRulesManager,
    OpenDevUpdater,
    NewTab,
    /// Clona la pestaña `idx` (a su derecha) y se pasa a ella.
    DuplicateTab(usize),
    NewTabAt(String),
    /// Repinta la barra de progreso mientras corre una copia/movida.
    ProgressTick,
    CancelOperation,
    /// "Abrir ubicación del archivo": pestaña nueva en la carpeta contenedora,
    /// con el archivo seleccionado.
    NavigateInNewTab(String),
    /// Arrastre de pestañas: mover la pestaña `from` a la posición `to`.
    ReorderTab(usize, usize),
    /// Terminó un arrastre de la pestaña `idx`; `moved` = otro destino la aceptó (hay que cerrarla acá).
    TabDragEnded(usize, String),
    /// Se soltó una pestaña sobre esta ventana, fuera de una pastilla: no se hace nada.
    TabDroppedOnOwnWindow,
    /// Pasó el tiempo de espera del aviso de la otra ventana (nonce): cerrar acá o sacar a ventana nueva.
    TabHandshake(usize, String),
    /// Otra app pidió mostrar rutas (D-Bus FileManager1): pestaña nueva por cada una.
    ExternalShow(Vec<String>, bool),
    SwitchTab(usize),
    NextTab,
    PrevTab,
    CloseTab(usize),
    // Ctrl+W — resuelve la pestaña ACTIVA recién en update() (self.active_tab
    // no está a mano en el closure del atajo de teclado, ver arriba).
    CloseActiveTab,
    TearOutTab(usize),
    // Carga progresiva (ver fs_ops::list_dir_progressive): tandas chicas
    // a medida que se van resolviendo, en vez de un solo mensaje gigante
    // al final — pedido real: "cárgalos de manera progresiva y en orden".
    DirLoadBatch(u64, Vec<EntryMeta>),
    // El Ok trae opcionalmente un aviso NO fatal para mostrar (ej.
    // "búsqueda cortada" — ver fs_ops::search_dir) — reusa el mismo lugar
    // que ya muestra errores (self.error, la barra de dirección) en vez
    // de sumar un campo de estado aparte para un caso tan puntual.
    DirLoadDone(u64, String, Result<Option<String>, String>),
    /// Resultado del tamaño recursivo real de la carpeta actual, calculado
    /// en un hilo aparte (ver load()) — el u64 de más adelante es el
    /// mismo load_gen de siempre, para descartarlo si para cuando termina
    /// ya se navegó a otro lado.
    RecursiveSizeComputed(u64, u64),
    SetSort(SortField),
    DeselectAll,
    SelectRowRange(i32, i32),
    ZoomStep(f64),
    /// Recién cuando Ctrl+rueda se queda quieto un rato (ver ZoomStep) —
    /// el u64 es el mismo criterio "generación" que ya usa load_gen: si
    /// para cuando este mensaje llega ya hubo OTRA muesca de rueda más
    /// nueva, se descarta, la más nueva ya tiene su propio timer en
    /// camino.
    ZoomSettled(u64),
    /// Algo cambió en la carpeta que se está mostrando, avisado desde
    /// AFUERA de esta app (una descarga que termina, git clonando algo,
    /// otra ventana de Explorador moviendo un archivo acá...) — ver
    /// core/src/watch.rs, conectado en load(). Pedido real: "la app
    /// parece no estar encontrando a veces archivos nuevos" — antes NO
    /// había ningún watcher conectado, State: watch.rs existía pero no
    /// se llamaba desde ningún lado. Sin esto, un archivo agregado desde
    /// afuera solo aparecía al navegar de nuevo o apretar F5 a mano.
    ExternalChangeDetected(String),
    /// Una miniatura (de video con `ffmpegthumbnailer`, o de .blend
    /// leyendo su bloque TEST embebido — ver
    /// core/icon_resolve::generate_video_thumbnail/generate_blend_thumbnail
    /// y handle_dir_load_done, que arranca esto en background después de
    /// cargar una carpeta) recién generada de verdad — pedido real: "los
    /// mp4/archivos de video no tienen preview" → "generalo con
    /// ffmpegthumbnailer", y "hay algunos archivos como el de blender que
    /// tienen un tipo de preview especial... esta app no lo muestra". gen
    /// para descartar si ya se navegó a otro lado; path identifica CUÁL
    /// archivo (puede terminar en varios por carpeta, uno por uno según
    /// van terminando, no todos juntos al final) y thumb_path es la
    /// miniatura ya lista para usar.
    ThumbnailReady(u64, String, String),
    // Resultado del escaneo en background de "apps y juegos instalados"
    // (vista simple) — ver refresh_installed_apps/installed_apps_gen.
    InstalledAppsReady(u64, waypoint_core::downloads_view::SimpleView),
    PerformRenamePopover(String),
    // Escape o clic afuera mientras se edita el nombre in-line — antes
    // esto lo resolvía gratis el autohide del Popover.
    CancelRename,
    ConfirmedRename(String, String),
    // Migas de pan (ver rebuild_breadcrumb) vs. barra de dirección
    // editable — clickear el fondo de las migas entra en modo edición;
    // Enter (ya navega solo, ver connect_activate) o Escape/perder el
    // foco sin confirmar vuelven a mostrar las migas.
    EnterPathEditMode,
    ExitPathEditMode,
    // Atajos que faltaban (revisión a fondo de UX) — Ctrl+A y Ctrl+F son
    // atajos casi universales en cualquier explorador/app con lista de
    // archivos; no tenerlos es la clase de cosa que un usuario nota recién
    // cuando los prueba por costumbre y no pasa nada.
    SelectAll,
    InvertSelection,
    SelectByPatternPrompt,
    PerformSelectByPattern(String),
    FocusSearch,
}

#[relm4::component]
impl SimpleComponent for AppModel {
    /// Carpeta donde arrancar (None = Inicio) — viene del primer
    /// argumento de línea de comandos (ver main(), abajo del todo), lo
    /// que deja tanto abrir esta app apuntando a una carpeta puntual
    /// (asociación de mimetype "inode/directory") como "arrancar" una
    /// pestaña en una ventana nueva de verdad (ver ContextTearOutTab).
    type Init = Option<String>;
    type Input = AppMsg;
    type Output = ();

    view! {
        gtk::Window {
            // El nombre de la carpeta en el título: en la barra de tareas se
            // distingue cuál ventana es cuál (como Dolphin y Nautilus).
            #[watch]
            set_title: Some(&model.window_title()),
            set_default_width: 1000,
            set_default_height: 640,

            // Barra de título propia: ícono real de la app (que además es
            // el botón de Preferencias — un solo elemento, no dos sueltos)
            // + las pestañas + "+" pegado a la última, todo del lado
            // izquierdo (pack_start, no un title_widget — ese GTK lo
            // centra solo, y acá el original quería todo agrupado a la
            // izquierda) — y minimizar/maximizar/cerrar de fábrica hechos
            // a mano del lado derecho (mismos nombres de ícono simbólico
            // que ya usa la decoración nativa de KWin, se recolorean
            // solos con el tema gracias a que GTK ya sabe tratar un
            // ícono "-symbolic" como una máscara, no hace falta el truco
            // de máscara CSS a mano que hizo falta en el webview). Usar
            // Gtk::HeaderBar (no decorated:false a mano) es justamente
            // para no perder gratis el arrastre/doble-clic-maximiza/
            // esquinas de resize que ya trae resuelto KWin para esto.
            //
            // El HeaderBar va envuelto en un Overlay con una FRANJA de
            // Gtk::WindowHandle arriba (14px, el mismo alto del padding
            // superior del headerbar): bug real — el arrastre CSD de GTK
            // NO vive en el headerbar entero sino en un GtkWindowHandle
            // INTERNO del headerbar (gtkheaderbar.c: bar->handle solo
            // envuelve el center_box), y el padding CSS queda FUERA de ese
            // handle (el padding es espacio del propio headerbar, donde no
            // llega ningún hijo) — así que la franja superior era espacio
            // visual pero JAMÁS zona de arrastre. La franja de acá es un
            // WindowHandle de verdad: clic-arrastre mueve la ventana y
            // doble clic maximiza (gtkwindowhandle.c). Cubre EXACTAMENTE
            // el padding (14px) para no tapar ningún botón: el contenido
            // del headerbar empieza recién después de su padding superior.
            // La barra de título es una caja propia (no un GtkHeaderBar):
            // así se controla el alto exacto y las pestañas pueden repartirse
            // el ancho disponible. Va envuelta en un GtkWindowHandle: clic-
            // arrastre en cualquier hueco libre mueve la ventana y doble clic
            // maximiza (las pestañas y botones reclaman su propio clic).
            #[wrap(Some)]
            set_titlebar = &gtk::WindowHandle {
                #[wrap(Some)]
                #[name(headerbar)]
                set_child = &gtk::Box {
                    set_orientation: gtk::Orientation::Horizontal,
                    set_spacing: 2,
                    add_css_class: "waypoint-headerbar",

                    // Flechas para desplazar las pestañas cuando no caben.
                    #[name(tab_left)]
                    gtk::Button {
                        add_css_class: "flat",
                        add_css_class: "tab-scroll-btn",
                        set_valign: gtk::Align::Center,
                        set_visible: false,
                        #[wrap(Some)]
                        set_child = &gtk::Box {
                            set_spacing: 2,
                            gtk::Image { set_icon_name: Some("pan-start-symbolic") },
                            // Cuántas pestañas quedan ocultas hacia este lado.
                            #[name(tab_left_lbl)]
                            gtk::Label { add_css_class: "tab-hidden-count", set_visible: false },
                        },
                    },

                    // Las pestañas miden todas lo mismo (homogéneas): anchas al
                    // principio, se achican al llenarse y, al llegar al mínimo,
                    // aparece el desplazamiento horizontal.
                    #[name(tab_scroller)]
                    gtk::ScrolledWindow {
                        set_hscrollbar_policy: gtk::PolicyType::External,
                        set_vscrollbar_policy: gtk::PolicyType::Never,
                        set_propagate_natural_width: true,
                        set_propagate_natural_height: true,
                        set_min_content_width: 120,
                        set_hexpand: false,
                        set_valign: gtk::Align::End,

                        gtk::Overlay {
                            #[wrap(Some)]
                            #[name(tab_bar_host)]
                            set_child = &gtk::Box {
                                set_orientation: gtk::Orientation::Horizontal,
                                set_spacing: 2,
                            },
                            // Línea de la pestaña activa: una sola barra que se desliza y
                            // cambia de ancho hasta la pestaña nueva (ver update_tab_indicator).
                            #[name(tab_indicator)]
                            add_overlay = &gtk::Box {
                                add_css_class: "tab-indicator",
                                set_halign: gtk::Align::Start,
                                set_valign: gtk::Align::End,
                                set_height_request: 2,
                                set_can_target: false,
                                set_visible: false,
                            },
                        },
                    },

                    #[name(tab_right)]
                    gtk::Button {
                        add_css_class: "flat",
                        add_css_class: "tab-scroll-btn",
                        set_valign: gtk::Align::Center,
                        set_visible: false,
                        #[wrap(Some)]
                        set_child = &gtk::Box {
                            set_spacing: 2,
                            #[name(tab_right_lbl)]
                            gtk::Label { add_css_class: "tab-hidden-count", set_visible: false },
                            gtk::Image { set_icon_name: Some("pan-end-symbolic") },
                        },
                    },

                    gtk::Button {
                        set_icon_name: "list-add",
                        set_tooltip_text: Some(crate::i18n::tr("Nueva pestaña")),
                        add_css_class: "flat",
                        add_css_class: "tab-add-btn",
                        set_valign: gtk::Align::Center,
                        connect_clicked[sender] => move |_| sender.input(AppMsg::NewTab),
                    },

                    // Hueco para agarrar la ventana: ocupa lo que sobra y nunca
                    // baja de 56 px, aunque las pestañas llenen el resto.
                    gtk::Box {
                        set_hexpand: true,
                        set_width_request: 56,
                    },

                    // winbtn-*: clases FIJAS que solo hacen algo con
                    // "custom-winbtns" en la barra (ver el CSS en init()).
                    // El ícono es un hijo explícito para poder esconderlo de
                    // verdad en el modo personalizado (punto de color).
                    gtk::Button {
                        add_css_class: "flat",
                        add_css_class: "winbtn-minimize",
                        set_valign: gtk::Align::Center,
                        #[watch]
                        set_width_request: if model.winbtn_pref == "custom" { 14 } else { -1 },
                        #[watch]
                        set_height_request: if model.winbtn_pref == "custom" { 14 } else { -1 },
                        set_tooltip_text: Some(crate::i18n::tr("Minimizar")),
                        #[wrap(Some)]
                        set_child = &gtk::Image {
                            set_icon_name: Some("window-minimize-symbolic"),
                            #[watch]
                            set_visible: model.winbtn_pref != "custom",
                        },
                        connect_clicked[root] => move |_| root.minimize(),
                    },
                    gtk::Button {
                        add_css_class: "flat",
                        add_css_class: "winbtn-maximize",
                        set_valign: gtk::Align::Center,
                        #[watch]
                        set_width_request: if model.winbtn_pref == "custom" { 14 } else { -1 },
                        #[watch]
                        set_height_request: if model.winbtn_pref == "custom" { 14 } else { -1 },
                        set_tooltip_text: Some(crate::i18n::tr("Maximizar/restaurar")),
                        #[wrap(Some)]
                        set_child = &gtk::Image {
                            set_icon_name: Some("window-maximize-symbolic"),
                            #[watch]
                            set_visible: model.winbtn_pref != "custom",
                        },
                        connect_clicked[root] => move |_| {
                            if root.is_maximized() { root.unmaximize(); } else { root.maximize(); }
                        },
                    },
                    gtk::Button {
                        add_css_class: "flat",
                        add_css_class: "winbtn-close",
                        set_valign: gtk::Align::Center,
                        #[watch]
                        set_width_request: if model.winbtn_pref == "custom" { 14 } else { -1 },
                        #[watch]
                        set_height_request: if model.winbtn_pref == "custom" { 14 } else { -1 },
                        set_tooltip_text: Some(crate::i18n::tr("Cerrar")),
                        #[wrap(Some)]
                        set_child = &gtk::Image {
                            set_icon_name: Some("window-close-symbolic"),
                            #[watch]
                            set_visible: model.winbtn_pref != "custom",
                        },
                        connect_clicked[root] => move |_| root.close(),
                    },
                },
            },

            // Atajos globales de la ventana — Backspace/F5/Supr son los
            // mismos tres que ya tiene la versión web (goUp/refresh/
            // delete-a-la-papelera). Alt+flechas (atrás/adelante),
            // Ctrl+A/Ctrl+F/Ctrl+L/Ctrl+T/Ctrl+W sumados en una revisión a
            // fondo de UX — atajos casi universales en cualquier
            // explorador/app con lista de archivos, que antes no hacían
            // nada acá (Alt+flechas de hecho estaba anotado como "para la
            // próxima pasada" en este mismo comentario).
            add_controller = gtk::EventControllerKey {
                connect_key_pressed[sender] => move |_, key, _, state| {
                    use gtk::gdk::{Key, ModifierType};
                    let ctrl = state.contains(ModifierType::CONTROL_MASK);
                    let shift = state.contains(ModifierType::SHIFT_MASK);
                    let alt = state.contains(ModifierType::ALT_MASK);
                    // Con Shift apretado GDK entrega la letra en mayúscula (Ctrl+Shift+T
                    // llega como `T`): se normaliza para que los atajos con Shift y letra
                    // coincidan siempre. Shift+Tab llega como ISO_Left_Tab.
                    let left_tab = key == Key::ISO_Left_Tab;
                    let key = if left_tab { Key::Tab } else { key.to_lower() };
                    let shift = shift || left_tab;
                    let msg = match (key, ctrl, shift, alt) {
                        (Key::Up, false, false, true) => Some(AppMsg::GoUp),
                        (Key::Home, false, false, true) => Some(AppMsg::GoHome),
                        (Key::F6, ..) => Some(AppMsg::EnterPathEditMode),
                        (Key::F3, ..) => Some(AppMsg::ToggleSplitView),
                        (Key::F4, ..) => Some(AppMsg::BackgroundOpenTerminal),
                        (Key::r, true, false, false) => Some(AppMsg::Refresh),
                        (Key::t, true, true, false) => Some(AppMsg::ReopenClosedTab),
                        (Key::Return | Key::KP_Enter, false, false, true) => Some(AppMsg::PropertiesSelected),
                        (Key::BackSpace, false, _, false) => Some(AppMsg::GoUp),
                        (Key::F5, ..) => Some(AppMsg::Refresh),
                        (Key::Delete, _, true, false) => Some(AppMsg::DeleteSelectedPermanent),
                        (Key::Delete, ..) => Some(AppMsg::DeleteSelected),
                        (Key::F2, ..) => Some(AppMsg::RenameSelected),
                        (Key::c, true, false, false) => Some(AppMsg::CopySelected),
                        (Key::x, true, false, false) => Some(AppMsg::CutSelected),
                        (Key::v, true, false, false) => Some(AppMsg::Paste),
                        (Key::h, true, false, false) => Some(AppMsg::ToggleHidden),
                        (Key::n, true, true, false) => Some(AppMsg::NewFolder),
                        (Key::a, true, false, false) => Some(AppMsg::SelectAll),
                        (Key::a, true, true, false) => Some(AppMsg::InvertSelection),
                        (Key::s, true, false, false) => Some(AppMsg::SelectByPatternPrompt),
                        (Key::f, true, false, false) => Some(AppMsg::FocusSearch),
                        (Key::l, true, false, false) => Some(AppMsg::EnterPathEditMode),
                        (Key::p, true, false, false) => Some(AppMsg::QuickGo),
                        (Key::t, true, false, false) => Some(AppMsg::NewTab),
                        (Key::d, true, false, false) => Some(AppMsg::DuplicateTab(usize::MAX)),
                        (Key::w, true, false, false) => Some(AppMsg::CloseActiveTab),
                        (Key::z, true, false, false) => Some(AppMsg::Undo),
                        (Key::z | Key::Z, true, true, false) | (Key::y, true, false, false) => Some(AppMsg::Redo),
                        (Key::space, false, false, false) => Some(AppMsg::TogglePreview),
                        (Key::F11, ..) => Some(AppMsg::ToggleInfoPanel),
                        (Key::F7, ..) => Some(AppMsg::ToggleTreePanel),
                        (Key::Left, false, false, true) => Some(AppMsg::GoBack),
                        (Key::Right, false, false, true) => Some(AppMsg::GoForward),
                        // Pedido real (revisión de comodidad): "las
                        // pestañas no tienen atajos de teclado" — antes
                        // solo se podían cambiar con el mouse. Mismo
                        // Ctrl+Tab/Ctrl+Shift+Tab que cualquier navegador,
                        // más Ctrl+1..9 para ir directo a una puntual
                        // (SwitchTab ya ignora sola un índice fuera de
                        // rango, no hace falta chequear acá cuántas hay).
                        (Key::Tab, true, false, false) => Some(AppMsg::NextTab),
                        (Key::Tab, true, true, false) => Some(AppMsg::PrevTab),
                        (Key::_1, true, false, false) => Some(AppMsg::SwitchTab(0)),
                        (Key::_2, true, false, false) => Some(AppMsg::SwitchTab(1)),
                        (Key::_3, true, false, false) => Some(AppMsg::SwitchTab(2)),
                        (Key::_4, true, false, false) => Some(AppMsg::SwitchTab(3)),
                        (Key::_5, true, false, false) => Some(AppMsg::SwitchTab(4)),
                        (Key::_6, true, false, false) => Some(AppMsg::SwitchTab(5)),
                        (Key::_7, true, false, false) => Some(AppMsg::SwitchTab(6)),
                        (Key::_8, true, false, false) => Some(AppMsg::SwitchTab(7)),
                        (Key::_9, true, false, false) => Some(AppMsg::SwitchTab(8)),
                        // Pedido real (revisión de comodidad): "no hay
                        // ninguna lista de atajos en ningún lado" — F1 es
                        // la convención casi universal de "ayuda",
                        // descubrible sin haber leído nada antes.
                        (Key::F1, ..) => Some(AppMsg::OpenShortcuts),
                        _ => None,
                    };
                    match msg {
                        Some(m) => { sender.input(m); gtk::glib::Propagation::Stop }
                        None => gtk::glib::Propagation::Proceed,
                    }
                }
            },
            // Botones de los costados del mouse (atrás/adelante) —
            // pedido real, no hacían nada todavía. GDK los reporta como
            // botones 8 y 9 (BUTTON_BACK/BUTTON_FORWARD) — a nivel
            // ventana, para que funcionen tenga el foco quien lo tenga.
            add_controller = gtk::GestureClick {
                set_button: 8,
                connect_pressed[sender] => move |_, _, _, _| sender.input(AppMsg::GoBack),
            },
            add_controller = gtk::GestureClick {
                set_button: 9,
                connect_pressed[sender] => move |_, _, _, _| sender.input(AppMsg::GoForward),
            },
            // Pedido real, con captura: 'cuando estoy editando eso [la
            // barra de dirección], permite hacer clic en cualquier otro
            // lado para dejar de hacerlo' — antes solo Escape o
            // EventControllerFocus::leave (que no siempre dispara: un
            // clic sobre una zona sin foco propio, como el fondo vacío
            // del panel, no le saca el foco al Entry). Acá se chequea la
            // geometría real en vez de depender de a quién le haya
            // quedado el foco: si el Entry está visible (o sea, en modo
            // edición — reusa el mismo #[watch] de más arriba) Y el
            // clic cayó FUERA de su rectángulo, sale del modo edición.
            // Fase Capture para que esto corra ANTES que cualquier otro
            // widget de más adentro reclame el clic para sí.
            add_controller = gtk::GestureClick {
                set_propagation_phase: gtk::PropagationPhase::Capture,
                connect_pressed[sender, path_entry, root] => move |_, _, x, y| {
                    if !gtk::prelude::WidgetExt::is_visible(&path_entry) {
                        return;
                    }
                    let inside = path_entry
                        .compute_bounds(&root)
                        .is_some_and(|b| b.contains_point(&gtk::graphene::Point::new(x as f32, y as f32)));
                    if !inside {
                        sender.input(AppMsg::ExitPathEditMode);
                    }
                },
            },
            // Ctrl+rueda del mouse: acercar/alejar íconos (ver
            // AppMsg::ZoomStep) — en fase Capture para ganarle a
            // cualquier ScrolledWindow de más adentro y que Ctrl+rueda no
            // termine ADEMÁS haciendo scroll normal.
            add_controller = gtk::EventControllerScroll {
                set_flags: gtk::EventControllerScrollFlags::VERTICAL,
                set_propagation_phase: gtk::PropagationPhase::Capture,
                connect_scroll[sender] => move |controller, _, dy| {
                    if controller.current_event_state().contains(gtk::gdk::ModifierType::CONTROL_MASK) {
                        sender.input(AppMsg::ZoomStep(-dy));
                        gtk::glib::Propagation::Stop
                    } else {
                        gtk::glib::Propagation::Proceed
                    }
                }
            },

            // Reestructurado — pedido real, con captura: "el panel
            // superior... ocupa todo su espacio horizontal, ahí está
            // cortado por el panel lateral izquierdo". Antes la barra de
            // herramientas y la de estado vivían ADENTRO del panel de
            // contenido del Paned (a la derecha de la barra lateral), así
            // que nunca llegaban a cubrir la ventana completa — como en la
            // maqueta (mw-toolbar/mw-statusbar de punta a punta, con
            // mw-body — sidebar + contenido — SOLO en el medio). Ahora el
            // Box vertical de más afuera es directamente el hijo de la
            // ventana: barra de herramientas arriba, DESPUÉS el Paned
            // sidebar/contenido, DESPUÉS la barra de estado — las tres
            // filas ocupan el ancho completo, el Paned parte solo la del
            // medio.
            gtk::Box {
                set_orientation: gtk::Orientation::Vertical,

                gtk::Box {
                    set_orientation: gtk::Orientation::Horizontal,
                    set_spacing: 8,
                    add_css_class: "toolbar-bar",

                        // Grupo de navegación — juntos en una sola "pastilla"
                        // en vez de tres botones sueltos por ahí (pedido
                        // real: "recuerda guardar los botones... no
                        // dejarlos todos sueltos que ocupan mucho espacio").
                        // Antes con la clase "linked" nativa de GTK, que
                        // fusiona los tres botones en una tira con las
                        // esquinas de ADENTRO perfectamente cuadradas por
                        // diseño — pedido real, comparando contra la
                        // maqueta: "hay varias cajas muy cuadradas". La
                        // maqueta (mw-navgroup) no fusiona nada: es un
                        // contenedor redondeado con margen propio, cada
                        // botón suelto adentro — mismo criterio que
                        // .view-seg ahí abajo.
                        gtk::Box {
                            add_css_class: "nav-group",

                            #[name(back_btn)]
                            gtk::Button {
                                set_icon_name: "go-previous-symbolic",
                                set_tooltip_text: Some(crate::i18n::tr("Atrás")),
                                #[watch]
                                set_sensitive: !model.back.is_empty(),
                                connect_clicked[sender] => move |_| sender.input(AppMsg::GoBack),
                            },
                            #[name(fwd_btn)]
                            gtk::Button {
                                set_icon_name: "go-next-symbolic",
                                set_tooltip_text: Some(crate::i18n::tr("Adelante")),
                                #[watch]
                                set_sensitive: !model.forward.is_empty(),
                                connect_clicked[sender] => move |_| sender.input(AppMsg::GoForward),
                            },
                            gtk::Button {
                                set_icon_name: "go-up-symbolic",
                                set_tooltip_text: Some(crate::i18n::tr("Subir un nivel")),
                                connect_clicked[sender] => move |_| sender.input(AppMsg::GoUp),
                            },
                        },

                        gtk::Button {
                            set_icon_name: "view-refresh-symbolic",
                            set_tooltip_text: Some(crate::i18n::tr("Actualizar  F5")),
                            add_css_class: "flat",
                            set_valign: gtk::Align::Center,
                            connect_clicked[sender] => move |_| sender.input(AppMsg::Refresh),
                        },

                        // Migas de pan (Inicio / Proyectos / Carpeta) por
                        // default — pedido real, comparando la maqueta
                        // contra la app: "son 2 UIs completamente
                        // diferentes", una barra de dirección de texto
                        // plano no se parece en nada a eso. Clickear el
                        // FONDO (no una miga puntual — cada botón de miga
                        // reclama su propio clic, GTK no deja que
                        // burbujee) entra en modo edición, que muestra la
                        // Entry de siempre en su lugar — sigue existiendo
                        // la barra de dirección editable de toda la vida
                        // (pedido real de otra vuelta: "quiero poder
                        // escribir, copiar o pegar"), solo que ahora
                        // escondida detrás de las migas hasta que hace
                        // falta.
                        gtk::Box {
                            set_hexpand: true,
                            set_margin_start: 8,
                            add_css_class: "crumb-bar",

                            #[name(breadcrumb_host)]
                            gtk::Box {
                                set_orientation: gtk::Orientation::Horizontal,
                                set_spacing: 2,
                                set_hexpand: true,
                                #[watch]
                                set_visible: !model.path_edit_mode,

                                // Pedido real, con captura: 'permite hacer
                                // clic en una carpeta atrás dentro de la
                                // cosa esa que me muestra la ubicación...
                                // para ir a esa carpeta, no que se ponga a
                                // editarlo' — antes CUALQUIER clic acá
                                // adentro (SIN mirar en qué parte) entraba
                                // en modo edición, incluso justo encima de
                                // una miga real. Como esto pasaba en
                                // 'pressed' (antes de que termine el clic),
                                // la migas quedaba oculta para cuando
                                // soltabas el botón — su propio
                                // 'connect_clicked' (que necesita presión Y
                                // suelte sobre el MISMO widget) nunca
                                // llegaba a disparar. pick() mira qué
                                // widget hay de verdad bajo el cursor: si
                                // es (o está adentro de) un botón de miga,
                                // se deja que ESE botón resuelva el clic
                                // solo — recién si el clic cayó en el
                                // fondo vacío entra en modo edición.
                                add_controller = gtk::GestureClick {
                                    set_button: 1,
                                    connect_pressed[sender] => move |gesture, _, x, y| {
                                        let Some(widget) = gesture.widget() else { return };
                                        let on_crumb = widget
                                            .pick(x, y, gtk::PickFlags::DEFAULT)
                                            .is_some_and(|picked| picked.ancestor(gtk::Button::static_type()).is_some());
                                        if !on_crumb {
                                            sender.input(AppMsg::EnterPathEditMode);
                                        }
                                    },
                                },
                            },

                            // Antes era una Label sin interactuar (pedido
                            // real: "quiero poder hacer clic en ella y
                            // poder escribir, copiar o pegar cosas").
                            // Enter navega a lo que esté escrito y vuelve
                            // a mostrar las migas; Escape o sacar el foco
                            // sin confirmar también vuelve a las migas,
                            // sin navegar a ningún lado. No se actualiza
                            // el texto mientras el usuario escribe (nada
                            // de #[watch] sobre cada tecla) — solo al
                            // navegar de verdad, así no le pisa lo que
                            // está tipeando.
                            #[name(path_entry)]
                            gtk::Entry {
                                #[watch]
                                set_text: model.error.as_deref().unwrap_or(&model.current_path),
                                set_hexpand: true,
                                add_css_class: "path-entry-mono",
                                #[watch]
                                set_visible: model.path_edit_mode,
                                connect_activate[sender] => move |e| {
                                    sender.input(AppMsg::Navigate(pathbar::expand_tilde(&e.text())));
                                    sender.input(AppMsg::ExitPathEditMode);
                                },
                                add_controller = gtk::EventControllerKey {
                                    connect_key_pressed[sender] => move |_, key, _, _| {
                                        if key == gtk::gdk::Key::Escape {
                                            sender.input(AppMsg::ExitPathEditMode);
                                            gtk::glib::Propagation::Stop
                                        } else {
                                            gtk::glib::Propagation::Proceed
                                        }
                                    },
                                },
                                add_controller = gtk::EventControllerFocus {
                                    connect_leave[sender] => move |_| {
                                        sender.input(AppMsg::ExitPathEditMode);
                                    },
                                },
                            },
                        },

                        // Pedido real: "al abrir una carpeta que se
                        // demora, el programa actúa como si no hubiera
                        // pasado nada hasta que carga". Ahora la carpeta
                        // (barra de dirección + pestaña) cambia YA al
                        // navegar — esto es lo único que marca que sigue
                        // trabajando mientras tanto.
                        gtk::Spinner {
                            set_margin_start: 4,
                            set_margin_end: 4,
                            #[watch]
                            set_visible: model.loading,
                            #[watch]
                            set_spinning: model.loading,
                        },

                        #[name(search_entry)]
                        gtk::SearchEntry {
                            // Pedido real (dos veces): "sigue sin haber
                            // barra de búsqueda en la papelera" — antes
                            // se escondía del todo acá (bug real
                            // reportado: buscar en Papelera tiraba "esa
                            // carpeta no existe", porque intentaba leerla
                            // como carpeta de verdad). Ahora filtra por
                            // nombre sobre lo que ya está cargado (ver
                            // AppMsg::SearchChanged/reload_trash), así
                            // que puede quedarse visible siempre.
                            #[watch]
                            set_placeholder_text: Some(&i18n::tr_dyn(&model.search_placeholder())),
                            set_width_request: 180,
                            connect_search_changed[sender] => move |e| {
                                sender.input(AppMsg::SearchChanged(e.text().to_string()));
                            }
                        },

                        // Pedido real: "no hace falta que salga el botón
                        // de deshacer en la UI, con tener Ctrl+Z basta" —
                        // el botón (con tooltip dinámico, y su
                        // UndoAction::describe) se había sumado en una
                        // revisión de comodidad anterior pensando que no
                        // todos iban a descubrir el atajo solos, pero el
                        // usuario prefiere la barra de herramientas más
                        // limpia. El atajo Ctrl+Z sigue andando igual.

                        // Pedido real (revisión de comodidad): "la
                        // papelera no tiene selección múltiple ni borrado
                        // permanente por ítem" — antes solo existían
                        // "Restaurar" (fila por fila) y "Vaciar papelera"
                        // (todo). trash_list ahora está en
                        // SelectionMode::Multiple (ver #[local_ref]
                        // trash_list más abajo) — Ctrl/Shift+clic ya
                        // funcionan solos, GTK se encarga. Sin selección,
                        // estos dos simplemente no hacen nada (mismo
                        // criterio "mejor esfuerzo" que el resto de la
                        // app, no hace falta deshabilitarlos a mano).
                        // Botones de papelera CON texto corto — auditoría
                        // UI/UX: tres botones icon-only y destructivos
                        // juntos no eran descubribles, y "Vaciar papelera"
                        // junto a "Eliminar para siempre" invitaba al
                        // dedo gordo. El texto ("Restaurar"/"Borrar"/
                        // "Vaciar") solo existe en modo papelera, no roba
                        // espacio al resto de la barra.
                        gtk::Button {
                            #[wrap(Some)]
                            set_child = &gtk::Box {
                                set_orientation: gtk::Orientation::Horizontal,
                                set_spacing: 6,
                                gtk::Image { set_icon_name: Some("edit-undo-symbolic") },
                                gtk::Label { set_label: crate::i18n::tr("Restaurar") },
                            },
                            set_tooltip_text: Some(crate::i18n::tr("Restaurar seleccionados")),
                            #[watch]
                            set_visible: model.mode == Mode::Trash,
                            connect_clicked[sender] => move |_| sender.input(AppMsg::RestoreSelectedTrash),
                        },
                        gtk::Button {
                            #[wrap(Some)]
                            set_child = &gtk::Box {
                                set_orientation: gtk::Orientation::Horizontal,
                                set_spacing: 6,
                                gtk::Image { set_icon_name: Some("edit-delete-symbolic") },
                                gtk::Label { set_label: crate::i18n::tr("Borrar") },
                            },
                            add_css_class: "destructive-action",
                            set_tooltip_text: Some(crate::i18n::tr("Eliminar para siempre")),
                            #[watch]
                            set_visible: model.mode == Mode::Trash,
                            connect_clicked[sender] => move |_| sender.input(AppMsg::ConfirmDeleteSelectedTrashForever),
                        },
                        // "Vaciar papelera" — pedido real (revisión a
                        // fondo): no había NINGUNA forma de borrar todo lo
                        // de la papelera de una, había que restaurar y
                        // volver a borrar uno por uno. Solo visible en
                        // modo Papelera — no tiene sentido en ningún otro
                        // lado.
                        gtk::Button {
                            #[wrap(Some)]
                            set_child = &gtk::Box {
                                set_orientation: gtk::Orientation::Horizontal,
                                set_spacing: 6,
                                gtk::Image { set_icon_name: Some("user-trash-symbolic") },
                                gtk::Label { set_label: crate::i18n::tr("Vaciar") },
                            },
                            add_css_class: "destructive-action",
                            set_tooltip_text: Some(crate::i18n::tr("Vaciar papelera")),
                            #[watch]
                            set_visible: model.mode == Mode::Trash,
                            connect_clicked[sender] => move |_| sender.input(AppMsg::ConfirmEmptyTrash),
                        },

                        // Alternador Lista/Grilla como "pastilla" visible en
                        // la barra — antes esto SOLO vivía escondido dentro
                        // de los radios del "⋮" (pedido real, con captura:
                        // "los botones están ordenados de manera distinta",
                        // comparando contra la maqueta, que sí lo tiene
                        // como control de primer nivel — mw-viewseg). El
                        // "⋮" ya no repite esto (ver más abajo).
                        // Un solo botón con dos estados: muestra a qué vista se pasa al tocarlo.
                        gtk::Button {
                            #[watch]
                            set_icon_name: if model.view_mode == ViewMode::List { "view-grid-symbolic" } else { "view-list-symbolic" },
                            #[watch]
                            set_tooltip_text: Some(if model.view_mode == ViewMode::List { "Cambiar a vista de grilla" } else { "Cambiar a vista de lista" }),
                            #[watch]
                            set_visible: !model.two_rows,
                            add_css_class: "flat",
                            connect_clicked[sender] => move |_| sender.input(AppMsg::ToggleViewMode),
                        },

                        gtk::ToggleButton {
                            set_icon_name: "view-dual-symbolic",
                            set_tooltip_text: Some(crate::i18n::tr("Pantalla dividida")),
                            #[watch]
                            set_visible: !model.two_rows,
                            #[watch]
                            #[block_signal(split_toggle_handler)]
                            set_active: model.split_view,
                            connect_toggled[sender] => move |_| sender.input(AppMsg::ToggleSplitView) @split_toggle_handler,
                        },

                        // "⋮" — ocultos/vista simple + orden (esto último
                        // no existía antes acá: el único modo de cambiar el
                        // orden era clickeando una cabecera de columna, que
                        // en vista de grilla ni siquiera está visible —
                        // mismo criterio que el "Ordenar por" de la
                        // maqueta). Lista/grilla salió de acá, ver arriba.
                        gtk::MenuButton {
                            set_icon_name: "view-more-symbolic",
                            set_tooltip_text: Some(crate::i18n::tr("Más opciones de vista")),
                            #[watch]
                            set_visible: !model.two_rows,
                            #[wrap(Some)]
                            set_popover = &gtk::Popover {
                                gtk::Box {
                                    set_orientation: gtk::Orientation::Vertical,
                                    set_spacing: 2,
                                    set_margin_all: 4,

                                    gtk::CheckButton {
                                        set_label: Some("Mostrar ocultos"),
                                        #[watch]
                                        #[block_signal(hidden_check_handler)]
                                        set_active: model.show_hidden,
                                        connect_toggled[sender] => move |_| sender.input(AppMsg::ToggleHidden) @hidden_check_handler,
                                    },
                                    gtk::CheckButton {
                                        set_label: Some("Vista simple"),
                                        set_tooltip_text: Some(crate::i18n::tr("Esconde ruido en Descargas, agrega apps/juegos instalados")),
                                        #[watch]
                                        #[block_signal(simple_check_handler)]
                                        set_active: model.simple_mode,
                                        connect_toggled[sender] => move |_| sender.input(AppMsg::ToggleSimpleMode) @simple_check_handler,
                                    },
                                    gtk::Separator { set_orientation: gtk::Orientation::Horizontal },
                                    gtk::Button {
                                        set_label: crate::i18n::tr("Seleccionar por patrón…  Ctrl+S"),
                                        add_css_class: "flat",
                                        connect_clicked[sender] => move |_| sender.input(AppMsg::SelectByPatternPrompt),
                                    },
                                    gtk::Button {
                                        set_label: crate::i18n::tr("Invertir selección  Ctrl+Shift+A"),
                                        add_css_class: "flat",
                                        connect_clicked[sender] => move |_| sender.input(AppMsg::InvertSelection),
                                    },
                                    gtk::Separator { set_orientation: gtk::Orientation::Horizontal },
                                    gtk::Label {
                                        set_label: crate::i18n::tr("Ordenar por"),
                                        set_halign: gtk::Align::Start,
                                        add_css_class: "dim-label",
                                        add_css_class: "caption",
                                        set_margin_top: 2,
                                    },
                                    #[name(sort_name_radio)]
                                    gtk::CheckButton {
                                        set_label: Some("Nombre"),
                                        #[watch]
                                        #[block_signal(sort_name_handler)]
                                        set_active: model.sort_field == SortField::Name,
                                        connect_toggled[sender] => move |btn| {
                                            if btn.is_active() { sender.input(AppMsg::SetSort(SortField::Name)); }
                                        } @sort_name_handler,
                                    },
                                    gtk::CheckButton {
                                        set_label: Some("Modificado"),
                                        set_group: Some(&sort_name_radio),
                                        #[watch]
                                        #[block_signal(sort_mod_handler)]
                                        set_active: model.sort_field == SortField::Modified,
                                        connect_toggled[sender] => move |btn| {
                                            if btn.is_active() { sender.input(AppMsg::SetSort(SortField::Modified)); }
                                        } @sort_mod_handler,
                                    },
                                    gtk::CheckButton {
                                        set_label: Some("Tipo"),
                                        set_group: Some(&sort_name_radio),
                                        #[watch]
                                        #[block_signal(sort_kind_handler)]
                                        set_active: model.sort_field == SortField::Kind,
                                        connect_toggled[sender] => move |btn| {
                                            if btn.is_active() { sender.input(AppMsg::SetSort(SortField::Kind)); }
                                        } @sort_kind_handler,
                                    },
                                    gtk::CheckButton {
                                        set_label: Some("Tamaño"),
                                        set_group: Some(&sort_name_radio),
                                        #[watch]
                                        #[block_signal(sort_size_handler)]
                                        set_active: model.sort_field == SortField::Size,
                                        connect_toggled[sender] => move |btn| {
                                            if btn.is_active() { sender.input(AppMsg::SetSort(SortField::Size)); }
                                        } @sort_size_handler,
                                    },
                                    gtk::Separator { set_orientation: gtk::Orientation::Horizontal },
                                    // Pedido real (revisión a fondo de UX):
                                    // "buscar siempre es recursivo... y la
                                    // búsqueda por contenido ya existe en
                                    // el motor pero no está conectada a
                                    // ningún checkbox" — escribir en el
                                    // buscador estando en una carpeta
                                    // grande disparaba SIEMPRE un
                                    // recorrido recursivo completo, sin
                                    // forma de pedir solo un filtro de lo
                                    // que ya se ve. Los dos quedan
                                    // prendidos por default (mismo
                                    // comportamiento de siempre) para no
                                    // sorprender a nadie ya acostumbrado.
                                    gtk::Label {
                                        set_label: crate::i18n::tr("Buscar"),
                                        set_halign: gtk::Align::Start,
                                        add_css_class: "dim-label",
                                        add_css_class: "caption",
                                        set_margin_top: 2,
                                    },
                                    gtk::CheckButton {
                                        set_label: Some("En subcarpetas"),
                                        set_tooltip_text: Some(crate::i18n::tr("Si se apaga, solo busca entre lo que se ve en esta carpeta")),
                                        #[watch]
                                        #[block_signal(search_recursive_handler)]
                                        set_active: model.search_recursive,
                                        connect_toggled[sender] => move |_| sender.input(AppMsg::ToggleSearchRecursive) @search_recursive_handler,
                                    },
                                    gtk::CheckButton {
                                        set_label: Some("También en el contenido"),
                                        set_tooltip_text: Some(crate::i18n::tr("Busca el texto también DENTRO de cada archivo, no solo en el nombre")),
                                        #[watch]
                                        #[block_signal(search_content_handler)]
                                        set_active: model.search_content,
                                        connect_toggled[sender] => move |_| sender.input(AppMsg::ToggleSearchContent) @search_content_handler,
                                    },
                                    gtk::Separator { set_orientation: gtk::Orientation::Horizontal },
                                    // Pedido real (revisión a fondo de
                                    // UX): "no se pueden ocultar columnas
                                    // en vista de lista" — solo tiene
                                    // efecto ahí (la grilla no tiene estas
                                    // columnas), pero queda siempre visible
                                    // acá, mismo criterio que "Ordenar
                                    // por" arriba.
                                    gtk::Label {
                                        set_label: crate::i18n::tr("Columnas (vista de lista)"),
                                        set_halign: gtk::Align::Start,
                                        add_css_class: "dim-label",
                                        add_css_class: "caption",
                                        set_margin_top: 2,
                                    },
                                    gtk::CheckButton {
                                        set_label: Some("Modificado"),
                                        #[watch]
                                        #[block_signal(col_modified_handler)]
                                        set_active: model.column_pref.get().0,
                                        connect_toggled[sender] => move |_| sender.input(AppMsg::ToggleColModified) @col_modified_handler,
                                    },
                                    gtk::CheckButton {
                                        set_label: Some("Tipo"),
                                        #[watch]
                                        #[block_signal(col_kind_handler)]
                                        set_active: model.column_pref.get().1,
                                        connect_toggled[sender] => move |_| sender.input(AppMsg::ToggleColKind) @col_kind_handler,
                                    },
                                    gtk::CheckButton {
                                        set_label: Some("Tamaño"),
                                        #[watch]
                                        #[block_signal(col_size_handler)]
                                        set_active: model.column_pref.get().2,
                                        connect_toggled[sender] => move |_| sender.input(AppMsg::ToggleColSize) @col_size_handler,
                                    },
                                    gtk::Separator { set_orientation: gtk::Orientation::Horizontal },
                                    // Pedido real (revisión de comodidad):
                                    // "el zoom de íconos solo se puede
                                    // encontrar con Ctrl+rueda" — mismo
                                    // AppMsg::ZoomStep que ya usa esa rueda,
                                    // solo que con un paso fijo por clic en
                                    // vez de un delta de scroll.
                                    gtk::Box {
                                        set_orientation: gtk::Orientation::Horizontal,
                                        set_spacing: 6,
                                        gtk::Label {
                                            set_label: crate::i18n::tr("Tamaño de íconos"),
                                            set_hexpand: true,
                                            set_halign: gtk::Align::Start,
                                            add_css_class: "dim-label",
                                            add_css_class: "caption",
                                        },
                                        // Bug real reportado: "el ícono de
                                        // 'íconos más chicos' es una X en
                                        // vez de un -" — "list-remove-
                                        // symbolic" resolvía mal en el
                                        // tema instalado. zoom-out/zoom-in
                                        // son además más correctos para lo
                                        // que hacen estos botones (achicar/
                                        // agrandar, no quitar/agregar de
                                        // una lista) y son íconos mucho
                                        // más universales.
                                        gtk::Button {
                                            set_icon_name: "zoom-out-symbolic",
                                            add_css_class: "flat",
                                            set_tooltip_text: Some(crate::i18n::tr("Íconos más chicos")),
                                            connect_clicked[sender] => move |_| sender.input(AppMsg::ZoomStep(-1.0)),
                                        },
                                        gtk::Button {
                                            set_icon_name: "zoom-in-symbolic",
                                            add_css_class: "flat",
                                            set_tooltip_text: Some(crate::i18n::tr("Íconos más grandes")),
                                            connect_clicked[sender] => move |_| sender.input(AppMsg::ZoomStep(1.0)),
                                        },
                                    },
                                    gtk::Separator { set_orientation: gtk::Orientation::Horizontal },
                                    // Pedido real (revisión de comodidad):
                                    // "no hay ninguna lista de atajos en
                                    // ningún lado" — F1 ya lo abre
                                    // directo, esto es la versión
                                    // descubrible sin saber eso de
                                    // antemano.
                                    gtk::Button {
                                        add_css_class: "flat",
                                        set_halign: gtk::Align::Fill,
                                        #[wrap(Some)]
                                        set_child = &gtk::Box {
                                            set_orientation: gtk::Orientation::Horizontal,
                                            set_spacing: 8,
                                            gtk::Image { set_icon_name: Some("help-about-symbolic") },
                                            gtk::Label { set_label: crate::i18n::tr("Atajos de teclado…"), set_halign: gtk::Align::Start },
                                        },
                                        connect_clicked[sender] => move |_| sender.input(AppMsg::OpenShortcuts),
                                    },
                                },
                            },
                        },
                    },

                #[name(command_bar_host)]
                gtk::Box {
                    add_css_class: "command-bar-host",
                    #[watch]
                    set_visible: model.two_rows && model.mode != Mode::Trash,
                },

                gtk::Paned {
                    set_orientation: gtk::Orientation::Horizontal,
                    set_position: 220,
                    // Auditoría: la zona de arrastre de la manija de un
                    // GtkPaned es el rectángulo del handle INFLADO 6px por
                    // lado (HANDLE_EXTRA_SIZE, gtkpaned.c get_handle_area),
                    // pero el cursor de resize solo se muestra sobre el
                    // handle real — de ahí "se puede arrastrar un poco más
                    // a la derecha de donde el mouse ya no lo indica".
                    // wide_handle=true hace que GTK NO infle el área
                    // (get_handle_area: extra = 0 si wide) y nuestro CSS ya
                    // fija el separador en 4px: zona de arrastre y cursor
                    // pasan a coincidir exacto.
                    set_wide_handle: true,
                    // Pedido real: "permite cerrar más el panel lateral
                    // izquierdo" — CON shrink en true, comprobado con la
                    // app de verdad: la manija dejaba encoger la barra
                    // lateral hasta CERO, sacándola de la vista del todo
                    // (pedido real, segunda vuelta: "todavía lo puedo
                    // sacar de la vista completamente"). shrink en false
                    // hace que width_request (ver sidebar.rs, bajado de
                    // 220 a 160 en la vuelta anterior) vuelva a ser un
                    // piso DE VERDAD — se puede achicar más que antes
                    // (160 en vez de 220) pero no desaparecer.
                    set_shrink_start_child: false,
                    set_shrink_end_child: false,
                    // Pedido real: "la barra lateral, al aumentar el tamaño
                    // de la ventana, se escala también, especialmente al
                    // maximizar". Los DOS resize-* vienen en TRUE por
                    // default — con ambos, cuando el Paned crece el ancho
                    // se reparte ENTRE LOS DOS LADOS y la sidebar se
                    // estira proporcionalmente. resize_start_child=false:
                    // todo el crecimiento lo absorbe el panel de archivos,
                    // la sidebar queda con el ancho que le dio el usuario.
                    set_resize_start_child: false,
                    set_resize_end_child: true,
                    set_vexpand: true,
                    set_start_child: Some(model.sidebar.widget()),

                    #[wrap(Some)]
                    set_end_child = &gtk::Box {
                    set_orientation: gtk::Orientation::Horizontal,
                    gtk::Revealer {
                        set_transition_type: gtk::RevealerTransitionType::SlideRight,
                        set_transition_duration: 110,
                        #[watch]
                        set_reveal_child: model.tree_visible,
                        #[wrap(Some)]
                        set_child = &gtk::Box {
                            add_css_class: "tree-panel-host",
                            append: &model.tree_panel.root,
                        },
                    },
                    #[name(content_paned)]
                    gtk::Paned {
                        set_orientation: gtk::Orientation::Horizontal,
                        set_vexpand: true,
                        set_hexpand: true,
                        // Misma razón que el Paned de afuera: sin wide
                        // handle, la zona de arrastre invisible es 16px
                        // pero el cursor solo aparece en 4px.
                        set_wide_handle: true,
                        // shrink_end/start en true (antes en false — eso
                        // le ponía un piso duro a la manija: no la dejaba
                        // pasar del ancho MÍNIMO del panel, que quedaba
                        // fijado por las columnas de ancho fijo del header).
                        // Pedido real: "la pantalla dividida... no se puede
                        // ampliar mucho, esto parece ser porque solo
                        // aplasta el apartado de nombre, por lo que cuando
                        // este llega a su límite, no se puede aplastar
                        // más". Con true, el Paned puede encoger cualquiera
                        // de los dos lados más allá de su tamaño natural —
                        // cada lado ya tiene su propio ScrolledWindow, así
                        // que lo que no entre se scrollea en vez de quedar
                        // como piso.
                        set_shrink_start_child: true,
                        set_shrink_end_child: true,
                        set_resize_start_child: true,
                        set_resize_end_child: true,

                    #[wrap(Some)]
                    set_start_child = &gtk::Box {
                        set_orientation: gtk::Orientation::Vertical,

                    // Banner de error — pedido real: "no hay un protocolo
                    // para cuando una dirección no es válida". self.error
                    // ya se llenaba en muchos lugares (navegar a una ruta
                    // que no existe, borrar/mover/renombrar que falla,
                    // etc.) pero el ÚNICO lugar que lo mostraba antes era
                    // el texto de la barra de dirección — que se ESCONDE
                    // apenas se confirma con Enter (Navigate manda
                    // ExitPathEditMode justo después), así que el mensaje
                    // quedaba guardado en el modelo pero invisible en la
                    // práctica casi siempre. Este banner lee model.error
                    // directo, sin importar el modo/vista, y se cierra a
                    // mano con la X (DismissError).
                    #[name(error_revealer)]
                    gtk::Revealer {
                        set_transition_type: gtk::RevealerTransitionType::SlideDown,
                        set_transition_duration: 110,
                        #[watch]
                        set_reveal_child: model.error.is_some(),
                        gtk::Box {
                            add_css_class: "error-banner",
                            set_orientation: gtk::Orientation::Horizontal,
                            set_spacing: 8,
                            set_margin_all: 8,
                            gtk::Image {
                                set_icon_name: Some("dialog-error-symbolic"),
                            },
                            gtk::Label {
                                #[watch]
                                set_label: &i18n::tr_dyn(model.error.as_deref().unwrap_or("")),
                                set_wrap: true,
                                set_halign: gtk::Align::Start,
                                set_hexpand: true,
                                set_selectable: true,
                            },
                            gtk::Button {
                                add_css_class: "flat",
                                set_icon_name: "window-close-symbolic",
                                connect_clicked[sender] => move |_| sender.input(AppMsg::DismissError),
                            },
                        },
                    },

                    // Aviso positivo de corta duración (ver el campo
                    // `notice`) — mismo mecanismo que error_revealer de
                    // arriba, pero se cierra SOLO (ShowNotice arma su
                    // propio temporizador) y con estilo neutral/positivo
                    // en vez de rojo. Usado por primera vez en "Extraer"
                    // (pedido real: "no hay nada de feedback de que un
                    // archivo comprimido se ha extraído con éxito").
                    #[name(notice_revealer)]
                    gtk::Revealer {
                        set_transition_type: gtk::RevealerTransitionType::SlideDown,
                        set_transition_duration: 110,
                        #[watch]
                        set_reveal_child: model.notice.is_some(),
                        gtk::Box {
                            add_css_class: "notice-banner",
                            set_orientation: gtk::Orientation::Horizontal,
                            set_spacing: 8,
                            set_margin_all: 8,
                            gtk::Image {
                                set_icon_name: Some("object-select-symbolic"),
                            },
                            gtk::Label {
                                #[watch]
                                set_label: &i18n::tr_dyn(model.notice.as_deref().unwrap_or("")),
                                set_wrap: true,
                                set_halign: gtk::Align::Start,
                                set_hexpand: true,
                            },
                        },
                    },

                    // Filtros de los resultados de búsqueda (tipo, tamaño, fecha).
                    gtk::Revealer {
                        set_transition_type: gtk::RevealerTransitionType::SlideDown,
                        set_transition_duration: 110,
                        #[watch]
                        set_reveal_child: model.mode == Mode::Folder && !model.search_query.trim().is_empty(),
                        gtk::Box {
                            set_orientation: gtk::Orientation::Horizontal,
                            set_spacing: 6,
                            set_margin_start: 32,
                            set_margin_end: 32,
                            set_margin_top: 4,
                            set_margin_bottom: 4,
                            gtk::Label { set_label: crate::i18n::tr("Filtrar:"), add_css_class: "dim-label", add_css_class: "caption" },
                            gtk::DropDown {
                                set_model: Some(&gtk::StringList::new(&["Cualquier tipo", "Carpetas", "Imágenes", "Documentos", "Audio", "Video", "Comprimidos"])),
                                #[watch]
                                set_selected: model.filter_type,
                                connect_selected_notify[sender] => move |d| sender.input(AppMsg::SetSearchFilter(0, d.selected())),
                            },
                            gtk::DropDown {
                                set_model: Some(&gtk::StringList::new(&["Cualquier tamaño", "Más de 1 MB", "Más de 100 MB", "Más de 1 GB"])),
                                #[watch]
                                set_selected: model.filter_size,
                                connect_selected_notify[sender] => move |d| sender.input(AppMsg::SetSearchFilter(1, d.selected())),
                            },
                            gtk::DropDown {
                                set_model: Some(&gtk::StringList::new(&["Cualquier fecha", "Últimas 24 horas", "Últimos 7 días", "Últimos 30 días", "Último año"])),
                                #[watch]
                                set_selected: model.filter_date,
                                connect_selected_notify[sender] => move |d| sender.input(AppMsg::SetSearchFilter(2, d.selected())),
                            },
                            gtk::Box { set_hexpand: true },
                            gtk::Button {
                                set_icon_name: "bookmark-new-symbolic",
                                set_tooltip_text: Some(crate::i18n::tr("Guardar esta búsqueda en la barra lateral")),
                                add_css_class: "flat",
                                connect_clicked[sender] => move |_| sender.input(AppMsg::SaveSearchPrompt),
                            },
                        },
                    },

                    // Cabecera de columnas "a la Windows" — clic ordena
                    // (flecha arriba/abajo marca cómo), las manijas finitas
                    // entre columnas se arrastran para achicar/agrandar
                    // (ver connect_resize más abajo). Fuera
                    // del ScrolledWindow a propósito: si estuviera adentro
                    // se iría scrolleando junto con las filas.
                    #[name(column_header_row)]
                    gtk::Box {
                        set_orientation: gtk::Orientation::Horizontal,
                        set_spacing: 0,
                        // 32 (mismo margen que entry_list) + 8 (margen
                        // propio de cada fila, ver entry_row.rs) — sin
                        // sumar ese segundo 8 acá, el título de cada
                        // columna quedaba corrido a la izquierda respecto
                        // de su contenido real (pedido real: "los títulos
                        // de las columnas no están arriba de su
                        // respectiva columna").
                        set_margin_start: 40,
                        set_margin_end: 40,
                        set_margin_top: 4,
                        #[watch]
                        set_visible: model.mode == Mode::Folder && model.view_mode == ViewMode::List,

                        // Pedido real: "el apartado de nombre empieza
                        // desde muy a la derecha, haz que esté alineado
                        // con el inicio de la lista (el ícono)". Antes
                        // había acá un spacer VACÍO (icon_size+10) para
                        // que el botón NOMBRE arrancara recién después
                        // del ícono, alineado con el TEXTO del nombre de
                        // cada fila (no con el ícono) — eso es lo que el
                        // usuario ahora pide cambiar. Sacar el spacer NO
                        // reabre el bug viejo que ese spacer arreglaba
                        // ("modificado aparece vacío, tipo tiene la info
                        // de modificado..."): NOMBRE sigue siendo la
                        // ÚNICA columna hexpand, así que el botón de acá
                        // simplemente absorbe ese mismo ancho él mismo
                        // (empieza en 0 en vez de en icon_size+10) — el
                        // BORDE DERECHO (donde arranca MODIFICADO) no se
                        // mueve ni un píxel, porque sigue estando
                        // anclado por el mismo ancho fijo de las
                        // columnas de la derecha, no por dónde arranca
                        // NOMBRE. Confirmado con medidas reales antes/
                        // después: MODIFICADO/TIPO/TAMAÑO quedaron
                        // exactamente en el mismo lugar.

                        gtk::Button {
                            add_css_class: "flat",
                            add_css_class: "column-header-btn",
                            set_hexpand: true,
                            #[wrap(Some)]
                            set_child = &gtk::Box {
                                set_spacing: 4,
                                // set_ellipsize acá — bug real reportado
                                // ("modificado/tipo se quedan atrás,
                                // tamaño pegada a la derecha"),
                                // confirmado con números reales: cuando
                                // las tres columnas fijas (Fecha/Tipo/
                                // Tamaño) ocupan tanto que no queda
                                // espacio de sobra, "Nombre" (la única
                                // columna hexpand, tanto acá como en cada
                                // fila) tiene que achicarse para que todo
                                // entre. El nombre REAL de cada fila SÍ
                                // tiene ellipsize (ver entry_row.rs), así
                                // que puede achicarse hasta casi nada.
                                // Este Label ("NOMBRE", el título fijo)
                                // NO lo tenía — sin ellipsize, el ANCHO
                                // MÍNIMO de un Label es el de su texto
                                // COMPLETO sin recortar, un piso mucho más
                                // alto que el de la fila. Cuando hacía
                                // falta apretar, la cabecera pegaba ese
                                // piso mucho antes que las filas, y todo
                                // lo de la derecha (Modificado/Tipo/
                                // Tamaño) quedaba corrido — la cabecera
                                // "se resistía" a achicarse tanto como
                                // las filas sí podían.
                                //
                                // SIN set_max_width_chars acá (a
                                // propósito, a diferencia de MODIFICADO/
                                // TIPO/TAMAÑO más abajo) — bug real
                                // reportado (con captura): "las columnas
                                // siguen diciendo ...", en CUALQUIER
                                // carpeta. Medido de nuevo: max_width_
                                // chars no solo topa el ancho NATURAL (lo
                                // que dice la doc de GTK) — en la
                                // práctica esta Label quedaba con 9px de
                                // ancho asignado SIEMPRE pase lo que
                                // pase, hexpand no alcanzaba para
                                // ganarle ese tope. Achicar esto de
                                // verdad para la manija de resize ya lo
                                // resuelve el ellipsize solo (la palabra
                                // "NOMBRE" es corta, no hace falta
                                // ponerle un piso más chico todavía).
                                gtk::Label { set_label: crate::i18n::tr("NOMBRE"), set_halign: gtk::Align::Fill, set_xalign: 0.0, set_hexpand: true, set_ellipsize: gtk::pango::EllipsizeMode::End, add_css_class: "dim-label", add_css_class: "col-head-label" },
                                gtk::Image {
                                    #[watch]
                                    set_visible: model.sort_field == SortField::Name,
                                    #[watch]
                                    set_icon_name: Some(if model.sort_ascending { "view-sort-descending-symbolic" } else { "view-sort-ascending-symbolic" }), // pedido real: el ícono estaba al revés en el tema instalado
                                },
                            },
                            connect_clicked[sender] => move |_| sender.input(AppMsg::SetSort(SortField::Name)),
                        },

                        // Las tres manijas de acá (fecha/tipo/tamaño) no
                        // llevan GestureDrag adentro del view! — necesitan
                        // compartir el MISMO Rc<Cell<i32>> "punto de
                        // arranque" entre drag-begin y drag-update, y la
                        // sintaxis de captura de connect_xxx[...] del
                        // macro no deja declarar una variable una vez y
                        // reusarla en dos conexiones distintas del mismo
                        // widget (cada [captura = expr] se evalúa aparte).
                        // Se conectan a mano en init(), después de
                        // view_output!() — ver "Manijas de resize de
                        // columnas" ahí. Sin resaltado al pasar el mouse
                        // (pedido real) — solo el cursor cambia.
                        #[name(resize_date)]
                        gtk::Box {
                            add_css_class: "col-resize-handle",
                            set_width_request: 6,
                            set_cursor_from_name: Some("col-resize"),
                        },
                        #[name(date_header_btn)]
                        gtk::Button {
                            add_css_class: "flat",
                            add_css_class: "column-header-btn",
                            // Bug real reportado ("la info sigue demasiado
                            // a la derecha", confirmado con números reales
                            // vía WAYPOINT_DEBUG_COLUMNS): este botón
                            // medía natural=140 (justo lo pedido) pero
                            // terminaba ASIGNADO a 200px. Causa real: el
                            // Label de adentro tiene hexpand:true (lo
                            // necesita, para que el texto se pegue al
                            // borde con halign Start/End) y GTK PROPAGA
                            // ese hexpand hacia AFUERA por default (un
                            // widget sin hexpand propio explícito hereda
                            // "¿algún hijo lo pide?") — el botón terminaba
                            // compitiendo por espacio extra del Box como
                            // si fuera hexpand él mismo, a pesar de que
                            // set_width_request ya le pedía un ancho
                            // fijo. set_hexpand: false CORTA esa
                            // propagación acá (el Label de adentro puede
                            // seguir pidiendo hexpand sin que se filtre
                            // hacia el padre).
                            set_hexpand: false,
                            #[watch]
                            set_width_request: model.column_widths.get().0,
                            #[wrap(Some)]
                            set_child = &gtk::Box {
                                set_spacing: 4,
                                // ellipsize + max_width_chars — mismo
                                // motivo que en el Label "NOMBRE" (ver
                                // ese comentario grande): sin esto, este
                                // Label no puede achicarse por debajo de
                                // su texto COMPLETO sin recortar, así que
                                // si el ancho pedido (width_request del
                                // botón, o el ícono de orden cuando esta
                                // columna es la activa) alguna vez pide
                                // menos que eso, el botón termina más
                                // ANCHO de lo pedido — desalineando esta
                                // columna (y arrastrando el problema a
                                // las de la derecha) respecto de la fila.
                                gtk::Label {
                                    set_label: crate::i18n::tr("MODIFICADO"), set_halign: gtk::Align::Start, set_hexpand: true,
                                    set_ellipsize: gtk::pango::EllipsizeMode::End, set_max_width_chars: 1,
                                    // Bug real reportado (con captura):
                                    // "las columnas siguen diciendo ...",
                                    // reproducido en CUALQUIER carpeta —
                                    // confirmado con medidas reales que
                                    // esta Label quedaba con 9px de
                                    // ancho asignado SIEMPRE, sin
                                    // importar cuánto espacio le diera
                                    // el botón/columna real: max_width_
                                    // chars acá arriba no solo topa el
                                    // ancho NATURAL (lo que dice la doc
                                    // de GTK) — en la práctica también
                                    // termina topando el ancho asignado
                                    // de VERDAD si nada más le pone un
                                    // piso más alto, hexpand no alcanza
                                    // para ganarle. Mismo arreglo que ya
                                    // usan las filas de verdad (ver
                                    // entry_row.rs, "row-col-date"): un
                                    // width_request explícito que siga
                                    // el ancho real de la columna gana
                                    // por encima de ese tope.
                                    #[watch]
                                    set_width_request: model.column_widths.get().0,
                                    add_css_class: "dim-label", add_css_class: "col-head-label"
                                },
                                gtk::Image {
                                    #[watch]
                                    set_visible: model.sort_field == SortField::Modified,
                                    #[watch]
                                    set_icon_name: Some(if model.sort_ascending { "view-sort-descending-symbolic" } else { "view-sort-ascending-symbolic" }), // pedido real: el ícono estaba al revés en el tema instalado
                                },
                            },
                            connect_clicked[sender] => move |_| sender.input(AppMsg::SetSort(SortField::Modified)),
                        },

                        #[name(resize_kind)]
                        gtk::Box {
                            add_css_class: "col-resize-handle",
                            set_width_request: 6,
                            set_cursor_from_name: Some("col-resize"),
                        },
                        #[name(kind_header_btn)]
                        gtk::Button {
                            add_css_class: "flat",
                            add_css_class: "column-header-btn",
                            // Ver el comentario grande en date_header_btn.
                            set_hexpand: false,
                            #[watch]
                            set_width_request: model.column_widths.get().1,
                            #[wrap(Some)]
                            set_child = &gtk::Box {
                                set_spacing: 4,
                                gtk::Label {
                                    set_label: crate::i18n::tr("TIPO"), set_halign: gtk::Align::Start, set_hexpand: true,
                                    set_ellipsize: gtk::pango::EllipsizeMode::End, set_max_width_chars: 1,
                                    // Ver el comentario grande en el
                                    // Label "MODIFICADO" de acá arriba.
                                    #[watch]
                                    set_width_request: model.column_widths.get().1,
                                    add_css_class: "dim-label", add_css_class: "col-head-label"
                                },
                                gtk::Image {
                                    #[watch]
                                    set_visible: model.sort_field == SortField::Kind,
                                    #[watch]
                                    set_icon_name: Some(if model.sort_ascending { "view-sort-descending-symbolic" } else { "view-sort-ascending-symbolic" }), // pedido real: el ícono estaba al revés en el tema instalado
                                },
                            },
                            connect_clicked[sender] => move |_| sender.input(AppMsg::SetSort(SortField::Kind)),
                        },

                        #[name(resize_size)]
                        gtk::Box {
                            add_css_class: "col-resize-handle",
                            set_width_request: 6,
                            set_cursor_from_name: Some("col-resize"),
                        },
                        #[name(size_header_btn)]
                        gtk::Button {
                            add_css_class: "flat",
                            add_css_class: "column-header-btn",
                            // Ver el comentario grande en date_header_btn.
                            set_hexpand: false,
                            #[watch]
                            set_width_request: model.column_widths.get().2,
                            #[wrap(Some)]
                            set_child = &gtk::Box {
                                set_spacing: 4,
                                gtk::Label {
                                    set_label: crate::i18n::tr("TAMAÑO"), set_halign: gtk::Align::End, set_hexpand: true,
                                    set_ellipsize: gtk::pango::EllipsizeMode::End, set_max_width_chars: 1,
                                    // Ver el comentario grande en el
                                    // Label "MODIFICADO" de acá arriba.
                                    #[watch]
                                    set_width_request: model.column_widths.get().2,
                                    add_css_class: "dim-label", add_css_class: "col-head-label"
                                },
                                gtk::Image {
                                    #[watch]
                                    set_visible: model.sort_field == SortField::Size,
                                    #[watch]
                                    set_icon_name: Some(if model.sort_ascending { "view-sort-descending-symbolic" } else { "view-sort-ascending-symbolic" }), // pedido real: el ícono estaba al revés en el tema instalado
                                },
                            },
                            connect_clicked[sender] => move |_| sender.input(AppMsg::SetSort(SortField::Size)),
                        },
                        // Columna extra elegida en el menú Columnas (sin orden ni cambio de ancho).
                        gtk::Label {
                            set_halign: gtk::Align::Start,
                            set_margin_start: 6,
                            set_ellipsize: gtk::pango::EllipsizeMode::End,
                            set_max_width_chars: 1,
                            set_width_request: vlist::EXTRA_WIDTH,
                            add_css_class: "dim-label",
                            add_css_class: "col-head-label",
                            #[watch]
                            set_visible: model.extra_shown && !model.extra_kind.is_empty(),
                            #[watch]
                            set_label: &i18n::tr_dyn(match model.extra_kind.as_str() {
                                "created" => "CREADO",
                                "permissions" => "PERMISOS",
                                "owner" => "PROPIETARIO",
                                "path" => "RUTA",
                                "dimensions" => "DIMENSIONES",
                                _ => "",
                            }),
                        },
                    },

                    // Lista VIRTUALIZADA (vlist.rs): el ListView se desplaza solo
                    // dentro de su ScrolledWindow y solo arma widgets para las filas
                    // visibles. La envoltura (Box) conserva los gestos del espacio
                    // vacío: deseleccionar, goma elástica, menú de fondo y soltar.
                    #[name(list_overlay)]
                    gtk::Overlay {
                        set_vexpand: true,
                        #[watch]
                        set_visible: model.mode == Mode::Folder && model.view_mode == ViewMode::List,

                        #[wrap(Some)]
                        #[name(list_wrap_box)]
                        // VER `reparent_popover_to_active_view`: los popovers de la
                        // vista de lista se parentan a ESTA Box, nunca al ListView.
                        set_child = &gtk::Box {
                            set_orientation: gtk::Orientation::Vertical,
                            // Clic derecho en el margen lateral o debajo de la última
                            // fila: menú de fondo, con coordenadas en espacio de la lista.
                            add_controller = gtk::GestureClick {
                                set_button: 3,
                                connect_pressed[sender, entry_list = entry_list.clone()] => move |gesture, _, x, y| {
                                    let widget = gesture.widget();
                                    // Dentro de la sección de apps instaladas NO va el
                                    // menú de fondo del listado.
                                    if widget.as_ref().is_some_and(|w| in_installed_apps_section(w)) {
                                        return;
                                    }
                                    let (tx, ty) = widget
                                        .and_then(|w| w.translate_coordinates(&entry_list, x, y))
                                        .unwrap_or((x, y));
                                    sender.input(AppMsg::BackgroundMenuAt(tx, ty));
                                }
                            },
                            // Clic izquierdo en vacío: deseleccionar todo; arrastrar desde
                            // vacío: goma elástica (UN solo GestureDrag para las dos cosas,
                            // dos controladores separados se pisaban). Si el press cae
                            // sobre una fila, una barra de scroll o un botón de la sección
                            // de apps, se deniega para no robarle nada.
                            add_controller = gtk::GestureDrag {
                                set_button: 1,
                                connect_drag_begin[press_on_entry = list_press_on_entry.clone(), band = list_band.clone()] => move |gesture, x, y| {
                                    let Some(widget) = gesture.widget() else { return };
                                    // pick() le pregunta a GTK qué widget hay de verdad bajo el punto.
                                    let picked = widget.pick(x, y, gtk::PickFlags::DEFAULT);
                                    let on_row = picked.as_ref().is_some_and(|w| within_file_row(w));
                                    let on_control = picked.as_ref().is_some_and(|w| w.ancestor(gtk::Button::static_type()).is_some() || w.ancestor(gtk::Scrollbar::static_type()).is_some() || in_installed_apps_section(w));
                                    press_on_entry.set(on_row || on_control);
                                    if press_on_entry.get() {
                                        gesture.set_state(gtk::EventSequenceState::Denied);
                                    } else {
                                        // Espacio vacío de verdad: reclamar la secuencia.
                                        gesture.set_state(gtk::EventSequenceState::Claimed);
                                        band.begin(x, y);
                                    }
                                },
                                connect_drag_update[band = list_band.clone()] => move |_, offset_x, offset_y| {
                                    band.update(offset_x, offset_y);
                                },
                                connect_drag_end[sender, band = list_band.clone(), press_on_entry = list_press_on_entry.clone()] => move |_, offset_x, offset_y| {
                                    band.end();
                                    // SOLO deseleccionar si el press arrancó en espacio vacío:
                                    // GTK emite drag-end(0,0) también cuando la secuencia se corta.
                                    if !press_on_entry.get() && offset_x.abs() < 4.0 && offset_y.abs() < 4.0 {
                                        sender.input(AppMsg::DeselectAll);
                                    }
                                },
                            },

                            // Soltar un archivo en cualquier punto del panel lo mueve a la
                            // carpeta actual (la envoltura cubre el espacio vacío de abajo).
                            add_controller = gtk::DropTarget {
                                set_actions: gtk::gdk::DragAction::MOVE | gtk::gdk::DragAction::COPY,
                                set_types: crate::dnd::drop_types(),
                                connect_drop[sender] => move |target, value, _, _| {
                                    let external = crate::dnd::is_external(value);
                                    let Some(path) = crate::dnd::payload_from_value(value) else { return false };
                                    if dnd::is_tab_payload(&path) {
                                        return false;
                                    }
                                    let s = sender.clone();
                                    crate::dnd::with_choice(target.widget(), external, path, "esta carpeta", move |p| s.input(AppMsg::DroppedFromSplit(p)));
                                    true
                                }
                            },

                            gtk::ScrolledWindow {
                                set_vexpand: true,
                                // Nunca scroll horizontal: la lista cabe siempre en el ancho
                                // disponible, igual que la cabecera.
                                set_hscrollbar_policy: gtk::PolicyType::Never,

                                #[local_ref]
                                entry_list -> gtk::ListView {
                                    // Márgenes a los costados: ahí cae el clic derecho de fondo.
                                    set_margin_start: 32,
                                    set_margin_end: 32,
                                    set_margin_top: 8,
                                    // Doble clic o Enter abren (un clic solo selecciona).
                                    set_single_click_activate: false,
                                    connect_activate[sender] => move |_, pos| {
                                        sender.input(AppMsg::EntryActivatedIndex(pos as i32));
                                    },
                                    // Qué panel está activo en pantalla dividida: "contains-focus"
                                    // es true con el foco en la lista o en cualquier fila.
                                    add_controller = gtk::EventControllerFocus {
                                        connect_enter => move |ctrl| {
                                            if let Some(w) = ctrl.widget() { w.add_css_class("pane-active"); }
                                        },
                                        connect_leave => move |ctrl| {
                                            if let Some(w) = ctrl.widget() { w.remove_css_class("pane-active"); }
                                        },
                                    },
                                    // Autocompletado por letra (GtkListView no lo trae). Solo
                                    // letras/dígitos sin Ctrl/Alt; el Espacio queda para la vista previa.
                                    add_controller = gtk::EventControllerKey {
                                        connect_key_pressed[sender] => move |_, key, _, state| {
                                            use gtk::gdk::ModifierType;
                                            if state.intersects(ModifierType::CONTROL_MASK | ModifierType::ALT_MASK) {
                                                return gtk::glib::Propagation::Proceed;
                                            }
                                            match key.to_unicode() {
                                                Some(' ') => gtk::glib::Propagation::Proceed,
                                                Some(ch) if !ch.is_control() => {
                                                    sender.input(AppMsg::TypeAhead(ch));
                                                    gtk::glib::Propagation::Stop
                                                }
                                                _ => gtk::glib::Propagation::Proceed,
                                            }
                                        }
                                    },
                                },
                            },
                        },
                        // Rectángulo de la goma elástica — posicionado a mano desde el
                        // GestureDrag de arriba, invisible el resto del tiempo.
                        #[name(rubber_band)]
                        add_overlay = &gtk::Box {
                            add_css_class: "rubber-band",
                            set_halign: gtk::Align::Start,
                            set_valign: gtk::Align::Start,
                            set_visible: false,
                            set_can_target: false,
                        },
                        // Estado vacío con ícono. set_can_target: false para que el clic
                        // le siga llegando al fondo (deseleccionar/menú de fondo).
                        add_overlay = &gtk::Box {
                            set_orientation: gtk::Orientation::Vertical,
                            set_spacing: 12,
                            set_halign: gtk::Align::Center,
                            set_valign: gtk::Align::Center,
                            set_can_target: false,
                            #[watch]
                            set_visible: model.mode == Mode::Folder && model.view_mode == ViewMode::List && model.groups.is_empty(),

                            gtk::Image {
                                set_icon_name: Some("folder-open-symbolic"),
                                set_pixel_size: 64,
                                add_css_class: "dim-label",
                            },
                            gtk::Label {
                                set_label: crate::i18n::tr("Esta carpeta está vacía"),
                                add_css_class: "dim-label",
                            },
                        },
                    },

                    // Grilla VIRTUALIZADA (vlist.rs, GtkGridView): mismo esquema que la
                    // lista (ver el comentario de arriba). La sección de apps instaladas
                    // no puede ser una celda más de la grilla, así que va en un panel
                    // propio debajo (con tope de alto y scroll propio).
                    #[name(grid_overlay)]
                    gtk::Overlay {
                        set_vexpand: true,
                        #[watch]
                        set_visible: model.mode == Mode::Folder && model.view_mode == ViewMode::Grid,

                        #[wrap(Some)]
                        #[name(grid_wrap_box)]
                        // VER `reparent_popover_to_active_view`: los popovers de la vista
                        // de grilla se parentan a ESTA Box, nunca al GridView.
                        set_child = &gtk::Box {
                            set_orientation: gtk::Orientation::Vertical,
                            add_controller = gtk::GestureClick {
                                set_button: 3,
                                connect_pressed[sender, grid_widget = grid_widget.clone()] => move |gesture, _, x, y| {
                                    let widget = gesture.widget();
                                    // La sección de apps instaladas no abre el menú de fondo.
                                    if widget.as_ref().is_some_and(|w| in_installed_apps_section(w)) {
                                        return;
                                    }
                                    let (tx, ty) = widget
                                        .and_then(|w| w.translate_coordinates(&grid_widget, x, y))
                                        .unwrap_or((x, y));
                                    sender.input(AppMsg::BackgroundMenuAt(tx, ty));
                                }
                            },
                            // Clic en vacío: deseleccionar; arrastrar desde vacío: goma
                            // elástica (misma lógica que la lista; acá se eligen las celdas
                            // cuyo rectángulo toca el área). La goma NATIVA del GridView está
                            // apagada: arranca a los 8 px y le gana a un arrastre rápido.
                            add_controller = gtk::GestureDrag {
                                set_button: 1,
                                connect_drag_begin[press_on_entry = grid_press_on_entry.clone(), band = grid_band.clone()] => move |gesture, x, y| {
                                    let Some(widget) = gesture.widget() else { return };
                                    let picked = widget.pick(x, y, gtk::PickFlags::DEFAULT);
                                    let on_cell = picked.as_ref().is_some_and(|w| within_grid_cell(w));
                                    let on_control = picked.as_ref().is_some_and(|w| w.ancestor(gtk::Button::static_type()).is_some() || w.ancestor(gtk::Scrollbar::static_type()).is_some() || in_installed_apps_section(w));
                                    press_on_entry.set(on_cell || on_control);
                                    if press_on_entry.get() {
                                        gesture.set_state(gtk::EventSequenceState::Denied);
                                    } else {
                                        gesture.set_state(gtk::EventSequenceState::Claimed);
                                        band.begin(x, y);
                                    }
                                },
                                connect_drag_update[band = grid_band.clone()] => move |_, offset_x, offset_y| {
                                    band.update(offset_x, offset_y);
                                },
                                connect_drag_end[sender, band = grid_band.clone(), press_on_entry = grid_press_on_entry.clone()] => move |_, offset_x, offset_y| {
                                    band.end();
                                    // SOLO deseleccionar si el press arrancó en espacio vacío
                                    // (GTK emite drag-end(0,0) también al cortarse la secuencia).
                                    if !press_on_entry.get() && offset_x.abs() < 4.0 && offset_y.abs() < 4.0 {
                                        sender.input(AppMsg::DeselectAll);
                                    }
                                },
                            },

                            // Soltar un archivo en cualquier punto del panel lo mueve a la
                            // carpeta actual.
                            add_controller = gtk::DropTarget {
                                set_actions: gtk::gdk::DragAction::MOVE | gtk::gdk::DragAction::COPY,
                                set_types: crate::dnd::drop_types(),
                                connect_drop[sender] => move |target, value, _, _| {
                                    let external = crate::dnd::is_external(value);
                                    let Some(path) = crate::dnd::payload_from_value(value) else { return false };
                                    if dnd::is_tab_payload(&path) {
                                        return false;
                                    }
                                    let s = sender.clone();
                                    crate::dnd::with_choice(target.widget(), external, path, "esta carpeta", move |p| s.input(AppMsg::DroppedFromSplit(p)));
                                    true
                                }
                            },

                            // Dos formas de mostrar la grilla (ver show_grid_apps_panel): normal,
                            // virtualizada dentro de su propio ScrolledWindow; o, cuando hay
                            // "Apps y juegos instalados" (vista simple en Descargas), la grilla
                            // se muda a un ScrolledWindow que la comparte con las apps de abajo
                            // y todo se desplaza junto (sin virtualizar, como antes).
                            gtk::Box {
                                set_orientation: gtk::Orientation::Vertical,
                                set_vexpand: true,
                                    #[name(grid_scroller_plain)]
                                    gtk::ScrolledWindow {
                                        set_vexpand: true,
                                        set_hscrollbar_policy: gtk::PolicyType::Never,

                                        #[local_ref]
                                        grid_widget -> gtk::GridView {
                                            set_margin_start: GRID_MARGIN_SIDES,
                                            set_margin_end: GRID_MARGIN_SIDES,
                                            set_margin_top: 12,
                                            set_margin_bottom: 16,
                                            // Doble clic o Enter abren.
                                            set_single_click_activate: false,
                                            connect_activate[sender] => move |_, pos| {
                                                sender.input(AppMsg::EntryActivatedIndex(pos as i32));
                                            },
                                            // Indicador de panel activo (ver el de la lista).
                                            add_controller = gtk::EventControllerFocus {
                                                connect_enter => move |ctrl| {
                                                    if let Some(w) = ctrl.widget() { w.add_css_class("pane-active"); }
                                                },
                                                connect_leave => move |ctrl| {
                                                    if let Some(w) = ctrl.widget() { w.remove_css_class("pane-active"); }
                                                },
                                            },
                                            // Autocompletado por letra (ver el de la lista).
                                            add_controller = gtk::EventControllerKey {
                                                connect_key_pressed[sender] => move |_, key, _, state| {
                                                    use gtk::gdk::ModifierType;
                                                    if state.intersects(ModifierType::CONTROL_MASK | ModifierType::ALT_MASK) {
                                                        return gtk::glib::Propagation::Proceed;
                                                    }
                                                    match key.to_unicode() {
                                                        Some(' ') => gtk::glib::Propagation::Proceed,
                                                        Some(ch) if !ch.is_control() => {
                                                            sender.input(AppMsg::TypeAhead(ch));
                                                            gtk::glib::Propagation::Stop
                                                        }
                                                        _ => gtk::glib::Propagation::Proceed,
                                                    }
                                                }
                                            },
                                        },
                                    },

                                #[name(grid_scroller_apps)]
                                gtk::ScrolledWindow {
                                    set_vexpand: true,
                                    set_hscrollbar_policy: gtk::PolicyType::External,
                                    set_visible: false,

                                    #[name(grid_apps_box)]
                                    gtk::Box {
                                        set_orientation: gtk::Orientation::Vertical,

                                        #[name(installed_apps_host_grid)]
                                        gtk::Box {
                                            set_orientation: gtk::Orientation::Vertical,
                                        }
                                    }
                                },
                            },
                        },
                        #[name(rubber_band_grid)]
                        add_overlay = &gtk::Box {
                            add_css_class: "rubber-band",
                            set_halign: gtk::Align::Start,
                            set_valign: gtk::Align::Start,
                            set_visible: false,
                            set_can_target: false,
                        },
                        // Mismo estado vacío que la vista de lista (A7).
                        add_overlay = &gtk::Box {
                            set_orientation: gtk::Orientation::Vertical,
                            set_spacing: 12,
                            set_halign: gtk::Align::Center,
                            set_valign: gtk::Align::Center,
                            set_can_target: false,
                            #[watch]
                            set_visible: model.mode == Mode::Folder && model.view_mode == ViewMode::Grid && model.groups.is_empty(),

                            gtk::Image {
                                set_icon_name: Some("folder-open-symbolic"),
                                set_pixel_size: 64,
                                add_css_class: "dim-label",
                            },
                            gtk::Label {
                                set_label: crate::i18n::tr("Esta carpeta está vacía"),
                                add_css_class: "dim-label",
                            },
                        },
                    },

                    // Papelera — mismas columnas que las pestañas normales
                    // (pedido real: "ponle las columnas que tienen las
                    // demás pestañas") + márgenes laterales para poder
                    // clickear a los lados y deseleccionar. Cabecera sin
                    // orden ni resize (la papelera usa los mismos anchos
                    // compartidos, pero no ordena por columna).
                    gtk::Box {
                        set_orientation: gtk::Orientation::Vertical,
                        #[watch]
                        set_visible: model.mode == Mode::Trash,

                        gtk::Box {
                            set_orientation: gtk::Orientation::Horizontal,
                            add_css_class: "toolbar-bar",
                            set_margin_bottom: 4,

                            gtk::Box { set_width_request: 20 },
                            gtk::Box { set_width_request: 10 },
                            gtk::Label { set_label: crate::i18n::tr("NOMBRE"), set_halign: gtk::Align::Start, set_hexpand: true, set_ellipsize: gtk::pango::EllipsizeMode::End, add_css_class: "dim-label", add_css_class: "col-head-label" },
                            gtk::Box { set_width_request: 6 },
                            gtk::Label {
                                set_label: crate::i18n::tr("MODIFICADO"), set_halign: gtk::Align::Start, set_ellipsize: gtk::pango::EllipsizeMode::End, set_max_width_chars: 1,
                                #[watch]
                                set_width_request: model.column_widths.get().0,
                                add_css_class: "dim-label", add_css_class: "col-head-label",
                            },
                            gtk::Box { set_width_request: 6 },
                            gtk::Label {
                                set_label: crate::i18n::tr("TIPO"), set_halign: gtk::Align::Start, set_ellipsize: gtk::pango::EllipsizeMode::End, set_max_width_chars: 1,
                                #[watch]
                                set_width_request: model.column_widths.get().1,
                                add_css_class: "dim-label", add_css_class: "col-head-label",
                            },
                            gtk::Box { set_width_request: 6 },
                            gtk::Label {
                                set_label: crate::i18n::tr("TAMAÑO"), set_halign: gtk::Align::End, set_ellipsize: gtk::pango::EllipsizeMode::End, set_max_width_chars: 1,
                                #[watch]
                                set_width_request: model.column_widths.get().2,
                                add_css_class: "dim-label", add_css_class: "col-head-label",
                            },
                            gtk::Box { set_width_request: 6 },
                            gtk::Box { set_width_request: 30 },
                        },

                        gtk::ScrolledWindow {
                            set_vexpand: true,

                            #[local_ref]
                            trash_list -> gtk::ListBox {
                                set_selection_mode: gtk::SelectionMode::Multiple,
                                // Aire a los costados — "clic a los lados
                                // para deseleccionar" (pedido real). El
                                // clic en el fondo lo resuelve el
                                // GestureClick de más abajo.
                                set_margin_start: 16,
                                set_margin_end: 16,
                                set_margin_top: 8,
                                set_margin_bottom: 8,

                                add_controller = gtk::GestureClick {
                                    set_button: 1,
                                    connect_pressed[sender] => move |gesture, _, _x, y| {
                                        // Solo si el clic cayó en el FONDO
                                        // (ninguna fila debajo del punto).
                                        let Some(list) = gesture.widget().and_then(|w| w.downcast::<gtk::ListBox>().ok()) else { return };
                                        if list.row_at_y(y as i32).is_none() {
                                            list.unselect_all();
                                            sender.input(AppMsg::TrashSelectionChanged);
                                        }
                                    },
                                },
                            }
                        },
                    }
                    }, // cierra el Box de start_child

                    // Sin end_child (None) cuando split_view está apagado
                    // — así el Paned queda sin partir nada, ancho completo
                    // para el panel principal (nada de una manija de
                    // resize fantasma ocupando espacio de más).
                    #[watch]
                    set_end_child: if model.split_view { Some(model.split_pane.widget()) } else { None },
                    // Habilita el CSS de arriba (.split-active
                    // .pane-active) SOLO durante pantalla dividida — ver
                    // el comentario grande junto a esa regla.
                    #[watch]
                    set_css_classes: if model.split_view { &["split-active"] } else { &[] },
                    }, // cierra content_paned
                    gtk::Revealer {
                        set_transition_type: gtk::RevealerTransitionType::SlideLeft,
                        set_transition_duration: 110,
                        #[watch]
                        set_reveal_child: model.info_visible,
                        #[wrap(Some)]
                        set_child = &gtk::Box {
                            add_css_class: "info-panel-host",
                            append: &model.info_panel.root,
                        },
                    },
                    }, // cierra el Box del contenido + panel de información
                }, // cierra el Paned sidebar/contenido (ver comentario grande más arriba)

                    // Barra de estado — pedido real: "abajo donde dice
                    // 'N elementos', di la cantidad de archivos, de
                    // carpetas y el tamaño completo de la carpeta". Ancho
                    // completo (afuera de content_paned, no adentro del
                    // panel principal) para que se vea igual con o sin
                    // pantalla dividida prendida. El tamaño suma solo los
                    // ARCHIVOS visibles en esta carpeta, sin bajar
                    // recursivo a lo que haya adentro de cada subcarpeta
                    // (eso es trabajo del analizador de espacio en disco
                    // aparte — una barra de estado tiene que responder al
                    // toque, no quedarse calculando).
                    // Barra propia (papel + línea divisoria arriba, de
                    // punta a punta) en vez de solo texto flotando sobre
                    // el fondo — pedido real, con captura, comparando
                    // contra la maqueta (mw-statusbar: dos mitades,
                    // conteo general a la izquierda y selección actual a
                    // la derecha — esto último no existía antes acá).
                    // Entra/sale deslizándose, no de golpe.
                    gtk::Revealer {
                        set_transition_type: gtk::RevealerTransitionType::SlideUp,
                        set_transition_duration: 110,
                        #[watch]
                        set_reveal_child: model.op_progress.is_some(),
                        #[wrap(Some)]
                        set_child = &gtk::Box {
                            set_orientation: gtk::Orientation::Horizontal,
                            set_spacing: 10,
                            add_css_class: "statusbar",

                            gtk::Label {
                                #[watch]
                                set_label: &i18n::tr_dyn(&model.progress_text()),
                                add_css_class: "tabular-data",
                                set_halign: gtk::Align::Start,
                                set_ellipsize: gtk::pango::EllipsizeMode::Middle,
                                set_width_chars: 28,
                                set_max_width_chars: 90,
                            },
                            gtk::ProgressBar {
                                set_hexpand: true,
                                set_valign: gtk::Align::Center,
                                #[watch]
                                set_fraction: model.op_progress.as_ref().map(|p| p.fraction()).unwrap_or(0.0),
                            },
                            gtk::Button {
                                set_label: crate::i18n::tr("Cancelar"),
                                add_css_class: "flat",
                                connect_clicked[sender] => move |_| sender.input(AppMsg::CancelOperation),
                            },
                        },
                    },
                    gtk::Box {
                        set_orientation: gtk::Orientation::Horizontal,
                        add_css_class: "statusbar",
                        // Pedido real (2ª vuelta): "en la papelera, deja la
                        // barra inferior que da info" — antes se escondía
                        // entera en modo Papelera; status_text()/
                        // selection_status_text() ya saben responder para
                        // ese modo, así que la barra queda SIEMPRE visible.
                        set_visible: true,

                        gtk::Label {
                            #[watch]
                            set_label: &i18n::tr_dyn(&model.status_text()),
                            add_css_class: "tabular-data",
                            set_halign: gtk::Align::Start,
                            set_hexpand: true,
                            set_ellipsize: gtk::pango::EllipsizeMode::End,
                        },
                        gtk::Label {
                            #[watch]
                            set_label: &i18n::tr_dyn(&model.selection_status_text()),
                            add_css_class: "tabular-data",
                            set_halign: gtk::Align::End,
                            set_ellipsize: gtk::pango::EllipsizeMode::Start,
                        },
                    },
                } // cierra el Box vertical de más afuera (barra de herramientas / Paned sidebar+contenido / barra de estado)
        }
    }

    fn init(init_path: Self::Init, root: Self::Root, sender: ComponentSender<Self>) -> ComponentParts<Self> {
        startup_mark("init: inicio");
        preferences::apply_theme(&preferences::load().theme);
        startup_mark("init: tema aplicado");
        app_icon::install_taskbar_icon_best_effort();
        root.set_icon_name(Some("waypoint-explorer"));
        // CSS propio — la medallita de "archivos agrupados" (ver
        // entry_row.rs/grid_entry_row.rs) más un repaso de estilo real
        // (pedido: "se ve demasiado del sistema, estilizala"): la barra de
        // título propia sin la sombra/degradé por defecto de GtkHeaderBar,
        // y las pestañas como "pastillas" redondeadas de verdad en vez de
        // depender de .linked (que highlighteaba mal el borde izquierdo de
        // la primera pestaña — bug real reportado: "se corta la caja a la
        // izquierda"). Todo con colores con nombre que ya trae GTK4
        // (@waypoint_accent, etc) — se adapta solo a cualquier tema/paleta
        // activa, no son colores fijos a mano.
        // El CSS es de toda la app: con varias ventanas en el proceso se instala una sola vez.
        thread_local! { static CSS_INSTALLED: Cell<bool> = const { Cell::new(false) }; }
        let css_first = !CSS_INSTALLED.with(|c| c.replace(true));
        let css = gtk::CssProvider::new();
        let gtk_settings = gtk::Settings::default();
        let is_dark_now = gtk_settings.as_ref().is_some_and(|s| s.is_gtk_application_prefer_dark_theme());
        if css_first {
            css.load_from_data(&full_css(is_dark_now));
            if let Some(display) = gtk::gdk::Display::default() {
                gtk::style_context_add_provider_for_display(&display, &css, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION);
            }
        }
        preferences::apply_highlight_style(&preferences::load().highlight_style);
        // Recargar la paleta propia (@waypoint_bg/paper/hair, ver
        // theme_prefix) cada vez que cambia claro/oscuro EN VIVO — tanto
        // por el selector de Apariencia de la app (preferences::apply_theme
        // toca esta misma propiedad de GtkSettings) como por KDE cambiando
        // el esquema de color del sistema mientras la app ya está abierta
        // (con "Sistema" elegido en Apariencia). Sin esto, la primera carga
        // quedaba bien pero un cambio de tema en caliente dejaba las
        // superficies propias (headerbar/sidebar/toolbar) con la paleta
        // vieja, mientras el resto de la ventana (chrome nativo, texto) sí
        // saltaba al nuevo esquema — dos paletas mezcladas a la vez.
        if let (Some(settings), true) = (gtk_settings, css_first) {
            let css_live = css.clone();
            settings.connect_notify_local(Some("gtk-application-prefer-dark-theme"), move |s, _| {
                css_live.load_from_data(&full_css(s.is_gtk_application_prefer_dark_theme()));
            });
        }
        let dirs = waypoint_core::user_dirs::get_user_dirs();
        let home = dirs.home.clone();
        let startup_prefs = preferences::load();
        format::set_date_format(&startup_prefs.date_format);
        vlist::set_compact(startup_prefs.compact_grid);
        vlist::set_extra(&startup_prefs.extra_column, !startup_prefs.extra_column.is_empty());
        // Vaciado automático de la papelera por antigüedad (en segundo plano).
        if startup_prefs.trash_auto_empty_days > 0 {
            let days = startup_prefs.trash_auto_empty_days;
            std::thread::spawn(move || {
                if let Ok(n) = fs_ops::purge_trash_older_than(days) {
                    if n > 0 {
                        eprintln!("waypoint: papelera: {n} ítems con más de {days} días eliminados");
                    }
                }
            });
        }
        // Pedido real (revisión de comodidad): "el tamaño de la ventana
        // no se recuerda al reiniciar" — set_default_width/height en el
        // view! de abajo son solo el valor de la PRIMERA vez que se
        // arranca sin ningún prefs.json todavía; achicando/agrandando
        // acá antes de mostrar la ventana no se nota ningún salto
        // visual. Maximizado se aplica recién al final de init() (ver
        // root.maximize() más abajo) — se necesita que la ventana ya
        // tenga su tamaño puesto primero.
        root.set_default_size(startup_prefs.window_width.max(400), startup_prefs.window_height.max(300));
        let startup_maximized = startup_prefs.window_maximized;
        let busy_flag: Rc<Cell<bool>> = Rc::new(Cell::new(false));
        // Carpeta real donde arranca ESTA ventana — si vino un argumento
        // de línea de comandos válido, esa; si no, la carpeta elegida en
        // Preferencias (pedido real: "permite en config elegir en qué
        // carpeta uno quiere que se abra el explorador de
        // predeterminado") si existe todavía; si tampoco, Inicio.
        let preferred_startup = Some(startup_prefs.startup_folder.clone())
            .filter(|p| !p.is_empty() && std::path::Path::new(p).is_dir());
        // Pedido real (revisión de comodidad): "las pestañas abiertas no
        // se restauran entre sesiones" — antes solo volvía startup_folder
        // (una sola carpeta fija), perdiendo el set real de pestañas que
        // el usuario tenía. Si vino un argumento de línea de comandos
        // puntual (init_path — abrir ESTA carpeta desde "Abrir con..." o
        // Meta+E), eso manda solo: abrir una carpeta puntual no debería
        // arrastrar de vuelta un set de pestañas viejo. Las rutas
        // guardadas que ya no existen se descartan en silencio (mismo
        // criterio "mejor esfuerzo" del resto de la app) — si eso deja
        // la lista vacía, cae al mismo fallback preferred_startup/Inicio
        // de siempre.
        let remote_start = init_path.clone().filter(|p| fs_ops::is_remote_uri(p));
        let restored_tabs: Vec<String> = if init_path.is_none() && startup_prefs.restore_tabs {
            startup_prefs.open_tabs.iter().filter(|p| p.as_str() == "Papelera" || std::path::Path::new(p).is_dir()).cloned().collect()
        } else {
            Vec::new()
        };
        let initial_tabs: Vec<TabState> = if restored_tabs.is_empty() {
            let single = init_path
                .filter(|p| p == "Papelera" || std::path::Path::new(p).is_dir())
                .or(preferred_startup)
                .unwrap_or_else(|| home.clone());
            vec![TabState { path: single, back: Vec::new(), forward: Vec::new() }]
        } else {
            restored_tabs.iter().map(|p| TabState { path: p.clone(), back: Vec::new(), forward: Vec::new() }).collect()
        };
        let initial_active_tab = startup_prefs.active_tab_index.min(initial_tabs.len() - 1);
        let start_path = initial_tabs[initial_active_tab].path.clone();

        let open_tabs_snapshot: Rc<RefCell<(Vec<String>, usize)>> = Rc::new(RefCell::new((initial_tabs.iter().map(|t| t.path.clone()).collect(), initial_active_tab)));

        // Guarda tamaño/maximizado y las pestañas abiertas al cerrar — no
        // en cada resize/navegación (no hace falta persistir a mitad de
        // un arrastre de esquina, y open_tabs_snapshot ya se mantiene al
        // día solo — ver el final de load()). El resto de las
        // preferencias (orden, columnas, zoom, vista) ya se guardan solas
        // apenas cambian (ver ToggleColModified/SetSort/ZoomSettled/
        // SetViewMode más abajo), así que leer de nuevo acá y solo pisar
        // estos campos no pierde nada de lo que se haya tocado durante la
        // sesión.
        {
            let root_for_close = root.clone();
            let busy_flag = busy_flag.clone();
            let open_tabs_snapshot = open_tabs_snapshot.clone();
            // force_close: se prende justo antes de pedir el cierre de
            // vuelta desde el botón "Salir igual" del diálogo de abajo —
            // sin esto, ese segundo close() volvería a entrar acá con
            // busy_flag todavía en true y mostraría el mismo diálogo de
            // nuevo en bucle.
            let force_close: Rc<Cell<bool>> = Rc::new(Cell::new(false));
            let fade_out_started: Rc<Cell<bool>> = Rc::new(Cell::new(false));
            root.connect_close_request(move |_| {
                // Pedido real (revisión de comodidad): "cerrar la
                // ventana a mitad de una copia la mata en silencio,
                // dejando una copia a medias" — sin este chequeo, la
                // única señal de que algo seguía corriendo era la barra
                // de estado (ver busy_label/status_text), que nadie mira
                // al apretar la X.
                if busy_flag.get() && !force_close.get() {
                    let root2 = root_for_close.clone();
                    let force_close2 = force_close.clone();
                    dialogs::confirm(
                        &root_for_close,
                        "Operación en curso",
                        "Todavía se está copiando o moviendo algo. Si salís ahora, podría quedar a medias.\n\n¿Salir igual?",
                        "Salir igual",
                        true,
                        move || {
                            force_close2.set(true);
                            root2.close();
                        },
                    );
                    return gtk::glib::Propagation::Stop;
                }
                let mut p = preferences::load();
                let (w, h) = (root_for_close.default_width(), root_for_close.default_height());
                p.window_maximized = root_for_close.is_maximized();
                if !p.window_maximized && w > 0 && h > 0 {
                    p.window_width = w;
                    p.window_height = h;
                }
                let (tabs, active) = open_tabs_snapshot.borrow().clone();
                p.open_tabs = tabs;
                p.active_tab_index = active;
                preferences::save(&p);
                // Se desvanece antes de cerrar de verdad (el segundo close() ya pasa de largo).
                if !fade_out_started.replace(true) {
                    let root_again = root_for_close.clone();
                    Self::fade_window(&root_for_close, 1.0, 0.0, 110, move || root_again.close());
                    return gtk::glib::Propagation::Stop;
                }
                gtk::glib::Propagation::Proceed
            });
        }

        let sidebar = SidebarModel::builder()
            .launch(dirs)
            .forward(sender.input_sender(), |out| match out {
                SidebarOutput::Navigate(p) => AppMsg::Navigate(p),
                SidebarOutput::OpenTrash => AppMsg::OpenTrash,
                SidebarOutput::FilesMoved => AppMsg::Refresh,
                SidebarOutput::DropFailed(e) => AppMsg::DropMoveDone(Err(e)),
                SidebarOutput::Error(e) => AppMsg::ServiceFailed(e),
                SidebarOutput::ConnectServer => AppMsg::ConnectServer,
            });

        // .forward (no .detach) en las dos — necesario para que soltar un
        // archivo arrastrado ENCIMA de una fila-carpeta (ver el
        // DropTarget nuevo en entry_row.rs/grid_entry_row.rs) refresque
        // el listado después de moverlo de verdad.
        // Lista principal virtualizada (vlist.rs).
        let column_widths: ColumnWidths = Rc::new(Cell::new((uiscale::px(140), uiscale::px(110), uiscale::px(80))));
        let column_visible: std::rc::Rc<std::cell::Cell<(bool, bool, bool)>> = Rc::new(Cell::new((startup_prefs.col_modified_visible, startup_prefs.col_kind_visible, startup_prefs.col_size_visible)));
        let date_size_group = gtk::SizeGroup::new(gtk::SizeGroupMode::Horizontal);
        let kind_size_group = gtk::SizeGroup::new(gtk::SizeGroupMode::Horizontal);
        let size_size_group = gtk::SizeGroup::new(gtk::SizeGroupMode::Horizontal);
        let grid_list = {
            let s_ctx = sender.clone();
            let s_out = sender.input_sender().clone();
            vlist::FileList::new(
                vlist::ListContext {
                    column_widths: column_widths.clone(),
                    column_visible: column_visible.clone(),
                    date_group: gtk::SizeGroup::new(gtk::SizeGroupMode::Horizontal),
                    kind_group: gtk::SizeGroup::new(gtk::SizeGroupMode::Horizontal),
                    size_group: gtk::SizeGroup::new(gtk::SizeGroupMode::Horizontal),
                    on_context: Rc::new(move |pos, x, y| s_ctx.input(AppMsg::ContextMenuAt(pos as i32, x, y))),
                    on_output: std::sync::Arc::new(move |out| {
                        let _ = s_out.send(match out {
                            vlist::RowOutput::Refresh => AppMsg::Refresh,
                            vlist::RowOutput::OpenFolder(p) => AppMsg::Navigate(p),
                            vlist::RowOutput::Error(e) => AppMsg::DropMoveDone(Err(e)),
                        });
                    }),
                },
                48,
                vlist::Kind::Grid,
            )
        };
        let list_widget = {
            let s_ctx = sender.clone();
            let s_out = sender.input_sender().clone();
            vlist::FileList::new(
                vlist::ListContext {
                    column_widths: column_widths.clone(),
                    column_visible: column_visible.clone(),
                    date_group: date_size_group.clone(),
                    kind_group: kind_size_group.clone(),
                    size_group: size_size_group.clone(),
                    on_context: Rc::new(move |pos, x, y| s_ctx.input(AppMsg::ContextMenuAt(pos as i32, x, y))),
                    on_output: std::sync::Arc::new(move |out| {
                        let _ = s_out.send(match out {
                            vlist::RowOutput::Refresh => AppMsg::Refresh,
                            vlist::RowOutput::OpenFolder(p) => AppMsg::Navigate(p),
                            vlist::RowOutput::Error(e) => AppMsg::DropMoveDone(Err(e)),
                        });
                    }),
                },
                20,
                vlist::Kind::List,
            )
        };
        let trash_entries: FactoryVecDeque<TrashRow> = FactoryVecDeque::builder()
            .launch(gtk::ListBox::new())
            .forward(sender.input_sender(), |out| match out {
                TrashRowOutput::Restore(entry) => AppMsg::RestoreTrashItem(entry),
                TrashRowOutput::SelectionChanged => AppMsg::TrashSelectionChanged,
            });
        let context_popover = gtk::Popover::new();
        context_popover.set_has_arrow(true);
        let open_with_popover = gtk::Popover::new();
        open_with_popover.set_has_arrow(true);
        let background_popover = gtk::Popover::new();

        // Vista simple compartida — el panel dividido aplica el mismo
        // filtro de ruido que el principal (ver split_pane.rs).
        let split_pane_controller = SplitPaneModel::builder().launch(home.clone()).detach();
        split_pane_controller.emit(split_pane::SplitPaneMsg::SetSimpleMode(startup_prefs.simple_mode));
        split_pane_controller.emit(split_pane::SplitPaneMsg::SetViewGrid(startup_prefs.view_mode == "grid"));
        // Puente del desarme de la goma nativa de la grilla (ver el
        // EventControllerLegacy `mode_defuser` más abajo): rutas
        // seleccionadas al momento del press, re-seleccionadas por la
        // celda/el arrastre propio después del pase a SINGLE.
        // Estado del ciclo F2 del renombrado — Rc compartido entre el
        // controlador de teclado del Entry (init) y start_rename.
        let rename_sel_state: std::rc::Rc<std::cell::Cell<u8>> = std::rc::Rc::new(std::cell::Cell::new(0));
        let rename_hidden_label: std::rc::Rc<std::cell::RefCell<Option<gtk::Widget>>> = std::rc::Rc::new(std::cell::RefCell::new(None));

        let mut model = AppModel {
            sidebar,
            current_path: start_path.clone(),
            error: None,
            theme_pref: startup_prefs.theme,
            winbtn_pref: startup_prefs.window_buttons,
            back: Vec::new(),
            forward: Vec::new(),
            tabs: initial_tabs,
            closed_tabs: Vec::new(),
            active_tab: initial_active_tab,
            tab_bar_host: gtk::Box::new(gtk::Orientation::Horizontal, 2),
            tab_close_hint: Cell::new(None),
            tab_indicator: gtk::Box::new(gtk::Orientation::Horizontal, 0), // placeholder, se reemplaza tras view_output!()
            tab_ind_pos: Rc::new(Cell::new((f64::NAN, 0.0))),
            tab_ind_gen: Rc::new(Cell::new(0)),
            breadcrumb_host: gtk::Box::new(gtk::Orientation::Horizontal, 2), // placeholder — reemplazado abajo, ver comentario cerca de view_output!()
            path_entry_widget: gtk::Entry::new(), // placeholder — reemplazado abajo, ver comentario cerca de view_output!()
            search_entry_widget: gtk::SearchEntry::new(), // ídem
            path_edit_mode: false,
            context_popover,
            back_menu: gtk::Popover::new(),
            fwd_menu: gtk::Popover::new(),
            context_idx: None,
            secondary_menu_host: gtk::Box::new(gtk::Orientation::Vertical, 2),
            context_new_tab_btn: gtk::Button::new(), // placeholder — reemplazado abajo, ver comentario cerca de new_tab_btn
            context_reveal_btn: gtk::Button::new(), // placeholder — reemplazado abajo, ver reveal_btn
            context_compare_btn: gtk::Button::new(),
            context_optional: Vec::new(),
            context_extract_btn: gtk::Button::new(), // placeholder — reemplazado abajo, ver extract_btn
            service_host: gtk::Box::new(gtk::Orientation::Vertical, 2),
            bg_service_host: gtk::Box::new(gtk::Orientation::Vertical, 2),
            open_with_popover,
            background_popover,
            context_pos: (0.0, 0.0),
            background_pos: (0.0, 0.0),
            list_widget,
            grid_list,
            // Pedido real: recordar vista simple/ocultos/lista-o-grilla
            // entre sesiones — antes siempre arrancaba en los defaults
            // (ViewMode::List, false, false) sin importar qué había
            // dejado el usuario la vez anterior.
            view_mode: if std::env::var("WAYPOINT_DEBUG_GRID").is_ok() {
                ViewMode::Grid // debug: forzar grilla para medir columnas
            } else if startup_prefs.view_mode == "grid" { ViewMode::Grid } else { ViewMode::List },
            groups: Vec::new(),
            load_flat_entries: Vec::new(),
            notice: None,
            busy_label: None,
            busy_flag,
            open_tabs_snapshot,
            notice_gen: std::rc::Rc::new(std::cell::Cell::new(0)),
            recursive_total_size: None,
            split_pane: split_pane_controller,
            split_view: false,
            mode: Mode::Folder,
            trash_entries,
            window: root.clone(),
            headerbar: gtk::Box::new(gtk::Orientation::Horizontal, 0), // placeholder — reemplazado abajo, ver comentario cerca de view_output!()
            show_hidden: startup_prefs.show_hidden,
            simple_mode: startup_prefs.simple_mode,
            show_installed_apps: startup_prefs.show_installed_apps,
            two_rows: startup_prefs.two_row_layout,
            command_bar: commandbar::CommandBar::new(&sender),
            command_bar_hidden: startup_prefs.command_bar_hidden.clone(),
            sel_count: 0,
            sel_extractable: false,
            downloads_dir: waypoint_core::user_dirs::get_user_dirs().download,
            installed_apps_host: gtk::Box::new(gtk::Orientation::Vertical, 0),
            installed_apps_host_grid: gtk::Box::new(gtk::Orientation::Vertical, 0),
            installed_apps_gen: 0,
            installed_apps_for: None,
            clipboard: None,
            undo_stack: Vec::new(),
            info_panel: {
                let s = sender.clone();
                Rc::new(info_panel::InfoPanel::new(move || s.input(AppMsg::TogglePreview)))
            },
            info_visible: startup_prefs.info_panel,
            tree_panel: {
                let s = sender.clone();
                Rc::new(tree_panel::TreePanel::new(move |p| s.input(AppMsg::Navigate(p))))
            },
            tree_visible: startup_prefs.tree_panel,
            redo_stack: Vec::new(),
            search_query: String::new(),
            search_gen: Rc::new(Cell::new(0)),
            type_ahead_buffer: String::new(),
            type_ahead_last: None,
            last_activation: None,
            trash_sel_gen: 0,
            search_recursive: startup_prefs.search_recursive_default,
            filter_type: 0,
            filter_size: 0,
            filter_date: 0,
            search_content: startup_prefs.search_content_default,
            search_global: false,
            search_case: false,
            search_regex: false,
            compact_grid: startup_prefs.compact_grid,
            extra_kind: startup_prefs.extra_column.clone(),
            extra_shown: !startup_prefs.extra_column.is_empty(),
            load_gen: 0,
            zoom_gen: Rc::new(Cell::new(0)),
            watch_gen: Rc::new(Cell::new(0)),
            loading: false,
            load_gen_cleared: 0,
            last_batch_render: std::time::Instant::now(),
            pending_history_push: None,
            load_prev_path: None,
            rendered_view: None,
            reloading_same_path: false,
            tab_paths: Rc::new(RefCell::new(Vec::new())),
            force_tab_rebuild: Rc::new(Cell::new(false)),
            tab_reordered: false,
            tab_dropped_here: false,
            load_started: std::time::Instant::now(),
            swapped_primaries: std::collections::HashSet::new(),
            folders_first: startup_prefs.folders_first,
            op_progress: None,
            op_queue: std::collections::VecDeque::new(),
            op_sender: sender.clone(),
            thumb_flush_pending: Rc::new(Cell::new(false)),
            search_cancel_gen: std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0)),
            // Pedido real (revisión de comodidad): "el orden no se
            // recuerda al reiniciar" — antes siempre arrancaba en
            // Nombre/ascendente sin importar qué había dejado el
            // usuario la vez anterior, a diferencia de view_mode (que
            // sí se guardaba).
            sort_field: sort_field_from_name(&startup_prefs.sort_field),
            sort_ascending: startup_prefs.sort_ascending,
            column_widths,
            column_visible,
            column_pref: Cell::new((startup_prefs.col_modified_visible, startup_prefs.col_kind_visible, startup_prefs.col_size_visible)),
            column_handles: Rc::new(Vec::new()), // placeholder — reemplazado abajo, ver comentario cerca de "let handles"
            selection_anchor: Rc::new(Cell::new(None)),
            date_size_group,
            kind_size_group,
            size_size_group,
            // De vuelta a 20 — el intento de subirlo a 24 para que se
            // notara el chip de color detrás del ícono terminó siendo
            // "gigante" (pedido real, con captura). El chip de color ya
            // se resuelve con más alpha (ver .chip-* en el CSS), no hacía
            // falta agrandar la fila entera para eso. Si la vista guardada
            // era grilla, arranca en su tamaño (48) — antes siempre
            // arrancaba en 20 sin importar qué vista se haya recordado.
            // Si además se guardó un zoom a mano (Ctrl+rueda, > 0), ese
            // manda por sobre el tamaño prolijo del modo — pedido real:
            // "el zoom no se recuerda al reiniciar".
            icon_size: {
                // Bug real reportado dos veces: "los íconos siguen
                // diminutos". El zoom guardado (Ctrl+rueda) manda sobre el
                // default, y en este prefs había un icon_size=16 (zoom
                // accidental, casi seguro): en grilla el ícono se dibujaba
                // a ~12px dentro de celdas de 130px. Piso para grilla: 64 —
                // hacia arriba el zoom libre; en LISTA el guardado se
                // respeta tal cual (ahí el default es 20 y un valor chico
                // es razonable).
                let is_grid = std::env::var("WAYPOINT_DEBUG_GRID").is_ok()
                    || startup_prefs.view_mode == "grid";
                let saved = startup_prefs.icon_size;
                if saved <= 0 {
                    if is_grid { uiscale::px(64) } else { uiscale::px(20) }
                } else if is_grid {
                    saved.max(64)
                } else {
                    saved
                }
            },
            rename_entry: gtk::TextView::new(),
            rename_scroller: gtk::ScrolledWindow::new(),

            rename_sel_state: rename_sel_state.clone(),
            rename_hidden_label: rename_hidden_label.clone(),
            list_wrap_box: gtk::Box::new(gtk::Orientation::Vertical, 0), // placeholder — reemplazado abajo, ver comentario cerca de view_output!()
            grid_wrap_box: gtk::Box::new(gtk::Orientation::Vertical, 0), // placeholder — reemplazado abajo, ver comentario cerca de view_output!()
            list_overlay: gtk::Overlay::new(), // placeholder — reemplazado abajo, ver comentario cerca de view_output!()
            grid_overlay: gtk::Overlay::new(), // placeholder — reemplazado abajo, ver comentario cerca de view_output!()
            renaming_path: None,
            renaming_is_dir: false,
            pending_rename_after_load: None,
            pending_select_after_load: None,
            pending_select_index_after_load: None,
            content_paned: gtk::Paned::new(gtk::Orientation::Horizontal), // placeholder — reemplazado abajo, ver comentario cerca de view_output!()
        };
        // Antes de tomar prestado `model.entries`/`model.trash_entries`
        // como referencia (entry_list/trash_list, usados más abajo hasta
        // el final de esta función) — load() necesita &mut model, no
        // puede correr después sin chocar con ese préstamo.
        startup_mark("init: modelo armado");
        model.load(&start_path, &sender);
        if let Some(uri) = remote_start {
            sender.input(AppMsg::MountAndOpen(uri));
        }
        startup_mark("init: load() sincrono listo");

        let entry_list_widget = model.list_widget.list_view();
        let entry_list = &entry_list_widget;
        let trash_list = model.trash_entries.widget();
        let grid_view_widget = model.grid_list.grid_view();
        let grid_widget = &grid_view_widget;
        // Ver connect_drag_begin/drag_end de los dos GestureDrag de la envoltura: true
        // cuando el press de la secuencia cayó sobre una fila/celda (o un botón de apps
        // instaladas) — en ese caso el drag se auto-niega, y GTK emite drag-end(0,0) al
        // cortar una secuencia reconocida (gtkgesture.c: negar emite ::end). El handler
        // de drag_end NO debe interpretar eso como "clic en vacío → deseleccionar": era
        // exactamente lo que borraba la selección que Ctrl/Shift acababa de hacer en el
        // press (bug real reportado: shift/ctrl+clic "no hacía nada").
        let list_press_on_entry: std::rc::Rc<std::cell::Cell<bool>> = std::rc::Rc::new(std::cell::Cell::new(false));
        let grid_press_on_entry: std::rc::Rc<std::cell::Cell<bool>> = std::rc::Rc::new(std::cell::Cell::new(false));
        let list_band = Band::new(false);
        let grid_band = Band::new(true);
        startup_mark("init: antes de view_output");
        let widgets = view_output!();
        list_band.attach(&widgets.list_wrap_box, &widgets.rubber_band, &model.list_widget);
        grid_band.attach(&widgets.grid_wrap_box, &widgets.rubber_band_grid, &model.grid_list);
        startup_mark("init: view_output listo");
        for w in [entry_list.clone().upcast::<gtk::Widget>(), grid_widget.clone().upcast::<gtk::Widget>()] {
            if let Some(sw) = w.ancestor(gtk::ScrolledWindow::static_type()).and_then(|a| a.downcast::<gtk::ScrolledWindow>().ok()) {
                dnd::install_autoscroll(&sw);
            }
        }
        dnd::install_autoscroll(&widgets.grid_scroller_apps);
        pathbar::install_completion(&widgets.path_entry);
        model.list_widget.set_single_click(startup_prefs.single_click_open);
        model.grid_list.set_single_click(startup_prefs.single_click_open);
        // Una pestaña soltada sobre cualquier parte de ESTA ventana que no sea una pastilla
        // no hace nada (y evita que se interprete como "soltada afuera").
        {
            let window_drop = gtk::DropTargetAsync::new(Some(gtk::gdk::ContentFormats::new(&[dnd::TAB_MIME])), gtk::gdk::DragAction::MOVE);
            window_drop.connect_accept(|_, _| true);
            window_drop.connect_drag_enter(|_, _, _, _| gtk::gdk::DragAction::MOVE);
            window_drop.connect_drag_motion(|_, _, _, _| gtk::gdk::DragAction::MOVE);
            let s = sender.clone();
            window_drop.connect_drop(move |_, drop, _, _| {
                s.input(AppMsg::TabDroppedOnOwnWindow);
                drop.finish(gtk::gdk::DragAction::empty());
                true
            });
            // Se engancha al CONTENIDO de la ventana, no a la ventana: el CSS global
            // `*:drop(active)` deja el fondo transparente y, aplicado a la ventana,
            // hacía desaparecer el fondo detrás de los archivos mientras se arrastra.
            if let Some(content) = root.child() {
                content.add_controller(window_drop);
            }
        }
        // Reemplaza el Box vacío del struct literal (placeholder, nunca se
        // llegó a mostrar) por el de verdad que armó el view! — no hace
        // falta recalcular la sección de instalados de nuevo: arranca en
        // Inicio con vista simple apagada, así que no habría nada que
        // mostrar todavía de cualquier forma.
        model.installed_apps_host_grid = widgets.installed_apps_host_grid.clone();
        model.tab_bar_host = widgets.tab_bar_host.clone();
        model.tab_indicator = widgets.tab_indicator.clone();
        // Ancho máximo de las pestañas: casi hasta los botones de la ventana, dejando un
        // hueco para arrastrar la ventana. Si no caben, aparecen flechas a los lados.
        {
            let scroller = widgets.tab_scroller.clone();
            let (left, right) = (widgets.tab_left.clone(), widgets.tab_right.clone());
            let adj = scroller.hadjustment();
            let update_arrows = {
                let (left, right, adj) = (left.clone(), right.clone(), adj.clone());
                let (left_lbl, right_lbl) = (widgets.tab_left_lbl.clone(), widgets.tab_right_lbl.clone());
                let host = widgets.tab_bar_host.clone();
                move || {
                    let overflow = adj.upper() > adj.page_size() + 1.0;
                    left.set_visible(overflow);
                    right.set_visible(overflow);
                    left.set_sensitive(adj.value() > 1.0);
                    right.set_sensitive(adj.value() + adj.page_size() < adj.upper() - 1.0);
                    // Pestañas que quedan por completo fuera de la vista, a cada lado.
                    let (mut hidden_l, mut hidden_r) = (0, 0);
                    if overflow {
                        let (lo, hi) = (adj.value(), adj.value() + adj.page_size());
                        let mut child = host.first_child();
                        while let Some(c) = child {
                            let a = c.allocation();
                            let (x0, x1) = (a.x() as f64, (a.x() + a.width()) as f64);
                            if x1 <= lo + 1.0 {
                                hidden_l += 1;
                            } else if x0 >= hi - 1.0 {
                                hidden_r += 1;
                            }
                            child = c.next_sibling();
                        }
                    }
                    for (btn, lbl, n, word) in [(&left, &left_lbl, hidden_l, "a la izquierda"), (&right, &right_lbl, hidden_r, "a la derecha")] {
                        lbl.set_visible(n > 0);
                        lbl.set_label(&n.to_string());
                        btn.set_tooltip_text(Some(&if n > 0 { format!("{n} pestaña(s) oculta(s) {word}") } else { "Desplazar pestañas".to_string() }));
                    }
                }
            };
            {
                let u = update_arrows.clone();
                let host = widgets.tab_bar_host.clone();
                adj.connect_changed(move |_| {
                    u();
                    let host = host.clone();
                    gtk::glib::timeout_add_local_once(std::time::Duration::from_millis(40), move || Self::update_tab_fades(&host));
                });
                let u = update_arrows.clone();
                adj.connect_value_changed(move |_| u());
            }
            // Desplazamiento suave (~150 ms) en vez de un salto.
            let scroll_by = |adj: gtk::Adjustment, delta: f64| {
                let from = adj.value();
                let to = (from + delta).clamp(0.0, (adj.upper() - adj.page_size()).max(0.0));
                let steps = 10;
                let mut i = 0;
                gtk::glib::timeout_add_local(std::time::Duration::from_millis(15), move || {
                    i += 1;
                    let t = i as f64 / steps as f64;
                    adj.set_value(from + (to - from) * (1.0 - (1.0 - t).powi(3)));
                    if i >= steps { gtk::glib::ControlFlow::Break } else { gtk::glib::ControlFlow::Continue }
                });
            };
            {
                let adj = adj.clone();
                left.connect_clicked(move |_| scroll_by(adj.clone(), -180.0));
            }
            {
                let adj = adj.clone();
                right.connect_clicked(move |_| scroll_by(adj.clone(), 180.0));
            }
            // Rueda del mouse sobre las pestañas: desplaza de lado (la rueda es vertical).
            {
                let wheel = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::BOTH_AXES);
                wheel.set_propagation_phase(gtk::PropagationPhase::Capture);
                let adj = adj.clone();
                wheel.connect_scroll(move |_, dx, dy| {
                    let d = if dx.abs() > dy.abs() { dx } else { dy };
                    adj.set_value((adj.value() + d * 70.0).clamp(0.0, (adj.upper() - adj.page_size()).max(0.0)));
                    gtk::glib::Propagation::Stop
                });
                scroller.add_controller(wheel);
            }
            let last = Cell::new((0, false));
            let left_vis = left.clone();
            root.add_tick_callback(move |win, _| {
                let w = win.width();
                let overflow = left_vis.is_visible();
                if (w, overflow) != last.get() && w > 0 {
                    last.set((w, overflow));
                    // Reserva: ícono, "+", botones de ventana y ~50 px libres para arrastrar
                    // (y las dos flechas cuando aparecen).
                    scroller.set_max_content_width((w - 235 - if overflow { 56 } else { 0 }).max(200));
                }
                gtk::glib::ControlFlow::Continue
            });
        }
        // La línea de la pestaña activa sigue a su pastilla cuando cambia el ancho (ventana
        // redimensionada, pestañas que se abren/cierran): los cambios chicos se copian al
        // instante, los saltos grandes (cambiar de pestaña) se deslizan.
        {
            let (ind, pos, gen) = (model.tab_indicator.clone(), model.tab_ind_pos.clone(), model.tab_ind_gen.clone());
            let last_target = Cell::new((f64::NAN, 0.0));
            widgets.tab_bar_host.add_tick_callback(move |host, _| {
                let Some(overlay) = ind.parent() else { return gtk::glib::ControlFlow::Continue };
                let active = Self::tab_slots(host).into_iter().find(|w| Self::pill_of(w).has_css_class("active-tab"));
                let Some(b) = active.and_then(|w| w.compute_bounds(&overlay)).filter(|b| b.width() > 1.0) else { return gtk::glib::ControlFlow::Continue };
                let (tx, tw) = (b.x() as f64, b.width() as f64);
                let (lx, lw) = last_target.get();
                if lx.is_nan() || (lx - tx).abs() > 0.5 || (lw - tw).abs() > 0.5 {
                    last_target.set((tx, tw));
                    let (fx, fw) = pos.get();
                    if !fx.is_nan() && (fx - tx).abs() + (fw - tw).abs() < 40.0 {
                        gen.set(gen.get().wrapping_add(1));
                        ind.set_visible(true);
                        ind.set_margin_start(tx.round() as i32);
                        ind.set_width_request(tw.round() as i32);
                        pos.set((tx, tw));
                    }
                }
                gtk::glib::ControlFlow::Continue
            });
        }
        // Aparece con un fundido corto al abrirse.
        Self::fade_window(&root, 0.0, 1.0, 140, || {});
        {
            let r = root.clone();
            gtk::glib::idle_add_local_once(move || a11y::label_icon_buttons(&r));
        }
        Self::apply_density(&root.clone().upcast(), &startup_prefs.density);
        // Barra espaciadora = vista previa. Va en fase Capture: si no, la lista se la queda
        // (Espacio alterna la selección del archivo con foco y lo deselecciona). No se toma
        // cuando se está escribiendo en un cuadro de texto.
        {
            let s = sender.clone();
            let root_ref = root.clone();
            let space = gtk::EventControllerKey::new();
            space.set_propagation_phase(gtk::PropagationPhase::Capture);
            space.connect_key_pressed(move |_, key, _, state| {
                use gtk::gdk::ModifierType;
                if key != gtk::gdk::Key::space || state.intersects(ModifierType::CONTROL_MASK | ModifierType::ALT_MASK | ModifierType::SHIFT_MASK) {
                    return gtk::glib::Propagation::Proceed;
                }
                // Solo cuando el foco está en la lista/grilla de archivos (o en ningún lado).
                let in_files = match gtk::prelude::GtkWindowExt::focus(&root_ref) {
                    None => true,
                    Some(w) => {
                        let is_view = |x: &gtk::Widget| x.is::<gtk::ListView>() || x.is::<gtk::GridView>();
                        is_view(&w) || w.ancestor(gtk::ListView::static_type()).is_some() || w.ancestor(gtk::GridView::static_type()).is_some()
                    }
                };
                if !in_files {
                    return gtk::glib::Propagation::Proceed;
                }
                s.input(AppMsg::TogglePreview);
                gtk::glib::Propagation::Stop
            });
            root.add_controller(space);
        }
        model.list_overlay = widgets.list_overlay.clone();
        model.grid_overlay = widgets.grid_overlay.clone();


        model.list_wrap_box = widgets.list_wrap_box.clone();
        {
            // Avisa cuando cambia el ancho del área de archivos (el modelo decide qué columnas caben).
            let (s, last) = (sender.clone(), Cell::new(0));
            widgets.list_wrap_box.add_tick_callback(move |w, _| {
                let width = w.width();
                if width != last.get() {
                    last.set(width);
                    s.input(AppMsg::ContentResized);
                }
                gtk::glib::ControlFlow::Continue
            });
        }
        model.grid_wrap_box = widgets.grid_wrap_box.clone();

        // La barra de estado ("N elementos seleccionados") se entera de los
        // cambios de selección de las dos vistas.
        {
            let s = sender.clone();
            model.list_widget.connect_selection_changed(move || {
                s.input(AppMsg::SelectionChanged);
            });
        }
        {
            let s = sender.clone();
            model.grid_list.connect_selection_changed(move || {
                s.input(AppMsg::SelectionChanged);
            });
        }

        // Servicio D-Bus FileManager1 ("Mostrar en la carpeta" de otras apps).
        {
            // Con una sola instancia puede haber varias ventanas: el servicio D-Bus se pide una
            // vez y reparte el pedido a la ventana activa (o a la última abierta).
            let win = model.window.clone();
            WINDOW_SENDERS.with(|w| w.borrow_mut().push((win.clone(), sender.clone())));
            win.connect_destroy(|w| {
                WINDOW_SENDERS.with(|list| list.borrow_mut().retain(|(win, _)| win != w));
            });
            static DBUS_STARTED: std::sync::Once = std::sync::Once::new();
            DBUS_STARTED.call_once(|| {
                dbus_filemanager::start(move |paths, select| {
                    WINDOW_SENDERS.with(|list| {
                        let list = list.borrow();
                        let target = list.iter().find(|(w, _)| w.is_active()).or_else(|| list.last());
                        if let Some((_, s)) = target {
                            s.input(AppMsg::ExternalShow(paths, select));
                        }
                    });
                });
            });
        }

        // Solo para capturas de prueba: WAYPOINT_DEBUG_SPLIT=1 abre la pantalla
        // dividida al segundo de arrancar (no hay otra forma de armarla sin clics).
        if std::env::var("WAYPOINT_DEBUG_SPLIT").is_ok() {
            let s = sender.clone();
            gtk::glib::timeout_add_local_once(std::time::Duration::from_millis(1000), move || {
                s.input(AppMsg::ToggleSplitView);
            });
        }

        // DIAGNÓSTICO renombrado (WAYPOINT_DEBUG_MENU=1): a los 4s
        // dispara el renombrado del índice 80 (fuera de pantalla) y a los
        // 7s termina el proceso.
        if std::env::var("WAYPOINT_DEBUG_MENU").is_ok() {
            let s = sender.clone();
            // WAYPOINT_DEBUG_RENAME_SEQ="3,7": renombra el índice 3, cancela, y luego el 7.
            let seq: Vec<usize> = std::env::var("WAYPOINT_DEBUG_RENAME_SEQ").ok().map(|v| v.split(',').filter_map(|x| x.trim().parse().ok()).collect()).unwrap_or_else(|| vec![80]);
            for (n, idx) in seq.into_iter().enumerate() {
                let (s1, s2) = (s.clone(), s.clone());
                gtk::glib::timeout_add_local_once(std::time::Duration::from_millis(3000 + 3000 * n as u64), move || {
                    s1.input(AppMsg::DebugTriggerRename(idx));
                });
                gtk::glib::timeout_add_local_once(std::time::Duration::from_millis(5500 + 3000 * n as u64), move || {
                    s2.input(AppMsg::CancelRename);
                });
            }
            gtk::glib::timeout_add_local_once(std::time::Duration::from_millis(14000), move || {
                std::process::exit(0);
            });
        }

        widgets.command_bar_host.append(&model.command_bar.root);
        model.content_paned = widgets.content_paned.clone();
        model.headerbar = widgets.headerbar.clone();
        model.breadcrumb_host = widgets.breadcrumb_host.clone();
        model.path_entry_widget = widgets.path_entry.clone();
        model.search_entry_widget = widgets.search_entry.clone();
        preferences::apply_window_buttons(&model.headerbar, &preferences::load().window_buttons);
        model.rebuild_tab_bar(&sender);
        model.rebuild_breadcrumb(&sender);

        // Los tres SizeGroup (ver el campo en AppModel) se arman con la
        // cabecera como único miembro que PIDE un ancho — las filas se
        // suman después, en populate_active_factory, sin pedir nada, así
        // que siguen a la cabecera automáticamente.
        model.date_size_group.add_widget(&widgets.date_header_btn);
        model.kind_size_group.add_widget(&widgets.kind_header_btn);
        model.size_size_group.add_widget(&widgets.size_header_btn);

        // Manijas de resize de columnas — UN SOLO GestureDrag, pegado a
        // la FILA ENTERA de la cabecera (column_header_row), no a cada
        // manija de 6px suelta como antes. Bug real reportado con la
        // versión anterior (un GestureDrag por manija, pegado a la
        // manija misma): "la columna tiembla" — la manija en sí se MUEVE
        // en pantalla mientras se arrastra (achicar una columna corre a
        // las columnas/manijas siguientes), y GTK traduce la posición
        // del mouse a coordenadas LOCALES del widget que tiene el gesto
        // encima — si ESE widget se mueve a mitad de arrastre, la
        // traducción se corrompe y el cálculo rebota. La FILA de la
        // cabecera (el Box entero) no se mueve ni cambia de tamaño
        // durante el arrastre — solo lo de ADENTRO se reacomoda — así
        // que pegar el gesto acá le da a GTK un marco de referencia fijo
        // de verdad. Como ahora es un solo gesto para las tres manijas,
        // el hit-test de drag-begin (¿la posición del clic cae en el
        // rango de qué manija?) decide cuál columna se está
        // arrastrando — medido de nuevo en cada arrastre, no una sola
        // vez al arrancar, porque la posición de cada manija cambia con
        // cada resize anterior.
        //
        // Ancho del botón de cabecera puesto DIRECTO acá (set_width_
        // request), sin pasar por un mensaje de relm4 — bug real
        // reportado (dos veces seguidas, con dos enfoques a mensajes
        // que no lo arreglaron del todo): "la info se queda atrás".
        // Mandarle un mensaje a CADA fila (broadcast) para que se
        // actualice pasa por su propio canal async interno de relm4 —
        // con muchos archivos esa cola se atrasa respecto de la
        // cabecera. Ahora las filas ni se enteran de esto: están en el
        // mismo GtkSizeGroup que este botón (ver más arriba), así que
        // en cuanto ESTA línea cambia el ancho del botón, GTK las
        // reacomoda solo, en la misma pasada de layout — sin mensajes,
        // sin async, sin forma de que se atrasen.
        {
            // Siempre "invert" (restar el offset, no sumarlo): Nombre es
            // la ÚNICA columna flexible (hexpand), así que agrandar
            // CUALQUIER otra columna la ACHICA a ella, lo que corre la
            // manija hacia la IZQUIERDA aunque el mouse se mueva a la
            // derecha. Para que la manija siga al cursor de verdad,
            // arrastrar a la derecha tiene que ACHICAR la columna que le
            // toca a esa manija (así Nombre crece y la manija avanza con
            // el mouse).
            let handles: Rc<Vec<ColumnHandle>> = Rc::new(vec![
                ColumnHandle { widget: widgets.resize_date.clone(), header_btn: widgets.date_header_btn.clone(), row_css_class: "row-col-date", get: |w| w.0, set: |w, v| w.0 = v, min: 60, max: 400 },
                ColumnHandle { widget: widgets.resize_kind.clone(), header_btn: widgets.kind_header_btn.clone(), row_css_class: "row-col-kind", get: |w| w.1, set: |w, v| w.1 = v, min: 60, max: 300 },
                ColumnHandle { widget: widgets.resize_size.clone(), header_btn: widgets.size_header_btn.clone(), row_css_class: "row-col-size", get: |w| w.2, set: |w, v| w.2 = v, min: 50, max: 200 },
            ]);
            model.column_handles = handles.clone();
            // Lo guardado al cerrar manda desde el arranque: la cabecera de una columna oculta no se muestra.
            let startup_cols = model.column_visible.get();
            for (h, v) in handles.iter().zip([startup_cols.0, startup_cols.1, startup_cols.2]) {
                h.header_btn.set_visible(v);
                h.widget.set_visible(v);
            }
            let header_row = widgets.column_header_row.clone();
            let drag = gtk::GestureDrag::new();
            let active: Rc<Cell<Option<usize>>> = Rc::new(Cell::new(None));
            let start = Rc::new(Cell::new(0i32));
            {
                let cw = model.column_widths.clone();
                let start = start.clone();
                let active = active.clone();
                let handles = handles.clone();
                let header_row = header_row.clone();
                let sender = sender.clone();
                drag.connect_drag_begin(move |gesture, x, _y| {
                    let hit = handles.iter().position(|h| {
                        h.widget
                            .translate_coordinates(&header_row, 0.0, 0.0)
                            .map(|(hx, _)| x >= hx && x < hx + h.widget.width() as f64)
                            .unwrap_or(false)
                    });
                    active.set(hit);
                    if let Some(i) = hit {
                        start.set((handles[i].get)(cw.get()));
                        // Sin esto, el mismo arrastre del mouse también
                        // lo recogían otros GestureDrag más arriba en el
                        // árbol de widgets (goma elástica de selección
                        // del panel, la manija del Paned del split-view)
                        // — bug real reportado: "mueve otros paneles con
                        // el [arrastre de columna]".
                        gesture.set_state(gtk::EventSequenceState::Claimed);
                        // Repuebla las filas UNA vez, al agarrar la
                        // manija (no en cada píxel) — así el ancho "de
                        // arranque" de cada fila (ver populate_active_
                        // factory) nunca tiene más de UN arrastre de
                        // antigüedad, y el bug de "SizeGroup atrapado en
                        // un ancho viejo al achicar" (ver el comentario
                        // grande ahí) no puede volver a aparecer.
                        sender.input(AppMsg::PopulateActiveFactory);
                    }
                    // Si NO cayó en ninguna manija (ej. el usuario clic-
                    // arrastra sobre uno de los botones NOMBRE/
                    // MODIFICADO/TIPO/TAMAÑO), active queda en None y
                    // esta secuencia no se reclama — el botón de abajo
                    // sigue recibiendo su propio clic normal para
                    // ordenar, sin interferencia.
                });
            }
            {
                let cw = model.column_widths.clone();
                let start = start.clone();
                let active = active.clone();
                let handles = handles.clone();
                let list_widget_for_drag = model.list_widget.clone();
                drag.connect_drag_update(move |_, offset_x, _| {
                    let Some(i) = active.get() else { return };
                    let h = &handles[i];
                    let raw = (start.get() as f64 - offset_x).round() as i32;
                    let clamped_val = raw.clamp(h.min, h.max);
                    let mut v = cw.get();
                    (h.set)(&mut v, clamped_val);
                    cw.set(v);
                    h.header_btn.set_width_request(clamped_val);
                    // Bug real reportado, MUCHAS veces seguidas ("la
                    // info de las columnas sigue moviéndose más lento
                    // que la columna en sí"): confiar en que GtkSizeGroup
                    // (date_size_group/kind_size_group/size_size_group)
                    // propague este cambio a las filas YA REGISTRADAS
                    // deja un desfasaje real de painting — el botón de
                    // la cabecera se repinta en el mismo instante en que
                    // cambia su propio width_request, pero las FILAS
                    // (potencialmente cientos) recién se re-miden/
                    // repintan en el ciclo de layout siguiente, un frame
                    // completo atrás — con un arrastre rápido y continuo
                    // (drag-update dispara en cada micro-movimiento del
                    // mouse) ese desfasaje de un frame se nota TODO el
                    // tiempo, no como un salto puntual. Acá se le pone
                    // el mismo ancho DIRECTO a cada Label de cada fila
                    // visible, en la MISMA llamada que ya actualiza la
                    // cabecera — mismo frame, sin depender de que
                    // SizeGroup decida propagarlo a tiempo. SizeGroup
                    // (ver populate_active_factory) sigue existiendo
                    // para cuando una fila NUEVA se crea a mitad de un
                    // arrastre (carga progresiva) — acá solo se refuerza
                    // la sincronía en vivo de las que YA existen.
                    list_widget_for_drag.for_each_column_label(i, |l| l.set_width_request(clamped_val));
                });
            }
            {
                let active = active.clone();
                drag.connect_drag_end(move |_, _, _| active.set(None));
            }
            header_row.add_controller(drag);
        }

        // El popover se arma acá (a mano, no en el view! declarativo — no
        // hace falta que se reconstruya en cada render) y queda pegado a la
        // Box envoltorio de la vista de lista: `set_pointing_to` con la
        // posición del clic (traducida a ese espacio, ver
        // ContextMenuAt/BackgroundMenuAt) lo hace aparecer justo donde se
        // hizo clic derecho, como cualquier menú contextual de verdad.
        // NUNCA entry_list directo: un widget no-ListBoxRow dentro del
        // ListBox puede colgar los recorridos while-first_child-remove de
        // GTK (bind_model/dispose) en un bucle infinito — ver el comentario
        // en reparent_popover_to_active_view.
        // Historial: clic derecho en Atrás/Adelante lista las carpetas anteriores/siguientes.
        for (btn, menu, forward) in [(&widgets.back_btn, &model.back_menu, false), (&widgets.fwd_btn, &model.fwd_menu, true)] {
            menu.set_parent(btn);
            menu.set_has_arrow(true);
            let gesture = gtk::GestureClick::new();
            gesture.set_button(3);
            let s = sender.clone();
            gesture.connect_pressed(move |g, _, _, _| {
                g.set_state(gtk::EventSequenceState::Claimed);
                s.input(AppMsg::HistoryMenu(forward));
            });
            btn.add_controller(gesture);
        }
        model.context_popover.set_parent(&widgets.list_wrap_box);
        model.open_with_popover.set_parent(&widgets.list_wrap_box);
        model.background_popover.set_parent(&widgets.list_wrap_box);
        model.background_popover.set_has_arrow(false);

        // Renombrar/crear in-line — pedido real (repetido, con captura):
        // "no quiero que se cree una nueva caja para poner el nombre,
        // quiero editar en el mismo nombre que ya estaba ahí, no abajo
        // de él". Un gtk::Popover NUNCA iba a lograr esto por más CSS
        // que se le aplane — por DISEÑO se posiciona ADYACENTE a su
        // "pointing_to" (normalmente debajo), nunca ENCIMA/reemplazando
        // el contenido — de ahí que siguiera apareciendo "una caja nueva
        // abajo" pese a sacarle el fondo/sombra. rename_entry ahora es
        // un hijo de OVERLAY de verdad (ver list_overlay/grid_overlay,
        // #[name] en el view!) reposicionado a mano con margin_start/
        // margin_top + size_request PIXEL A PIXEL sobre el Label real de
        // cada fila/ítem (ver start_rename, que ubica ese Label exacto
        // por su clase CSS 'row-name-label'/'grid-name-label' y usa sus
        // coordenadas/tamaño reales) — mismo mecanismo que ya usa el
        // rectángulo de la goma elástica para dibujarse encima de la
        // lista. Con esto el Entry cae EXACTAMENTE donde estaba el
        // texto, ni un píxel más abajo.
        model.rename_entry.add_css_class("rename-entry");
        model.rename_entry.set_visible(false);
        model.rename_entry.set_halign(gtk::Align::Fill);
        model.rename_entry.set_valign(gtk::Align::Fill);
        model.rename_scroller.set_visible(false);
        model.rename_scroller.set_halign(gtk::Align::Start);
        model.rename_scroller.set_valign(gtk::Align::Start);
        model.rename_scroller.set_has_frame(false);
        model.rename_scroller.set_policy(gtk::PolicyType::Never, gtk::PolicyType::External);
        model.rename_scroller.set_propagate_natural_height(true);
        model.rename_scroller.set_child(Some(&model.rename_entry));
        model.rename_entry.set_wrap_mode(gtk::WrapMode::WordChar);
        model.rename_entry.set_left_margin(2);
        model.rename_entry.set_right_margin(2);
        model.rename_entry.set_top_margin(0);
        model.rename_entry.set_bottom_margin(0);
        model.list_overlay.add_overlay(&model.rename_scroller);

        // Confirmar con Enter (TextView no tiene "activate" como el Entry
        // viejo) — Enter confirmaba antes, sigue confirmando ahora.
        {
            let s = sender.clone();
            let tv = model.rename_entry.clone();
            let enter = gtk::EventControllerKey::new();
            enter.set_propagation_phase(gtk::PropagationPhase::Capture);
            enter.connect_key_pressed(move |_, keyval, _, state| {
                if (keyval == gtk::gdk::Key::Return || keyval == gtk::gdk::Key::KP_Enter)
                    && !state.intersects(gtk::gdk::ModifierType::SHIFT_MASK)
                {
                    let buf = tv.buffer();
                    let text = buf
                        .text(&buf.start_iter(), &buf.end_iter(), false)
                        .trim_end_matches('\n')
                        .trim_end_matches('\r')
                        .to_string();
                    s.input(AppMsg::PerformRenamePopover(text));
                    return gtk::glib::Propagation::Stop;
                }
                gtk::glib::Propagation::Proceed
            });
            model.rename_entry.add_controller(enter);
        }
        // Escape cancela — antes lo daba gratis el autohide del Popover,
        // ahora hay que cablearlo a mano. F2 DENTRO del Entry avanza el
        // ciclo de selección (nombre → extensión → todo → nombre, pedido
        // real) — va acá, no en el atajo global de la ventana (ese
        // re-dispararía start_rename y reiniciaría el renombrado entero):
        // el controller del Entry corre antes que el de la ventana y con
        // Stop se queda con la tecla.
        {
            let s = sender.clone();
            let entry_state = model.rename_entry.clone();
            let sel_state = model.rename_sel_state.clone();
            let key = gtk::EventControllerKey::new();
            key.connect_key_pressed(move |_, keyval, _, state| {
                use gtk::gdk::ModifierType;
                if keyval == gtk::gdk::Key::Escape {
                    s.input(AppMsg::CancelRename);
                    return gtk::glib::Propagation::Stop;
                }
                if keyval == gtk::gdk::Key::F2
                    && !state.intersects(ModifierType::CONTROL_MASK | ModifierType::ALT_MASK | ModifierType::SHIFT_MASK)
                {
                    // Ciclo: 0 nombre → 1 extensión → 2 todo → 0...
                    let next = (sel_state.get() + 1) % 3;
                    sel_state.set(next);
                    rename_select(&entry_state.buffer(), next);
                    return gtk::glib::Propagation::Stop;
                }
                gtk::glib::Propagation::Proceed
            });
            model.rename_entry.add_controller(key);
        }






        // Clic afuera cancela — mismo criterio/mecanismo que ya usa
        // path_entry más arriba en el view! (chequea geometría real, no
        // el foco: un clic sobre el fondo vacío del panel no le saca el
        // foco al Entry por sí solo). Va acá, imperativo, porque rename_
        // entry no es un widget del view! declarativo (ver el comentario
        // grande de arriba).
        {
            let s = sender.clone();
            let rename_entry_ref = model.rename_entry.clone();
            let root_ref = root.clone();
            let gesture = gtk::GestureClick::new();
            gesture.set_propagation_phase(gtk::PropagationPhase::Capture);
            gesture.connect_pressed(move |_, _, x, y| {
                if !gtk::prelude::WidgetExt::is_visible(&rename_entry_ref) {
                    return;
                }
                let inside = rename_entry_ref
                    .compute_bounds(&root_ref)
                    .is_some_and(|b| b.contains_point(&gtk::graphene::Point::new(x as f32, y as f32)));
                if !inside {
                    s.input(AppMsg::CancelRename);
                }
            });
            root.add_controller(gesture);
        }
        // Pedido real: "al seleccionar 'buscar en esta carpeta' y luego
        // hago clic en cualquier otro lado, el cursor sigue ahí, solo se
        // quita al hacer clic afuera de la ventana" — clickear un botón/
        // el panel vacío no siempre le saca el foco a un Entry por su
        // cuenta (mismo motivo exacto que ya empujó el mecanismo de
        // path_entry/rename_entry: GTK solo mueve el foco cuando el
        // clic cae sobre OTRO widget que en particular lo pida, no por
        // default). Mismo criterio acá: cualquier clic que no caiga dentro
        // de la barra de búsqueda le saca el foco A MANO, sin cancelar ni
        // borrar nada (a diferencia de path_entry/rename_entry, buscar
        // no tiene "modo" que cerrar — el texto se queda, solo se apaga
        // el cursor parpadeante).
        {
            let search_entry_ref = widgets.search_entry.clone();
            let root_ref = root.clone();
            let gesture = gtk::GestureClick::new();
            gesture.set_propagation_phase(gtk::PropagationPhase::Capture);
            gesture.connect_pressed(move |_, _, x, y| {
                if !search_entry_ref.has_focus() {
                    return;
                }
                let inside = search_entry_ref
                    .compute_bounds(&root_ref)
                    .is_some_and(|b| b.contains_point(&gtk::graphene::Point::new(x as f32, y as f32)));
                if !inside {
                    gtk::prelude::RootExt::set_focus(&root_ref, None::<&gtk::Widget>);
                }
            });
            root.add_controller(gesture);
        }
        {
            let bg_box = gtk::Box::new(gtk::Orientation::Vertical, 2);
            bg_box.set_margin_all(4);
            let mk_into = |target: &gtk::Box, label: &str, icon: &str| {
                let btn = gtk::Button::builder().build();
                let inner = gtk::Box::new(gtk::Orientation::Horizontal, 8);
                inner.append(&gtk::Image::from_icon_name(icon));
                let lbl = gtk::Label::new(Some(label));
                lbl.set_halign(gtk::Align::Start);
                lbl.set_hexpand(true);
                inner.append(&lbl);
                btn.set_child(Some(&inner));
                btn.add_css_class("flat");
                btn.set_halign(gtk::Align::Fill);
                target.append(&btn);
                btn
            };
            let mk = |label: &str, icon: &str| mk_into(&bg_box, label, icon);

            // "Nuevo ▸" — pedido real: "todo lo de 'crear X archivo'
            // debería de estar en un desplegable, y aprovechar ese
            // espacio extra para funciones como: abrir carpeta con,
            // ordenar por, abrir terminal aquí, comprimir, propiedades".
            // Antes los 6 ítems de creación estaban SUELTOS acá arriba,
            // ocupando casi todo el menú. Mismo patrón de submenú con
            // hover retrasado que "Compartir" en el menú de archivo (ver
            // wire_hover_open_submenu).
            let new_btn = mk(crate::i18n::tr("Nuevo"), "list-add");
            new_btn.child().unwrap().downcast::<gtk::Box>().unwrap().append(&gtk::Image::from_icon_name("pan-end-symbolic"));
            let new_submenu = gtk::Popover::new();
            new_submenu.set_parent(&new_btn);
            new_submenu.set_position(gtk::PositionType::Right);
            let new_box = gtk::Box::new(gtk::Orientation::Vertical, 2);
            new_box.set_margin_all(4);
            let new_folder_btn = mk_into(&new_box, crate::i18n::tr("Carpeta"), "folder-new");
            // Pedido real: "las opciones de nuevo son decepcionantes".
            // Tipos de texto plano comunes con su ícono real; Word/Excel
            // y demás binarios salen del submenú de plantillas (un
            // archivo vacío con esa extensión no abriría en nada).
            let new_text_btn = mk_into(&new_box, crate::i18n::tr("Documento de texto"), "text-x-generic");
            let new_md_btn = mk_into(&new_box, crate::i18n::tr("Documento Markdown"), "text-markdown");
            let new_html_btn = mk_into(&new_box, crate::i18n::tr("Página web (HTML)"), "text-html");
            let new_json_btn = mk_into(&new_box, crate::i18n::tr("Datos JSON"), "application-json");
            let new_sh_btn = mk_into(&new_box, crate::i18n::tr("Script de shell"), "text-x-script");
            let new_py_btn = mk_into(&new_box, crate::i18n::tr("Script de Python"), "text-x-python");
            new_box.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
            // "Desde plantilla ▸" como submenú desplegable de este mismo
            // menú, con el ícono real de cada tipo; se vuelve a llenar
            // cada vez que se abre (las plantillas cambian).
            let tmpl_btn = mk_into(&new_box, crate::i18n::tr("Desde plantilla"), "text-x-generic-template");
            tmpl_btn.child().unwrap().downcast::<gtk::Box>().unwrap().append(&gtk::Image::from_icon_name("pan-end-symbolic"));
            let tmpl_submenu = gtk::Popover::new();
            tmpl_submenu.set_parent(&tmpl_btn);
            tmpl_submenu.set_position(gtk::PositionType::Right);
            let tmpl_box = gtk::Box::new(gtk::Orientation::Vertical, 2);
            tmpl_box.set_margin_all(4);
            tmpl_submenu.set_child(Some(&tmpl_box));
            {
                let tmpl_box = tmpl_box.clone();
                let s = sender.clone();
                let bg_pop = model.background_popover.clone();
                let new_pop = new_submenu.clone();
                let tmpl_pop = tmpl_submenu.clone();
                tmpl_submenu.connect_show(move |_| {
                    while let Some(c) = tmpl_box.first_child() {
                        tmpl_box.remove(&c);
                    }
                    let dir = waypoint_core::user_dirs::get_or_create_templates_dir();
                    let items: Vec<_> = fs_ops::list_dir(dir).map(|v| v.into_iter().filter(|e| !e.is_dir).collect()).unwrap_or_default();
                    if items.is_empty() {
                        let lbl = gtk::Label::new(Some(crate::i18n::tr("Todavía no hay plantillas. Agregá una desde Propiedades de cualquier archivo.")));
                        lbl.add_css_class("dim-label");
                        lbl.set_wrap(true);
                        lbl.set_max_width_chars(28);
                        lbl.set_margin_all(8);
                        tmpl_box.append(&lbl);
                        return;
                    }
                    for item in items {
                        let btn = gtk::Button::builder().build();
                        let inner = gtk::Box::new(gtk::Orientation::Horizontal, 8);
                        let (ctype, _) = gtk::gio::content_type_guess(Some(&item.name), &[]);
                        inner.append(&gtk::Image::from_gicon(&gtk::gio::content_type_get_icon(&ctype)));
                        let lbl = gtk::Label::new(Some(&item.name));
                        lbl.set_halign(gtk::Align::Start);
                        lbl.set_hexpand(true);
                        inner.append(&lbl);
                        btn.set_child(Some(&inner));
                        btn.add_css_class("flat");
                        let (s, tp, name) = (s.clone(), item.path.clone(), item.name.clone());
                        let (bg_pop, new_pop, tmpl_pop) = (bg_pop.clone(), new_pop.clone(), tmpl_pop.clone());
                        btn.connect_clicked(move |_| {
                            tmpl_pop.popdown();
                            new_pop.popdown();
                            bg_pop.popdown();
                            s.input(AppMsg::PerformNewFromTemplate(tp.clone(), name.clone()));
                        });
                        tmpl_box.append(&btn);
                    }
                });
            }
            wire_hover_open_submenu(&tmpl_btn, &tmpl_submenu);
            new_submenu.set_child(Some(&new_box));
            wire_hover_open_submenu(&new_btn, &new_submenu);

            // "Ordenar por ▸" — la barra de herramientas YA tiene su
            // propio desplegable de ordenamiento (con marcas de cuál está
            // activo); este es solo un atajo más a mano, clic derecho en
            // vacío sin tener que ir hasta la barra.
            let sort_btn = mk(crate::i18n::tr("Ordenar por"), "view-sort-ascending-symbolic");
            sort_btn.child().unwrap().downcast::<gtk::Box>().unwrap().append(&gtk::Image::from_icon_name("pan-end-symbolic"));
            let sort_submenu = gtk::Popover::new();
            sort_submenu.set_parent(&sort_btn);
            sort_submenu.set_position(gtk::PositionType::Right);
            let sort_box = gtk::Box::new(gtk::Orientation::Vertical, 2);
            sort_box.set_margin_all(4);
            let sort_name_btn = mk_into(&sort_box, crate::i18n::tr("Nombre"), "sort-name-symbolic");
            let sort_mod_btn = mk_into(&sort_box, crate::i18n::tr("Modificado"), "document-open-recent-symbolic");
            let sort_kind_btn = mk_into(&sort_box, crate::i18n::tr("Tipo"), "text-x-generic-symbolic");
            let sort_size_btn = mk_into(&sort_box, crate::i18n::tr("Tamaño"), "drive-harddisk-symbolic");
            sort_submenu.set_child(Some(&sort_box));
            wire_hover_open_submenu(&sort_btn, &sort_submenu);

            bg_box.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
            // Espacio que liberó el submenú "Nuevo" de arriba — pedido
            // real: "aprovecha ese espacio extra para funciones como:
            // abrir carpeta con, abrir terminal aquí, comprimir".
            let open_with_btn = mk(crate::i18n::tr("Abrir carpeta con…"), "system-run-symbolic");
            let terminal_btn = mk(crate::i18n::tr("Abrir terminal aquí"), "utilities-terminal-symbolic");
            let admin_btn = mk(crate::i18n::tr("Abrir como administrador"), "security-high-symbolic");
            let compress_btn = mk(crate::i18n::tr("Comprimir carpeta"), "package-x-generic-symbolic");
            bg_box.append(&model.bg_service_host);
            bg_box.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
            let paste_btn = mk(crate::i18n::tr("Pegar"), "edit-paste");
            let refresh_btn = mk(crate::i18n::tr("Actualizar"), "view-refresh");
            bg_box.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
            let props_btn = mk(crate::i18n::tr("Propiedades"), "document-properties-symbolic");
            for (btn, msg) in [
                (&new_folder_btn, AppMsg::NewFolder),
                (&new_text_btn, AppMsg::NewFile),
                (&new_md_btn, AppMsg::NewFileWithName("Documento nuevo.md")),
                (&new_html_btn, AppMsg::NewFileWithName("Página nueva.html")),
                (&new_json_btn, AppMsg::NewFileWithName("Datos nuevos.json")),
                (&new_sh_btn, AppMsg::NewFileWithName("Script nuevo.sh")),
                (&new_py_btn, AppMsg::NewFileWithName("Script nuevo.py")),
                (&sort_name_btn, AppMsg::SetSort(SortField::Name)),
                (&sort_mod_btn, AppMsg::SetSort(SortField::Modified)),
                (&sort_kind_btn, AppMsg::SetSort(SortField::Kind)),
                (&sort_size_btn, AppMsg::SetSort(SortField::Size)),
                (&open_with_btn, AppMsg::BackgroundOpenWith),
                (&terminal_btn, AppMsg::BackgroundOpenTerminal),
                (&admin_btn, AppMsg::OpenAsAdmin),
                (&compress_btn, AppMsg::BackgroundCompress),
                (&paste_btn, AppMsg::Paste),
                (&refresh_btn, AppMsg::Refresh),
                (&props_btn, AppMsg::BackgroundProperties),
            ] {
                let popover_ref = model.background_popover.clone();
                let new_submenu_ref = new_submenu.clone();
                let sort_submenu_ref = sort_submenu.clone();
                let s = sender.clone();
                btn.connect_clicked(move |_| {
                    popover_ref.popdown();
                    new_submenu_ref.popdown();
                    sort_submenu_ref.popdown();
                    s.input(msg.clone());
                });
            }
            model.background_popover.set_child(Some(&bg_box));
        }
        let menu_box = gtk::Box::new(gtk::Orientation::Vertical, 2);
        menu_box.set_margin_top(4);
        menu_box.set_margin_bottom(4);
        menu_box.set_margin_start(4);
        menu_box.set_margin_end(4);
        model.context_popover.set_child(Some(&menu_box));
        // Se llena/vacía en cada ContextMenuAt con "Abrir también: X" por
        // cada archivo agrupado con el que se clickeó (ver
        // self.groups) — vacío (no ocupa nada) cuando no hay nada
        // agrupado con esa fila.
        menu_box.append(&model.secondary_menu_host);
        // Sin separador fijo acá — pedido real: "al darle clic derecho a
        // un archivo, parece haber un separador arriba del primer
        // elemento, lo cual no tiene sentido". secondary_menu_host está
        // vacío la gran mayoría de las veces (nada agrupado con esta
        // fila), así que un separador fijo justo debajo quedaba "arriba
        // de todo", sin nada real por encima. Ahora fill_secondary_menu
        // agrega su PROPIO separador de cierre, solo cuando de verdad
        // puso algo ahí.

        // Ícono + texto para cada ítem — pedido real: antes ninguno tenía
        // ícono. Nombres de ícono estándar de freedesktop/Breeze; si
        // alguno no existiera en un tema puntual, GTK deja el espacio
        // vacío al lado del texto en vez de romper nada.
        let mk_item = |label: &str, icon: &str, css: &[&str]| {
            let btn = gtk::Button::builder().build();
            let inner = gtk::Box::new(gtk::Orientation::Horizontal, 8);
            inner.append(&gtk::Image::from_icon_name(icon));
            let lbl = gtk::Label::new(Some(label));
            lbl.set_halign(gtk::Align::Start);
            lbl.set_hexpand(true);
            inner.append(&lbl);
            btn.set_child(Some(&inner));
            btn.add_css_class("flat");
            for c in css {
                btn.add_css_class(c);
            }
            btn.set_halign(gtk::Align::Fill);
            btn
        };
        // Recortado — pedido real: "sobran las opciones de: Copiar ruta,
        // Duplicar aquí, ejecutar en la consola, cambiar ícono (ese
        // ponlo en propiedades)". Cambiar ícono vive ahora en el diálogo
        // de Propiedades (ver dialogs::show_properties). "aquí" fuera de
        // los nombres que ya eran la única opción de su tipo (acceso
        // directo, extraer) — no hace falta aclarar dónde si no hay otra
        // alternativa en el menú.
        let open_btn = mk_item("Abrir", "document-open-symbolic", &[]);
        // Pedido real (revisión a fondo de UX): "no hay 'abrir en pestaña
        // nueva'". Solo tiene sentido para carpetas — su visibilidad se
        // decide a mano en ContextMenuAt (este menú se arma UNA sola vez
        // acá, no hay #[watch] reactivo posible como en el view!
        // declarativo).
        let new_tab_btn = mk_item("Abrir en pestaña nueva", "tab-new-symbolic", &[]);
        model.context_new_tab_btn = new_tab_btn.clone();
        // Solo mientras se muestran resultados de una búsqueda: salta a la carpeta
        // real del resultado, con el archivo seleccionado.
        let reveal_btn = mk_item("Mostrar en su carpeta", "folder-open-symbolic", &[]);
        model.context_reveal_btn = reveal_btn.clone();
        let open_with_btn = mk_item("Abrir con…", "system-run-symbolic", &[]);
        let copy_btn = mk_item("Copiar", "edit-copy-symbolic", &[]);
        let cut_btn = mk_item("Cortar", "edit-cut-symbolic", &[]);
        let rename_btn = mk_item("Renombrar", "document-edit-symbolic", &[]);
        let bookmark_btn = mk_item("Agregar a marcadores", "bookmark-new-symbolic", &[]);
        let shortcut_btn = mk_item("Crear acceso directo", "insert-link-symbolic", &[]);
        let extract_btn = mk_item("Extraer", "archive-extract-symbolic", &[]);
        model.context_extract_btn = extract_btn.clone();
        // Pedido real (revisión de comodidad): "no se puede comprimir
        // una selección de archivos, solo la carpeta entera desde el
        // menú de fondo".
        let compress_btn = mk_item("Comprimir", "package-x-generic-symbolic", &[]);
        let compare_btn = mk_item("Comparar", "view-split-left-right-symbolic", &[]);
        model.context_compare_btn = compare_btn.clone();
        let compress_opts_btn = mk_item("Comprimir con opciones…", "package-x-generic-symbolic", &[]);
        let share_btn = mk_item("Compartir", "send-to-symbolic", &[]);
        let tag_btn = mk_item("Etiquetas", "tag-symbolic", &[]);
        tag_btn.child().unwrap().downcast::<gtk::Box>().unwrap().append(&gtk::Image::from_icon_name("pan-end-symbolic"));
        // Flecha de "esto abre un submenú" — mismo ícono que usan los
        // expansores de GTK.
        share_btn.child().unwrap().downcast::<gtk::Box>().unwrap().append(&gtk::Image::from_icon_name("pan-end-symbolic"));
        let props_btn = mk_item("Propiedades", "document-properties-symbolic", &[]);
        let delete_btn = mk_item("Eliminar", "user-trash-symbolic", &["destructive-action"]);
        // Agrupado con separadores — pedido real: "usa separadores para
        // ordenar mejor eso". Abrir | Cortar/Copiar/Renombrar | el resto
        // de acciones secundarias | Propiedades | Eliminar (aparte, es
        // destructiva).
        menu_box.append(&open_btn);
        menu_box.append(&new_tab_btn);
        menu_box.append(&reveal_btn);
        menu_box.append(&open_with_btn);
        menu_box.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        menu_box.append(&cut_btn);
        menu_box.append(&copy_btn);
        menu_box.append(&rename_btn);
        menu_box.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        for b in [&bookmark_btn, &shortcut_btn, &extract_btn, &compress_btn, &compress_opts_btn, &compare_btn, &tag_btn, &share_btn] {
            menu_box.append(b);
        }
        model.context_optional = vec![
            ("openwith", open_with_btn.clone()),
            ("bookmark", bookmark_btn.clone()),
            ("shortcut", shortcut_btn.clone()),
            ("compress", compress_btn.clone()),
            ("compressopts", compress_opts_btn.clone()),
            ("tags", tag_btn.clone()),
            ("share", share_btn.clone()),
        ];
        model.apply_context_hidden(&startup_prefs.context_hidden);
        menu_box.append(&model.service_host);
        menu_box.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        menu_box.append(&props_btn);
        menu_box.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        menu_box.append(&delete_btn);

        // "Compartir" ya no son tres ítems sueltos — un solo botón que al
        // pasar el mouse por encima abre un submenú de verdad al costado
        // (pedido real: "pon todas las opciones de compartir dentro de
        // uno solo llamado 'compartir' y que poner el mouse encima saque
        // una pestaña extra"). Popover anidado dentro de context_popover
        // — mismo patrón que cualquier menú con submenús.
        let share_submenu = gtk::Popover::new();
        share_submenu.set_parent(&share_btn);
        share_submenu.set_position(gtk::PositionType::Right);
        let share_box = gtk::Box::new(gtk::Orientation::Vertical, 2);
        share_box.set_margin_all(4);
        let share_mail_btn = mk_item("Compartir por correo", "mail-send-symbolic", &[]);
        let share_bt_btn = mk_item("Compartir por Bluetooth", "bluetooth-symbolic", &[]);
        let share_kde_btn = mk_item("Compartir con KDE Connect…", "smartphone-symbolic", &[]);
        for b in [&share_mail_btn, &share_bt_btn, &share_kde_btn] {
            share_box.append(b);
        }
        share_submenu.set_child(Some(&share_box));
        // Pedido real: "los desplegables que requieren poner el mouse
        // encima son demasiado sensibles, deberían de esperar a que el
        // mouse esté por encima de ellos por un momento antes de abrirse
        // solos" — antes se abría en el instante mismo de entrar
        // (connect_enter directo), así que pasar el mouse DE PASADA
        // (yendo hacia otro ítem del menú, sin intención real de entrar a
        // "Compartir") ya lo disparaba. Ver wire_hover_open_submenu.
        wire_hover_open_submenu(&share_btn, &share_submenu);

        // Etiquetas de color: un submenú con las siete y "Quitar etiquetas".
        let tag_submenu = gtk::Popover::new();
        tag_submenu.set_parent(&tag_btn);
        tag_submenu.set_position(gtk::PositionType::Right);
        let tag_box = gtk::Box::new(gtk::Orientation::Vertical, 2);
        tag_box.set_margin_all(4);
        for (name, _) in waypoint_core::tags::TAGS {
            let b = gtk::Button::new();
            b.add_css_class("flat");
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
            let dot = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            dot.add_css_class("tag-dot");
            dot.add_css_class(&format!("tag-{name}"));
            dot.set_valign(gtk::Align::Center);
            row.append(&dot);
            let l = gtk::Label::new(Some(crate::i18n::tr_dyn(name).as_str()));
            l.set_halign(gtk::Align::Start);
            row.append(&l);
            b.set_child(Some(&row));
            let (pop, sub, s) = (model.context_popover.clone(), tag_submenu.clone(), sender.clone());
            b.connect_clicked(move |_| {
                sub.popdown();
                pop.popdown();
                s.input(AppMsg::ContextToggleTag(name));
            });
            tag_box.append(&b);
        }
        tag_box.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        {
            let b = mk_item("Quitar etiquetas", "edit-clear-symbolic", &[]);
            let (pop, sub, s) = (model.context_popover.clone(), tag_submenu.clone(), sender.clone());
            b.connect_clicked(move |_| {
                sub.popdown();
                pop.popdown();
                s.input(AppMsg::ContextClearTags);
            });
            tag_box.append(&b);
        }
        tag_submenu.set_child(Some(&tag_box));
        wire_hover_open_submenu(&tag_btn, &tag_submenu);

        // Cada botón: cerrar el popover y mandar el mensaje que le toca —
        // se repite el mismo par de líneas a propósito (clonar popover+
        // sender por botón), es más claro que armar un helper genérico acá.
        for (btn, msg) in [
            (&open_btn, AppMsg::ContextOpen),
            (&new_tab_btn, AppMsg::ContextOpenInNewTab),
            (&reveal_btn, AppMsg::ContextRevealInFolder),
            (&open_with_btn, AppMsg::ContextOpenWith),
            (&copy_btn, AppMsg::ContextCopy),
            (&cut_btn, AppMsg::ContextCut),
            (&rename_btn, AppMsg::ContextRename),
            (&bookmark_btn, AppMsg::ContextAddBookmark),
            (&shortcut_btn, AppMsg::ContextCreateShortcut),
            (&extract_btn, AppMsg::ContextExtract),
            (&compress_btn, AppMsg::ContextCompress),
            (&compress_opts_btn, AppMsg::ContextCompressOptions),
            (&compare_btn, AppMsg::CompareSelected),
            (&share_mail_btn, AppMsg::ContextShareEmail),
            (&share_bt_btn, AppMsg::ContextShareBluetooth),
            (&share_kde_btn, AppMsg::ContextShareKdeConnect),
            (&props_btn, AppMsg::ContextProperties),
            (&delete_btn, AppMsg::ContextDelete),
        ] {
            let popover_ref = model.context_popover.clone();
            let s = sender.clone();
            btn.connect_clicked(move |_| {
                popover_ref.popdown();
                s.input(msg.clone());
            });
        }
        // Los tres de "Compartir" viven en share_submenu, no directo en
        // context_popover — cerrar SOLO el de afuera (el bucle de arriba)
        // dejaba el submenú abierto, flotando solo, al elegir una opción.
        for btn in [&share_mail_btn, &share_bt_btn, &share_kde_btn] {
            let submenu = share_submenu.clone();
            btn.connect_clicked(move |_| submenu.popdown());
        }

        if startup_maximized {
            root.maximize();
        }

        startup_mark("init: fin");
        // Solo para medir: WAYPOINT_DEBUG_NAV="/ruta" navega ahí 2,5 s después de abrir.
        if let Some(target) = std::env::var_os("WAYPOINT_DEBUG_NAV") {
            let s = sender.clone();
            gtk::glib::timeout_add_local_once(std::time::Duration::from_millis(2500), move || {
                s.input(AppMsg::Navigate(target.to_string_lossy().to_string()));
            });
        }
        root.add_tick_callback({
            move |_, _| {
                startup_mark("primer cuadro dibujado");
                gtk::glib::ControlFlow::Break
            }
        });
        ComponentParts { model, widgets }
    }

    fn post_view() {
        model.command_bar.sync(model.command_bar_state());
    }

    fn update(&mut self, msg: Self::Input, sender: ComponentSender<Self>) {
        match msg {
            AppMsg::SelectionChanged => {
                let idx = match self.view_mode {
                    ViewMode::List => self.list_widget.selected_indices(),
                    ViewMode::Grid => self.grid_list.selected_indices(),
                };
                self.sel_count = idx.len();
                self.refresh_info_panel();
                self.sel_extractable = idx.len() == 1
                    && idx.first().and_then(|i| self.groups.get(*i)).is_some_and(|g| !g.primary.is_dir && waypoint_core::archive::is_archive_extension(&g.primary.path));
            }
            AppMsg::ShareSelected(kind) => {
                if let Some(i) = match self.view_mode {
                    ViewMode::List => self.list_widget.selected_indices(),
                    ViewMode::Grid => self.grid_list.selected_indices(),
                }
                .first()
                {
                    self.context_idx = Some(*i as i32);
                    sender.input(match kind {
                        0 => AppMsg::ContextShareEmail,
                        1 => AppMsg::ContextShareBluetooth,
                        _ => AppMsg::ContextShareKdeConnect,
                    });
                }
            }
            AppMsg::SetIconSize(size) => {
                self.icon_size = size;
                self.view_mode = if size <= 34 { ViewMode::List } else { ViewMode::Grid };
                self.split_pane.emit(split_pane::SplitPaneMsg::SetViewGrid(self.view_mode == ViewMode::Grid));
                self.zoom_gen.set(self.zoom_gen.get() + 1);
                sender.input(AppMsg::ZoomSettled(self.zoom_gen.get()));
            }
            AppMsg::ToggleViewMode => {
                let next = if self.view_mode == ViewMode::List { ViewMode::Grid } else { ViewMode::List };
                sender.input(AppMsg::SetViewMode(next));
            }
            AppMsg::SetSortAscending(asc) => {
                if self.sort_ascending != asc {
                    let field = self.sort_field;
                    // SetSort sobre el mismo campo invierte el sentido.
                    sender.input(AppMsg::SetSort(field));
                }
            }
            AppMsg::ToggleInstalledApps => {
                sender.input(AppMsg::SetShowInstalledApps(!self.show_installed_apps));
            }
            AppMsg::ToggleCommandBarItem(id) => {
                if let Some(pos) = self.command_bar_hidden.iter().position(|h| *h == id) {
                    self.command_bar_hidden.remove(pos);
                } else {
                    self.command_bar_hidden.push(id);
                }
                let mut p = preferences::load();
                p.command_bar_hidden = self.command_bar_hidden.clone();
                preferences::save(&p);
            }
            AppMsg::ToggleTwoRowLayout => sender.input(AppMsg::SetTwoRowLayout(!self.two_rows)),
            AppMsg::SetTwoRowLayout(v) => {
                self.two_rows = v;
                let mut p = preferences::load();
                p.two_row_layout = self.two_rows;
                preferences::save(&p);
            }
            AppMsg::DismissError => {
                self.error = None;
            }
            AppMsg::ShowNotice(msg) => {
                self.notice = Some(msg);
                let my_gen = self.notice_gen.get().wrapping_add(1);
                self.notice_gen.set(my_gen);
                let s = sender.clone();
                gtk::glib::timeout_add_local_once(std::time::Duration::from_secs(3), move || {
                    s.input(AppMsg::ClearNoticeGen(my_gen));
                });
            }
            AppMsg::ClearNoticeGen(g) => {
                if self.notice_gen.get() == g {
                    self.notice = None;
                }
            }
            AppMsg::Navigate(path) if path.starts_with("busqueda:") => {
                sender.input(AppMsg::RunSavedSearch(path["busqueda:".len()..].to_string()));
            }
            AppMsg::Navigate(path) if waypoint_core::fs_ops::is_remote_uri(&path) => {
                sender.input(AppMsg::MountAndOpen(path));
            }
            AppMsg::Navigate(path) => {
                // Pedido real: "al poner una dirección de un archivo (no
                // una carpeta) pon la opción de abrir el archivo o
                // simplemente ir a esa carpeta y seleccionar el
                // archivo" — antes, escribir la ruta de un ARCHIVO en la
                // barra de dirección y darle Enter intentaba LISTARLA
                // como si fuera una carpeta, y fallaba. Mismo criterio
                // que Windows Explorer/Nautilus: si lo que se escribió
                // es un archivo de verdad, navega a la carpeta que lo
                // contiene y lo deja seleccionado ahí — abrir el archivo
                // en sí sigue siendo un solo doble clic de distancia una
                // vez que se ve, sin arriesgarse a lanzar algo por typo.
                let p = std::path::Path::new(&path);
                if p.is_file() {
                    if let Some(parent) = p.parent() {
                        self.pending_select_after_load = Some(path.clone());
                        self.navigate(parent.to_string_lossy().to_string(), &sender);
                        return;
                    }
                }
                self.navigate(path, &sender);
            }
            AppMsg::OpenTrash => {
                self.mode = Mode::Trash;
                self.current_path = "Papelera".to_string();
                // Salir del modo carpeta libera el watcher del panel — sin
                // esto quedaba vivo observando la última carpeta visitada
                // mientras se mira la papelera (inofensivo, pero es un
                // inotify al viento).
                waypoint_core::watch::unwatch_dir();
                // Mismo motivo que navegar a una carpeta distinta (ver
                // load()) — un filtro que quedó escrito en una carpeta
                // no debería seguir aplicándose acá, ahora que la
                // búsqueda también filtra la papelera (ver
                // AppMsg::SearchChanged).
                self.search_query.clear();
                self.search_entry_widget.set_text("");
                self.reload_trash();
                // Bug real reportado: "la barra de dirección se queda en
                // la carpeta donde estaba" al entrar a la papelera —
                // rebuild_breadcrumb() solo se llamaba desde load()
                // (navegación normal de carpeta), reload_trash() no pasa
                // por ahí.
                self.rebuild_breadcrumb(&sender);
                // Bug real reportado: "la carpeta activa no se muestra en
                // el panel izquierdo" al entrar a la papelera — mismo
                // motivo, load() es el único lugar que mandaba esto.
                self.sidebar.emit(sidebar::SidebarMsg::SetCurrentPath("Papelera".to_string()));
                // Bug real reportado: "se queda la caja seleccionada
                // vieja" al entrar a la papelera — la selección real de
                // la vista de carpeta (list_widget/grid_widget) no se
                // limpiaba al cambiar a modo Papelera, así que quedaba
                // "seleccionado" un archivo de la carpeta anterior que ni
                // siquiera se ve ahora.
                self.list_widget.unselect_all();
                self.grid_list.unselect_all();
                // Bug real reportado: "el nombre de la papelera no se
                // actualiza en la pestaña" — mismo motivo que los tres
                // de arriba, rebuild_tab_bar() también solo se llamaba
                // desde load().
                self.rebuild_tab_bar(&sender);
            }
            AppMsg::ConfirmEmptyTrash => {
                let s = sender.clone();
                dialogs::confirm(
                    &self.window,
                    "Vaciar papelera",
                    "Todo lo que hay en la papelera se va a borrar para siempre. Esto NO se puede deshacer. ¿Continuar?",
                    "Vaciar papelera",
                    true,
                    move || s.input(AppMsg::PerformEmptyTrash),
                );
            }
            AppMsg::PerformEmptyTrash => {
                // Corre en un hilo aparte (revisión a fondo) — vaciar una
                // papelera de 20 GB era un borrado sincrónico en el hilo de
                // GTK con la ventana entera congelada y sin ningún indicio de
                // qué pasaba. busy_label/busy_flag dan el feedback y el freno
                // de "¿salir igual?" al cerrar la ventana a mitad de vaciado.
                self.busy_label = Some("Vaciando papelera…".to_string());
                self.busy_flag.set(true);
                let s = sender.clone();
                std::thread::spawn(move || {
                    s.input(AppMsg::EmptyTrashDone(fs_ops::empty_trash()));
                });
            }
            AppMsg::EmptyTrashDone(result) => {
                self.busy_label = None;
                self.busy_flag.set(false);
                match result {
                    Err(e) => self.error = Some(format!("No se pudo vaciar la papelera: {e}")),
                    Ok(()) => sender.input(AppMsg::ShowNotice("Papelera vaciada".to_string())),
                }
                self.reload_trash();
                self.sidebar.emit(sidebar::SidebarMsg::Refresh);
            }
            AppMsg::RestoreSelectedTrash => {
                let entries: Vec<TrashEntry> = self.trash_entries.widget().selected_rows().into_iter().filter_map(|r| self.trash_entries.get(r.index() as usize).map(|row| row.entry.clone())).collect();
                if entries.is_empty() {
                    return;
                }
                let n = entries.len();
                // Corre en un hilo aparte — restaurar cientos de ítems era
                // un loop sincrónico en el handler (un .trashinfo por ítem).
                let s = sender.clone();
                std::thread::spawn(move || {
                    let mut had_error = false;
                    for entry in entries {
                        if fs_ops::restore_trash_item(entry.name, entry.original_path).is_err() {
                            had_error = true;
                        }
                    }
                    s.input(AppMsg::RestoreSelectedTrashDone(n, had_error));
                });
            }
            AppMsg::RestoreSelectedTrashDone(n, had_error) => {
                if had_error {
                    self.error = Some("No se pudieron restaurar algunos ítems".to_string());
                } else {
                    sender.input(AppMsg::ShowNotice(format!("{n} elemento{} restaurado{}", if n == 1 { "" } else { "s" }, if n == 1 { "" } else { "s" })));
                }
                self.reload_trash();
                self.sidebar.emit(sidebar::SidebarMsg::Refresh);
            }
            AppMsg::ConfirmDeleteSelectedTrashForever => {
                let pairs: Vec<(String, String)> = self.trash_entries.widget().selected_rows().into_iter().filter_map(|r| self.trash_entries.get(r.index() as usize).map(|row| (row.entry.name.clone(), row.entry.original_path.clone()))).collect();
                if pairs.is_empty() {
                    return;
                }
                let n = pairs.len();
                let msg = if n == 1 {
                    format!("'{}' se va a borrar para siempre, no va a quedar en ningún lado. Esto NO se puede deshacer. ¿Continuar?", pairs[0].0)
                } else {
                    format!("{n} elementos se van a borrar para siempre, no van a quedar en ningún lado. Esto NO se puede deshacer. ¿Continuar?")
                };
                let s = sender.clone();
                dialogs::confirm(&self.window, "Eliminar para siempre", &msg, "Eliminar para siempre", true, move || {
                    s.input(AppMsg::PerformDeleteSelectedTrashForever(pairs.clone()));
                });
            }
            AppMsg::PerformDeleteSelectedTrashForever(pairs) => {
                match fs_ops::delete_trash_items_forever(pairs) {
                    Ok(()) => sender.input(AppMsg::ShowNotice("Eliminado para siempre".to_string())),
                    Err(e) => self.error = Some(format!("No se pudo eliminar: {e}")),
                }
                self.reload_trash();
                self.sidebar.emit(sidebar::SidebarMsg::Refresh);
            }
            AppMsg::EntryActivatedIndex(idx) => {
                if let Some(entry) = self.groups.get(idx as usize).map(|g| g.primary.clone()) {
                    self.activate_entry(entry, &sender);
                }
            }
            AppMsg::TrashSelectionChanged => {
                // Nada que calcular acá: el único propósito del mensaje es
                // generar un update del modelo para que los #[watch] de la
                // barra de estado re-evalúen (el contador de abajo es lo
                // que fuerza que el update "cambie" algo).
                self.trash_sel_gen = self.trash_sel_gen.wrapping_add(1);
            }
            AppMsg::GoBack => {
                if let Some(prev) = self.back.pop() {
                    // Pedido real: "la app pierde muy fácil el foco de
                    // qué carpeta/archivo estaba seleccionada a la hora
                    // de avanzar/retroceder entre carpetas". Mismo
                    // mecanismo que ya existe para "escribir la ruta de
                    // un archivo en la barra de dirección" (pending_
                    // select_after_load, ver handle_dir_load_done): si
                    // la carpeta de la que nos vamos resulta ser hija
                    // DIRECTA de a dónde volvemos, queda seleccionada de
                    // una — si no lo es (atrás/adelante saltó a algo sin
                    // relación de parentesco), reselect_by_paths
                    // simplemente no encuentra nada que resaltar, sin
                    // ningún efecto raro.
                    self.pending_select_after_load = Some(self.current_path.clone());
                    self.forward.push(self.current_path.clone());
                    self.load(&prev, &sender);
                }
            }
            AppMsg::HistoryMenu(forward) => {
                let (menu, list) = if forward { (&self.fwd_menu, &self.forward) } else { (&self.back_menu, &self.back) };
                let list: Vec<String> = list.iter().rev().take(12).cloned().collect();
                if list.is_empty() {
                    return;
                }
                let home = waypoint_core::user_dirs::get_user_dirs().home;
                let b = gtk::Box::new(gtk::Orientation::Vertical, 2);
                b.set_margin_all(4);
                b.set_width_request(170);
                for (i, path) in list.iter().enumerate() {
                    let name = if path == &home {
                        crate::i18n::tr("Inicio").to_string()
                    } else if path.trim_start_matches('/') == "Papelera" {
                        crate::i18n::tr("Papelera").to_string()
                    } else {
                        match path.strip_prefix("etiqueta:") { Some(t) => format!("{}: {}", crate::i18n::tr("Etiqueta"), crate::i18n::tr_dyn(t)), None => std::path::Path::new(path).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| path.clone()) }
                    };
                    let btn = gtk::Button::with_label(&name);
                    btn.add_css_class("flat");
                    btn.set_tooltip_text(Some(path));
                    if let Some(l) = btn.child().and_then(|c| c.downcast::<gtk::Label>().ok()) {
                        l.set_xalign(0.0);
                        l.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
                        l.set_max_width_chars(32);
                    }
                    let (s, menu) = (sender.clone(), menu.clone());
                    btn.connect_clicked(move |_| {
                        menu.popdown();
                        s.input(AppMsg::GoHistory(forward, i + 1));
                    });
                    b.append(&btn);
                }
                menu.set_child(Some(&b));
                menu.popup();
            }
            AppMsg::GoHistory(forward, n) => {
                // Los pasos intermedios se apilan en el historial opuesto, como si se hubieran
                // recorrido de a uno; el último lo hace GoBack/GoForward.
                for _ in 1..n {
                    if forward {
                        if let Some(p) = self.forward.pop() {
                            self.back.push(self.current_path.clone());
                            self.current_path = p;
                        }
                    } else if let Some(p) = self.back.pop() {
                        self.forward.push(self.current_path.clone());
                        self.current_path = p;
                    }
                }
                sender.input(if forward { AppMsg::GoForward } else { AppMsg::GoBack });
            }
            AppMsg::GoForward => {
                if let Some(next) = self.forward.pop() {
                    self.pending_select_after_load = Some(self.current_path.clone());
                    self.back.push(self.current_path.clone());
                    self.load(&next, &sender);
                }
            }
            AppMsg::GoUp if self.current_path.starts_with("etiqueta:") => {
                let home = waypoint_core::user_dirs::get_user_dirs().home;
                self.navigate(home, &sender);
            }
            AppMsg::GoUp => {
                // Adentro de un comprimido, "subir" tiene DOS casos —
                // std::path::Path no entiende nuestro separador "!/", así
                // que esto necesita su propia lógica en vez de la de
                // siempre.
                // Mismo mecanismo que GoBack/GoForward (ver ese
                // comentario grande) — "subir" es el caso MÁS común de
                // perder el rastro de dónde estabas, así que acá importa
                // todavía más: la carpeta de la que subimos SIEMPRE es
                // hija directa de a dónde vamos, así que esto va a
                // encontrar algo para resaltar prácticamente siempre.
                let leaving = self.current_path.clone();
                if let Some((archive_path, internal)) = waypoint_core::archive::parse_virtual_path(&self.current_path) {
                    if internal.is_empty() {
                        // Ya en la raíz del comprimido — "subir" sale del
                        // todo, a la carpeta real que lo contiene.
                        if let Some(parent) = std::path::Path::new(&archive_path).parent() {
                            self.pending_select_after_load = Some(leaving);
                            self.navigate(parent.to_string_lossy().to_string(), &sender);
                        }
                    } else {
                        // Un nivel más arriba ADENTRO del comprimido.
                        let trimmed = internal.trim_end_matches('/');
                        let up_internal = trimmed.rsplit_once('/').map(|(head, _)| head).unwrap_or("");
                        let target = if up_internal.is_empty() {
                            waypoint_core::archive::make_virtual_root(&archive_path)
                        } else {
                            format!("{archive_path}{}{up_internal}", waypoint_core::archive::VIRTUAL_SEP)
                        };
                        self.pending_select_after_load = Some(leaving);
                        self.navigate(target, &sender);
                    }
                } else if let Some(parent) = std::path::Path::new(&self.current_path).parent() {
                    let parent = parent.to_string_lossy().to_string();
                    if !parent.is_empty() {
                        self.pending_select_after_load = Some(leaving);
                        self.navigate(parent, &sender);
                    }
                }
            }
            AppMsg::ContextMenuAt(idx, x, y) => {
                self.context_idx = Some(idx);
                // Coordenadas en espacio de la Box ENVOLTORIO (el nuevo padre
                // del popover, ver reparent_popover_to_active_view) — las que
                // llegan vienen en espacio de entry_list/grid_widget.
                let (wx, wy) = match self.view_mode {
                    ViewMode::List => self.list_widget.widget().translate_coordinates(&self.list_wrap_box, x, y).unwrap_or((x, y)),
                    ViewMode::Grid => self.grid_list.widget().translate_coordinates(&self.grid_wrap_box, x, y).unwrap_or((x, y)),
                };
                self.context_pos = (wx, wy);
                // Clic derecho también selecciona — pedido real: "que los
                // archivos se seleccionen con clic izquierdo O derecho".
                // Si el ítem ya era parte de la selección actual, se deja
                // la selección como estaba (clic derecho sobre una
                // multi-selección para operar sobre todas a la vez, mismo
                // criterio que cualquier explorador de archivos).
                match self.view_mode {
                    ViewMode::List => {
                        if !self.list_widget.is_selected(idx) {
                            self.list_widget.select_only(&[idx]);
                        }
                    }
                    ViewMode::Grid => {
                        if !self.grid_list.is_selected(idx) {
                            self.grid_list.select_only(&[idx]);
                        }
                    }
                }
                self.fill_secondary_menu(idx, &sender);
                let targets: Vec<waypoint_core::service_menus::Target> = self
                    .selected_entries()
                    .iter()
                    .map(|e| waypoint_core::service_menus::Target { path: e.path.clone(), is_dir: e.is_dir, mime: e.mime.clone() })
                    .collect();
                self.fill_service_host(&self.service_host, &self.context_popover, targets, &sender);
                self.context_new_tab_btn.set_visible(self.groups.get(idx as usize).is_some_and(|g| g.primary.is_dir));
                self.context_reveal_btn.set_visible(
                    !self.search_query.trim().is_empty()
                        && self.groups.get(idx as usize).is_some_and(|g| std::path::Path::new(&g.primary.path).parent().is_some_and(|p| p != std::path::Path::new(&self.current_path))),
                );
                self.context_extract_btn.set_visible(
                    self.groups.get(idx as usize).is_some_and(|g| !g.primary.is_dir && waypoint_core::archive::is_archive_extension(&g.primary.path)),
                );
                self.context_compare_btn.set_visible(self.selected_entries().len() == 2);
                self.reparent_popover_to_active_view(&self.context_popover.clone());
                // wx/wy ya están en espacio de la envoltorio (padre del popover).
                let rect = gtk::gdk::Rectangle::new(wx as i32, wy as i32, 1, 1);
                self.context_popover.set_pointing_to(Some(&rect));
                self.context_popover.popup();
            }
            AppMsg::SwapPrimary(path) => {
                // Si el archivo ya es el principal "intercambiado", se deshace; si no, se
                // intercambia con el principal actual de su grupo.
                if !self.swapped_primaries.remove(&path) {
                    // El principal actual de ese grupo deja de estar intercambiado.
                    if let Some(g) = self.groups.iter().find(|g| g.secondary.iter().any(|e| e.path == path)) {
                        self.swapped_primaries.remove(&g.primary.path);
                    }
                    self.swapped_primaries.insert(path);
                }
                let cur = self.current_path.clone();
                self.load(&cur, &sender);
            }
            AppMsg::OpenSecondary(path) => {
                let _ = fs_ops::open_path(path);
            }
            AppMsg::BackgroundMenuAt(x, y) => {
                // Coordenadas en espacio de la Box ENVOLTORIO (el nuevo padre
                // del popover) — las que llegan vienen traducidas a espacio
                // de entry_list/grid_widget por los gestos del view!.
                let (wx, wy) = match self.view_mode {
                    ViewMode::List => self.list_widget.widget().translate_coordinates(&self.list_wrap_box, x, y).unwrap_or((x, y)),
                    ViewMode::Grid => self.grid_list.widget().translate_coordinates(&self.grid_wrap_box, x, y).unwrap_or((x, y)),
                };
                self.background_pos = (wx, wy);
                let here = waypoint_core::service_menus::Target { path: self.current_path.clone(), is_dir: true, mime: None };
                let targets = if self.mode == Mode::Folder && std::path::Path::new(&self.current_path).is_dir() { vec![here] } else { Vec::new() };
                self.fill_service_host(&self.bg_service_host, &self.background_popover, targets, &sender);
                self.reparent_popover_to_active_view(&self.background_popover.clone());
                let rect = gtk::gdk::Rectangle::new(wx as i32, wy as i32, 1, 1);
                self.background_popover.set_pointing_to(Some(&rect));
                self.background_popover.popup();
            }
            AppMsg::ContextOpen => {
                if let Some(entry) = self.context_entry() {
                    if entry.is_dir {
                        self.navigate(entry.path, &sender);
                    } else {
                        let _ = fs_ops::open_path(entry.path);
                    }
                }
            }
            AppMsg::ContextRevealInFolder => {
                if let Some(entry) = self.context_entry() {
                    // Navigate con la ruta de un archivo entra a su carpeta y lo deja seleccionado.
                    sender.input(AppMsg::Navigate(entry.path));
                }
            }
            AppMsg::ContextOpenInNewTab => {
                if let Some(entry) = self.context_entry() {
                    if entry.is_dir {
                        sender.input(AppMsg::NewTabAt(entry.path));
                    }
                }
            }
            AppMsg::ContextDelete => {
                let paths = self.context_paths_cascaded(|g| g.cascade_delete);
                if !paths.is_empty() {
                    if needs_delete_confirmation(&paths) {
                        self.confirm_delete(paths, &sender);
                    } else {
                        sender.input(AppMsg::PerformDelete(paths));
                    }
                }
            }
            AppMsg::Refresh => {
                let path = self.current_path.clone();
                self.load(&path, &sender);
            }
            AppMsg::PopulateActiveFactory => {
                self.populate_active_factory(true);
            }
            AppMsg::DeleteSelected => {
                let paths = self.selected_paths_cascaded(|g| g.cascade_delete);
                if paths.is_empty() {
                    // nada seleccionado, no hay nada que hacer
                } else if needs_delete_confirmation(&paths) {
                    // Pedido real: "no hace falta que pida confirmación
                    // para eliminar todos los archivos, solo carpetas con
                    // archivos adentro" — antes SIEMPRE pedía confirmación,
                    // hasta para un solo archivo suelto. Ahora solo si hay
                    // alguna carpeta CON CONTENIDO en la selección (perder
                    // eso de un clic de más sí duele) — un archivo suelto,
                    // o una carpeta vacía, van directo a la papelera (no
                    // se borran de verdad, no hace falta frenar el flujo).
                    // Adentro de un comprimido esto SIEMPRE confirma (ver
                    // needs_delete_confirmation) — ahí no hay papelera.
                    self.confirm_delete(paths, &sender);
                } else {
                    sender.input(AppMsg::PerformDelete(paths));
                }
            }
            AppMsg::DeleteSelectedPermanent => {
                // Dentro de un comprimido ya se borra "para siempre" con el Supr común.
                let paths = self.selected_paths_cascaded(|g| g.cascade_delete);
                if paths.iter().any(|p| waypoint_core::archive::parse_virtual_path(p).is_some()) {
                    sender.input(AppMsg::DeleteSelected);
                } else if !paths.is_empty() {
                    sender.input(AppMsg::DeleteNoTrashAsk(paths));
                }
            }
            AppMsg::ServiceFailed(e) => self.error = Some(e),
            AppMsg::GoHome => {
                if let Some(home) = std::env::var_os("HOME") {
                    self.navigate(home.to_string_lossy().to_string(), &sender);
                }
            }
            AppMsg::PropertiesSelected => {
                // Con selección: sus propiedades; sin nada seleccionado: las de la carpeta actual.
                let path = self.selected_entries().first().map(|e| e.path.clone()).unwrap_or_else(|| self.current_path.clone());
                if path != "Papelera" {
                    self.show_properties(path, &sender);
                }
            }
            AppMsg::ReopenClosedTab => {
                if let Some(path) = self.closed_tabs.pop() {
                    sender.input(AppMsg::NewTabAt(path));
                }
            }
            AppMsg::CloseOtherTabs(keep) => {
                if keep < self.tabs.len() && self.tabs.len() > 1 {
                    self.tabs[self.active_tab] = TabState { path: self.current_path.clone(), back: self.back.clone(), forward: self.forward.clone() };
                    for (i, t) in self.tabs.iter().enumerate() {
                        if i != keep {
                            self.closed_tabs.push(t.path.clone());
                        }
                    }
                    let kept = self.tabs[keep].clone();
                    let was_active = keep == self.active_tab;
                    self.tabs = vec![kept.clone()];
                    self.active_tab = 0;
                    self.back = kept.back;
                    self.forward = kept.forward;
                    if was_active {
                        self.rebuild_tab_bar(&sender);
                    } else {
                        self.load(&kept.path, &sender);
                    }
                }
            }
            AppMsg::CloseTabsRight(from) => {
                if from + 1 < self.tabs.len() {
                    self.tabs[self.active_tab] = TabState { path: self.current_path.clone(), back: self.back.clone(), forward: self.forward.clone() };
                    for t in self.tabs.iter().skip(from + 1) {
                        self.closed_tabs.push(t.path.clone());
                    }
                    self.tabs.truncate(from + 1);
                    if self.active_tab > from {
                        self.active_tab = from;
                        let t = self.tabs[from].clone();
                        self.back = t.back;
                        self.forward = t.forward;
                        self.load(&t.path, &sender);
                    } else {
                        self.rebuild_tab_bar(&sender);
                    }
                }
            }
            AppMsg::PerformDelete(paths) => self.delete_paths(paths, &sender),
            AppMsg::DeleteNoTrashAsk(paths) => {
                let s = sender.clone();
                let n = paths.len();
                let msg = if n == 1 {
                    let name = std::path::Path::new(&paths[0]).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                    format!("'{name}' se va a borrar para siempre, sin pasar por la papelera. Esto NO se puede deshacer.")
                } else {
                    format!("{n} ítems se van a borrar para siempre, sin pasar por la papelera. Esto NO se puede deshacer.")
                };
                dialogs::confirm(&self.window, "Eliminar para siempre", &msg, "Eliminar para siempre", true, move || {
                    s.input(AppMsg::PerformDeletePermanent(paths.clone()));
                });
            }
            AppMsg::DeleteNoTrash(paths) => {
                let s = sender.clone();
                let n = paths.len();
                let msg = if n == 1 {
                    "Este lugar no tiene papelera (carpeta de red, dispositivo o similar), así que no se puede mandar el archivo ahí.\n\n¿Eliminarlo para siempre? Esto NO se puede deshacer.".to_string()
                } else {
                    format!("Este lugar no tiene papelera (carpeta de red, dispositivo o similar).\n\n¿Eliminar {n} ítems para siempre? Esto NO se puede deshacer.")
                };
                dialogs::confirm(&self.window, "Eliminar para siempre", &msg, "Eliminar para siempre", true, move || {
                    s.input(AppMsg::PerformDeletePermanent(paths.clone()));
                });
            }
            AppMsg::PerformDeletePermanent(paths) => {
                let s = sender.clone();
                std::thread::spawn(move || s.input(AppMsg::DeleteDone(fs_ops::delete_permanently(paths), None, Vec::new())));
            }
            AppMsg::DeleteDone(result, min_index, undo_items) => {
                if let Err(e) = result {
                    self.error = Some(format!("No se pudo eliminar: {e}"));
                } else {
                    // Pedido real: "al eliminar se selecciona solo otro archivo". Ya no se
                    // selecciona nada; el scroll se conserva porque el repoblado quita solo
                    // las filas borradas (ver populate_active_factory).
                    let _ = min_index;
                    self.pending_select_index_after_load = None;
                    if !undo_items.is_empty() {
                        self.push_undo(UndoAction::Delete(undo_items));
                    }
                    let path = self.current_path.clone();
                    self.load(&path, &sender);
                }
            }
            AppMsg::RestoreTrashItem(entry) => {
                // Pedido real (revisión de comodidad): "restaurar de la
                // papelera no avisa que funcionó" — antes de esto, el
                // ítem solo desaparecía de la lista de la papelera sin
                // ningún indicio de que de verdad volvió a su carpeta (o
                // de a dónde volvió), a diferencia de todas las demás
                // operaciones (deshacer, extraer, comprimir...) que ya
                // usan ShowNotice para confirmar.
                let name = entry.name.clone();
                let original_path = entry.original_path.clone();
                match fs_ops::restore_trash_item(entry.name, entry.original_path) {
                    Ok(recreated) => {
                        let folder_name = std::path::Path::new(&original_path).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or(original_path);
                        let extra = if recreated { " (se recreó la carpeta, ya no existía)" } else { "" };
                        sender.input(AppMsg::ShowNotice(format!("'{name}' restaurado en {folder_name}{extra}")));
                    }
                    Err(e) => self.error = Some(format!("No se pudo restaurar: {e}")),
                }
                self.reload_trash();
                self.sidebar.emit(sidebar::SidebarMsg::Refresh);
            }
            AppMsg::ContextRename => self.start_rename_or_batch(&sender),
            AppMsg::RenameSelected => self.start_rename_or_batch(&sender),
            AppMsg::PerformBatchRename(paths, rule) => {
                // Para deshacer — batch_rename es determinístico dado
                // (paths, base_name), así que se puede reconstruir el par
                // (ruta vieja, ruta nueva) de acá mismo sin que fs_ops
                // tenga que devolver nada extra.
                let dir = paths.first().and_then(|p| std::path::Path::new(p).parent()).map(|p| p.to_path_buf());
                let new_names = fs_ops::batch_names(&paths, &rule);
                match fs_ops::batch_rename_rule(paths.clone(), &rule) {
                    Err(e) => self.error = Some(format!("No se pudo renombrar en lote: {e}")),
                    Ok(()) => {
                        if let Some(dir) = dir {
                            let pairs: Vec<(String, String)> = paths.into_iter().zip(new_names).map(|(old, name)| (old, dir.join(name).to_string_lossy().to_string())).collect();
                            self.push_undo(UndoAction::BatchRename(pairs));
                        }
                    }
                }
                let cur = self.current_path.clone();
                self.load(&cur, &sender);
            }
            AppMsg::CancelRename => {
                vlist::set_tooltips_enabled(true);
                self.rename_entry.set_visible(false);
                self.rename_scroller.set_visible(false);
                if let Some(lbl) = self.rename_hidden_label.borrow_mut().take() {
                    lbl.set_visible(true);
                }
                self.renaming_path = None;
            }
            AppMsg::PerformRenamePopover(new_name) => {
                vlist::set_tooltips_enabled(true);
                self.rename_entry.set_visible(false);
                self.rename_scroller.set_visible(false);
                if let Some(lbl) = self.rename_hidden_label.borrow_mut().take() {
                    lbl.set_visible(true);
                }
                let Some(path) = self.renaming_path.take() else { return };
                if new_name.trim().is_empty() {
                    return;
                }
                // Pedido real: "pida confirmación al cambiarle la
                // extensión al archivo" — comparado sin mayúsculas/
                // minúsculas (".JPG" -> ".jpg" no es un cambio de
                // verdad), y solo para archivos (ver renaming_is_dir).
                let old_ext = std::path::Path::new(&path).extension().map(|e| e.to_string_lossy().to_lowercase());
                let new_ext = std::path::Path::new(&new_name).extension().map(|e| e.to_string_lossy().to_lowercase());
                if !self.renaming_is_dir && old_ext != new_ext {
                    let s = sender.clone();
                    let path2 = path.clone();
                    let new_name2 = new_name.clone();
                    let old_name = std::path::Path::new(&path).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                    dialogs::confirm(
                        &self.window,
                        "Cambiar extensión",
                        &format!("¿Cambiar la extensión de '{old_name}' a '{new_name}'? El archivo puede dejar de abrirse con el programa que lo abre ahora."),
                        "Cambiar de todas formas",
                        true,
                        move || s.input(AppMsg::ConfirmedRename(path2.clone(), new_name2.clone())),
                    );
                } else {
                    self.perform_rename_and_record_undo(path, new_name);
                    let cur = self.current_path.clone();
                    self.load(&cur, &sender);
                }
            }
            AppMsg::ConfirmedRename(path, new_name) => {
                self.perform_rename_and_record_undo(path, new_name);
                let cur = self.current_path.clone();
                self.load(&cur, &sender);
            }
            AppMsg::EnterPathEditMode => {
                self.path_edit_mode = true;
                // grab_focus acá mismo no serviría — la Entry todavía
                // está con set_visible:false en este instante (el
                // #[watch] recién se aplica después de que update()
                // termine) y GTK no deja enfocar un widget escondido.
                // idle_add_local_once difiere un tick, mismo truco que ya
                // usa icon_theme_dialog.rs para "dejar que la ventana se
                // muestre primero".
                let entry = self.path_entry_widget.clone();
                gtk::glib::idle_add_local_once(move || {
                    entry.grab_focus();
                    entry.select_region(0, -1);
                });
            }
            AppMsg::ExitPathEditMode => {
                // Si la barra de dirección sigue con el foco al esconderse, GTK se lo
                // pasa al siguiente widget enfocable: el cuadro de búsqueda (en la
                // papelera nada más lo reclama, y quedaba escribiendo ahí). Se suelta
                // el foco ANTES; un clic sobre una fila lo vuelve a tomar después.
                // (El foco real lo tiene el GtkText interno del Entry, no el Entry.)
                let focused_in_path = gtk::prelude::GtkWindowExt::focus(&self.window).is_some_and(|w| w == *self.path_entry_widget.upcast_ref::<gtk::Widget>() || w.is_ancestor(&self.path_entry_widget));
                if self.path_edit_mode && focused_in_path {
                    gtk::prelude::GtkWindowExt::set_focus(&self.window, None::<&gtk::Widget>);
                }
                self.path_edit_mode = false;
            }
            AppMsg::DebugTriggerRename(i) => {
                if let Some(g) = self.groups.get(i) {
                    let entry = g.primary.clone();
                    self.reselect_by_paths(&[entry.path.clone()]);
                    self.start_rename(entry);
                }
            }
            AppMsg::SelectAll => {
                match self.view_mode {
                    ViewMode::List => self.list_widget.select_all(),
                    ViewMode::Grid => self.grid_list.select_all(),
                }
            }
            AppMsg::InvertSelection => {
                match self.view_mode {
                    ViewMode::List => self.list_widget.invert_selection(),
                    ViewMode::Grid => self.grid_list.invert_selection(),
                }
            }
            AppMsg::SelectByPatternPrompt => {
                let s = sender.clone();
                dialogs::prompt_text(&self.window, "Seleccionar por patrón", "Nombre o patrón (ej. *.png, foto?):", "", move |p| {
                    s.input(AppMsg::PerformSelectByPattern(p));
                });
            }
            AppMsg::PerformSelectByPattern(pattern) => {
                let matching: Vec<i32> = self.groups.iter().enumerate().filter(|(_, g)| fs_ops::matches_pattern(&pattern, &g.primary.name)).map(|(i, _)| i as i32).collect();
                match self.view_mode {
                    ViewMode::List => self.list_widget.select_only(&matching),
                    ViewMode::Grid => self.grid_list.select_only(&matching),
                }
                sender.input(AppMsg::ShowNotice(format!("{} elemento(s) coinciden con \"{pattern}\"", matching.len())));
            }
            AppMsg::FocusSearch => {
                let entry = self.search_entry_widget.clone();
                entry.grab_focus();
                entry.select_region(0, -1);
            }
            AppMsg::ContextProperties => {
                if let Some(entry) = self.context_entry() {
                    self.show_properties(entry.path, &sender);
                }
            }
            // Vista previa rápida (barra espaciadora) — solo con un único
            // archivo seleccionado (sin ambigüedad de cuál mostrar) y que
            // no sea una carpeta (para eso ya está navegar adentro).
            AppMsg::TogglePreview => {
                let selected = self.selected_entries();
                if selected.len() == 1 && !selected[0].is_dir {
                    // Pedido real (revisión de comodidad): "la vista
                    // previa no tiene siguiente/anterior" — se le pasa la
                    // carpeta entera (en el mismo orden que ya se ve,
                    // filtrando carpetas) para que Izquierda/Derecha
                    // puedan recorrerla sin cerrar la ventana.
                    let previewable: Vec<EntryMeta> = self.groups.iter().map(|g| g.primary.clone()).filter(|e| !e.is_dir).collect();
                    let idx = previewable.iter().position(|e| e.path == selected[0].path).unwrap_or(0);
                    preview_dialog::show(&self.window, previewable, idx);
                }
            }
            AppMsg::TypeAhead(ch) => {
                // Pedido real (revisión de comodidad): "no hay
                // autocompletado por letra en la lista" — GtkListBox/
                // GtkFlowBox no traen esto de fábrica (a diferencia de
                // GtkTreeView/ColumnView, que sí tienen interactive-search
                // incorporado). Reinicia el buffer si pasó más de medio
                // segundo desde la última tecla — mismo umbral que usa
                // GTK internamente para su propio interactive-search.
                const TYPE_AHEAD_TIMEOUT: std::time::Duration = std::time::Duration::from_millis(500);
                let now = std::time::Instant::now();
                let fresh = self.type_ahead_last.is_none_or(|last| now.duration_since(last) > TYPE_AHEAD_TIMEOUT);
                if fresh {
                    self.type_ahead_buffer.clear();
                }
                self.type_ahead_buffer.push(ch.to_lowercase().next().unwrap_or(ch));
                self.type_ahead_last = Some(now);
                let buffer = self.type_ahead_buffer.clone();
                if let Some(path) = self.groups.iter().find(|g| g.primary.name.to_lowercase().starts_with(&buffer)).map(|g| g.primary.path.clone()) {
                    self.reselect_by_paths(&[path]);
                }
            }
            AppMsg::NewFolder => {
                // Pedido real: "al crear una carpeta... todavía sale una
                // caja externa en vez de modificar el nombre ahí mismo" —
                // ya no se pregunta el nombre antes: se crea de una con
                // un nombre único ("Carpeta nueva", "Carpeta nueva 2"...)
                // y se entra en el renombrado in-line de siempre apenas
                // termine de cargar (ver pending_rename_after_load).
                let parent = self.current_path.clone();
                let name = fs_ops::unique_create_name(&parent, "Carpeta nueva");
                match fs_ops::create_dir(parent.clone(), name) {
                    Ok(path) => {
                        self.push_undo(UndoAction::Create { path: path.clone() });
                        self.pending_rename_after_load = Some(path);
                    }
                    Err(e) => self.error = Some(format!("No se pudo crear la carpeta: {e}")),
                }
                self.load(&parent, &sender);
            }
            AppMsg::NewFile => {
                // Mismo criterio que Nueva carpeta.
                let parent = self.current_path.clone();
                let name = fs_ops::unique_create_name(&parent, "Documento nuevo.txt");
                match fs_ops::create_file(parent.clone(), name) {
                    Ok(path) => {
                        self.push_undo(UndoAction::Create { path: path.clone() });
                        self.pending_rename_after_load = Some(path);
                    }
                    Err(e) => self.error = Some(format!("No se pudo crear el archivo: {e}")),
                }
                self.load(&parent, &sender);
            }
            AppMsg::NewFileWithName(base_name) => {
                let parent = self.current_path.clone();
                let name = fs_ops::unique_create_name(&parent, base_name);
                match fs_ops::create_file(parent.clone(), name) {
                    Ok(path) => {
                        self.push_undo(UndoAction::Create { path: path.clone() });
                        self.pending_rename_after_load = Some(path);
                    }
                    Err(e) => self.error = Some(format!("No se pudo crear el archivo: {e}")),
                }
                self.load(&parent, &sender);
            }
            AppMsg::BackgroundOpenWith => {
                let path = self.current_path.clone();
                self.show_open_with_for(path, "inode/directory".to_string(), &sender);
            }
            AppMsg::BackgroundOpenTerminal => {
                if let Err(e) = waypoint_core::terminal::open_terminal(self.current_path.clone()) {
                    self.error = Some(format!("No se pudo abrir una terminal: {e}"));
                }
            }
            AppMsg::BackgroundCompress => {
                // Comprimido AL LADO de la carpeta actual (no adentro),
                // mismo criterio espejado que "Extraer aquí" — pedido
                // real: "aprovecha el espacio extra [del menú de fondo]
                // para funciones como... comprimir". Corre en un hilo
                // aparte (ver CompressDone) — comprimir una carpeta
                // grande de verdad tarda, y esto antes trababa la
                // ventana entera mientras tanto.
                let source = self.current_path.clone();
                let src_path = std::path::Path::new(&source);
                match src_path.parent() {
                    None => self.error = Some("No se puede comprimir esta carpeta".to_string()),
                    Some(parent) => {
                        let folder_name = src_path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "Comprimido".to_string());
                        let mut dest = parent.join(format!("{folder_name}.zip"));
                        let mut i = 2;
                        while dest.exists() {
                            dest = parent.join(format!("{folder_name} ({i}).zip"));
                            i += 1;
                        }
                self.run_or_queue(&sender, move |me, sender| {
                    let dest = fs_ops::fresh_path(&dest);
                    let s = sender.clone();
                    let progress = me.start_op_progress(sender, "Comprimiendo…", &dest.to_string_lossy());
                std::thread::spawn(move || {
                    let result = waypoint_core::archive::compress_dir_contents(&source, &dest.to_string_lossy(), Some(&progress))
                        .map(|()| dest.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default());
                    if result.is_err() {
                        let _ = std::fs::remove_file(&dest);
                    }
                    s.input(AppMsg::CompressDone(result));
                });
                });
            }
        }
    }
            // Pedido real (revisión de comodidad): "no se puede comprimir
            // una selección de archivos, solo la carpeta entera desde el
            // menú de fondo". El .zip resultante queda en la carpeta
            // actual, nombrado según el primer elemento seleccionado (o
            // "Comprimido.zip" si hay varios) — mismo criterio de nombre
            // único que unique_create_name, mismo hilo aparte que
            // BackgroundCompress.
            AppMsg::ContextCompress => {
                let paths = self.context_paths_cascaded(|g| g.cascade_move);
                if paths.is_empty() {
                    return;
                }
                let base_name = if paths.len() == 1 {
                    std::path::Path::new(&paths[0]).file_stem().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "Comprimido".to_string())
                } else {
                    "Comprimido".to_string()
                };
                let unique_name = fs_ops::unique_create_name(&self.current_path, &format!("{base_name}.zip"));
                let dest = std::path::Path::new(&self.current_path).join(unique_name);
                self.run_or_queue(&sender, move |me, sender| {
                    let dest = fs_ops::fresh_path(&dest);
                    let s = sender.clone();
                    let progress = me.start_op_progress(sender, "Comprimiendo…", &dest.to_string_lossy());
                std::thread::spawn(move || {
                    let result = waypoint_core::archive::compress_paths(&paths, &dest.to_string_lossy(), Some(&progress)).map(|()| dest.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default());
                    if result.is_err() {
                        let _ = std::fs::remove_file(&dest);
                    }
                    s.input(AppMsg::CompressDone(result));
                });
                });
            }
            AppMsg::CompareSelected => {
                let sel = self.selected_entries();
                if sel.len() != 2 {
                    return;
                }
                let (a, b) = (sel[0].path.clone(), sel[1].path.clone());
                let title = format!("{} ↔ {}", sel[0].name, sel[1].name);
                let s = sender.clone();
                std::thread::spawn(move || {
                    let res = fs_ops::compare_paths(&a, &b);
                    s.input(AppMsg::CompareDone(title, res));
                });
            }
            AppMsg::CompareDone(title, res) => match res {
                Err(e) => self.error = Some(e),
                Ok((_, true)) => sender.input(AppMsg::ShowNotice("Son idénticos".to_string())),
                Ok((text, false)) => preview_dialog::show_diff(&self.window, &title, &text),
            },
            AppMsg::ContextCompressOptions => {
                let paths = self.context_paths_cascaded(|g| g.cascade_move);
                if paths.is_empty() {
                    return;
                }
                let base_name = if paths.len() == 1 {
                    std::path::Path::new(&paths[0]).file_stem().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "Comprimido".to_string())
                } else {
                    "Comprimido".to_string()
                };
                let s = sender.clone();
                dialogs::compress_options(&self.window, &base_name, move |name, opts| s.input(AppMsg::CompressWith(paths.clone(), name, opts)));
            }
            AppMsg::CompressWith(paths, name, opts) => {
                let file = format!("{name}.{}", opts.format.extension());
                let dest = std::path::Path::new(&self.current_path).join(fs_ops::unique_create_name(&self.current_path, &file));
                self.run_or_queue(&sender, move |me, sender| {
                    let dest = fs_ops::fresh_path(&dest);
                    let s = sender.clone();
                    let progress = me.start_op_progress(sender, "Comprimiendo…", &dest.to_string_lossy());
                    std::thread::spawn(move || {
                        let result = waypoint_core::archive::compress_paths_with(&paths, &dest.to_string_lossy(), &opts, Some(&progress)).map(|()| dest.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default());
                        if result.is_err() {
                            let _ = std::fs::remove_file(&dest);
                        }
                        s.input(AppMsg::CompressDone(result));
                    });
                });
            }
            AppMsg::CompressDone(result) => {
                // Apaga el indicador de "Comprimiendo…" que prendió
                // BackgroundCompress/ContextCompress.
                self.finish_op_progress();
                self.next_queued();
                match result {
                    Ok(name) => sender.input(AppMsg::ShowNotice(format!("Comprimido en '{name}'"))),
                    Err(e) if e == "Cancelado" => sender.input(AppMsg::ShowNotice("Compresión cancelada".to_string())),
                    Err(e) => self.error = Some(format!("No se pudo comprimir: {e}")),
                }
            }
            AppMsg::ExtractDone(result) => {
                // Apaga el indicador de "Extrayendo…".
                self.finish_op_progress();
                self.next_queued();
                match result {
                    Ok(dest) => {
                        let folder_name = std::path::Path::new(&dest).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or(dest);
                        sender.input(AppMsg::ShowNotice(format!("Extraído en '{folder_name}'")));
                    }
                    Err(e) if e.ends_with("Cancelado") => sender.input(AppMsg::ShowNotice("Extracción cancelada".to_string())),
                    Err(e) => self.error = Some(format!("No se pudo extraer: {e}")),
                }
                let cur = self.current_path.clone();
                self.load(&cur, &sender);
            }
            AppMsg::BackgroundProperties => {
                let path = self.current_path.clone();
                self.show_properties(path, &sender);
            }
            AppMsg::PerformNewFromTemplate(template_path, name) => {
                let parent = self.current_path.clone();
                let unique_name = fs_ops::unique_create_name(&parent, &name);
                match fs_ops::new_from_template(template_path, parent.clone(), unique_name) {
                    Ok(path) => {
                        self.push_undo(UndoAction::Create { path: path.clone() });
                        self.pending_rename_after_load = Some(path);
                    }
                    Err(e) => self.error = Some(format!("No se pudo crear desde la plantilla: {e}")),
                }
                self.load(&parent, &sender);
            }
            AppMsg::ContextCreateShortcut => {
                if let Some(entry) = self.context_entry() {
                    let s = sender.clone();
                    let dest_dir = self.current_path.clone();
                    dialogs::prompt_text(&self.window, "Crear acceso directo", "Nombre:", &entry.name, move |name| {
                        let _ = waypoint_core::apps::create_shortcut(entry.path.clone(), name, dest_dir.clone());
                        s.input(AppMsg::Refresh);
                    });
                }
            }
            AppMsg::ToggleHidden => {
                self.show_hidden = !self.show_hidden;
                // Pedido real: "la app debería poder recordar si tengo la
                // vista simple activa o no, además de otras configs" —
                // antes esto vivía solo en memoria, se perdía al reabrir.
                let mut p = preferences::load();
                p.show_hidden = self.show_hidden;
                preferences::save(&p);
                let cur = self.current_path.clone();
                self.load(&cur, &sender);
            }
            AppMsg::SetShowInstalledApps(v) => {
                self.show_installed_apps = v;
                let mut p = preferences::load();
                p.show_installed_apps = v;
                preferences::save(&p);
                // refresh_installed_apps limpia los dos hosts y repuebla
                // solo si corresponde — apagarlo vacía la sección al toque.
                self.refresh_installed_apps(&sender);
            }
            AppMsg::ToggleSimpleMode => {
                self.simple_mode = !self.simple_mode;
                let mut p = preferences::load();
                p.simple_mode = self.simple_mode;
                preferences::save(&p);
                // El panel dividido aplica el mismo filtro (ver split_pane.rs).
                self.split_pane.emit(split_pane::SplitPaneMsg::SetSimpleMode(self.simple_mode));
                let cur = self.current_path.clone();
                self.load(&cur, &sender);
            }
            AppMsg::SetSearchFilter(which, idx) => {
                let slot = match which {
                    0 => &mut self.filter_type,
                    1 => &mut self.filter_size,
                    _ => &mut self.filter_date,
                };
                if *slot != idx {
                    *slot = idx;
                    let cur = self.current_path.clone();
                    self.load(&cur, &sender);
                }
            }
            AppMsg::ToggleSearchRecursive => {
                self.search_recursive = !self.search_recursive;
                let cur = self.current_path.clone();
                self.load(&cur, &sender);
            }
            AppMsg::SaveSearchPrompt => {
                let q = self.search_query.trim().to_string();
                if q.is_empty() || self.mode != Mode::Folder {
                    return;
                }
                let me = waypoint_core::saved_searches::SavedSearch {
                    id: String::new(),
                    name: q.clone(),
                    query: q.clone(),
                    folder: self.current_path.clone(),
                    recursive: self.search_recursive,
                    content: self.search_content,
                    global: self.search_global,
                    case_sensitive: self.search_case,
                    regex: self.search_regex,
                    ftype: self.filter_type,
                    fsize: self.filter_size,
                    fdate: self.filter_date,
                };
                let sidebar = self.sidebar.sender().clone();
                let s = sender.clone();
                dialogs::prompt_text(&self.window, crate::i18n::tr("Guardar búsqueda"), crate::i18n::tr("Nombre de la búsqueda"), &q, move |name| {
                    let mut item = me.clone();
                    if !name.trim().is_empty() {
                        item.name = name.trim().to_string();
                    }
                    match waypoint_core::saved_searches::add(item) {
                        Ok(_) => {
                            let _ = sidebar.send(sidebar::SidebarMsg::Refresh);
                            s.input(AppMsg::ShowNotice("Búsqueda guardada en la barra lateral".to_string()));
                        }
                        Err(e) => s.input(AppMsg::ServiceFailed(format!("No se pudo guardar la búsqueda: {e}"))),
                    }
                });
            }
            AppMsg::RunSavedSearch(id) => {
                let Some(ss) = waypoint_core::saved_searches::get(&id) else { return };
                if !std::path::Path::new(&ss.folder).is_dir() {
                    sender.input(AppMsg::ServiceFailed("La carpeta de esa búsqueda ya no existe".to_string()));
                    return;
                }
                self.search_recursive = ss.recursive;
                self.search_content = ss.content;
                self.search_global = ss.global;
                self.search_case = ss.case_sensitive;
                self.search_regex = ss.regex;
                self.filter_type = ss.ftype;
                self.filter_size = ss.fsize;
                self.filter_date = ss.fdate;
                if self.mode != Mode::Folder || self.current_path != ss.folder {
                    self.navigate(ss.folder.clone(), &sender);
                }
                self.search_query = ss.query.clone();
                self.search_entry_widget.set_text(&ss.query);
                let folder = ss.folder.clone();
                self.load(&folder, &sender);
            }
            AppMsg::SetExtraColumn(kind) => {
                let mut p = preferences::load();
                p.extra_column = kind.clone();
                preferences::save(&p);
                self.extra_kind = kind;
                self.extra_shown = !self.extra_kind.is_empty();
                vlist::set_extra(&self.extra_kind, self.extra_shown);
                self.apply_responsive_columns();
                self.populate_active_factory(true);
            }
            AppMsg::ToggleCompact => {
                let mut p = preferences::load();
                p.compact_grid = !p.compact_grid;
                preferences::save(&p);
                vlist::set_compact(p.compact_grid);
                self.compact_grid = p.compact_grid;
                self.populate_active_factory(true);
            }
            AppMsg::ToggleSearchCase => {
                self.search_case = !self.search_case;
                let cur = self.current_path.clone();
                self.load(&cur, &sender);
            }
            AppMsg::ToggleSearchRegex => {
                self.search_regex = !self.search_regex;
                let cur = self.current_path.clone();
                self.load(&cur, &sender);
            }
            AppMsg::ToggleSearchGlobal => {
                self.search_global = !self.search_global;
                let cur = self.current_path.clone();
                self.load(&cur, &sender);
            }
            AppMsg::ToggleSearchContent => {
                self.search_content = !self.search_content;
                let cur = self.current_path.clone();
                self.load(&cur, &sender);
            }
            AppMsg::ToggleColModified => self.toggle_column_visible(0),
            AppMsg::ToggleColKind => self.toggle_column_visible(1),
            AppMsg::ToggleColSize => self.toggle_column_visible(2),
            AppMsg::ContentResized => self.apply_responsive_columns(),
            AppMsg::OpenAsAdmin => {
                if self.current_path.starts_with('/') {
                    sender.input(AppMsg::MountAndOpen(format!("admin://{}", self.current_path)));
                }
            }
            AppMsg::ContextToggleTag(tag) => {
                let paths = self.tag_targets();
                if !paths.is_empty() {
                    waypoint_core::tags::toggle_tag(&paths, tag);
                    sender.input(AppMsg::Refresh);
                    self.sidebar.emit(sidebar::SidebarMsg::Refresh);
                }
            }
            AppMsg::ContextClearTags => {
                let paths = self.tag_targets();
                if !paths.is_empty() {
                    waypoint_core::tags::clear_tags(&paths);
                    sender.input(AppMsg::Refresh);
                    self.sidebar.emit(sidebar::SidebarMsg::Refresh);
                }
            }
            AppMsg::ConnectServer => {
                let s = sender.clone();
                dialogs::connect_to_server(&self.window, move |uri| s.input(AppMsg::MountAndOpen(uri)));
            }
            AppMsg::MountAndOpen(uri) => {
                use gtk::gio;
                let file = gio::File::for_uri(&uri);
                let op = gtk::MountOperation::new(Some(&self.window));
                let (s, f2) = (sender.clone(), file.clone());
                sender.input(AppMsg::ShowNotice(format!("Conectando a {uri}…")));
                file.mount_enclosing_volume(gio::MountMountFlags::NONE, Some(&op), gio::Cancellable::NONE, move |res| {
                    let ok = match &res {
                        Ok(()) => true,
                        Err(e) => e.matches(gio::IOErrorEnum::AlreadyMounted),
                    };
                    if ok {
                        match f2.path() {
                            Some(p) => s.input(AppMsg::Navigate(p.to_string_lossy().to_string())),
                            None => s.input(AppMsg::ServiceFailed("Se conectó, pero el sistema no lo expone como carpeta (¿falta gvfs-fuse?)".to_string())),
                        }
                    } else if let Err(e) = res {
                        let hint = if e.matches(gio::IOErrorEnum::NotSupported) { " (¿falta instalar el soporte de ese tipo de servidor? en Arch: gvfs-smb, gvfs-mtp...)" } else { "" };
                        s.input(AppMsg::ServiceFailed(format!("No se pudo conectar: {}{hint}", e.message())));
                    }
                });
            }
            AppMsg::ToggleTreePanel => {
                self.tree_visible = !self.tree_visible;
                let mut p = preferences::load();
                p.tree_panel = self.tree_visible;
                preferences::save(&p);
                if self.tree_visible {
                    self.tree_panel.reveal(&self.current_path);
                }
            }
            AppMsg::ToggleInfoPanel => {
                self.info_visible = !self.info_visible;
                let mut p = preferences::load();
                p.info_panel = self.info_visible;
                preferences::save(&p);
                self.refresh_info_panel();
            }
            AppMsg::Undo | AppMsg::Redo => {
                let is_redo = matches!(msg, AppMsg::Redo);
                let stack = if is_redo { &mut self.redo_stack } else { &mut self.undo_stack };
                let Some(action) = stack.pop() else {
                    sender.input(AppMsg::ShowNotice(if is_redo { "No hay nada que rehacer" } else { "No hay nada que deshacer" }.to_string()));
                    return;
                };
                let s = sender.clone();
                std::thread::spawn(move || {
                    s.input(AppMsg::UndoDone(perform_undo(action), is_redo));
                });
            }
            AppMsg::UndoDone(result, was_redo) => match result {
                Ok(inverse) => {
                    // La inversa va a la pila contraria (sin tocar la de rehacer al deshacer).
                    if was_redo {
                        self.undo_stack.push(inverse);
                    } else {
                        self.redo_stack.push(inverse);
                    }
                    sender.input(AppMsg::ShowNotice(if was_redo { "Rehecho" } else { "Deshecho" }.to_string()));
                    let cur = self.current_path.clone();
                    self.load(&cur, &sender);
                }
                Err(e) => self.error = Some(format!("No se pudo {}: {e}", if was_redo { "rehacer" } else { "deshacer" })),
            },
            AppMsg::SetViewMode(mode) => {
                self.view_mode = mode;
                self.split_pane.emit(split_pane::SplitPaneMsg::SetViewGrid(mode == ViewMode::Grid));
                // Tamaño de ícono a un valor prolijo de cada modo —
                // sin esto, cambiar acá después de haber hecho zoom con
                // Ctrl+rueda (ver AppMsg::ZoomStep) dejaba un tamaño raro
                // a medio camino entre lista y grilla.
                self.icon_size = if mode == ViewMode::List { 20 } else { 48 };
                let mut p = preferences::load();
                p.view_mode = if mode == ViewMode::List { "list".to_string() } else { "grid".to_string() };
                p.icon_size = self.icon_size;
                preferences::save(&p);
                self.remember_current_folder_view();
                // Sin releer la carpeta — self.groups ya tiene todo,
                // populate_active_factory arma la vista que corresponda
                // sola a partir de ahí.
                self.smooth_repopulate(true);
                // Mismo motivo que handle_dir_load_done — cambiar de
                // vista repuebla la factory entera, y GTK deja una
                // selección espontánea en la primera fila si no se
                // limpia (diferido, ver deselect_all_deferred).
                self.deselect_all_deferred();
            }
            AppMsg::SetSort(field) => {
                if self.sort_field == field {
                    self.sort_ascending = !self.sort_ascending;
                } else {
                    self.sort_field = field;
                    self.sort_ascending = true;
                }
                // Pedido real (revisión de comodidad): "el orden no se
                // recuerda al reiniciar" — mismo mecanismo que view_mode.
                let mut p = preferences::load();
                p.sort_field = sort_field_name(self.sort_field).to_string();
                p.sort_ascending = self.sort_ascending;
                preferences::save(&p);
                self.remember_current_folder_view();
                self.sort_groups();
                self.smooth_repopulate(true);
                // Mismo motivo que SetViewMode/handle_dir_load_done.
                self.deselect_all_deferred();
            }
            AppMsg::DeselectAll => {
                // Los dos a la vez y sin mirar view_mode — barato, y así
                // no queda selección "fantasma" en la vista oculta si el
                // usuario cambia de lista a grilla (o viceversa) sin
                // deseleccionar antes.
                self.list_widget.unselect_all();
                self.grid_list.unselect_all();
            }
            AppMsg::SelectRowRange(lo, hi) => {
                self.list_widget.select_range(lo, hi);
            }
            AppMsg::ZoomStep(delta) => {
                // Paso fijo por "muesca" de rueda — pedido real: Ctrl+
                // rueda agranda/achica los íconos, y cruzar el umbral
                // mínimo/máximo entra o sale del modo lista sola, de
                // forma continua (mismo self.icon_size maneja las dos
                // vistas, populate_active_factory arma la que
                // corresponda).
                const STEP: i32 = 6;
                const THRESHOLD: i32 = 34; // <= esto es lista, > esto es grilla
                let step = if delta > 0.0 { STEP } else { -STEP };
                let new_size = (self.icon_size + step).clamp(16, 128);
                if new_size != self.icon_size {
                    self.icon_size = new_size;
                    self.view_mode = if self.icon_size <= THRESHOLD { ViewMode::List } else { ViewMode::Grid };
                    self.split_pane.emit(split_pane::SplitPaneMsg::SetViewGrid(self.view_mode == ViewMode::Grid));
                    // Bug real reportado: "hacer zoom in/out con ctrl +
                    // Scroll lagea bastante" — reconstruir TODA la
                    // factory (populate_active_factory) en CADA muesca de
                    // la rueda era carísimo, y un solo gesto de zoom
                    // dispara muchas muescas seguidas en poco tiempo. Acá
                    // se debounce: el tamaño de ícono ya quedó puesto
                    // arriba (así el widget "resize handle" en vivo — si
                    // algo lo mira — ve el valor al toque), pero la
                    // reconstrucción cara de verdad se pospone hasta que
                    // la rueda se queda quieta un rato. Mismo criterio
                    // "generación" que load_gen: si llega otra muesca
                    // antes de que se cumpla el timer, esta entrega
                    // vieja se descarta sola.
                    self.zoom_gen.set(self.zoom_gen.get() + 1);
                    let gen = self.zoom_gen.get();
                    let zoom_gen = self.zoom_gen.clone();
                    let s = sender.clone();
                    gtk::glib::source::timeout_add_local_once(std::time::Duration::from_millis(90), move || {
                        if zoom_gen.get() == gen {
                            s.input(AppMsg::ZoomSettled(gen));
                        }
                    });
                }
            }
            AppMsg::ZoomSettled(gen) => {
                if gen == self.zoom_gen.get() {
                    // Pedido real (revisión de comodidad): "el zoom no se
                    // recuerda al reiniciar" — se guarda recién acá
                    // (asentado, ver el debounce de ZoomStep) y no en
                    // cada muesca de rueda, mismo criterio que evita
                    // reconstruir la factory en cada una.
                    let mut p = preferences::load();
                    p.icon_size = self.icon_size;
                    p.view_mode = if self.view_mode == ViewMode::List { "list" } else { "grid" }.to_string();
                    preferences::save(&p);
                    self.remember_current_folder_view();
                    // Acordarse de la selección de ANTES de repoblar —
                    // a diferencia de navegar/ordenar/cambiar de vista,
                    // acercar/alejar con la rueda es la MISMA carpeta, no
                    // tiene sentido perder lo seleccionado por el solo
                    // hecho de haber hecho zoom (mismo motivo que
                    // reselect_by_paths ya usa para Ctrl+X).
                    let selected: Vec<String> = self.selected_entries().into_iter().map(|e| e.path).collect();
                    self.smooth_repopulate(true);
                    if selected.is_empty() {
                        self.deselect_all_deferred();
                    } else {
                        self.reselect_by_paths(&selected);
                    }
                }
            }
            AppMsg::ExternalChangeDetected(path) => {
                // Si para cuando llega esto ya se navegó a otro lado, o
                // no estamos mostrando una carpeta (Papelera/Apps...),
                // no hace nada — la próxima carpeta que se abra arranca
                // su propio watch_dir de cero (ver load()).
                if self.mode == Mode::Folder && path == self.current_path {
                    self.watch_gen.set(self.watch_gen.get() + 1);
                    let gen = self.watch_gen.get();
                    let watch_gen = self.watch_gen.clone();
                    let s = sender.clone();
                    gtk::glib::source::timeout_add_local_once(std::time::Duration::from_millis(400), move || {
                        if watch_gen.get() == gen {
                            s.input(AppMsg::Refresh);
                        }
                    });
                }
            }
            AppMsg::ThumbnailReady(gen, path, thumb_path) => {
                // Si ya se navegó a otro lado, esta miniatura es de una
                // carpeta que ya no se está mostrando — se descarta (el
                // archivo en disco queda igual, sirve la próxima vez que
                // se entre a esa carpeta, ver cached_thumbnail).
                if gen == self.load_gen {
                    let mut changed = false;
                    for g in &mut self.groups {
                        if g.primary.path == path {
                            g.primary.icon_path = Some(thumb_path.clone());
                            changed = true;
                        }
                        for s in &mut g.secondary {
                            if s.path == path {
                                s.icon_path = Some(thumb_path.clone());
                                changed = true;
                            }
                        }
                    }
                    // Varias miniaturas suelen llegar juntas: se junta todo en
                    // un solo repoblado (por diferencias, solo las filas que
                    // cambiaron) en vez de uno por miniatura.
                    if changed && !self.thumb_flush_pending.replace(true) {
                        let flag = self.thumb_flush_pending.clone();
                        let s = sender.clone();
                        gtk::glib::timeout_add_local_once(std::time::Duration::from_millis(150), move || {
                            flag.set(false);
                            s.input(AppMsg::PopulateActiveFactory);
                        });
                    }
                }
            }
            AppMsg::InstalledAppsReady(gen, view) => {
                if gen == self.installed_apps_gen {
                    self.populate_installed_apps_sections(&view, &sender);
                }
            }
            AppMsg::ToggleSplitView => {
                self.split_view = !self.split_view;
                // Que el panel de split arranque en la MISMA carpeta que
                // el principal, no siempre en Inicio (pedido real) — solo
                // al prenderlo, no cada vez que se apaga/prende de nuevo
                // sin querer perder por dónde había navegado el usuario ahí.
                if self.split_view {
                    self.split_pane.emit(split_pane::SplitPaneMsg::Navigate(self.current_path.clone()));
                    // Arranca partido justo a la mitad — pedido real:
                    // "debería ocupar la mitad exacto" (antes quedaba
                    // clavado en la posición mínima que GTK le calculaba
                    // solo, bien chica). width() ya es el ancho total del
                    // Paned, tenga o no end_child todavía en este momento.
                    let total = self.content_paned.width();
                    if total > 0 {
                        self.content_paned.set_position(total / 2);
                    }
                }
            }
            AppMsg::DirLoadBatch(gen, batch) => {
                self.handle_dir_load_batch(gen, batch);
            }
            AppMsg::DirLoadDone(gen, path, result) => {
                self.handle_dir_load_done(gen, path, result, &sender);
            }
            AppMsg::RecursiveSizeComputed(gen, total) => {
                if gen == self.load_gen {
                    self.recursive_total_size = Some(total);
                }
                // Si no coincide, se navegó a otro lado mientras se
                // calculaba — se descarta en silencio, la carpeta nueva
                // ya tiene su propio cálculo en camino (ver load()).
            }
            AppMsg::DroppedFromSplit(path) => {
                let dest = self.current_path.clone();
                let (paths, copy) = dnd::parse(&path);
                // Bug real reportado: "arrastrar un archivo y volverlo a
                // soltar en la misma carpeta (sin cambios) se reinicia
                // la carpeta igual". `move_paths` (core) ya trataba esto
                // como no-op de verdad (no renombra el archivo contra sí
                // mismo) — pero acá arriba SIEMPRE se mandaba a recargar
                // la carpeta apenas terminaba, sin mirar si en realidad
                // se movió algo. Si TODOS los archivos soltados ya
                // estaban en esta carpeta, ni vale la pena tirar el
                // hilo — nada va a cambiar.
                if paths.iter().all(|p| std::path::Path::new(p).parent() == Some(std::path::Path::new(&dest))) {
                    return;
                }
                // Corre en un hilo aparte (revisión a fondo) — antes esto
                // también se tragaba el error en silencio (.is_ok(), sin
                // avisar nada si fallaba) además de trabar la ventana.
                let s = sender.clone();
                std::thread::spawn(move || {
                    s.input(AppMsg::DropMoveDone(dnd::transfer_undoable(paths, dest, copy)));
                });
            }
            AppMsg::DroppedOnTab(idx, dragged) => {
                // Resuelve la carpeta ACTUAL de esa pestaña recién ACÁ
                // (no en el closure de rebuild_tab_bar) — ver el
                // comentario grande ahí, esto es lo que evita usar una
                // ruta vieja si esa pestaña navegó a otro lado desde que
                // se armó el botón.
                let dest = if idx == self.active_tab { self.current_path.clone() } else { self.tabs.get(idx).map(|t| t.path.clone()).unwrap_or_default() };
                sender.input(AppMsg::DroppedOnPath(dest, dragged));
            }
            AppMsg::DroppedOnPath(dest, dragged) => {
                if dest.is_empty() {
                    return;
                }
                let (paths, copy) = dnd::parse(&dragged);
                if paths.iter().any(|p| p == &dest) {
                    return; // soltar en la carpeta que ya es ESTA — no-op
                }
                // Mismo motivo que DroppedFromSplit — soltar sobre la
                // pestaña de la carpeta donde YA está el archivo no
                // debería recargar nada.
                if paths.iter().all(|p| std::path::Path::new(p).parent() == Some(std::path::Path::new(&dest))) {
                    return;
                }
                let s = sender.clone();
                std::thread::spawn(move || {
                    s.input(AppMsg::DropMoveDone(dnd::transfer_undoable(paths, dest, copy)));
                });
            }
            AppMsg::DropMoveDone(result) => {
                match result {
                    Err(e) => self.error = Some(format!("No se pudo mover: {e}")),
                    Ok(done) => {
                        match done {
                            dnd::Done::Moved(pairs) if !pairs.is_empty() => self.push_undo(UndoAction::Move(pairs)),
                            dnd::Done::Copied(pairs) if !pairs.is_empty() => self.push_undo(UndoAction::Copy(pairs.into_iter().map(|(_, copy)| copy).collect())),
                            _ => {}
                        }
                        let cur = self.current_path.clone();
                        self.load(&cur, &sender);
                    }
                }
            }
            AppMsg::CopySelected => {
                // cascade_move (no cascade_delete) — copiar es, en el
                // fondo, "esto va a terminar viviendo en otro lado", el
                // mismo criterio de "no separar" que mover/cortar.
                let paths = self.selected_paths_cascaded(|g| g.cascade_move);
                if !paths.is_empty() {
                    sysclip::publish(&paths, false);
                    self.clipboard = Some((ClipMode::Copy, paths));
                }
            }
            AppMsg::CutSelected => {
                let paths = self.selected_paths_cascaded(|g| g.cascade_move);
                if !paths.is_empty() {
                    sysclip::publish(&paths, true);
                    self.clipboard = Some((ClipMode::Cut, paths.clone()));
                    // Pedido real: "no está implementado lo de al darle
                    // cortar a un archivo, este se pone gris para
                    // indicar eso" — repuebla ya mismo para que el
                    // atenuado se note al toque, no recién en la
                    // siguiente carga de la carpeta.
                    self.smooth_repopulate(true);
                    self.reselect_by_paths(&paths);
                }
            }
            AppMsg::ContextCopy => {
                let paths = self.context_paths_cascaded(|g| g.cascade_move);
                if !paths.is_empty() {
                    sysclip::publish(&paths, false);
                    self.clipboard = Some((ClipMode::Copy, paths));
                }
            }
            AppMsg::ContextCut => {
                let paths = self.context_paths_cascaded(|g| g.cascade_move);
                if !paths.is_empty() {
                    sysclip::publish(&paths, true);
                    self.clipboard = Some((ClipMode::Cut, paths.clone()));
                    self.smooth_repopulate(true);
                    self.reselect_by_paths(&paths);
                }
            }
            AppMsg::ContextOpenWith => {
                if let Some(entry) = self.context_entry() {
                    self.show_open_with(entry, &sender);
                }
            }
            AppMsg::OpenWithApp(exec, path) => {
                self.open_with_popover.popdown();
                if let Err(e) = waypoint_core::apps::open_with(exec, path) {
                    self.error = Some(format!("No se pudo abrir con esa app: {e}"));
                }
            }
            AppMsg::SetDefaultAppForMime(mime, desktop_id) => {
                self.open_with_popover.popdown();
                match waypoint_core::apps::set_default_app_for_mime(mime, desktop_id) {
                    Ok(()) => sender.input(AppMsg::ShowNotice("App predeterminada actualizada".to_string())),
                    Err(e) => self.error = Some(format!("No se pudo cambiar la app predeterminada: {e}")),
                }
            }
            AppMsg::ContextAddBookmark => {
                if let Some(entry) = self.context_entry() {
                    if entry.is_dir {
                        let _ = waypoint_core::bookmarks::add_bookmark(entry.name, entry.path);
                        self.sidebar.emit(sidebar::SidebarMsg::Refresh);
                    }
                }
            }
            AppMsg::ContextExtract => {
                if let Some(entry) = self.context_entry() {
                    self.start_extract(entry.path, &sender);
                }
            }
            AppMsg::ExtractSelected => {
                if let Some(entry) = self.selected_entries().into_iter().find(|e| !e.is_dir && waypoint_core::archive::is_archive_extension(&e.path)) {
                    self.start_extract(entry.path, &sender);
                }
            }
            AppMsg::CompressSelected => {
                self.context_idx = None;
                let paths: Vec<String> = self.selected_entries().into_iter().map(|e| e.path).collect();
                if paths.is_empty() {
                    return;
                }
                let base_name = if paths.len() == 1 {
                    std::path::Path::new(&paths[0]).file_stem().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "Comprimido".to_string())
                } else {
                    "Comprimido".to_string()
                };
                let unique_name = fs_ops::unique_create_name(&self.current_path, &format!("{base_name}.zip"));
                let dest = std::path::Path::new(&self.current_path).join(unique_name);
                self.run_or_queue(&sender, move |me, sender| {
                    let dest = fs_ops::fresh_path(&dest);
                    let s = sender.clone();
                    let progress = me.start_op_progress(sender, "Comprimiendo…", &dest.to_string_lossy());
                std::thread::spawn(move || {
                    let result = waypoint_core::archive::compress_paths(&paths, &dest.to_string_lossy(), Some(&progress)).map(|()| dest.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default());
                    if result.is_err() {
                        let _ = std::fs::remove_file(&dest);
                    }
                    s.input(AppMsg::CompressDone(result));
                });
                });
            }
            AppMsg::ContextShareEmail => {
                if let Some(entry) = self.context_entry() {
                    if let Err(e) = waypoint_core::share::share_via_email(entry.path) {
                        self.error = Some(format!("No se pudo compartir por correo: {e}"));
                    }
                }
            }
            AppMsg::ContextShareBluetooth => {
                if let Some(entry) = self.context_entry() {
                    if let Err(e) = waypoint_core::share::share_via_bluetooth(entry.path) {
                        self.error = Some(format!("No se pudo compartir por Bluetooth: {e}"));
                    }
                }
            }
            AppMsg::ContextShareKdeConnect => {
                if let Some(entry) = self.context_entry() {
                    self.show_kdeconnect_share(entry.path);
                }
            }
            AppMsg::OpenIconThemes => {
                let s = sender.clone();
                let sidebar_sender = self.sidebar.sender().clone();
                icon_theme_dialog::show_icon_theme_manager(&self.window, move || {
                    s.input(AppMsg::Refresh);
                    sidebar_sender.emit(sidebar::SidebarMsg::Refresh);
                });
            }
            AppMsg::OpenDiskUsage => {
                utility_dialogs::show_disk_usage(&self.window, self.current_path.clone());
            }
            AppMsg::OpenPreferencesWindow => {
                let s1 = sender.clone();
                let s2 = sender.clone();
                let s3 = sender.clone();
                let s4 = sender.clone();
                let s5 = sender.clone();
                let s6 = sender.clone();
                let s7 = sender.clone();
                let s8 = sender.clone();
                let s9 = sender.clone();
                let s10 = sender.clone();
                let startup_folder = preferences::load().startup_folder;
                let two_rows = self.two_rows;
                let s11 = sender.clone();
                preferences_window::show(
                    &self.window,
                    &self.theme_pref,
                    &self.winbtn_pref,
                    &startup_folder,
                    two_rows,
                    preferences_window::PrefsCallbacks {
                        on_set_theme: Rc::new(move |t| s1.input(AppMsg::SetTheme(t))),
                        on_set_winbtn: Rc::new(move |w| s2.input(AppMsg::SetWindowButtonStyle(w))),
                        on_set_startup_folder: Rc::new(move |f| s9.input(AppMsg::SetStartupFolder(f))),
                        on_set_two_rows: Rc::new(move |v| s10.input(AppMsg::SetTwoRowLayout(v))),
                        on_prefs_changed: Rc::new(move || s11.input(AppMsg::PrefsChanged)),
                        on_open_default_app: Rc::new(move || s3.input(AppMsg::OpenDefaultAppSettings)),
                        on_open_icon_themes: Rc::new(move || s4.input(AppMsg::OpenIconThemes)),
                        on_open_disk_usage: Rc::new(move || s5.input(AppMsg::OpenDiskUsage)),
                        on_open_duplicates: Rc::new(move || s6.input(AppMsg::OpenDuplicates)),
                        on_open_rules: Rc::new(move || s7.input(AppMsg::OpenRulesManager)),
                        on_open_updater: Rc::new(move || s8.input(AppMsg::OpenDevUpdater)),
                    },
                );
            }
            AppMsg::OpenDuplicates => {
                let s = sender.clone();
                utility_dialogs::show_duplicates(&self.window, self.current_path.clone(), move || {
                    s.input(AppMsg::Refresh);
                });
            }
            AppMsg::NewTab => {
                // Pedido real (revisión de comodidad): "'Nueva pestaña'
                // siempre abre Inicio en vez de la carpeta actual" — antes
                // el botón '+'/Ctrl+T siempre iba a Inicio sin importar
                // dónde estuviera parado el usuario, a diferencia de
                // Dolphin/GNOME Files (una pestaña nueva duplica la
                // ubicación actual). "Abrir en pestaña nueva" del menú
                // contextual (NewTabAt) ya hacía esto bien para una
                // carpeta puntual — ahora el '+'/Ctrl+T genérico usa el
                // mismo mecanismo con la carpeta donde ya se está parado.
                // Pedido real (nuevo): una pestaña nueva abre la carpeta predeterminada
                // de inicio (Preferencias, General), no la carpeta donde se está parado.
                // Para clonar la pestaña actual está "Duplicar pestaña" (Ctrl+D).
                let prefs = preferences::load();
                let start = if !prefs.startup_folder.is_empty() && std::path::Path::new(&prefs.startup_folder).is_dir() {
                    prefs.startup_folder
                } else {
                    waypoint_core::user_dirs::get_user_dirs().home
                };
                sender.input(AppMsg::NewTabAt(start));
            }
            AppMsg::DuplicateTab(idx) => {
                let idx = if idx == usize::MAX { self.active_tab } else { idx };
                let Some(path) = self.tab_paths.borrow().get(idx).cloned() else { return };
                self.tabs[self.active_tab] = TabState { path: self.current_path.clone(), back: self.back.clone(), forward: self.forward.clone() };
                let at = (idx + 1).min(self.tabs.len());
                self.tabs.insert(at, TabState { path: path.clone(), back: Vec::new(), forward: Vec::new() });
                self.active_tab = at;
                self.back.clear();
                self.forward.clear();
                self.force_tab_rebuild.set(true);
                self.load(&path, &sender);
            }
            AppMsg::ExternalShow(paths, select) => {
                self.window.present();
                for p in paths {
                    if select {
                        sender.input(AppMsg::NavigateInNewTab(p));
                    } else {
                        sender.input(AppMsg::NewTabAt(p));
                    }
                }
            }
            AppMsg::ReorderTab(from, to) => {
                self.tab_reordered = true;
                if from == to || from >= self.tabs.len() || to >= self.tabs.len() {
                    return;
                }
                self.tabs[self.active_tab] = TabState { path: self.current_path.clone(), back: self.back.clone(), forward: self.forward.clone() };
                let moved = self.tabs.remove(from);
                self.tabs.insert(to, moved);
                // La pestaña activa se queda siendo la misma, en su nueva posición.
                self.active_tab = if self.active_tab == from {
                    to
                } else if from < self.active_tab && to >= self.active_tab {
                    self.active_tab - 1
                } else if from > self.active_tab && to <= self.active_tab {
                    self.active_tab + 1
                } else {
                    self.active_tab
                };
                // Las pastillas guardan su índice: hay que recrearlas.
                self.force_tab_rebuild.set(true);
                self.rebuild_tab_bar(&sender);
            }
            AppMsg::TabDragEnded(idx, nonce) => {
                if self.tab_reordered {
                    self.tab_reordered = false;
                    return;
                }
                if self.tab_dropped_here {
                    self.tab_dropped_here = false;
                    return;
                }
                // Se soltó afuera de esta ventana: se espera un instante el aviso de otra
                // ventana de Explorador que la haya aceptado; si no llega, se abre en una nueva.
                let s = sender.clone();
                gtk::glib::timeout_add_local_once(std::time::Duration::from_millis(350), move || {
                    s.input(AppMsg::TabHandshake(idx, nonce));
                });
            }
            AppMsg::TabDroppedOnOwnWindow => {
                self.tab_dropped_here = true;
            }
            AppMsg::TabHandshake(idx, nonce) => {
                let marker = dnd::tab_accept_marker(&nonce);
                if marker.exists() {
                    let _ = std::fs::remove_file(&marker);
                    // Otra ventana la aceptó: acá se cierra (o la ventana entera si era la única).
                    if self.tabs.len() > 1 {
                        sender.input(AppMsg::CloseTab(idx));
                    } else {
                        self.window.close();
                    }
                } else {
                    sender.input(AppMsg::TearOutTab(idx));
                }
            }
            AppMsg::NavigateInNewTab(path) => {
                let p = std::path::Path::new(&path);
                if p.is_file() {
                    if let Some(parent) = p.parent() {
                        self.pending_select_after_load = Some(path.clone());
                        sender.input(AppMsg::NewTabAt(parent.to_string_lossy().to_string()));
                        return;
                    }
                }
                sender.input(AppMsg::NewTabAt(path));
            }
            AppMsg::NewTabAt(path) => {
                self.tabs[self.active_tab] = TabState { path: self.current_path.clone(), back: self.back.clone(), forward: self.forward.clone() };
                self.tabs.push(TabState { path: path.clone(), back: Vec::new(), forward: Vec::new() });
                self.active_tab = self.tabs.len() - 1;
                self.back.clear();
                self.forward.clear();
                self.load(&path, &sender);
            }
            AppMsg::SwitchTab(idx) => {
                if idx != self.active_tab && idx < self.tabs.len() {
                    self.tabs[self.active_tab] = TabState { path: self.current_path.clone(), back: self.back.clone(), forward: self.forward.clone() };
                    self.active_tab = idx;
                    let t = self.tabs[idx].clone();
                    self.back = t.back;
                    self.forward = t.forward;
                    self.load(&t.path, &sender);
                }
            }
            AppMsg::NextTab => {
                let next = (self.active_tab + 1) % self.tabs.len();
                sender.input(AppMsg::SwitchTab(next));
            }
            AppMsg::PrevTab => {
                let prev = if self.active_tab == 0 { self.tabs.len() - 1 } else { self.active_tab - 1 };
                sender.input(AppMsg::SwitchTab(prev));
            }
            AppMsg::CloseActiveTab => {
                // Con una sola pestaña, Ctrl+W cierra la ventana (y la app si era la última).
                if self.tabs.len() <= 1 {
                    self.window.close();
                } else {
                    sender.input(AppMsg::CloseTab(self.active_tab));
                }
            }
            AppMsg::CloseTab(idx) => {
                if self.tabs.len() > 1 && idx < self.tabs.len() {
                    self.tabs[self.active_tab] = TabState { path: self.current_path.clone(), back: self.back.clone(), forward: self.forward.clone() };
                    self.closed_tabs.push(self.tabs[idx].path.clone());
                    self.tab_close_hint.set(Some(idx));
                    self.tabs.remove(idx);
                    if idx == self.active_tab {
                        self.active_tab = idx.min(self.tabs.len() - 1);
                        let t = self.tabs[self.active_tab].clone();
                        self.back = t.back;
                        self.forward = t.forward;
                        self.load(&t.path, &sender);
                    } else {
                        // Bug real: acá faltaba el caso "se cerró una
                        // pestaña DESPUÉS de la activa" (idx > active_tab)
                        // — ni se corría load() (la activa no cambió) ni
                        // se llamaba rebuild_tab_bar(), así que la barra
                        // se quedaba con una pastilla vieja/de más, con el
                        // índice capturado en sus closures ahora apuntando
                        // a la pestaña vecina equivocada.
                        if idx < self.active_tab {
                            self.active_tab -= 1;
                        }
                        self.rebuild_tab_bar(&sender);
                    }
                }
            }
            AppMsg::TearOutTab(idx) => {
                // La carpeta se resuelve ACÁ, no en el closure del botón —
                // ver el comentario en rebuild_tab_bar: una ruta capturada al
                // armar la pastilla quedaba vieja si la pestaña navegó
                // después (bug real: "abrir en ventana nueva" abría otra
                // carpeta).
                let path = if idx == self.active_tab {
                    self.current_path.clone()
                } else {
                    self.tabs.get(idx).map(|t| t.path.clone()).unwrap_or_default()
                };
                if path.is_empty() {
                    return;
                }
                if let Ok(exe) = std::env::current_exe() {
                    let _ = std::process::Command::new(exe).arg(&path).spawn();
                }
                // Si era la única pestaña no hay de dónde "sacarla" — la
                // ventana nueva queda igual, esta se queda como estaba.
                if self.tabs.len() > 1 && idx < self.tabs.len() {
                    self.tabs[self.active_tab] = TabState { path: self.current_path.clone(), back: self.back.clone(), forward: self.forward.clone() };
                    self.tabs.remove(idx);
                    if idx == self.active_tab {
                        self.active_tab = idx.min(self.tabs.len() - 1);
                        let t = self.tabs[self.active_tab].clone();
                        self.back = t.back;
                        self.forward = t.forward;
                        self.load(&t.path, &sender);
                    } else {
                        // Mismo bug/arreglo que CloseTab — ver el comentario ahí.
                        if idx < self.active_tab {
                            self.active_tab -= 1;
                        }
                        self.rebuild_tab_bar(&sender);
                    }
                }
            }
            AppMsg::SetTheme(theme) => {
                preferences::apply_theme(&theme);
                let mut p = preferences::load();
                p.theme = theme.clone();
                preferences::save(&p);
                self.theme_pref = theme;
            }
            AppMsg::SetStartupFolder(folder) => {
                let mut p = preferences::load();
                p.startup_folder = folder;
                preferences::save(&p);
            }
            AppMsg::SetWindowButtonStyle(style) => {
                preferences::apply_window_buttons(&self.headerbar, &style);
                let mut p = preferences::load();
                p.window_buttons = style.clone();
                preferences::save(&p);
                self.winbtn_pref = style;
            }
            AppMsg::OpenDefaultAppSettings => {
                preferences::show_default_app_settings(&self.window);
            }
            AppMsg::OpenShortcuts => {
                dialogs::show_shortcuts(&self.window);
            }
            AppMsg::QuickGo => {
                // Candidatas: recientes, marcadores, y las carpetas de tu usuario hasta 2 niveles.
                let mut seen = std::collections::HashSet::new();
                let mut cands: Vec<String> = Vec::new();
                let mut add = |p: String| {
                    if seen.insert(p.clone()) {
                        cands.push(p);
                    }
                };
                for p in waypoint_core::recents::recent_folders(30, &[]) {
                    add(p);
                }
                for b in waypoint_core::bookmarks::list_bookmarks() {
                    add(b.path);
                }
                let home = waypoint_core::user_dirs::get_user_dirs().home;
                add(home.clone());
                let mut level = vec![home];
                for _ in 0..2 {
                    let mut next = Vec::new();
                    for dir in &level {
                        let Ok(rd) = std::fs::read_dir(dir) else { continue };
                        for e in rd.flatten() {
                            let name = e.file_name().to_string_lossy().to_string();
                            if name.starts_with('.') || !e.file_type().is_ok_and(|t| t.is_dir()) {
                                continue;
                            }
                            let p = e.path().to_string_lossy().to_string();
                            add(p.clone());
                            next.push(p);
                            if next.len() > 4000 {
                                break;
                            }
                        }
                    }
                    level = next;
                }
                let s = sender.clone();
                dialogs::quick_go(&self.window, cands, move |p| s.input(AppMsg::Navigate(p)));
            }
            AppMsg::OpenRulesManager => {
                let s = sender.clone();
                rules_dialog::show_rules_manager(&self.window, move || s.input(AppMsg::Refresh));
            }
            AppMsg::OpenDevUpdater => {
                preferences::show_dev_updater(&self.window);
            }
            AppMsg::SearchChanged(q) => {
                // Limpiar el cuadro por código al cambiar de carpeta también avisa acá: sin
                // este corte se recargaba la carpeta recién abierta y se perdía la selección.
                if q == self.search_query {
                    return;
                }
                self.search_query = q;
                // Debounce: el texto queda aplicado al toque, pero la carga
                // real de la búsqueda se difiere 300 ms desde la última
                // tecla. En modo Papelera sería barato sin debounce (filtra
                // en memoria), pero unificar el camino evita que el filtro
                // de la papelera "corra por tecla" y repinte a cada letra.
                self.search_gen.set(self.search_gen.get() + 1);
                let gen = self.search_gen.get();
                let search_gen = self.search_gen.clone();
                let s = sender.clone();
                gtk::glib::source::timeout_add_local_once(std::time::Duration::from_millis(300), move || {
                    if search_gen.get() == gen {
                        s.input(AppMsg::SearchSettled);
                    }
                });
            }
            AppMsg::SearchSettled => {
                match self.mode {
                    Mode::Folder => {
                        let cur = self.current_path.clone();
                        self.load(&cur, &sender);
                    }
                    // Pedido real (dos veces): "sigue sin haber barra de
                    // búsqueda en la papelera". Antes esto no hacía nada
                    // en modo Papelera — self.current_path ahí es el
                    // string literal "Papelera" (ver AppMsg::OpenTrash),
                    // no una ruta real, y load() la intentaba leer como
                    // carpeta igual, tirando "esa carpeta no existe". La
                    // papelera no es una carpeta navegable, pero SÍ se
                    // puede filtrar por nombre sobre lo que ya se cargó
                    // (ver reload_trash) — no hace falta ninguna carpeta
                    // real de por medio para eso.
                    Mode::Trash => self.reload_trash(),
                }
            }
            AppMsg::Paste => {
                // El portapapeles del sistema manda (lo que se copió afuera
                // o en otra ventana); si no hay archivos ahí, vale el interno
                // (rutas dentro de comprimidos, que no son archivos reales).
                let internal_virtual = self.clipboard.as_ref().is_some_and(|(_, ps)| ps.iter().any(|p| waypoint_core::archive::parse_virtual_path(p).is_some()));
                if internal_virtual {
                    sender.input(AppMsg::PasteInternal);
                } else {
                    let s = sender.clone();
                    sysclip::read(move |found| match found {
                        Some((cut, paths)) => s.input(AppMsg::PasteFromSystem(cut, paths)),
                        None => s.input(AppMsg::PasteInternal),
                    });
                }
            }
            AppMsg::PasteFromSystem(cut, paths) => {
                self.clipboard = Some((if cut { ClipMode::Cut } else { ClipMode::Copy }, paths));
                sender.input(AppMsg::PasteInternal);
            }
            AppMsg::PasteInternal => {
                if let Some((mode, paths)) = self.clipboard.clone() {
                    let dest = self.current_path.clone();
                    let dest_virtual = waypoint_core::archive::parse_virtual_path(&dest);
                    let src_virtual = paths.first().and_then(|p| waypoint_core::archive::parse_virtual_path(p));

                    match (src_virtual, dest_virtual) {
                        // Origen y destino los DOS adentro de un
                        // comprimido (mismo comprimido o distinto) —
                        // extraer a una carpeta temporal y de ahí
                        // agregar al destino, sin pasar por la carpeta
                        // actual del usuario para nada. Si es Cortar,
                        // recién se borra del ORIGEN una vez que agregar
                        // al destino salió bien — nunca antes, así una
                        // falla a mitad de camino no pierde nada.
                        (Some((src_archive, _)), Some((dest_archive, dest_internal))) => {
                            // Corre en un hilo aparte (revisión a fondo:
                            // esto podía trabar la ventana entera con
                            // comprimidos grandes) — PasteArchiveDone
                            // aplica el resultado ya en el hilo de GTK.
                            let internals: Vec<String> = paths.iter().filter_map(|p| waypoint_core::archive::parse_virtual_path(p)).map(|(_, i)| i).collect();
                            self.busy_label = Some(if matches!(mode, ClipMode::Cut) { "Moviendo…".to_string() } else { "Copiando…".to_string() });
                            self.busy_flag.set(true);
                            let s = sender.clone();
                            std::thread::spawn(move || {
                                let tmp = std::env::temp_dir().join("waypoint-archive-move").join(uuid::Uuid::new_v4().to_string());
                                let result = waypoint_core::archive::extract_entries(&src_archive, &internals, &tmp.to_string_lossy())
                                    .and_then(|_| {
                                        // extract_entries preserva la ruta
                                        // COMPLETA de cada `i` adentro de
                                        // `tmp` (ej. "Carlos Duty/audios/
                                        // foo.mp3", no solo "foo.mp3") — acá
                                        // se apunta directo a esa ruta
                                        // completa por cada selección;
                                        // add_entries ya se encarga de tomar
                                        // solo su nombre propio (file_name())
                                        // al agregarla, sin arrastrar a sus
                                        // carpetas ancestras.
                                        let sources: Vec<String> = internals.iter().map(|i| tmp.join(i).to_string_lossy().to_string()).collect();
                                        waypoint_core::archive::add_entries(&dest_archive, &sources, &dest_internal)
                                    });
                                let _ = std::fs::remove_dir_all(&tmp);
                                let mut clear_clipboard = false;
                                let outcome: Result<(), String> = match result {
                                    Err(e) => Err(format!("No se pudo mover/copiar entre comprimidos: {e}")),
                                    Ok(()) => {
                                        if matches!(mode, ClipMode::Cut) {
                                            clear_clipboard = true;
                                            match waypoint_core::archive::delete_entries(&src_archive, &internals) {
                                                Err(e) => Err(format!("Se copió al destino, pero no se pudo borrar del comprimido de origen: {e}")),
                                                Ok(()) => Ok(()),
                                            }
                                        } else {
                                            Ok(())
                                        }
                                    }
                                };
                                s.input(AppMsg::PasteArchiveDone(outcome, clear_clipboard));
                            });
                        }
                        // Origen real, destino ADENTRO de un comprimido —
                        // pedido real: "poder cortar/pegar directamente,
                        // sin estar abriendo ventanas extras de otras
                        // apps". `add_entries` sigue los archivos reales
                        // (no hace falta pasar por una carpeta temporal
                        // acá, eso ya lo maneja archive.rs con symlinks).
                        // Si es Cortar, recién se borra el original real
                        // una vez que agregar al comprimido salió bien —
                        // a la papelera, no un borrado permanente (mismo
                        // criterio "red de seguridad" que Eliminar).
                        (None, Some((dest_archive, dest_internal))) => {
                            self.busy_label = Some(if matches!(mode, ClipMode::Cut) { "Moviendo…".to_string() } else { "Copiando…".to_string() });
                            self.busy_flag.set(true);
                            let s = sender.clone();
                            std::thread::spawn(move || {
                                let mut clear_clipboard = false;
                                let outcome: Result<(), String> = match waypoint_core::archive::add_entries(&dest_archive, &paths, &dest_internal) {
                                    Err(e) => Err(format!("No se pudo agregar al comprimido: {e}")),
                                    Ok(()) => {
                                        if matches!(mode, ClipMode::Cut) {
                                            clear_clipboard = true;
                                            match fs_ops::delete_to_trash(paths) {
                                                Err(e) => Err(format!("Se agregó al comprimido, pero no se pudo borrar el original: {e}")),
                                                Ok(()) => Ok(()),
                                            }
                                        } else {
                                            Ok(())
                                        }
                                    }
                                };
                                s.input(AppMsg::PasteArchiveDone(outcome, clear_clipboard));
                            });
                        }
                        // Origen ADENTRO de un comprimido, destino real —
                        // copiar hacia afuera (ya soportado desde antes).
                        // Si es Cortar Y el comprimido de origen soporta
                        // escritura, también se borra de ahí adentro una
                        // vez que la copia hacia afuera salió bien — así
                        // Cortar se comporta como cortar de verdad, no
                        // como una copia disfrazada.
                        (Some((archive_path, _)), None) => {
                            let internals: Vec<String> = paths.iter().filter_map(|p| waypoint_core::archive::parse_virtual_path(p)).map(|(_, internal)| internal).collect();
                            self.busy_label = Some(if matches!(mode, ClipMode::Cut) { "Moviendo…".to_string() } else { "Copiando…".to_string() });
                            self.busy_flag.set(true);
                            let s = sender.clone();
                            let dest = dest.clone();
                            std::thread::spawn(move || {
                                let mut clear_clipboard = false;
                                let outcome: Result<(), String> = match waypoint_core::archive::extract_entries(&archive_path, &internals, &dest) {
                                    Err(e) => Err(format!("No se pudo copiar desde el comprimido: {e}")),
                                    Ok(()) => {
                                        if matches!(mode, ClipMode::Cut) {
                                            clear_clipboard = true;
                                            if waypoint_core::archive::supports_write(&archive_path) {
                                                match waypoint_core::archive::delete_entries(&archive_path, &internals) {
                                                    Err(e) => Err(format!("Se copió afuera, pero no se pudo borrar del comprimido: {e}")),
                                                    Ok(()) => Ok(()),
                                                }
                                            } else {
                                                Ok(())
                                            }
                                        } else {
                                            Ok(())
                                        }
                                    }
                                };
                                s.input(AppMsg::PasteArchiveDone(outcome, clear_clipboard));
                            });
                        }
                        // Origen y destino los DOS reales — el caso de
                        // siempre. Pedido real (revisión a fondo de UX):
                        // "copiar/mover nunca pregunta si reemplazar" —
                        // antes esto auto-renombraba en silencio ante
                        // CUALQUIER choque de nombre, sin ninguna forma
                        // de decir "no, reemplazalo de verdad". Ahora se
                        // pregunta primero si hace falta.
                        (None, None) => {
                            let conflicts = fs_ops::find_paste_conflicts(&paths, &dest);
                            if conflicts.is_empty() {
                                let plan = paths.into_iter().map(|p| (p, fs_ops::ConflictMode::AutoRename)).collect();
                                sender.input(AppMsg::PerformPasteReal(mode, plan, dest));
                            } else {
                                let infos = fs_ops::describe_paste_conflicts(&paths, &dest);
                                let s = sender.clone();
                                let dest_for_dialog = dest.clone();
                                dialogs::show_conflicts(&self.window, &dest_for_dialog, infos, move |choices| {
                                    // Lo que no tuvo conflicto se copia/mueve igual (nombre libre).
                                    let plan: Vec<(String, fs_ops::ConflictMode)> =
                                        paths.iter().map(|p| (p.clone(), choices.get(p).copied().unwrap_or(fs_ops::ConflictMode::AutoRename))).collect();
                                    s.input(AppMsg::PerformPasteReal(mode, plan, dest.clone()));
                                });
                            }
                        }
                    }
                }
            }
            AppMsg::ProgressTick => {
                if let Some(p) = &self.op_progress {
                    taskbar::set_progress(Some(p.fraction()));
                }
            }
            AppMsg::PrefsChanged => {
                let p = preferences::load();
                // Mostrar/ocultar Recientes en el panel lateral (rebuild solo si cambió).
                self.sidebar.emit(sidebar::SidebarMsg::RecentsPrefChanged);
                self.list_widget.set_single_click(p.single_click_open);
                self.grid_list.set_single_click(p.single_click_open);
                Self::apply_density(self.window.upcast_ref(), &p.density);
                self.apply_context_hidden(&p.context_hidden);
                let old_date = format::date_format_id();
                format::set_date_format(&p.date_format);
                if format::date_format_id() != old_date {
                    self.populate_active_factory(true);
                }
                if self.folders_first != p.folders_first {
                    self.folders_first = p.folders_first;
                    self.sort_groups();
                    self.populate_active_factory(true);
                }
            }
            AppMsg::CancelOperation => {
                if let Some(p) = &self.op_progress {
                    p.cancel();
                }
            }
            AppMsg::PerformPasteReal(mode, plan, dest) => {
                self.run_or_queue(&sender, move |me, sender| {
                let had_overwrite = plan.iter().any(|(_, m)| *m == fs_ops::ConflictMode::Overwrite);
                me.busy_label = Some(if matches!(mode, ClipMode::Cut) { "Moviendo…".to_string() } else { "Copiando…".to_string() });
                me.busy_flag.set(true);
                let progress = std::sync::Arc::new(fs_ops::OpProgress::default());
                me.op_progress = Some(progress.clone());
                // Repinta la barra ~7 veces por segundo mientras dure.
                {
                    let s = sender.clone();
                    let watch = progress.clone();
                    gtk::glib::timeout_add_local(std::time::Duration::from_millis(150), move || {
                        if std::sync::Arc::strong_count(&watch) <= 2 {
                            return gtk::glib::ControlFlow::Break; // terminó: solo quedan este y el modelo (o ninguno)
                        }
                        s.input(AppMsg::ProgressTick);
                        gtk::glib::ControlFlow::Continue
                    });
                }
                let s = sender.clone();
                std::thread::spawn(move || {
                    let result = match mode {
                        ClipMode::Copy => fs_ops::copy_paths_plan(plan, dest, Some(&progress)),
                        ClipMode::Cut => fs_ops::move_paths_plan(plan, dest, Some(&progress)),
                    };
                    s.input(AppMsg::PasteRealDone(result, mode, had_overwrite));
                });
                });
            }
            AppMsg::PasteRealDone(result, mode, had_overwrite) => {
                self.op_progress = None;
                taskbar::set_progress(None);
                if result.is_ok() && !self.window.is_active() {
                    let what = if matches!(mode, ClipMode::Cut) { "Se terminó de mover" } else { "Se terminó de copiar" };
                    taskbar::notify("Waypoint Explorer", what);
                }
                self.busy_label = None;
                self.busy_flag.set(false);
                self.next_queued();
                match result {
                    Err(e) => self.error = Some(format!("No se pudo pegar: {e}")),
                    Ok(pairs) => {
                        if matches!(mode, ClipMode::Copy) && !pairs.is_empty() && preferences::load().verify_copies {
                            sender.input(AppMsg::ShowNotice("Verificando la copia…".to_string()));
                            let (s, pairs) = (sender.clone(), pairs.clone());
                            std::thread::spawn(move || s.input(AppMsg::VerifyDone(fs_ops::verify_copies(&pairs))));
                        }
                        if matches!(mode, ClipMode::Cut) {
                            self.clipboard = None;
                            sysclip::clear();
                            // Sin grabar undo si hubo Overwrite de por medio
                            // — lo que se pisó ya se fue a la papelera, y
                            // este diseño de Ctrl+Z no sabe traerlo de
                            // vuelta también (ver el comentario grande en
                            // UndoAction) — mejor no ofrecer un "deshacer"
                            // que deja las cosas a medias.
                            if !pairs.is_empty() && !had_overwrite {
                                self.push_undo(UndoAction::Move(pairs));
                            }
                        } else if !pairs.is_empty() && !had_overwrite {
                            self.push_undo(UndoAction::Copy(pairs.into_iter().map(|(_, copy)| copy).collect()));
                        }
                    }
                }
                let cur = self.current_path.clone();
                self.load(&cur, &sender);
            }
            AppMsg::VerifyDone(result) => match result {
                Ok(n) => sender.input(AppMsg::ShowNotice(format!("Copia verificada: {n} archivo(s) idénticos al original"))),
                Err(e) => self.error = Some(e),
            },
            AppMsg::PasteArchiveDone(result, clear_clipboard) => {
                self.busy_label = None;
                self.busy_flag.set(false);
                if let Err(e) = result {
                    self.error = Some(e);
                }
                if clear_clipboard {
                    self.clipboard = None;
                    sysclip::clear();
                }
                let cur = self.current_path.clone();
                self.load(&cur, &sender);
            }
        }
    }
}

impl AppModel {
    /// Abre una entrada del listado: carpeta → navegar, comprimido → entrar
    /// a navegarlo como carpeta virtual, archivo adentro de un comprimido →
    /// extraer a temp y abrir, lo demás → abrir con la app asociada.
    fn activate_entry(&mut self, entry: EntryMeta, sender: &ComponentSender<Self>) {
        // Ventana anti-duplicados (ver el comentario del campo
        // last_activation): misma ruta activada de nuevo dentro de 500ms
        // se ignora — un triple clic es DOS activaciones para GTK, no una.
        const ACTIVATION_DEBOUNCE: std::time::Duration = std::time::Duration::from_millis(500);
        if let Some((when, path)) = &self.last_activation {
            if *path == entry.path && when.elapsed() < ACTIVATION_DEBOUNCE {
                return;
            }
        }
        self.last_activation = Some((std::time::Instant::now(), entry.path.clone()));
        if entry.is_dir {
            self.navigate(entry.path, sender);
        } else if let Some((archive_path, internal)) = waypoint_core::archive::parse_virtual_path(&entry.path) {
            // Archivo ADENTRO de un comprimido — pedido real:
            // "sin estar abriendo ventanas extras de otras
            // apps". Se extrae solo ESE archivo a un temp
            // propio y se abre igual que cualquier otro (el
            // "Abrir" real corre sobre la copia extraída, no
            // hay forma de editar directo adentro de un zip).
            match waypoint_core::archive::extract_single_to_temp(&archive_path, &internal) {
                Ok(real_path) => {
                    let _ = fs_ops::open_path(real_path);
                }
                Err(e) => self.error = Some(format!("No se pudo extraer para abrir: {e}")),
            }
        } else if waypoint_core::archive::is_archive_extension(&entry.path) {
            // Pedido real: "poder acceder a ellos como
            // carpetas" — doble clic en un .zip/.7z/etc ya NO
            // abre una app externa (Ark/File Roller), entra
            // a navegarlo acá mismo, como una carpeta más.
            self.navigate(waypoint_core::archive::make_virtual_root(&entry.path), sender);
        } else if Self::is_executable_script(&entry.path) {
            // Script con el permiso de ejecución puesto: preguntar si se corre o se abre como texto.
            let (run_path, open_path) = (entry.path.clone(), entry.path.clone());
            dialogs::confirm_two_choices(
                &self.window,
                crate::i18n::tr("Archivo ejecutable"),
                &crate::i18n::tr_dyn(&format!("«{}» es un script ejecutable. ¿Qué querés hacer?", entry.name)),
                crate::i18n::tr("Ejecutar en terminal"),
                move || {
                    let _ = waypoint_core::terminal::run_in_terminal(run_path.clone());
                },
                crate::i18n::tr("Abrir como texto"),
                move || {
                    let _ = fs_ops::open_path(open_path.clone());
                },
            );
        } else {
            let _ = fs_ops::open_path(entry.path);
        }
    }

    /// `.sh`/`.py`/`.pl`... con el bit de ejecución (los que ya traen el permiso).
    fn is_executable_script(path: &str) -> bool {
        use std::os::unix::fs::PermissionsExt;
        let p = std::path::Path::new(path);
        let script = p.extension().and_then(|e| e.to_str()).map(|e| matches!(e.to_lowercase().as_str(), "sh" | "bash" | "py" | "pl" | "rb")).unwrap_or(false);
        script && std::fs::metadata(p).map(|m| m.is_file() && m.permissions().mode() & 0o111 != 0).unwrap_or(false)
    }

    /// Navegación "de verdad" — a diferencia de `load` (que solo relee y
    /// pinta), esta además mete la carpeta actual en el historial y vacía
    /// "adelante" (como cualquier navegador: ir a algo nuevo invalida el
    /// "adelante" que hubiera quedado de una vuelta atrás anterior).
    fn navigate(&mut self, path: String, sender: &ComponentSender<Self>) {
        if path == self.current_path {
            return;
        }
        // A diferencia de antes, load() ya no termina en el momento de
        // volver de esta función (corre en otro hilo) — así que no
        // podemos chequear self.error acá para decidir si empujar al
        // historial. Se deja anotado qué empujar, y DirLoaded lo aplica
        // recién cuando (y si) la carga de VERDAD termina bien.
        if path.trim_start_matches('/') == "Papelera" || fs_ops::is_trash_location(&path) {
            self.back.push(self.current_path.clone());
            self.forward.clear();
        } else {
            self.pending_history_push = Some(self.current_path.clone());
        }
        self.load(&path, sender);
    }

    fn confirm_delete(&self, paths: Vec<String>, sender: &ComponentSender<Self>) {
        let s = sender.clone();
        let n = paths.len();
        // Adentro de un comprimido no hay papelera — 7z borra la entrada
        // de una, sin red de seguridad — así que el aviso tiene que
        // decirlo distinto (bug real evitado a propósito: el mensaje
        // viejo decía "va a la papelera" para TODO, lo cual es falso
        // acá y podría hacer que alguien borre algo pensando que puede
        // recuperarlo después).
        let is_virtual = paths.first().is_some_and(|p| waypoint_core::archive::parse_virtual_path(p).is_some());
        let name = std::path::Path::new(&paths[0]).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let msg = match (is_virtual, n) {
            (true, 1) => format!("'{name}' se va a borrar del comprimido. Esto NO se puede deshacer. ¿Continuar?"),
            (true, _) => format!("{n} ítems se van a borrar del comprimido. Esto NO se puede deshacer. ¿Continuar?"),
            (false, 1) => format!("'{name}' va a la papelera. ¿Continuar?"),
            (false, _) => format!("{n} ítems van a la papelera. ¿Continuar?"),
        };
        dialogs::confirm(&self.window, "Eliminar", &msg, "Eliminar", true, move || {
            s.input(AppMsg::PerformDelete(paths.clone()));
        });
    }

    fn delete_paths(&mut self, paths: Vec<String>, sender: &ComponentSender<Self>) {
        // Menor índice entre lo que se va a borrar — ANTES de borrar
        // nada, mientras self.groups todavía refleja el estado viejo.
        // Ver el comentario grande en pending_select_index_after_load.
        let min_index = self
            .groups
            .iter()
            .position(|g| paths.iter().any(|p| p == &g.primary.path))
            .map(|i| i as i32);
        // Para deshacer (Ctrl+Z) — (nombre, carpeta padre ORIGINAL) de
        // cada ítem, para restore_trash_item. Solo tiene sentido para
        // archivos/carpetas REALES — adentro de un comprimido no hay
        // papelera de por medio.
        let is_virtual = paths.first().is_some_and(|p| waypoint_core::archive::parse_virtual_path(p).is_some());
        let undo_items: Vec<(String, String)> = if is_virtual {
            Vec::new()
        } else {
            paths
                .iter()
                .filter_map(|p| {
                    let path = std::path::Path::new(p);
                    let name = path.file_name()?.to_string_lossy().to_string();
                    let parent = path.parent()?.to_string_lossy().to_string();
                    Some((name, parent))
                })
                .collect()
        };
        // Corre en un hilo aparte — revisión a fondo: borrar muchos
        // archivos/una carpeta grande trababa la ventana entera mientras
        // el sistema movía todo a la papelera.
        let s = sender.clone();
        std::thread::spawn(move || {
            // Si el primero es virtual, TODOS lo son y del MISMO
            // comprimido — no se puede estar parado en dos carpetas
            // (reales o virtuales) a la vez, así que la selección entera
            // viene de la carpeta actual.
            let result = match paths.first().and_then(|p| waypoint_core::archive::parse_virtual_path(p)) {
                Some((archive_path, _)) => {
                    let internals: Vec<String> = paths.iter().filter_map(|p| waypoint_core::archive::parse_virtual_path(p)).map(|(_, i)| i).collect();
                    waypoint_core::archive::delete_entries(&archive_path, &internals)
                }
                None => match fs_ops::delete_to_trash(paths.clone()) {
                    // Lugar sin papelera (red, MTP, kio-fuse...): en vez de un
                    // error críptico, se ofrece borrar para siempre (con aviso).
                    Err(e) if fs_ops::trash_unsupported_error(&e) => {
                        s.input(AppMsg::DeleteNoTrash(paths));
                        return;
                    }
                    r => r,
                },
            };
            s.input(AppMsg::DeleteDone(result, min_index, undo_items));
        });
    }

    /// "Abrir también: X" por cada archivo agrupado con la fila `idx`
    /// (ver relations.rs/compute_groups) — vacío si esa fila no tiene
    /// nada agrupado, tope de 5 para no reventar el menú si algún día
    /// hay una regla rara que agrupe 30 archivos.
    fn fill_secondary_menu(&self, idx: i32, sender: &ComponentSender<Self>) {
        while let Some(c) = self.secondary_menu_host.first_child() {
            self.secondary_menu_host.remove(&c);
        }
        let Some(group) = self.groups.get(idx as usize) else { return };
        // Si este grupo ya tiene un principal intercambiado, ofrecer volver al original.
        if self.swapped_primaries.contains(&group.primary.path) {
            let btn = gtk::Button::builder().label(crate::i18n::tr("Volver al archivo principal original")).css_classes(["flat"]).build();
            btn.set_halign(gtk::Align::Fill);
            btn.child().unwrap().set_halign(gtk::Align::Start);
            let s = sender.clone();
            let popover_ref = self.context_popover.clone();
            let path = group.primary.path.clone();
            btn.connect_clicked(move |_| {
                popover_ref.popdown();
                s.input(AppMsg::SwapPrimary(path.clone()));
            });
            self.secondary_menu_host.append(&btn);
        }
        for sec in group.secondary.iter().take(5) {
            let swap_btn = gtk::Button::builder().label(format!("Mostrar como principal: {}", sec.name)).css_classes(["flat"]).build();
            swap_btn.set_halign(gtk::Align::Fill);
            swap_btn.child().unwrap().set_halign(gtk::Align::Start);
            {
                let s = sender.clone();
                let popover_ref = self.context_popover.clone();
                let path = sec.path.clone();
                swap_btn.connect_clicked(move |_| {
                    popover_ref.popdown();
                    s.input(AppMsg::SwapPrimary(path.clone()));
                });
            }
            self.secondary_menu_host.append(&swap_btn);
            let btn = gtk::Button::builder().label(format!("Abrir también: {}", sec.name)).css_classes(["flat"]).build();
            btn.set_halign(gtk::Align::Fill);
            btn.child().unwrap().set_halign(gtk::Align::Start);
            let s = sender.clone();
            let popover_ref = self.context_popover.clone();
            let path = sec.path.clone();
            btn.connect_clicked(move |_| {
                popover_ref.popdown();
                s.input(AppMsg::OpenSecondary(path.clone()));
            });
            self.secondary_menu_host.append(&btn);
        }
        if !group.secondary.is_empty() {
            self.secondary_menu_host.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        }
    }

    /// Mismo criterio que selected_paths_cascaded pero para el menú
    /// contextual de UN archivo puntual (context_idx) — mismo bug real:
    /// "Cortar"/"Copiar" desde el clic derecho tampoco miraban cascade_*
    /// del grupo, solo mandaban el archivo clickeado.
    fn context_paths_cascaded(&self, cascade: impl Fn(&waypoint_core::relations::FileGroup) -> bool) -> Vec<String> {
        let Some(idx) = self.context_idx else { return Vec::new() };
        let Some(g) = self.groups.get(idx as usize) else { return Vec::new() };
        let mut out = vec![g.primary.path.clone()];
        if cascade(g) {
            out.extend(g.secondary.iter().map(|e| e.path.clone()));
        }
        out
    }

    /// A qué archivos se aplica una etiqueta: toda la selección si el clic derecho cayó sobre algo
    /// seleccionado, y si no, solo el archivo clicado.
    fn tag_targets(&self) -> Vec<String> {
        let Some(ctx) = self.context_entry() else { return Vec::new() };
        let sel = self.selected_entries();
        if sel.len() > 1 && sel.iter().any(|e| e.path == ctx.path) {
            sel.into_iter().map(|e| e.path).collect()
        } else {
            vec![ctx.path]
        }
    }

    fn context_entry(&self) -> Option<EntryMeta> {
        let idx = self.context_idx?;
        // self.groups vale para las dos vistas por igual — self.entries
        // solo tiene contenido de verdad cuando la vista activa es la
        // lista (ver populate_active_factory), así que no sirve como
        // única fuente acá.
        self.groups.get(idx as usize).map(|g| g.primary.clone())
    }

    /// Todas las filas resaltadas ahora mismo en el listado (selección
    /// múltiple real, Ctrl/Shift+clic) — usado por copiar/cortar/F2/Supr.
    /// Solo tiene sentido en vista de lista: la grilla no tiene selección
    /// (Gtk::SelectionMode::None), mismo alcance de siempre.
    fn selected_entries(&self) -> Vec<EntryMeta> {
        // Antes solo miraba list_widget — Eliminar/Renombrar/Copiar/Cortar
        // por atajo de teclado no encontraban nada seleccionado estando en
        // vista de GRILLA (bug real, encontrado de paso arreglando el
        // reselect de más abajo).
        match self.view_mode {
            ViewMode::List => self.list_widget.selected_indices().into_iter().filter_map(|i| self.groups.get(i).map(|g| g.primary.clone())).collect(),
            ViewMode::Grid => self.grid_list.selected_indices().into_iter().filter_map(|i| self.groups.get(i).map(|g| g.primary.clone())).collect(),
        }
    }

    /// Los FileGroup completos (no solo el "principal") de las filas
    /// seleccionadas — hace falta para poder mirar secondary/cascade_*
    /// de cada uno, cosa que selected_entries() (de arriba) tira a la
    /// basura.
    fn selected_groups(&self) -> Vec<&waypoint_core::relations::FileGroup> {
        match self.view_mode {
            ViewMode::List => self.list_widget.selected_indices().into_iter().filter_map(|i| self.groups.get(i)).collect(),
            ViewMode::Grid => self.grid_list.selected_indices().into_iter().filter_map(|i| self.groups.get(i)).collect(),
        }
    }

    /// Rutas seleccionadas, expandidas con los "fantasmas" agrupados
    /// (secondary) cuyo grupo tenga la cascada correspondiente activa —
    /// bug real encontrado (pedido real: "asegúrate de que los archivos
    /// linkeados nunca se puedan separar... y sí, tengo activo el check
    /// de eliminar junto al archivo principal"): las casillas "eliminar/
    /// mover los agrupados junto con el principal" del editor de reglas
    /// (rules_dialog.rs) se guardaban bien pero NUNCA se leían acá —
    /// Eliminar y Cortar/Copiar solo operaban sobre el "principal" de
    /// cada fila seleccionada, dejando atrás cualquier fantasma
    /// (.blend1, texturas...) sin importar qué tuviera tildado la regla.
    fn selected_paths_cascaded(&self, cascade: impl Fn(&waypoint_core::relations::FileGroup) -> bool) -> Vec<String> {
        let mut out = Vec::new();
        for g in self.selected_groups() {
            out.push(g.primary.path.clone());
            if cascade(g) {
                out.extend(g.secondary.iter().map(|e| e.path.clone()));
            }
        }
        out
    }

    /// Vuelve a seleccionar exactamente estas rutas — pedido real: "al
    /// hacer Ctrl+X se selecciona automáticamente el primer archivo de la
    /// lista". repoblar la factory entera (populate_active_factory, para
    /// que se note el atenuado de "Cortar" al toque) le hace perder a GTK
    /// la selección real y termina posando el foco/selección en la
    /// primera fila nueva — esto la restaura a mano después, con el lindo
    /// efecto secundario de que el archivo cortado se ve además
    /// seleccionado (como en cualquier explorador de archivos), no solo
    /// atenuado.
    fn reselect_by_paths(&mut self, paths: &[String]) {
        self.list_widget.unselect_all();
        self.grid_list.unselect_all();
        for (i, group) in self.groups.iter().enumerate() {
            if !paths.iter().any(|p| p == &group.primary.path) {
                continue;
            }
            match self.view_mode {
                ViewMode::List => {
                    self.list_widget.select_index(i as i32);
                    // Mismo motivo que en pending_select_index_after_
                    // load — sin esto, "atrás/adelante/subir" deja
                    // seleccionada la carpeta correcta pero el
                    // scroll se queda arriba del todo si esa fila no
                    // era de las primeras visibles.
                    self.list_widget.focus_index(i as i32);
                }
                ViewMode::Grid => {
                    {
                        self.grid_list.select_index(i as i32);
                        self.grid_list.focus_index(i as i32);
                    }
                }
            }
        }
    }

    /// In-line, sobre la fila/ítem de verdad — pedido real (repetido):
    /// "no quiero que se cree una nueva caja para poner el nombre,
    /// quiero editar en el mismo nombre que ya estaba ahí, no abajo de
    /// él". rename_entry se posiciona con las coordenadas/tamaño REALES
    /// del Label del nombre (encontrado por su clase CSS 'row-name-
    /// label'/'grid-name-label', ver entry_row.rs/grid_entry_row.rs) —
    /// pixel a pixel, no un rectángulo calculado a mano ni un Popover
    /// adyacente (ver el comentario grande en reparent_rename_entry_to_
    /// active_view/init() sobre por qué el Popover nunca iba a lograr
    /// esto).
    /// F2/"Renombrar" — un solo archivo seleccionado sigue usando el
    /// renombrado in-line de siempre (start_rename); con varios, abre el
    /// diálogo de renombrado en lote. Pedido real (revisión a fondo de
    /// UX): "no hay renombrado en lote" — antes esto SIEMPRE renombraba
    /// nomás el primero de la selección, ignorando el resto en silencio.
    /// Mismo `selected_entries()` para ContextRename y RenameSelected —
    /// ContextMenuAt ya deja la selección real en el estado correcto
    /// ("solo esta fila" si se clickeó algo suelto, "la selección
    /// entera" si se clickeó dentro de una ya armada), así que no hace
    /// falta un camino aparte para el clic derecho.
    /// Renombra (real o adentro de un comprimido) y, si salió bien Y no
    /// era una ruta virtual, graba el Ctrl+Z correspondiente — mismo
    /// resultado que antes en self.error si falla, solo que ahora
    /// también deja algo para deshacer si no.
    fn perform_rename_and_record_undo(&mut self, path: String, new_name: String) {
        let is_virtual = waypoint_core::archive::parse_virtual_path(&path).is_some();
        // Archivos relacionados (secundarios del grupo): se renombran junto
        // con el principal conservando lo que sigue al nombre base
        // ("modelo.blend1" -> "nuevo.blend1"). Si alguno choca con un
        // archivo existente, se deja como está.
        let mut related: Vec<(String, String)> = Vec::new();
        if !is_virtual {
            if let Some(group) = self.groups.iter().find(|g| g.primary.path == path) {
                let old_stem = std::path::Path::new(&path).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                let new_stem = std::path::Path::new(&new_name).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                if !old_stem.is_empty() && !new_stem.is_empty() && old_stem != new_stem {
                    for sec in &group.secondary {
                        if let Some(rest) = sec.name.strip_prefix(&old_stem) {
                            related.push((sec.path.clone(), format!("{new_stem}{rest}")));
                        }
                    }
                }
            }
        }
        match rename_path_maybe_virtual(path.clone(), new_name) {
            Ok(new_path) => {
                for (sec_path, sec_new_name) in related {
                    let _ = fs_ops::rename_path(sec_path, sec_new_name);
                }
                if !is_virtual {
                    self.push_undo(UndoAction::Rename { old_path: path, new_path });
                }
            }
            Err(e) => self.error = Some(format!("No se pudo renombrar: {e}")),
        }
    }

    fn start_rename_or_batch(&mut self, sender: &ComponentSender<Self>) {
        let entries = self.selected_entries();
        match entries.len() {
            0 => {}
            1 => self.start_rename(entries.into_iter().next().unwrap()),
            _ => {
                let paths: Vec<String> = entries.iter().map(|e| e.path.clone()).collect();
                // El renombrado en lote no sabe de rutas virtuales (adentro
                // de un comprimido) — mismo alcance que unique_dest/rename_path.
                if paths.iter().any(|p| waypoint_core::archive::parse_virtual_path(p).is_some()) {
                    self.error = Some("El renombrado en lote no funciona adentro de un comprimido".to_string());
                    return;
                }
                let s = sender.clone();
                dialogs::batch_rename(&self.window, paths.clone(), move |rule| {
                    s.input(AppMsg::PerformBatchRename(paths.clone(), rule));
                });
            }
        }
    }

    fn start_rename(&mut self, entry: EntryMeta) {
        vlist::set_tooltips_enabled(false);
        self.renaming_path = Some(entry.path.clone());
        self.renaming_is_dir = entry.is_dir;
        // Buffer NUEVO en cada renombrado: GtkTextView valida las alturas de
        // línea de forma diferida, así que reusar el buffer dejaba la altura
        // del nombre anterior (varias líneas) en la caja del siguiente.
        self.rename_entry.set_buffer(Some(&gtk::TextBuffer::new(None)));
        self.rename_entry.set_size_request(-1, -1);
        self.rename_entry.buffer().set_text(&entry.name);
        // Justificación del texto como el Label que reemplaza: centrado en
        // grilla, izquierda en lista (los Labels lo tienen así en las
        // factories).
        {
            let buf = self.rename_entry.buffer();
            buf.remove_all_tags(&buf.start_iter(), &buf.end_iter());
            if self.view_mode == ViewMode::Grid {
                let tag = buf.tag_table().lookup("rename-center").unwrap_or_else(|| {
                    buf.create_tag(Some("rename-center"), &[("justification", &gtk::Justification::Center)])
                        .expect("tag recién creado existe")
                });
                buf.apply_tag(&tag, &buf.start_iter(), &buf.end_iter());
            }
        }

        self.reparent_rename_entry_to_active_view();
        let Some(idx) = self.groups.iter().position(|g| g.primary.path == entry.path) else {
            // No está en self.groups — no hay ninguna fila que le
            // corresponda, cancelar en vez de dejar el Entry flotando.
            self.renaming_path = None;
            return;
        };

        // Bug real reportado: "la barra del nombre... aparece siempre en
        // la posición del primer archivo, a pesar de que por lo general
        // este no se crea ahí". Causa real: justo antes de esto,
        // smooth_repopulate() acaba de re-llenar la ListBox/FlowBox
        // entera para reflejar la nueva carpeta/archivo — hasta que GTK
        // no corra un ciclo de layout de verdad, CUALQUIER fila que se
        // le pregunte devuelve una posición ~(0,0) por translate_
        // coordinates (todavía sin asignar), así que el cálculo de más
        // abajo terminaba anclando el Entry siempre en la esquina donde
        // cae la fila 0 — sin importar cuál fuera el índice real. Mismo
        // patrón que ya usa icon_theme_dialog.rs para un problema
        // parecido (armar recién en el tick siguiente, no en el mismo).
        let view_mode = self.view_mode;
        let list_widget = self.list_widget.clone();
        if view_mode == ViewMode::List {
            // Lista virtualizada: la fila tiene que estar en pantalla para existir.
            list_widget.scroll_to_index(idx as i32);
        }
        if view_mode == ViewMode::Grid {
            self.grid_list.scroll_to_index(idx as i32);
        }
        let grid_list = self.grid_list.clone();
        let list_overlay = self.list_overlay.clone();
        let grid_overlay = self.grid_overlay.clone();
        let rename_entry = self.rename_entry.clone();
        let rename_scroller = self.rename_scroller.clone();
        let sel_state = self.rename_sel_state.clone();
        let rename_hidden_label = self.rename_hidden_label.clone();
        let _entry_name = entry.name.clone();
        sel_state.set(0);
        // Bug real reportado: "al darle F2 o renombrar a un archivo que no
        // está al principio (por lo que se tuvo que hacer scroll para llegar
        // a él), no cambia el nombre sino que simplemente lo lleva a uno al
        // inicio de la carpeta". Era el mismo bug del comentario viejo de
        // abajo PERO EN OTRA CARRERA: el idle corre ANTES del ciclo de
        // layout del frame (el layout corre en el tick del reloj de cuadro,
        // no en los idles) — con la grilla nueva (alto reservado de 3
        // renglones por nombre, celdas sin estirar) la fila seguía sin
        // asignar en el idle y translate_coordinates volvía a dar ~(0,0):
        // el Entry anclaba arriba y grab_focus SCROLLEABA AL PRINCIPIO. El
        // posicionamiento corre ahora en un TICK CALLBACK del overlay — los
        // ticks corren DESPUÉS de medir/asignar el frame — y espera (hasta
        // ~30 frames) a que la fila tenga ancho real.
        //
        // Bug real reportado: "la caja para renombrar se ve algo extraña,
        // muy grande y como que no está bien adaptada realmente a la caja,
        // por lo que en archivos con nombres largos uno solo ve el final".
        // Causa: halign Start (líneas de arriba) hace que el Overlay le dé
        // al Entry su tamaño NATURAL — y el natural de un Entry es el texto
        // COMPLETO sin cortar: con un nombre largo la caja se inflaba a
        // varios cientos de px y salía disparada fuera de la celda. El
        // natural se CAPA a lo que mide el Label real: width_chars/max_
        // width_chars calculados con el ancho de carácter aproximado de la
        // fuente del Entry.
        let list_overlay_cb = list_overlay.clone();
        let grid_overlay_cb = grid_overlay.clone();
        let frame_guard = std::rc::Rc::new(std::cell::Cell::new(0u32));
        // REGRESIÓN corregida acá: el tick callback estaba SIEMPRE sobre
        // list_overlay — pero los tick callbacks solo corren mientras el
        // widget está MAPEADO, y en vista de grilla ese overlay está
        // oculto: el callback nunca corría, el Entry nunca se mostraba y
        // el renombrado entero quedaba muerto (F2 y menú). El tick va sobre
        // el overlay de la VISTA ACTIVA.
        let tick_overlay = match view_mode {
            ViewMode::List => list_overlay.clone(),
            ViewMode::Grid => grid_overlay.clone(),
        };
        tick_overlay.add_tick_callback(move |_, _| {
            frame_guard.set(frame_guard.get() + 1);
            if frame_guard.get() > 30 {
                return gtk::glib::ControlFlow::Break; // la fila nunca se asignó — rendirse
            }
            let target = match view_mode {
                ViewMode::List => list_widget.name_label_at(idx as i32).map(|label| (label, list_overlay_cb.clone())),
                ViewMode::Grid => grid_list.name_label_at(idx as i32).map(|label| (label, grid_overlay_cb.clone())),
            };
            let Some((label, overlay)) = target else {
                // En la lista virtualizada la fila puede tardar unos cuadros en
                // armarse después del scroll_to; el tope de 30 cuadros de arriba corta.
                return gtk::glib::ControlFlow::Continue;
            };
            // Filas recién creadas sin asignar: ancho 0/2px — esperar al
            // layout real (tope 30 frames por si la fila nunca llega).
            if label.width() < 2 {
                return gtk::glib::ControlFlow::Continue;
            }
            let (x, y) = label.translate_coordinates(&overlay, 0.0, 0.0).unwrap_or((0.0, 0.0));
            if std::env::var("WAYPOINT_DEBUG_MENU").is_ok() {
                eprintln!("[rename-debug] idx={idx} label(x={x},y={y},w={},h={}) frame={}", label.width(), label.height(), frame_guard.get());
            }
            // Pedido real: "quiero que sea idéntico a como se está
            // mostrando el nombre normal; si está en varias líneas, que
            // así sea" — el TextView es multilínea y pide EXACTAMENTE el
            // bloque del Label (más 2px de aire para su borde). Dato
            // empírico que lo hace fácil: un TextView con wrap tiene
            // natural CHICO (solo sus márgenes de texto) — el que manda
            // acá es el size_request, y la posición la ponen los márgenes
            // (mismo mecanismo del Entry viejo, que posicionaba bien).
            // CENTRADO vertical exacto — pedido real: "todavía salta hacia
            // arriba, especialmente en archivos con nombres de 1-2
            // renglones". El GtkLabel CENTRA su texto verticalmente dentro
            // de su bloque (yalign default 0.5 de GTK4): un nombre de 1
            // renglón en un bloque de 52px queda a ~17px del tope. Si la
            // caja arranca en el tope del bloque, el texto "salta". Fix:
            // medir el alto REAL del texto envuelto (PangoLayout directo
            // con la fuente del propio editor — mide lo mismo que va a
            // dibujar el TextView) y centrar LA CAJA sobre el bloque del
            // label: el texto editable queda exactamente donde estaba el
            // nombre, con 1, 2 o 3 renglones.
            // Geometría EXACTA (el TextView solo no la respeta: su alto natural queda
            // pegado al del nombre anterior y la caja salía de 2 renglones para un
            // nombre de uno). El marco `rename_scroller` fija el tamaño; el texto se
            // envuelve a un ancho un poco mayor que el del nombre (si no, un nombre
            // que ocupa justo todo el ancho se partía en dos) y el alto sale de medir
            // ese mismo texto con Pango. Cromo del editor (ver .rename-entry): borde
            // 1 + relleno 4 + margen de texto 2 por lado, y borde 1 + relleno 1 arriba/abajo.
            const CHROME_W: i32 = 14;
            const CHROME_H: i32 = 4;
            // Geometría de la caja. Lista: una sola línea del ancho de la columna Nombre (sin
            // envolver: si el nombre es más largo, se desplaza). Grilla: del ancho de la celda
            // (un poco más) centrada sobre ella, así un nombre largo ocupa pocos renglones
            // en vez de una columnita angosta; el alto sale de medir el texto con Pango y
            // la caja nunca se sale de la vista.
            let is_grid = view_mode == ViewMode::Grid;
            let (ov_w, ov_h) = (overlay.width(), overlay.height());
            let (cell_x, cell_w) = if is_grid {
                let mut w: gtk::Widget = label.clone().upcast();
                while let Some(p) = w.parent() {
                    if p.is::<gtk::GridView>() {
                        break;
                    }
                    w = p;
                }
                if w.parent().is_some_and(|p| p.is::<gtk::GridView>()) {
                    let (cx, _) = w.translate_coordinates(&overlay, 0.0, 0.0).unwrap_or((x, 0.0));
                    (cx as i32, w.width())
                } else {
                    (x as i32, label.width())
                }
            } else {
                (x as i32, label.width())
            };
            let box_w = if is_grid {
                (cell_w + 16).max(label.width() + 4 + CHROME_W).min((ov_w - 8).max(60))
            } else {
                // Lista: si el nombre es más largo que la columna, la caja se estira hacia la
                // derecha (tapa las otras columnas mientras se edita) hasta que entre entero.
                let buf = rename_entry.buffer();
                let text = buf.text(&buf.start_iter(), &buf.end_iter(), false);
                let probe = gtk::pango::Layout::new(&rename_entry.pango_context());
                probe.set_text(&text);
                let want = probe.pixel_size().0 + CHROME_W + 24;
                want.clamp(label.width() + 4 + CHROME_W, ((ov_w as f64 - x) as i32 - 12).max(label.width() + 4 + CHROME_W))
            };
            let wrap_w = box_w - CHROME_W;
            rename_entry.set_wrap_mode(if is_grid { gtk::WrapMode::WordChar } else { gtk::WrapMode::None });
            rename_scroller.set_policy(if is_grid { gtk::PolicyType::Never } else { gtk::PolicyType::External }, gtk::PolicyType::External);
            let fit_height = {
                let rename_entry = rename_entry.clone();
                let rename_scroller = rename_scroller.clone();
                move || {
                    let buf = rename_entry.buffer();
                    let text = buf.text(&buf.start_iter(), &buf.end_iter(), false);
                    let ctx = rename_entry.pango_context();
                    let layout = gtk::pango::Layout::new(&ctx);
                    // 2 px de margen: el TextView envuelve un poco antes que Pango a secas, y
                    // una línea de más cortada es peor que un renglón de aire.
                    layout.set_width(if is_grid { (wrap_w - 2) * gtk::pango::SCALE } else { -1 });
                    layout.set_wrap(gtk::pango::WrapMode::WordChar);
                    layout.set_text(&text);
                    let h = layout.pixel_size().1 + CHROME_H;
                    // Orden: GTK rechaza un mínimo mayor que el máximo vigente.
                    rename_scroller.set_max_content_height(-1);
                    rename_scroller.set_min_content_height(h);
                    rename_scroller.set_max_content_height(h);
                    h
                }
            };
            let box_h = fit_height();
            let text_h = box_h - CHROME_H;
            let center_off = ((label.height() - text_h) / 2).max(0);
            let want_x = if is_grid { (cell_x + cell_w / 2 - box_w / 2).clamp(4, (ov_w - box_w - 4).max(4)) } else { x as i32 - (CHROME_W / 2) };
            let want_y = (y as i32 + center_off - CHROME_H / 2).min(ov_h - box_h - 4).max(0);
            rename_scroller.set_size_request(box_w, -1);
            rename_scroller.set_margin_start(want_x);
            rename_scroller.set_margin_top(want_y);
            rename_entry.buffer().connect_changed({
                let fit_height = fit_height.clone();
                move |_| {
                    fit_height();
                }
            });
            rename_scroller.set_visible(true);
            rename_entry.set_visible(true);
            // Si el cromo real difiere de lo calculado, se corrige en el cuadro siguiente
            // (el margen no es siempre igual a donde cae el widget).
            {
                let (sc, ov, re) = (rename_scroller.clone(), overlay.clone(), rename_entry.clone());
                let once = std::cell::Cell::new(false);
                sc.add_tick_callback(move |w, _| {
                    if once.replace(true) {
                        // Con el ancho ya asignado, el TextView sabe cuántos renglones ocupa de
                        // verdad: si son más que los medidos, se agranda la caja (nunca se corta).
                        if is_grid {
                            let buf = re.buffer();
                            let r = re.iter_location(&buf.end_iter());
                            let actual = r.y() + r.height() + CHROME_H;
                            if actual > w.min_content_height() {
                                w.set_max_content_height(-1);
                                w.set_min_content_height(actual);
                                w.set_max_content_height(actual);
                            }
                        }
                        if let Some((ax, ay)) = w.translate_coordinates(&ov, 0.0, 0.0) {
                            let (dx, dy) = (want_x + 0 - ax as i32, want_y - ay as i32);
                            if dx != 0 || dy != 0 {
                                w.set_margin_start(w.margin_start() + dx);
                                w.set_margin_top(w.margin_top() + dy);
                            }
                        }
                        return gtk::glib::ControlFlow::Break;
                    }
                    gtk::glib::ControlFlow::Continue
                });
            }
            rename_entry.grab_focus();
            // Estado 0 del ciclo F2: solo el nombre (sin extensión) —
            // después de mostrar/enfocar (mismo orden que dialogs::prompt_
            // text); los estados siguientes los avanza el EventControllerKey
            // del Entry (init()).
            // Oculta el Label original mientras el Entry lo reemplaza —
            // en nombres de 2-3 renglones, las líneas debajo de la caja de
            // una línea seguían mostrando el nombre viejo (bug reportado).
            // Se restaura en CancelRename/PerformRenamePopover.
            label.set_visible(false);
            *rename_hidden_label.borrow_mut() = Some(label.upcast());
            rename_select(&rename_entry.buffer(), sel_state.get());
            if std::env::var("WAYPOINT_DEBUG_MENU").is_ok() {
                let re = rename_entry.clone();
                let ov = overlay.clone();
                for (tag, ms) in [("100ms", 100), ("500ms", 500), ("2000ms", 2000)] {
                    let re = re.clone();
                    let ov = ov.clone();
                    gtk::glib::timeout_add_local_once(std::time::Duration::from_millis(ms), move || {
                        let (ex, ey) = re.translate_coordinates(&ov, 0.0, 0.0).unwrap_or((-1.0, -1.0));
                        let buf = re.buffer();
                        let loc = re.iter_location(&buf.start_iter());
                        let (tx, ty) = re.buffer_to_window_coords(gtk::TextWindowType::Widget, loc.x(), loc.y());
                        eprintln!("[rename-debug] entry {tag}: (x={ex},y={ey}) w={} h={} visible={} mapped={} texto_en=({},{}) ptr={:p}", re.width(), re.height(), WidgetExt::is_visible(&re), re.is_mapped(), ex as i32 + tx, ey as i32 + ty, re.as_ptr());
                    });
                }
            }
            gtk::glib::ControlFlow::Break
        });
    }

    fn show_open_with(&mut self, entry: EntryMeta, sender: &ComponentSender<Self>) {
        self.context_popover.popdown();
        let mime = entry.mime.clone();
        let apps = mime.as_deref().map(|m| waypoint_core::apps::list_apps_for_mime(m.to_string())).unwrap_or_default();
        let current_default = mime.as_deref().and_then(|m| waypoint_core::apps::get_default_app_for_mime(m.to_string())).map(|a| a.id);

        let list_box = gtk::Box::new(gtk::Orientation::Vertical, 2);
        list_box.set_margin_all(4);
        if apps.is_empty() {
            let lbl = gtk::Label::new(Some(crate::i18n::tr("No hay otra app asociada a este tipo de archivo.")));
            lbl.add_css_class("dim-label");
            lbl.set_margin_all(8);
            list_box.append(&lbl);
        } else {
            // Pedido real (revisión de comodidad): "'Abrir con…' no deja
            // poner una app como predeterminada" — core/src/apps.rs ya
            // tenía set_default_app_for_mime hecho y entero, simplemente
            // nunca se llamaba desde acá. Estrellita al lado de cada app
            // (rellena = ya es la predeterminada para este tipo).
            for app in apps {
                let row = gtk::Box::new(gtk::Orientation::Horizontal, 2);
                let btn = gtk::Button::builder().label(&app.name).css_classes(["flat"]).build();
                btn.set_halign(gtk::Align::Fill);
                btn.set_hexpand(true);
                btn.child().unwrap().set_halign(gtk::Align::Start);
                let s = sender.clone();
                let exec = app.exec.clone();
                let path = entry.path.clone();
                btn.connect_clicked(move |_| s.input(AppMsg::OpenWithApp(exec.clone(), path.clone())));
                row.append(&btn);

                let is_default = current_default.as_deref() == Some(app.id.as_str());
                let default_btn = gtk::Button::builder().icon_name("object-select-symbolic").css_classes(if is_default { vec!["flat"] } else { vec!["flat", "dim-label"] }).build();
                default_btn.set_tooltip_text(Some(if is_default { "Ya es la app predeterminada para este tipo" } else { "Poner como predeterminada para este tipo" }));
                default_btn.set_sensitive(!is_default);
                if let Some(m) = mime.clone() {
                    let s = sender.clone();
                    let app_id = app.id.clone();
                    default_btn.connect_clicked(move |_| s.input(AppMsg::SetDefaultAppForMime(m.clone(), app_id.clone())));
                }
                row.append(&default_btn);
                list_box.append(&row);
            }
        }
        self.open_with_popover.set_child(Some(&list_box));
        self.reparent_popover_to_active_view(&self.open_with_popover.clone());

        let (x, y) = self.context_pos;
        let rect = gtk::gdk::Rectangle::new(x as i32, y as i32, 1, 1);
        self.open_with_popover.set_pointing_to(Some(&rect));
        self.open_with_popover.popup();
    }

    /// Mismo mecanismo que show_open_with, pero para una ruta/mime
    /// sueltos en vez de un EntryMeta completo — usado por "Abrir carpeta
    /// con…" del menú de fondo (BackgroundOpenWith), donde no hay ningún
    /// EntryMeta a mano (la carpeta ACTUAL no es una fila de la lista).
    fn show_open_with_for(&mut self, path: String, mime: String, sender: &ComponentSender<Self>) {
        self.background_popover.popdown();
        let apps = waypoint_core::apps::list_apps_for_mime(mime);

        let list_box = gtk::Box::new(gtk::Orientation::Vertical, 2);
        list_box.set_margin_all(4);
        if apps.is_empty() {
            let lbl = gtk::Label::new(Some(crate::i18n::tr("No hay otra app asociada a este tipo.")));
            lbl.add_css_class("dim-label");
            lbl.set_margin_all(8);
            list_box.append(&lbl);
        } else {
            for app in apps {
                let btn = gtk::Button::builder().label(&app.name).css_classes(["flat"]).build();
                btn.set_halign(gtk::Align::Fill);
                btn.child().unwrap().set_halign(gtk::Align::Start);
                let s = sender.clone();
                let exec = app.exec.clone();
                let path = path.clone();
                btn.connect_clicked(move |_| s.input(AppMsg::OpenWithApp(exec.clone(), path.clone())));
                list_box.append(&btn);
            }
        }
        self.open_with_popover.set_child(Some(&list_box));
        self.reparent_popover_to_active_view(&self.open_with_popover.clone());

        let (x, y) = self.background_pos;
        let rect = gtk::gdk::Rectangle::new(x as i32, y as i32, 1, 1);
        self.open_with_popover.set_pointing_to(Some(&rect));
        self.open_with_popover.popup();
    }

    /// Mismo Popover reusado que "Abrir con" (nunca están abiertos los
    /// dos a la vez) — lista los dispositivos de KDE Connect visibles
    /// ahora mismo y comparte directo al clickear uno, sin pasar por otro
    /// mensaje (share_via_kdeconnect es una sola llamada, no hace falta
    /// más ida y vuelta).
    fn show_kdeconnect_share(&mut self, path: String) {
        self.context_popover.popdown();
        let devices = waypoint_core::share::list_kdeconnect_devices();
        let list_box = gtk::Box::new(gtk::Orientation::Vertical, 2);
        list_box.set_margin_all(4);
        if devices.is_empty() {
            let lbl = gtk::Label::new(Some(crate::i18n::tr("No se encontró ningún dispositivo de KDE Connect visible.")));
            lbl.add_css_class("dim-label");
            lbl.set_margin_all(8);
            list_box.append(&lbl);
        } else {
            let popover_ref = self.open_with_popover.clone();
            for device in devices {
                let btn = gtk::Button::builder().label(&device.name).css_classes(["flat"]).build();
                btn.set_halign(gtk::Align::Fill);
                btn.child().unwrap().set_halign(gtk::Align::Start);
                let path = path.clone();
                let popover_ref = popover_ref.clone();
                btn.connect_clicked(move |_| {
                    popover_ref.popdown();
                    let _ = waypoint_core::share::share_via_kdeconnect(path.clone(), device.id.clone());
                });
                list_box.append(&btn);
            }
        }
        self.open_with_popover.set_child(Some(&list_box));
        self.reparent_popover_to_active_view(&self.open_with_popover.clone());
        let (x, y) = self.context_pos;
        let rect = gtk::gdk::Rectangle::new(x as i32, y as i32, 1, 1);
        self.open_with_popover.set_pointing_to(Some(&rect));
        self.open_with_popover.popup();
    }

    fn show_properties(&mut self, path: String, sender: &ComponentSender<Self>) {
        match fs_ops::get_properties(path) {
            Ok(props) => {
                let s = sender.clone();
                dialogs::show_properties(&self.window, props, move || s.input(AppMsg::Refresh));
            }
            Err(e) => self.error = Some(format!("No se pudieron leer las propiedades: {e}")),
        }
    }

    /// Pide la carpeta en OTRO hilo, EN TANDAS (list_dir_progressive) en
    /// vez de esperar la lista completa — pedido real: "al abrir una
    /// carpeta que se demora, el programa actúa como si no hubiera
    /// pasado nada hasta que carga". La carpeta actual (barra de
    /// dirección + pestaña) cambia YA, antes de leer nada, así que se
    /// "entra" a la carpeta de inmediato con el spinner prendido; el
    /// listado viejo se ve hasta que llega la primera tanda de la nueva
    /// (ver load_gen_cleared). `sender.input(...)` es seguro de llamar
    /// desde cualquier hilo. `load_gen` descarta tandas/resultados viejos
    /// si para cuando llegan ya se navegó a otro lado (mismo patrón
    /// "requestId" que ya usaba la versión web). La búsqueda por
    /// contenido (search_dir) no tiene forma progresiva propia — llega
    /// como una única tanda grande, igual que antes.
    /// Guarda la vista de la carpeta actual (lista/grilla, orden y zoom) si la
    /// preferencia está prendida.
    fn remember_current_folder_view(&self) {
        if self.mode != Mode::Folder || !preferences::load().remember_folder_view {
            return;
        }
        waypoint_core::folder_views::set(
            &self.current_path,
            waypoint_core::folder_views::FolderView {
                view: if self.view_mode == ViewMode::List { "list" } else { "grid" }.to_string(),
                sort_field: sort_field_name(self.sort_field).to_string(),
                sort_ascending: self.sort_ascending,
                icon_size: self.icon_size,
                touched: 0,
            },
        );
    }

    /// Al entrar a otra carpeta: aplica la vista que se recordó para ella, o la general
    /// (la última que se eligió en cualquier lado) si no hay ninguna.
    fn apply_folder_view(&mut self, path: &str) {
        let prefs = preferences::load();
        if !prefs.remember_folder_view {
            return;
        }
        let (view, field, asc, size) = match waypoint_core::folder_views::get(path) {
            Some(v) => (v.view, v.sort_field, v.sort_ascending, v.icon_size),
            None => (prefs.view_mode.clone(), prefs.sort_field.clone(), prefs.sort_ascending, prefs.icon_size),
        };
        let new_mode = if view == "grid" { ViewMode::Grid } else { ViewMode::List };
        let new_field = sort_field_from_name(&field);
        let new_size = if size > 0 { size } else if new_mode == ViewMode::Grid { 64 } else { 20 };
        let new_size = if new_mode == ViewMode::Grid { new_size.max(64) } else { new_size };
        if new_mode != self.view_mode {
            self.split_pane.emit(split_pane::SplitPaneMsg::SetViewGrid(new_mode == ViewMode::Grid));
        }
        self.view_mode = new_mode;
        self.sort_field = new_field;
        self.sort_ascending = asc;
        self.icon_size = new_size;
    }

    fn load(&mut self, path: &str, sender: &ComponentSender<Self>) {
        // La papelera no es una carpeta real: current_path vale el literal
        // "Papelera" en ese modo (ver AppMsg::OpenTrash). Pestañas, historial
        // y migas guardan ese literal, así que al volver a él (cambiar de
        // pestaña, atrás, restaurar sesión) hay que reabrir la papelera de
        // verdad en vez de intentar leerlo como carpeta.
        if path.trim_start_matches('/') == "Papelera" || fs_ops::is_trash_location(path) {
            sender.input(AppMsg::OpenTrash);
            return;
        }
        // Pedido real (revisión de comodidad): "la búsqueda se queda
        // pegada al navegar" — un filtro escrito en una carpeta seguía
        // aplicándose en silencio después de ir a otra (marcador, migas
        // de pan, atrás/adelante...), mostrándola casi vacía sin
        // explicación. Solo se limpia al ir a una carpeta DISTINTA —
        // load() también se llama para refrescar la carpeta actual
        // después de una operación (copiar/borrar/renombrar), y ahí SÍ
        // hay que conservar el filtro que el usuario estaba usando.
        if path != self.current_path {
            self.apply_folder_view(path);
            self.swapped_primaries.clear();
            self.search_query.clear();
            self.search_entry_widget.set_text("");
        }
        self.reloading_same_path = path == self.current_path && self.mode == Mode::Folder && !self.groups.is_empty() && self.search_query.trim().is_empty();
        self.load_started = std::time::Instant::now();
        self.load_prev_path = (path != self.current_path && self.mode == Mode::Folder).then(|| self.current_path.clone());
        self.mode = Mode::Folder;
        self.load_gen += 1;
        let gen = self.load_gen;
        self.loading = true;
        self.current_path = path.to_string();
        self.error = None;
        // Al salir de Descargas la grilla tiene que volver YA a su scroller
        // virtualizado (antes del listado nuevo, no después): metida en el panel
        // de apps no virtualiza y una carpeta grande armaba todas sus celdas de
        // golpe (el congelamiento de ~1 s al abrir carpetas grandes).
        self.refresh_installed_apps(sender);
        // Pedido real (revisión de comodidad): "las pestañas abiertas no
        // se restauran entre sesiones" — mantiene al día el snapshot que
        // lee connect_close_request (armado en init(), sin acceso a
        // &self) en CADA navegación real, no solo en los puntos donde se
        // crea/cierra/cambia de pestaña explícitamente — así no hace
        // falta acordarse de llamarlo a mano en cada uno de esos sitios.
        {
            let mut paths: Vec<String> = self.tabs.iter().map(|t| t.path.clone()).collect();
            if let Some(p) = paths.get_mut(self.active_tab) {
                *p = self.current_path.clone();
            }
            *self.open_tabs_snapshot.borrow_mut() = (paths, self.active_tab);
        }
        // El ancla de Shift+clic es un ÍNDICE (ver selection_anchor) —
        // sin resetearla acá, cambiar de carpeta deja un índice de la
        // carpeta VIEJA dando vueltas, que un Shift+clic en la carpeta
        // NUEVA podría usar sin sentido (apuntando a un archivo
        // completamente distinto, o directamente fuera de rango).
        self.selection_anchor.set(None);
        self.rebuild_tab_bar(sender);
        self.rebuild_breadcrumb(sender);
        // Marca la fila correspondiente en la barra lateral como activa
        // (con transición suave) — ver sidebar.rs::SidebarMsg::SetCurrentPath.
        waypoint_core::recents::record_visit(&self.current_path);
        self.sidebar.emit(sidebar::SidebarMsg::SetCurrentPath(self.current_path.clone()));
        if self.tree_visible {
            self.tree_panel.reveal(&self.current_path);
        }

        // Vista virtual de una etiqueta ("etiqueta:Rojo"): todos los archivos con esa etiqueta.
        if let Some(tag) = path.strip_prefix("etiqueta:") {
            self.recursive_total_size = None;
            let (tag, path_owned, s) = (tag.to_string(), path.to_string(), sender.clone());
            std::thread::spawn(move || {
                let list: Vec<EntryMeta> = waypoint_core::tags::paths_with_tag(&tag).iter().filter_map(|p| fs_ops::entry_for_path(p)).collect();
                s.input(AppMsg::RecursiveSizeComputed(gen, list.iter().filter(|e| !e.is_dir).map(|e| e.size).sum()));
                s.input(AppMsg::DirLoadBatch(gen, list));
                s.input(AppMsg::DirLoadDone(gen, path_owned, Ok(None)));
            });
            return;
        }

        // Adentro de un comprimido (ver EntryActivatedIndex/GoUp) —
        // "carpeta" virtual, no real. Nada de tamaño recursivo (no tiene
        // sentido recorrer TODO el comprimido cada vez que se entra a una
        // subcarpeta de adentro) ni de watch_dir (notify no entiende
        // rutas "adentro" de un zip) — solo el listado, vía 7z, en un
        // hilo aparte igual que el caso normal de más abajo.
        if let Some((archive_path, internal)) = waypoint_core::archive::parse_virtual_path(path) {
            self.recursive_total_size = None;
            let path_owned = path.to_string();
            let s = sender.clone();
            std::thread::spawn(move || {
                // "7z l" ya trae TODO de una — el tamaño recursivo sale
                // gratis del mismo listado, no hace falta un hilo aparte
                // como en el caso real de abajo.
                let total = waypoint_core::archive::recursive_size(&archive_path, &internal);
                s.input(AppMsg::RecursiveSizeComputed(gen, total));
                let result = waypoint_core::archive::list_archive_dir(&archive_path, &internal);
                match result {
                    Ok(list) => {
                        s.input(AppMsg::DirLoadBatch(gen, list));
                        s.input(AppMsg::DirLoadDone(gen, path_owned, Ok(None)));
                    }
                    Err(e) => s.input(AppMsg::DirLoadDone(gen, path_owned, Err(e))),
                }
            });
            return;
        }

        // Tamaño recursivo real (subcarpetas incluidas) de la carpeta a la
        // que se está entrando — en un hilo APARTE de la carga normal de
        // arriba (list_dir_progressive), que tiene que responder al toque;
        // recorrer un árbol completo puede tardar. None mientras tanto —
        // status_text() muestra "calculando…" hasta que esto llega.
        self.recursive_total_size = None;
        {
            let path_owned = path.to_string();
            let s = sender.clone();
            std::thread::spawn(move || {
                let total = fs_ops::dir_size_recursive(&path_owned);
                s.input(AppMsg::RecursiveSizeComputed(gen, total));
            });
        }

        // Auto-refresh de verdad — pedido real: "la app parece no estar
        // encontrando a veces archivos nuevos". watch_dir (core/src/
        // watch.rs) ya existía pero nunca se llamaba desde ningún lado
        // — sin esto, un archivo agregado/borrado/renombrado desde AFUERA
        // de esta ventana (otra ventana de Explorador, una descarga
        // terminando, git clonando algo) recién se notaba al navegar de
        // nuevo o apretar F5 a mano. El callback corre en el hilo PROPIO
        // del watcher, no en el de GTK — sender.input(...) es seguro de
        // llamar desde cualquier hilo, mismo criterio que el resto de
        // los hilos de fondo de esta función.
        {
            let s = sender.clone();
            let _ = waypoint_core::watch::watch_dir(path.to_string(), move |changed_path| {
                s.input(AppMsg::ExternalChangeDetected(changed_path));
            });
        }

        if std::env::var_os("WAYPOINT_DEBUG_TIMING").is_some() {
            eprintln!("[timing] load({path}): parte sincrona {:?}", self.load_started.elapsed());
        }
        let path_owned = path.to_string();
        let search_query = self.search_query.clone();
        let search_recursive = self.search_recursive;
        let search_content = self.search_content;
        let search_global = self.search_global && fs_ops::plocate_available();
        let search_opts = fs_ops::SearchOpts { case_sensitive: self.search_case, regex: self.search_regex };
        let show_hidden = self.show_hidden;
        self.search_cancel_gen.store(gen, std::sync::atomic::Ordering::Relaxed);
        let cancel_gen = self.search_cancel_gen.clone();
        let s = sender.clone();
        let t_load = self.load_started;
        std::thread::spawn(move || {
            if search_query.trim().is_empty() {
                let batch_sender = s.clone();
                let result = fs_ops::list_dir_progressive(path_owned.clone(), |batch| {
                    batch_sender.input(AppMsg::DirLoadBatch(gen, batch));
                });
                if std::env::var_os("WAYPOINT_DEBUG_TIMING").is_some() {
                    eprintln!("[timing] hilo de lectura termino a los {:?}", t_load.elapsed());
                }
                s.input(AppMsg::DirLoadDone(gen, path_owned, result.map(|()| None)));
            } else {
                let cancel = cancel_gen.clone();
                let batch_sender = s.clone();
                if search_global {
                    let result = fs_ops::search_indexed(
                        search_query,
                        show_hidden,
                        search_opts,
                        move || cancel.load(std::sync::atomic::Ordering::Relaxed) != gen,
                        |batch| batch_sender.input(AppMsg::DirLoadBatch(gen, batch)),
                    );
                    match result {
                        Ok(truncated) => {
                            let age = fs_ops::plocate_age_secs().map(|a| if a < 3600 { format!("{} min", a / 60) } else { format!("{} h", a / 3600) });
                            let note = truncated.then(|| "Hay más de 3000 resultados, mostrando los primeros. Probá con una búsqueda más específica.".to_string());
                            s.input(AppMsg::DirLoadDone(gen, path_owned, Ok(note)));
                            s.input(AppMsg::ShowNotice(format!("Búsqueda en todo el equipo: índice actualizado hace {}, no incluye lo creado después", age.unwrap_or_else(|| "?".into()))));
                        }
                        Err(e) => s.input(AppMsg::DirLoadDone(gen, path_owned, Err(e))),
                    }
                    return;
                }
                let result = fs_ops::search_dir_progressive(
                    path_owned.clone(),
                    search_query,
                    search_recursive,
                    search_content,
                    show_hidden,
                    search_opts,
                    move || cancel.load(std::sync::atomic::Ordering::Relaxed) != gen,
                    |batch| batch_sender.input(AppMsg::DirLoadBatch(gen, batch)),
                );
                match result {
                    Ok(truncated) => {
                        let note = truncated.then(|| "Hay más de 3000 resultados, mostrando los primeros. Probá con una búsqueda más específica.".to_string());
                        s.input(AppMsg::DirLoadDone(gen, path_owned, Ok(note)));
                    }
                    Err(e) => s.input(AppMsg::DirLoadDone(gen, path_owned, Err(e))),
                }
            }
        });
    }

    /// Filtro común (ocultos + ruido de vista simple) — compartido entre
    /// cada tanda progresiva y la que ya viene de search_dir.
    fn filter_entries(&self, list: Vec<EntryMeta>) -> Vec<EntryMeta> {
        let show_hidden = self.show_hidden;
        let simple_mode = self.simple_mode;
        let at_root = self.current_path == "/";
        let searching = !self.search_query.trim().is_empty();
        let (ft, fs, fd) = (self.filter_type, self.filter_size, self.filter_date);
        let now_ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0);
        list.into_iter()
            .filter(|entry| {
                if searching && !search_filters_match(entry, ft, fs, fd, now_ms) {
                    return false;
                }
                if !(show_hidden || (!entry.dotfile_hidden && !entry.app_hidden)) {
                    return false;
                }
                // Vista simple: resto de descargas a medio bajar, en
                // CUALQUIER carpeta (mismo criterio que la versión web) —
                // no solo en Descargas.
                if simple_mode {
                    // Carpetas a las que el usuario no puede entrar (/boot,
                    // /lost+found...) y las carpetas del sistema en la raíz:
                    // un usuario normal no tiene nada que hacer ahí.
                    if entry.is_dir && !entry.accessible {
                        return false;
                    }
                    if at_root && entry.is_dir && SYSTEM_ROOT_DIRS.contains(&entry.name.as_str()) {
                        return false;
                    }
                    if let Some(ext) = &entry.extension {
                        if NOISE_EXTENSIONS.contains(&ext.to_lowercase().as_str()) {
                            return false;
                        }
                    }
                }
                true
            })
            .collect()
    }

    /// Una tanda progresiva de list_dir_progressive (o la única tanda de
    /// search_dir) — se agrega SIN agrupamiento de relaciones todavía
    /// (compute_groups necesita la lista completa; ver handle_dir_load_done
    /// donde se recalcula de verdad al terminar), cada archivo suelto por
    /// ahora es su propio FileGroup trivial.
    fn handle_dir_load_batch(&mut self, gen: u64, batch: Vec<EntryMeta>) {
        if gen != self.load_gen {
            return; // tanda vieja — se navegó a otro lado mientras tanto
        }
        let first_batch = self.load_gen_cleared != gen;
        if first_batch {
            // Primera tanda de esta carga: recién ACÁ se descarta el
            // listado de la carpeta anterior (no antes, para no parpadear
            // a vacío en una recarga rápida — ver el comentario en load()).
            if !self.reloading_same_path {
                self.groups.clear();
            }
            self.load_flat_entries.clear();
            self.load_gen_cleared = gen;
        }
        self.load_flat_entries.extend(self.filter_entries(batch));
        // populate_active_factory() vacía y VUELVE A CREAR cada fila de la
        // factory entera — repoblar en CADA tanda para una carpeta de
        // miles de archivos es O(n²) de trabajo de verdad en el hilo de
        // GTK (tanda 1: 40 filas, tanda 2: 80 de nuevo, ..., tanda 250:
        // 10.000) y eso SÍ traba la ventana un rato largo — bug real
        // reportado: "el programa todavía se congela al abrir carpetas
        // grandes". Con este límite de tiempo, la ventana se repuebla a lo
        // sumo cada ~120ms sin importar cuántas tandas lleguen mientras
        // tanto (igual se ve progresivo, nada más que no en CADA tanda) —
        // la última tanda siempre repuebla de verdad en handle_dir_load_done,
        // así que el estado final termina completo pase lo que pase acá.
        //
        // Bug real reportado (con medidas reales, no a ciegas): "todas
        // las columnas siguen diciendo ...", reproducido de verdad en
        // una carpeta de ~1800 archivos (Música) — cada vaciado+
        // repoblado de arriba deja las filas recién creadas SIN asignar
        // (GTK difiere el layout real al siguiente tick del reloj de
        // cuadro, no lo hace en el mismo instante) — confirmado
        // imprimiendo el ancho real de una fila JUSTO después de uno de
        // estos repoblados: 2px, contra un mínimo real de 400+. Con
        // cientos de repoblados seguidos (uno cada ~120ms durante varios
        // segundos, una carpeta grande tarda eso en terminar de listar)
        // esa fila "recién nacida sin layout" se alcanza a pintar de
        // verdad más de una vez — de ahí el parpadeo de "..." que
        // reportaba, no solo un flash de un frame. Arriba de
        // PROGRESSIVE_RENDER_LIMIT archivos ya acumulados, esta función
        // deja de repoblar en cada tanda del todo — la carpeta sigue
        // "cargando" (el spinner ya lo indica) pero la lista solo se
        // pinta UNA vez, completa y ya bien asentada, en handle_dir_
        // load_done. Perder el efecto "van apareciendo de a poco" en
        // carpetas así de grandes es mejor trato que un parpadeo
        // constante de varios segundos — folders chicas/medianas (la
        // gran mayoría) ni tocan este límite, siguen viéndose
        // progresivas como siempre.
        const RENDER_THROTTLE: std::time::Duration = std::time::Duration::from_millis(120);
        if !self.reloading_same_path
            && self.load_flat_entries.len() <= PROGRESSIVE_RENDER_LIMIT
            && (first_batch || self.last_batch_render.elapsed() >= RENDER_THROTTLE)
        {
            // Relaciones YA acá, no solo al final (ver el comentario en
            // load_flat_entries) — así "1 canción + lyrics" entra
            // agrupado desde la primera tanda que trae a los dos, en vez
            // de mostrarse separado hasta que termine TODA la carga.
            let t_b = std::time::Instant::now();
            let rules = waypoint_core::relations::list_relation_rules();
            self.groups = waypoint_core::relations::compute_groups(&self.load_flat_entries, &rules);
            if std::env::var_os("WAYPOINT_DEBUG_TIMING").is_some() {
                eprintln!("[timing] tanda: compute_groups({}) {:?}", self.load_flat_entries.len(), t_b.elapsed());
            }
            self.apply_swapped_primaries();
            self.sort_groups();
            let t_r = std::time::Instant::now();
            self.smooth_repopulate(false);
            if std::env::var_os("WAYPOINT_DEBUG_TIMING").is_some() {
                eprintln!("[timing] tanda: repoblado {:?} (a los {:?})", t_r.elapsed(), self.load_started.elapsed());
            }
            self.last_batch_render = std::time::Instant::now();
        }
    }

    /// Esconde o muestra las opciones del menú contextual según lo elegido en Preferencias.
    fn apply_context_hidden(&self, hidden: &[String]) {
        for (id, btn) in &self.context_optional {
            btn.set_visible(!hidden.iter().any(|h| h == id));
        }
    }

    /// Alto de las filas de la lista: "compact", "roomy" o el normal (cadena vacía).
    fn apply_density(window: &gtk::Widget, code: &str) {
        window.remove_css_class("density-compact");
        window.remove_css_class("density-roomy");
        match code {
            "compact" => window.add_css_class("density-compact"),
            "roomy" => window.add_css_class("density-roomy"),
            _ => {}
        }
    }

    fn handle_dir_load_done(&mut self, gen: u64, path: String, result: Result<Option<String>, String>, sender: &ComponentSender<Self>) {
        if gen != self.load_gen {
            return; // resultado viejo — se navegó a otro lado mientras tanto
        }
        self.loading = false;
        a11y::label_icon_buttons(&self.window);
        self.refresh_info_panel();
        // Bug real encontrado (pedido real: "Vídeos... se actualiza en la
        // barra de dirección y en la pestaña... pero no cambia nada en la
        // lista, me deja en la misma en la que estaba"): self.groups solo
        // se vaciaba en handle_dir_load_batch, en la PRIMERA tanda que
        // llegara — pero una carpeta VACÍA no tiene ninguna tanda que
        // enviar (list_dir_progressive nunca llama al callback si no hay
        // entradas), así que ese vaciado nunca pasaba. Acá abajo se
        // recalculaban relaciones sobre self.groups tal cual estuviera —
        // que para una carpeta vacía significaba la lista de la carpeta
        // ANTERIOR, intacta, mostrada como si fuera el contenido de la
        // carpeta nueva. Mismo chequeo load_gen_cleared que ya usa
        // handle_dir_load_batch, así que si YA se vació ahí (carpeta con
        // contenido) esto no hace nada de más.
        if self.load_gen_cleared != gen {
            self.groups.clear();
            self.load_flat_entries.clear();
            self.load_gen_cleared = gen;
        }
        match result {
            Ok(note) => {
                // Recálculo final con la lista PLANA completa acumulada
                // (self.load_flat_entries, no self.groups — self.groups ya
                // viene agrupado desde handle_dir_load_batch, así que
                // "aplanarlo" de vuelta perdería los secundarios que ya
                // quedaron colgados adentro de cada grupo). Los
                // "fantasmas" que agrupe esto quedan colgados en
                // self.groups (accesibles desde "Abrir también") en vez
                // de ocupar su propia fila.
                let t_f = std::time::Instant::now();
                let rules = waypoint_core::relations::list_relation_rules();
                self.groups = waypoint_core::relations::compute_groups(&self.load_flat_entries, &rules);
                self.apply_swapped_primaries();
                self.sort_groups();
                if std::env::var_os("WAYPOINT_DEBUG_TIMING").is_some() {
                    eprintln!("[timing] final: grupos+orden {:?} (a los {:?})", t_f.elapsed(), self.load_started.elapsed());
                }
                // Ver el comentario grande en smooth_repopulate — esta
                // repoblación FINAL (siempre corre, con TODA la lista ya
                // completa) es tan propensa al parpadeo de "..." como
                // las de carga progresiva, medido de nuevo en Música
                // (~950 archivos).
                self.smooth_repopulate(true);
                if std::env::var_os("WAYPOINT_DEBUG_TIMING").is_some() {
                    eprintln!("[timing] {path}: lista pintada a los {:?} del inicio de la carga ({} filas)", self.load_started.elapsed(), self.groups.len());
                }
                // Repoblar la factory le deja a GTK una selección
                // espontánea en la primera fila (mismo motivo que el
                // Ctrl+X de la vuelta pasada) — CUALQUIER recarga normal
                // de carpeta pasa por acá (Pegar, Eliminar, crear
                // archivo/carpeta...), así que se limpia acá una sola
                // vez para todos esos casos en vez de en cada mensaje
                // por separado. Pedido real: "al pegar un archivo
                // también se selecciona el primer archivo" y "al entrar
                // a una carpeta nueva... se termina seleccionando el
                // primer archivo solo, no importa de qué manera".
                // Diferido (ver deselect_all_deferred) — llamarlo
                // synchrónico acá mismo no alcanzaba, la selección
                // espontánea de GTK gana igual por correr en un paso
                // posterior. SOLO cuando no hay ninguna selección
                // puntual pendiente que restaurar más abajo — si la hay,
                // ESA gana la carrera (ya hace su propio grab_focus
                // synchrónico, que GTK respeta al asentar) y este
                // deselect la pisaría también si corriera igual.
                if self.pending_rename_after_load.is_none() && self.pending_select_after_load.is_none() && self.pending_select_index_after_load.is_none() {
                    self.deselect_all_deferred();
                }

                // Recién ahora, con self.groups ya poblado de verdad, se
                // puede entrar en el renombrado in-line de lo que se
                // acaba de crear (Nueva carpeta/Nuevo archivo/plantilla —
                // ver esos mensajes). Antes de esto, la fila todavía no
                // existía como para apuntarle el popover.
                if let Some(new_path) = self.pending_rename_after_load.take() {
                    if let Some(entry) = self.groups.iter().find(|g| g.primary.path == new_path).map(|g| g.primary.clone()) {
                        self.start_rename(entry);
                    }
                }
                if let Some(target) = self.pending_select_after_load.take() {
                    self.reselect_by_paths(&[target]);
                }
                if let Some(idx) = self.pending_select_index_after_load.take() {
                    // Clampeado al último índice válido — si se borró
                    // justo el ÚLTIMO archivo de la lista, "el mismo
                    // lugar" ya no existe, así que cae en el que quedó
                    // último (mismo criterio de siempre en este tipo de
                    // UX).
                    if !self.groups.is_empty() {
                        let clamped = idx.min(self.groups.len() as i32 - 1).max(0);
                        match self.view_mode {
                            ViewMode::List => {
                                {
                                    self.list_widget.select_index(clamped);
                                    // Pedido real: "al eliminar un
                                    // archivo, me lleva al inicio de la
                                    // lista, haz que me deje justo donde
                                    // estaba" — select_row SÍ dejaba
                                    // seleccionado el lugar correcto,
                                    // pero repoblar la lista entera
                                    // vuelve a scrollear al TOPE (ver
                                    // populate_active_factory) y nada
                                    // scrolleaba de vuelta hacia la
                                    // selección real — grab_focus le pide
                                    // a GTK que traiga el widget enfocado
                                    // a la vista, que es justo lo que
                                    // hace falta acá.
                                    self.list_widget.focus_index(clamped);
                                }
                            }
                            ViewMode::Grid => {
                                {
                                    self.grid_list.select_index(clamped);
                                    self.grid_list.focus_index(clamped);
                                }
                            }
                        }
                    }
                }

                if let Some(prev) = self.pending_history_push.take() {
                    self.back.push(prev);
                    self.forward.clear();
                }
                if note.is_some() {
                    self.error = note;
                }

                // Miniaturas de video de verdad — pedido real: "los mp4/
                // archivos de video no tienen preview" → "generalo con
                // ffmpegthumbnailer". El filtro (¿es video? ¿ya tiene
                // miniatura cacheada?) corre ACÁ, en el hilo de GTK — es
                // barato, solo mira mime + un stat por archivo, nada de
                // decodificar nada — así el hilo de fondo de abajo solo
                // hace el trabajo de verdad caro (ffmpegthumbnailer,
                // frame real) para los que hacen falta.
                let pending: Vec<String> = self
                    .groups
                    .iter()
                    .flat_map(|g| std::iter::once(&g.primary).chain(g.secondary.iter()))
                    .filter(|e| e.mime.as_deref().is_some_and(|m| m.starts_with("video/")))
                    .filter(|e| waypoint_core::icon_resolve::cached_thumbnail(&e.path).is_none())
                    .map(|e| e.path.clone())
                    .collect();
                if !pending.is_empty() {
                    let s = sender.clone();
                    std::thread::spawn(move || {
                        for video_path in pending {
                            if let Ok(thumb) = waypoint_core::icon_resolve::generate_video_thumbnail(&video_path) {
                                s.input(AppMsg::ThumbnailReady(gen, video_path, thumb));
                            }
                        }
                    });
                }

                // Portadas embebidas de canciones que todavía no están en la
                // caché: se extraen en segundo plano, de a poco (4 hilos), en el
                // orden de la lista, así lo que se ve primero aparece primero.
                // Las que no traen portada quedan marcadas y no se releen.
                let pending_covers: Vec<String> = self
                    .groups
                    .iter()
                    .flat_map(|g| std::iter::once(&g.primary).chain(g.secondary.iter()))
                    .filter(|e| !e.is_dir && e.extension.as_deref().is_some_and(waypoint_core::icon_resolve::is_audio_cover_extension))
                    .filter(|e| waypoint_core::icon_resolve::audio_cover_needs_generation(&e.path))
                    .map(|e| e.path.clone())
                    .collect();
                if !pending_covers.is_empty() {
                    let workers = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(2).clamp(1, 4);
                    // Cola en orden (se saca del frente), cancelable: si se navega a
                    // otra carpeta (gen distinto) los hilos paran solos.
                    let queue = std::sync::Arc::new(std::sync::Mutex::new(std::collections::VecDeque::from(pending_covers)));
                    let cancel = self.search_cancel_gen.clone();
                    for _ in 0..workers {
                        let queue = queue.clone();
                        let cancel = cancel.clone();
                        let s = sender.clone();
                        std::thread::spawn(move || loop {
                            if cancel.load(std::sync::atomic::Ordering::Relaxed) != gen {
                                break;
                            }
                            let next = queue.lock().ok().and_then(|mut q| q.pop_front());
                            let Some(song) = next else { break };
                            if let Ok(thumb) = waypoint_core::icon_resolve::generate_audio_cover_thumbnail(&song) {
                                s.input(AppMsg::ThumbnailReady(gen, song, thumb));
                            }
                        });
                    }
                }

                // Imágenes en formatos que GTK no decodifica (AVIF, WebP, HEIC,
                // SVG, RAW...): se convierten a PNG chico con las herramientas
                // del sistema, varias en paralelo, sin frenar el listado.
                let pending_tool: Vec<String> = self
                    .groups
                    .iter()
                    .flat_map(|g| std::iter::once(&g.primary).chain(g.secondary.iter()))
                    .filter(|e| !e.is_dir && e.extension.as_deref().is_some_and(waypoint_core::icon_resolve::is_tool_image_extension))
                    .filter(|e| e.icon_path.as_deref().is_none_or(|p| !p.contains("/waypoint-img/")))
                    .map(|e| e.path.clone())
                    .collect();
                if !pending_tool.is_empty() {
                    let workers = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(2).clamp(1, 4);
                    let queue = std::sync::Arc::new(std::sync::Mutex::new(pending_tool));
                    for _ in 0..workers {
                        let queue = queue.clone();
                        let s = sender.clone();
                        std::thread::spawn(move || loop {
                            let next = queue.lock().ok().and_then(|mut q| q.pop());
                            let Some(img_path) = next else { break };
                            if let Ok(thumb) = waypoint_core::icon_resolve::generate_tool_thumbnail(&img_path) {
                                s.input(AppMsg::ThumbnailReady(gen, img_path, thumb));
                            }
                        });
                    }
                }

                // Documentos (PDF, Office...): primera página con las herramientas del sistema.
                let pending_docs: Vec<(String, Option<String>)> = self
                    .groups
                    .iter()
                    .flat_map(|g| std::iter::once(&g.primary).chain(g.secondary.iter()))
                    .filter(|e| !e.is_dir && e.icon_path.as_deref().is_none_or(|p| !p.contains("/waypoint-doc/")))
                    .filter(|e| e.icon_path.is_none() || e.mime.as_deref() == Some("application/pdf"))
                    .filter(|e| waypoint_core::icon_resolve::is_document_thumbnail_candidate(e.mime.as_deref(), e.extension.as_deref()))
                    .map(|e| (e.path.clone(), e.mime.clone()))
                    .collect();
                if !pending_docs.is_empty() {
                    let queue = std::sync::Arc::new(std::sync::Mutex::new(pending_docs));
                    for _ in 0..2 {
                        let queue = queue.clone();
                        let s = sender.clone();
                        std::thread::spawn(move || loop {
                            let next = queue.lock().ok().and_then(|mut q| q.pop());
                            let Some((doc_path, mime)) = next else { break };
                            if let Ok(thumb) = waypoint_core::icon_resolve::generate_document_thumbnail(&doc_path, mime.as_deref()) {
                                s.input(AppMsg::ThumbnailReady(gen, doc_path, thumb));
                            }
                        });
                    }
                }

                // Miniatura embebida de .blend — pedido real: "hay
                // algunos archivos como el de blender que tienen un tipo
                // de preview especial... esta app no lo muestra". Mismo
                // criterio que arriba: filtro barato acá (extensión +
                // ¿ya está cacheada?), el trabajo de verdad (leer y
                // parsear el archivo, a veces descomprimirlo entero)
                // pasa al hilo de fondo. No hace falta mirar el mime acá
                // — la extensión ya alcanza, y evita depender de que
                // mime_guess reconozca ".blend" con algo distintivo.
                let pending_blend: Vec<String> = self
                    .groups
                    .iter()
                    .flat_map(|g| std::iter::once(&g.primary).chain(g.secondary.iter()))
                    .filter(|e| e.extension.as_deref() == Some("blend"))
                    .filter(|e| waypoint_core::icon_resolve::cached_thumbnail(&e.path).is_none())
                    .map(|e| e.path.clone())
                    .collect();
                if !pending_blend.is_empty() {
                    let s = sender.clone();
                    std::thread::spawn(move || {
                        for blend_path in pending_blend {
                            if let Ok(thumb) = waypoint_core::icon_resolve::generate_blend_thumbnail(&blend_path) {
                                s.input(AppMsg::ThumbnailReady(gen, blend_path, thumb));
                            }
                        }
                    });
                }
            }
            Err(e) => {
                let msg = format!("No se pudo abrir '{path}': {e}");
                self.pending_history_push = None;
                // Volver a la carpeta anterior: sin esto la barra de
                // dirección/pestaña quedaban apuntando a la carpeta que
                // falló mientras la lista seguía mostrando la vieja.
                if let Some(prev) = self.load_prev_path.take() {
                    self.load(&prev, sender);
                    self.load_prev_path = None; // evita rebote si la anterior también falla
                    self.error = Some(msg);
                    return;
                }
                self.error = Some(msg);
            }
        }
        self.refresh_installed_apps(sender);
        self.rebuild_tab_bar(sender);
    }

    /// Llena SOLO la factory de la vista activa (lista o grilla) a partir
    /// de `self.groups`, ya calculado — la otra queda vacía hasta que se
    /// alterne a esa vista (ver SetViewMode). Reduce a la mitad el
    /// trabajo de construir widgets de verdad en carpetas grandes: antes
    /// se armaban las DOS listas siempre, se viera una sola a la vez.
    /// ¿Está `path` marcado para "Cortar" ahora mismo? (Copiar no atenúa
    /// nada — el archivo original sigue intacto ahí, solo Cortar lo dejaría
    /// en otro lado.) Pedido real: "al darle cortar a un archivo, este se
    /// pone gris para indicar eso" — mismo criterio que Windows/Nautilus.
    fn is_cut_path(&self, path: &str) -> bool {
        matches!(&self.clipboard, Some((ClipMode::Cut, paths)) if paths.iter().any(|p| p == path))
    }

    /// `register_size_group`: si hay que recorrer TODAS las filas de la
    /// lista (búsqueda CSS por cada una, ×3 columnas) para sumarlas al
    /// SizeGroup — false en el llamador de las tandas de carga
    /// progresiva (ver handle_dir_load_batch). Bug real reportado, una
    /// vez arreglado el ancho "de arranque" (ver el comentario grande de
    /// column_widths más abajo), TODAVÍA quedaba "...": el recorrido
    /// entero de la lista para el SizeGroup se repetía en CADA tanda de
    /// una carpeta grande (miles de archivos), cada vez más caro a
    /// medida que crecía la lista — eso solo, sumado a docenas de tandas
    /// seguidas, alcanzaba para tapar el hilo de GTK el tiempo
    /// suficiente como para que ni siquiera termine de PINTAR un frame
    /// (confirmado: `.width()` de una fila recién creada da 0 hasta que
    /// GTK hace su propio paso de layout — no es que el valor esté mal,
    /// es que ese paso nunca llega a correr en medio de la ráfaga).
    /// Saltearlo durante la carga progresiva no pierde nada: cada fila
    /// YA nace con el ancho correcto (ver column_widths de verdad, más
    /// abajo) — el SizeGroup sólo hace falta para seguir un arrastre EN
    /// VIVO, y nadie arrastra una columna mientras una carpeta todavía
    /// está cargando. La tanda FINAL (handle_dir_load_done) sí lo hace
    /// una vez, de verdad, dejando todo registrado para cuando haga
    /// falta.
    /// Envoltorio de populate_active_factory que además tapa el
    /// parpadeo real de "..." — bug real reportado varias veces, seguido
    /// buscando la causa hasta el final: medido de nuevo con una
    /// carpeta de ~950 archivos (Música), CADA repoblado real (tanto los
    /// de carga progresiva como el final) deja las filas recién creadas
    /// con 2px de ancho (GTK todavía no corrió su paso de layout, que
    /// queda diferido al siguiente tick del reloj de cuadro — no es un
    /// valor mal calculado, es que ese paso nunca llegó a correr antes
    /// de que algo lo mida/pinte) — confirmado que esto pasa desde tan
    /// solo ~40 filas, no únicamente en repoblados gigantes.
    ///
    /// Con folders chicas (la gran mayoría, ver SMOOTH_THRESHOLD) este
    /// paso extra ni se nota (populate_active_factory ya termina y
    /// GTK ya asignó todo antes de que el usuario pueda ver nada) —
    /// agregarle SIEMPRE la ocultación de acá metería un retraso
    /// artificial en la navegación más común, así que solo entra en
    /// juego arriba de ese umbral. Para folders grandes: la lista se
    /// pone invisible por OPACIDAD (nunca por visibilidad — un widget
    /// invisible en GTK4 deja de recibir layout del todo, lo que solo
    /// movería este mismo problema a cuando se lo vuelve a mostrar,
    /// nunca lo resolvería) justo antes de repoblar, y un token
    /// compartido (render_smooth_token) decide si esta invocación en
    /// particular sigue siendo la más reciente al momento de revelarla
    /// de nuevo — sin esto, un repoblado nuevo que llega DURANTE la
    /// espera de uno viejo (carga progresiva real: pasa seguido) podría
    /// revelar la lista de vuelta ANTES de que el repoblado nuevo
    /// termine de asentarse, mostrando el mismo parpadeo que se está
    /// tratando de evitar.
    /// Limpia la selección real DESPUÉS de que GTK termine su propio
    /// ciclo de layout — bug real reportado: "al hacer muchas acciones,
    /// se termina seleccionando el primer archivo solo (entrar a una
    /// carpeta nueva, regresar de una carpeta, cambiar de orden/vista/
    /// zoom, etc.) no importa de qué manera". Repoblar la ListBox/
    /// FlowBox entera (smooth_repopulate/populate_active_factory) le
    /// deja a GTK una selección REAL (no solo un anillo de foco) en la
    /// primera fila nueva — llamar unselect_all() en el mismo instante
    /// synchrónico que repuebla NO alcanza: esa selección espontánea de
    /// GTK se asigna en un paso posterior (foco/layout diferido al
    /// siguiente ciclo del bucle principal), así que pisa cualquier
    /// unselect_all() que haya corrido ANTES — mismo patrón de timing ya
    /// encontrado con el recuadro de renombrado y la selección de texto
    /// del rename. Diferir el unselect_all acá (glib::idle_add_local_
    /// once) hace que corra DESPUÉS de esa asignación espontánea, no
    /// antes, así que gana de verdad.
    fn deselect_all_deferred(&self) {
        let list_widget = self.list_widget.clone();
        let grid_list = self.grid_list.clone();
        gtk::glib::idle_add_local_once(move || {
            list_widget.unselect_all();
            grid_list.unselect_all();
        });
    }

    /// Las listas virtualizadas no parpadean (solo arman las filas visibles y
    /// repintan lo que cambió), así que ya no hace falta ocultar nada.
    fn smooth_repopulate(&mut self, register_size_group: bool) {
        self.populate_active_factory(register_size_group);
    }

    /// Pone la vista activa al día con `self.groups`. `sync` compara con lo que
    /// ya hay y toca solo lo que cambió (borrar, agregar, llegó una miniatura,
    /// "cortar"...), así que se conserva el scroll y la selección de lo que no
    /// cambió. La vista que no se ve se vacía para no ocupar memoria.
    fn populate_active_factory(&mut self, _register_size_group: bool) {
        let t_pop = std::time::Instant::now();
        let icon_size = self.icon_size;
        let is_cut = |path: &str| self.is_cut_path(path);
        let searching = self.mode == Mode::Folder && !self.search_query.trim().is_empty();
        let rows: Vec<vlist::RowData> = self
            .groups
            .iter()
            .map(|g| vlist::RowData { entry: g.primary.clone(), secondary_count: g.secondary.len(), cut: is_cut(&g.primary.path), subpath: if searching { relative_parent(&self.current_path, &g.primary.path) } else { None } })
            .collect();
        match self.view_mode {
            ViewMode::List => {
                self.list_widget.sync(rows, icon_size);
                if self.rendered_view == Some(ViewMode::Grid) {
                    self.grid_list.clear();
                }
            }
            ViewMode::Grid => {
                self.grid_list.sync(rows, icon_size);
                if self.rendered_view == Some(ViewMode::List) {
                    self.list_widget.clear();
                }
            }
        }
        self.rendered_view = Some(self.view_mode);
        if std::env::var_os("WAYPOINT_DEBUG_TIMING").is_some() {
            eprintln!("[timing] populate_active_factory total {:?}", t_pop.elapsed());
        }
    }

    /// "Buscar en Documentos" — con el nombre de la carpeta de verdad, sin "…".
    fn search_placeholder(&self) -> String {
        if self.mode == Mode::Trash {
            return "Buscar en la papelera".to_string();
        }
        let home = waypoint_core::user_dirs::get_user_dirs().home;
        let name = if self.current_path == home {
            crate::i18n::tr("Inicio").to_string()
        } else {
            std::path::Path::new(&self.current_path).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| self.current_path.clone())
        };
        format!("Buscar en {name}")
    }

    fn command_bar_state(&self) -> commandbar::BarState {
        commandbar::BarState {
            sel_count: self.sel_count,
            sel_extractable: self.sel_extractable,
            show_hidden: self.show_hidden,
            simple_mode: self.simple_mode,
            installed_apps: self.show_installed_apps,
            search_recursive: self.search_recursive,
            search_content: self.search_content,
            search_global: self.search_global,
            search_case: self.search_case,
            search_regex: self.search_regex,
            cols: self.column_pref.get(),
            sort_field: Some(self.sort_field),
            sort_ascending: self.sort_ascending,
            grid: self.view_mode == ViewMode::Grid,
            compact: self.compact_grid,
            extra_col: self.extra_kind.clone(),
            icon_size: self.icon_size,
            split: self.split_view,
            info: self.info_visible,
            tree: self.tree_visible,
            hidden_items: self.command_bar_hidden.clone(),
        }
    }

    /// Prende la barra de progreso de abajo para una operación en segundo plano
    /// (comprimir/extraer) y repinta ~7 veces por segundo mientras dure. Hay que
    /// llamar a `finish_op_progress` al terminar.
    fn start_op_progress(&mut self, sender: &ComponentSender<Self>, verb: &str, name: &str) -> std::sync::Arc<fs_ops::OpProgress> {
        self.busy_label = Some(verb.to_string());
        self.busy_flag.set(true);
        let progress = std::sync::Arc::new(fs_ops::OpProgress::default());
        if let Ok(mut cur) = progress.current.lock() {
            *cur = std::path::Path::new(name).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        }
        self.op_progress = Some(progress.clone());
        let s = sender.clone();
        let watch = progress.clone();
        gtk::glib::timeout_add_local(std::time::Duration::from_millis(150), move || {
            if std::sync::Arc::strong_count(&watch) <= 2 {
                return gtk::glib::ControlFlow::Break;
            }
            s.input(AppMsg::ProgressTick);
            gtk::glib::ControlFlow::Continue
        });
        progress
    }

    /// Hace la operación ya si no hay otra en curso; si la hay, queda en cola y arranca sola
    /// cuando la anterior termina.
    fn run_or_queue(&mut self, sender: &ComponentSender<Self>, job: impl FnOnce(&mut AppModel, &ComponentSender<AppModel>) + 'static) {
        if self.op_progress.is_none() {
            job(self, sender);
        } else {
            self.op_queue.push_back(Box::new(job));
            sender.input(AppMsg::ShowNotice(format!("En cola: {} operación(es) esperando", self.op_queue.len())));
        }
    }

    /// Arranca la siguiente operación en cola, si hay y no hay otra corriendo.
    fn next_queued(&mut self) {
        if self.op_progress.is_some() {
            return;
        }
        if let Some(job) = self.op_queue.pop_front() {
            let s = self.op_sender.clone();
            job(self, &s);
        }
    }

    fn finish_op_progress(&mut self) {
        self.op_progress = None;
        taskbar::set_progress(None);
        self.busy_label = None;
        self.busy_flag.set(false);
    }

    fn start_extract(&mut self, archive_path: String, sender: &ComponentSender<Self>) {
        self.run_or_queue(sender, move |me, sender| {
            let s = sender.clone();
            let progress = me.start_op_progress(sender, "Extrayendo…", &archive_path);
            std::thread::spawn(move || {
                s.input(AppMsg::ExtractDone(waypoint_core::archive::extract_archive_here(archive_path, Some(&progress))));
            });
        });
    }

    /// "Copiando… 1.2 GB de 4.0 GB · archivo.iso" para la barra de progreso.
    fn progress_text(&self) -> String {
        let Some(p) = &self.op_progress else { return String::new() };
        let done = p.done.load(std::sync::atomic::Ordering::Relaxed);
        let total = p.total.load(std::sync::atomic::Ordering::Relaxed);
        let mut verb = self.busy_label.clone().unwrap_or_else(|| "Trabajando…".to_string());
        if !self.op_queue.is_empty() {
            verb = format!("{verb} (+{} en cola)", self.op_queue.len());
        }
        let name = p.current.lock().map(|c| c.clone()).unwrap_or_default();
        if p.percent_mode.load(std::sync::atomic::Ordering::Relaxed) {
            return format!("{verb} {done}% · {name}");
        }
        if total == 0 {
            return format!("{verb} {name}");
        }
        let extra = match p.speed_and_eta() {
            Some((speed, eta)) => {
                let eta_text = if eta >= 3600 { format!("{} h {} min", eta / 3600, (eta % 3600) / 60) } else if eta >= 60 { format!("{} min {} s", eta / 60, eta % 60) } else { format!("{eta} s") };
                format!(" · {}/s · faltan {eta_text}", format::human_size(speed))
            }
            None => String::new(),
        };
        format!("{verb} {} de {}{extra} · {name}", format::human_size(done), format::human_size(total))
    }

    /// Texto de la barra de estado — cantidad de archivos, de carpetas, y
    /// tamaño total REAL (recursivo, subcarpetas incluidas — pedido real:
    /// "debería contar también el peso de las carpetas hijas, no solo los
    /// archivos directos"). El conteo de archivos/carpetas sigue siendo
    /// solo de esta carpeta (contar TODO recursivo ahí también sería otra
    /// cuenta cara aparte, y no es lo que se pidió). Ítems agrupados (ver
    /// relations.rs) cuentan solo por el "principal" de cada grupo, igual
    /// que se ven en el listado. El tamaño recursivo se calcula aparte en
    /// background (ver recursive_total_size/load()) — mientras no está
    /// listo, se avisa en vez de mostrar un número que todavía no es real.
    fn status_text(&self) -> String {
        // Modo Papelera — conteo y peso de lo que hay en la papelera
        // (pedido real: "deja la barra inferior que da info sobre la
        // carpeta"). Los ítems vienen de la factory de papelera, así que
        // respeta también el filtro de búsqueda activo.
        if self.mode == Mode::Trash {
            let n = self.trash_entries.len();
            let total: u64 = (0..n)
                .filter_map(|i| self.trash_entries.get(i))
                .filter(|row| !row.entry.is_dir)
                .map(|row| row.entry.size)
                .sum();
            let base = format!("{n} elemento{} en la papelera · {}", if n == 1 { "" } else { "s" }, crate::format::human_size(total));
            return match &self.busy_label {
                Some(label) => format!("{label} · {base}"),
                None => base,
            };
        }
        let dirs = self.groups.iter().filter(|g| g.primary.is_dir).count();
        let files = self.groups.len() - dirs;
        let size_str = match self.recursive_total_size {
            Some(total) => format::human_size(total),
            None => "calculando…".to_string(),
        };
        let base = format!(
            "{files} archivo{} · {dirs} carpeta{} · {size_str} en total",
            if files == 1 { "" } else { "s" },
            if dirs == 1 { "" } else { "s" },
        );
        // Pedido real (revisión de comodidad): "copiar/mover no da
        // ninguna señal mientras corre en segundo plano" — se antepone
        // acá, en la misma barra de estado que ya existía, en vez de
        // sumar otro indicador nuevo aparte.
        match &self.busy_label {
            Some(label) => format!("{label} · {base}"),
            None => base,
        }
    }

    /// Segunda mitad de la barra de estado — qué hay seleccionado ahora
    /// mismo, igual que la maqueta (statusSel: "Ningún elemento
    /// seleccionado" / '"archivo.ext" seleccionado' / "N elementos
    /// seleccionados"). No existía ANTES — la barra de estado solo tenía
    /// el conteo general, nunca decía qué estaba seleccionado.
    fn selection_status_text(&self) -> String {
        // Modo Papelera — lo seleccionado sale de la factory de papelera
        // (mismos criterios que las carpetas: cuántos y cuánto pesan).
        if self.mode == Mode::Trash {
            let sel: Vec<&trash_row::TrashRow> = self
                .trash_entries
                .widget()
                .selected_rows()
                .iter()
                .filter_map(|r| self.trash_entries.get(r.index() as usize))
                .collect();
            let n = sel.len();
            if n == 0 {
                return "Ningún elemento seleccionado".to_string();
            }
            let file_total: u64 = sel.iter().filter(|row| !row.entry.is_dir).map(|row| row.entry.size).sum();
            let dirs = sel.iter().filter(|row| row.entry.is_dir).count();
            if dirs > 0 {
                return format!("{n} elemento{} seleccionado{} ({} + {dirs} carpeta{})", if n == 1 { "" } else { "s" }, if n == 1 { "" } else { "s" }, crate::format::human_size(file_total), if dirs == 1 { "" } else { "s" });
            }
            return format!("{n} elemento{} seleccionado{} ({})", if n == 1 { "" } else { "s" }, if n == 1 { "" } else { "s" }, crate::format::human_size(file_total));
        }
        let sel = self.selected_entries();
        let n = sel.len();
        if n == 0 {
            return "Ningún elemento seleccionado".to_string();
        }
        // Pedido real: "no hace falta que diga el nombre del archivo
        // seleccionado, solo haz que diga que hay 1 elemento
        // seleccionado" — antes, con UN solo archivo, esto mostraba
        // "archivo.ext" seleccionado (el nombre ya se ve clarísimo en la
        // fila/celda misma, no hacía falta repetirlo acá). Ahora usa el
        // mismo formato "N elemento(s) seleccionado(s)" que ya se usaba
        // con selecciones de más de uno.
        //
        // Pedido real (revisión a fondo de UX): seleccionar varios
        // archivos solo decía CUÁNTOS eran, nunca cuánto pesaban en
        // total — algo que cualquier explorador de archivos muestra de
        // una. Solo se suma el tamaño de ARCHIVOS sueltos: el "size" de
        // una carpeta en el filesystem es el de su propio nodo (unos
        // KB), no el de lo que tiene adentro — sumarlo ahí daría un
        // total sin sentido, así que las carpetas se cuentan aparte, sin
        // tamaño.
        let file_total: u64 = sel.iter().filter(|e| !e.is_dir).map(|e| e.size).sum();
        let dirs = sel.iter().filter(|e| e.is_dir).count();
        let base = if n == 1 && dirs == 1 {
            "1 elemento seleccionado".to_string()
        } else if dirs > 0 {
            format!("{n} elemento{} seleccionado{} ({} + {dirs} carpeta{})", if n == 1 { "" } else { "s" }, if n == 1 { "" } else { "s" }, format::human_size(file_total), if dirs == 1 { "" } else { "s" })
        } else {
            format!("{n} elemento{} seleccionado{} ({})", if n == 1 { "" } else { "s" }, if n == 1 { "" } else { "s" }, format::human_size(file_total))
        };
        // Pedido real: "que diga cuántos archivos hay relacionados, no
        // importa cuántos archivos estén seleccionados" — antes solo se
        // sumaba con UN elemento seleccionado (con varios, "relacionados
        // con cuál de todos" no era una pregunta clara con nombre de por
        // medio, pero ahora que ya no se nombra a nadie, sumar el total
        // de todos los seleccionados sí tiene sentido).
        let secondary_count: usize = self.selected_groups().iter().map(|g| g.secondary.len()).sum();
        if secondary_count > 0 {
            format!("{base} · {secondary_count} archivo{} relacionado{}", if secondary_count == 1 { "" } else { "s" }, if secondary_count == 1 { "" } else { "s" })
        } else {
            base
        }
    }

    /// Reordena self.groups según sort_field/sort_ascending — carpetas
    /// siempre primero (como el explorador de Windows), el campo elegido
    /// decide el orden DENTRO de cada uno de esos dos grupos.
    /// Esconde/muestra una columna de datos (0=Modificado, 1=Tipo,
    /// 2=Tamaño) — pedido real: "no se pueden ocultar columnas en vista
    /// de lista". Actualiza la cabecera, la manija de resize y CADA fila
    /// ya existente directo (mismo mecanismo que el resize en vivo —
    /// ver connect_drag_update — no hay #[watch] posible sobre un
    /// Rc<Cell<>> compartido, ver el comentario grande en ColumnWidths).
    fn toggle_column_visible(&mut self, idx: usize) {
        let mut v = self.column_pref.get();
        match idx {
            0 => v.0 = !v.0,
            1 => v.1 = !v.1,
            _ => v.2 = !v.2,
        }
        self.column_pref.set(v);
        // Pedido real (revisión de comodidad): "las columnas no se
        // recuerdan al reiniciar".
        let mut p = preferences::load();
        p.col_modified_visible = v.0;
        p.col_kind_visible = v.1;
        p.col_size_visible = v.2;
        preferences::save(&p);
        self.apply_responsive_columns();
    }

    /// Muestra las columnas que el usuario eligió, pero solo las que caben: con la ventana angosta
    /// (o el panel de información abierto) se esconden primero Tipo, después Modificado y por
    /// último Tamaño, para que el nombre nunca quede aplastado.
    fn apply_responsive_columns(&mut self) {
        let width = self.list_wrap_box.width();
        if width <= 0 {
            return;
        }
        let pref = self.column_pref.get();
        let (wd, wk, ws) = self.column_widths.get();
        let mut eff = pref;
        // 70 = ícono + márgenes de la fila; 160 = el mínimo que le dejamos al nombre.
        let extra_w = if self.extra_kind.is_empty() { 0 } else { vlist::EXTRA_WIDTH + 6 };
        let needed = |e: (bool, bool, bool), x: i32| 70 + 160 + x + if e.0 { wd + 6 } else { 0 } + if e.1 { wk + 6 } else { 0 } + if e.2 { ws + 6 } else { 0 };
        // La columna extra es lo primero que se esconde cuando falta ancho.
        let extra_fits = self.extra_kind.is_empty() || needed(pref, extra_w) <= width;
        if extra_fits != self.extra_shown && !self.extra_kind.is_empty() || (self.extra_kind.is_empty() && self.extra_shown) {
            self.extra_shown = extra_fits && !self.extra_kind.is_empty();
            vlist::set_extra(&self.extra_kind, self.extra_shown);
            self.populate_active_factory(true);
        }
        for hide in [1usize, 0, 2] {
            if needed(eff, 0) <= width {
                break;
            }
            match hide {
                0 => eff.0 = false,
                1 => eff.1 = false,
                _ => eff.2 = false,
            }
        }
        let old = self.column_visible.get();
        if old == eff {
            return;
        }
        self.column_visible.set(eff);
        for (idx, (was, now)) in [(old.0, eff.0), (old.1, eff.1), (old.2, eff.2)].into_iter().enumerate() {
            if was != now {
                if let Some(handle) = self.column_handles.get(idx) {
                    handle.header_btn.set_visible(now);
                    handle.widget.set_visible(now);
                }
                self.list_widget.for_each_column_label(idx, |l| l.set_visible(now));
            }
        }
    }

    /// Intercambia principal/secundario en los grupos donde el usuario lo pidió.
    fn apply_swapped_primaries(&mut self) {
        if self.swapped_primaries.is_empty() {
            return;
        }
        for g in &mut self.groups {
            if let Some(pos) = g.secondary.iter().position(|e| self.swapped_primaries.contains(&e.path)) {
                let new_primary = g.secondary.remove(pos);
                let old_primary = std::mem::replace(&mut g.primary, new_primary);
                g.secondary.insert(0, old_primary);
            }
        }
    }

    /// Título de la ventana: la carpeta donde estás, para distinguir ventanas
    /// en la barra de tareas.
    fn window_title(&self) -> String {
        let p = self.current_path.as_str();
        let home = std::env::var("HOME").unwrap_or_default();
        let name = if p == "Papelera" {
            "Papelera".to_string()
        } else if p == "/" {
            "/".to_string()
        } else if !home.is_empty() && p.trim_end_matches('/') == home {
            crate::i18n::tr("Inicio").to_string()
        } else {
            let shown = waypoint_core::archive::parse_virtual_path(p).map(|(a, _)| a).unwrap_or_else(|| p.to_string());
            std::path::Path::new(shown.trim_end_matches('/')).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or(shown)
        };
        format!("{name} — Waypoint Explorer")
    }

    /// Rellena `host` con las acciones de los menús de servicio de KDE que aplican a
    /// `targets` (vacío si no hay ninguna), con un separador arriba.
    fn fill_service_host(&self, host: &gtk::Box, popover: &gtk::Popover, targets: Vec<waypoint_core::service_menus::Target>, sender: &ComponentSender<Self>) {
        while let Some(c) = host.first_child() {
            host.remove(&c);
        }
        let actions = waypoint_core::service_menus::actions_for(&targets);
        if actions.is_empty() {
            return;
        }
        host.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        let paths: Vec<String> = targets.iter().map(|t| t.path.clone()).collect();
        let cwd = if self.mode == Mode::Folder { self.current_path.clone() } else { "/".to_string() };
        for action in actions {
            let btn = gtk::Button::builder().css_classes(["flat"]).build();
            let inner = gtk::Box::new(gtk::Orientation::Horizontal, 8);
            let icon = action.icon.as_deref().filter(|i| !i.is_empty()).unwrap_or("system-run-symbolic");
            let image = if icon.starts_with('/') { gtk::Image::from_file(icon) } else { gtk::Image::from_icon_name(icon) };
            inner.append(&image);
            let text = match &action.submenu {
                Some(sub) => format!("{sub}: {}", action.name),
                None => action.name.clone(),
            };
            let lbl = gtk::Label::new(Some(&text));
            lbl.set_halign(gtk::Align::Start);
            lbl.set_hexpand(true);
            inner.append(&lbl);
            btn.set_child(Some(&inner));
            btn.set_halign(gtk::Align::Fill);
            let (popover, paths, cwd, s) = (popover.clone(), paths.clone(), cwd.clone(), sender.clone());
            btn.connect_clicked(move |_| {
                popover.popdown();
                if let Err(e) = waypoint_core::service_menus::run(&action, &paths, &cwd) {
                    s.input(AppMsg::ServiceFailed(e));
                }
            });
            host.append(&btn);
        }
    }

    /// Apila una acción para Ctrl+Z (las más viejas se descartan pasado el máximo).
    /// Rellena el panel de información con lo seleccionado (solo si está visible).
    fn refresh_info_panel(&self) {
        if !self.info_visible {
            return;
        }
        let sel = self.selected_entries();
        self.info_panel.show(&sel, &self.current_path);
    }

    fn push_undo(&mut self, action: UndoAction) {
        const MAX_UNDO: usize = 50;
        // Una acción nueva invalida lo que se podía rehacer.
        self.redo_stack.clear();
        self.undo_stack.push(action);
        if self.undo_stack.len() > MAX_UNDO {
            self.undo_stack.remove(0);
        }
    }

    fn sort_groups(&mut self) {
        let field = self.sort_field;
        let ascending = self.sort_ascending;
        let folders_first = self.folders_first;
        self.groups.sort_by(|a, b| {
            let dir_order = if folders_first { b.primary.is_dir.cmp(&a.primary.is_dir) } else { std::cmp::Ordering::Equal };
            if dir_order != std::cmp::Ordering::Equal {
                return dir_order;
            }
            let ord = match field {
                SortField::Name => fs_ops::natural_cmp(&a.primary.name, &b.primary.name),
                SortField::Modified => a.primary.modified.cmp(&b.primary.modified),
                SortField::Kind => entry_row::kind_label(&a.primary).cmp(&entry_row::kind_label(&b.primary)),
                SortField::Size => a.primary.size.cmp(&b.primary.size),
            };
            if ascending { ord } else { ord.reverse() }
        });
    }

    /// Reparenta un popover de clic derecho contra la Box envoltorio de la
    /// vista activa — sin esto, abrir cualquiera de los dos desde la vista
    /// de grilla lo dejaba pegado a entry_list (oculto en ese momento, sin
    /// asignación de tamaño válida), lo que rompía por completo dónde
    /// terminaba apareciendo. Reparentar de nuevo aunque ya esté en el
    /// widget correcto es barato — no vale la pena chequear antes.
    ///
    /// IMPORTANTE: el padre es la Box ENVOLTORIO (list_wrap_box/
    /// grid_wrap_box), NUNCA entry_list/grid_widget: un widget que no es un
    /// FlowBoxChild/ListBoxRow parentado dentro del FlowBox/ListBox cuelga
    /// los recorridos `while first_child { remove }` que GTK hace en
    /// bind_model/remove_all/dispose — remove() rechaza al no-hijo con el
    /// warning "Tried to remove non-child" SIN sacarlo, y el while vuelve a
    /// preguntar por el mismo widget: bucle infinito (bug real: llenó 32 GB
    /// de /tmp con ese warning en minutos). Las coordenadas que usan los
    /// rects de set_pointing_to se traducen a espacio de la envoltorio en
    /// ContextMenuAt/BackgroundMenuAt.
    fn reparent_popover_to_active_view(&self, popover: &gtk::Popover) {
        popover.unparent();
        match self.view_mode {
            ViewMode::List => popover.set_parent(&self.list_wrap_box),
            ViewMode::Grid => popover.set_parent(&self.grid_wrap_box),
        }
    }

    /// Mismo motivo que reparent_popover_to_active_view, versión para
    /// rename_entry (que no es un Popover — ver el comentario grande en
    /// start_rename/init()). add_overlay/remove_overlay (no set_parent)
    /// es la API real de gtk::Overlay para sus hijos superpuestos.
    fn reparent_rename_entry_to_active_view(&self) {
        if let Some(parent) = self.rename_scroller.parent() {
            if let Some(overlay) = parent.downcast_ref::<gtk::Overlay>() {
                overlay.remove_overlay(&self.rename_scroller);
            }
        }
        match self.view_mode {
            ViewMode::List => self.list_overlay.add_overlay(&self.rename_scroller),
            ViewMode::Grid => self.grid_overlay.add_overlay(&self.rename_scroller),
        }
    }

    /// Reconstruye la sección de "apps y juegos instalados" que vista
    /// simple cuelga debajo del listado — solo cuando corresponde (vista
    /// simple prendida, parado en la carpeta de Descargas de verdad,
    /// mirando una carpeta real y no la Papelera).
    /// Reconstruye la fila de pestañas de arriba — un botón por pestaña
    /// (nombre corto de la carpeta + "x" para cerrar, la activa resaltada)
    /// más el "+" que ya vive fijo en el view!. Se llama al final de
    /// cualquier `load()` (para que el nombre se actualice solo al
    /// navegar) y al crear/cerrar/cambiar de pestaña.
    /// Cada pastilla vive dentro de un Revealer (anima la apertura/cierre): este devuelve
    /// la pastilla de verdad.
    fn pill_of(w: &gtk::Widget) -> gtk::Widget {
        w.downcast_ref::<gtk::Revealer>().and_then(|r| r.child()).unwrap_or_else(|| w.clone())
    }

    /// Anima la opacidad de la ventana (aparecer al abrir, desvanecer al cerrar).
    fn fade_window(win: &gtk::Window, from: f64, to: f64, ms: i64, done: impl Fn() + 'static) {
        win.set_opacity(from);
        let start = Cell::new(None::<i64>);
        win.add_tick_callback(move |w, clock| {
            let now = clock.frame_time();
            let t0 = start.get().unwrap_or_else(|| {
                start.set(Some(now));
                now
            });
            let p = (((now - t0) as f64) / (ms as f64 * 1000.0)).clamp(0.0, 1.0);
            let eased = 1.0 - (1.0 - p).powi(2);
            w.set_opacity(from + (to - from) * eased);
            if p >= 1.0 {
                done();
                gtk::glib::ControlFlow::Break
            } else {
                gtk::glib::ControlFlow::Continue
            }
        });
    }

    /// Ícono de la pestaña: el mismo (con color) que se ve en la lista, no el simbólico gris.
    fn set_tab_icon(img: &gtk::Image, path: &str, home: &str) {
        let name = if path == home {
            "user-home"
        } else if path.starts_with("trash:") || path.trim_start_matches('/') == "Papelera" {
            "user-trash"
        } else {
            "folder"
        };
        match waypoint_core::icon_resolve::resolve(name, 32) {
            Some(file) => img.set_from_file(Some(file)),
            None => img.set_icon_name(Some(name)),
        }
        img.set_pixel_size(16);
    }

    /// Los hijos reales de la barra de pestañas (sin las pestañas "fantasma" que se están cerrando).
    fn tab_slots(host: &gtk::Box) -> Vec<gtk::Widget> {
        let mut v = Vec::new();
        let mut child = host.first_child();
        while let Some(c) = child {
            child = c.next_sibling();
            if !c.has_css_class("tab-ghost") {
                v.push(c);
            }
        }
        v
    }

    /// Etiqueta con el nombre dentro de una pastilla de pestaña.
    fn tab_label(pill: &gtk::Widget) -> Option<gtk::Label> {
        let pill = &Self::pill_of(pill);
        fn find(w: &gtk::Widget) -> Option<gtk::Label> {
            if let Some(l) = w.downcast_ref::<gtk::Label>() {
                return Some(l.clone());
            }
            let mut child = w.first_child();
            while let Some(c) = child {
                if let Some(l) = find(&c) {
                    return Some(l);
                }
                child = c.next_sibling();
            }
            None
        }
        let mut child = pill.first_child();
        while let Some(c) = child {
            if c.is::<gtk::Overlay>() {
                return find(&c);
            }
            child = c.next_sibling();
        }
        None
    }

    /// Muestra el degradé del final solo en las pestañas cuyo nombre no entra.
    fn update_tab_fades(host: &gtk::Box) {
        for pill in Self::tab_slots(host) {
            let Some(label) = Self::tab_label(&pill) else { continue };
            let Some(overlay) = label.ancestor(gtk::Overlay::static_type()) else { continue };
            let mut fade = None;
            let mut o = overlay.first_child();
            while let Some(w) = o {
                if w.has_css_class("tab-fade") {
                    fade = Some(w.clone());
                }
                o = w.next_sibling();
            }
            let Some(fade) = fade else { continue };
            let text_w = label.layout().pixel_size().0;
            fade.set_visible(overlay.width() > 0 && text_w > overlay.width());
        }
    }

    fn rebuild_tab_bar(&self, sender: &ComponentSender<Self>) {
        let home = waypoint_core::user_dirs::get_user_dirs().home;
        *self.tab_paths.borrow_mut() = (0..self.tabs.len()).map(|i| if i == self.active_tab { self.current_path.clone() } else { self.tabs[i].path.clone() }).collect();
        let force_rebuild = self.force_tab_rebuild.replace(false);
        let closed_hint = self.tab_close_hint.take();
        // Actualización en el lugar cuando la CANTIDAD de pestañas no
        // cambió (el caso de lejos más común: cada navegación normal
        // dispara esto para refrescar el nombre de la pestaña activa) —
        // sin destruir/recrear los botones, solo texto + clase activa.
        // Destruir y recrear TODO acá (como antes) tenía una carrera
        // real: si una carga terminaba justo entre el press y el
        // release de un clic en la "x" de OTRA pestaña, esa "x" quedaba
        // reemplazada por un botón nuevo a mitad del clic y GTK exige
        // que press y release caigan en el MISMO widget — el clic se
        // perdía en silencio (bug real reportado: "a veces ni con la X").
        let existing: Vec<gtk::Widget> = Self::tab_slots(&self.tab_bar_host);
        if existing.len() == self.tabs.len() && !force_rebuild {
            for (i, slot) in existing.iter().enumerate() {
                let pill = Self::pill_of(slot);
                let path = if i == self.active_tab { &self.current_path } else { &self.tabs[i].path };
                let label_text = if path == &home {
                    crate::i18n::tr("Inicio").to_string()
                } else {
                    match path.strip_prefix("etiqueta:") { Some(t) => format!("{}: {}", crate::i18n::tr("Etiqueta"), crate::i18n::tr_dyn(t)), None => std::path::Path::new(path).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| path.clone()) }
                };
                if let Some(select_lbl) = Self::tab_label(&pill) {
                    select_lbl.set_label(&label_text);
                }
                if let Some(img) = pill.first_child().and_then(|c| c.downcast::<gtk::Image>().ok()) {
                    Self::set_tab_icon(&img, path, &home);
                }
                if i == self.active_tab {
                    pill.add_css_class("active-tab");
                } else {
                    pill.remove_css_class("active-tab");
                }
            }
            self.update_tab_indicator();
            self.schedule_tab_fades();
            return;
        }
        // Animación al abrir/cerrar: la pestaña nueva se despliega y la cerrada queda como
        // "fantasma" que se encoge (las demás se reparten el ancho solas).
        let old_n = existing.len();
        let opened = if old_n > 0 && self.tabs.len() == old_n + 1 { Some(self.active_tab) } else { None };
        let ghost = if old_n > 1 && self.tabs.len() + 1 == old_n { closed_hint.filter(|k| *k < old_n).map(|k| {
            let slot = &existing[k];
            let text = Self::tab_label(slot).map(|l| l.label().to_string()).unwrap_or_default();
            (k, slot.width(), text)
        }) } else { None };
        while let Some(c) = self.tab_bar_host.first_child() {
            self.tab_bar_host.remove(&c);
        }
        for (i, tab) in self.tabs.iter().enumerate() {
            let path = if i == self.active_tab { &self.current_path } else { &tab.path };
            let label_text = if path == &home {
                crate::i18n::tr("Inicio").to_string()
            } else {
                match path.strip_prefix("etiqueta:") { Some(t) => format!("{}: {}", crate::i18n::tr("Etiqueta"), crate::i18n::tr_dyn(t)), None => std::path::Path::new(path).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| path.clone()) }
            };

            // "Pastilla" propia (ver el CSS .tab-pill en init()) en vez de
            // .linked — bug real reportado: con .linked el borde
            // izquierdo de la primera pestaña se veía "cortado" contra el
            // botón de al lado (pensado para fundir botones DENTRO de un
            // mismo grupo, no para pestañas independientes una al lado de
            // la otra).
            let btn = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            btn.add_css_class("tab-pill");
            btn.set_hexpand(false);
            if i == self.active_tab {
                btn.add_css_class("active-tab");
            }
            btn.set_cursor_from_name(Some("pointer"));
            // Antes esto era un gtk::Button — bug real reportado: "los
            // botones de la pestaña solo funcionan en el texto, no en el
            // botón en sí, además se sigue resaltando el texto" (el foco
            // que GTK le deja a un botón "flat" después de clickearlo se
            // veía como un resaltado pegado al texto que no se iba). Una
            // Label no toma foco ni dibuja ese resaltado, y el clic real
            // se maneja acá abajo sobre TODA la pastilla (btn), no solo
            // sobre un botón interno que podía terminar con un área de
            // clic más chica que lo que se ve pintado.
            let select_lbl = gtk::Label::new(Some(&label_text));
            select_lbl.set_xalign(0.0);
            select_lbl.set_margin_top(1);
            select_lbl.set_margin_bottom(1);
            select_lbl.set_single_line_mode(true);
            // El nombre vive en un ScrolledWindow sin barras: pide siempre 160 px
            // (natural, sin importar el nombre; el mínimo es 50 px) y recorta lo
            // que no entra. El final recortado se difumina con .tab-fade.
            let label_clip = gtk::ScrolledWindow::new();
            label_clip.set_hscrollbar_policy(gtk::PolicyType::External);
            label_clip.set_vscrollbar_policy(gtk::PolicyType::Never);
            label_clip.set_propagate_natural_width(true);
            label_clip.set_max_content_width(230);
            label_clip.set_min_content_width(50);
            label_clip.set_hexpand(true);
            label_clip.set_can_target(false);
            select_lbl.set_width_chars(48);
            label_clip.set_child(Some(&select_lbl));
            let folder_icon = gtk::Image::new();
            Self::set_tab_icon(&folder_icon, path, &home);
            folder_icon.set_margin_start(8);
            folder_icon.set_margin_end(5);
            btn.append(&folder_icon);
            let fade = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            fade.add_css_class("tab-fade");
            fade.set_halign(gtk::Align::End);
            fade.set_width_request(26);
            fade.set_can_target(false);
            fade.set_visible(false);
            let label_overlay = gtk::Overlay::new();
            label_overlay.set_hexpand(true);
            label_overlay.set_child(Some(&label_clip));
            label_overlay.add_overlay(&fade);
            btn.append(&label_overlay);

            // Un solo gesto por pastilla para clic Y arrastre (button 1). Reclama la
            // secuencia al PRESIONAR: así la barra de título (GtkWindowHandle, que está
            // arriba en el árbol) no mueve la ventana ni maximiza con doble clic. Como
            // reclamar le niega la secuencia a un DragSource hermano, el arrastre de
            // pestaña se arranca a mano (gdk::Drag::begin) al pasar el umbral.
            let tab_gesture = gtk::GestureDrag::new();
            tab_gesture.set_button(1);
            let ignore_press = Rc::new(Cell::new(false));
            let drag_started = Rc::new(Cell::new(false));
            {
                let s = sender.clone();
                let btn_for_pick = btn.clone();
                let ignore_press = ignore_press.clone();
                let drag_started = drag_started.clone();
                tab_gesture.connect_drag_begin(move |g, x, y| {
                    drag_started.set(false);
                    // Clic sobre el botón 'Cerrar pestaña' (hijo de la pastilla): se deja
                    // pasar sin reclamar para que ese botón reciba su propio clic.
                    if let Some(picked) = btn_for_pick.pick(x, y, gtk::PickFlags::DEFAULT) {
                        if picked.ancestor(gtk::Button::static_type()).is_some() {
                            ignore_press.set(true);
                            return;
                        }
                    }
                    ignore_press.set(false);
                    g.set_state(gtk::EventSequenceState::Claimed);
                    s.input(AppMsg::SwitchTab(i));
                });
            }
            {
                let ignore_press = ignore_press.clone();
                let drag_started = drag_started.clone();
                let btn_drag = btn.clone();
                let tab_paths = self.tab_paths.clone();
                let s = sender.clone();
                tab_gesture.connect_drag_update(move |g, dx, dy| {
                    if ignore_press.get() || drag_started.get() || (dx * dx + dy * dy).sqrt() < 8.0 {
                        return;
                    }
                    drag_started.set(true);
                    let Some(path) = tab_paths.borrow().get(i).cloned() else { return };
                    let Some(device) = g.device() else { return };
                    let Some(surface) = btn_drag.native().and_then(|n| n.surface()) else { return };
                    let nonce = dnd::new_nonce();
                    let payload = dnd::tab_payload(std::process::id(), i, &nonce, &path);
                    // Tipo propio (no texto): así el escritorio u otras apps no lo aceptan
                    // como una nota o un texto suelto.
                    let content = gtk::gdk::ContentProvider::for_bytes(dnd::TAB_MIME, &gtk::glib::Bytes::from(payload.as_bytes()));
                    let Some(drag) = gtk::gdk::Drag::begin(&surface, &device, &content, gtk::gdk::DragAction::MOVE, 0.0, 0.0) else { return };
                    let paintable = gtk::WidgetPaintable::new(Some(&btn_drag));
                    gtk::DragIcon::set_from_paintable(&drag, &paintable, 0, 0);
                    // Fin del arrastre (aceptado o no): si se soltó afuera de esta ventana se
                    // espera el aviso de otra ventana de Explorador (archivo marcador); si no
                    // llega, la pestaña se abre en una ventana nueva. Esc no hace nada.
                    {
                        let s = s.clone();
                        let nonce = nonce.clone();
                        drag.connect_dnd_finished(move |_| {
                            s.input(AppMsg::TabDragEnded(i, nonce.clone()));
                        });
                    }
                    {
                        let s = s.clone();
                        let nonce = nonce.clone();
                        drag.connect_cancel(move |_, reason| {
                            if reason != gtk::gdk::DragCancelReason::UserCancelled {
                                s.input(AppMsg::TabDragEnded(i, nonce.clone()));
                            }
                        });
                    }
                });
            }
            btn.add_controller(tab_gesture);

            // Soltar un archivo arrastrado ENCIMA de una pestaña lo mueve
            // a la carpeta de ESA pestaña — pedido real: "sigo sin poder
            // poner nada en ninguna carpeta o pestaña" (antes las
            // pestañas no aceptaban ningún drop, ninguna). El destino NO
            // se resuelve acá (capturar `path` tal cual es lo que
            // causaba el bug real reportado: "solté una carpeta en la
            // pestaña que tenía Descargas abierto y desapareció, no está
            // en ningún lado" — esta rama del rebuild_tab_bar de más
            // arriba solo actualiza texto/clase cuando la CANTIDAD de
            // pestañas no cambia, así que un closure creado hace rato
            // podía tener capturado un `path` VIEJO de esa pestaña si
            // navegó a otro lado desde entonces — el archivo terminaba
            // moviéndose a esa carpeta vieja en vez de a la actual). Acá
            // solo se manda el ÍNDICE de la pestaña — AppMsg::DroppedOnTab
            // resuelve la carpeta ACTUAL de esa pestaña recién al
            // procesar el mensaje, siempre al día.
            // Solo MOVE — se intentó sumar COPY con Ctrl (revisión de
            // comodidad) pero GDK terminaba eligiendo COPY por defecto sin
            // Ctrl (reportado: "arrastrar un archivo a otra carpeta lo
            // copia, cuando debería mover") — revertido hasta rastrear el
            // modificador en vivo con un mecanismo aparte.
            let drop = gtk::DropTarget::new(gtk::glib::types::Type::STRING, gtk::gdk::DragAction::MOVE | gtk::gdk::DragAction::COPY);
            drop.set_types(crate::dnd::drop_types());
            let s2 = sender.clone();
            drop.connect_drop(move |_, value, _, _| {
                let Some(dragged) = crate::dnd::payload_from_value(value) else { return false };
                if dnd::is_tab_payload(&dragged) {
                    return false; // las pestañas viajan con su tipo propio (ver DropTargetAsync)
                }
                s2.input(AppMsg::DroppedOnTab(i, dragged));
                true
            });
            // Pasar el mouse (arrastrando algo) por encima de una pestaña
            // la abre sola después de un instante — pedido real: "al
            // estar arrastrando y poner el mouse encima de una pestaña,
            // no se abre esa pestaña". `hover_gen` invalida el timer
            // pendiente si el mouse se va antes de que llegue a disparar
            // (así pasar de largo por varias pestañas no las va abriendo
            // todas a mitad de camino).
            let hover_gen: Rc<Cell<u32>> = Rc::new(Cell::new(0));
            {
                let hover_gen = hover_gen.clone();
                let s3 = sender.clone();
                drop.connect_enter(move |_, _, _| {
                    let my_gen = hover_gen.get().wrapping_add(1);
                    hover_gen.set(my_gen);
                    let hover_gen = hover_gen.clone();
                    let s3 = s3.clone();
                    gtk::glib::timeout_add_local_once(std::time::Duration::from_millis(500), move || {
                        if hover_gen.get() == my_gen {
                            s3.input(AppMsg::SwitchTab(i));
                        }
                    });
                    gtk::gdk::DragAction::MOVE
                });
            }
            {
                let hover_gen = hover_gen.clone();
                drop.connect_leave(move |_| {
                    hover_gen.set(hover_gen.get().wrapping_add(1));
                });
            }
            btn.add_controller(drop);

            // Pestañas arrastradas (tipo propio, ver dnd::TAB_MIME): reordenar o traerla de otra ventana.
            {
                let async_drop = gtk::DropTargetAsync::new(Some(gtk::gdk::ContentFormats::new(&[dnd::TAB_MIME])), gtk::gdk::DragAction::MOVE);
                async_drop.connect_accept(|_, _| true);
                async_drop.connect_drag_enter(|_, _, _, _| gtk::gdk::DragAction::MOVE);
                async_drop.connect_drag_motion(|_, _, _, _| gtk::gdk::DragAction::MOVE);
                let s7 = sender.clone();
                let own_pid = std::process::id();
                async_drop.connect_drop(move |_, drop, _, _| {
                    let drop = drop.clone();
                    let s7 = s7.clone();
                    gtk::glib::spawn_future_local(async move {
                        let read = drop.read_future(&[dnd::TAB_MIME], gtk::glib::Priority::DEFAULT).await;
                        let Ok((stream, _)) = read else {
                            drop.finish(gtk::gdk::DragAction::empty());
                            return;
                        };
                        let Ok(bytes) = stream.read_bytes_future(8192, gtk::glib::Priority::DEFAULT).await else {
                            drop.finish(gtk::gdk::DragAction::empty());
                            return;
                        };
                        let raw = String::from_utf8_lossy(&bytes).to_string();
                        match dnd::parse_tab(&raw) {
                            Some((pid, from, nonce, path)) => {
                                if pid == own_pid {
                                    s7.input(AppMsg::ReorderTab(from, i));
                                } else {
                                    s7.input(AppMsg::NewTabAt(path));
                                    // Aviso para la ventana de origen: ya la tengo, podés cerrarla.
                                    let _ = std::fs::write(dnd::tab_accept_marker(&nonce), b"ok");
                                }
                                drop.finish(gtk::gdk::DragAction::MOVE);
                            }
                            None => drop.finish(gtk::gdk::DragAction::empty()),
                        }
                    });
                    true
                });
                btn.add_controller(async_drop);
            }

            // Clic derecho: "arrancar" esta pestaña como ventana nueva de
            // verdad (relanza el binario apuntando a esa carpeta) — no es
            // arrastre interactivo como en la versión web (eso necesitaba
            // toda una lógica de releaseToken para no dejar el drag
            // pegado, ver tab-bar.ts), pero logra el mismo resultado
            // visible con muchísimo menos riesgo.
            //
            // Popover armado UNA sola vez acá (no adentro del gesture) —
            // mismo criterio que ya usa el resto de la app (context_popover,
            // rename_popover...) y que add_removable_row en sidebar.rs:
            // crear uno nuevo en cada clic derecho los iba dejando
            // colgados del árbol de widgets sin nunca liberarse (bug real
            // — un botón de pestaña clickeado muchas veces en una sesión
            // larga acumulaba Popovers huérfanos).
            let tear_popover = gtk::Popover::new();
            tear_popover.set_parent(&btn);
            let tear_btn = gtk::Button::builder().label(crate::i18n::tr("Abrir en ventana nueva")).css_classes(["flat"]).build();
            let dup_btn = gtk::Button::builder().label(crate::i18n::tr("Duplicar pestaña  Ctrl+D")).css_classes(["flat"]).build();
            let close_btn_menu = gtk::Button::builder().label(crate::i18n::tr("Cerrar pestaña  Ctrl+W")).css_classes(["flat"]).build();
            let close_others_btn = gtk::Button::builder().label(crate::i18n::tr("Cerrar las demás")).css_classes(["flat"]).build();
            let close_right_btn = gtk::Button::builder().label(crate::i18n::tr("Cerrar las de la derecha")).css_classes(["flat"]).build();
            close_others_btn.set_sensitive(self.tabs.len() > 1);
            close_right_btn.set_sensitive(i + 1 < self.tabs.len());
            close_btn_menu.set_sensitive(self.tabs.len() > 1);
            let tear_box = gtk::Box::new(gtk::Orientation::Vertical, 2);
            tear_box.set_margin_all(4);
            tear_box.append(&dup_btn);
            tear_box.append(&tear_btn);
            tear_box.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
            tear_box.append(&close_btn_menu);
            tear_box.append(&close_others_btn);
            tear_box.append(&close_right_btn);
            for (b, make) in [
                (&close_btn_menu, (|i| AppMsg::CloseTab(i)) as fn(usize) -> AppMsg),
                (&close_others_btn, |i| AppMsg::CloseOtherTabs(i)),
                (&close_right_btn, |i| AppMsg::CloseTabsRight(i)),
            ] {
                let s3 = sender.clone();
                let popover_ref = tear_popover.clone();
                let idx = i;
                b.connect_clicked(move |_| {
                    popover_ref.popdown();
                    s3.input(make(idx));
                });
            }
            tear_popover.set_child(Some(&tear_box));
            {
                let s3 = sender.clone();
                let popover_ref = tear_popover.clone();
                let idx = i;
                dup_btn.connect_clicked(move |_| {
                    popover_ref.popdown();
                    s3.input(AppMsg::DuplicateTab(idx));
                });
            }
            {
                let s3 = sender.clone();
                // SIN capturar la ruta acá: la pastilla (cuando la cantidad
                // de pestañas no cambia) solo actualiza texto/clase, así que
                // un closure armado hace rato tenía una ruta VIEJA si esa
                // pestaña navegó después — "abrir en ventana nueva" abría la
                // carpeta vieja. El destino lo resuelve AppMsg::TearOutTab
                // recién al procesar el mensaje, siempre al día (mismo
                // criterio que DroppedOnTab, que solo manda el índice).
                let popover_ref = tear_popover.clone();
                let idx = i;
                tear_btn.connect_clicked(move |_| {
                    popover_ref.popdown();
                    s3.input(AppMsg::TearOutTab(idx));
                });
            }
            let gesture = gtk::GestureClick::new();
            gesture.set_button(3);
            gesture.connect_pressed(move |g, _, _, _| {
                g.set_state(gtk::EventSequenceState::Claimed);
                tear_popover.popup();
            });
            btn.add_controller(gesture);
            // Clic con la rueda del mouse: cerrar directo — pedido real,
            // no existía ninguna forma de hacerlo así todavía (solo la
            // "x"). Sin gating por self.tabs.len() > 1 acá: si es la
            // única pestaña, CloseTab ya no hace nada por su cuenta (ver
            // el chequeo en update()), así que no hace falta duplicarlo.
            let middle_gesture = gtk::GestureClick::new();
            middle_gesture.set_button(2);
            let s4 = sender.clone();
            middle_gesture.connect_pressed(move |g, _, _, _| {
                g.set_state(gtk::EventSequenceState::Claimed);
                s4.input(AppMsg::CloseTab(i));
            });
            btn.add_controller(middle_gesture);


            // El botón de cerrar existe siempre (con una sola pestaña queda invisible) para que el
            // ancho y el alto de la pastilla no cambien al abrir la segunda.
            let close_btn = gtk::Button::from_icon_name("window-close-symbolic");
            close_btn.add_css_class("flat");
            close_btn.add_css_class("tab-close");
            close_btn.set_valign(gtk::Align::Center);
            close_btn.set_margin_end(5);
            close_btn.set_focus_on_click(false);
            close_btn.set_tooltip_text(Some(crate::i18n::tr("Cerrar pestaña")));
            let s = sender.clone();
            close_btn.connect_clicked(move |_| s.input(AppMsg::CloseTab(i)));
            if self.tabs.len() <= 1 {
                close_btn.set_opacity(0.0);
                close_btn.set_can_target(false);
                close_btn.set_can_focus(false);
            }
            btn.append(&close_btn);

            let slot = gtk::Revealer::new();
            slot.set_transition_type(gtk::RevealerTransitionType::SlideRight);
            slot.set_transition_duration(0);
            slot.set_child(Some(&btn));
            if opened == Some(i) {
                // Entra deslizándose y apareciendo a la vez (el contenido no se ve cortado a medias).
                slot.set_reveal_child(false);
                btn.add_css_class("tab-entering");
                self.tab_bar_host.append(&slot);
                let (slot2, btn2) = (slot.clone(), btn.clone());
                gtk::glib::idle_add_local_once(move || {
                    slot2.set_transition_duration(170);
                    slot2.set_reveal_child(true);
                    btn2.remove_css_class("tab-entering");
                });
            } else {
                slot.set_reveal_child(true);
                slot.set_transition_duration(190);
                self.tab_bar_host.append(&slot);
            }
        }
        if let Some((k, width, text)) = ghost {
            let pill = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            pill.add_css_class("tab-pill");
            pill.set_width_request(width);
            pill.set_overflow(gtk::Overflow::Hidden);
            let icon = gtk::Image::new();
            Self::set_tab_icon(&icon, "/", "");
            icon.set_margin_start(8);
            icon.set_margin_end(5);
            pill.append(&icon);
            let lbl = gtk::Label::new(Some(&text));
            lbl.set_xalign(0.0);
            pill.append(&lbl);
            let slot = gtk::Revealer::new();
            slot.add_css_class("tab-ghost");
            slot.set_can_target(false);
            slot.set_transition_type(gtk::RevealerTransitionType::SlideRight);
            slot.set_transition_duration(0);
            slot.set_child(Some(&pill));
            slot.set_reveal_child(true);
            let prev = if k == 0 { None } else { Self::tab_slots(&self.tab_bar_host).get(k - 1).cloned() };
            self.tab_bar_host.insert_child_after(&slot, prev.as_ref());
            let slot2 = slot.clone();
            let host = self.tab_bar_host.clone();
            let pill2 = pill.clone();
            gtk::glib::idle_add_local_once(move || {
                slot2.set_transition_duration(150);
                slot2.set_reveal_child(false);
                pill2.add_css_class("tab-entering");
                gtk::glib::timeout_add_local_once(std::time::Duration::from_millis(260), move || {
                    if slot2.parent().is_some_and(|p| p == host.clone().upcast::<gtk::Widget>()) {
                        host.remove(&slot2);
                    }
                });
            });
        }
        self.update_tab_indicator();
        self.schedule_tab_fades();
    }

    fn schedule_tab_fades(&self) {
        for delay in [60u64, 400] {
            let host = self.tab_bar_host.clone();
            gtk::glib::timeout_add_local_once(std::time::Duration::from_millis(delay), move || Self::update_tab_fades(&host));
        }
    }

    /// Desliza (y ajusta el ancho de) la línea de la pestaña activa hasta su pastilla. Las
    /// pastillas nuevas todavía no tienen tamaño: se reintenta y se vuelve a comprobar cuando
    /// el layout ya se asentó (si coincide, no se mueve nada).
    fn update_tab_indicator(&self) {
        let pill = Self::tab_slots(&self.tab_bar_host).get(self.active_tab).cloned();
        Self::move_tab_indicator(self.tab_indicator.clone(), self.tab_ind_pos.clone(), self.tab_ind_gen.clone(), pill.clone(), 0);
        // Con scroll horizontal, la pestaña activa tiene que quedar a la vista.
        if let Some(pill) = pill.clone() {
            let host = self.tab_bar_host.clone();
            gtk::glib::timeout_add_local_once(std::time::Duration::from_millis(60), move || {
                let Some(scroller) = host.ancestor(gtk::ScrolledWindow::static_type()).and_then(|w| w.downcast::<gtk::ScrolledWindow>().ok()) else { return };
                let Some(b) = pill.compute_bounds(&host) else { return };
                let adj = scroller.hadjustment();
                let (x, w) = (b.x() as f64, b.width() as f64);
                if x < adj.value() {
                    adj.set_value(x);
                } else if x + w > adj.value() + adj.page_size() {
                    adj.set_value(x + w - adj.page_size());
                }
            });
        }
        for delay in [150u64, 600] {
            let (ind, pos, gen, pill) = (self.tab_indicator.clone(), self.tab_ind_pos.clone(), self.tab_ind_gen.clone(), pill.clone());
            gtk::glib::timeout_add_local_once(std::time::Duration::from_millis(delay), move || {
                Self::move_tab_indicator(ind, pos, gen, pill, 0);
            });
        }
    }

    fn move_tab_indicator(indicator: gtk::Box, pos: Rc<Cell<(f64, f64)>>, gen_cell: Rc<Cell<u32>>, pill: Option<gtk::Widget>, attempt: u32) {
        let Some(pill) = pill else {
            indicator.set_visible(false);
            pos.set((f64::NAN, 0.0));
            return;
        };
        let Some(overlay) = indicator.parent() else { return };
        let bounds = pill.compute_bounds(&overlay).filter(|b| b.width() > 1.0);
        let Some(b) = bounds else {
            if attempt < 20 {
                gtk::glib::timeout_add_local_once(std::time::Duration::from_millis(30), move || {
                    Self::move_tab_indicator(indicator, pos, gen_cell, Some(pill), attempt + 1);
                });
            }
            return;
        };
        let (tx, tw) = (b.x() as f64, b.width() as f64);
        indicator.set_visible(true);
        let (fx, fw) = pos.get();
        if fx.is_nan() || ((fx - tx).abs() < 0.5 && (fw - tw).abs() < 0.5) {
            indicator.set_margin_start(tx.round() as i32);
            indicator.set_width_request(tw.round() as i32);
            pos.set((tx, tw));
            return;
        }
        let gen = gen_cell.get().wrapping_add(1);
        gen_cell.set(gen);
        let start = std::cell::Cell::new(None::<i64>);
        let gen_ref = gen_cell.clone();
        indicator.add_tick_callback(move |w, clock| {
            if gen_ref.get() != gen {
                return gtk::glib::ControlFlow::Break;
            }
            let now = clock.frame_time();
            let t0 = start.get().unwrap_or_else(|| {
                start.set(Some(now));
                now
            });
            let p = (((now - t0) as f64) / 220_000.0).clamp(0.0, 1.0);
            let eased = 1.0 - (1.0 - p).powi(3);
            let x = fx + (tx - fx) * eased;
            let wd = fw + (tw - fw) * eased;
            w.set_margin_start(x.round() as i32);
            w.set_width_request(wd.round() as i32);
            pos.set((x, wd));
            if p >= 1.0 {
                pos.set((tx, tw));
                gtk::glib::ControlFlow::Break
            } else {
                gtk::glib::ControlFlow::Continue
            }
        });
    }

    // Migas de pan clicables (Inicio / Proyectos / Proyecto Nébula) en vez
    // de un texto plano con la ruta completa — pedido real, comparando la
    // maqueta contra la app de verdad: "son 2 UIs completamente
    // diferentes". Convive con la barra de dirección de siempre
    // (path_entry, que sigue permitiendo escribir/pegar una ruta a mano —
    // pedido real de otra vuelta, "quiero poder escribir, copiar o
    // pegar") en vez de reemplazarla: por default se ven las migas,
    // clickear en el fondo (no en una miga puntual) entra en modo edición
    // (ver EnterPathEditMode/ExitPathEditMode en update()), que muestra
    // path_entry en su lugar. Enter navega y vuelve a migas; Escape o
    // sacar el foco sin tocar Enter vuelve a migas sin navegar.
    fn rebuild_breadcrumb(&self, sender: &ComponentSender<Self>) {
        while let Some(c) = self.breadcrumb_host.first_child() {
            self.breadcrumb_host.remove(&c);
        }
        // Adentro de un comprimido — el resto de esta función arma
        // segmentos partiendo self.current_path por "/", que para una
        // ruta virtual ("archivo.zip!/carpeta") reconstruiría rutas
        // rotas al volver a unir con "/" (se perdería el separador "!/"
        // que hace falta para reconocerla de nuevo como virtual). Rama
        // aparte: segmentos reales hasta el comprimido (reusando
        // rebuild_breadcrumb sobre la carpeta que lo contiene no sirve
        // por la recursión, así que se arma la parte real acá mismo),
        // el propio comprimido como una miga más, y recién después los
        // segmentos de ADENTRO, con la ruta virtual reconstruida bien en
        // cada una.
        if let Some((archive_path, internal)) = waypoint_core::archive::parse_virtual_path(&self.current_path) {
            let home = waypoint_core::user_dirs::get_user_dirs().home;
            let real_parent = std::path::Path::new(&archive_path).parent().map(|p| p.to_string_lossy().to_string()).unwrap_or_default();
            let archive_name = std::path::Path::new(&archive_path).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();

            let mut all: Vec<(String, String)> = Vec::new();
            if real_parent == home {
                all.push((crate::i18n::tr("Inicio").to_string(), home.clone()));
            } else if let Some(relative) = real_parent.strip_prefix(&format!("{home}/")) {
                all.push((crate::i18n::tr("Inicio").to_string(), home.clone()));
                let mut acc = home.clone();
                for part in relative.split('/').filter(|s| !s.is_empty()) {
                    acc = format!("{acc}/{part}");
                    all.push((part.to_string(), acc.clone()));
                }
            } else {
                let mut acc = String::new();
                for part in real_parent.split('/').filter(|s| !s.is_empty()) {
                    acc = format!("{acc}/{part}");
                    all.push((part.to_string(), acc.clone()));
                }
            }
            all.push((archive_name, waypoint_core::archive::make_virtual_root(&archive_path)));
            let mut acc_internal = String::new();
            for part in internal.split('/').filter(|s| !s.is_empty()) {
                acc_internal = if acc_internal.is_empty() { part.to_string() } else { format!("{acc_internal}/{part}") };
                all.push((part.to_string(), format!("{archive_path}{}{acc_internal}", waypoint_core::archive::VIRTUAL_SEP)));
            }

            let last_idx = all.len().saturating_sub(1);
            for (i, (label, path)) in all.into_iter().enumerate() {
                if i > 0 {
                    let sep = gtk::Label::new(Some("/"));
                    sep.add_css_class("crumb-sep");
                    self.breadcrumb_host.append(&sep);
                }
                let btn = gtk::Button::builder().css_classes(["flat", "crumb-btn"]).build();
            // Ellipsize — auditoría UI/UX: un nombre de carpeta largo
            // inflaba SU miga y con ella toda la barra de herramientas
            // (los botones creados con .label() no cortan nunca). Con
            // Label propia, el nombre largo corta con "…" y el nombre
            // completo queda en el tooltip.
            let crumb_lbl = gtk::Label::new(Some(&label));
            crumb_lbl.set_ellipsize(gtk::pango::EllipsizeMode::End);
            crumb_lbl.set_max_width_chars(24);
            crumb_lbl.set_tooltip_text(Some(&label));
            btn.set_child(Some(&crumb_lbl));
                if i == last_idx {
                    btn.add_css_class("crumb-btn-last");
                }
                let s = sender.clone();
                btn.connect_clicked(move |_| s.input(AppMsg::Navigate(path.clone())));
                self.breadcrumb_host.append(&btn);
            }
            return;
        }
        let home = waypoint_core::user_dirs::get_user_dirs().home;
        // Si la carpeta actual está adentro de Inicio, el primer segmento
        // es "Inicio" (mismo criterio que ya usan las pestañas) y el
        // resto son subcarpetas relativas a esa — si no (ej. una unidad
        // externa montada en /mnt/...), se arman los segmentos desde la
        // raíz tal cual, sin ningún "Inicio" artificial.
        let (first_label, first_path, rest): (String, String, Vec<(String, String)>) = if self.current_path == home {
            (crate::i18n::tr("Inicio").to_string(), home.clone(), Vec::new())
        } else if let Some(relative) = self.current_path.strip_prefix(&format!("{home}/")) {
            let mut acc = home.clone();
            let mut segs = Vec::new();
            for part in relative.split('/').filter(|s| !s.is_empty()) {
                acc = format!("{acc}/{part}");
                segs.push((part.to_string(), acc.clone()));
            }
            (crate::i18n::tr("Inicio").to_string(), home.clone(), segs)
        } else {
            let mut acc = String::new();
            let mut segs = Vec::new();
            for part in self.current_path.split('/').filter(|s| !s.is_empty()) {
                acc = format!("{acc}/{part}");
                segs.push((part.to_string(), acc.clone()));
            }
            if let Some((first_label, first_path)) = segs.first().cloned() {
                (first_label, first_path, segs.into_iter().skip(1).collect())
            } else {
                // Ruta "/" pelada — el único segmento es la raíz misma.
                ("/".to_string(), "/".to_string(), Vec::new())
            }
        };

        let mut all = Vec::with_capacity(rest.len() + 1);
        all.push((first_label, first_path));
        all.extend(rest);
        if let Some(tag) = self.current_path.strip_prefix("etiqueta:") {
            all.clear();
            all.push((format!("{}: {}", crate::i18n::tr("Etiqueta"), crate::i18n::tr_dyn(tag)), self.current_path.clone()));
        }

        let last_idx = all.len().saturating_sub(1);
        // Al clic en un "/" entre migas se listan las subcarpetas de la miga anterior.
        let nav: Rc<dyn Fn(String)> = {
            let s = sender.clone();
            Rc::new(move |p| s.input(AppMsg::Navigate(p)))
        };
        let mut prev: Option<String> = None;
        let mut last_path = String::new();
        for (i, (label, path)) in all.into_iter().enumerate() {
            if let Some(parent) = prev.take() {
                self.breadcrumb_host.append(&pathbar::crumb_separator(parent, Some(label.clone()), self.show_hidden, nav.clone()));
            }
            prev = Some(path.clone());
            last_path = path.clone();
            let btn = gtk::Button::builder().css_classes(["flat", "crumb-btn"]).build();
            // Ellipsize — auditoría UI/UX: un nombre de carpeta largo
            // inflaba SU miga y con ella toda la barra de herramientas
            // (los botones creados con .label() no cortan nunca). Con
            // Label propia, el nombre largo corta con "…" y el nombre
            // completo queda en el tooltip.
            let crumb_lbl = gtk::Label::new(Some(&label));
            crumb_lbl.set_ellipsize(gtk::pango::EllipsizeMode::End);
            crumb_lbl.set_max_width_chars(24);
            crumb_lbl.set_tooltip_text(Some(&label));
            btn.set_child(Some(&crumb_lbl));
            if i == last_idx {
                btn.add_css_class("crumb-btn-last");
            }
            let s = sender.clone();
            let nav_path = path.clone();
            btn.connect_clicked(move |_| s.input(AppMsg::Navigate(nav_path.clone())));
            Self::attach_path_drop(&btn, path.clone(), sender);
            self.breadcrumb_host.append(&btn);
        }
        // Un "/" final: las subcarpetas de la carpeta donde estás (para entrar sin soltar el teclado/ratón).
        if self.mode == Mode::Folder && std::path::Path::new(&last_path).is_dir() {
            self.breadcrumb_host.append(&pathbar::crumb_separator(last_path, None, self.show_hidden, nav));
        }
    }

    /// Una miga acepta archivos soltados encima (los mueve a esa carpeta; con Ctrl los copia) y
    /// se abre sola si se espera encima un instante mientras se arrastra.
    fn attach_path_drop(btn: &gtk::Button, path: String, sender: &ComponentSender<Self>) {
        let drop = gtk::DropTarget::new(gtk::glib::types::Type::STRING, gtk::gdk::DragAction::MOVE | gtk::gdk::DragAction::COPY);
        drop.set_types(crate::dnd::drop_types());
        let hover_gen: Rc<Cell<u32>> = Rc::new(Cell::new(0));
        {
            let (s, path) = (sender.clone(), path.clone());
            let btn = btn.clone();
            drop.connect_drop(move |_, value, _, _| {
                btn.remove_css_class("drop-ok");
                let Some(dragged) = crate::dnd::payload_from_value(value) else { return false };
                if dnd::is_tab_payload(&dragged) {
                    return false;
                }
                s.input(AppMsg::DroppedOnPath(path.clone(), dragged));
                true
            });
        }
        {
            let (hover_gen, s, path, btn) = (hover_gen.clone(), sender.clone(), path, btn.clone());
            drop.connect_enter(move |_, _, _| {
                btn.add_css_class("drop-ok");
                let my_gen = hover_gen.get().wrapping_add(1);
                hover_gen.set(my_gen);
                let (hover_gen, s, path) = (hover_gen.clone(), s.clone(), path.clone());
                gtk::glib::timeout_add_local_once(std::time::Duration::from_millis(700), move || {
                    if hover_gen.get() == my_gen {
                        s.input(AppMsg::Navigate(path));
                    }
                });
                gtk::gdk::DragAction::MOVE
            });
        }
        {
            let btn = btn.clone();
            drop.connect_leave(move |_| {
                hover_gen.set(hover_gen.get().wrapping_add(1));
                btn.remove_css_class("drop-ok");
            });
        }
        btn.add_controller(drop);
    }

    fn refresh_installed_apps(&mut self, sender: &ComponentSender<Self>) {
        let is_downloads = self.downloads_dir.as_deref() == Some(self.current_path.as_str());
        let wanted = (self.simple_mode || self.show_installed_apps) && is_downloads && self.mode == Mode::Folder;
        // Recargar la misma carpeta (un archivo nuevo, el watcher...) no debe
        // rearmar la sección de apps: parpadeaba entera por cualquier cambio.
        let target = wanted.then(|| self.current_path.clone());
        if self.installed_apps_for == target {
            return;
        }
        self.installed_apps_for = target;
        for host in [&self.installed_apps_host, &self.installed_apps_host_grid] {
            while let Some(c) = host.first_child() {
                host.remove(&c);
            }
        }
        self.list_widget.set_footer(None);
        self.show_grid_apps_panel(false);
        self.installed_apps_gen += 1;
        let gen = self.installed_apps_gen;
        // Pedido real: "haz que la lista de apps esté de predeterminado
        // (configurable en configs)" — la sección aparece si la vista
        // simple está prendida O si el nuevo interruptor de Preferencias
        // lo pide (show_installed_apps, ON por default). La vista simple
        // ADEMÁS filtra el ruido del listado — eso sigue atado a
        // simple_mode, no al interruptor.
        if wanted {
            // Pedido real: "se demora un momento al abrir la carpeta de
            // descargas con la vista simple activa, haz que también
            // carguen las cosas de manera progresiva para que sea más
            // rápido" — get_simple_view() shellea a `flatpak list` y
            // reparsea TODOS los .desktop del sistema instalados, nada
            // de eso es instantáneo, y esto corría SINCRÓNICO en el
            // hilo de GTK, bloqueando la ventana entera hasta terminar.
            // Un hilo aparte (mismo patrón que las miniaturas de video/
            // .blend) — el listado real de la carpeta (que YA es
            // progresivo) no espera a esto para nada; la sección de
            // apps aparece sola un instante después, sin trabar nada
            // mientras tanto. `gen` descarta el resultado si para
            // cuando termina el usuario ya navegó a otro lado o apagó
            // vista simple.
            let s = sender.clone();
            std::thread::spawn(move || {
                let view = waypoint_core::downloads_view::get_simple_view();
                s.input(AppMsg::InstalledAppsReady(gen, view));
            });
        }
    }

    fn populate_installed_apps_sections(&mut self, view: &waypoint_core::downloads_view::SimpleView, sender: &ComponentSender<Self>) {
        for host in [&self.installed_apps_host, &self.installed_apps_host_grid] {
            while let Some(c) = host.first_child() {
                host.remove(&c);
            }
            let host2 = host.clone();
            let window2 = self.window.clone();
            // Pedido real: "ahora abre bien la ubicación del archivo,
            // pero quiero que también lo abra seleccionado" — en vez
            // de que "Abrir ubicación" lance un proceso NUEVO con
            // open::that (que ni sabe qué archivo resaltar), le pasa
            // la ruta de vuelta a ESTA ventana con el mismo mensaje
            // Navigate que ya usa la barra de dirección para "ir a
            // este archivo" (detecta que es un archivo, navega a la
            // carpeta contenedora Y lo deja seleccionado — ver
            // AppMsg::Navigate).
            let s = sender.clone();
            let on_navigate = move |path: String| s.input(AppMsg::NavigateInNewTab(path));
            let s2 = sender.clone();
            let section = installed_apps::build_section(
                &self.window,
                &view.installed,
                move || {
                    let s3 = s2.clone();
                    rebuild_installed_section(&host2, &window2, move |path: String| s3.input(AppMsg::NavigateInNewTab(path)));
                },
                on_navigate,
            );
            host.append(&section);
        }
        // La sección cuelga al final de la lista virtualizada como una fila más.
        self.list_widget.set_footer(Some(self.installed_apps_host.clone().upcast()));
        self.show_grid_apps_panel(true);
    }

    /// Apps instaladas en la vista de grilla: con apps, la grilla se muda al
    /// mismo ScrolledWindow que las apps (grilla arriba, apps abajo, todo se
    /// desplaza junto, como antes; sin virtualizar mientras tanto, es la carpeta
    /// Descargas). Sin apps, vuelve a su propio ScrolledWindow virtualizado.
    fn show_grid_apps_panel(&self, show: bool) {
        let Some(apps_box) = self.installed_apps_host_grid.parent().and_then(|p| p.downcast::<gtk::Box>().ok()) else { return };
        let Some(apps_scroller) = apps_box.ancestor(gtk::ScrolledWindow::static_type()).and_then(|w| w.downcast::<gtk::ScrolledWindow>().ok()) else { return };
        let Some(plain_scroller) = apps_scroller.prev_sibling().and_then(|w| w.downcast::<gtk::ScrolledWindow>().ok()) else { return };
        if apps_scroller.is_visible() == show {
            return;
        }
        let grid = self.grid_list.widget().clone();
        if show {
            plain_scroller.set_child(None::<&gtk::Widget>);
            apps_box.prepend(&grid);
            plain_scroller.set_visible(false);
            apps_scroller.set_visible(true);
        } else {
            apps_box.remove(&grid);
            plain_scroller.set_child(Some(&grid));
            apps_scroller.set_visible(false);
            plain_scroller.set_visible(true);
        }
    }

    fn reload_trash(&mut self) {
        let mut guard = self.trash_entries.guard();
        guard.clear();
        match fs_ops::list_trash() {
            Ok(items) => {
                self.error = None;
                // Pedido real: "sigue sin haber barra de búsqueda en la
                // papelera" — antes se escondía del todo (ver
                // AppMsg::SearchChanged, bug real reportado: buscar en
                // Papelera tiraba "esa carpeta no existe" porque
                // current_path ahí es el string literal "Papelera", no
                // una ruta real que load() pueda leer). En vez de volver
                // a intentar leerla como carpeta, esto filtra la lista
                // YA CARGADA por nombre — no hace falta ninguna carpeta
                // real de por medio, la papelera no es jerárquica.
                let q = self.search_query.trim().to_lowercase();
                let column_widths = self.column_widths.clone();
                for item in items {
                    if q.is_empty() || item.name.to_lowercase().contains(&q) {
                        guard.push_back(trash_row::TrashRowInit { entry: item, column_widths: column_widths.clone() });
                    }
                }
            }
            Err(e) => {
                self.error = Some(format!("No se pudo leer la papelera: {e}"));
            }
        }
    }
}

// Función libre (no método) A PROPÓSITO — así se puede volver a llamar a
// sí misma después de lanzar/eliminar una app instalada sin pelear con el
// límite de Rust de que un closure no puede capturarse a sí mismo sin
// vueltas (Rc<RefCell<Option<Rc<dyn Fn()>>>>, ver el comentario grande en
// icon_theme_dialog.rs para el mismo problema resuelto distinto). Una
// función común y corriente sí puede llamarse a sí misma por nombre.
fn rebuild_installed_section(host: &gtk::Box, window: &gtk::Window, on_navigate: impl Fn(String) + Clone + 'static) {
    while let Some(c) = host.first_child() {
        host.remove(&c);
    }
    let view = waypoint_core::downloads_view::get_simple_view();
    let host2 = host.clone();
    let window2 = window.clone();
    let on_navigate2 = on_navigate.clone();
    let section = installed_apps::build_section(
        window,
        &view.installed,
        move || {
            rebuild_installed_section(&host2, &window2, on_navigate2.clone());
        },
        on_navigate,
    );
    host.append(&section);
}

/// Solo con WAYPOINT_DEBUG_TIMING=1: milisegundos desde que arrancó el proceso.
fn startup_mark(label: &str) {
    static T0: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    let t0 = T0.get_or_init(std::time::Instant::now);
    if std::env::var_os("WAYPOINT_DEBUG_TIMING").is_some() {
        eprintln!("[arranque] {label}: {:?}", t0.elapsed());
    }
}

thread_local! {
    /// Las ventanas abiertas de este proceso (una sola instancia, varias ventanas).
    static WINDOW_SENDERS: RefCell<Vec<(gtk::Window, ComponentSender<AppModel>)>> = const { RefCell::new(Vec::new()) };
}

/// ¿Hay otra Waypoint Explorer corriendo (dueña del nombre en el bus de sesión)?
fn app_already_running() -> bool {
    use gtk::gio;
    let Ok(conn) = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE) else { return false };
    conn.call_sync(
        Some("org.freedesktop.DBus"),
        "/org/freedesktop/DBus",
        "org.freedesktop.DBus",
        "NameHasOwner",
        Some(&("com.waypoint.explorer",).to_variant()),
        None,
        gio::DBusCallFlags::NONE,
        1500,
        gio::Cancellable::NONE,
    )
    .ok()
    .and_then(|r| r.child_value(0).get::<bool>())
    .unwrap_or(false)
}

/// Abre otra ventana en este mismo proceso (lo que pide un segundo lanzamiento de la app).
fn open_new_window(app: &gtk::Application, start_path: Option<String>) {
    let connector = relm4::ComponentBuilder::<AppModel>::default().launch(start_path);
    let mut controller = connector.detach();
    let window: gtk::Window = controller.widget().clone().upcast();
    app.add_window(&window);
    controller.detach_runtime();
    window.present();
}

fn main() {
    startup_mark("main");
    i18n::init(&preferences::load().language);
    // Usado por release.sh para etiquetar la release con el número de build real.
    if std::env::args().any(|a| a == "--build-number") {
        println!("{}", updater::current_build());
        return;
    }
    // Lo corre install.sh después de instalar: pasa todo lo que dejó la app
    // cuando se llamaba "Explorador" (datos, cachés, predeterminado, Meta+E).
    if std::env::args().any(|a| a == "--migrate-legacy") {
        let _ = waypoint_core::sidecar::data_dir();
        waypoint_core::icon_resolve::migrate_legacy_cache_dirs();
        waypoint_core::default_app::migrate_legacy_default();
        println!("Migración de nombres lista.");
        return;
    }
    // Si ya hay una instancia corriendo, esta solo le pasa los argumentos y termina enseguida.
    // (No se puede "registrar" la aplicación antes de tiempo: eso ya dispara el arranque de la
    // ventana, y relm4 todavía no escucha.)
    if app_already_running() {
        let launcher = gtk::gio::Application::builder()
            .application_id("com.waypoint.explorer")
            .flags(gtk::gio::ApplicationFlags::IS_LAUNCHER | gtk::gio::ApplicationFlags::HANDLES_COMMAND_LINE)
            .build();
        let args: Vec<String> = std::env::args().collect();
        std::process::exit(launcher.run_with_args(&args).value());
    }
    // Una sola instancia: el primer lanzamiento es el dueño; los siguientes (Meta+E, el ícono, una
    // carpeta pasada por argumento) le mandan su línea de comandos y el dueño abre otra ventana.
    let gtk_app = gtk::Application::builder().application_id("com.waypoint.explorer").flags(gtk::gio::ApplicationFlags::HANDLES_COMMAND_LINE).build();
    {
        let first = std::cell::Cell::new(true);
        gtk_app.connect_command_line(move |app, cmd| {
            if first.replace(false) {
                // El primer lanzamiento ya armó su ventana al arrancar (relm4); solo hay que mostrarla.
                app.activate();
                return 0.into();
            }
            let cwd = cmd.cwd();
            let path = cmd.arguments().get(1).map(|a| a.to_string_lossy().to_string()).map(|a| {
                let p = std::path::Path::new(&a);
                match (&cwd, p.is_relative() && !a.contains("://")) {
                    (Some(c), true) => c.join(p).to_string_lossy().to_string(),
                    _ => a,
                }
            });
            open_new_window(app, path.map(|a| fs_ops::normalize_location(&a)));
            0.into()
        });
    }
    // Primer argumento (si vino uno) = carpeta donde arrancar la primera ventana.
    let start_path = std::env::args().nth(1).map(|a| fs_ops::normalize_location(&a));
    let args: Vec<String> = std::env::args().collect();
    let app = RelmApp::from_app(gtk_app).with_args(args);
    app.run::<AppModel>(start_path);
}
