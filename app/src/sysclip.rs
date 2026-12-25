// Portapapeles de ARCHIVOS del sistema (Wayland/KDE): lo que hace que
// copiar/cortar acá se pueda pegar en el Escritorio, Dolphin u otra ventana
// de esta misma app, y al revés. Antes el portapapeles era solo una
// variable interna del AppModel: el resto del sistema no veía nada y pegar
// en el escritorio decía que no había nada.
//
// Formatos publicados (los tres que usan los exploradores de KDE y GNOME):
//   text/uri-list                    la lista de archivos (file:///...)
//   x-special/gnome-copied-files     "copy" o "cut" + la lista
//   application/x-kde-cutselection   "1" si es Cortar, "0" si es Copiar
use gtk::prelude::*;
use gtk::{gdk, gio, glib};

const MIME_URIS: &str = "text/uri-list";
const MIME_GNOME: &str = "x-special/gnome-copied-files";
const MIME_KDE_CUT: &str = "application/x-kde-cutselection";

/// Publica `paths` en el portapapeles del sistema. Rutas virtuales (adentro
/// de un comprimido) no son archivos reales: en ese caso se vacía el del
/// sistema y queda solo el interno de la app.
pub fn publish(paths: &[String], cut: bool) {
    let Some(display) = gdk::Display::default() else { return };
    let clipboard = display.clipboard();
    if paths.iter().any(|p| waypoint_core::archive::parse_virtual_path(p).is_some()) {
        let _ = clipboard.set_content(None::<&gdk::ContentProvider>);
        return;
    }
    let uris: Vec<String> = paths.iter().map(|p| gio::File::for_path(p).uri().to_string()).collect();
    let uri_list = format!("{}\r\n", uris.join("\r\n"));
    let gnome = format!("{}\n{}", if cut { "cut" } else { "copy" }, uris.join("\n"));
    let providers = [
        gdk::ContentProvider::for_bytes(MIME_URIS, &glib::Bytes::from_owned(uri_list.into_bytes())),
        gdk::ContentProvider::for_bytes(MIME_GNOME, &glib::Bytes::from_owned(gnome.into_bytes())),
        gdk::ContentProvider::for_bytes(MIME_KDE_CUT, &glib::Bytes::from_static(if cut { b"1" } else { b"0" })),
    ];
    let _ = clipboard.set_content(Some(&gdk::ContentProvider::new_union(&providers)));
}

/// Vacía el portapapeles del sistema (después de pegar un Cortar, igual que
/// cualquier explorador: no se puede pegar dos veces lo mismo).
pub fn clear() {
    if let Some(display) = gdk::Display::default() {
        let _ = display.clipboard().set_content(None::<&gdk::ContentProvider>);
    }
}

/// Lee los archivos del portapapeles del sistema (`cut`, rutas) y le
/// pasa el resultado a `done` en el hilo de GTK; `None` si no hay archivos.
/// Hay archivos en el portapapeles del sistema (se ve por los formatos, sin leerlos).
pub fn has_files() -> bool {
    gdk::Display::default().is_some_and(|d| {
        let f = d.clipboard().formats();
        f.contain_mime_type(MIME_URIS) || f.contain_mime_type(MIME_GNOME)
    })
}

/// Hay algo que «Pegar» pueda usar: archivos, o una imagen o texto para crear un archivo.
pub fn has_anything() -> bool {
    has_files() || new_file_label().is_some()
}

/// Qué se crearía al pegar si en el portapapeles no hay archivos sino una imagen o un texto.
pub fn new_file_label() -> Option<&'static str> {
    if has_files() {
        return None;
    }
    let formats = gdk::Display::default()?.clipboard().formats();
    if has_image(&formats) {
        Some("Pegar imagen como archivo")
    } else if has_text(&formats) {
        Some("Pegar texto como archivo")
    } else {
        None
    }
}

fn has_image(f: &gdk::ContentFormats) -> bool {
    f.contains_type(gdk::Texture::static_type()) || f.mime_types().iter().any(|m| m.starts_with("image/"))
}

fn has_text(f: &gdk::ContentFormats) -> bool {
    f.contains_type(glib::Type::STRING) || f.mime_types().iter().any(|m| m.starts_with("text/plain"))
}

/// Imagen o texto del portapapeles, como (nombre propuesto, contenido del archivo).
pub fn read_content(done: impl FnOnce(Option<(String, Vec<u8>)>) + 'static) {
    glib::spawn_future_local(async move { done(content().await) });
}

async fn content() -> Option<(String, Vec<u8>)> {
    let clipboard = gdk::Display::default()?.clipboard();
    let formats = clipboard.formats();
    if has_image(&formats) {
        if let Ok(Some(texture)) = clipboard.read_texture_future().await {
            return Some((crate::i18n::tr("Imagen pegada.png").to_string(), texture.save_to_png_bytes().to_vec()));
        }
    }
    if has_text(&formats) {
        let text = clipboard.read_text_future().await.ok()??;
        if !text.is_empty() {
            return Some((crate::i18n::tr("Texto pegado.txt").to_string(), text.as_bytes().to_vec()));
        }
    }
    None
}

pub fn read(done: impl FnOnce(Option<(bool, Vec<String>)>) + 'static) {
    glib::spawn_future_local(async move { done(read_files().await) });
}

async fn read_files() -> Option<(bool, Vec<String>)> {
    let clipboard = gdk::Display::default()?.clipboard();
    let formats = clipboard.formats();
    let (cut, uris): (bool, Vec<String>) = if formats.contain_mime_type(MIME_GNOME) {
        let text = read_mime(&clipboard, MIME_GNOME).await?;
        let mut lines = text.lines();
        let cut = lines.next()?.trim() == "cut";
        (cut, lines.map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect())
    } else if formats.contain_mime_type(MIME_URIS) {
        let text = read_mime(&clipboard, MIME_URIS).await?;
        let cut = if formats.contain_mime_type(MIME_KDE_CUT) { read_mime(&clipboard, MIME_KDE_CUT).await.is_some_and(|s| s.trim() == "1") } else { false };
        (cut, text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')).map(String::from).collect())
    } else {
        return None;
    };
    let paths: Vec<String> = uris.iter().filter_map(|u| gio::File::for_uri(u).path()).map(|p| p.to_string_lossy().to_string()).collect();
    if paths.is_empty() {
        None
    } else {
        Some((cut, paths))
    }
}

async fn read_mime(clipboard: &gdk::Clipboard, mime: &str) -> Option<String> {
    let (stream, _) = clipboard.read_future(&[mime], glib::Priority::DEFAULT).await.ok()?;
    let out = gio::MemoryOutputStream::new_resizable();
    out.splice_future(&stream, gio::OutputStreamSpliceFlags::CLOSE_SOURCE | gio::OutputStreamSpliceFlags::CLOSE_TARGET, glib::Priority::DEFAULT).await.ok()?;
    String::from_utf8(out.steal_as_bytes().to_vec()).ok()
}
