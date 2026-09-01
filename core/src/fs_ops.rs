// Operaciones básicas de archivo: listar, propiedades, renombrar, copiar/
// mover, papelera, búsqueda y unidades montadas. El "núcleo" del
// explorador — todo lo demás (notas, ocultos, relaciones) se apoya en esto.

use crate::{metadata_migrate, sidecar};
use serde::{Deserialize, Serialize};
use std::fs;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct EntryMeta {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    pub is_symlink: bool,
    pub symlink_target: Option<String>,
    pub size: u64,
    pub modified: i64, // unix ms
    pub extension: Option<String>,
    pub mime: Option<String>,
    pub dotfile_hidden: bool, // convención unix: empieza con "."
    pub app_hidden: bool,     // ocultado a mano desde esta app
    pub note: Option<String>,
    pub custom_icon: Option<String>, // ruta a la imagen elegida a mano
    pub icon_path: Option<String>,   // ícono REAL del tema del sistema ya resuelto (o custom_icon)
    pub accessible: bool, // false = ni el usuario puede entrar (permisos) — "vista simple" las esconde
    pub executable: bool, // bit +x real — "Ejecutar en la consola" del menú contextual solo se ofrece si esto es true
}

/// ¿El usuario actual puede listar esta carpeta? Mira los bits de
/// permiso reales contra uid/gid del proceso — usado por "vista simple"
/// para esconder sola carpetas como /boot o /lost+found, que un usuario
/// normal jamás podría abrir de todos modos.
fn is_accessible_dir(meta: &fs::Metadata) -> bool {
    let mode = meta.permissions().mode();
    let uid = unsafe { libc::getuid() };
    let gid = unsafe { libc::getgid() };
    // root siempre puede (y algunas apps con setcap corren como root real).
    if uid == 0 {
        return true;
    }
    let bits = if meta.uid() == uid {
        (mode >> 6) & 0o7
    } else if meta.gid() == gid {
        (mode >> 3) & 0o7
    } else {
        mode & 0o7
    };
    // Hace falta lectura Y ejecución para poder listar el contenido.
    bits & 0o5 == 0o5
}

/// Lee la línea `Icon=` de un `.directory` (spec freedesktop, lo que
/// escribe `apps::set_folder_icon`) si existe. Devuelve la ruta tal cual
/// quedó guardada — puede ser absoluta (lo normal, como la escribimos
/// nosotros) o un nombre de tema de ícono, en cuyo caso no hay imagen para
/// mostrar y el frontend cae al ícono genérico.
fn read_directory_icon(dir: &Path) -> Option<String> {
    let content = fs::read_to_string(dir.join(".directory")).ok()?;
    for line in content.lines() {
        if let Some(rest) = line.strip_prefix("Icon=") {
            let v = rest.trim();
            if v.starts_with('/') {
                return Some(v.to_string());
            }
            return None;
        }
    }
    None
}

fn to_unix_ms(t: std::io::Result<std::time::SystemTime>) -> i64 {
    t.ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// mime_guess solo mira la EXTENSIÓN — para un archivo sin extensión o con
/// una rara (típico de instaladores/scripts, ej. "resolume-installer.run"
/// o directamente sin extensión) eso devuelve el fallback genérico
/// "application/octet-stream", que no alcanza para saber qué ícono real le
/// corresponde. `xdg-mime query filetype` sí mira el CONTENIDO (magic
/// bytes, vía shared-mime-info) — es el mismo mecanismo que usa Dolphin,
/// así que un ejecutable random termina con el ícono correcto en vez de
/// uno genérico. Solo se llama para el caso ambiguo (nunca para archivos
/// con extensión reconocida) porque lanzar un proceso por archivo listado
/// sería lento si se hiciera siempre.
fn sniff_mime_via_xdg(path: &Path) -> Option<String> {
    let output = std::process::Command::new("xdg-mime")
        .arg("query")
        .arg("filetype")
        .arg(path)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let s = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if s.is_empty() {
        None
    } else {
        Some(s)
    }
}

/// Nombre de ícono de tema para las carpetas especiales del usuario
/// (Breeze trae íconos propios y bastante más lindos que un folder
/// genérico para estas) — None si no es ninguna carpeta especial.
fn special_folder_icon_name(path: &Path, dirs: &crate::user_dirs::UserDirs) -> Option<&'static str> {
    let p = path.to_string_lossy();
    let matches = |candidate: &Option<String>| candidate.as_deref() == Some(p.as_ref());
    if p == dirs.home {
        Some("user-home")
    } else if matches(&dirs.download) {
        Some("folder-download")
    } else if matches(&dirs.desktop) {
        Some("user-desktop")
    } else if matches(&dirs.pictures) {
        Some("folder-pictures")
    } else if matches(&dirs.music) {
        Some("folder-music")
    } else if matches(&dirs.videos) {
        Some("folder-videos")
    } else if matches(&dirs.documents) {
        Some("folder-documents")
    } else if matches(&dirs.public) {
        Some("folder-public-share")
    } else if matches(&dirs.templates) {
        Some("folder-templates")
    } else {
        None
    }
}

