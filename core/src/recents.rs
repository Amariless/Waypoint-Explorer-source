// Carpetas visitadas recientemente, para la sección "Recientes" de la barra
// lateral. JSON en ~/.local/share/waypoint-explorer/recents.json (mismo patrón que
// bookmarks.rs). Se guarda poco: las últimas N carpetas distintas, con la
// hora de la última visita.
use crate::sidecar;
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::{Mutex, OnceLock};

const FILE: &str = "recents.json";
/// Cuántas carpetas se recuerdan en disco (de ahí se muestran unas pocas).
const MAX_KEPT: usize = 120;

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
struct Visit {
    path: String,
    last_ms: i64,
    /// Cuántas veces se entró (para «Ir a carpeta»).
    #[serde(default)]
    count: u32,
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
    // Volver a leer la carpeta que ya se estaba viendo no cuenta como otra visita.
    let again = list.first().is_some_and(|v| v.path == path);
    let before = list.iter().find(|v| v.path == path).map_or(0, |v| v.count);
    list.retain(|v| v.path != path);
    let count = if again { before.max(1) } else { before.saturating_add(1) };
    list.insert(0, Visit { path: path.to_string(), last_ms: now_ms(), count });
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

/// Cuánto «pesa» una carpeta: las veces que se entró, rebajadas según hace cuánto fue la última.
fn score(count: u32, age_ms: i64) -> f64 {
    const HOUR: i64 = 3_600_000;
    let recency = match age_ms {
        a if a < HOUR => 4.0,
        a if a < 24 * HOUR => 2.0,
        a if a < 7 * 24 * HOUR => 1.0,
        _ => 0.25,
    };
    f64::from(count.max(1)) * recency
}

/// Las carpetas que más se usan, primero las de más peso. Solo las que siguen existiendo.
pub fn frequent_folders(n: usize) -> Vec<String> {
    let list = store().lock().unwrap_or_else(|e| e.into_inner());
    let now = now_ms();
    let mut all: Vec<(f64, &Visit)> = list.iter().map(|v| (score(v.count, now - v.last_ms), v)).collect();
    all.sort_by(|a, b| b.0.total_cmp(&a.0));
    all.into_iter().map(|(_, v)| v.path.clone()).filter(|p| Path::new(p).is_dir()).take(n).collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn lo_muy_usado_pesa_mas_que_lo_visto_una_vez() {
        const DAY: i64 = 86_400_000;
        assert!(super::score(20, 2 * DAY) > super::score(1, 0));
        assert!(super::score(1, 0) > super::score(1, 30 * DAY));
    }

    #[test]
    fn rejects_virtual_and_missing_paths() {
        super::record_visit("/no/existe/esto");
        super::record_visit("Papelera");
        assert!(super::recent_folders(5, &[]).iter().all(|p| p != "/no/existe/esto" && p != "Papelera"));
    }
}
