use super::*;

/// Carpetas de sistema en "/" que la vista simple esconde.
pub(crate) const SYSTEM_ROOT_DIRS: &[&str] = &[
    "bin", "boot", "dev", "etc", "lib", "lib32", "lib64", "libx32", "lost+found", "proc", "root", "run", "sbin", "srv", "sys", "usr", "var", "sysroot", "efi",
];

thread_local! {
    /// Todos los submenús con apertura al pasar el mouse (para cerrar los hermanos antes de abrir uno).
    static HOVER_SUBMENUS: RefCell<Vec<gtk::glib::WeakRef<gtk::Popover>>> = const { RefCell::new(Vec::new()) };
}

/// Cierra un popover y, antes, todos los popovers anidados que cuelguen de él (de adentro hacia
/// afuera). Cerrar primero al padre deja un popup hijo huérfano y el compositor corta la
/// ventana ("Tried to unmap the parent of a popup").
pub(crate) fn popdown_tree(pop: &gtk::Popover) {
    fn walk(w: &gtk::Widget) {
        let mut c = w.first_child();
        while let Some(child) = c {
            walk(&child);
            if let Some(p) = child.downcast_ref::<gtk::Popover>() {
                p.popdown();
            }
            c = child.next_sibling();
        }
    }
    if let Some(child) = pop.child() {
        walk(&child);
    }
    pop.popdown();
}

pub(crate) fn wire_hover_open_submenu(trigger: &impl IsA<gtk::Widget>, submenu: &gtk::Popover) {
    const HOVER_OPEN_DELAY_MS: u64 = 350;
    HOVER_SUBMENUS.with(|l| l.borrow_mut().push(submenu.downgrade()));
    let hover = gtk::EventControllerMotion::new();
    let hover_gen: Rc<Cell<u32>> = Rc::new(Cell::new(0));
    {
        let submenu = submenu.clone();
        let hover_gen = hover_gen.clone();
        let trigger = trigger.clone().upcast::<gtk::Widget>();
        hover.connect_enter(move |_, _, _| {
            let my_gen = hover_gen.get().wrapping_add(1);
            hover_gen.set(my_gen);
            let submenu = submenu.clone();
            let hover_gen = hover_gen.clone();
            let trigger = trigger.clone();
            gtk::glib::timeout_add_local_once(std::time::Duration::from_millis(HOVER_OPEN_DELAY_MS), move || {
                if hover_gen.get() != my_gen {
                    return;
                }
                // Abrir un submenú mientras otro hermano sigue abierto deja al nuevo popup con un
                // padre que no es el de más arriba: error de protocolo y la app queda congelada.
                // Se cierran antes los demás submenús abiertos que no contienen a este disparador.
                let others: Vec<gtk::Popover> = HOVER_SUBMENUS.with(|l| {
                    let mut l = l.borrow_mut();
                    l.retain(|w| w.upgrade().is_some());
                    l.iter().filter_map(|w| w.upgrade()).collect()
                });
                for other in others {
                    if other != submenu && other.is_visible() && !trigger.is_ancestor(&other) {
                        popdown_tree(&other);
                    }
                }
                if !submenu.is_visible() {
                    submenu.popup();
                }
            });
        });
    }
    hover.connect_leave(move |_| {
        hover_gen.set(hover_gen.get().wrapping_add(1));
    });
    trigger.add_controller(hover);
}

/// true si `w` es (o vive adentro de) la fila de un archivo de la lista
/// principal (la caja con la clase "entry-row-cell", ver vlist.rs). Los
/// gestos del panel lo usan para no robarle el clic a la fila.
pub(crate) fn within_file_row(w: &gtk::Widget) -> bool {
    let mut cur = Some(w.clone());
    while let Some(widget) = cur {
        if widget.has_css_class("entry-row-cell") {
            return true;
        }
        cur = widget.parent();
    }
    false
}