fn build_entry(path: &Path, hidden_set: &std::collections::HashSet<String>, dirs: &crate::user_dirs::UserDirs) -> Option<EntryMeta> {
    let meta = fs::symlink_metadata(path).ok()?;
    let is_symlink = meta.file_type().is_symlink();
    let (real_meta, symlink_target) = if is_symlink {
        let target = fs::read_link(path).ok().map(|p| p.to_string_lossy().to_string());
        (fs::metadata(path).unwrap_or(meta.clone()), target)
    } else {
        (meta.clone(), None)
    };
    let name = path.file_name()?.to_string_lossy().to_string();
    let extension = path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase());
    let mut mime = if real_meta.is_file() {
        Some(mime_guess::from_path(path).first_or_octet_stream().to_string())
    } else {
        None
    };
    if real_meta.is_file() && (extension.is_none() || mime.as_deref() == Some("application/octet-stream")) {
        if let Some(sniffed) = sniff_mime_via_xdg(path) {
            mime = Some(sniffed);
        }
    }
    let key = sidecar::canon_key_path(path);
    let is_dir = real_meta.is_dir();
    // Carpetas: primero el mecanismo cross-explorador (.directory); si no
    // hay, el sidecar de esta app sirve igual como fallback. Archivos: no
    // existe ningún mecanismo estándar, siempre sidecar (ver el comentario
    // grande en file_icons.rs).
    let custom_icon = if is_dir {
        read_directory_icon(path).or_else(|| crate::file_icons::get_icon_sync(&key))
    } else {
        crate::file_icons::get_icon_sync(&key)
    };
    // Orden: ícono elegido a mano PARA ESTE archivo/carpeta puntual (nunca
    // se pisa) > miniatura REAL para imágenes (ver abajo) > el tema de
    // íconos activo (si el usuario armó uno y define algo para este
    // slot/extensión) > ícono real del tema del sistema resuelto por tipo
    // (carpeta especial > mimetype) — nunca un archivo de 0 ni un glifo
    // inventado por esta app.
    let icon_path = custom_icon.clone()
        .or_else(|| {
            // Miniatura REAL del contenido para imágenes — pedido real:
            // "los pngs, icos, pdfs, etc. tienen un ícono por defecto en
            // vez de mostrar el contenido real". Con imágenes alcanza con
            // apuntar directo al archivo: gtk::Image ya sabe decodificarlas
            // y escalarlas sola (mismo set_from_file que ya usan
            // entry_row.rs/grid_entry_row.rs para cualquier ícono), no
            // hace falta generar ni cachear nada aparte. La decodificación
            // de verdad es perezosa — recién cuando GTK dibuja el widget,
            // no acá — así que esto no vuelve más lenta la lectura de la
            // carpeta. PDFs quedan pendientes (esos si necesitan un motor
            // de render aparte, no hay forma de mostrar su contenido con
            // un simple set_from_file) — no entró en esta vuelta.
            if !is_dir && mime.as_deref().map(|m| m.starts_with("image/")).unwrap_or(false) {
                Some(path.to_string_lossy().to_string())
            } else {
                None
            }
        })
        .or_else(|| {
            if is_dir {
                let slot = special_folder_icon_name(path, dirs).unwrap_or("folder");
                crate::icon_themes::active_folder_icon(slot)
            } else {
                extension.as_deref().and_then(crate::icon_themes::active_extension_icon)
            }
        })
        .or_else(|| {
            // 128 (no 48) — pedido real: "los íconos predeterminados...
            // tienen una resolución demasiado baja, se nota mucho en la
            // vista de grilla" (que ahora además llega hasta 128px con
            // Ctrl+rueda, ver AppMsg::ZoomStep en main.rs). Pedir un
            // tamaño más grande de una hace que freedesktop_icons elija
            // el SVG escalable o el raster más grande del tema en vez del
            // de 48px estirado — la vista de lista igual lo achica sin
            // problema, achicar no pixela como agrandar.
            if is_dir {
                let name = special_folder_icon_name(path, dirs).unwrap_or("folder");
                crate::icon_resolve::resolve(name, 128)
            } else {
                let name = crate::icon_resolve::icon_name_for_mime(mime.as_deref().unwrap_or(""));
                crate::icon_resolve::resolve(&name, 128)
            }
        });
    Some(EntryMeta {
        name: name.clone(),
        path: path.to_string_lossy().to_string(),
        is_dir,
        is_symlink,
        symlink_target,
        size: real_meta.len(),
        modified: to_unix_ms(real_meta.modified()),
        extension,
        mime,
        dotfile_hidden: name.starts_with('.'),
        app_hidden: hidden_set.contains(&key),
        note: crate::notes::get_note_sync(&key),
        custom_icon,
        icon_path,
        accessible: !is_dir || is_accessible_dir(&real_meta),
        executable: !is_dir && real_meta.permissions().mode() & 0o111 != 0,
    })
}

