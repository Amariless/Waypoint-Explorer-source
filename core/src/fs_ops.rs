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
    /// Etiquetas de color (ver `tags`).
    #[serde(default)]
    pub tags: Vec<String>,
    pub custom_icon: Option<String>, // ruta a la imagen elegida a mano
    pub icon_path: Option<String>,   // ícono REAL del tema del sistema ya resuelto (o custom_icon)
    // Pedido real: "cuando una carpeta no tiene un ícono personalizado,
    // mira si esta tiene un archivo de ícono adentro, y ponlo en tamaño
    // mediano frente a la carpeta". Solo se calcula para carpetas SIN
    // custom_icon (ver find_inner_icon_preview en build_entry) — la app
    // lo dibuja como una insignia CHICA superpuesta al ícono de carpeta
    // normal (ver entry_row.rs/grid_entry_row.rs), nunca lo reemplaza
    // del todo.
    pub inner_icon_path: Option<String>,
    pub accessible: bool, // false = ni el usuario puede entrar (permisos) — "vista simple" las esconde
    pub executable: bool, // bit +x real — "Ejecutar en la consola" del menú contextual solo se ofrece si esto es true
}

/// ¿El usuario actual puede listar esta carpeta? Mira los bits de
/// permiso reales contra uid/gid del proceso — usado por "vista simple"
/// para esconder sola carpetas como /boot o /lost+found, que un usuario
/// normal jamás podría abrir de todos modos.
fn is_accessible_dir(path: &Path) -> bool {
    // access(2) respeta uid, gid Y grupos suplementarios (la versión anterior
    // miraba solo los bits contra el gid primario).
    use std::os::unix::ffi::OsStrExt;
    let Ok(c) = std::ffi::CString::new(path.as_os_str().as_bytes()) else { return true };
    unsafe { libc::access(c.as_ptr(), libc::R_OK | libc::X_OK) == 0 }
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
            // Dolphin guarda los colores de carpeta como nombre de ícono ("folder-red").
            if v.starts_with("folder-") {
                return crate::icon_resolve::resolve(v, 128);
            }
            return None;
        }
    }
    None
}

/// Busca un archivo de ícono "obvio" adentro de una carpeta (típico de
/// carpetas de juegos/apps portables: "icon.ico"/"folder.png" en la raíz)
/// para mostrarlo como insignia sobre el ícono normal de carpeta — pedido
/// real: "cuando una carpeta no tiene un ícono personalizado, mira si
/// esta tiene un archivo de ícono adentro, y ponlo en tamaño mediano
/// frente a la carpeta". Nombres candidatos en orden de preferencia, cada
/// uno con las extensiones más comunes — un puñado de stats directos
/// (`Path::exists`), no un `read_dir` entero, así que es barato aunque se
/// llame por cada carpeta listada. .ico pasa por el mismo decoder propio
/// que ya usa esta app para mostrarlos (generate_ico_thumbnail) — gdk-
/// pixbuf no trae loaders instalados en este sistema, así que un
/// set_filename directo a un .ico no muestra nada (ver el comentario
/// grande de icon_path más abajo).
fn find_inner_icon_preview(dir: &Path) -> Option<String> {
    const NAMES: &[&str] = &["icon", "folder", "logo", "cover"];
    const EXTS: &[&str] = &["ico", "png", "svg", "jpg", "jpeg"];
    for name in NAMES {
        for ext in EXTS {
            let candidate = dir.join(format!("{name}.{ext}"));
            if !candidate.is_file() {
                continue;
            }
            if *ext == "ico" {
                if let Ok(preview) = crate::icon_resolve::generate_ico_thumbnail(&candidate.to_string_lossy()) {
                    return Some(preview);
                }
                continue;
            }
            // Bug real reportado: "en carpetas muy grandes de archivos
            // con portadas (como música), parece que llega a un límite
            // de cuántas portadas carga" — esto devolvía la ruta del
            // archivo de portada TAL CUAL (a veces varios MB, resolución
            // de sobra para un ícono de carpeta), así que gtk::Image
            // terminaba decodificando el original entero por cada
            // álbum. Para png/jpg/jpeg, generate_cover_thumbnail achica
            // y cachea una vez — de ahí en más es solo leer un PNG chico
            // ya listo. .svg queda AFUERA a propósito: es vectorial,
            // escala sin decodificar nada pesado, no tiene el mismo
            // problema.
            if *ext == "png" || *ext == "jpg" || *ext == "jpeg" {
                if let Ok(preview) = crate::icon_resolve::generate_cover_thumbnail(&candidate.to_string_lossy()) {
                    return Some(preview);
                }
                // Si falla achicarlo (formato no soportado, .jpg
                // corrupto...), mejor mostrar el original tal cual que
                // no mostrar nada.
            }
            return Some(candidate.to_string_lossy().to_string());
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

/// Detección de mimetype POR CONTENIDO, in-process — reemplaza a
/// `xdg-mime query filetype`, que se lanzaba como UN PROCESO POR ARCHIVO en
/// cada listing: abrir /usr/bin o /usr/lib (miles de ejecutables sin
/// extensión) lanzaba miles de procesos (~5-15 ms cada uno) y la carpeta
/// tardaba decenas de segundos en abrirse (bug real de rendimiento). No
/// cubre todo shared-mime-info, pero sí los formatos que se distinguen por
/// magic bytes claros; lo que no matchea, y no parece texto, cae en el
/// fallback por extensión de siempre.
fn sniff_mime_local(path: &Path) -> Option<String> {
    use std::io::Read;
    let mut buf = [0u8; 1024];
    let mut f = fs::File::open(path).ok()?;
    let n = f.read(&mut buf).ok()?;
    let b = &buf[..n];
    if b.is_empty() {
        // Vacío no dice nada — dejar que decida la extensión.
        return None;
    }
    let starts = |sig: &[u8]| b.starts_with(sig);
    let mime = if starts(b"\x7fELF") {
        Some("application/x-executable")
    } else if starts(b"MZ") {
        Some("application/x-dosexec")
    } else if starts(b"#!") {
        Some("application/x-shellscript")
    } else if starts(b"PK\x03\x04") || starts(b"PK\x05\x06") || starts(b"PK\x07\x08") {
        // Zip genérico (los .docx/.xlsx/.odt también son zip — para el
        // ícono/chip alcanza; la extensión ya los distingue a ellos).
        Some("application/zip")
    } else if starts(b"%PDF") {
        Some("application/pdf")
    } else if starts(b"\x89PNG") {
        Some("image/png")
    } else if starts(b"\xff\xd8\xff") {
        Some("image/jpeg")
    } else if starts(b"GIF8") {
        Some("image/gif")
    } else if starts(b"BM") {
        Some("image/bmp")
    } else if starts(b"\x00\x00\x01\x00") {
        Some("image/vnd.microsoft.icon")
    } else if starts(b"RIFF") && b.len() >= 12 && &b[8..12] == b"WEBP" {
        Some("image/webp")
    } else if starts(b"OggS") {
        Some("audio/ogg")
    } else if starts(b"fLaC") {
        Some("audio/flac")
    } else if starts(b"ID3") || starts(b"\xff\xfb") || starts(b"\xff\xf3") {
        Some("audio/mpeg")
    } else if b.len() >= 12 && &b[4..8] == b"ftyp" {
        Some("video/mp4")
    } else if starts(b"\x1a\x45\xdf\xa3") {
        Some("video/webm")
    } else if starts(b"\x1f\x8b") {
        Some("application/gzip")
    } else if starts(b"7z\xbc\xaf\x27\x1c") {
        Some("application/x-7z-compressed")
    } else if starts(b"Rar!") {
        Some("application/vnd.rar")
    } else if starts(b"BZh") {
        Some("application/x-bzip2")
    } else if starts(b"\xfd7zXZ\x00") {
        Some("application/x-xz")
    } else if starts(b"%!") {
        Some("application/postscript")
    } else if starts(b"{\\rtf") {
        Some("application/rtf")
    } else if b.len() >= 262 && &b[257..262] == b"ustar" {
        Some("application/x-tar")
    } else if starts(b"SQLite format 3\x00") {
        Some("application/vnd.sqlite3")
    } else if starts(b"BLENDER") {
        // .blend comprimido (gzip/7z internamente) o no — para el ícono
        // alcanza con marcarlo; el detalle lo resuelve icon_resolve.
        Some("application/x-blender")
    } else {
        None
    };
    if let Some(m) = mime {
        return Some(m.to_string());
    }
    // Sin firma conocida: si no hay NUL y es mayormente texto imprimible/
    // whitespace, es texto plano (scripts/configs sin shebang — xdg-mime
    // también los reportaba text/plain).
    let printable = b.iter().all(|&c| c == b'\t' || c == b'\n' || c == b'\r' || (0x20..=0x7e).contains(&c) || c >= 0x80);
    if printable {
        return Some("text/plain".to_string());
    }
    None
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

/// Lo que se averigua UNA sola vez por carpeta para no repetirlo en cada archivo.
#[derive(Default)]
struct FolderShared {
    /// La carpeta ya resuelta (sin enlaces simbólicos): la clave de notas, etiquetas y demás de
    /// un archivo común es esta ruta más su nombre, sin pedirle `canonicalize` al disco.
    canon_dir: Option<PathBuf>,
    /// Qué miniaturas ya existen. Solo en carpetas grandes.
    thumbs: Option<crate::icon_resolve::ThumbIndex>,
}

fn build_entry(path: &Path, hidden_set: &std::collections::HashSet<String>, dirs: &crate::user_dirs::UserDirs) -> Option<EntryMeta> {
    build_entry_with(path, hidden_set, dirs, &FolderShared::default())
}

fn build_entry_with(path: &Path, hidden_set: &std::collections::HashSet<String>, dirs: &crate::user_dirs::UserDirs, shared: &FolderShared) -> Option<EntryMeta> {
    let meta = fs::symlink_metadata(path).ok()?;
    let is_symlink = meta.file_type().is_symlink();
    let (real_meta, symlink_target) = if is_symlink {
        let target = fs::read_link(path).ok().map(|p| p.to_string_lossy().to_string());
        (fs::metadata(path).unwrap_or(meta.clone()), target)
    } else {
        (meta.clone(), None)
    };
    let name = path.file_name()?.to_string_lossy().to_string();
    // Las carpetas no tienen extensión: el punto de "proyecto v1.2" es parte del nombre.
    let extension = if real_meta.is_dir() { None } else { path.extension().map(|e| e.to_string_lossy().to_lowercase()) };
    let mut mime = if real_meta.is_file() {
        Some(mime_guess::from_path(path).first_or_octet_stream().to_string())
    } else {
        None
    };
    if real_meta.is_file() && (extension.is_none() || mime.as_deref() == Some("application/octet-stream")) {
        if let Some(sniffed) = sniff_mime_local(path) {
            mime = Some(sniffed);
        }
    }
    let key = match (&shared.canon_dir, path.file_name()) {
        (Some(dir), Some(file)) if !is_symlink => dir.join(file).to_string_lossy().into_owned(),
        _ => sidecar::canon_key_path(path),
    };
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
    // Sin custom_icon (nadie eligió un ícono a mano para ESTA carpeta) —
    // mira si la carpeta trae su propio archivo de ícono adentro (mismo
    // criterio que un juego/app portable: "icon.ico" o similar en la
    // raíz) para mostrarlo como insignia. Solo un puñado de stats fijos
    // (no un read_dir entero) — barato incluso llamado una vez por cada
    // carpeta listada.
    let inner_icon_path = if is_dir && custom_icon.is_none() { find_inner_icon_preview(path) } else { None };
    // Orden: ícono elegido a mano PARA ESTE archivo/carpeta puntual (nunca
    // se pisa) > miniatura REAL para imágenes (ver abajo) > el tema de
    // íconos activo (si el usuario armó uno y define algo para este
    // slot/extensión) > ícono real del tema del sistema resuelto por tipo
    // (carpeta especial > mimetype) — nunca un archivo de 0 ni un glifo
    // inventado por esta app.
    let thumbs_ok = crate::icon_resolve::thumbnail_size_ok(real_meta.len());
    let icon_path = custom_icon.clone()
        .or_else(|| {
            if !thumbs_ok {
                return None;
            }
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
            // .ico y .gif quedan AFUERA de este atajo — pedido real
            // (confirmado a fondo, no a ciegas): "todavía no se puede ver
            // el ícono de los .ico". En este sistema, gdk-pixbuf no trae
            // ningún módulo de formato instalado (ni reinstalando el
            // paquete a la fuerza aparece uno) — apuntar directo al
            // archivo hace que GTK intente decodificarlo y falle en
            // silencio, sin mostrar nada. PNG/JPG no tienen este problema
            // (GTK4 los decodifica con su propio código, sin pasar por
            // gdk-pixbuf) — .ico y .gif sí necesitan ese mecanismo, así
            // que se resuelven aparte más abajo (generate_ico_thumbnail/
            // generate_gif_thumbnail, Rust puro). El caso de .gif se
            // encontró por captura de pantalla (no reportado a mano): un
            // .gif en Descargas aparecía sin ícono mientras que el resto
            // de archivos al lado sí se veían bien — mismo síntoma y
            // misma causa que .ico.
            if !is_dir
                && !matches!(extension.as_deref(), Some("ico") | Some("gif"))
                && !extension.as_deref().is_some_and(crate::icon_resolve::is_tool_image_extension)
                && mime.as_deref().map(|m| m.starts_with("image/")).unwrap_or(false)
            {
                Some(path.to_string_lossy().to_string())
            } else {
                None
            }
        })
        .or_else(|| {
            if !thumbs_ok {
                return None;
            }
            if is_dir || extension.as_deref() != Some("ico") {
                None
            } else {
                crate::icon_resolve::generate_ico_thumbnail(&path.to_string_lossy()).ok()
            }
        })
        .or_else(|| {
            if !thumbs_ok {
                return None;
            }
            if is_dir || extension.as_deref() != Some("gif") {
                None
            } else {
                crate::icon_resolve::generate_gif_thumbnail(&path.to_string_lossy()).ok()
            }
        })
        .or_else(|| {
            if !thumbs_ok {
                return None;
            }
            // AVIF/WebP/HEIC/SVG/RAW/etc.: acá SOLO se mira la caché; si no
            // está, la app la genera después en segundo plano (ver
            // handle_dir_load_done) para no frenar el listado.
            if is_dir || !extension.as_deref().is_some_and(crate::icon_resolve::is_tool_image_extension) {
                None
            } else {
                let p = path.to_string_lossy();
                match &shared.thumbs {
                    Some(index) => index.tool(&p, &real_meta),
                    None => crate::icon_resolve::cached_tool_thumbnail(&p),
                }
            }
        })
        .or_else(|| {
            if !thumbs_ok {
                return None;
            }
            // PDF / Office: solo la caché; la app genera el resto en segundo plano.
            if is_dir {
                None
            } else {
                let p = path.to_string_lossy();
                match &shared.thumbs {
                    Some(index) => index.document(&p, &real_meta),
                    None => crate::icon_resolve::cached_document_thumbnail(&p),
                }
            }
        })
        .or_else(|| {
            if !thumbs_ok {
                return None;
            }
            // Miniatura real CACHEADA — pedido real: "hay algunos archivos
            // como el de blender que tienen un tipo de preview especial
            // (mostrando mi escena 3D), pero esta app no lo muestra" y
            // "los mp4/archivos de video no tienen preview". En vez de
            // generar nada nuevo (reimplementar el formato binario de
            // .blend, o decodificar video, es arriesgado sin poder ver el
            // resultado), esto lee lo que Dolphin/cualquier otro
            // explorador YA haya generado antes en ~/.cache/thumbnails —
            // misma caché, spec freedesktop.org estándar. Si el usuario
            // nunca vio este archivo en ningún explorador todavía, no hay
            // nada que leer y esto no hace nada (cae al ícono genérico de
            // siempre).
            if is_dir {
                None
            } else {
                let p = path.to_string_lossy();
                match &shared.thumbs {
                    Some(index) => index.system(&p),
                    None => crate::icon_resolve::cached_thumbnail(&p),
                }
            }
        })
        .or_else(|| {
            if !thumbs_ok {
                return None;
            }
            // Portada EMBEBIDA de audio — pedido real: "en mi carpeta de
            // música solo carga alrededor de 1/4 de las portadas de las
            // canciones". Las que se veían salían de la caché de Dolphin
            // (cached_thumbnail, arriba); el resto caía al ícono genérico
            // porque la app nunca extraía el arte embebido en los tags.
            // Extrae la primera imagen del tag, la achica y la cachea
            // (mismo mecanismo que las portadas de carpeta) — la primera
            // pasada de una biblioteca grande demora un poco más, de ahí
            // en más es caché. wav/aiff van incluidos (algunos traen ID3).
            if is_dir {
                return None;
            }
            // Solo la caché: extraer la portada de cada canción lee sus tags y
            // en una biblioteca grande frenaba todo el listado. Las que
            // faltan las genera la app en segundo plano, de a poco (ver
            // handle_dir_load_done en main.rs).
            match extension.as_deref() {
                Some(e) if crate::icon_resolve::is_audio_cover_extension(e) => {
                    let p = path.to_string_lossy();
                    match &shared.thumbs {
                        Some(index) => index.audio_cover(&p),
                        None => crate::icon_resolve::cached_audio_cover(&p),
                    }
                }
                _ => None,
            }
        })
        .or_else(|| {
            // Bug real reportado: "tengo varios .desktop en mi escritorio,
            // a ninguno se le ve el ícono" — un .desktop declara su
            // propio ícono real en la clave Icon= (mismo mecanismo que ya
            // usa "Aplicaciones instaladas"), pero un archivo listado acá
            // como CUALQUIER otro archivo (no a través de apps.rs) antes
            // solo caía en el ícono genérico por mimetype.
            if !is_dir && extension.as_deref() == Some("desktop") {
                crate::icon_resolve::desktop_file_icon(path, 128)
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
    // Color elegido para la carpeta: pinta el ícono que le tocaría (un ícono propio gana).
    let icon_path = match (is_dir && custom_icon.is_none()).then(|| crate::folder_colors::get_sync(&key)).flatten() {
        Some(color) => {
            let slot = special_folder_icon_name(path, dirs).unwrap_or("folder");
            crate::folder_colors::colored_icon(slot, icon_path.as_deref(), &color).or(icon_path)
        }
        None => icon_path,
    };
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
        tags: crate::tags::get_tags_sync(&key),
        custom_icon,
        icon_path,
        inner_icon_path,
        accessible: !is_dir || is_accessible_dir(path),
        executable: !is_dir && real_meta.permissions().mode() & 0o111 != 0,
    })
}

/// Orden "natural" de nombres, como Dolphin/Nautilus: sin distinguir
/// mayúsculas y comparando las tiras de dígitos por su VALOR (`img2` antes
/// que `img10`, `9 cosas` antes que `10 cosas`). Si dos nombres quedan
/// iguales así (`a.txt` / `A.txt`, `01` / `1`), desempata con el orden
/// común para que el resultado sea siempre el mismo.
pub fn natural_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    // Sin reservar memoria: se llama millones de veces al ordenar una carpeta enorme.
    let digits = |s: &str| s.bytes().take_while(u8::is_ascii_digit).count();
    let (mut x, mut y) = (a, b);
    loop {
        match (x.chars().next(), y.chars().next()) {
            (None, None) => return a.cmp(b),
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(ca), Some(cb)) => {
                if ca.is_ascii_digit() && cb.is_ascii_digit() {
                    let (na, nb) = (digits(x), digits(y));
                    let (ta, tb) = (x[..na].trim_start_matches('0'), y[..nb].trim_start_matches('0'));
                    let ord = ta.len().cmp(&tb.len()).then_with(|| ta.cmp(tb));
                    if ord != Ordering::Equal {
                        return ord;
                    }
                    x = &x[na..];
                    y = &y[nb..];
                } else {
                    let ord = if ca.is_ascii() && cb.is_ascii() {
                        ca.to_ascii_lowercase().cmp(&cb.to_ascii_lowercase())
                    } else {
                        ca.to_lowercase().cmp(cb.to_lowercase())
                    };
                    if ord != Ordering::Equal {
                        return ord;
                    }
                    x = &x[ca.len_utf8()..];
                    y = &y[cb.len_utf8()..];
                }
            }
        }
    }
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
        _ => natural_cmp(&a.name, &b.name),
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
    // Sin el prefijo "No se pudo abrir '{path}'" acá — los dos llamadores
    // (main.rs/split_pane.rs) ya lo agregan ellos mismos al mostrarlo, así
    // que ponerlo acá TAMBIÉN duplicaba el mensaje entero ("No se pudo
    // abrir 'X': No se pudo abrir 'X': ..."). Mensajes en criollo para los
    // dos casos más comunes (carpeta borrada/movida desde afuera, permisos)
    // en vez del texto crudo de std::io::Error.
    let read = fs::read_dir(&dir).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => "esa carpeta no existe".to_string(),
        std::io::ErrorKind::PermissionDenied => "no hay permiso para verla".to_string(),
        _ => e.to_string(),
    })?;
    let hidden_set = crate::hidden::hidden_set();
    let dirs = crate::user_dirs::get_user_dirs();

    // El nombre se saca una vez por archivo, no en cada comparación del orden.
    let mut candidates: Vec<(PathBuf, String, bool)> = read
        .flatten()
        .map(|e| {
            // Un enlace a una carpeta va con las carpetas (solo los enlaces cuestan una consulta).
            let is_dir = e.file_type().map(|t| t.is_dir() || (t.is_symlink() && e.path().is_dir())).unwrap_or(false);
            (e.path(), e.file_name().to_string_lossy().into_owned(), is_dir)
        })
        .collect();
    candidates.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| natural_cmp(&a.1, &b.1)));

    // En carpetas grandes conviene leer una vez qué miniaturas existen, en vez de preguntar
    // al disco por cada archivo.
    let shared = FolderShared {
        canon_dir: fs::canonicalize(&dir).ok(),
        thumbs: (candidates.len() > INDEX_THUMBS_FROM).then(crate::icon_resolve::ThumbIndex::read),
    };
    let build = |part: &[(PathBuf, String, bool)]| -> Vec<EntryMeta> {
        part.iter().filter_map(|(p, _, _)| build_entry_with(p, &hidden_set, &dirs, &shared)).collect()
    };
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get()).min(8);

    // La primera tanda sale enseguida para pintar algo; las carpetas chicas siguen de a poco.
    let small = candidates.len() < PARALLEL_FROM || threads < 2;
    let first = if small { candidates.len() } else { FIRST_BATCH };
    for part in candidates[..first].chunks(FIRST_BATCH) {
        let batch = build(part);
        if !batch.is_empty() {
            on_batch(batch);
        }
    }
    // El resto de una carpeta grande se reparte entre varios hilos, conservando el orden.
    for block in candidates[first..].chunks(PARALLEL_BLOCK) {
        let batch = std::thread::scope(|scope| {
            let workers: Vec<_> = block.chunks(block.len().div_ceil(threads)).map(|part| scope.spawn(|| build(part))).collect();
            workers
                .into_iter()
                .flat_map(|w| w.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic)))
                .collect::<Vec<_>>()
        });
        if !batch.is_empty() {
            on_batch(batch);
        }
    }
    Ok(())
}

