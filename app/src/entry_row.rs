// Una fila de la lista de archivos/carpetas — factory de relm4 (el patrón
// idiomático para una lista de tamaño variable: cada fila es su propio
// mini-componente, relm4 se encarga de crear/destruir los widgets cuando
// la lista cambia).
//
// El ícono es el mismo `entry.icon_path` que ya resuelve
// waypoint-core::fs_ops (carpeta especial > mimetype, vía
// icon_resolve.rs — el mismo módulo que ya usa la versión web, ver la
// pelea que dimos ahí con el tamaño 24 vs 16 de los íconos de disco) — acá
// no hace falta ningún truco de data: URL como en el webview, GTK carga el
// archivo directo. Si no hay `icon_path` (no debería pasar casi nunca, ver
// fs_ops::build_entry) se cae a pedirle al tema GTK activo un ícono
// genérico — así el widget siempre usa el mismo `set_from_file`, nunca
// hay que elegir entre dos setters distintos según el caso.
use waypoint_core::fs_ops::EntryMeta;
use gtk::prelude::*;
use relm4::factory::{DynamicIndex, FactoryComponent, FactorySender};
use relm4::prelude::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// Ancho (en píxeles) de las columnas "Modificado"/"Tipo"/"Tamaño" en
/// vista de lista — compartido de verdad (mismo Rc) entre el modelo
/// principal (que lo actualiza al arrastrar una manija de la cabecera,
/// ver main.rs) y cada fila (que lo lee al construirse). Se elige
/// reconstruir TODA la factory al soltar el arrastre (populate_active_
/// factory) en vez de mandarle un mensaje en vivo a cada fila ya
/// existente — más simple, y de sobra para algo que no pasa muy seguido.
pub type ColumnWidths = Rc<Cell<(i32, i32, i32)>>;

/// Qué columnas (Modificado, Tipo, Tamaño, en ese orden) se muestran —
/// mismo patrón/motivo que ColumnWidths: Rc compartido de verdad con
/// main.rs (column_visible en AppModel), leído una sola vez al construir
/// la fila (togglear un checkbox actualiza las filas YA existentes a
/// mano, vía column_handles en main.rs — ver el comentario grande en
/// ColumnWidths de por qué esto no usa #[watch]).
pub type ColumnVisible = Rc<Cell<(bool, bool, bool)>>;

/// Lo que hace falta para armar una fila: la entrada más cuántos archivos
/// quedaron agrupados debajo (relations::compute_groups) — 0 = no hay
/// nada agrupado, no se muestra ninguna medallita.
pub struct EntryInit {
    pub entry: EntryMeta,
    pub secondary_count: usize,
    pub column_widths: ColumnWidths,
    pub column_visible: ColumnVisible,
    // Índice de la última fila/celda clickeada SIN modificadores — punto
    // de arranque para Shift+clic (selecciona el RANGO entre este ancla
    // y la fila clickeada). Compartido de verdad (mismo Rc) entre TODAS
    // las filas, igual criterio que column_widths — pedido real: "quiero
    // poder hacer las selecciones múltiples con shift y Ctrl".
    pub selection_anchor: Rc<Cell<Option<i32>>>,
    // Ctrl+rueda del mouse lo cambia (ver AppMsg::ZoomStep en main.rs) —
    // acá nomás un valor plano copiado al construirse: a diferencia del
    // ancho de columnas, cambiarlo YA reconstruye toda la factory, así
    // que no hace falta el Rc<Cell<...>> compartido.
    pub icon_size: i32,
    // Marcado para "Cortar" — pedido real: "no está implementado lo de
    // al darle cortar a un archivo, este se pone gris para indicar eso".
    pub cut: bool,
    // Puente del "desarme" de la goma nativa de la grilla (ver el
    // EventControllerLegacy `mode_defuser` en main.rs): al presionar botón 1
    // se guarda ahí la selección vigente y el FlowBox pasa a SINGLE para que
    // la goma nativa se AUTODENIEGUE en su begin (gtkflowbox.c niega el
    // gesto si el modo no es MULTIPLE); la celda de la grilla restaura el
    // modo y re-selecciona desde acá apenas corre su handler. La fila de
    // LISTA no lo usa (GtkListBox no tiene goma nativa).
    pub grid_press_backup: Rc<RefCell<Vec<String>>>,
}

/// Pedido real: "no puedo mover nada a ninguna carpeta" — antes NINGUNA
/// fila (ni de lista ni de grilla) aceptaba que soltaran un archivo
/// arrastrado encima para moverlo adentro (solo la barra lateral y el
/// panel de pantalla dividida sí tenían esto armado). `Refresh` es lo
/// único que hace falta pedirle al padre — la fila misma ya ejecuta el
/// move_paths de verdad, ver el DropTarget más abajo.
#[derive(Debug)]
pub enum EntryRowOutput {
    Refresh,
    // Soltar un archivo arrastrado sobre esta fila para moverlo adentro
    // ahora corre en un hilo aparte (ver el DropTarget más abajo) — antes
    // el error se tragaba en silencio (.is_ok() nada más).
    Error(String),
}

