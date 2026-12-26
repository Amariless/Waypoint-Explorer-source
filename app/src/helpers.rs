use super::*;

/// Marca la ventana con `kbd-nav` mientras se maneja con el teclado y la quita con cualquier clic.
/// GTK deja `:focus-visible` prendido después de un clic en algunos botones, así que el anillo de
/// foco del CSS cuelga de esta clase y no del seudoestado.
pub(crate) fn track_keyboard_focus(window: &gtk::Window) {
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    let w = window.downgrade();
    keys.connect_key_pressed(move |_, key, _, _| {
        use gtk::gdk::Key;
        // Solo las teclas que mueven el foco encienden el anillo: con Escape o un atajo quedaba
        // un recuadro pegado sobre lo que GTK dejara enfocado.
        let moves_focus = matches!(
            key,
            Key::Tab | Key::ISO_Left_Tab | Key::Up | Key::Down | Key::Left | Key::Right | Key::Home | Key::End | Key::Page_Up | Key::Page_Down | Key::F6 | Key::F10 | Key::Menu
        );
        if moves_focus {
            if let Some(w) = w.upgrade() {
                w.add_css_class("kbd-nav");
            }
        }
        gtk::glib::Propagation::Proceed
    });
    window.add_controller(keys);
    let clicks = gtk::GestureClick::new();
    clicks.set_button(0);
    clicks.set_propagation_phase(gtk::PropagationPhase::Capture);
    let w = window.downgrade();
    clicks.connect_pressed(move |g, _, _, _| {
        if let Some(w) = w.upgrade() {
            w.remove_css_class("kbd-nav");
        }
        g.set_state(gtk::EventSequenceState::None);
    });
    window.add_controller(clicks);
}

/// Falso si el usuario pidió menos animación (ajuste de accesibilidad de la app o animaciones
/// apagadas en el sistema). Lo de CSS, Revealer y Stack GTK ya lo respeta solo; las animaciones
/// hechas a mano por cuadros tienen que mirarlo ellas.
pub(crate) fn animations_on() -> bool {
    gtk::Settings::default().is_none_or(|s| s.is_gtk_enable_animations())
}

/// El globito de un botón de menú se quedaba encima del menú recién abierto y tapaba la primera
/// opción: mientras el menú está a la vista, el botón no muestra globito.
pub(crate) fn quiet_while_open(button: &gtk::MenuButton) {
    fn hook(button: &gtk::MenuButton) {
        let Some(popover) = button.popover() else { return };
        let weak = button.downgrade();
        popover.connect_show(move |_| {
            if let Some(b) = weak.upgrade() {
                b.set_has_tooltip(false);
            }
        });
        let weak = button.downgrade();
        popover.connect_closed(move |_| {
            if let Some(b) = weak.upgrade() {
                b.set_has_tooltip(b.tooltip_text().is_some());
            }
        });
    }
    hook(button);
    button.connect_popover_notify(hook);
}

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

/// Convierte `btn` en una entrada de menú con submenú al costado (flechita incluida). Devuelve
/// el popover y la caja donde van sus opciones.
pub(crate) fn submenu_item(btn: &gtk::Button) -> (gtk::Popover, gtk::Box) {
    if let Some(inner) = btn.child().and_downcast::<gtk::Box>() {
        inner.append(&gtk::Image::from_icon_name("pan-end-symbolic"));
    }
    let pop = gtk::Popover::new();
    pin_popover(&pop, btn);
    pop.set_position(gtk::PositionType::Right);
    let items = gtk::Box::new(gtk::Orientation::Vertical, 2);
    items.set_margin_all(4);
    items.add_css_class("context-menu");
    pop.set_child(Some(&items));
    wire_hover_open_submenu(btn, &pop);
    (pop, items)
}

/// Abre un submenú cerrando antes los demás que no contienen a su disparador: abrir uno mientras
/// otro hermano sigue abierto deja al nuevo popup con un padre que no es el de más arriba (error
/// de protocolo y la app queda congelada).
fn open_submenu(trigger: &gtk::Widget, submenu: &gtk::Popover) {
    // Si justo se estaba desvaneciendo, se recupera.
    submenu.remove_css_class("fading");
    submenu.set_opacity(1.0);
    let others: Vec<gtk::Popover> = HOVER_SUBMENUS.with(|l| {
        let mut l = l.borrow_mut();
        l.retain(|w| w.upgrade().is_some());
        l.iter().filter_map(|w| w.upgrade()).collect()
    });
    if let Some(other) = others.iter().find(|o| *o != submenu && o.is_visible() && !trigger.is_ancestor(*o)) {
        // El nuevo se abre recién cuando el hermano terminó de cerrarse.
        let (trigger, submenu) = (trigger.downgrade(), submenu.downgrade());
        fade_popdown(other, move || {
            if let (Some(trigger), Some(submenu)) = (trigger.upgrade(), submenu.upgrade()) {
                open_submenu(&trigger, &submenu);
            }
        });
        return;
    }
    if !submenu.is_visible() && trigger.is_mapped() {
        submenu.popup();
    }
}

