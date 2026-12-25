// Ventana de Preferencias. Secciones en una barra lateral; cada ajuste es una
// fila "título + descripción + control" (interruptor, segmentado, selector de
// carpeta, lista de extensiones...) agrupadas en tarjetas.
//
// Dos clases de cosas, a propósito separadas:
// - Ajustes de verdad (se guardan en preferences::AppPrefs): General,
//   Apariencia, Archivos, Búsqueda.
// - Herramientas puntuales (no guardan estado, solo abren otra ventana):
//   Herramientas.
//
// Los ajustes que la app tiene que aplicar EN VIVO (tema, botones de ventana,
// carpeta de inicio, lista de apps) llegan como callbacks que arma main.rs
// alrededor de sender.input(...); el resto se guarda directo acá y se avisa
// con `on_prefs_changed` para que main.rs relea lo que necesite.
use crate::preferences;
use gtk::prelude::*;
use relm4::RelmWidgetExt;
use std::rc::Rc;

pub struct PrefsCallbacks {
    pub on_set_theme: Rc<dyn Fn(String)>,
    pub on_set_winbtn: Rc<dyn Fn(String)>,
    pub on_set_startup_folder: Rc<dyn Fn(String)>,
    pub on_set_two_rows: Rc<dyn Fn(bool)>,
    pub on_toggle_bar_item: Rc<dyn Fn(String)>,
    pub on_prefs_changed: Rc<dyn Fn()>,
    pub on_open_default_app: Rc<dyn Fn()>,
    pub on_open_icon_themes: Rc<dyn Fn()>,
    pub on_icons_changed: Rc<dyn Fn()>,
    pub on_open_disk_usage: Rc<dyn Fn()>,
    pub on_open_duplicates: Rc<dyn Fn()>,
    pub on_open_rules: Rc<dyn Fn()>,
    pub on_open_updater: Rc<dyn Fn()>,
}

fn segmented(current: &str, options: &[(&str, &str)], on_change: Rc<dyn Fn(String)>) -> gtk::Box {
    let seg = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    seg.add_css_class("prefs-seg");
    seg.set_valign(gtk::Align::Center);
    let mut first_btn: Option<gtk::ToggleButton> = None;
    for (label, value) in options {
        let btn = gtk::ToggleButton::builder().label(crate::i18n::tr_dyn(label)).build();
        if let Some(f) = &first_btn {
            btn.set_group(Some(f));
        } else {
            first_btn = Some(btn.clone());
        }
        btn.set_active(*value == current);
        btn.add_css_class("seg-btn");
        let on_change = on_change.clone();
        let value = value.to_string();
        btn.connect_toggled(move |b| {
            if b.is_active() {
                on_change(value.clone());
            }
        });
        seg.append(&btn);
    }
    seg
}

fn tool_button(label: &str, icon: &str, on_click: impl Fn() + 'static) -> gtk::Button {
    let btn = gtk::Button::builder().build();
    let inner = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    inner.append(&gtk::Image::from_icon_name(icon));
    let lbl = gtk::Label::new(Some(&crate::i18n::tr_dyn(label)));
    lbl.set_halign(gtk::Align::Start);
    lbl.set_hexpand(true);
    inner.append(&lbl);
    inner.append(&gtk::Image::from_icon_name("go-next-symbolic"));
    btn.set_child(Some(&inner));
    btn.add_css_class("flat");
    btn.set_halign(gtk::Align::Fill);
    btn.connect_clicked(move |_| on_click());
    btn
}

/// Una fila de ajuste: título y descripción a la izquierda, control a la derecha.
fn setting_row(title: &str, subtitle: &str, control: &impl IsA<gtk::Widget>) -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 16);
    row.add_css_class("prefs-row");
    let text = gtk::Box::new(gtk::Orientation::Vertical, 2);
    text.set_hexpand(true);
    text.set_valign(gtk::Align::Center);
    let t = gtk::Label::new(Some(title));
    t.set_halign(gtk::Align::Start);
    t.set_xalign(0.0);
    t.set_wrap(true);
    text.append(&t);
    if !subtitle.is_empty() {
        let s = gtk::Label::new(Some(subtitle));
        s.set_halign(gtk::Align::Start);
        s.set_xalign(0.0);
        s.set_wrap(true);
        s.add_css_class("dim-label");
        s.add_css_class("caption");
        text.append(&s);
    }
    row.append(&text);
    control.set_valign(gtk::Align::Center);
    row.append(control);
    row
}

/// Tarjeta que agrupa filas con separadores finos entre ellas.
fn group(title: &str, rows: &[gtk::Box]) -> gtk::Box {
    let outer = gtk::Box::new(gtk::Orientation::Vertical, 6);
    if !title.is_empty() {
        let h = gtk::Label::new(Some(title));
        h.set_halign(gtk::Align::Start);
        h.add_css_class("prefs-seg-label");
        outer.append(&h);
    }
    let card = gtk::Box::new(gtk::Orientation::Vertical, 0);
    card.add_css_class("prefs-group");
    for (i, r) in rows.iter().enumerate() {
        if i > 0 {
            card.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        }
        card.append(r);
    }
    outer.append(&card);
    outer
}

fn switch_for(active: bool, on_change: impl Fn(bool) + 'static) -> gtk::Switch {
    let sw = gtk::Switch::new();
    sw.set_active(active);
    sw.connect_state_set(move |_, state| {
        on_change(state);
        gtk::glib::Propagation::Proceed
    });
    sw
}

/// Cambia un campo de las preferencias guardadas y avisa a main.rs.
fn update_prefs(notify: &Rc<dyn Fn()>, f: impl FnOnce(&mut preferences::AppPrefs)) {
    let mut p = preferences::load();
    f(&mut p);
    preferences::save(&p);
    notify();
}

