// Temas de íconos que vienen con la app: carpetas de colores (SVG generados
// acá, uno por carpeta especial con un símbolo adentro) y temas "reales" que
// apuntan a los íconos de otros temas de íconos instalados (Breeze, Adwaita).
// Se siembran UNA vez como temas comunes del usuario (editables y borrables);
// si se borran no vuelven a aparecer (ver `seeded_version` en icon_themes.rs).

use crate::icon_themes::{IconTheme, FOLDER_SLOTS};
use std::collections::HashMap;

/// Subir este número agrega temas nuevos en la próxima ejecución.
pub const BUILTIN_VERSION: u32 = 1;

const COLORS: &[(&str, &str, &str, &str)] = &[
    ("azul", "Carpetas azules", "#4FA3E8", "#2F7FC4"),
    ("verde", "Carpetas verdes", "#5BC27A", "#3E9B5A"),
    ("naranja", "Carpetas naranjas", "#F2A144", "#D17E1E"),
    ("violeta", "Carpetas violetas", "#A67BE0", "#7F55BD"),
    ("rosa", "Carpetas rosas", "#E96A9A", "#C24776"),
    ("rojo", "Carpetas rojas", "#E5605A", "#BC3D38"),
    ("grafito", "Carpetas grafito", "#8A949E", "#626C76"),
];

fn glyph(slot: &str, main: &str) -> String {
    match slot {
        "user-home" => r##"<path d="M32 26l-11 9.5h3.5V44h15v-8.5H43z" fill="#fff"/>"##.to_string(),
        "folder-download" => r##"<path d="M29 26h6v8h5l-8 8-8-8h5z" fill="#fff"/>"##.to_string(),
        "user-desktop" => r##"<rect x="22" y="26" width="20" height="13" rx="2" fill="#fff"/><rect x="29" y="40" width="6" height="2.5" fill="#fff"/><rect x="25" y="42.5" width="14" height="1.8" rx=".9" fill="#fff"/>"##.to_string(),
        "folder-documents" => r##"<path d="M25 25h9.5l5.5 5.5V43H25z" fill="#fff"/><path d="M34.5 25v5.5H40z" fill="#fff" opacity=".55"/>"##.to_string(),
        "folder-pictures" => format!(r##"<rect x="22" y="26" width="20" height="16" rx="2.5" fill="#fff"/><path d="M24.5 40l5-6.5 4 4.5 3-3 4 5z" fill="{main}"/><circle cx="37" cy="30.5" r="1.8" fill="{main}"/>"##),
        "folder-music" => r##"<path d="M35 25v12.2a3.2 3.2 0 1 1-2-2.9V29.3l-7 1.8v9.8a3.2 3.2 0 1 1-2-2.9V28.4z" fill="#fff"/>"##.to_string(),
        "folder-videos" => r##"<path d="M27 26l13 9-13 9z" fill="#fff"/>"##.to_string(),
        "user-trash" => r##"<path d="M25 27.5h14v2H25zM29 25h6v2.5h-6zM26.5 31h11l-1 12h-9z" fill="#fff"/>"##.to_string(),
        _ => String::new(),
    }
}

pub(crate) fn folder_svg(slot: &str, main: &str, dark: &str) -> String {
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><path d="M6 14a4 4 0 0 1 4-4h14l6 6h24a4 4 0 0 1 4 4v28a4 4 0 0 1-4 4H10a4 4 0 0 1-4-4z" fill="{dark}"/><path d="M6 24a4 4 0 0 1 4-4h44a4 4 0 0 1 4 4v24a4 4 0 0 1-4 4H10a4 4 0 0 1-4-4z" fill="{main}"/>{}</svg>"##,
        glyph(slot, main)
    )
}

/// Íconos de tipo de archivo de un tema del sistema instalado.
const EXT_ICONS: &[(&str, &str)] = &[
    ("pdf", "application-pdf"),
    ("zip", "application-zip"),
    ("7z", "application-x-7z-compressed"),
    ("rar", "application-x-rar"),
    ("png", "image-png"),
    ("jpg", "image-jpeg"),
    ("jpeg", "image-jpeg"),
    ("gif", "image-gif"),
    ("svg", "image-svg+xml"),
    ("mp3", "audio-mpeg"),
    ("flac", "audio-flac"),
    ("wav", "audio-x-wav"),
    ("mp4", "video-mp4"),
    ("mkv", "video-x-matroska"),
    ("txt", "text-plain"),
    ("md", "text-markdown"),
    ("html", "text-html"),
    ("json", "application-json"),
    ("py", "text-x-python"),
    ("rs", "text-rust"),
    ("js", "text-javascript"),
    ("sh", "text-x-script"),
    ("iso", "application-x-cd-image"),
    ("deb", "application-vnd.debian.binary-package"),
    ("doc", "application-msword"),
    ("docx", "application-vnd.openxmlformats-officedocument.wordprocessingml.document"),
    ("xls", "application-vnd.ms-excel"),
    ("xlsx", "application-vnd.openxmlformats-officedocument.spreadsheetml.sheet"),
    ("odt", "application-vnd.oasis.opendocument.text"),
];

fn system_theme_icons(id: &str, name: &str, theme: &str) -> Option<IconTheme> {
    let size = 64;
    let find = |icon: &str| freedesktop_icons::lookup(icon).with_size(size).with_theme(theme).force_svg().find();
    let mut folder_icons = HashMap::new();
    for (slot, _) in FOLDER_SLOTS {
        if let Some(p) = find(slot) {
            folder_icons.insert(slot.to_string(), p.to_string_lossy().to_string());
        }
    }
    if folder_icons.is_empty() {
        return None;
    }
    let mut extension_icons = HashMap::new();
    for (ext, icon) in EXT_ICONS {
        if let Some(p) = find(icon) {
            extension_icons.insert(ext.to_string(), p.to_string_lossy().to_string());
        }
    }
    Some(IconTheme { id: id.to_string(), name: name.to_string(), folder_icons, extension_icons })
}

/// Genera los archivos y devuelve los temas incluidos que se pueden armar.
pub fn build_all() -> Vec<IconTheme> {
    let dir = crate::sidecar::data_dir().join("builtin-icons");
    let _ = std::fs::create_dir_all(&dir);
    let mut out = Vec::new();
    for (key, name, main, dark) in COLORS {
        let mut folder_icons = HashMap::new();
        for (slot, _) in FOLDER_SLOTS {
            let file = dir.join(format!("{key}-{slot}.svg"));
            if std::fs::write(&file, folder_svg(slot, main, dark)).is_ok() {
                folder_icons.insert(slot.to_string(), file.to_string_lossy().to_string());
            }
        }
        out.push(IconTheme { id: format!("builtin-{key}"), name: name.to_string(), folder_icons, extension_icons: HashMap::new() });
    }
    for (id, name, theme) in [("builtin-sys-breeze", "Breeze (íconos del sistema)", "breeze"), ("builtin-sys-adwaita", "Adwaita (íconos del sistema)", "Adwaita")] {
        if let Some(t) = system_theme_icons(id, name, theme) {
            out.push(t);
        }
    }
    out
}
