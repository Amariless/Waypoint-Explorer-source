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
fn theme_override() -> &'static Mutex<Option<String>> {
    static OVERRIDE: OnceLock<Mutex<Option<String>>> = OnceLock::new();
    OVERRIDE.get_or_init(|| Mutex::new(None))
}

/// Tema de íconos que pide la propia app (claro/oscuro) en vez del de KDE.
/// `None` vuelve al de KDE. Vacía el caché de rutas ya resueltas.
pub fn set_theme_override(theme: Option<String>) {
    let mut cur = theme_override().lock().unwrap_or_else(|e| e.into_inner());
    if *cur != theme {
        *cur = theme;
        cache().lock().unwrap_or_else(|e| e.into_inner()).clear();
    }
}

/// Elección del usuario para carpetas y para archivos por separado: `None` = los del sistema,
/// `Some("waypoint")` = los finos propios de la app, `Some(nombre)` = un tema instalado (Papirus...).
fn kind_choice(folders: bool) -> &'static Mutex<Option<String>> {
    static FOLDERS: OnceLock<Mutex<Option<String>>> = OnceLock::new();
    static FILES: OnceLock<Mutex<Option<String>>> = OnceLock::new();
    if folders { FOLDERS.get_or_init(|| Mutex::new(None)) } else { FILES.get_or_init(|| Mutex::new(None)) }
}

pub fn set_kind_choices(folders: Option<String>, files: Option<String>) {
    *kind_choice(true).lock().unwrap_or_else(|e| e.into_inner()) = folders;
    *kind_choice(false).lock().unwrap_or_else(|e| e.into_inner()) = files;
    cache().lock().unwrap_or_else(|e| e.into_inner()).clear();
}

/// ¿Es el ícono de una carpeta (y no de un tipo de archivo)?
pub fn is_folder_icon(name: &str) -> bool {
    name.starts_with("folder") || name == "inode-directory" || name.starts_with("user-")
}

/// Ruta de un ícono según una elección concreta (para las vistas previas de la bienvenida y de
/// Preferencias), sin tocar lo que está activo.
pub fn resolve_with_choice(icon_name: &str, size: u16, choice: &str) -> Option<String> {
    match choice {
        "system" => {
            let theme = system_theme_inner();
            freedesktop_icons::lookup(icon_name).with_size(size).with_theme(&theme).find().map(|p| p.to_string_lossy().to_string()).or_else(|| crate::icon_fallback::path_for(icon_name))
        }
        "waypoint" => crate::icon_fallback::path_for(icon_name),
        theme => freedesktop_icons::lookup(icon_name).with_size(size).with_theme(theme).find().map(|p| p.to_string_lossy().to_string()),
    }
}

/// Tema de íconos que KDE tiene configurado (kdeglobals).
pub fn system_theme() -> String {
    system_theme_inner()
}

fn active_theme() -> String {
    if let Some(t) = theme_override().lock().unwrap_or_else(|e| e.into_inner()).clone() {
        return t;
    }
    system_theme_inner()
}

fn config_home() -> String {
    std::env::var("XDG_CONFIG_HOME")
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| format!("{}/.config", std::env::var("HOME").unwrap_or_default()))
}

/// Lee `clave=valor` dentro de una sección de un .ini/.conf simple.
fn ini_value(path: &str, section: &str, key: &str) -> Option<String> {
    let content = std::fs::read_to_string(path).ok()?;
    let mut in_section = false;
    for line in content.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_section = line == section;
            continue;
        }
        if in_section {
            if let Some(rest) = line.strip_prefix(key) {
                if let Some(v) = rest.trim_start().strip_prefix('=') {
                    let v = v.trim().trim_matches('\'').trim_matches('"');
                    if !v.is_empty() {
                        return Some(v.to_string());
                    }
                }
            }
        }
    }
    None
}

/// ¿Hay un tema de íconos con ese nombre instalado de verdad?
fn theme_installed(name: &str) -> bool {
    if name.is_empty() || name.contains('/') {
        return false;
    }
    let home = std::env::var("HOME").unwrap_or_default();
    let mut dirs = vec![format!("{home}/.icons"), format!("{home}/.local/share/icons")];
    let data_dirs = std::env::var("XDG_DATA_DIRS").unwrap_or_default();
    let data_dirs = if data_dirs.is_empty() { "/usr/local/share:/usr/share".to_string() } else { data_dirs };
    dirs.extend(data_dirs.split(':').filter(|d| !d.is_empty()).map(|d| format!("{d}/icons")));
    dirs.extend(["/usr/share/icons".to_string(), "/usr/local/share/icons".to_string()]);
    dirs.iter().any(|d| std::path::Path::new(d).join(name).join("index.theme").is_file())
}

/// Tema de íconos del sistema, sea cual sea el escritorio: KDE (kdeglobals),
/// ajustes de GTK (settings.ini) o GNOME (gsettings). Solo devuelve uno que
/// exista instalado; si ninguno, el primero conocido que haya, y al final
/// hicolor (el de la especificación, siempre presente).
fn system_theme_inner() -> String {
    static CACHE: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    CACHE.get_or_init(detect_system_theme).clone()
}

fn detect_system_theme() -> String {
    let cfg = config_home();
    let mut candidates: Vec<String> = Vec::new();
    if let Some(v) = ini_value(&format!("{cfg}/kdeglobals"), "[Icons]", "Theme") {
        candidates.push(v);
    }
    for ver in ["gtk-4.0", "gtk-3.0"] {
        if let Some(v) = ini_value(&format!("{cfg}/{ver}/settings.ini"), "[Settings]", "gtk-icon-theme-name") {
            candidates.push(v);
        }
    }
    // GNOME, Cinnamon (Mint) y MATE guardan el tema en esquemas distintos: el del escritorio actual primero.
    let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default().to_lowercase();
    let mut schemas = vec!["org.gnome.desktop.interface", "org.cinnamon.desktop.interface", "org.mate.interface"];
    if desktop.contains("cinnamon") {
        schemas.swap(0, 1);
    } else if desktop.contains("mate") {
        schemas.swap(0, 2);
    }
    for schema in schemas {
        if let Ok(out) = std::process::Command::new("gsettings").args(["get", schema, "icon-theme"]).stderr(std::process::Stdio::null()).output() {
            let v = String::from_utf8_lossy(&out.stdout).trim().trim_matches('\'').to_string();
            if out.status.success() && !v.is_empty() {
                candidates.push(v);
            }
        }
    }
    // XFCE.
    if let Ok(out) = std::process::Command::new("xfconf-query").args(["-c", "xsettings", "-p", "/Net/IconThemeName"]).stderr(std::process::Stdio::null()).output() {
        let v = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if out.status.success() && !v.is_empty() {
            candidates.push(v);
        }
    }
    candidates.extend(["breeze", "Adwaita", "Papirus", "elementary", "Yaru", "Mint-Y", "hicolor"].map(String::from));
    candidates
        .into_iter()
        .find(|c| theme_installed(c))
        .unwrap_or_else(|| "hicolor".to_string())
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
    if let Some(hit) = cache().lock().unwrap_or_else(|e| e.into_inner()).get(&key) {
        return hit.clone();
    }
    let chosen = kind_choice(is_folder_icon(icon_name)).lock().unwrap_or_else(|e| e.into_inner()).clone();
    if let Some(choice) = chosen.as_deref() {
        if let Some(hit) = resolve_with_choice(icon_name, size, choice) {
            cache().lock().unwrap_or_else(|e| e.into_inner()).insert(key, Some(hit.clone()));
            return Some(hit);
        }
    }
    let theme = active_theme();
    let found = freedesktop_icons::lookup(icon_name)
        .with_size(size)
        .with_theme(&theme)
        .find()
        .or_else(|| {
            ["breeze", "hicolor"]
                .iter()
                .filter(|t| **t != theme && theme_installed(t))
                .find_map(|t| freedesktop_icons::lookup(icon_name).with_size(size).with_theme(t).find())
        })
        .map(|p| p.to_string_lossy().to_string())
        // Antes que Adwaita (trazos gruesos): los íconos finos de la propia app.
        .or_else(|| crate::icon_fallback::path_for(icon_name))
        .or_else(|| {
            (theme != "Adwaita" && theme_installed("Adwaita"))
                .then(|| freedesktop_icons::lookup(icon_name).with_size(size).with_theme("Adwaita").find())
                .flatten()
                .map(|p| p.to_string_lossy().to_string())
        });
    cache().lock().unwrap_or_else(|e| e.into_inner()).insert(key, found.clone());
    found
}

/// Ícono de una APLICACIÓN. Como `resolve`, pero si ni el tema activo ni los de respaldo lo
/// tienen, mira en `pixmaps` y en cualquier otro tema instalado: mejor el ícono real de la app
/// sacado de otro tema que un cuadrado genérico.
pub fn resolve_app_icon(icon_name: &str, size: u16) -> Option<String> {
    if let Some(found) = resolve(icon_name, size) {
        return Some(found);
    }
    if icon_name.is_empty() {
        return None;
    }
    let home = std::env::var("HOME").unwrap_or_default();
    for dir in [format!("{home}/.local/share/pixmaps"), "/usr/share/pixmaps".to_string()] {
        for ext in ["svg", "png", "xpm"] {
            let path = format!("{dir}/{icon_name}.{ext}");
            if std::path::Path::new(&path).is_file() {
                return Some(path);
            }
        }
    }
    // Búsqueda directa en las carpetas de apps de cada tema: recorrerlos con las reglas
    // completas tardaba segundos cuando faltaban varios íconos.
    const SUBDIRS: [&str; 9] = [
        "scalable/apps", "apps/scalable", "256x256/apps", "128x128/apps", "apps/128", "64x64/apps", "apps/64", "48x48/apps", "apps/48",
    ];
    theme_dirs().iter().find_map(|theme| {
        SUBDIRS.iter().find_map(|sub| {
            ["svg", "png"].iter().map(|ext| theme.join(sub).join(format!("{icon_name}.{ext}"))).find(|p| p.is_file())
        })
    })
    .map(|p| p.to_string_lossy().to_string())
}

/// Carpetas de todos los temas de íconos instalados (los del usuario primero).
fn theme_dirs() -> &'static [std::path::PathBuf] {
    static LIST: OnceLock<Vec<std::path::PathBuf>> = OnceLock::new();
    LIST.get_or_init(|| {
        let home = std::env::var("HOME").unwrap_or_default();
        let mut list = Vec::new();
        for dir in [format!("{home}/.local/share/icons"), format!("{home}/.icons"), "/usr/share/icons".to_string()] {
            let Ok(read) = std::fs::read_dir(dir) else { continue };
            let mut themes: Vec<std::path::PathBuf> =
                read.filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.join("index.theme").is_file()).collect();
            themes.sort();
            list.extend(themes);
        }
        list
    })
}

