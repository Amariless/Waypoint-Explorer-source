use super::*;

/// Espacio libre de la carpeta que se ve. Se lee en otro hilo: en un disco de red caído la
/// consulta no vuelve y la ventana quedaría congelada.
#[derive(Default)]
pub(crate) struct FreeSpace {
    path: String,
    bytes: u64,
    read_at: Option<std::time::Instant>,
    /// Carpeta cuya consulta sigue sin contestar.
    asking: Option<String>,
}

impl FreeSpace {
    /// Lo que se sabe de `path` (0 = nada) y si hay que preguntar de nuevo.
    fn want(&mut self, path: &str) -> (u64, bool) {
        let known = if self.path == path { self.bytes } else { 0 };
        let fresh = self.path == path && self.read_at.is_some_and(|t| t.elapsed() < std::time::Duration::from_secs(5));
        if fresh || self.asking.as_deref() == Some(path) {
            return (known, false);
        }
        self.asking = Some(path.to_string());
        (known, true)
    }

    pub(crate) fn arrived(&mut self, path: String, bytes: u64) {
        if self.asking.as_deref() == Some(path.as_str()) {
            self.asking = None;
        }
        (self.path, self.bytes, self.read_at) = (path, bytes, Some(std::time::Instant::now()));
    }

    fn stale(&mut self) {
        self.read_at = None;
    }
}

impl AppModel {
    /// "Buscar en Documentos" — con el nombre de la carpeta de verdad, sin "…".
    pub(crate) fn search_placeholder(&self) -> String {
        if self.mode == Mode::Trash {
            return "Buscar en la papelera".to_string();
        }
        let home = waypoint_core::user_dirs::get_user_dirs().home;
        let name = if self.current_path == home {
            crate::i18n::tr("Inicio").to_string()
        } else if let Some(tag) = self.current_path.strip_prefix("etiqueta:") {
            crate::i18n::tr_dyn(tag)
        } else {
            crate::helpers::path_title(&self.current_path)
        };
        format!("Buscar en {name}")
    }

    pub(crate) fn command_bar_state(&self) -> commandbar::BarState {
        commandbar::BarState {
            sel_count: self.sel_count,
            sel_extractable: self.sel_extractable,
            sel_precompressed: self.sel_precompressed,
            sel_single_dir: self.sel_single_dir,
            loading: self.loading,
            can_create: self.here.can_create,
            can_paste: self.here.can_paste && (self.clipboard.is_some() || sysclip::has_anything()),
            can_change: self.here.can_change,
            show_hidden: self.show_hidden,
            simple_mode: self.simple_mode,
            installed_apps: self.show_installed_apps,
            search_recursive: self.search_recursive,
            search_content: self.search_content,
            search_global: self.search_global,
            search_case: self.search_case,
            search_regex: self.search_regex,
            cols: self.column_pref.get(),
            sort_field: Some(self.sort_field),
            sort_ascending: self.sort_ascending,
            grid: self.view_mode == ViewMode::Grid,
            compact: self.compact_grid,
            extra_col: self.extra_kind.clone(),
            group_by: self.group_by.code().to_string(),
            icon_size: self.icon_size,
            split: self.split_view,
            info: self.info_visible,
            tree: self.tree_visible,
            hidden_items: self.command_bar_hidden.clone(),
        }
    }

    /// Prende la barra de progreso de abajo para una operación en segundo plano
    /// (comprimir/extraer) y repinta ~7 veces por segundo mientras dure. Hay que
    /// llamar a `finish_op_progress` al terminar.
    pub(crate) fn start_op_progress(&mut self, sender: &ComponentSender<Self>, verb: &str, name: &str) -> std::sync::Arc<fs_ops::OpProgress> {
        self.busy_label = Some(verb.to_string());
        self.busy_flag.set(true);
        let progress = std::sync::Arc::new(fs_ops::OpProgress::default());
        if let Ok(mut cur) = progress.current.lock() {
            *cur = std::path::Path::new(name).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        }
        self.op_progress = Some(progress.clone());
        let s = sender.clone();
        let watch = progress.clone();
        gtk::glib::timeout_add_local(std::time::Duration::from_millis(150), move || {
            if std::sync::Arc::strong_count(&watch) <= 2 {
                return gtk::glib::ControlFlow::Break;
            }
            s.input(AppMsg::ProgressTick);
            gtk::glib::ControlFlow::Continue
        });
        progress
    }