/// true si `w` es (o vive adentro de) una celda de la grilla principal (la
/// caja con la clase "grid-entry-cell", ver vlist.rs).
pub(crate) fn within_grid_cell(w: &gtk::Widget) -> bool {
    let mut cur = Some(w.clone());
    while let Some(widget) = cur {
        if widget.has_css_class("grid-entry-cell") {
            return true;
        }
        cur = widget.parent();
    }
    false
}

/// true si `w` vive adentro de la sección de "apps y juegos instalados"
/// (marcada con la clase "installed-apps-section" en installed_apps.rs).
/// Los gestos del envoltorio del panel (goma elástica, menú de fondo)
/// chequean esto para no robarle los clics a NADA de la sección: sus
/// headers de categoría son Boxes (no Buttons) — el chequeo viejo
/// "¿hay un Button ancestro?" no los cubría y el claim de espacio vacío
/// cancelaba (::cancel) el GestureClick del header: las categorías no
/// contraían (bug real reportado: "no puedo contraer las pestañas como
/// 'apps y juegos instalados', 'steam'").
pub(crate) fn in_installed_apps_section(w: &gtk::Widget) -> bool {
    let mut cur = Some(w.clone());
    while let Some(widget) = cur {
        if widget.has_css_class("installed-apps-section") {
            return true;
        }
        cur = widget.parent();
    }
    false
}

/// Aplica un ESTADO de selección al Entry de renombrado (pedido real:
/// "que al presionar F2 se active el renombrar con el nombre seleccionado
/// (ya está), si se vuelve a presionar, se cambia la selección a solo la
/// extensión, si se vuelve a presionar se selecciona todo, y si se vuelve
/// a presionar vuelve al inicio"). Estados: 0 = solo el nombre (sin
/// extensión — el comportamiento que ya tenía la primera F2), 1 = solo la
/// extensión (el punto incluido), 2 = todo. Sin punto (o punto inicial,
/// tipo .bashrc) no hay extensión que seleccionar: los estados 0 y 1 caen
/// a selección completa.
pub(crate) fn rename_select(buffer: &gtk::TextBuffer, state: u8) {
    let text = buffer.text(&buffer.start_iter(), &buffer.end_iter(), false).to_string();
    let n = text.chars().count() as i32;
    let dot = text
        .char_indices()
        .rev()
        .find(|(i, c)| *c == '.' && *i > 0)
        .map(|(i, _)| i as i32);
    let (from, to) = match state {
        0 => (0, dot.unwrap_or(n)),
        1 => match dot {
            Some(d) => (d, n),
            None => (0, n),
        },
        _ => (0, n),
    };
    let mut a = buffer.start_iter();
    a.forward_chars(from);
    let mut b = buffer.start_iter();
    b.forward_chars(to);
    buffer.select_range(&a, &b);
}

/// Si hace falta confirmar antes de borrar esta selección. Real (afuera
/// de cualquier comprimido): solo si hay alguna carpeta CON CONTENIDO —
/// ver el pedido real citado en AppMsg::DeleteSelected. Adentro de un
/// comprimido: SIEMPRE — ahí `7z d` borra la entrada de una, sin
/// papelera de por medio (ni siquiera un archivo suelto tiene esa red de
/// seguridad), así que no vale aplicar el mismo criterio relajado.
/// rename_path, pero también sabe renombrar una entrada que está ADENTRO
/// de un comprimido (ver archive::rename_entry) — `path` puede ser una
/// ruta real o una ruta virtual "archivo.zip!/carpeta/nombre.ext",
/// `new_name` es SOLO el nombre nuevo (sin ruta), igual que ya esperaba
/// fs_ops::rename_path.
pub(crate) fn rename_path_maybe_virtual(path: String, new_name: String) -> Result<String, String> {
    match waypoint_core::archive::parse_virtual_path(&path) {
        Some((archive_path, internal)) => {
            let new_internal = match internal.rfind('/') {
                Some(i) => format!("{}/{new_name}", &internal[..i]),
                None => new_name,
            };
            waypoint_core::archive::rename_entry(&archive_path, &internal, &new_internal)?;
            Ok(format!("{archive_path}{}{new_internal}", waypoint_core::archive::VIRTUAL_SEP))
        }
        None => fs_ops::rename_path(path, new_name),
    }
}

