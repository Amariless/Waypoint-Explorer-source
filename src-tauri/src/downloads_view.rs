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
                })
                .collect()
        })
        .unwrap_or_default()
}

fn steam_games() -> Vec<InstalledItem> {
    for candidate in [
        home().join(".local/share/Steam/steamapps/common"),
        home().join(".steam/steam/steamapps/common"),
        home().join(".steam/root/steamapps/common"),
    ] {
        if candidate.is_dir() {
            return list_child_dirs(&candidate);
        }
    }
    Vec::new()
}

fn heroic_games() -> Vec<InstalledItem> {
    for candidate in [home().join("Games/Heroic"), home().join("Juegos/Heroic")] {
        if candidate.is_dir() {
            return list_child_dirs(&candidate);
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
                Some(InstalledItem { name, path: format!("flatpak://{app_id}") })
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