const FIRST_BATCH: usize = 40;
const INDEX_THUMBS_FROM: usize = 200;
const PARALLEL_FROM: usize = 1000;
const PARALLEL_BLOCK: usize = 4000;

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

/// ¿Qué puede hacer el usuario ACTUAL con un nodo de uid/gid/mode dados —
/// igual que `access(2)`: NO alcanza con mirar los bits del dueño (un
/// archivo `rwx------` de otro usuario se reportaba legible/escribible para
/// cualquiera). Chequea dueño → grupo (incluidos grupos SUPLEMENTARIOS vía
/// getgroups, que el chequeo anterior ignoraba) → otros, con el caso
/// especial de root (lee/escribe todo, ejecuta solo si algún bit x está).
fn effective_rwx(mode: u32, uid: u32, gid: u32) -> (bool, bool, bool) {
    let euid = unsafe { libc::geteuid() };
    if euid == 0 {
        return (true, true, mode & 0o111 != 0);
    }
    let in_group = gid == unsafe { libc::getegid() } || {
        let n = unsafe { libc::getgroups(0, std::ptr::null_mut()) };
        
        if n <= 0 {
            false
        } else {
            let mut gids: Vec<libc::gid_t> = vec![0; n as usize];
            unsafe { libc::getgroups(n, gids.as_mut_ptr()) };
            gids.contains(&(gid as libc::gid_t))
        }
    };
    let shift = if uid == euid {
        6
    } else if in_group {
        3
    } else {
        0
    };
    let bits = (mode >> shift) & 7;
    (bits & 4 != 0, bits & 2 != 0, bits & 1 != 0)
}

pub fn get_properties(path: String) -> Result<Properties, String> {
    let p = PathBuf::from(&path);
    let meta = fs::metadata(&p).map_err(|e| e.to_string())?;
    let mode = meta.permissions().mode();
    let owner = uzers::get_user_by_uid(meta.uid())
        .map(|u| u.name().to_string_lossy().to_string())
        .unwrap_or_else(|| meta.uid().to_string());
    let group = uzers::get_group_by_gid(meta.gid())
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
        // Permiso EFECTIVO del usuario actual (ver effective_rwx) — los bits
        // del dueño solos mentían para archivos de otros usuarios.
        readable: effective_rwx(mode, meta.uid(), meta.gid()).0,
        writable: effective_rwx(mode, meta.uid(), meta.gid()).1,
        executable: effective_rwx(mode, meta.uid(), meta.gid()).2,
        modified: to_unix_ms(meta.modified()),
        accessed: to_unix_ms(meta.accessed()),
        mime,
        item_count,
    })
}

/// Tamaño real de una carpeta — sumando todo lo que hay ADENTRO
/// (recursivo). `Properties::size` (arriba, `get_properties`) usa
/// `meta.len()` para TODO nodo, archivo o carpeta por igual — para un
/// archivo eso es el tamaño real, pero para una carpeta en Linux es el
/// tamaño de la propia tabla de entradas del directorio (típicamente
/// 4096 bytes, sin importar cuánto pese lo que hay adentro) — bug real
/// reportado: "en la info del peso, no muestra el peso de los archivos
/// adentro de las carpetas". Separada de `get_properties` a propósito:
/// recorrer TODO un árbol de carpetas puede tardar segundos en una
/// carpeta grande, y `get_properties` corre síncrono en el hilo de GTK
/// (ver show_properties en main.rs) — mezclar esto ahí trabaría la
/// ventana entera. Quien llame a esto debe hacerlo en un hilo aparte
/// (ver dialogs.rs::show_properties, que arranca este cálculo en
/// background y actualiza la fila 'Tamaño' cuando termina).
/// Entradas que no se pueden leer (permisos, symlinks rotos) se
/// ignoran en silencio en vez de cortar el cálculo entero.
pub fn dir_size_recursive(path: &str) -> u64 {
    // Recorrido paralelo (crate `ignore`, sin filtros de .gitignore/ocultos):
    // en carpetas grandes es varias veces más rápido que walkdir secuencial.
    use std::sync::atomic::{AtomicU64, Ordering};
    let total = std::sync::Arc::new(AtomicU64::new(0));
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(2).clamp(2, 8);
    let walker = ignore::WalkBuilder::new(path).standard_filters(false).follow_links(false).threads(threads).build_parallel();
    walker.run(|| {
        let total = total.clone();
        Box::new(move |entry| {
            if let Ok(e) = entry {
                if e.file_type().is_some_and(|t| t.is_file()) {
                    if let Ok(m) = e.metadata() {
                        total.fetch_add(m.len(), Ordering::Relaxed);
                    }
                }
            }
            ignore::WalkState::Continue
        })
    });
    total.load(Ordering::Relaxed)
}

/// Versión secuencial de referencia (para comparar en pruebas).
#[cfg(test)]
fn dir_size_recursive_sequential(path: &str) -> u64 {
    walkdir::WalkDir::new(path).into_iter().filter_map(|e| e.ok()).filter(|e| e.file_type().is_file()).filter_map(|e| e.metadata().ok()).map(|m| m.len()).sum()
}

pub fn set_permissions(path: String, mode_octal: String) -> Result<(), String> {
    let mode = u32::from_str_radix(mode_octal.trim(), 8).map_err(|_| "Modo octal inválido".to_string())?;
    fs::set_permissions(&path, fs::Permissions::from_mode(mode)).map_err(|e| e.to_string())
}

/// Igual que `set_permissions` y además aplica el cambio a todo lo que hay adentro de una
/// carpeta. Las subcarpetas reciben el modo tal cual; los archivos reciben los bits de
/// lectura/escritura nuevos pero conservan su propio bit de ejecución (para no sacarle el
/// "ejecutable" a los scripts). Los enlaces simbólicos no se tocan. Devuelve cuántos cambió.
pub fn set_permissions_recursive(path: &str, mode_octal: &str) -> Result<usize, String> {
    let mode = u32::from_str_radix(mode_octal.trim(), 8).map_err(|_| "Modo octal inválido".to_string())?;
    fn walk(p: &Path, mode: u32, count: &mut usize) -> Result<(), String> {
        let meta = fs::symlink_metadata(p).map_err(|e| format!("{}: {e}", p.display()))?;
        if meta.file_type().is_symlink() {
            return Ok(());
        }
        let new_mode = if meta.is_dir() { mode } else { (mode & 0o666) | (meta.permissions().mode() & 0o111) };
        // Primero lo de adentro: si el modo nuevo quita el permiso de entrar, ponérselo antes a la
        // carpeta dejaba el cambio a medias.
        if meta.is_dir() {
            for entry in fs::read_dir(p).map_err(|e| format!("{}: {e}", p.display()))?.flatten() {
                walk(&entry.path(), mode, count)?;
            }
        }
        fs::set_permissions(p, fs::Permissions::from_mode(new_mode)).map_err(|e| format!("{}: {e}", p.display()))?;
        *count += 1;
        Ok(())
    }
    let mut count = 0;
    walk(Path::new(path), mode, &mut count)?;
    Ok(count)
}

/// Permisos extendidos (ACL) de un elemento, solo si tiene entradas más allá de dueño/grupo/otros.
/// Usa `getfacl`; sin él (o sin ACL) devuelve None.
pub fn acl_extra(path: &str) -> Option<String> {
    let out = std::process::Command::new("getfacl").args(["-p", "--omit-header", "--", path]).output().ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    let extended = text.lines().any(|l| {
        let l = l.trim();
        (l.starts_with("user:") || l.starts_with("group:")) && !l.starts_with("user::") && !l.starts_with("group::")
    });
    extended.then(|| text.lines().filter(|l| !l.trim().is_empty()).collect::<Vec<_>>().join("\n"))
}

/// Si las dos rutas son la misma entrada vista con distintas mayúsculas (no un enlace duro a
/// otro nombre cualquiera).
fn same_entry(a: &Path, b: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    let lower = |p: &Path| p.file_name().map(|n| n.to_string_lossy().to_lowercase());
    match (fs::symlink_metadata(a), fs::symlink_metadata(b)) {
        (Ok(x), Ok(y)) => x.dev() == y.dev() && x.ino() == y.ino() && lower(a) == lower(b),
        _ => false,
    }
}

/// ¿Hay algo con ese nombre? Un enlace roto también cuenta: `exists()` dice que no y entonces se
/// escribía a través del enlace o se perdía el enlace.
pub(crate) fn taken(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok()
}

/// `rename` que falla en vez de pisar lo que haya en `to` (aunque haya aparecido hace un instante).
pub(crate) fn rename_noreplace(from: &Path, to: &Path) -> std::io::Result<()> {
    use std::os::unix::ffi::OsStrExt;
    let c = |p: &Path| std::ffi::CString::new(p.as_os_str().as_bytes()).map_err(|_| std::io::Error::from(std::io::ErrorKind::InvalidInput));
    let (a, b) = (c(from)?, c(to)?);
    if unsafe { libc::renameat2(libc::AT_FDCWD, a.as_ptr(), libc::AT_FDCWD, b.as_ptr(), libc::RENAME_NOREPLACE) } == 0 {
        return Ok(());
    }
    let e = std::io::Error::last_os_error();
    match e.raw_os_error() {
        // Sistemas de archivos que no saben hacerlo de una vez (algunos de red o FUSE).
        Some(libc::EINVAL) | Some(libc::ENOSYS) | Some(libc::EOPNOTSUPP) => {
            if taken(to) {
                Err(std::io::Error::from(std::io::ErrorKind::AlreadyExists))
            } else {
                fs::rename(from, to)
            }
        }
        _ => Err(e),
    }
}

pub fn rename_path(path: String, new_name: String) -> Result<String, String> {
    // Validar el nombre ANTES de nada: sin esto, "a/b" hacía parent.join()
    // y MOVÍA el archivo a una subcarpeta en vez de dar error, y ""/".."
    // producían mensajes confusos del kernel. Un nombre nuevo es SOLO un
    // nombre (ver también rename_path_maybe_virtual en main.rs).
    if new_name.is_empty() {
        return Err("El nombre no puede estar vacío".to_string());
    }
    if new_name.contains('/') || new_name.contains('\0') {
        return Err("El nombre no puede contener '/'".to_string());
    }
    if new_name == "." || new_name == ".." {
        return Err("El nombre no puede ser '.' ni '..'".to_string());
    }
    let p = PathBuf::from(&path);
    let parent = p.parent().ok_or("Sin carpeta padre")?;
    let new_path = parent.join(&new_name);
    if new_path == p {
        return Ok(path);
    }
    // En un disco que no distingue mayúsculas (NTFS, FAT) cambiar solo eso encuentra "otro"
    // archivo que en realidad es el mismo: no es un choque.
    let same = same_entry(&p, &new_path);
    let busy = || format!("Ya existe '{new_name}' en esta carpeta");
    if taken(&new_path) && !same {
        return Err(busy());
    }
    let old_key = sidecar::canon_key(&path);
    let renamed = if same { fs::rename(&p, &new_path) } else { rename_noreplace(&p, &new_path) };
    renamed.map_err(|e| if e.kind() == std::io::ErrorKind::AlreadyExists { busy() } else { e.to_string() })?;
    let new_key = sidecar::canon_key_path(&new_path);
    metadata_migrate::on_path_moved(&old_key, &new_key);
    Ok(new_path.to_string_lossy().to_string())
}

/// Vista previa del renombrado en lote — "base_name 1.ext", "base_name
/// 2.ext"... conservando la extensión ORIGINAL de cada archivo (mismo
/// criterio "sin comillas/copia, solo un número" que ya usa unique_dest
/// para colisiones). No toca nada en disco — solo calcula los nombres
/// nuevos para mostrarlos en el diálogo antes de confirmar.
pub fn batch_rename_preview(paths: &[String], base_name: &str) -> Vec<String> {
    batch_names(paths, &BatchRule::Numbered { base: base_name.to_string(), start: 1, pad: 0 })
}

/// Cómo se arma el nombre nuevo de cada archivo en un renombrado en lote. Todas las reglas
/// conservan la extensión de cada archivo (salvo `ReplaceAll`).
#[derive(Clone, Debug, PartialEq)]
pub enum BatchRule {
    /// "base 001.ext": numeración desde `start`, con ceros hasta `pad` dígitos.
    Numbered { base: String, start: u32, pad: usize },
    /// Cambia `find` por `with` en el nombre (sin la extensión).
    Replace { find: String, with: String, ignore_case: bool },
    /// Mayúsculas/minúsculas del nombre (sin la extensión).
    Case(CaseMode),
    /// Agrega texto antes y/o después del nombre (el sufijo va antes de la extensión).
    Affix { prefix: String, suffix: String },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CaseMode {
    Lower,
    Upper,
    /// Cada Palabra Con Mayúscula Inicial.
    Title,
    /// Solo la primera letra del nombre.
    Sentence,
}

fn apply_case(stem: &str, mode: CaseMode) -> String {
    match mode {
        CaseMode::Lower => stem.to_lowercase(),
        CaseMode::Upper => stem.to_uppercase(),
        CaseMode::Title => {
            let mut out = String::with_capacity(stem.len());
            let mut start = true;
            for c in stem.chars() {
                if c.is_alphanumeric() {
                    if start {
                        out.extend(c.to_uppercase());
                    } else {
                        out.extend(c.to_lowercase());
                    }
                    start = false;
                } else {
                    out.push(c);
                    start = true;
                }
            }
            out
        }
        CaseMode::Sentence => {
            let lower = stem.to_lowercase();
            let mut chars = lower.chars();
            match chars.next() {
                Some(f) => f.to_uppercase().collect::<String>() + chars.as_str(),
                None => String::new(),
            }
        }
    }
}

fn replace_ci(text: &str, find: &str, with: &str) -> String {
    if find.is_empty() {
        return text.to_string();
    }
    let (lt, lf) = (text.to_lowercase(), find.to_lowercase());
    // Los índices solo valen si pasar a minúsculas no cambió la longitud en bytes.
    if lt.len() != text.len() || lf.len() != find.len() {
        return text.replace(find, with);
    }
    let mut out = String::new();
    let mut last = 0;
    while let Some(i) = lt[last..].find(&lf) {
        let at = last + i;
        out.push_str(&text[last..at]);
        out.push_str(with);
        last = at + find.len();
    }
    out.push_str(&text[last..]);
    out
}

/// Nombres nuevos (en el mismo orden que `paths`) según la regla.
pub fn batch_names(paths: &[String], rule: &BatchRule) -> Vec<String> {
    paths
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let path = Path::new(p);
            let (stem, ext) = split_name(path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default().as_str(), path.is_dir());
            let new_stem = match rule {
                BatchRule::Numbered { base, start, pad } => format!("{base} {:0>pad$}", *start as usize + i, pad = *pad),
                BatchRule::Replace { find, with, ignore_case } => {
                    if *ignore_case {
                        replace_ci(&stem, find, with)
                    } else if find.is_empty() {
                        stem.clone()
                    } else {
                        stem.replace(find.as_str(), with)
                    }
                }
                BatchRule::Case(mode) => apply_case(&stem, *mode),
                BatchRule::Affix { prefix, suffix } => format!("{prefix}{stem}{suffix}"),
            };
            match &ext {
                Some(e) => format!("{new_stem}.{e}"),
                None => new_stem,
            }
        })
        .collect()
}

/// Pedido real (revisión a fondo de UX): "no hay renombrado en lote" —
/// F2 sobre varios archivos seleccionados solo renombraba el primero,
/// ignorando el resto en silencio. `paths` en el MISMO orden que se
/// usó para armar la vista previa (batch_rename_preview) — el nombre
/// nuevo de cada uno sale de aplicar la misma fórmula acá.
///
/// Dos fases (a nombres temporales, después a los finales) para evitar
/// choques ENTRE los archivos del propio lote durante la transición —
/// ej. si el archivo #3 ya se llamaba tal cual el nombre nuevo que le
/// va a tocar al #4, renombrar en un solo paso pisaría al #3 antes de
/// que le llegue su turno.
pub fn batch_rename(paths: Vec<String>, base_name: String) -> Result<(), String> {
    batch_rename_rule(paths, &BatchRule::Numbered { base: base_name, start: 1, pad: 0 })
}

/// Igual que `batch_rename`, con cualquier regla.
pub fn batch_rename_rule(paths: Vec<String>, rule: &BatchRule) -> Result<(), String> {
    if paths.is_empty() {
        return Ok(());
    }
    let sources: Vec<PathBuf> = paths.iter().map(PathBuf::from).collect();
    let dir = sources[0].parent().ok_or("Ruta inválida")?.to_path_buf();
    let finals: Vec<PathBuf> = batch_names(&paths, rule).into_iter().map(|name| dir.join(name)).collect();
    // Dos archivos del lote con el mismo nombre final: se rechaza antes de tocar nada.
    {
        let mut seen = std::collections::HashSet::new();
        for f in &finals {
            if !seen.insert(f.clone()) {
                let name = f.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                return Err(format!("Dos archivos quedarían con el nombre '{name}'"));
            }
        }
    }

    let pairs: Vec<(PathBuf, PathBuf)> = sources.into_iter().zip(finals).collect();
    rename_pairs(&pairs)
}

