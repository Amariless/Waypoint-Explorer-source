// Panel de información (F11): a la derecha de la lista, muestra una vista previa y los datos del
// elemento seleccionado (o un resumen si son varios). Lo pesado (miniatura de PDF, portada, ffprobe)
// va en hilos; `generation` descarta resultados de una selección anterior.
use crate::fields::{text_block, Fields};
use crate::format::{format_ts, human_size};
use crate::preview_dialog::spawn_then;
use gtk::prelude::*;
use relm4::RelmWidgetExt;
use std::cell::Cell;
use std::rc::Rc;
use waypoint_core::fs_ops::EntryMeta;

pub struct InfoPanel {
    pub root: gtk::Box,
    body: gtk::Box,
    generation: Rc<Cell<u64>>,
    on_preview: Rc<dyn Fn()>,
}

fn dim(text: &str) -> gtk::Label {
    let l = gtk::Label::new(Some(text));
    l.add_css_class("dim-label");
    l.set_wrap(true);
    l.set_xalign(0.0);
    l
}

impl InfoPanel {
    pub fn new(on_preview: impl Fn() + 'static) -> Self {
        let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
        root.add_css_class("info-panel");
        root.set_width_request(300);
        // Ancho fijo: lo de adentro se estira, pero el panel no le quita lugar a la lista según qué se elija.
        root.set_hexpand(false);
        let title = gtk::Label::new(Some(crate::i18n::tr("Información")));
        title.add_css_class("heading");
        title.set_xalign(0.0);
        title.set_margin_all(10);
        root.append(&title);
        let scroll = gtk::ScrolledWindow::new();
        scroll.set_vexpand(true);
        scroll.set_hscrollbar_policy(gtk::PolicyType::Never);
        let body = gtk::Box::new(gtk::Orientation::Vertical, 10);
        body.set_margin_start(12);
        body.set_margin_end(12);
        body.set_margin_bottom(12);
        scroll.set_child(Some(&body));
        root.append(&scroll);
        Self { root, body, generation: Rc::new(Cell::new(0)), on_preview: Rc::new(on_preview) }
    }

    fn clear(&self) {
        while let Some(c) = self.body.first_child() {
            self.body.remove(&c);
        }
    }