/// Cierra un submenú con un desvanecido corto. El compositor anima el cierre de cualquier
/// ventanita (y lento): al llegarle ya transparente, esa animación no se ve.
fn fade_popdown(pop: &gtk::Popover, then: impl FnOnce() + 'static) {
    const FADE_MS: f64 = 60.0;
    if !animations_on() {
        popdown_tree(pop);
        then();
        return;
    }
    pop.add_css_class("fading");
    let start = std::time::Instant::now();
    let then: RefCell<Option<Box<dyn FnOnce()>>> = RefCell::new(Some(Box::new(then)));
    let transparent_frames = Cell::new(0u32);
    pop.add_tick_callback(move |pop, _| {
        let finish = || {
            if let Some(then) = then.borrow_mut().take() {
                then();
            }
            gtk::glib::ControlFlow::Break
        };
        if !pop.is_visible() {
            return finish();
        }
        if !pop.has_css_class("fading") {
            return gtk::glib::ControlFlow::Break;
        }
        let left = 1.0 - start.elapsed().as_secs_f64() * 1000.0 / FADE_MS;
        pop.set_opacity(left.max(0.0));
        if left > 0.0 {
            return gtk::glib::ControlFlow::Continue;
        }
        // Un cuadro más, para que el transparente llegue a dibujarse antes de cerrar.
        transparent_frames.set(transparent_frames.get() + 1);
        if transparent_frames.get() < 2 {
            return gtk::glib::ControlFlow::Continue;
        }
        popdown_tree(pop);
        finish()
    });
}

/// El puntero está sobre otra opción del mismo menú que `trigger` (no sobre él).
fn pointer_on_sibling(trigger: &gtk::Widget) -> bool {
    fn walk(w: &gtk::Widget, trigger: &gtk::Widget) -> bool {
        if w == trigger || w.is::<gtk::Popover>() {
            return false;
        }
        if (w.is::<gtk::Button>() || w.is::<gtk::CheckButton>()) && w.state_flags().contains(gtk::StateFlags::PRELIGHT) {
            return true;
        }
        let mut c = w.first_child();
        while let Some(child) = c {
            if walk(&child, trigger) {
                return true;
            }
            c = child.next_sibling();
        }
        false
    }
    // La raíz del menú: el contenido del popover donde está el disparador.
    trigger.ancestor(gtk::Popover::static_type()).and_downcast::<gtk::Popover>().and_then(|p| p.child()).is_some_and(|root| walk(&root, trigger))
}

