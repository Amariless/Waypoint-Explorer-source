// "Carpetas de apps" propias — grupos que arma el usuario para organizar
// los lanzadores instalados (ej. "Trabajo", "Juegos", "Herramientas de
// sistema"). Se ven en la vista de Aplicaciones, filtrando por grupo.
// CRUD nada más — mismo patrón que bookmarks.rs.

use crate::sidecar;
use serde::{Deserialize, Serialize};
use std::sync::{Mutex, OnceLock};

const FILE: &str = "app-groups.json";

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct AppGroupDef {
    pub id: String,
    pub name: String,
    pub app_ids: Vec<String>, // ids de .desktop (ver apps::AppEntry.id)
}

fn store() -> &'static Mutex<Vec<AppGroupDef>> {
    static STORE: OnceLock<Mutex<Vec<AppGroupDef>>> = OnceLock::new();
    STORE.get_or_init(|| Mutex::new(sidecar::load(FILE)))
}

fn persist(list: &Vec<AppGroupDef>) {
    let _ = sidecar::save(FILE, list);
}

pub fn list_app_groups() -> Vec<AppGroupDef> {
    store().lock().unwrap_or_else(|e| e.into_inner()).clone()
}

pub fn create_app_group(name: String) -> AppGroupDef {
    let group = AppGroupDef {
        id: uuid::Uuid::new_v4().to_string(),
        name,
        app_ids: Vec::new(),
    };
    let mut list = store().lock().unwrap_or_else(|e| e.into_inner());
    list.push(group.clone());
    persist(&list);
    group
}

pub fn rename_app_group(id: String, name: String) -> Result<(), String> {
    let mut list = store().lock().unwrap_or_else(|e| e.into_inner());
    let group = list.iter_mut().find(|g| g.id == id).ok_or("Grupo no encontrado")?;
    group.name = name;
    persist(&list);
    Ok(())
}

pub fn delete_app_group(id: String) -> Result<(), String> {
    let mut list = store().lock().unwrap_or_else(|e| e.into_inner());
    list.retain(|g| g.id != id);
    persist(&list);
    Ok(())
}

pub fn set_app_in_group(group_id: String, app_id: String, included: bool) -> Result<(), String> {
    let mut list = store().lock().unwrap_or_else(|e| e.into_inner());
    let group = list.iter_mut().find(|g| g.id == group_id).ok_or("Grupo no encontrado")?;
    if included {
        if !group.app_ids.contains(&app_id) {
            group.app_ids.push(app_id);
        }
    } else {
        group.app_ids.retain(|a| a != &app_id);
    }
    persist(&list);
    Ok(())
}
