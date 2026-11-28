// Una fila de la vista de Papelera — misma estructura que entry_row.rs
// (ícono + nombre + columnas Modificado/Tipo/Tamaño) pero para
// `TrashEntry`, con un botón de Restaurar y la selección manejada a mano
// (GTK4 GtkListBox en modo Multiple NO deselecciona las demás filas en un
// clic sin modificadores — acumula, que es exactamente el bug reportado).
use waypoint_core::fs_ops::TrashEntry;
use gtk::prelude::*;
use relm4::factory::{DynamicIndex, FactoryComponent, FactorySender};
use relm4::prelude::*;


// Mismos anchos compartidos de las columnas de la vista de lista — la
// cabecera de la papelera y las filas calzan con las de cualquier pestaña.
use crate::entry_row::ColumnWidths;
use crate::format::{format_modified, human_size};

/// Ancho del botón de restaurar de cada fila (la cabecera reserva lo mismo).
pub const RESTORE_WIDTH: i32 = 36;

/// Qué columnas opcionales (fecha, tipo) se muestran según el ancho disponible.
#[derive(Clone)]
pub struct TrashColumns(std::rc::Rc<std::cell::Cell<(bool, bool)>>);

impl Default for TrashColumns {
    fn default() -> Self {
        Self(std::rc::Rc::new(std::cell::Cell::new((true, true))))
    }
}

impl TrashColumns {
    pub fn get(&self) -> (bool, bool) {
        self.0.get()
    }
    pub fn set(&self, v: (bool, bool)) {
        self.0.set(v)
    }
}

/// Todo lo que hace falta para armar una fila de papelera.
pub struct TrashRowInit {
    pub entry: TrashEntry,
    pub column_widths: ColumnWidths,
    pub columns: (bool, bool),
}

pub struct TrashRow {
    pub entry: TrashEntry,
    column_widths: ColumnWidths,
    columns: (bool, bool),
    deleted_str: String,
    kind_str: String,
    size_str: String,
}

#[derive(Debug)]
pub enum TrashRowOutput {
    Restore(TrashEntry),
    /// La selección de esta fila cambió a mano (clic) — la barra de estado
    /// se repinta cuando llega (#[watch] solo re-evalúa con update del
    /// modelo, y seleccionar filas directo en el widget no genera uno).
    SelectionChanged,
}

/// Click en una fila de papelera — misma semántica que el resto del
/// explorador: clic simple reemplaza la selección, Ctrl agrega/saca,
/// Shift selecciona el rango desde la primera seleccionada hasta acá.
/// Se hace en fase Capture ANTES del manejo nativo de GtkListBox porque
/// en modo Multiple el clic nativo de GTK4 ACUMULA sin soltar a los demás
/// (bug real reportado: "hacer clic en otro no suelta la selección del
/// anterior, terminan seleccionándose todos sin Ctrl").
fn handle_trash_click(widget: &gtk::Widget, ctrl: bool, shift: bool) -> bool {
    let Some(row) = widget.ancestor(gtk::ListBoxRow::static_type()).and_then(|r| r.downcast::<gtk::ListBoxRow>().ok()) else {
        return false;
    };
    let Some(list) = row.parent().and_then(|p| p.downcast::<gtk::ListBox>().ok()) else {
        return false;
    };
    let idx = row.index();
    if ctrl {
        if row.is_selected() {
            list.unselect_row(&row);
        } else {
            list.select_row(Some(&row));
        }
    } else if shift {
        // Rango desde la primera fila seleccionada (el "ancla" más barato
        // que existe) hasta la clickeada.
        let anchor = list.selected_rows().first().map(|r| r.index()).unwrap_or(idx);
        let (lo, hi) = if anchor <= idx { (anchor, idx) } else { (idx, anchor) };
        list.unselect_all();
        for i in lo..=hi {
            if let Some(r) = list.row_at_index(i) {
                list.select_row(Some(&r));
            }
        }
    } else {
        list.unselect_all();
        list.select_row(Some(&row));
    }
    row.grab_focus();
    true
}

#[relm4::factory(pub)]
impl FactoryComponent for TrashRow {
    type Init = TrashRowInit;
    type Input = ();
    type Output = TrashRowOutput;
    type CommandOutput = ();
    type ParentWidget = gtk::ListBox;

