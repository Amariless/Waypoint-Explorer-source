// Ícono personalizado para ARCHIVOS sueltos (a diferencia de las carpetas,
// que tienen `.directory` — un mecanismo real de freedesktop que otros
// exploradores también leen, ver apps.rs). Un archivo no tiene ningún
// lugar estándar en Linux para "pegarle" un ícono propio (no hay
// equivalente al desktop.ini de NTFS), así que esto es un sidecar —
// **solo se ve adentro de esta app**, ningún otro programa lo va a
// mostrar. Mismo patrón que notes.rs/hidden.rs.

use crate::sidecar;
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

const FILE: &str = "file-icons.json";

fn store() -> &'static Mutex<HashMap<String, String>> {
    static STORE: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
    STORE.get_or_init(|| Mutex::new(sidecar::load(FILE)))
}

fn persist(map: &HashMap<String, String>) {
    let _ = sidecar::save(FILE, map);
}

/// Usado desde fs_ops al armar cada EntryMeta — sin pasar por IPC.
pub fn get_icon_sync(key: &str) -> Option<String> {
    store().lock().unwrap_or_else(|e| e.into_inner()).get(key).cloned()
}

pub fn set_file_icon(path: String, icon_path: String) -> Result<(), String> {
    let key = sidecar::canon_key(&path);
    let mut map = store().lock().unwrap_or_else(|e| e.into_inner());
    map.insert(key, icon_path);
    persist(&map);
    Ok(())
}

pub fn clear_file_icon(path: String) -> Result<(), String> {
    let key = sidecar::canon_key(&path);
    let mut map = store().lock().unwrap_or_else(|e| e.into_inner());
    map.remove(&key);
    persist(&map);
    Ok(())
}

pub fn migrate_key(old_key: &str, new_key: &str) {
    let mut map = store().lock().unwrap_or_else(|e| e.into_inner());
    if let Some(v) = map.remove(old_key) {
        map.insert(new_key.to_string(), v);
        persist(&map);
    }
}
