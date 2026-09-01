// Preferencias propias de la versión GTK (no compartidas con la app
// Tauri — esa tiene su propio sistema de temas en CSS). Por ahora solo
// claro/oscuro/sistema, guardado vía el mismo sidecar de siempre pero en
// un archivo aparte.
use explorador_core::sidecar;
use gtk::prelude::*;
use relm4::RelmWidgetExt;
use serde::{Deserialize, Serialize};

const FILE: &str = "gtk_app_prefs.json";

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct AppPrefs {
    /// "system" | "light" | "dark"
    pub theme: String,
}

pub fn load() -> AppPrefs {
    let mut p: AppPrefs = sidecar::load(FILE);
    if p.theme.is_empty() {
        p.theme = "system".to_string();
    }
    p
}

pub fn save(prefs: &AppPrefs) {
    let _ = sidecar::save(FILE, prefs);
}

/// ¿Existe una variante instalada de este tema? Busca la carpeta
/// gtk-4.0 correspondiente en los mismos sitios donde GTK busca temas.
fn theme_variant_exists(name: &str) -> bool {
    let mut dirs = vec!["/usr/share/themes".to_string(), "/usr/local/share/themes".to_string()];
    if let Ok(home) = std::env::var("HOME") {
        dirs.push(format!("{home}/.themes"));
        dirs.push(format!("{home}/.local/share/themes"));
    }
    dirs.iter().any(|d| std::path::Path::new(d).join(name).join("gtk-4.0").is_dir())
}

/// Aplica el tema elegido. Sin libadwaita de por medio, así que no
/// alcanza con pedirle al tema activo su variante oscura vía
/// "prefer-dark-theme" — bajo KDE el tema GTK real (Breeze) no siempre
/// reacciona solo a esa propiedad (bug real reportado: "los temas en
/// apariencia no parecen cambiar nada"; KDE mismo resuelve esto
/// cambiando el NOMBRE del tema entre "Breeze"/"Breeze-Dark" vía
/// kde-gtk-config, no solo la propiedad). Mismo criterio acá: si existe
/// una variante -dark/-Dark instalada del tema base actual, se cambia el
/// nombre del tema directo. "system" no toca nada: se queda con lo que
/// ya esté configurado.
pub fn apply_theme(theme: &str) {
    let Some(settings) = gtk::Settings::default() else { return };
    let current = settings.gtk_theme_name().map(|s| s.to_string()).unwrap_or_default();
    let base = current.strip_suffix("-dark").or_else(|| current.strip_suffix("-Dark")).unwrap_or(&current).to_string();
    match theme {
        "dark" => {
            settings.set_gtk_application_prefer_dark_theme(true);
            for candidate in [format!("{base}-dark"), format!("{base}-Dark")] {
                if theme_variant_exists(&candidate) {
                    settings.set_gtk_theme_name(Some(&candidate));
                    break;
                }
            }
        }
        "light" => {
            settings.set_gtk_application_prefer_dark_theme(false);
            if theme_variant_exists(&base) {
                settings.set_gtk_theme_name(Some(&base));
            }
        }
        _ => {}
    }
}

/// Ventanita de "Apariencia" — tres botones, elegir uno lo aplica y lo
/// guarda al toque (sin un Aceptar/Cancelar aparte, como cualquier
/// selector de tema de sistema).
pub fn show_picker(parent: &gtk::Window) {
    let current = load().theme;
    let win = gtk::Window::builder().transient_for(parent).modal(true).icon_name("explorador-gtk").title("Apariencia").default_width(280).build();
    let body = gtk::Box::new(gtk::Orientation::Vertical, 8);
    body.set_margin_all(16);
    body.append(&gtk::Label::builder().label("Tema").halign(gtk::Align::Start).css_classes(["heading"]).build());

    let group_first = gtk::CheckButton::new();
    for (id, label) in [("system", "Sistema (KDE)"), ("light", "Claro"), ("dark", "Oscuro")] {
        let btn = gtk::CheckButton::with_label(label);
        btn.set_group(Some(&group_first));
        btn.set_active(current == id);
        let win = win.clone();
        btn.connect_toggled(move |b| {
            if b.is_active() {
                apply_theme(id);
                let mut p = load();
                p.theme = id.to_string();
                save(&p);
                win.close();
            }
        });
        body.append(&btn);
    }
    win.set_child(Some(&body));
    win.present();
}

/// Explorador predeterminado / atajo Meta+E — mismos DOS mecanismos
/// totalmente aparte que ya tiene la versión Tauri (ver default_app.rs):
/// xdg-mime decide "Abrir con..."/qué usan otras apps, kglobalaccel decide
/// qué lanza la tecla Meta+E. Ambos usan el MISMO id de .desktop
/// ("com.explorador.app.desktop") que ya instala install.sh para la
/// versión Tauri — tiene sentido mientras esta versión GTK no tenga su
/// propio instalador separado; el día que lo tenga, hay que revisar esto.
pub fn show_default_app_settings(parent: &gtk::Window) {
    use explorador_core::default_app;

    let win = gtk::Window::builder().transient_for(parent).modal(true).icon_name("explorador-gtk").title("Explorador predeterminado").default_width(420).build();
    let body = gtk::Box::new(gtk::Orientation::Vertical, 10);
    body.set_margin_all(16);

    let mime_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let mime_status = gtk::Label::new(None);
    mime_status.set_hexpand(true);
    mime_status.set_halign(gtk::Align::Start);
    let mime_btn = gtk::Button::with_label("Poner como predeterminado");
    mime_row.append(&mime_status);
    mime_row.append(&mime_btn);
    body.append(&mime_row);

    let winkey_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let winkey_status = gtk::Label::new(None);
    winkey_status.set_hexpand(true);
    winkey_status.set_halign(gtk::Align::Start);
    let winkey_btn = gtk::Button::with_label("Asignarme Meta+E");
    winkey_row.append(&winkey_status);
    winkey_row.append(&winkey_btn);
    body.append(&winkey_row);

    let note = gtk::Label::new(Some("Meta+E solo funciona bajo KDE Plasma/KWin (usa kglobalaccel vía D-Bus)."));
    note.add_css_class("dim-label");
    note.add_css_class("caption");
    note.set_wrap(true);
    note.set_halign(gtk::Align::Start);
    body.append(&note);

    let refresh: std::rc::Rc<dyn Fn()> = {
        let mime_status = mime_status.clone();
        let winkey_status = winkey_status.clone();
        std::rc::Rc::new(move || {
            mime_status.set_label(if default_app::is_explorador_default() { "Ya es el predeterminado ✓" } else { "No es el predeterminado" });
            winkey_status.set_label(if default_app::is_win_e_bound_to_explorador() { "Meta+E ya apunta acá ✓" } else { "Meta+E apunta a otra app" });
        })
    };
    refresh();

    {
        let refresh = refresh.clone();
        mime_btn.connect_clicked(move |_| {
            let _ = default_app::set_as_default_file_manager();
            refresh();
        });
    }
    {
        let refresh = refresh.clone();
        winkey_btn.connect_clicked(move |_| {
            let _ = default_app::take_over_win_e_shortcut();
            refresh();
        });
    }

    let close = gtk::Button::with_label("Cerrar");
    close.set_halign(gtk::Align::End);
    close.set_margin_top(6);
    {
        let win = win.clone();
        close.connect_clicked(move |_| win.close());
    }
    body.append(&close);

    win.set_child(Some(&body));
    win.present();
}
