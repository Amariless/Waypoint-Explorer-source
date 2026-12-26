// Vista previa rápida (barra espaciadora) — como el Quick Look de
// Finder/la vista previa de Nautilus. Ventana satélite chica, mismo
// criterio que preferences.rs/icon_theme_dialog.rs (construida a mano acá
// en vez de meterla en el árbol gigante de view! de main.rs). Cubre lo
// que se puede mostrar sin decodificar nada pesado: imágenes (GTK ya sabe
// abrir cualquier formato que tenga loader de gdk-pixbuf instalado — no
// hace falta ningún crate de Rust para esto, se le pasa el archivo
// directo), texto plano (primeros ~200KB — un vistazo rápido no necesita
// más, y evita trabar la ventana con un log gigante) y portada de audio
// (reusa audio_cover::get_audio_cover_bytes). Cualquier otro tipo (PDF,
// video, binarios) muestra el ícono grande + nombre — se dice así en vez
// de fingir un panel vacío, mismo criterio que ya usa Propiedades para
// los tipos que no cubre.
use waypoint_core::fs_ops::EntryMeta;
use gtk::prelude::*;
use relm4::RelmWidgetExt;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

const MAX_TEXT_PREVIEW_BYTES: usize = 200_000;

fn is_probably_text(mime: Option<&str>, extension: Option<&str>) -> bool {
    if let Some(m) = mime {
        if m.starts_with("text/") {
            return true;
        }
        if matches!(
            m,
            "application/json" | "application/xml" | "application/javascript" | "application/x-sh" | "application/toml" | "application/x-yaml"
        ) {
            return true;
        }
    }
    match extension {
        Some(ext) => matches!(
            ext,
            "md" | "markdown" | "toml" | "yaml" | "yml" | "json" | "rs" | "py" | "js" | "ts" | "jsx" | "tsx" | "c" | "h" | "cpp" | "hpp"
                | "sh" | "fish" | "conf" | "ini" | "log" | "csv" | "txt" | "xml" | "html" | "css"
        ),
        None => false,
    }
}

use crate::format::human_size;

fn placeholder(entry: &EntryMeta, note: &str) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 10);
    b.set_valign(gtk::Align::Center);
    b.set_vexpand(true);
    let icon_file = entry.icon_path.clone();
    let image = gtk::Image::new();
    image.set_pixel_size(128);
    match icon_file {
        Some(path) => image.set_from_file(Some(path)),
        None => image.set_icon_name(Some(if entry.is_dir { "folder" } else { "text-x-generic" })),
    }
    b.append(&image);
    let label = gtk::Label::new(Some(&crate::i18n::tr_dyn(note)));
    label.add_css_class("dim-label");
    b.append(&label);
    b
}

fn text_view_for(text: &str, monospace: bool) -> gtk::ScrolledWindow {
    let scroller = gtk::ScrolledWindow::new();
    scroller.set_vexpand(true);
    scroller.set_hexpand(true);
    let view = gtk::TextView::new();
    view.set_editable(false);
    view.set_cursor_visible(false);
    view.set_monospace(monospace);
    view.set_wrap_mode(gtk::WrapMode::WordChar);
    view.set_top_margin(4);
    view.set_left_margin(8);
    view.set_right_margin(8);
    view.buffer().set_text(text);
    scroller.set_child(Some(&view));
    scroller
}

type Stopper = Rc<RefCell<Option<Box<dyn Fn()>>>>;
type PageNav = Rc<RefCell<Option<Rc<dyn Fn(i32)>>>>;

const VIDEO_EXTS: &[&str] = &["mp4", "mkv", "webm", "avi", "mov", "m4v", "wmv", "flv", "mpg", "mpeg", "ogv", "ts", "3gp"];
const AUDIO_EXTS: &[&str] = &["mp3", "flac", "ogg", "oga", "opus", "wav", "m4a", "aac", "wma", "aiff", "mka"];

