//! Búsquedas guardadas: el texto, la carpeta donde se hizo, las opciones y los filtros, para
//! volver a lanzarlas con un clic desde la barra lateral.
use crate::sidecar;
use serde::{Deserialize, Serialize};

const FILE: &str = "saved_searches.json";

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct SavedSearch {
    pub id: String,
    pub name: String,
    pub query: String,
    pub folder: String,
    pub recursive: bool,
    pub content: bool,
    pub global: bool,
    #[serde(default)]
    pub case_sensitive: bool,
    #[serde(default)]
    pub regex: bool,
    pub ftype: u32,
    pub fsize: u32,
    pub fdate: u32,
}

pub fn list() -> Vec<SavedSearch> {
    sidecar::load::<Vec<SavedSearch>>(FILE)
}

pub fn get(id: &str) -> Option<SavedSearch> {
    list().into_iter().find(|s| s.id == id)
}

/// Guarda una búsqueda nueva (le pone el id) y devuelve el id.
pub fn add(mut s: SavedSearch) -> anyhow::Result<String> {
    let mut all = list();
    s.id = uuid::Uuid::new_v4().simple().to_string()[..10].to_string();
    let id = s.id.clone();
    all.push(s);
    sidecar::save(FILE, &all)?;
    Ok(id)
}

pub fn remove(id: &str) {
    let mut all = list();
    all.retain(|s| s.id != id);
    let _ = sidecar::save(FILE, &all);
}
