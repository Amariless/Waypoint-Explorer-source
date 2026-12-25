// Diálogos chicos construidos a mano (no `gtk::AlertDialog` nativo — así
// se ve/actúa igual en cualquier versión de GTK, y queda consistente con
// el resto de la app) — ventana modal transitoria a la principal, sin
// decoración de sistema.
use waypoint_core::fs_ops;
use gtk::prelude::*;
use relm4::RelmWidgetExt;

pub(crate) fn modal_window(parent: &gtk::Window, title: &str) -> gtk::Window {

    let win = gtk::Window::builder()
        .transient_for(parent)
        .modal(true)
        // Sin esto, KWin le dibuja el ícono genérico de GTK arriba a la
        // izquierda en vez del de la app — pedido real: "las ventanas
        // extra... siguen teniendo el ícono arriba a la izquierda
        // predeterminado, no de la app". Mismo nombre que ya instala
        // app_icon::install_taskbar_icon_best_effort() al arrancar.
        .icon_name("waypoint-explorer")
        .title(crate::i18n::tr_dyn(title))
        .default_width(360)
        .resizable(false)
        .build();
    // La misma barra delgada de la ventana principal en todas las ventanitas.
    slim_titlebar(&win, &crate::i18n::tr_dyn(title));
    bind_escape_to_close(&win);
    win
}

/// Escape cierra — pedido real (revisión de comodidad): "Escape no cierra
/// ningún diálogo salvo la vista previa nueva". `gtk::Window` no lo trae
/// de fábrica (a diferencia de un `gtk::Dialog`, que esta app no usa a
/// propósito, ver el comentario de arriba del todo). Un solo helper acá
/// en vez de repetir esto en cada ventana suelta de este archivo y de
/// icon_theme_dialog.rs/rules_dialog.rs/utility_dialogs.rs/preferences.rs.
///
/// De paso, `set_destroy_with_parent(true)` — bug real reportado: "al
/// cerrar la ventana principal pero dejar una secundaria (como configs o
/// atajos) abierta, esta secundaria se queda abierta y crashea". Causa
/// real: ninguna de estas ventanas sueltas se registra en la
/// `gtk::Application` (son `gtk::Window` comunes, no
/// `gtk::ApplicationWindow`) — cuando la ventana PRINCIPAL (la única que
/// sí cuenta para el ciclo de vida de la app) se cierra, GTK da por
/// terminada la aplicación y el bucle principal se apaga con la
/// secundaria todavía viva en pantalla, sin nadie más bombeando eventos
/// para ella — de ahí el crash al salir. `destroy-with-parent` (junto
/// con `transient_for`, que estas ventanas ya seteaban de por sí) hace
/// que GTK las cierre solas en cascada apenas se cierra la ventana de la
/// que dependen, en vez de dejarlas huérfanas. Como este helper YA se
/// llama desde cada una de esas ventanas sueltas, alcanza con agregarlo
/// acá una sola vez.
/// Barra de título delgada, igual a la de la ventana principal: el título a la
/// izquierda y un botón de cerrar, sin la barra alta del sistema.
pub fn slim_titlebar(win: &gtk::Window, title: &str) -> gtk::Box {
    let bar = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    bar.add_css_class("waypoint-headerbar");
    let label = gtk::Label::new(Some(title));
    label.add_css_class("prefs-title");
    label.set_hexpand(true);
    label.set_xalign(0.0);
    label.set_margin_start(6);
    label.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
    bar.append(&label);
    {
        let label = label.clone();
        win.connect_title_notify(move |w| label.set_label(w.title().as_deref().unwrap_or("")));
    }
    let close = gtk::Button::from_icon_name("window-close-symbolic");
    close.add_css_class("flat");
    close.set_valign(gtk::Align::Center);
    let w = win.clone();
    close.connect_clicked(move |_| w.close());
    bar.append(&close);
    let handle = gtk::WindowHandle::new();
    handle.set_child(Some(&bar));
    win.set_titlebar(Some(&handle));
    bar
}

/// La barra delgada con botón de maximizar, para las ventanas que muestran contenido (vista
/// previa, diferencias). Sus botones no toman el foco: Espacio y las flechas son de la ventana.
pub fn viewer_titlebar(win: &gtk::Window, title: &str) {
    let bar = slim_titlebar(win, title);
    let maximize = gtk::Button::from_icon_name("window-maximize-symbolic");
    maximize.add_css_class("flat");
    maximize.set_valign(gtk::Align::Center);
    maximize.set_tooltip_text(Some(crate::i18n::tr("Maximizar")));
    let w = win.clone();
    maximize.connect_clicked(move |_| w.set_maximized(!w.is_maximized()));
    if let Some(close) = bar.last_child() {
        bar.insert_child_after(&maximize, close.prev_sibling().as_ref());
        close.set_focusable(false);
    }
    maximize.set_focusable(false);
}

pub fn bind_escape_to_close(win: &gtk::Window) {
    win.set_destroy_with_parent(true);
    let key = gtk::EventControllerKey::new();
    let win2 = win.clone();
    key.connect_key_pressed(move |_, key, _, _| {
        if key == gtk::gdk::Key::Escape {
            win2.close();
            gtk::glib::Propagation::Stop
        } else {
            gtk::glib::Propagation::Proceed
        }
    });
    win.add_controller(key);
}

/// Pide un texto (nombre nuevo, nombre de carpeta/archivo...) — Enter en
/// el campo equivale a apretar "Aceptar".
pub fn prompt_text(parent: &gtk::Window, title: &str, label: &str, initial: &str, on_confirm: impl Fn(String) + 'static) {
    prompt(parent, title, label, initial, -1, on_confirm);
}

/// Como `prompt_text`, para el nombre de un archivo o carpeta: en un archivo queda seleccionado
/// el nombre sin la extensión; en una carpeta, todo.
pub fn prompt_file_name(parent: &gtk::Window, title: &str, label: &str, initial: &str, is_dir: bool, on_confirm: impl Fn(String) + 'static) {
    let (stem, ext) = fs_ops::split_name(initial, is_dir);
    let select = if ext.is_some() { stem.chars().count() as i32 } else { -1 };
    prompt(parent, title, label, initial, select, on_confirm);
}

/// `select` = cuántos caracteres quedan seleccionados desde el principio (-1 = todo).
fn prompt(parent: &gtk::Window, title: &str, label: &str, initial: &str, select: i32, on_confirm: impl Fn(String) + 'static) {
    let (title, label) = (crate::i18n::tr_dyn(title), crate::i18n::tr_dyn(label));
    let (title, label) = (title.as_str(), label.as_str());
    let win = modal_window(parent, title);
    let body = gtk::Box::new(gtk::Orientation::Vertical, 10);
    body.set_margin_all(12);

    let lbl = gtk::Label::new(Some(label));
    lbl.set_halign(gtk::Align::Start);
    body.append(&lbl);

    let entry = gtk::Entry::new();
    entry.set_text(initial);
    entry.set_activates_default(true);
    body.append(&entry);

    let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    buttons.set_halign(gtk::Align::End);
    let cancel = gtk::Button::with_label(crate::i18n::tr("Cancelar"));
    let accept = gtk::Button::with_label(crate::i18n::tr("Aceptar"));
    accept.add_css_class("suggested-action");
    buttons.append(&cancel);
    buttons.append(&accept);
    body.append(&buttons);

    win.set_child(Some(&body));
    win.set_default_widget(Some(&accept));

    {
        let win = win.clone();
        cancel.connect_clicked(move |_| win.close());
    }
    {
        let on_confirm = std::rc::Rc::new(on_confirm);
        let commit = {
            let win = win.clone();
            let entry = entry.clone();
            move || {
                let text = entry.text().to_string();
                if !text.trim().is_empty() {
                    on_confirm(text);
                }
                win.close();
            }
        };
        let commit = std::rc::Rc::new(commit);
        let c1 = commit.clone();
        accept.connect_clicked(move |_| c1());
        entry.connect_activate(move |_| commit());
    }

    win.present();
    entry.grab_focus();
    entry.select_region(0, select);
}

