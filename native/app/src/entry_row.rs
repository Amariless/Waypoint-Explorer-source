// Una fila de la lista de archivos/carpetas — factory de relm4 (el patrón
// idiomático para una lista de tamaño variable: cada fila es su propio
// mini-componente, relm4 se encarga de crear/destruir los widgets cuando
// la lista cambia).
//
// El ícono es el mismo `entry.icon_path` que ya resuelve
// explorador-core::fs_ops (carpeta especial > mimetype, vía
// icon_resolve.rs — el mismo módulo que ya usa la versión web, ver la
// pelea que dimos ahí con el tamaño 24 vs 16 de los íconos de disco) — acá
// no hace falta ningún truco de data: URL como en el webview, GTK carga el
// archivo directo. Si no hay `icon_path` (no debería pasar casi nunca, ver
// fs_ops::build_entry) se cae a pedirle al tema GTK activo un ícono
// genérico — así el widget siempre usa el mismo `set_from_file`, nunca
// hay que elegir entre dos setters distintos según el caso.
use explorador_core::fs_ops::EntryMeta;
use gtk::prelude::*;
use relm4::factory::{DynamicIndex, FactoryComponent, FactorySender};
use relm4::prelude::*;
use std::cell::Cell;
use std::rc::Rc;

/// Ancho (en píxeles) de las columnas "Modificado"/"Tipo"/"Tamaño" en
/// vista de lista — compartido de verdad (mismo Rc) entre el modelo
/// principal (que lo actualiza al arrastrar una manija de la cabecera,
/// ver main.rs) y cada fila (que lo lee al construirse). Se elige
/// reconstruir TODA la factory al soltar el arrastre (populate_active_
/// factory) en vez de mandarle un mensaje en vivo a cada fila ya
/// existente — más simple, y de sobra para algo que no pasa muy seguido.
pub type ColumnWidths = Rc<Cell<(i32, i32, i32)>>;

/// Lo que hace falta para armar una fila: la entrada más cuántos archivos
/// quedaron agrupados debajo (relations::compute_groups) — 0 = no hay
/// nada agrupado, no se muestra ninguna medallita.
pub struct EntryInit {
    pub entry: EntryMeta,
    pub secondary_count: usize,
    pub column_widths: ColumnWidths,
    // Ctrl+rueda del mouse lo cambia (ver AppMsg::ZoomStep en main.rs) —
    // acá nomás un valor plano copiado al construirse: a diferencia del
    // ancho de columnas, cambiarlo YA reconstruye toda la factory, así
    // que no hace falta el Rc<Cell<...>> compartido.
    pub icon_size: i32,
    // Marcado para "Cortar" — pedido real: "no está implementado lo de
    // al darle cortar a un archivo, este se pone gris para indicar eso".
    pub cut: bool,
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
}

