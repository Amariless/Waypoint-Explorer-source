// Menús de servicio de KDE: las acciones extra del clic derecho de Dolphin.
//
// Son archivos `.desktop` con `Type=Service` en `kio/servicemenus` (y la ruta vieja
// `kservices5/ServiceMenus`) bajo los directorios de datos del usuario y del sistema.
// Cada uno declara a qué tipos de archivo aplica (`MimeType=`) y una o más acciones
// (`[Desktop Action x]` con `Name=` y `Exec=`). Al leerlos, esta app muestra las mismas
// acciones que Dolphin (Ark, Filelight, "Enviar a...", etc.) sin que cada una se programe.
//
// Formato de referencia: https://develop.kde.org/docs/apps/dolphin/service-menus/

use std::collections::HashMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct ServiceAction {
    pub name: String,
    pub icon: Option<String>,
    pub exec: String,
    pub mimes: Vec<String>,
    pub submenu: Option<String>,
    pub min_urls: usize,
    pub max_urls: usize,
}

/// Lo que hace falta saber de cada elemento seleccionado para decidir qué acciones aplican.
pub struct Target {
    pub path: String,
    pub is_dir: bool,
    pub mime: Option<String>,
}

fn data_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    let home_data = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|p| !p.as_os_str().is_empty())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")));
    dirs.extend(home_data);
    let system = std::env::var("XDG_DATA_DIRS").unwrap_or_default();
    let system = if system.is_empty() { "/usr/local/share:/usr/share".to_string() } else { system };
    dirs.extend(system.split(':').filter(|s| !s.is_empty()).map(PathBuf::from));
    dirs
}

/// "es_CO.UTF-8" -> ["es_CO", "es"] para elegir `Name[es_CO]`, `Name[es]` o `Name`.
fn locale_keys() -> Vec<String> {
    let raw = ["LC_ALL", "LC_MESSAGES", "LANG"].iter().find_map(|k| std::env::var(k).ok().filter(|v| !v.is_empty())).unwrap_or_default();
    let base = raw.split(['.', '@']).next().unwrap_or("").to_string();
    let mut out = Vec::new();
    if !base.is_empty() && base != "C" && base != "POSIX" {
        out.push(base.clone());
        if let Some(lang) = base.split('_').next() {
            if lang != base {
                out.push(lang.to_string());
            }
        }
    }
    out
}

type Group = HashMap<String, String>;

/// Lee un `.desktop` a grupos `[nombre] -> clave=valor`.
fn parse_groups(text: &str) -> HashMap<String, Group> {
    let mut groups: HashMap<String, Group> = HashMap::new();
    let mut current: Option<String> = None;
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            current = Some(name.to_string());
            groups.entry(name.to_string()).or_default();
        } else if let (Some(g), Some((k, v))) = (&current, line.split_once('=')) {
            groups.get_mut(g).map(|m| m.insert(k.trim().to_string(), v.trim().to_string()));
        }
    }
    groups
}

fn localized(group: &Group, key: &str, locales: &[String]) -> Option<String> {
    for l in locales {
        if let Some(v) = group.get(&format!("{key}[{l}]")) {
            return Some(v.clone());
        }
    }
    group.get(key).cloned()
}

fn split_list(v: &str) -> Vec<String> {
    v.split(';').map(str::trim).filter(|s| !s.is_empty()).map(str::to_string).collect()
}

/// Acciones de UN archivo de servicio (puede declarar varias).
fn parse_service_file(text: &str, locales: &[String]) -> Vec<ServiceAction> {
    let groups = parse_groups(text);
    let Some(entry) = groups.get("Desktop Entry") else { return Vec::new() };
    if entry.get("Type").map(String::as_str) != Some("Service") || entry.get("Hidden").map(String::as_str) == Some("true") {
        return Vec::new();
    }
    // Una acción que solo funciona con protocolos remotos no sirve para archivos locales.
    if let Some(protocols) = entry.get("X-KDE-Protocols") {
        let list = split_list(protocols);
        if !list.is_empty() && !list.iter().any(|p| p == "file") {
            return Vec::new();
        }
    }
    if let Some(try_exec) = entry.get("TryExec") {
        if !executable_exists(try_exec) {
            return Vec::new();
        }
    }
    let mut mimes = split_list(entry.get("MimeType").map(String::as_str).unwrap_or(""));
    if mimes.is_empty() {
        // Formato viejo (ej. "Instalar tipografía" de KDE): los tipos van en X-KDE-ServiceTypes.
        let types = entry.get("X-KDE-ServiceTypes").map(String::as_str).unwrap_or("");
        mimes = types.split([',', ';']).map(str::trim).filter(|t| t.contains('/') && *t != "KonqPopupMenu/Plugin").map(str::to_string).collect();
    }
    if mimes.is_empty() {
        return Vec::new();
    }
    let number = |key: &str, default: usize| entry.get(key).and_then(|v| v.parse().ok()).unwrap_or(default);
    let (min_urls, max_urls) = (number("X-KDE-MinNumberOfUrls", 1), number("X-KDE-MaxNumberOfUrls", usize::MAX));
    let submenu = localized(entry, "X-KDE-Submenu", locales).filter(|s| !s.is_empty());

    split_list(entry.get("Actions").map(String::as_str).unwrap_or(""))
        .into_iter()
        .filter_map(|id| {
            let g = groups.get(&format!("Desktop Action {id}"))?;
            let name = localized(g, "Name", locales)?;
            let exec = g.get("Exec")?.clone();
            if name.is_empty() || exec.is_empty() {
                return None;
            }
            Some(ServiceAction { name, icon: g.get("Icon").cloned(), exec, mimes: mimes.clone(), submenu: submenu.clone(), min_urls, max_urls })
        })
        .collect()
}

