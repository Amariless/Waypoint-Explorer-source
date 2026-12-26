use super::*;

impl AppModel {
    /// Pide la carpeta en OTRO hilo, EN TANDAS (list_dir_progressive) en
    /// vez de esperar la lista completa — pedido real: "al abrir una
    /// carpeta que se demora, el programa actúa como si no hubiera
    /// pasado nada hasta que carga". La carpeta actual (barra de
    /// dirección + pestaña) cambia YA, antes de leer nada, así que se
    /// "entra" a la carpeta de inmediato con el spinner prendido; el
    /// listado viejo se ve hasta que llega la primera tanda de la nueva
    /// (ver load_gen_cleared). `sender.input(...)` es seguro de llamar
    /// desde cualquier hilo. `load_gen` descarta tandas/resultados viejos
    /// si para cuando llegan ya se navegó a otro lado (mismo patrón
    /// "requestId" que ya usaba la versión web). La búsqueda por
    /// contenido (search_dir) no tiene forma progresiva propia — llega
    /// como una única tanda grande, igual que antes.
    /// Guarda la vista de la carpeta actual (lista/grilla, orden y zoom) si la
    /// preferencia está prendida.
    pub(crate) fn remember_current_folder_view(&self) {
        if self.mode != Mode::Folder || !preferences::load().remember_folder_view {
            return;
        }
        waypoint_core::folder_views::set(
            &self.current_path,
            waypoint_core::folder_views::FolderView {
                view: if self.view_mode == ViewMode::List { "list" } else { "grid" }.to_string(),
                sort_field: sort_field_name(self.sort_field).to_string(),
                sort_ascending: self.sort_ascending,
                icon_size: self.icon_size,
                touched: 0,
            },
        );
    }

    /// Al entrar a otra carpeta: aplica la vista que se recordó para ella, o la general
    /// (la última que se eligió en cualquier lado) si no hay ninguna.
    pub(crate) fn apply_folder_view(&mut self, path: &str) {
        let prefs = preferences::load();
        if !prefs.remember_folder_view {
            return;
        }
        let (view, field, asc, size) = match waypoint_core::folder_views::get(path) {
            Some(v) => (v.view, v.sort_field, v.sort_ascending, v.icon_size),
            None => (prefs.view_mode.clone(), prefs.sort_field.clone(), prefs.sort_ascending, prefs.icon_size),
        };
        let new_mode = if view == "grid" { ViewMode::Grid } else { ViewMode::List };
        let new_field = sort_field_from_name(&field);
        let new_size = if size > 0 { size } else if new_mode == ViewMode::Grid { 64 } else { 20 };
        let new_size = if new_mode == ViewMode::Grid { new_size.max(64) } else { new_size };
        if new_mode != self.view_mode {
            self.split_pane.emit(split_pane::SplitPaneMsg::SetViewGrid(new_mode == ViewMode::Grid));
        }
        self.view_mode = new_mode;
        self.sort_field = new_field;
        self.sort_ascending = asc;
        self.icon_size = new_size;
    }

