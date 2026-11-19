// Ocultar archivos/carpetas "a mano" desde la app (distinto de la
// convención unix de archivos que empiezan con "."). Se guardan aparte para
// no renombrar nada del usuario.

use crate::sidecar;
use std::collections::HashSet;
use std::sync::{Mutex, OnceLock};

const FILE: &str = "hidden.json";

fn store() -> &'static Mutex<HashSet<String>> {
    static STORE: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
    STORE.get_or_init(|| Mutex::new(sidecar::load(FILE)))
}

fn persist(set: &HashSet<String>) {
    let _ = sidecar::save(FILE, set);
}

/// Copia usada por fs_ops al listar un directorio entero (evita lockear por
/// cada entrada).
pub fn hidden_set() -> HashSet<String> {
    store().lock().unwrap_or_else(|e| e.into_inner()).clone()
}

pub fn set_app_hidden(path: String, hidden: bool) -> Result<(), String> {
    let key = sidecar::canon_key(&path);
    let mut set = store().lock().unwrap_or_else(|e| e.into_inner());
    if hidden {
        set.insert(key);
    } else {
        set.remove(&key);
    }
    persist(&set);
    Ok(())
}

pub fn migrate_key(old_key: &str, new_key: &str) {
    let mut set = store().lock().unwrap_or_else(|e| e.into_inner());
    if set.remove(old_key) {
        set.insert(new_key.to_string());
        persist(&set);
    }
}