/// Renombrado en lote — pedido real: "no hay renombrado en lote" (F2
/// sobre varios archivos seleccionados solo renombraba el primero,
/// ignorando el resto). Vista previa en vivo (nombre viejo -> nombre
/// nuevo) que se recalcula en cada tecla, vía fs_ops::batch_rename_preview
/// — el renombrado de VERDAD lo hace `on_confirm` (main.rs, con el nombre
/// base ya elegido), acá solo se arma la UI.
pub fn batch_rename(parent: &gtk::Window, paths: Vec<String>, on_confirm: impl Fn(fs_ops::BatchRule) + 'static) {
    use fs_ops::{BatchRule, CaseMode};
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    let win = gtk::Window::builder()
        .transient_for(parent)
        .modal(true)
        .icon_name("waypoint-explorer")
        .title(crate::i18n::tr("Renombrar en lote"))
        .default_width(520)
        .default_height(560)
        .build();
    crate::screenfit::fit(&win);
    bind_escape_to_close(&win);
    slim_titlebar(&win, crate::i18n::tr("Renombrar en lote"));

    let body = gtk::Box::new(gtk::Orientation::Vertical, 10);
    body.set_margin_all(12);

    let lbl = gtk::Label::new(Some(&crate::i18n::tr_dyn(&format!("{} elementos seleccionados. Elige cómo cambiar sus nombres:", paths.len()))));
    lbl.set_halign(gtk::Align::Start);
    lbl.set_wrap(true);
    body.append(&lbl);

    // Selector de modo (botones en línea) y una página de opciones por modo.
    let modes = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    modes.add_css_class("prefs-seg");
    modes.set_halign(gtk::Align::Start);
    let stack = gtk::Stack::new();
    stack.set_hhomogeneous(false);
    let mode_ids = ["num", "replace", "case", "affix"];
    let mut first: Option<gtk::ToggleButton> = None;
    for (id, label) in mode_ids.iter().zip(["Numerar", "Buscar y reemplazar", "Mayúsculas", "Prefijo y sufijo"]) {
        let b = gtk::ToggleButton::with_label(crate::i18n::tr(label));
        b.set_focus_on_click(false);
        if let Some(f) = &first {
            b.set_group(Some(f));
        } else {
            b.set_active(true);
            first = Some(b.clone());
        }
        let stack = stack.clone();
        let id = id.to_string();
        b.connect_toggled(move |b| {
            if b.is_active() {
                stack.set_visible_child_name(&id);
            }
        });
        modes.append(&b);
    }
    body.append(&modes);

    let field = |label: &str, w: &gtk::Widget| -> gtk::Box {
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let l = gtk::Label::new(Some(&crate::i18n::tr_dyn(label)));
        l.set_xalign(0.0);
        l.set_width_chars(14);
        row.append(&l);
        w.set_hexpand(true);
        row.append(w);
        row
    };

    // Numerar
    let num_page = gtk::Box::new(gtk::Orientation::Vertical, 8);
    let num_base = gtk::Entry::new();
    num_base.set_text(crate::i18n::tr("Nuevo nombre"));
    let num_start = gtk::SpinButton::with_range(0.0, 99999.0, 1.0);
    num_start.set_value(1.0);
    let num_pad = gtk::SpinButton::with_range(0.0, 6.0, 1.0);
    num_pad.set_value(0.0);
    num_page.append(&field("Nombre base", num_base.upcast_ref()));
    num_page.append(&field("Empezar en", num_start.upcast_ref()));
    num_page.append(&field("Dígitos (ceros)", num_pad.upcast_ref()));
    stack.add_named(&num_page, Some("num"));

    // Buscar y reemplazar
    let rep_page = gtk::Box::new(gtk::Orientation::Vertical, 8);
    let rep_find = gtk::Entry::new();
    let rep_with = gtk::Entry::new();
    let rep_ci = gtk::CheckButton::with_label(crate::i18n::tr("Ignorar mayúsculas y minúsculas"));
    rep_ci.set_active(true);
    rep_page.append(&field("Buscar", rep_find.upcast_ref()));
    rep_page.append(&field("Reemplazar por", rep_with.upcast_ref()));
    rep_page.append(&rep_ci);
    stack.add_named(&rep_page, Some("replace"));

    // Mayúsculas
    let case_page = gtk::Box::new(gtk::Orientation::Vertical, 4);
    let case_group: Rc<RefCell<Vec<(CaseMode, gtk::CheckButton)>>> = Rc::new(RefCell::new(Vec::new()));
    for (mode, label) in [(CaseMode::Lower, "todo en minúsculas"), (CaseMode::Upper, "TODO EN MAYÚSCULAS"), (CaseMode::Title, "Cada Palabra Con Mayúscula"), (CaseMode::Sentence, "Solo la primera letra")] {
        let c = gtk::CheckButton::with_label(crate::i18n::tr(label));
        if let Some((_, g)) = case_group.borrow().first() {
            c.set_group(Some(g));
        } else {
            c.set_active(true);
        }
        case_page.append(&c);
        case_group.borrow_mut().push((mode, c));
    }
    stack.add_named(&case_page, Some("case"));

    // Prefijo y sufijo
    let aff_page = gtk::Box::new(gtk::Orientation::Vertical, 8);
    let aff_pre = gtk::Entry::new();
    let aff_suf = gtk::Entry::new();
    aff_page.append(&field("Antes del nombre", aff_pre.upcast_ref()));
    aff_page.append(&field("Después del nombre", aff_suf.upcast_ref()));
    stack.add_named(&aff_page, Some("affix"));
    body.append(&stack);

    let rule: Rc<dyn Fn() -> BatchRule> = {
        let (stack, num_base, num_start, num_pad) = (stack.clone(), num_base.clone(), num_start.clone(), num_pad.clone());
        let (rep_find, rep_with, rep_ci) = (rep_find.clone(), rep_with.clone(), rep_ci.clone());
        let (aff_pre, aff_suf) = (aff_pre.clone(), aff_suf.clone());
        let case_group = case_group.clone();
        Rc::new(move || match stack.visible_child_name().as_deref() {
            Some("replace") => BatchRule::Replace { find: rep_find.text().to_string(), with: rep_with.text().to_string(), ignore_case: rep_ci.is_active() },
            Some("case") => BatchRule::Case(case_group.borrow().iter().find(|(_, c)| c.is_active()).map(|(m, _)| *m).unwrap_or(CaseMode::Lower)),
            Some("affix") => BatchRule::Affix { prefix: aff_pre.text().to_string(), suffix: aff_suf.text().to_string() },
            _ => BatchRule::Numbered { base: num_base.text().to_string(), start: num_start.value() as u32, pad: num_pad.value() as usize },
        })
    };

    let preview_lbl = gtk::Label::new(Some(crate::i18n::tr("Vista previa:")));
    preview_lbl.set_halign(gtk::Align::Start);
    preview_lbl.add_css_class("dim-label");
    preview_lbl.add_css_class("caption");
    preview_lbl.set_margin_top(6);
    body.append(&preview_lbl);

    let scroll = gtk::ScrolledWindow::new();
    scroll.set_vexpand(true);
    scroll.set_min_content_height(160);
    let preview_list = gtk::Box::new(gtk::Orientation::Vertical, 2);
    scroll.set_child(Some(&preview_list));
    body.append(&scroll);

    let status = gtk::Label::new(None);
    status.set_halign(gtk::Align::Start);
    status.set_wrap(true);
    body.append(&status);

    let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    buttons.set_halign(gtk::Align::End);
    buttons.set_margin_top(8);
    let cancel = gtk::Button::with_label(crate::i18n::tr("Cancelar"));
    let accept = gtk::Button::with_label(crate::i18n::tr("Renombrar"));
    accept.add_css_class("suggested-action");
    buttons.append(&cancel);
    buttons.append(&accept);
    body.append(&buttons);

    // Vista previa en vivo; marca en rojo lo que choca (con otro del lote o con un archivo
    // que ya existe) y no deja aceptar mientras haya choques o no cambie nada.
    let refresh: Rc<dyn Fn()> = {
        let (preview_list, status, accept, paths, rule) = (preview_list.clone(), status.clone(), accept.clone(), paths.clone(), rule.clone());
        Rc::new(move || {
            while let Some(c) = preview_list.first_child() {
                preview_list.remove(&c);
            }
            let new_names = fs_ops::batch_names(&paths, &rule());
            let dir = std::path::Path::new(&paths[0]).parent().map(|p| p.to_path_buf()).unwrap_or_default();
            let own: std::collections::HashSet<String> = paths.iter().filter_map(|p| std::path::Path::new(p).file_name().map(|n| n.to_string_lossy().to_string())).collect();
            let mut counts = std::collections::HashMap::new();
            for n in &new_names {
                *counts.entry(n.clone()).or_insert(0usize) += 1;
            }
            let (mut clashes, mut changed) = (0usize, 0usize);
            for (old_path, new_name) in paths.iter().zip(new_names.iter()) {
                let old_name = std::path::Path::new(old_path).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                let clash = new_name.is_empty() || new_name.contains('/') || counts[new_name] > 1 || (!own.contains(new_name) && dir.join(new_name).exists());
                if clash {
                    clashes += 1;
                }
                if *new_name != old_name {
                    changed += 1;
                }
                let row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
                let old_lbl = gtk::Label::new(Some(&old_name));
                old_lbl.set_halign(gtk::Align::Start);
                old_lbl.set_ellipsize(gtk::pango::EllipsizeMode::End);
                old_lbl.set_max_width_chars(28);
                old_lbl.set_width_chars(28);
                old_lbl.set_xalign(0.0);
                old_lbl.add_css_class("dim-label");
                row.append(&old_lbl);
                row.append(&gtk::Image::from_icon_name("pan-end-symbolic"));
                let new_lbl = gtk::Label::new(Some(new_name));
                new_lbl.set_halign(gtk::Align::Start);
                new_lbl.set_ellipsize(gtk::pango::EllipsizeMode::End);
                if clash {
                    new_lbl.add_css_class("error");
                }
                row.append(&new_lbl);
                preview_list.append(&row);
            }
            if clashes > 0 {
                status.set_text(&if clashes == 1 {
                    crate::i18n::tr("1 nombre choca con otro archivo o queda vacío.").to_string()
                } else {
                    crate::i18n::tr_dyn(&format!("{clashes} nombres chocan con otro archivo o quedan vacíos."))
                });
                status.add_css_class("error");
            } else if changed == 0 {
                status.set_text(crate::i18n::tr("Con estas opciones ningún nombre cambia."));
                status.remove_css_class("error");
            } else {
                status.set_text(&if changed == 1 {
                    crate::i18n::tr("Se va a renombrar 1 elemento.").to_string()
                } else {
                    crate::i18n::tr_dyn(&format!("Se van a renombrar {changed} elementos."))
                });
                status.remove_css_class("error");
            }
            accept.set_sensitive(clashes == 0 && changed > 0);
        })
    };
    refresh();
    {
        let r = refresh.clone();
        stack.connect_visible_child_name_notify(move |_| r());
    }
    for e in [&num_base, &rep_find, &rep_with, &aff_pre, &aff_suf] {
        let r = refresh.clone();
        e.connect_changed(move |_| r());
    }
    for sp in [&num_start, &num_pad] {
        let r = refresh.clone();
        sp.connect_value_changed(move |_| r());
    }
    {
        let r = refresh.clone();
        rep_ci.connect_toggled(move |_| r());
    }
    for (_, c) in case_group.borrow().iter() {
        let r = refresh.clone();
        c.connect_toggled(move |_| r());
    }

    win.set_child(Some(&body));
    win.set_default_widget(Some(&accept));

    {
        let win = win.clone();
        cancel.connect_clicked(move |_| win.close());
    }
    {
        let win = win.clone();
        let done = Cell::new(false);
        accept.connect_clicked(move |_| {
            if !done.replace(true) {
                on_confirm(rule());
            }
            win.close();
        });
    }

    win.present();
    num_base.grab_focus();
    num_base.select_region(0, -1);
}

