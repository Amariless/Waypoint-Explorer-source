// Diálogos chicos construidos a mano (no `gtk::AlertDialog` nativo — así
// se ve/actúa igual en cualquier versión de GTK, y queda consistente con
// el resto de la app) — ventana modal transitoria a la principal, sin
// decoración de sistema.
use waypoint_core::fs_ops::{self, Properties};
use waypoint_core::file_details;
use gtk::prelude::*;
use relm4::RelmWidgetExt;

fn modal_window(parent: &gtk::Window, title: &str) -> gtk::Window {

    let win = gtk::Window::builder()
        .transient_for(parent)
        .modal(true)
        // Sin esto, KWin le dibuja el ícono genérico de GTK arriba a la
        // izquierda en vez del de la app — pedido real: "las ventanas
        // extra... siguen teniendo el ícono arriba a la izquierda
        // predeterminado, no de la app". Mismo nombre que ya instala
        // app_icon::install_taskbar_icon_best_effort() al arrancar.
        .icon_name("waypoint-explorer")
        .title(title)
        .default_width(360)
        .resizable(false)
        .build();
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
pub fn slim_titlebar(win: &gtk::Window, title: &str) {
    let bar = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    bar.add_css_class("waypoint-headerbar");
    let label = gtk::Label::new(Some(title));
    label.add_css_class("prefs-title");
    label.set_hexpand(true);
    label.set_xalign(0.0);
    label.set_margin_start(6);
    bar.append(&label);
    let close = gtk::Button::from_icon_name("window-close-symbolic");
    close.add_css_class("flat");
    close.set_valign(gtk::Align::Center);
    let w = win.clone();
    close.connect_clicked(move |_| w.close());
    bar.append(&close);
    let handle = gtk::WindowHandle::new();
    handle.set_child(Some(&bar));
    win.set_titlebar(Some(&handle));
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
    bind_escape_to_close(&win);

    let body = gtk::Box::new(gtk::Orientation::Vertical, 10);
    body.set_margin_all(12);

    let lbl = gtk::Label::new(Some(&crate::i18n::tr_dyn(&format!("{} archivos seleccionados. Elegí cómo cambiar sus nombres:", paths.len()))));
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
                status.set_text(&crate::i18n::tr_dyn(&format!("{clashes} nombre(s) chocan con otro archivo o quedan vacíos.")));
                status.add_css_class("error");
            } else if changed == 0 {
                status.set_text(crate::i18n::tr("Con estas opciones ningún nombre cambia."));
                status.remove_css_class("error");
            } else {
                status.set_text(&crate::i18n::tr_dyn(&format!("Se van a renombrar {changed} archivo(s).")));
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

/// Confirmación simple sí/no, con el botón de confirmar en rojo cuando
/// `danger` (mismo criterio que `confirmDialog` de la versión web: borrar
/// sí, restaurar no).
pub fn confirm(parent: &gtk::Window, title: &str, message: &str, confirm_label: &str, danger: bool, on_confirm: impl Fn() + 'static) {
    let (title, message, confirm_label) = (crate::i18n::tr_dyn(title), crate::i18n::tr_dyn(message), crate::i18n::tr_dyn(confirm_label));
    let (title, message, confirm_label) = (title.as_str(), message.as_str(), confirm_label.as_str());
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
        .version(format!("{} (build {}, {})", env!("CARGO_PKG_VERSION"), build, date))
        .comments(crate::i18n::tr("Explorador de archivos para Linux, hecho con GTK4."))
        .website(format!("https://github.com/{}", crate::updater::DEPLOY_REPO))
        .website_label(crate::i18n::tr("Descargas y novedades"))
        .authors(vec!["Amariless".to_string()])
        .copyright("© 2026 Amariless")
        .license_type(gtk::License::MitX11)
        .build();
    if let Some(logo) = crate::app_icon::logo_texture() {
        about.set_logo(Some(&logo));
    }
    about.present();
    GtkWindowExt::set_focus(&about, gtk::Widget::NONE);
}

pub fn show_shortcuts(parent: &gtk::Window) {
    let win = gtk::Window::builder().transient_for(parent).modal(false).icon_name("waypoint-explorer").title(crate::i18n::tr("Atajos de teclado")).default_width(420).default_height(520).build();
    // Bug real reportado: "la ventana se puede aplastar mucho, haciendo
    // que desaparezca la columna que dice qué hace el atajo" — cada fila
    // es [combo de teclas | descripción hexpand], y sin un piso de
    // ancho la ventana se dejaba achicar hasta que la descripción
    // quedaba sin espacio real para dibujarse.
    win.set_size_request(360, -1);
    bind_escape_to_close(&win);

    let root = gtk::Box::new(gtk::Orientation::Vertical, 6);
    root.set_margin_all(12);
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
    scroll.set_child(Some(&list));
    root.append(&scroll);
    let close_btn = gtk::Button::with_label(crate::i18n::tr("Cerrar"));
    close_btn.set_halign(gtk::Align::End);
    root.append(&close_btn);
    win.set_child(Some(&root));

    let groups: &[(&str, &[(&str, &str)])] = &[
        (
            "Navegación",
            &[
                ("Retroceso  /  Alt + ↑", "Subir un nivel"),
                ("Alt + Inicio", "Ir a la carpeta personal"),
                ("Alt + ←  /  Alt + →", "Atrás / Adelante"),
                ("Botones laterales del mouse", "Atrás / Adelante"),
                ("Ctrl + L  /  F6", "Editar la ruta a mano"),
                ("Ctrl + F", "Buscar"),
                ("F5  /  Ctrl + R", "Refrescar"),
                ("F3", "Dividir / juntar la pantalla"),
                ("F4", "Abrir una terminal aquí"),
            ],
        ),
        (
            "Pestañas",
            &[
                ("Ctrl + T", "Nueva pestaña (carpeta de inicio)"),
                ("Ctrl + D", "Duplicar la pestaña actual"),
                ("Ctrl + W", "Cerrar pestaña"),
                ("Ctrl + Shift + T", "Reabrir la última pestaña cerrada"),
                ("Ctrl + Tab  /  Ctrl + Shift + Tab", "Siguiente / anterior pestaña"),
                ("Ctrl + 1 … Ctrl + 9", "Ir a la pestaña N"),
                ("Clic con la rueda en una carpeta", "Abrirla en una pestaña nueva"),
            ],
        ),
        (
            "Archivos",
            &[
                ("Ctrl + A", "Seleccionar todo"),
                ("Ctrl + Shift + A", "Invertir selección"),
                ("Ctrl + S", "Seleccionar por patrón (*.png, foto?)"),
                ("Ctrl + C  /  Ctrl + X  /  Ctrl + V", "Copiar / Cortar / Pegar"),
                ("F2", "Renombrar"),
                ("Supr", "Eliminar (a la papelera)"),
                ("Shift + Supr", "Eliminar para siempre (pide confirmación)"),
                ("Alt + Enter", "Propiedades"),
                ("Ctrl + Z", "Deshacer"),
                ("Ctrl + Shift + Z  /  Ctrl + Y", "Rehacer"),
                ("Ctrl + P", "Ir a carpeta (búsqueda rápida)"),
                ("Ctrl + Shift + N", "Nueva carpeta"),
                ("Ctrl + N", "Nueva ventana"),
                ("Ctrl + Shift + C", "Copiar la ruta (texto)"),
                ("Espacio", "Vista previa rápida"),
                ("F11", "Panel de información"),
                ("F7", "Panel de carpetas (árbol)"),
                ("←  /  →  (con la vista previa abierta)", "Archivo anterior / siguiente"),
            ],
        ),
        (
            "Vista",
            &[
                ("Ctrl + H", "Mostrar/ocultar ocultos"),
                ("Ctrl + rueda del mouse", "Acercar/alejar íconos"),
            ],
        ),
    ];

    for (title, shortcuts) in groups {
        let heading = gtk::Label::builder().label(crate::i18n::tr_dyn(title)).halign(gtk::Align::Start).css_classes(["heading"]).build();
        list.append(&heading);
        let group_list = gtk::ListBox::new();
        group_list.set_selection_mode(gtk::SelectionMode::None);
        group_list.add_css_class("boxed-list");
        for (keys, desc) in *shortcuts {
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
            row.set_margin_all(8);
            let keys_lbl = gtk::Label::new(Some(&crate::i18n::tr_dyn(keys)));
            keys_lbl.add_css_class("tabular-data");
            keys_lbl.set_halign(gtk::Align::Start);
            let desc_lbl = gtk::Label::new(Some(&crate::i18n::tr_dyn(desc)));
            desc_lbl.set_halign(gtk::Align::End);
            desc_lbl.set_hexpand(true);
            desc_lbl.add_css_class("dim-label");
            row.append(&keys_lbl);
            row.append(&desc_lbl);
            group_list.append(&row);
        }
        list.append(&group_list);
    }

    {
        let win = win.clone();
        close_btn.connect_clicked(move |_| win.close());
    }

    win.present();
}

/// Propiedades en pestañas: General / Permisos / Sumas de verificación /
/// Detalles (metadatos propios de cada tipo de archivo), con barra de título
/// propia. Lo lento (tamaño recursivo, ffprobe/exiv2/pdfinfo, hashes) corre
/// en hilos aparte con el mismo patrón canal + sondeo del resto de la app.
/// Propiedades de una selección de varios elementos: cuántos son, de qué tipo, dónde están y
/// cuánto pesan en total (las carpetas se miden por dentro, en un hilo aparte).
pub fn show_multi_properties(parent: &gtk::Window, entries: Vec<fs_ops::EntryMeta>) {
    let win = modal_window(parent, &crate::i18n::tr_dyn(&format!("{} elementos", entries.len())));
    win.set_default_width(440);
    win.set_resizable(true);
    let body = gtk::Box::new(gtk::Orientation::Vertical, 10);
    body.set_margin_all(16);
    let row = |label: &str, value: &str| -> gtk::Label {
        let r = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        let l = gtk::Label::new(Some(&crate::i18n::tr_dyn(label)));
        l.set_width_chars(12);
        l.set_xalign(0.0);
        l.set_valign(gtk::Align::Start);
        l.add_css_class("dim-label");
        let v = gtk::Label::new(Some(value));
        v.set_xalign(0.0);
        v.set_hexpand(true);
        v.set_wrap(true);
        v.set_wrap_mode(gtk::pango::WrapMode::WordChar);
        v.set_selectable(true);
        v.set_focusable(false);
        r.append(&l);
        r.append(&v);
        body.append(&r);
        v
    };
    let dirs = entries.iter().filter(|e| e.is_dir).count();
    let files = entries.len() - dirs;
    row("Elementos", &crate::i18n::tr_dyn(&format!("{} elementos ({} archivos, {} carpetas)", entries.len(), files, dirs)));
    // Ubicación común, o "Varias carpetas".
    let parents: std::collections::BTreeSet<String> = entries.iter().map(|e| std::path::Path::new(&e.path).parent().map(|p| p.to_string_lossy().to_string()).unwrap_or_default()).collect();
    let place = if parents.len() == 1 { parents.into_iter().next().unwrap_or_default() } else { crate::i18n::tr("Varias carpetas").to_string() };
    row("Ubicación", &place);
    // Tipo: el de todos si coincide; si no, un resumen con los más comunes.
    let mut kinds: std::collections::BTreeMap<String, usize> = std::collections::BTreeMap::new();
    for e in &entries {
        *kinds.entry(crate::entry_row::kind_description(e)).or_default() += 1;
    }
    let kind_text = if kinds.len() == 1 {
        kinds.keys().next().cloned().unwrap_or_default()
    } else {
        let mut v: Vec<(&String, &usize)> = kinds.iter().collect();
        v.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
        let mut t = v.iter().take(4).map(|(k, n)| format!("{k} ({n})")).collect::<Vec<_>>().join(", ");
        if v.len() > 4 {
            t.push_str(", …");
        }
        t
    };
    row("Tipo", &kind_text);
    let size_lbl = row("Tamaño", &crate::i18n::tr("Calculando…"));
    if let Some(newest) = entries.iter().map(|e| e.modified).max() {
        row("Modificado", &format_ts(newest));
    }
    // Suma en un hilo: los archivos sueltos pesan lo que dicen; las carpetas, todo lo de adentro.
    let (tx, rx) = std::sync::mpsc::channel::<u64>();
    let items: Vec<(String, bool, u64)> = entries.iter().map(|e| (e.path.clone(), e.is_dir, e.size)).collect();
    std::thread::spawn(move || {
        let total: u64 = items.iter().map(|(p, is_dir, size)| if *is_dir { fs_ops::dir_size_recursive(p) } else { *size }).sum();
        let _ = tx.send(total);
    });
    gtk::glib::source::timeout_add_local(std::time::Duration::from_millis(150), move || match rx.try_recv() {
        Ok(total) => {
            size_lbl.set_label(&if total >= 1024 { format!("{} ({} bytes)", human_size(total), total) } else { human_size(total) });
            gtk::glib::ControlFlow::Break
        }
        Err(std::sync::mpsc::TryRecvError::Empty) => gtk::glib::ControlFlow::Continue,
        Err(std::sync::mpsc::TryRecvError::Disconnected) => {
            size_lbl.set_label(crate::i18n::tr("No se pudo calcular"));
            gtk::glib::ControlFlow::Break
        }
    });
    let close = gtk::Button::with_label(crate::i18n::tr("Cerrar"));
    close.set_halign(gtk::Align::End);
    {
        let win = win.clone();
        close.connect_clicked(move |_| win.close());
    }
    body.append(&close);
    win.set_child(Some(&body));
    win.present();
}

pub fn show_properties(parent: &gtk::Window, props: Properties, on_changed: impl Fn() + 'static) {
    let win = modal_window(parent, &props.name);
    win.set_default_width(480);
    win.set_default_height(520);
    win.set_resizable(true);
    let on_changed = std::rc::Rc::new(on_changed);

    let stack = gtk::Stack::new();
    stack.set_transition_type(gtk::StackTransitionType::Crossfade);
    stack.set_vexpand(true);
    let switcher = gtk::StackSwitcher::new();
    switcher.set_stack(Some(&stack));
    let header = gtk::HeaderBar::new();
    header.set_title_widget(Some(&switcher));
    win.set_titlebar(Some(&header));

    // Fila "etiqueta  valor"; el valor se puede seleccionar con el mouse
    // pero no toma el foco (si no, GTK lo deja todo seleccionado al abrir).
    let row = |label: &str, value: String| {
        let r = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        let l = gtk::Label::new(Some(&crate::i18n::tr_dyn(label)));
        l.set_width_chars(12);
        l.set_xalign(0.0);
        l.set_valign(gtk::Align::Start);
        l.add_css_class("dim-label");
        let v = gtk::Label::new(Some(&value));
        v.set_xalign(0.0);
        v.set_hexpand(true);
        v.set_wrap(true);
        v.set_wrap_mode(gtk::pango::WrapMode::WordChar);
        v.set_selectable(true);
        v.set_focusable(false);
        r.append(&l);
        r.append(&v);
        r
    };
    let page = || {
        let b = gtk::Box::new(gtk::Orientation::Vertical, 8);
        b.set_margin_all(16);
        b
    };
    let scrolled = |b: &gtk::Box| {
        let sw = gtk::ScrolledWindow::new();
        sw.set_hscrollbar_policy(gtk::PolicyType::Never);
        sw.set_child(Some(b));
        sw
    };

    // ---------------- General ----------------
    {
        let body = page();
        let kind = if props.is_dir {
            crate::i18n::tr("Carpeta").to_string()
        } else {
            let (guessed, _) = gtk::gio::content_type_guess(Some(props.name.as_str()), &[]);
            match crate::entry_row::mime_description(guessed.as_str()) {
                Some(d) => format!("{d} ({guessed})"),
                None => match props.mime.clone() {
                    Some(m) => match crate::entry_row::mime_description(&m) {
                        Some(d) => format!("{d} ({m})"),
                        None => m,
                    },
                    None => crate::i18n::tr("Desconocido").to_string(),
                },
            }
        };
        body.append(&row("Nombre", props.name.clone()));
        body.append(&row("Ubicación", props.path.clone()));
        body.append(&row("Tipo", kind));
        // "Se abre con": app predeterminada para este tipo de archivo, editable acá mismo.
        if !props.is_dir {
            if let Some(mime) = props.mime.clone() {
                let apps = waypoint_core::apps::list_apps_for_mime(mime.clone());
                if !apps.is_empty() {
                    let names: Vec<&str> = apps.iter().map(|a| a.name.as_str()).collect();
                    let dd = gtk::DropDown::from_strings(&names);
                    let current = waypoint_core::apps::get_default_app_for_mime(mime.clone()).map(|a| a.id);
                    if let Some(i) = apps.iter().position(|a| Some(&a.id) == current.as_ref()) {
                        dd.set_selected(i as u32);
                    }
                    let ids: Vec<String> = apps.iter().map(|a| a.id.clone()).collect();
                    dd.set_hexpand(true);
                    dd.connect_selected_notify(move |d| {
                        if let Some(id) = ids.get(d.selected() as usize) {
                            let _ = waypoint_core::apps::set_default_app_for_mime(mime.clone(), id.clone());
                        }
                    });
                    let r = gtk::Box::new(gtk::Orientation::Horizontal, 12);
                    let l = gtk::Label::new(Some(crate::i18n::tr("Se abre con")));
                    l.set_width_chars(12);
                    l.set_xalign(0.0);
                    l.add_css_class("dim-label");
                    r.append(&l);
                    r.append(&dd);
                    body.append(&r);
                }
            }
        }
        // Para una carpeta, `props.size` es el tamaño de su tabla de
        // entradas (4096 típico), no el de lo de adentro: el tamaño real
        // (recursivo) se calcula en un hilo y actualiza esta fila.
        let size_row = row("Tamaño", if props.is_dir { "Calculando…".to_string() } else { if props.size >= 1024 { format!("{} ({} bytes)", human_size(props.size), props.size) } else { human_size(props.size) } });
        body.append(&size_row);
        if props.is_dir {
            if let Some(size_label) = size_row.last_child().and_then(|w| w.downcast::<gtk::Label>().ok()) {
                let (tx, rx) = std::sync::mpsc::channel::<u64>();
                let dir_path = props.path.clone();
                std::thread::spawn(move || {
                    let _ = tx.send(waypoint_core::fs_ops::dir_size_recursive(&dir_path));
                });
                gtk::glib::source::timeout_add_local(std::time::Duration::from_millis(150), move || match rx.try_recv() {
                    Ok(total) => {
                        size_label.set_label(&format!("{} en total", human_size(total)));
                        gtk::glib::ControlFlow::Break
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => gtk::glib::ControlFlow::Continue,
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        size_label.set_label(crate::i18n::tr("No se pudo calcular"));
                        gtk::glib::ControlFlow::Break
                    }
                });
            }
        }
        if let Some(n) = props.item_count {
            body.append(&row("Contiene", crate::i18n::tr_dyn(&format!("{n} ítem(s)"))));
        }
        body.append(&row("Dueño", format!("{} : {}", props.owner, props.group)));
        body.append(&row("Modificado", format_ts(props.modified)));
        body.append(&row("Accedido", format_ts(props.accessed)));

        body.append(&gtk::Separator::new(gtk::Orientation::Horizontal));

        // Nota: texto actual junto al botón (no empujado al borde derecho).
        let current_note = waypoint_core::notes::get_note(props.path.clone()).unwrap_or_default();
        let note_value = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        let note_lbl = gtk::Label::new(Some(if current_note.is_empty() { "Sin nota" } else { &current_note }));
        note_lbl.set_xalign(0.0);
        note_lbl.set_wrap(true);
        note_lbl.set_max_width_chars(34);
        if current_note.is_empty() {
            note_lbl.add_css_class("dim-label");
        }
        let note_btn = gtk::Button::with_label(if current_note.is_empty() { "Agregar…" } else { "Editar…" });
        note_btn.set_valign(gtk::Align::Start);
        note_value.append(&note_lbl);
        note_value.append(&note_btn);
        {
            let win = win.clone();
            let path = props.path.clone();
            let on_changed = on_changed.clone();
            let note_lbl = note_lbl.clone();
            note_btn.connect_clicked(move |_| {
                let current = waypoint_core::notes::get_note(path.clone()).unwrap_or_default();
                let path2 = path.clone();
                let on_changed = on_changed.clone();
                let note_lbl = note_lbl.clone();
                prompt_text(&win, "Nota", "Texto (vacío = borrar la nota):", &current, move |text| {
                    if text.trim().is_empty() {
                        let _ = waypoint_core::notes::delete_note(path2.clone());
                        note_lbl.set_label(crate::i18n::tr("Sin nota"));
                        note_lbl.add_css_class("dim-label");
                    } else {
                        let _ = waypoint_core::notes::set_note(path2.clone(), text.clone());
                        note_lbl.set_label(&text);
                        note_lbl.remove_css_class("dim-label");
                    }
                    on_changed();
                });
            });
        }
        let note_row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        let nl = gtk::Label::new(Some(crate::i18n::tr("Nota")));
        nl.set_width_chars(12);
        nl.set_xalign(0.0);
        nl.set_valign(gtk::Align::Start);
        nl.add_css_class("dim-label");
        note_row.append(&nl);
        note_row.append(&note_value);
        body.append(&note_row);

        // Acciones sobre el archivo.
        let actions = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        actions.set_margin_top(6);
        let icon_btn = gtk::Button::with_label(crate::i18n::tr("Cambiar ícono…"));
        {
            let win = win.clone();
            let path = props.path.clone();
            let is_dir = props.is_dir;
            let on_changed = on_changed.clone();
            icon_btn.connect_clicked(move |_| {
                let path = path.clone();
                let on_changed = on_changed.clone();
                crate::icon_theme_dialog::choose_icon_dialog(&win, None, move |chosen| {
                    let _ = match (is_dir, chosen) {
                        (true, Some(p)) => waypoint_core::apps::set_folder_icon(path.clone(), p),
                        (true, None) => waypoint_core::apps::clear_folder_icon(path.clone()),
                        (false, Some(p)) => waypoint_core::file_icons::set_file_icon(path.clone(), p),
                        (false, None) => waypoint_core::file_icons::clear_file_icon(path.clone()),
                    };
                    on_changed();
                });
            });
        }
        actions.append(&icon_btn);
        let template_btn = gtk::Button::with_label(crate::i18n::tr("Agregar como plantilla…"));
        {
            let win = win.clone();
            let path = props.path.clone();
            let default_name = props.name.clone();
            let on_changed = on_changed.clone();
            template_btn.connect_clicked(move |_| {
                let path = path.clone();
                let on_changed = on_changed.clone();
                prompt_file_name(&win, "Agregar como plantilla", "Nombre de la plantilla:", &default_name, false, move |name| {
                    let _ = waypoint_core::user_dirs::add_template(path.clone(), name);
                    on_changed();
                });
            });
        }
        actions.append(&template_btn);
        body.append(&actions);
        stack.add_titled(&scrolled(&body), Some("general"), crate::i18n::tr("General"));
    }

    // ---------------- Permisos ----------------
    {
        let body = page();
        let mode = u32::from_str_radix(props.mode_octal.trim(), 8).unwrap_or(0o644);
        body.append(&row("Dueño", format!("{} : {}", props.owner, props.group)));
        body.append(&row("Modo", format!("{:o}", mode & 0o7777)));
        // Permisos extendidos (ACL), solo lectura y solo si el elemento los tiene.
        if let Some(acl) = fs_ops::acl_extra(&props.path) {
            body.append(&row("ACL", acl));
        }
        body.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        let perms_grid = gtk::Grid::new();
        perms_grid.set_row_spacing(8);
        perms_grid.set_column_spacing(24);
        for (col, label) in ["Leer", "Escribir", "Ejecutar"].iter().enumerate() {
            perms_grid.attach(&gtk::Label::builder().label(crate::i18n::tr(label)).css_classes(["dim-label"]).build(), col as i32 + 1, 0, 1, 1);
        }
        let mut checks = Vec::new();
        for (row_idx, (owner_label, shift)) in [("Dueño", 6), ("Grupo", 3), ("Otros", 0)].iter().enumerate() {
            perms_grid.attach(&gtk::Label::builder().label(crate::i18n::tr(owner_label)).halign(gtk::Align::Start).build(), 0, row_idx as i32 + 1, 1, 1);
            for (bit_idx, bit) in [4, 2, 1].iter().enumerate() {
                let check = gtk::CheckButton::new();
                check.set_halign(gtk::Align::Center);
                check.set_active(mode & (bit << shift) != 0);
                perms_grid.attach(&check, bit_idx as i32 + 1, row_idx as i32 + 1, 1, 1);
                checks.push(check);
            }
        }
        body.append(&perms_grid);
        let recursive_check = gtk::CheckButton::with_label(crate::i18n::tr("Aplicar también a todo el contenido"));
        recursive_check.set_margin_top(8);
        recursive_check.set_visible(props.is_dir);
        body.append(&recursive_check);
        let save_perms_btn = gtk::Button::with_label(crate::i18n::tr("Guardar permisos"));
        save_perms_btn.set_halign(gtk::Align::Start);
        save_perms_btn.set_margin_top(8);
        {
            let path = props.path.clone();
            save_perms_btn.connect_clicked(move |btn| {
                let mut new_mode = 0u32;
                let bits = [0o400, 0o200, 0o100, 0o040, 0o020, 0o010, 0o004, 0o002, 0o001];
                for (check, bit) in checks.iter().zip(bits.iter()) {
                    if check.is_active() {
                        new_mode |= bit;
                    }
                }
                let result = if recursive_check.is_active() {
                    fs_ops::set_permissions_recursive(&path, &format!("{new_mode:o}")).map(|_| ())
                } else {
                    fs_ops::set_permissions(path.clone(), format!("{new_mode:o}"))
                };
                match result {
                    Ok(()) => btn.set_label(crate::i18n::tr("Guardado ✓")),
                    Err(e) => btn.set_label(&crate::i18n::tr_dyn(&format!("Error: {e}"))),
                }
            });
        }
        body.append(&save_perms_btn);
        stack.add_titled(&scrolled(&body), Some("perms"), crate::i18n::tr("Permisos"));
    }

    // ---------------- Sumas de verificación ----------------
    {
        let body = page();
        let hint = gtk::Label::new(Some(if props.is_dir { "Las sumas de verificación son solo para archivos." } else { "Se calculan bajo pedido: en archivos grandes puede tardar." }));
        hint.set_xalign(0.0);
        hint.set_wrap(true);
        hint.add_css_class("dim-label");
        body.append(&hint);
        let checksum_box = gtk::Box::new(gtk::Orientation::Vertical, 8);
        let checksum_btn = gtk::Button::with_label(crate::i18n::tr("Calcular"));
        checksum_btn.set_halign(gtk::Align::Start);
        checksum_btn.set_sensitive(!props.is_dir);
        {
            let path = props.path.clone();
            let checksum_box = checksum_box.clone();
            checksum_btn.connect_clicked(move |btn| {
                btn.set_sensitive(false);
                btn.set_label(crate::i18n::tr("Calculando…"));
                let (tx, rx) = std::sync::mpsc::channel::<Result<file_details::Checksums, String>>();
                let path = path.clone();
                std::thread::spawn(move || {
                    let _ = tx.send(file_details::compute_checksums(path));
                });
                let btn2 = btn.clone();
                let checksum_box = checksum_box.clone();
                gtk::glib::source::timeout_add_local(std::time::Duration::from_millis(150), move || match rx.try_recv() {
                    Ok(Ok(sums)) => {
                        for (label, value) in [("MD5", sums.md5), ("SHA-1", sums.sha1), ("SHA-256", sums.sha256)] {
                            let line = gtk::Box::new(gtk::Orientation::Horizontal, 8);
                            let lbl = gtk::Label::new(Some(&format!("{label}  {value}")));
                            lbl.set_xalign(0.0);
                            lbl.set_hexpand(true);
                            lbl.set_selectable(true);
                            lbl.set_focusable(false);
                            lbl.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
                            lbl.add_css_class("tabular-data");
                            let copy = gtk::Button::from_icon_name("edit-copy-symbolic");
                            copy.add_css_class("flat");
                            copy.set_tooltip_text(Some(crate::i18n::tr("Copiar")));
                            let value2 = value.clone();
                            copy.connect_clicked(move |b| b.clipboard().set_text(&value2));
                            line.append(&lbl);
                            line.append(&copy);
                            checksum_box.append(&line);
                        }
                        btn2.set_visible(false);
                        gtk::glib::ControlFlow::Break
                    }
                    Ok(Err(e)) => {
                        btn2.set_label(&format!("Error: {e}"));
                        btn2.set_sensitive(true);
                        gtk::glib::ControlFlow::Break
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => gtk::glib::ControlFlow::Continue,
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        btn2.set_label(crate::i18n::tr("No se pudo calcular"));
                        btn2.set_sensitive(true);
                        gtk::glib::ControlFlow::Break
                    }
                });
            });
        }
        body.append(&checksum_btn);
        body.append(&checksum_box);
        stack.add_titled(&scrolled(&body), Some("sums"), crate::i18n::tr("Sumas"));
    }

    // ---------------- Detalles (según el tipo) ----------------
    {
        let body = page();
        let mime = props.mime.clone().unwrap_or_default();
        if props.is_dir {
            body.append(&gtk::Label::builder().label(crate::i18n::tr("Las carpetas no tienen detalles propios.")).css_classes(["dim-label"]).halign(gtk::Align::Start).build());
        } else {
            if mime.starts_with("image/") {
                if let Some(i) = file_details::get_image_details(props.path.clone()) {
                    body.append(&row("Dimensiones", format!("{} × {} px", i.width, i.height)));
                }
            }
            if mime.starts_with("audio/") {
                if let Some(a) = file_details::get_audio_details(props.path.clone()) {
                    for (label, val) in [("Título", a.title.clone()), ("Artista", a.artist.clone()), ("Álbum", a.album.clone())] {
                        if let Some(v) = val {
                            body.append(&row(label, v));
                        }
                    }
                    if let Some(d) = a.duration_secs {
                        body.append(&row("Duración", format!("{}:{:02}", d / 60, d % 60)));
                    }
                    if let Some(br) = a.bitrate_kbps {
                        body.append(&row("Bitrate", format!("{br} kbps")));
                    }
                    if let Some(sr) = a.sample_rate_hz {
                        body.append(&row("Frecuencia", format!("{sr} Hz")));
                    }
                    if let Some(ch) = a.channels {
                        body.append(&row("Canales", ch.to_string()));
                    }
                }
            }
            // El resto (video, EXIF de fotos, PDF) viene de herramientas externas:
            // en un hilo, con un aviso mientras tanto.
            let extra_box = gtk::Box::new(gtk::Orientation::Vertical, 8);
            let loading = gtk::Label::new(Some(crate::i18n::tr("Leyendo detalles…")));
            loading.set_xalign(0.0);
            loading.add_css_class("dim-label");
            extra_box.append(&loading);
            body.append(&extra_box);
            let (tx, rx) = std::sync::mpsc::channel::<Vec<(String, String)>>();
            let path = props.path.clone();
            let mime2 = mime.clone();
            let already_has_audio_rows = mime.starts_with("audio/");
            std::thread::spawn(move || {
                let _ = tx.send(file_details::get_extra_details(&path, &mime2));
            });
            let extra_box2 = extra_box.clone();
            gtk::glib::source::timeout_add_local(std::time::Duration::from_millis(150), move || match rx.try_recv() {
                Ok(rows) => {
                    while let Some(c) = extra_box2.first_child() {
                        extra_box2.remove(&c);
                    }
                    for (label, value) in rows {
                        // Para audio, lofty ya mostró título/artista/álbum arriba.
                        if already_has_audio_rows && matches!(label.as_str(), "Título" | "Artista" | "Álbum" | "Duración") {
                            continue;
                        }
                        let r = gtk::Box::new(gtk::Orientation::Horizontal, 12);
                        let l = gtk::Label::new(Some(&label));
                        l.set_width_chars(12);
                        l.set_xalign(0.0);
                        l.set_valign(gtk::Align::Start);
                        l.add_css_class("dim-label");
                        let v = gtk::Label::new(Some(&value));
                        v.set_xalign(0.0);
                        v.set_hexpand(true);
                        v.set_wrap(true);
                        v.set_selectable(true);
                        v.set_focusable(false);
                        r.append(&l);
                        r.append(&v);
                        extra_box2.append(&r);
                    }
                    if extra_box2.first_child().is_none() {
                        let none = gtk::Label::new(Some(if already_has_audio_rows { "" } else { "No hay más detalles para este tipo de archivo." }));
                        none.set_xalign(0.0);
                        none.add_css_class("dim-label");
                        extra_box2.append(&none);
                    }
                    gtk::glib::ControlFlow::Break
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => gtk::glib::ControlFlow::Continue,
                Err(_) => gtk::glib::ControlFlow::Break,
            });
        }
        stack.add_titled(&scrolled(&body), Some("details"), crate::i18n::tr("Detalles"));
    }

    // Cerrar (por la X de la barra o por Escape) también refresca la lista.
    win.connect_close_request(move |_| {
        on_changed();
        gtk::glib::Propagation::Proceed
    });
    win.set_child(Some(&stack));
    win.present();
}

use crate::format::{format_ts, human_size};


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
    let q: Vec<char> = query.to_lowercase().chars().filter(|c| !c.is_whitespace()).collect();
    if q.is_empty() {
        return Some(0);
    }
    let name_start = path.rfind('/').map(|i| i + 1).unwrap_or(0);
    // Lo que empieza igual que el nombre de la carpeta, o lo contiene seguido, va primero.
    let name_lower = path[name_start..].to_lowercase();
    let q_str: String = q.iter().collect();
    if name_lower == q_str {
        return Some(-300);
    } else if name_lower.starts_with(&q_str) {
        return Some(-200 + name_lower.len() as i32);
    } else if name_lower.contains(&q_str) {
        return Some(-100 + name_lower.len() as i32);
    }
    let lower: Vec<char> = path.to_lowercase().chars().collect();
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

/// "Ir a carpeta" (Ctrl+P): cuadro de búsqueda difusa sobre carpetas recientes, marcadores y las
/// carpetas de tu usuario. Enter (o un clic) navega.
pub fn quick_go(parent: &gtk::Window, candidates: Vec<String>, on_pick: impl Fn(String) + 'static) {
    let win = gtk::Window::builder()
        .transient_for(parent)
        .modal(true)
        .icon_name("waypoint-explorer")
        .title(crate::i18n::tr("Ir a carpeta"))
        .default_width(560)
        .default_height(420)
        .build();
    bind_escape_to_close(&win);
    let root = gtk::Box::new(gtk::Orientation::Vertical, 8);
    root.set_margin_all(12);
    let entry = gtk::SearchEntry::new();
    entry.set_placeholder_text(Some(crate::i18n::tr("Escribí parte del nombre de una carpeta…")));
    root.append(&entry);
    let list = gtk::ListBox::new();
    list.set_selection_mode(gtk::SelectionMode::Single);
    list.add_css_class("navigation-sidebar");
    let scroll = gtk::ScrolledWindow::new();
    scroll.set_vexpand(true);
    scroll.set_hscrollbar_policy(gtk::PolicyType::Never);
    scroll.set_child(Some(&list));
    root.append(&scroll);
    win.set_child(Some(&root));

    let home = std::env::var("HOME").unwrap_or_default();
    let shown = std::rc::Rc::new(std::cell::RefCell::new(Vec::<String>::new()));
    let refill = {
        let (list, shown, candidates, home) = (list.clone(), shown.clone(), std::rc::Rc::new(candidates), home);
        move |query: &str| {
            while let Some(c) = list.first_child() {
                list.remove(&c);
            }
            let mut scored: Vec<(i32, usize, &String)> =
                candidates.iter().enumerate().filter_map(|(i, p)| fuzzy_score(query, p).map(|s| (s, i, p))).collect();
            // Sin texto se respeta el orden original (recientes primero).
            scored.sort_by_key(|(s, i, _)| (*s, *i));
            let mut out = Vec::new();
            for (_, _, path) in scored.into_iter().take(60) {
                let row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
                row.set_margin_all(4);
                row.append(&gtk::Image::from_icon_name("folder-symbolic"));
                let text = gtk::Box::new(gtk::Orientation::Vertical, 0);
                let name = std::path::Path::new(path).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| path.clone());
                let nl = gtk::Label::new(Some(&name));
                nl.set_xalign(0.0);
                text.append(&nl);
                let shown_path = path.strip_prefix(&home).map(|r| format!("~{r}")).unwrap_or_else(|| path.clone());
                let pl = gtk::Label::new(Some(&shown_path));
                pl.set_xalign(0.0);
                pl.add_css_class("dim-label");
                pl.add_css_class("caption");
                pl.set_ellipsize(gtk::pango::EllipsizeMode::Start);
                text.append(&pl);
                row.append(&text);
                list.append(&row);
                out.push(path.clone());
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
            let path = shown.borrow().get(index.max(0) as usize).cloned();
            if let Some(p) = path {
                win.close();
                on_pick(p);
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
    let hint = gtk::Label::new(Some(crate::i18n::tr("Ejemplos: sftp://servidor, smb://servidor/recurso, ftp://servidor, davs://servidor/ruta. Si hace falta usuario y contraseña, se piden al conectar.")));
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
