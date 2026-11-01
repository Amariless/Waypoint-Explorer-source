// Arrastrar y soltar entre filas, barra lateral, pestañas y panel dividido.
//
// El payload interno es un String con las rutas separadas por saltos de
// línea. Si el usuario tenía Ctrl apretado al EMPEZAR el arrastre, el
// payload lleva el prefijo `COPY_PREFIX` y el soltar COPIA en vez de mover.
//
// Por qué se lleva en el payload y no en la acción de GDK: la negociación
// automática de acciones de GTK4 elegía COPY por defecto aun sin Ctrl (bug
// real ya pisado), así que los destinos siguen aceptando solo MOVE y la
// intención de copiar viaja con los datos. Limitación: el modificador se lee
// al empezar el arrastre; apretar Ctrl a mitad de camino no cambia nada.
use explorador_core::{archive, fs_ops};
use gtk::prelude::*;
use gtk::{gdk, glib};

pub const COPY_PREFIX: &str = "explorador-copy:";

/// Payload de arrastre de una PESTAÑA: `explorador-tab:<pid>:<índice>:<nonce>:<ruta>`.
pub const TAB_PREFIX: &str = "explorador-tab:";
/// Tipo de contenido propio de las pestañas arrastradas (no es texto: el escritorio no lo acepta).
pub const TAB_MIME: &str = "application/x-explorador-tab";

pub fn tab_payload(pid: u32, idx: usize, nonce: &str, path: &str) -> String {
    format!("{TAB_PREFIX}{pid}:{idx}:{nonce}:{path}")
}

pub fn is_tab_payload(raw: &str) -> bool {
    raw.starts_with(TAB_PREFIX)
}

/// (pid de la ventana de origen, índice de la pestaña, nonce, ruta) de un payload de pestaña.
pub fn parse_tab(raw: &str) -> Option<(u32, usize, String, String)> {
    let rest = raw.strip_prefix(TAB_PREFIX)?;
    let mut it = rest.splitn(4, ':');
    let pid = it.next()?.parse().ok()?;
    let idx = it.next()?.parse().ok()?;
    let nonce = it.next()?.to_string();
    let path = it.next()?.to_string();
    Some((pid, idx, nonce, path))
}

/// Archivo que la ventana DESTINO crea al aceptar una pestaña de otra ventana:
/// es la forma de avisarle a la ventana de origen que puede cerrarla (los
/// procesos son independientes y GDK no informa de forma confiable si
/// alguien aceptó la soltada).
pub fn tab_accept_marker(nonce: &str) -> std::path::PathBuf {
    let base = std::env::var_os("XDG_RUNTIME_DIR").map(std::path::PathBuf::from).unwrap_or_else(std::env::temp_dir);
    base.join(format!("explorador-tab-{nonce}.ok"))
}

pub fn new_nonce() -> String {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_micros().to_string()).unwrap_or_else(|_| "0".to_string())
}

/// Payload propio de un arrastre de archivos de ESTA app. Es un tipo sin
/// serializador a propósito: dentro de la app viaja tal cual, y las apps de
/// afuera no ven ningún texto raro (solo la lista de archivos, text/uri-list).
#[derive(Clone, Debug, gtk::glib::Boxed)]
#[boxed_type(name = "ExploradorDragFiles")]
pub struct DragFiles(pub String);

/// Valor para el ContentProvider del arrastre (rutas por línea, con la
/// intención de copiar si Ctrl estaba apretado al empezar).
pub fn drag_value(payload: String, copy: bool) -> glib::Value {
    DragFiles(tag(payload, copy)).to_value()
}

/// Tipos que aceptan los destinos de archivos: el payload propio y una lista
/// de archivos de AFUERA (escritorio, otra app: text/uri-list).
pub fn drop_types() -> &'static [glib::Type] {
    static TYPES: std::sync::OnceLock<[glib::Type; 2]> = std::sync::OnceLock::new();
    TYPES.get_or_init(|| [DragFiles::static_type(), gdk::FileList::static_type()])
}

