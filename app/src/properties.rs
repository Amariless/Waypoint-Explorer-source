// Ventana de Propiedades: encabezado con el ícono y el nombre, y pestañas General / Permisos /
// Sumas. Lo lento (tamaño de carpetas, ffprobe/exiv2/pdfinfo, sumas) va en hilos.
use crate::dialogs::{modal_window, prompt_file_name};
use crate::fields::{text_block, Fields};
use crate::format::{format_ts, human_size};
use crate::i18n::{tr, tr_dyn};
use crate::preview_dialog::spawn_then;
use gtk::prelude::*;
use relm4::RelmWidgetExt;
use std::cell::RefCell;
use std::rc::Rc;
use waypoint_core::file_details;
use waypoint_core::fs_ops::{self, EntryMeta, Properties};

const NOTE_MIN_HEIGHT: i32 = 72;
const NOTE_MAX_HEIGHT: i32 = 180;

fn window(parent: &gtk::Window, title: &str) -> gtk::Window {
    let win = modal_window(parent, title);
    win.set_default_size(520, 620);
    win.set_resizable(true);
    win
}

/// Bloque con fondo propio, con título opcional.
fn card(title: Option<&'static str>) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 10);
    b.add_css_class("prop-card");
    if let Some(title) = title {
        b.append(&card_title(title));
    }
    b
}

fn card_title(title: &'static str) -> gtk::Label {
    let l = gtk::Label::new(Some(tr(title)));
    l.add_css_class("prop-title");
    l.set_halign(gtk::Align::Start);
    l
}

fn hint(text: &'static str) -> gtk::Label {
    let l = gtk::Label::new(Some(tr(text)));
    l.add_css_class("dim-label");
    l.set_xalign(0.0);
    l.set_wrap(true);
    l.set_max_width_chars(40);
    l
}

fn page() -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 12);
    b.set_margin_all(14);
    b
}

fn scrolled(b: &gtk::Box) -> gtk::ScrolledWindow {
    let sw = gtk::ScrolledWindow::new();
    sw.set_hscrollbar_policy(gtk::PolicyType::Never);
    sw.set_vexpand(true);
    sw.set_child(Some(b));
    sw
}

fn button(label: &'static str, icon: &str) -> gtk::Button {
    let inner = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    inner.set_halign(gtk::Align::Center);
    inner.append(&gtk::Image::from_icon_name(icon));
    inner.append(&gtk::Label::new(Some(tr(label))));
    let b = gtk::Button::new();
    b.set_child(Some(&inner));
    b
}

/// Encabezado: ícono grande a la izquierda, nombre y resumen a la derecha.
fn header(icon: &gtk::Widget, name: &str) -> (gtk::Box, gtk::Label) {
    let head = gtk::Box::new(gtk::Orientation::Horizontal, 14);
    head.add_css_class("prop-header");
    icon.set_valign(gtk::Align::Center);
    head.append(icon);
    let titles = gtk::Box::new(gtk::Orientation::Vertical, 3);
    titles.set_valign(gtk::Align::Center);
    titles.set_hexpand(true);
    let title = gtk::Label::new(Some(&name.replace(['\n', '\r'], " ")));
    title.add_css_class("prop-name");
    title.set_halign(gtk::Align::Start);
    title.set_xalign(0.0);
    title.set_wrap(true);
    title.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    title.set_lines(3);
    title.set_ellipsize(gtk::pango::EllipsizeMode::End);
    title.set_max_width_chars(36);
    title.set_tooltip_text(Some(name));
    let subtitle = gtk::Label::new(None);
    subtitle.add_css_class("dim-label");
    subtitle.set_halign(gtk::Align::Start);
    subtitle.set_xalign(0.0);
    subtitle.set_wrap(true);
    subtitle.set_max_width_chars(40);
    titles.append(&title);
    titles.append(&subtitle);
    head.append(&titles);
    (head, subtitle)
}

fn size_text(bytes: u64) -> String {
    if bytes >= 1024 {
        format!("{} ({} bytes)", human_size(bytes), bytes)
    } else {
        human_size(bytes)
    }
}

