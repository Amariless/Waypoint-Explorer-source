// Novedades de la versión: la ventana que se abre desde el menú y la paleta, y la regla para
// enseñar la tarjeta una sola vez después de actualizar (ver update_notice.rs). El mismo texto,
// en los cinco idiomas, está en CHANGELOG.md.
use gtk::prelude::*;
use relm4::{gtk, RelmWidgetExt};

use crate::i18n::{tr, tr_dyn, trf};

/// Versión que describen los textos de abajo. Al publicar otra, se cambian los dos juntos.
pub const NEWS_VERSION: &str = "1.1.0";

pub const SECTIONS: &[(&str, &[&str])] = &[
    (
        "Tus archivos, más seguros",
        &[
            "Mover, pegar o borrar dentro de un archivo comprimido ya no puede borrar ni pisar otros archivos por error.",
            "Al mover entre discos, el original solo se borra si la copia llegó entera.",
            "Si algo falla o lo cancelas a la mitad, puedes deshacer lo que ya se hizo.",
            "Al borrar duplicados ya no puedes quedarte sin ninguna copia.",
            "Ya se pueden comprimir, extraer y borrar carpetas con decenas de miles de archivos.",
        ],
    ),
    (
        "Se ve mejor",
        &[
            "En menús y listas se marca una sola fila: la que vas a elegir.",
            "El tema oscuro tiene el mismo estilo que el resto del sistema.",
            "Arreglados los textos que no se leían o salían cortados, también en pantallas pequeñas o ampliadas.",
            "«Abrir con» muestra las aplicaciones ordenadas y sin repetir, con una estrella en la predeterminada.",
        ],
    ),
    (
        "Y además",
        &[
            "F6 y F8 vuelven a funcionar como atajos.",
            "Al arrastrar archivos con el tema claro se ve dónde van a caer.",
            "Una carpeta para la que no tienes permiso lo dice, en lugar de parecer vacía.",
        ],
    ),
];

/// ¿Toca avisar de las novedades? Solo a quien ya usaba la app (un primer arranque ve la
/// bienvenida) y una vez por versión.
pub fn pending(seen: &str, welcome_seen: Option<bool>, running: &str) -> bool {
    running == NEWS_VERSION && seen != running && welcome_seen == Some(true)
}

pub fn show(parent: &gtk::Window) {
    let title = trf("Novedades de la versión {}", &[NEWS_VERSION]);
    let win = gtk::Window::builder().transient_for(parent).modal(true).icon_name("waypoint-explorer").title(&title).default_width(480).default_height(660).build();
    crate::screenfit::fit(&win);
    crate::dialogs::slim_titlebar(&win, &title);
    crate::dialogs::bind_escape_to_close(&win);

    let body = gtk::Box::new(gtk::Orientation::Vertical, 6);
    body.set_margin_all(14);
    for (heading, items) in SECTIONS {
        let h = gtk::Label::builder().label(tr_dyn(heading)).xalign(0.0).css_classes(["heading"]).margin_top(6).build();
        body.append(&h);
        for item in *items {
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
            row.append(&gtk::Label::builder().label("•").valign(gtk::Align::Start).css_classes(["dim-label"]).build());
            row.append(&gtk::Label::builder().label(tr_dyn(item)).wrap(true).xalign(0.0).hexpand(true).max_width_chars(52).build());
            body.append(&row);
        }
    }

    let scroll = gtk::ScrolledWindow::new();
    scroll.set_vexpand(true);
    scroll.set_hscrollbar_policy(gtk::PolicyType::Never);
    scroll.set_child(Some(&body));
    let close = gtk::Button::with_label(tr("Cerrar"));
    close.set_halign(gtk::Align::End);
    close.set_margin_all(12);
    {
        let win = win.clone();
        close.connect_clicked(move |_| win.close());
    }
    let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
    root.append(&scroll);
    root.append(&close);
    win.set_child(Some(&root));
    win.present();
    close.grab_focus();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn las_novedades_salen_una_vez_y_solo_a_quien_ya_usaba_la_app() {
        assert!(pending("", Some(true), NEWS_VERSION));
        assert!(!pending(NEWS_VERSION, Some(true), NEWS_VERSION), "ya vistas");
        assert!(!pending("", Some(false), NEWS_VERSION), "primer arranque: ve la bienvenida");
        assert!(!pending("", Some(true), "9.9.9"), "no hay textos para esa versión");
    }

    #[test]
    fn todas_las_novedades_estan_traducidas() {
        for code in ["en", "pt", "fr", "de"] {
            for (heading, items) in SECTIONS {
                for text in std::iter::once(heading).chain(items.iter()) {
                    assert!(crate::i18n::has(code, text), "falta en {code}: {text}");
                }
            }
        }
    }
}