/// ¿Esta carpeta/archivo es "mucho"? Recorre el árbol con tope: más de 50 archivos,
/// 1 GiB o un árbol enorme cuentan como mucho (ante la duda, preguntar).
pub(crate) fn is_big_delete(path: &std::path::Path) -> bool {
    const MAX_FILES: usize = 50;
    const MAX_BYTES: u64 = 1 << 30;
    const MAX_VISITED: usize = 5000;
    let (mut files, mut bytes, mut visited) = (0usize, 0u64, 0usize);
    let mut stack = vec![path.to_path_buf()];
    while let Some(p) = stack.pop() {
        let Ok(meta) = std::fs::symlink_metadata(&p) else { continue };
        if meta.is_dir() {
            let Ok(rd) = std::fs::read_dir(&p) else { continue };
            for e in rd.flatten() {
                visited += 1;
                if visited > MAX_VISITED {
                    return true;
                }
                stack.push(e.path());
            }
        } else {
            files += 1;
            bytes += meta.len();
            if files > MAX_FILES || bytes >= MAX_BYTES {
                return true;
            }
        }
    }
    false
}

/// Reglas de confirmación al eliminar (modo "smart", el predeterminado, parecido a
/// Windows con papelera): a la papelera se va sin preguntar mientras sea poco y
/// liviano (se recupera y además está Ctrl+Z); se pregunta si son 10 o más ítems, si
/// hay una carpeta con más de 50 archivos o la selección pasa 1 GiB, si el tipo está
/// en la lista del usuario, o siempre que no haya papelera de por medio.
pub(crate) fn needs_delete_confirmation(paths: &[String]) -> bool {
    let prefs = preferences::load();
    if paths.first().is_some_and(|p| waypoint_core::archive::parse_virtual_path(p).is_some()) {
        return prefs.confirm_delete_in_archives;
    }
    let listed_extension = paths.iter().any(|p| {
        let ext = std::path::Path::new(p).extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        !ext.is_empty() && prefs.confirm_delete_extensions.iter().any(|x| *x == ext)
    });
    if listed_extension {
        return true;
    }
    match prefs.confirm_delete_mode.as_str() {
        "never" => false,
        "always" => true,
        _ => paths.len() >= 10 || paths.iter().any(|p| is_big_delete(std::path::Path::new(p))),
    }
}

/// Filtros de la barra de resultados de búsqueda. Los tres índices son los de sus desplegables
/// (0 = sin filtro).
pub(crate) fn search_filters_match(e: &EntryMeta, ftype: u32, fsize: u32, fdate: u32, now_ms: i64) -> bool {
    let mime = e.mime.as_deref().unwrap_or("");
    let ext = e.extension.as_deref().map(str::to_lowercase).unwrap_or_default();
    let type_ok = match ftype {
        1 => e.is_dir,
        2 => !e.is_dir && mime.starts_with("image/"),
        3 => {
            !e.is_dir
                && (mime.starts_with("text/")
                    || mime == "application/pdf"
                    || mime.contains("officedocument")
                    || mime.contains("opendocument")
                    || mime.contains("msword")
                    || mime.contains("ms-excel")
                    || mime.contains("ms-powerpoint")
                    || matches!(ext.as_str(), "md" | "txt" | "doc" | "docx" | "odt" | "pdf" | "rtf" | "epub"))
        }
        4 => !e.is_dir && mime.starts_with("audio/"),
        5 => !e.is_dir && mime.starts_with("video/"),
        6 => !e.is_dir && waypoint_core::archive::is_archive_extension(&e.path),
        _ => true,
    };
    if !type_ok {
        return false;
    }
    let min_size: u64 = match fsize {
        1 => 1 << 20,
        2 => 100 << 20,
        3 => 1 << 30,
        _ => 0,
    };
    if min_size > 0 && (e.is_dir || e.size < min_size) {
        return false;
    }
    let max_age_days: i64 = match fdate {
        1 => 1,
        2 => 7,
        3 => 30,
        4 => 365,
        _ => 0,
    };
    max_age_days == 0 || e.modified >= now_ms - max_age_days * 86_400_000
}