pub struct EntryRow {
    pub entry: EntryMeta,
    icon_file: Option<String>,
    secondary_count: usize,
    icon_size: i32,
    date_str: String,
    kind_str: String,
    icon_chip_class: &'static str,
    column_widths: ColumnWidths,
    column_visible: ColumnVisible,
    // Coordenadas del último press "reclamado" (ver el GestureClick de
    // más abajo, "clic vs arrastre sobre una selección múltiple") — solo
    // vive el instante entre pressed y released, no hace falta que sea
    // compartido con nada más allá de esta fila.
    press_pos: Rc<Cell<Option<(f64, f64)>>>,
    /// Press con Ctrl: el alternar de la selección se hace al SOLTAR (si no hubo arrastre),
    /// para que Ctrl+arrastrar pueda copiar archivos.
    ctrl_press: Rc<Cell<Option<(f64, f64)>>>,
    cut: bool,
    selection_anchor: Rc<Cell<Option<i32>>>,
    // Bug real reportado: "no puedo arrastrar múltiples archivos a la
    // vez para moverlos o dárselos a una app". Causa real: el
    // GestureClick de más abajo reclama el gesto en fase CAPTURE para
    // una fila ya multi-seleccionada (para que GTK no colapse la
    // selección solo) — pero como es un controlador SIBLING del
    // DragSource sobre el mismo widget, reclamar acá también le negaba
    // la secuencia al DragSource, así que el arrastre nunca llegaba a
    // reconocerse para nada más que un archivo suelto (o directamente
    // no arrancaba). En vez de seguir jugando con reclamar/denegar
    // gestos (ya se pisaron varios bugs sutiles así esta sesión), esto
    // saca una FOTO de la selección completa en el mismo instante del
    // press (lo primero que corre, antes que CUALQUIER otro manejo,
    // nativo o no) y el DragSource (más abajo, connect_prepare) la usa
    // en vez de volver a preguntarle a GTK "qué está seleccionado
    // ahora" — para cuando el drag reconoce de verdad, la selección
    // visible ya pudo haber cambiado, pero esta foto no.
    press_selection: Rc<std::cell::RefCell<Option<Rc<str>>>>,
}

/// Si el widget que empezó a arrastrarse (`row_box`, nuestro Box raíz) es
/// parte de una selección múltiple en su ListBox padre, arma un payload
/// con TODAS las rutas seleccionadas (una por línea). None si no hay
/// selección múltiple, o si esta fila en particular no es una de las
/// seleccionadas (se arrastró una fila suelta con otras ya resaltadas al
/// lado) — en ambos casos el llamador se queda con la ruta de esta fila
/// sola.
fn selected_paths_if_multi(row_box: &gtk::Widget) -> Option<String> {
    let row = row_box.parent()?; // GtkListBoxRow que relm4 arma solo alrededor de este Box
    let list = row.parent()?.downcast::<gtk::ListBox>().ok()?;
    let selected = list.selected_rows();
    if selected.len() < 2 {
        return None;
    }
    let my_name = row_box.widget_name();
    let is_mine_selected = selected.iter().any(|r| r.child().map(|c| c.widget_name() == my_name).unwrap_or(false));
    if !is_mine_selected {
        return None;
    }
    let paths: Vec<String> = selected.iter().filter_map(|r| r.child().map(|c| c.widget_name().to_string())).collect();
    Some(paths.join("\n"))
}

pub fn fallback_icon_file(is_dir: bool) -> Option<String> {
    let display = gtk::gdk::Display::default()?;
    let theme = gtk::IconTheme::for_display(&display);
    let name = if is_dir { "folder" } else { "text-x-generic" };
    let paintable = theme.lookup_icon(name, &[], 22, 1, gtk::TextDirection::None, gtk::IconLookupFlags::empty());
    paintable.file()?.path().map(|p| p.to_string_lossy().to_string())
}

#[relm4::factory(pub)]
impl FactoryComponent for EntryRow {
    type Init = EntryInit;
    type Input = ();
    // La activación (doble clic/Enter) se maneja en el ListBox del padre
    // (ver "connect_row_activated" en main.rs, que mapea el índice de la
    // fila de vuelta a la entrada). El único output real es Refresh, tras
    // soltar un archivo arrastrado encima de una fila-carpeta (ver el
    // DropTarget más abajo).
    type Output = EntryRowOutput;
    type CommandOutput = ();
    type ParentWidget = gtk::ListBox;