/// Trabajo pesado en un hilo y resultado de vuelta en el hilo de GTK (los widgets no son `Send`).
pub(crate) fn spawn_then<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static, done: impl FnOnce(T) + 'static) {
    let (tx, rx) = std::sync::mpsc::channel::<T>();
    std::thread::spawn(move || {
        let _ = tx.send(work());
    });
    let mut done = Some(done);
    gtk::glib::source::timeout_add_local(std::time::Duration::from_millis(60), move || match rx.try_recv() {
        Ok(v) => {
            if let Some(d) = done.take() {
                d(v);
            }
            gtk::glib::ControlFlow::Break
        }
        Err(std::sync::mpsc::TryRecvError::Empty) => gtk::glib::ControlFlow::Continue,
        Err(_) => gtk::glib::ControlFlow::Break,
    });
}

fn spinner_box(text: &str) -> gtk::Box {
    let loading = gtk::Box::new(gtk::Orientation::Vertical, 8);
    loading.set_valign(gtk::Align::Center);
    loading.set_vexpand(true);
    let spinner = gtk::Spinner::new();
    spinner.set_spinning(true);
    spinner.set_halign(gtk::Align::Center);
    loading.append(&spinner);
    if !text.is_empty() {
        let l = gtk::Label::new(Some(text));
        l.add_css_class("dim-label");
        loading.append(&l);
    }
    loading
}

/// Tabla "Título: valor" con los datos técnicos y etiquetas del archivo.
/// Datos del archivo, centrados bajo la vista previa.
fn info_list(rows: &[(String, String)]) -> gtk::ScrolledWindow {
    let list = crate::fields::Fields::with_rows(rows).root;
    list.set_halign(gtk::Align::Center);
    list.set_width_request(340);
    list
}

/// Visor de páginas de PDF (también para documentos de oficina convertidos con LibreOffice).
fn pdf_viewer(pdf: String, page_nav: &PageNav) -> gtk::Box {
    let root = gtk::Box::new(gtk::Orientation::Vertical, 6);
    root.set_vexpand(true);
    root.set_hexpand(true);
    let pages_total = Rc::new(Cell::new(1u32));
    let page = Rc::new(Cell::new(1u32));
    let picture = gtk::Picture::new();
    picture.set_can_shrink(true);
    picture.set_content_fit(gtk::ContentFit::Contain);
    picture.set_vexpand(true);
    picture.set_hexpand(true);
    let stack = gtk::Overlay::new();
    stack.set_child(Some(&picture));
    let spin = spinner_box("");
    spin.set_halign(gtk::Align::Center);
    stack.add_overlay(&spin);
    root.append(&stack);

    let bar = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    bar.set_halign(gtk::Align::Center);
    let prev = gtk::Button::from_icon_name("go-previous-symbolic");
    prev.set_tooltip_text(Some(crate::i18n::tr("Página anterior")));
    let next = gtk::Button::from_icon_name("go-next-symbolic");
    next.set_tooltip_text(Some(crate::i18n::tr("Página siguiente")));
    let label = gtk::Label::new(None);
    label.add_css_class("tabular-data");
    for b in [&prev, &next] {
        b.add_css_class("flat");
        b.set_focusable(false);
    }
    bar.append(&prev);
    bar.append(&label);
    bar.append(&next);
    root.append(&bar);

    let generation = Rc::new(Cell::new(0u32));
    let show: Rc<dyn Fn()> = {
        let (picture, label, spin, pdf, page, total, generation) = (picture.clone(), label.clone(), spin.clone(), pdf.clone(), page.clone(), pages_total.clone(), generation.clone());
        let (prev, next) = (prev.clone(), next.clone());
        Rc::new(move || {
            let n = page.get();
            label.set_text(&crate::i18n::trf("Página {} de {}", &[&n.to_string(), &total.get().to_string()]));
            prev.set_sensitive(n > 1);
            next.set_sensitive(n < total.get());
            spin.set_visible(true);
            generation.set(generation.get() + 1);
            let my_gen = generation.get();
            let (picture, spin, generation) = (picture.clone(), spin.clone(), generation.clone());
            let pdf = pdf.clone();
            spawn_then(
                move || waypoint_core::preview_docs::render_pdf_page(&pdf, n, 1100),
                move |res| {
                    if generation.get() != my_gen {
                        return;
                    }
                    spin.set_visible(false);
                    if let Ok(png) = res {
                        picture.set_filename(Some(&png));
                    }
                },
            );
        })
    };
    let go: Rc<dyn Fn(i32)> = {
        let (page, total, show) = (page.clone(), pages_total.clone(), show.clone());
        Rc::new(move |delta: i32| {
            let n = (page.get() as i32 + delta).clamp(1, total.get() as i32) as u32;
            if n != page.get() {
                page.set(n);
                show();
            }
        })
    };
    {
        let g1 = go.clone();
        prev.connect_clicked(move |_| g1(-1));
        let g2 = go.clone();
        next.connect_clicked(move |_| g2(1));
    }
    *page_nav.borrow_mut() = Some(go);
    // Cuántas páginas tiene, y la primera.
    {
        let (total, show) = (pages_total.clone(), show.clone());
        let pdf2 = pdf.clone();
        spawn_then(move || waypoint_core::preview_docs::pdf_page_count(&pdf2).unwrap_or(1), move |n| {
            total.set(n.max(1));
            show();
        });
    }
    root
}