/// Si renombrar `path` a `new_name` cambia la extensión (sin contar mayúsculas).
pub fn changes_extension(path: &str, new_name: &str) -> bool {
    let ext = |p: &str| std::path::Path::new(p).extension().map(|e| e.to_string_lossy().to_lowercase());
    ext(path) != ext(new_name)
}

/// «No volver a preguntar»: vale hasta que se cierre la app (todas las ventanas).
static EXTENSION_UNASKED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Pregunta si se quiere cambiar la extensión y, si es que sí, llama a `on_yes`.
pub fn ask_extension_change(parent: &gtk::Window, path: &str, new_name: &str, on_yes: impl Fn() + 'static) {
    use std::sync::atomic::Ordering::Relaxed;
    if EXTENSION_UNASKED.load(Relaxed) {
        on_yes();
        return;
    }
    let old_name = std::path::Path::new(path).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let win = modal_window(parent, crate::i18n::tr("Cambiar extensión"));
    let body = gtk::Box::new(gtk::Orientation::Vertical, 12);
    body.set_margin_all(12);
    let lbl = gtk::Label::new(Some(&crate::i18n::trf("¿Cambiar la extensión de «{}» a «{}»?", &[&old_name, new_name])));
    lbl.set_wrap(true);
    lbl.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    lbl.set_max_width_chars(48);
    lbl.set_xalign(0.0);
    body.append(&lbl);
    let again = gtk::CheckButton::with_label(crate::i18n::tr("No volver a preguntar en esta sesión"));
    body.append(&again);
    let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    buttons.set_halign(gtk::Align::End);
    let cancel = gtk::Button::with_label(crate::i18n::tr("Cancelar"));
    let accept = gtk::Button::with_label(crate::i18n::tr("Cambiar"));
    accept.add_css_class("suggested-action");
    buttons.append(&cancel);
    buttons.append(&accept);
    body.append(&buttons);
    win.set_child(Some(&body));
    win.set_default_widget(Some(&accept));
    {
        let win = win.clone();
        cancel.connect_clicked(move |_| win.close());
    }
    {
        let win = win.clone();
        accept.connect_clicked(move |_| {
            // Solo cuenta si se aceptó: marcar y cancelar no debe dejar cambios sin preguntar.
            EXTENSION_UNASKED.store(again.is_active(), Relaxed);
            on_yes();
            win.close();
        });
    }
    win.present();
    accept.grab_focus();
}