/// Renombra varios a la vez dentro de sus carpetas, aunque se intercambien los nombres entre sí.
/// Si uno falla, todos vuelven a como estaban y ninguno se queda con el nombre provisional.
pub fn rename_pairs(pairs: &[(PathBuf, PathBuf)]) -> Result<(), String> {
    let sources: std::collections::HashSet<&PathBuf> = pairs.iter().map(|(from, _)| from).collect();
    let name_of = |p: &Path| p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    for (_, target) in pairs {
        if taken(target) && !sources.contains(target) {
            return Err(format!("Ya existe '{}' en esta carpeta, elige otro nombre base", name_of(target)));
        }
    }
    // Nombre provisional corto: agregarle algo al original podía pasar del largo permitido.
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let tmps: Vec<PathBuf> = pairs.iter().enumerate().map(|(i, (from, _))| from.with_file_name(format!(".waypoint-batch-{stamp:x}-{i}"))).collect();
    // Devuelve a su nombre original los primeros `placed` (ya renombrados) y el resto de los provisionales.
    let undo = |staged: usize, placed: usize| -> Vec<String> {
        let mut stuck = Vec::new();
        for i in (0..placed).rev() {
            if rename_noreplace(&pairs[i].1, &tmps[i]).is_err() {
                stuck.push(name_of(&pairs[i].1));
            }
        }
        for i in 0..staged {
            if taken(&tmps[i]) && rename_noreplace(&tmps[i], &pairs[i].0).is_err() {
                stuck.push(name_of(&tmps[i]));
            }
        }
        stuck
    };
    let fail = |base: String, stuck: Vec<String>| {
        if stuck.is_empty() {
            format!("{base}, se revirtió todo el lote")
        } else {
            format!("{base}, ATENCIÓN, no se pudo revertir: {}", stuck.join(", "))
        }
    };
    for (i, (from, _)) in pairs.iter().enumerate() {
        if let Err(e) = rename_noreplace(from, &tmps[i]) {
            return Err(fail(format!("Renombrando '{}': {e}", name_of(from)), undo(i, 0)));
        }
    }
    for (i, (_, to)) in pairs.iter().enumerate() {
        if let Err(e) = rename_noreplace(&tmps[i], to) {
            return Err(fail(format!("Renombrando a '{}': {e}", name_of(to)), undo(pairs.len(), i)));
        }
    }
    // Las fichas (notas, etiquetas...) también pasan en dos tiempos: en un intercambio de nombres,
    // moverlas directo mezclaría las de uno con las del otro.
    for ((from, _), tmp) in pairs.iter().zip(&tmps) {
        metadata_migrate::on_path_moved(&sidecar::canon_key_path(from), &sidecar::canon_key_path(tmp));
    }
    for ((_, to), tmp) in pairs.iter().zip(&tmps) {
        metadata_migrate::on_path_moved(&sidecar::canon_key_path(tmp), &sidecar::canon_key_path(to));
    }
    Ok(())
}

pub fn create_dir(parent: String, name: String) -> Result<String, String> {
    let p = PathBuf::from(&parent).join(&name);
    fs::create_dir(&p).map_err(|e| e.to_string())?;
    let path_str = p.to_string_lossy().to_string();
    metadata_migrate::clear_stale(&path_str);
    Ok(path_str)
}

pub fn create_file(parent: String, name: String) -> Result<String, String> {
    let p = PathBuf::from(&parent).join(&name);
    fs::OpenOptions::new().write(true).create_new(true).open(&p).map_err(|e| e.to_string())?;
    let path_str = p.to_string_lossy().to_string();
    metadata_migrate::clear_stale(&path_str);
    Ok(path_str)
}

/// Crea un archivo nuevo a partir de una plantilla (copia el contenido tal
/// cual — así un .blend/.xcf/.odt vacío-pero-válido guardado a mano por su
/// programa sigue siendo válido, a diferencia de crear un archivo vacío de
/// 0 bytes con esa extensión, que la mayoría de esos formatos no abre).
pub fn new_from_template(template_path: String, dest_dir: String, name: String) -> Result<String, String> {
    let dest = PathBuf::from(&dest_dir).join(&name);
    let mut source = fs::File::open(&template_path).map_err(|e| e.to_string())?;
    let mut target = fs::OpenOptions::new().write(true).create_new(true).open(&dest).map_err(|e| {
        if e.kind() == std::io::ErrorKind::AlreadyExists {
            format!("Ya existe '{name}' en esta carpeta")
        } else {
            e.to_string()
        }
    })?;
    if let Err(e) = std::io::copy(&mut source, &mut target) {
        let _ = fs::remove_file(&dest);
        return Err(e.to_string());
    }
    let path_str = dest.to_string_lossy().to_string();
    metadata_migrate::clear_stale(&path_str);
    Ok(path_str)
}

/// Progreso compartido de una copia/movida larga: la UI lo lee cada tanto
/// (bytes hechos / total, archivo actual) y puede pedir cancelar.
pub struct OpProgress {
    pub started: std::time::Instant,
    pub done: std::sync::atomic::AtomicU64,
    pub total: std::sync::atomic::AtomicU64,
    pub cancelled: std::sync::atomic::AtomicBool,
    /// Pausada por el usuario: la copia espera entre un trozo y el siguiente (no aplica a 7z).
    pub paused: std::sync::atomic::AtomicBool,
    /// Milisegundos que estuvo en pausa (para que la velocidad y el tiempo restante no se estropeen).
    pub paused_ms: std::sync::atomic::AtomicU64,
    pub current: std::sync::Mutex<String>,
    /// `done`/`total` son un porcentaje (0-100), no bytes (7z no da bytes).
    pub percent_mode: std::sync::atomic::AtomicBool,
}

impl Default for OpProgress {
    fn default() -> Self {
        Self {
            started: std::time::Instant::now(),
            done: Default::default(),
            total: Default::default(),
            cancelled: Default::default(),
            paused: Default::default(),
            paused_ms: Default::default(),
            current: Default::default(),
            percent_mode: Default::default(),
        }
    }
}

impl OpProgress {
    /// Velocidad media en bytes/s y segundos estimados restantes (None si
    /// todavía no hay datos suficientes).
    pub fn speed_and_eta(&self) -> Option<(u64, u64)> {
        let paused = self.paused_ms.load(std::sync::atomic::Ordering::Relaxed) as f64 / 1000.0;
        let secs = (self.started.elapsed().as_secs_f64() - paused).max(0.0);
        let done = self.done.load(std::sync::atomic::Ordering::Relaxed);
        let total = self.total.load(std::sync::atomic::Ordering::Relaxed);
        if secs < 1.0 || done == 0 || total == 0 {
            return None;
        }
        let speed = done as f64 / secs;
        let eta = (total.saturating_sub(done) as f64 / speed).round() as u64;
        Some((speed as u64, eta))
    }

    pub fn fraction(&self) -> f64 {
        let t = self.total.load(std::sync::atomic::Ordering::Relaxed);
        if t == 0 {
            return 0.0;
        }
        (self.done.load(std::sync::atomic::Ordering::Relaxed) as f64 / t as f64).clamp(0.0, 1.0)
    }
    pub fn cancel(&self) {
        self.cancelled.store(true, std::sync::atomic::Ordering::Relaxed);
    }
    fn is_cancelled(&self) -> bool {
        self.cancelled.load(std::sync::atomic::Ordering::Relaxed)
    }
    pub fn is_paused(&self) -> bool {
        self.paused.load(std::sync::atomic::Ordering::Relaxed)
    }
    /// Pausa o reanuda.
    pub fn set_paused(&self, v: bool) {
        self.paused.store(v, std::sync::atomic::Ordering::Relaxed);
    }
    /// Espera mientras esté en pausa (o hasta que se cancele).
    fn wait_while_paused(&self) {
        if !self.is_paused() {
            return;
        }
        let t = std::time::Instant::now();
        while self.is_paused() && !self.is_cancelled() {
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        self.paused_ms.fetch_add(t.elapsed().as_millis() as u64, std::sync::atomic::Ordering::Relaxed);
    }
}

/// Suma de bytes de todos los archivos bajo `path` (sin seguir symlinks).
pub fn tree_size_bytes(path: &Path) -> u64 {
    walkdir::WalkDir::new(path)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter_map(|e| e.metadata().ok())
        .filter(|m| m.is_file())
        .map(|m| m.len())
        .sum()
}

/// Copia un archivo en tandas de 8 MiB con copy_file_range (rápido, sin
/// pasar los datos por memoria cuando el kernel/FS lo permite), avisando el
/// avance y respetando la cancelación. Si copy_file_range no sirve (otro
/// FS, kernel viejo) cae a leer/escribir normal.
fn copy_file_progress(from: &Path, to: &Path, prog: &OpProgress) -> std::io::Result<()> {
    use std::os::unix::fs::OpenOptionsExt;
    use std::os::unix::io::IntoRawFd;
    let mut src = fs::File::open(from)?;
    // Solo se crea si no hay nada: nunca se vacía un archivo que ya estaba ni se escribe a través
    // de un enlace.
    let mut dst = fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(to)?;
    // Si algo falla a mitad (disco lleno, cancelar, error de lectura) no se deja un archivo a medias
    // con el nombre del bueno: se borra lo escrito.
    let mut r = copy_file_chunks(&mut src, &mut dst, from, prog);
    // Los discos de red avisan de que no pudieron guardar recién al cerrar.
    if unsafe { libc::close(dst.into_raw_fd()) } != 0 && r.is_ok() {
        r = Err(std::io::Error::last_os_error());
    }
    if r.is_err() {
        let _ = fs::remove_file(to);
    }
    r
}

fn copy_file_chunks(src: &mut fs::File, dst: &mut fs::File, from: &Path, prog: &OpProgress) -> std::io::Result<()> {
    use std::io::{Read, Write};
    use std::os::unix::io::AsRawFd;
    use std::sync::atomic::Ordering;
    let mut copied: u64 = 0;
    if let Ok(mut cur) = prog.current.lock() {
        *cur = from.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    }
    const CHUNK: usize = 8 * 1024 * 1024;
    let mut use_cfr = true;
    let mut buf: Vec<u8> = Vec::new();
    // Gancho de pruebas: frena cada trozo para poder ver la barra, la pausa y la cola en el banco.
    let slow_ms: u64 = std::env::var("WAYPOINT_DEBUG_SLOW_COPY_MS").ok().and_then(|v| v.parse().ok()).unwrap_or(0);
    loop {
        if slow_ms > 0 {
            std::thread::sleep(std::time::Duration::from_millis(slow_ms));
        }
        prog.wait_while_paused();
        if prog.is_cancelled() {
            return Err(std::io::Error::new(std::io::ErrorKind::Interrupted, "cancelado"));
        }
        let n: usize = if use_cfr {
            let r = unsafe { libc::copy_file_range(src.as_raw_fd(), std::ptr::null_mut(), dst.as_raw_fd(), std::ptr::null_mut(), CHUNK, 0) };
            if r < 0 {
                use_cfr = false;
                continue;
            }
            r as usize
        } else {
            if buf.is_empty() {
                buf = vec![0u8; 1024 * 1024];
            }
            let n = src.read(&mut buf)?;
            dst.write_all(&buf[..n])?;
            n
        };
        if n == 0 {
            break;
        }
        copied += n as u64;
        prog.done.fetch_add(n as u64, Ordering::Relaxed);
    }
    // Si el archivo creció o se achicó mientras se copiaba, la copia no es fiable: al mover, el
    // origen se borra después, así que es mejor avisar que perder lo que faltó.
    let virtual_fs = from.starts_with("/proc") || from.starts_with("/sys") || from.starts_with("/dev");
    if !virtual_fs && src.metadata().map(|m| m.len()).unwrap_or(copied) != copied {
        return Err(std::io::Error::other("el archivo cambió mientras se copiaba"));
    }
    Ok(())
}

/// Copia recursiva que NO sigue symlinks (mismo criterio que `cp -r`): un
/// symlink se RECREA como symlink apuntando al mismo destino, no se copia el
/// contenido de adentro. El bug que reemplaza: `from.is_dir()` desreferencia,
/// así que (a) un symlink auto-referente (`ln -s . loop`) mandaba la
/// recursión hasta ELOOP y ABORTABA toda la copia que ya estaba bien, y (b)
/// copiar una carpeta con un symlink metía una copia COMPLETA del destino
/// apuntado en vez del enlace (gigas duplicados sin querer). Además fija
/// permisos y mtimes de cada nodo copiado (fs::copy preserva los permisos
/// del archivo suelto, pero no los de las carpetas ni ningún mtime).
/// Lo que se copió de un origen que después hay que borrar (mover entre discos): solo se borra lo
/// que figura acá y sigue igual.
struct Copied {
    path: PathBuf,
    is_dir: bool,
    stamp: Option<(u64, i64, i64)>,
}

fn stamp_of(meta: &fs::Metadata) -> (u64, i64, i64) {
    use std::os::unix::fs::MetadataExt;
    (meta.len(), meta.mtime(), meta.mtime_nsec())
}

/// `created` queda en `true` en cuanto se creó algo en `to` (entonces lo que haya ahí es nuestro y
/// se puede descartar si la copia falla).
fn copy_recursive(from: &Path, to: &Path, prog: &OpProgress, created: &mut bool, copied: &mut Vec<Copied>) -> std::io::Result<()> {
    // symlink_metadata: NUNCA desreferencia — el tipo REAL del nodo decide.
    let meta = fs::symlink_metadata(from)?;
    let ft = meta.file_type();
    if ft.is_symlink() {
        // Un symlink roto se recrea igual: también es contenido válido a
        // copiar (mismo criterio que cp -r).
        let target = fs::read_link(from)?;
        std::os::unix::fs::symlink(&target, to)?;
        *created = true;
        copied.push(Copied { path: from.to_path_buf(), is_dir: false, stamp: Some(stamp_of(&meta)) });
        return Ok(());
    }
    if !ft.is_dir() && !ft.is_file() {
        // Nodo especial (FIFO, socket, dispositivo): abrirlo para leer se queda colgado
        // (FIFO) o falla (socket), y un dispositivo como /dev/zero no termina nunca.
        // Como `cp -r`, el FIFO se recrea vacío; los demás se omiten (no hay contenido que copiar).
        use std::os::unix::fs::FileTypeExt;
        if ft.is_fifo() {
            let c = std::ffi::CString::new(to.as_os_str().as_encoded_bytes()).map_err(|_| std::io::Error::from(std::io::ErrorKind::InvalidInput))?;
            if unsafe { libc::mkfifo(c.as_ptr(), 0o644) } != 0 {
                return Err(std::io::Error::last_os_error());
            }
            *created = true;
        }
        copied.push(Copied { path: from.to_path_buf(), is_dir: false, stamp: Some(stamp_of(&meta)) });
        return Ok(());
    }
    if ft.is_dir() {
        fs::create_dir(to)?;
        *created = true;
        copied.push(Copied { path: from.to_path_buf(), is_dir: true, stamp: None });
        for entry in fs::read_dir(from)? {
            // Una entrada que no se puede leer corta la copia: saltearla y después borrar el
            // origen la perdería.
            let entry = entry?;
            let dest = to.join(entry.file_name());
            copy_recursive(&entry.path(), &dest, prog, &mut false, copied)?;
        }
    } else {
        copy_file_progress(from, to, prog)?;
        *created = true;
        copied.push(Copied { path: from.to_path_buf(), is_dir: false, stamp: Some(stamp_of(&meta)) });
    }
    // Permisos y fechas al FINAL de cada nodo (copiar adentro de una carpeta le toca la fecha).
    // Lo que no admita el disco de destino (FAT, red) no invalida la copia.
    let _ = fs::set_permissions(to, fs::Permissions::from_mode(meta.permissions().mode()));
    let _ = copy_timestamps(to, &meta);
    Ok(())
}

/// Borra del origen lo que ya está copiado y no cambió desde entonces. Lo que apareció o se modificó
/// mientras tanto se queda donde está. Devuelve `false` si quedó algo.
fn remove_copied(copied: &[Copied]) -> bool {
    let mut clean = true;
    // De atrás para adelante: el contenido de una carpeta antes que la carpeta.
    for item in copied.iter().rev() {
        let removed = if item.is_dir {
            fs::remove_dir(&item.path).is_ok()
        } else {
            match fs::symlink_metadata(&item.path) {
                Ok(m) if item.stamp == Some(stamp_of(&m)) => fs::remove_file(&item.path).is_ok(),
                _ => false,
            }
        };
        clean &= removed;
    }
    clean
}

/// Fija atime/mtime de `path` desde `meta` — vía `utimensat` (libc, ya es
/// dependencia del core) para no sumar un crate solo para esto. Best effort:
/// un filesystem que no soporte mtimes no debería abortar la copia entera,
/// así que el llamador ignora el error.
fn copy_timestamps(path: &Path, meta: &fs::Metadata) -> std::io::Result<()> {
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::fs::MetadataExt;
    let times = [
        libc::timespec { tv_sec: meta.atime(), tv_nsec: meta.atime_nsec() },
        libc::timespec { tv_sec: meta.mtime(), tv_nsec: meta.mtime_nsec() },
    ];
    let c_path = std::ffi::CString::new(path.as_os_str().as_bytes())
        .map_err(|_| std::io::Error::new(std::io::ErrorKind::InvalidInput, "ruta con NUL interno"))?;
    let rc = unsafe { libc::utimensat(libc::AT_FDCWD, c_path.as_ptr(), times.as_ptr(), 0) };
    if rc != 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(())
}

/// Nombre y extensión. Las carpetas no tienen extensión, aunque el nombre lleve puntos.
pub fn split_name(name: &str, is_dir: bool) -> (String, Option<String>) {
    if is_dir {
        return (name.to_string(), None);
    }
    let p = Path::new(name);
    let stem = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    (stem, p.extension().map(|e| e.to_string_lossy().to_string()))
}

pub(crate) fn unique_dest(dest_dir: &Path, name: &str, is_dir: bool) -> PathBuf {
    let mut candidate = dest_dir.join(name);
    if !taken(&candidate) {
        return candidate;
    }
    let (stem, ext) = split_name(name, is_dir);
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
        if !taken(&candidate) {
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
    let is_dir = Path::new(dir).join(base_name).is_dir();
    unique_dest(Path::new(dir), base_name, is_dir).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| base_name.to_string())
}

/// Qué hacer cuando el destino de un Copiar/Pegar YA tiene algo con el
/// mismo nombre — pedido real: "copiar/mover nunca pregunta si
/// reemplazar", antes SIEMPRE auto-renombraba en silencio ("archivo
/// 1.txt", "archivo 2.txt"...) sin ninguna forma de decir "no, quiero
/// reemplazarlo de verdad" salvo borrando el original a mano primero.
/// `find_paste_conflicts` detecta el choque ANTES de pegar (barato, un
/// stat por archivo) para que quien llame (main.rs) le pregunte al
/// usuario qué modo usar — arrastrar y soltar sigue auto-renombrando
/// siempre sin preguntar (`move_paths_smart`/`archive.rs`), a propósito:
/// es una acción más "de pasada" que un Ctrl+V deliberado, no vale la
/// pena interrumpirla con un diálogo cada vez.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConflictMode {
    AutoRename,
    Overwrite,
    /// No tocar ese archivo (el que ya estaba en el destino se queda como está).
    Skip,
}

/// Un choque de nombres al pegar: lo que ya está en el destino frente a lo que llega
/// (tamaño y fecha de los dos, para que el diálogo ayude a decidir).
#[derive(Debug, Clone)]
pub struct ConflictInfo {
    pub path: String,
    pub name: String,
    pub src_is_dir: bool,
    pub src_size: u64,
    pub src_modified: i64,
    pub dst_is_dir: bool,
    pub dst_size: u64,
    pub dst_modified: i64,
}

