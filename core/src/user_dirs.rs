// Carpetas especiales del usuario (Descargas, Documentos, Imágenes...) —
// leídas de ~/.config/user-dirs.dirs (spec xdg-user-dirs, la fuente de
// verdad real: respeta si el usuario las movió o las tiene en otro
// idioma), con fallback a los nombres típicos en español/inglés si el
// archivo no existe. Usado para: 1) el ícono especial de cada carpeta en
// el explorador, 2) el acceso rápido "Descargas" de la barra lateral.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

fn home() -> PathBuf {
    PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| "/tmp".into()))
}

/// Entradas útiles de `user-dirs.dirs`. Una que apunta a la carpeta personal no vale: así queda
/// una carpeta desactivada, y así la deja el sistema si al iniciar sesión no la encuentra (por
/// ejemplo, un disco que todavía no se había montado). Ahí se busca por el nombre de siempre.
fn parse_xdg_dirs(content: &str, home: &Path) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for line in content.lines() {
        let Some(rest) = line.trim().strip_prefix("XDG_") else { continue };
        let Some((key, val)) = rest.split_once('=') else { continue };
        let cleaned = val.trim().trim_matches('"').replace("$HOME", &home.to_string_lossy());
        // Sin la barra final: las rutas se comparan como texto (marca del panel lateral).
        let cleaned = cleaned.trim_end_matches('/').to_string();
        let dir = PathBuf::from(&cleaned);
        if dir != home && dir.is_dir() {
            map.insert(key.to_string(), cleaned);
        }
    }
    map
}

fn read_xdg_dirs() -> HashMap<String, String> {
    let home = home();
    fs::read_to_string(home.join(".config/user-dirs.dirs")).map(|c| parse_xdg_dirs(&c, &home)).unwrap_or_default()
}

fn resolve(map: &HashMap<String, String>, key: &str, candidates: &[&str]) -> Option<String> {
    if let Some(v) = map.get(key) {
        return Some(v.clone());
    }
    for name in candidates {
        let p = home().join(name);
        if p.is_dir() {
            return Some(p.to_string_lossy().to_string());
        }
    }
    None
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct UserDirs {
    pub home: String,
    pub desktop: Option<String>,
    pub download: Option<String>,
    pub documents: Option<String>,
    pub music: Option<String>,
    pub pictures: Option<String>,
    pub videos: Option<String>,
    pub public: Option<String>,
    pub templates: Option<String>,
}

/// A diferencia de `resolve()` (que solo devuelve una carpeta especial si
/// YA existe, para no inventar carpetas que el usuario no tiene), esto la
/// crea si hace falta — se usa cuando el usuario elige agregar su primera
/// plantilla y todavía no tiene ~/Plantillas.
fn templates_dir_ensure() -> PathBuf {
    let map = read_xdg_dirs();
    if let Some(p) = resolve(&map, "TEMPLATES_DIR", &["Plantillas", "Templates"]) {
        return PathBuf::from(p);
    }
    let dir = home().join("Plantillas");
    let _ = fs::create_dir_all(&dir);
    dir
}

/// Agrega un archivo existente a ~/Plantillas — de ahí en más aparece como
/// opción de "Nuevo: <nombre>" en el menú contextual de cualquier carpeta
/// (spec de plantillas de archivo de Nautilus/freedesktop: cualquier
/// archivo en esa carpeta especial es una plantilla, sin configuración
/// aparte). Es el camino real para "crear un .blend vacío como plantilla":
/// el usuario guarda un archivo vacío desde Blender una vez, lo agrega acá,
/// y a partir de ahí "Nuevo: escena.blend" copia ESE archivo válido, no un
/// archivo de 0 bytes que Blender no podría abrir.
/// Para listar qué plantillas hay ya guardadas (la app GTK arma un
/// selector "Nuevo desde plantilla…" con esto) — crea la carpeta si hace
/// falta, igual que `add_template`.
pub fn get_or_create_templates_dir() -> String {
    templates_dir_ensure().to_string_lossy().to_string()
}

pub fn add_template(source_path: String, name: String) -> Result<String, String> {
    let dir = templates_dir_ensure();
    let dest = dir.join(&name);
    if dest.exists() {
        return Err(format!("Ya existe una plantilla llamada '{name}'"));
    }
    fs::copy(&source_path, &dest).map_err(|e| e.to_string())?;
    Ok(dest.to_string_lossy().to_string())
}

pub fn get_user_dirs() -> UserDirs {
    let map = read_xdg_dirs();
    UserDirs {
        home: home().to_string_lossy().to_string(),
        desktop: resolve(&map, "DESKTOP_DIR", &["Escritorio", "Desktop"]),
        download: resolve(&map, "DOWNLOAD_DIR", &["Descargas", "Downloads"]),
        documents: resolve(&map, "DOCUMENTS_DIR", &["Documentos", "Documents"]),
        music: resolve(&map, "MUSIC_DIR", &["Música", "Music"]),
        pictures: resolve(&map, "PICTURES_DIR", &["Imágenes", "Pictures"]),
        videos: resolve(&map, "VIDEOS_DIR", &["Vídeos", "Videos"]),
        public: resolve(&map, "PUBLICSHARE_DIR", &["Público", "Public"]),
        templates: resolve(&map, "TEMPLATES_DIR", &["Plantillas", "Templates"]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn una_carpeta_que_apunta_a_la_personal_no_cuenta() {
        let home = std::env::temp_dir().join(format!("waypoint-dirs-{}", std::process::id()));
        fs::create_dir_all(home.join("Musica")).unwrap();
        let map = parse_xdg_dirs("XDG_DOWNLOAD_DIR=\"$HOME/\"\nXDG_VIDEOS_DIR=\"$HOME\"\nXDG_MUSIC_DIR=\"$HOME/Musica/\"\n", &home);
        assert!(!map.contains_key("DOWNLOAD_DIR"));
        assert!(!map.contains_key("VIDEOS_DIR"));
        assert_eq!(map["MUSIC_DIR"], home.join("Musica").to_string_lossy());
        fs::remove_dir_all(&home).unwrap();
    }
}