/// Íconos de una categoría ("places", "mimetypes", "apps") del tema activo y sus respaldos,
/// como (nombre, ruta), ordenados por nombre. Los alias (enlaces al mismo dibujo) salen una sola
/// vez y se saltean los monocromos y los que solo existen en tamaño diminuto. Recorre el disco:
/// usar en un hilo.
pub fn list_icons(context: &str) -> Vec<(String, String)> {
    let mut themes = vec![active_theme(), "breeze".to_string(), "hicolor".to_string()];
    themes.dedup();
    let home = std::env::var("HOME").unwrap_or_default();
    let mut found: std::collections::BTreeMap<String, (usize, u32, std::path::PathBuf)> = Default::default();
    for (priority, theme) in themes.iter().enumerate() {
        let mut roots: Vec<std::path::PathBuf> = theme_dirs().iter().filter(|d| d.file_name().is_some_and(|n| n == theme.as_str())).cloned().collect();
        if theme == "hicolor" {
            // La carpeta del usuario suele no traer su propio index.theme.
            roots.push(format!("{home}/.local/share/icons/hicolor").into());
        }
        for root in roots {
            collect_icons(&root, context, priority, &mut found);
        }
    }
    let mut by_target: std::collections::HashMap<std::path::PathBuf, (String, String)> = Default::default();
    for (name, (_, _, path)) in found {
        let target = std::fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
        let entry = (name, path.to_string_lossy().to_string());
        match by_target.get(&target) {
            Some(kept) if kept.0.len() <= entry.0.len() => {}
            _ => {
                by_target.insert(target, entry);
            }
        }
    }
    let mut list: Vec<(String, String)> = by_target.into_values().collect();
    list.sort();
    list
}

/// "64", "64x64" o "scalable" (el mejor). Los "@2x" y "symbolic" no cuentan.
fn icon_dir_size(name: &str) -> Option<u32> {
    if name == "scalable" {
        return Some(1000);
    }
    name.split('x').next().unwrap_or("").parse().ok()
}

/// Un tema acomoda sus carpetas como `categoría/tamaño` (Breeze) o `tamaño/categoría` (hicolor).
fn collect_icons(root: &std::path::Path, context: &str, priority: usize, found: &mut std::collections::BTreeMap<String, (usize, u32, std::path::PathBuf)>) {
    let subdirs = |dir: &std::path::Path| -> Vec<(String, std::path::PathBuf)> {
        std::fs::read_dir(dir).map(|r| r.filter_map(|e| e.ok()).map(|e| (e.file_name().to_string_lossy().to_string(), e.path())).collect()).unwrap_or_default()
    };
    let mut folders: Vec<(u32, std::path::PathBuf)> = Vec::new();
    for (name, path) in subdirs(root) {
        if name == context {
            folders.extend(subdirs(&path).into_iter().filter_map(|(n, p)| icon_dir_size(&n).map(|s| (s, p))));
        } else if let Some(size) = icon_dir_size(&name) {
            folders.push((size, path.join(context)));
        }
    }
    for (size, folder) in folders.into_iter().filter(|(size, _)| *size >= 32) {
        for (file, path) in subdirs(&folder) {
            let Some((stem, ext)) = file.rsplit_once('.') else { continue };
            if !matches!(ext, "svg" | "png") || stem.ends_with("-symbolic") {
                continue;
            }
            let better = found.get(stem).is_none_or(|(p, s, _)| priority < *p || (priority == *p && size > *s));
            if better {
                found.insert(stem.to_string(), (priority, size, path));
            }
        }
    }
}

/// Ícono de VERDAD de un archivo .desktop suelto (ej. accesos directos en
/// el Escritorio) — bug real reportado: "tengo varios .desktop en mi
/// escritorio, a ninguno se le ve el ícono". `build_entry` (fs_ops.rs) le
/// resolvía el ícono por MIMETYPE genérico como a cualquier otro archivo
/// ("application-x-generic" en el mejor de los casos) — un .desktop
/// siempre declara su propio ícono real en la clave `Icon=` (mismo
/// mecanismo que ya usa apps.rs::parse_desktop_file para "Aplicaciones
/// instaladas", acá simplificado: solo hace falta esa UNA clave, no el
/// resto del parseo de Name/Exec/Type). `Icon=` puede ser un nombre de
/// tema ("firefox") o una ruta absoluta a un ícono real — `resolve` ya
/// devuelve la ruta tal cual si ya es absoluta.
pub fn desktop_file_icon(path: &std::path::Path, size: u16) -> Option<String> {
    let content = std::fs::read_to_string(path).ok()?;
    let mut in_entry = false;
    for line in content.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_entry = line == "[Desktop Entry]";
            continue;
        }
        if !in_entry {
            continue;
        }
        if let Some(icon_name) = line.strip_prefix("Icon=") {
            return resolve(icon_name.trim(), size);
        }
    }
    None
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

/// Miniatura REAL cacheada (spec freedesktop.org de miniaturas, la MISMA
/// caché que ya usan Dolphin/cualquier explorador de KDE/GNOME) — pedido
/// real: "hay algunos archivos como el de blender que tienen un tipo de
/// preview especial... esta app no lo muestra" y "los mp4/archivos de
/// video no tienen preview". En vez de reimplementar a mano el formato
/// binario de .blend o meterle un decodificador de video (arriesgado sin
/// poder ver el resultado, y reinventando algo que el sistema ya
/// resuelve), esto simplemente LEE la miniatura que Dolphin (u otra app)
/// ya haya generado antes y dejado en `~/.cache/thumbnails/` — si el
/// usuario ya vio ese archivo en Dolphin alguna vez, aparece acá también,
/// gratis. Si nunca se generó ninguna (archivo nunca visto en ningún
/// explorador), esto no genera nada nuevo — cae al ícono genérico de
/// siempre, no rompe nada.
///
/// La spec: el nombre de archivo de la miniatura es el MD5 (hex,
/// minúscula) de la URI `file://` COMPLETA (con cada componente de la
/// ruta percent-encoded) del archivo original, guardado como PNG en
/// `~/.cache/thumbnails/{normal,large}/<md5>.png` — "normal" son 128px,
/// "large" 256px, se prueban las dos.
pub fn cached_thumbnail(path: &str) -> Option<String> {
    let home = std::env::var("HOME").ok()?;
    let uri = format!("file://{}", percent_encode_path(path));
    let hash = format!("{:x}", md5::compute(uri.as_bytes()));
    // mtime del original en SEGUNDOs — la spec guarda Thumb::MTime como
    // string de segundos desde epoch. Sin esta validación, editar una
    // imagen/video mostraba PARA SIEMPRE la miniatura de la versión vieja.
    let mtime_secs = std::fs::metadata(path)
        .ok()?
        .modified()
        .ok()?
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?
        .as_secs()
        .to_string();
    for size_dir in ["normal", "large"] {
        let candidate = format!("{home}/.cache/thumbnails/{size_dir}/{hash}.png");
        if std::path::Path::new(&candidate).is_file() {
            match png_text_chunk(&candidate, "Thumb::MTime") {
                // Desfasada: el archivo cambió después de generarse la
                // miniatura — probar el otro tamaño / regenerar.
                Some(t) if t == mtime_secs => return Some(candidate),
                // Sin chunk MTime (generada por una app que no sigue la
                // spec) — aceptarla tal cual, mejor que no mostrar nada.
                None => return Some(candidate),
                _ => {}
            }
        }
    }
    None
}

/// Lee el valor de un chunk tEXt de un PNG (formato: keyword \0 valor) —
/// alcanza para los chunks Thumb::* de la spec de miniaturas sin sumar una
/// crate de PNG para leer (el crate `png` de este core solo se usa para
/// ESCRIBIR las miniaturas de .blend/ico/gif y portadas).
fn png_text_chunk(png_path: &str, keyword: &str) -> Option<String> {
    use std::io::{Read, Seek};
    let mut f = std::fs::File::open(png_path).ok()?;
    let mut sig = [0u8; 8];
    f.read_exact(&mut sig).ok()?;
    if &sig[1..4] != b"PNG" {
        return None;
    }
    loop {
        let mut len_type = [0u8; 8];
        if f.read_exact(&mut len_type).is_err() {
            return None; // fin de chunks sin encontrar la keyword
        }
        let len = u32::from_be_bytes(len_type[0..4].try_into().ok()?) as usize;
        let chunk_type = &len_type[4..8];
        if chunk_type == b"tEXt" {
            let mut data = vec![0u8; len];
            f.read_exact(&mut data).ok()?;
            let _ = f.seek(std::io::SeekFrom::Current(4)); // CRC
            let Some(zero) = data.iter().position(|&c| c == 0) else { continue };
            if &data[..zero] == keyword.as_bytes() {
                return Some(String::from_utf8_lossy(&data[zero + 1..]).to_string());
            }
        } else {
            // Saltar data + CRC de un chunk que no es tEXt.
            f.seek(std::io::SeekFrom::Current(len as i64 + 4)).ok()?;
        }
    }
}

/// Percent-encoding de una ruta absoluta para armar su URI `file://` —
/// deja pasar los caracteres "sin reservar" de RFC 3986 (letras, dígitos,
/// -._~) y la barra separadora de directorios tal cual, todo lo demás
/// (espacios, acentos, etc.) va como %XX. No se usa una crate aparte para
/// esto — es una sola pasada de bytes, no vale la pena la dependencia
/// nueva para diez líneas.
fn percent_encode_path(path: &str) -> String {
    let mut out = String::with_capacity(path.len());
    for b in path.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b'/' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// Genera de verdad una miniatura de video con `ffmpegthumbnailer` —
/// pedido real: "los mp4/archivos de video no tienen preview" → "generalo
/// con ffmpegthumbnailer". `cached_thumbnail` (de más arriba) solo LEE lo
/// que algún explorador ya haya generado antes; esto genera la miniatura
/// nueva de cero si no existe todavía, en el MISMO lugar de siempre
/// (~/.cache/thumbnails/normal/<hash>.png) — así queda compartida de
/// verdad, Dolphin/GNOME también la aprovechan, no es una caché aparte
/// solo para esta app.
///
/// Nada de armar a mano los chunks PNG de metadata (Thumb::URI/
/// Thumb::MTime que pide la spec) — probado con un archivo real: `-i
/// <ruta>` le alcanza a ffmpegthumbnailer para escribirlos él solo,
/// completos y bien formados (Thumb::URI, Thumb::MTime, Thumb::Mimetype,
/// Thumb::Size, hasta Thumb::Movie::Length) — confirmado leyendo los
/// chunks del PNG resultante byte a byte. Reinventar eso hubiera sido
/// código de más para algo que la herramienta ya hace bien.
///
/// Corre `ffmpegthumbnailer` como proceso externo (no hay ningún
/// decodificador de video en Rust puro acá adentro) — quien llame a esto
/// tiene que hacerlo en un hilo de fondo, nunca en el de GTK: decodificar
/// un frame de video real tarda.
pub fn generate_video_thumbnail(path: &str) -> Result<String, String> {
    if !thumbnail_allowed(path) {
        return Err("miniaturas desactivadas".to_string());
    }
    let home = std::env::var("HOME").map_err(|_| "sin $HOME".to_string())?;
    let thumb_dir = format!("{home}/.cache/thumbnails/normal");
    std::fs::create_dir_all(&thumb_dir).map_err(|e| e.to_string())?;

    let uri = format!("file://{}", percent_encode_path(path));
    let hash = format!("{:x}", md5::compute(uri.as_bytes()));
    let final_path = format!("{thumb_dir}/{hash}.png");
    if std::path::Path::new(&final_path).is_file() {
        if cached_thumbnail(path).is_some() {
            return Ok(final_path); // otro hilo/proceso ya la dejó lista, y sigue vigente
        }
        // Miniatura de una versión VIEJA del archivo (MTime desfasado, ver
        // cached_thumbnail) — fuera, para regenerar de la actual.
        let _ = std::fs::remove_file(&final_path);
    }

    // Nombre de archivo temporal ÚNICO (pid del proceso) en la MISMA
    // carpeta de destino — spec de miniaturas: escribir directo al
    // nombre final dejaría a otro programa leyendo un PNG a medio
    // escribir; se genera aparte y recién se renombra (operación atómica
    // en el mismo filesystem) cuando ya está completo de verdad.
    let tmp_path = format!("{thumb_dir}/.waypoint-tmp-{}-{}.png", std::process::id(), hash);

    let output = std::process::Command::new("ffmpegthumbnailer")
        .args(["-i", path, "-o", &tmp_path, "-s", "256", "-c", "png"])
        .output()
        .map_err(|e| format!("no se pudo correr ffmpegthumbnailer: {e}"))?;
    if !output.status.success() || !std::path::Path::new(&tmp_path).is_file() {
        let _ = std::fs::remove_file(&tmp_path);
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("ffmpegthumbnailer no generó nada: {stderr}"));
    }

    // 0600 — spec de miniaturas: pueden revelar contenido privado (el
    // frame de un video), mismo criterio que ya usa Dolphin/GNOME.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&tmp_path, std::fs::Permissions::from_mode(0o600));
    }
    std::fs::rename(&tmp_path, &final_path).map_err(|e| e.to_string())?;
    Ok(final_path)
}

