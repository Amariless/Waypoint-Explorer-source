// Dos ventanas de utilidad, independientes entre sí: analizador de
// espacio en disco y buscador de duplicados. Ambas son de solo consulta
// salvo la acción puntual de "mandar a la papelera" en duplicados.
use waypoint_core::{disk_usage, duplicates, fs_ops};
use gtk::prelude::*;
use relm4::RelmWidgetExt;
use std::rc::Rc;

fn human_size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut size = bytes as f64;
    let mut unit = 0;
    while size >= 1024.0 && unit < UNITS.len() - 1 {
        size /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{size:.1} {}", UNITS[unit])
    }
}

/// Analizador de espacio — doble clic en una carpeta hija vuelve a
/// analizar ADENTRO de ella (sin cerrar la ventana), como un treemap
/// navegable pero en lista.
pub fn show_disk_usage(parent: &gtk::Window, start_path: String, on_trashed: impl Fn(Vec<String>) + 'static) {
    let on_trashed = Rc::new(on_trashed);
    let win = gtk::Window::builder()
        .transient_for(parent)
        .modal(true).icon_name("waypoint-explorer")
        .title(crate::i18n::tr("Espacio en disco"))
        .default_width(480)
        .default_height(420)
        .build();
    crate::dialogs::bind_escape_to_close(&win);
    crate::dialogs::slim_titlebar(&win, &win.title().unwrap_or_default());

    let root = gtk::Box::new(gtk::Orientation::Vertical, 6);
    root.set_margin_all(12);
    let header = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let path_lbl = gtk::Label::new(None);
    path_lbl.set_halign(gtk::Align::Start);
    path_lbl.set_hexpand(true);
    path_lbl.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
    header.append(&path_lbl);
    // Pedido real (revisión a fondo): get_dir_sizes recorre TODO el árbol
    // recursivo (mismo trabajo que `du`) y esto lo corría DIRECTO en el
    // hilo de GTK — en una carpeta grande (Home entero, una carpeta de
    // juegos, un disco de red) la ventana entera de la app (no solo este
    // diálogo, GTK es de un solo hilo para la UI) se quedaba trabada
    // varios segundos sin ningún indicio de qué estaba pasando. Mismo
    // patrón de hilo aparte + canal + sondeo que ya usa preferences.rs
    // (show_dev_updater) — los widgets de acá no son Send, así que el
    // resultado viaja por mpsc en vez de tocar un widget desde el hilo
    // de fondo.
    let spinner = gtk::Spinner::new();
    header.append(&spinner);
    root.append(&header);
    let scroll = gtk::ScrolledWindow::new();
    scroll.set_vexpand(true);
    let list = gtk::ListBox::new();
    list.set_selection_mode(gtk::SelectionMode::None);
    list.add_css_class("no-hover");
    list.add_css_class("boxed-list");
    scroll.set_child(Some(&list));
    root.append(&scroll);
    let close_btn = gtk::Button::with_label(crate::i18n::tr("Cerrar"));
    close_btn.set_halign(gtk::Align::End);
    root.append(&close_btn);
    win.set_child(Some(&root));

    // gen: si se hace doble clic para entrar a una carpeta hija ANTES de
    // que termine el análisis anterior, solo el resultado del pedido más
    // reciente se aplica — el viejo se descarta en silencio al llegar.
    let gen: Rc<std::cell::Cell<u64>> = Rc::new(std::cell::Cell::new(0));
    // Se pone en true al cerrar la ventana — un análisis en curso puede
    // seguir corriendo solo en su hilo, pero el sondeo no debe tocar
    // ningún widget ya destruido.
    let cancelled: Rc<std::cell::Cell<bool>> = Rc::new(std::cell::Cell::new(false));

    let load: Rc<dyn Fn(String)> = {
        let list = list.clone();
        let path_lbl = path_lbl.clone();
        let spinner = spinner.clone();
        let gen = gen.clone();
        let cancelled = cancelled.clone();
        let win = win.clone();
        let on_trashed = on_trashed.clone();
        Rc::new(move |path: String| {
            gen.set(gen.get() + 1);
            let my_gen = gen.get();
            path_lbl.set_label(&path);
            while let Some(c) = list.first_child() {
                list.remove(&c);
            }
            spinner.set_spinning(true);

            let (tx, rx) = std::sync::mpsc::channel::<Result<Vec<disk_usage::SizeEntry>, String>>();
            std::thread::spawn(move || {
                let _ = tx.send(disk_usage::get_dir_sizes(path));
            });

            let list = list.clone();
            let spinner = spinner.clone();
            let gen = gen.clone();
            let cancelled = cancelled.clone();
            let win = win.clone();
            let on_trashed = on_trashed.clone();
            gtk::glib::timeout_add_local(std::time::Duration::from_millis(150), move || {
                if cancelled.get() {
                    return gtk::glib::ControlFlow::Break;
                }
                match rx.try_recv() {
                    Ok(result) => {
                        if gen.get() != my_gen {
                            return gtk::glib::ControlFlow::Break; // ya se pidió otra carpeta
                        }
                        spinner.set_spinning(false);
                        match result {
                            Ok(mut entries) => {
                                entries.sort_by_key(|e| std::cmp::Reverse(e.size));
                                let total: u64 = entries.iter().map(|e| e.size).sum();
                                for e in entries {
                                    let row_box = gtk::Box::new(gtk::Orientation::Horizontal, 10);
                                    row_box.set_margin_all(8);
                                    let icon = gtk::Image::from_icon_name(if e.is_dir { "folder" } else { "text-x-generic" });
                                    row_box.append(&icon);
                                    let name = gtk::Label::new(Some(&e.name));
                                    name.set_halign(gtk::Align::Start);
                                    name.set_hexpand(true);
                                    name.set_ellipsize(gtk::pango::EllipsizeMode::End);
                                    row_box.append(&name);
                                    let pct = if total > 0 { e.size as f64 / total as f64 * 100.0 } else { 0.0 };
                                    let size_lbl = gtk::Label::new(Some(&format!("{} ({pct:.0}%)", human_size(e.size))));
                                    size_lbl.add_css_class("dim-label");
                                    row_box.append(&size_lbl);
                                    let gtk_row = gtk::ListBoxRow::new();
                                    // Pedido real (revisión de comodidad):
                                    // "el analizador de espacio es de
                                    // solo lectura" — encontrar lo que
                                    // ocupa espacio y tener que cerrar
                                    // este diálogo, renavegar a mano y
                                    // recién ahí poder borrarlo era el
                                    // doble de pasos de los necesarios.
                                    // Confirma como cualquier Eliminar del
                                    // panel principal (destino: papelera,
                                    // no borrado definitivo).
                                    let del_btn = gtk::Button::from_icon_name("user-trash-symbolic");
                                    del_btn.add_css_class("flat");
                                    del_btn.set_tooltip_text(Some(crate::i18n::tr("Eliminar (a la papelera)")));
                                    row_box.append(&del_btn);
                                    {
                                        let win = win.clone();
                                        let name = e.name.clone();
                                        let path = e.path.clone();
                                        let gtk_row2 = gtk_row.clone();
                                        let on_trashed = on_trashed.clone();
                                        del_btn.connect_clicked(move |_| {
                                            let path = path.clone();
                                            let gtk_row3 = gtk_row2.clone();
                                            let paths = vec![path.clone()];
                                            let ask = crate::helpers::needs_delete_confirmation(&paths);
                                            let on_trashed = on_trashed.clone();
                                            let delete = move || match fs_ops::delete_to_trash(paths.clone()) {
                                                Ok(()) => {
                                                    gtk_row3.set_visible(false);
                                                    on_trashed(paths.clone());
                                                }
                                                Err(e) => gtk_row3.set_tooltip_text(Some(&crate::i18n::tr_dyn(&format!("No se pudo eliminar: {e}")))),
                                            };
                                            if ask {
                                                crate::dialogs::confirm(&win, "Eliminar", &format!("¿Mover «{name}» a la papelera?"), "Eliminar", true, delete);
                                            } else {
                                                delete();
                                            }
                                        });
                                    }
                                    gtk_row.set_child(Some(&row_box));
                                    if e.is_dir {
                                        unsafe {
                                            gtk_row.set_data("dir-path", e.path.clone());
                                        }
                                    }
                                    list.append(&gtk_row);
                                }
                            }
                            Err(err) => {
                                let lbl = gtk::Label::new(Some(&crate::i18n::tr_dyn(&format!("No se pudo analizar: {err}"))));
                                list.append(&lbl);
                            }
                        }
                        gtk::glib::ControlFlow::Break
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => gtk::glib::ControlFlow::Continue,
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        spinner.set_spinning(false);
                        gtk::glib::ControlFlow::Break
                    }
                }
            });
        })
    };

    list.connect_row_activated({
        let load = load.clone();
        move |_, row| {
            if let Some(p) = unsafe { row.data::<String>("dir-path") } {
                load(unsafe { p.as_ref().clone() });
            }
        }
    });
    {
        let win = win.clone();
        close_btn.connect_clicked(move |_| win.close());
    }
    win.connect_close_request(move |_| {
        cancelled.set(true);
        gtk::glib::Propagation::Proceed
    });

    load(start_path);
    win.present();
}