/// Confirmación simple sí/no, con el botón de confirmar en rojo cuando
/// `danger` (mismo criterio que `confirmDialog` de la versión web: borrar
/// sí, restaurar no).
pub fn confirm(parent: &gtk::Window, title: &str, message: &str, confirm_label: &str, danger: bool, on_confirm: impl Fn() + 'static) {
    let (title, message, confirm_label) = (crate::i18n::tr_dyn(title), crate::i18n::tr_dyn(message), crate::i18n::tr_dyn(confirm_label));
    let (title, message, confirm_label) = (title.as_str(), message.as_str(), confirm_label.as_str());
    let win = modal_window(parent, title);
    let body = gtk::Box::new(gtk::Orientation::Vertical, 10);
    body.set_margin_all(12);

    let lbl = gtk::Label::new(Some(&crate::i18n::tr_dyn(message)));
    lbl.set_wrap(true);
    lbl.set_halign(gtk::Align::Start);
    body.append(&lbl);

    let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    buttons.set_halign(gtk::Align::End);
    let cancel = gtk::Button::with_label(crate::i18n::tr("Cancelar"));
    let accept = gtk::Button::with_label(confirm_label);
    accept.add_css_class(if danger { "destructive-action" } else { "suggested-action" });
    buttons.append(&cancel);
    buttons.append(&accept);
    body.append(&buttons);

    win.set_child(Some(&body));
    // Pedido real (revisión de comodidad): "Enter confirma en algunos
    // diálogos (renombrar) pero no hace nada en otros (confirmar
    // eliminar)" — mismo criterio que prompt_text: un único botón
    // afirmativo, Enter lo dispara.
    win.set_default_widget(Some(&accept));

    {
        let win = win.clone();
        cancel.connect_clicked(move |_| win.close());
    }
    {
        let win = win.clone();
        accept.connect_clicked(move |_| {
            on_confirm();
            win.close();
        });
    }

    win.present();
}

/// Como `confirm`, pero con DOS acciones no destructivas además de
/// Cancelar — pedido real: "copiar/mover nunca pregunta si reemplazar".
/// Usado por AppMsg::Paste cuando el destino ya tiene algo con el mismo
/// nombre: "Reemplazar" (destructivo, manda lo viejo a la papelera
/// primero) vs "Mantener los dos" (el comportamiento de siempre,
/// auto-renombra) — ninguno de los dos botones cierra sin elegir, a
/// diferencia de `confirm` que solo tiene un botón afirmativo.
pub fn confirm_two_choices(
    parent: &gtk::Window,
    title: &str,
    message: &str,
    choice_a_label: &str,
    on_choice_a: impl Fn() + 'static,
    choice_b_label: &str,
    on_choice_b: impl Fn() + 'static,
) {
    let win = modal_window(parent, title);
    let body = gtk::Box::new(gtk::Orientation::Vertical, 10);
    body.set_margin_all(12);

    let lbl = gtk::Label::new(Some(message));
    lbl.set_wrap(true);
    lbl.set_halign(gtk::Align::Start);
    body.append(&lbl);

    let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    buttons.set_halign(gtk::Align::End);
    let cancel = gtk::Button::with_label(crate::i18n::tr("Cancelar"));
    let choice_a = gtk::Button::with_label(choice_a_label);
    choice_a.add_css_class("destructive-action");
    let choice_b = gtk::Button::with_label(choice_b_label);
    choice_b.add_css_class("suggested-action");
    buttons.append(&cancel);
    buttons.append(&choice_a);
    buttons.append(&choice_b);
    body.append(&buttons);

    win.set_child(Some(&body));

    {
        let win = win.clone();
        cancel.connect_clicked(move |_| win.close());
    }
    {
        let win = win.clone();
        choice_a.connect_clicked(move |_| {
            on_choice_a();
            win.close();
        });
    }
    {
        let win = win.clone();
        choice_b.connect_clicked(move |_| {
            on_choice_b();
            win.close();
        });
    }

    win.present();
}

/// Aviso simple con un solo botón "Cerrar" — para mostrar el motivo real
/// cuando una operación falla en vez de tragárselo en silencio (ver
/// bug real: "Eliminar" en Apps y juegos instalados no mostraba nada
/// cuando `uninstall_installed_item` devolvía Err).
pub fn alert(parent: &gtk::Window, title: &str, message: &str) {
    let win = modal_window(parent, title);
    let body = gtk::Box::new(gtk::Orientation::Vertical, 10);
    body.set_margin_all(12);

    let lbl = gtk::Label::new(Some(message));
    lbl.set_wrap(true);
    lbl.set_halign(gtk::Align::Start);
    body.append(&lbl);

    let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    buttons.set_halign(gtk::Align::End);
    let close = gtk::Button::with_label(crate::i18n::tr("Cerrar"));
    buttons.append(&close);
    body.append(&buttons);

    win.set_child(Some(&body));
    win.set_default_widget(Some(&close));

    {
        let win = win.clone();
        close.connect_clicked(move |_| win.close());
    }

    win.present();
}

/// Referencia de atajos de teclado — pedido real (revisión de comodidad):
/// "no hay ninguna lista de atajos en ningún lado", ~15 atajos definidos
/// solo en el EventControllerKey global de main.rs, descubribles antes
/// nada más por accidente o buscando tooltips uno por uno. Lista
/// hardcodeada a mano (no generada desde el match de verdad — mantenerla
/// sincronizada es responsabilidad de quien agregue un atajo nuevo, mismo
/// criterio que el resto de los comentarios "pedido real" de este repo)
/// agrupada por tema, mismo estilo visual (boxed-list) que el resto de
/// diálogos de esta app.
/// "Acerca de": versión, fecha de la build, descripción y dónde bajar las novedades.
pub fn show_about(parent: &gtk::Window) {
    let build = crate::updater::current_build();
    let date = if build > 0 { crate::format::format_ts(build as i64 * 1000) } else { String::new() };
    let about = gtk::AboutDialog::builder()
        .transient_for(parent)
        .modal(true)
        .program_name("Waypoint Explorer")
        .version(format!("{} ({})", crate::updater::VERSION, date))
        .comments(crate::i18n::tr("Explorador de archivos para Linux, hecho con GTK4."))
        .website(format!("https://github.com/{}", crate::updater::DEPLOY_REPO))
        .website_label(crate::i18n::tr("Descargas y novedades"))
        .authors(vec!["Amariless".to_string()])
        .copyright("© 2026 Amariless")
        // La licencia va entera en su pestaña: con la de fábrica GTK escribe «Consulte la La licencia».
        .license_type(gtk::License::Custom)
        .license(include_str!("../../LICENSE"))
        .wrap_license(true)
        .build();
    if let Some(logo) = crate::app_icon::logo_texture() {
        about.set_logo(Some(&logo));
    }
    about.present();
    GtkWindowExt::set_focus(&about, gtk::Widget::NONE);
}

