// Misma idea que entry_row.rs pero para la vista de grilla (Gtk::FlowBox
// en vez de Gtk::ListBox): ícono grande arriba, nombre centrado abajo. La
// activación (doble clic) y el clic derecho se manejan en el FlowBox del
// padre (main.rs), igual que ya se hace para la lista — mismo patrón,
// mismo motivo (mapear posición → índice → EntryMeta desde afuera).
use crate::entry_row::EntryInit;
use explorador_core::fs_ops::EntryMeta;
use gtk::prelude::*;
use relm4::factory::{DynamicIndex, FactoryComponent, FactorySender};
use relm4::prelude::*;
use std::cell::Cell;
use std::rc::Rc;

pub struct GridEntryRow {
    pub entry: EntryMeta,
    icon_file: Option<String>,
    secondary_count: usize,
    icon_size: i32,
    // Ver el mismo campo/comentario en entry_row.rs ("clic vs arrastre
    // sobre una selección múltiple").
    press_pos: Rc<Cell<Option<(f64, f64)>>>,
    cut: bool,
}

/// Igual que su equivalente en entry_row.rs (mismo motivo, mismo truco de
/// guardar la ruta en `widget_name`) pero para FlowBox/FlowBoxChild en vez
/// de ListBox/ListBoxRow — hacía FALTA esta versión: bug real reportado
/// "el arrastrar de archivos no funciona en lo absoluto" resultó ser que
/// la vista de GRILLA nunca tuvo ningún DragSource, ni siquiera para un
/// solo archivo — dragear desde ahí no hacía NADA pase lo que pase del
/// otro lado (barra lateral, otra carpeta, pantalla dividida...).
fn selected_paths_if_multi(child_box: &gtk::Widget) -> Option<String> {
    let child = child_box.parent()?; // GtkFlowBoxChild que relm4 arma solo alrededor de este Box
    let flow = child.parent()?.downcast::<gtk::FlowBox>().ok()?;
    let selected = flow.selected_children();
    if selected.len() < 2 {
        return None;
    }
    let my_name = child_box.widget_name();
    let is_mine_selected = selected.iter().any(|c| c.child().map(|w| w.widget_name() == my_name).unwrap_or(false));
    if !is_mine_selected {
        return None;
    }
    let paths: Vec<String> = selected.iter().filter_map(|c| c.child().map(|w| w.widget_name().to_string())).collect();
    Some(paths.join("\n"))
}

/// Mismo motivo que EntryRowOutput en entry_row.rs.
#[derive(Debug)]
pub enum GridEntryRowOutput {
    Refresh,
}

fn fallback_icon_file(is_dir: bool) -> Option<String> {
    let display = gtk::gdk::Display::default()?;
    let theme = gtk::IconTheme::for_display(&display);
    let name = if is_dir { "folder" } else { "text-x-generic" };
    // 128, no 48 — mismo motivo que en fs_ops::build_entry: la grilla
    // llega hasta 128px con Ctrl+rueda, y pedir un tamaño chico de acá
    // se ve pixelado al agrandar.
    let paintable = theme.lookup_icon(name, &[], 128, 1, gtk::TextDirection::None, gtk::IconLookupFlags::empty());
    paintable.file()?.path().map(|p| p.to_string_lossy().to_string())
}

#[relm4::factory(pub)]
impl FactoryComponent for GridEntryRow {
    type Init = EntryInit;
    type Input = ();
    type Output = GridEntryRowOutput;
    type CommandOutput = ();
    type ParentWidget = gtk::FlowBox;