/// Carpeta de `path` relativa a `base` ("sub/dir"), o None si está directamente en `base`.
pub(crate) fn relative_parent(base: &str, path: &str) -> Option<String> {
    let parent = std::path::Path::new(path).parent()?;
    let rel = parent.strip_prefix(base).ok()?;
    let rel = rel.to_string_lossy().to_string();
    (!rel.is_empty()).then_some(rel)
}

pub(crate) fn sort_field_name(f: SortField) -> &'static str {
    match f {
        SortField::Name => "name",
        SortField::Modified => "modified",
        SortField::Kind => "kind",
        SortField::Size => "size",
    }
}

pub(crate) fn sort_field_from_name(name: &str) -> SortField {
    match name {
        "modified" => SortField::Modified,
        "kind" => SortField::Kind,
        "size" => SortField::Size,
        _ => SortField::Name,
    }
}

pub(crate) fn name_and_parent(path: &str) -> Result<(String, String), String> {
    let p = std::path::Path::new(path);
    let name = p.file_name().ok_or("Ruta inválida")?.to_string_lossy().to_string();
    let parent = p.parent().ok_or("Ruta inválida")?.to_string_lossy().to_string();
    Ok((name, parent))
}

/// Revierte una `UndoAction` de verdad — función libre (no método de AppModel) porque corre en un
/// hilo de fondo (ver AppMsg::Undo), sin acceso a `self`. Devuelve la acción INVERSA: la que, al
/// revertirse a su vez, vuelve a aplicar lo que se acaba de revertir (así Rehacer es lo mismo que
/// Deshacer sobre la otra pila). Mismo criterio "mejor esfuerzo" que el resto de la app: si una
/// parte de un lote falla, se corta ahí.
pub(crate) fn perform_undo(action: UndoAction) -> Result<UndoAction, String> {
    match action {
        UndoAction::Rename { old_path, new_path } => {
            let name = std::path::Path::new(&old_path).file_name().ok_or("Ruta inválida")?.to_string_lossy().to_string();
            fs_ops::rename_path(new_path.clone(), name)?;
            Ok(UndoAction::Rename { old_path: new_path, new_path: old_path })
        }
        UndoAction::BatchRename(pairs) => {
            for (old_path, new_path) in &pairs {
                let name = std::path::Path::new(old_path).file_name().ok_or("Ruta inválida")?.to_string_lossy().to_string();
                fs_ops::rename_path(new_path.clone(), name)?;
            }
            Ok(UndoAction::BatchRename(pairs.into_iter().map(|(o, n)| (n, o)).collect()))
        }
        UndoAction::Move(pairs) => {
            // Una a una (cada ítem puede volver a una carpeta distinta y puede haberse
            // auto-renombrado al volver); así se sabe dónde quedó cada uno para rehacer.
            let mut inverse = Vec::new();
            for (original, moved_to) in pairs {
                let parent = std::path::Path::new(&original).parent().ok_or("Ruta inválida")?.to_string_lossy().to_string();
                let done = fs_ops::move_paths(vec![moved_to.clone()], parent, fs_ops::ConflictMode::AutoRename)?;
                let back = done.into_iter().next().map(|(_, to)| to).unwrap_or(original);
                inverse.push((moved_to, back));
            }
            Ok(UndoAction::Move(inverse))
        }
        UndoAction::Delete(items) => {
            let mut restored = Vec::new();
            for (name, parent) in items {
                let _ = fs_ops::restore_trash_item(name.clone(), parent.clone())?;
                restored.push(std::path::Path::new(&parent).join(&name).to_string_lossy().to_string());
            }
            Ok(UndoAction::Copy(restored))
        }
        UndoAction::Create { path } => {
            fs_ops::delete_to_trash(vec![path.clone()])?;
            Ok(UndoAction::Delete(vec![name_and_parent(&path)?]))
        }
        UndoAction::Copy(copies) => {
            fs_ops::delete_to_trash(copies.clone())?;
            let items: Result<Vec<_>, String> = copies.iter().map(|c| name_and_parent(c)).collect();
            Ok(UndoAction::Delete(items?))
        }
    }
}


