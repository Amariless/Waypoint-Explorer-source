// Lista de datos "etiqueta  valor" (Propiedades, panel de información, vista previa). Es un solo
// texto de solo lectura: se puede arrastrar para elegir varios renglones, el cursor de texto
// aparece solamente encima de las letras y un valor largo (una nota, una ruta) se parte en varios
// renglones sin ensanchar la ventana.
use gtk::pango;
use gtk::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;

/// Aire entre la columna de etiquetas y la de valores.
const GAP: i32 = 14;

#[derive(Clone)]
pub struct Fields {
    /// Lo que se pone en la ventana.
    pub root: gtk::ScrolledWindow,
    view: gtk::TextView,
    rows: Rc<RefCell<Vec<(String, String)>>>,
}

impl Fields {
    pub fn new() -> Self {
        let view = plain_view();
        Self { root: shrinkable(&view), view, rows: Rc::default() }
    }

    pub fn with_rows(rows: &[(String, String)]) -> Self {
        let f = Self::new();
        f.set(rows.to_vec());
        f
    }

    /// Reemplaza todos los renglones. Las etiquetas llegan en español y se traducen acá.
    pub fn set(&self, rows: Vec<(String, String)>) {
        *self.rows.borrow_mut() = rows;
        self.render();
    }

    /// Agrega renglones al final (datos que se calculan después).
    pub fn extend(&self, rows: Vec<(String, String)>) {
        if rows.is_empty() {
            return;
        }
        self.rows.borrow_mut().extend(rows);
        self.render();
    }

    /// Cambia el valor de un renglón ya puesto.
    pub fn update(&self, label: &str, value: &str) {
        let mut changed = false;
        for row in self.rows.borrow_mut().iter_mut() {
            if row.0 == label && row.1 != value {
                row.1 = value.to_string();
                changed = true;
            }
        }
        if changed {
            self.render();
        }
    }

    fn render(&self) {
        let rows = self.rows.borrow();
        let labels: Vec<String> = rows.iter().map(|(k, _)| crate::i18n::tr_dyn(k)).collect();
        // La columna de valores arranca después de la etiqueta más ancha.
        let widest = labels.iter().map(|l| self.view.create_pango_layout(Some(l)).pixel_size().0).max().unwrap_or(0);
        let column = widest + GAP;
        let mut tabs = pango::TabArray::new(1, true);
        tabs.set_tab(0, pango::TabAlign::Left, column);
        self.view.set_tabs(&tabs);
        // Sangría francesa: lo que no entra sigue alineado con la columna de valores.
        self.view.set_indent(-column);
        let buffer = self.view.buffer();
        buffer.set_text("");
        let table = buffer.tag_table();
        let dim = table.lookup("dim").unwrap_or_else(|| {
            let tag = gtk::TextTag::builder().name("dim").build();
            table.add(&tag);
            tag
        });
        // Gris legible en los dos temas.
        let dark = gtk::Settings::default().is_some_and(|s| s.is_gtk_application_prefer_dark_theme());
        dim.set_foreground(Some(if dark { "#9aa1ab" } else { "#565d66" }));
        let mut end = buffer.end_iter();
        for (i, (label, (_, value))) in labels.iter().zip(rows.iter()).enumerate() {
            if i > 0 {
                buffer.insert(&mut end, "\n");
            }
            buffer.insert_with_tags(&mut end, label, &[&dim]);
            // Un valor con varios renglones sigue en la misma columna.
            let value = value.trim_end().replace('\r', "").replace('\n', "\n\t");
            buffer.insert(&mut end, &format!("\t{value}"));
        }
    }
}

/// Texto suelto con el mismo comportamiento (una nota, un nombre largo).
pub fn text_block(text: &str) -> gtk::ScrolledWindow {
    let view = plain_view();
    view.buffer().set_text(text);
    shrinkable(&view)
}

fn plain_view() -> gtk::TextView {
    let view = gtk::TextView::new();
    view.set_editable(false);
    view.set_cursor_visible(false);
    view.set_accepts_tab(false);
    view.set_wrap_mode(gtk::WrapMode::WordChar);
    view.set_pixels_below_lines(5);
    view.add_css_class("field-list");
    text_cursor_over_text_only(&view);
    view
}

/// Envoltura que deja achicar el texto: sin ella, un texto largo le impone su ancho a la ventana.
/// El alto sigue al contenido.
fn shrinkable(view: &gtk::TextView) -> gtk::ScrolledWindow {
    let scroll = gtk::ScrolledWindow::new();
    // 'Automatic' y no 'Never' ni 'External': con esas GTK le exige al contenedor el ancho y el
    // alto que el texto informa antes de saber cuánto lugar tiene. Las barras no llegan a verse.
    scroll.set_policy(gtk::PolicyType::Automatic, gtk::PolicyType::Automatic);
    scroll.set_hexpand(true);
    scroll.add_css_class("field-scroll");
    scroll.set_child(Some(view));
    follow_text_height(view, &scroll, 0, i32::MAX);
    // La rueda tiene que mover la ventana que contiene a esta lista, no a la lista.
    let mut controllers = Vec::new();
    let list = scroll.observe_controllers();
    for i in 0..list.n_items() {
        if let Some(c) = list.item(i).and_downcast::<gtk::EventControllerScroll>() {
            controllers.push(c);
        }
    }
    for c in controllers {
        c.set_propagation_phase(gtk::PropagationPhase::None);
    }
    scroll
}

/// El alto de `scroll` sigue al del texto de `view` (entre `min` y `max`), medido ya acomodado
/// al ancho real.
pub fn follow_text_height(view: &gtk::TextView, scroll: &gtk::ScrolledWindow, min: i32, max: i32) {
    scroll.set_min_content_height(min);
    let (view, weak) = (view.downgrade(), scroll.downgrade());
    // Se avisa cada vez que cambia el contenido o el espacio disponible.
    scroll.vadjustment().connect_changed(move |_| {
        let (view, weak) = (view.clone(), weak.clone());
        gtk::glib::idle_add_local_once(move || {
            let (Some(view), Some(scroll)) = (view.upgrade(), weak.upgrade()) else { return };
            if view.width() <= 0 {
                return;
            }
            let last = view.iter_location(&view.buffer().end_iter());
            let height = last.y() + last.height() + view.top_margin() + view.bottom_margin() + view.pixels_below_lines();
            let height = height.clamp(min, max);
            if scroll.min_content_height() != height {
                scroll.set_min_content_height(height);
            }
        });
    });
}

/// El cursor de texto solo encima de las letras; en el espacio vacío, la flecha.
pub fn text_cursor_over_text_only(view: &gtk::TextView) {
    let motion = gtk::EventControllerMotion::new();
    let weak = view.downgrade();
    motion.connect_motion(move |_, x, y| {
        let Some(view) = weak.upgrade() else { return };
        let (bx, by) = view.window_to_buffer_coords(gtk::TextWindowType::Widget, x as i32, y as i32);
        view.set_cursor_from_name(Some(if view.iter_at_location(bx, by).is_some() { "text" } else { "default" }));
    });
    view.add_controller(motion);
}