pub fn show_shortcuts(parent: &gtk::Window, on_customize: impl Fn() + 'static) {
    let win = gtk::Window::builder().transient_for(parent).modal(false).icon_name("waypoint-explorer").title(crate::i18n::tr("Atajos de teclado")).default_width(480).default_height(680).build();
    crate::screenfit::fit(&win);
    slim_titlebar(&win, crate::i18n::tr("Atajos de teclado"));
    // Bug real reportado: "la ventana se puede aplastar mucho, haciendo
    // que desaparezca la columna que dice qué hace el atajo" — cada fila
    // es [combo de teclas | descripción hexpand], y sin un piso de
    // ancho la ventana se dejaba achicar hasta que la descripción
    // quedaba sin espacio real para dibujarse.
    win.set_size_request(360, -1);
    bind_escape_to_close(&win);

    let root = gtk::Box::new(gtk::Orientation::Vertical, 6);
    root.set_margin_all(12);
    let search = gtk::SearchEntry::new();
    search.set_placeholder_text(Some(crate::i18n::tr("Buscar un atajo")));
    search.set_key_capture_widget(Some(&win));
    {
        // El cuadro se queda con Escape: primero borra el filtro y, ya vacío, cierra la ventana.
        let win = win.clone();
        search.connect_stop_search(move |entry| {
            if entry.text().is_empty() {
                win.close();
            } else {
                entry.set_text("");
            }
        });
    }
    root.append(&search);
    let nothing = gtk::Label::new(Some(crate::i18n::tr("Ningún atajo coincide")));
    nothing.add_css_class("dim-label");
    nothing.set_margin_top(12);
    nothing.set_visible(false);
    root.append(&nothing);
    let scroll = gtk::ScrolledWindow::new();
    scroll.set_vexpand(true);
    // Pista real del usuario: "en el mismo segundo en el que aparece la
    // barra de scroll horizontal, ahí es cuando se empieza a romper".
    // GtkScrolledWindow trae la política horizontal en Automatic por
    // default — apenas la ventana se achica más que el contenido, en vez
    // de RESPETAR set_size_request(360, -1) como un piso de verdad,
    // empieza a permitir scroll horizontal, y ESO destrababa el ancho
    // mínimo real (con scroll horizontal habilitado, GTK ya no necesita
    // exigir que quepa el contenido, así que deja de imponer ningún
    // mínimo). Esta lista de dos columnas nunca necesitó scroll
    // horizontal — con la política en Never, GTK vuelve a propagar el
    // ancho mínimo real del contenido hacia arriba, y ahí sí actúa como
    // un piso real.
    scroll.set_hscrollbar_policy(gtk::PolicyType::Never);
    let list = gtk::Box::new(gtk::Orientation::Vertical, 12);
    // La barra de desplazamiento va por encima y tapaba el final de cada renglón.
    list.set_margin_end(14);
    scroll.set_child(Some(&list));
    root.append(&scroll);
    let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let customize = gtk::Button::with_label(crate::i18n::tr("Personalizar atajos…"));
    customize.set_hexpand(true);
    customize.set_halign(gtk::Align::Start);
    {
        let win = win.clone();
        customize.connect_clicked(move |_| {
            win.close();
            on_customize();
        });
    }
    buttons.append(&customize);
    let close_btn = gtk::Button::with_label(crate::i18n::tr("Cerrar"));
    buttons.append(&close_btn);
    root.append(&buttons);
    win.set_child(Some(&root));

    // Lo que se puede cambiar sale de la tabla de atajos (con lo que valga ahora); aparte van los
    // gestos del mouse y las teclas fijas.
    let fixed: [(&str, &[(&str, &str)]); 4] = [
        ("Navegación", &[("Botones laterales del mouse", "Atrás / Adelante")]),
        ("Pestañas", &[("Ctrl + 1 … Ctrl + 9", "Ir a la pestaña N"), ("Clic con la rueda en una carpeta", "Abrirla en una pestaña nueva")]),
        ("Archivos", &[("←  /  →  (con la vista previa abierta)", "Archivo anterior / siguiente")]),
        ("Vista", &[("Ctrl + rueda del mouse", "Acercar/alejar íconos")]),
    ];
    let groups: Vec<(&str, Vec<(String, &str)>)> = fixed
        .iter()
        .map(|(title, extra)| {
            let mut rows: Vec<(String, &str)> = crate::shortcuts::ACTIONS
                .iter()
                .filter(|a| a.group == *title)
                .map(|a| (crate::shortcuts::keys_of(a.id), a.label))
                .filter(|(keys, _)| !keys.is_empty())
                .collect();
            rows.extend(extra.iter().map(|(keys, what)| (crate::i18n::tr_dyn(keys), *what)));
            (*title, rows)
        })
        .collect();

    // Cada grupo con sus filas y el texto por el que se filtra cada una.
    let mut sections: Vec<(gtk::Label, gtk::ListBox, Vec<(gtk::Box, String)>)> = Vec::new();
    for (title, shortcuts) in &groups {
        let mut rows = Vec::new();
        let heading = gtk::Label::builder().label(crate::i18n::tr_dyn(title)).halign(gtk::Align::Start).css_classes(["heading"]).build();
        list.append(&heading);
        let group_list = gtk::ListBox::new();
        group_list.set_selection_mode(gtk::SelectionMode::None);
        group_list.add_css_class("boxed-list");
        group_list.add_css_class("no-hover");
        for (keys, desc) in shortcuts {
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
            row.set_margin_all(8);
            let keys_lbl = gtk::Label::new(Some(keys));
            keys_lbl.add_css_class("tabular-data");
            keys_lbl.set_halign(gtk::Align::Start);
            let desc_lbl = gtk::Label::new(Some(&crate::i18n::tr_dyn(desc)));
            desc_lbl.set_halign(gtk::Align::End);
            desc_lbl.set_hexpand(true);
            desc_lbl.add_css_class("dim-label");
            row.append(&keys_lbl);
            row.append(&desc_lbl);
            group_list.append(&row);
            // No se pulsan: que no se iluminen como si fueran botones.
            if let Some(holder) = row.parent().and_downcast::<gtk::ListBoxRow>() {
                holder.set_activatable(false);
            }
            rows.push((row, format!("{} {}", keys_lbl.label(), desc_lbl.label()).to_lowercase()));
        }
        list.append(&group_list);
        sections.push((heading, group_list, rows));
    }
    search.connect_search_changed(move |entry| {
        let wanted = entry.text().trim().to_lowercase();
        let mut any = false;
        for (heading, group_list, rows) in &sections {
            let mut here = false;
            for (row, text) in rows {
                let hit = text.contains(&wanted);
                if let Some(holder) = row.parent() {
                    holder.set_visible(hit);
                }
                here |= hit;
            }
            heading.set_visible(here);
            group_list.set_visible(here);
            any |= here;
        }
        nothing.set_visible(!any);
    });

    {
        let win = win.clone();
        close_btn.connect_clicked(move |_| win.close());
    }

    win.present();
}



