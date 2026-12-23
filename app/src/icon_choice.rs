// Elegir los íconos de CARPETAS y, por separado, los de ARCHIVOS: los del sistema (de fábrica), los
// finos propios de la app, Papirus (se descarga con un clic) o un tema importado. Lo usan la
// bienvenida y Preferencias. Cada cambio se guarda y se aplica al momento.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use gtk::prelude::*;
use relm4::gtk;
use waypoint_core::icon_packs;

use crate::i18n::tr;
use crate::preferences;

const SAMPLES_FOLDERS: [&str; 3] = ["folder", "user-home", "folder-documents"];
const SAMPLES_FILES: [&str; 3] = ["text-x-generic", "image-x-generic", "application-pdf"];

/// Temas importados por el usuario (carpetas con index.theme en la de íconos del usuario, sin Papirus).
fn imported_themes() -> Vec<String> {
    let mut out: Vec<String> = std::fs::read_dir(icon_packs::icons_dir())
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().join("index.theme").is_file())
        .map(|e| e.file_name().to_string_lossy().to_string())
        .filter(|n| !n.starts_with("Papirus") && !n.starts_with("hicolor"))
        .collect();
    out.sort();
    out.truncate(6);
    out
}

fn current(folders: bool) -> String {
    let p = preferences::load();
    let v = if folders { p.folder_icons } else { p.file_icons };
    if v.is_empty() { "system".to_string() } else { v }
}

pub fn build(on_changed: Rc<dyn Fn()>) -> gtk::Box {
    let root = gtk::Box::new(gtk::Orientation::Vertical, 14);
    let rebuild: Rc<RefCell<Option<Rc<dyn Fn()>>>> = Rc::new(RefCell::new(None));
    let fill: Rc<dyn Fn()> = {
        let (root, on_changed, rebuild) = (root.clone(), on_changed.clone(), rebuild.clone());
        Rc::new(move || {
            while let Some(c) = root.first_child() {
                root.remove(&c);
            }
            let again = rebuild.borrow().clone().expect("listo");
            root.append(&section(true, on_changed.clone(), again.clone()));
            root.append(&section(false, on_changed.clone(), again.clone()));
            root.append(&extras(on_changed.clone(), again));
        })
    };
    *rebuild.borrow_mut() = Some(fill.clone());
    fill();
    root
}

fn section(folders: bool, on_changed: Rc<dyn Fn()>, rebuild: Rc<dyn Fn()>) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 6);
    let title = gtk::Label::new(Some(tr(if folders { "Íconos de carpetas" } else { "Íconos de archivos" })));
    title.set_xalign(0.0);
    title.add_css_class("wp-card-title");
    b.append(&title);
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    row.set_homogeneous(true);

    let mut options: Vec<(String, String)> = vec![("system".into(), tr("Del sistema").to_string()), ("waypoint".into(), "Waypoint".to_string())];
    options.push(("Papirus".into(), "Papirus".to_string()));
    for t in imported_themes() {
        options.push((t.clone(), t));
    }
    let selected = current(folders);
    let mut group: Option<gtk::ToggleButton> = None;
    for (value, label) in options {
        let installed = value == "system" || value == "waypoint" || icon_packs::theme_present(&value);
        let btn = gtk::ToggleButton::new();
        btn.add_css_class("wp-card");
        btn.add_css_class("wp-icon-card");
        let inner = gtk::Box::new(gtk::Orientation::Vertical, 6);
        let samples = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        samples.set_halign(gtk::Align::Center);
        for name in if folders { SAMPLES_FOLDERS } else { SAMPLES_FILES } {
            let img = match installed.then(|| icon_resolve_preview(name, &value)).flatten() {
                Some(path) => gtk::Image::from_file(path),
                None => gtk::Image::from_icon_name("image-missing"),
            };
            img.set_pixel_size(34);
            samples.append(&img);
        }
        inner.append(&samples);
        let name = gtk::Label::new(Some(&if installed { label.clone() } else { format!("{label} ↓") }));
        name.add_css_class("wp-card-title");
        inner.append(&name);
        btn.set_child(Some(&inner));
        match &group {
            Some(g) => btn.set_group(Some(g)),
            None => group = Some(btn.clone()),
        }
        btn.set_active(installed && selected == value);
        let (on_changed, rebuild, value2) = (on_changed.clone(), rebuild.clone(), value.clone());
        btn.connect_clicked(move |b| {
            if !b.is_active() && installed {
                return;
            }
            if !installed {
                // Papirus: se descarga y, al terminar, queda elegido.
                download_papirus(b, folders, on_changed.clone(), rebuild.clone());
                return;
            }
            if current(folders) == value2 {
                return;
            }
            let mut p = preferences::load();
            if folders { p.folder_icons = value2.clone() } else { p.file_icons = value2.clone() }
            preferences::save(&p);
            preferences::apply_icon_choices();
            on_changed();
        });
        row.append(&btn);
    }
    b.append(&row);
    b
}

fn icon_resolve_preview(name: &str, choice: &str) -> Option<String> {
    waypoint_core::icon_resolve::resolve_with_choice(name, 64, choice)
}

