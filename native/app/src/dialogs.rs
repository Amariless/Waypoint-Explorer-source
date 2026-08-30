// Diálogos chicos construidos a mano (no `gtk::AlertDialog` nativo — así
// se ve/actúa igual en cualquier versión de GTK, y queda consistente con
// el resto de la app) — ventana modal transitoria a la principal, sin
// decoración de sistema.
use explorador_core::fs_ops::Properties;
use gtk::prelude::*;
use relm4::RelmWidgetExt;

fn modal_window(parent: &gtk::Window, title: &str) -> gtk::Window {
    let win = gtk::Window::builder()
        .transient_for(parent)
        .modal(true)
        .title(title)
        .default_width(360)
        .resizable(false)
        .build();
    win
}

/// Pide un texto (nombre nuevo, nombre de carpeta/archivo...) — Enter en
/// el campo equivale a apretar "Aceptar".
pub fn prompt_text(parent: &gtk::Window, title: &str, label: &str, initial: &str, on_confirm: impl Fn(String) + 'static) {
    let win = modal_window(parent, title);
    let body = gtk::Box::new(gtk::Orientation::Vertical, 10);
    body.set_margin_all(16);

    let lbl = gtk::Label::new(Some(label));
    lbl.set_halign(gtk::Align::Start);
    body.append(&lbl);

    let entry = gtk::Entry::new();
    entry.set_text(initial);
    entry.set_activates_default(true);
    body.append(&entry);

    let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    buttons.set_halign(gtk::Align::End);
    let cancel = gtk::Button::with_label("Cancelar");
    let accept = gtk::Button::with_label("Aceptar");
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
    // Selecciona todo el nombre salvo la extensión (igual que "renombrar"
    // en cualquier explorador de verdad) cuando hay un punto — si no, todo.
    if let Some(dot) = initial.rfind('.') {
        if dot > 0 {
            entry.select_region(0, dot as i32);
        }
    } else {
        entry.select_region(0, -1);
    }
}

/// Confirmación simple sí/no, con el botón de confirmar en rojo cuando
/// `danger` (mismo criterio que `confirmDialog` de la versión web: borrar
/// sí, restaurar no).
pub fn confirm(parent: &gtk::Window, title: &str, message: &str, confirm_label: &str, danger: bool, on_confirm: impl Fn() + 'static) {
    let win = modal_window(parent, title);
    let body = gtk::Box::new(gtk::Orientation::Vertical, 10);
    body.set_margin_all(16);

    let lbl = gtk::Label::new(Some(message));
    lbl.set_wrap(true);
    lbl.set_halign(gtk::Align::Start);
    body.append(&lbl);

    let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    buttons.set_halign(gtk::Align::End);
    let cancel = gtk::Button::with_label("Cancelar");
    let accept = gtk::Button::with_label(confirm_label);
    accept.add_css_class(if danger { "destructive-action" } else { "suggested-action" });
    buttons.append(&cancel);
    buttons.append(&accept);
    body.append(&buttons);

    win.set_child(Some(&body));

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

/// Propiedades — solo la pestaña "General" por ahora (nombre, ruta, tipo,
/// tamaño, dueño/grupo, fechas, permisos en octal). Permisos editables,
/// Sumas de verificación y Detalles por tipo de archivo (como sí tiene la
/// versión web) quedan para una pasada aparte.
pub fn show_properties(parent: &gtk::Window, props: Properties) {
    let win = modal_window(parent, &format!("Propiedades — {}", props.name));
    win.set_default_width(380);

    let body = gtk::Box::new(gtk::Orientation::Vertical, 6);
    body.set_margin_all(16);

    let row = |label: &str, value: String| {
        let r = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        let l = gtk::Label::new(Some(label));
        l.set_width_chars(11);
        l.set_halign(gtk::Align::Start);
        l.add_css_class("dim-label");
        let v = gtk::Label::new(Some(&value));
        v.set_halign(gtk::Align::Start);
        v.set_hexpand(true);
        v.set_wrap(true);
        v.set_selectable(true);
        r.append(&l);
        r.append(&v);
        r
    };

    body.append(&row("Nombre:", props.name.clone()));
    body.append(&row("Ubicación:", props.path.clone()));
    body.append(&row("Tipo:", if props.is_dir { "Carpeta".to_string() } else { props.mime.clone().unwrap_or_else(|| "Desconocido".to_string()) }));
    body.append(&row("Tamaño:", format!("{} ({})", human_size(props.size), props.size_on_disk_note)));
    if let Some(n) = props.item_count {
        body.append(&row("Contiene:", format!("{n} ítem(s)")));
    }
    body.append(&row("Dueño:", format!("{} : {}", props.owner, props.group)));
    body.append(&row("Permisos:", format!("{} ({}{}{})", props.mode_octal, if props.readable { "r" } else { "-" }, if props.writable { "w" } else { "-" }, if props.executable { "x" } else { "-" })));
    body.append(&row("Modificado:", format_ts(props.modified)));
    body.append(&row("Accedido:", format_ts(props.accessed)));

    let close = gtk::Button::with_label("Cerrar");
    close.set_halign(gtk::Align::End);
    close.set_margin_top(8);
    {
        let win = win.clone();
        close.connect_clicked(move |_| win.close());
    }
    body.append(&close);

    win.set_child(Some(&body));
    win.present();
}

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

fn format_ts(unix_ms: i64) -> String {
    if unix_ms <= 0 {
        return "—".to_string();
    }
    // Sin dependencia de chrono acá (no la trae esta crate): suficiente
    // con la hora local del sistema vía glib, que ya viene con gtk4-rs.
    let secs = unix_ms / 1000;
    let dt = gtk::glib::DateTime::from_unix_local(secs).ok();
    dt.map(|d| d.format("%Y-%m-%d %H:%M").unwrap_or_default().to_string())
        .unwrap_or_else(|| "—".to_string())
}