/// Extensiones de audio de las que se intenta sacar la portada embebida.
pub fn is_audio_cover_extension(ext: &str) -> bool {
    matches!(ext, "mp3" | "flac" | "ogg" | "oga" | "opus" | "m4a" | "mp4" | "wav" | "aiff" | "wma" | "ape")
}

fn audio_cover_paths(path: &str) -> Option<(String, String, String, String)> {
    let home = std::env::var("HOME").ok()?;
    let dir = format!("{home}/.cache/thumbnails/waypoint-cover");
    let uri = format!("file://{}", percent_encode_path(path));
    let hash = format!("{:x}", md5::compute(uri.as_bytes()));
    let mtime = std::fs::metadata(path).ok().and_then(|m| m.modified().ok()).and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs().to_string()).unwrap_or_default();
    Some((dir.clone(), format!("{dir}/{hash}.png"), format!("{dir}/{hash}.none"), mtime))
}

/// Solo mira la caché (barato): la portada ya extraída, si existe y sigue
/// vigente. Se llama por cada canción al listar.
pub fn cached_audio_cover(path: &str) -> Option<String> {
    let (_, png_path, _, mtime) = audio_cover_paths(path)?;
    if !std::path::Path::new(&png_path).is_file() {
        return None;
    }
    match png_text_chunk(&png_path, "Thumb::MTime") {
        None => Some(png_path),
        Some(t) if t == mtime => Some(png_path),
        _ => None,
    }
}

/// ¿Falta intentar sacar la portada de esta canción? false si ya hay una
/// cacheada o si ya se comprobó (y sigue valiendo) que no trae ninguna: así
/// las canciones sin portada no se vuelven a leer en cada listado.
pub fn audio_cover_needs_generation(path: &str) -> bool {
    let Some((_, png_path, none_path, mtime)) = audio_cover_paths(path) else { return false };
    if cached_audio_cover(path).is_some() {
        return false;
    }
    let _ = png_path;
    match std::fs::read_to_string(&none_path) {
        Ok(t) => t.trim() != mtime,
        Err(_) => true,
    }
}

/// Portada EMBEBIDA de un archivo de AUDIO (mp3/flac/ogg/m4a/opus...) —
/// pedido real: "en mi carpeta de música solo carga alrededor de 1/4 de
/// todas las portadas de las canciones". Las que se veían venían de la
/// caché de miniaturas de Dolphin (cached_thumbnail); el resto caía al
/// ícono genérico porque la app nunca extraía el arte embebido en los
/// tags. Esto lee la primera imagen del tag (lofty — ID3 APIC,
/// METADATA_BLOCK_PICTURE, ilst...), la achica y la cachea EXACTAMENTE
/// igual que las portadas de carpeta (generate_cover_thumbnail): mismo
/// directorio, mismo hash de URI, mismo chunk Thumb::MTime para invalidar
/// al editar los tags. La primera pasada de una biblioteca grande decodifica
/// una vez por canción (en el hilo de listado, en tandas); de ahí en más es
/// solo leer un PNG chico.
pub fn generate_audio_cover_thumbnail(path: &str) -> Result<String, String> {
    if !thumbnail_allowed(path) {
        return Err("miniaturas desactivadas".to_string());
    }
    let home = std::env::var("HOME").map_err(|_| "sin $HOME".to_string())?;
    let thumb_dir = format!("{home}/.cache/thumbnails/waypoint-cover");
    std::fs::create_dir_all(&thumb_dir).map_err(|e| e.to_string())?;

    let uri = format!("file://{}", percent_encode_path(path));
    let hash = format!("{:x}", md5::compute(uri.as_bytes()));
    let final_path = format!("{thumb_dir}/{hash}.png");
    let mtime = std::fs::metadata(path)
        .ok()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs().to_string())
        .unwrap_or_default();
    if std::path::Path::new(&final_path).is_file() {
        let valid = match png_text_chunk(&final_path, "Thumb::MTime") {
            None => true,
            Some(t) => t == mtime,
        };
        if valid {
            return Ok(final_path);
        }
        let _ = std::fs::remove_file(&final_path);
    }

    // La imagen embebida puede ser JPEG o PNG (lofty la da cruda, sin
    // decodificar) — sniffeo por magic bytes, igual que cualquier decoder.
    let none_path = format!("{thumb_dir}/{hash}.none");
    let mark_none = |why: &str| -> String {
        let _ = std::fs::write(&none_path, &mtime);
        why.to_string()
    };
    let tagged = lofty::probe::Probe::open(path).map_err(|e| format!("tags: {e}"))?.read().map_err(|e| format!("tags: {e}"))?;
    use lofty::file::TaggedFileExt;
    let tag = tagged.primary_tag().or_else(|| tagged.first_tag()).ok_or_else(|| mark_none("sin tags"))?;
    let pic = tag.pictures().first().ok_or_else(|| mark_none("sin portada embebida"))?;
    let data = pic.data();
    let (sw, sh, rgba) = if data.starts_with(&[0x89, b'P', b'N', b'G']) {
        decode_png_rgba_bytes(data)?
    } else if data.starts_with(&[0xFF, 0xD8]) {
        decode_jpeg_rgba_scaled(data, Some(256))?
    } else {
        return Err("portada embebida en formato no soportado".to_string());
    };
    const MAX_DIM: u32 = 256;
    let (w, h, rgba) = downscale_rgba_nearest(&rgba, sw, sh, MAX_DIM);

    let mut png_bytes = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut png_bytes, w, h);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        if !mtime.is_empty() {
            let _ = encoder.add_text_chunk("Thumb::MTime".to_string(), mtime);
        }
        let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
        writer.write_image_data(&rgba).map_err(|e| e.to_string())?;
    }

    let tmp_path = format!("{thumb_dir}/.waypoint-tmp-{}-{}.png", std::process::id(), hash);
    std::fs::write(&tmp_path, &png_bytes).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&tmp_path, std::fs::Permissions::from_mode(0o600));
    }
    std::fs::rename(&tmp_path, &final_path).map_err(|e| e.to_string())?;
    Ok(final_path)
}

// ---------- miniatura embebida de .blend — pedido real: "hay algunos
// archivos como el de blender que tienen un tipo de preview especial...
// esta app no lo muestra". `cached_thumbnail` (más arriba) solo lee lo
// que Dolphin ya haya generado antes; acá se genera de cero, LEYENDO el
// preview que el propio Blender ya guarda adentro del archivo (bloque
// "TEST") — no hace falta abrir Blender ni renderizar nada de nuevo.
//
// Formato de archivo .blend, confirmado contra archivos REALES del
// usuario (dos variantes, las dos vistas en uso real, no solo en teoría):
// - Encabezado CLÁSICO: "BLENDER" + tamaño de puntero (_/-) + endianness
//   (v/V) + versión de 3 dígitos = 12 bytes. Bloques: código de 4 bytes +
//   tamaño(4) + puntero viejo(8, arquitectura 64-bit) + índice SDNA(4) +
//   cantidad(4) = 20 bytes de encabezado DESPUÉS del código.
// - Encabezado NUEVO (versiones de Blender más recientes): "BLENDER" +
//   dos dígitos + "-" + dos dígitos + "v" + versión de 4 dígitos = 17
//   bytes (ej. "BLENDER17-01v0502"). El encabezado de CADA bloque
//   también es más largo acá: 28 bytes después del código (en vez de 20)
//   — confirmado a mano, byte a byte, contra dos archivos reales
//   distintos, y verificado DE VERDAD extrayendo la miniatura resultante
//   y viéndola (una era literalmente una hamaca, del archivo
//   "Hamaca.blend").
//
// En vez de tener que DISTINGUIR qué variante de encabezado es (y arriesgarse
// a que aparezca una tercera variante el día de mañana), esto busca el
// marcador "TEST" directo en los bytes y prueba los dos anchos de bloque
// conocidos en ese punto — el que da un ancho/alto de imagen sensato Y
// que el tamaño de los datos que siguen coincide EXACTO con ancho×alto×4
// (RGBA) gana. Statísticamente casi imposible que un dato binario
// cualquiera pase esa doble validación por casualidad.
//
// El archivo entero puede venir comprimido como un todo (zstd o gzip,
// confirmado con bytes mágicos reales: zstd es "28 b5 2f fd", que
// aparece EXACTO al arranque de varios .blend reales del usuario) — se
// descomprime antes de buscar nada, shelleando a los binarios `zstd`/
// `gzip` del sistema (mismo criterio que 7z/ffmpegthumbnailer: no sumar
// una crate de descompresión aparte para esto).
/// Tope de lectura para buscar la miniatura embebida — el bloque TEST vive
/// cerca del arranque del archivo (es uno de los primeros bloques que
/// Blender escribe). Leer/descomprimir el archivo ENTERO era un OOM esperando
/// a pasar: un .blend con assets pesados llega a varios GB y se cargaba
/// completo en RAM solo para encontrar una miniatura de 256x256 (bug real).
const BLEND_SCAN_LIMIT: u64 = 16 * 1024 * 1024;

