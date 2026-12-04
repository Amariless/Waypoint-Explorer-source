// Ayudantes compartidos de las filas de archivos (las filas en sí viven en vlist.rs):
// anchos y visibilidad de columnas, ícono genérico, color del chip, etiqueta de tipo y tamaño.
use waypoint_core::fs_ops::EntryMeta;
use gtk::prelude::*;
use std::cell::Cell;
use std::rc::Rc;

/// Ancho (en píxeles) de las columnas "Modificado"/"Tipo"/"Tamaño" en
/// vista de lista — compartido de verdad (mismo Rc) entre el modelo
/// principal (que lo actualiza al arrastrar una manija de la cabecera,
/// ver main.rs) y cada fila (que lo lee al construirse). Se elige
/// reconstruir TODA la factory al soltar el arrastre (populate_active_
/// factory) en vez de mandarle un mensaje en vivo a cada fila ya
/// existente — más simple, y de sobra para algo que no pasa muy seguido.
pub type ColumnWidths = Rc<Cell<(i32, i32, i32)>>;

/// Qué columnas (Modificado, Tipo, Tamaño, en ese orden) se muestran —
/// mismo patrón/motivo que ColumnWidths: Rc compartido de verdad con
/// main.rs (column_visible en AppModel), leído una sola vez al construir
/// la fila (togglear un checkbox actualiza las filas YA existentes a
/// mano, vía column_handles en main.rs — ver el comentario grande en
/// ColumnWidths de por qué esto no usa #[watch]).
pub type ColumnVisible = Rc<Cell<(bool, bool, bool)>>;

pub fn fallback_icon_file(is_dir: bool) -> Option<String> {
    let display = gtk::gdk::Display::default()?;
    let theme = gtk::IconTheme::for_display(&display);
    let name = if is_dir { "folder" } else { "text-x-generic" };
    let paintable = theme.lookup_icon(name, &[], 22, 1, gtk::TextDirection::None, gtk::IconLookupFlags::empty());
    paintable.file()?.path().map(|p| p.to_string_lossy().to_string())
}

/// Clase CSS del "chip" de color detrás del ícono, según el tipo de
/// archivo — pedido real: que cada tipo tenga su propio color, como en la
/// propuesta visual (ver el CSS .chip-* en main.rs). No reemplaza el
/// ícono real resuelto del tema del sistema, solo le da un fondo.
pub fn icon_chip_class(entry: &EntryMeta) -> &'static str {
    if entry.is_dir {
        return "chip-folder";
    }
    let ext = entry.extension.as_deref().unwrap_or("");
    match ext {
        "blend" | "blend1" | "blend2" | "blend3" => "chip-blend",
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "svg" | "avif" | "ico" | "tiff" => "chip-image",
        "doc" | "docx" | "odt" | "pdf" | "rtf" => "chip-doc",
        "xls" | "xlsx" | "ods" | "csv" => "chip-sheet",
        "txt" | "md" => "chip-txt",
        "mp3" | "flac" | "wav" | "ogg" | "m4a" | "opus" => "chip-audio",
        "mp4" | "mkv" | "webm" | "avi" | "mov" => "chip-video",
        "zip" | "tar" | "gz" | "7z" | "rar" | "xz" | "bz2" | "zst" => "chip-zip",
        "appimage" | "exe" | "sh" | "bin" | "run" => "chip-app",
        _ => "chip-generic",
    }
}

/// Texto corto de la columna "Tipo": "Carpeta", "Imagen PNG", "Código PY", "Enlace"...
/// (la descripción larga del sistema sale en `kind_description`).
pub fn kind_label(entry: &EntryMeta) -> String {
    if entry.is_symlink {
        return crate::i18n::tr("Enlace").to_string();
    }
    if entry.is_dir {
        return crate::i18n::tr("Carpeta").to_string();
    }
    file_kind(&entry.name, entry.extension.as_deref(), entry.mime.as_deref())
}