fn page_scroller(content: &gtk::Box) -> gtk::ScrolledWindow {
    content.set_margin_all(18);
    let sw = gtk::ScrolledWindow::new();
    sw.set_hscrollbar_policy(gtk::PolicyType::Never);
    sw.set_child(Some(content));
    sw
}

/// Lista editable de extensiones que siempre piden confirmación al borrar.
fn extension_editor(notify: Rc<dyn Fn()>) -> gtk::Box {
    let root = gtk::Box::new(gtk::Orientation::Vertical, 8);
    root.set_hexpand(true);
    let chips = gtk::FlowBox::new();
    chips.set_selection_mode(gtk::SelectionMode::None);
    chips.set_max_children_per_line(6);
    chips.set_column_spacing(4);
    chips.set_row_spacing(4);
    root.append(&chips);

    let add_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let entry = gtk::Entry::new();
    entry.set_placeholder_text(Some(crate::i18n::tr("ej. blend, psd, zip")));
    entry.set_hexpand(true);
    let add_btn = gtk::Button::with_label(crate::i18n::tr("Agregar"));
    add_row.append(&entry);
    add_row.append(&add_btn);
    root.append(&add_row);

    let rebuild: Rc<std::cell::RefCell<Option<Rc<dyn Fn()>>>> = Rc::new(std::cell::RefCell::new(None));
    let rebuild_fn: Rc<dyn Fn()> = {
        let chips = chips.clone();
        let notify = notify.clone();
        let rebuild = rebuild.clone();
        Rc::new(move || {
            while let Some(c) = chips.first_child() {
                chips.remove(&c);
            }
            for ext in preferences::load().confirm_delete_extensions {
                let btn = gtk::Button::with_label(&format!(".{ext}  \u{2715}"));
                btn.add_css_class("pill");
                btn.set_tooltip_text(Some(crate::i18n::tr("Quitar")));
                let notify = notify.clone();
                let rebuild = rebuild.clone();
                let ext2 = ext.clone();
                btn.connect_clicked(move |_| {
                    update_prefs(&notify, |p| p.confirm_delete_extensions.retain(|x| *x != ext2));
                    if let Some(r) = rebuild.borrow().as_ref() {
                        r();
                    }
                });
                chips.append(&btn);
            }
        })
    };
    *rebuild.borrow_mut() = Some(rebuild_fn.clone());
    rebuild_fn();

    let do_add: Rc<dyn Fn()> = {
        let entry = entry.clone();
        let notify = notify.clone();
        let rebuild_fn = rebuild_fn.clone();
        Rc::new(move || {
            let new: Vec<String> = entry
                .text()
                .split(|c: char| c == ',' || c.is_whitespace())
                .map(|s| s.trim().trim_start_matches('.').to_lowercase())
                .filter(|s| !s.is_empty())
                .collect();
            if new.is_empty() {
                return;
            }
            update_prefs(&notify, |p| {
                for e in new {
                    if !p.confirm_delete_extensions.contains(&e) {
                        p.confirm_delete_extensions.push(e);
                    }
                }
            });
            entry.set_text("");
            rebuild_fn();
        })
    };
    {
        let do_add = do_add.clone();
        add_btn.connect_clicked(move |_| do_add());
    }
    entry.connect_activate(move |_| do_add());
    root
}

