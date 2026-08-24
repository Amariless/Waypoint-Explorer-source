// Atajo global para abrir/enfocar el Explorador — el equivalente al
// "Win+E" del pedido original (KDE reserva la tecla Meta/Super sola para
// Kickoff, no se puede interceptar sola de forma segura — ver ROADMAP.md
// — así que esto usa una combinación libre, configurable). Vive mientras
// la app esté corriendo; no toca nada del sistema fuera de eso, así que
// no hace falta sudo ni tocar ninguna config fuera de esta app.

use crate::sidecar;
use serde::{Deserialize, Serialize};
use std::sync::{Mutex, OnceLock};
use tauri::AppHandle;
use tauri_plugin_global_shortcut::GlobalShortcutExt;

const FILE: &str = "shortcuts.json";
const DEFAULT_ACCELERATOR: &str = "Ctrl+Alt+E";

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct ShortcutsConfig {
    pub open_explorer: String,
}

impl Default for ShortcutsConfig {
    fn default() -> Self {
        Self { open_explorer: DEFAULT_ACCELERATOR.to_string() }
    }
}

fn store() -> &'static Mutex<ShortcutsConfig> {
    static STORE: OnceLock<Mutex<ShortcutsConfig>> = OnceLock::new();
    STORE.get_or_init(|| {
        let loaded: ShortcutsConfig = sidecar::load(FILE);
        let cfg = if loaded.open_explorer.trim().is_empty() {
            ShortcutsConfig::default()
        } else {
            loaded
        };
        Mutex::new(cfg)
    })
}

pub fn current_accelerator() -> String {
    store().lock().unwrap().open_explorer.clone()
}

#[tauri::command]
pub fn get_shortcuts_config() -> ShortcutsConfig {
    store().lock().unwrap().clone()
}

/// Llamado al arrancar (con el valor guardado) y cada vez que el usuario
/// lo cambia desde Preferencias. Saca cualquier atajo anterior antes de
/// poner el nuevo — así nunca quedan dos registrados a la vez.
pub fn apply_shortcut(app: &AppHandle, accelerator: &str) -> Result<(), String> {
    let _ = app.global_shortcut().unregister_all();
    if accelerator.trim().is_empty() {
        return Ok(()); // el usuario lo desactivó a propósito
    }
    app.global_shortcut()
        .register(accelerator)
        .map_err(|e| format!("No se pudo registrar '{accelerator}' (¿ya lo usa otra app?): {e}"))
}

#[tauri::command]
pub fn set_open_shortcut(app: AppHandle, accelerator: String) -> Result<(), String> {
    apply_shortcut(&app, &accelerator)?;
    let mut cfg = store().lock().unwrap();
    cfg.open_explorer = accelerator;
    sidecar::save(FILE, &*cfg).map_err(|e| e.to_string())
}
