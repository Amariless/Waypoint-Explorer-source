// Nombre personalizado para un ítem de "vista simple" (apps y juegos
// instalados en Steam/Heroic/Flatpak/AppImage) — a diferencia de
// apps::rename_app (que reescribe un .desktop de verdad en
// ~/.local/share/applications), estos ítems casi nunca TIENEN un
// .desktop real que se le pueda pisar el Name= (Steam/Heroic no
// registran uno por juego, AppImage tampoco salvo que algo como
// AppImageLauncher lo haya hecho). Guardado aparte por ruta, vía el mismo
// sidecar de siempre — 100% cosmético para esta app, no toca el
// paquete/juego real de ninguna forma, así que nunca puede llegar a
// afectar una actualización real de Steam/Heroic/Flatpak.
use crate::sidecar;
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

const FILE: &str = "installed_name_overrides.json";

fn store() -> &'static Mutex<HashMap<String, String>> {
    static STORE: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
    STORE.get_or_init(|| Mutex::new(sidecar::load(FILE)))
}

pub fn get(path: &str) -> Option<String> {
    store().lock().unwrap().get(path).cloned()
}

pub fn set(path: String, name: String) -> Result<(), String> {
    let mut map = store().lock().unwrap();
    map.insert(path, name);
    sidecar::save(FILE, &*map).map_err(|e| e.to_string())
}

pub fn clear(path: String) -> Result<(), String> {
    let mut map = store().lock().unwrap();
    map.remove(&path);
    sidecar::save(FILE, &*map).map_err(|e| e.to_string())
}