fn download_papirus(btn: &gtk::ToggleButton, folders: bool, on_changed: Rc<dyn Fn()>, rebuild: Rc<dyn Fn()>) {
    let Some(inner) = btn.child().and_then(|c| c.downcast::<gtk::Box>().ok()) else { return };
    while let Some(c) = inner.first_child() {
        inner.remove(&c);
    }
    let bar = gtk::ProgressBar::new();
    bar.set_show_text(true);
    bar.set_text(Some("0 %"));
    let cancel_btn = gtk::Button::with_label(tr("Cancelar"));
    cancel_btn.add_css_class("flat");
    inner.append(&bar);
    inner.append(&cancel_btn);
    btn.set_sensitive(true);
    let cancel = Arc::new(AtomicBool::new(false));
    {
        let cancel = cancel.clone();
        cancel_btn.connect_clicked(move |_| cancel.store(true, Ordering::Relaxed));
    }
    let (tx, rx) = std::sync::mpsc::channel::<Result<(u64, u64), String>>();
    {
        let cancel = cancel.clone();
        std::thread::spawn(move || {
            let txp = tx.clone();
            let res = icon_packs::install_papirus(&move |d, t| { let _ = txp.send(Ok((d, t))); }, &cancel);
            let _ = tx.send(match res { Ok(()) => Ok((0, 0)), Err(e) => Err(e) });
        });
    }
    gtk::glib::timeout_add_local(std::time::Duration::from_millis(200), move || {
        let mut finished: Option<Result<(), String>> = None;
        while let Ok(msg) = rx.try_recv() {
            match msg {
                Ok((0, 0)) => finished = Some(Ok(())),
                Ok((d, t)) => {
                    let f = (d as f64 / t.max(1) as f64).clamp(0.0, 1.0);
                    bar.set_fraction(f);
                    bar.set_text(Some(&format!("{} %", (f * 100.0) as u32)));
                }
                Err(e) => finished = Some(Err(e)),
            }
        }
        match finished {
            None => gtk::glib::ControlFlow::Continue,
            Some(Ok(())) => {
                let mut p = preferences::load();
                if folders { p.folder_icons = "Papirus".into() } else { p.file_icons = "Papirus".into() }
                preferences::save(&p);
                preferences::apply_icon_choices();
                on_changed();
                rebuild();
                gtk::glib::ControlFlow::Break
            }
            Some(Err(e)) => {
                bar.set_text(Some(&crate::i18n::tr_dyn(&e)));
                cancel_btn.set_visible(false);
                let rebuild = rebuild.clone();
                gtk::glib::timeout_add_local_once(std::time::Duration::from_millis(2500), move || rebuild());
                gtk::glib::ControlFlow::Break
            }
        }
    });
}

fn extras(on_changed: Rc<dyn Fn()>, rebuild: Rc<dyn Fn()>) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    b.set_valign(gtk::Align::Center);
    let status = gtk::Label::new(None);
    status.add_css_class("dim-label");
    status.set_wrap(true);
    status.set_xalign(0.0);
    for (label, folder) in [("Importar carpeta…", true), ("Importar zip o tar…", false)] {
        let btn = gtk::Button::with_label(tr(label));
        let (on_changed, rebuild, status) = (on_changed.clone(), rebuild.clone(), status.clone());
        btn.connect_clicked(move |btn| {
            let window = btn.root().and_then(|r| r.downcast::<gtk::Window>().ok());
            let chooser = gtk::FileChooserNative::new(
                Some(tr(label)),
                window.as_ref(),
                if folder { gtk::FileChooserAction::SelectFolder } else { gtk::FileChooserAction::Open },
                None,
                None,
            );
            let (on_changed, rebuild, status) = (on_changed.clone(), rebuild.clone(), status.clone());
            let keep = chooser.clone();
            chooser.connect_response(move |_, resp| {
                let _keep = &keep;
                if resp != gtk::ResponseType::Accept {
                    return;
                }
                let Some(path) = keep.file().and_then(|f| f.path()) else { return };
                match icon_packs::import_theme(&path) {
                    Ok(name) => {
                        let mut p = preferences::load();
                        p.folder_icons = name.clone();
                        p.file_icons = name;
                        preferences::save(&p);
                        preferences::apply_icon_choices();
                        on_changed();
                        rebuild();
                    }
                    Err(e) => status.set_text(&crate::i18n::tr_dyn(&e)),
                }
            });
            chooser.show();
        });
        b.append(&btn);
    }
    let more = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    more.set_hexpand(true);
    more.set_halign(gtk::Align::End);
    more.append(&gtk::LinkButton::with_label("https://store.kde.org/browse?cat=132", "KDE Store"));
    more.append(&gtk::LinkButton::with_label("https://www.gnome-look.org/browse?cat=132", "GNOME-Look"));
    b.append(&more);
    let wrap = gtk::Box::new(gtk::Orientation::Vertical, 4);
    wrap.append(&b);
    wrap.append(&status);
    let credit = gtk::Label::new(Some(tr("Papirus: Papirus Development Team, GPL-3.0. Se descarga aparte de su repositorio oficial.")));
    credit.add_css_class("dim-label");
    credit.set_xalign(0.0);
    credit.set_wrap(true);
    wrap.append(&credit);
    wrap
}