    /// Hace la operación ya si no hay otra en curso; si la hay, queda en cola (visible en la barra, con su
    /// botón para sacarla) y arranca sola cuando la anterior termina.
    pub(crate) fn run_or_queue(&mut self, sender: &ComponentSender<Self>, label: String, job: impl FnOnce(&mut AppModel, &ComponentSender<AppModel>) + 'static) {
        if self.op_progress.is_none() {
            job(self, sender);
        } else {
            self.queue_seq += 1;
            self.op_queue.push_back((self.queue_seq, label, Box::new(job)));
            self.rebuild_queue_ui(sender);
        }
    }

    /// Vuelve a dibujar la lista de operaciones en espera.
    pub(crate) fn rebuild_queue_ui(&self, sender: &ComponentSender<Self>) {
        while let Some(c) = self.queue_box.first_child() {
            self.queue_box.remove(&c);
        }
        for (id, label, _) in &self.op_queue {
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
            let l = gtk::Label::new(Some(&format!("{} {}", crate::i18n::tr("En cola:"), crate::i18n::tr_dyn(label))));
            l.set_halign(gtk::Align::Start);
            l.set_hexpand(true);
            l.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
            l.add_css_class("dim-label");
            row.append(&l);
            let b = gtk::Button::with_label(crate::i18n::tr("Quitar"));
            b.add_css_class("flat");
            let (s, id) = (sender.clone(), *id);
            b.connect_clicked(move |_| s.input(AppMsg::CancelQueued(id)));
            row.append(&b);
            self.queue_box.append(&row);
        }
    }

    /// Arranca la siguiente operación en cola, si hay y no hay otra corriendo.
    pub(crate) fn next_queued(&mut self) {
        if self.op_progress.is_some() {
            return;
        }
        if let Some((_, _, job)) = self.op_queue.pop_front() {
            let s = self.op_sender.clone();
            self.rebuild_queue_ui(&s);
            job(self, &s);
        }
    }

    /// El espacio de los discos pudo cambiar: se vuelve a leer (barra lateral y barra de estado).
    pub(crate) fn refresh_space(&self) {
        self.free_space.borrow_mut().stale();
        self.sidebar.emit(sidebar::SidebarMsg::RefreshData);
    }

    pub(crate) fn finish_op_progress(&mut self) {
        self.refresh_space();
        self.op_progress = None;
        taskbar::set_progress(None);
        self.busy_label = None;
        self.busy_flag.set(false);
    }

    pub(crate) fn start_extract(&mut self, archive_path: String, sender: &ComponentSender<Self>) {
        self.run_or_queue(sender, format!("Extraer: {archive_path}"), move |me, sender| {
            let s = sender.clone();
            let progress = me.start_op_progress(sender, "Extrayendo…", &archive_path);
            std::thread::spawn(move || {
                s.input(AppMsg::ExtractDone(waypoint_core::archive::extract_archive_here(archive_path, Some(&progress))));
            });
        });
    }