/// Que la app no herede el CSS de usuario de GTK (`~/.config/gtk-4.0/gtk.css`).
///
/// Temas y shells de escritorio (Darkly, Caelestia, kde-gtk-config...) escriben ahi hojas de
/// estilo enormes que GTK carga en TODAS las apps con prioridad de usuario y pisan botones,
/// listas, deslizadores, colores de seleccion y espaciados. GTK lee ese archivo una sola vez, al
/// crear sus ajustes, desde `g_get_user_config_dir()`. Entonces, antes de iniciar GTK, se apunta
/// `XDG_CONFIG_HOME` a una carpeta propia que es un espejo por enlaces simbolicos de la real
/// (todo se sigue viendo igual) salvo `gtk-4.0/gtk.css` y los CSS que este importa. Apenas GTK
/// leyo sus ajustes se devuelve la variable de entorno original, para que los programas que
/// lance la app (xdg-mime, otras apps) no vean la carpeta espejo.
/// Para volver al comportamiento anterior: `WAYPOINT_USER_CSS=1`.
pub(crate) fn isolate_gtk_user_css() -> Option<std::ffi::OsString> {
    use std::os::unix::fs::symlink;
    use std::path::{Path, PathBuf};
    if std::env::var_os("WAYPOINT_USER_CSS").is_some() {
        return None;
    }
    let home = PathBuf::from(std::env::var_os("HOME")?);
    let real = std::env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()).map(PathBuf::from).unwrap_or_else(|| home.join(".config"));
    let cache = std::env::var_os("XDG_CACHE_HOME").filter(|v| !v.is_empty()).map(PathBuf::from).unwrap_or_else(|| home.join(".cache"));
    let fake = cache.join("waypoint-explorer").join("gtk-config");
    // Entradas de gtk-4.0 que NO se reflejan: el CSS de usuario y lo que ese CSS importa.
    let blocked = |name: &str| name.ends_with(".css") || name.contains("darkly");
    let mirror = |from: &Path, to: &Path, skip: &dyn Fn(&str) -> bool| -> std::io::Result<()> {
        std::fs::create_dir_all(to)?;
        let mut wanted: Vec<std::ffi::OsString> = Vec::new();
        for e in std::fs::read_dir(from)?.flatten() {
            let name = e.file_name();
            if skip(&name.to_string_lossy()) {
                continue;
            }
            let link = to.join(&name);
            let target = e.path();
            if std::fs::read_link(&link).ok().as_deref() != Some(target.as_path()) {
                let _ = std::fs::remove_file(&link);
                symlink(&target, &link)?;
            }
            wanted.push(name);
        }
        // Enlaces viejos de cosas que ya no existen.
        for e in std::fs::read_dir(to)?.flatten() {
            if !wanted.contains(&e.file_name()) && e.file_type().map(|t| t.is_symlink()).unwrap_or(false) {
                let _ = std::fs::remove_file(e.path());
            }
        }
        Ok(())
    };
    let ok = mirror(&real, &fake, &|n| n == "gtk-4.0").is_ok() && mirror(&real.join("gtk-4.0"), &fake.join("gtk-4.0"), &blocked).is_ok();
    if !ok {
        return None;
    }
    let previous = std::env::var_os("XDG_CONFIG_HOME").unwrap_or_default();
    std::env::set_var("XDG_CONFIG_HOME", &fake);
    Some(previous)
}