/// Diálogo de choques de nombre al pegar: una fila por archivo (lo que ya está vs lo que
/// llega, con tamaño y fecha) y una elección para cada uno — Reemplazar, Mantener los dos u
/// Omitir — más un selector "Para todos". `on_done` recibe, por ruta de ORIGEN, la elección.
/// Cancelar no llama a `on_done`.
pub fn show_conflicts(
    parent: &gtk::Window,
    dest_dir: &str,
    conflicts: Vec<fs_ops::ConflictInfo>,
    on_done: impl Fn(std::collections::HashMap<String, fs_ops::ConflictMode>) + 'static,
) {
    use crate::format::{format_modified, human_size};
    const MODES: [fs_ops::ConflictMode; 3] = [fs_ops::ConflictMode::Overwrite, fs_ops::ConflictMode::AutoRename, fs_ops::ConflictMode::Skip];
    const LABELS: [&str; 3] = ["Reemplazar", "Mantener los dos", "Omitir"];
    const KEEP_BOTH: u32 = 1;

    let win = modal_window(parent, "Ya existen archivos con el mismo nombre");
    win.set_default_width(580);
    win.set_resizable(true);
    let body = gtk::Box::new(gtk::Orientation::Vertical, 10);
    body.set_margin_all(12);

    let dest_name = std::path::Path::new(dest_dir).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| dest_dir.to_string());
    let head = if conflicts.len() == 1 {
        format!("Ya hay algo con ese nombre en \"{dest_name}\". Elige qué hacer:")
    } else {
        format!("{} elementos ya existen en \"{dest_name}\". Elige qué hacer con cada uno:", conflicts.len())
    };
    let head_lbl = gtk::Label::new(Some(&head));
    head_lbl.set_wrap(true);
    head_lbl.set_halign(gtk::Align::Start);
    body.append(&head_lbl);

    let all_dd = gtk::DropDown::from_strings(&LABELS);
    all_dd.set_selected(KEEP_BOTH);
    if conflicts.len() > 1 {
        let all_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let lbl = gtk::Label::new(Some(crate::i18n::tr("Para todos:")));
        lbl.set_hexpand(true);
        lbl.set_halign(gtk::Align::End);
        all_row.append(&lbl);
        all_row.append(&all_dd);
        body.append(&all_row);
    }

    let list = gtk::ListBox::new();
    list.set_selection_mode(gtk::SelectionMode::None);
    list.add_css_class("no-hover");
    list.add_css_class("boxed-list");
    let mut rows: Vec<(String, gtk::DropDown)> = Vec::new();
    for c in &conflicts {
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        row.set_margin_all(8);
        let text = gtk::Box::new(gtk::Orientation::Vertical, 2);
        text.set_hexpand(true);
        let name = gtk::Label::new(Some(&c.name));
        name.set_halign(gtk::Align::Start);
        name.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
        name.add_css_class("heading");
        text.append(&name);
        let describe = |is_dir: bool, size: u64, modified: i64| {
            let what = if is_dir { "carpeta".to_string() } else { human_size(size) };
            let when = format_modified(modified);
            if when.is_empty() { what } else { format!("{what} · {when}") }
        };
        let hint = if c.src_modified > c.dst_modified {
            "  (el nuevo es más reciente)"
        } else if c.src_modified < c.dst_modified {
            "  (el nuevo es más antiguo)"
        } else {
            ""
        };
        for line in [
            format!("Ya está:  {}", describe(c.dst_is_dir, c.dst_size, c.dst_modified)),
            format!("Nuevo:    {}{hint}", describe(c.src_is_dir, c.src_size, c.src_modified)),
        ] {
            let l = gtk::Label::new(Some(&line));
            l.set_halign(gtk::Align::Start);
            l.add_css_class("dim-label");
            l.add_css_class("caption");
            text.append(&l);
        }
        row.append(&text);
        let dd = gtk::DropDown::from_strings(&LABELS);
        dd.set_selected(KEEP_BOTH);
        dd.set_valign(gtk::Align::Center);
        row.append(&dd);
        list.append(&row);
        rows.push((c.path.clone(), dd));
    }
    let scroll = gtk::ScrolledWindow::new();
    scroll.set_child(Some(&list));
    scroll.set_hscrollbar_policy(gtk::PolicyType::Never);
    scroll.set_propagate_natural_height(true);
    scroll.set_max_content_height(300);
    body.append(&scroll);

    {
        let dds: Vec<gtk::DropDown> = rows.iter().map(|(_, d)| d.clone()).collect();
        all_dd.connect_selected_notify(move |a| {
            for d in &dds {
                d.set_selected(a.selected());
            }
        });
    }

    let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    buttons.set_halign(gtk::Align::End);
    let cancel = gtk::Button::with_label(crate::i18n::tr("Cancelar"));
    let go = gtk::Button::with_label(crate::i18n::tr("Continuar"));
    go.add_css_class("suggested-action");
    buttons.append(&cancel);
    buttons.append(&go);
    body.append(&buttons);
    win.set_child(Some(&body));

    {
        let win = win.clone();
        cancel.connect_clicked(move |_| win.close());
    }
    {
        let win = win.clone();
        go.connect_clicked(move |_| {
            let choices = rows.iter().map(|(path, dd)| (path.clone(), MODES[(dd.selected() as usize).min(2)])).collect();
            on_done(choices);
            win.close();
        });
    }
    win.present();
}

/// Coincidencia difusa: las letras de `query` tienen que aparecer en orden dentro de `text`.
/// Devuelve un puntaje (menor = mejor) o `None` si no coincide. Premia que las letras estén
/// juntas y que caigan en el nombre de la carpeta (lo último de la ruta).
fn fuzzy_score(query: &str, path: &str) -> Option<i32> {
    // Sin distinguir mayúsculas ni acentos: «pestana» encuentra «pestaña».
    let path = fs_ops::fold_search(path);
    let path = path.as_str();
    let q: Vec<char> = fs_ops::fold_search(query).chars().filter(|c| !c.is_whitespace()).collect();
    if q.is_empty() {
        return Some(0);
    }
    let name_start = path.rfind('/').map(|i| i + 1).unwrap_or(0);
    // Lo que empieza igual que el nombre de la carpeta, o lo contiene seguido, va primero.
    let name_lower = &path[name_start..];
    let typed = fs_ops::fold_search(query);
    let typed = typed.trim();
    if name_lower == typed {
        return Some(-300);
    } else if name_lower.starts_with(typed) {
        return Some(-200 + name_lower.len() as i32);
    } else if name_lower.contains(typed) {
        return Some(-100 + name_lower.len() as i32);
    } else if typed.split_whitespace().all(|word| name_lower.contains(word)) {
        // Varias palabras sueltas, en cualquier orden.
        return Some(-50 + name_lower.len() as i32);
    }
    let lower: Vec<char> = path.chars().collect();
    let name_start_chars = path[..name_start].chars().count();
    let mut qi = 0;
    let mut score = 0i32;
    let mut last: Option<usize> = None;
    for (i, c) in lower.iter().enumerate() {
        if qi < q.len() && *c == q[qi] {
            score += match last {
                Some(l) if l + 1 == i => 0,
                Some(l) => (i - l) as i32,
                None => 2,
            };
            if i < name_start_chars {
                score += 3;
            }
            last = Some(i);
            qi += 1;
        }
    }
    (qi == q.len()).then_some(score + (lower.len() as i32) / 8)
}

