// Temas de íconos — reemplaza a mano el ícono de carpetas especiales y/o
// de extensiones de archivo, agrupado en "temas" nombrados y guardados.
// Lo que un tema NO define cae solo al de siempre (resuelto por
// icon_resolve.rs contra el tema real instalado del sistema) — nunca
// hace falta completar todos los slots para que un tema sirva.
//
// Los nombres de slot de carpeta son los MISMOS que ya usa
// icon_resolve/fs_ops para pedirle un ícono al tema del sistema
// ("user-home", "folder-download"...) — así build_entry() en fs_ops.rs
// puede usar el resultado de `special_folder_icon_name()` tal cual como
// clave, sin traducir entre dos vocabularios distintos.
use crate::sidecar;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

const FILE: &str = "icon_themes.json";

pub const FOLDER_SLOTS: &[(&str, &str)] = &[
    ("user-home", "Inicio"),
    ("folder-download", "Descargas"),
    ("user-desktop", "Escritorio"),
    ("folder-documents", "Documentos"),
    ("folder-pictures", "Imágenes"),
    ("folder-music", "Música"),
    ("folder-videos", "Vídeos"),
    ("user-trash", "Papelera"),
    ("folder", "Carpeta (genérica)"),
];

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct IconTheme {
    pub id: String,
    pub name: String,
    /// clave = uno de FOLDER_SLOTS, valor = ruta absoluta a la imagen.
    pub folder_icons: HashMap<String, String>,
    /// clave = extensión en minúscula SIN el punto (ej "pdf"), valor = ruta.
    pub extension_icons: HashMap<String, String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
struct IconThemesConfig {
    themes: Vec<IconTheme>,
    active_id: Option<String>,
    /// Versión de los temas incluidos ya sembrados (ver icon_themes_builtin).
    #[serde(default)]
    seeded_version: u32,
}

fn store() -> &'static Mutex<IconThemesConfig> {
    static STORE: OnceLock<Mutex<IconThemesConfig>> = OnceLock::new();
    STORE.get_or_init(|| {
        let mut cfg: IconThemesConfig = sidecar::load(FILE);
        // Siembra los temas incluidos una sola vez (por versión): después son
        // temas comunes, el usuario los puede editar o borrar.
        if cfg.seeded_version < crate::icon_themes_builtin::BUILTIN_VERSION {
            for t in crate::icon_themes_builtin::build_all() {
                if !cfg.themes.iter().any(|x| x.id == t.id) {
                    cfg.themes.push(t);
                }
            }
            cfg.seeded_version = crate::icon_themes_builtin::BUILTIN_VERSION;
            persist(&cfg);
        }
        Mutex::new(cfg)
    })
}

fn persist(cfg: &IconThemesConfig) {
    let _ = sidecar::save(FILE, cfg);
}

pub fn list_icon_themes() -> Vec<IconTheme> {
    store().lock().unwrap_or_else(|e| e.into_inner()).themes.clone()
}

pub fn get_theme(id: &str) -> Option<IconTheme> {
    store().lock().unwrap_or_else(|e| e.into_inner()).themes.iter().find(|t| t.id == id).cloned()
}

pub fn get_active_theme_id() -> Option<String> {
    store().lock().unwrap_or_else(|e| e.into_inner()).active_id.clone()
}

pub fn set_active_icon_theme(id: Option<String>) {
    let mut cfg = store().lock().unwrap_or_else(|e| e.into_inner());
    cfg.active_id = id;
    persist(&cfg);
}

/// Pedido real (revisión de comodidad): "se pueden crear/copiar/renombrar
/// temas de íconos con nombres duplicados" — copiar dos veces el mismo
/// tema dejaba dos filas idénticas ("Mi tema (copia)") en "Mis temas",
/// indistinguibles salvo abriendo cada una. Mismo criterio "número sin
/// paréntesis" que `fs_ops::unique_dest` ya usa para archivos en disco —
/// no hace falta inventar una convención nueva. `exclude_id` deja que
/// renombrar un tema a SU PROPIO nombre actual no dispare un número de
/// más.
pub fn unique_theme_name(base: &str, exclude_id: Option<&str>) -> String {
    let existing: std::collections::HashSet<String> = store()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .themes
        .iter()
        .filter(|t| exclude_id != Some(t.id.as_str()))
        .map(|t| t.name.clone())
        .collect();
    if !existing.contains(base) {
        return base.to_string();
    }
    let mut n = 2;
    loop {
        let candidate = format!("{base} {n}");
        if !existing.contains(&candidate) {
            return candidate;
        }
        n += 1;
    }
}

