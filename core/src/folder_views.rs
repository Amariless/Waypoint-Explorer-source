// Vista recordada por carpeta: lista/grilla, orden y zoom de cada carpeta donde el
// usuario los cambió. Mismo patrón de sidecar que notas/ocultos, indexado por ruta
// canónica.
use crate::sidecar;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

const FILE: &str = "folder_views.json";
/// Tope de carpetas recordadas; al pasarse se tiran las más viejas.
const MAX_ENTRIES: usize = 2000;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FolderView {
    /// "list" | "grid"
    pub view: String,
    /// "name" | "modified" | "kind" | "size"
    pub sort_field: String,
    pub sort_ascending: bool,
    pub icon_size: i32,
    /// Segundos Unix de la última vez que se guardó (para podar).
    #[serde(default)]
    pub touched: u64,
}

#[derive(Default, Serialize, Deserialize)]
struct Store {
    #[serde(default)]
    folders: HashMap<String, FolderView>,
}

pub fn get(path: &str) -> Option<FolderView> {
    let store: Store = sidecar::load(FILE);
    store.folders.get(&sidecar::canon_key(path)).cloned()
}

pub fn set(path: &str, mut view: FolderView) {
    let mut store: Store = sidecar::load(FILE);
    view.touched = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    store.folders.insert(sidecar::canon_key(path), view);
    prune(&mut store.folders);
    let _ = sidecar::save(FILE, &store);
}

fn prune(folders: &mut HashMap<String, FolderView>) {
    if folders.len() <= MAX_ENTRIES {
        return;
    }
    let mut by_age: Vec<(String, u64)> = folders.iter().map(|(k, v)| (k.clone(), v.touched)).collect();
    by_age.sort_by_key(|(_, t)| *t);
    for (k, _) in by_age.into_iter().take(folders.len() - MAX_ENTRIES) {
        folders.remove(&k);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fv(t: u64) -> FolderView {
        FolderView { view: "grid".into(), sort_field: "name".into(), sort_ascending: true, icon_size: 64, touched: t }
    }

    #[test]
    fn la_poda_tira_las_mas_viejas() {
        let mut m = HashMap::new();
        for i in 0..(MAX_ENTRIES as u64 + 5) {
            m.insert(format!("/c{i}"), fv(i));
        }
        prune(&mut m);
        assert_eq!(m.len(), MAX_ENTRIES);
        assert!(!m.contains_key("/c0") && !m.contains_key("/c4"));
        assert!(m.contains_key("/c5"));
    }
}