pub fn list_dir(path: String) -> Result<Vec<EntryMeta>, String> {
    let dir = PathBuf::from(&path);
    let read = fs::read_dir(&dir).map_err(|e| format!("No se pudo abrir '{path}': {e}"))?;
    let hidden_set = crate::hidden::hidden_set();
    let dirs = crate::user_dirs::get_user_dirs();
    let mut out = Vec::new();
    for entry in read.flatten() {
        if let Some(m) = build_entry(&entry.path(), &hidden_set, &dirs) {
            out.push(m);
        }
    }
    out.sort_by(|a, b| match (a.is_dir, b.is_dir) {
        (true, false) => std::cmp::Ordering::Less,
        (false, true) => std::cmp::Ordering::Greater,
        _ => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
    });
    Ok(out)
}

/// Igual que list_dir, pero entrega los resultados de a TANDAS por
/// `on_batch` en vez de una sola lista gigante al final — pedido real:
/// "que cargue de manera progresiva y en orden" para carpetas grandes o
/// lentas (red, discos externos) donde antes la ventana se quedaba sin
/// mostrar nada hasta que TODO terminaba de leerse.
///
/// El orden final es el mismo que list_dir (carpetas primero, después
/// alfabético) — se puede ordenar ANTES de lo caro (stat completo,
/// sniffing de mimetype, resolución de ícono) porque el nombre y si es
/// carpeta salen casi gratis del propio read_dir: `DirEntry::file_type()`
/// lee el d_type que la mayoría de los filesystems de Linux (ext4, btrfs,
/// xfs...) ya trae en el propio directorio, sin pegarle un stat aparte a
/// cada archivo. Única salvedad: para un symlink esto mira el tipo del
/// symlink, no el del destino (al revés que is_dir en EntryMeta, que sí
/// seguiría el destino) — como mucho un symlink a carpeta puede terminar
/// una tanda más tarde de lo que le tocaría, no es un dato que se muestre
/// mal, solo un orden de llegada ligeramente distinto en ese caso puntual.
pub fn list_dir_progressive(path: String, mut on_batch: impl FnMut(Vec<EntryMeta>)) -> Result<(), String> {
    let dir = PathBuf::from(&path);
    let read = fs::read_dir(&dir).map_err(|e| format!("No se pudo abrir '{path}': {e}"))?;
    let hidden_set = crate::hidden::hidden_set();
    let dirs = crate::user_dirs::get_user_dirs();

    let mut candidates: Vec<(PathBuf, bool)> = read
        .flatten()
        .map(|e| {
            let is_dir = e.file_type().map(|t| t.is_dir()).unwrap_or(false);
            (e.path(), is_dir)
        })
        .collect();
    candidates.sort_by(|a, b| match (a.1, b.1) {
        (true, false) => std::cmp::Ordering::Less,
        (false, true) => std::cmp::Ordering::Greater,
        _ => {
            let na = a.0.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
            let nb = b.0.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
            na.cmp(&nb)
        }
    });

    const BATCH_SIZE: usize = 40;
    let mut batch = Vec::with_capacity(BATCH_SIZE);
    for (p, _) in candidates {
        if let Some(m) = build_entry(&p, &hidden_set, &dirs) {
            batch.push(m);
        }
        if batch.len() >= BATCH_SIZE {
            on_batch(std::mem::take(&mut batch));
        }
    }
    if !batch.is_empty() {
        on_batch(batch);
    }
    Ok(())
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Properties {
    pub path: String,
    pub name: String,
    pub is_dir: bool,
    pub size: u64,
    pub size_on_disk_note: String,
    pub owner: String,
    pub group: String,
    pub mode_octal: String,
    pub readable: bool,
    pub writable: bool,
    pub executable: bool,
    pub modified: i64,
    pub accessed: i64,
    pub mime: Option<String>,
    pub item_count: Option<u64>, // para carpetas: hijos directos
}

pub fn get_properties(path: String) -> Result<Properties, String> {
    let p = PathBuf::from(&path);
    let meta = fs::metadata(&p).map_err(|e| e.to_string())?;
    let mode = meta.permissions().mode();
    let owner = users::get_user_by_uid(meta.uid())
        .map(|u| u.name().to_string_lossy().to_string())
        .unwrap_or_else(|| meta.uid().to_string());
    let group = users::get_group_by_gid(meta.gid())
        .map(|g| g.name().to_string_lossy().to_string())
        .unwrap_or_else(|| meta.gid().to_string());
    let item_count = if meta.is_dir() {
        fs::read_dir(&p).ok().map(|d| d.flatten().count() as u64)
    } else {
        None
    };
    let mime = if meta.is_file() {
        Some(mime_guess::from_path(&p).first_or_octet_stream().to_string())
    } else {
        None
    };
    Ok(Properties {
        path: path.clone(),
        name: p
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or(path),
        is_dir: meta.is_dir(),
        size: meta.len(),
        size_on_disk_note: "Tamaño en bloques no calculado (usar 'du' para exacto)".into(),
        owner,
        group,
        mode_octal: format!("{:o}", mode & 0o7777),
        readable: mode & 0o400 != 0,
        writable: mode & 0o200 != 0,
        executable: mode & 0o100 != 0,
        modified: to_unix_ms(meta.modified()),
        accessed: to_unix_ms(meta.accessed()),
        mime,
        item_count,
    })
}

pub fn set_permissions(path: String, mode_octal: String) -> Result<(), String> {
    let mode = u32::from_str_radix(mode_octal.trim(), 8).map_err(|_| "Modo octal inválido".to_string())?;
    fs::set_permissions(&path, fs::Permissions::from_mode(mode)).map_err(|e| e.to_string())
}

pub fn rename_path(path: String, new_name: String) -> Result<String, String> {
    let p = PathBuf::from(&path);
    let parent = p.parent().ok_or("Sin carpeta padre")?;
    let new_path = parent.join(&new_name);
    if new_path.exists() {
        return Err(format!("Ya existe '{new_name}' en esta carpeta"));
    }
    let old_key = sidecar::canon_key(&path);
    fs::rename(&p, &new_path).map_err(|e| e.to_string())?;
    let new_key = sidecar::canon_key_path(&new_path);
    metadata_migrate::on_path_moved(&old_key, &new_key);
    Ok(new_path.to_string_lossy().to_string())
}

pub fn change_extension(path: String, new_extension: String) -> Result<String, String> {
    let p = PathBuf::from(&path);
    let stem = p
        .file_stem()
        .ok_or("Nombre de archivo inválido")?
        .to_string_lossy()
        .to_string();
    let clean_ext = new_extension.trim_start_matches('.');
    let new_name = if clean_ext.is_empty() {
        stem
    } else {
        format!("{stem}.{clean_ext}")
    };
    rename_path(path, new_name)
}

pub fn create_dir(parent: String, name: String) -> Result<String, String> {
    let p = PathBuf::from(&parent).join(&name);
    fs::create_dir(&p).map_err(|e| e.to_string())?;
    Ok(p.to_string_lossy().to_string())
}

pub fn create_file(parent: String, name: String) -> Result<String, String> {
    let p = PathBuf::from(&parent).join(&name);
    fs::File::create(&p).map_err(|e| e.to_string())?;
    Ok(p.to_string_lossy().to_string())
}

/// Crea un archivo nuevo a partir de una plantilla (copia el contenido tal
/// cual — así un .blend/.xcf/.odt vacío-pero-válido guardado a mano por su
/// programa sigue siendo válido, a diferencia de crear un archivo vacío de
/// 0 bytes con esa extensión, que la mayoría de esos formatos no abre).
pub fn new_from_template(template_path: String, dest_dir: String, name: String) -> Result<String, String> {
    let dest = PathBuf::from(&dest_dir).join(&name);
    if dest.exists() {
        return Err(format!("Ya existe '{name}' en esta carpeta"));
    }
    fs::copy(&template_path, &dest).map_err(|e| e.to_string())?;
    Ok(dest.to_string_lossy().to_string())
}

fn copy_recursive(from: &Path, to: &Path) -> std::io::Result<()> {
    if from.is_dir() {
        fs::create_dir_all(to)?;
        for entry in fs::read_dir(from)?.flatten() {
            let dest = to.join(entry.file_name());
            copy_recursive(&entry.path(), &dest)?;
        }
    } else {
        fs::copy(from, to)?;
    }
    Ok(())
}

fn unique_dest(dest_dir: &Path, name: &str) -> PathBuf {
    let mut candidate = dest_dir.join(name);
    if !candidate.exists() {
        return candidate;
    }
    let p = Path::new(name);
    let stem = p.file_stem().unwrap_or_default().to_string_lossy().to_string();
    let ext = p.extension().map(|e| e.to_string_lossy().to_string());
    let mut i = 1;
    loop {
        // Pedido real: "cambia eso a que simplemente ponga un 1, 2, etc.
        // al frente, sin el 'copia' o los paréntesis" — antes era
        // "nombre (copia 1).ext".
        let new_name = match &ext {
            Some(e) => format!("{stem} {i}.{e}"),
            None => format!("{stem} {i}"),
        };
        candidate = dest_dir.join(new_name);
        if !candidate.exists() {
            return candidate;
        }
        i += 1;
    }
}

/// Nombre único para CREAR algo nuevo en `dir` a partir de `base_name` —
/// mismo criterio de colisión que unique_dest ("Carpeta nueva", "Carpeta
/// nueva 2"...). Expuesto para el flujo de creación (ver AppMsg::NewFolder/
/// NewFile en main.rs): crear ya con un nombre único, en vez de preguntar
/// el nombre antes por un diálogo aparte — pedido real: "al crear una
/// carpeta... todavía sale una caja externa en vez de modificar el nombre
/// ahí mismo" (ahora se crea de una con este nombre y se entra en el
/// renombrado in-line de siempre para que el usuario lo termine de poner).
pub fn unique_create_name(dir: &str, base_name: &str) -> String {
    unique_dest(Path::new(dir), base_name).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| base_name.to_string())
}