pub struct EntryRow {
    pub entry: EntryMeta,
    icon_file: Option<String>,
    secondary_count: usize,
    icon_size: i32,
    date_str: String,
    kind_str: String,
    column_widths: ColumnWidths,
    // Coordenadas del último press "reclamado" (ver el GestureClick de
    // más abajo, "clic vs arrastre sobre una selección múltiple") — solo
    // vive el instante entre pressed y released, no hace falta que sea
    // compartido con nada más allá de esta fila.
    press_pos: Rc<Cell<Option<(f64, f64)>>>,
    cut: bool,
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

fn fallback_icon_file(is_dir: bool) -> Option<String> {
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
            set_margin_top: 4,
            set_margin_bottom: 4,
            set_margin_start: 8,
            set_margin_end: 8,
            // Atenuado si está marcado para "Cortar" — mismo criterio
            // que Windows/Nautilus (el original se ve "fantasma" hasta
            // que se pega en otro lado o se corta/copia otra cosa).
            set_opacity: if self.cut { 0.45 } else { 1.0 },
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
                set_actions: gtk::gdk::DragAction::MOVE,
                connect_prepare[path = self.entry.path.clone()] => move |src, _, _| {
                    let payload = src
                        .widget()
                        .and_then(|w| selected_paths_if_multi(&w))
                        .unwrap_or_else(|| path.clone());
                    Some(gtk::gdk::ContentProvider::for_value(&payload.to_value()))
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
                connect_drag_begin[icon_file = self.icon_file.clone(), name = self.entry.name.clone(), icon_size = self.icon_size] => move |_src, drag| {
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
                set_actions: gtk::gdk::DragAction::MOVE,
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
                set_types: if self.entry.is_dir { &[gtk::glib::types::Type::STRING] } else { &[] },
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
                    let Ok(dragged) = value.get::<String>() else { return false };
                    let paths: Vec<String> = dragged.split('\n').map(str::to_string).collect();
                    // No dejar que una carpeta se mueva adentro de sí misma.
                    if paths.iter().any(|p| p == &dest) {
                        return false;
                    }
                    if explorador_core::fs_ops::move_paths(paths, dest.clone()).is_ok() {
                        let _ = sender.output(EntryRowOutput::Refresh);
                        true
                    } else {
                        false
                    }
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
                connect_pressed[press_pos = self.press_pos.clone()] => move |gesture, _, x, y| {
                    let Some(widget) = gesture.widget() else { return };
                    let Some(row) = widget.parent().and_then(|p| p.downcast::<gtk::ListBoxRow>().ok()) else { return };
                    let Some(list) = row.parent().and_then(|p| p.downcast::<gtk::ListBox>().ok()) else { return };
                    let modifiers = gesture.current_event_state();
                    let plain = !modifiers.contains(gtk::gdk::ModifierType::CONTROL_MASK) && !modifiers.contains(gtk::gdk::ModifierType::SHIFT_MASK);
                    if plain && row.is_selected() && list.selected_rows().len() > 1 {
                        gesture.set_state(gtk::EventSequenceState::Claimed);
                        press_pos.set(Some((x, y)));
                    } else {
                        press_pos.set(None);
                    }
                },
                connect_released[press_pos = self.press_pos.clone()] => move |gesture, _, x, y| {
                    let Some((sx, sy)) = press_pos.get() else { return };
                    press_pos.set(None);
                    let moved = ((x - sx).powi(2) + (y - sy).powi(2)).sqrt();
                    if moved >= 4.0 {
                        return; // fue un arrastre, no un clic — dejar la selección como está
                    }
                    let Some(widget) = gesture.widget() else { return };
                    let Some(row) = widget.parent().and_then(|p| p.downcast::<gtk::ListBoxRow>().ok()) else { return };
                    let Some(list) = row.parent().and_then(|p| p.downcast::<gtk::ListBox>().ok()) else { return };
                    list.unselect_all();
                    list.select_row(Some(&row));
                },
            },

            gtk::Overlay {
                #[wrap(Some)]
                set_child = &gtk::Image {
                    set_pixel_size: self.icon_size,
                    set_from_file: self.icon_file.as_deref(),
                },
                // Medallita con la cantidad de archivos agrupados debajo
                // (ej. un .blend con 2 backups muestra "2") — nada si no
                // hay ninguno agrupado con esta fila.
                add_overlay = &gtk::Label {
                    set_label: &self.secondary_count.to_string(),
                    set_visible: self.secondary_count > 0,
                    set_halign: gtk::Align::End,
                    set_valign: gtk::Align::End,
                    add_css_class: "relation-badge",
                },
            },
            gtk::Box { set_width_request: 10 }, // ícono -> nombre

            gtk::Label {
                set_label: &self.entry.name,
                set_hexpand: true,
                set_halign: gtk::Align::Start,
                set_ellipsize: gtk::pango::EllipsizeMode::End,
                set_tooltip_text: self.entry.note.as_deref(),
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
            // más ancha que la cabecera y la desalinee.
            gtk::Box { set_width_request: 6 },
            gtk::Label {
                set_label: &self.date_str,
                set_halign: gtk::Align::Start,
                set_ellipsize: gtk::pango::EllipsizeMode::End,
                set_max_width_chars: 1,
                set_width_request: self.column_widths.get().0,
                add_css_class: "dim-label",
            },
            gtk::Box { set_width_request: 6 },
            gtk::Label {
                set_label: &self.kind_str,
                set_halign: gtk::Align::Start,
                set_ellipsize: gtk::pango::EllipsizeMode::End,
                set_max_width_chars: 1,
                set_width_request: self.column_widths.get().1,
                add_css_class: "dim-label",
            },
            gtk::Box { set_width_request: 6 },
            gtk::Label {
                set_label: &human_size(&self.entry),
                set_halign: gtk::Align::End,
                set_ellipsize: gtk::pango::EllipsizeMode::End,
                set_max_width_chars: 1,
                set_width_request: self.column_widths.get().2,
                add_css_class: "dim-label",
            },
        }
    }

    fn init_model(init: Self::Init, _index: &DynamicIndex, _sender: FactorySender<Self>) -> Self {
        let EntryInit { entry, secondary_count, column_widths, icon_size, cut } = init;
        let icon_file = entry.icon_path.clone().or_else(|| fallback_icon_file(entry.is_dir));
        let date_str = format_modified(entry.modified);
        let kind_str = kind_label(&entry);
        Self { entry, icon_file, secondary_count, icon_size, date_str, kind_str, column_widths, press_pos: Rc::new(Cell::new(None)), cut }
    }
}

/// "Carpeta" o "Archivo EXT" — mismo criterio simple que la columna
/// "Tipo" de Windows Explorer, sin ir a resolver la descripción larga del
/// mimetype (eso ya se ve en Propiedades si hace falta).
pub fn kind_label(entry: &EntryMeta) -> String {
    if entry.is_dir {
        return "Carpeta".to_string();
    }
    match &entry.extension {
        Some(ext) if !ext.is_empty() => format!("Archivo {}", ext.to_uppercase()),
        _ => "Archivo".to_string(),
    }
}

/// Fecha corta para la columna "Modificado" — sin dependencia de chrono
/// (no la trae esta crate), alcanza con glib (ya viene con gtk4-rs).
pub fn format_modified(unix_ms: i64) -> String {
    if unix_ms <= 0 {
        return String::new();
    }
    let secs = unix_ms / 1000;
    gtk::glib::DateTime::from_unix_local(secs)
        .ok()
        .and_then(|d| d.format("%d/%m/%Y %H:%M").ok())
        .map(|s| s.to_string())
        .unwrap_or_default()
}

fn human_size(entry: &EntryMeta) -> String {
    if entry.is_dir {
        return String::new();
    }
    let bytes = entry.size as f64;
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut size = bytes;
    let mut unit = 0;
    while size >= 1024.0 && unit < UNITS.len() - 1 {
        size /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{} {}", size as u64, UNITS[unit])
    } else {
        format!("{:.1} {}", size, UNITS[unit])
    }
}