    pub(crate) fn load(&mut self, path: &str, sender: &ComponentSender<Self>) {
        // La papelera no es una carpeta real: current_path vale el literal
        // "Papelera" en ese modo (ver AppMsg::OpenTrash). Pestañas, historial
        // y migas guardan ese literal, así que al volver a él (cambiar de
        // pestaña, atrás, restaurar sesión) hay que reabrir la papelera de
        // verdad en vez de intentar leerlo como carpeta.
        if path.trim_start_matches('/') == "Papelera" || fs_ops::is_trash_location(path) {
            sender.input(AppMsg::OpenTrash);
            return;
        }
        // Pedido real (revisión de comodidad): "la búsqueda se queda
        // pegada al navegar" — un filtro escrito en una carpeta seguía
        // aplicándose en silencio después de ir a otra (marcador, migas
        // de pan, atrás/adelante...), mostrándola casi vacía sin
        // explicación. Solo se limpia al ir a una carpeta DISTINTA —
        // load() también se llama para refrescar la carpeta actual
        // después de una operación (copiar/borrar/renombrar), y ahí SÍ
        // hay que conservar el filtro que el usuario estaba usando.
        if path != self.current_path {
            self.apply_folder_view(path);
            self.swapped_primaries.clear();
            self.search_query.clear();
            self.search_entry_widget.set_text("");
        }
        self.reloading_same_path = path == self.current_path && self.mode == Mode::Folder && !self.groups.is_empty() && self.search_query.trim().is_empty();
        self.load_started = std::time::Instant::now();
        self.load_prev_path = (path != self.current_path && self.mode == Mode::Folder).then(|| self.current_path.clone());
        self.mode = Mode::Folder;
        self.load_gen += 1;
        let gen = self.load_gen;
        self.loading = true;
        self.load_failed = None;
        // Un error de la operación que acaba de terminar (pegar, borrar...) tiene que sobrevivir a la
        // recarga de la misma carpeta; solo se borra al ir a otra carpeta o al refrescar a mano.
        if path != self.current_path {
            self.error = None;
        }
        self.current_path = path.to_string();
        // Al salir de Descargas la grilla tiene que volver YA a su scroller
        // virtualizado (antes del listado nuevo, no después): metida en el panel
        // de apps no virtualiza y una carpeta grande armaba todas sus celdas de
        // golpe (el congelamiento de ~1 s al abrir carpetas grandes).
        self.refresh_installed_apps(sender);
        // Pedido real (revisión de comodidad): "las pestañas abiertas no
        // se restauran entre sesiones" — mantiene al día el snapshot que
        // lee connect_close_request (armado en init(), sin acceso a
        // &self) en CADA navegación real, no solo en los puntos donde se
        // crea/cierra/cambia de pestaña explícitamente — así no hace
        // falta acordarse de llamarlo a mano en cada uno de esos sitios.
        {
            let mut paths: Vec<String> = self.tabs.iter().map(|t| t.path.clone()).collect();
            if let Some(p) = paths.get_mut(self.active_tab) {
                *p = self.current_path.clone();
            }
            *self.open_tabs_snapshot.borrow_mut() = (paths, self.active_tab);
        }
        // El ancla de Shift+clic es un ÍNDICE (ver selection_anchor) —
        // sin resetearla acá, cambiar de carpeta deja un índice de la
        // carpeta VIEJA dando vueltas, que un Shift+clic en la carpeta
        // NUEVA podría usar sin sentido (apuntando a un archivo
        // completamente distinto, o directamente fuera de rango).
        self.selection_anchor.set(None);
        self.rebuild_tab_bar(sender);
        self.rebuild_breadcrumb(sender);
        // Marca la fila correspondiente en la barra lateral como activa
        // (con transición suave) — ver sidebar.rs::SidebarMsg::SetCurrentPath.
        waypoint_core::recents::record_visit(&self.current_path);
        self.sidebar.emit(sidebar::SidebarMsg::SetCurrentPath(self.current_path.clone()));
        if self.tree_visible {
            self.tree_panel.reveal(&self.current_path);
        }

        // Vista virtual de una etiqueta ("etiqueta:Rojo"): todos los archivos con esa etiqueta.
        if let Some(tag) = path.strip_prefix("etiqueta:") {
            self.recursive_total_size = None;
            let (tag, path_owned, s) = (tag.to_string(), path.to_string(), sender.clone());
            let (query, opts) = (self.search_query.clone(), fs_ops::SearchOpts { case_sensitive: self.search_case, regex: self.search_regex });
            std::thread::spawn(move || {
                let list: Vec<EntryMeta> = waypoint_core::tags::paths_with_tag(&tag).iter().filter_map(|p| fs_ops::entry_for_path(p)).collect();
                s.input(AppMsg::RecursiveSizeComputed(gen, list.iter().filter(|e| !e.is_dir).map(|e| e.size).sum()));
                match fs_ops::filter_by_name(list, &query, opts) {
                    Ok(list) => {
                        s.input(AppMsg::DirLoadBatch(gen, list));
                        s.input(AppMsg::DirLoadDone(gen, path_owned, Ok(None)));
                    }
                    Err(e) => s.input(AppMsg::DirLoadDone(gen, path_owned, Err(e))),
                }
            });
            return;
        }

        // Adentro de un comprimido (ver EntryActivatedIndex/GoUp) —
        // "carpeta" virtual, no real. Nada de tamaño recursivo (no tiene
        // sentido recorrer TODO el comprimido cada vez que se entra a una
        // subcarpeta de adentro) ni de watch_dir (notify no entiende
        // rutas "adentro" de un zip) — solo el listado, vía 7z, en un
        // hilo aparte igual que el caso normal de más abajo.
        if let Some((archive_path, internal)) = waypoint_core::archive::parse_virtual_path(path) {
            self.recursive_total_size = None;
            let path_owned = path.to_string();
            let s = sender.clone();
            let (query, opts) = (self.search_query.clone(), fs_ops::SearchOpts { case_sensitive: self.search_case, regex: self.search_regex });
            std::thread::spawn(move || {
                // "7z l" ya trae TODO de una — el tamaño recursivo sale
                // gratis del mismo listado, no hace falta un hilo aparte
                // como en el caso real de abajo.
                let total = waypoint_core::archive::recursive_size(&archive_path, &internal);
                s.input(AppMsg::RecursiveSizeComputed(gen, total));
                let result = waypoint_core::archive::list_archive_dir(&archive_path, &internal).and_then(|list| fs_ops::filter_by_name(list, &query, opts));
                match result {
                    Ok(list) => {
                        s.input(AppMsg::DirLoadBatch(gen, list));
                        s.input(AppMsg::DirLoadDone(gen, path_owned, Ok(None)));
                    }
                    Err(e) => s.input(AppMsg::DirLoadDone(gen, path_owned, Err(e))),
                }
            });
            return;
        }

        // Tamaño recursivo real (subcarpetas incluidas) de la carpeta a la
        // que se está entrando — en un hilo APARTE de la carga normal de
        // arriba (list_dir_progressive), que tiene que responder al toque;
        // recorrer un árbol completo puede tardar. None mientras tanto —
        // status_text() muestra "calculando…" hasta que esto llega.
        self.recursive_total_size = None;
        {
            let path_owned = path.to_string();
            let s = sender.clone();
            std::thread::spawn(move || {
                let total = fs_ops::dir_size_recursive(&path_owned);
                s.input(AppMsg::RecursiveSizeComputed(gen, total));
            });
        }

        // Auto-refresh de verdad — pedido real: "la app parece no estar
        // encontrando a veces archivos nuevos". watch_dir (core/src/
        // watch.rs) ya existía pero nunca se llamaba desde ningún lado
        // — sin esto, un archivo agregado/borrado/renombrado desde AFUERA
        // de esta ventana (otra ventana de Explorador, una descarga
        // terminando, git clonando algo) recién se notaba al navegar de
        // nuevo o apretar F5 a mano. El callback corre en el hilo PROPIO
        // del watcher, no en el de GTK — sender.input(...) es seguro de
        // llamar desde cualquier hilo, mismo criterio que el resto de
        // los hilos de fondo de esta función.
        {
            let s = sender.clone();
            self.dir_watch = waypoint_core::watch::watch_dir(path.to_string(), move |changed_path| {
                s.input(AppMsg::ExternalChangeDetected(changed_path));
            })
            .ok();
        }

        if std::env::var_os("WAYPOINT_DEBUG_TIMING").is_some() {
            eprintln!("[timing] load({path}): parte sincrona {:?}", self.load_started.elapsed());
        }
        let path_owned = path.to_string();
        let search_query = self.search_query.clone();
        let search_recursive = self.search_recursive;
        let search_content = self.search_content;
        let search_global = self.search_global && fs_ops::plocate_available();
        let search_opts = fs_ops::SearchOpts { case_sensitive: self.search_case, regex: self.search_regex };
        let show_hidden = self.show_hidden;
        self.search_cancel_gen.store(gen, std::sync::atomic::Ordering::Relaxed);
        let cancel_gen = self.search_cancel_gen.clone();
        let s = sender.clone();
        let t_load = self.load_started;
        std::thread::spawn(move || {
            if search_query.trim().is_empty() {
                let batch_sender = s.clone();
                let result = fs_ops::list_dir_progressive(path_owned.clone(), |batch| {
                    batch_sender.input(AppMsg::DirLoadBatch(gen, batch));
                });
                if std::env::var_os("WAYPOINT_DEBUG_TIMING").is_some() {
                    eprintln!("[timing] hilo de lectura termino a los {:?}", t_load.elapsed());
                }
                s.input(AppMsg::DirLoadDone(gen, path_owned, result.map(|()| None)));
            } else {
                let cancel = cancel_gen.clone();
                let batch_sender = s.clone();
                if search_global {
                    let result = fs_ops::search_indexed(
                        search_query,
                        show_hidden,
                        search_opts,
                        move || cancel.load(std::sync::atomic::Ordering::Relaxed) != gen,
                        |batch| batch_sender.input(AppMsg::DirLoadBatch(gen, batch)),
                    );
                    match result {
                        Ok(truncated) => {
                            let note = truncated.then(|| "Se muestran los primeros 3000 resultados.".to_string());
                            s.input(AppMsg::DirLoadDone(gen, path_owned, Ok(note)));
                        }
                        Err(e) => s.input(AppMsg::DirLoadDone(gen, path_owned, Err(e))),
                    }
                    return;
                }
                let stopped = move || cancel.load(std::sync::atomic::Ordering::Relaxed) != gen;
                let mut found = 0usize;
                let result = fs_ops::search_dir_progressive(
                    path_owned.clone(),
                    search_query.clone(),
                    search_recursive,
                    search_content,
                    show_hidden,
                    search_opts,
                    &stopped,
                    |batch| {
                        found += batch.len();
                        batch_sender.input(AppMsg::DirLoadBatch(gen, batch));
                    },
                );
                // Sin ningún resultado: se buscan nombres parecidos, por si fue un error al escribir.
                // Con expresiones regulares o distinguiendo mayúsculas se pide exactitud: ahí no.
                if result.is_ok() && found == 0 && !search_opts.regex && !search_opts.case_sensitive {
                    let similar = fs_ops::search_similar(&path_owned, &search_query, search_recursive, show_hidden, &stopped);
                    if !similar.is_empty() {
                        s.input(AppMsg::SearchSimilar(gen));
                        s.input(AppMsg::DirLoadBatch(gen, similar));
                    }
                }
                match result {
                    Ok(truncated) => {
                        let note = truncated.then(|| "Se muestran los primeros 3000 resultados.".to_string());
                        s.input(AppMsg::DirLoadDone(gen, path_owned, Ok(note)));
                    }
                    Err(e) => s.input(AppMsg::DirLoadDone(gen, path_owned, Err(e))),
                }
            }
        });
    }