fn read_blend_bytes(path: &str) -> Result<Vec<u8>, String> {
    use std::io::Read;
    let mut magic = [0u8; 4];
    {
        let mut f = std::fs::File::open(path).map_err(|e| format!("No se pudo abrir el archivo: {e}"))?;
        let _ = f.read(&mut magic);
    }
    // Fuente de bytes: el archivo directo, o un descompresor del sistema por
    // stdout — en LOS DOS CASOS leído POR TANDAS con tope (BLEND_SCAN_LIMIT),
    // nunca `output()` (que junta todo el stdout) ni `fs::read` del archivo
    // entero.
    enum Src {
        Plain(std::fs::File),
        Child(std::process::Child),
    }
    let mut src = if magic == [0x28, 0xb5, 0x2f, 0xfd] {
        Src::Child(
            std::process::Command::new("zstd")
                .args(["-dc", path])
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::null())
                .spawn()
                .map_err(|e| format!("No se pudo ejecutar zstd: {e}"))?,
        )
    } else if magic[0] == 0x1f && magic[1] == 0x8b {
        Src::Child(
            std::process::Command::new("gzip")
                .args(["-dc", path])
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::null())
                .spawn()
                .map_err(|e| format!("No se pudo ejecutar gzip: {e}"))?,
        )
    } else {
        Src::Plain(std::fs::File::open(path).map_err(|e| format!("No se pudo leer el archivo: {e}"))?)
    };
    let mut data: Vec<u8> = Vec::new();
    let mut chunk = [0u8; 64 * 1024];
    let read_result = loop {
        let n = match &mut src {
            Src::Plain(f) => f.read(&mut chunk),
            Src::Child(c) => c.stdout.as_mut().unwrap().read(&mut chunk),
        };
        match n {
            Ok(0) => break Ok(()),
            Ok(n) => {
                data.extend_from_slice(&chunk[..n]);
                if data.len() as u64 >= BLEND_SCAN_LIMIT {
                    break Ok(()); // tope alcanzado: alcanza de sobra para el bloque TEST
                }
            }
            Err(e) => break Err(e),
        }
    };
    // No dejar el descompresor corriendo: al cerrar el pipe muere solo por
    // SIGPIPE, pero kill+wait explícito no cuesta nada y no deja zombies.
    if let Src::Child(ref mut c) = src {
        let _ = c.kill();
        let _ = c.wait();
    }
    read_result.map_err(|e| format!("No se pudo leer el archivo: {e}"))?;
    Ok(data)
}

/// Ancho, alto, y datos RGBA8 crudos de la miniatura embebida — None si
/// este .blend no tiene ninguna guardada (pasa con archivos guardados
/// sin la opción "Save Preview"/miniatura activada).
fn extract_blend_thumbnail_rgba(path: &str) -> Result<(u32, u32, Vec<u8>), String> {
    let data = read_blend_bytes(path)?;
    if !data.starts_with(b"BLENDER") {
        return Err("no es un .blend reconocible".to_string());
    }
    let mut search_from = 0usize;
    while let Some(rel) = data[search_from..].windows(4).position(|w| w == b"TEST") {
        let test_at = search_from + rel;
        for hdr_after_code in [20usize, 28usize] {
            let woff = test_at + 4 + hdr_after_code;
            if woff + 8 > data.len() {
                continue;
            }
            let w = i32::from_le_bytes(data[woff..woff + 4].try_into().unwrap());
            let h = i32::from_le_bytes(data[woff + 4..woff + 8].try_into().unwrap());
            if !(8..=4096).contains(&w) || !(8..=4096).contains(&h) {
                continue;
            }
            let (w, h) = (w as u32, h as u32);
            let need = w as usize * h as usize * 4;
            let pix_off = woff + 8;
            if pix_off + need <= data.len() {
                return Ok((w, h, data[pix_off..pix_off + need].to_vec()));
            }
        }
        search_from = test_at + 4;
    }
    Err("no se encontró una miniatura embebida (bloque TEST) en los primeros 16 MB de este .blend".to_string())
}

/// Genera (o reusa si ya existía) la miniatura de un .blend en la caché
/// estándar de miniaturas — mismo lugar/formato de nombre que
/// `generate_video_thumbnail`, así queda compartida con Dolphin/GNOME
/// también. A diferencia del video (donde ffmpegthumbnailer escribe los
/// chunks Thumb::URI/Thumb::MTime solo), acá SÍ hace falta agregarlos a
/// mano — estamos armando el PNG nosotros, no pasándoselo a otra
/// herramienta.
pub fn generate_blend_thumbnail(path: &str) -> Result<String, String> {
    if !thumbnail_allowed(path) {
        return Err("miniaturas desactivadas".to_string());
    }
    let home = std::env::var("HOME").map_err(|_| "sin $HOME".to_string())?;
    let thumb_dir = format!("{home}/.cache/thumbnails/normal");
    std::fs::create_dir_all(&thumb_dir).map_err(|e| e.to_string())?;

    let uri = format!("file://{}", percent_encode_path(path));
    let hash = format!("{:x}", md5::compute(uri.as_bytes()));
    let final_path = format!("{thumb_dir}/{hash}.png");
    if std::path::Path::new(&final_path).is_file() {
        if cached_thumbnail(path).is_some() {
            return Ok(final_path); // ya generada, y sigue vigente
        }
        // Miniatura de una versión VIEJA del .blend (MTime desfasado, ver
        // cached_thumbnail) — fuera, para regenerar de la actual.
        let _ = std::fs::remove_file(&final_path);
    }

    let (w, h, rgba) = extract_blend_thumbnail_rgba(path)?;
    let mtime = std::fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs().to_string())
        .unwrap_or_default();

    // Nombre temporal único, mismo criterio que generate_video_thumbnail
    // (escribir directo al nombre final dejaría a otro programa leyendo
    // un PNG a medio escribir).
    let tmp_path = format!("{thumb_dir}/.waypoint-tmp-{}-{}.png", std::process::id(), hash);
    let write_result = (|| -> Result<(), String> {
        let file = std::fs::File::create(&tmp_path).map_err(|e| e.to_string())?;
        let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), w, h);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        // Thumb::URI/Thumb::MTime — spec de miniaturas freedesktop.org,
        // lo mismo que ffmpegthumbnailer ya escribía solo para video.
        encoder.add_text_chunk("Thumb::URI".to_string(), uri.clone()).map_err(|e| e.to_string())?;
        if !mtime.is_empty() {
            encoder.add_text_chunk("Thumb::MTime".to_string(), mtime).map_err(|e| e.to_string())?;
        }
        let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
        writer.write_image_data(&rgba).map_err(|e| e.to_string())?;
        Ok(())
    })();
    if let Err(e) = write_result {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(format!("no se pudo escribir el PNG de la miniatura: {e}"));
    }

    // 0600 — puede revelar contenido de un proyecto privado, mismo
    // criterio que ya usa generate_video_thumbnail.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&tmp_path, std::fs::Permissions::from_mode(0o600));
    }
    std::fs::rename(&tmp_path, &final_path).map_err(|e| e.to_string())?;
    Ok(final_path)
}

// ---------- miniatura real de .ico — pedido real: "todavía no se puede
// ver el ícono de los .ico". Causa real, confirmada a fondo (no a
// ciegas): el sistema de este usuario (CachyOS) tiene el paquete
// gdk-pixbuf2 instalado pero SIN NINGUNO de sus módulos de formato — ni
// siquiera reinstalándolo a la fuerza (`pacman -S --overwrite '*'
// gdk-pixbuf2`) aparece un loader de .ico (confirmado mirando
// /usr/lib/gdk-pixbuf-2.0/2.10.0/loaders/, que solo tiene los módulos de
// OTROS paquetes — wmf, RAW de cámara — nada de png/jpeg/ico/bmp). PNG/
// JPG se ven igual porque GTK4 los decodifica con su PROPIO código,
// nunca pasan por gdk-pixbuf — pero .ico sí depende de ese mecanismo, que
// en este sistema no existe. No hay nada que instalar del lado del
// usuario para arreglar esto — así que se decodifica ACÁ, en Rust puro,
// sin pedirle nada a gdk-pixbuf.
//
// Formato .ico (spec de Microsoft, ICONDIR/ICONDIRENTRY): encabezado de 6
// bytes (reserved=0, type=1, count) + una entrada de 16 bytes por ícono
// embebido (ancho, alto — 0 significa 256 — cantidad de colores,
// reservado, planos, bits por pixel, tamaño en bytes, offset). Un .ico
// moderno casi siempre trae el tamaño más grande como un PNG completo
// EMBEBIDO tal cual (no un bitmap crudo) — ahí alcanza con sacar esos
// bytes derecho, ya es un PNG válido de por sí. El caso viejo (bitmap
// DIB crudo, sin comprimir) solo se soporta en 32 bits por pixel (BGRA,
// de abajo hacia arriba) — el caso más común en la práctica para
// íconos reales; paletas de 1/4/8 bits quedan sin soportar (raras en
// archivos .ico de verdad hoy en día) y caen al ícono genérico de
// siempre en vez de romper algo.
fn extract_ico_best_entry(data: &[u8]) -> Result<(u32, u32, Vec<u8>), String> {
    if data.len() < 6 || data[0] != 0 || data[1] != 0 || data[2] != 1 || data[3] != 0 {
        return Err("no es un .ico reconocible".to_string());
    }
    let count = u16::from_le_bytes([data[4], data[5]]) as usize;
    if count == 0 {
        return Err(".ico sin ninguna entrada".to_string());
    }
    let mut best: Option<(u32, u32, u32, u32)> = None; // (w, h, size, offset)
    for i in 0..count {
        let base = 6 + i * 16;
        if base + 16 > data.len() {
            break;
        }
        let w = if data[base] == 0 { 256 } else { data[base] as u32 };
        let h = if data[base + 1] == 0 { 256 } else { data[base + 1] as u32 };
        let size = u32::from_le_bytes(data[base + 8..base + 12].try_into().unwrap());
        let offset = u32::from_le_bytes(data[base + 12..base + 16].try_into().unwrap());
        let area = w * h;
        if best.map(|(bw, bh, _, _)| area > bw * bh).unwrap_or(true) {
            best = Some((w, h, size, offset));
        }
    }
    let (w, h, size, offset) = best.ok_or("no se encontró ninguna entrada usable")?;
    let (offset, size) = (offset as usize, size as usize);
    if offset + size > data.len() {
        return Err("entrada de .ico corrupta (offset fuera de rango)".to_string());
    }
    let entry = &data[offset..offset + size];

    // Caso más común hoy: la entrada YA es un PNG completo embebido tal
    // cual — sus propios bytes son el resultado final, sin decodificar
    // nada nosotros.
    if entry.starts_with(&[0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A]) {
        return Ok((w, h, entry.to_vec()));
    }

    // Caso clásico: bitmap DIB crudo (BITMAPINFOHEADER, 40 bytes) sin
    // comprimir. biHeight viene DUPLICADO (máscara XOR + máscara AND
    // apiladas) — el alto real del ícono es la mitad. Solo 32bpp
    // soportado acá (BGRA, filas de abajo hacia arriba, sin paleta).
    if entry.len() < 40 {
        return Err("entrada de .ico ni PNG ni BITMAPINFOHEADER válido".to_string());
    }
    let bi_width = i32::from_le_bytes(entry[4..8].try_into().unwrap());
    let bi_height = i32::from_le_bytes(entry[8..12].try_into().unwrap());
    let bi_bit_count = u16::from_le_bytes(entry[14..16].try_into().unwrap());
    let bi_compression = u32::from_le_bytes(entry[16..20].try_into().unwrap());
    if bi_compression != 0 || bi_bit_count != 32 {
        return Err(format!("bitmap DIB de .ico no soportado (bpp={bi_bit_count}, compresión={bi_compression})"));
    }
    let real_w = bi_width.unsigned_abs();
    let real_h = (bi_height.unsigned_abs()) / 2;
    if !(1..=1024).contains(&real_w) || !(1..=1024).contains(&real_h) {
        return Err("dimensiones de bitmap DIB fuera de rango".to_string());
    }
    let pixels_off = 40usize; // sin paleta a 32bpp
    let need = real_w as usize * real_h as usize * 4;
    if pixels_off + need > entry.len() {
        return Err("bitmap DIB de .ico truncado".to_string());
    }
    let bgra = &entry[pixels_off..pixels_off + need];
    // BGRA -> RGBA, y de abajo-hacia-arriba a arriba-hacia-abajo (mismo
    // orden que espera el encoder PNG más abajo).
    let mut rgba = vec![0u8; need];
    for row in 0..real_h as usize {
        let src_row = real_h as usize - 1 - row; // BMP: última fila = arriba de la imagen
        let src = &bgra[src_row * real_w as usize * 4..(src_row + 1) * real_w as usize * 4];
        let dst = &mut rgba[row * real_w as usize * 4..(row + 1) * real_w as usize * 4];
        for px in 0..real_w as usize {
            dst[px * 4] = src[px * 4 + 2]; // R <- B
            dst[px * 4 + 1] = src[px * 4 + 1]; // G
            dst[px * 4 + 2] = src[px * 4]; // B <- R
            dst[px * 4 + 3] = src[px * 4 + 3]; // A
        }
    }
    // Reencodeado como PNG acá mismo (no bitmap crudo) para que el resto
    // de generate_ico_thumbnail no tenga que distinguir los dos casos.
    let mut png_bytes = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut png_bytes, real_w, real_h);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
        writer.write_image_data(&rgba).map_err(|e| e.to_string())?;
    }
    Ok((real_w, real_h, png_bytes))
}

