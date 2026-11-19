// Notas por archivo/carpeta. Ver comentario grande en sidecar.rs sobre la
// limitación de tracking por ruta (no por inode).

use crate::sidecar;
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

const FILE: &str = "notes.json";

fn store() -> &'static Mutex<HashMap<String, String>> {
    static STORE: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
    STORE.get_or_init(|| Mutex::new(sidecar::load(FILE)))
}

fn persist(map: &HashMap<String, String>) {
    let _ = sidecar::save(FILE, map);
}

/// Usado desde fs_ops al armar cada EntryMeta — sin pasar por IPC.
pub fn get_note_sync(key: &str) -> Option<String> {
    store().lock().unwrap_or_else(|e| e.into_inner()).get(key).cloned()
}

pub fn get_note(path: String) -> Option<String> {
    let key = sidecar::canon_key(&path);
    get_note_sync(&key)
}

pub fn set_note(path: String, text: String) -> Result<(), String> {
    let key = sidecar::canon_key(&path);
    let mut map = store().lock().unwrap_or_else(|e| e.into_inner());
    if text.trim().is_empty() {
        map.remove(&key);
    } else {
        map.insert(key, text);
    }
    persist(&map);
    Ok(())
}

pub fn delete_note(path: String) -> Result<(), String> {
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