/// Igual que `find_paste_conflicts`, pero con los datos de cada lado.
pub fn describe_paste_conflicts(paths: &[String], dest_dir: &str) -> Vec<ConflictInfo> {
    let dest = Path::new(dest_dir);
    paths
        .iter()
        .filter_map(|p| {
            let src = Path::new(p);
            let name = src.file_name()?.to_string_lossy().to_string();
            if src.parent() == Some(dest) {
                return None;
            }
            let dst = dest.join(&name);
            let dst_meta = fs::symlink_metadata(&dst).ok()?;
            let src_meta = fs::symlink_metadata(src).ok()?;
            Some(ConflictInfo {
                path: p.clone(),
                name,
                src_is_dir: src_meta.is_dir(),
                src_size: if src_meta.is_dir() { 0 } else { src_meta.len() },
                src_modified: to_unix_ms(src_meta.modified()),
                dst_is_dir: dst_meta.is_dir(),
                dst_size: if dst_meta.is_dir() { 0 } else { dst_meta.len() },
                dst_modified: to_unix_ms(dst_meta.modified()),
            })
        })
        .collect()
}

/// Nombres (no rutas completas) de `paths` que YA existen en `dest_dir` —
/// ver ConflictMode. Se llama en el hilo de GTK, antes de lanzar la
/// operación real en un hilo aparte — son puros `Path::exists`, no hace
/// falta hilo propio para esto.
pub fn find_paste_conflicts(paths: &[String], dest_dir: &str) -> Vec<String> {
    let dest = Path::new(dest_dir);
    paths
        .iter()
        .filter_map(|p| {
            let src = Path::new(p);
            let name = src.file_name()?.to_string_lossy().to_string();
            if src.parent() == Some(dest) {
                return None; // misma carpeta — no es un choque real, ver move_paths
            }
            if taken(&dest.join(&name)) {
                Some(name)
            } else {
                None
            }
        })
        .collect()
}

/// Si `mode` es Overwrite y ya hay algo en `target`, lo manda a la
/// papelera primero (no un borrado permanente — mismo criterio "red de
/// seguridad" que el resto de la app, ver delete_to_trash) para que
/// reemplazar por accidente siga siendo recuperable. Devuelve `true` si
/// mandó algo, para devolverlo si después la copia falla.
fn make_room_if_overwriting(src: &Path, target: &Path, mode: ConflictMode) -> Result<bool, String> {
    if mode != ConflictMode::Overwrite || !taken(target) {
        return Ok(false);
    }
    use std::os::unix::fs::MetadataExt;
    if let (Ok(a), Ok(b)) = (fs::symlink_metadata(src), fs::symlink_metadata(target)) {
        if a.dev() == b.dev() && a.ino() == b.ino() {
            return Err("el origen y el destino son el mismo archivo".to_string());
        }
    }
    // Reemplazar la carpeta que contiene al origen lo mandaba a la papelera antes de leerlo.
    let real = |p: &Path| Some(fs::canonicalize(p.parent()?).ok()?.join(p.file_name()?));
    if let (Some(a), Some(b)) = (real(src), real(target)) {
        if a.starts_with(&b) {
            return Err("lo que se reemplazaría contiene al origen".to_string());
        }
    }
    trash::delete(target).map_err(|e| e.to_string())?;
    Ok(true)
}

/// Devuelve de la papelera lo que se había apartado para reemplazarlo.
fn bring_back(target: &Path) {
    let (Some(name), Some(parent)) = (target.file_name(), target.parent()) else { return };
    let _ = restore_trash_item(name.to_string_lossy().to_string(), parent.to_string_lossy().to_string());
}

/// Una carpeta no puede copiarse ni moverse adentro de sí misma (ni de una subcarpeta suya):
/// copiar seguiría creando copias de la copia hasta llenar el disco. Los enlaces simbólicos no
/// cuentan, porque se copian como enlace y no se entra en ellos.
fn check_not_into_itself(src: &Path, dest_dir: &Path, name: &str) -> Result<(), String> {
    let is_real_dir = fs::symlink_metadata(src).map(|m| m.is_dir()).unwrap_or(false);
    if !is_real_dir {
        return Ok(());
    }
    let (Ok(s), Ok(d)) = (fs::canonicalize(src), fs::canonicalize(dest_dir)) else { return Ok(()) };
    if d.starts_with(&s) {
        return Err(format!("'{name}': una carpeta no se puede copiar ni mover dentro de sí misma"));
    }
    Ok(())
}

/// Pide al sistema que escriba al disco todo lo pendiente del sistema de archivos de `dir`. Si el
/// disco no pudo guardarlo (se desconectó, falló) devuelve el error.
fn flush_filesystem_of(dir: &Path) -> std::io::Result<()> {
    use std::os::unix::io::AsRawFd;
    let f = fs::File::open(dir)?;
    if unsafe { libc::syncfs(f.as_raw_fd()) } != 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(())
}

/// Borra lo que una copia dejó a medias en `target`; `created` dice que lo creamos nosotros.
fn discard_partial(target: &Path, created: bool) {
    if !created {
        return;
    }
    match fs::symlink_metadata(target) {
        Ok(m) if m.is_dir() => {
            let _ = fs::remove_dir_all(target);
        }
        Ok(_) => {
            let _ = fs::remove_file(target);
        }
        Err(_) => {}
    }
}

fn copy_error(verb: &str, name: &str, e: &std::io::Error) -> String {
    if e.kind() == std::io::ErrorKind::Interrupted {
        "Cancelado".to_string()
    } else {
        format!("{verb} '{name}': {e}")
    }
}

/// Dónde va `name` según el modo de conflicto; `None` si hay que dejarlo como está.
fn target_for(dest: &Path, name: &str, is_dir: bool, mode: ConflictMode) -> Option<PathBuf> {
    match mode {
        ConflictMode::AutoRename => Some(unique_dest(dest, name, is_dir)),
        ConflictMode::Overwrite => Some(dest.join(name)),
        ConflictMode::Skip => Some(dest.join(name)).filter(|t| !taken(t)),
    }
}

/// Copia un elemento y devuelve dónde quedó (`None`: se omitió).
fn copy_one(src: &Path, dest: &Path, mode: ConflictMode, prog: &OpProgress) -> Result<Option<PathBuf>, String> {
    let name = src.file_name().ok_or("Nombre inválido")?.to_string_lossy().to_string();
    loop {
        let Some(target) = target_for(dest, &name, src.is_dir(), mode) else { return Ok(None) };
        check_not_into_itself(src, dest, &name)?;
        let replaced = make_room_if_overwriting(src, &target, mode).map_err(|e| format!("Reemplazando '{name}': {e}"))?;
        let mut created = false;
        if let Err(e) = copy_recursive(src, &target, prog, &mut created, &mut Vec::new()) {
            // Otra operación ocupó ese nombre entre elegirlo y crearlo: se elige otro.
            if !created && e.kind() == std::io::ErrorKind::AlreadyExists && mode != ConflictMode::Overwrite {
                continue;
            }
            discard_partial(&target, created);
            if replaced {
                bring_back(&target);
            }
            return Err(copy_error("Copiando", &name, &e));
        }
        return Ok(Some(target));
    }
}

/// Mueve un elemento y devuelve dónde quedó (`None`: no había nada que hacer).
fn move_one(src: &Path, dest: &Path, mode: ConflictMode, prog: Option<&OpProgress>) -> Result<Option<PathBuf>, String> {
    // Soltar un archivo en la MISMA carpeta en la que ya está (pasa
    // fácil arrastrando sin querer, o al soltar sobre la pestaña que
    // ya tenía esa carpeta abierta) no debería hacer nada — antes
    // unique_dest lo veía como un choque de nombre CONSIGO MISMO y lo
    // renombraba a "nombre (copia 1)" — bug real reportado. También por un enlace a esa carpeta.
    let same_dir = |p: &Path| p == dest || matches!((fs::canonicalize(p), fs::canonicalize(dest)), (Ok(a), Ok(b)) if a == b);
    if src.parent().is_some_and(same_dir) {
        return Ok(None);
    }
    let name = src.file_name().ok_or("Nombre inválido")?.to_string_lossy().to_string();
    let dummy = OpProgress::default();
    loop {
        let Some(target) = target_for(dest, &name, src.is_dir(), mode) else { return Ok(None) };
        check_not_into_itself(src, dest, &name)?;
        let replaced = make_room_if_overwriting(src, &target, mode).map_err(|e| format!("Reemplazando '{name}': {e}"))?;
        let old_key = sidecar::canon_key(&src.to_string_lossy());
        let fail = |message: String| {
            if replaced {
                bring_back(&target);
            }
            Err(message)
        };
        match rename_noreplace(src, &target) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists && mode != ConflictMode::Overwrite => continue,
            // Otro disco: copiar y después borrar. Con cualquier otro error (permisos, punto de
            // montaje en uso) no se copia ni se borra nada.
            Err(e) if e.raw_os_error() == Some(libc::EXDEV) => {
                if let Some(p) = prog {
                    p.total.fetch_add(tree_size_bytes(src), std::sync::atomic::Ordering::Relaxed);
                }
                let (mut created, mut copied) = (false, Vec::new());
                let mut done = copy_recursive(src, &target, prog.unwrap_or(&dummy), &mut created, &mut copied);
                if !created && matches!(&done, Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists) && mode != ConflictMode::Overwrite {
                    continue;
                }
                // Que lo copiado esté de verdad en el disco antes de borrar el único otro ejemplar.
                if done.is_ok() {
                    done = flush_filesystem_of(dest);
                }
                if let Err(e) = done {
                    // El origen sigue entero; lo copiado a medias no se deja en el destino.
                    discard_partial(&target, created);
                    return fail(copy_error("Moviendo", &name, &e));
                }
                if !remove_copied(&copied) {
                    return Err(format!("'{name}' se copió, pero en el origen quedó lo que cambió mientras se movía o no se pudo quitar"));
                }
            }
            Err(e) => return fail(format!("Moviendo '{name}': {e}")),
        }
        metadata_migrate::on_path_moved(&old_key, &sidecar::canon_key_path(&target));
        return Ok(Some(target));
    }
}

/// Resultado de una operación sobre varios: lo que sí se hizo (para poder deshacerlo) y el error
/// que la cortó, si lo hubo.
pub type PlanOutcome = (Vec<(String, String)>, Option<String>);

/// Devuelve `current` a `original` (deshacer un movimiento): con su nombre de antes, aunque al
/// moverlo se hubiera numerado, y creando la carpeta si ya no está. Si ese nombre se ocupó
/// mientras tanto, queda numerado. Devuelve dónde quedó.
pub fn move_back(current: &str, original: &str) -> Result<String, String> {
    let (current, original) = (Path::new(current), Path::new(original));
    if !taken(current) {
        let name = current.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        return Err(format!("'{name}' ya no está donde se dejó"));
    }
    let parent = original.parent().ok_or("Ruta inválida")?;
    fs::create_dir_all(parent).map_err(|e| format!("no se pudo recrear la carpeta original: {e}"))?;
    let landed = if current.parent() == Some(parent) { current.to_path_buf() } else { move_one(current, parent, ConflictMode::AutoRename, None)?.unwrap_or_else(|| current.to_path_buf()) };
    if landed != original && !taken(original) {
        let old_key = sidecar::canon_key_path(&landed);
        if rename_noreplace(&landed, original).is_ok() {
            metadata_migrate::on_path_moved(&old_key, &sidecar::canon_key_path(original));
            return Ok(original.to_string_lossy().to_string());
        }
    }
    Ok(landed.to_string_lossy().to_string())
}

pub fn copy_paths(paths: Vec<String>, dest_dir: String, mode: ConflictMode) -> Result<(), String> {
    copy_paths_progress(paths, dest_dir, mode, None)
}

/// Igual que `copy_paths`, pero informa el avance y se puede cancelar.
pub fn copy_paths_progress(paths: Vec<String>, dest_dir: String, mode: ConflictMode, prog: Option<&OpProgress>) -> Result<(), String> {
    copy_paths_plan(paths.into_iter().map(|p| (p, mode)).collect(), dest_dir, prog).map(|_| ())
}

/// Copia con una decisión de conflicto POR ARCHIVO (reemplazar / mantener los dos / omitir).
/// Devuelve (origen, copia creada) de cada archivo copiado, para poder deshacer.
pub fn copy_paths_plan(plan: Vec<(String, ConflictMode)>, dest_dir: String, prog: Option<&OpProgress>) -> Result<Vec<(String, String)>, String> {
    let (done, error) = copy_paths_partial(plan, dest_dir, prog);
    error.map_or(Ok(done), Err)
}

/// Como `copy_paths_plan`, sin perder lo que ya se había copiado cuando algo falla o se cancela.
pub fn copy_paths_partial(plan: Vec<(String, ConflictMode)>, dest_dir: String, prog: Option<&OpProgress>) -> PlanOutcome {
    let dest = PathBuf::from(&dest_dir);
    let mut copied = Vec::with_capacity(plan.len());
    if let Some(p) = prog {
        let total: u64 = plan.iter().map(|(x, _)| tree_size_bytes(Path::new(x))).sum();
        p.total.store(total, std::sync::atomic::Ordering::Relaxed);
    }
    let dummy = OpProgress::default();
    for (path, mode) in plan {
        match copy_one(Path::new(&path), &dest, mode, prog.unwrap_or(&dummy)) {
            Ok(Some(target)) => copied.push((path, target.to_string_lossy().to_string())),
            Ok(None) => {}
            Err(e) => return (copied, Some(e)),
        }
    }
    (copied, None)
}

/// Devuelve (ruta original, dónde terminó quedando cada uno) — pedido
/// real: "no hay ningún mecanismo de undo". El destino REAL puede
/// diferir de "carpeta + mismo nombre" si `mode` es AutoRename y hubo
/// que resolver un choque (unique_dest elige el próximo número libre),
/// así que quien llame necesita que ESTA función le diga qué pasó de
/// verdad en vez de adivinarlo — deshacer un movimiento tiene que saber
/// el nombre EXACTO que terminó quedando.
pub fn move_paths(paths: Vec<String>, dest_dir: String, mode: ConflictMode) -> Result<Vec<(String, String)>, String> {
    move_paths_progress(paths, dest_dir, mode, None)
}

/// Igual que `move_paths`, con avance/cancelación (solo se nota cuando hay
/// que copiar+borrar entre discos distintos; un rename es instantáneo).
pub fn move_paths_progress(paths: Vec<String>, dest_dir: String, mode: ConflictMode, prog: Option<&OpProgress>) -> Result<Vec<(String, String)>, String> {
    move_paths_plan(paths.into_iter().map(|p| (p, mode)).collect(), dest_dir, prog)
}

/// Mueve con una decisión de conflicto POR ARCHIVO (ver `copy_paths_plan`).
pub fn move_paths_plan(plan: Vec<(String, ConflictMode)>, dest_dir: String, prog: Option<&OpProgress>) -> Result<Vec<(String, String)>, String> {
    let (done, error) = move_paths_partial(plan, dest_dir, prog);
    error.map_or(Ok(done), Err)
}

/// Como `move_paths_plan`, sin perder lo que ya se había movido cuando algo falla o se cancela.
pub fn move_paths_partial(plan: Vec<(String, ConflictMode)>, dest_dir: String, prog: Option<&OpProgress>) -> PlanOutcome {
    let dest = PathBuf::from(&dest_dir);
    let mut moved = Vec::with_capacity(plan.len());
    for (path, mode) in plan {
        match move_one(Path::new(&path), &dest, mode, prog) {
            Ok(Some(target)) => moved.push((path, target.to_string_lossy().to_string())),
            Ok(None) => {}
            Err(e) => return (moved, Some(e)),
        }
    }
    (moved, None)
}

/// ¿Es una carpeta CON algo adentro? — usado para decidir si eliminar
/// pide confirmación (ver AppMsg::DeleteSelected en main.rs: "no hace
/// falta que pida confirmación para eliminar todos los archivos, solo
/// carpetas con archivos adentro"). `false` para un archivo suelto o una
/// carpeta vacía — ninguno de los dos pierde nada al mandarse a la
/// papelera sin preguntar. No hace falta mirar más de una entrada, un
/// `next()` sobre el iterador alcanza (no hace falta contar CUÁNTAS
/// entradas tiene, solo si tiene AL MENOS una).
pub fn dir_has_contents(path: &str) -> bool {
    fs::read_dir(path).ok().and_then(|mut d| d.next()).is_some()
}

/// ¿Hay algún ARCHIVO (no solo subcarpetas vacías) dentro de `path`, a
/// cualquier profundidad? Una carpeta que solo contiene carpetas vacías no
/// pierde nada al mandarse a la papelera, así que no hace falta confirmar.
/// Corta en el primer archivo que encuentra; tope de visitas para no
/// recorrer un árbol enorme solo para decidir si preguntar.
pub fn dir_has_files(path: &str) -> bool {
    let mut stack = vec![PathBuf::from(path)];
    let mut visited = 0usize;
    while let Some(dir) = stack.pop() {
        let Ok(rd) = fs::read_dir(&dir) else { continue };
        for entry in rd.flatten() {
            visited += 1;
            if visited > 5000 {
                return true; // árbol enorme: ante la duda, preguntar
            }
            match entry.file_type() {
                Ok(ft) if ft.is_dir() => stack.push(entry.path()),
                _ => return true,
            }
        }
    }
    false
}

pub fn delete_to_trash(paths: Vec<String>) -> Result<(), String> {
    trash::delete_all(&paths).map_err(|e| e.to_string())
}

/// true si el error de `delete_to_trash` significa "este lugar no tiene
/// papelera" (carpetas de red, MTP, kio-fuse, algunos USB): ahí la crate
/// `trash` busca un `.Trash-UID` en la raíz del montaje y falla con
/// InvalidInput / permisos. No es un error del archivo: es del lugar.
pub fn trash_unsupported_error(e: &str) -> bool {
    e.contains("InvalidInput") || e.contains("FileSystem {") || e.contains("CouldNotAccess") || e.contains("Argumento inv")
}

/// Una carpeta que se ve vacía (sin los ocultos a la vista) pero no lo está.
pub fn only_hidden_inside(path: &str) -> bool {
    let Ok(entries) = std::fs::read_dir(path) else { return false };
    let mut any = false;
    for entry in entries.flatten() {
        if !entry.file_name().to_string_lossy().starts_with('.') {
            return false;
        }
        any = true;
    }
    any
}

/// true si todo lo pedido son carpetas vacías: borrarlas no pierde nada.
pub fn only_empty_dirs(paths: &[String]) -> bool {
    !paths.is_empty()
        && paths.iter().all(|p| {
            std::fs::symlink_metadata(p).is_ok_and(|m| m.is_dir()) && fs::read_dir(p).is_ok_and(|mut d| d.next().is_none())
        })
}

/// Borra carpetas vacías. A diferencia de `delete_permanently`, si alguna recibió algo entre la
/// comprobación y el borrado falla en vez de llevarse el contenido.
pub fn remove_empty_dirs(paths: Vec<String>) -> Result<(), String> {
    let mut first_error = None;
    for p in paths {
        if let Err(e) = fs::remove_dir(&p) {
            first_error.get_or_insert(format!("{p}: {e}"));
        }
    }
    first_error.map_or(Ok(()), Err)
}

/// Borrado DEFINITIVO (sin papelera). Solo se llama después de que el usuario
/// confirmó explícitamente, cuando el lugar no admite papelera.
pub fn delete_permanently(paths: Vec<String>) -> Result<(), String> {
    let mut first_error = None;
    for p in paths {
        let path = std::path::Path::new(&p);
        let r = match fs::symlink_metadata(path) {
            // Ya no está (lo quitó otra ventana u otro programa): es lo que se pedía.
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => Err(e),
            Ok(meta) if meta.is_dir() => fs::remove_dir_all(path),
            Ok(_) => fs::remove_file(path),
        };
        if let Err(e) = r {
            first_error.get_or_insert(format!("{p}: {e}"));
        }
    }
    first_error.map_or(Ok(()), Err)
}

/// "La papelera vista a través de KDE": el widget de papelera del escritorio
/// abre `trash:/`, que KIO expone como una carpeta FUSE falsa
/// (`/run/user/UID/kio-fuse-XXXX/trash`). Es la MISMA papelera real
/// (`~/.local/share/Trash`), pero sin archivos de verdad: ahí no se puede borrar
/// ni restaurar. Estas rutas (y las URL `trash:`) se redirigen a la vista Papelera, igual que la
/// carpeta `.Trash-UID` que cada disco tiene para la papelera: es la misma, vista por dentro.
pub fn is_trash_location(p: &str) -> bool {
    let p = p.trim();
    if p.starts_with("trash:") {
        return true;
    }
    // SAFETY: getuid no falla ni toca memoria.
    let own = format!("/.Trash-{}", unsafe { libc::getuid() });
    if p.trim_end_matches('/').ends_with(&own) {
        return true;
    }
    let Some(rest) = p.strip_prefix("/run/user/") else { return false };
    let mut parts = rest.split('/');
    let (_uid, fuse, sub) = (parts.next(), parts.next(), parts.next());
    fuse.is_some_and(|f| f.starts_with("kio-fuse-")) && sub == Some("trash")
}

