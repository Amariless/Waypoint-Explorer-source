// Dibuja un documento con formato (waypoint_core::richdoc) y código resaltado
// (waypoint_core::highlight) en un TextView de solo lectura. Los documentos de oficina se
// ven como una hoja blanca de texto oscuro (legible igual con tema claro u oscuro); markdown,
// csv y rtf siguen los colores del tema. Las tablas son cuadrículas incrustadas en el texto.
use gtk::prelude::*;
use std::collections::HashMap;
use std::rc::Rc;
use waypoint_core::highlight::Highlighted;
use waypoint_core::richdoc::{Align, Block, Para, RichDoc, Run};

const BASE_PT: f32 = 11.0;
const HEADING_SCALE: [f64; 6] = [1.9, 1.55, 1.3, 1.15, 1.05, 1.0];

fn rgba(c: (u8, u8, u8)) -> gtk::gdk::RGBA {
    gtk::gdk::RGBA::new(c.0 as f32 / 255.0, c.1 as f32 / 255.0, c.2 as f32 / 255.0, 1.0)
}

fn text_view(paper: Option<&str>) -> (gtk::ScrolledWindow, gtk::TextView) {
    let scroller = gtk::ScrolledWindow::new();
    scroller.set_vexpand(true);
    scroller.set_hexpand(true);
    let view = gtk::TextView::new();
    view.set_editable(false);
    view.set_cursor_visible(false);
    view.set_top_margin(10);
    view.set_bottom_margin(10);
    view.set_left_margin(14);
    view.set_right_margin(14);
    if let Some(class) = paper {
        view.add_css_class(class);
    }
    crate::fields::text_cursor_over_text_only(&view);
    scroller.set_child(Some(&view));
    (scroller, view)
}

/// Código con colores según el lenguaje.
pub fn code_view(h: &Highlighted, dark: bool) -> gtk::ScrolledWindow {
    let (scroller, view) = text_view(Some(if dark { "code-dark" } else { "code-light" }));
    view.set_monospace(true);
    view.set_wrap_mode(gtk::WrapMode::None);
    let buf = view.buffer();
    let mut tags: HashMap<(u8, u8, u8, bool, bool, bool), gtk::TextTag> = HashMap::new();
    for s in &h.spans {
        let key = (s.fg.0, s.fg.1, s.fg.2, s.bold, s.italic, s.underline);
        let tag = tags.entry(key).or_insert_with(|| {
            let t = gtk::TextTag::new(None);
            t.set_foreground_rgba(Some(&rgba(s.fg)));
            if s.bold {
                t.set_weight(700);
            }
            if s.italic {
                t.set_style(gtk::pango::Style::Italic);
            }
            if s.underline {
                t.set_underline(gtk::pango::Underline::Single);
            }
            buf.tag_table().add(&t);
            t
        });
        let mut end = buf.end_iter();
        buf.insert_with_tags(&mut end, &s.text, &[tag]);
    }
    scroller
}

struct Tags {
    cache: HashMap<String, gtk::TextTag>,
    buf: gtk::TextBuffer,
}

impl Tags {
    fn get(&mut self, key: String, make: impl FnOnce(&gtk::TextTag)) -> gtk::TextTag {
        self.cache
            .entry(key)
            .or_insert_with(|| {
                let t = gtk::TextTag::new(None);
                make(&t);
                self.buf.tag_table().add(&t);
                t
            })
            .clone()
    }
}