/// Genera (o reusa) la miniatura real de un .ico en la caché estándar —
/// mismo criterio que generate_blend_thumbnail. A diferencia de ese caso,
/// acá el resultado YA viene como bytes PNG completos (embebidos tal cual
/// o reencodeados a mano arriba) — no hace falta encoder propio con
/// Thumb::URI/Thumb::MTime; escribir esos bytes derecho alcanza (esta
/// miniatura es solo para uso interno de esta app, no necesita cumplir
/// la spec de miniaturas al pie de la letra como si otro explorador
/// fuera a leerla).
pub fn generate_ico_thumbnail(path: &str) -> Result<String, String> {
    if !thumbnail_allowed(path) {
        return Err("miniaturas desactivadas".to_string());
    }
    let home = std::env::var("HOME").map_err(|_| "sin $HOME".to_string())?;
    let thumb_dir = format!("{home}/.cache/thumbnails/waypoint-ico");
    std::fs::create_dir_all(&thumb_dir).map_err(|e| e.to_string())?;

    let uri = format!("file://{}", percent_encode_path(path));
    let hash = format!("{:x}", md5::compute(uri.as_bytes()));
    let final_path = format!("{thumb_dir}/{hash}.png");
    if std::path::Path::new(&final_path).is_file() {
        return Ok(final_path);
    }

    let data = std::fs::read(path).map_err(|e| format!("No se pudo leer el archivo: {e}"))?;
    let (_w, _h, png_bytes) = extract_ico_best_entry(&data)?;

    let tmp_path = format!("{thumb_dir}/.waypoint-tmp-{}-{}.png", std::process::id(), hash);
    std::fs::write(&tmp_path, &png_bytes).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&tmp_path, std::fs::Permissions::from_mode(0o600));
    }
    std::fs::rename(&tmp_path, &final_path).map_err(|e| e.to_string())?;
    Ok(final_path)
}

/// Miniatura de un .gif a partir de su PRIMER frame — mismo motivo que
/// .ico (ver el comentario de arriba): este sistema no tiene el módulo
/// de gdk-pixbuf para gif instalado, así que apuntar un gtk::Image
/// directo al archivo no mostraba nada (bug real encontrado por captura
/// de pantalla, no reportado a mano: un .gif en Descargas aparecía sin
/// ícono, mientras que .docx/.zip/.AppImage al lado sí se veían bien).
/// El crate `gif` decodifica directo a RGBA (`ColorOutput::RGBA`), así
/// que solo hace falta reencodear ese primer frame como PNG con el
/// mismo encoder que ya usa `generate_ico_thumbnail`.
pub fn generate_gif_thumbnail(path: &str) -> Result<String, String> {
    if !thumbnail_allowed(path) {
        return Err("miniaturas desactivadas".to_string());
    }
    let home = std::env::var("HOME").map_err(|_| "sin $HOME".to_string())?;
    let thumb_dir = format!("{home}/.cache/thumbnails/waypoint-gif");
    std::fs::create_dir_all(&thumb_dir).map_err(|e| e.to_string())?;

    let uri = format!("file://{}", percent_encode_path(path));
    let hash = format!("{:x}", md5::compute(uri.as_bytes()));
    let final_path = format!("{thumb_dir}/{hash}.png");
    if std::path::Path::new(&final_path).is_file() {
        return Ok(final_path);
    }

    let file = std::fs::File::open(path).map_err(|e| format!("No se pudo leer el archivo: {e}"))?;
    let mut options = gif::DecodeOptions::new();
    options.set_color_output(gif::ColorOutput::RGBA);
    let mut decoder = options.read_info(file).map_err(|e| e.to_string())?;
    let frame = decoder
        .read_next_frame()
        .map_err(|e| e.to_string())?
        .ok_or("el .gif no tiene ningún frame")?;
    let (w, h) = (frame.width as u32, frame.height as u32);

    let mut png_bytes = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut png_bytes, w, h);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
        writer.write_image_data(&frame.buffer).map_err(|e| e.to_string())?;
    }

    let tmp_path = format!("{thumb_dir}/.waypoint-tmp-{}-{}.png", std::process::id(), hash);
    std::fs::write(&tmp_path, &png_bytes).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&tmp_path, std::fs::Permissions::from_mode(0o600));
    }
    std::fs::rename(&tmp_path, &final_path).map_err(|e| e.to_string())?;
    Ok(final_path)
}

/// Achica (con caché) la portada de un álbum/carpeta ("cover.jpg",
/// "folder.png"...) para que `gtk::Image` no tenga que decodificar el
/// archivo ORIGINAL entero (a veces varios MB, resolución de sobra) por
/// cada carpeta — bug real reportado: "en carpetas muy grandes de
/// archivos con portadas (como música), parece que llega a un límite de
/// cuántas portadas carga". Antes `find_inner_icon_preview` (fs_ops.rs)
/// devolvía la ruta del archivo de portada TAL CUAL, así que decodificar
/// cientos de portadas de álbum a resolución completa durante el layout
/// inicial de una biblioteca grande se sentía como "se traba"/"no carga
/// más". Mismo criterio que generate_ico_thumbnail/generate_gif_
/// thumbnail: se decodifica UNA vez, se achica, y se cachea — de ahí en
/// más es solo leer un PNG chico ya listo.
///
/// Reescalado nearest-neighbor (no bilinear/promediado) — a propósito:
/// esto es una miniatura de ícono de carpeta, no una vista previa de
/// verdad (esa ya existe aparte, ver preview_dialog.rs), así que no vale
/// la pena la complejidad extra de un filtro de calidad para algo que se
/// va a ver a 32-128px.
fn resize_rgba_quality(src: &[u8], sw: u32, sh: u32, dw: u32, dh: u32) -> Option<Vec<u8>> {
    use fast_image_resize as fr;
    let src_img = fr::images::Image::from_vec_u8(sw, sh, src.to_vec(), fr::PixelType::U8x4).ok()?;
    let mut dst_img = fr::images::Image::new(dw, dh, fr::PixelType::U8x4);
    let opts = fr::ResizeOptions::new().resize_alg(fr::ResizeAlg::Convolution(fr::FilterType::CatmullRom));
    fr::Resizer::new().resize(&src_img, &mut dst_img, &opts).ok()?;
    Some(dst_img.into_vec())
}

fn downscale_rgba_nearest(src: &[u8], sw: u32, sh: u32, max_dim: u32) -> (u32, u32, Vec<u8>) {
    if sw <= max_dim && sh <= max_dim {
        return (sw, sh, src.to_vec());
    }
    let scale = max_dim as f64 / sw.max(sh) as f64;
    let dw = ((sw as f64 * scale).round() as u32).max(1);
    let dh = ((sh as f64 * scale).round() as u32).max(1);
    // Reducción con filtro de calidad (fast_image_resize, SIMD); si algo
    // falla se cae al vecino más cercano de más abajo.
    if let Some(out) = resize_rgba_quality(src, sw, sh, dw, dh) {
        return (dw, dh, out);
    }
    let mut out = vec![0u8; dw as usize * dh as usize * 4];
    for y in 0..dh {
        let sy = ((y as f64 / dh as f64) * sh as f64) as u32;
        let sy = sy.min(sh - 1);
        for x in 0..dw {
            let sx = ((x as f64 / dw as f64) * sw as f64) as u32;
            let sx = sx.min(sw - 1);
            let src_i = (sy as usize * sw as usize + sx as usize) * 4;
            let dst_i = (y as usize * dw as usize + x as usize) * 4;
            out[dst_i..dst_i + 4].copy_from_slice(&src[src_i..src_i + 4]);
        }
    }
    (dw, dh, out)
}

/// Decodifica un PNG a RGBA8 sin importar el color-type/profundidad
/// original (paleta, escala de grises, RGB sin alfa, 16 bits...) — las
/// `Transformations` de la crate `png` normalizan todo a un solo formato
/// para no tener que distinguir casos a mano acá. Versión POR BYTES: la
/// usan tanto el decoder de archivo como la portada embebida en tags de
/// audio (que vive en memoria, no en disco).
fn decode_png_rgba_bytes(data: &[u8]) -> Result<(u32, u32, Vec<u8>), String> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(data));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16 | png::Transformations::ALPHA);
    let mut reader = decoder.read_info().map_err(|e| e.to_string())?;
    let mut buf = vec![0u8; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).map_err(|e| e.to_string())?;
    if info.color_type != png::ColorType::Rgba || info.bit_depth != png::BitDepth::Eight {
        return Err(format!("PNG con formato no normalizado a RGBA8 ({:?}/{:?})", info.color_type, info.bit_depth));
    }
    Ok((info.width, info.height, buf[..info.buffer_size()].to_vec()))
}

fn decode_png_rgba(path: &str) -> Result<(u32, u32, Vec<u8>), String> {
    let data = std::fs::read(path).map_err(|e| e.to_string())?;
    decode_png_rgba_bytes(&data)
}