    /// Filtro común (ocultos + ruido de vista simple) — compartido entre
    /// cada tanda progresiva y la que ya viene de search_dir.
    pub(crate) fn filter_entries(&self, list: Vec<EntryMeta>) -> Vec<EntryMeta> {
        let show_hidden = self.show_hidden;
        let simple_mode = self.simple_mode;
        let at_root = self.current_path == "/";
        let searching = !self.search_query.trim().is_empty();
        let (ft, fs, fd) = (self.filter_type, self.filter_size, self.filter_date);
        let now_ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0);
        list.into_iter()
            .filter(|entry| {
                if searching && !search_filters_match(entry, ft, fs, fd, now_ms) {
                    return false;
                }
                if !(show_hidden || (!entry.dotfile_hidden && !entry.app_hidden)) {
                    return false;
                }
                // Vista simple: resto de descargas a medio bajar, en
                // CUALQUIER carpeta (mismo criterio que la versión web) —
                // no solo en Descargas.
                if simple_mode {
                    // Carpetas a las que el usuario no puede entrar (/boot,
                    // /lost+found...) y las carpetas del sistema en la raíz:
                    // un usuario normal no tiene nada que hacer ahí.
                    if entry.is_dir && !entry.accessible {
                        return false;
                    }
                    if at_root && entry.is_dir && SYSTEM_ROOT_DIRS.contains(&entry.name.as_str()) {
                        return false;
                    }
                    if let Some(ext) = &entry.extension {
                        if NOISE_EXTENSIONS.contains(&ext.to_lowercase().as_str()) {
                            return false;
                        }
                    }
                }
                true
            })
            .collect()
    }

    /// Una tanda progresiva de list_dir_progressive (o la única tanda de
    /// search_dir) — se agrega SIN agrupamiento de relaciones todavía
    /// (compute_groups necesita la lista completa; ver handle_dir_load_done
    /// donde se recalcula de verdad al terminar), cada archivo suelto por
    /// ahora es su propio FileGroup trivial.
    pub(crate) fn handle_dir_load_batch(&mut self, gen: u64, batch: Vec<EntryMeta>) {
        if gen != self.load_gen {
            return; // tanda vieja — se navegó a otro lado mientras tanto
        }
        let first_batch = self.load_gen_cleared != gen;
        if first_batch {
            // Primera tanda de esta carga: recién ACÁ se descarta el
            // listado de la carpeta anterior (no antes, para no parpadear
            // a vacío en una recarga rápida — ver el comentario en load()).
            if !self.reloading_same_path {
                self.groups.clear();
            }
            self.load_flat_entries.clear();
            self.load_gen_cleared = gen;
        }
        self.load_flat_entries.extend(self.filter_entries(batch));
        // populate_active_factory() vacía y VUELVE A CREAR cada fila de la
        // factory entera — repoblar en CADA tanda para una carpeta de
        // miles de archivos es O(n²) de trabajo de verdad en el hilo de
        // GTK (tanda 1: 40 filas, tanda 2: 80 de nuevo, ..., tanda 250:
        // 10.000) y eso SÍ traba la ventana un rato largo — bug real
        // reportado: "el programa todavía se congela al abrir carpetas
        // grandes". Con este límite de tiempo, la ventana se repuebla a lo
        // sumo cada ~120ms sin importar cuántas tandas lleguen mientras
        // tanto (igual se ve progresivo, nada más que no en CADA tanda) —
        // la última tanda siempre repuebla de verdad en handle_dir_load_done,
        // así que el estado final termina completo pase lo que pase acá.
        //
        // Bug real reportado (con medidas reales, no a ciegas): "todas
        // las columnas siguen diciendo ...", reproducido de verdad en
        // una carpeta de ~1800 archivos (Música) — cada vaciado+
        // repoblado de arriba deja las filas recién creadas SIN asignar
        // (GTK difiere el layout real al siguiente tick del reloj de
        // cuadro, no lo hace en el mismo instante) — confirmado
        // imprimiendo el ancho real de una fila JUSTO después de uno de
        // estos repoblados: 2px, contra un mínimo real de 400+. Con
        // cientos de repoblados seguidos (uno cada ~120ms durante varios
        // segundos, una carpeta grande tarda eso en terminar de listar)
        // esa fila "recién nacida sin layout" se alcanza a pintar de
        // verdad más de una vez — de ahí el parpadeo de "..." que
        // reportaba, no solo un flash de un frame. Arriba de
        // PROGRESSIVE_RENDER_LIMIT archivos ya acumulados, esta función
        // deja de repoblar en cada tanda del todo — la carpeta sigue
        // "cargando" (el spinner ya lo indica) pero la lista solo se
        // pinta UNA vez, completa y ya bien asentada, en handle_dir_
        // load_done. Perder el efecto "van apareciendo de a poco" en
        // carpetas así de grandes es mejor trato que un parpadeo
        // constante de varios segundos — folders chicas/medianas (la
        // gran mayoría) ni tocan este límite, siguen viéndose
        // progresivas como siempre.
        const RENDER_THROTTLE: std::time::Duration = std::time::Duration::from_millis(120);
        if !self.reloading_same_path
            && self.load_flat_entries.len() <= PROGRESSIVE_RENDER_LIMIT
            && (first_batch || self.last_batch_render.elapsed() >= RENDER_THROTTLE)
        {
            // Relaciones YA acá, no solo al final (ver el comentario en
            // load_flat_entries) — así "1 canción + lyrics" entra
            // agrupado desde la primera tanda que trae a los dos, en vez
            // de mostrarse separado hasta que termine TODA la carga.
            let t_b = std::time::Instant::now();
            let rules = waypoint_core::relations::list_relation_rules();
            self.groups = waypoint_core::relations::compute_groups(&self.load_flat_entries, &rules);
            if std::env::var_os("WAYPOINT_DEBUG_TIMING").is_some() {
                eprintln!("[timing] tanda: compute_groups({}) {:?}", self.load_flat_entries.len(), t_b.elapsed());
            }
            self.apply_swapped_primaries();
            self.sort_groups();
            let t_r = std::time::Instant::now();
            self.smooth_repopulate(false);
            if std::env::var_os("WAYPOINT_DEBUG_TIMING").is_some() {
                eprintln!("[timing] tanda: repoblado {:?} (a los {:?})", t_r.elapsed(), self.load_started.elapsed());
            }
            self.last_batch_render = std::time::Instant::now();
        }
    }

    /// Alto de las filas de la lista: "compact", "roomy" o el normal (cadena vacía).
    pub(crate) fn apply_density(window: &gtk::Widget, code: &str) {
        window.remove_css_class("density-compact");
        window.remove_css_class("density-roomy");
        match code {
            "compact" => window.add_css_class("density-compact"),
            "roomy" => window.add_css_class("density-roomy"),
            _ => {}
        }
    }

    pub(crate) fn handle_dir_load_done(&mut self, gen: u64, path: String, result: Result<Option<String>, String>, sender: &ComponentSender<Self>) {
        if gen != self.load_gen {
            return; // resultado viejo — se navegó a otro lado mientras tanto
        }
        self.loading = false;
        self.refresh_git(sender);
        // Acá (y no en cada repintado): el disco ya respondió al listar.
        self.here = context_menu::Place::of(&self.current_path);
        a11y::label_icon_buttons(&self.window);
        self.refresh_info_panel();
        // Bug real encontrado (pedido real: "Vídeos... se actualiza en la
        // barra de dirección y en la pestaña... pero no cambia nada en la
        // lista, me deja en la misma en la que estaba"): self.groups solo
        // se vaciaba en handle_dir_load_batch, en la PRIMERA tanda que
        // llegara — pero una carpeta VACÍA no tiene ninguna tanda que
        // enviar (list_dir_progressive nunca llama al callback si no hay
        // entradas), así que ese vaciado nunca pasaba. Acá abajo se
        // recalculaban relaciones sobre self.groups tal cual estuviera —
        // que para una carpeta vacía significaba la lista de la carpeta
        // ANTERIOR, intacta, mostrada como si fuera el contenido de la
        // carpeta nueva. Mismo chequeo load_gen_cleared que ya usa
        // handle_dir_load_batch, así que si YA se vació ahí (carpeta con
        // contenido) esto no hace nada de más.
        if self.load_gen_cleared != gen {
            self.groups.clear();
            self.load_flat_entries.clear();
            self.load_gen_cleared = gen;
        }
        match result {
            Ok(note) => {
                // Recálculo final con la lista PLANA completa acumulada
                // (self.load_flat_entries, no self.groups — self.groups ya
                // viene agrupado desde handle_dir_load_batch, así que
                // "aplanarlo" de vuelta perdería los secundarios que ya
                // quedaron colgados adentro de cada grupo). Los
                // "fantasmas" que agrupe esto quedan colgados en
                // self.groups (accesibles desde "Abrir también") en vez
                // de ocupar su propia fila.
                // Al recargar la misma carpeta (cambió algo adentro, pegar, F5) lo seleccionado
                // sigue seleccionado. Se anota antes de reemplazar la lista.
                let kept: std::collections::HashSet<String> = if self.reloading_same_path {
                    self.selected_entries().into_iter().map(|e| e.path).collect()
                } else {
                    std::collections::HashSet::new()
                };
                let t_f = std::time::Instant::now();
                let rules = waypoint_core::relations::list_relation_rules();
                self.groups = waypoint_core::relations::compute_groups(&self.load_flat_entries, &rules);
                self.apply_swapped_primaries();
                self.sort_groups();
                if std::env::var_os("WAYPOINT_DEBUG_TIMING").is_some() {
                    eprintln!("[timing] final: grupos+orden {:?} (a los {:?})", t_f.elapsed(), self.load_started.elapsed());
                }
                // Ver el comentario grande en smooth_repopulate — esta
                // repoblación FINAL (siempre corre, con TODA la lista ya
                // completa) es tan propensa al parpadeo de "..." como
                // las de carga progresiva, medido de nuevo en Música
                // (~950 archivos).
                self.smooth_repopulate(true);
                if std::env::var_os("WAYPOINT_DEBUG_TIMING").is_some() {
                    eprintln!("[timing] {path}: lista pintada a los {:?} del inicio de la carga ({} filas)", self.load_started.elapsed(), self.groups.len());
                }
                // Repoblar la factory le deja a GTK una selección
                // espontánea en la primera fila (mismo motivo que el
                // Ctrl+X de la vuelta pasada) — CUALQUIER recarga normal
                // de carpeta pasa por acá (Pegar, Eliminar, crear
                // archivo/carpeta...), así que se limpia acá una sola
                // vez para todos esos casos en vez de en cada mensaje
                // por separado. Pedido real: "al pegar un archivo
                // también se selecciona el primer archivo" y "al entrar
                // a una carpeta nueva... se termina seleccionando el
                // primer archivo solo, no importa de qué manera".
                // Diferido (ver deselect_all_deferred) — llamarlo
                // synchrónico acá mismo no alcanzaba, la selección
                // espontánea de GTK gana igual por correr en un paso
                // posterior. SOLO cuando no hay ninguna selección
                // puntual pendiente que restaurar más abajo — si la hay,
                // ESA gana la carrera (ya hace su propio grab_focus
                // synchrónico, que GTK respeta al asentar) y este
                // deselect la pisaría también si corriera igual.
                let pasted: Vec<i32> = std::mem::take(&mut self.paste_select)
                    .iter()
                    .filter_map(|p| self.groups.iter().position(|g| &g.primary.path == p))
                    .map(|i| i as i32)
                    .collect();
                if let Some(&first) = pasted.first() {
                    // Lo recién pegado queda seleccionado y a la vista.
                    let list = match self.view_mode {
                        ViewMode::List => self.list_widget.clone(),
                        ViewMode::Grid => self.grid_list.clone(),
                    };
                    gtk::glib::idle_add_local_once(move || {
                        list.select_only(&pasted);
                        list.focus_index(first);
                    });
                } else if self.pending_rename_after_load.is_none() && self.pending_select_after_load.is_none() && self.pending_select_index_after_load.is_none() {
                    let still_there: Vec<i32> = self.groups.iter().enumerate().filter(|(_, g)| kept.contains(&g.primary.path)).map(|(i, _)| i as i32).collect();
                    if still_there.is_empty() {
                        self.deselect_all_deferred();
                    } else {
                        let list = match self.view_mode {
                            ViewMode::List => self.list_widget.clone(),
                            ViewMode::Grid => self.grid_list.clone(),
                        };
                        gtk::glib::idle_add_local_once(move || list.select_only(&still_there));
                    }
                }

                // Después de borrar, el teclado queda en el lugar de lo borrado.
                if let Some(idx) = self.focus_index_after_load.take() {
                    if !self.groups.is_empty() {
                        let list = match self.view_mode {
                            ViewMode::List => self.list_widget.clone(),
                            ViewMode::Grid => self.grid_list.clone(),
                        };
                        let at = idx.clamp(0, self.groups.len() as i32 - 1);
                        gtk::glib::idle_add_local_once(move || list.keep_focus_at(at));
                    }
                }

                // Recién ahora, con self.groups ya poblado de verdad, se
                // puede entrar en el renombrado in-line de lo que se
                // acaba de crear (Nueva carpeta/Nuevo archivo/plantilla —
                // ver esos mensajes). Antes de esto, la fila todavía no
                // existía como para apuntarle el popover.
                if let Some(new_path) = self.pending_rename_after_load.take() {
                    if let Some(entry) = self.groups.iter().find(|g| g.primary.path == new_path).map(|g| g.primary.clone()) {
                        self.reselect_by_paths(std::slice::from_ref(&new_path));
                        self.start_rename(entry);
                    }
                }
                if let Some(target) = self.pending_select_after_load.take() {
                    self.reselect_by_paths(&[target]);
                }
                if let Some(idx) = self.pending_select_index_after_load.take() {
                    // Clampeado al último índice válido — si se borró
                    // justo el ÚLTIMO archivo de la lista, "el mismo
                    // lugar" ya no existe, así que cae en el que quedó
                    // último (mismo criterio de siempre en este tipo de
                    // UX).
                    if !self.groups.is_empty() {
                        let clamped = idx.min(self.groups.len() as i32 - 1).max(0);
                        match self.view_mode {
                            ViewMode::List => {
                                {
                                    self.list_widget.select_index(clamped);
                                    // Pedido real: "al eliminar un
                                    // archivo, me lleva al inicio de la
                                    // lista, haz que me deje justo donde
                                    // estaba" — select_row SÍ dejaba
                                    // seleccionado el lugar correcto,
                                    // pero repoblar la lista entera
                                    // vuelve a scrollear al TOPE (ver
                                    // populate_active_factory) y nada
                                    // scrolleaba de vuelta hacia la
                                    // selección real — grab_focus le pide
                                    // a GTK que traiga el widget enfocado
                                    // a la vista, que es justo lo que
                                    // hace falta acá.
                                    self.list_widget.focus_index(clamped);
                                }
                            }
                            ViewMode::Grid => {
                                {
                                    self.grid_list.select_index(clamped);
                                    self.grid_list.focus_index(clamped);
                                }
                            }
                        }
                    }
                }

                if let Some(prev) = self.pending_history_push.take() {
                    self.back.push(prev);
                    self.forward.clear();
                }
                if note.is_some() {
                    self.error = note;
                }

                // Miniaturas de video de verdad — pedido real: "los mp4/
                // archivos de video no tienen preview" → "generalo con
                // ffmpegthumbnailer". El filtro (¿es video? ¿ya tiene
                // miniatura cacheada?) corre ACÁ, en el hilo de GTK — es
                // barato, solo mira mime + un stat por archivo, nada de
                // decodificar nada — así el hilo de fondo de abajo solo
                // hace el trabajo de verdad caro (ffmpegthumbnailer,
                // frame real) para los que hacen falta.
                let pending: Vec<String> = self
                    .groups
                    .iter()
                    .flat_map(|g| std::iter::once(&g.primary).chain(g.secondary.iter()))
                    .filter(|e| e.mime.as_deref().is_some_and(|m| m.starts_with("video/")))
                    .filter(|e| waypoint_core::icon_resolve::cached_thumbnail(&e.path).is_none())
                    .map(|e| e.path.clone())
                    .collect();
                if !pending.is_empty() {
                    let s = sender.clone();
                    std::thread::spawn(move || {
                        for video_path in pending {
                            if let Ok(thumb) = waypoint_core::icon_resolve::generate_video_thumbnail(&video_path) {
                                s.input(AppMsg::ThumbnailReady(gen, video_path, thumb));
                            }
                        }
                    });
                }

                // Portadas embebidas de canciones que todavía no están en la
                // caché: se extraen en segundo plano, de a poco (4 hilos), en el
                // orden de la lista, así lo que se ve primero aparece primero.
                // Las que no traen portada quedan marcadas y no se releen.
                let pending_covers: Vec<String> = self
                    .groups
                    .iter()
                    .flat_map(|g| std::iter::once(&g.primary).chain(g.secondary.iter()))
                    .filter(|e| !e.is_dir && e.extension.as_deref().is_some_and(waypoint_core::icon_resolve::is_audio_cover_extension))
                    .map(|e| e.path.clone())
                    .collect();
                if !pending_covers.is_empty() {
                    let workers = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(2).clamp(1, 4);
                    // Cola en orden (se saca del frente), cancelable: si se navega a
                    // otra carpeta (gen distinto) los hilos paran solos.
                    let queue = std::sync::Arc::new(std::sync::Mutex::new(std::collections::VecDeque::from(pending_covers)));
                    let cancel = self.search_cancel_gen.clone();
                    for _ in 0..workers {
                        let queue = queue.clone();
                        let cancel = cancel.clone();
                        let s = sender.clone();
                        std::thread::spawn(move || loop {
                            if cancel.load(std::sync::atomic::Ordering::Relaxed) != gen {
                                break;
                            }
                            let next = queue.lock().ok().and_then(|mut q| q.pop_front());
                            let Some(song) = next else { break };
                            // Se mira acá y no antes: en miles de canciones trababa la ventana.
                            if !waypoint_core::icon_resolve::audio_cover_needs_generation(&song) {
                                continue;
                            }
                            if let Ok(thumb) = waypoint_core::icon_resolve::generate_audio_cover_thumbnail(&song) {
                                s.input(AppMsg::ThumbnailReady(gen, song, thumb));
                            }
                        });
                    }
                }

                // Imágenes en formatos que GTK no decodifica (AVIF, WebP, HEIC,
                // SVG, RAW...): se convierten a PNG chico con las herramientas
                // del sistema, varias en paralelo, sin frenar el listado.
                let pending_tool: Vec<String> = self
                    .groups
                    .iter()
                    .flat_map(|g| std::iter::once(&g.primary).chain(g.secondary.iter()))
                    .filter(|e| !e.is_dir && e.extension.as_deref().is_some_and(waypoint_core::icon_resolve::is_tool_image_extension))
                    .filter(|e| e.icon_path.as_deref().is_none_or(|p| !p.contains("/waypoint-img/")))
                    .map(|e| e.path.clone())
                    .collect();
                if !pending_tool.is_empty() {
                    let workers = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(2).clamp(1, 4);
                    let queue = std::sync::Arc::new(std::sync::Mutex::new(pending_tool));
                    for _ in 0..workers {
                        let queue = queue.clone();
                        let cancel = self.search_cancel_gen.clone();
                        let s = sender.clone();
                        std::thread::spawn(move || loop {
                            if cancel.load(std::sync::atomic::Ordering::Relaxed) != gen {
                                break;
                            }
                            let next = queue.lock().ok().and_then(|mut q| q.pop());
                            let Some(img_path) = next else { break };
                            if let Ok(thumb) = waypoint_core::icon_resolve::generate_tool_thumbnail(&img_path) {
                                s.input(AppMsg::ThumbnailReady(gen, img_path, thumb));
                            }
                        });
                    }
                }

                // Documentos (PDF, Office...): primera página con las herramientas del sistema.
                // Saber si un tipo se puede miniaturizar busca el programa por todo el PATH: una vez
                // por tipo, no por archivo.
                let mut candidates = std::collections::HashMap::new();
                let pending_docs: Vec<(String, Option<String>)> = self
                    .groups
                    .iter()
                    .flat_map(|g| std::iter::once(&g.primary).chain(g.secondary.iter()))
                    .filter(|e| !e.is_dir && e.icon_path.as_deref().is_none_or(|p| !p.contains("/waypoint-doc/")))
                    .filter(|e| e.icon_path.is_none() || e.mime.as_deref() == Some("application/pdf"))
                    .filter(|e| {
                        *candidates
                            .entry((e.mime.as_deref(), e.extension.as_deref()))
                            .or_insert_with(|| waypoint_core::icon_resolve::is_document_thumbnail_candidate(e.mime.as_deref(), e.extension.as_deref()))
                    })
                    .map(|e| (e.path.clone(), e.mime.clone()))
                    .collect();
                if !pending_docs.is_empty() {
                    let queue = std::sync::Arc::new(std::sync::Mutex::new(pending_docs));
                    for _ in 0..2 {
                        let queue = queue.clone();
                        let cancel = self.search_cancel_gen.clone();
                        let s = sender.clone();
                        std::thread::spawn(move || loop {
                            if cancel.load(std::sync::atomic::Ordering::Relaxed) != gen {
                                break;
                            }
                            let next = queue.lock().ok().and_then(|mut q| q.pop());
                            let Some((doc_path, mime)) = next else { break };
                            if let Ok(thumb) = waypoint_core::icon_resolve::generate_document_thumbnail(&doc_path, mime.as_deref()) {
                                s.input(AppMsg::ThumbnailReady(gen, doc_path, thumb));
                            }
                        });
                    }
                }

                // Miniatura embebida de .blend — pedido real: "hay
                // algunos archivos como el de blender que tienen un tipo
                // de preview especial... esta app no lo muestra". Mismo
                // criterio que arriba: filtro barato acá (extensión +
                // ¿ya está cacheada?), el trabajo de verdad (leer y
                // parsear el archivo, a veces descomprimirlo entero)
                // pasa al hilo de fondo. No hace falta mirar el mime acá
                // — la extensión ya alcanza, y evita depender de que
                // mime_guess reconozca ".blend" con algo distintivo.
                let pending_blend: Vec<String> = self
                    .groups
                    .iter()
                    .flat_map(|g| std::iter::once(&g.primary).chain(g.secondary.iter()))
                    .filter(|e| e.extension.as_deref() == Some("blend"))
                    .filter(|e| waypoint_core::icon_resolve::cached_thumbnail(&e.path).is_none())
                    .map(|e| e.path.clone())
                    .collect();
                if !pending_blend.is_empty() {
                    let s = sender.clone();
                    std::thread::spawn(move || {
                        for blend_path in pending_blend {
                            if let Ok(thumb) = waypoint_core::icon_resolve::generate_blend_thumbnail(&blend_path) {
                                s.input(AppMsg::ThumbnailReady(gen, blend_path, thumb));
                            }
                        }
                    });
                }
            }
            Err(e) => {
                let msg = format!("No se pudo abrir '{path}': {e}");
                self.pending_history_push = None;
                // Volver a la carpeta anterior: sin esto la barra de
                // dirección/pestaña quedaban apuntando a la carpeta que
                // falló mientras la lista seguía mostrando la vieja.
                if let Some(prev) = self.load_prev_path.take() {
                    self.load(&prev, sender);
                    self.load_prev_path = None; // evita rebote si la anterior también falla
                    self.error = Some(msg);
                    return;
                }
                // No hay adonde volver (se abrió directo aquí): la vista vacía lo explica.
                // Se repinta, o quedaban a la vista las filas de antes.
                self.smooth_repopulate(true);
                self.load_failed = Some(e);
                self.error = Some(msg);
            }
        }
        self.focus_view_if_lost();
        self.refresh_installed_apps(sender);
        self.rebuild_tab_bar(sender);
    }

    /// El teclado queda en los archivos al arrancar, al cambiar de pestaña, o si lo que lo tenía
    /// ya no se ve (si no, GTK se lo da al botón «Subir» y Enter o las flechas actúan sobre él).
    pub(crate) fn focus_view_if_lost(&mut self) {
        let wanted = std::mem::take(&mut self.focus_view_after_load);
        let lost = gtk::prelude::GtkWindowExt::focus(&self.window).is_none_or(|w| !w.is_mapped());
        if !(wanted || lost) || self.welcome_host.is_visible() || !self.selected_entries().is_empty() {
            return;
        }
        let view = match self.view_mode {
            ViewMode::List => self.list_widget.clone(),
            ViewMode::Grid => self.grid_list.clone(),
        };
        // Después de repintar: antes las filas todavía no existen.
        gtk::glib::idle_add_local_once(move || {
            view.widget().grab_focus();
        });
    }

    /// Llena SOLO la factory de la vista activa (lista o grilla) a partir
    /// de `self.groups`, ya calculado — la otra queda vacía hasta que se
    /// alterne a esa vista (ver SetViewMode). Reduce a la mitad el
    /// trabajo de construir widgets de verdad en carpetas grandes: antes
    /// se armaban las DOS listas siempre, se viera una sola a la vez.
    /// ¿Está `path` marcado para "Cortar" ahora mismo? (Copiar no atenúa
    /// nada — el archivo original sigue intacto ahí, solo Cortar lo dejaría
    /// en otro lado.) Pedido real: "al darle cortar a un archivo, este se
    /// pone gris para indicar eso" — mismo criterio que Windows/Nautilus.
    pub(crate) fn is_cut_path(&self, path: &str) -> bool {
        matches!(&self.clipboard, Some((ClipMode::Cut, paths)) if paths.iter().any(|p| p == path))
    }

    /// `register_size_group`: si hay que recorrer TODAS las filas de la
    /// lista (búsqueda CSS por cada una, ×3 columnas) para sumarlas al
    /// SizeGroup — false en el llamador de las tandas de carga
    /// progresiva (ver handle_dir_load_batch). Bug real reportado, una
    /// vez arreglado el ancho "de arranque" (ver el comentario grande de
    /// column_widths más abajo), TODAVÍA quedaba "...": el recorrido
    /// entero de la lista para el SizeGroup se repetía en CADA tanda de
    /// una carpeta grande (miles de archivos), cada vez más caro a
    /// medida que crecía la lista — eso solo, sumado a docenas de tandas
    /// seguidas, alcanzaba para tapar el hilo de GTK el tiempo
    /// suficiente como para que ni siquiera termine de PINTAR un frame
    /// (confirmado: `.width()` de una fila recién creada da 0 hasta que
    /// GTK hace su propio paso de layout — no es que el valor esté mal,
    /// es que ese paso nunca llega a correr en medio de la ráfaga).
    /// Saltearlo durante la carga progresiva no pierde nada: cada fila
    /// YA nace con el ancho correcto (ver column_widths de verdad, más
    /// abajo) — el SizeGroup sólo hace falta para seguir un arrastre EN
    /// VIVO, y nadie arrastra una columna mientras una carpeta todavía
    /// está cargando. La tanda FINAL (handle_dir_load_done) sí lo hace
    /// una vez, de verdad, dejando todo registrado para cuando haga
    /// falta.
    /// Envoltorio de populate_active_factory que además tapa el
    /// parpadeo real de "..." — bug real reportado varias veces, seguido
    /// buscando la causa hasta el final: medido de nuevo con una
    /// carpeta de ~950 archivos (Música), CADA repoblado real (tanto los
    /// de carga progresiva como el final) deja las filas recién creadas
    /// con 2px de ancho (GTK todavía no corrió su paso de layout, que
    /// queda diferido al siguiente tick del reloj de cuadro — no es un
    /// valor mal calculado, es que ese paso nunca llegó a correr antes
    /// de que algo lo mida/pinte) — confirmado que esto pasa desde tan
    /// solo ~40 filas, no únicamente en repoblados gigantes.
    ///
    /// Con folders chicas (la gran mayoría, ver SMOOTH_THRESHOLD) este
    /// paso extra ni se nota (populate_active_factory ya termina y
    /// GTK ya asignó todo antes de que el usuario pueda ver nada) —
    /// agregarle SIEMPRE la ocultación de acá metería un retraso
    /// artificial en la navegación más común, así que solo entra en
    /// juego arriba de ese umbral. Para folders grandes: la lista se
    /// pone invisible por OPACIDAD (nunca por visibilidad — un widget
    /// invisible en GTK4 deja de recibir layout del todo, lo que solo
    /// movería este mismo problema a cuando se lo vuelve a mostrar,
    /// nunca lo resolvería) justo antes de repoblar, y un token
    /// compartido (render_smooth_token) decide si esta invocación en
    /// particular sigue siendo la más reciente al momento de revelarla
    /// de nuevo — sin esto, un repoblado nuevo que llega DURANTE la
    /// espera de uno viejo (carga progresiva real: pasa seguido) podría
    /// revelar la lista de vuelta ANTES de que el repoblado nuevo
    /// termine de asentarse, mostrando el mismo parpadeo que se está
    /// tratando de evitar.
    /// Limpia la selección real DESPUÉS de que GTK termine su propio
    /// ciclo de layout — bug real reportado: "al hacer muchas acciones,
    /// se termina seleccionando el primer archivo solo (entrar a una
    /// carpeta nueva, regresar de una carpeta, cambiar de orden/vista/
    /// zoom, etc.) no importa de qué manera". Repoblar la ListBox/
    /// FlowBox entera (smooth_repopulate/populate_active_factory) le
    /// deja a GTK una selección REAL (no solo un anillo de foco) en la
    /// primera fila nueva — llamar unselect_all() en el mismo instante
    /// synchrónico que repuebla NO alcanza: esa selección espontánea de
    /// GTK se asigna en un paso posterior (foco/layout diferido al
    /// siguiente ciclo del bucle principal), así que pisa cualquier
    /// unselect_all() que haya corrido ANTES — mismo patrón de timing ya
    /// encontrado con el recuadro de renombrado y la selección de texto
    /// del rename. Diferir el unselect_all acá (glib::idle_add_local_
    /// once) hace que corra DESPUÉS de esa asignación espontánea, no
    /// antes, así que gana de verdad.
    pub(crate) fn deselect_all_deferred(&self) {
        let list_widget = self.list_widget.clone();
        let grid_list = self.grid_list.clone();
        gtk::glib::idle_add_local_once(move || {
            list_widget.unselect_all();
            grid_list.unselect_all();
        });
    }

    /// Las listas virtualizadas no parpadean (solo arman las filas visibles y
    /// repintan lo que cambió), así que ya no hace falta ocultar nada.
    pub(crate) fn smooth_repopulate(&mut self, register_size_group: bool) {
        self.populate_active_factory(register_size_group);
    }

    /// Pone la vista activa al día con `self.groups`. `sync` compara con lo que
    /// ya hay y toca solo lo que cambió (borrar, agregar, llegó una miniatura,
    /// "cortar"...), así que se conserva el scroll y la selección de lo que no
    /// cambió. La vista que no se ve se vacía para no ocupar memoria.
    pub(crate) fn populate_active_factory(&mut self, _register_size_group: bool) {
        let t_pop = std::time::Instant::now();
        let icon_size = self.icon_size;
        let is_cut = |path: &str| self.is_cut_path(path);
        let searching = self.mode == Mode::Folder && !self.search_query.trim().is_empty();
        // La marca de Git del archivo principal o, si no tiene, la de los que agrupa.
        let git_mark = |g: &waypoint_core::relations::FileGroup| {
            self.git.mark(&self.current_path, &g.primary.path, &g.primary.name).or_else(|| {
                g.secondary.iter().find_map(|e| self.git.mark(&self.current_path, &e.path, &e.name).filter(|m| *m != gitmarks::Mark::Ignored))
            })
        };
        let rows: Vec<vlist::RowData> = self
            .groups
            .iter()
            .map(|g| vlist::RowData { entry: g.primary.clone(), secondary_count: g.secondary.len(), cut: is_cut(&g.primary.path), subpath: if searching { relative_parent(&self.current_path, &g.primary.path) } else { None }, git: git_mark(g) })
            .collect();
        match self.view_mode {
            ViewMode::List => {
                self.list_widget.sync(rows, icon_size);
                if self.rendered_view == Some(ViewMode::Grid) {
                    self.grid_list.clear();
                }
            }
            ViewMode::Grid => {
                self.grid_list.sync(rows, icon_size);
                if self.rendered_view == Some(ViewMode::List) {
                    self.list_widget.clear();
                }
            }
        }
        self.rendered_view = Some(self.view_mode);
        if std::env::var_os("WAYPOINT_DEBUG_TIMING").is_some() {
            eprintln!("[timing] populate_active_factory total {:?}", t_pop.elapsed());
        }
    }
}
