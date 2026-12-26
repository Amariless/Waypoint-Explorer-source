// Ayudas de la barra de dirección: autocompletado de rutas al escribir y el menú
// de subcarpetas que se abre al hacer clic en la barra entre dos migas de pan.
use gtk::prelude::*;
use relm4::RelmWidgetExt;
use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;
use waypoint_core::fs_ops::natural_cmp;

/// "~" y "~/algo" → ruta dentro de la carpeta personal. Lo demás queda igual.
pub fn expand_tilde(text: &str) -> String {
    let text = text.trim();
    let Some(home) = std::env::var_os("HOME").map(|h| h.to_string_lossy().to_string()) else { return text.to_string() };
    if text == "~" {
        home
    } else if let Some(rest) = text.strip_prefix("~/") {
        format!("{}/{rest}", home.trim_end_matches('/'))
    } else {
        text.to_string()
    }
}

/// Nombres de las SUBCARPETAS de `dir` (ordenadas de forma natural). Los enlaces a
/// carpetas cuentan; los nombres que empiezan con punto solo si `hidden`.
pub fn list_subdirs(dir: &Path, hidden: bool) -> Vec<String> {
    let Ok(read) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut names: Vec<String> = read
        .flatten()
        // El tipo viene con la lectura de la carpeta; solo un enlace pide mirar a dónde apunta.
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir() || (t.is_symlink() && e.path().is_dir())))
        .map(|e| e.file_name().to_string_lossy().to_string())
        .filter(|n| hidden || !n.starts_with('.'))
        .collect();
    names.sort_by(|a, b| natural_cmp(a, b));
    names
}

/// Autocompletado de la barra de dirección: mientras se escribe una ruta, sugiere las
/// carpetas que empiezan igual (con la parte común ya completada en gris). Tab acepta lo
/// que se ve completado, como en una terminal.
#[allow(deprecated)] // GtkEntryCompletion: la única pieza de GTK4 que ya trae esto resuelto
pub fn install_completion(entry: &gtk::Entry) {
    let store = gtk::ListStore::new(&[String::static_type()]);
    let completion = gtk::EntryCompletion::new();
    completion.set_model(Some(&store));
    completion.set_text_column(0);
    completion.set_inline_completion(true);
    completion.set_popup_completion(true);
    completion.set_popup_single_match(false);
    completion.set_minimum_key_length(1);
    entry.set_completion(Some(&completion));

    // La carpeta cuyas subcarpetas están hoy en `store` (para no releer en cada tecla).
    let loaded_dir: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));
    // Al esconder la barra se olvida lo leído: la próxima vez se mira de nuevo.
    {
        let loaded_dir = loaded_dir.clone();
        entry.connect_unmap(move |_| *loaded_dir.borrow_mut() = None);
    }
    entry.connect_changed(move |e| {
        // Cada navegación cambia el texto aunque la barra esté escondida: ahí no se lee nada
        // (en una carpeta de 100.000 archivos era un cuarto del tiempo de abrirla).
        if !e.is_mapped() {
            return;
        }
        let text = expand_tilde(&e.text());
        let Some(slash) = text.rfind('/') else { return };
        let dir = if slash == 0 { "/".to_string() } else { text[..slash].to_string() };
        if loaded_dir.borrow().as_deref() == Some(dir.as_str()) {
            return;
        }
        *loaded_dir.borrow_mut() = Some(dir.clone());
        store.clear();
        let base = if dir == "/" { String::new() } else { dir.clone() };
        // Con "." al principio del nombre se incluyen las ocultas; si no, no estorban.
        let hidden = text[slash + 1..].starts_with('.');
        for name in list_subdirs(Path::new(&dir), hidden).into_iter().take(500) {
            store.set(&store.append(), &[(0, &format!("{base}/{name}/"))]);
        }
    });

    // Tab: aceptar lo completado (mover el cursor al final); nunca saca el foco de la barra.
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    let entry_weak = entry.downgrade();
    keys.connect_key_pressed(move |_, key, _, _| {
        if key != gtk::gdk::Key::Tab && key != gtk::gdk::Key::ISO_Left_Tab {
            return gtk::glib::Propagation::Proceed;
        }
        if let Some(e) = entry_weak.upgrade() {
            if e.selection_bounds().is_some() {
                e.set_position(-1);
            }
        }
        gtk::glib::Propagation::Stop
    });
    entry.add_controller(keys);
}