fn run_tag(tags: &mut Tags, r: &Run, heading: u8, paper: bool) -> Option<gtk::TextTag> {
    let h = heading > 0;
    let size = if h { None } else { r.size };
    if !(r.bold || r.italic || r.underline || r.strike || r.code || r.link || size.is_some() || r.color.is_some() || h) {
        return None;
    }
    let key = format!("r{}{}{}{}{}{}|{:?}|{:?}|{}", r.bold as u8, r.italic as u8, r.underline as u8, r.strike as u8, r.code as u8, r.link as u8, size, r.color, heading);
    Some(tags.get(key, |t| {
        if r.bold || h {
            t.set_weight(700);
        }
        if r.italic {
            t.set_style(gtk::pango::Style::Italic);
        }
        if r.underline || r.link {
            t.set_underline(gtk::pango::Underline::Single);
        }
        if r.strike {
            t.set_strikethrough(true);
        }
        if r.code {
            t.set_family(Some("monospace"));
            t.set_background_rgba(Some(&gtk::gdk::RGBA::new(0.5, 0.5, 0.5, 0.18)));
        }
        if r.link {
            t.set_foreground_rgba(Some(&rgba(if paper { (0x1a, 0x5f, 0xb4) } else { (0x35, 0x84, 0xe4) })));
        } else if let Some(c) = r.color {
            // El texto casi blanco sobre la hoja blanca no se vería.
            let light = c.0 as u32 + c.1 as u32 + c.2 as u32 > 690;
            if !(paper && light) {
                t.set_foreground_rgba(Some(&rgba(c)));
            }
        }
        if h {
            t.set_scale(HEADING_SCALE[(heading as usize - 1).min(5)]);
        } else if let Some(pt) = size {
            t.set_scale(((pt / BASE_PT) as f64).clamp(0.6, 3.0));
        }
    }))
}

fn para_tag(tags: &mut Tags, p: &Para) -> gtk::TextTag {
    let key = format!("p{}|{:?}|{}|{}|{}", p.heading, p.align, p.list.as_ref().map(|l| l.level as i32).unwrap_or(-1), p.quote as u8, p.code_block as u8);
    tags.get(key, |t| {
        t.set_justification(match p.align {
            Align::Left => gtk::Justification::Left,
            Align::Center => gtk::Justification::Center,
            Align::Right => gtk::Justification::Right,
            Align::Justify => gtk::Justification::Fill,
        });
        t.set_pixels_below_lines(if p.heading > 0 { 6 } else { 4 });
        t.set_pixels_above_lines(if p.heading > 0 { 10 } else { 0 });
        t.set_wrap_mode(gtk::WrapMode::WordChar);
        if let Some(l) = &p.list {
            let base = 18 + l.level as i32 * 22;
            t.set_left_margin(base + 22);
            t.set_indent(-22);
        } else if p.quote {
            t.set_left_margin(22);
            t.set_background_rgba(Some(&gtk::gdk::RGBA::new(0.5, 0.5, 0.5, 0.12)));
        } else if p.code_block {
            t.set_left_margin(10);
            t.set_right_margin(10);
            t.set_family(Some("monospace"));
            t.set_wrap_mode(gtk::WrapMode::None);
            t.set_background_rgba(Some(&gtk::gdk::RGBA::new(0.5, 0.5, 0.5, 0.16)));
        }
    })
}

fn table_widget(rows: &[Vec<String>], header: bool, paper: bool) -> gtk::Grid {
    let grid = gtk::Grid::new();
    grid.add_css_class(if paper { "doc-table-paper" } else { "doc-table" });
    grid.set_halign(gtk::Align::Start);
    let ncols = rows.iter().map(|r| r.len()).max().unwrap_or(0);
    let mut cells = Vec::new();
    // Ancho mínimo por columna (en caracteres), para que el texto no se parta letra por letra.
    let widths: Vec<i32> = (0..ncols).map(|ci| rows.iter().filter_map(|r| r.get(ci)).map(|c| c.lines().map(|l| l.chars().count()).max().unwrap_or(0)).max().unwrap_or(0).clamp(2, 34) as i32 + 2).collect();
    for (ri, row) in rows.iter().enumerate() {
        for (ci, &width) in widths.iter().enumerate() {
            let text = row.get(ci).map(|s| s.as_str()).unwrap_or("");
            let l = gtk::Label::new(Some(text));
            l.set_width_chars(width);
            l.set_xalign(0.0);
            l.set_wrap(true);
            l.set_wrap_mode(gtk::pango::WrapMode::WordChar);
            l.set_max_width_chars(34);
            l.add_css_class("doc-cell");
            if header && ri == 0 {
                l.add_css_class("doc-cell-head");
            }
            grid.attach(&l, ci as i32, ri as i32, 1, 1);
            cells.push(Cell { row: ri, col: ci, label: l, text: text.replace(['\t', '\n', '\r'], " ") });
        }
    }
    select_like_a_spreadsheet(&grid, cells);
    grid
}

