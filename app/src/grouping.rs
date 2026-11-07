// Agrupar el listado (por tipo, fecha o tamaño). Cada grupo tiene un número de orden (`rank`):
// el listado se ordena primero por ese número y recién después por el orden elegido, así las
// filas de un mismo grupo quedan juntas. La lista dibuja un encabezado por grupo (GtkSectionModel).
use std::sync::atomic::{AtomicU8, Ordering};
use waypoint_core::fs_ops::EntryMeta;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum GroupBy {
    None,
    Kind,
    Modified,
    Size,
}

pub const OPTIONS: [(&str, &str); 4] = [("none", "Sin agrupar"), ("kind", "Tipo"), ("modified", "Fecha de modificación"), ("size", "Tamaño")];

impl GroupBy {
    pub fn from_code(code: &str) -> Self {
        match code {
            "kind" => GroupBy::Kind,
            "modified" => GroupBy::Modified,
            "size" => GroupBy::Size,
            _ => GroupBy::None,
        }
    }
    pub fn code(self) -> &'static str {
        match self {
            GroupBy::None => "none",
            GroupBy::Kind => "kind",
            GroupBy::Modified => "modified",
            GroupBy::Size => "size",
        }
    }
    fn id(self) -> u8 {
        self as u8
    }
    fn from_id(id: u8) -> Self {
        match id {
            1 => GroupBy::Kind,
            2 => GroupBy::Modified,
            3 => GroupBy::Size,
            _ => GroupBy::None,
        }
    }
}

static CURRENT: AtomicU8 = AtomicU8::new(0);

pub fn set(by: GroupBy) {
    CURRENT.store(by.id(), Ordering::Relaxed);
}

pub fn current() -> GroupBy {
    GroupBy::from_id(CURRENT.load(Ordering::Relaxed))
}

/// Orden del grupo al que pertenece `e` (menor = más arriba).
pub fn rank(e: &EntryMeta, by: GroupBy) -> u8 {
    match by {
        GroupBy::None => 0,
        GroupBy::Kind => kind_rank(e),
        GroupBy::Modified => modified_rank(e.modified),
        GroupBy::Size => {
            if e.is_dir {
                0
            } else {
                size_rank(e.size)
            }
        }
    }
}

fn kind_rank(e: &EntryMeta) -> u8 {
    if e.is_dir {
        return 0;
    }
    let mime = e.mime.as_deref().unwrap_or("");
    let ext = e.extension.as_deref().unwrap_or("").to_lowercase();
    if mime.starts_with("image/") {
        1
    } else if mime.starts_with("video/") {
        2
    } else if mime.starts_with("audio/") {
        3
    } else if waypoint_core::archive::is_archive_extension(&e.path) {
        5
    } else if mime.starts_with("text/") || mime == "application/pdf" || mime.contains("document") || mime.contains("officedocument") || mime.contains("opendocument") || ["pdf", "doc", "docx", "odt", "txt", "md", "rtf", "xls", "xlsx", "ods", "ppt", "pptx", "odp", "csv"].contains(&ext.as_str()) {
        4
    } else {
        6
    }
}

fn size_rank(size: u64) -> u8 {
    const MB: u64 = 1024 * 1024;
    match size {
        0 => 1,
        s if s < MB => 2,
        s if s < 100 * MB => 3,
        s if s < 1024 * MB => 4,
        _ => 5,
    }
}

fn days_ago(unix_ms: i64) -> Option<i64> {
    use gtk::glib::DateTime;
    let d = DateTime::from_unix_local(unix_ms / 1000).ok()?;
    let now = DateTime::now_local().ok()?;
    let day = |t: &DateTime| {
        let (y, m, dd) = t.ymd();
        DateTime::from_local(y, m, dd, 0, 0, 0.0).map(|x| x.to_unix() / 86400).unwrap_or(0)
    };
    Some(day(&now) - day(&d))
}

fn modified_rank(unix_ms: i64) -> u8 {
    if unix_ms <= 0 {
        return 7;
    }
    match days_ago(unix_ms) {
        Some(n) if n <= 0 => 0,
        Some(1) => 1,
        Some(2..=6) => 2,
        Some(7..=29) => 3,
        Some(30..=364) => 4,
        Some(_) => 5,
        None => 7,
    }
}

/// Texto del encabezado del grupo (ya traducido). Vacío = sin encabezado.
pub fn label(by: GroupBy, rank: u8) -> String {
    let t = |s: &'static str| crate::i18n::tr(s).to_string();
    match (by, rank) {
        (GroupBy::Kind, 0) => t("Carpetas"),
        (GroupBy::Kind, 1) => t("Imágenes"),
        (GroupBy::Kind, 2) => t("Vídeos"),
        (GroupBy::Kind, 3) => t("Audio"),
        (GroupBy::Kind, 4) => t("Documentos"),
        (GroupBy::Kind, 5) => t("Comprimidos"),
        (GroupBy::Kind, 6) => t("Otros archivos"),
        (GroupBy::Modified, 0) => t("Hoy"),
        (GroupBy::Modified, 1) => t("Ayer"),
        (GroupBy::Modified, 2) => t("Esta semana"),
        (GroupBy::Modified, 3) => t("Este mes"),
        (GroupBy::Modified, 4) => t("Este año"),
        (GroupBy::Modified, 5) => t("Más antiguos"),
        (GroupBy::Modified, 7) => t("Sin fecha"),
        (GroupBy::Size, 0) => t("Carpetas"),
        (GroupBy::Size, 1) => t("Vacíos"),
        (GroupBy::Size, 2) => t("Menos de 1 MB"),
        (GroupBy::Size, 3) => t("De 1 a 100 MB"),
        (GroupBy::Size, 4) => t("De 100 MB a 1 GB"),
        (GroupBy::Size, 5) => t("Más de 1 GB"),
        _ => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codigos_de_agrupar_ida_y_vuelta() {
        for (code, _) in OPTIONS {
            assert_eq!(GroupBy::from_code(code).code(), code);
        }
        assert_eq!(GroupBy::from_code("cualquier cosa"), GroupBy::None);
    }

    #[test]
    fn rangos_de_tamano_en_orden() {
        let mb = 1024 * 1024;
        let r: Vec<u8> = [0, 10, mb, 99 * mb, 100 * mb, 2048 * mb].iter().map(|s| size_rank(*s)).collect();
        assert_eq!(r, vec![1, 2, 3, 3, 4, 5]);
    }
}
