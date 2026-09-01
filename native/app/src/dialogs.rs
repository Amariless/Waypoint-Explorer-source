// Diálogos chicos construidos a mano (no `gtk::AlertDialog` nativo — así
// se ve/actúa igual en cualquier versión de GTK, y queda consistente con
// el resto de la app) — ventana modal transitoria a la principal, sin
// decoración de sistema.
use explorador_core::fs_ops::{self, Properties};
use explorador_core::file_details;
use gtk::prelude::*;
use relm4::RelmWidgetExt;

fn modal_window(parent: &gtk::Window, title: &str) -> gtk::Window {
    
    gtk::Window::builder()
        .transient_for(parent)
        .modal(true)
        // Sin esto, KWin le dibuja el ícono genérico de GTK arriba a la
        // izquierda en vez del de la app — pedido real: "las ventanas
        // extra... siguen teniendo el ícono arriba a la izquierda
        // predeterminado, no de la app". Mismo nombre que ya instala
        // app_icon::install_taskbar_icon_best_effort() al arrancar.
        .icon_name("explorador-gtk")
        .title(title)
        .default_width(360)
        .resizable(false)
        .build()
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

/// Propiedades — General (siempre) + Permisos editables (checkboxes
/// rwx×dueño/grupo/otros) + Sumas de verificación calculadas bajo pedido
/// (puede tardar en archivos grandes, por eso no se calculan solas).
/// Detalles por tipo de archivo (audio/imagen, como sí tiene la versión
/// web) queda para una pasada aparte.
pub fn show_properties(parent: &gtk::Window, props: Properties, on_changed: impl Fn() + 'static) {
    let win = modal_window(parent, &format!("Propiedades — {}", props.name));
    win.set_default_width(400);
    // Rc porque hace falta llamarlo desde DOS lugares (Cambiar ícono y
    // Cerrar) — mismo criterio que ya usa prompt_text más abajo en este
    // archivo.
    let on_changed = std::rc::Rc::new(on_changed);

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
    body.append(&row("Modificado:", format_ts(props.modified)));
    body.append(&row("Accedido:", format_ts(props.accessed)));

    // "Cambiar ícono…" vivía en el menú contextual — pedido real: no
    // hacía falta ahí, tiene más sentido acá adentro con el resto de
    // "propiedades" del archivo/carpeta. Sin ícono actual precargado (a
    // diferencia del menú contextual, acá no tenemos el EntryMeta
    // completo con custom_icon a mano, solo Properties) — no es grave,
    // el diálogo de elegir ícono simplemente arranca sin nada preseleccionado.
    let icon_btn = gtk::Button::with_label("Cambiar ícono…");
    icon_btn.set_halign(gtk::Align::Start);
    {
        let win = win.clone();
        let path = props.path.clone();
        let is_dir = props.is_dir;
        let on_changed = on_changed.clone();
        icon_btn.connect_clicked(move |_| {
            let path = path.clone();
            let on_changed = on_changed.clone();
            crate::icon_theme_dialog::choose_icon_dialog(&win, None, move |chosen| {
                let result = match (is_dir, chosen) {
                    (true, Some(p)) => explorador_core::apps::set_folder_icon(path.clone(), p),
                    (true, None) => explorador_core::apps::clear_folder_icon(path.clone()),
                    (false, Some(p)) => explorador_core::file_icons::set_file_icon(path.clone(), p),
                    (false, None) => explorador_core::file_icons::clear_file_icon(path.clone()),
                };
                let _ = result;
                on_changed();
            });
        });
    }
    body.append(&icon_btn);

    // --- Permisos: grilla de checkboxes, se aplican con "Guardar" ---
    body.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
    body.append(&gtk::Label::builder().label("Permisos").halign(gtk::Align::Start).css_classes(["heading"]).build());
    let mode = u32::from_str_radix(props.mode_octal.trim(), 8).unwrap_or(0o644);
    let perms_grid = gtk::Grid::new();
    perms_grid.set_row_spacing(4);
    perms_grid.set_column_spacing(14);
    for (col, label) in ["Leer", "Escribir", "Ejecutar"].iter().enumerate() {
        perms_grid.attach(&gtk::Label::new(Some(label)), col as i32 + 1, 0, 1, 1);
    }
    let mut checks = Vec::new();
    for (row_idx, (owner_label, shift)) in [("Dueño", 6), ("Grupo", 3), ("Otros", 0)].iter().enumerate() {
        perms_grid.attach(&gtk::Label::builder().label(*owner_label).halign(gtk::Align::Start).build(), 0, row_idx as i32 + 1, 1, 1);
        for (bit_idx, bit) in [4, 2, 1].iter().enumerate() {
            let check = gtk::CheckButton::new();
            check.set_active(mode & (bit << shift) != 0);
            perms_grid.attach(&check, bit_idx as i32 + 1, row_idx as i32 + 1, 1, 1);
            checks.push(check);
        }
    }
    body.append(&perms_grid);

    let save_perms_btn = gtk::Button::with_label("Guardar permisos");
    save_perms_btn.set_halign(gtk::Align::Start);
    {
        let path = props.path.clone();
        let checks = checks.clone();
        save_perms_btn.connect_clicked(move |btn| {
            let mut new_mode = 0u32;
            let bits = [0o400, 0o200, 0o100, 0o040, 0o020, 0o010, 0o004, 0o002, 0o001];
            for (check, bit) in checks.iter().zip(bits.iter()) {
                if check.is_active() {
                    new_mode |= bit;
                }
            }
            let octal = format!("{new_mode:o}");
            match fs_ops::set_permissions(path.clone(), octal) {
                Ok(()) => btn.set_label("Guardado ✓"),
                Err(e) => btn.set_label(&format!("Error: {e}")),
            }
        });
    }
    body.append(&save_perms_btn);

    // --- Sumas de verificación, bajo pedido ---
    body.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
    body.append(&gtk::Label::builder().label("Sumas de verificación").halign(gtk::Align::Start).css_classes(["heading"]).build());
    let checksum_box = gtk::Box::new(gtk::Orientation::Vertical, 4);
    let checksum_btn = gtk::Button::with_label("Calcular…");
    checksum_btn.set_halign(gtk::Align::Start);
    {
        let path = props.path.clone();
        let checksum_box = checksum_box.clone();
        checksum_btn.connect_clicked(move |btn| {
            btn.set_sensitive(false);
            btn.set_label("Calculando…");
            match file_details::compute_checksums(path.clone()) {
                Ok(sums) => {
                    for (label, value) in [("MD5", sums.md5), ("SHA-1", sums.sha1), ("SHA-256", sums.sha256)] {
                        let lbl = gtk::Label::new(Some(&format!("{label}: {value}")));
                        lbl.set_halign(gtk::Align::Start);
                        lbl.set_selectable(true);
                        lbl.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
                        checksum_box.append(&lbl);
                    }
                    btn.set_visible(false);
                }
                Err(e) => btn.set_label(&format!("Error: {e}")),
            }
        });
    }
    body.append(&checksum_btn);
    body.append(&checksum_box);

    // --- Detalles por tipo (audio/imagen) — honesto: si no es ninguno de
    // los dos, no se agrega nada acá (nada de inventar un panel vacío).
    let mime = props.mime.clone().unwrap_or_default();
    if mime.starts_with("audio/") {
        if let Some(a) = file_details::get_audio_details(props.path.clone()) {
            body.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
            body.append(&gtk::Label::builder().label("Detalles de audio").halign(gtk::Align::Start).css_classes(["heading"]).build());
            if let Some(t) = &a.title {
                body.append(&row("Título:", t.clone()));
            }
            if let Some(ar) = &a.artist {
                body.append(&row("Artista:", ar.clone()));
            }
            if let Some(al) = &a.album {
                body.append(&row("Álbum:", al.clone()));
            }
            if let Some(d) = a.duration_secs {
                body.append(&row("Duración:", format!("{}:{:02}", d / 60, d % 60)));
            }
            if let Some(br) = a.bitrate_kbps {
                body.append(&row("Bitrate:", format!("{br} kbps")));
            }
            if let Some(sr) = a.sample_rate_hz {
                body.append(&row("Frecuencia:", format!("{sr} Hz")));
            }
            if let Some(ch) = a.channels {
                body.append(&row("Canales:", ch.to_string()));
            }
        }
    } else if mime.starts_with("image/") {
        if let Some(i) = file_details::get_image_details(props.path.clone()) {
            body.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
            body.append(&gtk::Label::builder().label("Detalles de imagen").halign(gtk::Align::Start).css_classes(["heading"]).build());
            body.append(&row("Dimensiones:", format!("{} × {} px", i.width, i.height)));
        }
    }

    let close = gtk::Button::with_label("Cerrar");
    close.set_halign(gtk::Align::End);
    close.set_margin_top(8);
    {
        let win = win.clone();
        close.connect_clicked(move |_| {
            on_changed();
            win.close();
        });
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