/// Decodifica un JPEG a RGBA8 — jpeg-decoder devuelve
/// RGB24 (el caso normal, JFIF) o L8 (escala de grises); CMYK32/L16 se
/// rechazan en vez de adivinar la conversión de color.
/// Con `fit` el JPEG se decodifica ya reducido (escalado DCT 1/2, 1/4 o 1/8, el que deje la imagen
/// todavia >= `fit` en los dos lados): para una miniatura de 256 px no hace falta sacar los 24 millones
/// de pixeles. Misma idea que el «scale on load» de gdk-pixbuf y libjpeg-turbo.
fn decode_jpeg_rgba_scaled(data: &[u8], fit: Option<u16>) -> Result<(u32, u32, Vec<u8>), String> {
    let mut decoder = jpeg_decoder::Decoder::new(std::io::Cursor::new(data));
    if let Some(fit) = fit {
        decoder.read_info().map_err(|e| e.to_string())?;
        decoder.scale(fit, fit).map_err(|e| e.to_string())?;
    }
    let pixels = decoder.decode().map_err(|e| e.to_string())?;
    let info = decoder.info().ok_or("no se pudo leer el encabezado del .jpg")?;
    let (w, h) = (info.width as u32, info.height as u32);
    let rgba = match info.pixel_format {
        jpeg_decoder::PixelFormat::RGB24 => pixels.as_chunks::<3>().0.iter().flat_map(|p| [p[0], p[1], p[2], 255]).collect(),
        jpeg_decoder::PixelFormat::L8 => pixels.iter().flat_map(|&l| [l, l, l, 255]).collect(),
        other => return Err(format!("formato de .jpg no soportado: {other:?}")),
    };
    Ok((w, h, rgba))
}

/// ¿Es una foto (PNG/JPEG) que no se puede mostrar desde el original? Las grandes, porque GTK las
/// decodifica enteras (15 MB una de 2400x1600) y las conserva aunque el ícono mida 22 px; las
/// marcadas como giradas (fotos de celular), porque GTK ignora esa marca y salen de lado.
pub fn raster_needs_thumbnail(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    [".png", ".jpg", ".jpeg"].iter().any(|e| lower.ends_with(e))
        && imagesize::size(path).is_ok_and(|s| s.width.max(s.height) > 384 || jpeg_orientation(path) != 1)
}

/// Marca de giro (EXIF Orientation, 1 a 8) de un JPEG; 1 (derecha) si no la tiene o no se entiende.
/// Solo lee el encabezado.
pub fn jpeg_orientation(path: &str) -> u8 {
    let lower = path.to_ascii_lowercase();
    if !(lower.ends_with(".jpg") || lower.ends_with(".jpeg")) {
        return 1;
    }
    let Ok(file) = std::fs::File::open(path) else { return 1 };
    let mut decoder = jpeg_decoder::Decoder::new(std::io::BufReader::new(file));
    if decoder.read_info().is_err() {
        return 1;
    }
    decoder.exif_data().map_or(1, exif_orientation)
}

/// Ancho y alto tal como se ve la foto: en las giradas un cuarto de vuelta, al revés de como está
/// guardada.
pub fn upright_size<T>(path: &str, width: T, height: T) -> (T, T) {
    if jpeg_orientation(path) >= 5 {
        (height, width)
    } else {
        (width, height)
    }
}

/// Busca la etiqueta 0x0112 en el primer directorio de un bloque EXIF (formato TIFF).
fn exif_orientation(tiff: &[u8]) -> u8 {
    let little = match tiff.get(..2) {
        Some(b"II") => true,
        Some(b"MM") => false,
        _ => return 1,
    };
    let short = |at: usize| tiff.get(at..at + 2).map(|b| if little { u16::from_le_bytes([b[0], b[1]]) } else { u16::from_be_bytes([b[0], b[1]]) });
    let Some(ifd) = tiff.get(4..8).map(|b| [b[0], b[1], b[2], b[3]]) else { return 1 };
    let ifd = if little { u32::from_le_bytes(ifd) } else { u32::from_be_bytes(ifd) } as usize;
    let Some(entries) = short(ifd) else { return 1 };
    (0..entries as usize)
        .map(|i| ifd + 2 + i * 12)
        .find(|&at| short(at) == Some(0x0112))
        .and_then(|at| short(at + 8))
        .filter(|v| (1..=8).contains(v))
        .map_or(1, |v| v as u8)
}

/// Endereza una imagen RGBA según su marca de giro. En 5 a 8 el ancho y el alto se intercambian.
fn orient_rgba(rgba: Vec<u8>, w: u32, h: u32, orientation: u8) -> (u32, u32, Vec<u8>) {
    if orientation <= 1 || orientation > 8 {
        return (w, h, rgba);
    }
    let (dw, dh) = if orientation >= 5 { (h, w) } else { (w, h) };
    let mut out = vec![0u8; rgba.len()];
    for y in 0..dh {
        for x in 0..dw {
            // Qué píxel del original va en (x, y).
            let (sx, sy) = match orientation {
                2 => (w - 1 - x, y),
                3 => (w - 1 - x, h - 1 - y),
                4 => (x, h - 1 - y),
                5 => (y, x),
                6 => (y, h - 1 - x),
                7 => (w - 1 - y, h - 1 - x),
                _ => (w - 1 - y, x),
            };
            let from = (sy as usize * w as usize + sx as usize) * 4;
            let to = (y as usize * dw as usize + x as usize) * 4;
            out[to..to + 4].copy_from_slice(&rgba[from..from + 4]);
        }
    }
    (dw, dh, out)
}

/// PNG/JPEG decodificado, achicado a `max` de lado mayor y derecho.
fn photo_rgba(path: &str, max: u32) -> Result<(u32, u32, Vec<u8>), String> {
    let lower = path.to_lowercase();
    let (w, h, rgba) = if lower.ends_with(".png") {
        decode_png_rgba(path)?
    } else if lower.ends_with(".jpg") || lower.ends_with(".jpeg") {
        decode_jpeg_rgba_scaled(&std::fs::read(path).map_err(|e| e.to_string())?, Some(max as u16))?
    } else {
        return Err("formato de portada no soportado para miniatura".to_string());
    };
    let (w, h, rgba) = downscale_rgba_nearest(&rgba, w, h, max);
    Ok(orient_rgba(rgba, w, h, jpeg_orientation(path)))
}

/// Copias de fotos y portadas. No es la carpeta de las portadas de audio: las que versiones
/// anteriores guardaron ahí están sin enderezar y no deben volver a usarse.
const PHOTO_DIR: &str = "waypoint-photo";

/// Dónde va la copia de una foto, y la fecha del original para saber si sigue valiendo.
fn photo_copy_paths(path: &str, subdir: &str) -> Option<(String, String, String)> {
    let home = std::env::var("HOME").ok()?;
    let dir = format!("{home}/.cache/thumbnails/{subdir}");
    let mtime = std::fs::metadata(path).ok().and_then(|m| m.modified().ok()).and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs().to_string()).unwrap_or_default();
    let file = format!("{dir}/{}", uri_thumb_name(path));
    Some((dir, file, mtime))
}

fn valid_photo_copy(file: &str, mtime: &str) -> bool {
    std::path::Path::new(file).is_file() && png_text_chunk(file, "Thumb::MTime").is_none_or(|t| t == mtime)
}

/// Solo mira la caché (barato): la copia chica de una foto, si existe y sigue vigente.
pub fn cached_cover_thumbnail(path: &str) -> Option<String> {
    let (_, file, mtime) = photo_copy_paths(path, PHOTO_DIR)?;
    valid_photo_copy(&file, &mtime).then_some(file)
}

/// Para la vista previa: GTK no endereza las fotos marcadas como giradas, así que se le da una
/// copia derecha. None si la foto no está marcada (se muestra el original).
pub fn generate_upright_preview(path: &str) -> Option<String> {
    if jpeg_orientation(path) == 1 {
        return None;
    }
    generate_photo_copy(path, "waypoint-photo-big", 2048).ok()
}

pub fn generate_cover_thumbnail(path: &str) -> Result<String, String> {
    if !thumbnail_allowed(path) {
        return Err("miniaturas desactivadas".to_string());
    }
    generate_photo_copy(path, PHOTO_DIR, 256)
}

fn generate_photo_copy(path: &str, subdir: &str, max: u32) -> Result<String, String> {
    let (thumb_dir, final_path, mtime) = photo_copy_paths(path, subdir).ok_or("sin $HOME")?;
    // MTime del original como chunk tEXt del PNG (mismo criterio que Thumb::MTime de la spec) para
    // que editar la foto no muestre para siempre la copia de la versión vieja.
    if valid_photo_copy(&final_path, &mtime) {
        return Ok(final_path);
    }
    std::fs::create_dir_all(&thumb_dir).map_err(|e| e.to_string())?;
    let (w, h, rgba) = photo_rgba(path, max)?;

    let mut png_bytes = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut png_bytes, w, h);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        if !mtime.is_empty() {
            let _ = encoder.add_text_chunk("Thumb::MTime".to_string(), mtime);
        }
        let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
        writer.write_image_data(&rgba).map_err(|e| e.to_string())?;
    }

    let tmp_path = format!("{thumb_dir}/.waypoint-tmp-{}-{}", std::process::id(), uri_thumb_name(path));
    std::fs::write(&tmp_path, &png_bytes).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&tmp_path, std::fs::Permissions::from_mode(0o600));
    }
    std::fs::rename(&tmp_path, &final_path).map_err(|e| e.to_string())?;
    Ok(final_path)
}

// ---------------------------------------------------------------------------
// Miniaturas de formatos de imagen que GTK4 no decodifica solo (en este
// sistema no hay NINGÚN módulo de gdk-pixbuf instalado): AVIF, WebP, HEIC,
// JPEG XL, BMP, TIFF, PSD, SVG, RAW de cámara, etc. Se convierten una vez a
// un PNG chico con las herramientas del sistema (ffmpeg, ImageMagick,
// rsvg-convert, avifdec) y se cachean — mismo esquema que el resto de las
// miniaturas generadas. Si ninguna herramienta está instalada, no pasa
// nada: la fila queda con el ícono genérico del tipo.
// ---------------------------------------------------------------------------

/// Extensiones de imagen que se resuelven con herramientas externas (todo
/// lo que no sea PNG/JPEG, que GTK decodifica nativo, ni .ico/.gif, que
/// tienen decodificador propio en Rust).
pub const TOOL_IMAGE_EXTENSIONS: &[&str] = &[
    "avif", "avifs", "webp", "heic", "heif", "jxl", "bmp", "dib", "tif", "tiff", "psd", "psb", "svg", "svgz", "jp2", "j2k", "tga", "dds", "exr", "hdr", "pcx",
    "pbm", "pgm", "ppm", "pnm", "qoi", "xpm", "xbm", "xcf", "icns", "apng", "cur", "wbmp", "fits", "sgi", "pict",
    // RAW de cámara
    "cr2", "cr3", "crw", "nef", "nrw", "arw", "sr2", "srf", "dng", "orf", "rw2", "raf", "pef", "srw", "x3f", "3fr", "erf", "kdc", "mef", "mos", "mrw", "raw",
];

pub fn is_tool_image_extension(ext: &str) -> bool {
    TOOL_IMAGE_EXTENSIONS.contains(&ext)
}

fn tool_thumb_paths(path: &str, subdir: &str) -> Option<(String, String)> {
    let home = std::env::var("HOME").ok()?;
    let dir = format!("{home}/.cache/thumbnails/{subdir}");
    let meta = std::fs::metadata(path).ok()?;
    let final_path = format!("{dir}/{}", tool_thumb_name(path, &meta));
    Some((dir, final_path))
}

fn tool_thumb_name(path: &str, meta: &std::fs::Metadata) -> String {
    let mtime = meta.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs()).unwrap_or(0);
    let key = format!("file://{}|{}|{}", percent_encode_path(path), mtime, meta.len());
    format!("{:x}.png", md5::compute(key.as_bytes()))
}