fn executable_exists(cmd: &str) -> bool {
    use std::os::unix::fs::PermissionsExt;
    let is_exec = |p: &Path| p.metadata().map(|m| m.is_file() && m.permissions().mode() & 0o111 != 0).unwrap_or(false);
    if cmd.contains('/') {
        return is_exec(Path::new(cmd));
    }
    std::env::var("PATH").unwrap_or_default().split(':').any(|d| is_exec(&Path::new(d).join(cmd)))
}

/// Todas las acciones instaladas (las del usuario tapan a las del sistema con el mismo
/// nombre de archivo). Se relee cada vez: son pocos archivos chicos.
pub fn load_all() -> Vec<ServiceAction> {
    let locales = locale_keys();
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut out = Vec::new();
    for base in data_dirs() {
        for sub in ["kio/servicemenus", "kservices5/ServiceMenus"] {
            let Ok(read) = std::fs::read_dir(base.join(sub)) else { continue };
            let mut files: Vec<PathBuf> = read.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "desktop")).collect();
            files.sort();
            for f in files {
                let key = f.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                if !seen.insert(key) {
                    continue; // ya vino una del usuario (o de otra ruta) con ese nombre
                }
                if let Ok(text) = std::fs::read_to_string(&f) {
                    out.extend(parse_service_file(&text, &locales));
                }
            }
        }
    }
    out
}

/// ¿Esta entrada de `MimeType=` aplica a ese elemento?
fn mime_matches(pattern: &str, t: &Target) -> bool {
    match pattern {
        "all/all" => true,
        "all/allfiles" => !t.is_dir,
        "inode/directory" => t.is_dir,
        "application/octet-stream" => !t.is_dir, // en KDE vale para cualquier archivo
        p => {
            let Some(m) = t.mime.as_deref().filter(|_| !t.is_dir) else { return false };
            if let Some(major) = p.strip_suffix("/*") {
                m.split('/').next() == Some(major)
            } else {
                // text/* hereda de text/plain; el resto, coincidencia exacta.
                m == p || (p == "text/plain" && m.starts_with("text/"))
            }
        }
    }
}

/// Acciones que aplican a TODOS los elementos dados (como Dolphin: si uno no coincide, no se ofrece).
pub fn actions_for(targets: &[Target]) -> Vec<ServiceAction> {
    if targets.is_empty() {
        return Vec::new();
    }
    load_all()
        .into_iter()
        .filter(|a| targets.len() >= a.min_urls && targets.len() <= a.max_urls)
        .filter(|a| targets.iter().all(|t| a.mimes.iter().any(|p| mime_matches(p, t))))
        .collect()
}

/// Parte un `Exec=` en palabras respetando comillas dobles y simples.
fn split_exec(exec: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    let mut started = false;
    let mut chars = exec.chars().peekable();
    while let Some(c) = chars.next() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some('"'), '\\') => {
                if let Some(n) = chars.next() {
                    cur.push(n);
                }
            }
            (Some(_), c) => cur.push(c),
            (None, '"' | '\'') => {
                quote = Some(c);
                started = true;
            }
            (None, c) if c.is_whitespace() => {
                if started || !cur.is_empty() {
                    words.push(std::mem::take(&mut cur));
                    started = false;
                }
            }
            (None, c) => cur.push(c),
        }
    }
    if started || !cur.is_empty() {
        words.push(cur);
    }
    words
}