    /// "Copiando… 1.2 GB de 4.0 GB · archivo.iso" para la barra de progreso.
    pub(crate) fn progress_text(&self) -> String {
        let Some(p) = &self.op_progress else { return String::new() };
        let done = p.done.load(std::sync::atomic::Ordering::Relaxed);
        let total = p.total.load(std::sync::atomic::Ordering::Relaxed);
        let mut verb = crate::i18n::tr_dyn(&self.busy_label.clone().unwrap_or_else(|| "Trabajando…".to_string()));
        if p.is_paused() {
            verb = format!("{verb} ({})", crate::i18n::tr("en pausa"));
        }
        let name = p.current.lock().map(|c| c.clone()).unwrap_or_default();
        if p.percent_mode.load(std::sync::atomic::Ordering::Relaxed) {
            return format!("{verb} {done}% · {name}");
        }
        if total == 0 {
            return format!("{verb} {name}");
        }
        let extra = match p.speed_and_eta() {
            Some((speed, eta)) => {
                let eta_text = if eta >= 3600 { format!("{} h {} min", eta / 3600, (eta % 3600) / 60) } else if eta >= 60 { format!("{} min {} s", eta / 60, eta % 60) } else { format!("{eta} s") };
                format!(" · {}/s · {} {eta_text}", format::human_size(speed), crate::i18n::tr("faltan"))
            }
            None => String::new(),
        };
        format!("{verb} {} {} {}{extra} · {name}", format::human_size(done), crate::i18n::tr("de"), format::human_size(total))
    }

    /// Texto de la barra de estado — cantidad de archivos, de carpetas, y
    /// tamaño total REAL (recursivo, subcarpetas incluidas — pedido real:
    /// "debería contar también el peso de las carpetas hijas, no solo los
    /// archivos directos"). El conteo de archivos/carpetas sigue siendo
    /// solo de esta carpeta (contar TODO recursivo ahí también sería otra
    /// cuenta cara aparte, y no es lo que se pidió). Ítems agrupados (ver
    /// relations.rs) cuentan solo por el "principal" de cada grupo, igual
    /// que se ven en el listado. El tamaño recursivo se calcula aparte en
    /// background (ver recursive_total_size/load()) — mientras no está
    /// listo, se avisa en vez de mostrar un número que todavía no es real.
    /// Texto de la barra de estado ya traducido, con el espacio libre del disco al final
    /// (se consulta como mucho una vez cada 5 s por carpeta: statvfs en un montaje de red
    /// lento no debe frenar cada repintado).
    /// Hay una búsqueda escrita en la carpeta que se está viendo.
    pub(crate) fn searching(&self) -> bool {
        self.mode == Mode::Folder && !self.search_query.trim().is_empty()
    }