    pub fn show(&self, entries: &[EntryMeta], folder: &str) {
        self.clear();
        self.generation.set(self.generation.get() + 1);
        let gen = self.generation.get();
        match entries {
            [] => {
                let name = std::path::Path::new(folder).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| folder.to_string());
                let l = gtk::Label::new(Some(&name));
                l.add_css_class("title-4");
                l.set_xalign(0.0);
                l.set_wrap(true);
                self.body.append(&l);
                self.body.append(&dim(crate::i18n::tr("Elige un archivo para ver su información.")));
            }
            [one] => self.show_one(one, gen),
            many => {
                let l = gtk::Label::new(Some(&crate::i18n::trf("{} elementos seleccionados", &[&many.len().to_string()])));
                l.add_css_class("title-4");
                l.set_xalign(0.0);
                self.body.append(&l);
                let files = many.iter().filter(|e| !e.is_dir).count();
                let total: u64 = many.iter().filter(|e| !e.is_dir).map(|e| e.size).sum();
                let rows = vec![
                    ("Archivos".to_string(), files.to_string()),
                    ("Carpetas".to_string(), (many.len() - files).to_string()),
                    ("Tamaño".to_string(), human_size(total)),
                ];
                self.body.append(&Fields::with_rows(&rows).root);
            }
        }
    }

    fn show_one(&self, e: &EntryMeta, gen: u64) {
        // Vista previa chica (se completa en un hilo cuando hace falta trabajo).
        let preview = gtk::Picture::new();
        preview.set_can_shrink(true);
        // Un ícono del tema no se agranda (se vería borroso); las vistas previas reales sí.
        preview.set_content_fit(gtk::ContentFit::ScaleDown);
        preview.set_size_request(-1, 170);
        let icon_fallback = |p: &gtk::Picture, e: &EntryMeta| {
            if let Some(path) = &e.icon_path {
                // La copia chica, si ya está: es derecha aunque la foto esté marcada como girada.
                p.set_filename(Some(waypoint_core::icon_resolve::cached_cover_thumbnail(path).as_ref().unwrap_or(path)));
            }
        };
        icon_fallback(&preview, e);
        self.body.append(&preview);

        let mime = e.mime.clone().unwrap_or_default();
        let ext = e.extension.clone().unwrap_or_default().to_lowercase();
        let (gen_cell, path) = (self.generation.clone(), e.path.clone());
        if !e.is_dir {
            if mime.starts_with("image/") {
                let ext2 = ext.clone();
                spawn_then(
                    move || {
                        if waypoint_core::icon_resolve::is_tool_image_extension(&ext2) || matches!(ext2.as_str(), "ico" | "gif") {
                            waypoint_core::icon_resolve::generate_tool_preview(&path).unwrap_or(path)
                        } else {
                            waypoint_core::icon_resolve::generate_upright_preview(&path).unwrap_or(path)
                        }
                    },
                    {
                        let preview = preview.clone();
                        move |p| {
                            if gen_cell.get() == gen {
                                { preview.set_content_fit(gtk::ContentFit::Contain); preview.set_filename(Some(&p)); }
                            }
                        }
                    },
                );
            } else if mime == "application/pdf" || ext == "pdf" {
                spawn_then(move || waypoint_core::preview_docs::render_pdf_page(&path, 1, 520).ok(), {
                    let preview = preview.clone();
                    move |p| {
                        if let (Some(p), true) = (p, gen_cell.get() == gen) {
                            { preview.set_content_fit(gtk::ContentFit::Contain); preview.set_filename(Some(&p)); }
                        }
                    }
                });
            } else if mime.starts_with("audio/") {
                spawn_then(move || waypoint_core::audio_cover::get_audio_cover_bytes(path), {
                    let preview = preview.clone();
                    move |bytes| {
                        if let (Some(b), true) = (bytes, gen_cell.get() == gen) {
                            if let Ok(t) = gtk::gdk::Texture::from_bytes(&gtk::glib::Bytes::from_owned(b)) {
                                { preview.set_content_fit(gtk::ContentFit::Contain); preview.set_paintable(Some(&t)); }
                            }
                        }
                    }
                });
            }
        }

        let name = gtk::Label::new(Some(&e.name.replace(['\n', '\r'], " ")));
        name.add_css_class("info-name");
        name.set_halign(gtk::Align::Start);
        name.set_xalign(0.0);
        name.set_wrap(true);
        name.set_wrap_mode(gtk::pango::WrapMode::WordChar);
        name.set_max_width_chars(24);
        name.set_selectable(true);
        name.set_focusable(false);
        self.body.append(&name);

        let mut rows: Vec<(String, String)> = Vec::new();
        rows.push(("Tipo".into(), if e.is_dir || mime.is_empty() { if e.is_dir { crate::entry_row::kind_description(e) } else { ext.to_uppercase() } } else { crate::entry_row::kind_description(e) }));
        if !e.is_dir {
            rows.push(("Tamaño".into(), human_size(e.size)));
        }
        rows.push(("Modificado".into(), format_ts(e.modified)));
        let parent = std::path::Path::new(&e.path).parent().map(|p| p.to_string_lossy().to_string()).unwrap_or_default();
        rows.push(("Ubicación".into(), parent));
        let fields = Fields::with_rows(&rows);
        self.body.append(&fields.root);

        // Datos técnicos (ffprobe, exiv2, pdfinfo): en un hilo.
        if !e.is_dir {
            let (path, mime2, gen_cell) = (e.path.clone(), mime.clone(), self.generation.clone());
            spawn_then(move || waypoint_core::file_details::get_extra_details(&path, &mime2), move |extra| {
                if gen_cell.get() == gen {
                    fields.extend(extra);
                }
            });
        }

        if let Some(note) = &e.note {
            if !note.trim().is_empty() {
                let card = gtk::Box::new(gtk::Orientation::Vertical, 4);
                card.add_css_class("note-box");
                let h = gtk::Label::new(Some(crate::i18n::tr("Nota")));
                h.add_css_class("note-title");
                h.set_halign(gtk::Align::Start);
                card.append(&h);
                card.append(&text_block(note.trim_end()));
                self.body.append(&card);
            }
        }

        if !e.is_dir {
            let btn = gtk::Button::with_label(crate::i18n::tr("Vista previa"));
            btn.add_css_class("flat");
            btn.set_halign(gtk::Align::Start);
            let cb = self.on_preview.clone();
            btn.connect_clicked(move |_| cb());
            self.body.append(&btn);
        }
    }
}
