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
    /// Nombre del ícono elegido (vacío = carpeta normal).
    #[serde(default)]
    pub icon: String,
}

fn store() -> &'static Mutex<Vec<Bookmark>> {
    static STORE: OnceLock<Mutex<Vec<Bookmark>>> = OnceLock::new();
    STORE.get_or_init(|| Mutex::new(sidecar::load(FILE)))
}

fn persist(list: &Vec<Bookmark>) {
    let _ = sidecar::save(FILE, list);
}

pub fn list_bookmarks() -> Vec<Bookmark> {
    store().lock().unwrap_or_else(|e| e.into_inner()).clone()
}

pub fn add_bookmark(name: String, path: String) -> Result<Bookmark, String> {
    let bm = Bookmark {
        id: uuid::Uuid::new_v4().to_string(),
        name,
        path,
        icon: String::new(),
    };
    let mut list = store().lock().unwrap_or_else(|e| e.into_inner());
    list.push(bm.clone());
    persist(&list);
    Ok(bm)
}

pub fn remove_bookmark(id: String) -> Result<(), String> {
    let mut list = store().lock().unwrap_or_else(|e| e.into_inner());
    list.retain(|b| b.id != id);
    persist(&list);
    Ok(())
}

/// Cambia el nombre que se ve en la barra lateral (la carpeta a la que apunta no cambia).
pub fn rename_bookmark(id: &str, name: String) -> Result<(), String> {
    let name = name.trim().to_string();
    if name.is_empty() {
        return Err("El nombre no puede estar vacío".to_string());
    }
    let mut list = store().lock().unwrap_or_else(|e| e.into_inner());
    let Some(b) = list.iter_mut().find(|b| b.id == id) else {
        return Err("Marcador no encontrado".to_string());
    };
    b.name = name;
    persist(&list);
    Ok(())
}

/// Elige el ícono del marcador (vacío = el de carpeta de siempre).
pub fn set_bookmark_icon(id: &str, icon: &str) -> Result<(), String> {
    let mut list = store().lock().unwrap_or_else(|e| e.into_inner());
    let Some(b) = list.iter_mut().find(|b| b.id == id) else {
        return Err("Marcador no encontrado".to_string());
    };
    b.icon = icon.to_string();
    persist(&list);
    Ok(())
}

/// Pedido real (revisión de comodidad): "los marcadores no se pueden
/// reordenar" — antes el orden era fijo, siempre el de inserción (el
/// mismo que ya da el Vec de toda la vida, `list_bookmarks` nunca lo
/// reordenaba). Recibe el id del marcador arrastrado y el id de aquel
/// sobre el que se soltó — no un índice numérico — así el llamador
/// (sidebar.rs) no tiene que calcular posiciones a mano, alcanza con
/// saber "encima de cuál otro marcador se soltó esto".
pub fn reorder_bookmark_before(dragged_id: &str, target_id: &str) -> Result<(), String> {
    if dragged_id == target_id {
        return Ok(());
    }
    let mut list = store().lock().unwrap_or_else(|e| e.into_inner());
    let Some(from) = list.iter().position(|b| b.id == dragged_id) else {
        return Err("Marcador no encontrado".to_string());
    };
    let bm = list.remove(from);
    let to = list.iter().position(|b| b.id == target_id).unwrap_or(list.len());
    list.insert(to, bm);
    persist(&list);
    Ok(())
}

pub fn migrate_key(old_key: &str, new_key: &str) {
    let mut list = store().lock().unwrap_or_else(|e| e.into_inner());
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
