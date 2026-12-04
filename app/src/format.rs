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

/// Formato de fecha elegido en Preferencias: 0 = día/mes/año, 1 = ISO, 2 = mes/día/año (12 h), 3 = relativo
/// (el de fábrica).
static DATE_FORMAT: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(3);

pub fn set_date_format(code: &str) {
    let n = match code {
        "dmy" => 0,
        "iso" => 1,
        "mdy" => 2,
        _ => 3,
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
    let Ok(d) = gtk::glib::DateTime::from_unix_local(unix_ms / 1000) else { return String::new() };
    let fmt = |f: &str| d.format(f).map(|s| s.to_string()).unwrap_or_default();
    if date_format_id() != 3 {
        return absolute(&d);
    }
    // Relativa: cerca importa la hora; de hace más de una semana, alcanza con el día.
    let days_ago = gtk::glib::DateTime::now_local().ok().map(|t| {
        let midnight = |(y, m, dd): (i32, i32, i32)| gtk::glib::DateTime::from_local(y, m, dd, 12, 0, 0.0).map(|x| x.to_unix() / 86400).unwrap_or(0);
        midnight(t.ymd()) - midnight(d.ymd())
    });
    match days_ago {
        Some(0) => format!("{} {}", crate::i18n::tr("Hoy"), fmt("%H:%M")),
        Some(1) => format!("{} {}", crate::i18n::tr("Ayer"), fmt("%H:%M")),
        Some(2..=6) => {
            let day = fmt("%A");
            let mut chars = day.chars();
            let day = chars.next().map(|c| c.to_uppercase().collect::<String>() + chars.as_str()).unwrap_or_default();
            format!("{day} {}", fmt("%H:%M"))
        }
        _ => fmt("%d/%m/%Y"),
    }
}

/// Fecha completa en el formato elegido (con "Relativa" elegida, día/mes/año).
fn absolute(d: &gtk::glib::DateTime) -> String {
    let f = match date_format_id() {
        1 => "%Y-%m-%d %H:%M",
        2 => "%m/%d/%Y %I:%M %p",
        _ => "%d/%m/%Y %H:%M",
    };
    d.format(f).map(|s| s.to_string()).unwrap_or_default()
}

/// Fecha exacta para Propiedades y el panel de información ("-" cuando no hay dato).
pub fn format_ts(unix_ms: i64) -> String {
    if unix_ms <= 0 {
        return "-".to_string();
    }
    gtk::glib::DateTime::from_unix_local(unix_ms / 1000).ok().map(|d| absolute(&d)).unwrap_or_else(|| "-".to_string())
}
