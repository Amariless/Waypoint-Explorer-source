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

/// Fecha corta para la columna "Modificado" — sin dependencia de chrono
/// (no la trae esta crate), alcanza con glib (ya viene con gtk4-rs).
pub fn format_modified(unix_ms: i64) -> String {
    if unix_ms <= 0 {
        return String::new();
    }
    let secs = unix_ms / 1000;
    gtk::glib::DateTime::from_unix_local(secs)
        .ok()
        .and_then(|d| d.format("%d/%m/%Y %H:%M").ok())
        .map(|s| s.to_string())
        .unwrap_or_default()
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