fn is_dark(w: &impl IsA<gtk::Widget>) -> bool {
    let c = w.color();
    0.299 * c.red() + 0.587 * c.green() + 0.114 * c.blue() > 0.5
}

fn media_error_label(msg: &str) -> gtk::Label {
    let l = gtk::Label::new(Some(&crate::i18n::trf("No se pudo reproducir: {}", &[msg])));
    l.add_css_class("dim-label");
    l.set_wrap(true);
    l
}

/// Arma el contenido para UNA entrada — separado de `show()` para poder
/// reconstruirlo al navegar con las flechas sin abrir una ventana nueva
/// cada vez (ver `navigate_to` más abajo).
fn build_body(entry: &EntryMeta, stopper: &Stopper, page_nav: &PageNav, win: &gtk::Window) -> gtk::Box {
    let body = gtk::Box::new(gtk::Orientation::Vertical, 8);
    body.set_margin_all(12);

    if entry.is_symlink && !std::path::Path::new(&entry.path).exists() {
        body.append(&placeholder(entry, "El enlace apunta a algo que ya no existe"));
        return body;
    }

    let mime = entry.mime.clone();
    let ext = entry.extension.clone().map(|e| e.to_lowercase());
    let mime_ref = mime.as_deref();
    let ext_ref = ext.as_deref();
    let is_video = !entry.is_dir && (mime_ref.is_some_and(|m| m.starts_with("video/")) || ext_ref.is_some_and(|e| VIDEO_EXTS.contains(&e) && !(e == "ts" && mime_ref.is_some_and(|m| m.starts_with("text/")))));
    let is_audio = !entry.is_dir && !is_video && (mime_ref.is_some_and(|m| m.starts_with("audio/")) || ext_ref.is_some_and(|e| AUDIO_EXTS.contains(&e)));
    let is_pdf = !entry.is_dir && (mime_ref == Some("application/pdf") || ext_ref == Some("pdf"));
    let is_office = !entry.is_dir && waypoint_core::preview_docs::is_office_document(ext_ref);

    if !entry.is_dir && mime_ref.is_some_and(|m| m.starts_with("image/")) {
        // Formatos que GTK no decodifica (AVIF, WebP, SVG, RAW...): se
        // convierte antes con las herramientas del sistema.
        let needs_tool = ext.as_deref().is_some_and(|e| waypoint_core::icon_resolve::is_tool_image_extension(e) || matches!(e, "ico" | "gif"));
        let src_path = if needs_tool {
            waypoint_core::icon_resolve::generate_tool_preview(&entry.path).unwrap_or_else(|_| entry.path.clone())
        } else {
            waypoint_core::icon_resolve::generate_upright_preview(&entry.path).unwrap_or_else(|| entry.path.clone())
        };
        let picture = gtk::Picture::for_filename(&src_path);
        picture.set_can_shrink(true);
        picture.set_content_fit(gtk::ContentFit::Contain);
        picture.set_vexpand(true);
        picture.set_hexpand(true);
        body.append(&picture);
    } else if is_video {
        // Se arma a mano (en vez de gtk::Video): sin la barra que parpadea en pausa al abrir, con
        // un indicador de carga hasta que haya imagen, y un clic sobre el video pausa o reanuda.
        let stream = gtk::MediaFile::for_filename(&entry.path);
        let picture = gtk::Picture::for_paintable(&stream);
        picture.set_can_shrink(true);
        picture.set_content_fit(gtk::ContentFit::Contain);
        picture.set_vexpand(true);
        picture.set_hexpand(true);
        let surface = gtk::Overlay::new();
        surface.set_child(Some(&picture));
        surface.set_vexpand(true);
        surface.set_hexpand(true);
        surface.set_cursor_from_name(Some("pointer"));
        let spin = spinner_box("");
        spin.set_halign(gtk::Align::Center);
        spin.set_can_target(false);
        surface.add_overlay(&spin);
        body.append(&surface);
        let controls = gtk::MediaControls::new(Some(&stream));
        controls.set_visible(false);
        body.append(&controls);
        let click = gtk::GestureClick::new();
        {
            let stream = stream.clone();
            click.connect_released(move |g, _, _, _| {
                g.set_state(gtk::EventSequenceState::Claimed);
                if !stream.is_prepared() {
                    return;
                }
                if stream.is_playing() {
                    stream.pause();
                } else {
                    if stream.is_ended() {
                        stream.seek(0);
                    }
                    stream.play();
                }
            });
        }
        surface.add_controller(click);
        let ready = {
            let (stream, spin, controls, surface) = (stream.clone(), spin.clone(), controls.clone(), surface.clone());
            Rc::new(move || {
                if stream.is_prepared() && !controls.is_visible() {
                    spin.set_visible(false);
                    controls.set_visible(true);
                    surface.add_css_class("video-surface");
                    stream.set_playing(true);
                }
            })
        };
        {
            let ready = ready.clone();
            stream.connect_prepared_notify(move |_| ready());
        }
        {
            let (body2, spin) = (body.clone(), spin.clone());
            let shown = Cell::new(false);
            stream.connect_error_notify(move |s| {
                if let (Some(err), false) = (s.error(), shown.get()) {
                    shown.set(true);
                    spin.set_visible(false);
                    body2.append(&media_error_label(&err.to_string()));
                }
            });
        }
        ready();
        let s2 = stream.clone();
        *stopper.borrow_mut() = Some(Box::new(move || s2.pause()));
        let holder = body.clone();
        let path = entry.path.clone();
        spawn_then(move || waypoint_core::preview_docs::media_info(&path), move |rows| {
            let rows: Vec<_> = rows.into_iter().filter(|(k, _)| matches!(k.as_str(), "Duración" | "Video" | "Audio")).collect();
            if !rows.is_empty() {
                let line = rows.iter().map(|(_, v)| v.clone()).collect::<Vec<_>>().join("   ·   ");
                let l = gtk::Label::new(Some(&line));
                l.add_css_class("dim-label");
                holder.append(&l);
            }
        });
        win.set_default_size(900, 620);
        crate::screenfit::fit(win);
    } else if is_audio {
        // Portada (si tiene), datos y reproductor con barra de avance.
        let cover_box = gtk::Box::new(gtk::Orientation::Vertical, 0);
        cover_box.set_vexpand(true);
        cover_box.set_hexpand(true);
        let texture = waypoint_core::audio_cover::get_audio_cover_bytes(entry.path.clone())
            .and_then(|bytes| gtk::gdk::Texture::from_bytes(&gtk::glib::Bytes::from_owned(bytes)).ok());
        match texture {
            Some(t) => {
                let picture = gtk::Picture::for_paintable(&t);
                picture.set_can_shrink(true);
                picture.set_content_fit(gtk::ContentFit::Contain);
                picture.set_vexpand(true);
                picture.set_hexpand(true);
                cover_box.append(&picture);
            }
            None => {
                let img = gtk::Image::from_icon_name("audio-x-generic-symbolic");
                img.set_pixel_size(128);
                img.set_opacity(0.5);
                img.set_vexpand(true);
                cover_box.append(&img);
            }
        }
        body.append(&cover_box);
        let info_slot = gtk::Box::new(gtk::Orientation::Vertical, 0);
        body.append(&info_slot);
        let path = entry.path.clone();
        spawn_then(move || waypoint_core::preview_docs::media_info(&path), move |rows| {
            if !rows.is_empty() {
                info_slot.append(&info_list(&rows));
            }
        });
        // Reproductor: directo para los formatos seguros; el resto pasa por un WAV temporal
        // (ver `audio_to_wav`).
        let safe = ext_ref.is_some_and(|e| matches!(e, "wav" | "ogg" | "oga" | "opus"));
        let (body2, win2, stopper2) = (body.clone(), win.clone(), stopper.clone());
        let path = entry.path.clone();
        let player_slot = gtk::Box::new(gtk::Orientation::Vertical, 0);
        player_slot.append(&spinner_box(""));
        body.append(&player_slot);
        let start = move |play_path: String, temp: Option<String>| {
            // Si mientras tanto se cerró la ventana o se pasó a otro archivo, no suena nada.
            let alive = body2.parent().is_some() && win2.is_visible();
            if !alive {
                if let Some(t) = temp {
                    let _ = std::fs::remove_file(t);
                }
                return;
            }
            while let Some(c) = player_slot.first_child() {
                player_slot.remove(&c);
            }
            let stream = gtk::MediaFile::for_filename(&play_path);
            stream.set_playing(true);
            player_slot.append(&gtk::MediaControls::new(Some(&stream)));
            let shown = Cell::new(false);
            let slot2 = player_slot.clone();
            stream.connect_error_notify(move |s| {
                if let (Some(err), false) = (s.error(), shown.get()) {
                    shown.set(true);
                    slot2.append(&media_error_label(&err.to_string()));
                }
            });
            let s2 = stream.clone();
            *stopper2.borrow_mut() = Some(Box::new(move || {
                s2.pause();
                if let Some(t) = &temp {
                    let _ = std::fs::remove_file(t);
                }
            }));
        };
        if safe {
            start(path, None);
        } else {
            let slot_err = body.clone();
            spawn_then(move || waypoint_core::preview_docs::audio_to_wav(&path), move |wav| match wav {
                Some(w) => start(w.clone(), Some(w)),
                None => {
                    if let Some(slot) = slot_err.last_child() {
                        slot_err.remove(&slot);
                    }
                    slot_err.append(&media_error_label("ffmpeg"));
                }
            });
        }
    } else if is_pdf && waypoint_core::preview_docs::can_render_pdf() {
        body.append(&pdf_viewer(entry.path.clone(), page_nav));
        win.set_default_size(760, 820);
        crate::screenfit::fit(win);
    } else if !entry.is_dir && (is_office || ext_ref.is_some_and(waypoint_core::richdoc::is_rich_extension)) {
        // Con LibreOffice se ve con su formato real (como PDF); sin él, una página dibujada
        // acá con títulos, negritas, listas y tablas (docx, odt, xlsx, pptx, rtf, md, csv).
        let loading = spinner_box(crate::i18n::tr("Generando vista previa…"));
        body.append(&loading);
        let (path, ext2) = (entry.path.clone(), ext.clone().unwrap_or_default());
        let paper = is_office && ext_ref != Some("rtf");
        let (body2, entry2, page_nav2) = (body.clone(), entry.clone(), page_nav.clone());
        spawn_then(
            move || {
                let pdf = if is_office { waypoint_core::preview_docs::office_to_pdf(&path) } else { None };
                if pdf.is_some() {
                    return (pdf, None, None);
                }
                let rich = waypoint_core::richdoc::load(&path, &ext2);
                let text = if rich.is_none() && is_office { waypoint_core::preview_docs::office_text(&path, &ext2) } else { None };
                (None, rich, text)
            },
            move |(pdf, rich, text)| {
                body2.remove(&loading);
                match (pdf, rich, text) {
                    (Some(pdf), _, _) => body2.append(&pdf_viewer(pdf, &page_nav2)),
                    (None, Some(doc), _) => body2.append(&crate::rich_view::doc_view(&doc, paper)),
                    (None, None, Some(t)) => {
                        let note = gtk::Label::new(Some(crate::i18n::tr("Texto del documento, sin formato (instala LibreOffice para verlo completo).")));
                        note.add_css_class("dim-label");
                        body2.append(&note);
                        body2.append(&text_view_for(&t, false));
                    }
                    _ => body2.append(&placeholder(&entry2, "Sin vista previa disponible")),
                }
            },
        );
        win.set_default_size(780, 700);
        crate::screenfit::fit(win);
    } else if !entry.is_dir {
        // Texto y código. Se lee SOLO el tope de la vista previa en un hilo (un log gigante no
        // cuelga la ventana) y ahí mismo se resalta según el lenguaje. Un archivo de tipo
        // desconocido se mira por dentro: si no tiene bytes nulos, se muestra como texto.
        let known_text = is_probably_text(mime_ref, ext.as_deref());
        let loading = spinner_box("");
        body.append(&loading);
        let path = entry.path.clone();
        let name = entry.name.clone();
        let dark = is_dark(win);
        let (body2, entry2) = (body.clone(), entry.clone());
        spawn_then(
            move || {
                use std::io::Read;
                if !std::fs::metadata(&path).map(|m| m.is_file()).unwrap_or(false) {
                    return None;
                }
                let bytes = std::fs::File::open(&path).and_then(|f| {
                    let mut buf = Vec::with_capacity(MAX_TEXT_PREVIEW_BYTES + 1);
                    f.take(MAX_TEXT_PREVIEW_BYTES as u64 + 1).read_to_end(&mut buf).map(|_| buf)
                });
                let Ok(bytes) = bytes else { return None };
                if !known_text && bytes.iter().take(8192).any(|b| *b == 0) {
                    return None;
                }
                let truncated = bytes.len() > MAX_TEXT_PREVIEW_BYTES;
                let text = String::from_utf8_lossy(&bytes[..bytes.len().min(MAX_TEXT_PREVIEW_BYTES)]).to_string();
                if !known_text && text.matches('\u{fffd}').count() * 20 > text.len().max(1) {
                    return None;
                }
                let hl = waypoint_core::highlight::highlight(&name, &text, dark);
                Some((text, truncated, hl))
            },
            move |res| {
                body2.remove(&loading);
                match res {
                    Some((text, truncated, hl)) => {
                        match &hl {
                            Some(h) => body2.append(&crate::rich_view::code_view(h, dark)),
                            None => body2.append(&text_view_for(&text, true)),
                        }
                        let mut notes = Vec::new();
                        if let Some(h) = &hl {
                            notes.push(format!("{} · {}", h.language, crate::i18n::trf("{} líneas", &[&text.lines().count().to_string()])));
                        }
                        if truncated {
                            notes.push(crate::i18n::tr("Vista previa truncada, el archivo sigue después de esto.").to_string());
                        }
                        if !notes.is_empty() {
                            let note = gtk::Label::new(Some(&notes.join("   ·   ")));
                            note.add_css_class("dim-label");
                            body2.append(&note);
                        }
                    }
                    None => body2.append(&placeholder(&entry2, &format!("Sin vista previa disponible ({})", human_size(entry2.size)))),
                }
            },
        );
    } else {
        let note = if entry.is_dir {
            "Es una carpeta, entra para ver su contenido".to_string()
        } else {
            format!("Sin vista previa disponible ({})", human_size(entry.size))
        };
        body.append(&placeholder(entry, &note));
    }

    body
}