pub fn copy_paths(paths: Vec<String>, dest_dir: String) -> Result<(), String> {
    let dest = PathBuf::from(&dest_dir);
    for path in paths {
        let src = PathBuf::from(&path);
        let name = src.file_name().ok_or("Nombre inválido")?.to_string_lossy().to_string();
        let target = unique_dest(&dest, &name);
        copy_recursive(&src, &target).map_err(|e| format!("Copiando '{name}': {e}"))?;
    }
    Ok(())
}

pub fn move_paths(paths: Vec<String>, dest_dir: String) -> Result<(), String> {
    let dest = PathBuf::from(&dest_dir);
    for path in paths {
        let src = PathBuf::from(&path);
        // Soltar un archivo en la MISMA carpeta en la que ya está (pasa
        // fácil arrastrando sin querer, o al soltar sobre la pestaña que
        // ya tenía esa carpeta abierta) no debería hacer nada — antes
        // unique_dest lo veía como un choque de nombre CONSIGO MISMO y lo
        // renombraba a "nombre (copia 1)" — bug real reportado.
        if src.parent() == Some(dest.as_path()) {
            continue;
        }
        let name = src.file_name().ok_or("Nombre inválido")?.to_string_lossy().to_string();
        let target = unique_dest(&dest, &name);
        let old_key = sidecar::canon_key(&path);
        // rename() falla entre distintos filesystems/particiones -> fallback a copiar + borrar.
        if fs::rename(&src, &target).is_err() {
            copy_recursive(&src, &target).map_err(|e| format!("Moviendo '{name}': {e}"))?;
            if src.is_dir() {
                fs::remove_dir_all(&src).map_err(|e| e.to_string())?;
            } else {
                fs::remove_file(&src).map_err(|e| e.to_string())?;
            }
        }
        let new_key = sidecar::canon_key_path(&target);
        metadata_migrate::on_path_moved(&old_key, &new_key);
    }
    Ok(())
}