/// Deshace `isolate_gtk_user_css` una vez que GTK ya leyo sus ajustes.
pub(crate) fn restore_config_home(previous: Option<std::ffi::OsString>) {
    if let Some(prev) = previous {
        if prev.is_empty() {
            std::env::remove_var("XDG_CONFIG_HOME");
        } else {
            std::env::set_var("XDG_CONFIG_HOME", prev);
        }
    }
}


fn menu_button(label: &str, icon: &str) -> gtk::Button {
    let inner = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    inner.append(&gtk::Image::from_icon_name(icon));
    let lbl = gtk::Label::new(Some(label));
    lbl.set_halign(gtk::Align::Start);
    lbl.set_hexpand(true);
    inner.append(&lbl);
    let btn = gtk::Button::new();
    btn.set_child(Some(&inner));
    btn.add_css_class("flat");
    btn.set_halign(gtk::Align::Fill);
    btn
}

/// Contenido del menú "Nuevo" (carpeta, tipos de archivo y "Desde plantilla"): lo comparten el
/// botón "+ Nuevo" de la barra y el submenú "Nuevo" del clic derecho en vacío, para que no
/// vuelvan a diferir. `close` cierra el menú completo (de adentro hacia afuera).
pub(crate) fn new_items_menu(into: &gtk::Box, sender: &ComponentSender<AppModel>, close: Rc<dyn Fn()>) {
    let items: [(&str, &str, AppMsg); 7] = [
        ("Carpeta", "folder-new", AppMsg::NewFolder),
        ("Documento de texto", "text-x-generic", AppMsg::NewFile),
        ("Documento Markdown", "text-markdown", AppMsg::NewFileWithName("Documento nuevo.md")),
        ("Página web (HTML)", "text-html", AppMsg::NewFileWithName("Página nueva.html")),
        ("Datos JSON", "application-json", AppMsg::NewFileWithName("Datos nuevos.json")),
        ("Script de shell", "text-x-script", AppMsg::NewFileWithName("Script nuevo.sh")),
        ("Script de Python", "text-x-python", AppMsg::NewFileWithName("Script nuevo.py")),
    ];
    for (label, icon, msg) in items {
        let btn = menu_button(crate::i18n::tr(label), icon);
        let (s, close) = (sender.clone(), close.clone());
        btn.connect_clicked(move |_| {
            close();
            s.input(msg.clone());
        });
        into.append(&btn);
    }
    into.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
    // "Desde plantilla ▸": submenú que se vuelve a llenar cada vez que se abre (las plantillas cambian).
    let tmpl_btn = menu_button(crate::i18n::tr("Desde plantilla"), "document-new");
    tmpl_btn.child().unwrap().downcast::<gtk::Box>().unwrap().append(&gtk::Image::from_icon_name("pan-end-symbolic"));
    into.append(&tmpl_btn);
    let tmpl_submenu = gtk::Popover::new();
    pin_popover(&tmpl_submenu, &tmpl_btn);
    tmpl_submenu.set_position(gtk::PositionType::Right);
    let tmpl_box = gtk::Box::new(gtk::Orientation::Vertical, 2);
    tmpl_box.set_margin_all(4);
    tmpl_submenu.set_child(Some(&tmpl_box));
    {
        let (tmpl_box, s) = (tmpl_box.clone(), sender.clone());
        tmpl_submenu.connect_show(move |_| {
            while let Some(c) = tmpl_box.first_child() {
                tmpl_box.remove(&c);
            }
            let dir = waypoint_core::user_dirs::get_or_create_templates_dir();
            let items: Vec<_> = fs_ops::list_dir(dir).map(|v| v.into_iter().filter(|e| !e.is_dir).collect()).unwrap_or_default();
            if items.is_empty() {
                let lbl = gtk::Label::new(Some(crate::i18n::tr("Todavía no hay plantillas. Agregá una desde Propiedades de cualquier archivo.")));
                lbl.add_css_class("dim-label");
                lbl.set_wrap(true);
                lbl.set_max_width_chars(28);
                lbl.set_margin_all(8);
                tmpl_box.append(&lbl);
                return;
            }
            for item in items {
                let btn = gtk::Button::builder().build();
                let inner = gtk::Box::new(gtk::Orientation::Horizontal, 8);
                let (ctype, _) = gtk::gio::content_type_guess(Some(&item.name), &[]);
                inner.append(&gtk::Image::from_gicon(&gtk::gio::content_type_get_icon(&ctype)));
                let lbl = gtk::Label::new(Some(&item.name));
                lbl.set_halign(gtk::Align::Start);
                lbl.set_hexpand(true);
                inner.append(&lbl);
                btn.set_child(Some(&inner));
                btn.add_css_class("flat");
                let (s, tp, name, close) = (s.clone(), item.path.clone(), item.name.clone(), close.clone());
                btn.connect_clicked(move |_| {
                    close();
                    s.input(AppMsg::PerformNewFromTemplate(tp.clone(), name.clone()));
                });
                tmpl_box.append(&btn);
            }
        });
    }
    wire_hover_open_submenu(&tmpl_btn, &tmpl_submenu);
}

