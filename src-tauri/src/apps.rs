// Integración con apps instaladas vía archivos .desktop (spec freedesktop):
// listar, renombrar (para diferenciar launchers confusos como "Actualizar"
// vs la app en sí), crear accesos directos, e íconos custom de carpeta.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

fn system_app_dirs() -> Vec<PathBuf> {
    vec![
        PathBuf::from("/usr/share/applications"),
        PathBuf::from("/usr/local/share/applications"),
        PathBuf::from("/var/lib/flatpak/exports/share/applications"),
    ]
}

fn user_app_dir() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".into());
    let dir = PathBuf::from(home).join(".local/share/applications");
    let _ = fs::create_dir_all(&dir);
    dir
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct AppEntry {
    pub id: String, // nombre de archivo, ej "org.gnome.Nautilus.desktop"
    pub name: String,
    pub original_name: String,
    pub exec: String,
    pub icon: Option<String>,
    pub icon_path: Option<String>, // ícono ya resuelto contra el tema instalado
    pub categories: Vec<String>,
    pub mime_types: Vec<String>, // para "Abrir con..." — qué archivos declara poder abrir
    pub no_display: bool,
    pub path: String,
    pub is_user_override: bool,
    pub is_flatpak: bool,
}

fn parse_desktop_file(path: &Path) -> Option<AppEntry> {
    let content = fs::read_to_string(path).ok()?;
    let mut in_entry = false;
    let mut fields: HashMap<String, String> = HashMap::new();
    for line in content.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_entry = line == "[Desktop Entry]";
            continue;
        }
        if !in_entry || line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some((k, v)) = line.split_once('=') {
            // Ignora variantes localizadas (Name[es]=...) — nos quedamos
            // con la clave "canónica" sin corchetes.
            if !k.contains('[') {
                fields.insert(k.trim().to_string(), v.trim().to_string());
            }
        }
    }
    let name = fields.get("Name")?.clone();
    let type_ = fields.get("Type").cloned().unwrap_or_default();
    if type_ != "Application" {
        return None;
    }
    let id = path.file_name()?.to_string_lossy().to_string();
    let icon = fields.get("Icon").cloned();
    let icon_path = icon.as_deref().and_then(|n| crate::icon_resolve::resolve(n, 48));
    Some(AppEntry {
        id,
        name: name.clone(),
        original_name: name,
        exec: fields.get("Exec").cloned().unwrap_or_default(),
        icon,
        icon_path,
        categories: fields
            .get("Categories")
            .map(|c| c.split(';').filter(|s| !s.is_empty()).map(String::from).collect())
            .unwrap_or_default(),
        mime_types: fields
            .get("MimeType")
            .map(|c| c.split(';').filter(|s| !s.is_empty()).map(String::from).collect())
            .unwrap_or_default(),
        no_display: fields.get("NoDisplay").map(|v| v == "true").unwrap_or(false),
        path: path.to_string_lossy().to_string(),
        is_user_override: false,
        is_flatpak: path.to_string_lossy().contains("/flatpak/"),
    })
}

#[tauri::command]
pub fn list_apps() -> Vec<AppEntry> {
    let mut by_id: HashMap<String, AppEntry> = HashMap::new();
    for dir in system_app_dirs() {
        if let Ok(read) = fs::read_dir(&dir) {
            for entry in read.flatten() {
                if entry.path().extension().and_then(|e| e.to_str()) != Some("desktop") {
                    continue;
                }
                if let Some(app) = parse_desktop_file(&entry.path()) {
                    by_id.insert(app.id.clone(), app);
                }
            }
        }
    }
    // Los overrides del usuario (mismo filename) pisan al del sistema y
    // marcan is_user_override para que la UI muestre "renombrado".
    if let Ok(read) = fs::read_dir(user_app_dir()) {
        for entry in read.flatten() {
            if entry.path().extension().and_then(|e| e.to_str()) != Some("desktop") {
                continue;
            }
            if let Some(mut app) = parse_desktop_file(&entry.path()) {
                if let Some(system) = by_id.get(&app.id) {
                    app.original_name = system.original_name.clone();
                    app.is_user_override = app.name != app.original_name;
                }
                by_id.insert(app.id.clone(), app);
            }
        }
    }
    let mut list: Vec<AppEntry> = by_id
        .into_values()
        .filter(|a| !a.no_display)
        .collect();
    list.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    list
}