/// Igual, más texto: la barra lateral también recibe marcadores arrastrados
/// (un String con prefijo propio) para reordenarlos.
pub fn drop_types_with_text() -> &'static [glib::Type] {
    static TYPES: std::sync::OnceLock<[glib::Type; 3]> = std::sync::OnceLock::new();
    TYPES.get_or_init(|| [DragFiles::static_type(), gdk::FileList::static_type(), glib::Type::STRING])
}

/// Payload (formato interno de este módulo) de lo que se soltó: el String
/// propio tal cual, o una lista de archivos de afuera convertida. Una lista
/// de afuera se MUEVE (como en Dolphin dentro del mismo disco) y se COPIA si hay
/// Ctrl apretado al soltar. Rutas no locales (http, etc.) se ignoran.
pub fn payload_from_value(value: &glib::Value) -> Option<String> {
    if let Ok(d) = value.get::<DragFiles>() {
        return Some(d.0);
    }
    if let Ok(s) = value.get::<String>() {
        return Some(s);
    }
    let list = value.get::<gdk::FileList>().ok()?;
    let paths: Vec<String> = list.files().iter().filter_map(|f| f.path()).map(|p| p.to_string_lossy().to_string()).collect();
    if paths.is_empty() {
        return None;
    }
    // No sirve mirar target.current_drop().actions(): GDK solo informa la acción ya
    // negociada (COPY por defecto), no lo que el origen soporta de verdad.
    let ctrl = gdk::Display::default()
        .and_then(|d| d.default_seat())
        .and_then(|s| s.keyboard())
        .is_some_and(|k| k.modifier_state().contains(gdk::ModifierType::CONTROL_MASK));
    Some(tag(paths.join("\n"), ctrl))
}

pub fn tag(payload: String, copy: bool) -> String {
    if copy {
        format!("{COPY_PREFIX}{payload}")
    } else {
        payload
    }
}

/// (rutas, ¿copiar?) a partir del payload recibido en un soltar.
pub fn parse(raw: &str) -> (Vec<String>, bool) {
    // Una pestaña arrastrada no son archivos: ningún destino de archivos la usa.
    if is_tab_payload(raw) {
        return (Vec::new(), false);
    }
    let (body, copy) = match raw.strip_prefix(COPY_PREFIX) {
        Some(rest) => (rest, true),
        None => (raw, false),
    };
    (body.split('\n').map(str::to_string).collect(), copy)
}

/// Mueve o copia `paths` a `dest`. Copiar solo aplica entre carpetas reales
/// (adentro de comprimidos se sigue usando la lógica de move_paths_smart, que
/// extrae/agrega según el caso).
pub fn transfer(paths: Vec<String>, dest: String, copy: bool) -> Result<(), String> {
    // Soltar en la misma carpeta donde ya están no hace nada (ni mover ni copiar).
    let paths: Vec<String> = paths.into_iter().filter(|p| std::path::Path::new(p).parent() != Some(std::path::Path::new(&dest))).collect();
    if paths.is_empty() {
        return Ok(());
    }
    let all_real = archive::parse_virtual_path(&dest).is_none() && paths.iter().all(|p| archive::parse_virtual_path(p).is_none());
    if copy && all_real {
        fs_ops::copy_paths(paths, dest, fs_ops::ConflictMode::AutoRename)
    } else {
        archive::move_paths_smart(paths, dest)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tab_payload_roundtrip_and_is_not_files() {
        let raw = tab_payload(42, 3, "999", "/home/a:b/c");
        assert!(is_tab_payload(&raw));
        assert_eq!(parse_tab(&raw), Some((42, 3, "999".to_string(), "/home/a:b/c".to_string())));
        assert_eq!(parse(&raw), (Vec::new(), false));
    }

    #[test]
    fn roundtrip_plain_and_copy() {
        assert_eq!(parse("/a/b\n/a/c"), (vec!["/a/b".to_string(), "/a/c".to_string()], false));
        let tagged = tag("/a/b\n/a/c".to_string(), true);
        assert_eq!(parse(&tagged), (vec!["/a/b".to_string(), "/a/c".to_string()], true));
    }
}
