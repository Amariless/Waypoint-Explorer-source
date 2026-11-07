//! Favoritos: archivos y carpetas destacados con acceso rápido desde la barra lateral.
//! Se guardan como una lista de rutas absolutas (mismo criterio que los marcadores).
use crate::sidecar;

const FILE: &str = "favorites.json";

pub fn list() -> Vec<String> {
    sidecar::load::<Vec<String>>(FILE)
}

pub fn contains(path: &str) -> bool {
    list().iter().any(|p| p == path)
}

/// Agrega la ruta si no estaba y la quita si ya estaba. Devuelve si quedó como favorita.
pub fn toggle(path: &str) -> bool {
    let mut all = list();
    let now_fav = if let Some(i) = all.iter().position(|p| p == path) {
        all.remove(i);
        false
    } else {
        all.push(path.to_string());
        true
    };
    let _ = sidecar::save(FILE, &all);
    now_fav
}

pub fn remove(path: &str) {
    let mut all = list();
    all.retain(|p| p != path);
    let _ = sidecar::save(FILE, &all);
}

/// Si se movió/renombró el elemento desde esta app, el favorito lo sigue.
pub fn migrate_key(old_key: &str, new_key: &str) {
    let mut all = list();
    let mut changed = false;
    for p in all.iter_mut() {
        if sidecar::canon_key(p) == old_key {
            *p = new_key.to_string();
            changed = true;
        }
    }
    if changed {
        let _ = sidecar::save(FILE, &all);
    }
}
