// Íconos REALES del tema instalado (Breeze en KDE), no glifos genéricos
// dibujados a mano — spec freedesktop de icon themes, vía el crate
// `freedesktop-icons`. Cachea por (nombre, tamaño) porque se resuelve una
// vez por CADA archivo de una carpeta y las mismas extensiones se repiten
// todo el tiempo (buscar en disco el tema entero cada vez sería carísimo).

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

fn cache() -> &'static Mutex<HashMap<String, Option<String>>> {
    static CACHE: OnceLock<Mutex<HashMap<String, Option<String>>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// KDE guarda el tema de íconos activo en kdeglobals — Breeze es el de
/// fábrica de Plasma, así que es un fallback razonable si no se puede leer
/// (usuario con Plasma sin tocar esa config, u otro entorno).
fn active_theme() -> String {
    let home = std::env::var("HOME").unwrap_or_default();
    if let Ok(content) = std::fs::read_to_string(format!("{home}/.config/kdeglobals")) {
        let mut in_icons = false;
        for line in content.lines() {
            let line = line.trim();
            if line.starts_with('[') {
                in_icons = line == "[Icons]";
                continue;
            }
            if in_icons {
                if let Some(v) = line.strip_prefix("Theme=") {
                    return v.trim().to_string();
                }
            }
        }
    }
    "breeze".to_string()
}

/// Devuelve la ruta a un archivo de ícono de verdad, o None si ni el tema
/// activo ni hicolor (el fallback universal de la spec) lo tienen.
pub fn resolve(icon_name: &str, size: u16) -> Option<String> {
    if icon_name.is_empty() {
        return None;
    }
    // Ya es una ruta absoluta (Icon=/ruta/completa en un .desktop, o un
    // ícono elegido a mano) — no hay nada que resolver.
    if icon_name.starts_with('/') {
        return Some(icon_name.to_string());
    }
    let key = format!("{icon_name}@{size}");
    if let Some(hit) = cache().lock().unwrap().get(&key) {
        return hit.clone();
    }
    let theme = active_theme();
    let found = freedesktop_icons::lookup(icon_name)
        .with_size(size)
        .with_theme(&theme)
        .find()
        .or_else(|| freedesktop_icons::lookup(icon_name).with_size(size).with_theme("hicolor").find())
        .map(|p| p.to_string_lossy().to_string());
    cache().lock().unwrap().insert(key, found.clone());
    found
}

#[tauri::command]
pub fn resolve_icon(name: String, size: u16) -> Option<String> {
    resolve(&name, size)
}

/// Sirve un ícono como data: URL en vez de por el protocolo asset:// de
/// Tauri. Bug real (no un límite conocido de la spec, algo puntual de esta
/// versión): con `security.assetProtocol.scope` en "**" el propio Tauri
/// rechazaba rutas de `/usr/share/icons/**` igual, con "asset protocol not
/// configured to allow the path" en el log — ni agregando esa carpeta
/// explícita al scope se solucionó. En vez de perseguir ese bug más,
/// mandamos los bytes directo por IPC (los íconos son chicos, esto no
/// pesa nada) y nos salteamos el protocolo asset entero para este caso.
#[tauri::command]
pub fn read_icon_data_url(path: String) -> Result<String, String> {
    use base64::Engine;
    let bytes = std::fs::read(&path).map_err(|e| format!("No se pudo leer '{path}': {e}"))?;
    let lower = path.to_lowercase();
    let mime = if lower.ends_with(".svg") {
        "image/svg+xml"
    } else if lower.ends_with(".png") {
        "image/png"
    } else if lower.ends_with(".xpm") {
        "image/x-xpixmap"
    } else if lower.ends_with(".ico") {
        // "image/x-icon" (no el "image/vnd.microsoft.icon" oficial de IANA)
        // es el que todos los motores de renderizado reconocen de verdad
        // para decodificar un .ico en un <img> — confirmado que WebKit lo
        // soporta nativo, no hace falta convertir a PNG en el backend.
        "image/x-icon"
    } else if lower.ends_with(".jpg") || lower.ends_with(".jpeg") {
        "image/jpeg"
    } else if lower.ends_with(".gif") {
        "image/gif"
    } else if lower.ends_with(".webp") {
        "image/webp"
    } else if lower.ends_with(".bmp") {
        "image/bmp"
    } else if lower.ends_with(".avif") {
        "image/avif"
    } else {
        "application/octet-stream"
    };
    let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
    Ok(format!("data:{mime};base64,{b64}"))
}

/// Mapa mimetype→ícono-genérico que ya trae instalado el sistema
/// (`shared-mime-info`) — cubre casos donde el nombre "directo" (mime con
/// '/' cambiado por '-') no existe en ningún tema pero SÍ hay un genérico
/// razonable (ej. "application/x-blender" no tiene ícono propio en Breeze,
/// pero el archivo de generic-icons sabe que le corresponde uno de tipo
/// "application-x-executable" o similar).
fn generic_icons_map() -> &'static HashMap<String, String> {
    static MAP: OnceLock<HashMap<String, String>> = OnceLock::new();
    MAP.get_or_init(|| {
        let mut map = HashMap::new();
        if let Ok(content) = std::fs::read_to_string("/usr/share/mime/generic-icons") {
            for line in content.lines() {
                if let Some((mime, icon)) = line.split_once(':') {
                    map.insert(mime.trim().to_string(), icon.trim().to_string());
                }
            }
        }
        map
    })
}

/// Nombre de ícono más probable para un mimetype — no garantiza que
/// EXISTA en el tema instalado, eso lo confirma `resolve()` después.
pub fn icon_name_for_mime(mime: &str) -> String {
    let direct = mime.replace('/', "-");
    if resolve(&direct, 48).is_some() {
        return direct;
    }
    if let Some(generic) = generic_icons_map().get(mime) {
        if resolve(generic, 48).is_some() {
            return generic.clone();
        }
    }
    let category = mime.split('/').next().unwrap_or("");
    match category {
        "image" => "image-x-generic",
        "audio" => "audio-x-generic",
        "video" => "video-x-generic",
        "text" => "text-x-generic",
        "font" => "font-x-generic",
        "application" => "application-x-generic",
        _ => "unknown",
    }
    .to_string()
}


