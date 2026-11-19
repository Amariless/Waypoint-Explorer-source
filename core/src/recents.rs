// Carpetas visitadas recientemente, para la sección "Recientes" de la barra
// lateral. JSON en ~/.local/share/waypoint-explorer/recents.json (mismo patrón que
// bookmarks.rs). Se guarda poco: las últimas N carpetas distintas, con la
// hora de la última visita.
use crate::sidecar;
use serde::{Deserialize, Serialize};
use std::sync::{Mutex, OnceLock};

const FILE: &str = "recents.json";
/// Cuántas carpetas se recuerdan en disco (de ahí se muestran unas pocas).
const MAX_KEPT: usize = 30;

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
struct Visit {
    path: String,
    last_ms: i64,
}

fn store() -> &'static Mutex<Vec<Visit>> {
    static STORE: OnceLock<Mutex<Vec<Visit>>> = OnceLock::new();
    STORE.get_or_init(|| Mutex::new(sidecar::load(FILE)))
}

fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

/// Anota una visita. Ignora lo que no es una carpeta real (rutas virtuales de
/// comprimidos, la papelera, la raíz).
pub fn record_visit(path: &str) {
    if path.is_empty() || path == "/" || path.starts_with("Papelera") || std::fs::read_dir(path).is_err() {
        return;
    }
    let mut list = store().lock().unwrap_or_else(|e| e.into_inner());
    list.retain(|v| v.path != path);
    list.insert(0, Visit { path: path.to_string(), last_ms: now_ms() });
    list.truncate(MAX_KEPT);
    let _ = sidecar::save(FILE, &*list);
}

/// Las `n` carpetas más recientes que todavía existen, sin las de `exclude`
/// (las que ya tienen su propia fila fija en la barra lateral).
pub fn recent_folders(n: usize, exclude: &[String]) -> Vec<String> {
    let list = store().lock().unwrap_or_else(|e| e.into_inner());
    list.iter()
        .map(|v| v.path.clone())
        .filter(|p| !exclude.contains(p) && std::fs::read_dir(p).is_ok())
        .take(n)
        .collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn rejects_virtual_and_missing_paths() {
        super::record_visit("/no/existe/esto");
        super::record_visit("Papelera");
        assert!(super::recent_folders(5, &[]).iter().all(|p| p != "/no/existe/esto" && p != "Papelera"));
    }
}