struct Cell {
    row: usize,
    col: usize,
    label: gtk::Label,
    text: String,
}

/// (fila, columna) de dos esquinas opuestas.
type CellRange = ((usize, usize), (usize, usize));

/// La celda bajo un punto de la tabla, o la más cercana si el punto cae afuera.
fn cell_near(grid: &gtk::Grid, cells: &[Cell], x: f64, y: f64) -> Option<(usize, usize)> {
    let distance = |c: &Cell| -> Option<f64> {
        let b = c.label.compute_bounds(grid)?;
        let (left, top) = (b.x() as f64, b.y() as f64);
        let dx = (left - x).max(x - (left + b.width() as f64)).max(0.0);
        let dy = (top - y).max(y - (top + b.height() as f64)).max(0.0);
        Some(dx * dx + dy * dy)
    };
    cells.iter().filter_map(|c| Some((distance(c)?, c))).min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, c)| (c.row, c.col))
}

fn paint_range(cells: &[Cell], range: Option<CellRange>) {
    for c in cells {
        let inside = range.is_some_and(|((r1, c1), (r2, c2))| (r1.min(r2)..=r1.max(r2)).contains(&c.row) && (c1.min(c2)..=c1.max(c2)).contains(&c.col));
        if inside {
            c.label.add_css_class("cell-selected");
        } else {
            c.label.remove_css_class("cell-selected");
        }
    }
}

/// El rectángulo elegido como texto separado por tabuladores (se pega en una hoja de cálculo).
fn range_text(cells: &[Cell], range: CellRange) -> String {
    let ((r1, c1), (r2, c2)) = range;
    let mut out = String::new();
    let mut last_row = None;
    for c in cells.iter().filter(|c| (r1.min(r2)..=r1.max(r2)).contains(&c.row) && (c1.min(c2)..=c1.max(c2)).contains(&c.col)) {
        match last_row {
            Some(row) if row == c.row => out.push('\t'),
            Some(_) => out.push('\n'),
            None => {}
        }
        last_row = Some(c.row);
        out.push_str(&c.text);
    }
    out
}

/// Elegir celdas arrastrando (o con Mayús+clic), Ctrl+C copia, Ctrl+A elige todo.
fn select_like_a_spreadsheet(grid: &gtk::Grid, cells: Vec<Cell>) {
    let cells = Rc::new(cells);
    let range: Rc<std::cell::Cell<Option<CellRange>>> = Rc::default();
    grid.set_focusable(true);

    let drag = gtk::GestureDrag::new();
    {
        let (cells, range, weak) = (cells.clone(), range.clone(), grid.downgrade());
        drag.connect_drag_begin(move |gesture, x, y| {
            let Some(grid) = weak.upgrade() else { return };
            // Reclamado: el texto que contiene a la tabla no empieza su propia selección.
            gesture.set_state(gtk::EventSequenceState::Claimed);
            grid.grab_focus();
            let Some(at) = cell_near(&grid, &cells, x, y) else { return };
            let extend = gesture.current_event_state().contains(gtk::gdk::ModifierType::SHIFT_MASK);
            let anchor = range.get().filter(|_| extend).map(|r| r.0).unwrap_or(at);
            range.set(Some((anchor, at)));
            paint_range(&cells, range.get());
        });
    }
    {
        let (cells, range, weak) = (cells.clone(), range.clone(), grid.downgrade());
        drag.connect_drag_update(move |gesture, dx, dy| {
            let (Some(grid), Some((x, y)), Some((anchor, _))) = (weak.upgrade(), gesture.start_point(), range.get()) else { return };
            let Some(at) = cell_near(&grid, &cells, x + dx, y + dy) else { return };
            range.set(Some((anchor, at)));
            paint_range(&cells, range.get());
        });
    }
    grid.add_controller(drag);

    let keys = gtk::EventControllerKey::new();
    {
        let (cells, range, weak) = (cells.clone(), range.clone(), grid.downgrade());
        keys.connect_key_pressed(move |_, key, _, modifiers| {
            if !modifiers.contains(gtk::gdk::ModifierType::CONTROL_MASK) {
                return gtk::glib::Propagation::Proceed;
            }
            match key {
                gtk::gdk::Key::c | gtk::gdk::Key::C => match (range.get(), weak.upgrade()) {
                    (Some(r), Some(grid)) => grid.clipboard().set_text(&range_text(&cells, r)),
                    _ => return gtk::glib::Propagation::Proceed,
                },
                gtk::gdk::Key::a | gtk::gdk::Key::A => {
                    let last = cells.last().map(|c| (c.row, c.col)).unwrap_or_default();
                    range.set(Some(((0, 0), last)));
                    paint_range(&cells, range.get());
                }
                _ => return gtk::glib::Propagation::Proceed,
            }
            gtk::glib::Propagation::Stop
        });
    }
    grid.add_controller(keys);

    // Al pasar a otra parte, la marca se quita.
    let focus = gtk::EventControllerFocus::new();
    focus.connect_leave(move |_| {
        range.set(None);
        paint_range(&cells, None);
    });
    grid.add_controller(focus);
}