/// El mismo texto para un archivo suelto del que solo se sabe el nombre (la Papelera).
pub fn file_kind(name: &str, extension: Option<&str>, mime: Option<&str>) -> String {
    let lower = name.to_lowercase();
    for compound in [".tar.gz", ".tar.xz", ".tar.bz2", ".tar.zst", ".tar.lz4"] {
        if lower.ends_with(compound) {
            return crate::i18n::trf("Comprimido {}", &[&compound[1..].to_uppercase()]);
        }
    }
    let Some(ext) = extension.filter(|e| !e.is_empty()) else { return crate::i18n::tr("Archivo").to_string() };
    let upper = ext.to_uppercase();
    let mime = match mime.filter(|m| !m.is_empty()) {
        Some(m) => m.to_string(),
        None => type_by_name(name),
    };
    let template = match ext.to_lowercase().as_str() {
        "appimage" => return crate::i18n::tr("Programa AppImage").to_string(),
        "desktop" => return crate::i18n::tr("Acceso directo").to_string(),
        "html" | "htm" => return crate::i18n::tr("Página web").to_string(),
        "zip" | "7z" | "rar" | "tar" | "gz" | "xz" | "bz2" | "zst" => "Comprimido {}",
        "deb" | "rpm" | "flatpakref" => "Paquete {}",
        "iso" | "img" => "Disco {}",
        "pdf" | "doc" | "docx" | "odt" | "rtf" | "epub" => "Documento {}",
        "xls" | "xlsx" | "ods" | "csv" => "Hoja {}",
        "ppt" | "pptx" | "odp" => "Diapositivas {}",
        "txt" | "md" | "log" => "Texto {}",
        "py" | "rs" | "js" | "ts" | "tsx" | "jsx" | "c" | "h" | "cpp" | "hpp" | "cs" | "java" | "kt" | "go" | "php" | "rb" | "lua" | "css" | "json" | "toml" | "yaml" | "yml" | "xml" | "sql" => "Código {}",
        "sh" | "bash" | "fish" | "zsh" => "Script {}",
        "ttf" | "otf" | "woff" | "woff2" => "Fuente {}",
        // Por el tipo que ya trae la entrada ('ts' queda arriba: acá casi siempre es TypeScript).
        _ if mime.starts_with("image/") => "Imagen {}",
        _ if mime.starts_with("video/") => "Vídeo {}",
        _ if mime.starts_with("audio/") => "Audio {}",
        _ => "Archivo {}",
    };
    crate::i18n::trf(template, &[&upper])
}

/// Descripción larga del tipo según el sistema ("Documento de texto sin formato",
/// "Imagen PNG"...), en el idioma de la sesión. Sin tipo conocido cae en `kind_label`.
pub fn kind_description(entry: &EntryMeta) -> String {
    if entry.is_symlink {
        return if entry.is_dir { crate::i18n::tr("Enlace a carpeta").to_string() } else { crate::i18n::tr("Enlace a archivo").to_string() };
    }
    if entry.is_dir {
        return kind_label(entry);
    }
    // Primero el tipo que deduce el sistema por el nombre (shared-mime-info: ".sh" es
    // application/x-shellscript); si no sirve, el tipo guardado en la entrada.
    if let Some(d) = mime_description(&type_by_name(&entry.name)) {
        return d;
    }
    match entry.mime.as_deref() {
        Some(m) if !m.is_empty() && m != "application/octet-stream" => mime_description(m).unwrap_or_else(|| kind_label(entry)),
        _ => kind_label(entry),
    }
}

/// Tipo según solo el nombre. `gio::content_type_guess` no deja decir que no hay datos: pasarle un
/// contenido vacío hacía que las imágenes y lo desconocido salieran como 'Documento vacío'.
pub fn type_by_name(name: &str) -> String {
    use gtk::glib::translate::{from_glib_full, ToGlibPtr};
    let name = std::ffi::CString::new(name).unwrap_or_default();
    // SAFETY: nombre terminado en cero; sin datos (puntero nulo y tamaño 0), como permite GIO.
    unsafe {
        let guessed: gtk::glib::GString = from_glib_full(gtk::gio::ffi::g_content_type_guess(name.to_glib_none().0, std::ptr::null(), 0, std::ptr::null_mut()));
        guessed.into()
    }
}

/// Descripción del sistema para un tipo MIME (shared-mime-info vía GIO).
pub fn mime_description(mime: &str) -> Option<String> {
    let d = gtk::gio::content_type_get_description(mime).to_string();
    if d.is_empty() || d.contains(mime) || mime == "application/octet-stream" {
        return None;
    }
    // GIO la entrega en minúscula en varios idiomas ("documento de texto sin formato").
    let mut chars = d.chars();
    Some(match chars.next() {
        Some(c) => c.to_uppercase().collect::<String>() + chars.as_str(),
        None => d,
    })
}

/// Fecha corta para la columna "Modificado" — vive en format.rs (compartido).
pub use crate::format::format_modified;

pub fn human_size(entry: &EntryMeta) -> String {
    if entry.is_dir {
        return String::new();
    }
    crate::format::human_size(entry.size)
}

#[cfg(test)]
mod tests {
    #[test]
    fn el_tipo_por_nombre_no_confunde_con_un_archivo_vacio() {
        assert_eq!(super::type_by_name("foto.png"), "image/png");
        assert_ne!(super::type_by_name("raro.sinextension"), "application/x-zerosize");
    }
}