pub fn delete_to_trash(paths: Vec<String>) -> Result<(), String> {
    trash::delete_all(&paths).map_err(|e| e.to_string())
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct TrashEntry {
    pub id: String,
    pub name: String,
    pub original_path: String,
    pub deleted_at: i64,
}

pub fn list_trash() -> Result<Vec<TrashEntry>, String> {
    let items = trash::os_limited::list().map_err(|e| e.to_string())?;
    Ok(items
        .into_iter()
        .map(|it| TrashEntry {
            id: format!("{:?}", it.id),
            name: it.name.to_string_lossy().to_string(),
            original_path: it.original_parent.to_string_lossy().to_string(),
            deleted_at: it.time_deleted,
        })
        .collect())
}

pub fn restore_trash_item(name: String, original_path: String) -> Result<(), String> {
    let items = trash::os_limited::list().map_err(|e| e.to_string())?;
    let matches: Vec<_> = items
        .into_iter()
        .filter(|it| {
            it.name.to_string_lossy() == name
                && it.original_parent.to_string_lossy() == original_path
        })
        .collect();
    if matches.is_empty() {
        return Err("No se encontró el ítem en la papelera".into());
    }
    trash::os_limited::restore_all(matches).map_err(|e| format!("{e:?}"))
}

pub fn open_path(path: String) -> Result<(), String> {
    open::that(&path).map_err(|e| e.to_string())
}

// Tope de tamaño para mirar el CONTENIDO de un archivo durante la búsqueda
// por contenido — un log de varios GB no se lee entero solo para buscar una
// palabra, se lo salta en silencio (el usuario ya lo ve por nombre si
// coincide, esto es solo la parte extra).
const CONTENT_SEARCH_MAX_BYTES: u64 = 2 * 1024 * 1024;

/// true si el archivo es texto legible y contiene `needle_lower` (ya en
/// minúsculas). Cualquier archivo binario, ilegible o más grande que el
/// tope de arriba se descarta sin error — es una búsqueda "best effort".
fn file_contains_text(path: &std::path::Path, needle_lower: &str) -> bool {
    let Ok(meta) = fs::metadata(path) else { return false };
    if meta.len() == 0 || meta.len() > CONTENT_SEARCH_MAX_BYTES {
        return false;
    }
    let Ok(bytes) = fs::read(path) else { return false };
    // Corte simple de "¿esto es binario?": un byte nulo en el arranque
    // (los formatos de texto de verdad nunca lo tienen) descarta el archivo
    // sin gastar tiempo decodificando UTF-8 de un binario entero.
    let probe = &bytes[..bytes.len().min(512)];
    if probe.contains(&0u8) {
        return false;
    }
    match String::from_utf8(bytes) {
        Ok(text) => text.to_lowercase().contains(needle_lower),
        Err(_) => false,
    }
}

// Si la búsqueda arranca desde la raíz de verdad ("/" — "buscar en todo
// el equipo"), estos son pseudo-filesystems, no datos reales: /proc en
// particular tiene "archivos" virtuales de tamaño reportado infinito que
// colgarían la búsqueda si se intentara leer su contenido o simplemente
// tardarían una eternidad en recorrerse sin encontrar nada útil.
const SEARCH_SKIP_FROM_ROOT: &[&str] = &["proc", "sys", "dev", "run"];

pub fn search_dir(root: String, query: String, recursive: bool, search_content: bool) -> Result<Vec<EntryMeta>, String> {
    let hidden_set = crate::hidden::hidden_set();
    let dirs = crate::user_dirs::get_user_dirs();
    let q = query.to_lowercase();
    let mut out = Vec::new();
    let walker = if recursive {
        walkdir::WalkDir::new(&root)
    } else {
        walkdir::WalkDir::new(&root).max_depth(1)
    };
    let skip_pseudo = root == "/";
    let iter = walker.into_iter().filter_entry(move |e| {
        if skip_pseudo && e.depth() == 1 {
            if let Some(name) = e.file_name().to_str() {
                if SEARCH_SKIP_FROM_ROOT.contains(&name) {
                    return false;
                }
            }
        }
        true
    });
    for entry in iter.filter_map(|e| e.ok()).take(5000) {
        if entry.path().to_string_lossy() == root {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_lowercase();
        let matched = name.contains(&q)
            || (search_content && entry.file_type().is_file() && file_contains_text(entry.path(), &q));
        if matched {
            if let Some(m) = build_entry(entry.path(), &hidden_set, &dirs) {
                out.push(m);
            }
        }
    }
    Ok(out)
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct DriveInfo {
    pub mount_point: String,
    pub label: String,
    pub total_bytes: u64,
    pub free_bytes: u64,
}

/// Mapa dispositivo→etiqueta de verdad leyendo /dev/disk/by-label — cada
/// symlink ahí se llama como la etiqueta real de la partición (la que le
/// puso quien la formateó) y apunta al nodo /dev/sdXN real. Es la misma
/// fuente que usa Dolphin para mostrar "Datos" en vez de "sdb1".
fn label_by_device() -> std::collections::HashMap<String, String> {
    let mut map = std::collections::HashMap::new();
    let Ok(read) = fs::read_dir("/dev/disk/by-label") else { return map };
    for entry in read.flatten() {
        if let Ok(target) = fs::canonicalize(entry.path()) {
            // El nombre del symlink viene con secuencias \xNN escapadas
            // (ej. espacios como \x20) — udev las arma así.
            let label = entry.file_name().to_string_lossy().replace("\\x20", " ");
            map.insert(target.to_string_lossy().to_string(), label);
        }
    }
    map
}

/// Nombre más presentable para un punto de montaje MTP de gvfs (teléfonos/
/// tablets conectados por USB) — llegan como
/// "mtp:host=Marca_Modelo_NroSerie" en la carpeta, bastante feo tal cual.
fn prettify_gvfs_mount(mount_point: &str) -> String {
    let raw = mount_point.rsplit('/').next().unwrap_or(mount_point);
    if let Some(host) = raw.strip_prefix("mtp:host=") {
        let cleaned = host.split('_').take(2).collect::<Vec<_>>().join(" ");
        if !cleaned.is_empty() {
            return cleaned;
        }
    }
    if raw.starts_with("afc:") {
        return "iPhone/iPad".to_string();
    }
    "Dispositivo USB".to_string()
}

pub fn list_drives() -> Result<Vec<DriveInfo>, String> {
    // Lee /proc/mounts a mano. Filtros:
    //
    // 1) ALLOWLIST de filesystems de disco de verdad (antes era blocklist de
    //    pseudo-fs — más frágil, se comía cosas que no había pensado). Esto
    //    solo es lo que un usuario reconocería como "un disco" — más
    //    fuse.gvfsd-fuse/fuse.gvfs-afc, que es justo lo que usa el propio
    //    KDE (kio-mtp) o GNOME (gvfs) para teléfonos y tablets por USB.
    // 2) Dedup por dispositivo de origen (primera columna de /proc/mounts,
    //    ej. "/dev/nvme0n1p2"). Bug real reportado: en CachyOS (y cualquier
    //    instalación con Btrfs y subvolúmenes, el layout por defecto acá)
    //    la MISMA partición aparece una vez por cada subvolumen montado
    //    (/, /home, /var/log, /.snapshots, /var/cache, etc.) — son la
    //    misma "unidad" físicamente, solo montada en puntos distintos. Sin
    //    este dedup se veían ~10 "discos" que en realidad eran 1 SSD.
    let content = fs::read_to_string("/proc/mounts").map_err(|e| e.to_string())?;
    let allowed_fs = [
        "ext2", "ext3", "ext4", "btrfs", "xfs", "f2fs", "jfs", "reiserfs",
        "ntfs", "ntfs3", "fuseblk", "vfat", "exfat", "iso9660", "udf", "zfs",
        "fuse.gvfsd-fuse", "fuse.gvfs-afc", "fuse.sshfs",
    ];
    let labels = label_by_device();
    let mut seen_devices = std::collections::HashSet::new();
    let mut out = Vec::new();
    for line in content.lines() {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() < 3 {
            continue;
        }
        let source = parts[0];
        let mount_point = parts[1].replace("\\040", " ");
        let fstype = parts[2];
        if !allowed_fs.contains(&fstype) {
            continue;
        }
        if mount_point != "/" && (mount_point.starts_with("/boot") || mount_point.starts_with("/snap")) {
            continue;
        }
        let is_gvfs = fstype.starts_with("fuse.gvfs");
        // Dispositivos "virtuales" (loop de una imagen .iso montada,
        // /dev/root que es un alias duplicado del real) no aportan nada
        // como para dedup por sí solos, pero igual respetan el dedup por
        // nombre exacto de todos modos. Los gvfs no deduplican por
        // "source" (siempre es "gvfsd-fuse", uno por teléfono conectado) —
        // ahí se dedupea por punto de montaje en cambio.
        let dedup_key = if is_gvfs { mount_point.clone() } else { source.to_string() };
        if !seen_devices.insert(dedup_key) {
            continue;
        }
        let (total, free) = disk_space(&mount_point);
        let label = if mount_point == "/" {
            "Sistema".to_string()
        } else if is_gvfs {
            prettify_gvfs_mount(&mount_point)
        } else if let Some(l) = fs::canonicalize(source).ok().and_then(|p| labels.get(&p.to_string_lossy().to_string()).cloned()) {
            l
        } else {
            mount_point.rsplit('/').next().unwrap_or(&mount_point).to_string()
        };
        out.push(DriveInfo {
            mount_point,
            label,
            total_bytes: total,
            free_bytes: free,
        });
    }
    Ok(out)
}

fn disk_space(path: &str) -> (u64, u64) {
    use std::mem::MaybeUninit;
    unsafe {
        let cpath = std::ffi::CString::new(path).unwrap();
        let mut stat: MaybeUninit<libc::statvfs> = MaybeUninit::zeroed();
        if libc::statvfs(cpath.as_ptr(), stat.as_mut_ptr()) == 0 {
            let s = stat.assume_init();
            let total = s.f_blocks * s.f_frsize;
            let free = s.f_bavail * s.f_frsize;
            (total, free)
        } else {
            (0, 0)
        }
    }
}