    view! {
        #[root]
        gtk::Box {
            set_orientation: gtk::Orientation::Horizontal,
            // Sin spacing acá — los espacios entre columnas los ponen
            // spacers de ancho fijo más abajo, para calzar exacto con las
            // manijas de 6px de la cabecera (ver main.rs). Con
            // set_spacing tirado a lo bruto, el hueco real terminaba
            // siendo distinto al de la cabecera y las columnas se veían
            // desalineadas.
            set_spacing: 0,
            // Padding por CSS (clase "entry-row-cell" en main.rs), NO set_margin_* —
            // el margin queda FUERA del área de hit del widget: un press en ese anillo
            // tenía como target el GtkListBoxRow y NINGUNO de los gestos de esta fila
            // (DragSource, GestureClick de selección) se enteraba. El padding SÍ es
            // parte del border-box. Mismos números (4px vertical, 8px horizontal)
            // para no mover el layout ni la alineación de columnas.
            add_css_class: "entry-row-cell",
            // Atenuado si está marcado para "Cortar" — mismo criterio
            // que Windows/Nautilus (el original se ve "fantasma" hasta
            // que se pega en otro lado o se corta/copia otra cosa). Un
            // atenuado más suave (no tan fantasma como "Cortar") para
            // ocultos — pedido real: "muestra algo distinto a los
            // archivos ocultos que se muestran con el botón, como más
            // gris" — antes de esto, con "Mostrar ocultos" prendido, un
            // archivo/carpeta que empieza con '.' (o que se ocultó a
            // mano desde esta app) se veía IDÉNTICO a cualquier otro,
            // sin ninguna forma de distinguirlos a simple vista.
            set_opacity: if self.cut {
                0.45
            } else if self.entry.dotfile_hidden || self.entry.app_hidden {
                0.55
            } else {
                1.0
            },
            // Pedido real (revisión de comodidad): "la vista de lista no
            // muestra tooltip con el nombre completo" — antes el ÚNICO
            // tooltip de la fila vivía en el Label del nombre y mostraba
            // la NOTA, no el nombre, así que un nombre largo cortado por
            // elipsis no tenía forma de leerse sin abrir Propiedades o
            // renombrar. Mismo criterio que ya usa grid_entry_row.rs: acá
            // (la fila entera) se ve la nota al pasar el mouse por
            // cualquier parte; el Label del nombre de más abajo pisa esto
            // con el nombre completo al pasar el mouse justo por el
            // texto.
            set_tooltip_text: self.entry.note.as_deref(),
            // Guarda la ruta de ESTA fila en el nombre del widget — un
            // truco (el nombre normalmente es para selectores CSS "#tal",
            // acá se reusa nada más como "casillero" legible sin líos de
            // unsafe/generics) que le permite al DragSource de más abajo
            // reconstruir "cuáles filas están seleccionadas ahora" sin
            // tener que preguntarle nada al modelo de relm4.
            set_widget_name: &self.entry.path,

            // Arrastrar esta fila afuera — a una carpeta de la barra
            // lateral, al otro panel de pantalla dividida, etc. Si la fila
            // arrastrada es parte de una selección múltiple, se arrastran
            // TODAS las seleccionadas (rutas separadas por salto de línea,
            // formato "propio" — el único consumidor por ahora es esta
            // misma ventana); si no, solo esta fila sola.
            add_controller = gtk::DragSource {
                // Explícito — pedido real: "sigo sin poder poner nada en
                // ninguna carpeta". Sin esto, el DragSource se queda con
                // el valor por defecto de GTK (no necesariamente incluye
                // MOVE), y CUALQUIER destino que solo acepte
                // DragAction::MOVE (todos los de esta app: filas-carpeta,
                // barra lateral, pantalla dividida) rechaza el drop en
                // silencio sin que connect_drop llegue a dispararse nunca
                // — coincide con "el ícono sí se arrastra pero soltar no
                // hace nada en ningún lado".
                // COPY además de MOVE — pedido real: "no puedo arrastrar
                // archivos desde el explorador a otra app (como a ti,
                // Google Drive, etc.)". Con solo MOVE declarado acá, CUALQUIER
                // destino externo que pida COPY (que es casi todos: un
                // navegador, una zona de "soltar archivo" de un chat, un
                // subidor web) rechazaba el drag en la negociación ANTES de
                // llegar siquiera a mirar el contenido — no es que el
                // contenido estuviera mal, es que la acción ofrecida no
                // incluía la que el destino pedía.
                set_actions: gtk::gdk::DragAction::MOVE | gtk::gdk::DragAction::COPY,
                connect_prepare[path = self.entry.path.clone(), press_selection = self.press_selection.clone()] => move |src, _, _| {
                    // Ver el comentario grande en el campo press_selection
                    // (arriba) — usa la FOTO tomada en el press en vez de
                    // volver a preguntarle a GTK "qué está seleccionado
                    // ahora", que para este momento puede haber cambiado.
                    let payload = press_selection
                        .borrow()
                        .clone()
                        .map(|s| s.to_string())
                        .or_else(|| src.widget().and_then(|w| selected_paths_if_multi(&w)))
                        .unwrap_or_else(|| path.clone());
                    // Además del valor String "propio" (lo único que leen
                    // los DropTarget INTERNOS de esta app — filas-carpeta,
                    // barra lateral, pantalla dividida, todos con
                    // set_types: &[Type::STRING]), se agrega una GdkFileList
                    // real — GTK4 ya trae un serializador incorporado que la
                    // convierte sola a "text/uri-list" cuando el destino lo
                    // pide, que es el formato que entiende CUALQUIER app
                    // externa (navegador, Nautilus, un chat, un subidor
                    // web...). Sin esto el contenido nunca hablaba un
                    // idioma que algo de AFUERA de esta app pudiera leer,
                    // aunque la acción (arriba) ya estuviera bien.
                    // Ctrl apretado al empezar el arrastre = copiar (ver dnd.rs).
                    let ctrl = src.current_event_state().contains(gtk::gdk::ModifierType::CONTROL_MASK);
                    let internal = gtk::gdk::ContentProvider::for_value(&crate::dnd::drag_value(payload.clone(), ctrl));
                    let files: Vec<gtk::gio::File> = payload.lines().map(gtk::gio::File::for_path).collect();
                    if files.is_empty() {
                        return Some(internal);
                    }
                    let file_list = gtk::gdk::FileList::from_array(&files);
                    let external = gtk::gdk::ContentProvider::for_value(&file_list.to_value());
                    Some(gtk::gdk::ContentProvider::new_union(&[external, internal]))
                },
                // Ícono de arrastre = SOLO ícono + nombre, al tamaño de
                // zoom actual — pedido real (esta vuelta): "al arrastrar
                // un archivo también se arrastran todas las columnas
                // (tipo, tamaño, modificado), solo debe ser el ícono de
                // la carpeta y el nombre". Antes se usaba un
                // WidgetPaintable de la FILA ENTERA (con columnas y
                // todo) — acá se arma un widgetcito aparte, nunca
                // insertado en ningún padre real, con nada más que el
                // ícono y el nombre.
                connect_drag_begin[icon_file = self.icon_file.clone(), name = self.entry.name.clone(), icon_size = self.icon_size, press_selection = self.press_selection.clone()] => move |src, drag| {
                    let mini = gtk::Box::new(gtk::Orientation::Horizontal, 6);
                    mini.set_margin_all(4);
                    let img = gtk::Image::new();
                    match &icon_file {
                        Some(f) => img.set_from_file(Some(f)),
                        None => img.set_icon_name(Some("text-x-generic")),
                    }
                    img.set_pixel_size(icon_size);
                    mini.append(&img);
                    let lbl = gtk::Label::new(Some(&name));
                    lbl.set_ellipsize(gtk::pango::EllipsizeMode::End);
                    lbl.set_max_width_chars(20);
                    mini.append(&lbl);
                    // Pedido real (revisión de comodidad): "arrastrar
                    // varios archivos seleccionados no muestra cuántos
                    // son" — el ícono de arrastre mostraba SIEMPRE solo
                    // el de la fila bajo el cursor, sin ninguna
                    // confirmación visual de que el resto de la selección
                    // viaja junto. Misma foto que ya arma el payload real
                    // (connect_prepare, arriba) — no vuelve a preguntar en
                    // vivo, por el mismo motivo (ver press_selection).
                    let count = press_selection
                        .borrow()
                        .clone()
                        .map(|s| s.lines().count())
                        .or_else(|| src.widget().and_then(|w| selected_paths_if_multi(&w)).map(|p| p.lines().count()))
                        .unwrap_or(1);
                    if count > 1 {
                        let badge = gtk::Label::new(Some(&format!("+{}", count - 1)));
                        badge.add_css_class("relation-badge");
                        mini.append(&badge);
                    }
                    let icon_widget = gtk::DragIcon::for_drag(drag);
                    icon_widget.set_child(Some(&mini));
                },
            },

            // Soltar un archivo arrastrado ENCIMA de esta fila la mueve
            // adentro, si es una carpeta — pedido real: "no puedo mover
            // nada a ninguna carpeta". Antes solo la barra lateral y el
            // panel de pantalla dividida aceptaban esto; ninguna fila del
            // listado principal lo hacía.
            add_controller = gtk::DropTarget {
                // Solo MOVE — se intentó sumar COPY con Ctrl (revisión de
                // comodidad) pero en la práctica GDK terminaba eligiendo
                // COPY como acción por DEFECTO (sin Ctrl apretado, que es
                // justo lo que se reportó: "arrastrar un archivo a otra
                // carpeta lo copia, cuando debería de mover") — la
                // negociación automática de GTK4 no respeta el modificador
                // esperado sin leer el estado de la tecla a mano, que
                // necesitaría rastrear Ctrl en vivo con un mecanismo
                // aparte. Revertido a MOVE-only (el comportamiento de
                // siempre) hasta hacerlo bien.
                set_actions: gtk::gdk::DragAction::MOVE | gtk::gdk::DragAction::COPY,
                // Pedido real: "al arrastrar un archivo sobre otro al
                // que no lo puedo meter, que no consiga una caja verde
                // también". Dos intentos anteriores (apagar el resaltado
                // nativo por CSS, primero contra "row", después contra
                // "box") no cambiaron nada — el resaltado ":drop(active)"
                // de GTK aparentemente se prende con solo mirar si el
                // TIPO declarado en set_types es compatible con lo que se
                // está arrastrando, sin importar lo que devuelva
                // connect_enter. La única forma segura de que una fila
                // que NO es carpeta directamente no se ilumine es que su
                // DropTarget no declare ningún tipo aceptado — sin nada
                // en la lista, GTK ni siquiera la considera candidata.
                set_types: if self.entry.is_dir { crate::dnd::drop_types() } else { &[] },
                // El resaltado nativo (":drop(active)") quedó apagado
                // del todo por CSS (pintaba con el color de acento del
                // tema, verde en este caso — pedido real: "quita el
                // verde"). Sin ESTO en cambio no queda ningún indicio de
                // que la carpeta acepta — pedido real: "ahora ya no
                // muestra nada, pon que se marque la CAJA con el blanco
                // de antes". .drop-ok (blanco fijo, ver el CSS en
                // main.rs) se prende en el PADRE (el row/flowboxchild —
                // la "caja" entera, el botón seleccionable), no en la
                // Box de adentro ni en el Label del nombre solo.
                connect_enter => move |target, _, _| {
                    if let Some(row) = target.widget().and_then(|w| w.parent()) {
                        row.add_css_class("drop-ok");
                    }
                    gtk::gdk::DragAction::MOVE
                },
                connect_leave => move |target| {
                    if let Some(row) = target.widget().and_then(|w| w.parent()) {
                        row.remove_css_class("drop-ok");
                    }
                },
                connect_drop[sender, is_dir = self.entry.is_dir, dest = self.entry.path.clone()] => move |target, value, _, _| {
                    if let Some(row) = target.widget().and_then(|w| w.parent()) {
                        row.remove_css_class("drop-ok");
                    }
                    if !is_dir {
                        return false;
                    }
                    let external = crate::dnd::is_external(value);
                    let Some(dragged) = crate::dnd::payload_from_value(value) else { return false };
                    if crate::dnd::is_tab_payload(&dragged) {
                        return false;
                    }
                    let (paths, _) = crate::dnd::parse(&dragged);
                    // No dejar que una carpeta se mueva adentro de sí misma.
                    if paths.iter().any(|p| p == &dest) {
                        return false;
                    }
                    // Acepta el drop YA (true) y mueve de verdad en un
                    // hilo aparte — revisión a fondo: esto corría
                    // sincrónico, una carpeta pesada trababa la ventana
                    // entera. connect_drop tiene que devolver true/false
                    // YA (protocolo DnD de GTK), no puede esperar — ya se
                    // validó arriba que es una carpeta y que no es
                    // consigo misma, así que aceptar de una es seguro.
                    let s = sender.clone();
                    let dest_clone = dest.clone();
                    let dest_name = std::path::Path::new(&dest).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                    crate::dnd::with_choice(target.widget(), external, dragged, &dest_name, move |dragged| {
                        let (paths, copy) = crate::dnd::parse(&dragged);
                        std::thread::spawn(move || match crate::dnd::transfer(paths, dest_clone, copy) {
                            Ok(()) => { let _ = s.output(EntryRowOutput::Refresh); }
                            Err(e) => { let _ = s.output(EntryRowOutput::Error(e)); }
                        });
                    });
                    true
                }
            },

            // Bug real reportado: "si selecciono varios archivos
            // arrastrando la herramienta de selección, después no puedo
            // arrastrarlos ni hacer clic derecho en masa con ellos". La
            // causa: GtkListBox, por su cuenta, colapsa CUALQUIER
            // selección múltiple al primer clic SIN modificador sobre
            // cualquiera de sus filas (aunque esa fila ya estuviera
            // seleccionada) — eso pasaba ANTES de que el DragSource o el
            // clic derecho de más arriba (main.rs) llegaran a enterarse
            // de que había una selección múltiple para usar. Este gesto,
            // en fase CAPTURE (antes que el manejo interno de ListBox,
            // que corre en Bubble), reclama el clic SOLO cuando la fila
            // ya está seleccionada y hay más de una seleccionada — así
            // el clic no llega a colapsar nada. Recién si SUELTA sin
            // haberse movido (clic de verdad, no un arrastre) se colapsa
            // la selección acá mismo, a mano.
            add_controller = gtk::GestureClick {
                set_button: 1,
                set_propagation_phase: gtk::PropagationPhase::Capture,
                connect_pressed[press_pos = self.press_pos.clone(), ctrl_press = self.ctrl_press.clone(), anchor = self.selection_anchor.clone(), press_selection = self.press_selection.clone()] => move |gesture, _, x, y| {
                    let Some(widget) = gesture.widget() else { return };
                    // Ver el comentario grande en el campo press_selection
                    // — lo PRIMERO que corre acá, antes que nada más
                    // (incluido el manejo nativo de GTK), para que la
                    // foto de la selección sea de verdad la de ANTES de
                    // que cualquier cosa la pueda colapsar.
                    *press_selection.borrow_mut() = selected_paths_if_multi(&widget).map(|s| Rc::from(s.as_str()));
                    let Some(row) = widget.parent().and_then(|p| p.downcast::<gtk::ListBoxRow>().ok()) else { return };
                    let Some(list) = row.parent().and_then(|p| p.downcast::<gtk::ListBox>().ok()) else { return };
                    let modifiers = gesture.current_event_state();
                    let ctrl = modifiers.contains(gtk::gdk::ModifierType::CONTROL_MASK);
                    let shift = modifiers.contains(gtk::gdk::ModifierType::SHIFT_MASK);
                    let idx = row.index();
                    // Pedido real: "quiero poder hacer las selecciones
                    // múltiples con shift y Ctrl, con shift selecciona
                    // todos los archivos que están entre el primer
                    // seleccionado y el último seleccionado, con ctrl
                    // selecciona solo los que yo toco". Se maneja acá a
                    // mano (fase Capture, ANTES que el clic-a-seleccionar
                    // nativo de GtkListBox) para no depender de qué tan
                    // bien/mal lo resuelva el widget nativo por su cuenta
                    // — reclamando el evento evitamos que el manejo
                    // nativo se ejecute TAMBIÉN y pise esto.
                    if ctrl {
                        // El alternar de la selección se difiere al SOLTAR (ver connect_released):
                        // así Ctrl+arrastrar puede empezar un arrastre (copiar) sin que esta
                        // fila ya haya cambiado de estado ni se le niegue el gesto al DragSource.
                        ctrl_press.set(Some((x, y)));
                        press_pos.set(None);
                        anchor.set(Some(idx));
                        return;
                    }
                    if shift {
                        gesture.set_state(gtk::EventSequenceState::Claimed);
                        let from = anchor.get().unwrap_or(idx);
                        let (lo, hi) = if from <= idx { (from, idx) } else { (idx, from) };
                        list.unselect_all();
                        for i in lo..=hi {
                            if let Some(r) = list.row_at_index(i) {
                                list.select_row(Some(&r));
                            }
                        }
                        row.grab_focus();
                        // El ancla NO se mueve acá a propósito — otro
                        // Shift+clic tiene que poder agrandar/achicar el
                        // MISMO rango desde el mismo punto de partida.
                        press_pos.set(None);
                        return;
                    }
                    if row.is_selected() && list.selected_rows().len() > 1 {
                        // NO reclama el gesto acá — reclamarlo (como
                        // antes) le negaba la secuencia al DragSource de
                        // más abajo, que vive en el MISMO widget como
                        // controlador hermano: GTK avisa "denegado" a
                        // los hermanos apenas uno reclama, así que el
                        // DragSource nunca llegaba a reconocer un
                        // arrastre real desde una fila ya multi-
                        // seleccionada (bug real reportado: "no puedo
                        // arrastrar múltiples archivos"). La foto de la
                        // selección (press_selection, arriba) ya
                        // resuelve el motivo ORIGINAL de reclamar (que
                        // el payload del drag no dependiera de si GTK
                        // colapsa la selección visual mientras tanto) —
                        // no hace falta bloquear nada para eso.
                        press_pos.set(Some((x, y)));
                    } else if row.is_selected() {
                        // Clic plano sobre la única fila seleccionada: se arma el
                        // mismo camino que el colapso de multi-selección, que en
                        // released reclama la secuencia y la deja seleccionada.
                        // Sin esto el manejo nativo de GtkListBox la APAGABA (toggle).
                        press_pos.set(Some((x, y)));
                        anchor.set(Some(idx));
                    } else {
                        press_pos.set(None);
                        anchor.set(Some(idx));
                    }
                },
                connect_released[press_pos = self.press_pos.clone(), ctrl_press = self.ctrl_press.clone(), anchor = self.selection_anchor.clone()] => move |gesture, _, x, y| {
                    if let Some((cx, cy)) = ctrl_press.take() {
                        if ((x - cx).powi(2) + (y - cy).powi(2)).sqrt() < 4.0 {
                            let Some(widget) = gesture.widget() else { return };
                            let Some(row) = widget.parent().and_then(|p| p.downcast::<gtk::ListBoxRow>().ok()) else { return };
                            let Some(list) = row.parent().and_then(|p| p.downcast::<gtk::ListBox>().ok()) else { return };
                            // Reclamar para que el alternar NATIVO de GtkListBox no lo deshaga.
                            gesture.set_state(gtk::EventSequenceState::Claimed);
                            if row.is_selected() {
                                list.unselect_row(&row);
                            } else {
                                list.select_row(Some(&row)); // acumula en modo Multiple
                            }
                            row.grab_focus();
                            anchor.set(Some(row.index()));
                        }
                        return;
                    }
                    let Some((sx, sy)) = press_pos.get() else { return };
                    press_pos.set(None);
                    let moved = ((x - sx).powi(2) + (y - sy).powi(2)).sqrt();
                    if moved >= 4.0 {
                        return; // fue un arrastre, no un clic — dejar la selección como está
                    }
                    let Some(widget) = gesture.widget() else { return };
                    let Some(row) = widget.parent().and_then(|p| p.downcast::<gtk::ListBoxRow>().ok()) else { return };
                    let Some(list) = row.parent().and_then(|p| p.downcast::<gtk::ListBox>().ok()) else { return };
                    // Reclamar la secuencia ANTES de colapsar (a esta altura hubo clic, no
                    // drag: 4px < umbral del DragSource, no se le niega nada que importe).
                    // Sin el claim, el handler nativo de GtkListBox (que corre DESPUÉS, en
                    // Bubble — verificado en gtklistbox.c: para clic plano en MULTIPLE hace
                    // unselect_all + TOGGLE de la fila) deshacía el colapso: toggleaba OFF
                    // la fila que acá recién se re-seleccionó y se perdía TODA la selección
                    // en vez de quedar solo esta fila.
                    gesture.set_state(gtk::EventSequenceState::Claimed);
                    list.unselect_all();
                    list.select_row(Some(&row));
                    anchor.set(Some(row.index()));
                },
            },

            gtk::Box {
                // Fondo de color según el tipo de archivo detrás del
                // ícono REAL. IMPORTANTE: la clase va acá, en un Box
                // normal — NO directamente en el Overlay de más abajo.
                // Confirmado por captura de pantalla (dos veces: ni
                // subiendo el alpha ni agrandando el margen se veía
                // NADA) que GtkOverlay no pinta fondo CSS propio aunque
                // se le ponga la clase — mismo tipo de gotcha ya
                // documentado acá (el nodo que uno espera no es el que
                // pinta). Box SÍ pinta fondo (mismo patrón que ya
                // funciona en .tab-pill/.sidebar-row/.toolbar-bar), así
                // que el color va en ESTE contenedor, con el Overlay
                // adentro solo para la medallita.
                //
                // Tamaño fijo a icon_size (lo que antes tenía el Overlay
                // de forma implícita) — así la cuenta de alineación de
                // columnas (icon_size + 10, ver main.rs) sigue siendo
                // válida sin tocarla. El ícono real adentro se dibuja un
                // poco más chico y centrado — el margen que deja adentro
                // de esta misma caja es lo que hace visible el color.
                add_css_class: self.icon_chip_class,
                set_width_request: self.icon_size,
                set_height_request: self.icon_size,
                set_halign: gtk::Align::Center,
                set_valign: gtk::Align::Center,

                gtk::Overlay {
                    // Fill acá también — pedido real: "las previews...
                    // siguen teniendo un tamaño que no es uniforme"
                    // DESPUÉS del primer arreglo (que solo tocaba la
                    // gtk::Picture de más abajo). La Picture ya pedía
                    // Fill, pero este Overlay que la envuelve seguía en
                    // Center — un padre en Center se dimensiona según su
                    // tamaño NATURAL (que depende del contenido de la
                    // Picture de adentro) y se centra dentro de la caja
                    // fija de afuera, en vez de ocupar esa caja entera —
                    // el mismo bug de fondo, un nivel más arriba.
                    set_halign: gtk::Align::Fill,
                    set_valign: gtk::Align::Fill,
                    // RAÍZ DEL BUG (confirmado contra la doc oficial de
                    // GTK4, no a ciegas): Image::set_pixel_size "Sets the
                    // pixel size to use for NAMED icons... overrides
                    // icon-size for images of type GTK_IMAGE_ICON_NAME"
                    // — no tiene NINGÚN efecto sobre íconos cargados por
                    // archivo (nuestro caso, set_from_file). El ícono
                    // real SIEMPRE se dibujaba a su tamaño natural
                    // completo, nunca se achicó — por eso ni subir el
                    // alpha ni mover la clase de Overlay a Box cambiaba
                    // nada, el ícono seguía tapando la caja entera.
                    // gtk::Picture (no Image) sí soporta achicarse de
                    // verdad vía content-fit/can-shrink, pensado
                    // justamente para esto.
                    //
                    // Bug real reportado (con captura): "las carpetas
                    // siguen siendo mucho más grandes... el tamaño
                    // mínimo del modo lista es muy grande". Causa real,
                    // confirmada con medidas reales (no a ciegas):
                    // width_request/height_request en la Picture (ver
                    // más abajo) SOLO suben su tamaño MÍNIMO — GTK nunca
                    // los usa para toparle el NATURAL hacia abajo. El
                    // ícono de una carpeta (SVG escalable de Breeze) mide
                    // su tamaño natural bien distinto al de un archivo
                    // (ícono de mimetype, a veces solo disponible en un
                    // tamaño fijo más chico) — sin nada que tope eso,
                    // GTK le daba a la Picture (y a todo lo que la
                    // envuelve) su tamaño natural COMPLETO, así que
                    // carpetas y archivos terminaban con filas de alto
                    // real distinto, no solo una diferencia visual.
                    //
                    // La Picture ahora es un hijo AGREGADO (add_overlay),
                    // no el 'set_child' principal del Overlay — un hijo
                    // agregado de gtk::Overlay NO participa en el cálculo
                    // de tamaño natural del Overlay (mismo mecanismo que
                    // ya usa esta app para el rectángulo de la goma
                    // elástica: por más grande/chico que sea, no le
                    // cambia el tamaño a nada de alrededor). El nuevo
                    // 'set_child' es una Box vacía con el tamaño fijo de
                    // verdad (icon_size) — sin contenido que la infle.
                    #[wrap(Some)]
                    set_child = &gtk::Box {
                        set_width_request: self.icon_size,
                        set_height_request: self.icon_size,
                    },
                    add_overlay = &gtk::Picture {
                        // Pedido real: "la preview de las imágenes son
                        // inconsistentes en tamaño según su resolución".
                        // Mismo bug de fondo que el de la grilla en una
                        // sola columna (ver main.rs, grid_widget): con
                        // halign/valign Center, GTK deja que el widget se
                        // dimensione según su tamaño NATURAL (que para una
                        // gtk::Picture depende del contenido real —
                        // cambia según la resolución de cada imagen) en
                        // vez de forzarlo al tamaño fijo que ya le
                        // pedimos con set_width/height_request. Fill hace
                        // que la caja SIEMPRE sea la misma, sin importar
                        // qué imagen sea — content_fit Contain (de abajo)
                        // sigue encargándose de que la imagen entre
                        // completa adentro sin recortarse.
                        set_halign: gtk::Align::Fill,
                        set_valign: gtk::Align::Fill,
                        // Margen más generoso que antes (-8 → -10): a 20px de
                        // caja el chip de color de fondo (ver icon_chip_class/
                        // .chip-* en main.rs) quedaba con un borde de solo 4px,
                        // invisible de verdad en la práctica (confirmado por
                        // captura real: no se notaba NINGÚN color detrás del
                        // ícono). Con -10 y la caja ahora un poco más grande
                        // (ver icon_size = 24 para lista en main.rs) el aro de
                        // color queda ancho de sobra para notarse.
                        set_width_request: (self.icon_size - 10).max(12),
                        set_height_request: (self.icon_size - 10).max(12),
                        set_content_fit: gtk::ContentFit::Contain,
                        set_can_shrink: true,
                        set_filename: self.icon_file.as_deref(),
                    },
                    // Triangulito de "play" encima del ícono — pedido
                    // real: "añade algo para poder diferenciar si es un
                    // video o una imagen" (las dos muestran ahora una
                    // miniatura de contenido real, se confundían a
                    // simple vista). Solo cuando el ícono de esta fila es
                    // de verdad una miniatura de video generada/cacheada
                    // (no el ícono genérico) — si todavía no tiene
                    // miniatura, ya se distingue solo por ser un ícono
                    // genérico en vez de una foto. "/thumbnails/" alcanza
                    // como marca: es la única fuente de icon_file que cae
                    // ahí (ver icon_resolve::cached_thumbnail/
                    // generate_video_thumbnail en core), los íconos del
                    // tema del sistema resuelven a otra carpeta siempre.
                    add_overlay = &gtk::Box {
                        add_css_class: "video-play-badge",
                        set_halign: gtk::Align::Center,
                        set_valign: gtk::Align::Center,
                        set_visible: self.entry.mime.as_deref().is_some_and(|m| m.starts_with("video/"))
                            && self.icon_file.as_deref().is_some_and(|p| p.contains("/thumbnails/")),

                        gtk::Image {
                            set_icon_name: Some("media-playback-start-symbolic"),
                            set_pixel_size: (self.icon_size / 2).max(10),
                        },
                    },
                    // Insignia con el ícono PROPIO que trae la carpeta
                    // adentro (ver inner_icon_path/find_inner_icon_preview
                    // en core) — pedido real: "cuando una carpeta no
                    // tiene un ícono personalizado, mira si esta tiene un
                    // archivo de ícono adentro, y ponlo en tamaño mediano
                    // frente a la carpeta (no ocupando todo el espacio,
                    // solo que esté visualmente dentro del ícono de la
                    // carpeta)". Centrada y bien más chica que el ícono
                    // de carpeta de atrás — se ve "adentro", no lo
                    // reemplaza ni lo tapa.
                    add_overlay = &gtk::Picture {
                        set_halign: gtk::Align::Center,
                        set_valign: gtk::Align::Center,
                        set_width_request: (self.icon_size / 2).max(10),
                        set_height_request: (self.icon_size / 2).max(10),
                        set_content_fit: gtk::ContentFit::Contain,
                        set_can_shrink: true,
                        set_visible: self.entry.is_dir && self.entry.inner_icon_path.is_some(),
                        set_filename: self.entry.inner_icon_path.as_deref(),
                    },
                    // Medallita con la cantidad de archivos agrupados
                    // debajo (ej. un .blend con 2 backups muestra "2") —
                    // nada si no hay ninguno agrupado con esta fila.
                    // Pedido real: "ese círculo es casi del mismo tamaño
                    // del ícono, tapándolo completamente" — el
                    // min-width/min-height de .relation-badge (ver CSS en
                    // main.rs) es un número FIJO, pensado para el ícono
                    // grande de la grilla — en la lista (icon_size mucho
                    // más chico, 20px por default) esa medalla fija
                    // terminaba casi tan grande como el ícono entero.
                    // Escalado acá a mano según icon_size, mismo criterio
                    // que ya usa el triangulito de "play".
                    add_overlay = &gtk::Label {
                        set_label: &self.secondary_count.to_string(),
                        set_visible: self.secondary_count > 0,
                        set_halign: gtk::Align::End,
                        set_valign: gtk::Align::End,
                        add_css_class: "relation-badge",
                        set_width_request: (self.icon_size * 2 / 3).max(10),
                        set_height_request: (self.icon_size * 2 / 3).max(10),
                    },
                    // Candadito abajo a la derecha en carpetas a las que el usuario
                    // no puede entrar (pedido real) — emblema de Breeze.
                    add_overlay = &gtk::Image {
                        set_icon_name: Some("emblem-locked"),
                        set_halign: gtk::Align::End,
                        set_valign: gtk::Align::End,
                        set_pixel_size: (self.icon_size / 2).clamp(10, 32),
                        set_visible: self.entry.is_dir && !self.entry.accessible,
                    },
                },
            },
            gtk::Box { set_width_request: 10 }, // ícono -> nombre

            #[name(name_label)]
            gtk::Label {
                set_label: self.entry.name.strip_suffix(".desktop").unwrap_or(&self.entry.name),
                set_hexpand: true,
                set_halign: gtk::Align::Start,
                set_ellipsize: gtk::pango::EllipsizeMode::End,
                set_tooltip_text: Some(&self.entry.name),
                // Marcador — sin regla de CSS propia, sirve para que
                // start_rename() (main.rs) encuentre este Label exacto y
                // posicione el Entry de renombrado in-line pixel-a-pixel
                // encima suyo (ver el comentario grande ahí).
                add_css_class: "row-name-label",
            },
            // "Cortado" — pedido real: antes solo se atenuaba (opacity),
            // sin ningún texto que explique qué significa ese atenuado.
            gtk::Label {
                set_label: crate::i18n::tr("cortado"),
                set_visible: self.cut,
                add_css_class: "cut-chip",
                set_margin_start: 4,
            },

            // Columnas "a la Windows" — mismo ancho Y mismo hueco entre
            // columnas que la cabecera de main.rs (self.column_widths,
            // compartido de verdad, y spacers de 6px que calzan con las
            // manijas de resize) — sin separador visible acá: pedido
            // real, "el separador de columnas debe estar en el título de
            // la columna, no en todos los archivos al lado de cada
            // columna". set_max_width_chars (no solo width_request, que
            // es apenas un MÍNIMO) es lo que de verdad evita que un tipo
            // de archivo largo ("Archivo APPIMAGE") empuje la fila entera
            // más ancha que la cabecera y la desalinee. Monoespaciada
            // (clase "tabular-data", ver el CSS en main.rs) — pedido
            // real: que los datos (fecha/tipo/tamaño) se distingan del
            // nombre, como en la maqueta.
            gtk::Box { set_width_request: 6 },
            gtk::Label {
                set_label: &self.date_str,
                set_halign: gtk::Align::Start,
                set_ellipsize: gtk::pango::EllipsizeMode::End,
                set_max_width_chars: 1,
                // width_request de arranque, tomado una sola vez (NO
                // #[watch] — el panel principal ya no depende de esto
                // para seguir a la cabecera en vivo, ver más abajo; el
                // panel dividido de split_pane.rs sí usa este valor tal
                // cual, fijo, sin cabecera ni manijas de resize propias).
                // Para el panel principal esto es solo el arranque — el
                // ancho de VERDAD en vivo lo fuerza GTK solo, vía un
                // GtkSizeGroup compartido con el botón "MODIFICADO" de la
                // cabecera (ver date_size_group en main.rs,
                // populate_active_factory registra esta fila apenas se
                // crea). Bug real reportado, dos veces seguidas con dos
                // enfoques a mensajes de relm4 que no lo arreglaron del
                // todo ("se pone a rebotar"; después "la info se queda
                // atrás"): avisarle a cada fila por su propio canal async
                // interno se atrasa con muchos archivos. SizeGroup no
                // pasa por relm4 para nada — es el motor de layout nativo
                // de GTK el que sincroniza esto, en la misma pasada que
                // recalcula la cabecera. "row-col-date" es SOLO un
                // marcador para que populate_active_factory encuentre
                // esta label — no tiene ninguna regla de CSS.
                set_width_request: self.column_widths.get().0,
                // Visibilidad INICIAL nomás (togglear un checkbox
                // esconde/muestra las filas YA creadas a mano, ver
                // column_handles en main.rs — mismo motivo que
                // column_widths no usa #[watch]).
                set_visible: self.column_visible.get().0,
                add_css_class: "dim-label",
                add_css_class: "tabular-data",
                add_css_class: "row-col-date",
            },
            gtk::Box { set_width_request: 6 },
            gtk::Label {
                set_label: &self.kind_str,
                set_halign: gtk::Align::Start,
                set_ellipsize: gtk::pango::EllipsizeMode::End,
                set_max_width_chars: 1,
                set_width_request: self.column_widths.get().1,
                set_visible: self.column_visible.get().1,
                add_css_class: "dim-label",
                add_css_class: "tabular-data",
                add_css_class: "row-col-kind",
            },
            gtk::Box { set_width_request: 6 },
            gtk::Label {
                set_label: &human_size(&self.entry),
                set_halign: gtk::Align::End,
                set_ellipsize: gtk::pango::EllipsizeMode::End,
                set_max_width_chars: 1,
                set_width_request: self.column_widths.get().2,
                set_visible: self.column_visible.get().2,
                add_css_class: "dim-label",
                add_css_class: "tabular-data",
                add_css_class: "row-col-size",
            },
        }
    }