/// Convierte lo que llega como argumento (ruta, `file:///...`, `trash:/`) en
/// la ruta que entiende la app: "Papelera" para la papelera, ruta normal si no.
/// ¿Es una dirección de un lugar remoto que hay que montar antes (smb://, sftp://, admin:///...)?
pub fn is_remote_uri(arg: &str) -> bool {
    arg.split_once("://").is_some_and(|(scheme, _)| matches!(scheme, "smb" | "sftp" | "ssh" | "ftp" | "ftps" | "dav" | "davs" | "nfs" | "mtp" | "afp" | "admin" | "gphoto2" | "google-drive" | "onedrive"))
}

pub fn normalize_location(arg: &str) -> String {
    if is_trash_location(arg) {
        return "Papelera".to_string();
    }
    if let Some(rest) = arg.strip_prefix("file://") {
        let rest = rest.strip_prefix("localhost").unwrap_or(rest);
        let bytes = rest.as_bytes();
        let mut out = Vec::with_capacity(bytes.len());
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] == b'%' && i + 2 < bytes.len() {
                if let (Some(h), Some(l)) = ((bytes[i + 1] as char).to_digit(16), (bytes[i + 2] as char).to_digit(16)) {
                    out.push((h * 16 + l) as u8);
                    i += 3;
                    continue;
                }
            }
            out.push(bytes[i]);
            i += 1;
        }
        return String::from_utf8_lossy(&out).to_string();
    }
    arg.to_string()
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct TrashEntry {
    /// La ficha del elemento en la papelera: lo único que distingue dos versiones del mismo archivo.
    pub id: String,
    pub name: String,
    pub original_path: String,
    pub deleted_at: i64,
    // Columnas de la vista de papelera (Modificado/Tipo/Tamaño, mismo
    // criterio que las pestañas normales) — el tamaño sale de la misma
    // metadata que ya se leía para saber si es carpeta.
    pub size: u64,
    pub is_dir: bool,
    // Pedido real: "en la papelera de reciclaje, todavía quiero ver los
    // íconos de cada archivo, no ese ícono de papelera" — antes trash_row
    // pintaba SIEMPRE "user-trash" para todo, sin mirar de qué archivo se
    // trataba. None si no se pudo resolver nada (fallback genérico en la
    // UI, igual que antes).
    pub icon_path: Option<String>,
}

/// Cuántos elementos hay en las papeleras, sin leer nada más de cada uno.
pub fn trash_count() -> usize {
    trash::os_limited::list().map(|v| v.len()).unwrap_or(0)
}

pub fn list_trash() -> Result<Vec<TrashEntry>, String> {
    let mut items = trash::os_limited::list().map_err(|e| e.to_string())?;
    // Lo borrado más recientemente arriba.
    items.sort_by_key(|i| std::cmp::Reverse(i.time_deleted));
    Ok(items
        .into_iter()
        .map(|it| {
            // TrashItemSize::Entries(_) = carpeta, Bytes(_) = archivo —
            // el único indicio de "es carpeta" que da esta librería para
            // un ítem YA en la papelera (no queda el archivo real en su
            // ubicación original para poder hacerle stat directo). Si la
            // llamada falla (ítem corrupto/ya no está) se asume archivo,
            // que es el caso común. La misma metadata da el TAMAÑO.
            let meta = trash::os_limited::metadata(&it).ok();
            let (is_dir, size) = match meta.map(|m| m.size) {
                Some(trash::TrashItemSize::Entries(n)) => (true, n as u64),
                Some(trash::TrashItemSize::Bytes(n)) => (false, n),
                None => (false, 0),
            };
            let name = it.name.to_string_lossy().to_string();
            let id = it.id.to_string_lossy().to_string();
            let icon_path = if is_dir {
                crate::icon_resolve::resolve("folder", 128)
            } else {
                let mime = mime_guess::from_path(&name).first_or_octet_stream().to_string();
                let icon_name = crate::icon_resolve::icon_name_for_mime(&mime);
                crate::icon_resolve::resolve(&icon_name, 128)
            }
            // Último fallback — un tema de íconos instalado de verdad
            // siempre tiene "text-x-generic", así que esto en la práctica
            // nunca deja icon_path en None.
            .or_else(|| crate::icon_resolve::resolve("text-x-generic", 128));
            TrashEntry {
                id,
                name,
                original_path: it.original_parent.to_string_lossy().to_string(),
                deleted_at: it.time_deleted,
                size,
                is_dir,
                icon_path,
            }
        })
        .collect())
}

/// Carpetas de papelera existentes: la de la carpeta personal y la de cada disco montado
/// (`.Trash-UID` o `.Trash/UID`, spec freedesktop).
fn trash_roots() -> Vec<std::path::PathBuf> {
    let mut roots = Vec::new();
    let data = std::env::var_os("XDG_DATA_HOME").filter(|v| !v.is_empty()).map(std::path::PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".local/share")));
    if let Some(d) = data {
        roots.push(d.join("Trash"));
    }
    let uid = std::fs::metadata("/proc/self").map(|m| std::os::unix::fs::MetadataExt::uid(&m)).unwrap_or(1000);
    if let Ok(mounts) = std::fs::read_to_string("/proc/mounts") {
        for line in mounts.lines() {
            let Some(mp) = line.split_whitespace().nth(1) else { continue };
            if mp.starts_with("/proc") || mp.starts_with("/sys") || mp.starts_with("/dev") || mp.starts_with("/run") {
                continue;
            }
            let mp = mp.replace("\\040", " ");
            for t in [format!("{mp}/.Trash-{uid}"), format!("{mp}/.Trash/{uid}")] {
                let t = std::path::PathBuf::from(t);
                if t.join("files").is_dir() {
                    roots.push(t);
                }
            }
        }
    }
    roots.dedup();
    roots
}

/// Decodifica el %XX de los nombres de `directorysizes`.
fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

/// Quita de `directorysizes` (cache de tamaños de carpetas de la papelera) las líneas de
/// carpetas que ya no están en `files/`. La biblioteca de papelera borra los archivos pero no
/// ese cache, y otras herramientas (widgets de escritorio, el propio Dolphin) lo suman y
/// muestran gigas de una papelera que ya está vacía. Devuelve cuántas líneas quitó.
pub fn prune_trash_directorysizes() -> usize {
    let mut removed = 0;
    for root in trash_roots() {
        let path = root.join("directorysizes");
        let Ok(text) = std::fs::read_to_string(&path) else { continue };
        let files = root.join("files");
        let mut keep = Vec::new();
        for line in text.lines() {
            let mut parts = line.splitn(3, ' ');
            let (_, _, name) = (parts.next(), parts.next(), parts.next());
            let Some(name) = name else { continue };
            if files.join(percent_decode(name)).symlink_metadata().is_ok() {
                keep.push(line);
            } else {
                removed += 1;
            }
        }
        if keep.len() != text.lines().count() {
            let tmp = root.join("directorysizes.tmp");
            let body = if keep.is_empty() { String::new() } else { keep.join("\n") + "\n" };
            if std::fs::write(&tmp, body).is_ok() && std::fs::rename(&tmp, &path).is_err() {
                let _ = std::fs::remove_file(&tmp);
            }
        }
    }
    removed
}

/// De los elementos de la papelera con ese nombre y carpeta, la ficha del borrado más reciente.
fn newest_match<'a>(items: &'a [trash::TrashItem], name: &str, parent: &str) -> Option<&'a trash::TrashItem> {
    items.iter().filter(|it| it.name.to_string_lossy() == name && it.original_parent.to_string_lossy() == parent).max_by_key(|it| it.time_deleted)
}

/// Fichas de lo que se acaba de mandar a la papelera desde esas rutas (para poder devolver justo eso).
pub fn trashed_ids(paths: &[String]) -> Vec<String> {
    let Ok(items) = trash::os_limited::list() else { return Vec::new() };
    paths
        .iter()
        .filter_map(|p| {
            let p = Path::new(p);
            newest_match(&items, &p.file_name()?.to_string_lossy(), &p.parent()?.to_string_lossy()).map(|it| it.id.to_string_lossy().to_string())
        })
        .collect()
}

fn restore(item: trash::TrashItem) -> Result<bool, String> {
    let parent = item.original_parent.clone();
    let recreated = !parent.is_dir();
    if recreated {
        std::fs::create_dir_all(&parent).map_err(|e| format!("no se pudo recrear la carpeta original: {e}"))?;
    }
    trash::os_limited::restore_all([item]).map_err(|e| match e {
        trash::Error::RestoreCollision { path, .. } | trash::Error::RestoreTwins { path, .. } => {
            format!("Ya existe '{}' en la carpeta original", path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default())
        }
        other => format!("{other:?}"),
    })?;
    prune_trash_directorysizes();
    Ok(recreated)
}

/// Restaura lo último que se borró con ese nombre desde esa carpeta (deshacer). Si la carpeta ya no
/// existe, la vuelve a crear y devuelve `true`.
pub fn restore_trash_item(name: String, original_path: String) -> Result<bool, String> {
    let items = trash::os_limited::list().map_err(|e| e.to_string())?;
    let item = newest_match(&items, &name, &original_path).cloned().ok_or("No se encontró el ítem en la papelera")?;
    restore(item)
}

/// Restaura exactamente ese elemento de la papelera (la vista Papelera).
pub fn restore_trash_entry(id: &str) -> Result<bool, String> {
    let items = trash::os_limited::list().map_err(|e| e.to_string())?;
    let item = items.into_iter().find(|it| it.id.to_string_lossy() == id).ok_or("No se encontró el ítem en la papelera")?;
    restore(item)
}

/// Borra para siempre lo que lleva en la papelera más de `days` días. Devuelve cuántos
/// ítems se eliminaron.
pub fn purge_trash_older_than(days: u32) -> Result<usize, String> {
    if days == 0 {
        return Ok(0);
    }
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    let limit = now - i64::from(days) * 86_400;
    let old: Vec<_> = trash::os_limited::list().map_err(|e| e.to_string())?.into_iter().filter(|it| it.time_deleted < limit).collect();
    let n = old.len();
    if n > 0 {
        trash::os_limited::purge_all(old).map_err(purge_error)?;
        prune_trash_directorysizes();
    }
    Ok(n)
}

/// El fallo al borrar de la papelera en una frase (qué archivo y por qué); se muestra tal cual.
fn purge_error(e: trash::Error) -> String {
    match e {
        trash::Error::FileSystem { path, source } => format!("{}: {source}", path.display()),
        other => other.to_string(),
    }
}

/// "Vaciar papelera" — pedido real (revisión a fondo): no existía ninguna
/// forma de borrar TODO lo que hay en la papelera de una, había que
/// restaurar y volver a borrar uno por uno, o purgarlo desde otro
/// explorador. purge_all sobre TODOS los ítems listados en este momento —
/// mismo mecanismo real (XDG trash spec) que usa cualquier otro
/// explorador, no un borrado manual de archivos a mano.
/// "Eliminar para siempre" un subconjunto puntual de la papelera — pedido
/// real (revisión de comodidad): "la papelera no tiene selección múltiple
/// ni borrado permanente por ítem", solo "Restaurar" (uno a la vez) o
/// "Vaciar papelera" (todo) existían antes. Mismo mecanismo
/// (`trash::os_limited`) que `restore_trash_entry`/`empty_trash`, filtrando
/// por la ficha de cada uno (con nombre y carpeta se borraban también las otras versiones) en vez de la papelera
/// entera — `purge_all` no es "vaciar TODA la papelera", es "purgar TODOS
/// los ítems de esta lista", da igual si la lista es parcial.
pub fn delete_trash_items_forever(ids: Vec<String>) -> Result<(), String> {
    let all = trash::os_limited::list().map_err(|e| e.to_string())?;
    let matches: Vec<_> = all
        .into_iter()
        .filter(|it| ids.iter().any(|id| it.id.to_string_lossy() == *id))
        .collect();
    if matches.is_empty() {
        return Err("No se encontraron los ítems en la papelera".into());
    }
    let r = trash::os_limited::purge_all(matches).map_err(purge_error);
    prune_trash_directorysizes();
    r
}

pub fn empty_trash() -> Result<(), String> {
    let items = trash::os_limited::list().map_err(|e| e.to_string())?;
    let mut r = if items.is_empty() { Ok(()) } else { trash::os_limited::purge_all(items).map_err(purge_error) };
    // Archivos sueltos sin ficha: no se listan pero ocupan espacio dentro de la papelera.
    for root in trash_roots() {
        for orphan in orphans_in(&root) {
            // Sin seguir enlaces: de un enlace se borra el enlace, nunca su destino.
            let done = match fs::symlink_metadata(&orphan) {
                Ok(m) if m.is_dir() => fs::remove_dir_all(&orphan),
                Ok(_) => fs::remove_file(&orphan),
                Err(_) => continue,
            };
            if let (Err(e), true) = (done, r.is_ok()) {
                r = Err(format!("{}: {e}", orphan.display()));
            }
        }
    }
    prune_trash_directorysizes();
    r
}

/// Archivos que están en `files/` de una papelera sin su ficha en `info/` (quedan así cuando otro
/// programa o un corte interrumpe un borrado). Si `info/` no se puede leer no se informa ninguno:
/// si no, todo el contenido parecería suelto.
fn orphans_in(root: &std::path::Path) -> Vec<std::path::PathBuf> {
    if fs::read_dir(root.join("info")).is_err() {
        return Vec::new();
    }
    let Ok(entries) = fs::read_dir(root.join("files")) else { return Vec::new() };
    entries
        .flatten()
        .filter(|e| {
            let mut info = e.file_name();
            info.push(".trashinfo");
            // Solo cuenta como suelto si la ficha seguro no existe (un error de lectura no basta).
            matches!(fs::symlink_metadata(root.join("info").join(info)), Err(err) if err.kind() == std::io::ErrorKind::NotFound)
        })
        .map(|e| e.path())
        .collect()
}

/// Cuántos archivos sueltos (sin ficha) hay entre todas las papeleras.
pub fn trash_orphan_count() -> usize {
    trash_roots().iter().map(|r| orphans_in(r).len()).sum()
}

/// true para extensiones que son inequívocamente "para correr", no "para
/// abrir con algo" — .sh queda AFUERA a propósito (mucha gente espera que
/// un doble clic en un .sh lo abra en un editor de texto, no que lo
/// ejecute solo).
fn is_directly_launchable_binary(path: &std::path::Path) -> bool {
    path.is_file() && matches!(
        path.extension().and_then(|e| e.to_str()).map(|e| e.to_lowercase()).as_deref(),
        Some("appimage") | Some("exe") | Some("bin") | Some("run")
    )
}

/// true si los primeros bytes del archivo son ELF (0x7F "ELF") o un
/// shebang ("#!") — un ejecutable REAL sin importar la extensión: binarios
/// compilados sin nombre terminado en .bin/.run, scripts con shebang, etc.
/// Los .sh quedan afuera por política (ver is_directly_launchable_binary).
fn has_executable_magic(path: &std::path::Path) -> bool {
    use std::io::Read;
    // Solo archivos normales: abrir un FIFO para leer se queda esperando para siempre.
    if !std::fs::metadata(path).map(|m| m.is_file()).unwrap_or(false) {
        return false;
    }
    let Ok(mut f) = std::fs::File::open(path) else { return false };
    let mut buf = [0u8; 4];
    if f.read_exact(&mut buf).is_err() {
        return false;
    }
    buf == [0x7f, b'E', b'L', b'F'] || buf[..2] == *b"#!"
}

// Pedido real: "al intentar abrir ciertos archivos (como .AppImage), da
// un error diciendo 'por motivos de seguridad, el lanzamiento de
// ejecutables no se permite en este contexto', cuando en Dolphin sí me
// deja pidiendo permisos". `open::that` (usado para TODO archivo, ver
// más abajo) shellea al abridor de URIs por defecto del sistema — bajo
// Wayland/KDE eso pasa por el portal xdg-desktop-portal, que rechaza a
// propósito ejecutar binarios arbitrarios por esa vía genérica (una
// política de seguridad real del portal, no un bug de esta app).
// Dolphin no pasa por ahí para esto: ejecuta el archivo DIRECTO (con un
// diálogo de permiso antes). Acá se hace lo mismo — Command::spawn
// directo, sin pasar por el portal — para las extensiones que son
// inequívocamente ejecutables Y (vuelta 2026-09-26: mismo reporte con
// binarios SIN extensión obvia) para cualquier archivo cuyo CONTENIDO sea
// ELF o shebang — un binario compilado sin extensión va a caer al portal
// y rechazado si no se mira el contenido. Los .sh siguen abriendo en el
// editor de siempre (política declarada arriba, no se cambia de
// contrabanda).

/// Lanza un proceso y NO espera su resultado — pero lo reapado de verdad:
/// un hilo mínimo hace `wait()` del hijo. Reemplaza al SIGCHLD/SIG_IGN
/// global (REMVIDO de main()): con SIG_IGN el kernel reapeaba los hijos
/// al instante, y TODA llamada que espera el resultado de un proceso
/// (Command::output — 7z, el abridor de archivos...) fallaba con
/// "No hay ningún proceso hijo (os error 10)" / ECHILD — de ahí que no
/// se pudieran extraer .deb ni abrir .tar.xz adentro de comprimidos.
pub fn spawn_detached(mut cmd: std::process::Command) -> Result<(), String> {
    let mut child = cmd.spawn().map_err(|e| e.to_string())?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

/// ¿Se puede crear, renombrar y borrar adentro de esta carpeta? Lo que no es una carpeta real
/// (el interior de un comprimido, una vista de etiqueta) cuenta como que sí.
pub fn dir_writable(path: &str) -> bool {
    if !Path::new(path).is_dir() {
        return true;
    }
    let Ok(c) = std::ffi::CString::new(path) else { return true };
    unsafe { libc::access(c.as_ptr(), libc::W_OK) == 0 }
}

pub fn open_path(path: String) -> Result<(), String> {
    let p = std::path::Path::new(&path);
    let is_shell = p
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.eq_ignore_ascii_case("sh"))
        .unwrap_or(false);
    let launchable = is_directly_launchable_binary(p) || (!is_shell && has_executable_magic(p));
    if launchable {
        // La mayoría de los .AppImage descargados NO traen el bit
        // ejecutable puesto — sin él, ni esto ni Dolphin podrían
        // correrlo. Mismo criterio que Dolphin/Nautilus (asumen que si
        // el usuario pidió "abrir" un .AppImage, quiere correrlo).
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if let Ok(meta) = std::fs::metadata(p) {
                let mut perms = meta.permissions();
                if perms.mode() & 0o111 == 0 {
                    perms.set_mode(perms.mode() | 0o111);
                    let _ = std::fs::set_permissions(p, perms);
                }
            }
        }
        return spawn_detached(std::process::Command::new(p));
    }
    // xdg-open DIRECTO (spawn sin esperar resultado) — pedido real:
    // "abrir un archivo lo abre 3 veces". `open::that` prueba VARIOS
    // abridores en fila (xdg-open, gio, kde-open...) y considera "fallado"
    // cualquier abridor que salga con código != 0 — algunos abren BIEN y
    // salen con error, así que el archivo se lanzaba 2-3 veces seguidas.
    // Un solo abridor, un solo spawn, cero repeticiones.
    spawn_detached({
        let mut c = std::process::Command::new("xdg-open");
        c.arg(&path);
        c
    })
}

// Tope de tamaño para mirar el CONTENIDO de un archivo durante la búsqueda
// por contenido — un log de varios GB no se lee entero solo para buscar una
// palabra, se lo salta en silencio (el usuario ya lo ve por nombre si
// coincide, esto es solo la parte extra).
const CONTENT_SEARCH_MAX_BYTES: u64 = 2 * 1024 * 1024;

