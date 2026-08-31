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
}

pub struct EntryRow {
    pub entry: EntryMeta,
    icon_file: Option<String>,
    secondary_count: usize,
    icon_size: i32,
    date_str: String,
    kind_str: String,
    column_widths: ColumnWidths,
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
    // fila de vuelta a la entrada) — no hace falta que cada fila emita su
    // propio output todavía.
    type Output = ();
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
                connect_prepare[path = self.entry.path.clone()] => move |src, _, _| {
                    let payload = src
                        .widget()
                        .and_then(|w| selected_paths_if_multi(&w))
                        .unwrap_or_else(|| path.clone());
                    Some(gtk::gdk::ContentProvider::for_value(&payload.to_value()))
                }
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
        let EntryInit { entry, secondary_count, column_widths, icon_size } = init;
        let icon_file = entry.icon_path.clone().or_else(|| fallback_icon_file(entry.is_dir));
        let date_str = format_modified(entry.modified);
        let kind_str = kind_label(&entry);
        Self { entry, icon_file, secondary_count, icon_size, date_str, kind_str, column_widths }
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
