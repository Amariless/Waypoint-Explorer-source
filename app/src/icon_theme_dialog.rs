// Administrador de temas de íconos — crear temas, elegir qué ícono usa
// cada carpeta especial y cada extensión, y activar uno (o volver al de
// siempre). Ventana aparte armada 100% a mano (mismo estilo que
// dialogs.rs), con bastante más estado propio que esos diálogos chicos —
// por eso vive en su propio módulo.
use waypoint_core::icon_themes::{self, IconTheme, FOLDER_SLOTS};
use gtk::prelude::*;
use relm4::RelmWidgetExt;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// Sentinel para la fila "Predeterminado" (íconos del sistema, sin ningún
/// tema aplicado) en la lista de la izquierda — pedido real: "todavía no
/// has puesto el tema predeterminado de Linux dentro de la lista de mis
/// temas, pero que no se pueda borrar". No es un `IconTheme` de verdad
/// (no vive en icon_themes.rs), así que se distingue por id mágico en vez
/// de sumar un Option extra por todos lados.
const DEFAULT_THEME_ID: &str = "__default__";

/// `on_changed` se llama cada vez que algo pudo afectar lo que ya se ve en
/// la ventana principal (activar/editar un tema) — quien invoque esto le
/// pasa un refresh de la carpeta actual + la barra lateral.
pub fn show_icon_theme_manager(parent: &gtk::Window, on_changed: impl Fn() + 'static) {
    let on_changed = Rc::new(on_changed);
    // id de la fila seleccionada en la lista de la izquierda —
    // DEFAULT_THEME_ID para "Predeterminado", el id real de icon_themes.rs
    // para cualquier otro tema. Arranca en el tema activo si hay uno.
    let selected_id: Rc<RefCell<String>> = Rc::new(RefCell::new(icon_themes::get_active_theme_id().unwrap_or_else(|| DEFAULT_THEME_ID.to_string())));
    // Copia de trabajo EN MEMORIA del tema seleccionado — todo lo que se
    // edita en el panel de la derecha (íconos de carpeta/extensión) pisa
    // ACÁ, no en icon_themes.rs directo. Pedido real: "todavía no has
    // añadido los botones de aplicar tema y guardar cambios, y que pida
    // confirmación si se intenta cerrar sin guardar" — sin una copia
    // aparte no hay nada que "descartar": antes cada click ya escribía a
    // disco al toque, no había forma de arrepentirse.
    let draft: Rc<RefCell<Option<IconTheme>>> = Rc::new(RefCell::new(None));
    let dirty: Rc<Cell<bool>> = Rc::new(Cell::new(false));

    let win = gtk::Window::builder()
        .transient_for(parent)
        .modal(true).icon_name("waypoint-explorer")
        .title(crate::i18n::tr("Temas de íconos"))
        .default_width(680)
        .default_height(460)
        .build();
    // win.close() dispara connect_close_request (ver más abajo) — Escape
    // pasa por el MISMO chequeo de cambios sin guardar, no lo saltea.
    crate::dialogs::bind_escape_to_close(&win);

    let root = gtk::Box::new(gtk::Orientation::Vertical, 8);
    root.set_margin_all(12);

    // --- Área principal: lista de temas | editor del tema elegido ---
    // Ya no hay un desplegable de "tema activo" aparte arriba — activar
    // ahora es un botón dentro del editor de la derecha (ver más abajo),
    // pedido real: "no hace falta la pestaña de arriba de tema activo".
    let main_area = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    main_area.set_vexpand(true);

    let left = gtk::Box::new(gtk::Orientation::Vertical, 6);
    left.set_width_request(200);
    left.append(&gtk::Label::builder().label(crate::i18n::tr("Mis temas")).halign(gtk::Align::Start).css_classes(["heading"]).build());
    let themes_scroll = gtk::ScrolledWindow::new();
    themes_scroll.set_vexpand(true);
    themes_scroll.set_hscrollbar_policy(gtk::PolicyType::Never);
    let themes_list = gtk::ListBox::new();
    themes_list.add_css_class("boxed-list");
    themes_scroll.set_child(Some(&themes_list));
    left.append(&themes_scroll);
    let left_buttons = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    let new_btn = gtk::Button::from_icon_name("list-add");
    new_btn.set_tooltip_text(Some(crate::i18n::tr("Nuevo tema")));
    let copy_btn = gtk::Button::from_icon_name("edit-copy");
    copy_btn.set_tooltip_text(Some(crate::i18n::tr("Copiar tema seleccionado")));
    let rename_btn = gtk::Button::from_icon_name("document-edit");
    rename_btn.set_tooltip_text(Some(crate::i18n::tr("Renombrar")));
    let delete_btn = gtk::Button::from_icon_name("user-trash");
    delete_btn.set_tooltip_text(Some(crate::i18n::tr("Eliminar")));
    left_buttons.append(&new_btn);
    left_buttons.append(&copy_btn);
    left_buttons.append(&rename_btn);
    left_buttons.append(&delete_btn);
    left.append(&left_buttons);
    main_area.append(&left);
    main_area.append(&gtk::Separator::new(gtk::Orientation::Vertical));

    let editor_scroll = gtk::ScrolledWindow::new();
    editor_scroll.set_hexpand(true);
    editor_scroll.set_vexpand(true);
    let editor_box = gtk::Box::new(gtk::Orientation::Vertical, 10);
    editor_box.set_margin_all(8);
    editor_scroll.set_child(Some(&editor_box));
    main_area.append(&editor_scroll);

    root.append(&main_area);

    // Spinner de carga — pedido real: "al abrir el tema de íconos... se
    // demora bastante en cargar, y durante ese tiempo nada es clickeable,
    // sin nada de feedback". La ventana se muestra YA, con esto prendido,
    // y la lista pesada (armar cada fila, decodificar cada miniatura) se
    // llena recién en el próximo tick del loop de GTK (glib::idle_add_local_once)
    // — así al menos hay ALGO en pantalla y un indicio de que sigue
    // trabajando, en vez de una ventana en blanco que no reacciona.
    let loading_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    loading_row.set_halign(gtk::Align::Center);
    loading_row.set_margin_top(6);
    let spinner = gtk::Spinner::new();
    spinner.set_spinning(true);
    loading_row.append(&spinner);
    loading_row.append(&gtk::Label::new(Some(crate::i18n::tr("Cargando…"))));
    root.append(&loading_row);

    let close_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    close_row.set_halign(gtk::Align::End);
    close_row.set_margin_top(4);
    let activate_btn = gtk::Button::with_label(crate::i18n::tr("Activar tema"));
    let save_btn = gtk::Button::with_label(crate::i18n::tr("Guardar"));
    save_btn.add_css_class("suggested-action");
    let close_btn = gtk::Button::with_label(crate::i18n::tr("Cerrar"));
    close_row.append(&activate_btn);
    close_row.append(&save_btn);
    close_row.append(&close_btn);
    root.append(&close_row);

    win.set_child(Some(&root));
    main_area.set_visible(false);
    close_row.set_visible(false);

    // --- Funciones de refresco, todas comparten estado vía Rc/clones ---

    // Guarda el draft actual (si hay cambios sin guardar) ANTES de perderlo
    // — se llama al cambiar de tema seleccionado, para que cambiar de
    // ítem en la lista nunca pierda trabajo en silencio. El cierre de la
    // ventana usa su propia confirmación EXPLÍCITA (ver más abajo) — ahí
    // sí se le pregunta al usuario en vez de guardar solo.
    let flush_draft: Rc<dyn Fn()> = {
        let draft = draft.clone();
        let dirty = dirty.clone();
        let on_changed = on_changed.clone();
        Rc::new(move || {
            if dirty.get() {
                if let Some(theme) = draft.borrow().clone() {
                    icon_themes::save_theme(theme);
                    on_changed();
                }
                dirty.set(false);
            }
        })
    };

    // El botón "+" del editor necesita poder repoblar TODO el editor de
    // nuevo después de agregar una extensión (rebuild_editor, este mismo
    // closure) — pero ese closure todavía no existe mientras se arma a sí
    // mismo, así que se referencia indirecto vía este Rc<RefCell<...>>,
    // seteado recién más abajo una vez que `rebuild_editor` ya existe.
    let rebuild_editor_self_ref: Rc<RefCell<Option<Rc<dyn Fn()>>>> = Rc::new(RefCell::new(None));

    let rebuild_editor: Rc<dyn Fn()> = {
        let editor_box = editor_box.clone();
        let selected_id = selected_id.clone();
        let draft = draft.clone();
        let dirty = dirty.clone();
        let win = win.clone();
        let activate_btn = activate_btn.clone();
        let rebuild_editor_self_ref = rebuild_editor_self_ref.clone();
        Rc::new(move || {
            while let Some(c) = editor_box.first_child() {
                editor_box.remove(&c);
            }
            let id = selected_id.borrow().clone();
            if id == DEFAULT_THEME_ID {
                activate_btn.set_visible(false);
                let lbl = gtk::Label::new(Some(crate::i18n::tr("El predeterminado usa los íconos del tema del sistema (el mismo que ya trae KDE), no tiene nada propio que editar. Elegí o creá un tema de la izquierda para personalizar íconos.")));
                lbl.set_wrap(true);
                lbl.add_css_class("dim-label");
                editor_box.append(&lbl);
                return;
            }
            let Some(theme) = draft.borrow().clone() else { return };
            activate_btn.set_visible(true);
            activate_btn.set_sensitive(icon_themes::get_active_theme_id().as_deref() != Some(id.as_str()));

            editor_box.append(&gtk::Label::builder().label(format!("Carpetas: {}", theme.name)).halign(gtk::Align::Start).css_classes(["heading"]).build());
            for (slot, label) in FOLDER_SLOTS {
                let current = theme.folder_icons.get(*slot).cloned();
                editor_box.append(&icon_slot_row(&win, label, current, {
                    let slot = slot.to_string();
                    let draft = draft.clone();
                    let dirty = dirty.clone();
                    move |new_path| {
                        if let Some(t) = draft.borrow_mut().as_mut() {
                            match new_path {
                                Some(p) => {
                                    t.folder_icons.insert(slot.clone(), p);
                                }
                                None => {
                                    t.folder_icons.remove(&slot);
                                }
                            }
                        }
                        dirty.set(true);
                    }
                }));
            }

            editor_box.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
            editor_box.append(&gtk::Label::builder().label(crate::i18n::tr("Extensiones")).halign(gtk::Align::Start).css_classes(["heading"]).build());
            let mut exts: Vec<(String, String)> = theme.extension_icons.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
            exts.sort();
            for (ext, path) in exts {
                editor_box.append(&icon_slot_row(&win, &format!(".{ext}"), Some(path), {
                    let ext = ext.clone();
                    let draft = draft.clone();
                    let dirty = dirty.clone();
                    move |new_path| {
                        if let Some(t) = draft.borrow_mut().as_mut() {
                            match new_path {
                                Some(p) => {
                                    t.extension_icons.insert(ext.clone(), p);
                                }
                                None => {
                                    t.extension_icons.remove(&ext);
                                }
                            }
                        }
                        dirty.set(true);
                    }
                }));
            }
            // Pedido real: "al añadir una extensión, que automáticamente
            // se cree la caja donde se pone la info, no hace falta elegir
            // la extensión o el ícono de antemano" — un campo de texto
            // editable EN LA MISMA fila en vez de un diálogo aparte
            // pidiendo el nombre primero.
            let new_ext_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
            let new_ext_prefix = gtk::Label::new(Some("."));
            new_ext_prefix.add_css_class("dim-label");
            let new_ext_entry = gtk::Entry::new();
            new_ext_entry.set_placeholder_text(Some(crate::i18n::tr("extensión (ej. pdf)")));
            let new_ext_pick_btn = gtk::Button::with_label(crate::i18n::tr("Elegir ícono…"));
            new_ext_pick_btn.set_sensitive(false);
            new_ext_row.append(&new_ext_prefix);
            new_ext_row.append(&new_ext_entry);
            new_ext_row.append(&new_ext_pick_btn);
            editor_box.append(&new_ext_row);
            {
                let new_ext_pick_btn = new_ext_pick_btn.clone();
                new_ext_entry.connect_changed(move |e| {
                    new_ext_pick_btn.set_sensitive(!e.text().trim().is_empty());
                });
            }
            {
                let win = win.clone();
                let draft = draft.clone();
                let dirty = dirty.clone();
                let rebuild_editor_self_ref = rebuild_editor_self_ref.clone();
                new_ext_pick_btn.connect_clicked(move |_| {
                    let ext = new_ext_entry.text().trim().trim_start_matches('.').to_lowercase();
                    if ext.is_empty() {
                        return;
                    }
                    let win2 = win.clone();
                    let draft2 = draft.clone();
                    let dirty2 = dirty.clone();
                    let rebuild_editor_self_ref2 = rebuild_editor_self_ref.clone();
                    choose_icon_dialog(&win2, None, move |path| {
                        if let Some(p) = path {
                            if let Some(t) = draft2.borrow_mut().as_mut() {
                                t.extension_icons.insert(ext.clone(), p);
                            }
                            dirty2.set(true);
                            if let Some(f) = rebuild_editor_self_ref2.borrow().as_ref() {
                                f();
                            }
                        }
                    });
                });
            }
        })
    };
    *rebuild_editor_self_ref.borrow_mut() = Some(rebuild_editor.clone());

    let rebuild_themes: Rc<dyn Fn()> = {
        let themes_list = themes_list.clone();
        let selected_id = selected_id.clone();
        let draft = draft.clone();
        let rebuild_editor = rebuild_editor.clone();
        Rc::new(move || {
            while let Some(c) = themes_list.first_child() {
                themes_list.remove(&c);
            }
            // "Predeterminado" — fila fija, siempre primera, no se puede
            // borrar (ver el chequeo en delete_btn/rename_btn más abajo).
            let default_row = gtk::ListBoxRow::new();
            let default_lbl = gtk::Label::new(Some(crate::i18n::tr("Predeterminado (sistema)")));
            default_lbl.set_halign(gtk::Align::Start);
            default_lbl.set_margin_all(8);
            default_row.set_child(Some(&default_lbl));
            unsafe {
                default_row.set_data("theme-id", DEFAULT_THEME_ID.to_string());
            }
            themes_list.append(&default_row);
            if *selected_id.borrow() == DEFAULT_THEME_ID {
                themes_list.select_row(Some(&default_row));
            }

            let themes = icon_themes::list_icon_themes();
            for t in &themes {
                let row = gtk::ListBoxRow::new();
                let lbl = gtk::Label::new(Some(&t.name));
                lbl.set_halign(gtk::Align::Start);
                lbl.set_margin_all(8);
                row.set_child(Some(&lbl));
                unsafe {
                    row.set_data("theme-id", t.id.clone());
                }
                themes_list.append(&row);
                if *selected_id.borrow() == t.id {
                    themes_list.select_row(Some(&row));
                    *draft.borrow_mut() = Some(t.clone());
                }
            }
            if *selected_id.borrow() == DEFAULT_THEME_ID {
                *draft.borrow_mut() = None;
            }
            rebuild_editor();
        })
    };

    themes_list.connect_row_selected({
        let selected_id = selected_id.clone();
        let draft = draft.clone();
        let flush_draft = flush_draft.clone();
        let rebuild_editor = rebuild_editor.clone();
        move |_, row| {
            let Some(row) = row else { return };
            let id = unsafe { row.data::<String>("theme-id") }.map(|p| unsafe { p.as_ref().clone() }).unwrap_or_else(|| DEFAULT_THEME_ID.to_string());
            if *selected_id.borrow() == id {
                return;
            }
            // Guarda solo (sin preguntar) lo que estaba editando antes de
            // cambiar de tema — ver el comentario grande en flush_draft.
            flush_draft();
            *selected_id.borrow_mut() = id.clone();
            *draft.borrow_mut() = if id == DEFAULT_THEME_ID { None } else { icon_themes::get_theme(&id) };
            rebuild_editor();
        }
    });

    new_btn.connect_clicked({
        let win = win.clone();
        let rebuild_themes = rebuild_themes.clone();
        let selected_id = selected_id.clone();
        let flush_draft = flush_draft.clone();
        move |_| {
            flush_draft();
            let rebuild_themes = rebuild_themes.clone();
            let selected_id = selected_id.clone();
            crate::dialogs::prompt_text(&win, "Nuevo tema de íconos", "Nombre:", "Mi tema", move |name| {
                let t = icon_themes::create_icon_theme(icon_themes::unique_theme_name(&name, None));
                *selected_id.borrow_mut() = t.id;
                rebuild_themes();
            });
        }
    });

    copy_btn.connect_clicked({
        let selected_id = selected_id.clone();
        let rebuild_themes = rebuild_themes.clone();
        let flush_draft = flush_draft.clone();
        move |_| {
            let id = selected_id.borrow().clone();
            if id == DEFAULT_THEME_ID {
                return;
            }
            flush_draft();
            let Some(original) = icon_themes::get_theme(&id) else { return };
            let copy_name = icon_themes::unique_theme_name(&format!("{} (copia)", original.name), None);
            let copy = icon_themes::create_icon_theme(copy_name);
            let mut with_icons = copy.clone();
            with_icons.folder_icons = original.folder_icons.clone();
            with_icons.extension_icons = original.extension_icons.clone();
            icon_themes::save_theme(with_icons);
            *selected_id.borrow_mut() = copy.id;
            rebuild_themes();
        }
    });

    rename_btn.connect_clicked({
        let win = win.clone();
        let selected_id = selected_id.clone();
        let rebuild_themes = rebuild_themes.clone();
        let flush_draft = flush_draft.clone();
        move |_| {
            let id = selected_id.borrow().clone();
            if id == DEFAULT_THEME_ID {
                return;
            }
            // Guarda cualquier edición de ícono pendiente ANTES de
            // renombrar — si no, rebuild_themes() de más abajo pisaría el
            // draft en memoria con la versión vieja de disco y esos
            // cambios se perderían en silencio.
            flush_draft();
            let Some(theme) = icon_themes::get_theme(&id) else { return };
            let rebuild_themes = rebuild_themes.clone();
            crate::dialogs::prompt_text(&win, "Renombrar tema", "Nombre:", &theme.name, move |name| {
                let name = icon_themes::unique_theme_name(&name, Some(&id));
                icon_themes::rename_icon_theme(id.clone(), name);
                rebuild_themes();
            });
        }
    });

    delete_btn.connect_clicked({
        let win = win.clone();
        let selected_id = selected_id.clone();
        let draft = draft.clone();
        let dirty = dirty.clone();
        let rebuild_themes = rebuild_themes.clone();
        let on_changed = on_changed.clone();
        move |_| {
            let id = selected_id.borrow().clone();
            if id == DEFAULT_THEME_ID {
                return; // no se puede borrar — pedido real
            }
            let rebuild_themes = rebuild_themes.clone();
            let selected_id = selected_id.clone();
            let draft = draft.clone();
            let dirty = dirty.clone();
            let on_changed = on_changed.clone();
            crate::dialogs::confirm(&win, "Eliminar tema", "¿Eliminar este tema de íconos? Los archivos/carpetas que lo usaban vuelven al ícono del sistema.", "Eliminar", true, move || {
                icon_themes::delete_icon_theme(id.clone());
                *selected_id.borrow_mut() = DEFAULT_THEME_ID.to_string();
                *draft.borrow_mut() = None;
                dirty.set(false);
                rebuild_themes();
                on_changed();
            });
        }
    });

    save_btn.connect_clicked({
        let flush_draft = flush_draft.clone();
        let rebuild_editor = rebuild_editor.clone();
        move |_| {
            flush_draft();
            rebuild_editor(); // refresca el estado sensible de "Activar tema"
        }
    });

    activate_btn.connect_clicked({
        let selected_id = selected_id.clone();
        let flush_draft = flush_draft.clone();
        let rebuild_editor = rebuild_editor.clone();
        let on_changed = on_changed.clone();
        move |_| {
            let id = selected_id.borrow().clone();
            if id == DEFAULT_THEME_ID {
                return;
            }
            // Guarda lo pendiente ANTES de activar — activar una versión
            // vieja (sin los cambios que se estaban editando) confundiría
            // más que ayudar.
            flush_draft();
            icon_themes::set_active_icon_theme(Some(id));
            on_changed();
            rebuild_editor();
        }
    });

    // Confirmación al cerrar con cambios sin guardar — pedido real: "que
    // pida confirmación si se intenta dar a cancelar/cerrar ventana sin
    // guardar los cambios hechos, y darle ahí mismo la opción de
    // guardarlos o borrar todos los cambios hechos". Both la "X" de la
    // ventana Y el botón "Cerrar" pasan por acá (ver más abajo).
    win.connect_close_request({
        let dirty = dirty.clone();
        let draft = draft.clone();
        let on_changed = on_changed.clone();
        move |w| {
            if !dirty.get() {
                return gtk::glib::Propagation::Proceed;
            }
            let prompt = gtk::Window::builder().transient_for(w).modal(true).icon_name("waypoint-explorer").title(crate::i18n::tr("Cambios sin guardar")).default_width(320).build();
            // Escape acá == cerrar esta confirmación sin elegir nada
            // (mismo efecto que la X de la ventana, que ya se podía usar
            // para "no, seguí editando" sin un botón de Cancelar propio).
            crate::dialogs::bind_escape_to_close(&prompt);
            let body = gtk::Box::new(gtk::Orientation::Vertical, 10);
            body.set_margin_all(16);
            body.append(&gtk::Label::builder().label(crate::i18n::tr("Tenés cambios de íconos sin guardar en este tema.")).wrap(true).build());
            let btn_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
            btn_row.set_halign(gtk::Align::End);
            btn_row.set_margin_top(10);
            let discard_btn = gtk::Button::with_label(crate::i18n::tr("Descartar cambios"));
            discard_btn.add_css_class("destructive-action");
            let save_btn2 = gtk::Button::with_label(crate::i18n::tr("Guardar y cerrar"));
            save_btn2.add_css_class("suggested-action");
            btn_row.append(&discard_btn);
            btn_row.append(&save_btn2);
            body.append(&btn_row);
            prompt.set_child(Some(&body));
            {
                let prompt = prompt.clone();
                let w = w.clone();
                let dirty = dirty.clone();
                discard_btn.connect_clicked(move |_| {
                    dirty.set(false);
                    prompt.close();
                    w.close();
                });
            }
            {
                let prompt = prompt.clone();
                let w = w.clone();
                let draft = draft.clone();
                let dirty = dirty.clone();
                let on_changed = on_changed.clone();
                save_btn2.connect_clicked(move |_| {
                    if let Some(theme) = draft.borrow().clone() {
                        icon_themes::save_theme(theme);
                        on_changed();
                    }
                    dirty.set(false);
                    prompt.close();
                    w.close();
                });
            }
            prompt.present();
            gtk::glib::Propagation::Stop
        }
    });

    {
        let win = win.clone();
        close_btn.connect_clicked(move |_| win.close());
    }

    win.present();
    // Ver el comentario grande junto al spinner de arriba — se arma la
    // lista de temas recién en el próximo tick, después de que la ventana
    // YA se mostró, para que "abrir esto" no se sienta como que no pasó
    // nada mientras arma cada fila/miniatura.
    {
        let rebuild_themes = rebuild_themes.clone();
        let main_area = main_area.clone();
        let close_row = close_row.clone();
        let loading_row = loading_row.clone();
        gtk::glib::idle_add_local_once(move || {
            rebuild_themes();
            main_area.set_visible(true);
            close_row.set_visible(true);
            loading_row.set_visible(false);
        });
    }
}