/// Una fila del selector con filtro.
pub struct PickItem {
    pub icon: String,
    pub title: String,
    /// Segunda línea en gris (puede ir vacía).
    pub detail: String,
    /// Atajo de teclado, a la derecha (puede ir vacío).
    pub keys: String,
    /// Contra qué texto se filtra.
    pub search: String,
}

/// "Ir a carpeta" (Ctrl+P): cuadro de búsqueda difusa sobre carpetas recientes, marcadores y las
/// carpetas de tu usuario. Enter (o un clic) navega.
pub fn quick_go(parent: &gtk::Window, candidates: Vec<String>, on_pick: impl Fn(String) + 'static) {
    let home = std::env::var("HOME").unwrap_or_default();
    let items = candidates
        .iter()
        .map(|path| PickItem {
            icon: "folder-symbolic".to_string(),
            title: std::path::Path::new(path).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| path.clone()),
            detail: path.strip_prefix(&home).map(|r| format!("~{r}")).unwrap_or_else(|| path.clone()),
            keys: String::new(),
            search: path.clone(),
        })
        .collect();
    picker(parent, "Ir a carpeta", "Escribe parte del nombre de una carpeta…", items, move |i| {
        if let Some(p) = candidates.get(i) {
            on_pick(p.clone());
        }
    });
}

/// Ventana con un cuadro de texto y una lista que se filtra al escribir. Sin texto se respeta el
/// orden en que llegan. `on_pick` recibe la posición del elegido en `items`.
pub fn picker(parent: &gtk::Window, title: &str, placeholder: &str, items: Vec<PickItem>, on_pick: impl Fn(usize) + 'static) {
    let win = gtk::Window::builder()
        .transient_for(parent)
        .modal(true)
        .icon_name("waypoint-explorer")
        .title(crate::i18n::tr_dyn(title))
        .default_width(560)
        .default_height(420)
        .build();
    slim_titlebar(&win, &crate::i18n::tr_dyn(title));
    bind_escape_to_close(&win);
    let root = gtk::Box::new(gtk::Orientation::Vertical, 8);
    root.set_margin_all(12);
    let entry = gtk::SearchEntry::new();
    entry.set_placeholder_text(Some(&crate::i18n::tr_dyn(placeholder)));
    // El cuadro de búsqueda se queda con Escape: hay que pedirle que cierre.
    {
        let win = win.clone();
        entry.connect_stop_search(move |_| win.close());
    }
    root.append(&entry);
    let list = gtk::ListBox::new();
    list.set_selection_mode(gtk::SelectionMode::Single);
    list.add_css_class("navigation-sidebar");
    list.add_css_class("picker-list");
    list.add_css_class("no-hover");
    let none = gtk::Label::new(Some(crate::i18n::tr("Nada coincide")));
    none.add_css_class("dim-label");
    none.set_margin_top(24);
    list.set_placeholder(Some(&none));
    let scroll = gtk::ScrolledWindow::new();
    scroll.set_vexpand(true);
    scroll.set_hscrollbar_policy(gtk::PolicyType::Never);
    // La barra de desplazamiento va por encima y tapaba las teclas de cada renglón.
    list.set_margin_end(10);
    scroll.set_child(Some(&list));
    root.append(&scroll);
    win.set_child(Some(&root));

    let shown = std::rc::Rc::new(std::cell::RefCell::new(Vec::<usize>::new()));
    let refill = {
        let (list, shown, items) = (list.clone(), shown.clone(), std::rc::Rc::new(items));
        move |query: &str| {
            // Solo las filas: el aviso de «Nada coincide» también es hijo de la lista.
            while let Some(row) = list.row_at_index(0) {
                list.remove(&row);
            }
            let mut scored: Vec<(i32, usize)> = items.iter().enumerate().filter_map(|(i, it)| fuzzy_score(query, &it.search).map(|s| (s, i))).collect();
            // Nada coincide: se prueba perdonando errores de tecleo, solo los más parecidos.
            if scored.is_empty() {
                if let Some(typo) = waypoint_core::typo::Query::new(query) {
                    scored = items.iter().enumerate().filter_map(|(i, it)| typo.cost(&it.title).map(|c| (c as i32, i))).collect();
                    let best = scored.iter().map(|(c, _)| *c).min();
                    scored.retain(|(c, _)| Some(*c) == best);
                }
            }
            scored.sort();
            let mut out = Vec::new();
            for (_, i) in scored.into_iter().take(60) {
                let it = &items[i];
                let row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
                row.set_margin_all(4);
                row.append(&gtk::Image::from_icon_name(&it.icon));
                let text = gtk::Box::new(gtk::Orientation::Vertical, 0);
                text.set_hexpand(true);
                text.set_valign(gtk::Align::Center);
                let nl = gtk::Label::new(Some(&it.title));
                nl.set_xalign(0.0);
                nl.set_ellipsize(gtk::pango::EllipsizeMode::End);
                text.append(&nl);
                if !it.detail.is_empty() {
                    let pl = gtk::Label::new(Some(&it.detail));
                    pl.set_xalign(0.0);
                    pl.add_css_class("dim-label");
                    pl.add_css_class("caption");
                    pl.set_ellipsize(gtk::pango::EllipsizeMode::Start);
                    text.append(&pl);
                }
                row.append(&text);
                if !it.keys.is_empty() {
                    let k = gtk::Label::new(Some(&it.keys));
                    k.add_css_class("dim-label");
                    k.add_css_class("caption");
                    row.append(&k);
                }
                list.append(&row);
                out.push(i);
            }
            *shown.borrow_mut() = out;
            if let Some(first) = list.row_at_index(0) {
                list.select_row(Some(&first));
            }
        }
    };
    refill("");
    {
        let refill = refill.clone();
        entry.connect_search_changed(move |e| refill(&e.text()));
    }
    let on_pick = std::rc::Rc::new(on_pick);
    let pick = {
        let (win, shown, on_pick) = (win.clone(), shown.clone(), on_pick.clone());
        move |index: i32| {
            let chosen = shown.borrow().get(index.max(0) as usize).copied();
            if let Some(i) = chosen {
                win.close();
                on_pick(i);
            }
        }
    };
    {
        let (list, pick) = (list.clone(), pick.clone());
        entry.connect_activate(move |_| pick(list.selected_row().map(|r| r.index()).unwrap_or(0)));
    }
    {
        let pick = pick.clone();
        list.connect_row_activated(move |_, row| pick(row.index()));
    }
    // Flechas arriba/abajo mueven la selección sin sacar el foco del cuadro de texto.
    let key = gtk::EventControllerKey::new();
    {
        let list = list.clone();
        key.connect_key_pressed(move |_, k, _, _| {
            let cur = list.selected_row().map(|r| r.index()).unwrap_or(-1);
            let target = match k {
                gtk::gdk::Key::Down => cur + 1,
                gtk::gdk::Key::Up => cur - 1,
                _ => return gtk::glib::Propagation::Proceed,
            };
            if let Some(row) = list.row_at_index(target.max(0)) {
                list.select_row(Some(&row));
                row.grab_focus();
                // El foco vuelve al cuadro para seguir escribiendo.
            }
            gtk::glib::Propagation::Stop
        });
    }
    entry.add_controller(key);
    // El ratón mueve la elección, para que no queden dos filas marcadas (la del teclado y la de
    // debajo del puntero). Solo cuando se mueve de verdad: al rehacerse la lista bajo un puntero
    // quieto GTK también avisa, y eso robaba la elección mientras se escribía.
    {
        let last = std::rc::Rc::new(std::cell::Cell::new(None::<(f64, f64)>));
        let motion = gtk::EventControllerMotion::new();
        let seen = last.clone();
        motion.connect_enter(move |_, x, y| seen.set(Some((x, y))));
        let (list, area) = (list.clone(), scroll.clone());
        motion.connect_motion(move |_, x, y| {
            if last.replace(Some((x, y))).is_none_or(|before| before == (x, y)) {
                return;
            }
            let point = area.compute_point(&list, &gtk::graphene::Point::new(x as f32, y as f32));
            if let Some(row) = point.and_then(|p| list.row_at_y(p.y() as i32)) {
                list.select_row(Some(&row));
            }
        });
        scroll.add_controller(motion);
    }
    win.present();
    entry.grab_focus();
}