pub(crate) fn wire_hover_open_submenu(trigger: &impl IsA<gtk::Widget>, submenu: &gtk::Popover) {
    const HOVER_OPEN_DELAY_MS: u64 = 350;
    // Margen para cruzar en diagonal hacia el submenú sin que se cierre.
    const CLOSE_TICK_MS: u64 = 40;
    const CLOSE_AFTER_TICKS: u32 = 5;
    HOVER_SUBMENUS.with(|l| l.borrow_mut().push(submenu.downgrade()));
    let trigger = trigger.clone().upcast::<gtk::Widget>();
    // Mientras está abierto: si el puntero se queda en otra opción del menú, se cierra.
    {
        let trigger = trigger.downgrade();
        let watching = Rc::new(Cell::new(0u32));
        submenu.connect_show(move |submenu| {
            submenu.remove_css_class("fading");
            submenu.set_opacity(1.0);
            // El botón queda resaltado mientras su submenú está abierto.
            if let Some(trigger) = trigger.upgrade() {
                trigger.add_css_class("submenu-open");
            }
            let generation = watching.get().wrapping_add(1);
            watching.set(generation);
            let (submenu, trigger, watching) = (submenu.downgrade(), trigger.clone(), watching.clone());
            let ticks = Cell::new(0u32);
            gtk::glib::timeout_add_local(std::time::Duration::from_millis(CLOSE_TICK_MS), move || {
                let (Some(submenu), Some(trigger)) = (submenu.upgrade(), trigger.upgrade()) else { return gtk::glib::ControlFlow::Break };
                if watching.get() != generation || !submenu.is_visible() {
                    return gtk::glib::ControlFlow::Break;
                }
                ticks.set(if pointer_on_sibling(&trigger) { ticks.get() + 1 } else { 0 });
                if ticks.get() >= CLOSE_AFTER_TICKS {
                    fade_popdown(&submenu, || {});
                    return gtk::glib::ControlFlow::Break;
                }
                gtk::glib::ControlFlow::Continue
            });
        });
    }
    {
        let trigger = trigger.downgrade();
        submenu.connect_hide(move |submenu| {
            submenu.remove_css_class("fading");
            if let Some(trigger) = trigger.upgrade() {
                trigger.remove_css_class("submenu-open");
            }
        });
    }
    // Un clic también lo abre, sin esperar.
    if let Some(button) = trigger.downcast_ref::<gtk::Button>() {
        let submenu = submenu.downgrade();
        button.connect_clicked(move |b| {
            if let Some(submenu) = submenu.upgrade() {
                open_submenu(b.upcast_ref(), &submenu);
            }
        });
    }
    let hover = gtk::EventControllerMotion::new();
    let hover_gen: Rc<Cell<u32>> = Rc::new(Cell::new(0));
    {
        let submenu = submenu.downgrade();
        let hover_gen = hover_gen.clone();
        let trigger = trigger.downgrade();
        hover.connect_enter(move |_, _, _| {
            let my_gen = hover_gen.get().wrapping_add(1);
            hover_gen.set(my_gen);
            let (submenu, hover_gen, trigger) = (submenu.clone(), hover_gen.clone(), trigger.clone());
            gtk::glib::timeout_add_local_once(std::time::Duration::from_millis(HOVER_OPEN_DELAY_MS), move || {
                if hover_gen.get() != my_gen {
                    return;
                }
                if let (Some(submenu), Some(trigger)) = (submenu.upgrade(), trigger.upgrade()) {
                    open_submenu(&trigger, &submenu);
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

/// Caracteres que no pueden quedar en un nombre escrito a mano (saltos de línea, tabulaciones).
pub(crate) fn breaks_file_name(c: char) -> bool {
    c.is_control() || matches!(c, '\u{2028}' | '\u{2029}')
}

/// Texto pegado en el editor de nombre, en una sola línea: sin saltos en las puntas y con un
/// espacio donde los había en el medio.
pub(crate) fn clean_pasted_name(text: &str) -> String {
    text.split(breaks_file_name).filter(|part| !part.is_empty()).collect::<Vec<_>>().join(" ")
}

/// Nombre de partida de un comprimido: el de lo único elegido (sin la extensión si es un
/// archivo) o "Comprimido".
pub(crate) fn compress_base_name(paths: &[String]) -> String {
    if let [one] = paths {
        let path = std::path::Path::new(one);
        if let Some(name) = path.file_name() {
            return fs_ops::split_name(&name.to_string_lossy(), path.is_dir()).0;
        }
    }
    "Comprimido".to_string()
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
pub(crate) fn rename_select(buffer: &gtk::TextBuffer, state: u8, is_dir: bool) {
    // Una carpeta no tiene extensión: siempre se selecciona el nombre entero.
    if is_dir {
        buffer.select_range(&buffer.start_iter(), &buffer.end_iter());
        return;
    }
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

/// Si la carpeta (o el comprimido) que se ve ya no existe, la de más arriba que sí. None si sigue
/// ahí, o si la ruta es de las virtuales (etiquetas, búsquedas, papelera).
pub(crate) fn surviving_folder(path: &str) -> Option<String> {
    let real = waypoint_core::archive::parse_virtual_path(path).map_or_else(|| path.to_string(), |(archive, _)| archive);
    let real = std::path::Path::new(&real);
    let gone = |p: &std::path::Path| matches!(std::fs::metadata(p), Err(e) if e.kind() == std::io::ErrorKind::NotFound);
    if !real.is_absolute() || !gone(real) {
        return None;
    }
    real.ancestors().skip(1).find(|p| !gone(p)).map(|p| p.to_string_lossy().to_string())
}

/// Pestañas que se pueden volver a abrir: carpetas, la Papelera, una etiqueta o dentro de un
/// comprimido que sigue ahí.
pub(crate) fn restorable_tab(path: &str) -> bool {
    path == "Papelera" || path.starts_with("etiqueta:") || std::path::Path::new(path).is_dir() || waypoint_core::archive::parse_virtual_path(path).is_some()
}

/// `surviving_folder` en otro hilo (en un disco de red caído puede tardar mucho, y esto se
/// repite cada pocos segundos). `gone(la que era, la que sigue)` solo si desapareció; mientras
/// haya una comprobación sin terminar no se lanza otra.
pub(crate) fn check_gone(path: &str, busy: &std::sync::Arc<std::sync::atomic::AtomicBool>, gone: impl FnOnce(String, String) + Send + 'static) {
    use std::sync::atomic::Ordering::SeqCst;
    if busy.swap(true, SeqCst) {
        return;
    }
    let (path, busy) = (path.to_string(), busy.clone());
    std::thread::spawn(move || {
        let up = surviving_folder(&path);
        busy.store(false, SeqCst);
        if let Some(up) = up {
            gone(path, up);
        }
    });
}

/// Reglas de confirmación al eliminar. De fábrica no se pregunta ("never"); "smart" es parecido a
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
        if std::path::Path::new(p).is_dir() {
            return false;
        }
        let ext = std::path::Path::new(p).extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        !ext.is_empty() && prefs.confirm_delete_extensions.contains(&ext)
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

/// Lo que pasó al deshacer (o rehacer).
#[derive(Debug, Clone)]
pub(crate) struct UndoReport {
    /// La acción INVERSA de lo que se revirtió: revertirla vuelve a aplicarlo (así Rehacer es lo
    /// mismo que Deshacer sobre la otra pila).
    pub done: UndoAction,
    /// Lo que no se pudo revertir: vuelve a la pila para intentarlo cuando se quite el estorbo.
    pub left: Option<UndoAction>,
    pub error: Option<String>,
}

/// Aplica `step` a cada elemento sin cortar en el primer fallo: devuelve lo hecho, lo que quedó y
/// el primer error.
fn each<T, R>(items: Vec<T>, mut step: impl FnMut(&T) -> Result<R, String>) -> (Vec<R>, Vec<T>, Option<String>) {
    let (mut done, mut left, mut error) = (Vec::new(), Vec::new(), None);
    for item in items {
        match step(&item) {
            Ok(r) => done.push(r),
            Err(e) => {
                error.get_or_insert(e);
                left.push(item);
            }
        }
    }
    (done, left, error)
}

fn report<T>(done: Vec<T>, left: Vec<T>, error: Option<String>, inverse: impl FnOnce(Vec<T>) -> UndoAction, again: impl FnOnce(Vec<T>) -> UndoAction) -> UndoReport {
    UndoReport {
        done: if done.is_empty() { UndoAction::Nothing } else { inverse(done) },
        left: (!left.is_empty()).then(|| again(left)),
        error,
    }
}

/// Manda a la papelera lo que todavía esté; devuelve con qué devolverlo.
fn trash_back(paths: Vec<String>) -> UndoReport {
    let present: Vec<String> = paths.into_iter().filter(|p| std::fs::symlink_metadata(p).is_ok()).collect();
    let (done, left, error) = each(present, |p| {
        fs_ops::delete_to_trash(vec![p.clone()])?;
        name_and_parent(p)
    });
    UndoReport {
        done: if done.is_empty() { UndoAction::Nothing } else { UndoAction::Delete(done) },
        left: (!left.is_empty()).then_some(UndoAction::Copy(left)),
        error,
    }
}

/// Revierte una `UndoAction` de verdad — función libre (no método de AppModel) porque corre en un
/// hilo de fondo (ver AppMsg::Undo), sin acceso a `self`.
pub(crate) fn perform_undo(action: UndoAction) -> UndoReport {
    match action {
        UndoAction::Nothing => UndoReport { done: UndoAction::Nothing, left: None, error: None },
        UndoAction::Replace { made, replaced } => {
            let made = perform_undo(*made);
            let (_, left, error) = each(replaced, |id| fs_ops::restore_trash_entry(id));
            // No se puede rehacer (habría que volver a copiar lo de antes).
            UndoReport { done: UndoAction::Nothing, left: None, error: made.error.or(error.filter(|_| !left.is_empty())) }
        }
        UndoAction::Rename { old_path, new_path } => {
            let renamed = fs_ops::move_back(&new_path, &old_path);
            match renamed {
                Ok(back) => UndoReport { done: UndoAction::Rename { old_path: new_path, new_path: back }, left: None, error: None },
                Err(e) => UndoReport { done: UndoAction::Nothing, left: Some(UndoAction::Rename { old_path, new_path }), error: Some(e) },
            }
        }
        UndoAction::BatchRename(pairs) => {
            // Todos a la vez: uno por uno, una numeración corrida chocaba consigo misma.
            let back: Vec<_> = pairs.iter().map(|(o, n)| (std::path::PathBuf::from(n), std::path::PathBuf::from(o))).collect();
            match fs_ops::rename_pairs(&back) {
                Ok(()) => UndoReport { done: UndoAction::BatchRename(pairs.into_iter().map(|(o, n)| (n, o)).collect()), left: None, error: None },
                Err(e) => UndoReport { done: UndoAction::Nothing, left: Some(UndoAction::BatchRename(pairs)), error: Some(e) },
            }
        }
        UndoAction::Move(pairs) => {
            // Cada ítem puede volver a una carpeta distinta y numerarse si el nombre se ocupó; se
            // anota dónde quedó cada uno para rehacer.
            let (done, left, error) = each(pairs, |(original, moved_to)| fs_ops::move_back(moved_to, original).map(|back| (moved_to.clone(), back)));
            report(done, left, error, UndoAction::Move, UndoAction::Move)
        }
        UndoAction::Delete(items) => {
            let (done, left, error) = each(items, |(name, parent)| {
                fs_ops::restore_trash_item(name.clone(), parent.clone())?;
                Ok(std::path::Path::new(parent).join(name).to_string_lossy().to_string())
            });
            UndoReport {
                done: if done.is_empty() { UndoAction::Nothing } else { UndoAction::Copy(done) },
                left: (!left.is_empty()).then_some(UndoAction::Delete(left)),
                error,
            }
        }
        UndoAction::Create { path } => trash_back(vec![path]),
        UndoAction::Copy(copies) => trash_back(copies),
        UndoAction::Gather { dir, pairs } => {
            let (sources, left, error) = each(pairs, |(original, moved_to)| fs_ops::move_back(moved_to, original));
            // Solo se quita si quedó vacía: lo que se haya agregado después no se toca.
            let _ = std::fs::remove_dir(&dir);
            UndoReport {
                left: (!left.is_empty()).then(|| UndoAction::Gather { dir: dir.clone(), pairs: left }),
                done: if sources.is_empty() { UndoAction::Nothing } else { UndoAction::Regather { dir, sources } },
                error,
            }
        }
        UndoAction::Regather { dir, sources } => {
            if let Err(e) = std::fs::create_dir_all(&dir) {
                return UndoReport { done: UndoAction::Nothing, error: Some(e.to_string()), left: Some(UndoAction::Regather { dir, sources }) };
            }
            let (pairs, left, error) = each(sources, |source| {
                fs_ops::move_paths(vec![source.clone()], dir.clone(), fs_ops::ConflictMode::AutoRename)?.pop().ok_or_else(|| "No había nada que mover".to_string())
            });
            UndoReport {
                left: (!left.is_empty()).then(|| UndoAction::Regather { dir: dir.clone(), sources: left }),
                done: if pairs.is_empty() { UndoAction::Nothing } else { UndoAction::Gather { dir, pairs } },
                error,
            }
        }
    }
}


/// Sin GPU (o con el dibujo por software forzado) GTK usa OpenGL emulado por la CPU (llvmpipe): eso
/// cuesta ~110 MB de RAM extra y casi el doble de tiempo de arranque. Medido en el banco del
/// portatil lento: 200 MB con el renderizador de OpenGL, 89 MB con `cairo`, y el contenido
/// estable aparece a los 1,8 s en vez de a los 3,2 s. Con GPU de verdad no se toca nada.
/// Quien ya fijo `GSK_RENDERER` en su entorno manda sobre esto.
pub(crate) fn choose_renderer() {
    if std::env::var_os("GSK_RENDERER").is_some() {
        return;
    }
    let forced = |name: &str, values: &[&str]| std::env::var(name).is_ok_and(|v| values.contains(&v.as_str()));
    let software = std::env::var("LIBGL_ALWAYS_SOFTWARE").is_ok_and(|v| !v.is_empty() && v != "0")
        || forced("GALLIUM_DRIVER", &["llvmpipe", "softpipe", "swrast"])
        || !has_render_node();
    if software {
        // Al principio de main(), antes de crear hilos: GTK lo lee recien al abrir la primera ventana.
        std::env::set_var("GSK_RENDERER", "cairo");
    }
}

/// ¿Hay un dispositivo de render de GPU (`/dev/dri/renderD*`)? Sin el no hay aceleracion posible.
fn has_render_node() -> bool {
    std::fs::read_dir("/dev/dri").is_ok_and(|d| d.flatten().any(|e| e.file_name().to_string_lossy().starts_with("renderD")))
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
    into.append(&tmpl_btn);
    let (tmpl_submenu, tmpl_box) = submenu_item(&tmpl_btn);
    {
        let (tmpl_box, s) = (tmpl_box.clone(), sender.clone());
        tmpl_submenu.connect_show(move |_| {
            while let Some(c) = tmpl_box.first_child() {
                tmpl_box.remove(&c);
            }
            let dir = waypoint_core::user_dirs::get_or_create_templates_dir();
            let items: Vec<_> = fs_ops::list_dir(dir).map(|v| v.into_iter().filter(|e| !e.is_dir).collect()).unwrap_or_default();
            if items.is_empty() {
                let lbl = gtk::Label::new(Some(crate::i18n::tr("Todavía no hay plantillas. Agrega una desde Propiedades de cualquier archivo.")));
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
                let ctype = crate::entry_row::type_by_name(&item.name);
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
}

/// Corre `check` después de cada cuadro que dibuja la ventana de `widget`, para enterarse de
/// cambios de tamaño. A diferencia de `add_tick_callback`, no pide cuadros: con la ventana quieta
/// no se despierta nunca (con aquello el reloj de dibujo corría 60 veces por segundo sin parar).
pub fn after_each_frame(widget: &impl IsA<gtk::Widget>, check: impl Fn(&gtk::Widget) + 'static) {
    let check = std::rc::Rc::new(check);
    let hooked: std::rc::Rc<RefCell<Option<(gtk::gdk::FrameClock, gtk::glib::SignalHandlerId)>>> = Default::default();
    let hook = {
        let hooked = hooked.clone();
        move |w: &gtk::Widget| {
            let Some(clock) = w.frame_clock() else { return };
            let (weak, check) = (w.downgrade(), check.clone());
            let id = clock.connect_after_paint(move |_| {
                if let Some(w) = weak.upgrade() {
                    check(&w);
                }
            });
            if let Some((old, id)) = hooked.borrow_mut().replace((clock, id)) {
                old.disconnect(id);
            }
        }
    };
    let widget = widget.upcast_ref::<gtk::Widget>();
    if widget.is_realized() {
        hook(widget);
    }
    widget.connect_realize(hook);
    widget.connect_unrealize(move |_| {
        if let Some((clock, id)) = hooked.borrow_mut().take() {
            clock.disconnect(id);
        }
    });
}

pub fn replace_child(host: &gtk::Box, child: &impl IsA<gtk::Widget>) {
    while let Some(old) = host.first_child() {
        host.remove(&old);
    }
    host.append(child);
}

/// Pone `content` como menú del popover. Se abre hacia abajo o hacia arriba según dónde haya
/// lugar y, si no entra en ninguno de los dos, se abre al costado del puntero (corrido hacia
/// arriba quedaba con una opción cualquiera bajo el cursor); solo se desplaza cuando es más alto
/// que la ventana.
pub fn set_scrollable_menu(pop: &gtk::Popover, content: &impl IsA<gtk::Widget>) {
    let sw = gtk::ScrolledWindow::new();
    sw.set_hscrollbar_policy(gtk::PolicyType::Never);
    sw.set_propagate_natural_height(true);
    sw.set_propagate_natural_width(true);
    sw.set_child(Some(content));
    // Al abrirse el menú, el foco cae en la envoltura y no en la primera entrada (que quedaba con
    // un recuadro aunque se hubiera abierto con el mouse); con las flechas o Tab se entra.
    sw.set_focusable(true);
    let sw2 = sw.clone();
    let content = content.clone().upcast::<gtk::Widget>();
    pop.connect_show(move |p| {
        let Some(win) = p.root().and_then(|r| r.downcast::<gtk::Window>().ok()) else { return };
        // Lugar libre arriba, abajo y a la derecha del punto donde se abrió.
        let (below, above, right, y) = match (p.parent(), p.pointing_to()) {
            (Some(parent), (true, rect)) => {
                let at = parent.compute_point(&win, &gtk::graphene::Point::new(rect.x() as f32, rect.y() as f32));
                let (x, y) = at.map(|pt| (pt.x() as i32, pt.y() as i32)).unwrap_or((0, 0));
                (win.height() - y - rect.height() - 24, y - 24, win.width() - x - 24, y)
            }
            _ => (win.height() - 80, win.height() - 80, win.width(), win.height() / 2),
        };
        let needed = content.measure(gtk::Orientation::Vertical, -1).1;
        let (position, max) = if needed <= below {
            (gtk::PositionType::Bottom, below)
        } else if needed <= above {
            (gtk::PositionType::Top, above)
        } else {
            let wide = content.measure(gtk::Orientation::Horizontal, -1).1;
            let side = if wide <= right { gtk::PositionType::Right } else { gtk::PositionType::Left };
            (side, (win.height() - 40).max(160))
        };
        p.set_position(position);
        let vertical = matches!(position, gtk::PositionType::Bottom | gtk::PositionType::Top);
        p.set_has_arrow(vertical);
        // Al costado queda centrado en el puntero: se corre lo justo para no salirse de la ventana.
        let dy = if vertical {
            0
        } else {
            let half = (needed.min(max) + 20) / 2;
            y.clamp(half.min(win.height() / 2), (win.height() - half).max(win.height() / 2)) - y
        };
        p.set_offset(0, dy);
        sw2.set_max_content_height(max.max(160));
    });
    pop.set_child(Some(&sw));
}

/// El primer botón a la vista y utilizable dentro de `root`, en el orden en que se ven.
pub fn first_button(root: &gtk::Widget) -> Option<gtk::Button> {
    if !root.is_visible() {
        return None;
    }
    if let Some(button) = root.downcast_ref::<gtk::Button>() {
        return button.is_sensitive().then(|| button.clone());
    }
    let mut child = root.first_child();
    while let Some(c) = child {
        if let Some(found) = first_button(&c) {
            return Some(found);
        }
        child = c.next_sibling();
    }
    None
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

/// ¿Se puede ofrecer "Extraer aquí"? (un comprimido de verdad, no uno metido dentro de otro).
pub(crate) fn is_extractable(e: &EntryMeta) -> bool {
    !e.is_dir && waypoint_core::archive::is_archive_extension(&e.path) && waypoint_core::archive::parse_virtual_path(&e.path).is_none()
}

/// Muestras de color para carpetas (la primera quita el color). `on_pick` recibe el código.
/// Con `set_chosen_swatch` se marca el color actual.
pub(crate) fn folder_swatches(columns: i32, on_pick: Rc<dyn Fn(Option<&'static str>)>) -> gtk::Grid {
    let grid = gtk::Grid::new();
    grid.set_row_spacing(8);
    grid.set_column_spacing(8);
    let choices = std::iter::once(None).chain(waypoint_core::folder_colors::COLORS.iter().map(|(id, name, _)| Some((*id, *name))));
    for (i, choice) in choices.enumerate() {
        let b = gtk::Button::new();
        b.add_css_class("swatch");
        b.set_halign(gtk::Align::Center);
        b.set_valign(gtk::Align::Center);
        let id = choice.map(|(id, _)| id);
        match choice {
            Some((id, name)) => {
                b.add_css_class(&format!("swatch-{id}"));
                b.set_tooltip_text(Some(&crate::i18n::tr_dyn(name)));
                b.set_widget_name(id);
            }
            None => {
                b.add_css_class("swatch-none");
                b.set_child(Some(&gtk::Image::from_icon_name("edit-clear-symbolic")));
                b.set_tooltip_text(Some(crate::i18n::tr("Color predeterminado")));
                b.set_widget_name("");
            }
        }
        let on_pick = on_pick.clone();
        b.connect_clicked(move |_| on_pick(id));
        grid.attach(&b, i as i32 % columns, i as i32 / columns, 1, 1);
    }
    grid
}

pub(crate) fn set_chosen_swatch(grid: &gtk::Grid, current: Option<&str>) {
    let mut child = grid.first_child();
    while let Some(c) = child {
        if c.widget_name() == current.unwrap_or("") {
            c.add_css_class("chosen");
        } else {
            c.remove_css_class("chosen");
        }
        child = c.next_sibling();
    }
}

/// Elegir un color (o el predeterminado) reemplaza el ícono propio que tuviera la carpeta.
pub(crate) fn paint_folders(dirs: &[String], color: Option<&str>) {
    for dir in dirs {
        let own_icon = std::fs::read_to_string(std::path::Path::new(dir).join(".directory")).is_ok_and(|t| t.lines().any(|l| l.starts_with("Icon=")));
        if own_icon {
            let _ = waypoint_core::apps::clear_folder_icon(dir.clone());
        }
        if waypoint_core::file_icons::get_icon_sync(&waypoint_core::sidecar::canon_key(dir)).is_some() {
            let _ = waypoint_core::file_icons::clear_file_icon(dir.clone());
        }
    }
    waypoint_core::folder_colors::set_many(dirs, color);
}

#[cfg(test)]
mod undo_tests {
    use super::*;
    use std::path::{Path, PathBuf};

    /// Carpeta limpia en `target/tmp`; la papelera y las fichas quedan ahí, no en las reales.
    fn sandbox(name: &str) -> PathBuf {
        static ENV: std::sync::Once = std::sync::Once::new();
        let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/tmp/undo");
        ENV.call_once(|| std::env::set_var("XDG_DATA_HOME", base.join("xdg")));
        let dir = base.join(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::canonicalize(dir).unwrap()
    }

    fn write(p: &Path, text: &str) {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }

    fn s(p: &Path) -> String {
        p.to_string_lossy().to_string()
    }

    #[test]
    fn deshacer_un_movimiento_numerado_devuelve_el_nombre_de_antes() {
        let d = sandbox("numerado");
        write(&d.join("a/informe.txt"), "el mío");
        write(&d.join("b/informe.txt"), "el otro");
        let pairs = fs_ops::move_paths(vec![s(&d.join("a/informe.txt"))], s(&d.join("b")), fs_ops::ConflictMode::AutoRename).unwrap();
        let report = perform_undo(UndoAction::Move(pairs));
        assert_eq!(report.error, None);
        assert_eq!(std::fs::read_to_string(d.join("a/informe.txt")).unwrap(), "el mío");
        assert_eq!(std::fs::read_to_string(d.join("b/informe.txt")).unwrap(), "el otro");
    }

    #[test]
    fn deshacer_borrar_recupera_lo_que_puede_y_guarda_el_resto() {
        let d = sandbox("choque");
        for n in ["uno.txt", "dos.txt"] {
            write(&d.join(n), n);
        }
        fs_ops::delete_to_trash(vec![s(&d.join("uno.txt")), s(&d.join("dos.txt"))]).unwrap();
        write(&d.join("uno.txt"), "nuevo");
        let report = perform_undo(UndoAction::Delete(vec![("uno.txt".into(), s(&d)), ("dos.txt".into(), s(&d))]));
        assert!(report.error.is_some_and(|e| e.contains("uno.txt") && !e.contains('{')), "mensaje claro");
        assert_eq!(std::fs::read_to_string(d.join("dos.txt")).unwrap(), "dos.txt", "el otro sí vuelve");
        assert_eq!(std::fs::read_to_string(d.join("uno.txt")).unwrap(), "nuevo");
        // Quitado el estorbo, el mismo deshacer lo recupera.
        std::fs::remove_file(d.join("uno.txt")).unwrap();
        assert_eq!(perform_undo(report.left.unwrap()).error, None);
        assert_eq!(std::fs::read_to_string(d.join("uno.txt")).unwrap(), "uno.txt");
    }

    #[test]
    fn deshacer_una_numeracion_corrida() {
        let d = sandbox("corrida");
        write(&d.join("f 1.txt"), "primero");
        write(&d.join("f 2.txt"), "segundo");
        // f 1 -> f 2 y f 2 -> f 3
        let pairs = vec![(s(&d.join("f 1.txt")), s(&d.join("f 2.txt"))), (s(&d.join("f 2.txt")), s(&d.join("f 3.txt")))];
        let moves: Vec<_> = pairs.iter().map(|(a, b)| (PathBuf::from(a), PathBuf::from(b))).collect();
        fs_ops::rename_pairs(&moves).unwrap();
        let report = perform_undo(UndoAction::BatchRename(pairs));
        assert_eq!(report.error, None);
        assert_eq!(std::fs::read_to_string(d.join("f 1.txt")).unwrap(), "primero");
        assert_eq!(std::fs::read_to_string(d.join("f 2.txt")).unwrap(), "segundo");
        assert!(!d.join("f 3.txt").exists());
    }

    #[test]
    fn deshacer_una_copia_aunque_falte_una() {
        let d = sandbox("copias");
        write(&d.join("queda.txt"), "q");
        let report = perform_undo(UndoAction::Copy(vec![s(&d.join("ya-no-esta.txt")), s(&d.join("queda.txt"))]));
        assert_eq!(report.error, None);
        assert!(!d.join("queda.txt").exists());
    }
}

/// Qué abrir con lo que llega por la línea de comandos: (lugar, archivo a dejar seleccionado).
pub(crate) fn location_for_argument(arg: Option<String>) -> (Option<String>, Option<String>) {
    let Some(arg) = arg else { return (None, None) };
    let path = std::path::Path::new(&arg);
    if !path.is_file() {
        return (Some(arg), None);
    }
    if waypoint_core::archive::is_archive_extension(&arg) {
        return (Some(waypoint_core::archive::make_virtual_root(&arg)), None);
    }
    // Una ruta relativa sin carpeta («notas.txt») está en la carpeta actual. No se resuelve el
    // archivo en sí: si es un enlace, lo que se pidió es el enlace.
    let full = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    let parent = full.parent().map(|p| p.to_string_lossy().to_string());
    (parent, Some(full.to_string_lossy().to_string()))
}

#[cfg(test)]
mod argument_tests {
    use super::location_for_argument;

    #[test]
    fn un_archivo_abre_su_carpeta_y_lo_selecciona() {
        let dir = std::env::temp_dir().join(format!("waypoint-arg-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("notas.txt");
        std::fs::write(&file, "x").unwrap();
        std::fs::write(dir.join("p.zip"), "x").unwrap();
        let dir = std::fs::canonicalize(&dir).unwrap();
        let file = dir.join("notas.txt").to_string_lossy().to_string();
        let zip = dir.join("p.zip").to_string_lossy().to_string();

        assert_eq!(location_for_argument(Some(file.clone())), (Some(dir.to_string_lossy().to_string()), Some(file)));
        assert_eq!(location_for_argument(Some(zip.clone())), (Some(format!("{zip}!/")), None));
        assert_eq!(location_for_argument(Some("Papelera".into())), (Some("Papelera".into()), None));
        assert_eq!(location_for_argument(None), (None, None));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

/// La ruta como la muestran las migas: la carpeta personal se llama «Inicio».
pub(crate) fn short_location(path: &str, home: &str) -> String {
    let inicio = crate::i18n::tr("Inicio");
    match path.strip_prefix(home) {
        Some("") => inicio.to_string(),
        Some(rest) if rest.starts_with('/') => format!("{inicio}{rest}"),
        _ => path.to_string(),
    }
}

/// Nombres para una lista de carpetas: las que se llaman igual dicen además dónde están.
pub(crate) fn distinct_names(paths: &[String]) -> Vec<String> {
    let name = |p: &str| std::path::Path::new(p).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| p.to_string());
    let names: Vec<String> = paths.iter().map(|p| name(p)).collect();
    paths
        .iter()
        .zip(&names)
        .map(|(p, n)| {
            let parent = std::path::Path::new(p).parent().and_then(|d| d.file_name());
            match parent {
                Some(parent) if names.iter().filter(|other| *other == n).count() > 1 => format!("{n}  ({})", parent.to_string_lossy()),
                _ => n.clone(),
            }
        })
        .collect()
}

#[cfg(test)]
mod label_tests {
    #[test]
    fn carpetas_homonimas_se_distinguen_por_la_de_arriba() {
        let paths = ["/a/uno/work".to_string(), "/a/dos/work".to_string(), "/a/fotos".to_string()];
        assert_eq!(super::distinct_names(&paths), ["work  (uno)", "work  (dos)", "fotos"]);
    }
}

/// Clic derecho en la Papelera: Restaurar o Eliminar para siempre sobre lo seleccionado.
pub(crate) fn trash_context_menu(list: &gtk::ListBox, host: &gtk::Box, sender: &ComponentSender<AppModel>) {
    use gtk::prelude::*;
    let popover = gtk::Popover::new();
    popover.set_has_arrow(false);
    popover.set_halign(gtk::Align::Start);
    popover.add_css_class("context-menu");
    let entries = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let entry = |label: &'static str, icon: &str, msg: fn() -> AppMsg| {
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        row.append(&gtk::Image::from_icon_name(icon));
        row.append(&gtk::Label::new(Some(crate::i18n::tr(label))));
        let button = gtk::Button::builder().child(&row).css_classes(["flat"]).build();
        let (sender, popover) = (sender.clone(), popover.clone());
        button.connect_clicked(move |_| {
            popover.popdown();
            sender.input(msg());
        });
        entries.append(&button);
        button
    };
    entry("Restaurar", "edit-undo-symbolic", || AppMsg::RestoreSelectedTrash);
    entry("Eliminar para siempre", "edit-delete-symbolic", || AppMsg::ConfirmDeleteSelectedTrashForever).add_css_class("destructive-action");
    popover.set_child(Some(&entries));
    pin_popover(&popover, host);

    let click = gtk::GestureClick::new();
    click.set_button(3);
    let (host, sender) = (host.clone(), sender.clone());
    click.connect_pressed(move |gesture, _, x, y| {
        let Some(list) = gesture.widget().and_then(|w| w.downcast::<gtk::ListBox>().ok()) else { return };
        let Some(row) = list.row_at_y(y as i32) else {
            list.unselect_all();
            sender.input(AppMsg::TrashSelectionChanged);
            return;
        };
        // Sobre algo ya marcado, el menú vale para todo lo marcado; si no, solo para esa fila.
        if !row.is_selected() {
            list.unselect_all();
            list.select_row(Some(&row));
            sender.input(AppMsg::TrashSelectionChanged);
        }
        if let Some(p) = list.compute_point(&host, &gtk::graphene::Point::new(x as f32, y as f32)) {
            popover.set_pointing_to(Some(&gtk::gdk::Rectangle::new(p.x() as i32, p.y() as i32, 1, 1)));
            gesture.set_state(gtk::EventSequenceState::Claimed);
            popover.popup();
        }
    });
    list.add_controller(click);
}