    view! {
        #[root]
        gtk::Box {
            set_orientation: gtk::Orientation::Vertical,
            set_spacing: 4,
            set_margin_all: 8,
            set_width_request: (self.icon_size + 48).max(96),
            set_tooltip_text: self.entry.note.as_deref(),
            // Atenuado si está marcado para "Cortar" — ver el mismo
            // comentario en entry_row.rs.
            set_opacity: if self.cut { 0.45 } else { 1.0 },
            // Mismo truco que entry_row.rs: guardar la ruta acá permite
            // reconstruir "qué está seleccionado" en selected_paths_if_multi
            // sin tener que preguntarle nada al modelo de relm4.
            set_widget_name: &self.entry.path,

            add_controller = gtk::DragSource {
                // Ver el mismo comentario en entry_row.rs — explícito
                // para que cualquier destino que solo acepte MOVE
                // (todos, acá) no rechace el drop en silencio.
                set_actions: gtk::gdk::DragAction::MOVE,
                connect_prepare[path = self.entry.path.clone()] => move |src, _, _| {
                    let payload = src
                        .widget()
                        .and_then(|w| selected_paths_if_multi(&w))
                        .unwrap_or_else(|| path.clone());
                    Some(gtk::gdk::ContentProvider::for_value(&payload.to_value()))
                },
                // Ícono de arrastre = una copia visual EXACTA de este
                // mismo ítem tal cual se ve ahora (ícono real + texto, ya
                // al tamaño de zoom actual) — pedido real: "quiero que sea
                // una copia exacta visualmente del archivo en el estado
                // actual". gtk::WidgetPaintable pinta el widget vivo tal
                // cual está, no hace falta armar nada a mano.
                connect_drag_begin => move |src, _drag| {
                    let Some(widget) = src.widget() else { return };
                    let paintable = gtk::WidgetPaintable::new(Some(&widget));
                    src.set_icon(Some(&paintable), widget.width() / 2, widget.height() / 2);
                },
            },

            // Soltar un archivo arrastrado ENCIMA de este ítem lo mueve
            // adentro, si es una carpeta — ver el mismo DropTarget en
            // entry_row.rs.
            add_controller = gtk::DropTarget {
                set_actions: gtk::gdk::DragAction::MOVE,
                // Ver el comentario grande en entry_row.rs — sin tipos
                // declarados, esta fila ni siquiera es candidata al
                // resaltado nativo de GTK si no es carpeta.
                set_types: if self.entry.is_dir { &[gtk::glib::types::Type::STRING] } else { &[] },
                // Ver el comentario grande en entry_row.rs — .drop-ok
                // (blanco fijo) se prende en el padre (GtkFlowBoxChild,
                // la "caja" entera), no en la Box de adentro.
                connect_enter => move |target, _, _| {
                    if let Some(child) = target.widget().and_then(|w| w.parent()) {
                        child.add_css_class("drop-ok");
                    }
                    gtk::gdk::DragAction::MOVE
                },
                connect_leave => move |target| {
                    if let Some(child) = target.widget().and_then(|w| w.parent()) {
                        child.remove_css_class("drop-ok");
                    }
                },
                connect_drop[sender, is_dir = self.entry.is_dir, dest = self.entry.path.clone()] => move |target, value, _, _| {
                    if let Some(child) = target.widget().and_then(|w| w.parent()) {
                        child.remove_css_class("drop-ok");
                    }
                    if !is_dir {
                        return false;
                    }
                    let Ok(dragged) = value.get::<String>() else { return false };
                    let paths: Vec<String> = dragged.split('\n').map(str::to_string).collect();
                    if paths.iter().any(|p| p == &dest) {
                        return false;
                    }
                    if explorador_core::fs_ops::move_paths(paths, dest.clone()).is_ok() {
                        let _ = sender.output(GridEntryRowOutput::Refresh);
                        true
                    } else {
                        false
                    }
                }
            },

            // Ver el mismo controlador/comentario grande en entry_row.rs
            // ("clic vs arrastre sobre una selección múltiple") — mismo
            // bug, mismo motivo, versión FlowBox/FlowBoxChild.
            add_controller = gtk::GestureClick {
                set_button: 1,
                set_propagation_phase: gtk::PropagationPhase::Capture,
                connect_pressed[press_pos = self.press_pos.clone()] => move |gesture, _, x, y| {
                    let Some(widget) = gesture.widget() else { return };
                    let Some(child) = widget.parent().and_then(|p| p.downcast::<gtk::FlowBoxChild>().ok()) else { return };
                    let Some(flow) = child.parent().and_then(|p| p.downcast::<gtk::FlowBox>().ok()) else { return };
                    let modifiers = gesture.current_event_state();
                    let plain = !modifiers.contains(gtk::gdk::ModifierType::CONTROL_MASK) && !modifiers.contains(gtk::gdk::ModifierType::SHIFT_MASK);
                    if plain && child.is_selected() && flow.selected_children().len() > 1 {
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
                        return;
                    }
                    let Some(widget) = gesture.widget() else { return };
                    let Some(child) = widget.parent().and_then(|p| p.downcast::<gtk::FlowBoxChild>().ok()) else { return };
                    let Some(flow) = child.parent().and_then(|p| p.downcast::<gtk::FlowBox>().ok()) else { return };
                    flow.unselect_all();
                    flow.select_child(&child);
                },
            },

            gtk::Overlay {
                set_halign: gtk::Align::Center,
                #[wrap(Some)]
                set_child = &gtk::Image {
                    set_pixel_size: self.icon_size,
                    set_from_file: self.icon_file.as_deref(),
                },
                add_overlay = &gtk::Label {
                    set_label: &self.secondary_count.to_string(),
                    set_visible: self.secondary_count > 0,
                    set_halign: gtk::Align::End,
                    set_valign: gtk::Align::End,
                    add_css_class: "relation-badge",
                },
            },

            gtk::Label {
                set_label: &self.entry.name,
                set_ellipsize: gtk::pango::EllipsizeMode::End,
                set_max_width_chars: 14,
                set_lines: 2,
                set_wrap: true,
                set_justify: gtk::Justification::Center,
            },
        }
    }

    fn init_model(init: Self::Init, _index: &DynamicIndex, _sender: FactorySender<Self>) -> Self {
        let EntryInit { entry, secondary_count, icon_size, cut, .. } = init;
        let icon_file = entry.icon_path.clone().or_else(|| fallback_icon_file(entry.is_dir));
        Self { entry, icon_file, secondary_count, icon_size, press_pos: Rc::new(Cell::new(None)), cut }
    }
}
