// Marcadores de la barra lateral (favoritos del usuario, además de los
// accesos fijos como Home/Descargas/Papelera que arma el frontend solo).

use crate::sidecar;
use serde::{Deserialize, Serialize};
use std::sync::{Mutex, OnceLock};

const FILE: &str = "bookmarks.json";

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Bookmark {
    pub id: String,
    pub name: String,
    pub path: String,
}

fn store() -> &'static Mutex<Vec<Bookmark>> {
    static STORE: OnceLock<Mutex<Vec<Bookmark>>> = OnceLock::new();
    STORE.get_or_init(|| Mutex::new(sidecar::load(FILE)))
}

fn persist(list: &Vec<Bookmark>) {
    let _ = sidecar::save(FILE, list);
}

#[tauri::command]
pub fn list_bookmarks() -> Vec<Bookmark> {
    store().lock().unwrap().clone()
}

#[tauri::command]
pub fn add_bookmark(name: String, path: String) -> Result<Bookmark, String> {
    let bm = Bookmark {
        id: uuid::Uuid::new_v4().to_string(),
        name,
        path,
    };
    let mut list = store().lock().unwrap();
    list.push(bm.clone());
    persist(&list);
    Ok(bm)
}

#[tauri::command]
pub fn remove_bookmark(id: String) -> Result<(), String> {
    let mut list = store().lock().unwrap();
    list.retain(|b| b.id != id);
    persist(&list);
    Ok(())
}

pub fn migrate_key(old_key: &str, new_key: &str) {
    let mut list = store().lock().unwrap();
    let mut changed = false;
    for b in list.iter_mut() {
        if sidecar::canon_key(&b.path) == old_key {
            b.path = new_key.to_string();
            changed = true;
        }
    }
    if changed {
        persist(&list);
    }
}
