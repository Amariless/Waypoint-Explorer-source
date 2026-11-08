use super::*;

/// Carpetas de sistema en "/" que la vista simple esconde.
pub(crate) const SYSTEM_ROOT_DIRS: &[&str] = &[
    "bin", "boot", "dev", "etc", "lib", "lib32", "lib64", "libx32", "lost+found", "proc", "root", "run", "sbin", "srv", "sys", "usr", "var", "sysroot", "efi",
];

pub(crate) fn wire_hover_open_submenu(trigger: &impl IsA<gtk::Widget>, submenu: &gtk::Popover) {
    const HOVER_OPEN_DELAY_MS: u64 = 350;
    let hover = gtk::EventControllerMotion::new();
    let hover_gen: Rc<Cell<u32>> = Rc::new(Cell::new(0));
    {
        let submenu = submenu.clone();
        let hover_gen = hover_gen.clone();
        hover.connect_enter(move |_, _, _| {
            let my_gen = hover_gen.get().wrapping_add(1);
            hover_gen.set(my_gen);
            let submenu = submenu.clone();
            let hover_gen = hover_gen.clone();
            gtk::glib::timeout_add_local_once(std::time::Duration::from_millis(HOVER_OPEN_DELAY_MS), move || {
                if hover_gen.get() == my_gen {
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