/// true si el archivo es texto legible y contiene `needle_lower` (ya en
/// minúsculas). Cualquier archivo binario, ilegible o más grande que el
/// tope de arriba se descarta sin error — es una búsqueda "best effort".
/// Búsqueda case-insensitive A NIVEL DE BYTES (con to_uppercase byte a
/// byte para ASCII y pasando de largo los no-ASCII): la versión anterior
/// hacía `String::from_utf8` + `to_lowercase()` = dos allocaciones del
/// archivo entero POR ARCHIVO buscado; y los bytes >= 0x80 (UTF-8
/// multi-byte, Latin-1) matchean en minúscula sin desarmar el encoding.
fn file_contains_text(path: &std::path::Path, needle_lower: &str) -> bool {
    let Ok(meta) = fs::metadata(path) else { return false };
    if meta.len() == 0 || meta.len() > CONTENT_SEARCH_MAX_BYTES {
        return false;
    }
    let Ok(bytes) = fs::read(path) else { return false };
    // Corte simple de "¿esto es binario?": un byte nulo en el arranque
    // (los formatos de texto de verdad nunca lo tienen) descarta el archivo
    // sin gastar tiempo buscando en un binario entero.
    let probe = &bytes[..bytes.len().min(512)];
    if probe.contains(&0u8) {
        return false;
    }
    // needle ya viene en minúscula (search_dir) — una sola pasada de bytes.
    let needle = needle_lower.as_bytes();
    if needle.is_empty() || bytes.len() < needle.len() {
        return false;
    }
    for i in 0..=(bytes.len() - needle.len()) {
        let window = &bytes[i..i + needle.len()];
        let matches = window.iter().zip(needle.iter()).all(|(b, n)| {
            b == n || b.to_ascii_lowercase() == *n
        });
        if matches {
            return true;
        }
    }
    false
}

// Si la búsqueda arranca desde la raíz de verdad ("/" — "buscar en todo
// el equipo"), estos son pseudo-filesystems, no datos reales: /proc en
// particular tiene "archivos" virtuales de tamaño reportado infinito que
// colgarían la búsqueda si se intentara leer su contenido o simplemente
// tardarían una eternidad en recorrerse sin encontrar nada útil.
const SEARCH_SKIP_FROM_ROOT: &[&str] = &["proc", "sys", "dev", "run"];

// Tope de COINCIDENCIAS (no de entradas recorridas) — antes el tope era de
// entradas visitadas, así que una búsqueda recursiva en un árbol grande se
// cortaba aunque casi nada coincidiera ("Búsqueda cortada" con 3 resultados).
// Ahora recorre todo (se puede cancelar en cualquier momento) y solo corta
// cuando ya hay más resultados de los que tiene sentido mostrar.
const SEARCH_RESULT_LIMIT: usize = 3000;

/// Minúsculas y sin acentos comunes del español/portugués/francés, para que
/// "camion" encuentre "Camión" y "ano" no se confunda con "año" al revés
/// (los dos lados pasan por la misma función).
pub fn fold_search(s: &str) -> String {
    s.chars()
        .flat_map(|c| c.to_lowercase())
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ä' | 'ã' | 'å' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'ö' | 'õ' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ñ' => 'n',
            'ç' => 'c',
            other => other,
        })
        .collect()
}

/// Coincidencia simple con comodines `*` (cualquier cosa) y `?` (un carácter).
fn glob_match(pat: &[char], text: &[char]) -> bool {
    let (mut p, mut t) = (0, 0);
    let (mut star, mut mark) = (None, 0);
    while t < text.len() {
        if p < pat.len() && (pat[p] == '?' || pat[p] == text[t]) {
            p += 1;
            t += 1;
        } else if p < pat.len() && pat[p] == '*' {
            star = Some(p);
            mark = t;
            p += 1;
        } else if let Some(sp) = star {
            p = sp + 1;
            mark += 1;
            t = mark;
        } else {
            return false;
        }
    }
    while p < pat.len() && pat[p] == '*' {
        p += 1;
    }
    p == pat.len()
}

enum SearchTerm {
    Substr(String),
    Glob(Vec<char>),
}

/// Varias palabras = TODAS tienen que estar en el nombre (en cualquier
/// orden); una palabra con `*` o `?` se trata como patrón.
fn parse_search_terms(query: &str) -> Vec<SearchTerm> {
    fold_search(query)
        .split_whitespace()
        .map(|w| {
            if w.contains('*') || w.contains('?') {
                SearchTerm::Glob(format!("*{w}*").chars().collect())
            } else {
                SearchTerm::Substr(w.to_string())
            }
        })
        .collect()
}

/// ¿El nombre cumple el patrón? Mismas reglas que la búsqueda: sin mayúsculas
/// ni acentos, varias palabras (todas), comodines `*` y `?`. Para "Seleccionar
/// por patrón".
pub fn matches_pattern(pattern: &str, name: &str) -> bool {
    let terms = parse_search_terms(pattern);
    !terms.is_empty() && name_matches(&terms, &fold_search(name), &mut None)
}

fn name_matches(terms: &[SearchTerm], folded_name: &str, name_chars: &mut Option<Vec<char>>) -> bool {
    terms.iter().all(|t| match t {
        SearchTerm::Substr(w) => folded_name.contains(w.as_str()),
        SearchTerm::Glob(p) => {
            let chars = name_chars.get_or_insert_with(|| folded_name.chars().collect());
            glob_match(p, chars)
        }
    })
}

/// Opciones de la búsqueda por nombre.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SearchOpts {
    /// Distinguir mayúsculas y acentos.
    pub case_sensitive: bool,
    /// El texto es una expresión regular (sobre el nombre).
    pub regex: bool,
}

enum NameMatcher {
    Terms(Vec<SearchTerm>, bool),
    Regex(regex::Regex),
}

impl NameMatcher {
    fn new(query: &str, opts: SearchOpts) -> Result<Option<NameMatcher>, String> {
        if query.trim().is_empty() {
            return Ok(None);
        }
        if opts.regex {
            let re = regex::RegexBuilder::new(query.trim()).case_insensitive(!opts.case_sensitive).build().map_err(|e| format!("Expresión regular no válida: {e}"))?;
            return Ok(Some(NameMatcher::Regex(re)));
        }
        let terms: Vec<SearchTerm> = if opts.case_sensitive {
            query
                .split_whitespace()
                .map(|w| if w.contains('*') || w.contains('?') { SearchTerm::Glob(format!("*{w}*").chars().collect()) } else { SearchTerm::Substr(w.to_string()) })
                .collect()
        } else {
            parse_search_terms(query)
        };
        Ok(Some(NameMatcher::Terms(terms, opts.case_sensitive)))
    }

    fn matches(&self, name: &str) -> bool {
        match self {
            NameMatcher::Regex(re) => re.is_match(name),
            NameMatcher::Terms(t, true) => name_matches(t, name, &mut None),
            NameMatcher::Terms(t, false) => name_matches(t, &fold_search(name), &mut None),
        }
    }
}

/// Deja solo lo que coincide por nombre. Para las listas que no salen de recorrer una carpeta
/// (una etiqueta, el interior de un comprimido), con las mismas reglas que la búsqueda.
pub fn filter_by_name(mut list: Vec<EntryMeta>, query: &str, opts: SearchOpts) -> Result<Vec<EntryMeta>, String> {
    if let Some(matcher) = NameMatcher::new(query, opts)? {
        list.retain(|e| matcher.matches(&e.name));
    }
    Ok(list)
}

/// Búsqueda por nombre (y opcionalmente por contenido) que entrega los
/// resultados EN TANDAS a medida que los encuentra y se puede cancelar
/// (`is_cancelled`) apenas el usuario escribe otra cosa o navega. Devuelve
/// `true` si se cortó por tener más resultados de los que se muestran.
#[allow(clippy::too_many_arguments)]
pub fn search_dir_progressive(
    root: String,
    query: String,
    recursive: bool,
    search_content: bool,
    include_hidden: bool,
    opts: SearchOpts,
    is_cancelled: impl Fn() -> bool + Sync + Send,
    mut on_batch: impl FnMut(Vec<EntryMeta>),
) -> Result<bool, String> {
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    if !Path::new(&root).is_dir() {
        return Err("esa carpeta no existe".to_string());
    }
    let hidden_set = crate::hidden::hidden_set();
    let dirs = crate::user_dirs::get_user_dirs();
    let Some(terms) = NameMatcher::new(&query, opts)? else { return Ok(false) };
    // En modo regex la búsqueda en contenido se apaga (la frase no es literal).
    let search_content = search_content && !opts.regex;
    // Para la búsqueda en contenido se usa la frase completa en minúscula.
    let content_needle = query.trim().to_lowercase();
    let builder = search_walker(&root, recursive, include_hidden);

    // Los hilos del recorrido buscan y arman cada EntryMeta; los resultados
    // llegan por un canal y se entregan en tandas desde ESTE hilo (on_batch
    // no es Send). Se corta al llegar al tope de resultados o al cancelar.
    let (tx, rx) = std::sync::mpsc::channel::<EntryMeta>();
    let found = AtomicUsize::new(0);
    let truncated = AtomicBool::new(false);
    let stop = AtomicBool::new(false);
    let root_path = Path::new(&root).to_path_buf();
    const BATCH: usize = 40;

    let (terms_r, needle_r, hidden_r, dirs_r, found_r, trunc_r, stop_r, cancel_r, root_r) =
        (&terms, &content_needle, &hidden_set, &dirs, &found, &truncated, &stop, &is_cancelled, &root_path);
    std::thread::scope(|scope| {
        scope.spawn(move || {
            let walker = builder.build_parallel();
            walker.run(|| {
                let tx = tx.clone();
                let (terms, content_needle, hidden_set, dirs, found, truncated, stop, is_cancelled, root_path) =
                    (terms_r, needle_r, hidden_r, dirs_r, found_r, trunc_r, stop_r, cancel_r, root_r);
                Box::new(move |entry| {
                    if stop.load(Ordering::Relaxed) || is_cancelled() {
                        stop.store(true, Ordering::Relaxed);
                        return ignore::WalkState::Quit;
                    }
                    let Ok(e) = entry else { return ignore::WalkState::Continue };
                    if e.depth() == 0 || e.path() == root_path.as_path() {
                        return ignore::WalkState::Continue;
                    }
                    let is_file = e.file_type().is_some_and(|t| t.is_file());
                    let matched = terms.matches(&e.file_name().to_string_lossy()) || (search_content && is_file && file_contains_text(e.path(), content_needle));
                    if matched {
                        if found.fetch_add(1, Ordering::Relaxed) >= SEARCH_RESULT_LIMIT {
                            truncated.store(true, Ordering::Relaxed);
                            stop.store(true, Ordering::Relaxed);
                            return ignore::WalkState::Quit;
                        }
                        if let Some(m) = build_entry(e.path(), hidden_set, dirs) {
                            let _ = tx.send(m);
                        }
                    }
                    ignore::WalkState::Continue
                })
            });
            // `tx` original se suelta al terminar este hilo: el receptor ve el cierre.
        });

        let mut batch: Vec<EntryMeta> = Vec::with_capacity(BATCH);
        let mut last_flush = std::time::Instant::now();
        loop {
            match rx.recv_timeout(std::time::Duration::from_millis(100)) {
                Ok(m) => {
                    batch.push(m);
                    if batch.len() >= BATCH || last_flush.elapsed() >= std::time::Duration::from_millis(250) {
                        on_batch(std::mem::take(&mut batch));
                        last_flush = std::time::Instant::now();
                    }
                }
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                    if !batch.is_empty() && last_flush.elapsed() >= std::time::Duration::from_millis(250) {
                        on_batch(std::mem::take(&mut batch));
                        last_flush = std::time::Instant::now();
                    }
                }
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
            }
        }
        if !batch.is_empty() {
            on_batch(batch);
        }
    });
    if is_cancelled() {
        return Ok(false);
    }
    Ok(truncated.load(Ordering::Relaxed))
}

/// El recorrido de una búsqueda: qué carpetas se miran y con cuántos hilos.
fn search_walker(root: &str, recursive: bool, include_hidden: bool) -> ignore::WalkBuilder {
    let skip_pseudo = root == "/";
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(2).clamp(2, 8);
    let mut builder = ignore::WalkBuilder::new(root);
    builder.standard_filters(false).follow_links(false).threads(threads);
    if !recursive {
        builder.max_depth(Some(1));
    }
    builder.filter_entry(move |e| {
        if e.depth() == 0 {
            return true;
        }
        let name = e.file_name().to_string_lossy();
        if !include_hidden && name.starts_with('.') {
            return false; // ni entra a carpetas ocultas (.git, .cache...)
        }
        if skip_pseudo && e.depth() == 1 && SEARCH_SKIP_FROM_ROOT.contains(&name.as_ref()) {
            return false;
        }
        true
    });
    builder
}

/// Cuántos nombres parecidos se muestran como mucho.
const SIMILAR_LIMIT: usize = 100;

/// Para cuando la búsqueda por nombre no encontró nada: los nombres que se parecen a lo escrito
/// (ver `typo`). Solo devuelve los más cercanos: si hay con un error, los de dos no salen.
pub fn search_similar(root: &str, query: &str, recursive: bool, include_hidden: bool, is_cancelled: impl Fn() -> bool + Sync) -> Vec<EntryMeta> {
    let Some(query) = crate::typo::Query::new(query) else { return Vec::new() };
    let (tx, rx) = std::sync::mpsc::channel::<(usize, std::path::PathBuf)>();
    let (query_r, cancel_r) = (&query, &is_cancelled);
    search_walker(root, recursive, include_hidden).build_parallel().run(|| {
        let tx = tx.clone();
        Box::new(move |entry| {
            if cancel_r() {
                return ignore::WalkState::Quit;
            }
            if let Ok(e) = entry {
                if e.depth() > 0 {
                    if let Some(cost) = query_r.cost(&e.file_name().to_string_lossy()) {
                        let _ = tx.send((cost, e.into_path()));
                    }
                }
            }
            ignore::WalkState::Continue
        })
    });
    drop(tx);
    if is_cancelled() {
        return Vec::new();
    }
    let mut found: Vec<(usize, std::path::PathBuf)> = rx.into_iter().collect();
    let Some(best) = found.iter().map(|(cost, _)| *cost).min() else { return Vec::new() };
    found.retain(|(cost, _)| *cost == best);
    // Primero los menos escondidos: lo que está más cerca de donde se busca.
    found.sort_by(|a, b| (a.1.components().count(), &a.1).cmp(&(b.1.components().count(), &b.1)));
    found.truncate(SIMILAR_LIMIT);
    let hidden_set = crate::hidden::hidden_set();
    let dirs = crate::user_dirs::get_user_dirs();
    found.into_iter().filter_map(|(_, path)| build_entry(&path, &hidden_set, &dirs)).collect()
}

fn sha256_file(path: &Path) -> std::io::Result<[u8; 32]> {
    use sha2::{Digest, Sha256};
    use std::io::Read;
    let mut f = std::fs::File::open(path)?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(h.finalize().into())
}

/// Compara cada copia con su original (carpetas por dentro). Devuelve cuántos archivos coinciden, o
/// el error con la lista de los que no (faltan, tamaño o contenido distinto).
pub fn verify_copies(pairs: &[(String, String)]) -> Result<u64, String> {
    let mut ok = 0u64;
    let mut bad: Vec<String> = Vec::new();
    for (src, dst) in pairs {
        let (src, dst) = (Path::new(src), Path::new(dst));
        let mut files: Vec<(std::path::PathBuf, std::path::PathBuf)> = Vec::new();
        if src.is_dir() {
            for e in walkdir::WalkDir::new(src).follow_links(false).into_iter().flatten() {
                if e.file_type().is_file() {
                    if let Ok(rel) = e.path().strip_prefix(src) {
                        files.push((e.path().to_path_buf(), dst.join(rel)));
                    }
                }
            }
        } else if src.is_file() {
            files.push((src.to_path_buf(), dst.to_path_buf()));
        }
        for (a, b) in files {
            match (sha256_file(&a), sha256_file(&b)) {
                (Ok(x), Ok(y)) if x == y => ok += 1,
                _ => bad.push(b.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()),
            }
        }
    }
    if bad.is_empty() {
        Ok(ok)
    } else {
        let shown: Vec<_> = bad.iter().take(5).cloned().collect();
        let what = if bad.len() == 1 { "No coincide con el original".to_string() } else { format!("{} archivos no coinciden con el original", bad.len()) };
        Err(format!("{what}: {}{}", shown.join(", "), if bad.len() > 5 { "…" } else { "" }))
    }
}