/// Pone `content` como menú del popover dentro de un área con desplazamiento cuyo alto máximo
/// sigue el de la ventana: con ventanas bajas un menú largo ya no queda cortado abajo.
pub fn set_scrollable_menu(pop: &gtk::Popover, content: &impl IsA<gtk::Widget>) {
    let sw = gtk::ScrolledWindow::new();
    sw.set_hscrollbar_policy(gtk::PolicyType::Never);
    sw.set_propagate_natural_height(true);
    sw.set_propagate_natural_width(true);
    sw.set_child(Some(content));
    let sw2 = sw.clone();
    pop.connect_show(move |p| {
        let Some(win) = p.root().and_then(|r| r.downcast::<gtk::Window>().ok()) else { return };
        // Lugar libre arriba y abajo del punto donde se abrió: el menú va del lado con más
        // espacio y, si aun así no cabe, se desplaza.
        let (below, above) = match (p.parent(), p.pointing_to()) {
            (Some(parent), (true, rect)) => {
                let y = parent.compute_point(&win, &gtk::graphene::Point::new(rect.x() as f32, rect.y() as f32)).map(|pt| pt.y() as i32).unwrap_or(0);
                (win.height() - y - rect.height() - 24, y - 24)
            }
            _ => (win.height() - 80, win.height() - 80),
        };
        if below >= above {
            p.set_position(gtk::PositionType::Bottom);
            sw2.set_max_content_height(below.max(160));
        } else {
            p.set_position(gtk::PositionType::Top);
            sw2.set_max_content_height(above.max(160));
        }
    });
    pop.set_child(Some(&sw));
}

/// Saca el " (os error 13)" que Rust agrega a los errores del sistema: no le dice nada al usuario.
pub fn friendly_error(msg: &str) -> String {
    let mut out = msg.to_string();
    while let Some(i) = out.find(" (os error ") {
        match out[i..].find(')') {
            Some(j) => out.replace_range(i..i + j + 1, ""),
            None => break,
        }
    }
    out
}

/// Nombre corto de una ubicación para títulos (pestañas, ventana): la última carpeta, o el
/// nombre del comprimido cuando se está en su raíz (la ruta interna termina en "!").
pub fn path_title(path: &str) -> String {
    let p = path.trim_end_matches('/').trim_end_matches('!');
    std::path::Path::new(p).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| path.to_string())
}

/// Cuelga un popover de un widget que se rearma (migas, pestañas, filas del panel) y lo suelta
/// cuando ese widget desaparece; sin eso GTK avisa que quedó con hijos y el menú no se libera.
pub(crate) fn pin_popover(popover: &gtk::Popover, parent: &impl IsA<gtk::Widget>) {
    use gtk::prelude::*;
    popover.set_parent(parent);
    let popover = popover.clone();
    parent.connect_destroy(move |_| {
        popover.set_child(gtk::Widget::NONE);
        popover.unparent();
    });
}
