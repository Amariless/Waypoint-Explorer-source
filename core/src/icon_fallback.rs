// Íconos finos de reserva para cuando el escritorio no tiene tema de íconos instalado (o no se
// pudo encontrar): una carpeta y una hoja con la esquina doblada, con un color por tipo. Se
// generan como SVG en la caché y solo se usan si el tema del sistema no tiene el ícono pedido.
// Reemplazan al Adwaita de respaldo, cuyos trazos gruesos desentonan con casi cualquier escritorio.

use std::path::PathBuf;

fn category(name: &str) -> Option<(&'static str, &'static str)> {
    let n = name.to_lowercase();
    let pairs: [(&[&str], (&str, &str)); 9] = [
        (&["image", "photo"], ("#3FA796", "IMG")),
        (&["audio", "music"], ("#8E6BD1", "")),
        (&["video", "film"], ("#D1625E", "")),
        (&["pdf", "postscript"], ("#D1493E", "PDF")),
        (&["zip", "compressed", "archive", "tar", "package", "rar", "7z"], ("#C28A2E", "ZIP")),
        (&["spreadsheet", "excel", "csv"], ("#4E9F5D", "")),
        (&["wordprocessing", "msword", "document", "rtf", "presentation"], ("#4C84C9", "")),
        (&["text", "markdown", "script", "source", "code", "json", "xml", "html"], ("#7C8794", "TXT")),
        (&["executable", "x-executable", "appimage", "binary"], ("#5E6C7B", "")),
    ];
    pairs.iter().find(|(keys, _)| keys.iter().any(|k| n.contains(k))).map(|(_, v)| *v)
}

fn file_svg(color: &str, label: &str) -> String {
    let text = if label.is_empty() {
        String::new()
    } else {
        format!(r##"<text x="32" y="47" text-anchor="middle" font-family="sans-serif" font-size="12" font-weight="600" fill="{color}">{label}</text>"##)
    };
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><path d="M14 6h25l13 13v37a2 2 0 0 1-2 2H14a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2z" fill="#f4f6f8" stroke="{color}" stroke-width="2.5" stroke-linejoin="round"/><path d="M39 6v11a2 2 0 0 0 2 2h11" fill="none" stroke="{color}" stroke-width="2.5" stroke-linejoin="round"/>{text}</svg>"##
    )
}

fn folder_svg() -> String {
    r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><path d="M6 14a4 4 0 0 1 4-4h14l6 6h24a4 4 0 0 1 4 4v28a4 4 0 0 1-4 4H10a4 4 0 0 1-4-4z" fill="#5c9bd6"/><path d="M6 24a4 4 0 0 1 4-4h44a4 4 0 0 1 4 4v24a4 4 0 0 1-4 4H10a4 4 0 0 1-4-4z" fill="#78b2e8"/></svg>"##.to_string()
}

/// Ruta de un SVG de reserva para ese nombre de ícono (carpeta o tipo de archivo), o `None` si el
/// nombre no es de los que se dibujan acá (íconos de acciones y de aplicaciones se piden al sistema).
pub fn path_for(name: &str) -> Option<String> {
    let (key, svg) = if name.starts_with("folder") || name == "inode-directory" || name.starts_with("user-") {
        ("folder".to_string(), folder_svg())
    } else if name.contains('-') && !name.ends_with("-symbolic") && !name.starts_with("applications-") {
        let (color, label) = category(name).unwrap_or(("#8A949E", ""));
        (format!("file-{}", color.trim_start_matches('#')) + label, file_svg(color, label))
    } else {
        return None;
    };
    let dir: PathBuf = crate::sidecar::cache_dir().join("fallback-icons");
    let file = dir.join(format!("{key}.svg"));
    if !file.is_file() {
        std::fs::create_dir_all(&dir).ok()?;
        std::fs::write(&file, svg).ok()?;
    }
    Some(file.to_string_lossy().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn carpetas_y_archivos_tienen_reserva_y_las_acciones_no() {
        assert!(path_for("folder").is_some());
        assert!(path_for("application-pdf").is_some());
        assert!(path_for("image-png").is_some());
        assert!(path_for("go-previous-symbolic").is_none());
        assert!(path_for("applications-system").is_none());
    }
}