/// Muestras de color para una o varias carpetas.
fn color_swatches(paths: Vec<String>, current: Option<String>, on_painted: impl Fn() + 'static) -> gtk::Grid {
    let slot: Rc<RefCell<Option<gtk::Grid>>> = Rc::default();
    let swatches = {
        let slot = slot.clone();
        crate::helpers::folder_swatches(12, Rc::new(move |color| {
            crate::helpers::paint_folders(&paths, color);
            if let Some(grid) = slot.borrow().as_ref() {
                crate::helpers::set_chosen_swatch(grid, color);
            }
            on_painted();
        }))
    };
    crate::helpers::set_chosen_swatch(&swatches, current.as_deref());
    swatches.set_halign(gtk::Align::Start);
    // Un poco de aire para el aro del color elegido.
    swatches.set_margin_start(2);
    swatches.set_margin_end(2);
    swatches.set_margin_bottom(2);
    *slot.borrow_mut() = Some(swatches.clone());
    swatches
}

/// Propiedades de una selección de varios elementos: cuántos son, de qué tipo, dónde están y
/// cuánto pesan en total (las carpetas se miden por dentro, en un hilo aparte).
pub fn show_multi(parent: &gtk::Window, entries: Vec<EntryMeta>, on_changed: impl Fn() + 'static) {
    let title = tr_dyn(&format!("{} elementos", entries.len()));
    let win = window(parent, &title);
    let on_changed = Rc::new(on_changed);
    let dirs = entries.iter().filter(|e| e.is_dir).count();
    let files = entries.len() - dirs;
    // Solo carpetas: entra además la tarjeta de color.
    win.set_default_size(500, if files == 0 { 440 } else { 340 });

    let icon = gtk::Image::new();
    icon.set_pixel_size(64);
    match entries.first().and_then(|e| e.icon_path.as_ref()) {
        Some(path) => icon.set_from_file(Some(path)),
        None => icon.set_icon_name(Some("folder")),
    }
    let (head, subtitle) = header(icon.upcast_ref(), &title);
    subtitle.set_label(&tr_dyn(&format!("{files} archivos, {dirs} carpetas")));

    // Ubicación común, o "Varias carpetas".
    let parents: std::collections::BTreeSet<String> = entries.iter().map(|e| parent_of(&e.path)).collect();
    let place = if parents.len() == 1 { parents.into_iter().next().unwrap_or_default() } else { tr("Varias carpetas").to_string() };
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
    let mut rows = vec![("Ubicación".to_string(), place), ("Tipo".to_string(), kind_text), ("Tamaño".to_string(), tr("Calculando…").to_string())];
    if let Some(newest) = entries.iter().map(|e| e.modified).max() {
        rows.push(("Modificado".to_string(), format_ts(newest)));
    }
    let fields = Fields::with_rows(&rows);

    // Suma en un hilo: los archivos sueltos pesan lo que dicen; las carpetas, todo lo de adentro.
    let items: Vec<(String, bool, u64)> = entries.iter().map(|e| (e.path.clone(), e.is_dir, e.size)).collect();
    {
        let fields = fields.clone();
        spawn_then(
            move || items.iter().map(|(p, is_dir, size)| if *is_dir { fs_ops::dir_size_recursive(p) } else { *size }).sum::<u64>(),
            move |total| fields.update("Tamaño", &size_text(total)),
        );
    }

    let body = page();
    let info = card(None);
    info.append(&fields.root);
    body.append(&info);
    if files == 0 {
        let paths: Vec<String> = entries.iter().map(|e| e.path.clone()).collect();
        let mut colors = paths.iter().map(|p| waypoint_core::folder_colors::get(p));
        let first = colors.next().flatten();
        let common = if colors.all(|c| c == first) { first } else { None };
        let on_changed = on_changed.clone();
        let (icon, first_path) = (icon.clone(), paths[0].clone());
        let colors = card(Some("Color de carpeta"));
        colors.append(&color_swatches(paths, common, move || {
            if let Some(path) = fs_ops::entry_for_path(&first_path).and_then(|e| e.icon_path) {
                icon.set_from_file(Some(path));
            }
            on_changed();
        }));
        body.append(&colors);
    }
    let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
    root.append(&head);
    root.append(&scrolled(&body));
    win.set_child(Some(&root));
    win.present();
}

fn parent_of(path: &str) -> String {
    std::path::Path::new(path).parent().map(|p| p.to_string_lossy().to_string()).unwrap_or_default()
}

