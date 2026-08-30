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

pub struct EntryRow {
    pub entry: EntryMeta,
    icon_file: Option<String>,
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
    type Init = EntryMeta;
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
            set_spacing: 10,
            set_margin_top: 4,
            set_margin_bottom: 4,
            set_margin_start: 8,
            set_margin_end: 8,

            // Arrastrar esta fila afuera — a una carpeta de la barra
            // lateral, por ejemplo. Contenido "propio" (un String con la
            // ruta) porque el único consumidor por ahora es esta misma
            // ventana; alcanza sobre selección múltiple (arrastra solo
            // ESTA fila, no las demás resaltadas) y arrastrar a otra
            // ventana/app quedan pendientes de una pasada aparte.
            add_controller = gtk::DragSource {
                connect_prepare[path = self.entry.path.clone()] => move |_, _, _| {
                    Some(gtk::gdk::ContentProvider::for_value(&path.to_value()))
                }
            },

            gtk::Image {
                set_pixel_size: 20,
                set_from_file: self.icon_file.as_deref(),
            },

            gtk::Label {
                set_label: &self.entry.name,
                set_hexpand: true,
                set_halign: gtk::Align::Start,
                set_ellipsize: gtk::pango::EllipsizeMode::End,
                set_tooltip_text: self.entry.note.as_deref(),
            },

            gtk::Label {
                #[watch]
                set_label: &human_size(&self.entry),
                set_halign: gtk::Align::End,
                add_css_class: "dim-label",
            },
        }
    }

    fn init_model(entry: Self::Init, _index: &DynamicIndex, _sender: FactorySender<Self>) -> Self {
        let icon_file = entry.icon_path.clone().or_else(|| fallback_icon_file(entry.is_dir));
        Self { entry, icon_file }
    }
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