/// Botón-separador entre dos migas de pan: al hacer clic muestra las subcarpetas de
/// `parent_path` para saltar de lado sin pasar por el panel. `highlight` es la carpeta
/// que ya está en la ruta actual (se marca en negrita).
pub fn crumb_separator(parent_path: String, highlight: Option<String>, hidden: bool, on_navigate: Rc<dyn Fn(String)>) -> gtk::Button {
    let btn = gtk::Button::builder().css_classes(["flat", "crumb-btn", "crumb-sep"]).label("/").build();
    btn.set_tooltip_text(Some(crate::i18n::tr("Carpetas de aquí")));
    let popover = gtk::Popover::new();
    crate::helpers::pin_popover(&popover, &btn);
    popover.set_position(gtk::PositionType::Bottom);
    // Se dibuja de nuevo en cada apertura (las carpetas pueden haber cambiado).
    {
        let popover = popover.clone();
        btn.connect_clicked(move |_| {
            const MAX_SHOWN: usize = 200;
            let names = list_subdirs(Path::new(&parent_path), hidden);
            let list = gtk::Box::new(gtk::Orientation::Vertical, 0);
            list.set_margin_top(4);
            list.set_margin_bottom(4);
            list.set_margin_start(4);
            list.set_margin_end(4);
            if names.is_empty() {
                let none = gtk::Label::new(Some(crate::i18n::tr("Sin subcarpetas")));
                none.add_css_class("dim-label");
                none.set_margin_all(8);
                list.append(&none);
            }
            for name in names.iter().take(MAX_SHOWN) {
                let item = gtk::Button::builder().css_classes(["flat"]).build();
                let lbl = gtk::Label::new(Some(name));
                lbl.set_halign(gtk::Align::Start);
                lbl.set_margin_start(6);
                lbl.set_margin_end(6);
                lbl.set_ellipsize(gtk::pango::EllipsizeMode::End);
                lbl.set_max_width_chars(36);
                if highlight.as_deref() == Some(name.as_str()) {
                    lbl.add_css_class("crumb-btn-last");
                }
                item.set_child(Some(&lbl));
                let target = format!("{}/{name}", parent_path.trim_end_matches('/'));
                let nav = on_navigate.clone();
                let pop = popover.clone();
                item.connect_clicked(move |_| {
                    pop.popdown();
                    nav(target.clone());
                });
                list.append(&item);
            }
            if names.len() > MAX_SHOWN {
                let more = gtk::Label::new(Some(&crate::i18n::tr_dyn(&format!("… y {} más", names.len() - MAX_SHOWN))));
                more.add_css_class("dim-label");
                list.append(&more);
            }
            let scroll = gtk::ScrolledWindow::new();
            scroll.set_child(Some(&list));
            scroll.set_hscrollbar_policy(gtk::PolicyType::Never);
            scroll.set_propagate_natural_height(true);
            scroll.set_propagate_natural_width(true);
            scroll.set_max_content_height(340);
            popover.set_child(Some(&scroll));
            popover.popup();
        });
    }
    btn
}

#[cfg(test)]
#[allow(clippy::items_after_test_module)]
mod tests {
    use super::*;

    #[test]
    fn tilde_se_expande_solo_al_principio() {
        std::env::set_var("HOME", "/home/prueba");
        assert_eq!(expand_tilde("~"), "/home/prueba");
        assert_eq!(expand_tilde("~/Descargas"), "/home/prueba/Descargas");
        assert_eq!(expand_tilde("/tmp/~x"), "/tmp/~x");
        assert_eq!(expand_tilde("~otro"), "~otro");
    }