    view! {
        #[root]
        gtk::Box {
            set_orientation: gtk::Orientation::Horizontal,
            // Sin spacing: los huecos entre columnas son spacers de ancho
            // fijo, igual que entry_row.rs (calzan con la cabecera).
            set_spacing: 0,
            // Mismo padding por CSS que las filas normales (.entry-row-cell
            // en main.rs) — "algo de espacio a los lados" dentro de la fila
            // y alto idéntico al resto de la app.
            add_css_class: "entry-row-cell",
            set_widget_name: &self.entry.name,

            // Selección a mano — ver handle_trash_click.
            add_controller = gtk::GestureClick {
                set_button: 1,
                set_propagation_phase: gtk::PropagationPhase::Capture,
                connect_pressed[sender] => move |gesture, _, x, y| {
                    let Some(widget) = gesture.widget() else { return };
                    // Un clic sobre el botón Restaurar es del botón: reclamar la
                    // secuencia acá (fase Capture, antes que él) lo dejaba sin clic.
                    if widget.pick(x, y, gtk::PickFlags::DEFAULT).is_some_and(|w| w.ancestor(gtk::Button::static_type()).is_some() || w.is::<gtk::Button>()) {
                        return;
                    }
                    let modifiers = gesture.current_event_state();
                    let ctrl = modifiers.contains(gtk::gdk::ModifierType::CONTROL_MASK);
                    let shift = modifiers.contains(gtk::gdk::ModifierType::SHIFT_MASK);
                    if handle_trash_click(&widget, ctrl, shift) {
                        gesture.set_state(gtk::EventSequenceState::Claimed);
                        let _ = sender.output(TrashRowOutput::SelectionChanged);
                    }
                },
            },

            gtk::Image {
                set_from_file: self.entry.icon_path.as_deref(),
                set_pixel_size: 20,
                set_valign: gtk::Align::Center,
            },

            gtk::Box { set_width_request: 10 },

            gtk::Box {
                set_orientation: gtk::Orientation::Vertical,
                set_hexpand: true,
                set_valign: gtk::Align::Center,

                gtk::Label {
                    set_label: &self.entry.name,
                    set_halign: gtk::Align::Start,
                    set_ellipsize: gtk::pango::EllipsizeMode::End,
                    set_tooltip_text: Some(&self.entry.name),
                },
                gtk::Label {
                    set_label: &format!("Estaba en: {}", self.entry.original_path),
                    set_halign: gtk::Align::Start,
                    set_ellipsize: gtk::pango::EllipsizeMode::Middle,
                    set_tooltip_text: Some(&format!("{}, estaba en: {}", self.entry.name, self.entry.original_path)),
                    add_css_class: "dim-label",
                    add_css_class: "caption",
                },
            },

            gtk::Box { set_width_request: 6, set_visible: self.columns.0 },
            gtk::Label {
                set_label: &self.deleted_str,
                set_xalign: 0.0,
                set_visible: self.columns.0,
                set_ellipsize: gtk::pango::EllipsizeMode::End,
                set_max_width_chars: 1,
                set_width_request: self.column_widths.get().0,
                add_css_class: "dim-label",
                add_css_class: "tabular-data",
            },

            gtk::Box { set_width_request: 6, set_visible: self.columns.1 },
            gtk::Label {
                set_label: &self.kind_str,
                set_xalign: 0.0,
                set_visible: self.columns.1,
                set_ellipsize: gtk::pango::EllipsizeMode::End,
                set_max_width_chars: 1,
                set_width_request: self.column_widths.get().1,
                add_css_class: "dim-label",
                add_css_class: "tabular-data",
            },

            gtk::Box { set_width_request: 6 },
            gtk::Label {
                set_label: &self.size_str,
                set_xalign: 1.0,
                set_ellipsize: gtk::pango::EllipsizeMode::End,
                set_max_width_chars: 1,
                set_width_request: self.column_widths.get().2,
                add_css_class: "dim-label",
                add_css_class: "tabular-data",
            },

            gtk::Box { set_width_request: 6 },
            gtk::Button {
                set_icon_name: "edit-undo",
                set_tooltip_text: Some(crate::i18n::tr("Restaurar")),
                set_valign: gtk::Align::Center,
                set_width_request: RESTORE_WIDTH,
                add_css_class: "flat",
                connect_clicked[sender, entry = self.entry.clone()] => move |_| {
                    let _ = sender.output(TrashRowOutput::Restore(entry.clone()));
                }
            },
        }
    }

    fn init_model(init: Self::Init, _index: &DynamicIndex, _sender: FactorySender<Self>) -> Self {
        let TrashRowInit { entry, column_widths, columns } = init;
        // deleted_at es unix en SEGUNDOS (especificación de la papelera
        // freedesktop) — format_modified espera milisegundos como el resto
        // de las fechas de la app.
        let deleted_str = format_modified(entry.deleted_at * 1000);
        let kind_str = if entry.is_dir {
            "Carpeta".to_string()
        } else {
            std::path::Path::new(&entry.name)
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| format!("Archivo {}", e.to_uppercase()))
                .unwrap_or_else(|| "Archivo".to_string())
        };
        let size_str = if entry.is_dir { "-".to_string() } else { human_size(entry.size) };
        Self { entry, column_widths, columns, deleted_str, kind_str, size_str }
    }
}
