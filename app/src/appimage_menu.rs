// «Añadir al menú de aplicaciones» para quien usa el AppImage. Un AppImage no se instala: sin esto no
// aparece en el menú ni en el buscador del escritorio. Crea el `.desktop` en ~/.local/share/applications
// (con la ruta del archivo .AppImage en `Exec`) y se puede quitar desde Preferencias > Sistema. El
// ícono ya lo deja `app_icon::install_taskbar_icon_best_effort` en cada arranque.
// Se ofrece una sola vez (pref `appimage_menu_asked`).
use std::path::PathBuf;

use gtk::prelude::*;
use relm4::gtk;

use crate::i18n::tr;

const DESKTOP_TEMPLATE: &str = include_str!("../../packaging/com.waypoint.explorer.desktop");

/// Ruta del archivo `.AppImage` que está corriendo; `None` si no es un AppImage.
pub fn appimage_path() -> Option<PathBuf> {
    std::env::var_os("APPIMAGE").map(PathBuf::from).filter(|p| p.is_file())
}

fn desktop_path() -> Option<PathBuf> {
    let data = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))?;
    Some(data.join("applications/com.waypoint.explorer.desktop"))
}

/// Ruta entre comillas como pide la especificación de `.desktop` (Exec).
fn exec_quote(path: &std::path::Path) -> String {
    let mut out = String::from("\"");
    for c in path.to_string_lossy().chars() {
        if matches!(c, '"' | '`' | '$' | '\\') {
            out.push('\\');
        }
        out.push(c);
    }
    out.push('"');
    out
}

/// El texto del `.desktop` para ese AppImage.
fn desktop_text(image: &std::path::Path) -> String {
    let mut out = String::new();
    for line in DESKTOP_TEMPLATE.lines() {
        if line.starts_with("Exec=") {
            out.push_str(&format!("Exec={} %U\n", exec_quote(image)));
        } else {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

/// ¿Ya está en el menú, apuntando a este mismo AppImage?
pub fn is_added() -> bool {
    let (Some(path), Some(image)) = (desktop_path(), appimage_path()) else { return false };
    std::fs::read_to_string(path).is_ok_and(|t| t.contains(&format!("Exec={} ", exec_quote(&image))))
}

pub fn add() -> Result<(), String> {
    let image = appimage_path().ok_or("No es un AppImage")?;
    let path = desktop_path().ok_or("Sin carpeta personal")?;
    std::fs::create_dir_all(path.parent().ok_or("Ruta inválida")?).map_err(|e| e.to_string())?;
    std::fs::write(&path, desktop_text(&image)).map_err(|e| e.to_string())?;
    crate::app_icon::install_taskbar_icon_best_effort();
    refresh_menu();
    Ok(())
}

/// Solo quita lo que este AppImage creó (no toca un `.desktop` de otra instalación).
pub fn remove() -> Result<(), String> {
    let path = desktop_path().ok_or("Sin carpeta personal")?;
    if is_added() {
        std::fs::remove_file(&path).map_err(|e| e.to_string())?;
        refresh_menu();
    }
    Ok(())
}

fn refresh_menu() {
    if let Some(dir) = desktop_path().and_then(|p| p.parent().map(|d| d.to_path_buf())) {
        let _ = std::process::Command::new("update-desktop-database").arg("-q").arg(dir).spawn();
    }
}

/// La tarjeta de oferta. Solo aparece en un AppImage que no está en el menú y que no se ofreció antes.
pub fn offer_card() -> gtk::Revealer {
    let revealer = gtk::Revealer::new();
    revealer.set_halign(gtk::Align::Center);
    revealer.set_transition_type(gtk::RevealerTransitionType::SlideUp);
    revealer.set_transition_duration(140);
    if appimage_path().is_none() || is_added() || crate::preferences::load().appimage_menu_asked {
        return revealer;
    }
    let title = gtk::Label::new(Some(tr("¿Añadir Waypoint Explorer al menú de aplicaciones?")));
    title.add_css_class("update-title");
    title.set_xalign(0.0);
    title.set_wrap(true);
    title.set_max_width_chars(44);
    let detail = gtk::Label::new(Some(tr("Se puede quitar en Preferencias > Sistema.")));
    detail.add_css_class("dim-label");
    detail.set_xalign(0.0);
    let texts = gtk::Box::new(gtk::Orientation::Vertical, 4);
    texts.append(&title);
    texts.append(&detail);
    let later = gtk::Button::with_label(tr("Ahora no"));
    later.add_css_class("flat");
    let add_btn = gtk::Button::with_label(tr("Añadir"));
    add_btn.add_css_class("suggested-action");
    let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    buttons.set_halign(gtk::Align::End);
    buttons.append(&later);
    buttons.append(&add_btn);
    let body = gtk::Box::new(gtk::Orientation::Vertical, 12);
    body.add_css_class("toast");
    body.add_css_class("toast-update");
    body.append(&texts);
    body.append(&buttons);
    revealer.set_child(Some(&body));
    // Un poco después de abrir, para no competir con la carga de la primera carpeta.
    let weak = revealer.downgrade();
    gtk::glib::timeout_add_local_once(std::time::Duration::from_secs(3), move || {
        if let Some(r) = weak.upgrade() {
            r.set_reveal_child(true);
        }
    });
    let ask_done = {
        let weak = revealer.downgrade();
        move || {
            let mut p = crate::preferences::load();
            p.appimage_menu_asked = true;
            crate::preferences::save(&p);
            if let Some(r) = weak.upgrade() {
                r.set_reveal_child(false);
            }
        }
    };
    later.connect_clicked({
        let done = ask_done.clone();
        move |_| done()
    });
    add_btn.connect_clicked(move |_| {
        let _ = add();
        ask_done();
    });
    revealer
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_exec_lleva_la_ruta_entre_comillas() {
        let text = desktop_text(std::path::Path::new("/home/a b/Waypoint \"x\".AppImage"));
        assert!(text.contains("Exec=\"/home/a b/Waypoint \\\"x\\\".AppImage\" %U\n"));
        assert!(text.contains("Icon=waypoint-explorer"));
        assert_eq!(text.matches("Exec=").count(), 1);
    }
}