pub fn show(parent: &gtk::Window, current_theme: &str, current_winbtn: &str, current_startup_folder: &str, current_two_rows: bool, start_page: Option<&str>, cb: PrefsCallbacks) {
    let win = gtk::Window::builder().transient_for(parent).modal(false).icon_name("waypoint-explorer").default_width(780).default_height(580).build();
    crate::screenfit::fit(&win);
    win.add_css_class("prefs-window");
    crate::dialogs::bind_escape_to_close(&win);
    crate::dialogs::slim_titlebar(&win, crate::i18n::tr("Preferencias"));

    let stack = gtk::Stack::new();
    stack.set_hexpand(true);
    stack.set_vexpand(true);
    stack.set_transition_type(gtk::StackTransitionType::Crossfade);
    // Navegación propia (lista plana con la sección elegida marcada con una barra
    // de acento a la izquierda), en vez de GtkStackSidebar con su selección redondeada.
    let nav = gtk::ListBox::new();
    nav.add_css_class("prefs-nav");
    nav.set_selection_mode(gtk::SelectionMode::Single);
    nav.set_width_request(190);

    let prefs = preferences::load();
    let notify = cb.on_prefs_changed.clone();

    // --- General
    {
        let page = gtk::Box::new(gtk::Orientation::Vertical, 18);

        let folder_label = gtk::Label::new(Some(if current_startup_folder.is_empty() { crate::i18n::tr("Inicio") } else { current_startup_folder }));
        folder_label.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
        folder_label.set_max_width_chars(26);
        folder_label.add_css_class("dim-label");
        let choose = gtk::Button::with_label(crate::i18n::tr("Elegir\u{2026}"));
        let reset = gtk::Button::with_label(crate::i18n::tr("Restablecer"));
        reset.set_tooltip_text(Some(crate::i18n::tr("Volver a abrir en tu carpeta personal")));
        let folder_ctl = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        folder_ctl.append(&folder_label);
        folder_ctl.append(&choose);
        folder_ctl.append(&reset);
        {
            let on_set = cb.on_set_startup_folder.clone();
            let folder_label = folder_label.clone();
            let win_ref = win.clone();
            choose.connect_clicked(move |_| {
                let dialog = gtk::FileDialog::builder().title(crate::i18n::tr("Elegir carpeta de inicio")).build();
                let on_set = on_set.clone();
                let folder_label = folder_label.clone();
                dialog.select_folder(Some(&win_ref), gtk::gio::Cancellable::NONE, move |res| {
                    if let Some(path) = res.ok().and_then(|f| f.path()) {
                        let path = path.to_string_lossy().to_string();
                        folder_label.set_label(&path);
                        on_set(path);
                    }
                });
            });
        }
        {
            let on_set = cb.on_set_startup_folder.clone();
            let folder_label = folder_label.clone();
            reset.connect_clicked(move |_| {
                folder_label.set_label(crate::i18n::tr("Inicio"));
                on_set(String::new());
            });
        }

        let restore_sw = switch_for(prefs.restore_tabs, {
            let notify = notify.clone();
            move |v| update_prefs(&notify, |p| p.restore_tabs = v)
        });
        let view_seg = segmented(
            if prefs.view_mode == "grid" { "grid" } else { "list" },
            &[("Lista", "list"), ("Grilla", "grid")],
            {
                let notify = notify.clone();
                Rc::new(move |v| update_prefs(&notify, |p| p.view_mode = v))
            },
        );
        let trash_seg = segmented(
            match prefs.trash_auto_empty_days {
                7 => "7",
                30 => "30",
                90 => "90",
                _ => "0",
            },
            &[("Nunca", "0"), ("7 días", "7"), ("30 días", "30"), ("90 días", "90")],
            {
                let notify = notify.clone();
                Rc::new(move |v| update_prefs(&notify, |p| p.trash_auto_empty_days = v.parse().unwrap_or(0)))
            },
        );
        let recents_sw = switch_for(prefs.show_recents, {
            let notify = notify.clone();
            move |v| update_prefs(&notify, |p| p.show_recents = v)
        });
        let section_sw = |name: &'static str| {
            let notify = notify.clone();
            switch_for(!prefs.sidebar_hidden.iter().any(|h| h == name), move |v| {
                update_prefs(&notify, |p| {
                    p.sidebar_hidden.retain(|h| h != name);
                    if !v {
                        p.sidebar_hidden.push(name.to_string());
                    }
                })
            })
        };
        let (units_sw, tags_sw, searches_sw, net_sw) = (section_sw("Unidades"), section_sw("Etiquetas"), section_sw("Búsquedas"), section_sw("Red"));
        let folders_first_sw = switch_for(prefs.folders_first, {
            let notify = notify.clone();
            move |v| update_prefs(&notify, |p| p.folders_first = v)
        });

        page.append(&group(
            crate::i18n::tr("Al iniciar"),
            &[
                setting_row(crate::i18n::tr("Carpeta de inicio"), "", &folder_ctl),
                setting_row(crate::i18n::tr("Restaurar pestañas"), "", &restore_sw),
                setting_row(crate::i18n::tr("Vista predeterminada"), "", &view_seg),
            ],
        ));
        let ask_drop_sw = switch_for(prefs.ask_on_external_drop, {
            let notify = notify.clone();
            move |v| update_prefs(&notify, |p| p.ask_on_external_drop = v)
        });
        let single_click_sw = switch_for(prefs.single_click_open, {
            let notify = notify.clone();
            move |v| update_prefs(&notify, |p| p.single_click_open = v)
        });
        let verify_sw = switch_for(prefs.verify_copies, {
            let notify = notify.clone();
            move |v| update_prefs(&notify, |p| p.verify_copies = v)
        });
        let git_sw = switch_for(!prefs.git_off, {
            let notify = notify.clone();
            move |v| update_prefs(&notify, |p| p.git_off = !v)
        });
        let date_seg = segmented(
            match prefs.date_format.as_str() {
                "dmy" => "dmy",
                "iso" => "iso",
                "mdy" => "mdy",
                _ => "rel",
            },
            &[("Relativa", "rel"), ("31/12/2026", "dmy"), ("2026-12-31", "iso"), ("12/31/2026", "mdy")],
            {
                let notify = notify.clone();
                Rc::new(move |v| update_prefs(&notify, |p| p.date_format = v))
            },
        );
        let density_seg = segmented(
            match prefs.density.as_str() {
                "compact" => "compact",
                "roomy" => "roomy",
                _ => "normal",
            },
            &[("Compacta", "compact"), ("Normal", "normal"), ("Amplia", "roomy")],
            {
                let notify = notify.clone();
                Rc::new(move |v| update_prefs(&notify, |p| p.density = if v == "normal" { String::new() } else { v.to_string() }))
            },
        );
        let thumbs_sw = switch_for(!prefs.thumbnails_off, {
            let notify = notify.clone();
            move |v| update_prefs(&notify, |p| p.thumbnails_off = !v)
        });
        let thumb_max_seg = segmented(
            match prefs.thumb_max_mb {
                50 => "50",
                500 => "500",
                _ => "0",
            },
            &[("Sin límite", "0"), ("50 MB", "50"), ("500 MB", "500")],
            {
                let notify = notify.clone();
                Rc::new(move |v| update_prefs(&notify, |p| p.thumb_max_mb = v.parse().unwrap_or(0)))
            },
        );
        let folder_view_sw = switch_for(prefs.remember_folder_view, {
            let notify = notify.clone();
            move |v| update_prefs(&notify, |p| p.remember_folder_view = v)
        });
        page.append(&group(
            crate::i18n::tr("Listado"),
            &[
                setting_row(crate::i18n::tr("Preguntar al soltar desde otras apps"), crate::i18n::tr("Con Ctrl siempre copia."), &ask_drop_sw),
                setting_row(crate::i18n::tr("Abrir con un clic"), "", &single_click_sw),
                setting_row(crate::i18n::tr("Recordar la vista por carpeta"), "", &folder_view_sw),
                setting_row(crate::i18n::tr("Miniaturas"), "", &thumbs_sw),
                setting_row(crate::i18n::tr("Tamaño máximo para miniaturas"), "", &thumb_max_seg),
                setting_row(crate::i18n::tr("Densidad de la lista"), "", &density_seg),
                setting_row(crate::i18n::tr("Formato de fecha"), "", &date_seg),
                setting_row(crate::i18n::tr("Verificar las copias"), crate::i18n::tr("Compara cada copia con el original (SHA-256). Tarda más."), &verify_sw),
                setting_row(crate::i18n::tr("Estado de Git"), "", &git_sw),
                setting_row(crate::i18n::tr("Vaciar la papelera sola"), crate::i18n::tr("Al abrir la app, borra para siempre lo más antiguo."), &trash_seg),
                setting_row(crate::i18n::tr("Carpetas primero"), "", &folders_first_sw),
            ],
        ));
        // Opciones del menú contextual: interruptor para esconder y flechas para reordenar
        // (Abrir con va siempre primero, con las acciones principales).
        let ctx_info = |id: &str| -> &'static str {
            match id {
                "openwith" => "Abrir con…",
                "bookmark" => "Agregar a marcadores",
                "shortcut" => "Crear acceso directo",
                "compress" => "Comprimir",
                "compressopts" => "Comprimir con opciones…",
                "tags" => "Etiquetas",
                "share" => "Compartir",
                "favorite" => "Agregar a favoritos",
                _ => "Enviar a…",
            }
        };
        let make_switch = |id: &'static str| {
            let on = !prefs.context_hidden.iter().any(|h| h == id);
            switch_for(on, {
                let notify = notify.clone();
                move |v| {
                    update_prefs(&notify, |p| {
                        p.context_hidden.retain(|h| h != id);
                        if !v {
                            p.context_hidden.push(id.to_string());
                        }
                    })
                }
            })
        };
        let order: Rc<std::cell::RefCell<Vec<&'static str>>> = Rc::new(std::cell::RefCell::new(preferences::context_order(&prefs.context_order)));
        let card: Rc<std::cell::RefCell<Option<gtk::Box>>> = Rc::new(std::cell::RefCell::new(None));
        let rows: std::collections::HashMap<&'static str, gtk::Box> =
            preferences::CONTEXT_ORDERABLE
                .iter()
                .map(|&id| {
                    let name = ctx_info(id);
                    let controls = gtk::Box::new(gtk::Orientation::Horizontal, 6);
                    for (icon, delta, tip) in [("go-up-symbolic", -1i32, "Subir opción"), ("go-down-symbolic", 1, "Bajar opción")] {
                        let b = gtk::Button::from_icon_name(icon);
                        b.add_css_class("flat");
                        b.set_tooltip_text(Some(crate::i18n::tr(tip)));
                        let (order, card, notify) = (order.clone(), card.clone(), notify.clone());
                        b.connect_clicked(move |_| {
                            {
                                let mut o = order.borrow_mut();
                                let Some(pos) = o.iter().position(|x| *x == id) else { return };
                                let to = pos as i32 + delta;
                                if to < 0 || to >= o.len() as i32 {
                                    return;
                                }
                                o.swap(pos, to as usize);
                                let saved: Vec<String> = o.iter().map(|s| s.to_string()).collect();
                                update_prefs(&notify, |p| p.context_order = saved);
                            }
                            if let Some(card) = card.borrow().as_ref() {
                                // Reordena las filas ya armadas dentro de la tarjeta.
                                let ids = order.borrow().clone();
                                let mut children = Vec::new();
                                let mut c = card.first_child();
                                while let Some(w) = c {
                                    c = w.next_sibling();
                                    children.push(w);
                                }
                                let by_name: std::collections::HashMap<String, gtk::Widget> = children.iter().filter(|w| w.is::<gtk::Box>()).map(|w| (w.widget_name().to_string(), w.clone())).collect();
                                let seps: Vec<gtk::Widget> = children.iter().filter(|w| w.is::<gtk::Separator>()).cloned().collect();
                                let mut prev: Option<gtk::Widget> = by_name.get("ctx-openwith").cloned();
                                let mut si = 1;
                                for id in ids {
                                    if let (Some(sep), Some(row)) = (seps.get(si), by_name.get(&format!("ctx-{id}"))) {
                                        card.reorder_child_after(sep, prev.as_ref());
                                        card.reorder_child_after(row, Some(sep));
                                        prev = Some(row.clone());
                                        si += 1;
                                    }
                                }
                            }
                        });
                        controls.append(&b);
                    }
                    controls.append(&make_switch(id));
                    let row = setting_row(crate::i18n::tr(name), "", &controls);
                    row.set_widget_name(&format!("ctx-{id}"));
                    (id, row)
                })
                .collect::<std::collections::HashMap<_, _>>();
        let oname = ctx_info("openwith");
        let open_row = setting_row(crate::i18n::tr(oname), "", &make_switch("openwith"));
        open_row.set_widget_name("ctx-openwith");
        let mut ctx_rows: Vec<gtk::Box> = vec![open_row];
        for id in order.borrow().iter() {
            ctx_rows.push(rows[id].clone());
        }
        let ctx_group = group(crate::i18n::tr("Menú contextual"), &ctx_rows);
        *card.borrow_mut() = ctx_group.last_child().and_then(|w| w.downcast::<gtk::Box>().ok());
        page.append(&ctx_group);
        page.append(&group(
            crate::i18n::tr("Panel lateral"),
            &[
                setting_row(crate::i18n::tr("Carpetas recientes"), "", &recents_sw),
                setting_row(crate::i18n::tr("Unidades"), "", &units_sw),
                setting_row(crate::i18n::tr("Etiquetas"), "", &tags_sw),
                setting_row(crate::i18n::tr("Búsquedas guardadas"), "", &searches_sw),
                setting_row(crate::i18n::tr("Red"), "", &net_sw),
            ],
        ));
        stack.add_titled(&page_scroller(&page), Some("general"), crate::i18n::tr("General"));
    }

    // --- Apariencia
    {
        let page = gtk::Box::new(gtk::Orientation::Vertical, 18);
        let theme_seg = segmented(current_theme, &[("Claro", "light"), ("Oscuro", "dark"), ("Sistema", "system"), ("Colores del sistema", "colors")], cb.on_set_theme.clone());
        let winbtn_seg = segmented(current_winbtn, &[("Del sistema", "system"), ("Personalizado", "custom")], cb.on_set_winbtn.clone());
        page.append(&group(
            "",
            &[
                setting_row(crate::i18n::tr("Tema"), "", &theme_seg),
                setting_row(crate::i18n::tr("Botones de ventana"), "", &winbtn_seg),
            ],
        ));
        let font_seg = segmented(
            if prefs.ui_font == "archivo" { "archivo" } else { "system" },
            &[("Del sistema", "system"), ("Archivo", "archivo")],
            {
                let notify = notify.clone();
                Rc::new(move |v| {
                    update_prefs(&notify, |p| p.ui_font = v);
                    preferences::reload_css();
                })
            },
        );
        page.append(&group("", &[setting_row(crate::i18n::tr("Letra"), crate::i18n::tr("Archivo viene incluida en la app."), &font_seg)]));
        let lang_codes: Vec<&str> = std::iter::once("auto").chain(crate::i18n::LANGUAGES.iter().map(|(c, _)| *c)).collect();
        let lang_names: Vec<String> = std::iter::once(crate::i18n::tr("Automático").to_string()).chain(crate::i18n::LANGUAGES.iter().map(|(_, n)| n.to_string())).collect();
        let lang_refs: Vec<&str> = lang_names.iter().map(|s| s.as_str()).collect();
        let lang_dd = gtk::DropDown::new(Some(gtk::StringList::new(&lang_refs)), gtk::Expression::NONE);
        lang_dd.set_selected(lang_codes.iter().position(|c| *c == prefs.language.as_str()).unwrap_or(0) as u32);
        {
            let notify = notify.clone();
            let codes: Vec<String> = lang_codes.iter().map(|c| c.to_string()).collect();
            lang_dd.connect_selected_notify(move |d| {
                if let Some(code) = codes.get(d.selected() as usize) {
                    let code = code.clone();
                    update_prefs(&notify, |p| p.language = code);
                }
            });
        }
        page.append(&group(
            "",
            &[setting_row(crate::i18n::tr("Idioma"), crate::i18n::tr("Se aplica al volver a abrir la app. Automático usa el idioma del sistema."), &lang_dd)],
        ));
        let layout_seg = segmented(
            if current_two_rows { "two" } else { "one" },
            &[("Dos filas", "two"), ("Una sola", "one")],
            {
                let f = cb.on_set_two_rows.clone();
                Rc::new(move |v| f(v == "two"))
            },
        );
        // Qué botones se ven en la barra de comandos.
        let bar_items = gtk::Grid::new();
        bar_items.set_column_spacing(18);
        bar_items.set_row_spacing(4);
        bar_items.set_valign(gtk::Align::Center);
        for (i, (id, label)) in crate::commandbar::ITEMS.iter().enumerate() {
            let check = gtk::CheckButton::with_label(crate::i18n::tr(label));
            check.set_active(!prefs.command_bar_hidden.iter().any(|h| h == id));
            let f = cb.on_toggle_bar_item.clone();
            check.connect_toggled(move |_| f(id.to_string()));
            bar_items.attach(&check, (i % 2) as i32, (i / 2) as i32, 1, 1);
        }
        page.append(&group(
            crate::i18n::tr("Barras"),
            &[
                setting_row(crate::i18n::tr("Diseño de la barra superior"), "", &layout_seg),
                setting_row(crate::i18n::tr("Botones de la barra de comandos"), "", &bar_items),
            ],
        ));
        let highlight_seg = segmented(
            match prefs.highlight_style.as_str() {
                "soft" => "soft",
                "outline" => "outline",
                "accent" => "accent",
                _ => "neutral",
            },
            &[("Neutro", "neutral"), ("Suave", "soft"), ("Contorno", "outline"), ("Acento", "accent")],
            {
                let notify = notify.clone();
                Rc::new(move |v| {
                    preferences::apply_highlight_style(&v);
                    update_prefs(&notify, |p| p.highlight_style = v)
                })
            },
        );
        page.append(&group(
            crate::i18n::tr("Resaltado"),
            &[setting_row(
                crate::i18n::tr("Selección y botón Nuevo"),
                "",
                &highlight_seg,
            )],
        ));
        let motion_sw = switch_for(prefs.reduce_motion, {
            let notify = notify.clone();
            move |v| {
                preferences::apply_reduce_motion(v);
                update_prefs(&notify, |p| p.reduce_motion = v)
            }
        });
        let contrast_sw = switch_for(prefs.high_contrast, {
            let notify = notify.clone();
            move |v| {
                preferences::apply_high_contrast(v);
                update_prefs(&notify, |p| p.high_contrast = v)
            }
        });
        page.append(&group(
            crate::i18n::tr("Accesibilidad"),
            &[
                setting_row(crate::i18n::tr("Reducir animaciones"), "", &motion_sw),
                setting_row(crate::i18n::tr("Más contraste"), "", &contrast_sw),
            ],
        ));
        let icons_btn = tool_button("Temas de íconos\u{2026}", "preferences-desktop-theme-symbolic", {
            let f = cb.on_open_icon_themes.clone();
            move || f()
        });
        let icon_pick = gtk::Box::new(gtk::Orientation::Vertical, 0);
        icon_pick.add_css_class("prefs-row");
        icon_pick.append(&crate::icon_choice::build(cb.on_icons_changed.clone()));
        page.append(&group(crate::i18n::tr("Íconos"), &[icon_pick, setting_row(crate::i18n::tr("Temas de íconos propios"), "", &icons_btn)]));
        stack.add_titled(&page_scroller(&page), Some("appearance"), crate::i18n::tr("Apariencia"));
    }

    // --- Archivos
    {
        let page = gtk::Box::new(gtk::Orientation::Vertical, 18);
        let confirm_seg = segmented(
            match prefs.confirm_delete_mode.as_str() {
                "never" => "never",
                "always" => "always",
                _ => "smart",
            },
            &[("Nunca", "never"), ("Según el caso", "smart"), ("Siempre", "always")],
            {
                let notify = notify.clone();
                Rc::new(move |v| update_prefs(&notify, |p| p.confirm_delete_mode = v))
            },
        );
        let archives_sw = switch_for(prefs.confirm_delete_in_archives, {
            let notify = notify.clone();
            move |v| update_prefs(&notify, |p| p.confirm_delete_in_archives = v)
        });
        page.append(&group(
            crate::i18n::tr("Confirmar antes de eliminar"),
            &[
                setting_row(crate::i18n::tr("Al mandar a la papelera"), crate::i18n::tr("\"Según el caso\": 10 o más elementos, carpetas de más de 50 archivos o más de 1 GB."), &confirm_seg),
                setting_row(crate::i18n::tr("Dentro de comprimidos"), "", &archives_sw),
            ],
        ));
        let ext_box = gtk::Box::new(gtk::Orientation::Vertical, 6);
        let ext_desc = gtk::Label::new(Some(crate::i18n::tr("Estos tipos de archivo siempre piden confirmación al eliminarse.")));
        ext_desc.set_halign(gtk::Align::Start);
        ext_desc.add_css_class("dim-label");
        ext_desc.add_css_class("caption");
        ext_box.append(&ext_desc);
        ext_box.append(&extension_editor(notify.clone()));
        let ext_row = gtk::Box::new(gtk::Orientation::Vertical, 0);
        ext_row.add_css_class("prefs-row");
        ext_row.append(&ext_box);
        page.append(&group(crate::i18n::tr("Extensiones que siempre preguntan"), &[ext_row]));

        let rules_btn = tool_button("Reglas de relación\u{2026}", "preferences-system-symbolic", {
            let f = cb.on_open_rules.clone();
            move || f()
        });
        page.append(&group(
            crate::i18n::tr("Archivos relacionados"),
            &[setting_row(crate::i18n::tr("Agrupar archivos que van juntos"), crate::i18n::tr("Por ejemplo un .blend con sus copias de seguridad, o texturas con su base."), &rules_btn)],
        ));
        stack.add_titled(&page_scroller(&page), Some("files"), crate::i18n::tr("Archivos"));
    }

    // --- Búsqueda
    {
        let page = gtk::Box::new(gtk::Orientation::Vertical, 18);
        let rec_sw = switch_for(prefs.search_recursive_default, {
            let notify = notify.clone();
            move |v| update_prefs(&notify, |p| p.search_recursive_default = v)
        });
        let content_sw = switch_for(prefs.search_content_default, {
            let notify = notify.clone();
            move |v| update_prefs(&notify, |p| p.search_content_default = v)
        });
        page.append(&group(
            crate::i18n::tr("Valores iniciales de la búsqueda"),
            &[
                setting_row(crate::i18n::tr("Buscar también en subcarpetas"), "", &rec_sw),
                setting_row(crate::i18n::tr("Buscar dentro del contenido"), crate::i18n::tr("Más lento."), &content_sw),
            ],
        ));
        let tip = gtk::Label::new(Some(crate::i18n::tr("Ignora mayúsculas y acentos. Admite varias palabras y comodines (*.png, foto?).")));
        tip.set_wrap(true);
        tip.set_xalign(0.0);
        tip.add_css_class("dim-label");
        tip.add_css_class("caption");
        page.append(&tip);
        stack.add_titled(&page_scroller(&page), Some("search"), crate::i18n::tr("Búsqueda"));
    }

    // --- Sistema
    {
        let page = gtk::Box::new(gtk::Orientation::Vertical, 18);
        let default_btn = tool_button("Abrir\u{2026}", "preferences-desktop-default-applications-symbolic", {
            let f = cb.on_open_default_app.clone();
            move || f()
        });
        page.append(&group(
            "",
            &[setting_row(crate::i18n::tr("Waypoint Explorer predeterminado y Meta+E"), "", &default_btn)],
        ));

        // Actualizaciones: consulta las releases públicas (ver updater.rs).
        let upd_status = gtk::Label::new(Some(&format!("v{}", crate::updater::VERSION)));
        upd_status.add_css_class("dim-label");
        upd_status.set_wrap(true);
        upd_status.set_width_chars(18);
        upd_status.set_max_width_chars(30);
        upd_status.set_xalign(1.0);
        let upd_btn = gtk::Button::with_label(crate::i18n::tr("Buscar"));
        upd_btn.set_valign(gtk::Align::Center);
        let upd_spinner = gtk::Spinner::new();
        let upd_ctl = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        upd_ctl.append(&upd_spinner);
        upd_ctl.append(&upd_status);
        upd_ctl.append(&upd_btn);
        let pending: Rc<std::cell::RefCell<Option<crate::updater::ReleaseInfo>>> = Rc::new(std::cell::RefCell::new(None));
        {
            let upd_status = upd_status.clone();
            let upd_spinner = upd_spinner.clone();
            let pending = pending.clone();
            upd_btn.connect_clicked(move |btn| {
                // Segundo clic con una actualización encontrada = instalarla.
                let to_install = pending.borrow().clone();
                // Copia que no puede reemplazarse sola: el segundo clic abre la página de la release.
                if let (Some(info), true) = (&to_install, crate::updater::self_update_blocker().is_some()) {
                    let _ = gtk::gio::AppInfo::launch_default_for_uri(&info.page_url, None::<&gtk::gio::AppLaunchContext>);
                    return;
                }
                btn.set_sensitive(false);
                upd_spinner.set_spinning(true);
                let (tx, rx) = std::sync::mpsc::channel::<Result<(Option<crate::updater::ReleaseInfo>, Option<std::path::PathBuf>), String>>();
                std::thread::spawn(move || {
                    let r = match to_install {
                        Some(info) => crate::updater::install(&info).map(|p| (None, Some(p))),
                        None => crate::updater::check_latest().map(|i| (i, None)),
                    };
                    let _ = tx.send(r);
                });
                let btn = btn.clone();
                let upd_status = upd_status.clone();
                let upd_spinner = upd_spinner.clone();
                let pending = pending.clone();
                gtk::glib::timeout_add_local(std::time::Duration::from_millis(200), move || match rx.try_recv() {
                    Ok(result) => {
                        upd_spinner.set_spinning(false);
                        btn.set_sensitive(true);
                        match result {
                            Ok((Some(info), None)) => {
                                upd_status.set_label(&crate::i18n::tr_dyn(&format!("Hay una versión nueva ({})", info.tag)));
                                if !info.notes.trim().is_empty() {
                                    upd_status.set_tooltip_text(Some(&info.notes));
                                }
                                match crate::updater::self_update_blocker() {
                                    Some(reason) => {
                                        upd_status.set_label(&format!("{} ({})", crate::i18n::tr_dyn(&reason), info.tag));
                                        btn.set_label(crate::i18n::tr("Abrir la página de la versión"));
                                    }
                                    None => btn.set_label(crate::i18n::tr("Instalar y reiniciar")),
                                }
                                *pending.borrow_mut() = Some(info);
                            }
                            Ok((None, None)) => upd_status.set_label(crate::i18n::tr("Ya tienes la última versión")),
                            Ok((_, Some(bin))) => {
                                upd_status.set_label(crate::i18n::tr("Instalada, reiniciando…"));
                                if !crate::update_notice::restart(&bin) {
                                    upd_status.set_label(crate::i18n::tr("Instalada. Se aplica cuando cierres todas las ventanas."));
                                }
                            }
                            Err(e) => upd_status.set_label(&crate::i18n::tr_dyn(&e)),
                        }
                        gtk::glib::ControlFlow::Break
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => gtk::glib::ControlFlow::Continue,
                    Err(_) => {
                        upd_spinner.set_spinning(false);
                        btn.set_sensitive(true);
                        upd_status.set_label(crate::i18n::tr("Falló la consulta"));
                        gtk::glib::ControlFlow::Break
                    }
                });
            });
        }
        // Copia de seguridad: marcadores, notas, etiquetas, reglas, temas de íconos y preferencias.
        {
            let status = gtk::Label::new(None);
            status.add_css_class("dim-label");
            status.set_wrap(true);
            status.set_xalign(1.0);
            let export_btn = gtk::Button::with_label(crate::i18n::tr("Exportar…"));
            let import_btn = gtk::Button::with_label(crate::i18n::tr("Importar…"));
            let ctl = gtk::Box::new(gtk::Orientation::Horizontal, 8);
            ctl.append(&status);
            ctl.append(&export_btn);
            ctl.append(&import_btn);
            {
                let (win, status) = (win.clone(), status.clone());
                export_btn.connect_clicked(move |_| {
                    let dialog = gtk::FileDialog::new();
                    dialog.set_initial_name(Some("waypoint-explorer-config.tar.gz"));
                    let status = status.clone();
                    dialog.save(Some(&win), gtk::gio::Cancellable::NONE, move |res| {
                        let Ok(file) = res else { return };
                        let Some(dest) = file.path() else { return };
                        let dir = waypoint_core::sidecar::data_dir();
                        let names: Vec<String> = std::fs::read_dir(&dir)
                            .map(|rd| rd.flatten().map(|e| e.file_name().to_string_lossy().to_string()).filter(|n| n.ends_with(".json")).collect())
                            .unwrap_or_default();
                        let ok = !names.is_empty()
                            && std::process::Command::new("tar").arg("-czf").arg(&dest).arg("-C").arg(&dir).args(&names).status().is_ok_and(|s| s.success());
                        status.set_label(&if ok { crate::i18n::trf("Guardado: {} archivos de configuración", &[&names.len().to_string()]) } else { crate::i18n::tr("No se pudo exportar").to_string() });
                    });
                });
            }
            {
                let (win, status) = (win.clone(), status.clone());
                import_btn.connect_clicked(move |_| {
                    let dialog = gtk::FileDialog::new();
                    let status = status.clone();
                    dialog.open(Some(&win), gtk::gio::Cancellable::NONE, move |res| {
                        let Ok(file) = res else { return };
                        let Some(src) = file.path() else { return };
                        let listing = std::process::Command::new("tar").arg("-tzf").arg(&src).output();
                        let names: Vec<String> = match listing {
                            Ok(o) if o.status.success() => String::from_utf8_lossy(&o.stdout).lines().map(|l| l.trim_start_matches("./").to_string()).filter(|l| !l.is_empty()).collect(),
                            _ => Vec::new(),
                        };
                        // Solo se aceptan archivos .json sueltos (nada de rutas ni "..").
                        let safe = !names.is_empty() && names.iter().all(|n| n.ends_with(".json") && !n.contains('/') && !n.contains(".."));
                        // Ni enlaces ni nada que no sea un archivo: se escribiría a través de ellos.
                        let plain = std::process::Command::new("tar").arg("-tvzf").arg(&src).output().is_ok_and(|o| String::from_utf8_lossy(&o.stdout).lines().all(|l| l.starts_with('-')));
                        if !safe || !plain {
                            status.set_label(crate::i18n::tr("Ese archivo no es una copia de configuración válida"));
                            return;
                        }
                        let dir = waypoint_core::sidecar::data_dir();
                        let ok = std::process::Command::new("tar").arg("-xzf").arg(&src).arg("-C").arg(&dir).status().is_ok_and(|s| s.success());
                        status.set_label(if ok { crate::i18n::tr("Importado. Cierra todas las ventanas y vuelve a abrir la app para aplicarlo.") } else { crate::i18n::tr("No se pudo importar") });
                    });
                });
            }
            page.append(&group(
                crate::i18n::tr("Copia de seguridad"),
                &[setting_row(crate::i18n::tr("Configuración, notas, etiquetas y marcadores"), crate::i18n::tr("Guarda o restaura todo lo tuyo en un solo archivo."), &ctl)],
            ));
        }
        let notices_sw = switch_for(prefs.update_notices, {
            let notify = notify.clone();
            move |v| update_prefs(&notify, |p| p.update_notices = v)
        });
        page.append(&group(
            crate::i18n::tr("Actualizaciones"),
            &[
                setting_row(crate::i18n::tr("Avisar cuando haya una versión nueva"), crate::i18n::tr("Consulta GitHub al abrir la app."), &notices_sw),
                setting_row(crate::i18n::tr("Buscar actualizaciones"), "", &upd_ctl),
            ],
        ));
        if crate::appimage_menu::appimage_path().is_some() {
            let menu_sw = switch_for(crate::appimage_menu::is_added(), |v| {
                let _ = if v { crate::appimage_menu::add() } else { crate::appimage_menu::remove() };
            });
            let other = crate::appimage_menu::other_install_exists();
            menu_sw.set_sensitive(!other);
            let menu_hint = if other { "Ya hay otra instalación de Waypoint Explorer en el menú." } else { "Si mueves el archivo, vuelve a activarlo." };
            page.append(&group(
                crate::i18n::tr("AppImage"),
                &[setting_row(crate::i18n::tr("Mostrar en el menú de aplicaciones"), crate::i18n::tr(menu_hint), &menu_sw)],
            ));
        }
        stack.add_titled(&page_scroller(&page), Some("system"), crate::i18n::tr("Sistema"));
    }

    // --- Herramientas
    {
        let page = gtk::Box::new(gtk::Orientation::Vertical, 18);
        let disk = tool_button("Analizar espacio en disco\u{2026}", "drive-harddisk-symbolic", {
            let f = cb.on_open_disk_usage.clone();
            move || f()
        });
        let dups = tool_button("Buscar duplicados\u{2026}", "edit-copy-symbolic", {
            let f = cb.on_open_duplicates.clone();
            move || f()
        });
        let disk_row = gtk::Box::new(gtk::Orientation::Vertical, 0);
        disk_row.add_css_class("prefs-row");
        disk_row.append(&disk);
        let dups_row = gtk::Box::new(gtk::Orientation::Vertical, 0);
        dups_row.add_css_class("prefs-row");
        dups_row.append(&dups);
        page.append(&group(crate::i18n::tr("Herramientas"), &[disk_row, dups_row]));
        let upd = tool_button("Actualizar desde build\u{2026}", "system-software-update-symbolic", {
            let f = cb.on_open_updater.clone();
            move || f()
        });
        let upd_row = gtk::Box::new(gtk::Orientation::Vertical, 0);
        upd_row.add_css_class("prefs-row");
        upd_row.append(&upd);
        page.append(&group(crate::i18n::tr("Para desarrolladores"), &[upd_row]));
        stack.add_titled(&page_scroller(&page), Some("tools"), crate::i18n::tr("Herramientas"));
    }

    // --- Atajos
    {
        let page = crate::shortcuts::editor(&win, notify.clone());
        stack.add_titled(&page_scroller(&page), Some("shortcuts"), crate::i18n::tr("Atajos"));
    }

    // Una fila de la navegación por cada página del Stack.
    let pages = stack.pages();
    for i in 0..pages.n_items() {
        if let Some(page) = pages.item(i).and_then(|o| o.downcast::<gtk::StackPage>().ok()) {
            let label = gtk::Label::new(page.title().as_deref());
            label.set_xalign(0.0);
            let row = gtk::ListBoxRow::new();
            row.set_child(Some(&label));
            row.set_widget_name(&page.name().unwrap_or_default());
            nav.append(&row);
        }
    }
    {
        let stack = stack.clone();
        nav.connect_row_selected(move |_, row| {
            if let Some(row) = row {
                stack.set_visible_child_name(&row.widget_name());
            }
        });
    }
    let mut wanted = nav.row_at_index(0);
    let mut i = 0;
    while let Some(row) = nav.row_at_index(i) {
        if start_page.is_some_and(|p| row.widget_name() == p) {
            wanted = Some(row);
        }
        i += 1;
    }
    nav.select_row(wanted.as_ref());
    let hbox = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    let nav_box = gtk::Box::new(gtk::Orientation::Vertical, 0);
    nav_box.add_css_class("prefs-nav-box");
    nav_box.append(&nav);
    hbox.append(&nav_box);
    hbox.append(&stack);
    win.set_child(Some(&hbox));
    win.present();
}
