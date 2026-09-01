// Dos ventanas de utilidad, independientes entre sí: analizador de
// espacio en disco y buscador de duplicados. Ambas son de solo consulta
// salvo la acción puntual de "mandar a la papelera" en duplicados.
use explorador_core::{disk_usage, duplicates, fs_ops};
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
pub fn show_disk_usage(parent: &gtk::Window, start_path: String) {
    let win = gtk::Window::builder()
        .transient_for(parent)
        .modal(true).icon_name("explorador-gtk")
        .title("Espacio en disco")
        .default_width(480)
        .default_height(420)
        .build();

    let root = gtk::Box::new(gtk::Orientation::Vertical, 6);
    root.set_margin_all(12);
    let path_lbl = gtk::Label::new(None);
    path_lbl.set_halign(gtk::Align::Start);
    path_lbl.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
    root.append(&path_lbl);
    let scroll = gtk::ScrolledWindow::new();
    scroll.set_vexpand(true);
    let list = gtk::ListBox::new();
    list.add_css_class("boxed-list");
    scroll.set_child(Some(&list));
    root.append(&scroll);
    let close_btn = gtk::Button::with_label("Cerrar");
    close_btn.set_halign(gtk::Align::End);
    root.append(&close_btn);
    win.set_child(Some(&root));

    let load: Rc<dyn Fn(String)> = {
        let list = list.clone();
        let path_lbl = path_lbl.clone();
        Rc::new(move |path: String| {
            path_lbl.set_label(&path);
            while let Some(c) = list.first_child() {
                list.remove(&c);
            }
            match disk_usage::get_dir_sizes(path.clone()) {
                Ok(mut entries) => {
                    entries.sort_by(|a, b| b.size.cmp(&a.size));
                    let total: u64 = entries.iter().map(|e| e.size).sum();
                    for e in entries {
                        let row_box = gtk::Box::new(gtk::Orientation::Horizontal, 10);
                        row_box.set_margin_all(6);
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
                    let lbl = gtk::Label::new(Some(&format!("No se pudo analizar: {err}")));
                    list.append(&lbl);
                }
            }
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

    load(start_path);
    win.present();
}

/// Buscador de duplicados — cada grupo puede "mantener el primero y
/// mandar el resto a la papelera" con un solo botón, sin tener que
/// marcar de a uno.
pub fn show_duplicates(parent: &gtk::Window, root_path: String, on_changed: impl Fn() + 'static) {
    let on_changed = Rc::new(on_changed);
    let win = gtk::Window::builder()
        .transient_for(parent)
        .modal(true).icon_name("explorador-gtk")
        .title("Archivos duplicados")
        .default_width(560)
        .default_height(440)
        .build();

    let root = gtk::Box::new(gtk::Orientation::Vertical, 6);
    root.set_margin_all(12);
    let status = gtk::Label::new(Some("Buscando…"));
    status.set_halign(gtk::Align::Start);
    root.append(&status);
    let scroll = gtk::ScrolledWindow::new();
    scroll.set_vexpand(true);
    let list = gtk::Box::new(gtk::Orientation::Vertical, 10);
    scroll.set_child(Some(&list));
    root.append(&scroll);
    let close_btn = gtk::Button::with_label("Cerrar");
    close_btn.set_halign(gtk::Align::End);
    root.append(&close_btn);
    win.set_child(Some(&root));
    {
        let win = win.clone();
        close_btn.connect_clicked(move |_| win.close());
    }
    win.present();

    match duplicates::find_duplicates(root_path, false) {
        Ok(groups) if groups.is_empty() => {
            status.set_label("No se encontraron duplicados.");
        }
        Ok(groups) => {
            status.set_label(&format!("{} grupo(s) de duplicados encontrados:", groups.len()));
            for g in groups {
                let group_box = gtk::Box::new(gtk::Orientation::Vertical, 4);
                group_box.add_css_class("card");
                group_box.set_margin_all(6);
                let header = gtk::Box::new(gtk::Orientation::Horizontal, 8);
                header.append(&gtk::Label::new(Some(&format!("{} — {} copias", human_size(g.size), g.paths.len()))));
                let keep_btn = gtk::Button::with_label("Mantener 1ra copia, borrar el resto");
                keep_btn.add_css_class("destructive-action");
                header.append(&keep_btn);
                group_box.append(&header);
                for p in &g.paths {
                    let lbl = gtk::Label::new(Some(p));
                    lbl.set_halign(gtk::Align::Start);
                    lbl.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
                    lbl.add_css_class("dim-label");
                    group_box.append(&lbl);
                }
                {
                    let to_delete: Vec<String> = g.paths.iter().skip(1).cloned().collect();
                    let on_changed = on_changed.clone();
                    let group_box2 = group_box.clone();
                    keep_btn.connect_clicked(move |_| {
                        if fs_ops::delete_to_trash(to_delete.clone()).is_ok() {
                            group_box2.set_visible(false);
                            on_changed();
                        }
                    });
                }
                list.append(&group_box);
            }
        }
        Err(e) => status.set_label(&format!("No se pudo buscar: {e}")),
    }
}