/// Buscador de duplicados — cada grupo puede "mantener el primero y
/// mandar el resto a la papelera" con un solo botón, sin tener que
/// marcar de a uno.
pub fn show_duplicates(parent: &gtk::Window, root_path: String, on_trashed: impl Fn(Vec<String>) + 'static) {
    let on_trashed = Rc::new(on_trashed);
    let win = gtk::Window::builder()
        .transient_for(parent)
        .modal(true).icon_name("waypoint-explorer")
        .title(crate::i18n::tr("Archivos duplicados"))
        .default_width(560)
        .default_height(440)
        .build();
    crate::dialogs::bind_escape_to_close(&win);
    crate::dialogs::slim_titlebar(&win, &win.title().unwrap_or_default());

    let root = gtk::Box::new(gtk::Orientation::Vertical, 6);
    root.set_margin_all(12);
    let status = gtk::Label::new(Some(crate::i18n::tr("Buscando…")));
    status.set_halign(gtk::Align::Start);
    root.append(&status);
    let scroll = gtk::ScrolledWindow::new();
    scroll.set_vexpand(true);
    let list = gtk::Box::new(gtk::Orientation::Vertical, 10);
    scroll.set_child(Some(&list));
    root.append(&scroll);
    let close_btn = gtk::Button::with_label(crate::i18n::tr("Cerrar"));
    close_btn.set_halign(gtk::Align::End);
    root.append(&close_btn);
    win.set_child(Some(&root));
    let cancelled: Rc<std::cell::Cell<bool>> = Rc::new(std::cell::Cell::new(false));
    {
        let win = win.clone();
        close_btn.connect_clicked(move |_| win.close());
    }
    {
        let cancelled = cancelled.clone();
        win.connect_close_request(move |_| {
            cancelled.set(true);
            gtk::glib::Propagation::Proceed
        });
    }
    win.present();

    // Pedido real (revisión a fondo): find_duplicates recorre TODO el
    // árbol Y hashea (sha256) el contenido de cada archivo que comparte
    // tamaño con otro — mucho más caro todavía que el analizador de
    // espacio (ver el comentario grande ahí). Esto corría DIRECTO en el
    // hilo de GTK, DESPUÉS de win.present() pero antes de que la ventana
    // llegara a pintarse de verdad — "Buscando…" quedaba escrito mientras
    // toda la app (no solo este diálogo) estaba congelada, a veces varios
    // segundos, sin ningún signo de vida real. Mismo patrón de hilo +
    // canal + sondeo que show_disk_usage.
    let (tx, rx) = std::sync::mpsc::channel::<Result<Vec<duplicates::DuplicateGroup>, String>>();
    let base_dir = root_path.clone();
    std::thread::spawn(move || {
        let _ = tx.send(duplicates::find_duplicates(root_path, false));
    });
    gtk::glib::timeout_add_local(std::time::Duration::from_millis(150), move || {
        if cancelled.get() {
            return gtk::glib::ControlFlow::Break;
        }
        match rx.try_recv() {
            Ok(result) => {
                match result {
                    Ok(groups) if groups.is_empty() => {
                        status.set_label(crate::i18n::tr("No se encontraron duplicados."));
                    }
                    Ok(groups) => {
                        status.set_label(&if groups.len() == 1 {
                            crate::i18n::tr("1 grupo de duplicados encontrado:").to_string()
                        } else {
                            crate::i18n::tr_dyn(&format!("{} grupos de duplicados encontrados:", groups.len()))
                        });
                        for g in groups {
                            let group_box = gtk::Box::new(gtk::Orientation::Vertical, 4);
                            group_box.add_css_class("card");
                            group_box.set_margin_all(8);
                            let header = gtk::Box::new(gtk::Orientation::Horizontal, 8);
                            header.append(&gtk::Label::new(Some(&crate::i18n::tr_dyn(&format!("{}, {} copias", human_size(g.size), g.paths.len())))));
                            let keep_btn = gtk::Button::with_label(crate::i18n::tr("Mantener 1ra copia, borrar el resto"));
                            keep_btn.add_css_class("destructive-action");
                            header.append(&keep_btn);
                            group_box.append(&header);
                            // Pedido real (revisión de comodidad): "no se
                            // puede elegir qué copia conservar" — cada ruta
                            // tiene su propio botón de borrar. Nunca se puede
                            // tirar la última que queda.
                            let mut buttons: Vec<(String, gtk::Button)> = Vec::new();
                            let mut rows: Vec<(String, gtk::Box)> = Vec::new();
                            for p in &g.paths {
                                let path_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
                                // Relativa a la carpeta analizada: la ruta completa se repetia en cada
                                // linea y los recortes no dejaban distinguirlas.
                                let shown = std::path::Path::new(p).strip_prefix(&base_dir).map(|r| r.display().to_string()).unwrap_or_else(|_| p.clone());
                                let lbl = gtk::Label::new(Some(&shown));
                                lbl.set_tooltip_text(Some(p));
                                lbl.set_halign(gtk::Align::Start);
                                lbl.set_hexpand(true);
                                lbl.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
                                lbl.add_css_class("dim-label");
                                path_row.append(&lbl);
                                let del_btn = gtk::Button::from_icon_name("user-trash-symbolic");
                                del_btn.add_css_class("flat");
                                del_btn.set_tooltip_text(Some(crate::i18n::tr("Mandar esta copia a la papelera")));
                                path_row.append(&del_btn);
                                group_box.append(&path_row);
                                buttons.push((p.clone(), del_btn));
                                rows.push((p.clone(), path_row));
                            }
                            let size = g.size;
                            let buttons = Rc::new(buttons);
                            let rows = Rc::new(rows);
                            // Las copias que siguen ahí y con el mismo tamaño que al buscarlas.
                            let present: Rc<dyn Fn() -> Vec<String>> = {
                                let buttons = buttons.clone();
                                Rc::new(move || buttons.iter().map(|(p, _)| p.clone()).filter(|p| std::fs::symlink_metadata(p).is_ok_and(|m| m.is_file() && m.len() == size)).collect())
                            };
                            let trash: Rc<dyn Fn(Vec<String>)> = {
                                let (rows, buttons, present) = (rows.clone(), buttons.clone(), present.clone());
                                let (on_trashed, status, keep_btn) = (on_trashed.clone(), status.clone(), keep_btn.clone());
                                Rc::new(move |doomed: Vec<String>| {
                                    if let Err(e) = fs_ops::delete_to_trash(doomed.clone()) {
                                        status.set_label(&crate::i18n::tr_dyn(&format!("No se pudo eliminar: {e}")));
                                    }
                                    let gone: Vec<String> = doomed.into_iter().filter(|p| std::fs::symlink_metadata(p).is_err()).collect();
                                    for (path, row) in rows.iter() {
                                        if gone.contains(path) {
                                            row.set_visible(false);
                                        }
                                    }
                                    if present().len() < 2 {
                                        buttons.iter().for_each(|(_, b)| b.set_sensitive(false));
                                        keep_btn.set_sensitive(false);
                                    }
                                    if !gone.is_empty() {
                                        on_trashed(gone);
                                    }
                                })
                            };
                            for (path, del_btn) in buttons.iter() {
                                let (path, trash, present) = (path.clone(), trash.clone(), present.clone());
                                del_btn.connect_clicked(move |_| {
                                    if present().iter().any(|p| *p != path) {
                                        trash(vec![path.clone()]);
                                    }
                                });
                            }
                            keep_btn.connect_clicked(move |_| {
                                let doomed: Vec<String> = present().into_iter().skip(1).collect();
                                if !doomed.is_empty() {
                                    trash(doomed);
                                }
                            });
                            list.append(&group_box);
                        }
                    }
                    Err(e) => status.set_label(&crate::i18n::tr_dyn(&format!("No se pudo buscar: {e}"))),
                }
                gtk::glib::ControlFlow::Break
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => gtk::glib::ControlFlow::Continue,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                status.set_label(crate::i18n::tr("Algo falló buscando duplicados."));
                gtk::glib::ControlFlow::Break
            }
        }
    });
}
