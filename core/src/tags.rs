//! Etiquetas de color por archivo/carpeta (como Finder): siete fijas, un archivo puede tener varias.
//! Se guardan en `tags.json` (mismo patrón por ruta absoluta que las notas) y, de paso, en el atributo
//! extendido `user.xdg.tags` del archivo (lo que leen otros programas; mejor esfuerzo).

use crate::sidecar;
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

const FILE: &str = "tags.json";

/// (nombre, color CSS). El nombre es lo que se guarda.
pub const TAGS: [(&str, &str); 7] = [
    ("Rojo", "#e5484d"),
    ("Naranja", "#f08c3a"),
    ("Amarillo", "#e8c13a"),
    ("Verde", "#3fb36b"),
    ("Azul", "#3b8eea"),
    ("Violeta", "#9b6bde"),
    ("Gris", "#8a8f98"),
];

pub fn color_of(tag: &str) -> Option<&'static str> {
    TAGS.iter().find(|(n, _)| *n == tag).map(|(_, c)| *c)
}

fn store() -> &'static Mutex<HashMap<String, Vec<String>>> {
    static STORE: OnceLock<Mutex<HashMap<String, Vec<String>>>> = OnceLock::new();
    STORE.get_or_init(|| Mutex::new(sidecar::load(FILE)))
}

fn persist(map: &HashMap<String, Vec<String>>) {
    let _ = sidecar::save(FILE, map);
}

/// Usado desde fs_ops al armar cada EntryMeta.
pub fn get_tags_sync(key: &str) -> Vec<String> {
    store().lock().unwrap_or_else(|e| e.into_inner()).get(key).cloned().unwrap_or_default()
}

/// Enciende o apaga una etiqueta en varios archivos a la vez: si TODOS ya la tienen se la saca,
/// si no se la pone a todos.
pub fn toggle_tag(paths: &[String], tag: &str) {
    if color_of(tag).is_none() || paths.is_empty() {
        return;
    }
    let mut map = store().lock().unwrap_or_else(|e| e.into_inner());
    let keys: Vec<String> = paths.iter().map(|p| sidecar::canon_key(p)).collect();
    let all_have = keys.iter().all(|k| map.get(k).is_some_and(|t| t.iter().any(|x| x == tag)));
    for (key, path) in keys.iter().zip(paths) {
        let list = map.entry(key.clone()).or_default();
        if all_have {
            list.retain(|t| t != tag);
        } else if !list.iter().any(|t| t == tag) {
            list.push(tag.to_string());
        }
        write_xattr(path, list);
        if list.is_empty() {
            map.remove(key);
        }
    }
    persist(&map);
}

pub fn clear_tags(paths: &[String]) {
    let mut map = store().lock().unwrap_or_else(|e| e.into_inner());
    for p in paths {
        map.remove(&sidecar::canon_key(p));
        write_xattr(p, &[]);
    }
    persist(&map);
}

/// Archivos con esa etiqueta que todavía existen (y limpia del registro los que ya no).
pub fn paths_with_tag(tag: &str) -> Vec<String> {
    let mut map = store().lock().unwrap_or_else(|e| e.into_inner());
    let mut gone = Vec::new();
    let mut found = Vec::new();
    for (k, tags) in map.iter() {
        if tags.iter().any(|t| t == tag) {
            if std::path::Path::new(k).exists() {
                found.push(k.clone());
            } else {
                gone.push(k.clone());
            }
        }
    }
    if !gone.is_empty() {
        for k in gone {
            map.remove(&k);
        }
        persist(&map);
    }
    found.sort();
    found
}

/// Cuántos archivos tiene cada etiqueta (para la barra lateral).
pub fn counts() -> Vec<(&'static str, &'static str, usize)> {
    let map = store().lock().unwrap_or_else(|e| e.into_inner());
    TAGS.iter().map(|(n, c)| (*n, *c, map.values().filter(|t| t.iter().any(|x| x == n)).count())).collect()
}

pub fn migrate_key(old_key: &str, new_key: &str) {
    let mut map = store().lock().unwrap_or_else(|e| e.into_inner());
    if let Some(v) = map.remove(old_key) {
        map.insert(new_key.to_string(), v);
        persist(&map);
    }
}

fn write_xattr(path: &str, tags: &[String]) {
    use std::os::unix::ffi::OsStrExt;
    let Ok(cpath) = std::ffi::CString::new(std::path::Path::new(path).as_os_str().as_bytes()) else { return };
    let name = c"user.xdg.tags";
    unsafe {
        if tags.is_empty() {
            libc::removexattr(cpath.as_ptr(), name.as_ptr());
        } else {
            let value = tags.join(",");
            libc::setxattr(cpath.as_ptr(), name.as_ptr(), value.as_ptr() as *const libc::c_void, value.len(), 0);
        }
    }
}