/// "Conectar a servidor": una dirección (smb://, sftp://, ftp://, davs://...) que se monta con GVfs.
pub fn connect_to_server(parent: &gtk::Window, on_connect: impl Fn(String) + 'static) {
    let win = modal_window(parent, crate::i18n::tr("Conectar a servidor"));
    win.set_default_width(460);
    let root = gtk::Box::new(gtk::Orientation::Vertical, 10);
    root.set_margin_all(14);
    root.append(&gtk::Label::builder().label(crate::i18n::tr("Dirección del servidor")).xalign(0.0).build());
    let entry = gtk::Entry::new();
    entry.set_placeholder_text(Some("sftp://usuario@servidor/carpeta"));
    entry.set_activates_default(true);
    root.append(&entry);
    let hint = gtk::Label::new(Some(crate::i18n::tr("Ejemplos: sftp://servidor, smb://servidor/recurso, ftp://servidor, davs://servidor/ruta")));
    hint.add_css_class("dim-label");
    hint.set_wrap(true);
    hint.set_xalign(0.0);
    root.append(&hint);
    let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    buttons.set_halign(gtk::Align::End);
    let cancel = gtk::Button::with_label(crate::i18n::tr("Cancelar"));
    let go = gtk::Button::with_label(crate::i18n::tr("Conectar"));
    go.add_css_class("suggested-action");
    buttons.append(&cancel);
    buttons.append(&go);
    root.append(&buttons);
    win.set_child(Some(&root));
    win.set_default_widget(Some(&go));
    let w = win.clone();
    cancel.connect_clicked(move |_| w.close());
    let on_connect = std::rc::Rc::new(on_connect);
    let submit = {
        let (win, entry) = (win.clone(), entry.clone());
        move || {
            let text = entry.text().trim().to_string();
            if text.is_empty() {
                return;
            }
            // Sin esquema se asume sftp, lo más común entre equipos Linux.
            let uri = if text.contains("://") { text } else { format!("sftp://{text}") };
            win.close();
            on_connect(uri);
        }
    };
    {
        let submit = submit.clone();
        go.connect_clicked(move |_| submit());
    }
    entry.connect_activate(move |_| submit());
    win.present();
    entry.grab_focus();
}

/// Opciones de "Comprimir con opciones…": nombre, formato, nivel y contraseña (solo zip y 7z).
pub fn compress_options(parent: &gtk::Window, default_name: &str, on_confirm: impl Fn(String, waypoint_core::archive::CompressOptions) + 'static) {
    use waypoint_core::archive::{CompressFormat, CompressOptions};
    let win = modal_window(parent, crate::i18n::tr("Comprimir con opciones"));
    let body = gtk::Box::new(gtk::Orientation::Vertical, 8);
    body.set_margin_all(12);
    let field = |label: &str| {
        let l = gtk::Label::new(Some(label));
        l.set_halign(gtk::Align::Start);
        l.add_css_class("dim-label");
        l.add_css_class("caption");
        l
    };
    body.append(&field(crate::i18n::tr("Nombre")));
    let name = gtk::Entry::new();
    name.set_text(default_name);
    name.set_activates_default(true);
    body.append(&name);
    body.append(&field(crate::i18n::tr("Formato")));
    let labels: Vec<String> = CompressFormat::ALL.iter().map(|f| crate::i18n::tr_dyn(f.label())).collect();
    let label_refs: Vec<&str> = labels.iter().map(|s| s.as_str()).collect();
    let format = gtk::DropDown::new(Some(gtk::StringList::new(&label_refs)), gtk::Expression::NONE);
    body.append(&format);
    body.append(&field(crate::i18n::tr("Nivel de compresión")));
    let level_labels = [crate::i18n::tr("Solo empaquetar (sin comprimir)"), crate::i18n::tr("Rápida"), crate::i18n::tr("Normal"), crate::i18n::tr("Máxima")];
    let level = gtk::DropDown::new(Some(gtk::StringList::new(&level_labels)), gtk::Expression::NONE);
    level.set_selected(2);
    body.append(&level);
    let pw_box = gtk::Box::new(gtk::Orientation::Vertical, 8);
    pw_box.append(&field(crate::i18n::tr("Contraseña (opcional)")));
    let pw = gtk::PasswordEntry::new();
    pw.set_show_peek_icon(true);
    pw_box.append(&pw);
    body.append(&pw_box);
    {
        let pw_box = pw_box.clone();
        let sync = move |d: &gtk::DropDown| pw_box.set_visible(CompressFormat::ALL.get(d.selected() as usize).is_some_and(|f| f.supports_password()));
        sync(&format);
        format.connect_selected_notify(sync);
    }
    let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    buttons.set_halign(gtk::Align::End);
    let cancel = gtk::Button::with_label(crate::i18n::tr("Cancelar"));
    let accept = gtk::Button::with_label(crate::i18n::tr("Comprimir"));
    accept.add_css_class("suggested-action");
    buttons.append(&cancel);
    buttons.append(&accept);
    body.append(&buttons);
    win.set_child(Some(&body));
    win.set_default_widget(Some(&accept));
    {
        let win = win.clone();
        cancel.connect_clicked(move |_| win.close());
    }
    {
        let (win, name) = (win.clone(), name.clone());
        accept.connect_clicked(move |_| {
            let fmt = CompressFormat::ALL.get(format.selected() as usize).copied().unwrap_or(CompressFormat::Zip);
            let lvl = [0u8, 1, 5, 9][(level.selected() as usize).min(3)];
            let pass = pw.text().to_string();
            let opts = CompressOptions { format: fmt, level: lvl, password: (fmt.supports_password() && !pass.is_empty()).then_some(pass) };
            let base = name.text().to_string();
            if !base.trim().is_empty() {
                on_confirm(base.trim().to_string(), opts);
            }
            win.close();
        });
    }
    win.present();
    name.grab_focus();
    name.select_region(0, -1);
}

#[cfg(test)]
mod picker_tests {
    #[test]
    fn el_filtro_entiende_acentos_y_varias_palabras() {
        let score = |q: &str, t: &str| super::fuzzy_score(q, t);
        assert!(score("pestana", "Nueva pestaña").is_some());
        assert!(score("con lo", "Nueva carpeta con lo seleccionado").is_some_and(|s| s < 0));
        assert!(score("con lo", "Copiar al otro panel").is_none());
        assert!(score("panel mover", "Mover al otro panel").is_some_and(|s| s < 0));
        assert!(score("zzz", "Copiar").is_none());
    }
}
