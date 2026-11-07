// Formateo compartido de datos para mostrar (tamaños, fechas) — antes
// estaba DUPLICADO en main.rs/entry_row.rs/dialogs.rs/preview_dialog.rs/
// sidebar.rs (cuatro copias idénticas del mismo bucle de 1024). Un solo
// lugar, un solo formato; si el formato cambia, cambia en todo el frente
// a la vez.

/// Bytes a "1.5 MB" estilo explorador — divide de a 1024, una cifra
/// decimal, unidad fija "B" para los chicos.
pub fn human_size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut size = bytes as f64;
    let mut unit = 0;
    while size >= 1024.0 && unit < UNITS.len() - 1 {
        size /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{size:.1} {}", UNITS[unit])
    }
}

/// Formato de fecha elegido en Preferencias: 0 = día/mes/año, 1 = ISO, 2 = mes/día/año (12 h), 3 = relativo.
static DATE_FORMAT: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

pub fn set_date_format(code: &str) {
    let n = match code {
        "iso" => 1,
        "mdy" => 2,
        "rel" => 3,
        _ => 0,
    };
    DATE_FORMAT.store(n, std::sync::atomic::Ordering::Relaxed);
}

/// Número del formato vigente (entra en la clave de las filas para que se repinten al cambiarlo).
pub fn date_format_id() -> u8 {
    DATE_FORMAT.load(std::sync::atomic::Ordering::Relaxed)
}

/// Fecha corta para la columna "Modificado" — sin dependencia de chrono
/// (no la trae esta crate), alcanza con glib (ya viene con gtk4-rs).
pub fn format_modified(unix_ms: i64) -> String {
    if unix_ms <= 0 {
        return String::new();
    }
    let secs = unix_ms / 1000;
    let Ok(d) = gtk::glib::DateTime::from_unix_local(secs) else { return String::new() };
    let fmt = |f: &str| d.format(f).map(|s| s.to_string()).unwrap_or_default();
    match date_format_id() {
        1 => fmt("%Y-%m-%d %H:%M"),
        2 => fmt("%m/%d/%Y %I:%M %p"),
        3 => {
            let today = gtk::glib::DateTime::now_local().ok();
            let days_ago = today.map(|t| {
                let (a, b) = (t.ymd(), d.ymd());
                let jd = |(y, m, dd): (i32, i32, i32)| gtk::glib::DateTime::from_local(y, m, dd, 0, 0, 0.0).map(|x| x.to_unix() / 86400).unwrap_or(0);
                jd(a) - jd(b)
            });
            match days_ago {
                Some(0) => format!("{} {}", crate::i18n::tr("Hoy"), fmt("%H:%M")),
                Some(1) => format!("{} {}", crate::i18n::tr("Ayer"), fmt("%H:%M")),
                Some(2..=6) => format!("{} {}", fmt("%A"), fmt("%H:%M")),
                _ => fmt("%d/%m/%Y %H:%M"),
            }
        }
        _ => fmt("%d/%m/%Y %H:%M"),
    }
}

/// Fecha larga para Propiedades ("—" cuando no hay dato).
pub fn format_ts(unix_ms: i64) -> String {
    if unix_ms <= 0 {
        return "-".to_string();
    }
    let secs = unix_ms / 1000;
    gtk::glib::DateTime::from_unix_local(secs)
        .ok()
        .map(|d| d.format("%Y-%m-%d %H:%M").unwrap_or_default().to_string())
        .unwrap_or_else(|| "-".to_string())
}
