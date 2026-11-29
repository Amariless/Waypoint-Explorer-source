// Color de una carpeta: el mismo ícono de siempre (con su símbolo, si es Descargas, Música...)
// pintado de otro color. La elección se guarda en el sidecar `folder_colors.json`; el ícono
// pintado se genera una vez en la caché. No es lo mismo que cambiar el ícono.

use crate::sidecar;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

const FILE: &str = "folder_colors.json";

/// (código, nombre, color). El orden es el de las muestras en los menús.
pub const COLORS: &[(&str, &str, &str)] = &[
    ("rojo", "Rojo", "#da4453"),
    ("naranja", "Naranja", "#f67400"),
    ("amarillo", "Amarillo", "#f2bc1f"),
    ("verde", "Verde", "#27ae60"),
    ("turquesa", "Turquesa", "#16a085"),
    ("azul", "Azul", "#3daee9"),
    ("violeta", "Violeta", "#9b59b6"),
    ("rosa", "Rosa", "#e96a9a"),
    ("marron", "Marrón", "#a57c5b"),
    ("gris", "Gris", "#8a949e"),
    ("negro", "Negro", "#4a4f55"),
];

pub fn hex(id: &str) -> Option<&'static str> {
    COLORS.iter().find(|(c, _, _)| *c == id).map(|(_, _, h)| *h)
}

fn store() -> &'static Mutex<HashMap<String, String>> {
    static STORE: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
    STORE.get_or_init(|| Mutex::new(sidecar::load(FILE)))
}

fn persist(map: &HashMap<String, String>) {
    let _ = sidecar::save(FILE, map);
}

/// Usado desde fs_ops al armar cada EntryMeta.
pub fn get_sync(key: &str) -> Option<String> {
    store().lock().unwrap_or_else(|e| e.into_inner()).get(key).cloned()
}

pub fn get(path: &str) -> Option<String> {
    get_sync(&sidecar::canon_key(path))
}

/// Pinta (o, con `None`, devuelve al color normal) varias carpetas de una.
pub fn set_many(paths: &[String], color: Option<&str>) {
    let mut map = store().lock().unwrap_or_else(|e| e.into_inner());
    for path in paths {
        let key = sidecar::canon_key(path);
        match color {
            Some(c) => {
                map.insert(key, c.to_string());
            }
            None => {
                map.remove(&key);
            }
        }
    }
    persist(&map);
}

pub fn migrate_key(old_key: &str, new_key: &str) {
    let mut map = store().lock().unwrap_or_else(|e| e.into_inner());
    if let Some(v) = map.remove(old_key) {
        map.insert(new_key.to_string(), v);
        persist(&map);
    }
}

/// Reemplaza el color de acento de un ícono estilo Breeze (el que define la forma de la
/// carpeta). `None` si el SVG no está armado así.
fn recolor_svg(svg: &str, color: &str) -> Option<String> {
    let mut out = svg.to_string();
    let mut changed = false;
    for class in [".ColorScheme-Accent", ".ColorScheme-Highlight"] {
        let mut from = 0;
        while let Some(at) = out[from..].find(class).map(|i| i + from) {
            from = at + class.len();
            // La regla es `.Clase { color: #xxxxxx; }`; los `class="..."` no llevan llave.
            let rest = &out[from..];
            let Some(open) = rest.find('{').filter(|i| rest[..*i].trim().is_empty()) else { continue };
            let Some(close) = rest[open..].find('}').map(|i| i + open) else { continue };
            let block = &rest[open + 1..close];
            let Some(prop) = block.find("color:").map(|i| i + "color:".len()) else { continue };
            let end = block[prop..].find(';').map(|i| i + prop).unwrap_or(block.len());
            let range = (from + open + 1 + prop)..(from + open + 1 + end);
            out.replace_range(range, color);
            changed = true;
        }
    }
    changed.then_some(out)
}

fn darker(color: &str) -> String {
    let channel = |i: usize| u8::from_str_radix(color.get(i..i + 2).unwrap_or("80"), 16).unwrap_or(128);
    let d = |v: u8| (v as u32 * 78 / 100) as u8;
    format!("#{:02x}{:02x}{:02x}", d(channel(1)), d(channel(3)), d(channel(5)))
}

/// Ícono de la carpeta pintado. `base` es el que tendría sin color y `slot` su tipo
/// ("folder", "folder-download"...). Si el tema no permite repintarlo, se dibuja uno propio.
pub fn colored_icon(slot: &str, base: Option<&str>, color_id: &str) -> Option<String> {
    let color = hex(color_id)?;
    let dir = cache_dir();
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    std::hash::Hash::hash(&(slot, base), &mut hasher);
    let file = dir.join(format!("{color_id}-{:016x}.svg", std::hash::Hasher::finish(&hasher)));
    if file.is_file() {
        return Some(file.to_string_lossy().to_string());
    }
    let recolored = base
        .filter(|b| b.ends_with(".svg"))
        .and_then(|b| std::fs::read_to_string(Path::new(b)).ok())
        .and_then(|svg| recolor_svg(&svg, color))
        .unwrap_or_else(|| crate::icon_themes_builtin::folder_svg(slot, color, &darker(color)));
    std::fs::create_dir_all(&dir).ok()?;
    // Atómico: varias cargas pueden pedir el mismo a la vez.
    let tmp = dir.join(format!(".{}-{:?}.tmp", std::process::id(), std::thread::current().id()));
    std::fs::write(&tmp, recolored).ok()?;
    std::fs::rename(&tmp, &file).ok()?;
    Some(file.to_string_lossy().to_string())
}

fn cache_dir() -> PathBuf {
    let base = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_else(|| "/tmp".into())).join(".cache"));
    base.join("waypoint-explorer/folder-colors")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repinta_solo_la_regla_de_acento() {
        let svg = "<style>.ColorScheme-Accent { color: #3daee9; } .ColorScheme-Text { color: #fcfcfc; }</style><path class=\"ColorScheme-Accent\"/>";
        let out = recolor_svg(svg, "#da4453").unwrap();
        assert!(out.contains(".ColorScheme-Accent { color:#da4453; }"));
        assert!(out.contains(".ColorScheme-Text { color: #fcfcfc; }"));
        assert!(recolor_svg("<svg><path fill=\"#123456\"/></svg>", "#da4453").is_none());
    }

    #[test]
    fn oscurece() {
        assert_eq!(darker("#ffffff"), "#c6c6c6");
    }
}