/// Diferencias entre dos archivos (formato `diff -u`) o dos carpetas (qué solo está en una y qué cambió).
/// Devuelve (texto, ¿son iguales?).
pub fn compare_paths(a: &str, b: &str) -> Result<(String, bool), String> {
    use std::process::Command;
    let (pa, pb) = (Path::new(a), Path::new(b));
    if pa.is_dir() != pb.is_dir() {
        return Err("Hay que elegir dos archivos o dos carpetas (no uno de cada)".to_string());
    }
    let mut cmd = Command::new("diff");
    if pa.is_dir() {
        cmd.args(["-rq", "--no-dereference"]);
    } else {
        cmd.args(["-u", "--label", a, "--label", b]);
    }
    let out = cmd.arg(a).arg(b).output().map_err(|e| format!("No se pudo ejecutar diff: {e}"))?;
    let code = out.status.code().unwrap_or(2);
    if code > 1 {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    let mut text = String::from_utf8_lossy(&out.stdout).to_string();
    if text.len() > 400_000 {
        text.truncate(400_000);
        text.push_str("\n… (diferencias truncadas)\n");
    }
    if code == 0 {
        return Ok((String::new(), true));
    }
    if text.contains("Binary files") && !pa.is_dir() {
        text = "Los archivos son binarios y su contenido es distinto.".to_string();
    }
    Ok((text, false))
}

/// Valor de la columna extra de la lista (`created`, `permissions`, `owner`, `path`, `dimensions`) para una ruta.
/// Vacío si no se puede saber (ruta virtual, sin permiso, tipo que no corresponde).
pub fn column_extra(kind: &str, path: &str) -> String {
    use std::os::unix::fs::MetadataExt;
    let p = Path::new(path);
    match kind {
        "path" => {
            let parent = p.parent().map(|x| x.to_string_lossy().to_string()).unwrap_or_default();
            let home = crate::user_dirs::get_user_dirs().home;
            match parent.strip_prefix(&home) {
                Some(rest) => format!("~{rest}"),
                None => parent,
            }
        }
        "dimensions" => imagesize::size(p)
            .map(|d| {
                let (w, h) = crate::icon_resolve::upright_size(path, d.width, d.height);
                format!("{w}×{h}")
            })
            .unwrap_or_default(),
        _ => {
            let Ok(m) = std::fs::symlink_metadata(p) else { return String::new() };
            match kind {
                "created" => m.created().ok().map(|t| chrono::DateTime::<chrono::Local>::from(t).format("%d/%m/%Y %H:%M").to_string()).unwrap_or_default(),
                "permissions" => {
                    let mode = m.mode();
                    let mut s = String::new();
                    for (bit, c) in [(0o400, 'r'), (0o200, 'w'), (0o100, 'x'), (0o040, 'r'), (0o020, 'w'), (0o010, 'x'), (0o004, 'r'), (0o002, 'w'), (0o001, 'x')] {
                        s.push(if mode & bit != 0 { c } else { '-' });
                    }
                    format!("{s} ({:o})", mode & 0o777)
                }
                "owner" => {
                    let user = uzers::get_user_by_uid(m.uid()).map(|u| u.name().to_string_lossy().to_string()).unwrap_or_else(|| m.uid().to_string());
                    let group = uzers::get_group_by_gid(m.gid()).map(|g| g.name().to_string_lossy().to_string()).unwrap_or_else(|| m.gid().to_string());
                    format!("{user}:{group}")
                }
                _ => String::new(),
            }
        }
    }
}

/// Si `dest` ya existe, devuelve la misma ruta con " 2", " 3"... antes de la extensión.
pub fn fresh_path(dest: &Path) -> std::path::PathBuf {
    if !taken(dest) {
        return dest.to_path_buf();
    }
    let parent = dest.parent().map(|p| p.to_string_lossy().to_string()).unwrap_or_default();
    let name = dest.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    Path::new(&parent).join(unique_create_name(&parent, &name))
}

/// ¿El nombre de este elemento tiene bytes que no son UTF-8 válido? La lista los muestra con
/// el carácter de reemplazo (U+FFFD) y, como las rutas de la app son texto, no se pueden abrir
/// ni renombrar con ese nombre; `fix_invalid_name` lo arregla en disco.
pub fn has_invalid_name(path: &str) -> bool {
    path.contains('\u{FFFD}')
}

/// Renombra un elemento cuyo nombre no es UTF-8 válido (viejos zip, discos de Windows, etc.).
/// Los bytes se leen como Latin-1, que es lo habitual en esos casos; si el resultado choca con
/// otro nombre se numera. Devuelve la ruta nueva.
pub fn fix_invalid_name(path: &str) -> Result<String, String> {
    use std::os::unix::ffi::OsStrExt;
    let p = Path::new(path);
    let parent = p.parent().ok_or("Ruta sin carpeta")?;
    let wanted = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let found = fs::read_dir(parent)
        .map_err(|e| e.to_string())?
        .flatten()
        .find(|e| e.file_name().to_string_lossy() == wanted)
        .ok_or("No se encontró el elemento (¿cambió la carpeta?)")?;
    let bytes = found.file_name();
    let fixed: String = bytes.as_bytes().iter().map(|&b| b as char).filter(|c| !c.is_control()).collect();
    let fixed = if fixed.trim().is_empty() { "sin nombre".to_string() } else { fixed };
    let dest = unique_dest(parent, &fixed, found.path().is_dir());
    rename_noreplace(&found.path(), &dest).map_err(|e| e.to_string())?;
    Ok(dest.to_string_lossy().to_string())
}

/// ¿Está `plocate` (índice de todos los archivos del equipo) instalado y con su base de datos?
pub fn plocate_available() -> bool {
    Path::new("/usr/bin/plocate").exists() && Path::new("/var/lib/plocate/plocate.db").exists()
}

/// Hace cuántos segundos se actualizó por última vez el índice de plocate.
pub fn plocate_age_secs() -> Option<u64> {
    std::fs::metadata("/var/lib/plocate/plocate.db").ok()?.modified().ok()?.elapsed().ok().map(|d| d.as_secs())
}

/// Búsqueda en TODO el equipo con el índice de `plocate` (instantánea; no ve lo creado después de
/// su última actualización). Solo por nombre. Misma entrega en tandas que `search_dir_progressive`.
pub fn search_indexed(
    query: String,
    include_hidden: bool,
    opts: SearchOpts,
    is_cancelled: impl Fn() -> bool,
    mut on_batch: impl FnMut(Vec<EntryMeta>),
) -> Result<bool, String> {
    use std::io::{BufRead, BufReader};
    use std::process::{Command, Stdio};
    let Some(terms) = NameMatcher::new(&query, opts)? else { return Ok(false) };
    let mut cmd = Command::new("plocate");
    cmd.args(["-b", "-e", "-l", "20000"]);
    if !opts.case_sensitive {
        cmd.arg("-i");
    }
    if opts.regex {
        cmd.arg("--regex").arg(query.trim());
    } else {
        for w in query.split_whitespace() {
            if w.contains('*') || w.contains('?') {
                cmd.arg(format!("*{w}*"));
            } else {
                cmd.arg(w);
            }
        }
    }
    cmd.stdout(Stdio::piped()).stderr(Stdio::null());
    let mut child = cmd.spawn().map_err(|e| format!("no se pudo usar plocate: {e}"))?;
    let stdout = child.stdout.take().ok_or("plocate sin salida")?;
    let hidden_set = crate::hidden::hidden_set();
    let dirs = crate::user_dirs::get_user_dirs();
    let mut batch: Vec<EntryMeta> = Vec::new();
    let mut found = 0usize;
    let mut truncated = false;
    let mut last_flush = std::time::Instant::now();
    for line in BufReader::new(stdout).lines() {
        if is_cancelled() {
            let _ = child.kill();
            let _ = child.wait();
            return Ok(false);
        }
        let Ok(line) = line else { continue };
        let path = Path::new(&line);
        if !include_hidden && path.components().any(|c| c.as_os_str().to_string_lossy().starts_with('.')) {
            continue;
        }
        let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        if !terms.matches(&name) {
            continue;
        }
        if found >= SEARCH_RESULT_LIMIT {
            truncated = true;
            break;
        }
        if let Some(m) = build_entry(path, &hidden_set, &dirs) {
            found += 1;
            batch.push(m);
            if batch.len() >= 40 || last_flush.elapsed() >= std::time::Duration::from_millis(250) {
                on_batch(std::mem::take(&mut batch));
                last_flush = std::time::Instant::now();
            }
        }
    }
    let _ = child.kill();
    let _ = child.wait();
    if !batch.is_empty() {
        on_batch(batch);
    }
    Ok(truncated)
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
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
            // El nombre del symlink viene con TODAS las secuencias \xNN
            // escapadas por udev (espacios \x20, guiones \x2d, "y" \x26...).
            // Antes solo se des-escapaba \x20 y las etiquetas se veían
            // "Disco\x2dDuro"; acá se decodifican todas.
            let label = decode_udev_escapes(&entry.file_name().to_string_lossy());
            map.insert(target.to_string_lossy().to_string(), label);
        }
    }
    map
}