/// Una fila "slot de ícono": vista previa + nombre + botón para cambiarlo.
fn icon_slot_row(parent: &gtk::Window, label: &str, current: Option<String>, on_pick: impl Fn(Option<String>) + 'static) -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    let preview = match &current {
        Some(p) => gtk::Image::from_file(p),
        None => gtk::Image::from_icon_name("image-missing"),
    };
    preview.set_pixel_size(24);
    row.append(&preview);

    let lbl = gtk::Label::new(Some(label));
    lbl.set_halign(gtk::Align::Start);
    lbl.set_hexpand(true);
    row.append(&lbl);

    let status = gtk::Label::new(Some(if current.is_some() { "personalizado" } else { "predeterminado" }));
    status.add_css_class("dim-label");
    row.append(&status);

    let change_btn = gtk::Button::with_label(crate::i18n::tr("Cambiar…"));
    let parent = parent.clone();
    let on_pick = Rc::new(on_pick);
    {
        let on_pick = on_pick.clone();
        let parent2 = parent.clone();
        change_btn.connect_clicked(move |_| {
            let on_pick = on_pick.clone();
            choose_icon_dialog(&parent2, current.clone(), move |p| on_pick(p));
        });
    }
    row.append(&change_btn);
    row
}

/// Ventana chica para elegir el ícono de UN slot: archivo propio, uno ya
/// usado en otro tema, o quitar (volver al predeterminado).
pub fn choose_icon_dialog(parent: &gtk::Window, current: Option<String>, on_pick: impl Fn(Option<String>) + 'static) {
    let on_pick = Rc::new(on_pick);
    let win = gtk::Window::builder().transient_for(parent).modal(true).icon_name("waypoint-explorer").title(crate::i18n::tr("Elegir ícono")).default_width(360).build();
    crate::dialogs::bind_escape_to_close(&win);
    let body = gtk::Box::new(gtk::Orientation::Vertical, 8);
    body.set_margin_all(14);

    let file_btn = gtk::Button::with_label(crate::i18n::tr("Elegir archivo de imagen…"));
    body.append(&file_btn);
    {
        let win = win.clone();
        let on_pick = on_pick.clone();
        file_btn.connect_clicked(move |_| {
            let dialog = gtk::FileDialog::new();
            dialog.set_title(crate::i18n::tr("Elegir ícono"));
            let filter = gtk::FileFilter::new();
            filter.set_name(Some("Imágenes"));
            filter.add_mime_type("image/*");
            let filters = gtk::gio::ListStore::new::<gtk::FileFilter>();
            filters.append(&filter);
            dialog.set_filters(Some(&filters));
            let win2 = win.clone();
            let on_pick = on_pick.clone();
            dialog.open(Some(&win), gtk::gio::Cancellable::NONE, move |res| {
                if let Ok(file) = res {
                    if let Some(path) = file.path() {
                        on_pick(Some(path.to_string_lossy().to_string()));
                        win2.close();
                    }
                }
            });
        });
    }

    if current.is_some() {
        let clear_btn = gtk::Button::with_label(crate::i18n::tr("Quitar (usar predeterminado)"));
        clear_btn.add_css_class("destructive-action");
        let win = win.clone();
        let on_pick = on_pick.clone();
        clear_btn.connect_clicked(move |_| {
            on_pick(None);
            win.close();
        });
        body.append(&clear_btn);
    }

    // La sección "en uso" (una miniatura DECODIFICADA por cada ícono que
    // ya se usa en cualquier tema) es la parte lenta de esta ventana si
    // hay varios temas con varios íconos — pedido real: "al abrir el tema
    // de íconos... se demora bastante en cargar, y durante ese tiempo
    // nada es clickeable, sin nada de feedback". Se arma recién en el
    // próximo tick, DESPUÉS de mostrar la ventana con "Elegir archivo…"/
    // "Quitar"/"Cancelar" ya clickeables — así al menos hay feedback real
    // (spinner) y algo con que interactuar mientras tanto, en vez de una
    // ventana entera sin responder.
    let in_use_placeholder = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    in_use_placeholder.set_halign(gtk::Align::Center);
    in_use_placeholder.set_margin_top(6);
    let in_use_spinner = gtk::Spinner::new();
    in_use_spinner.set_spinning(true);
    in_use_placeholder.append(&in_use_spinner);
    in_use_placeholder.append(&gtk::Label::new(Some(crate::i18n::tr("Buscando íconos ya en uso…"))));
    body.append(&in_use_placeholder);

    let cancel_btn = gtk::Button::with_label(crate::i18n::tr("Cancelar"));
    cancel_btn.set_halign(gtk::Align::End);
    cancel_btn.set_margin_top(8);
    {
        let win = win.clone();
        cancel_btn.connect_clicked(move |_| win.close());
    }
    body.append(&cancel_btn);

    win.set_child(Some(&body));
    win.present();

    {
        let win = win.clone();
        let body = body.clone();
        let cancel_btn = cancel_btn.clone();
        let on_pick = on_pick.clone();
        gtk::glib::idle_add_local_once(move || {
            body.remove(&in_use_placeholder);
            let in_use = icon_themes::list_icons_in_use();
            if in_use.is_empty() {
                return;
            }
            let section = gtk::Box::new(gtk::Orientation::Vertical, 4);
            section.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
            section.append(&gtk::Label::builder().label(crate::i18n::tr("O usar uno que ya está en otro tema:")).halign(gtk::Align::Start).build());
            let scroll = gtk::ScrolledWindow::new();
            scroll.set_max_content_height(220);
            scroll.set_propagate_natural_height(true);
            let list = gtk::Box::new(gtk::Orientation::Vertical, 2);
            for item in in_use {
                let btn = gtk::Button::builder().css_classes(["flat"]).build();
                let inner = gtk::Box::new(gtk::Orientation::Horizontal, 8);
                inner.append(&gtk::Image::from_file(&item.path));
                let text = gtk::Label::new(Some(&format!("{} ({})", item.slot_label, item.theme_name)));
                text.set_halign(gtk::Align::Start);
                inner.append(&text);
                btn.set_child(Some(&inner));
                btn.set_halign(gtk::Align::Fill);
                let win = win.clone();
                let on_pick = on_pick.clone();
                let path = item.path.clone();
                btn.connect_clicked(move |_| {
                    on_pick(Some(path.clone()));
                    win.close();
                });
                list.append(&btn);
            }
            scroll.set_child(Some(&list));
            section.append(&scroll);
            // Antes del botón "Cancelar" (no al final del todo).
            section.insert_before(&body, Some(&cancel_btn));
        });
    }
}