fn uri_thumb_name(path: &str) -> String {
    format!("{:x}.png", md5::compute(format!("file://{}", percent_encode_path(path)).as_bytes()))
}

/// Los nombres que hay en las cachés de miniaturas, leídos de una vez. Al listar una carpeta de
/// miles de archivos evita preguntarle al disco, archivo por archivo, por miniaturas que casi
/// nunca existen; si el nombre está, se valida igual que siempre.
pub struct ThumbIndex {
    system: std::collections::HashSet<String>,
    tool: std::collections::HashSet<String>,
    document: std::collections::HashSet<String>,
    audio: std::collections::HashSet<String>,
}

impl ThumbIndex {
    pub fn read() -> Self {
        let home = std::env::var("HOME").unwrap_or_default();
        let names = |subdirs: &[&str]| -> std::collections::HashSet<String> {
            subdirs
                .iter()
                .filter_map(|sub| std::fs::read_dir(format!("{home}/.cache/thumbnails/{sub}")).ok())
                .flat_map(|read| read.flatten().filter_map(|e| e.file_name().into_string().ok()))
                .collect()
        };
        Self {
            system: names(&["normal", "large"]),
            tool: names(&["waypoint-img"]),
            document: names(&["waypoint-doc"]),
            audio: names(&["waypoint-cover"]),
        }
    }

    pub fn system(&self, path: &str) -> Option<String> {
        (!self.system.is_empty() && self.system.contains(&uri_thumb_name(path))).then(|| cached_thumbnail(path)).flatten()
    }

    pub fn audio_cover(&self, path: &str) -> Option<String> {
        (!self.audio.is_empty() && self.audio.contains(&uri_thumb_name(path))).then(|| cached_audio_cover(path)).flatten()
    }

    pub fn tool(&self, path: &str, meta: &std::fs::Metadata) -> Option<String> {
        (!self.tool.is_empty() && self.tool.contains(&tool_thumb_name(path, meta))).then(|| cached_tool_thumbnail(path)).flatten()
    }

    pub fn document(&self, path: &str, meta: &std::fs::Metadata) -> Option<String> {
        (!self.document.is_empty() && self.document.contains(&tool_thumb_name(path, meta))).then(|| cached_document_thumbnail(path)).flatten()
    }
}

/// Solo mira la caché (barato, se llama por cada archivo al listar).
pub fn cached_tool_thumbnail(path: &str) -> Option<String> {
    let (_, final_path) = tool_thumb_paths(path, "waypoint-img")?;
    std::path::Path::new(&final_path).is_file().then_some(final_path)
}

/// Corre un comando con tope de tiempo (una herramienta colgada con un
/// archivo corrupto no puede trabar el hilo de miniaturas para siempre).
fn run_tool_with_timeout(mut cmd: std::process::Command, secs: u64) -> bool {
    cmd.stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).stdin(std::process::Stdio::null());
    let Ok(mut child) = cmd.spawn() else { return false };
    let start = std::time::Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return status.success(),
            Ok(None) => {
                if start.elapsed() > std::time::Duration::from_secs(secs) {
                    let _ = child.kill();
                    let _ = child.wait();
                    return false;
                }
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            Err(_) => return false,
        }
    }
}

/// Genera (con caché) la miniatura de una imagen en un formato que GTK no
/// decodifica. Prueba, en orden, las herramientas que sirven para ese
/// formato. Devuelve la ruta del PNG.
pub fn generate_tool_thumbnail(path: &str) -> Result<String, String> {
    if !thumbnail_allowed(path) {
        return Err("miniaturas desactivadas".to_string());
    }
    generate_tool_image(path, 256, "waypoint-img")
}

/// Versión grande (vista previa con Espacio) de lo mismo.
pub fn generate_tool_preview(path: &str) -> Result<String, String> {
    generate_tool_image(path, 1600, "waypoint-img-big")
}

fn generate_tool_image(path: &str, max: u32, subdir: &str) -> Result<String, String> {
    let max_s = max.to_string();
    let max_wh = format!("{max}x{max}>");
    let ffmpeg_scale = format!("scale='min({max},iw)':-2");
    let (dir, final_path) = tool_thumb_paths(path, subdir).ok_or("sin $HOME o archivo ilegible")?;
    if std::path::Path::new(&final_path).is_file() {
        return Ok(final_path);
    }
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let tmp = format!("{dir}/.waypoint-tmp-{}-{}.png", std::process::id(), std::path::Path::new(&final_path).file_stem().and_then(|s| s.to_str()).unwrap_or("x"));
    let ext = std::path::Path::new(path).extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();

    let ok_file = |p: &str| std::fs::metadata(p).map(|m| m.len() > 0).unwrap_or(false);
    let mut done = false;

    // SVG: rsvg-convert es lo más fiel.
    if matches!(ext.as_str(), "svg" | "svgz") {
        let mut c = std::process::Command::new("rsvg-convert");
        c.args(["-w", max_s.as_str(), "-h", max_s.as_str(), "--keep-aspect-ratio", "-o", &tmp, path]);
        done = run_tool_with_timeout(c, 10) && ok_file(&tmp);
    }
    // RAW y formatos de edición: ImageMagick primero (tiene los delegados).
    let magick_first = matches!(
        ext.as_str(),
        "cr2" | "cr3" | "crw" | "nef" | "nrw" | "arw" | "sr2" | "srf" | "dng" | "orf" | "rw2" | "raf" | "pef" | "srw" | "x3f" | "3fr" | "erf" | "kdc" | "mef" | "mos" | "mrw" | "raw" | "psd" | "psb" | "xcf" | "heic" | "heif"
    );
    let try_ffmpeg = |tmp: &str| {
        let mut c = std::process::Command::new("ffmpeg");
        c.args(["-v", "error", "-y", "-i", path, "-frames:v", "1", "-vf", ffmpeg_scale.as_str(), "-f", "image2", "-c:v", "png", tmp]);
        run_tool_with_timeout(c, 15) && ok_file(tmp)
    };
    let try_magick = |tmp: &str| {
        let src = format!("{path}[0]");
        let target = format!("png:{tmp}");
        for bin in ["magick", "convert"] {
            let mut c = std::process::Command::new(bin);
            c.args([src.as_str(), "-auto-orient", "-thumbnail", max_wh.as_str(), target.as_str()]);
            if run_tool_with_timeout(c, 20) && ok_file(tmp) {
                return true;
            }
        }
        false
    };
    if !done && magick_first {
        done = try_magick(&tmp) || try_ffmpeg(&tmp);
    }
    if !done {
        done = try_ffmpeg(&tmp) || try_magick(&tmp);
    }
    // AVIF sin ffmpeg/magick con soporte: libavif directo (sale a tamaño
    // completo, se achica con los helpers de Rust de más arriba).
    if !done && matches!(ext.as_str(), "avif" | "avifs") {
        let big = format!("{tmp}.big.png");
        let mut c = std::process::Command::new("avifdec");
        c.args(["--jobs", "1", path, &big]);
        if run_tool_with_timeout(c, 20) && ok_file(&big) {
            if let Some(thumb) = shrink_png_file(&big, max) {
                let _ = std::fs::write(&tmp, thumb);
                done = ok_file(&tmp);
            }
        }
        let _ = std::fs::remove_file(&big);
    }
    if !done {
        let _ = std::fs::remove_file(&tmp);
        return Err("ninguna herramienta pudo decodificar la imagen".to_string());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600));
    }
    std::fs::rename(&tmp, &final_path).map_err(|e| e.to_string())?;
    Ok(final_path)
}

// ---- Miniaturas de documentos (PDF, Office, etc.) ----

struct DocThumbnailer {
    mimes: Vec<String>,
    exec: String,
    try_exec: Option<String>,
}

/// Miniaturadores del sistema (`.thumbnailer`, spec freedesktop) que sirven para
/// documentos. Los de imagen/video/audio se dejan afuera: esos ya tienen su camino.
fn doc_thumbnailers() -> &'static Vec<DocThumbnailer> {
    static CACHE: OnceLock<Vec<DocThumbnailer>> = OnceLock::new();
    CACHE.get_or_init(|| {
        let mut dirs = vec!["/usr/share/thumbnailers".to_string(), "/usr/local/share/thumbnailers".to_string()];
        if let Ok(home) = std::env::var("HOME") {
            dirs.push(format!("{home}/.local/share/thumbnailers"));
        }
        let mut out = Vec::new();
        for dir in dirs {
            let Ok(read) = std::fs::read_dir(&dir) else { continue };
            for entry in read.flatten() {
                let Ok(text) = std::fs::read_to_string(entry.path()) else { continue };
                let (mut exec, mut try_exec, mut mimes) = (None, None, Vec::new());
                for line in text.lines() {
                    if let Some(v) = line.strip_prefix("Exec=") {
                        exec = Some(v.trim().to_string());
                    } else if let Some(v) = line.strip_prefix("TryExec=") {
                        try_exec = Some(v.trim().to_string());
                    } else if let Some(v) = line.strip_prefix("MimeType=") {
                        mimes = v
                            .split(';')
                            .map(str::trim)
                            .filter(|m| !m.is_empty() && !m.starts_with("image/") && !m.starts_with("video/") && !m.starts_with("audio/"))
                            .map(String::from)
                            .collect();
                    }
                }
                if let (Some(exec), false) = (exec, mimes.is_empty()) {
                    out.push(DocThumbnailer { mimes, exec, try_exec });
                }
            }
        }
        out
    })
}

fn binary_exists(name: &str) -> bool {
    if name.contains('/') {
        return std::path::Path::new(name).is_file();
    }
    std::env::var("PATH").unwrap_or_default().split(':').any(|d| std::path::Path::new(d).join(name).is_file())
}

fn is_pdf(mime: Option<&str>, ext: Option<&str>) -> bool {
    mime == Some("application/pdf") || ext == Some("pdf")
}

/// ¿Vale la pena intentar una miniatura de documento para este archivo?
pub fn is_document_thumbnail_candidate(mime: Option<&str>, ext: Option<&str>) -> bool {
    if is_pdf(mime, ext) {
        return binary_exists("pdftoppm") || doc_thumbnailers().iter().any(|t| t.mimes.iter().any(|m| m == "application/pdf"));
    }
    let Some(mime) = mime else { return false };
    doc_thumbnailers().iter().any(|t| t.mimes.iter().any(|m| m == mime) && t.try_exec.as_deref().is_none_or(binary_exists))
}

fn doc_none_marker(final_path: &str) -> String {
    final_path.trim_end_matches(".png").to_string() + ".none"
}

/// Solo mira la caché (barato, se llama por cada archivo al listar).
pub fn cached_document_thumbnail(path: &str) -> Option<String> {
    let (_, final_path) = tool_thumb_paths(path, "waypoint-doc")?;
    std::path::Path::new(&final_path).is_file().then_some(final_path)
}

