//! Escala de la interfaz según el tamaño de letra y los DPI del sistema: los tamaños fijos en
//! píxeles (columnas, íconos del panel lateral) se multiplican por esto para que no queden
//! chicos o cortados cuando el usuario agranda la letra en KDE.

use gtk::prelude::*;

/// 1.0 con la letra por defecto (10 pt a 96 DPI); proporcional a partir de ahí.
pub fn ui_scale() -> f64 {
    let Some(settings) = gtk::Settings::default() else { return 1.0 };
    let pt = settings
        .gtk_font_name()
        .map(|n| gtk::pango::FontDescription::from_string(&n).size() as f64 / gtk::pango::SCALE as f64)
        .filter(|p| *p > 0.0)
        .unwrap_or(10.0);
    let dpi = match settings.gtk_xft_dpi() {
        d if d > 0 => d as f64 / 1024.0,
        _ => 96.0,
    };
    (pt / 10.0 * dpi / 96.0).clamp(0.8, 3.0)
}

/// Un tamaño en píxeles pensado para la letra por defecto, ya escalado.
pub fn px(n: i32) -> i32 {
    (n as f64 * ui_scale()).round() as i32
}