/// Abre la vista previa del `index`-ésimo elemento de `entries` (el resto
/// de la lista es para Izquierda/Derecha — ver el comentario grande en
/// `show`). Solo archivos, nunca carpetas — `show` ya filtra eso antes de
/// llamar acá.
pub fn show(parent: &gtk::Window, entries: Vec<EntryMeta>, index: usize) {
    let win = gtk::Window::builder().transient_for(parent).modal(false).icon_name("waypoint-explorer").default_width(680).default_height(540).build();
    crate::screenfit::fit(&win);
    crate::dialogs::viewer_titlebar(&win, "");
    let stopper: Stopper = Rc::new(RefCell::new(None));
    let page_nav: PageNav = Rc::new(RefCell::new(None));

    let entries = Rc::new(entries);
    let idx = Rc::new(Cell::new(index));

    let render = {
        let win = win.clone();
        let entries = entries.clone();
        let idx = idx.clone();
        let (stopper, page_nav) = (stopper.clone(), page_nav.clone());
        Rc::new(move || {
            // Lo que se estaba reproduciendo en el archivo anterior se corta.
            if let Some(stop) = stopper.borrow_mut().take() {
                stop();
            }
            *page_nav.borrow_mut() = None;
            let i = idx.get();
            let Some(entry) = entries.get(i) else { return };
            win.set_title(Some(&if entries.len() > 1 {
                format!("{} ({}/{})", entry.name, i + 1, entries.len())
            } else {
                entry.name.clone()
            }));
            win.set_child(Some(&build_body(entry, &stopper, &page_nav, &win)));
        })
    };
    render();

    // Espacio/Escape cierran — mismo atajo que la abrió, y el estándar de
    // cualquier Quick Look. Izquierda/Derecha pasan al archivo anterior/
    // siguiente de la carpeta SIN cerrar la ventana — pedido real
    // (revisión de comodidad): "no se puede recorrer una carpeta de
    // fotos sin cerrar y volver a abrir una por una".
    let key = gtk::EventControllerKey::new();
    // En CAPTURE: si el foco está en un botón del reproductor, Espacio lo activaría
    // antes de llegar acá.
    key.set_propagation_phase(gtk::PropagationPhase::Capture);
    {
        let page_nav2 = page_nav.clone();
        let win2 = win.clone();
        let idx2 = idx.clone();
        let entries2 = entries.clone();
        let render2 = render.clone();
        key.connect_key_pressed(move |_, key, _, _| match key {
            gtk::gdk::Key::Escape | gtk::gdk::Key::space => {
                win2.close();
                gtk::glib::Propagation::Stop
            }
            gtk::gdk::Key::Page_Down | gtk::gdk::Key::Page_Up => {
                let nav = page_nav2.borrow().clone();
                if let Some(go) = nav {
                    go(if key == gtk::gdk::Key::Page_Down { 1 } else { -1 });
                }
                gtk::glib::Propagation::Stop
            }
            gtk::gdk::Key::Right if idx2.get() + 1 < entries2.len() => {
                idx2.set(idx2.get() + 1);
                render2();
                gtk::glib::Propagation::Stop
            }
            gtk::gdk::Key::Left if idx2.get() > 0 => {
                idx2.set(idx2.get() - 1);
                render2();
                gtk::glib::Propagation::Stop
            }
            _ => gtk::glib::Propagation::Proceed,
        });
    }
    win.add_controller(key);
    {
        // Al cerrar, el audio/video se detiene (si no, sigue sonando sin ventana).
        let stopper = stopper.clone();
        win.connect_close_request(move |_| {
            if let Some(stop) = stopper.borrow_mut().take() {
                stop();
            }
            gtk::glib::Propagation::Proceed
        });
    }

    win.present();
}

/// Ventana con las diferencias entre dos archivos o carpetas (salida de `diff`), con colores.
pub fn show_diff(parent: &gtk::Window, title: &str, text: &str) {
    let win = gtk::Window::builder().transient_for(parent).modal(false).icon_name("waypoint-explorer").default_width(860).default_height(620).title(title).build();
    crate::screenfit::fit(&win);
    crate::dialogs::viewer_titlebar(&win, title);
    let dark = is_dark(parent);
    let h = waypoint_core::highlight::highlight("cambios.diff", text, dark);
    let body = match &h {
        Some(h) => crate::rich_view::code_view(h, dark).upcast::<gtk::Widget>(),
        None => text_view_for(text, true).upcast::<gtk::Widget>(),
    };
    win.set_child(Some(&body));
    let key = gtk::EventControllerKey::new();
    {
        let w = win.clone();
        key.connect_key_pressed(move |_, k, _, _| {
            if k == gtk::gdk::Key::Escape {
                w.close();
                gtk::glib::Propagation::Stop
            } else {
                gtk::glib::Propagation::Proceed
            }
        });
    }
    win.add_controller(key);
    win.present();
}