fn file_uri(path: &str) -> String {
    let mut out = String::from("file://");
    for b in path.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'/' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// Arma los comandos a lanzar (normalmente uno; con `%f`/`%u` y varios archivos, uno por archivo).
pub fn build_commands(action: &ServiceAction, paths: &[String]) -> Vec<Vec<String>> {
    let words = split_exec(&action.exec);
    if words.is_empty() {
        return Vec::new();
    }
    let per_file = words.iter().any(|w| w == "%f" || w == "%u");
    let runs: Vec<&[String]> = if per_file { paths.chunks(1).collect() } else { vec![paths] };
    runs.into_iter()
        .map(|chunk| {
            let mut cmd = Vec::new();
            for w in &words {
                match w.as_str() {
                    "%F" => cmd.extend(chunk.iter().cloned()),
                    "%U" => cmd.extend(chunk.iter().map(|p| file_uri(p))),
                    "%f" => cmd.extend(chunk.first().cloned()),
                    "%u" => cmd.extend(chunk.first().map(|p| file_uri(p))),
                    "%i" => {
                        if let Some(icon) = &action.icon {
                            cmd.push("--icon".to_string());
                            cmd.push(icon.clone());
                        }
                    }
                    "%c" => cmd.push(action.name.clone()),
                    "%d" | "%D" | "%n" | "%N" | "%k" | "%v" | "%m" => {}
                    other => cmd.push(other.replace("%%", "%")),
                }
            }
            cmd
        })
        .filter(|c| !c.is_empty())
        .collect()
}

/// Lanza la acción sobre `paths` (sin shell, separada de esta app, en `cwd`).
pub fn run(action: &ServiceAction, paths: &[String], cwd: &str) -> Result<(), String> {
    let commands = build_commands(action, paths);
    if commands.is_empty() {
        return Err(format!("La acción '{}' no tiene un comando válido", action.name));
    }
    for cmd in commands {
        std::process::Command::new(&cmd[0])
            .args(&cmd[1..])
            .current_dir(if Path::new(cwd).is_dir() { cwd } else { "/" })
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .map_err(|e| format!("No se pudo ejecutar '{}': {e}", cmd[0]))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "[Desktop Entry]\nType=Service\nMimeType=image/*;inode/directory;\nActions=a;b;\nX-KDE-MaxNumberOfUrls=3\n\n[Desktop Action a]\nName=Ejemplo\nName[es]=Ejemplo es\nIcon=folder\nExec=\"/opt/mi app/run\" --uno %F\n\n[Desktop Action b]\nName=Sin comando\n";

    fn target(path: &str, is_dir: bool, mime: Option<&str>) -> Target {
        Target { path: path.to_string(), is_dir, mime: mime.map(str::to_string) }
    }

    #[test]
    fn lee_acciones_y_traduce_el_nombre() {
        let es = parse_service_file(SAMPLE, &["es_CO".to_string(), "es".to_string()]);
        assert_eq!(es.len(), 1); // la acción sin Exec se descarta
        assert_eq!(es[0].name, "Ejemplo es");
        assert_eq!(es[0].max_urls, 3);
        assert_eq!(parse_service_file(SAMPLE, &[])[0].name, "Ejemplo");
    }

    #[test]
    fn coincidencia_de_tipos() {
        assert!(mime_matches("image/*", &target("/a.png", false, Some("image/png"))));
        assert!(!mime_matches("image/*", &target("/a", true, None)));
        assert!(mime_matches("inode/directory", &target("/d", true, None)));
        assert!(mime_matches("all/allfiles", &target("/a", false, Some("text/plain"))));
        assert!(!mime_matches("all/allfiles", &target("/d", true, None)));
        assert!(mime_matches("all/all", &target("/d", true, None)));
        assert!(mime_matches("text/plain", &target("/a.sh", false, Some("text/x-shellscript"))));
        assert!(!mime_matches("image/png", &target("/a.txt", false, Some("text/plain"))));
    }

    #[test]
    fn exec_con_comillas_y_codigos() {
        let a = parse_service_file(SAMPLE, &[]).remove(0);
        let cmds = build_commands(&a, &["/x/a b.png".to_string(), "/x/c.png".to_string()]);
        assert_eq!(cmds, vec![vec!["/opt/mi app/run", "--uno", "/x/a b.png", "/x/c.png"]]);
        let single = ServiceAction { exec: "visor %u".into(), ..a.clone() };
        let cmds = build_commands(&single, &["/x/a b.png".to_string(), "/y/ñ.png".to_string()]);
        assert_eq!(cmds, vec![vec!["visor", "file:///x/a%20b.png"], vec!["visor", "file:///y/%C3%B1.png"]]);
    }

    #[test]
    fn tipos_en_el_formato_viejo() {
        let old = "[Desktop Entry]\nType=Service\nX-KDE-ServiceTypes=KonqPopupMenu/Plugin,font/ttf,font/otf\nActions=a;\n\n[Desktop Action a]\nName=Instalar\nExec=kfontinst %U\n";
        assert_eq!(parse_service_file(old, &[])[0].mimes, vec!["font/ttf", "font/otf"]);
    }

    #[test]
    fn respeta_los_limites_de_cantidad() {
        let a = parse_service_file(SAMPLE, &[]).remove(0);
        assert!(a.max_urls == 3 && a.min_urls == 1);
    }
}