/// "Se abre con": app predeterminada para este tipo de archivo. La lista se arma en un hilo
/// (hay que leer todas las apps instaladas) para que la ventana salga al instante.
fn open_with_row(slot: gtk::Box, mime: String) {
    let wanted = mime.clone();
    spawn_then(
        move || {
            let current = waypoint_core::apps::get_default_app_for_mime(wanted.clone()).map(|a| a.id);
            (waypoint_core::apps::tidy_apps(waypoint_core::apps::list_apps_for_mime(wanted), current.as_deref()), current)
        },
        move |(apps, current)| {
            if apps.is_empty() {
                return;
            }
            let names: Vec<&str> = apps.iter().map(|a| a.name.as_str()).collect();
            let dd = gtk::DropDown::from_strings(&names);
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
            r.append(&gtk::Label::new(Some(tr("Se abre con"))));
            r.append(&dd);
            slot.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
            slot.append(&r);
        },
    );
}

/// Metadatos propios de cada tipo (dimensiones, duración, cámara, páginas...). Tarda: usar en un hilo.
fn detail_rows(path: &str, mime: &str) -> Vec<(String, String)> {
    let mut rows: Vec<(String, String)> = Vec::new();
    if mime.starts_with("image/") {
        if let Some(i) = file_details::get_image_details(path.to_string()) {
            rows.push(("Dimensiones".into(), format!("{} × {} px", i.width, i.height)));
        }
    }
    if mime.starts_with("audio/") {
        if let Some(a) = file_details::get_audio_details(path.to_string()) {
            for (label, val) in [("Título", a.title), ("Artista", a.artist), ("Álbum", a.album)] {
                if let Some(v) = val {
                    rows.push((label.into(), v));
                }
            }
            if let Some(d) = a.duration_secs {
                rows.push(("Duración".into(), format!("{}:{:02}", d / 60, d % 60)));
            }
            if let Some(br) = a.bitrate_kbps {
                rows.push(("Bitrate".into(), format!("{br} kbps")));
            }
            if let Some(sr) = a.sample_rate_hz {
                rows.push(("Frecuencia".into(), format!("{sr} Hz")));
            }
            if let Some(ch) = a.channels {
                rows.push(("Canales".into(), ch.to_string()));
            }
        }
    }
    for (label, value) in file_details::get_extra_details(path, mime) {
        if !rows.iter().any(|r| r.0 == label) {
            rows.push((label, value));
        }
    }
    rows
}

