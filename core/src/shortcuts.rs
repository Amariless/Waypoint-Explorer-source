// Configuración del atajo global para abrir/enfocar el Explorador — ver el
// comentario grande en el shortcuts.rs de la versión Tauri.
//
// Acá SOLO va la parte de guardar/leer la config (sidecar JSON, igual que
// siempre) — la parte de REGISTRAR el atajo de verdad contra el sistema se
// queda afuera a propósito. En Tauri era tauri_plugin_global_shortcut
// (bajo el capó, X11 XGrabKey o el portal de GNOME); en GTK4/Wayland no
// hay un equivalente directo: KWin no deja que una app cualquiera agarre
// una tecla global sola, hace falta pasar por el portal
// org.freedesktop.portal.GlobalShortcuts (D-Bus) o, si el atajo es
// exclusivo de KDE, por kglobalaccel directo (el mismo mecanismo que ya
// usa default_app.rs para Win+E). Cuál de los dos conviene es una decisión
// de diseño para cuando se arme la ventana real, no algo para inventar acá
// — por eso queda pendiente en vez de adivinado.

use crate::sidecar;
use serde::{Deserialize, Serialize};
use std::sync::{Mutex, OnceLock};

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

pub fn get_shortcuts_config() -> ShortcutsConfig {
    store().lock().unwrap().clone()
}

/// Solo persiste el valor elegido — quien llame a esto todavía tiene que
/// registrar el atajo de verdad contra el sistema por su cuenta (ver el
/// comentario grande arriba).
pub fn set_open_shortcut(accelerator: String) -> Result<(), String> {
    let mut cfg = store().lock().unwrap();
    cfg.open_explorer = accelerator;
    sidecar::save(FILE, &*cfg).map_err(|e| e.to_string())
}