/// Reescribe el .desktop completo cambiando UNA clave (Name= o Icon=),
/// guardado como override local (spec XDG: un archivo con el mismo nombre
/// en ~/.local/share/applications tapa al del sistema sin tocar el
/// original). Compartido por rename_app y set_app_icon.
fn write_desktop_override(id: &str, key: &str, value: &str) -> Result<(), String> {
    let source = find_source_desktop(id).ok_or("No se encontró la app")?;
    let content = fs::read_to_string(&source).map_err(|e| e.to_string())?;
    let prefix = format!("{key}=");
    let mut out = String::new();
    let mut replaced = false;
    let mut in_entry = false;
    for line in content.lines() {
        if line.starts_with('[') {
            in_entry = line.trim() == "[Desktop Entry]";
            out.push_str(line);
            out.push('\n');
            continue;
        }
        if in_entry && line.starts_with(&prefix) {
            out.push_str(&format!("{prefix}{value}\n"));
            replaced = true;
            continue;
        }
        out.push_str(line);
        out.push('\n');
    }
    if !replaced {
        out.push_str(&format!("{prefix}{value}\n"));
    }
    let dest = user_app_dir().join(id);
    fs::write(&dest, out).map_err(|e| e.to_string())?;
    refresh_desktop_database();
    Ok(())
}

#[tauri::command]
pub fn rename_app(id: String, new_name: String) -> Result<(), String> {
    write_desktop_override(&id, "Name", &new_name)
}

/// Ícono custom para una app instalada (.ico/.png/svg elegido a mano).
/// Mismo override local que rename_app — no toca el paquete original.
#[tauri::command]
pub fn set_app_icon(id: String, icon_path: String) -> Result<(), String> {
    write_desktop_override(&id, "Icon", &icon_path)
}

/// Borra el override completo (nombre Y ícono, van juntos en el mismo
/// archivo) — vuelve todo a como lo instaló el paquete original.
#[tauri::command]
pub fn reset_app_name(id: String) -> Result<(), String> {
    let dest = user_app_dir().join(&id);
    if dest.exists() {
        fs::remove_file(&dest).map_err(|e| e.to_string())?;
    }
    refresh_desktop_database();
    Ok(())
}

fn find_source_desktop(id: &str) -> Option<PathBuf> {
    let user = user_app_dir().join(id);
    if user.exists() {
        return Some(user);
    }
    for dir in system_app_dirs() {
        let candidate = dir.join(id);
        if candidate.exists() {
            return Some(candidate);
        }
    }
    None
}

fn refresh_desktop_database() {
    // Best-effort en los dos mecanismos de refresco que existen (GNOME/
    // freedesktop genérico vs. KDE) — el que no aplique al entorno del
    // usuario simplemente no está instalado y falla en silencio. El
    // override igual queda escrito en disco y la mayoría de los launchers
    // lo recogen solos en el próximo refresh de todos modos.
    let _ = std::process::Command::new("update-desktop-database")
        .arg(user_app_dir())
        .output();
    let _ = std::process::Command::new("kbuildsycoca6").output();
    let _ = std::process::Command::new("kbuildsycoca5").output();
}

/// Crea un acceso directo .desktop apuntando a un archivo o carpeta.
#[tauri::command]
pub fn create_shortcut(target_path: String, name: String, save_dir: String) -> Result<String, String> {
    let is_dir = Path::new(&target_path).is_dir();
    let icon = if is_dir { "folder" } else { "text-x-generic" };
    let content = format!(
        "[Desktop Entry]\nType=Application\nName={name}\nExec=xdg-open \"{target_path}\"\nIcon={icon}\nTerminal=false\nX-Explorador-Shortcut=true\n"
    );
    let dest_dir = PathBuf::from(&save_dir);
    fs::create_dir_all(&dest_dir).map_err(|e| e.to_string())?;
    let dest = dest_dir.join(format!("{name}.desktop"));
    fs::write(&dest, content).map_err(|e| e.to_string())?;
    let mut perms = fs::metadata(&dest).map_err(|e| e.to_string())?.permissions();
    use std::os::unix::fs::PermissionsExt;
    perms.set_mode(0o755);
    fs::set_permissions(&dest, perms).map_err(|e| e.to_string())?;
    // GNOME Files marca los .desktop nuevos como "no confiable" hasta que
    // se confirme una vez — esto lo hace de entrada para que funcione con
    // un solo click, igual que si el usuario le diera "Confiar y lanzar".
    let _ = std::process::Command::new("gio")
        .args(["set", &dest.to_string_lossy(), "metadata::trusted", "true"])
        .output();
    Ok(dest.to_string_lossy().to_string())
}

