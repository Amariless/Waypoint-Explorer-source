// Integración con apps instaladas vía archivos .desktop (spec freedesktop):
// listar, renombrar (para diferenciar launchers confusos como "Actualizar"
// vs la app en sí), crear accesos directos, e íconos custom de carpeta.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

fn system_app_dirs() -> Vec<PathBuf> {
    let home = std::env::var("HOME").unwrap_or_default();
    vec![
        PathBuf::from("/usr/share/applications"),
        PathBuf::from("/usr/local/share/applications"),
        PathBuf::from("/var/lib/flatpak/exports/share/applications"),
        // Flatpak instalado con --user (no todo el mundo, ver
        // downloads_view::flatpak_desktop_path, que ya mira las dos
        // rutas) — faltaba acá, así que renombrar un Flatpak de usuario
        // fallaba en silencio ("No se encontró la app", nunca mostrado:
        // ver installed_apps.rs, el Result se descarta).
        PathBuf::from(home).join(".local/share/flatpak/exports/share/applications"),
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
    let icon_path = icon.as_deref().and_then(|n| crate::icon_resolve::resolve_app_icon(n, 48));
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

/// Escaneo real de TODOS los .desktop instalados (sistema + override local
/// del usuario) — compartido por list_apps() y list_apps_including_hidden(),
/// que antes eran dos copias casi idénticas de esta misma lógica (una sin
/// el filtro de NoDisplay). Sigue siendo un escaneo completo del disco
/// cada vez que se llama — quien necesite UNA sola app por id ya conocido
/// tiene que usar get_app_by_id en vez de esto (ver ahí el motivo).
fn scan_apps() -> HashMap<String, AppEntry> {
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
    by_id
}

pub fn list_apps() -> Vec<AppEntry> {
    let mut list: Vec<AppEntry> = scan_apps().into_values().filter(|a| !a.no_display).collect();
    list.sort_by_key(|a| a.name.to_lowercase());
    list
}

/// Una sola app por id ya conocido — O(1) contra el disco (un solo
/// .desktop leído) en vez del escaneo completo de TODAS las apps
/// instaladas que hacía falta antes solo para encontrar una que ya se
/// sabía cuál era (bug real de rendimiento: lanzar una app desde "vista
/// simple" volvía a parsear cada .desktop del sistema entero).
pub fn get_app_by_id(id: &str) -> Option<AppEntry> {
    find_source_desktop(id).and_then(|p| parse_desktop_file(&p))
}

/// Reescribe el .desktop cambiando UNA clave (Name= o Icon=),
/// guardado como override local (spec XDG: un archivo con el mismo nombre
/// en ~/.local/share/applications tapa al del sistema sin tocar el
/// original). Compartido por rename_app y set_app_icon.
///
/// La edición la hace replace_desktop_key (más abajo, el mismo que usa el
/// .directory de carpetas): si la clave no existe, se agrega al FINAL de la
/// sección [Desktop Entry] — antes se appendeaba al EOF del archivo, y con
/// un .desktop que traiga secciones [Desktop Action] al final (los menús
/// "abrir con" de muchas apps) la clave caía en la sección equivocada.
fn write_desktop_override(id: &str, key: &str, value: &str) -> Result<(), String> {
    let source = find_source_desktop(id).ok_or("No se encontró la app")?;
    let content = fs::read_to_string(&source).map_err(|e| e.to_string())?;
    let out = replace_desktop_key(&content, key, value);
    let dest = user_app_dir().join(id);
    fs::write(&dest, out).map_err(|e| e.to_string())?;
    refresh_desktop_database();
    Ok(())
}

pub fn rename_app(id: String, new_name: String) -> Result<(), String> {
    write_desktop_override(&id, "Name", &new_name)
}

/// Ícono custom para una app instalada (.ico/.png/svg elegido a mano).
/// Mismo override local que rename_app — no toca el paquete original.
pub fn set_app_icon(id: String, icon_path: String) -> Result<(), String> {
    write_desktop_override(&id, "Icon", &icon_path)
}

/// Borra el override completo (nombre Y ícono, van juntos en el mismo
/// archivo) — vuelve todo a como lo instaló el paquete original.
pub fn reset_app_name(id: String) -> Result<(), String> {
    let dest = user_app_dir().join(&id);
    if dest.exists() {
        fs::remove_file(&dest).map_err(|e| e.to_string())?;
    }
    refresh_desktop_database();
    Ok(())
}

/// Solo mira los directorios del SISTEMA (nunca el override local de
/// rename_app/set_app_icon) — hace falta aparte de find_source_desktop
/// porque un override local (renombrar/cambiar ícono de una app) tapa al
/// .desktop real con uno en ~/.local/share/applications que pacman NUNCA
/// es dueño de él; usar find_source_desktop acá rompía "Desinstalar" en
/// cualquier app que el usuario hubiera renombrado antes (bug real:
/// zapzap renombrada → "No encontré qué paquete pacman la instaló").
fn find_system_desktop(id: &str) -> Option<PathBuf> {
    for dir in system_app_dirs() {
        let candidate = dir.join(id);
        if candidate.exists() {
            return Some(candidate);
        }
    }
    None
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

/// Valor de `Name=` (sin traducir) de la sección [Desktop Entry].
fn desktop_base_name(content: &str) -> Option<String> {
    let mut in_entry = false;
    for line in content.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_entry = line == "[Desktop Entry]";
        } else if in_entry {
            if let Some(v) = line.strip_prefix("Name=") {
                return Some(v.trim().to_string());
            }
        }
    }
    None
}

/// Arregla renombrados hechos ANTES de que rename_app descartara las
/// variantes traducidas (`Name[es]=`): KDE muestra la traducción antes que
/// `Name=`, así que esas apps seguían apareciendo con el nombre viejo en el
/// buscador. Solo toca overrides del usuario cuyo nombre base YA difiere del
/// original del sistema (o sea, que el usuario renombró) y que todavía
/// arrastran traducciones. Idempotente: corre barato en cada arranque.
pub fn migrate_localized_name_overrides() {
    let Ok(read) = fs::read_dir(user_app_dir()) else { return };
    let mut changed = false;
    for entry in read.flatten() {
        let path = entry.path();
        let Some(id) = path.file_name().map(|n| n.to_string_lossy().to_string()) else { continue };
        if !id.ends_with(".desktop") {
            continue;
        }
        let Some(system) = system_app_dirs().into_iter().map(|d| d.join(&id)).find(|p| p.exists()) else { continue };
        let (Ok(user_content), Ok(system_content)) = (fs::read_to_string(&path), fs::read_to_string(&system)) else { continue };
        if !user_content.lines().any(|l| l.starts_with("Name[")) {
            continue;
        }
        let (Some(user_name), Some(system_name)) = (desktop_base_name(&user_content), desktop_base_name(&system_content)) else { continue };
        if user_name == system_name {
            continue; // nunca fue renombrada
        }
        let fixed = replace_desktop_key(&user_content, "Name", &user_name);
        if fs::write(&path, fixed).is_ok() {
            changed = true;
        }
    }
    if changed {
        refresh_desktop_database();
    }
}

fn refresh_desktop_database() {
    // Best-effort en los dos mecanismos de refresco que existen (GNOME/
    // freedesktop genérico vs. KDE) — el que no aplique al entorno del
    // usuario simplemente no está instalado y falla en silencio. El
    // override igual queda escrito en disco y la mayoría de los launchers
    // lo recogen solos en el próximo refresh de todos modos.
    //
    // SPAWN sin esperar (no .output()): esto corre en el handler del
    // renombrado de una app — update-desktop-database + kbuildsycoca6/5 son
    // 3 procesos de ~0.5-2 s en total y esperaban con la ventana congelada
    // (bug real de rendimiento). Nadie consume su resultado. (El reaping de
    // los zombies que dejan lo resuelve el SIGCHLD/SIG_IGN global, ver
    // main().)
    let _ = crate::fs_ops::spawn_detached({
        let mut c = std::process::Command::new("update-desktop-database");
        c.arg(user_app_dir());
        c
    });
    let _ = crate::fs_ops::spawn_detached(std::process::Command::new("kbuildsycoca6"));
    let _ = crate::fs_ops::spawn_detached(std::process::Command::new("kbuildsycoca5"));
}

/// Escapa un valor para meterlo en el Exec= de un .desktop entre comillas
/// dobles (spec Desktop Entry: adentro de esas comillas hay que escapar
/// barra invertida y comilla doble) — sin esto, una carpeta/archivo con
/// una " literal en el nombre (válido en Linux) rompía el Exec= a la
/// mitad y dejaba un acceso directo corrupto.
fn escape_desktop_quoted(value: &str) -> String {
    value.replace('\\', "\\\\").replace('"', "\\\"")
}

/// Crea un acceso directo .desktop apuntando a un archivo o carpeta.
pub fn create_shortcut(target_path: String, name: String, save_dir: String) -> Result<String, String> {
    let is_dir = Path::new(&target_path).is_dir();
    let icon = if is_dir { "folder" } else { "text-x-generic" };
    // Un .desktop es formato INI de una línea por clave — un salto de
    // línea colado en el nombre (target_path SÍ puede tenerlo, es una
    // ruta de archivo real) inyectaría claves nuevas sin querer.
    let safe_name = name.replace(['\n', '\r'], " ");
    let safe_target = target_path.replace(['\n', '\r'], "");
    let content = format!(
        "[Desktop Entry]\nType=Application\nName={safe_name}\nExec=xdg-open \"{}\"\nIcon={icon}\nTerminal=false\nX-Waypoint-Shortcut=true\n",
        escape_desktop_quoted(&safe_target)
    );
    let dest_dir = PathBuf::from(&save_dir);
    fs::create_dir_all(&dest_dir).map_err(|e| e.to_string())?;
    // El nombre del ARCHIVO .desktop es distinto del Name= de adentro —
    // un "/" en el nombre elegido cambiaría de carpeta destino (o
    // directamente fallaría) en vez de dar un error claro, así que se
    // reemplaza por "-" antes de armar la ruta (bug real: sin esto,
    // "Cliente/Servidor" como nombre de acceso directo intentaba crear
    // una subcarpeta "Cliente" en vez de fallar con un mensaje).
    let safe_filename = safe_name.replace('/', "-");
    // Nunca se pisa un acceso que ya exista con ese nombre.
    let dest = crate::fs_ops::fresh_path(&dest_dir.join(format!("{safe_filename}.desktop")));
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
///
/// Cambiar la clave Icon= PRESERVANDO el resto del archivo: un `.directory`
/// puede traer más claves (Name= localizados, configuración de vista de
/// KDE...) — reescribirlo desde cero (o borrarlo entero, como hacía
/// clear_folder_icon) destruye todo eso. Solo se toca la línea Icon=.
pub fn set_folder_icon(path: String, icon_path: String) -> Result<(), String> {
    let dotdir = Path::new(&path).join(".directory");
    let existing = fs::read_to_string(&dotdir).unwrap_or_default();
    let content = replace_desktop_key(&existing, "Icon", &icon_path);
    fs::write(&dotdir, content).map_err(|e| format!("No se pudo escribir .directory: {e}"))?;

    let uri = format!("file://{icon_path}");
    let _ = std::process::Command::new("gio")
        .args(["set", &path, "metadata::custom-icon", &uri])
        .output();
    Ok(())
}

pub fn clear_folder_icon(path: String) -> Result<(), String> {
    let dotdir = Path::new(&path).join(".directory");
    // Solo borrar la clave Icon= del .directory (si el archivo queda sin
    // claves propias, ahí sí se elimina) — borrar el archivo ENTERO
    // destruía Name= localizados y configuración de vista que pudiera
    // traer.
    if dotdir.exists() {
        if let Ok(existing) = fs::read_to_string(&dotdir) {
            let cleaned = remove_desktop_key(&existing, "Icon");
            // Solo quedaron títulos de sección: el archivo ya no sirve para nada.
            if cleaned.lines().map(str::trim).all(|l| l.is_empty() || l.starts_with('[')) {
                let _ = fs::remove_file(&dotdir);
            } else {
                let _ = fs::write(&dotdir, cleaned);
            }
        }
    }
    let _ = std::process::Command::new("gio")
        .args(["set", "-t", "unset", &path, "metadata::custom-icon"])
        .output();
    Ok(())
}

/// INI mínimo: reemplaza (o agrega dentro de la primera sección) la clave
/// `key=value` — mismo criterio de recorrer sección por sección que
/// write_desktop_override, para no meter la clave en una sección equivocada.
fn replace_desktop_key(content: &str, key: &str, value: &str) -> String {
    let prefix = format!("{key}=");
    let mut out = String::new();
    let mut replaced = false;
    let mut in_first_section = false;
    let mut saw_any_section = false;
    for line in content.lines() {
        if line.starts_with('[') {
            if in_first_section && !replaced {
                // Salir de la primera sección sin haber reemplazado — la
                // clave no existía: agregarla al final de ESA sección.
                out.push_str(&format!("{prefix}{value}\n"));
                replaced = true;
            }
            saw_any_section = true;
            in_first_section = line.trim() == "[Desktop Entry]";
            out.push_str(line);
            out.push('\n');
            continue;
        }
        // Variantes traducidas (Name[es]=...): KDE muestra la del idioma del
        // sistema ANTES que Name=, así que si no se descartan, renombrar una
        // app de sistema no cambia nada en el buscador (bug real:
        // "Preferencias del sistema" seguía igual).
        if in_first_section && line.starts_with(&format!("{key}[")) {
            continue;
        }
        if in_first_section && line.starts_with(key) && line[key.len()..].starts_with('=') {
            if !replaced {
                out.push_str(&format!("{prefix}{value}\n"));
                replaced = true;
            }
            // Cualquier otra aparición de la clave en la sección se descarta.
            continue;
        }
        out.push_str(line);
        out.push('\n');
    }
    if !replaced {
        if !saw_any_section {
            out.insert_str(0, "[Desktop Entry]\n");
        }
        out.push_str(&format!("{prefix}{value}\n"));
    }
    out
}

/// INI mínimo: elimina TODAS las líneas `key=` de la primera sección.
fn remove_desktop_key(content: &str, key: &str) -> String {
    let prefix = format!("{key}=");
    let mut out = String::new();
    for line in content.lines() {
        if line.starts_with('[') || !line.starts_with(&prefix) {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

/// Lanza una app instalada a partir de su línea Exec= (tal cual la trae
/// `list_apps`). Se corre a través de `sh -c` en vez de parsear el
/// quoting a mano — es lo mismo que hace un launcher de verdad, y el Exec
/// viene de un .desktop ya instalado en el sistema (confiable, no es
/// input arbitrario de un usuario ni de la red).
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
    crate::fs_ops::spawn_detached({
        let mut c = std::process::Command::new("sh");
        c.arg("-c").arg(&cleaned);
        c
    })
    .map_err(|e| format!("No se pudo lanzar: {e}"))?;
    Ok(())
}

/// Apps que declaran poder abrir un mimetype dado — para el menú "Abrir
/// con...". No filtra por NoDisplay (una app "de sistema" sin ícono en el
/// menú puede igual servir para abrir un tipo de archivo puntual).
pub fn list_apps_for_mime(mime: String) -> Vec<AppEntry> {
    list_apps_including_hidden()
        .into_iter()
        .filter(|a| a.mime_types.iter().any(|m| m == &mime))
        .collect()
}

/// Para enseñar la lista: primero la predeterminada, el resto por nombre, y sin las repetidas
/// (Chrome, por ejemplo, instala dos accesos iguales). Sin esto el orden cambiaba cada vez.
pub fn tidy_apps(mut apps: Vec<AppEntry>, default: Option<&str>) -> Vec<AppEntry> {
    apps.sort_by_cached_key(|a| (Some(a.id.as_str()) != default, a.name.to_lowercase(), a.no_display, a.id.clone()));
    let mut seen = std::collections::HashSet::new();
    apps.retain(|a| seen.insert((a.name.clone(), a.exec.clone())));
    apps
}

/// Con qué app se abre este tipo de archivo AHORA MISMO — para la pestaña
/// "General" de Propiedades ("Abrir con", como cualquier explorador de
/// verdad). Es una asociación por MIMETYPE (spec freedesktop), no por
/// archivo puntual — cambiarla afecta a todos los archivos de ese tipo.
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
    scan_apps().into_values().collect()
}

/// Igual que launch_app pero sustituyendo el/los código(s) de campo por la
/// ruta del archivo de verdad (%f/%F/%u/%U) — si el Exec no tiene ninguno
/// (poco común pero pasa), se lo agrega al final.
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

/// Como `open_with` pero con varios archivos a la vez (`%F`/`%U` reciben todos juntos).
pub fn open_with_many(exec: String, file_paths: &[String]) -> Result<(), String> {
    let quote = |p: &String| format!("'{}'", p.replace('\'', "'\\''"));
    let all = file_paths.iter().map(quote).collect::<Vec<_>>().join(" ");
    let mut has_field_code = false;
    let mut tokens: Vec<String> = Vec::new();
    for tok in exec.split_whitespace() {
        if tok.starts_with('%') && tok.len() == 2 {
            if matches!(tok, "%f" | "%F" | "%u" | "%U") {
                tokens.push(all.clone());
                has_field_code = true;
            }
        } else {
            tokens.push(tok.to_string());
        }
    }
    if !has_field_code {
        tokens.push(all);
    }
    std::process::Command::new("sh")
        .arg("-c")
        .arg(tokens.join(" "))
        .spawn()
        .map_err(|e| format!("No se pudo abrir: {e}"))?;
    Ok(())
}

/// "Buscar otra aplicación..." — el usuario elige un ejecutable a mano
/// (no listado como app instalada) y se lo pasa el archivo como argumento.
/// Gestor de paquetes que instaló un archivo y el comando (sin sudo) para quitarlo.
fn owning_package(path: &str) -> Option<(String, String)> {
    let run = |bin: &str, args: &[&str]| -> Option<String> {
        let out = std::process::Command::new(bin).args(args).output().ok()?;
        if !out.status.success() {
            return None;
        }
        let t = String::from_utf8_lossy(&out.stdout).lines().next()?.trim().to_string();
        if t.is_empty() { None } else { Some(t) }
    };
    // Arch y derivadas
    if let Some(p) = run("pacman", &["-Qoq", path]) {
        return Some((p.clone(), format!("sudo pacman -Rns {p}")));
    }
    // Debian, Ubuntu, Mint...: "paquete[:arq]: /ruta"
    if let Some(line) = run("dpkg", &["-S", path]) {
        if let Some((pkg, _)) = line.split_once(": ") {
            let pkg = pkg.split(':').next().unwrap_or(pkg).trim().to_string();
            if !pkg.is_empty() {
                return Some((pkg.clone(), format!("sudo apt remove {pkg}")));
            }
        }
    }
    // Fedora, openSUSE...
    if let Some(p) = run("rpm", &["-qf", "--qf", "%{NAME}", path]) {
        let tool = if std::process::Command::new("dnf").arg("--version").output().is_ok() {
            "sudo dnf remove"
        } else if std::process::Command::new("zypper").arg("--version").output().is_ok() {
            "sudo zypper remove"
        } else {
            "sudo rpm -e"
        };
        return Some((p.clone(), format!("{tool} {p}")));
    }
    None
}

/// Paquete (de cualquier gestor) dueño de un .desktop, si lo hay.
pub fn get_owning_package(desktop_path: String) -> Option<String> {
    owning_package(&desktop_path).map(|(p, _)| p)
}

/// Desinstala una app. Nunca corre nada con privilegios por su cuenta:
/// para paquetes de pacman (necesitan sudo) abre una terminal con el
/// comando ya escrito para que el usuario confirme con su propia
/// contraseña — pacman además pide su propia confirmación Y/n antes de
/// borrar nada, así que hay dos frenos de mano antes de que pase algo.
/// Flatpak sí se puede correr directo (no pide root en la instalación
/// típica por usuario).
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
    // Ojo: find_system_desktop, NO find_source_desktop — si la app tiene
    // un override local (renombrada/ícono cambiado), ese .desktop vive en
    // ~/.local/share/applications y pacman jamás es "dueño" de él.
    let desktop_path = find_system_desktop(&id).ok_or("No se encontró la app")?;
    let (package, remove_cmd) = owning_package(&desktop_path.to_string_lossy())
        .ok_or("No encontré qué paquete la instaló (pacman, apt o rpm), desinstalala a mano.")?;
    // pacman -Rns solo borra el .desktop del paquete real — si la app tenía
    // un override local (renombrada/ícono cambiado desde esta misma app),
    // ese archivo en ~/.local/share/applications sobrevive y queda como una
    // app "fantasma" tanto acá como en el buscador de KDE (bug real:
    // zapzap seguía apareciendo después de desinstalarla). Se encadena su
    // borrado con && DESPUÉS de que pacman confirme que sí sacó el
    // paquete — no antes, la desinstalación real todavía no pasó cuando
    // esta función vuelve (el usuario recién va a confirmar en la
    // terminal que se abre).
    let mut cmd = remove_cmd.clone();
    let override_path = user_app_dir().join(&id);
    if override_path.exists() {
        cmd.push_str(&format!(
            " && rm -f {}; kbuildsycoca6 2>/dev/null",
            crate::terminal::shell_quote(&override_path.to_string_lossy())
        ));
    }
    crate::terminal::open_terminal_with_command(&cmd)?;
    Ok(format!("Se abrió una terminal con '{remove_cmd}' ({package}): confirma ahí con tu contraseña."))
}

#[cfg(test)]
mod shortcut_tests {
    #[test]
    fn crear_un_acceso_no_pisa_otro_con_el_mismo_nombre() {
        let dir = std::env::temp_dir().join(format!("waypoint-atajo-{}", std::process::id()));
        let d = dir.to_string_lossy().to_string();
        let a = super::create_shortcut("/tmp/uno".into(), "x".into(), d.clone()).unwrap();
        let b = super::create_shortcut("/tmp/dos".into(), "x".into(), d).unwrap();
        assert_ne!(a, b);
        assert!(std::fs::read_to_string(&a).unwrap().contains("/tmp/uno"));
        std::fs::remove_file(a).unwrap();
        std::fs::remove_file(b).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(id: &str, name: &str, no_display: bool) -> AppEntry {
        let (id, name) = (id.to_string(), name.to_string());
        AppEntry { id, original_name: name.clone(), exec: format!("{name} %U"), name, icon: None, icon_path: None,
            categories: Vec::new(), mime_types: Vec::new(), no_display, path: String::new(), is_user_override: false, is_flatpak: false }
    }

    #[test]
    fn la_lista_de_apps_sale_ordenada_y_sin_repetidas() {
        let apps = vec![app("z.desktop", "Zeta", false), app("com.google.Chrome.desktop", "Google Chrome", true),
            app("google-chrome.desktop", "Google Chrome", false), app("a.desktop", "alfa", false)];
        let ids = |v: Vec<AppEntry>| v.into_iter().map(|a| a.id).collect::<Vec<_>>();
        assert_eq!(ids(tidy_apps(apps.clone(), None)), ["a.desktop", "google-chrome.desktop", "z.desktop"]);
        // La predeterminada va primero y es la que se conserva aunque sea la copia oculta.
        assert_eq!(ids(tidy_apps(apps, Some("com.google.Chrome.desktop"))), ["com.google.Chrome.desktop", "a.desktop", "z.desktop"]);
    }
}
