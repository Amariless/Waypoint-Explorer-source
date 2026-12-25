// Elegir un ícono: los del tema del sistema (por categoría, con buscador), los que ya se usan en
// tus temas, o una imagen propia.
use crate::i18n::tr;
use crate::preview_dialog::spawn_then;
use gtk::prelude::*;
use relm4::RelmWidgetExt;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use waypoint_core::{icon_resolve, icon_themes};

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Folder,
    File,
}

/// (nombre visible, categoría del tema; vacía = los de tus temas)
const CATEGORIES: [(&str, &str); 4] = [("Carpetas", "places"), ("Archivos", "mimetypes"), ("Aplicaciones", "apps"), ("Mis temas", "")];

/// Cuántos íconos se dibujan por vuelta, para que la ventana siga respondiendo.
const BATCH: usize = 48;

/// `on_pick(None)` = volver al ícono predeterminado.
pub fn show(parent: &gtk::Window, kind: Kind, current: Option<String>, on_pick: impl Fn(Option<String>) + 'static) {
    let win = crate::dialogs::modal_window(parent, "Elegir ícono");
    win.set_default_size(560, 540);
    crate::screenfit::fit(&win);
    win.set_resizable(true);

    let body = gtk::Box::new(gtk::Orientation::Vertical, 10);
    body.set_margin_all(14);

    let top = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    if let Some(path) = &current {
        let now = gtk::Image::from_file(path);
        now.set_pixel_size(36);
        now.set_tooltip_text(Some(tr("Ícono actual")));
        top.append(&now);
    }
    let search = gtk::SearchEntry::new();
    search.set_placeholder_text(Some(tr("Buscar por nombre (en inglés: red, music, game…)")));
    search.set_hexpand(true);
    search.set_valign(gtk::Align::Center);
    top.append(&search);
    body.append(&top);

    let tabs = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    tabs.add_css_class("prefs-seg");
    tabs.set_halign(gtk::Align::Center);
    body.append(&tabs);

    let grid = gtk::FlowBox::new();
    grid.set_selection_mode(gtk::SelectionMode::None);
    grid.set_homogeneous(true);
    grid.set_min_children_per_line(4);
    grid.set_max_children_per_line(12);
    grid.set_row_spacing(4);
    grid.set_column_spacing(4);
    grid.set_valign(gtk::Align::Start);
    grid.set_margin_all(6);
    {
        let search = search.clone();
        grid.set_filter_func(move |child| {
            let wanted = search.text().trim().to_lowercase();
            wanted.is_empty() || child.child().is_some_and(|c| c.widget_name().to_lowercase().contains(&wanted))
        });
    }
    {
        let grid = grid.clone();
        search.connect_search_changed(move |_| grid.invalidate_filter());
    }
    let status = gtk::Label::new(None);
    status.add_css_class("dim-label");
    status.set_margin_top(40);
    status.set_valign(gtk::Align::Start);
    status.set_can_target(false);
    let overlay = gtk::Overlay::new();
    let scroll = gtk::ScrolledWindow::new();
    scroll.set_hscrollbar_policy(gtk::PolicyType::Never);
    scroll.set_vexpand(true);
    scroll.set_child(Some(&grid));
    overlay.set_child(Some(&scroll));
    overlay.add_overlay(&status);
    overlay.add_css_class("prop-card");
    overlay.add_css_class("icon-grid");
    body.append(&overlay);

    let on_pick: Rc<dyn Fn(Option<String>)> = Rc::new(on_pick);
    let pick: Rc<dyn Fn(Option<String>)> = {
        let win = win.clone();
        Rc::new(move |path| {
            on_pick(path);
            win.close();
        })
    };

    // Cada cambio de categoría descarta lo que estuviera cargando la anterior.
    let generation: Rc<Cell<u64>> = Rc::default();
    let fill: Rc<dyn Fn(&str)> = {
        let (grid, status, scroll, pick) = (grid.clone(), status.clone(), scroll.clone(), pick.clone());
        Rc::new(move |context: &str| {
            let current_generation = generation.get() + 1;
            generation.set(current_generation);
            grid.remove_all();
            scroll.vadjustment().set_value(0.0);
            status.set_label(tr("Buscando íconos…"));
            status.set_visible(true);
            let context = context.to_string();
            let (grid, status, pick, generation) = (grid.clone(), status.clone(), pick.clone(), generation.clone());
            spawn_then(
                move || load(&context, kind),
                move |mut icons| {
                    if generation.get() != current_generation {
                        return;
                    }
                    status.set_visible(icons.is_empty());
                    status.set_label(tr("No hay íconos en esta categoría."));
                    icons.reverse();
                    let pending = RefCell::new(icons);
                    gtk::glib::idle_add_local(move || {
                        if generation.get() != current_generation {
                            return gtk::glib::ControlFlow::Break;
                        }
                        for _ in 0..BATCH {
                            let Some((name, path)) = pending.borrow_mut().pop() else { return gtk::glib::ControlFlow::Break };
                            grid.insert(&icon_button(&name, path, pick.clone()), -1);
                        }
                        gtk::glib::ControlFlow::Continue
                    });
                },
            );
        })
    };

    let start = if kind == Kind::Folder { 0 } else { 1 };
    let mut first: Option<gtk::ToggleButton> = None;
    for (i, (label, context)) in CATEGORIES.iter().enumerate() {
        let tab = gtk::ToggleButton::with_label(tr(label));
        match &first {
            Some(first) => tab.set_group(Some(first)),
            None => first = Some(tab.clone()),
        }
        let fill = fill.clone();
        tab.connect_toggled(move |t| {
            if t.is_active() {
                fill(context);
            }
        });
        tabs.append(&tab);
        if i == start {
            tab.set_active(true);
        }
    }

    let foot = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let file = gtk::Button::with_label(tr("Elegir imagen…"));
    foot.append(&file);
    let space = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    space.set_hexpand(true);
    foot.append(&space);
    let default = gtk::Button::with_label(tr("Usar el predeterminado"));
    foot.append(&default);
    let cancel = gtk::Button::with_label(tr("Cancelar"));
    foot.append(&cancel);
    body.append(&foot);
    {
        let pick = pick.clone();
        default.connect_clicked(move |_| pick(None));
    }
    {
        let win = win.clone();
        cancel.connect_clicked(move |_| win.close());
    }
    {
        let win = win.clone();
        file.connect_clicked(move |_| {
            let dialog = gtk::FileDialog::new();
            dialog.set_title(tr("Elegir ícono"));
            let filter = gtk::FileFilter::new();
            filter.set_name(Some(tr("Imágenes")));
            filter.add_mime_type("image/*");
            let filters = gtk::gio::ListStore::new::<gtk::FileFilter>();
            filters.append(&filter);
            dialog.set_filters(Some(&filters));
            let pick = pick.clone();
            dialog.open(Some(&win), gtk::gio::Cancellable::NONE, move |res| {
                if let Some(path) = res.ok().and_then(|f| f.path()) {
                    pick(Some(path.to_string_lossy().to_string()));
                }
            });
        });
    }

    win.set_child(Some(&body));
    win.present();
    search.grab_focus();
}

/// (nombre, ruta) de lo que se muestra en una categoría. Corre en un hilo.
fn load(context: &str, kind: Kind) -> Vec<(String, String)> {
    if context.is_empty() {
        let mut seen = std::collections::HashSet::new();
        return icon_themes::list_icons_in_use()
            .into_iter()
            .filter(|i| seen.insert(i.path.clone()))
            .map(|i| (format!("{} ({})", i.slot_label, i.theme_name), i.path))
            .collect();
    }
    let mut icons = icon_resolve::list_icons(context);
    // Para una carpeta, primero los dibujos de carpeta.
    if kind == Kind::Folder && context == "places" {
        icons.sort_by_key(|(name, _)| !name.starts_with("folder"));
    }
    icons
}

fn icon_button(name: &str, path: String, pick: Rc<dyn Fn(Option<String>)>) -> gtk::Button {
    let image = gtk::Image::from_file(&path);
    image.set_pixel_size(48);
    let button = gtk::Button::new();
    button.set_child(Some(&image));
    button.add_css_class("flat");
    button.set_tooltip_text(Some(name));
    button.set_widget_name(name);
    button.connect_clicked(move |_| pick(Some(path.clone())));
    button
}