    #[test]
    fn subcarpetas_naturales_sin_ocultas_ni_archivos() {
        let dir = std::env::temp_dir().join(format!("waypoint-pathbar-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for d in ["d10", "d2", ".oculta", "Zeta"] {
            std::fs::create_dir_all(dir.join(d)).unwrap();
        }
        std::fs::write(dir.join("archivo.txt"), b"x").unwrap();
        assert_eq!(list_subdirs(&dir, false), ["d2", "d10", "Zeta"]);
        assert_eq!(list_subdirs(&dir, true), [".oculta", "d2", "d10", "Zeta"]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

// ───────────────────── migas que se pliegan cuando no caben ─────────────────────
//
// Cada miga (con su "/" delante) vive en una caja `crumb-unit`. Si todas no entran en el ancho
// disponible, las primeras se esconden y aparece un botón "…" (primer hijo, `crumb-ellipsis`) cuyo
// menú lista las carpetas escondidas. Siempre queda un tramo vacío a la derecha para poder
// hacer clic y pasar al modo texto.

/// Ancho que se deja libre a la derecha de las migas (zona de clic para escribir/pegar la ruta).
const CRUMB_FREE_SPACE: i32 = 56;
/// Ancho reservado para el botón "…".
const CRUMB_ELLIPSIS_W: i32 = 34;

/// Una miga con el "/" que la antecede (si lo hay) en una sola caja, para poder esconderlas juntas.
pub fn crumb_unit(sep: Option<gtk::Widget>, btn: &gtk::Button) -> gtk::Box {
    let unit = gtk::Box::new(gtk::Orientation::Horizontal, 2);
    unit.add_css_class("crumb-unit");
    if let Some(sep) = sep {
        unit.append(&sep);
    }
    unit.append(btn);
    unit
}

/// El "/" final (subcarpetas de la carpeta actual): nunca se esconde.
pub fn crumb_tail(sep: &gtk::Button) -> gtk::Box {
    let tail = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    tail.add_css_class("crumb-tail");
    tail.append(sep);
    tail
}

/// Botón "…" con la lista de carpetas anteriores. `ancestors` son todas las migas menos la última,
/// en orden; `fit_crumbs` decide cuáles de esas filas se ven.
pub fn crumb_ellipsis(ancestors: &[(String, String)], on_navigate: Rc<dyn Fn(String)>) -> gtk::Button {
    let btn = gtk::Button::builder().css_classes(["flat", "crumb-btn", "crumb-ellipsis"]).label("…").build();
    btn.set_tooltip_text(Some(crate::i18n::tr("Carpetas anteriores")));
    btn.set_visible(false);
    let popover = gtk::Popover::new();
    let list = gtk::Box::new(gtk::Orientation::Vertical, 0);
    list.set_margin_top(4);
    list.set_margin_bottom(4);
    list.set_margin_start(4);
    list.set_margin_end(4);
    for (label, path) in ancestors {
        let item = gtk::Button::builder().css_classes(["flat"]).build();
        let lbl = gtk::Label::new(Some(label));
        lbl.set_halign(gtk::Align::Start);
        lbl.set_ellipsize(gtk::pango::EllipsizeMode::End);
        lbl.set_max_width_chars(36);
        item.set_child(Some(&lbl));
        item.set_tooltip_text(Some(path));
        let (nav, pop, target) = (on_navigate.clone(), popover.clone(), path.clone());
        item.connect_clicked(move |_| {
            pop.popdown();
            nav(target.clone());
        });
        list.append(&item);
    }
    let scroll = gtk::ScrolledWindow::new();
    scroll.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
    scroll.set_propagate_natural_height(true);
    scroll.set_propagate_natural_width(true);
    scroll.set_max_content_height(360);
    scroll.set_child(Some(&list));
    popover.set_child(Some(&scroll));
    crate::helpers::pin_popover(&popover, &btn);
    popover.set_position(gtk::PositionType::Bottom);
    btn.connect_clicked(move |_| popover.popup());
    btn
}

/// El popover que `crumb_ellipsis` dejó pegado al botón.
fn ellipsis_popover(btn: &gtk::Widget) -> Option<gtk::Popover> {
    let mut child = btn.first_child();
    while let Some(c) = child {
        if let Ok(p) = c.clone().downcast::<gtk::Popover>() {
            return Some(p);
        }
        child = c.next_sibling();
    }
    None
}

fn has_class(w: &gtk::Widget, class: &str) -> bool {
    w.has_css_class(class)
}

/// Esconde las migas de más hasta que el resto entre en el ancho de `host`.
fn fit_crumbs(host: &gtk::Box) {
    let mut ellipsis: Option<gtk::Widget> = None;
    let mut units: Vec<gtk::Widget> = Vec::new();
    let mut tail: Option<gtk::Widget> = None;
    let mut child = host.first_child();
    while let Some(c) = child {
        child = c.next_sibling();
        if has_class(&c, "crumb-ellipsis") {
            ellipsis = Some(c);
        } else if has_class(&c, "crumb-unit") {
            units.push(c);
        } else if has_class(&c, "crumb-tail") {
            tail = Some(c);
        }
    }
    let Some(ellipsis) = ellipsis else { return };
    // Todo visible para poder medir los anchos naturales.
    for u in &units {
        u.set_visible(true);
    }
    ellipsis.set_visible(false);
    let avail = host.width() - CRUMB_FREE_SPACE;
    if avail <= 0 || units.len() < 2 {
        return;
    }
    let nat = |w: &gtk::Widget| w.measure(gtk::Orientation::Horizontal, -1).1;
    let widths: Vec<i32> = units.iter().map(nat).collect();
    let tail_w = tail.as_ref().map(nat).unwrap_or(0);
    let spacing = host.spacing();
    let total: i32 = widths.iter().sum::<i32>() + tail_w + spacing * (units.len() as i32 + 1);
    if total <= avail {
        return;
    }
    // Desde la última hacia atrás: se conservan las que entran junto al "…" y el "/" final.
    let mut used = tail_w + CRUMB_ELLIPSIS_W + spacing * 2;
    let mut first_visible = units.len() - 1;
    // Se suma primero la última (siempre visible) y luego las anteriores mientras quepan.
    used += widths[units.len() - 1] + spacing;
    for i in (0..units.len() - 1).rev() {
        let need = widths[i] + spacing;
        if used + need > avail {
            break;
        }
        used += need;
        first_visible = i;
    }
    if first_visible == 0 {
        return;
    }
    for u in units.iter().take(first_visible) {
        u.set_visible(false);
    }
    ellipsis.set_visible(true);
    // Filas del menú: solo las carpetas que quedaron escondidas.
    if let Some(list) = ellipsis_popover(&ellipsis)
        .and_then(|p| p.child())
        .and_then(|c| c.downcast::<gtk::ScrolledWindow>().ok())
        .and_then(|sw| sw.child()) // el Viewport que GTK arma solo
        .and_then(|vp| vp.first_child()) // la lista (Box)
        .and_then(|list| list.first_child())
    {
        let mut row = Some(list);
        let mut i = 0;
        while let Some(r) = row {
            r.set_visible(i < first_visible);
            row = r.next_sibling();
            i += 1;
        }
    }
}

/// Engancha el ajuste de migas al tamaño de `host`: se recalcula cuando cambia su ancho o cuando se
/// rearman las migas (el primer hijo es otro).
pub fn install_crumb_fit(host: &gtk::Box) {
    let state: Rc<RefCell<(i32, Option<gtk::Widget>)>> = Rc::new(RefCell::new((0, None)));
    crate::helpers::after_each_frame(host, move |w_| {
        let Some(h) = w_.downcast_ref::<gtk::Box>() else { return };
        let w = h.width();
        if w > 0 && h.is_mapped() {
            let first = h.first_child();
            let mut st = state.borrow_mut();
            if st.0 != w || st.1 != first {
                st.0 = w;
                st.1 = first;
                drop(st);
                fit_crumbs(h);
            }
        }
    });
}