/// Decodifica las secuencias \xNN de udev ("Datos\x20de\x20Juegos" →
/// "Datos de Juegos"). Una \x suelta o un hex inválido se deja tal cual.
fn decode_udev_escapes(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\\' && i + 3 < bytes.len() && bytes[i + 1] == b'x' {
            if let Ok(v) = u8::from_str_radix(&s[i + 2..i + 4], 16) {
                out.push(v);
                i += 4;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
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
        // /run/user/UID/gvfs es solo el CONTENEDOR de los dispositivos gvfs
        // (teléfonos MTP, iPhone...): no es una unidad y statvfs ahí da 0 B
        // (bug real: aparecía un "Dispositivo USB" de 0 B aunque no hubiera
        // nada conectado). Cada carpeta de adentro SÍ es un dispositivo.
        if fstype == "fuse.gvfsd-fuse" {
            if let Ok(rd) = fs::read_dir(&mount_point) {
                for e in rd.flatten() {
                    let p = e.path().to_string_lossy().to_string();
                    let (total, free) = disk_space(&p);
                    out.push(DriveInfo { label: prettify_gvfs_mount(&p), mount_point: p, total_bytes: total, free_bytes: free });
                }
            }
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

pub fn disk_space(path: &str) -> (u64, u64) {
    use std::mem::MaybeUninit;
    // Un punto de montaje con un byte nulo en el medio no debería pasar
    // nunca en la práctica (las rutas de Linux no lo permiten) — pero
    // encontrarlo NO tiene por qué tirar abajo la app entera con un
    // panic, con (0, 0) alcanza para que list_drives lo muestre como
    // "sin datos" en vez de crashear.
    let Ok(cpath) = std::ffi::CString::new(path) else { return (0, 0) };
    unsafe {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn solo_carpetas_vacias_se_borran_sin_preguntar() {
        let dir = std::env::temp_dir().join(format!("wp-vacias-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("vacia")).unwrap();
        fs::create_dir_all(dir.join("llena")).unwrap();
        fs::write(dir.join("llena/a.txt"), b"x").unwrap();
        std::os::unix::fs::symlink(dir.join("vacia"), dir.join("enlace")).unwrap();
        let path = |n: &str| dir.join(n).to_string_lossy().to_string();
        assert!(only_empty_dirs(&[path("vacia")]));
        assert!(!only_empty_dirs(&[]));
        assert!(!only_empty_dirs(&[path("vacia"), path("llena")]));
        assert!(!only_empty_dirs(&[path("llena/a.txt")]));
        assert!(!only_empty_dirs(&[path("enlace")]));
        fs::create_dir_all(dir.join("solo-ocultos")).unwrap();
        fs::write(dir.join("solo-ocultos/.x"), b"x").unwrap();
        assert!(only_hidden_inside(&path("solo-ocultos")));
        assert!(!only_empty_dirs(&[path("solo-ocultos")]));
        assert!(!only_hidden_inside(&path("vacia")) && !only_hidden_inside(&path("llena")));
        // Las vistas que no recorren carpetas se filtran con las mismas reglas.
        let found = |q: &str| filter_by_name(vec![entry_for_path(&path("llena/a.txt")).unwrap()], q, SearchOpts::default()).unwrap().len();
        assert_eq!((found(""), found("A.T"), found("zzz")), (1, 1, 0));
        // Si la carpeta dejó de estar vacía, no se toca su contenido.
        assert!(remove_empty_dirs(vec![path("llena")]).is_err());
        assert!(dir.join("llena/a.txt").exists());
        assert!(remove_empty_dirs(vec![path("vacia")]).is_ok());
        assert!(!dir.join("vacia").exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn corregir_nombre_no_utf8() {
        use std::os::unix::ffi::OsStrExt;
        let dir = std::env::temp_dir().join(format!("wp-badname-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let raw = std::ffi::OsStr::from_bytes(b"ma\xf1ana.txt");
        fs::write(dir.join(raw), b"x").unwrap();
        let shown = dir.join(raw).to_string_lossy().to_string();
        assert!(has_invalid_name(&shown));
        let new_path = fix_invalid_name(&shown).unwrap();
        assert!(new_path.ends_with("mañana.txt"), "{new_path}");
        assert!(Path::new(&new_path).exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn permisos_recursivos_conservan_ejecutable() {
        let dir = std::env::temp_dir().join(format!("wp-perm-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("sub")).unwrap();
        fs::write(dir.join("a.txt"), b"x").unwrap();
        fs::write(dir.join("sub/run.sh"), b"x").unwrap();
        fs::set_permissions(dir.join("sub/run.sh"), fs::Permissions::from_mode(0o755)).unwrap();
        let n = set_permissions_recursive(dir.to_str().unwrap(), "700").unwrap();
        assert_eq!(n, 4);
        assert_eq!(fs::metadata(dir.join("a.txt")).unwrap().permissions().mode() & 0o777, 0o600);
        assert_eq!(fs::metadata(dir.join("sub/run.sh")).unwrap().permissions().mode() & 0o777, 0o711);
        assert_eq!(fs::metadata(dir.join("sub")).unwrap().permissions().mode() & 0o777, 0o700);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn orden_natural_de_nombres() {
        let mut v = vec!["img10.png", "img2.png", "Img1.png", "10 cosas", "9 cosas", "b", "A", "a01", "a1", "a2"];
        v.sort_by(|a, b| natural_cmp(a, b));
        assert_eq!(v, ["9 cosas", "10 cosas", "A", "a01", "a1", "a2", "b", "Img1.png", "img2.png", "img10.png"]);
        assert_eq!(natural_cmp("x", "x"), std::cmp::Ordering::Equal);
    }

    #[test]
    fn ubicaciones_de_papelera_y_uris() {
        assert!(is_trash_location("trash:/"));
        assert!(is_trash_location("/run/user/1000/kio-fuse-aiWlWq/trash"));
        assert!(is_trash_location("/run/user/1000/kio-fuse-aiWlWq/trash/0-foo"));
        assert!(!is_trash_location("/run/user/1000/kio-fuse-aiWlWq/sftp"));
        assert!(!is_trash_location("/home/x/trash"));
        let uid = unsafe { libc::getuid() };
        assert!(is_trash_location(&format!("/mnt/datos/.Trash-{uid}")));
        assert!(!is_trash_location(&format!("/mnt/datos/.Trash-{uid}/files")));
        assert!(!is_trash_location(&format!("/mnt/datos/.Trash-{}", uid + 1)));
        assert_eq!(normalize_location("trash:///"), "Papelera");
        assert_eq!(normalize_location("file:///home/a%20b/%C3%B1"), "/home/a b/ñ");
        assert_eq!(normalize_location("/home/x"), "/home/x");
        assert_eq!(normalize_location("file:///100%"), "/100%");
    }

    // Carpeta aparte por test (nombrada con el pid del proceso de test más
    // una etiqueta) para no chocar entre tests corriendo en paralelo ni
    // con una corrida anterior que haya dejado algo.
    fn temp_subdir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("waypoint_fsops_test_{tag}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn unique_dest_sin_choque_mantiene_el_nombre() {
        let dir = temp_subdir("sin_choque");
        let dest = unique_dest(&dir, "archivo.txt", false);
        assert_eq!(dest.file_name().unwrap().to_str().unwrap(), "archivo.txt");
    }

    #[test]
    fn unique_dest_con_choque_pone_un_numero_sin_parentesis() {
        // Pedido real: "archivo 1.txt", no "archivo (copia).txt".
        let dir = temp_subdir("choque");
        fs::write(dir.join("archivo.txt"), b"x").unwrap();
        let dest = unique_dest(&dir, "archivo.txt", false);
        assert_eq!(dest.file_name().unwrap().to_str().unwrap(), "archivo 1.txt");
    }

    #[test]
    fn unique_dest_salta_los_numeros_ya_ocupados() {
        let dir = temp_subdir("cadena_choques");
        fs::write(dir.join("archivo.txt"), b"x").unwrap();
        fs::write(dir.join("archivo 1.txt"), b"x").unwrap();
        let dest = unique_dest(&dir, "archivo.txt", false);
        assert_eq!(dest.file_name().unwrap().to_str().unwrap(), "archivo 2.txt");
    }

    #[test]
    fn unique_dest_sin_extension() {
        let dir = temp_subdir("sin_extension");
        fs::write(dir.join("Carpeta nueva"), b"x").unwrap();
        let dest = unique_dest(&dir, "Carpeta nueva", true);
        assert_eq!(dest.file_name().unwrap().to_str().unwrap(), "Carpeta nueva 1");
    }

    #[test]
    fn unique_dest_de_carpeta_con_puntos_numera_al_final() {
        let dir = std::env::temp_dir().join(format!("waypoint-test-carpeta-punto-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("proyecto v1.2")).unwrap();
        assert_eq!(unique_dest(&dir, "proyecto v1.2", true), dir.join("proyecto v1.2 1"));
        assert_eq!(unique_create_name(dir.to_str().unwrap(), "proyecto v1.2"), "proyecto v1.2 1");
        let names = batch_names(&[dir.join("proyecto v1.2").to_string_lossy().to_string()], &BatchRule::Affix { prefix: String::new(), suffix: " final".to_string() });
        assert_eq!(names, vec!["proyecto v1.2 final".to_string()]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn renombrar_al_mismo_nombre_no_es_error() {
        let dir = temp_subdir("mismo_nombre");
        let path = dir.join("Carpeta nueva");
        fs::create_dir(&path).unwrap();
        let shown = path.to_string_lossy().to_string();
        assert_eq!(rename_path(shown.clone(), "Carpeta nueva".to_string()).unwrap(), shown);
        assert!(path.is_dir());
        fs::write(dir.join("otra"), b"x").unwrap();
        assert!(rename_path(shown, "otra".to_string()).is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn unique_create_name_devuelve_solo_el_nombre() {
        let dir = temp_subdir("create_name");
        let name = unique_create_name(dir.to_str().unwrap(), "Carpeta nueva");
        assert_eq!(name, "Carpeta nueva");
    }

    #[test]
    fn move_paths_a_la_misma_carpeta_no_hace_nada() {
        // Bug real ya pisado: soltar un archivo en la carpeta donde ya
        // está lo veía como choque de nombre contra sí mismo y lo
        // renombraba a "archivo 1.txt" en vez de no hacer nada.
        let dir = temp_subdir("mismo_lugar");
        let file = dir.join("archivo.txt");
        fs::write(&file, b"contenido").unwrap();
        move_paths(vec![file.to_string_lossy().to_string()], dir.to_string_lossy().to_string(), ConflictMode::AutoRename).unwrap();
        assert!(file.exists());
        assert!(!dir.join("archivo 1.txt").exists());
    }

    #[test]
    fn find_paste_conflicts_detecta_nombres_que_ya_existen() {
        let src_dir = temp_subdir("conflictos_src");
        let dest_dir = temp_subdir("conflictos_dest");
        fs::write(src_dir.join("a.txt"), b"nuevo").unwrap();
        fs::write(src_dir.join("b.txt"), b"nuevo").unwrap();
        fs::write(dest_dir.join("a.txt"), b"viejo").unwrap();
        let paths = vec![src_dir.join("a.txt").to_string_lossy().to_string(), src_dir.join("b.txt").to_string_lossy().to_string()];
        let conflicts = find_paste_conflicts(&paths, dest_dir.to_str().unwrap());
        assert_eq!(conflicts, vec!["a.txt".to_string()]);
    }

    #[test]
    fn copy_paths_autorename_no_toca_el_original_ni_pisa_nada() {
        let src_dir = temp_subdir("autorename_src");
        let dest_dir = temp_subdir("autorename_dest");
        fs::write(src_dir.join("a.txt"), b"nuevo").unwrap();
        fs::write(dest_dir.join("a.txt"), b"viejo").unwrap();
        copy_paths(vec![src_dir.join("a.txt").to_string_lossy().to_string()], dest_dir.to_string_lossy().to_string(), ConflictMode::AutoRename).unwrap();
        assert_eq!(fs::read_to_string(dest_dir.join("a.txt")).unwrap(), "viejo");
        assert_eq!(fs::read_to_string(dest_dir.join("a 1.txt")).unwrap(), "nuevo");
    }

    #[test]
    fn copy_paths_overwrite_reemplaza_el_contenido_sin_autorenombrar() {
        let src_dir = temp_subdir("overwrite_src");
        let dest_dir = temp_subdir("overwrite_dest");
        fs::write(src_dir.join("a.txt"), b"contenido nuevo").unwrap();
        fs::write(dest_dir.join("a.txt"), b"contenido viejo").unwrap();
        copy_paths(vec![src_dir.join("a.txt").to_string_lossy().to_string()], dest_dir.to_string_lossy().to_string(), ConflictMode::Overwrite).unwrap();
        assert_eq!(fs::read_to_string(dest_dir.join("a.txt")).unwrap(), "contenido nuevo");
        assert!(!dest_dir.join("a 1.txt").exists());
        purge_trashed_from(&dest_dir);
    }

    /// Reemplazar manda lo viejo a la papelera: las pruebas no dejan eso acumulado.
    fn purge_trashed_from(dir: &Path) {
        if let Ok(items) = trash::os_limited::list() {
            let own: Vec<_> = items.into_iter().filter(|it| it.original_parent == dir).collect();
            let _ = trash::os_limited::purge_all(own);
        }
    }

    #[test]
    fn plan_por_archivo_mezcla_reemplazar_omitir_y_mantener_los_dos() {
        let src_dir = temp_subdir("plan_src");
        let dest_dir = temp_subdir("plan_dest");
        for n in ["r.txt", "o.txt", "k.txt", "nuevo.txt"] {
            fs::write(src_dir.join(n), b"NUEVO").unwrap();
        }
        for n in ["r.txt", "o.txt", "k.txt"] {
            fs::write(dest_dir.join(n), b"viejo").unwrap();
        }
        let p = |n: &str| src_dir.join(n).to_string_lossy().to_string();
        let plan = vec![
            (p("r.txt"), ConflictMode::Overwrite),
            (p("o.txt"), ConflictMode::Skip),
            (p("k.txt"), ConflictMode::AutoRename),
            (p("nuevo.txt"), ConflictMode::Skip),
        ];
        let info = describe_paste_conflicts(&plan.iter().map(|(p, _)| p.clone()).collect::<Vec<_>>(), dest_dir.to_str().unwrap());
        assert_eq!(info.len(), 3);
        let made = copy_paths_plan(plan, dest_dir.to_string_lossy().to_string(), None).unwrap();
        assert_eq!(made.len(), 3); // el omitido no cuenta
        assert_eq!(fs::read_to_string(dest_dir.join("r.txt")).unwrap(), "NUEVO");
        assert_eq!(fs::read_to_string(dest_dir.join("o.txt")).unwrap(), "viejo");
        assert_eq!(fs::read_to_string(dest_dir.join("k.txt")).unwrap(), "viejo");
        assert_eq!(fs::read_to_string(dest_dir.join("k 1.txt")).unwrap(), "NUEVO");
        assert_eq!(fs::read_to_string(dest_dir.join("nuevo.txt")).unwrap(), "NUEVO");
        purge_trashed_from(&dest_dir);
    }

    #[test]
    fn batch_names_cubre_cada_regla() {
        let paths = vec!["/x/foto VIAJE 1.JPG".to_string(), "/x/notas".to_string()];
        let n = |r: BatchRule| batch_names(&paths, &r);
        assert_eq!(n(BatchRule::Numbered { base: "Foto".into(), start: 8, pad: 3 }), vec!["Foto 008.JPG", "Foto 009"]);
        assert_eq!(n(BatchRule::Replace { find: "viaje".into(), with: "Playa".into(), ignore_case: true }), vec!["foto Playa 1.JPG", "notas"]);
        assert_eq!(n(BatchRule::Replace { find: "viaje".into(), with: "Playa".into(), ignore_case: false })[0], "foto VIAJE 1.JPG");
        assert_eq!(n(BatchRule::Case(CaseMode::Title)), vec!["Foto Viaje 1.JPG", "Notas"]);
        assert_eq!(n(BatchRule::Case(CaseMode::Lower))[0], "foto viaje 1.JPG");
        assert_eq!(n(BatchRule::Affix { prefix: "a_".into(), suffix: "_z".into() }), vec!["a_foto VIAJE 1_z.JPG", "a_notas_z"]);
    }

    #[test]
    fn batch_rename_preview_numera_conservando_la_extension_de_cada_uno() {
        let paths = vec!["/x/foo.jpg".to_string(), "/x/bar.png".to_string(), "/x/sin_extension".to_string()];
        let preview = batch_rename_preview(&paths, "Vacaciones");
        assert_eq!(preview, vec!["Vacaciones 1.jpg".to_string(), "Vacaciones 2.png".to_string(), "Vacaciones 3".to_string()]);
    }

    #[test]
    fn batch_rename_renombra_todo_el_lote_sin_pisarse_entre_si() {
        let dir = temp_subdir("batch_rename");
        // A propósito: el archivo que YA se llama "Vacaciones 2.txt" es
        // justo el nombre que le va a tocar a OTRO archivo del lote — si
        // el renombrado fuera en un solo paso (sin la fase temporal),
        // esto se pisaría a la mitad del proceso.
        fs::write(dir.join("z_primero.txt"), b"1").unwrap();
        fs::write(dir.join("Vacaciones 2.txt"), b"2").unwrap();
        let paths = vec![dir.join("z_primero.txt").to_string_lossy().to_string(), dir.join("Vacaciones 2.txt").to_string_lossy().to_string()];
        batch_rename(paths, "Vacaciones".to_string()).unwrap();
        assert_eq!(fs::read_to_string(dir.join("Vacaciones 1.txt")).unwrap(), "1");
        assert_eq!(fs::read_to_string(dir.join("Vacaciones 2.txt")).unwrap(), "2");
    }

    #[test]
    fn batch_rename_rechaza_si_choca_con_un_archivo_ajeno_al_lote() {
        let dir = temp_subdir("batch_rename_choque");
        fs::write(dir.join("a.txt"), b"a").unwrap();
        fs::write(dir.join("b.txt"), b"b").unwrap();
        fs::write(dir.join("Nuevo 2.txt"), b"ajeno").unwrap(); // no es parte del lote
        let paths = vec![dir.join("a.txt").to_string_lossy().to_string(), dir.join("b.txt").to_string_lossy().to_string()];
        let result = batch_rename(paths, "Nuevo".to_string());
        assert!(result.is_err());
        // Nada se tocó — ni "a.txt" ni "b.txt" deberían haber cambiado.
        assert!(dir.join("a.txt").exists());
        assert!(dir.join("b.txt").exists());
    }
}

#[cfg(test)]
mod search_tests {
    use super::*;

    fn m(q: &str, name: &str) -> bool {
        name_matches(&parse_search_terms(q), &fold_search(name), &mut None)
    }

    #[test]
    fn search_ignores_case_and_accents() {
        assert!(m("camion", "Camión rojo.png"));
        assert!(m("CAMIÓN", "camion.txt"));
        assert!(!m("camion", "tren.txt"));
    }

    #[test]
    fn search_multiple_words_any_order() {
        assert!(m("rojo camion", "Camión rojo.png"));
        assert!(!m("rojo azul", "Camión rojo.png"));
    }

    #[test]
    fn search_regex_y_mayusculas() {
        let m = NameMatcher::new(r"^foto\d+\.png$", SearchOpts { regex: true, case_sensitive: false }).unwrap().unwrap();
        assert!(m.matches("Foto12.PNG") && !m.matches("foto.png"));
        let c = NameMatcher::new("Foto", SearchOpts { regex: false, case_sensitive: true }).unwrap().unwrap();
        assert!(c.matches("Foto1") && !c.matches("foto1"));
        assert!(NameMatcher::new("(", SearchOpts { regex: true, case_sensitive: false }).is_err());
    }

    #[test]
    fn search_wildcards() {
        assert!(m("*.png", "foto.png"));
        assert!(!m("*.png", "foto.jpg"));
        assert!(m("f?to", "foto.jpg"));
    }

    #[test]
    fn parallel_dir_size_matches_sequential() {
        let base = std::env::temp_dir().join(format!("waypoint-size-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(base.join("a/b")).unwrap();
        fs::write(base.join("x.bin"), vec![0u8; 1000]).unwrap();
        fs::write(base.join("a/y.bin"), vec![0u8; 2500]).unwrap();
        fs::write(base.join("a/b/z.bin"), vec![0u8; 40]).unwrap();
        let p = base.to_str().unwrap();
        assert_eq!(dir_size_recursive(p), 3540);
        assert_eq!(dir_size_recursive(p), dir_size_recursive_sequential(p));
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn progressive_search_finds_nested_matches_and_skips_hidden() {
        let base = std::env::temp_dir().join(format!("waypoint-search-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(base.join("a/b")).unwrap();
        fs::create_dir_all(base.join(".oculta")).unwrap();
        fs::write(base.join("Camión rojo.txt"), "x").unwrap();
        fs::write(base.join("a/b/camion azul.txt"), "x").unwrap();
        fs::write(base.join(".oculta/camion.txt"), "x").unwrap();
        fs::write(base.join("a/otro.txt"), "x").unwrap();
        let root = base.to_string_lossy().to_string();
        let mut names = Vec::new();
        let trunc = search_dir_progressive(root.clone(), "camion".into(), true, false, false, SearchOpts::default(), || false, |b| names.extend(b.into_iter().map(|e| e.name))).unwrap();
        names.sort();
        assert!(!trunc);
        assert_eq!(names, vec!["Camión rojo.txt".to_string(), "camion azul.txt".to_string()]);
        // No recursiva: solo el nivel superior.
        let mut top = Vec::new();
        search_dir_progressive(root, "camion".into(), false, false, false, SearchOpts::default(), || false, |b| top.extend(b.into_iter().map(|e| e.name))).unwrap();
        assert_eq!(top, vec!["Camión rojo.txt".to_string()]);
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn dir_with_only_empty_dirs_has_no_files() {
        let base = std::env::temp_dir().join(format!("waypoint-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(base.join("a/b")).unwrap();
        assert!(!dir_has_files(base.to_str().unwrap()));
        fs::write(base.join("a/b/x.txt"), "x").unwrap();
        assert!(dir_has_files(base.to_str().unwrap()));
        let _ = fs::remove_dir_all(&base);
    }
}

#[cfg(test)]
mod trash_restore_tests {
    use super::*;

    #[test]
    fn restaurar_recrea_la_carpeta_original_que_ya_no_existe() {
        let base = std::env::temp_dir().join(format!("waypoint-trash-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(base.join("data")).unwrap();
        std::env::set_var("XDG_DATA_HOME", base.join("data"));
        let sub = base.join("sub");
        std::fs::create_dir_all(&sub).unwrap();
        let file = sub.join("recuerdo.txt");
        std::fs::write(&file, b"hola").unwrap();
        delete_to_trash(vec![file.to_string_lossy().to_string()]).unwrap();
        std::fs::remove_dir(&sub).unwrap();
        let parent = sub.to_string_lossy().to_string();
        let recreated = restore_trash_item("recuerdo.txt".into(), parent).unwrap();
        assert!(recreated);
        assert_eq!(std::fs::read(&file).unwrap(), b"hola");

        // Varias versiones del mismo archivo: se actúa solo sobre la elegida.
        let path = file.to_string_lossy().to_string();
        let versions = || {
            let mut v: Vec<_> = list_trash().unwrap().into_iter().filter(|e| e.original_path == sub.to_string_lossy()).collect();
            v.sort_by_key(|e| e.deleted_at);
            v
        };
        for text in ["uno", "dos", "tres"] {
            std::fs::write(&file, text).unwrap();
            delete_to_trash(vec![path.clone()]).unwrap();
            // La papelera anota la hora al segundo.
            std::thread::sleep(std::time::Duration::from_millis(1100));
        }
        assert_eq!(versions().len(), 3);
        delete_trash_items_forever(vec![versions()[1].id.clone()]).unwrap();
        assert_eq!(versions().len(), 2, "solo se borra la versión elegida");
        restore_trash_item("recuerdo.txt".into(), sub.to_string_lossy().to_string()).unwrap();
        assert_eq!(std::fs::read(&file).unwrap(), b"tres", "deshacer trae la más reciente");
        std::fs::remove_file(&file).unwrap();
        restore_trash_entry(&versions()[0].id).unwrap();
        assert_eq!(std::fs::read(&file).unwrap(), b"uno");
        let _ = std::fs::remove_dir_all(&base);
    }
}

/// Arma la entrada de un archivo suelto (para listas que mezclan carpetas, como las etiquetas).
pub fn entry_for_path(path: &str) -> Option<EntryMeta> {
    let hidden_set = crate::hidden::hidden_set();
    let dirs = crate::user_dirs::get_user_dirs();
    build_entry(Path::new(path), &hidden_set, &dirs)
}

#[cfg(test)]
mod verify_tests {
    use super::*;

    #[test]
    fn verifica_copias() {
        let d = std::env::temp_dir().join(format!("wp-verify-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("o")).unwrap();
        std::fs::write(d.join("o/a"), "hola").unwrap();
        std::fs::create_dir_all(d.join("c")).unwrap();
        std::fs::write(d.join("c/a"), "hola").unwrap();
        let pairs = vec![(d.join("o").to_string_lossy().to_string(), d.join("c").to_string_lossy().to_string())];
        assert_eq!(verify_copies(&pairs), Ok(1));
        std::fs::write(d.join("c/a"), "hole").unwrap();
        assert!(verify_copies(&pairs).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }
}

#[cfg(test)]
mod listing_tests {
    use super::*;

    /// El listado por lotes (en varios hilos y con atajos) tiene que dar lo mismo, y en el mismo
    /// orden, que ir archivo por archivo.
    #[test]
    fn el_listado_en_paralelo_coincide_con_el_de_a_uno() {
        let dir = std::env::temp_dir().join(format!("waypoint-listado-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("carpeta 2")).unwrap();
        fs::create_dir_all(dir.join("carpeta 10")).unwrap();
        for i in 0..(PARALLEL_FROM + PARALLEL_BLOCK + 37) {
            fs::write(dir.join(format!("foto {i}.txt")), b"x").unwrap();
        }
        fs::write(dir.join("Árbol 02"), b"#!/bin/sh\n").unwrap();
        fs::write(dir.join(".oculto"), b"").unwrap();
        std::os::unix::fs::symlink(dir.join("foto 1.txt"), dir.join("enlace.txt")).unwrap();

        let path = dir.to_string_lossy().to_string();
        let mut batches = Vec::new();
        list_dir_progressive(path.clone(), |b| batches.push(b)).unwrap();
        assert_eq!(batches[0].len(), FIRST_BATCH);
        let fast: Vec<String> = batches.iter().flatten().map(|e| format!("{e:?}")).collect();
        let slow: Vec<String> = list_dir(path).unwrap().iter().map(|e| format!("{e:?}")).collect();
        assert_eq!(fast.len(), slow.len());
        assert!(fast == slow, "el listado rápido difiere del normal");
        let _ = fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod pause_tests {
    #[test]
    fn sueltos_en_la_papelera() {
        let d = std::env::temp_dir().join(format!("waypoint-orphans-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("files/carpeta")).unwrap();
        std::fs::write(d.join("files/con-ficha"), "a").unwrap();
        std::fs::write(d.join("files/suelto"), "b").unwrap();
        // Sin carpeta info legible no se marca nada.
        assert!(super::orphans_in(&d).is_empty());
        std::fs::create_dir_all(d.join("info")).unwrap();
        std::fs::write(d.join("info/con-ficha.trashinfo"), "").unwrap();
        let mut names: Vec<_> = super::orphans_in(&d).iter().map(|p| p.file_name().unwrap().to_string_lossy().to_string()).collect();
        names.sort();
        assert_eq!(names, ["carpeta", "suelto"]);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn copiar_carpeta_con_fifo_y_socket_no_se_cuelga() {
        let base = std::env::temp_dir().join(format!("wp-fifo-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(base.join("src")).unwrap();
        fs::write(base.join("src/a.txt"), "hola").unwrap();
        let c = std::ffi::CString::new(base.join("src/tuberia").as_os_str().as_encoded_bytes()).unwrap();
        assert_eq!(unsafe { libc::mkfifo(c.as_ptr(), 0o644) }, 0);
        let _sock = std::os::unix::net::UnixListener::bind(base.join("src/sock")).unwrap();
        copy_recursive(&base.join("src"), &base.join("dst"), &OpProgress::default(), &mut false, &mut Vec::new()).unwrap();
        assert_eq!(fs::read_to_string(base.join("dst/a.txt")).unwrap(), "hola");
        use std::os::unix::fs::FileTypeExt;
        assert!(fs::symlink_metadata(base.join("dst/tuberia")).unwrap().file_type().is_fifo());
        assert!(!base.join("dst/sock").exists());
        let _ = fs::remove_dir_all(&base);
    }

    use super::*;
    use std::sync::Arc;

    #[test]
    fn pausar_detiene_la_copia_y_reanudar_la_termina() {
        let dir = std::env::temp_dir().join(format!("wp-pause-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let src = dir.join("a.bin");
        fs::write(&src, vec![7u8; 40 * 1024 * 1024]).unwrap();
        let dst = dir.join("b.bin");
        let prog = Arc::new(OpProgress::default());
        prog.set_paused(true);
        let (p2, s2, d2) = (prog.clone(), src.clone(), dst.clone());
        let h = std::thread::spawn(move || copy_file_progress(&s2, &d2, &p2));
        std::thread::sleep(std::time::Duration::from_millis(400));
        assert!(!h.is_finished(), "debería seguir esperando mientras está en pausa");
        assert_eq!(prog.done.load(std::sync::atomic::Ordering::Relaxed), 0);
        prog.set_paused(false);
        h.join().unwrap().unwrap();
        assert_eq!(fs::metadata(&dst).unwrap().len(), 40 * 1024 * 1024);
        assert!(prog.paused_ms.load(std::sync::atomic::Ordering::Relaxed) >= 300);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn percent_decode_basico() {
        assert_eq!(percent_decode("a%20b%C3%A1"), "a bá");
        assert_eq!(percent_decode("100%"), "100%");
        assert_eq!(percent_decode("x%zz"), "x%zz");
    }
}


#[cfg(test)]
mod similar_tests {
    #[test]
    fn solo_devuelve_los_mas_parecidos() {
        let dir = std::env::temp_dir().join(format!("waypoint-similar-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        for name in ["sub/Presupuesto.ods", "Presupasta.txt", "otra cosa.txt"] {
            std::fs::write(dir.join(name), "x").unwrap();
        }
        let found = super::search_similar(&dir.to_string_lossy(), "presupesto", true, false, || false);
        let names: Vec<&str> = found.iter().map(|e| e.name.as_str()).collect();
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(names, ["Presupuesto.ods"]);
    }
}

#[cfg(test)]
mod symlink_order_tests {
    use super::*;

    #[test]
    fn un_enlace_a_carpeta_va_con_las_carpetas() {
        let dir = std::env::temp_dir().join(format!("waypoint-enlaces-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("zeta")).unwrap();
        std::fs::write(dir.join("a.txt"), "a").unwrap();
        std::os::unix::fs::symlink(dir.join("zeta"), dir.join("enlace")).unwrap();
        let mut names = Vec::new();
        list_dir_progressive(dir.to_string_lossy().into_owned(), |batch| names.extend(batch.into_iter().map(|e| e.name))).unwrap();
        assert_eq!(names, ["enlace", "zeta", "a.txt"]);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

#[cfg(test)]
mod data_safety_tests {
    use super::*;

    fn scratch(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("waypoint-datos-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn una_carpeta_no_se_copia_ni_se_mueve_dentro_de_si_misma() {
        let dir = scratch("dentro");
        let yo = dir.join("yo");
        fs::create_dir_all(yo.join("hijo")).unwrap();
        fs::write(yo.join("x.txt"), "x").unwrap();
        let (yo_s, hijo_s) = (yo.to_string_lossy().to_string(), yo.join("hijo").to_string_lossy().to_string());

        // Copiar a sí misma y a una subcarpeta propia.
        assert!(copy_paths_plan(vec![(yo_s.clone(), ConflictMode::AutoRename)], yo_s.clone(), None).is_err());
        assert!(copy_paths_plan(vec![(yo_s.clone(), ConflictMode::AutoRename)], hijo_s.clone(), None).is_err());
        // Mover a sí misma y a una subcarpeta propia.
        assert!(move_paths_plan(vec![(yo_s.clone(), ConflictMode::AutoRename)], yo_s.clone(), None).is_err());
        assert!(move_paths_plan(vec![(yo_s, ConflictMode::AutoRename)], hijo_s, None).is_err());

        // No se creó nada nuevo y lo que había sigue igual.
        assert_eq!(fs::read_dir(&yo).unwrap().count(), 2);
        assert_eq!(fs::read_dir(yo.join("hijo")).unwrap().count(), 0);
        assert_eq!(fs::read_to_string(yo.join("x.txt")).unwrap(), "x");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn un_enlace_a_una_carpeta_si_se_puede_copiar_dentro_de_ella() {
        // El enlace se copia como enlace: no hay recursión posible.
        let dir = scratch("enlace");
        fs::create_dir_all(dir.join("real")).unwrap();
        std::os::unix::fs::symlink(dir.join("real"), dir.join("real/atajo")).unwrap();
        let atajo = dir.join("real/atajo").to_string_lossy().to_string();
        let r = copy_paths_plan(vec![(atajo, ConflictMode::AutoRename)], dir.join("real").to_string_lossy().to_string(), None);
        assert!(r.is_ok(), "{r:?}");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn cancelar_a_mitad_no_deja_nada_a_medias_y_el_origen_sigue_entero() {
        let dir = scratch("cancelar");
        let (src, dst) = (dir.join("origen"), dir.join("destino"));
        fs::create_dir_all(&src).unwrap();
        fs::create_dir_all(&dst).unwrap();
        for i in 0..4 {
            fs::write(src.join(format!("f{i}.bin")), vec![7u8; 100_000]).unwrap();
        }
        let prog = OpProgress::default();
        prog.cancel();
        let r = copy_paths_plan(vec![(src.to_string_lossy().to_string(), ConflictMode::AutoRename)], dst.to_string_lossy().to_string(), Some(&prog));
        assert_eq!(r.unwrap_err(), "Cancelado");
        assert_eq!(fs::read_dir(&dst).unwrap().count(), 0, "quedó algo a medias en el destino");
        assert_eq!(fs::read_dir(&src).unwrap().count(), 4);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn copiar_un_archivo_deja_el_mismo_tamano() {
        let dir = scratch("cambia");
        let (a, b) = (dir.join("a.bin"), dir.join("b.bin"));
        fs::write(&a, vec![1u8; 1000]).unwrap();
        let prog = OpProgress::default();
        // El tamaño final coincide con el origen (y no queda marca de "cambió mientras se copiaba").
        copy_file_progress(&a, &b, &prog).unwrap();
        assert_eq!(fs::metadata(&b).unwrap().len(), 1000);
        fs::remove_dir_all(&dir).unwrap();
    }
}