pub fn create_icon_theme(name: String) -> IconTheme {
    let theme = IconTheme {
        id: uuid::Uuid::new_v4().to_string(),
        name,
        ..Default::default()
    };
    let mut cfg = store().lock().unwrap_or_else(|e| e.into_inner());
    cfg.themes.push(theme.clone());
    persist(&cfg);
    theme
}

pub fn delete_icon_theme(id: String) {
    let mut cfg = store().lock().unwrap_or_else(|e| e.into_inner());
    cfg.themes.retain(|t| t.id != id);
    if cfg.active_id.as_deref() == Some(id.as_str()) {
        cfg.active_id = None;
    }
    persist(&cfg);
}

pub fn rename_icon_theme(id: String, name: String) {
    let mut cfg = store().lock().unwrap_or_else(|e| e.into_inner());
    if let Some(t) = cfg.themes.iter_mut().find(|t| t.id == id) {
        t.name = name;
    }
    persist(&cfg);
}

pub fn set_folder_icon(theme_id: String, slot: String, path: Option<String>) {
    let mut cfg = store().lock().unwrap_or_else(|e| e.into_inner());
    if let Some(t) = cfg.themes.iter_mut().find(|t| t.id == theme_id) {
        match path {
            Some(p) => {
                t.folder_icons.insert(slot, p);
            }
            None => {
                t.folder_icons.remove(&slot);
            }
        }
    }
    persist(&cfg);
}

/// Reemplaza el tema COMPLETO de una sola vez — pedido real: los botones
/// "Guardar"/"Activar tema" del editor (ver icon_theme_dialog.rs) juntan
/// los cambios de íconos en una copia de trabajo en memoria en vez de
/// escribir a disco en cada click individual, y recién acá se persisten
/// todos juntos al apretar "Guardar".
pub fn save_theme(theme: IconTheme) {
    let mut cfg = store().lock().unwrap_or_else(|e| e.into_inner());
    if let Some(t) = cfg.themes.iter_mut().find(|t| t.id == theme.id) {
        *t = theme;
    } else {
        cfg.themes.push(theme);
    }
    persist(&cfg);
}

pub fn set_extension_icon(theme_id: String, ext: String, path: Option<String>) {
    let mut cfg = store().lock().unwrap_or_else(|e| e.into_inner());
    if let Some(t) = cfg.themes.iter_mut().find(|t| t.id == theme_id) {
        let ext = ext.trim_start_matches('.').to_lowercase();
        match path {
            Some(p) => {
                t.extension_icons.insert(ext, p);
            }
            None => {
                t.extension_icons.remove(&ext);
            }
        }
    }
    persist(&cfg);
}

/// Todos los íconos que YA se usan en cualquier tema (deduplicados por
/// ruta) — para poder elegir "uno que ya esté en otro tema" al armar uno
/// nuevo, en vez de tener que ir a buscar el archivo de imagen de nuevo.
#[derive(Serialize, Clone, Debug)]
pub struct IconInUse {
    pub path: String,
    pub theme_name: String,
    pub slot_label: String,
}

pub fn list_icons_in_use() -> Vec<IconInUse> {
    let cfg = store().lock().unwrap_or_else(|e| e.into_inner());
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for t in cfg.themes.iter().filter(|t| !t.id.starts_with("builtin-")) {
        for (slot, path) in &t.folder_icons {
            if seen.insert(path.clone()) {
                let label = FOLDER_SLOTS.iter().find(|(k, _)| *k == slot).map(|(_, l)| *l).unwrap_or(slot.as_str());
                out.push(IconInUse { path: path.clone(), theme_name: t.name.clone(), slot_label: label.to_string() });
            }
        }
        for (ext, path) in &t.extension_icons {
            if seen.insert(path.clone()) {
                out.push(IconInUse { path: path.clone(), theme_name: t.name.clone(), slot_label: format!(".{ext}") });
            }
        }
    }
    out
}

/// Ícono de carpeta especial según el tema ACTIVO — None si no hay tema
/// activo o no define nada para ese slot (quien llama cae al de siempre).
pub fn active_folder_icon(slot: &str) -> Option<String> {
    let cfg = store().lock().unwrap_or_else(|e| e.into_inner());
    let id = cfg.active_id.as_ref()?;
    cfg.themes.iter().find(|t| &t.id == id)?.folder_icons.get(slot).cloned()
}

/// Ícono de extensión según el tema ACTIVO.
pub fn active_extension_icon(ext: &str) -> Option<String> {
    let cfg = store().lock().unwrap_or_else(|e| e.into_inner());
    let id = cfg.active_id.as_ref()?;
    cfg.themes.iter().find(|t| &t.id == id)?.extension_icons.get(&ext.to_lowercase()).cloned()
}

