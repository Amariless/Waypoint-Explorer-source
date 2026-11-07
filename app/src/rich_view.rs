// Dibuja un documento con formato (waypoint_core::richdoc) y código resaltado
// (waypoint_core::highlight) en un TextView de solo lectura. Los documentos de oficina se
// ven como una hoja blanca de texto oscuro (legible igual con tema claro u oscuro); markdown,
// csv y rtf siguen los colores del tema. Las tablas son cuadrículas incrustadas en el texto.
use gtk::prelude::*;
use std::collections::HashMap;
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
    // Ancho mínimo por columna (en caracteres), para que el texto no se parta letra por letra.
    let widths: Vec<i32> = (0..ncols).map(|ci| rows.iter().filter_map(|r| r.get(ci)).map(|c| c.lines().map(|l| l.chars().count()).max().unwrap_or(0)).max().unwrap_or(0).clamp(2, 34) as i32 + 2).collect();
    for (ri, row) in rows.iter().enumerate() {
        for ci in 0..ncols {
            let text = row.get(ci).map(|s| s.as_str()).unwrap_or("");
            let l = gtk::Label::new(Some(text));
            l.set_width_chars(widths[ci]);
            l.set_xalign(0.0);
            l.set_wrap(true);
            l.set_wrap_mode(gtk::pango::WrapMode::WordChar);
            l.set_max_width_chars(34);
            l.set_selectable(true);
            l.add_css_class("doc-cell");
            if header && ri == 0 {
                l.add_css_class("doc-cell-head");
            }
            grid.attach(&l, ci as i32, ri as i32, 1, 1);
        }
    }
    grid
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