/// Genera (con caché) la miniatura de un documento: la primera página de un PDF con
/// `pdftoppm`, o lo que sepa hacer el miniaturador del sistema para ese tipo. Si ninguno
/// puede, deja una marca para no reintentar en cada listado.
pub fn generate_document_thumbnail(path: &str, mime: Option<&str>) -> Result<String, String> {
    if !thumbnail_allowed(path) {
        return Err("miniaturas desactivadas".to_string());
    }
    let (dir, final_path) = tool_thumb_paths(path, "waypoint-doc").ok_or("sin $HOME o archivo ilegible")?;
    if std::path::Path::new(&final_path).is_file() {
        return Ok(final_path);
    }
    let none = doc_none_marker(&final_path);
    if std::path::Path::new(&none).exists() {
        return Err("ya se intentó y no se pudo".to_string());
    }
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let stem = std::path::Path::new(&final_path).file_stem().and_then(|s| s.to_str()).unwrap_or("x").to_string();
    let tmp = format!("{dir}/.waypoint-tmp-{}-{stem}.png", std::process::id());
    let ext = std::path::Path::new(path).extension().map(|e| e.to_string_lossy().to_lowercase());
    let ok_file = |p: &str| std::fs::metadata(p).map(|m| m.len() > 0).unwrap_or(false);
    let mut done = false;

    if is_pdf(mime, ext.as_deref()) {
        // pdftoppm agrega ".png" solo; -singlefile evita el sufijo de número de página.
        let prefix = tmp.trim_end_matches(".png").to_string();
        let mut c = std::process::Command::new("pdftoppm");
        c.args(["-png", "-singlefile", "-scale-to", "256", "-f", "1", "-l", "1", path, &prefix]);
        done = run_tool_with_timeout(c, 20) && ok_file(&tmp);
    }
    if !done {
        if let Some(mime) = mime {
            let uri = format!("file://{}", percent_encode_path(path));
            for t in doc_thumbnailers().iter().filter(|t| t.mimes.iter().any(|m| m == mime)) {
                if t.try_exec.as_deref().is_some_and(|b| !binary_exists(b)) {
                    continue;
                }
                let mut parts = t.exec.split_whitespace().map(|a| a.replace("%i", path).replace("%u", &uri).replace("%o", &tmp).replace("%s", "256"));
                let Some(bin) = parts.next() else { continue };
                let mut c = std::process::Command::new(bin);
                c.args(parts);
                if run_tool_with_timeout(c, 20) && ok_file(&tmp) {
                    done = true;
                    break;
                }
            }
        }
    }
    if !done {
        let _ = std::fs::remove_file(&tmp);
        let _ = std::fs::write(&none, b"");
        return Err("ninguna herramienta pudo hacer la miniatura".to_string());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600));
    }
    std::fs::rename(&tmp, &final_path).map_err(|e| e.to_string())?;
    Ok(final_path)
}

/// Lee un PNG y lo devuelve achicado (mismo reescalado que las portadas).
fn shrink_png_file(path: &str, max_dim: u32) -> Option<Vec<u8>> {
    let bytes = std::fs::read(path).ok()?;
    let (w, h, rgba) = decode_png_rgba_bytes(&bytes).ok()?;
    let (nw, nh, small) = downscale_rgba_nearest(&rgba, w, h, max_dim);
    let mut out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut out, nw, nh);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut writer = enc.write_header().ok()?;
        writer.write_image_data(&small).ok()?;
    }
    Some(out)
}

#[cfg(test)]
#[allow(clippy::items_after_test_module)]
mod resize_tests {
    use super::*;

    #[test]
    fn downscale_keeps_aspect_and_averages_colors() {
        // 600x300 mitad rojo, mitad azul: al achicar a 256 de lado mayor.
        let (w, h) = (600u32, 300u32);
        let mut px = Vec::with_capacity((w * h * 4) as usize);
        for _y in 0..h {
            for x in 0..w {
                if x < w / 2 { px.extend_from_slice(&[255, 0, 0, 255]) } else { px.extend_from_slice(&[0, 0, 255, 255]) }
            }
        }
        let (dw, dh, out) = downscale_rgba_nearest(&px, w, h, 256);
        assert_eq!((dw, dh), (256, 128));
        assert_eq!(out.len(), (dw * dh * 4) as usize);
        assert_eq!(&out[0..4], &[255, 0, 0, 255]);
        let last = out.len() - 4;
        assert_eq!(&out[last..], &[0, 0, 255, 255]);
    }

    #[test]
    fn solo_las_fotos_grandes_piden_copia_chica() {
        let dir = std::env::temp_dir().join(format!("waypoint-raster-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let png = |name: &str, w: u32, h: u32| {
            let path = dir.join(name);
            let mut encoder = png::Encoder::new(std::fs::File::create(&path).unwrap(), w, h);
            encoder.set_color(png::ColorType::Grayscale);
            encoder.write_header().unwrap().write_image_data(&vec![0; (w * h) as usize]).unwrap();
            path.to_string_lossy().into_owned()
        };
        assert!(raster_needs_thumbnail(&png("grande.PNG", 800, 100)));
        assert!(!raster_needs_thumbnail(&png("chica.png", 256, 256)));
        assert!(!raster_needs_thumbnail(&png("grande.otro", 800, 100)));
        std::fs::write(dir.join("vacia.jpg"), "").unwrap();
        assert!(!raster_needs_thumbnail(&dir.join("vacia.jpg").to_string_lossy()));
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Foto de 32x16 con un color en cada cuarto (rojo, verde / azul, blanco), marcada con `turn`.
    fn turned_photo(turn: u8, big_endian: bool) -> std::path::PathBuf {
        let base: &[u8] = include_bytes!("../testdata/cuadrantes.jpg");
        let mut exif = b"Exif\0\0".to_vec();
        if big_endian {
            exif.extend_from_slice(b"MM\0\x2a\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0");
            exif.extend_from_slice(&[turn, 0, 0, 0, 0, 0, 0]);
        } else {
            exif.extend_from_slice(b"II\x2a\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0");
            exif.extend_from_slice(&[turn, 0, 0, 0, 0, 0, 0, 0]);
        }
        let mut jpeg = base[..2].to_vec();
        jpeg.extend_from_slice(&[0xff, 0xe1]);
        jpeg.extend_from_slice(&(exif.len() as u16 + 2).to_be_bytes());
        jpeg.extend_from_slice(&exif);
        jpeg.extend_from_slice(&base[2..]);
        let path = std::env::temp_dir().join(format!("waypoint-giro-{}-{turn}-{big_endian}.jpg", std::process::id()));
        std::fs::write(&path, jpeg).unwrap();
        path
    }

    /// Lee la foto marcada como la lee la app y mira el color de cada esquina (arriba izquierda,
    /// arriba derecha, abajo izquierda, abajo derecha): R rojo, G verde, B azul, W blanco.
    fn assert_turn(turn: u8, size: (u32, u32), corners: &str) {
        let path = turned_photo(turn, false);
        let name = path.to_string_lossy().into_owned();
        assert_eq!(jpeg_orientation(&name), turn);
        assert_eq!(raster_needs_thumbnail(&name), turn != 1, "una foto chica solo pide copia si está girada");
        let (w, h, px) = photo_rgba(&name, 256).unwrap();
        std::fs::remove_file(path).unwrap();
        assert_eq!((w, h), size);
        let name = turned_photo(turn, false).to_string_lossy().into_owned();
        assert_eq!(upright_size(&name, 32, 16), size);
        std::fs::remove_file(name).unwrap();
        let at = |x: u32, y: u32| {
            let p = &px[((y * w + x) * 4) as usize..][..3];
            match (p[0] > 128, p[1] > 128, p[2] > 128) {
                (true, false, false) => 'R',
                (false, true, false) => 'G',
                (false, false, true) => 'B',
                (true, true, true) => 'W',
                _ => '?',
            }
        };
        let found: String = [at(1, 1), at(w - 2, 1), at(1, h - 2), at(w - 2, h - 2)].iter().collect();
        assert_eq!(found, corners);
    }

    #[test]
    fn giro_1_derecha() {
        assert_turn(1, (32, 16), "RGBW");
    }
    #[test]
    fn giro_2_espejo() {
        assert_turn(2, (32, 16), "GRWB");
    }
    #[test]
    fn giro_3_cabeza_abajo() {
        assert_turn(3, (32, 16), "WBGR");
    }
    #[test]
    fn giro_4_espejo_vertical() {
        assert_turn(4, (32, 16), "BWRG");
    }
    #[test]
    fn giro_5_traspuesta() {
        assert_turn(5, (16, 32), "RBGW");
    }
    #[test]
    fn giro_6_un_cuarto_a_la_derecha() {
        assert_turn(6, (16, 32), "BRWG");
    }
    #[test]
    fn giro_7_traspuesta_inversa() {
        assert_turn(7, (16, 32), "WGBR");
    }
    #[test]
    fn giro_8_un_cuarto_a_la_izquierda() {
        assert_turn(8, (16, 32), "GWRB");
    }

    #[test]
    fn la_marca_de_giro_se_lee_en_los_dos_ordenes_de_bytes() {
        let path = turned_photo(6, true);
        assert_eq!(jpeg_orientation(&path.to_string_lossy()), 6);
        std::fs::remove_file(path).unwrap();
        // Bloques rotos o cortados: se muestra como está.
        for broken in [&b""[..], b"II", b"II\x2a\0\xff\xff\xff\xff", b"XX\x2a\0\x08\0\0\0"] {
            assert_eq!(exif_orientation(broken), 1);
        }
    }
}

/// Las miniaturas propias vivían en `~/.cache/thumbnails/explorador-*`; se
/// renombran a `waypoint-*` para no regenerarlas todas (portadas, .ico, .gif...).
pub fn migrate_legacy_cache_dirs() {
    let Ok(home) = std::env::var("HOME") else { return };
    let base = std::path::Path::new(&home).join(".cache/thumbnails");
    let Ok(rd) = std::fs::read_dir(&base) else { return };
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if let Some(rest) = name.strip_prefix("explorador-") {
            let target = base.join(format!("waypoint-{rest}"));
            if !target.exists() {
                let _ = std::fs::rename(e.path(), target);
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Política de miniaturas (Preferencias > General > Listado): se pueden apagar del todo
// o limitar a archivos que no pesen más de cierto tamaño (útil con discos lentos o de red).

static THUMBS_ENABLED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);
static THUMBS_MAX_BYTES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// `max_mb` 0 = sin límite.
pub fn set_thumbnail_policy(enabled: bool, max_mb: u64) {
    THUMBS_ENABLED.store(enabled, std::sync::atomic::Ordering::Relaxed);
    THUMBS_MAX_BYTES.store(max_mb.saturating_mul(1024 * 1024), std::sync::atomic::Ordering::Relaxed);
}

/// ¿Se puede mostrar o generar una miniatura de un archivo de `size` bytes?
pub fn thumbnail_size_ok(size: u64) -> bool {
    if !THUMBS_ENABLED.load(std::sync::atomic::Ordering::Relaxed) {
        return false;
    }
    let max = THUMBS_MAX_BYTES.load(std::sync::atomic::Ordering::Relaxed);
    max == 0 || size <= max
}

/// Igual, mirando el tamaño del archivo en disco (si no se puede leer, se permite).
pub fn thumbnail_allowed(path: &str) -> bool {
    if !THUMBS_ENABLED.load(std::sync::atomic::Ordering::Relaxed) {
        return false;
    }
    std::fs::metadata(path).map(|m| thumbnail_size_ok(m.len())).unwrap_or(true)
}
