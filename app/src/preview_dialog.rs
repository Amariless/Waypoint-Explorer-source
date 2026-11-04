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
use std::cell::Cell;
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
    let label = gtk::Label::new(Some(note));
    label.add_css_class("dim-label");
    b.append(&label);
    b
}

fn text_view_for(text: &str) -> gtk::ScrolledWindow {
    let scroller = gtk::ScrolledWindow::new();
    scroller.set_vexpand(true);
    scroller.set_hexpand(true);
    let view = gtk::TextView::new();
    view.set_editable(false);
    view.set_cursor_visible(false);
    view.set_monospace(true);
    view.set_wrap_mode(gtk::WrapMode::WordChar);
    view.set_top_margin(4);
    view.set_left_margin(8);
    view.set_right_margin(8);
    view.buffer().set_text(text);
    scroller.set_child(Some(&view));
    scroller
}

/// Arma el contenido para UNA entrada — separado de `show()` para poder
/// reconstruirlo al navegar con las flechas sin abrir una ventana nueva
/// cada vez (ver `navigate_to` más abajo).
fn build_body(entry: &EntryMeta) -> gtk::Box {
    let body = gtk::Box::new(gtk::Orientation::Vertical, 8);
    body.set_margin_all(12);

    let mime = entry.mime.clone();
    let ext = entry.extension.clone();
    let mime_ref = mime.as_deref();

    if !entry.is_dir && mime_ref.is_some_and(|m| m.starts_with("image/")) {
        // Formatos que GTK no decodifica (AVIF, WebP, SVG, RAW...): se
        // convierte antes con las herramientas del sistema.
        let needs_tool = ext.as_deref().is_some_and(|e| waypoint_core::icon_resolve::is_tool_image_extension(e) || matches!(e, "ico" | "gif"));
        let src_path = if needs_tool {
            waypoint_core::icon_resolve::generate_tool_preview(&entry.path).unwrap_or_else(|_| entry.path.clone())
        } else {
            entry.path.clone()
        };
        let picture = gtk::Picture::for_filename(&src_path);
        picture.set_can_shrink(true);
        picture.set_content_fit(gtk::ContentFit::Contain);
        picture.set_vexpand(true);
        picture.set_hexpand(true);
        body.append(&picture);
    } else if !entry.is_dir && mime_ref.is_some_and(|m| m.starts_with("audio/")) {
        match waypoint_core::audio_cover::get_audio_cover_bytes(entry.path.clone()) {
            Some(bytes) => {
                let glib_bytes = gtk::glib::Bytes::from_owned(bytes);
                match gtk::gdk::Texture::from_bytes(&glib_bytes) {
                    Ok(texture) => {
                        let picture = gtk::Picture::for_paintable(&texture);
                        picture.set_can_shrink(true);
                        picture.set_content_fit(gtk::ContentFit::Contain);
                        picture.set_vexpand(true);
                        picture.set_hexpand(true);
                        body.append(&picture);
                    }
                    Err(_) => body.append(&placeholder(entry, "Sin portada disponible")),
                }
            }
            None => body.append(&placeholder(entry, "Sin portada disponible")),
        }
    } else if !entry.is_dir && is_probably_text(mime_ref, ext.as_deref()) {
        // Pedido real (revisión de comodidad): "no hay indicio de carga
        // en un archivo pesado" — leer el archivo entero (hasta el tope
        // de MAX_TEXT_PREVIEW_BYTES) síncrono en el hilo de GTK podía
        // colgar la ventana un momento en un log gigante. Mismo patrón
        // canal + sondeo que ya usa dialogs.rs para checksums/tamaño de
        // carpeta: un placeholder con spinner se ve YA, el TextView real
        // lo reemplaza cuando el hilo de fondo termina.
        let loading = gtk::Box::new(gtk::Orientation::Vertical, 8);
        loading.set_valign(gtk::Align::Center);
        loading.set_vexpand(true);
        let spinner = gtk::Spinner::new();
        spinner.set_spinning(true);
        spinner.set_halign(gtk::Align::Center);
        loading.append(&spinner);
        body.append(&loading);

        let (tx, rx) = std::sync::mpsc::channel::<std::io::Result<Vec<u8>>>();
        let path = entry.path.clone();
        std::thread::spawn(move || {
            // Lee SOLO el tope de la vista previa (+1 byte para saber si
            // hay más) — fs::read cargaba el archivo ENTERO en RAM y recién
            // después se recortaba a MAX_TEXT_PREVIEW_BYTES: un log de
            // varios GB llenaba la memoria para mostrar 200 KB.
            use std::io::Read;
            let result = std::fs::File::open(&path).and_then(|f| {
                let mut buf = Vec::with_capacity(MAX_TEXT_PREVIEW_BYTES + 1);
                f.take(MAX_TEXT_PREVIEW_BYTES as u64 + 1).read_to_end(&mut buf).map(|_| buf)
            });
            let _ = tx.send(result);
        });
        let body2 = body.clone();
        let loading2 = loading.clone();
        let entry2 = entry.clone();
        gtk::glib::source::timeout_add_local(std::time::Duration::from_millis(80), move || match rx.try_recv() {
            Ok(Ok(bytes)) => {
                body2.remove(&loading2);
                let truncated = bytes.len() > MAX_TEXT_PREVIEW_BYTES;
                let slice = &bytes[..bytes.len().min(MAX_TEXT_PREVIEW_BYTES)];
                let text = String::from_utf8_lossy(slice).to_string();
                body2.append(&text_view_for(&text));
                if truncated {
                    let note = gtk::Label::new(Some(crate::i18n::tr("Vista previa truncada, el archivo sigue después de esto.")));
                    note.add_css_class("dim-label");
                    body2.append(&note);
                }
                gtk::glib::ControlFlow::Break
            }
            Ok(Err(_)) => {
                body2.remove(&loading2);
                body2.append(&placeholder(&entry2, "No se pudo leer el archivo"));
                gtk::glib::ControlFlow::Break
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => gtk::glib::ControlFlow::Continue,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                body2.remove(&loading2);
                body2.append(&placeholder(&entry2, "No se pudo leer el archivo"));
                gtk::glib::ControlFlow::Break
            }
        });
    } else {
        let note = if entry.is_dir {
            "Es una carpeta, entrá para ver su contenido".to_string()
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
    let win = gtk::Window::builder().transient_for(parent).modal(false).icon_name("waypoint-explorer").default_width(640).default_height(520).build();

    let entries = Rc::new(entries);
    let idx = Rc::new(Cell::new(index));

    let render = {
        let win = win.clone();
        let entries = entries.clone();
        let idx = idx.clone();
        Rc::new(move || {
            let i = idx.get();
            let Some(entry) = entries.get(i) else { return };
            win.set_title(Some(&if entries.len() > 1 {
                format!("{} ({}/{})", entry.name, i + 1, entries.len())
            } else {
                entry.name.clone()
            }));
            win.set_child(Some(&build_body(entry)));
        })
    };
    render();

    // Espacio/Escape cierran — mismo atajo que la abrió, y el estándar de
    // cualquier Quick Look. Izquierda/Derecha pasan al archivo anterior/
    // siguiente de la carpeta SIN cerrar la ventana — pedido real
    // (revisión de comodidad): "no se puede recorrer una carpeta de
    // fotos sin cerrar y volver a abrir una por una".
    let key = gtk::EventControllerKey::new();
    {
        let win2 = win.clone();
        let idx2 = idx.clone();
        let entries2 = entries.clone();
        let render2 = render.clone();
        key.connect_key_pressed(move |_, key, _, _| match key {
            gtk::gdk::Key::Escape | gtk::gdk::Key::space => {
                win2.close();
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

    win.present();
}