/// Documento con formato. `paper`: hoja blanca (documentos de oficina) o colores del tema.
pub fn doc_view(doc: &RichDoc, paper: bool) -> gtk::Box {
    let (scroller, view) = text_view(Some(if paper { "doc-paper" } else { "doc-theme" }));
    view.set_left_margin(if paper { 36 } else { 18 });
    view.set_right_margin(if paper { 36 } else { 18 });
    view.set_top_margin(if paper { 28 } else { 12 });
    view.set_bottom_margin(if paper { 28 } else { 12 });
    view.set_wrap_mode(gtk::WrapMode::WordChar);
    let buf = view.buffer();
    let mut tags = Tags { cache: HashMap::new(), buf: buf.clone() };
    let mut first = true;
    for block in &doc.blocks {
        match block {
            Block::Para(p) => {
                if !first {
                    let mut e = buf.end_iter();
                    buf.insert(&mut e, "\n");
                }
                first = false;
                let start_off = buf.end_iter().offset();
                if let Some(l) = &p.list {
                    if !l.marker.is_empty() {
                        let mut e = buf.end_iter();
                        buf.insert(&mut e, &format!("{}\t", l.marker));
                    } else {
                        let mut e = buf.end_iter();
                        buf.insert(&mut e, "–\t");
                    }
                }
                for r in &p.runs {
                    let mut e = buf.end_iter();
                    match run_tag(&mut tags, r, p.heading, paper) {
                        Some(t) => buf.insert_with_tags(&mut e, &r.text, &[&t]),
                        None => buf.insert(&mut e, &r.text),
                    }
                }
                let (s, e) = (buf.iter_at_offset(start_off), buf.end_iter());
                buf.apply_tag(&para_tag(&mut tags, p), &s, &e);
            }
            Block::Rule => {
                if !first {
                    let mut e = buf.end_iter();
                    buf.insert(&mut e, "\n");
                }
                first = false;
                let mut e = buf.end_iter();
                let anchor = buf.create_child_anchor(&mut e);
                let sep = gtk::Separator::new(gtk::Orientation::Horizontal);
                sep.set_hexpand(true);
                sep.set_width_request(520);
                view.add_child_at_anchor(&sep, &anchor);
            }
            Block::Table { rows, header } => {
                if !first {
                    let mut e = buf.end_iter();
                    buf.insert(&mut e, "\n");
                }
                first = false;
                let mut e = buf.end_iter();
                let anchor = buf.create_child_anchor(&mut e);
                view.add_child_at_anchor(&table_widget(rows, *header, paper), &anchor);
            }
        }
    }
    if doc.truncated {
        let mut e = buf.end_iter();
        buf.insert(&mut e, &format!("\n\n{}", crate::i18n::tr("… el documento sigue, esto es solo el principio.")));
    }
    let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
    root.set_vexpand(true);
    root.append(&scroller);
    root
}