pub fn show(parent: &gtk::Window, props: Properties, on_changed: impl Fn() + 'static) {
    let win = window(parent, tr("Propiedades"));
    let on_changed: Rc<dyn Fn()> = Rc::new(on_changed);
    let path = props.path.clone();
    let mime = props.mime.clone().unwrap_or_default();

    let (kind_short, kind_long) = if props.is_dir {
        (tr("Carpeta").to_string(), tr("Carpeta").to_string())
    } else {
        let guessed = crate::entry_row::type_by_name(&props.name);
        let (code, description) = match crate::entry_row::mime_description(&guessed) {
            Some(d) => (guessed, Some(d)),
            None => (mime.clone(), crate::entry_row::mime_description(&mime)),
        };
        match description {
            Some(d) => (d.clone(), format!("{d} ({code})")),
            None if !code.is_empty() => (code.clone(), code),
            None => (tr("Desconocido").to_string(), tr("Desconocido").to_string()),
        }
    };

    // ---------------- Encabezado ----------------
    let icon = gtk::Image::new();
    icon.set_pixel_size(64);
    let refresh_icon: Rc<dyn Fn() -> bool> = {
        let (icon, path) = (icon.clone(), path.clone());
        let is_dir = props.is_dir;
        // Devuelve si el elemento tiene un ícono elegido a mano.
        Rc::new(move || {
            let entry = fs_ops::entry_for_path(&path);
            let custom = entry.as_ref().is_some_and(|e| e.custom_icon.is_some());
            let thumbnail = if custom || is_dir { None } else { waypoint_core::icon_resolve::cached_thumbnail(&path).or_else(|| waypoint_core::icon_resolve::cached_cover_thumbnail(&path)) };
            match thumbnail.or_else(|| entry.and_then(|e| e.icon_path)) {
                Some(file) => icon.set_from_file(Some(file)),
                None => icon.set_icon_name(Some(if is_dir { "folder" } else { "text-x-generic" })),
            }
            custom
        })
    };
    let icon_button = gtk::Button::new();
    icon_button.set_child(Some(&icon));
    icon_button.add_css_class("flat");
    icon_button.add_css_class("prop-icon");
    icon_button.set_tooltip_text(Some(tr("Cambiar ícono…")));
    let (head, subtitle) = header(icon_button.upcast_ref(), &props.name);
    let summary = {
        let kind_short = kind_short.clone();
        move |size: &str| format!("{kind_short} · {size}")
    };
    subtitle.set_label(&if props.is_dir { kind_short.clone() } else { summary(&human_size(props.size)) });

    let stack = gtk::Stack::new();
    stack.set_transition_type(gtk::StackTransitionType::Crossfade);
    stack.set_transition_duration(120);
    stack.set_vexpand(true);
    let switcher = gtk::StackSwitcher::new();
    switcher.set_stack(Some(&stack));
    switcher.set_halign(gtk::Align::Center);
    switcher.add_css_class("prop-tabs");
    switcher.remove_css_class("linked");
    switcher.add_css_class("prefs-seg");

    // ---------------- General ----------------
    // La nota se guarda al salir del cuadro y al cerrar la ventana.
    let save_note: Rc<dyn Fn()>;
    {
        let body = page();

        let info = card(None);
        let title_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let title = card_title("Información");
        title.set_hexpand(true);
        title_row.append(&title);
        let copy_path = gtk::Button::from_icon_name("edit-copy-symbolic");
        copy_path.add_css_class("flat");
        copy_path.set_tooltip_text(Some(tr("Copiar ruta")));
        {
            let path = path.clone();
            copy_path.connect_clicked(move |b| {
                b.clipboard().set_text(&path);
                b.set_icon_name("object-select-symbolic");
            });
        }
        title_row.append(&copy_path);
        info.append(&title_row);

        let mut rows: Vec<(String, String)> = vec![
            ("Ubicación".into(), parent_of(&path)),
            ("Tipo".into(), kind_long),
            // Para una carpeta, `props.size` es el de su tabla de entradas, no el de lo de adentro.
            ("Tamaño".into(), if props.is_dir { tr("Calculando…").to_string() } else { size_text(props.size) }),
        ];
        if let Some(n) = props.item_count {
            let count = if n == 1 { tr("1 elemento").to_string() } else { tr_dyn(&format!("{n} elementos")) };
            rows.push(("Contiene".into(), count));
        }
        rows.push(("Modificado".into(), format_ts(props.modified)));
        rows.push(("Accedido".into(), format_ts(props.accessed)));
        rows.push(("Dueño".into(), format!("{} : {}", props.owner, props.group)));
        let fields = Fields::with_rows(&rows);
        info.append(&fields.root);

        if props.is_dir {
            let (fields, subtitle, summary) = (fields.clone(), subtitle.clone(), summary.clone());
            let dir = path.clone();
            spawn_then(move || fs_ops::dir_size_recursive(&dir), move |total| {
                fields.update("Tamaño", &size_text(total));
                subtitle.set_label(&summary(&human_size(total)));
            });
        } else {
            let (fields, file, mime) = (fields.clone(), path.clone(), mime.clone());
            spawn_then(move || detail_rows(&file, &mime), move |extra| fields.extend(extra));
        }

        if let (false, Some(mime)) = (props.is_dir, props.mime.clone()) {
            let slot = gtk::Box::new(gtk::Orientation::Vertical, 10);
            info.append(&slot);
            open_with_row(slot, mime);
        }
        body.append(&info);

        // ---- Nota ----
        let note_card = card(Some("Nota"));
        let saved = waypoint_core::notes::get_note(path.clone()).unwrap_or_default();
        let editor = gtk::TextView::new();
        editor.set_wrap_mode(gtk::WrapMode::WordChar);
        editor.set_accepts_tab(false);
        editor.add_css_class("note-editor");
        // Aire con márgenes del texto (no con CSS): así cuentan en el alto que se mide abajo.
        editor.set_left_margin(10);
        editor.set_right_margin(10);
        editor.set_top_margin(8);
        editor.set_bottom_margin(8);
        editor.buffer().set_text(&saved);
        let editor_scroll = gtk::ScrolledWindow::new();
        // Crece con el texto hasta un tope; de ahí en más se desplaza por dentro.
        editor_scroll.set_policy(gtk::PolicyType::Automatic, gtk::PolicyType::Automatic);
        editor_scroll.set_max_content_height(NOTE_MAX_HEIGHT);
        editor_scroll.set_child(Some(&editor));
        crate::fields::follow_text_height(&editor, &editor_scroll, NOTE_MIN_HEIGHT, NOTE_MAX_HEIGHT);
        editor_scroll.add_css_class("note-editor-frame");
        let placeholder = hint("Escribe una nota…");
        placeholder.set_halign(gtk::Align::Start);
        placeholder.set_valign(gtk::Align::Start);
        placeholder.add_css_class("note-placeholder");
        placeholder.set_can_target(false);
        placeholder.set_visible(saved.is_empty());
        let overlay = gtk::Overlay::new();
        overlay.set_child(Some(&editor_scroll));
        overlay.add_overlay(&placeholder);
        note_card.append(&overlay);
        let foot = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let explain = hint("Se guarda sola. Déjala vacía para quitarla.");
        explain.set_hexpand(true);
        explain.add_css_class("caption");
        foot.append(&explain);
        let clear = gtk::Button::with_label(tr("Quitar nota"));
        clear.add_css_class("flat");
        clear.set_valign(gtk::Align::Center);
        clear.set_visible(!saved.is_empty());
        foot.append(&clear);
        note_card.append(&foot);

        let saved = Rc::new(RefCell::new(saved));
        save_note = {
            let (buffer, path, on_changed) = (editor.buffer(), path.clone(), on_changed.clone());
            Rc::new(move || {
                let text = buffer.text(&buffer.start_iter(), &buffer.end_iter(), false);
                let text = text.trim_end();
                let text = if text.trim().is_empty() { "" } else { text };
                if *saved.borrow() == text {
                    return;
                }
                let result = if text.is_empty() { waypoint_core::notes::delete_note(path.clone()) } else { waypoint_core::notes::set_note(path.clone(), text.to_string()) };
                if result.is_ok() {
                    *saved.borrow_mut() = text.to_string();
                    on_changed();
                }
            })
        };
        {
            let (placeholder, clear) = (placeholder.clone(), clear.clone());
            editor.buffer().connect_changed(move |b| {
                placeholder.set_visible(b.char_count() == 0);
                clear.set_visible(b.char_count() > 0);
            });
        }
        {
            let focus = gtk::EventControllerFocus::new();
            let save_note = save_note.clone();
            focus.connect_leave(move |_| save_note());
            editor.add_controller(focus);
        }
        {
            let (buffer, save_note) = (editor.buffer(), save_note.clone());
            clear.connect_clicked(move |_| {
                buffer.set_text("");
                save_note();
            });
        }

        // ---- Apariencia ----
        let look = card(Some("Apariencia"));
        let actions = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let change = button("Cambiar ícono…", "preferences-desktop-icons");
        let reset = button("Usar el predeterminado", "edit-undo-symbolic");
        actions.append(&change);
        actions.append(&reset);
        reset.set_visible(refresh_icon());
        let colors = props.is_dir.then(|| {
            let (refresh_icon, reset, on_changed) = (refresh_icon.clone(), reset.clone(), on_changed.clone());
            color_swatches(vec![path.clone()], waypoint_core::folder_colors::get(&path), move || {
                reset.set_visible(refresh_icon());
                on_changed();
            })
        });
        let apply_icon: Rc<dyn Fn(Option<String>)> = {
            let (path, is_dir, refresh_icon, reset, on_changed) = (path.clone(), props.is_dir, refresh_icon.clone(), reset.clone(), on_changed.clone());
            let swatches = colors.clone();
            Rc::new(move |chosen| {
                // Un ícono elegido a mano reemplaza al color, y viceversa.
                waypoint_core::folder_colors::set_many(std::slice::from_ref(&path), None);
                if let Some(swatches) = &swatches {
                    crate::helpers::set_chosen_swatch(swatches, None);
                }
                let _ = match (is_dir, chosen) {
                    (true, Some(p)) => waypoint_core::apps::set_folder_icon(path.clone(), p),
                    (true, None) => waypoint_core::apps::clear_folder_icon(path.clone()),
                    (false, Some(p)) => waypoint_core::file_icons::set_file_icon(path.clone(), p),
                    (false, None) => waypoint_core::file_icons::clear_file_icon(path.clone()),
                };
                reset.set_visible(refresh_icon());
                on_changed();
            })
        };
        let choose: Rc<dyn Fn()> = {
            let (win, path, is_dir, apply_icon) = (win.clone(), path.clone(), props.is_dir, apply_icon.clone());
            Rc::new(move || {
                let current = fs_ops::entry_for_path(&path).and_then(|e| e.icon_path);
                let kind = if is_dir { crate::icon_chooser::Kind::Folder } else { crate::icon_chooser::Kind::File };
                let apply_icon = apply_icon.clone();
                crate::icon_chooser::show(&win, kind, current, move |chosen| apply_icon(chosen));
            })
        };
        {
            let choose = choose.clone();
            change.connect_clicked(move |_| choose());
        }
        icon_button.connect_clicked(move |_| choose());
        reset.connect_clicked(move |_| apply_icon(None));
        if let Some(colors) = &colors {
            look.append(colors);
        }
        look.append(&actions);
        // En una carpeta lo que más se toca es el color: va antes de la nota.
        if props.is_dir {
            body.append(&look);
            body.append(&note_card);
        } else {
            body.append(&note_card);
            body.append(&look);
        }

        if !props.is_dir {
            let template = button("Agregar como plantilla…", "document-new");
            template.set_halign(gtk::Align::Start);
            template.set_tooltip_text(Some(tr("Queda disponible en Nuevo > Desde plantilla")));
            let (win, path, default_name, on_changed) = (win.clone(), path.clone(), props.name.clone(), on_changed.clone());
            template.connect_clicked(move |_| {
                let (path, on_changed) = (path.clone(), on_changed.clone());
                prompt_file_name(&win, "Agregar como plantilla", "Nombre de la plantilla:", &default_name, false, move |name| {
                    let _ = waypoint_core::user_dirs::add_template(path.clone(), name);
                    on_changed();
                });
            });
            body.append(&template);
        }
        stack.add_titled(&scrolled(&body), Some("general"), tr("General"));
    }

    // ---------------- Permisos ----------------
    {
        let body = page();
        let mode = u32::from_str_radix(props.mode_octal.trim(), 8).unwrap_or(0o644);
        let owner = card(None);
        let mut rows = vec![("Dueño".to_string(), props.owner.clone()), ("Grupo".to_string(), props.group.clone()), ("Modo".to_string(), format!("{:o}", mode & 0o7777))];
        // Permisos extendidos (ACL), solo lectura y solo si el elemento los tiene.
        if let Some(acl) = fs_ops::acl_extra(&path) {
            rows.push(("ACL".to_string(), acl));
        }
        let fields = Fields::with_rows(&rows);
        owner.append(&fields.root);
        body.append(&owner);

        let access = card(Some("Quién puede hacer qué"));
        let grid = gtk::Grid::new();
        grid.set_row_spacing(10);
        grid.set_column_spacing(28);
        for (col, label) in ["Leer", "Escribir", if props.is_dir { "Entrar" } else { "Ejecutar" }].iter().enumerate() {
            grid.attach(&gtk::Label::builder().label(tr(label)).css_classes(["dim-label"]).build(), col as i32 + 1, 0, 1, 1);
        }
        let mut checks = Vec::new();
        for (row_idx, (owner_label, shift)) in [("Dueño", 6), ("Grupo", 3), ("Otros", 0)].iter().enumerate() {
            grid.attach(&gtk::Label::builder().label(tr(owner_label)).halign(gtk::Align::Start).build(), 0, row_idx as i32 + 1, 1, 1);
            for (bit_idx, bit) in [4, 2, 1].iter().enumerate() {
                let check = gtk::CheckButton::new();
                check.set_halign(gtk::Align::Center);
                check.set_active(mode & (bit << shift) != 0);
                grid.attach(&check, bit_idx as i32 + 1, row_idx as i32 + 1, 1, 1);
                checks.push(check);
            }
        }
        access.append(&grid);
        let recursive = gtk::CheckButton::with_label(tr("Aplicar también a todo el contenido"));
        recursive.set_visible(props.is_dir);
        access.append(&recursive);
        let save = gtk::Button::with_label(tr("Guardar permisos"));
        save.add_css_class("suggested-action");
        save.set_halign(gtk::Align::End);
        save.set_sensitive(false);
        for check in &checks {
            let save = save.clone();
            check.connect_toggled(move |_| {
                save.set_label(tr("Guardar permisos"));
                save.set_sensitive(true);
            });
        }
        {
            let save = save.clone();
            recursive.connect_toggled(move |_| save.set_sensitive(true));
        }
        let status = hint("");
        status.set_visible(false);
        access.append(&status);
        {
            let (path, fields) = (path.clone(), fields.clone());
            save.connect_clicked(move |btn| {
                // Los bits especiales del propio elemento se conservan, pero no se reparten al contenido.
                let mut new_mode = if recursive.is_active() { 0 } else { mode & 0o7000 };
                let bits = [0o400, 0o200, 0o100, 0o040, 0o020, 0o010, 0o004, 0o002, 0o001];
                for (check, bit) in checks.iter().zip(bits.iter()) {
                    if check.is_active() {
                        new_mode |= bit;
                    }
                }
                let result = if recursive.is_active() {
                    fs_ops::set_permissions_recursive(&path, &format!("{new_mode:o}")).map(|_| ())
                } else {
                    fs_ops::set_permissions(path.clone(), format!("{new_mode:o}"))
                };
                match result {
                    Ok(()) => {
                        status.set_visible(false);
                        fields.update("Modo", &format!("{new_mode:o}"));
                        btn.set_label(tr("Guardado ✓"));
                        btn.set_sensitive(false);
                    }
                    Err(e) => {
                        status.set_label(&tr_dyn(&format!("Error: {e}")));
                        status.set_visible(true);
                    }
                }
            });
        }
        access.append(&save);
        body.append(&access);
        stack.add_titled(&scrolled(&body), Some("perms"), tr("Permisos"));
    }

    // ---------------- Sumas de verificación (solo archivos) ----------------
    if !props.is_dir {
        let body = page();
        let sums = card(Some("Sumas de verificación"));
        let results = gtk::Box::new(gtk::Orientation::Vertical, 10);
        let calculate = gtk::Button::with_label(tr("Calcular"));
        calculate.add_css_class("suggested-action");
        calculate.set_halign(gtk::Align::Start);
        {
            let (path, results) = (path.clone(), results.clone());
            calculate.connect_clicked(move |btn| {
                btn.set_sensitive(false);
                btn.set_label(tr("Calculando…"));
                let (path, results, btn) = (path.clone(), results.clone(), btn.clone());
                spawn_then(move || file_details::compute_checksums(path), move |outcome| match outcome {
                    Ok(sums) => {
                        for (label, value) in [("MD5", sums.md5), ("SHA-1", sums.sha1), ("SHA-256", sums.sha256)] {
                            let line = gtk::Box::new(gtk::Orientation::Vertical, 2);
                            let top = gtk::Box::new(gtk::Orientation::Horizontal, 8);
                            let name = gtk::Label::new(Some(label));
                            name.add_css_class("dim-label");
                            name.set_hexpand(true);
                            name.set_xalign(0.0);
                            let copy = gtk::Button::from_icon_name("edit-copy-symbolic");
                            copy.add_css_class("flat");
                            copy.set_tooltip_text(Some(tr("Copiar")));
                            top.append(&name);
                            top.append(&copy);
                            line.append(&top);
                            let text = text_block(&value);
                            text.add_css_class("tabular-data");
                            line.append(&text);
                            copy.connect_clicked(move |b| {
                                b.clipboard().set_text(&value);
                                b.set_icon_name("object-select-symbolic");
                            });
                            results.append(&line);
                        }
                        btn.set_visible(false);
                    }
                    Err(e) => {
                        btn.set_label(&crate::i18n::tr_dyn(&format!("Error: {e}")));
                        btn.set_sensitive(true);
                    }
                });
            });
        }
        sums.append(&calculate);
        sums.append(&results);
        body.append(&sums);
        stack.add_titled(&scrolled(&body), Some("sums"), tr("Sumas"));
    }

    // Cerrar (por la X de la barra o por Escape) guarda la nota y refresca la lista.
    win.connect_close_request(move |_| {
        save_note();
        on_changed();
        gtk::glib::Propagation::Proceed
    });
    let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
    root.append(&head);
    root.append(&switcher);
    root.append(&stack);
    win.set_child(Some(&root));
    win.present();
    // Que nada arranque enfocado ni con texto marcado.
    gtk::prelude::GtkWindowExt::set_focus(&win, gtk::Widget::NONE);
}