    /// Texto del aviso cuando no hay nada que mostrar.
    pub(crate) fn empty_icon(&self) -> &'static str {
        if self.searching() {
            "system-search-symbolic"
        } else if self.load_failed.is_some() {
            "dialog-warning-symbolic"
        } else {
            "folder-open-symbolic"
        }
    }

    pub(crate) fn empty_title(&self) -> String {
        if let (false, Some(reason)) = (self.searching(), &self.load_failed) {
            return crate::i18n::trf("No se pudo abrir esta carpeta: {}", &[crate::i18n::tr_dyn(reason).as_str()]);
        }
        if !self.searching() {
            return crate::i18n::tr("Esta carpeta está vacía").to_string();
        }
        if self.loading {
            return crate::i18n::tr("Buscando…").to_string();
        }
        crate::i18n::trf("No hay resultados para «{}»", &[self.search_query.trim()])
    }

    /// Ofrecer buscar en todo el equipo: hay índice de plocate y todavía no se está buscando ahí.
    /// Se está en una carpeta (no en una etiqueta ni dentro de un comprimido): solo ahí tienen
    /// sentido guardar la búsqueda o ampliarla a todo el equipo.
    pub(crate) fn in_real_folder(&self) -> bool {
        matches!(gate::View::of(self.mode == Mode::Trash, &self.current_path, ""), gate::View::Folder)
    }

    pub(crate) fn can_search_global(&self) -> bool {
        static HAS_INDEX: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        !self.search_global && self.in_real_folder() && *HAS_INDEX.get_or_init(|| waypoint_core::fs_ops::plocate_age_secs().is_some())
    }

    /// Consulta el estado de Git de lo que se ve (en otro hilo; llega como `GitLoaded`).
    pub(crate) fn refresh_git(&mut self, sender: &ComponentSender<Self>) {
        let path = &self.current_path;
        let eligible = self.mode == Mode::Folder && path.starts_with('/') && waypoint_core::archive::parse_virtual_path(path).is_none();
        if !eligible || preferences::load().git_off {
            if self.git.clear() && self.mode == Mode::Folder {
                self.populate_active_factory(false);
            }
            return;
        }
        let s = sender.clone();
        self.git.request(path, move |dir, status| s.input(AppMsg::GitLoaded(dir, status)));
    }

    pub(crate) fn status_label_text(&self) -> String {
        let mut base = crate::i18n::tr_dyn(&self.status_text());
        if base.is_empty() {
            return base;
        }
        if self.mode == Mode::Folder {
            if let Some(status) = self.git.of(&self.current_path) {
                base = format!("{base} · {}", gitmarks::summary(status));
            }
        }
        let path = &self.current_path;
        if self.mode == Mode::Trash || !path.starts_with('/') || waypoint_core::archive::parse_virtual_path(path).is_some() {
            return base;
        }
        let (free, ask) = self.free_space.borrow_mut().want(path);
        if ask {
            let (s, path) = (self.input.clone(), path.clone());
            std::thread::spawn(move || {
                let (total, free) = waypoint_core::fs_ops::disk_space(&path);
                s.emit(AppMsg::FreeSpace(path, if total == 0 { 0 } else { free }));
            });
        }
        if free == 0 {
            return base;
        }
        format!("{base} · {}", crate::i18n::tr_dyn(&format!("{} libres", format::human_size(free))))
    }

    pub(crate) fn status_text(&self) -> String {
        // Modo Papelera — conteo y peso de lo que hay en la papelera
        // (pedido real: "deja la barra inferior que da info sobre la
        // carpeta"). Los ítems vienen de la factory de papelera, así que
        // respeta también el filtro de búsqueda activo.
        if self.mode == Mode::Trash {
            let n = self.trash_entries.len();
            let total: u64 = (0..n)
                .filter_map(|i| self.trash_entries.get(i))
                .filter(|row| !row.entry.is_dir)
                .map(|row| row.entry.size)
                .sum();
            let base = format!("{n} elemento{} en la papelera · {}", if n == 1 { "" } else { "s" }, crate::format::human_size(total));
            return match &self.busy_label {
                Some(label) => format!("{label} · {base}"),
                None => base,
            };
        }
        if self.load_failed.is_some() && !self.searching() {
            return String::new();
        }
        let dirs = self.groups.iter().filter(|g| g.primary.is_dir).count();
        let files = self.groups.len() - dirs;
        // Buscando, el peso es el de lo encontrado; en una carpeta, el de todo lo que tiene.
        let total = if self.searching() {
            Some(self.groups.iter().flat_map(|g| std::iter::once(&g.primary).chain(&g.secondary)).filter(|e| !e.is_dir).map(|e| e.size).sum())
        } else {
            self.recursive_total_size
        };
        let size_str = match total {
            Some(total) => format::human_size(total),
            None => "calculando…".to_string(),
        };
        // Con carpetas, el peso incluye lo de adentro: decirlo, o '0 archivos · 2 MB' no se entiende.
        let tail = if dirs > 0 && !self.searching() { "con subcarpetas" } else { "en total" };
        let base = format!(
            "{files} archivo{} · {dirs} carpeta{} · {size_str} {tail}",
            if files == 1 { "" } else { "s" },
            if dirs == 1 { "" } else { "s" },
        );
        // Pedido real (revisión de comodidad): "copiar/mover no da
        // ninguna señal mientras corre en segundo plano" — se antepone
        // acá, en la misma barra de estado que ya existía, en vez de
        // sumar otro indicador nuevo aparte.
        match &self.busy_label {
            Some(label) => format!("{label} · {base}"),
            None => base,
        }
    }

    /// Segunda mitad de la barra de estado — qué hay seleccionado ahora
    /// mismo, igual que la maqueta (statusSel: "Ningún elemento
    /// seleccionado" / '"archivo.ext" seleccionado' / "N elementos
    /// seleccionados"). No existía ANTES — la barra de estado solo tenía
    /// el conteo general, nunca decía qué estaba seleccionado.
    pub(crate) fn selection_status_text(&self) -> String {
        // Modo Papelera — lo seleccionado sale de la factory de papelera
        // (mismos criterios que las carpetas: cuántos y cuánto pesan).
        if self.mode == Mode::Trash {
            let sel: Vec<&trash_row::TrashRow> = self
                .trash_entries
                .widget()
                .selected_rows()
                .iter()
                .filter_map(|r| self.trash_entries.get(r.index() as usize))
                .collect();
            let n = sel.len();
            if n == 0 {
                return String::new();
            }
            let file_total: u64 = sel.iter().filter(|row| !row.entry.is_dir).map(|row| row.entry.size).sum();
            let dirs = sel.iter().filter(|row| row.entry.is_dir).count();
            if dirs > 0 {
                return format!("{n} elemento{} seleccionado{} ({} + {dirs} carpeta{})", if n == 1 { "" } else { "s" }, if n == 1 { "" } else { "s" }, crate::format::human_size(file_total), if dirs == 1 { "" } else { "s" });
            }
            return format!("{n} elemento{} seleccionado{} ({})", if n == 1 { "" } else { "s" }, if n == 1 { "" } else { "s" }, crate::format::human_size(file_total));
        }
        let sel = self.selected_entries();
        let n = sel.len();
        if n == 0 {
            return String::new();
        }
        // Pedido real: "no hace falta que diga el nombre del archivo
        // seleccionado, solo haz que diga que hay 1 elemento
        // seleccionado" — antes, con UN solo archivo, esto mostraba
        // "archivo.ext" seleccionado (el nombre ya se ve clarísimo en la
        // fila/celda misma, no hacía falta repetirlo acá). Ahora usa el
        // mismo formato "N elemento(s) seleccionado(s)" que ya se usaba
        // con selecciones de más de uno.
        //
        // Pedido real (revisión a fondo de UX): seleccionar varios
        // archivos solo decía CUÁNTOS eran, nunca cuánto pesaban en
        // total — algo que cualquier explorador de archivos muestra de
        // una. Solo se suma el tamaño de ARCHIVOS sueltos: el "size" de
        // una carpeta en el filesystem es el de su propio nodo (unos
        // KB), no el de lo que tiene adentro — sumarlo ahí daría un
        // total sin sentido, así que las carpetas se cuentan aparte, sin
        // tamaño.
        let file_total: u64 = sel.iter().filter(|e| !e.is_dir).map(|e| e.size).sum();
        let dirs = sel.iter().filter(|e| e.is_dir).count();
        let base = if n == 1 && dirs == 1 {
            "1 elemento seleccionado".to_string()
        } else if dirs > 0 {
            format!("{n} elemento{} seleccionado{} ({} + {dirs} carpeta{})", if n == 1 { "" } else { "s" }, if n == 1 { "" } else { "s" }, format::human_size(file_total), if dirs == 1 { "" } else { "s" })
        } else {
            format!("{n} elemento{} seleccionado{} ({})", if n == 1 { "" } else { "s" }, if n == 1 { "" } else { "s" }, format::human_size(file_total))
        };
        // Pedido real: "que diga cuántos archivos hay relacionados, no
        // importa cuántos archivos estén seleccionados" — antes solo se
        // sumaba con UN elemento seleccionado (con varios, "relacionados
        // con cuál de todos" no era una pregunta clara con nombre de por
        // medio, pero ahora que ya no se nombra a nadie, sumar el total
        // de todos los seleccionados sí tiene sentido).
        let secondary_count: usize = self.selected_groups().iter().map(|g| g.secondary.len()).sum();
        if secondary_count > 0 {
            format!("{base} · {secondary_count} archivo{} relacionado{}", if secondary_count == 1 { "" } else { "s" }, if secondary_count == 1 { "" } else { "s" })
        } else {
            base
        }
    }

    /// Reordena self.groups según sort_field/sort_ascending — carpetas
    /// siempre primero (como el explorador de Windows), el campo elegido
    /// decide el orden DENTRO de cada uno de esos dos grupos.
    /// Esconde/muestra una columna de datos (0=Modificado, 1=Tipo,
    /// 2=Tamaño) — pedido real: "no se pueden ocultar columnas en vista
    /// de lista". Actualiza la cabecera, la manija de resize y CADA fila
    /// ya existente directo (mismo mecanismo que el resize en vivo —
    /// ver connect_drag_update — no hay #[watch] posible sobre un
    /// Rc<Cell<>> compartido, ver el comentario grande en ColumnWidths).
    pub(crate) fn toggle_column_visible(&mut self, idx: usize) {
        let mut v = self.column_pref.get();
        match idx {
            0 => v.0 = !v.0,
            1 => v.1 = !v.1,
            _ => v.2 = !v.2,
        }
        self.column_pref.set(v);
        // Pedido real (revisión de comodidad): "las columnas no se
        // recuerdan al reiniciar".
        let mut p = preferences::load();
        p.col_modified_visible = v.0;
        p.col_kind_visible = v.1;
        p.col_size_visible = v.2;
        preferences::save(&p);
        self.apply_responsive_columns();
    }

    /// Muestra las columnas que el usuario eligió, pero solo las que caben: con la ventana angosta
    /// (o el panel de información abierto) se esconden primero Tipo, después Modificado y por
    /// último Tamaño, para que el nombre nunca quede aplastado.
    /// En una ventana angosta el árbol y el panel de información ceden ancho a la lista.
    pub(crate) fn fit_side_panels(&self) {
        let width = self.window.width();
        if width <= 0 {
            return;
        }
        let (info, tree) = match width {
            w if w < 1000 => (180, 140),
            w if w < 1150 => (240, 180),
            _ => (300, 230),
        };
        if self.info_panel.root.width_request() != info {
            self.info_panel.root.set_width_request(info);
        }
        if self.tree_panel.root.width_request() != tree {
            self.tree_panel.root.set_width_request(tree);
        }
    }

    pub(crate) fn apply_responsive_columns(&mut self) {
        let mut width = self.list_wrap_box.width();
        if width <= 0 {
            return;
        }
        // Con el panel dividido, la lista queda recortada por el divisor: el ancho que
        // importa es el de la mitad visible, no el que la lista pide como mínimo.
        if self.split_view {
            let visible = self.content_paned.position();
            if visible > 0 {
                width = width.min(visible);
            }
        }
        let pref = self.column_pref.get();
        let (wd, wk, ws) = self.column_widths.get();
        let mut eff = pref;
        // 70 = ícono + márgenes de la fila; 160 = el mínimo que le dejamos al nombre.
        let extra_w = if self.extra_kind.is_empty() { 0 } else { vlist::EXTRA_WIDTH + 6 };
        let needed = |e: (bool, bool, bool), x: i32| 70 + 160 + x + if e.0 { wd + 6 } else { 0 } + if e.1 { wk + 6 } else { 0 } + if e.2 { ws + 6 } else { 0 };
        // La columna extra es lo primero que se esconde cuando falta ancho.
        let extra_fits = self.extra_kind.is_empty() || needed(pref, extra_w) <= width;
        if extra_fits != self.extra_shown && !self.extra_kind.is_empty() || (self.extra_kind.is_empty() && self.extra_shown) {
            self.extra_shown = extra_fits && !self.extra_kind.is_empty();
            vlist::set_extra(&self.extra_kind, self.extra_shown);
            self.populate_active_factory(true);
        }
        for hide in [1usize, 0, 2] {
            if needed(eff, 0) <= width {
                break;
            }
            match hide {
                0 => eff.0 = false,
                1 => eff.1 = false,
                _ => eff.2 = false,
            }
        }
        let old = self.column_visible.get();
        if old == eff {
            return;
        }
        self.column_visible.set(eff);
        for (idx, (was, now)) in [(old.0, eff.0), (old.1, eff.1), (old.2, eff.2)].into_iter().enumerate() {
            if was != now {
                if let Some(handle) = self.column_handles.get(idx) {
                    handle.header_btn.set_visible(now);
                    handle.widget.set_visible(now);
                }
                self.list_widget.for_each_column_label(idx, |l| l.set_visible(now));
            }
        }
    }

    /// Intercambia principal/secundario en los grupos donde el usuario lo pidió.
    pub(crate) fn apply_swapped_primaries(&mut self) {
        if self.swapped_primaries.is_empty() {
            return;
        }
        for g in &mut self.groups {
            if let Some(pos) = g.secondary.iter().position(|e| self.swapped_primaries.contains(&e.path)) {
                let new_primary = g.secondary.remove(pos);
                let old_primary = std::mem::replace(&mut g.primary, new_primary);
                g.secondary.insert(0, old_primary);
            }
        }
    }

    /// Título de la ventana: la carpeta donde estás, para distinguir ventanas
    /// en la barra de tareas.
    pub(crate) fn window_title(&self) -> String {
        let p = self.current_path.as_str();
        let home = std::env::var("HOME").unwrap_or_default();
        let name = if p == "Papelera" {
            "Papelera".to_string()
        } else if p == "/" {
            "/".to_string()
        } else if !home.is_empty() && p.trim_end_matches('/') == home {
            crate::i18n::tr("Inicio").to_string()
        } else {
            let shown = waypoint_core::archive::parse_virtual_path(p).map(|(a, _)| a).unwrap_or_else(|| p.to_string());
            std::path::Path::new(shown.trim_end_matches('/')).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or(shown)
        };
        format!("{name} — Waypoint Explorer")
    }

    /// Rellena `host` con las acciones de los menús de servicio de KDE que aplican a
    /// `targets` (vacío si no hay ninguna), con un separador arriba.
    /// Botones de los menús de servicio de KDE que aplican a `targets`.
    pub(crate) fn service_buttons(&self, popover: &gtk::Popover, targets: Vec<waypoint_core::service_menus::Target>, sender: &ComponentSender<Self>) -> Vec<gtk::Button> {
        let actions = waypoint_core::service_menus::actions_for(&targets);
        let paths: Vec<String> = targets.iter().map(|t| t.path.clone()).collect();
        let cwd = if self.mode == Mode::Folder { self.current_path.clone() } else { "/".to_string() };
        let mut out = Vec::new();
        for action in actions {
            let btn = gtk::Button::builder().css_classes(["flat"]).build();
            let inner = gtk::Box::new(gtk::Orientation::Horizontal, 8);
            let icon = action.icon.as_deref().filter(|i| !i.is_empty()).unwrap_or("system-run-symbolic");
            let image = if icon.starts_with('/') { gtk::Image::from_file(icon) } else { gtk::Image::from_icon_name(icon) };
            inner.append(&image);
            let text = match &action.submenu {
                Some(sub) => format!("{sub}: {}", action.name),
                None => action.name.clone(),
            };
            let lbl = gtk::Label::new(Some(&text));
            lbl.set_halign(gtk::Align::Start);
            lbl.set_hexpand(true);
            lbl.set_ellipsize(gtk::pango::EllipsizeMode::End);
            lbl.set_max_width_chars(40);
            inner.append(&lbl);
            btn.set_child(Some(&inner));
            btn.set_halign(gtk::Align::Fill);
            let (popover, paths, cwd, s) = (popover.clone(), paths.clone(), cwd.clone(), sender.clone());
            btn.connect_clicked(move |_| {
                popdown_tree(&popover);
                if let Err(e) = waypoint_core::service_menus::run(&action, &paths, &cwd) {
                    s.input(AppMsg::ServiceFailed(e));
                }
            });
            out.push(btn);
        }
        out
    }

    /// Acciones de servicio del menú de fondo: hasta dos a la vista, más en un submenú.
    pub(crate) fn fill_background_services(&self, targets: Vec<waypoint_core::service_menus::Target>, sender: &ComponentSender<Self>) {
        let host = &self.bg_service_host;
        while let Some(c) = host.first_child() {
            host.remove(&c);
        }
        let buttons = self.service_buttons(&self.background_popover, targets, sender);
        if buttons.is_empty() {
            return;
        }
        host.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        if buttons.len() <= 2 {
            for b in &buttons {
                host.append(b);
            }
            return;
        }
        let more = gtk::Button::builder().css_classes(["flat"]).build();
        let inner = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        inner.append(&gtk::Image::from_icon_name("view-more-symbolic"));
        let lbl = gtk::Label::new(Some(crate::i18n::tr("Más acciones")));
        lbl.set_halign(gtk::Align::Start);
        lbl.set_hexpand(true);
        inner.append(&lbl);
        more.set_child(Some(&inner));
        host.append(&more);
        let (_, items) = submenu_item(&more);
        for b in &buttons {
            items.append(b);
        }
    }

    /// Apila una acción para Ctrl+Z (las más viejas se descartan pasado el máximo).
    /// Rellena el panel de información con lo seleccionado (solo si está visible).
    pub(crate) fn refresh_info_panel(&self) {
        if !self.info_visible {
            return;
        }
        let sel = self.selected_entries();
        self.info_panel.show(&sel, &self.current_path);
    }

    pub(crate) fn push_undo(&mut self, action: UndoAction) {
        const MAX_UNDO: usize = 50;
        // Una acción nueva invalida lo que se podía rehacer.
        self.redo_stack.clear();
        self.undo_stack.push(action);
        if self.undo_stack.len() > MAX_UNDO {
            self.undo_stack.remove(0);
        }
    }

    pub(crate) fn sort_groups(&mut self) {
        let field = self.sort_field;
        let ascending = self.sort_ascending;
        let folders_first = self.folders_first;
        let by = self.group_by;
        self.groups.sort_by(|a, b| {
            if by != crate::grouping::GroupBy::None {
                let (ra, rb) = (crate::grouping::rank(&a.primary, by), crate::grouping::rank(&b.primary, by));
                if ra != rb {
                    return ra.cmp(&rb);
                }
            }
            let dir_order = if folders_first { b.primary.is_dir.cmp(&a.primary.is_dir) } else { std::cmp::Ordering::Equal };
            if dir_order != std::cmp::Ordering::Equal {
                return dir_order;
            }
            let ord = match field {
                SortField::Name => fs_ops::natural_cmp(&a.primary.name, &b.primary.name),
                SortField::Modified => a.primary.modified.cmp(&b.primary.modified),
                SortField::Kind => entry_row::kind_label(&a.primary).cmp(&entry_row::kind_label(&b.primary)),
                SortField::Size => a.primary.size.cmp(&b.primary.size),
            };
            if ascending { ord } else { ord.reverse() }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::FreeSpace;

    #[test]
    fn el_espacio_libre_no_pregunta_dos_veces_lo_mismo() {
        let mut f = FreeSpace::default();
        assert_eq!(f.want("/a"), (0, true));
        // Un disco que no contesta no acumula consultas, y no impide preguntar por otra carpeta.
        assert_eq!(f.want("/a"), (0, false));
        assert_eq!(f.want("/b"), (0, true));
        f.arrived("/b".into(), 7);
        assert_eq!(f.want("/b"), (7, false));
        f.stale();
        // Mientras llega lo nuevo se sigue mostrando lo anterior.
        assert_eq!(f.want("/b"), (7, true));
    }
}