/// Ícono custom de carpeta. Escribe un `.directory` adentro de la carpeta
/// (spec freedesktop, es lo que lee Dolphin/KDE — confirmado: este entorno
/// es KDE Plasma, no GNOME) y ADEMÁS intenta `gio set metadata::custom-icon`
/// por si el usuario también abre la carpeta con Nautilus en otra máquina.
/// Ninguno de los dos falla si el otro mecanismo no aplica.
#[tauri::command]
pub fn set_folder_icon(path: String, icon_path: String) -> Result<(), String> {
    let dotdir = Path::new(&path).join(".directory");
    let content = format!("[Desktop Entry]\nIcon={icon_path}\n");
    fs::write(&dotdir, content).map_err(|e| format!("No se pudo escribir .directory: {e}"))?;

    let uri = format!("file://{icon_path}");
    let _ = std::process::Command::new("gio")
        .args(["set", &path, "metadata::custom-icon", &uri])
        .output();
    Ok(())
}

#[tauri::command]
pub fn clear_folder_icon(path: String) -> Result<(), String> {
    let dotdir = Path::new(&path).join(".directory");
    if dotdir.exists() {
        let _ = fs::remove_file(&dotdir);
    }
    let _ = std::process::Command::new("gio")
        .args(["set", "-t", "unset", &path, "metadata::custom-icon"])
        .output();
    Ok(())
}

/// Lanza una app instalada a partir de su línea Exec= (tal cual la trae
/// `list_apps`). Se corre a través de `sh -c` en vez de parsear el
/// quoting a mano — es lo mismo que hace un launcher de verdad, y el Exec
/// viene de un .desktop ya instalado en el sistema (confiable, no es
/// input arbitrario de un usuario ni de la red).
#[tauri::command]
pub fn launch_app(exec: String) -> Result<(), String> {
    // Códigos de campo (%f, %U, %i, %c, %k...) sin sentido acá porque no
    // hay ningún archivo/URL que pasarle — se sacan tal cual.
    let cleaned: String = exec
        .split_whitespace()
        .filter(|tok| !(tok.starts_with('%') && tok.len() == 2))
        .collect::<Vec<_>>()
        .join(" ");
    if cleaned.trim().is_empty() {
        return Err("La app no tiene un comando Exec= válido".into());
    }
    std::process::Command::new("sh")
        .arg("-c")
        .arg(&cleaned)
        .spawn()
        .map_err(|e| format!("No se pudo lanzar: {e}"))?;
    Ok(())
}

/// Apps que declaran poder abrir un mimetype dado — para el menú "Abrir
/// con...". No filtra por NoDisplay (una app "de sistema" sin ícono en el
/// menú puede igual servir para abrir un tipo de archivo puntual).
#[tauri::command]
pub fn list_apps_for_mime(mime: String) -> Vec<AppEntry> {
    list_apps_including_hidden()
        .into_iter()
        .filter(|a| a.mime_types.iter().any(|m| m == &mime))
        .collect()
}

/// Con qué app se abre este tipo de archivo AHORA MISMO — para la pestaña
/// "General" de Propiedades ("Abrir con", como cualquier explorador de
/// verdad). Es una asociación por MIMETYPE (spec freedesktop), no por
/// archivo puntual — cambiarla afecta a todos los archivos de ese tipo.
#[tauri::command]
pub fn get_default_app_for_mime(mime: String) -> Option<AppEntry> {
    let output = std::process::Command::new("xdg-mime").args(["query", "default", &mime]).output().ok()?;
    if !output.status.success() {
        return None;
    }
    let id = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if id.is_empty() {
        return None;
    }
    list_apps_including_hidden().into_iter().find(|a| a.id == id)
}

#[tauri::command]
pub fn set_default_app_for_mime(mime: String, desktop_id: String) -> Result<(), String> {
    let status = std::process::Command::new("xdg-mime")
        .args(["default", &desktop_id, &mime])
        .status()
        .map_err(|e| format!("No se pudo ejecutar xdg-mime: {e}"))?;
    if !status.success() {
        return Err("xdg-mime no pudo aplicar el cambio".into());
    }
    Ok(())
}

