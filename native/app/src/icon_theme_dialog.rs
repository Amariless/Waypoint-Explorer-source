// Administrador de temas de íconos — crear temas, elegir qué ícono usa
// cada carpeta especial y cada extensión, y activar uno (o volver al de
// siempre). Ventana aparte armada 100% a mano (mismo estilo que
// dialogs.rs), con bastante más estado propio que esos diálogos chicos —
// por eso vive en su propio módulo.
use explorador_core::icon_themes::{self, IconTheme, FOLDER_SLOTS};
use gtk::prelude::*;
use relm4::RelmWidgetExt;
use std::cell::RefCell;
use std::rc::Rc;

/// `on_changed` se llama cada vez que algo pudo afectar lo que ya se ve en
/// la ventana principal (activar/editar un tema) — quien invoque esto le
/// pasa un refresh de la carpeta actual + la barra lateral.
pub fn show_icon_theme_manager(parent: &gtk::Window, on_changed: impl Fn() + 'static) {
    let on_changed = Rc::new(on_changed);
    let selected_id: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(icon_themes::get_active_theme_id()));

    let win = gtk::Window::builder()
        .transient_for(parent)
        .modal(true)
        .title("Temas de íconos")
        .default_width(680)
        .default_height(460)
        .build();

    let root = gtk::Box::new(gtk::Orientation::Vertical, 8);
    root.set_margin_all(12);

    // --- Tema activo ---
    let active_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    active_row.append(&gtk::Label::new(Some("Tema activo:")));
    let active_dropdown = gtk::DropDown::from_strings(&["Ninguno (íconos del sistema)"]);
    active_dropdown.set_hexpand(true);
    active_row.append(&active_dropdown);
    root.append(&active_row);
    root.append(&gtk::Separator::new(gtk::Orientation::Horizontal));

    // --- Área principal: lista de temas | editor del tema elegido ---
    let main_area = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    main_area.set_vexpand(true);

    let left = gtk::Box::new(gtk::Orientation::Vertical, 6);
    left.set_width_request(200);
    left.append(&gtk::Label::builder().label("Mis temas").halign(gtk::Align::Start).css_classes(["heading"]).build());
    let themes_scroll = gtk::ScrolledWindow::new();
    themes_scroll.set_vexpand(true);
    themes_scroll.set_hscrollbar_policy(gtk::PolicyType::Never);
    let themes_list = gtk::ListBox::new();
    themes_list.add_css_class("boxed-list");
    themes_scroll.set_child(Some(&themes_list));
    left.append(&themes_scroll);
    let left_buttons = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    let new_btn = gtk::Button::from_icon_name("list-add");
    new_btn.set_tooltip_text(Some("Nuevo tema"));
    let rename_btn = gtk::Button::from_icon_name("document-edit");
    rename_btn.set_tooltip_text(Some("Renombrar"));
    let delete_btn = gtk::Button::from_icon_name("user-trash");
    delete_btn.set_tooltip_text(Some("Eliminar"));
    left_buttons.append(&new_btn);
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

    let close_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    close_row.set_halign(gtk::Align::End);
    let close_btn = gtk::Button::with_label("Cerrar");
    close_row.append(&close_btn);
    root.append(&close_row);

    win.set_child(Some(&root));

    // --- Funciones de refresco, todas comparten estado vía Rc/clones ---
    fn refresh_active_dropdown(dropdown: &gtk::DropDown, themes: &[IconTheme]) {
        let mut labels: Vec<&str> = vec!["Ninguno (íconos del sistema)"];
        let names: Vec<String> = themes.iter().map(|t| t.name.clone()).collect();
        for n in &names {
            labels.push(n);
        }
        let model = gtk::StringList::new(&labels);
        dropdown.set_model(Some(&model));
        let active_id = icon_themes::get_active_theme_id();
        let idx = active_id.and_then(|id| themes.iter().position(|t| t.id == id)).map(|i| i as u32 + 1).unwrap_or(0);
        dropdown.set_selected(idx);
    }

    // Nota: después de cambiar un ícono puntual, el editor de ESTE tema no
    // se refresca solo en el momento (sí se guarda de verdad, y sí se ve
    // reflejado en la ventana principal vía `on_changed`) — hace falta
    // volver a clickear el tema en la lista para que la vista previa
    // "predeterminado"/"personalizado" de esta ventana se ponga al día.
    // Evita meter un closure autorreferenciado (Rc<RefCell<Option<Rc<dyn
    // Fn()>>>>) para algo puramente cosmético.
    let rebuild_editor: Rc<dyn Fn()> = {
        let editor_box = editor_box.clone();
        let selected_id = selected_id.clone();
        let win = win.clone();
        let on_changed = on_changed.clone();
        Rc::new(move || {
            while let Some(c) = editor_box.first_child() {
                editor_box.remove(&c);
            }
            let Some(id) = selected_id.borrow().clone() else {
                let lbl = gtk::Label::new(Some("Elegí un tema de la izquierda para editarlo, o creá uno nuevo."));
                lbl.add_css_class("dim-label");
                editor_box.append(&lbl);
                return;
            };
            let Some(theme) = icon_themes::get_theme(&id) else { return };

            editor_box.append(&gtk::Label::builder().label(format!("Carpetas — {}", theme.name)).halign(gtk::Align::Start).css_classes(["heading"]).build());
            for (slot, label) in FOLDER_SLOTS {
                let current = theme.folder_icons.get(*slot).cloned();
                editor_box.append(&icon_slot_row(&win, label, current, {
                    let id = id.clone();
                    let slot = slot.to_string();
                    let on_changed = on_changed.clone();
                    move |new_path| {
                        icon_themes::set_folder_icon(id.clone(), slot.clone(), new_path);
                        on_changed();
                    }
                }));
            }

            editor_box.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
            editor_box.append(&gtk::Label::builder().label("Extensiones").halign(gtk::Align::Start).css_classes(["heading"]).build());
            let mut exts: Vec<(String, String)> = theme.extension_icons.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
            exts.sort();
            for (ext, path) in exts {
                editor_box.append(&icon_slot_row(&win, &format!(".{ext}"), Some(path), {
                    let id = id.clone();
                    let ext = ext.clone();
                    let on_changed = on_changed.clone();
                    move |new_path| {
                        icon_themes::set_extension_icon(id.clone(), ext.clone(), new_path);
                        on_changed();
                    }
                }));
            }
            let add_ext_btn = gtk::Button::with_label("+ Agregar extensión…");
            add_ext_btn.set_halign(gtk::Align::Start);
            {
                let win = win.clone();
                let id = id.clone();
                let on_changed = on_changed.clone();
                add_ext_btn.connect_clicked(move |_| {
                    let win = win.clone();
                    let id = id.clone();
                    let on_changed = on_changed.clone();
                    let win_for_prompt = win.clone();
                    crate::dialogs::prompt_text(&win_for_prompt, "Nueva extensión", "Extensión (sin el punto):", "", move |ext| {
                        let ext = ext.trim_start_matches('.').to_lowercase();
                        if ext.is_empty() {
                            return;
                        }
                        // `prompt_text` exige un `Fn` reusable, así que todo
                        // lo que este cuerpo mueve a un closure ANIDADO
                        // (choose_icon_dialog) necesita su propio clon —
                        // mover directo lo que ya se capturó una sola vez
                        // no compila para un `Fn`.
                        let win2 = win.clone();
                        let id2 = id.clone();
                        let on_changed2 = on_changed.clone();
                        choose_icon_dialog(&win2, None, move |path| {
                            if let Some(p) = path {
                                icon_themes::set_extension_icon(id2.clone(), ext.clone(), Some(p));
                                on_changed2();
                            }
                        });
                    });
                });
            }
            editor_box.append(&add_ext_btn);
        })
    };

    let rebuild_themes: Rc<dyn Fn()> = {
        let themes_list = themes_list.clone();
        let active_dropdown = active_dropdown.clone();
        let selected_id = selected_id.clone();
        let rebuild_editor = rebuild_editor.clone();
        Rc::new(move || {
            while let Some(c) = themes_list.first_child() {
                themes_list.remove(&c);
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
                if selected_id.borrow().as_deref() == Some(t.id.as_str()) {
                    themes_list.select_row(Some(&row));
                }
            }
            refresh_active_dropdown(&active_dropdown, &themes);
            rebuild_editor();
        })
    };

    themes_list.connect_row_selected({
        let selected_id = selected_id.clone();
        let rebuild_editor = rebuild_editor.clone();
        move |_, row| {
            let id = row.and_then(|r| unsafe { r.data::<String>("theme-id") }).map(|p| unsafe { p.as_ref().clone() });
            *selected_id.borrow_mut() = id;
            rebuild_editor();
        }
    });

    active_dropdown.connect_selected_notify({
        let on_changed = on_changed.clone();
        move |dd| {
            let idx = dd.selected();
            let themes = icon_themes::list_icon_themes();
            let id = if idx == 0 { None } else { themes.get(idx as usize - 1).map(|t| t.id.clone()) };
            icon_themes::set_active_icon_theme(id);
            on_changed();
        }
    });

    new_btn.connect_clicked({
        let win = win.clone();
        let rebuild_themes = rebuild_themes.clone();
        let selected_id = selected_id.clone();
        move |_| {
            let rebuild_themes = rebuild_themes.clone();
            let selected_id = selected_id.clone();
            crate::dialogs::prompt_text(&win, "Nuevo tema de íconos", "Nombre:", "Mi tema", move |name| {
                let t = icon_themes::create_icon_theme(name);
                *selected_id.borrow_mut() = Some(t.id);
                rebuild_themes();
            });
        }
    });

    rename_btn.connect_clicked({
        let win = win.clone();
        let selected_id = selected_id.clone();
        let rebuild_themes = rebuild_themes.clone();
        move |_| {
            let Some(id) = selected_id.borrow().clone() else { return };
            let Some(theme) = icon_themes::get_theme(&id) else { return };
            let rebuild_themes = rebuild_themes.clone();
            crate::dialogs::prompt_text(&win, "Renombrar tema", "Nombre:", &theme.name, move |name| {
                icon_themes::rename_icon_theme(id.clone(), name);
                rebuild_themes();
            });
        }
    });

    delete_btn.connect_clicked({
        let win = win.clone();
        let selected_id = selected_id.clone();
        let rebuild_themes = rebuild_themes.clone();
        let on_changed = on_changed.clone();
        move |_| {
            let Some(id) = selected_id.borrow().clone() else { return };
            let rebuild_themes = rebuild_themes.clone();
            let selected_id = selected_id.clone();
            let on_changed = on_changed.clone();
            crate::dialogs::confirm(&win, "Eliminar tema", "¿Eliminar este tema de íconos? Los archivos/carpetas que lo usaban vuelven al ícono del sistema.", "Eliminar", true, move || {
                icon_themes::delete_icon_theme(id.clone());
                *selected_id.borrow_mut() = None;
                rebuild_themes();
                on_changed();
            });
        }
    });

    {
        let win = win.clone();
        close_btn.connect_clicked(move |_| win.close());
    }

    rebuild_themes();
    win.present();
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

    let change_btn = gtk::Button::with_label("Cambiar…");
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
    let win = gtk::Window::builder().transient_for(parent).modal(true).title("Elegir ícono").default_width(360).build();
    let body = gtk::Box::new(gtk::Orientation::Vertical, 8);
    body.set_margin_all(14);

    let file_btn = gtk::Button::with_label("Elegir archivo de imagen…");
    body.append(&file_btn);
    {
        let win = win.clone();
        let on_pick = on_pick.clone();
        file_btn.connect_clicked(move |_| {
            let dialog = gtk::FileDialog::new();
            dialog.set_title("Elegir ícono");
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
        let clear_btn = gtk::Button::with_label("Quitar (usar predeterminado)");
        clear_btn.add_css_class("destructive-action");
        let win = win.clone();
        let on_pick = on_pick.clone();
        clear_btn.connect_clicked(move |_| {
            on_pick(None);
            win.close();
        });
        body.append(&clear_btn);
    }

    let in_use = icon_themes::list_icons_in_use();
    if !in_use.is_empty() {
        body.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        body.append(&gtk::Label::builder().label("O usar uno que ya está en otro tema:").halign(gtk::Align::Start).build());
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
        body.append(&scroll);
    }

    let cancel_btn = gtk::Button::with_label("Cancelar");
    cancel_btn.set_halign(gtk::Align::End);
    cancel_btn.set_margin_top(8);
    {
        let win = win.clone();
        cancel_btn.connect_clicked(move |_| win.close());
    }
    body.append(&cancel_btn);

    win.set_child(Some(&body));
    win.present();
}
