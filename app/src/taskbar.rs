// Avisos al escritorio mientras corre una copia/movida larga: barra de progreso sobre el
// ícono de la barra de tareas (la interfaz "Unity Launcher API", que Plasma entiende) y una
// notificación al terminar si la ventana no está al frente.
use gtk::prelude::*;

const DESKTOP_ID: &str = "com.waypoint.explorer.desktop";

/// `Some(fracción 0.0..=1.0)` muestra/actualiza el progreso; `None` lo esconde.
pub fn set_progress(fraction: Option<f64>) {
    let Ok(conn) = gtk::gio::bus_get_sync(gtk::gio::BusType::Session, gtk::gio::Cancellable::NONE) else { return };
    let props = gtk::glib::VariantDict::new(None);
    props.insert("progress", fraction.unwrap_or(0.0));
    props.insert("progress-visible", fraction.is_some());
    // Tupla (s a{sv}) armada con las variantes tal cual (un `to_variant()` de tupla
    // envolvería el diccionario en un "v" y Plasma no lo reconocería).
    let params = gtk::glib::Variant::tuple_from_iter([format!("application://{DESKTOP_ID}").to_variant(), props.end()]);
    let _ = conn.emit_signal(None, "/com/canonical/unity/launcherentry/1", "com.canonical.Unity.LauncherEntry", "Update", Some(&params));
}

/// Notificación del escritorio (solo si hay una `Application` corriendo).
pub fn notify(title: &str, body: &str) {
    let n = gtk::gio::Notification::new(title);
    n.set_body(Some(body));
    relm4::main_application().send_notification(Some("waypoint-op-done"), &n);
}