fn list_apps_including_hidden() -> Vec<AppEntry> {
    let mut by_id: HashMap<String, AppEntry> = HashMap::new();
    for dir in system_app_dirs() {
        if let Ok(read) = fs::read_dir(&dir) {
            for entry in read.flatten() {
                if entry.path().extension().and_then(|e| e.to_str()) != Some("desktop") {
                    continue;
                }
                if let Some(app) = parse_desktop_file(&entry.path()) {
                    by_id.insert(app.id.clone(), app);
                }
            }
        }
    }
    if let Ok(read) = fs::read_dir(user_app_dir()) {
        for entry in read.flatten() {
            if entry.path().extension().and_then(|e| e.to_str()) != Some("desktop") {
                continue;
            }
            if let Some(app) = parse_desktop_file(&entry.path()) {
                by_id.insert(app.id.clone(), app);
            }
        }
    }
    by_id.into_values().collect()
}

/// Igual que launch_app pero sustituyendo el/los código(s) de campo por la
/// ruta del archivo de verdad (%f/%F/%u/%U) — si el Exec no tiene ninguno
/// (poco común pero pasa), se lo agrega al final.
#[tauri::command]
pub fn open_with(exec: String, file_path: String) -> Result<(), String> {
    let quoted = format!("'{}'", file_path.replace('\'', "'\\''"));
    let mut has_field_code = false;
    let mut tokens: Vec<String> = Vec::new();
    for tok in exec.split_whitespace() {
        if tok.starts_with('%') && tok.len() == 2 {
            if matches!(tok, "%f" | "%F" | "%u" | "%U") {
                tokens.push(quoted.clone());
                has_field_code = true;
            }
            // otros códigos (%i, %c, %k...) no aplican acá, se sacan
        } else {
            tokens.push(tok.to_string());
        }
    }
    if !has_field_code {
        tokens.push(quoted);
    }
    let cmd = tokens.join(" ");
    std::process::Command::new("sh")
        .arg("-c")
        .arg(&cmd)
        .spawn()
        .map_err(|e| format!("No se pudo abrir: {e}"))?;
    Ok(())
}

/// "Buscar otra aplicación..." — el usuario elige un ejecutable a mano
/// (no listado como app instalada) y se lo pasa el archivo como argumento.
#[tauri::command]
pub fn open_with_custom_binary(binary_path: String, file_path: String) -> Result<(), String> {
    std::process::Command::new(&binary_path)
        .arg(&file_path)
        .spawn()
        .map_err(|e| format!("No se pudo abrir: {e}"))?;
    Ok(())
}

/// Paquete pacman dueño de un .desktop, si lo hay — usado para armar el
/// comando de desinstalación real en vez de adivinar.
#[tauri::command]
pub fn get_owning_package(desktop_path: String) -> Option<String> {
    let output = std::process::Command::new("pacman")
        .args(["-Qoq", &desktop_path])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let name = String::from_utf8_lossy(&output.stdout).lines().next()?.trim().to_string();
    if name.is_empty() {
        None
    } else {
        Some(name)
    }
}

/// Desinstala una app. Nunca corre nada con privilegios por su cuenta:
/// para paquetes de pacman (necesitan sudo) abre una terminal con el
/// comando ya escrito para que el usuario confirme con su propia
/// contraseña — pacman además pide su propia confirmación Y/n antes de
/// borrar nada, así que hay dos frenos de mano antes de que pase algo.
/// Flatpak sí se puede correr directo (no pide root en la instalación
/// típica por usuario).
#[tauri::command]
pub fn uninstall_app(id: String, is_flatpak: bool) -> Result<String, String> {
    if is_flatpak {
        let app_id = id.trim_end_matches(".desktop");
        let status = std::process::Command::new("flatpak")
            .args(["uninstall", "-y", app_id])
            .status()
            .map_err(|e| format!("No se pudo ejecutar flatpak: {e}"))?;
        return if status.success() {
            Ok("Desinstalada.".into())
        } else {
            Err("flatpak uninstall terminó con error".into())
        };
    }
    let desktop_path = find_source_desktop(&id).ok_or("No se encontró la app")?;
    let package = get_owning_package(desktop_path.to_string_lossy().to_string())
        .ok_or("No encontré qué paquete pacman la instaló — desinstalala a mano.")?;
    crate::terminal::open_terminal_with_command(&format!("sudo pacman -Rns {package}"))?;
    Ok(format!("Abrí una terminal con 'sudo pacman -Rns {package}' — confirmá ahí con tu contraseña."))
}