    fn post_view(&self) {
        // Carpetas en seminegrita — auditoría UI/UX (A5): diferenciación
        // sutil entre carpetas y archivos, sin colores nuevos. La clase
        // se decide una sola vez por fila (is_dir no cambia).
        if self.entry.is_dir {
            name_label.add_css_class("row-name-dir");
        }
    }

    fn init_model(init: Self::Init, _index: &DynamicIndex, _sender: FactorySender<Self>) -> Self {
        let EntryInit { entry, secondary_count, column_widths, column_visible, icon_size, cut, selection_anchor, .. } = init;
        let icon_file = entry.icon_path.clone().or_else(|| fallback_icon_file(entry.is_dir));
        let date_str = format_modified(entry.modified);
        let kind_str = kind_label(&entry);
        let icon_chip_class = icon_chip_class(&entry);
        Self { entry, icon_file, secondary_count, icon_size, date_str, kind_str, icon_chip_class, column_widths, column_visible, press_pos: Rc::new(Cell::new(None)), ctrl_press: Rc::new(Cell::new(None)), cut, selection_anchor, press_selection: Rc::new(std::cell::RefCell::new(None)) }
    }
}

/// Clase CSS del "chip" de color detrás del ícono, según el tipo de
/// archivo — pedido real: que cada tipo tenga su propio color, como en la
/// propuesta visual (ver el CSS .chip-* en main.rs). No reemplaza el
/// ícono real resuelto del tema del sistema, solo le da un fondo.
pub fn icon_chip_class(entry: &EntryMeta) -> &'static str {
    if entry.is_dir {
        return "chip-folder";
    }
    let ext = entry.extension.as_deref().unwrap_or("");
    match ext {
        "blend" | "blend1" | "blend2" | "blend3" => "chip-blend",
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "svg" | "avif" | "ico" | "tiff" => "chip-image",
        "doc" | "docx" | "odt" | "pdf" | "rtf" => "chip-doc",
        "xls" | "xlsx" | "ods" | "csv" => "chip-sheet",
        "txt" | "md" => "chip-txt",
        "mp3" | "flac" | "wav" | "ogg" | "m4a" | "opus" => "chip-audio",
        "mp4" | "mkv" | "webm" | "avi" | "mov" => "chip-video",
        "zip" | "tar" | "gz" | "7z" | "rar" | "xz" | "bz2" | "zst" => "chip-zip",
        "appimage" | "exe" | "sh" | "bin" | "run" => "chip-app",
        _ => "chip-generic",
    }
}

/// "Carpeta" o "Archivo EXT" — mismo criterio simple que la columna
/// "Tipo" de Windows Explorer, sin ir a resolver la descripción larga del
/// mimetype (eso ya se ve en Propiedades si hace falta).
pub fn kind_label(entry: &EntryMeta) -> String {
    if entry.is_dir {
        return crate::i18n::tr("Carpeta").to_string();
    }
    match &entry.extension {
        Some(ext) if !ext.is_empty() => crate::i18n::trf("Archivo {}", &[&ext.to_uppercase()]),
        _ => crate::i18n::tr("Archivo").to_string(),
    }
}

/// Fecha corta para la columna "Modificado" — vive en format.rs (compartido).
pub use crate::format::format_modified;

pub fn human_size(entry: &EntryMeta) -> String {
    if entry.is_dir {
        return String::new();
    }
    crate::format::human_size(entry.size)
}
