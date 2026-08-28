// "Vista simple": en vez de mostrar la maraña real de carpetas que Linux
// (y las apps) van tirando solas, arma dos listas claras: lo que el
// usuario bajó a mano (~/Descargas) y las apps/juegos que quedaron
// instalados por steam/heroic/flatpak/appimage (con su nombre, no la
// carpeta técnica).

use crate::fs_ops::EntryMeta;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

fn home() -> PathBuf {
    PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| "/tmp".into()))
}

/// Lee XDG_DOWNLOAD_DIR de user-dirs.dirs si existe (así funciona aunque el
/// usuario tenga la carpeta en otro idioma o la haya movido), si no prueba
/// los nombres típicos.
fn downloads_dir() -> Option<PathBuf> {
    let config = home().join(".config/user-dirs.dirs");
    if let Ok(content) = fs::read_to_string(&config) {
        for line in content.lines() {
            if let Some(rest) = line.strip_prefix("XDG_DOWNLOAD_DIR=") {
                let cleaned = rest.trim().trim_matches('"').replace("$HOME", &home().to_string_lossy());
                let p = PathBuf::from(cleaned);
                if p.is_dir() {
                    return Some(p);
                }
            }
        }
    }
    for candidate in ["Descargas", "Downloads"] {
        let p = home().join(candidate);
        if p.is_dir() {
            return Some(p);
        }
    }
    None
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct AppGroup {
    pub source: String, // "Steam" | "Heroic" | "Flatpak" | "AppImage"
    pub items: Vec<InstalledItem>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct InstalledItem {
    pub name: String,
    pub path: String,
    pub icon_path: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct SimpleView {
    pub downloads_dir: Option<String>,
    pub downloads: Vec<EntryMeta>,
    pub installed: Vec<AppGroup>,
}

fn list_child_dirs(dir: &Path) -> Vec<InstalledItem> {
    fs::read_dir(dir)
        .map(|read| {
            read.flatten()
                .filter(|e| e.path().is_dir())
                .map(|e| InstalledItem {
                    name: e.file_name().to_string_lossy().to_string(),
                    path: e.path().to_string_lossy().to_string(),
                    icon_path: None,
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Valor de un campo de un .acf de Steam (formato VDF simple: pares
/// "clave"	"valor" con tabs de por medio) — no hace falta un parser de VDF
/// entero para esto, con leer línea por línea alcanza.
fn acf_field(content: &str, key: &str) -> Option<String> {
    let needle = format!("\"{key}\"");
    for line in content.lines() {
        if let Some(rest) = line.trim().strip_prefix(&needle) {
            let mut parts = rest.splitn(3, '"');
            if let Some(value) = parts.nth(1) {
                return Some(value.to_string());
            }
        }
    }
    None
}

/// Mapa "nombre de carpeta en steamapps/common/" → appid, leyendo los
/// appmanifest_*.acf que Steam deja al lado de common/. Con el appid se
/// puede pedir el ícono real que el propio Steam ya instaló en el tema de
/// íconos del sistema (steam_icon_<appid>, bajo ~/.local/share/icons/
/// hicolor/*/apps/ — lo hace solo para cada juego, no hay que ir a buscar
/// nada más raro como el caché de imágenes de la tienda).
fn steam_installdir_to_appid(steamapps: &Path) -> std::collections::HashMap<String, String> {
    let mut map = std::collections::HashMap::new();
    let Ok(read) = fs::read_dir(steamapps) else { return map };
    for entry in read.flatten() {
        let path = entry.path();
        let is_manifest = path
            .file_name()
            .and_then(|n| n.to_str())
            .map(|n| n.starts_with("appmanifest_") && n.ends_with(".acf"))
            .unwrap_or(false);
        if !is_manifest {
            continue;
        }
        let Ok(content) = fs::read_to_string(&path) else { continue };
        if let (Some(appid), Some(installdir)) = (acf_field(&content, "appid"), acf_field(&content, "installdir")) {
            map.insert(installdir, appid);
        }
    }
    map
}

/// Carpetas que Steam deja en steamapps/common/ que NO son juegos —
/// runtimes de compatibilidad (Proton, "SteamLinuxRuntime*") y librerías
/// compartidas que algunos juegos instalan aparte. Se cuelan ahí mismo
/// junto con los juegos de verdad, así que hay que filtrarlos a mano por
/// nombre (reporte real: "se están colando cosas como Steam Linux
/// Runtime/Proton - Experimental/Steamworks Shared").
fn is_steam_junk(name: &str) -> bool {
    let lower = name.to_lowercase();
    lower.starts_with("steamlinuxruntime")
        || lower.starts_with("steam linux runtime")
        || lower.starts_with("proton")
        || lower.contains("steamworks")
        || lower.contains("easyanticheat")
        || lower.contains("battleye")
}

fn steam_games() -> Vec<InstalledItem> {
    for steamapps in [
        home().join(".local/share/Steam/steamapps"),
        home().join(".steam/steam/steamapps"),
        home().join(".steam/root/steamapps"),
    ] {
        let common = steamapps.join("common");
        if !common.is_dir() {
            continue;
        }
        let installdir_to_appid = steam_installdir_to_appid(&steamapps);
        return list_child_dirs(&common)
            .into_iter()
            .filter(|item| !is_steam_junk(&item.name))
            .map(|mut item| {
                let dirname = Path::new(&item.path)
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or(&item.name);
                if let Some(appid) = installdir_to_appid.get(dirname) {
                    item.icon_path = crate::icon_resolve::resolve(&format!("steam_icon_{appid}"), 128);
                }
                item
            })
            .collect();
    }
    Vec::new()
}

/// install_path → ícono cacheado, leyendo el installed.json de legendary
/// (el launcher de Epic que usa Heroic por dentro) — el "app_name" que usa
/// como clave es EXACTAMENTE el nombre del archivo que Heroic ya dejó
/// bajado en ~/.config/heroic/icons/. Nada de esto aplica a GOG (otro
/// launcher adentro de Heroic, con su propio esquema) — se deja para más
/// adelante si hace falta, no hay ningún juego de GOG instalado para
/// probarlo bien ahora.
fn heroic_legendary_icons() -> std::collections::HashMap<String, String> {
    let mut map = std::collections::HashMap::new();
    let installed_json = home().join(".config/heroic/legendaryConfig/legendary/installed.json");
    let Ok(content) = fs::read_to_string(&installed_json) else { return map };
    let Ok(json) = serde_json::from_str::<serde_json::Value>(&content) else { return map };
    let Some(obj) = json.as_object() else { return map };
    let icons_dir = home().join(".config/heroic/icons");
    for (app_name, info) in obj {
        let Some(install_path) = info.get("install_path").and_then(|v| v.as_str()) else { continue };
        for ext in ["jpg", "jpeg", "png"] {
            let candidate = icons_dir.join(format!("{app_name}.{ext}"));
            if candidate.is_file() {
                map.insert(install_path.to_string(), candidate.to_string_lossy().to_string());
                break;
            }
        }
    }
    map
}

fn heroic_games() -> Vec<InstalledItem> {
    for candidate in [home().join("Games/Heroic"), home().join("Juegos/Heroic")] {
        if candidate.is_dir() {
            let icons = heroic_legendary_icons();
            return list_child_dirs(&candidate)
                .into_iter()
                // "Prefixes" es la carpeta fija donde Heroic guarda los
                // prefijos de Wine — no es un juego (reporte real).
                .filter(|item| !item.name.eq_ignore_ascii_case("prefixes"))
                .map(|mut item| {
                    item.icon_path = icons.get(&item.path).cloned();
                    item
                })
                .collect();
        }
    }
    Vec::new()
}

fn flatpak_apps() -> Vec<InstalledItem> {
    let output = std::process::Command::new("flatpak")
        .args(["list", "--app", "--columns=name,application"])
        .output();
    match output {
        Ok(o) if o.status.success() => String::from_utf8_lossy(&o.stdout)
            .lines()
            .filter_map(|line| {
                let mut parts = line.splitn(2, '\t');
                let name = parts.next()?.trim().to_string();
                let app_id = parts.next()?.trim().to_string();
                if name.is_empty() {
                    return None;
                }
                // Los Flatpak instalan su ícono en el tema del sistema con
                // el mismo nombre que el application id (spec de
                // freedesktop) — vale la pena probar antes de resignarse al
                // glifo genérico de "paquete".
                let icon_path = crate::icon_resolve::resolve(&app_id, 128);
                Some(InstalledItem { name, path: format!("flatpak://{app_id}"), icon_path })
            })
            .collect(),
        _ => Vec::new(),
    }
}

fn appimages() -> Vec<InstalledItem> {
    let mut out = Vec::new();
    for dir in [home().join("Applications"), home().join(".local/bin")] {
        if let Ok(read) = fs::read_dir(&dir) {
            for entry in read.flatten() {
                let p = entry.path();
                if p.extension().and_then(|e| e.to_str()).map(|e| e.eq_ignore_ascii_case("appimage")).unwrap_or(false) {
                    out.push(InstalledItem {
                        name: p.file_stem().unwrap_or_default().to_string_lossy().to_string(),
                        path: p.to_string_lossy().to_string(),
                        // El ícono de un AppImage está EMBEBIDO adentro del
                        // propio ejecutable (imagen SquashFS) — extraerlo
                        // implica montar/desempaquetar el AppImage, no hay
                        // atajo razonable acá. Se deja el glifo genérico.
                        icon_path: None,
                    });
                }
            }
        }
    }
    out
}

// Carpetas/archivos "de sistema" que un usuario normal no anda mirando
// dentro de Descargas cuando pide la vista simple (metadata de gestores de
// descarga, partes a medio bajar, etc).
const NOISE_NAMES: &[&str] = &[".~lock", "desktop.ini", ".directory"];
const NOISE_EXTENSIONS: &[&str] = &["part", "crdownload", "download"];

#[tauri::command]
pub fn get_simple_view() -> SimpleView {
    let dl_dir = downloads_dir();
    let downloads = dl_dir
        .as_ref()
        .and_then(|d| crate::fs_ops::list_dir(d.to_string_lossy().to_string()).ok())
        .unwrap_or_default()
        .into_iter()
        .filter(|e| {
            if NOISE_NAMES.iter().any(|n| e.name == *n) {
                return false;
            }
            if let Some(ext) = &e.extension {
                if NOISE_EXTENSIONS.contains(&ext.as_str()) {
                    return false;
                }
            }
            true
        })
        .collect();

    let mut installed = Vec::new();
    let steam = steam_games();
    if !steam.is_empty() {
        installed.push(AppGroup { source: "Steam".into(), items: steam });
    }
    let heroic = heroic_games();
    if !heroic.is_empty() {
        installed.push(AppGroup { source: "Heroic (Epic/GOG)".into(), items: heroic });
    }
    let flatpak = flatpak_apps();
    if !flatpak.is_empty() {
        installed.push(AppGroup { source: "Flatpak".into(), items: flatpak });
    }
    let appimg = appimages();
    if !appimg.is_empty() {
        installed.push(AppGroup { source: "AppImage".into(), items: appimg });
    }

    SimpleView {
        downloads_dir: dl_dir.map(|d| d.to_string_lossy().to_string()),
        downloads,
        installed,
    }
}
