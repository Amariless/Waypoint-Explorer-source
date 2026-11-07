use super::*;

impl AppModel {
    /// Abre una entrada del listado: carpeta → navegar, comprimido → entrar
    /// a navegarlo como carpeta virtual, archivo adentro de un comprimido →
    /// extraer a temp y abrir, lo demás → abrir con la app asociada.
    pub(crate) fn activate_entry(&mut self, entry: EntryMeta, sender: &ComponentSender<Self>) {
        // Ventana anti-duplicados (ver el comentario del campo
        // last_activation): misma ruta activada de nuevo dentro de 500ms
        // se ignora — un triple clic es DOS activaciones para GTK, no una.
        const ACTIVATION_DEBOUNCE: std::time::Duration = std::time::Duration::from_millis(500);
        if let Some((when, path)) = &self.last_activation {
            if *path == entry.path && when.elapsed() < ACTIVATION_DEBOUNCE {
                return;
            }
        }
        self.last_activation = Some((std::time::Instant::now(), entry.path.clone()));
        if entry.is_dir {
            self.navigate(entry.path, sender);
        } else if let Some((archive_path, internal)) = waypoint_core::archive::parse_virtual_path(&entry.path) {
            // Archivo ADENTRO de un comprimido — pedido real:
            // "sin estar abriendo ventanas extras de otras
            // apps". Se extrae solo ESE archivo a un temp
            // propio y se abre igual que cualquier otro (el
            // "Abrir" real corre sobre la copia extraída, no
            // hay forma de editar directo adentro de un zip).
            match waypoint_core::archive::extract_single_to_temp(&archive_path, &internal) {
                Ok(real_path) => {
                    let _ = fs_ops::open_path(real_path);
                }
                Err(e) => self.error = Some(format!("No se pudo extraer para abrir: {e}")),
            }
        } else if waypoint_core::archive::is_archive_extension(&entry.path) {
            // Pedido real: "poder acceder a ellos como
            // carpetas" — doble clic en un .zip/.7z/etc ya NO
            // abre una app externa (Ark/File Roller), entra
            // a navegarlo acá mismo, como una carpeta más.
            self.navigate(waypoint_core::archive::make_virtual_root(&entry.path), sender);
        } else if Self::is_executable_script(&entry.path) {
            // Script con el permiso de ejecución puesto: preguntar si se corre o se abre como texto.
            let (run_path, open_path) = (entry.path.clone(), entry.path.clone());
            dialogs::confirm_two_choices(
                &self.window,
                crate::i18n::tr("Archivo ejecutable"),
                &crate::i18n::tr_dyn(&format!("«{}» es un script ejecutable. ¿Qué querés hacer?", entry.name)),
                crate::i18n::tr("Ejecutar en terminal"),
                move || {
                    let _ = waypoint_core::terminal::run_in_terminal(run_path.clone());
                },
                crate::i18n::tr("Abrir como texto"),
                move || {
                    let _ = fs_ops::open_path(open_path.clone());
                },
            );
        } else {
            let _ = fs_ops::open_path(entry.path);
        }
    }

    /// `.sh`/`.py`/`.pl`... con el bit de ejecución (los que ya traen el permiso).
    pub(crate) fn is_executable_script(path: &str) -> bool {
        use std::os::unix::fs::PermissionsExt;
        let p = std::path::Path::new(path);
        let script = p.extension().and_then(|e| e.to_str()).map(|e| matches!(e.to_lowercase().as_str(), "sh" | "bash" | "py" | "pl" | "rb")).unwrap_or(false);
        script && std::fs::metadata(p).map(|m| m.is_file() && m.permissions().mode() & 0o111 != 0).unwrap_or(false)
    }

    /// Navegación "de verdad" — a diferencia de `load` (que solo relee y
    /// pinta), esta además mete la carpeta actual en el historial y vacía
    /// "adelante" (como cualquier navegador: ir a algo nuevo invalida el
    /// "adelante" que hubiera quedado de una vuelta atrás anterior).
    pub(crate) fn navigate(&mut self, path: String, sender: &ComponentSender<Self>) {
        if path == self.current_path {
            return;
        }
        // A diferencia de antes, load() ya no termina en el momento de
        // volver de esta función (corre en otro hilo) — así que no
        // podemos chequear self.error acá para decidir si empujar al
        // historial. Se deja anotado qué empujar, y DirLoaded lo aplica
        // recién cuando (y si) la carga de VERDAD termina bien.
        if path.trim_start_matches('/') == "Papelera" || fs_ops::is_trash_location(&path) {
            self.back.push(self.current_path.clone());
            self.forward.clear();
        } else {
            self.pending_history_push = Some(self.current_path.clone());
        }
        self.load(&path, sender);
    }

    pub(crate) fn confirm_delete(&self, paths: Vec<String>, sender: &ComponentSender<Self>) {
        let s = sender.clone();
        let n = paths.len();
        // Adentro de un comprimido no hay papelera — 7z borra la entrada
        // de una, sin red de seguridad — así que el aviso tiene que
        // decirlo distinto (bug real evitado a propósito: el mensaje
        // viejo decía "va a la papelera" para TODO, lo cual es falso
        // acá y podría hacer que alguien borre algo pensando que puede
        // recuperarlo después).
        let is_virtual = paths.first().is_some_and(|p| waypoint_core::archive::parse_virtual_path(p).is_some());
        let name = std::path::Path::new(&paths[0]).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let msg = match (is_virtual, n) {
            (true, 1) => format!("'{name}' se va a borrar del comprimido. Esto NO se puede deshacer. ¿Continuar?"),
            (true, _) => format!("{n} ítems se van a borrar del comprimido. Esto NO se puede deshacer. ¿Continuar?"),
            (false, 1) => format!("'{name}' va a la papelera. ¿Continuar?"),
            (false, _) => format!("{n} ítems van a la papelera. ¿Continuar?"),
        };
        dialogs::confirm(&self.window, "Eliminar", &msg, "Eliminar", true, move || {
            s.input(AppMsg::PerformDelete(paths.clone()));
        });
    }

    pub(crate) fn delete_paths(&mut self, paths: Vec<String>, sender: &ComponentSender<Self>) {
        // Menor índice entre lo que se va a borrar — ANTES de borrar
        // nada, mientras self.groups todavía refleja el estado viejo.
        // Ver el comentario grande en pending_select_index_after_load.
        let min_index = self
            .groups
            .iter()
            .position(|g| paths.iter().any(|p| p == &g.primary.path))
            .map(|i| i as i32);
        // Para deshacer (Ctrl+Z) — (nombre, carpeta padre ORIGINAL) de
        // cada ítem, para restore_trash_item. Solo tiene sentido para
        // archivos/carpetas REALES — adentro de un comprimido no hay
        // papelera de por medio.
        let is_virtual = paths.first().is_some_and(|p| waypoint_core::archive::parse_virtual_path(p).is_some());
        let undo_items: Vec<(String, String)> = if is_virtual {
            Vec::new()
        } else {
            paths
                .iter()
                .filter_map(|p| {
                    let path = std::path::Path::new(p);
                    let name = path.file_name()?.to_string_lossy().to_string();
                    let parent = path.parent()?.to_string_lossy().to_string();
                    Some((name, parent))
                })
                .collect()
        };
        // Corre en un hilo aparte — revisión a fondo: borrar muchos
        // archivos/una carpeta grande trababa la ventana entera mientras
        // el sistema movía todo a la papelera.
        let s = sender.clone();
        std::thread::spawn(move || {
            // Si el primero es virtual, TODOS lo son y del MISMO
            // comprimido — no se puede estar parado en dos carpetas
            // (reales o virtuales) a la vez, así que la selección entera
            // viene de la carpeta actual.
            let result = match paths.first().and_then(|p| waypoint_core::archive::parse_virtual_path(p)) {
                Some((archive_path, _)) => {
                    let internals: Vec<String> = paths.iter().filter_map(|p| waypoint_core::archive::parse_virtual_path(p)).map(|(_, i)| i).collect();
                    waypoint_core::archive::delete_entries(&archive_path, &internals)
                }
                None => match fs_ops::delete_to_trash(paths.clone()) {
                    // Lugar sin papelera (red, MTP, kio-fuse...): en vez de un
                    // error críptico, se ofrece borrar para siempre (con aviso).
                    Err(e) if fs_ops::trash_unsupported_error(&e) => {
                        s.input(AppMsg::DeleteNoTrash(paths));
                        return;
                    }
                    r => r,
                },
            };
            s.input(AppMsg::DeleteDone(result, min_index, undo_items));
        });
    }

    /// "Abrir también: X" por cada archivo agrupado con la fila `idx`
    /// (ver relations.rs/compute_groups) — vacío si esa fila no tiene
    /// nada agrupado, tope de 5 para no reventar el menú si algún día
    /// hay una regla rara que agrupe 30 archivos.
    pub(crate) fn fill_secondary_menu(&self, idx: i32, sender: &ComponentSender<Self>) {
        while let Some(c) = self.secondary_menu_host.first_child() {
            self.secondary_menu_host.remove(&c);
        }
        let Some(group) = self.groups.get(idx as usize) else { return };
        // Si este grupo ya tiene un principal intercambiado, ofrecer volver al original.
        if self.swapped_primaries.contains(&group.primary.path) {
            let btn = gtk::Button::builder().label(crate::i18n::tr("Volver al archivo principal original")).css_classes(["flat"]).build();
            btn.set_halign(gtk::Align::Fill);
            btn.child().unwrap().set_halign(gtk::Align::Start);
            let s = sender.clone();
            let popover_ref = self.context_popover.clone();
            let path = group.primary.path.clone();
            btn.connect_clicked(move |_| {
                popover_ref.popdown();
                s.input(AppMsg::SwapPrimary(path.clone()));
            });
            self.secondary_menu_host.append(&btn);
        }
        for sec in group.secondary.iter().take(5) {
            let swap_btn = gtk::Button::builder().label(format!("Mostrar como principal: {}", sec.name)).css_classes(["flat"]).build();
            swap_btn.set_halign(gtk::Align::Fill);
            swap_btn.child().unwrap().set_halign(gtk::Align::Start);
            {
                let s = sender.clone();
                let popover_ref = self.context_popover.clone();
                let path = sec.path.clone();
                swap_btn.connect_clicked(move |_| {
                    popover_ref.popdown();
                    s.input(AppMsg::SwapPrimary(path.clone()));
                });
            }
            self.secondary_menu_host.append(&swap_btn);
            let btn = gtk::Button::builder().label(format!("Abrir también: {}", sec.name)).css_classes(["flat"]).build();
            btn.set_halign(gtk::Align::Fill);
            btn.child().unwrap().set_halign(gtk::Align::Start);
            let s = sender.clone();
            let popover_ref = self.context_popover.clone();
            let path = sec.path.clone();
            btn.connect_clicked(move |_| {
                popover_ref.popdown();
                s.input(AppMsg::OpenSecondary(path.clone()));
            });
            self.secondary_menu_host.append(&btn);
        }
        if !group.secondary.is_empty() {
            self.secondary_menu_host.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        }
    }

    /// Mismo criterio que selected_paths_cascaded pero para el menú
    /// contextual de UN archivo puntual (context_idx) — mismo bug real:
    /// "Cortar"/"Copiar" desde el clic derecho tampoco miraban cascade_*
    /// del grupo, solo mandaban el archivo clickeado.
    pub(crate) fn context_paths_cascaded(&self, cascade: impl Fn(&waypoint_core::relations::FileGroup) -> bool) -> Vec<String> {
        let Some(idx) = self.context_idx else { return Vec::new() };
        let Some(g) = self.groups.get(idx as usize) else { return Vec::new() };
        let mut out = vec![g.primary.path.clone()];
        if cascade(g) {
            out.extend(g.secondary.iter().map(|e| e.path.clone()));
        }
        out
    }

    /// A qué archivos se aplica una etiqueta: toda la selección si el clic derecho cayó sobre algo
    /// seleccionado, y si no, solo el archivo clicado.
    pub(crate) fn tag_targets(&self) -> Vec<String> {
        let Some(ctx) = self.context_entry() else { return Vec::new() };
        let sel = self.selected_entries();
        if sel.len() > 1 && sel.iter().any(|e| e.path == ctx.path) {
            sel.into_iter().map(|e| e.path).collect()
        } else {
            vec![ctx.path]
        }
    }

    pub(crate) fn context_entry(&self) -> Option<EntryMeta> {
        let idx = self.context_idx?;
        // self.groups vale para las dos vistas por igual — self.entries
        // solo tiene contenido de verdad cuando la vista activa es la
        // lista (ver populate_active_factory), así que no sirve como
        // única fuente acá.
        self.groups.get(idx as usize).map(|g| g.primary.clone())
    }

    /// Todas las filas resaltadas ahora mismo en el listado (selección
    /// múltiple real, Ctrl/Shift+clic) — usado por copiar/cortar/F2/Supr.
    /// Solo tiene sentido en vista de lista: la grilla no tiene selección
    /// (Gtk::SelectionMode::None), mismo alcance de siempre.
    pub(crate) fn selected_entries(&self) -> Vec<EntryMeta> {
        // Antes solo miraba list_widget — Eliminar/Renombrar/Copiar/Cortar
        // por atajo de teclado no encontraban nada seleccionado estando en
        // vista de GRILLA (bug real, encontrado de paso arreglando el
        // reselect de más abajo).
        match self.view_mode {
            ViewMode::List => self.list_widget.selected_indices().into_iter().filter_map(|i| self.groups.get(i).map(|g| g.primary.clone())).collect(),
            ViewMode::Grid => self.grid_list.selected_indices().into_iter().filter_map(|i| self.groups.get(i).map(|g| g.primary.clone())).collect(),
        }
    }

    /// Los FileGroup completos (no solo el "principal") de las filas
    /// seleccionadas — hace falta para poder mirar secondary/cascade_*
    /// de cada uno, cosa que selected_entries() (de arriba) tira a la
    /// basura.
    pub(crate) fn selected_groups(&self) -> Vec<&waypoint_core::relations::FileGroup> {
        match self.view_mode {
            ViewMode::List => self.list_widget.selected_indices().into_iter().filter_map(|i| self.groups.get(i)).collect(),
            ViewMode::Grid => self.grid_list.selected_indices().into_iter().filter_map(|i| self.groups.get(i)).collect(),
        }
    }

    /// Rutas seleccionadas, expandidas con los "fantasmas" agrupados
    /// (secondary) cuyo grupo tenga la cascada correspondiente activa —
    /// bug real encontrado (pedido real: "asegúrate de que los archivos
    /// linkeados nunca se puedan separar... y sí, tengo activo el check
    /// de eliminar junto al archivo principal"): las casillas "eliminar/
    /// mover los agrupados junto con el principal" del editor de reglas
    /// (rules_dialog.rs) se guardaban bien pero NUNCA se leían acá —
    /// Eliminar y Cortar/Copiar solo operaban sobre el "principal" de
    /// cada fila seleccionada, dejando atrás cualquier fantasma
    /// (.blend1, texturas...) sin importar qué tuviera tildado la regla.
    pub(crate) fn selected_paths_cascaded(&self, cascade: impl Fn(&waypoint_core::relations::FileGroup) -> bool) -> Vec<String> {
        let mut out = Vec::new();
        for g in self.selected_groups() {
            out.push(g.primary.path.clone());
            if cascade(g) {
                out.extend(g.secondary.iter().map(|e| e.path.clone()));
            }
        }
        out
    }

    /// Vuelve a seleccionar exactamente estas rutas — pedido real: "al
    /// hacer Ctrl+X se selecciona automáticamente el primer archivo de la
    /// lista". repoblar la factory entera (populate_active_factory, para
    /// que se note el atenuado de "Cortar" al toque) le hace perder a GTK
    /// la selección real y termina posando el foco/selección en la
    /// primera fila nueva — esto la restaura a mano después, con el lindo
    /// efecto secundario de que el archivo cortado se ve además
    /// seleccionado (como en cualquier explorador de archivos), no solo
    /// atenuado.
    pub(crate) fn reselect_by_paths(&mut self, paths: &[String]) {
        self.list_widget.unselect_all();
        self.grid_list.unselect_all();
        for (i, group) in self.groups.iter().enumerate() {
            if !paths.iter().any(|p| p == &group.primary.path) {
                continue;
            }
            match self.view_mode {
                ViewMode::List => {
                    self.list_widget.select_index(i as i32);
                    // Mismo motivo que en pending_select_index_after_
                    // load — sin esto, "atrás/adelante/subir" deja
                    // seleccionada la carpeta correcta pero el
                    // scroll se queda arriba del todo si esa fila no
                    // era de las primeras visibles.
                    self.list_widget.focus_index(i as i32);
                }
                ViewMode::Grid => {
                    {
                        self.grid_list.select_index(i as i32);
                        self.grid_list.focus_index(i as i32);
                    }
                }
            }
        }
    }

    /// In-line, sobre la fila/ítem de verdad — pedido real (repetido):
    /// "no quiero que se cree una nueva caja para poner el nombre,
    /// quiero editar en el mismo nombre que ya estaba ahí, no abajo de
    /// él". rename_entry se posiciona con las coordenadas/tamaño REALES
    /// del Label del nombre (encontrado por su clase CSS 'row-name-
    /// label'/'grid-name-label', ver entry_row.rs/grid_entry_row.rs) —
    /// pixel a pixel, no un rectángulo calculado a mano ni un Popover
    /// adyacente (ver el comentario grande en reparent_rename_entry_to_
    /// active_view/init() sobre por qué el Popover nunca iba a lograr
    /// esto).
    /// F2/"Renombrar" — un solo archivo seleccionado sigue usando el
    /// renombrado in-line de siempre (start_rename); con varios, abre el
    /// diálogo de renombrado en lote. Pedido real (revisión a fondo de
    /// UX): "no hay renombrado en lote" — antes esto SIEMPRE renombraba
    /// nomás el primero de la selección, ignorando el resto en silencio.
    /// Mismo `selected_entries()` para ContextRename y RenameSelected —
    /// ContextMenuAt ya deja la selección real en el estado correcto
    /// ("solo esta fila" si se clickeó algo suelto, "la selección
    /// entera" si se clickeó dentro de una ya armada), así que no hace
    /// falta un camino aparte para el clic derecho.
    /// Renombra (real o adentro de un comprimido) y, si salió bien Y no
    /// era una ruta virtual, graba el Ctrl+Z correspondiente — mismo
    /// resultado que antes en self.error si falla, solo que ahora
    /// también deja algo para deshacer si no.
    pub(crate) fn perform_rename_and_record_undo(&mut self, path: String, new_name: String) {
        let is_virtual = waypoint_core::archive::parse_virtual_path(&path).is_some();
        // Archivos relacionados (secundarios del grupo): se renombran junto
        // con el principal conservando lo que sigue al nombre base
        // ("modelo.blend1" -> "nuevo.blend1"). Si alguno choca con un
        // archivo existente, se deja como está.
        let mut related: Vec<(String, String)> = Vec::new();
        if !is_virtual {
            if let Some(group) = self.groups.iter().find(|g| g.primary.path == path) {
                let old_stem = std::path::Path::new(&path).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                let new_stem = std::path::Path::new(&new_name).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                if !old_stem.is_empty() && !new_stem.is_empty() && old_stem != new_stem {
                    for sec in &group.secondary {
                        if let Some(rest) = sec.name.strip_prefix(&old_stem) {
                            related.push((sec.path.clone(), format!("{new_stem}{rest}")));
                        }
                    }
                }
            }
        }
        match rename_path_maybe_virtual(path.clone(), new_name) {
            Ok(new_path) => {
                for (sec_path, sec_new_name) in related {
                    let _ = fs_ops::rename_path(sec_path, sec_new_name);
                }
                if !is_virtual {
                    self.push_undo(UndoAction::Rename { old_path: path, new_path });
                }
            }
            Err(e) => self.error = Some(format!("No se pudo renombrar: {e}")),
        }
    }

    pub(crate) fn start_rename_or_batch(&mut self, sender: &ComponentSender<Self>) {
        let entries = self.selected_entries();
        match entries.len() {
            0 => {}
            1 => self.start_rename(entries.into_iter().next().unwrap()),
            _ => {
                let paths: Vec<String> = entries.iter().map(|e| e.path.clone()).collect();
                // El renombrado en lote no sabe de rutas virtuales (adentro
                // de un comprimido) — mismo alcance que unique_dest/rename_path.
                if paths.iter().any(|p| waypoint_core::archive::parse_virtual_path(p).is_some()) {
                    self.error = Some("El renombrado en lote no funciona adentro de un comprimido".to_string());
                    return;
                }
                let s = sender.clone();
                dialogs::batch_rename(&self.window, paths.clone(), move |rule| {
                    s.input(AppMsg::PerformBatchRename(paths.clone(), rule));
                });
            }
        }
    }

    pub(crate) fn start_rename(&mut self, entry: EntryMeta) {
        vlist::set_tooltips_enabled(false);
        self.renaming_path = Some(entry.path.clone());
        self.renaming_is_dir = entry.is_dir;
        // Buffer NUEVO en cada renombrado: GtkTextView valida las alturas de
        // línea de forma diferida, así que reusar el buffer dejaba la altura
        // del nombre anterior (varias líneas) en la caja del siguiente.
        self.rename_entry.set_buffer(Some(&gtk::TextBuffer::new(None)));
        self.rename_entry.set_size_request(-1, -1);
        self.rename_entry.buffer().set_text(&entry.name);
        // Justificación del texto como el Label que reemplaza: centrado en
        // grilla, izquierda en lista (los Labels lo tienen así en las
        // factories).
        {
            let buf = self.rename_entry.buffer();
            buf.remove_all_tags(&buf.start_iter(), &buf.end_iter());
            if self.view_mode == ViewMode::Grid {
                let tag = buf.tag_table().lookup("rename-center").unwrap_or_else(|| {
                    buf.create_tag(Some("rename-center"), &[("justification", &gtk::Justification::Center)])
                        .expect("tag recién creado existe")
                });
                buf.apply_tag(&tag, &buf.start_iter(), &buf.end_iter());
            }
        }

        self.reparent_rename_entry_to_active_view();
        let Some(idx) = self.groups.iter().position(|g| g.primary.path == entry.path) else {
            // No está en self.groups — no hay ninguna fila que le
            // corresponda, cancelar en vez de dejar el Entry flotando.
            self.renaming_path = None;
            return;
        };

        // Bug real reportado: "la barra del nombre... aparece siempre en
        // la posición del primer archivo, a pesar de que por lo general
        // este no se crea ahí". Causa real: justo antes de esto,
        // smooth_repopulate() acaba de re-llenar la ListBox/FlowBox
        // entera para reflejar la nueva carpeta/archivo — hasta que GTK
        // no corra un ciclo de layout de verdad, CUALQUIER fila que se
        // le pregunte devuelve una posición ~(0,0) por translate_
        // coordinates (todavía sin asignar), así que el cálculo de más
        // abajo terminaba anclando el Entry siempre en la esquina donde
        // cae la fila 0 — sin importar cuál fuera el índice real. Mismo
        // patrón que ya usa icon_theme_dialog.rs para un problema
        // parecido (armar recién en el tick siguiente, no en el mismo).
        let view_mode = self.view_mode;
        let list_widget = self.list_widget.clone();
        if view_mode == ViewMode::List {
            // Lista virtualizada: la fila tiene que estar en pantalla para existir.
            list_widget.scroll_to_index(idx as i32);
        }
        if view_mode == ViewMode::Grid {
            self.grid_list.scroll_to_index(idx as i32);
        }
        let grid_list = self.grid_list.clone();
        let list_overlay = self.list_overlay.clone();
        let grid_overlay = self.grid_overlay.clone();
        let rename_entry = self.rename_entry.clone();
        let rename_scroller = self.rename_scroller.clone();
        let sel_state = self.rename_sel_state.clone();
        let rename_hidden_label = self.rename_hidden_label.clone();
        let _entry_name = entry.name.clone();
        sel_state.set(0);
        // Bug real reportado: "al darle F2 o renombrar a un archivo que no
        // está al principio (por lo que se tuvo que hacer scroll para llegar
        // a él), no cambia el nombre sino que simplemente lo lleva a uno al
        // inicio de la carpeta". Era el mismo bug del comentario viejo de
        // abajo PERO EN OTRA CARRERA: el idle corre ANTES del ciclo de
        // layout del frame (el layout corre en el tick del reloj de cuadro,
        // no en los idles) — con la grilla nueva (alto reservado de 3
        // renglones por nombre, celdas sin estirar) la fila seguía sin
        // asignar en el idle y translate_coordinates volvía a dar ~(0,0):
        // el Entry anclaba arriba y grab_focus SCROLLEABA AL PRINCIPIO. El
        // posicionamiento corre ahora en un TICK CALLBACK del overlay — los
        // ticks corren DESPUÉS de medir/asignar el frame — y espera (hasta
        // ~30 frames) a que la fila tenga ancho real.
        //
        // Bug real reportado: "la caja para renombrar se ve algo extraña,
        // muy grande y como que no está bien adaptada realmente a la caja,
        // por lo que en archivos con nombres largos uno solo ve el final".
        // Causa: halign Start (líneas de arriba) hace que el Overlay le dé
        // al Entry su tamaño NATURAL — y el natural de un Entry es el texto
        // COMPLETO sin cortar: con un nombre largo la caja se inflaba a
        // varios cientos de px y salía disparada fuera de la celda. El
        // natural se CAPA a lo que mide el Label real: width_chars/max_
        // width_chars calculados con el ancho de carácter aproximado de la
        // fuente del Entry.
        let list_overlay_cb = list_overlay.clone();
        let grid_overlay_cb = grid_overlay.clone();
        let frame_guard = std::rc::Rc::new(std::cell::Cell::new(0u32));
        // REGRESIÓN corregida acá: el tick callback estaba SIEMPRE sobre
        // list_overlay — pero los tick callbacks solo corren mientras el
        // widget está MAPEADO, y en vista de grilla ese overlay está
        // oculto: el callback nunca corría, el Entry nunca se mostraba y
        // el renombrado entero quedaba muerto (F2 y menú). El tick va sobre
        // el overlay de la VISTA ACTIVA.
        let tick_overlay = match view_mode {
            ViewMode::List => list_overlay.clone(),
            ViewMode::Grid => grid_overlay.clone(),
        };
        tick_overlay.add_tick_callback(move |_, _| {
            frame_guard.set(frame_guard.get() + 1);
            if frame_guard.get() > 30 {
                return gtk::glib::ControlFlow::Break; // la fila nunca se asignó — rendirse
            }
            let target = match view_mode {
                ViewMode::List => list_widget.name_label_at(idx as i32).map(|label| (label, list_overlay_cb.clone())),
                ViewMode::Grid => grid_list.name_label_at(idx as i32).map(|label| (label, grid_overlay_cb.clone())),
            };
            let Some((label, overlay)) = target else {
                // En la lista virtualizada la fila puede tardar unos cuadros en
                // armarse después del scroll_to; el tope de 30 cuadros de arriba corta.
                return gtk::glib::ControlFlow::Continue;
            };
            // Filas recién creadas sin asignar: ancho 0/2px — esperar al
            // layout real (tope 30 frames por si la fila nunca llega).
            if label.width() < 2 {
                return gtk::glib::ControlFlow::Continue;
            }
            let (x, y) = label.translate_coordinates(&overlay, 0.0, 0.0).unwrap_or((0.0, 0.0));
            if std::env::var("WAYPOINT_DEBUG_MENU").is_ok() {
                eprintln!("[rename-debug] idx={idx} label(x={x},y={y},w={},h={}) frame={}", label.width(), label.height(), frame_guard.get());
            }
            // Pedido real: "quiero que sea idéntico a como se está
            // mostrando el nombre normal; si está en varias líneas, que
            // así sea" — el TextView es multilínea y pide EXACTAMENTE el
            // bloque del Label (más 2px de aire para su borde). Dato
            // empírico que lo hace fácil: un TextView con wrap tiene
            // natural CHICO (solo sus márgenes de texto) — el que manda
            // acá es el size_request, y la posición la ponen los márgenes
            // (mismo mecanismo del Entry viejo, que posicionaba bien).
            // CENTRADO vertical exacto — pedido real: "todavía salta hacia
            // arriba, especialmente en archivos con nombres de 1-2
            // renglones". El GtkLabel CENTRA su texto verticalmente dentro
            // de su bloque (yalign default 0.5 de GTK4): un nombre de 1
            // renglón en un bloque de 52px queda a ~17px del tope. Si la
            // caja arranca en el tope del bloque, el texto "salta". Fix:
            // medir el alto REAL del texto envuelto (PangoLayout directo
            // con la fuente del propio editor — mide lo mismo que va a
            // dibujar el TextView) y centrar LA CAJA sobre el bloque del
            // label: el texto editable queda exactamente donde estaba el
            // nombre, con 1, 2 o 3 renglones.
            // Geometría EXACTA (el TextView solo no la respeta: su alto natural queda
            // pegado al del nombre anterior y la caja salía de 2 renglones para un
            // nombre de uno). El marco `rename_scroller` fija el tamaño; el texto se
            // envuelve a un ancho un poco mayor que el del nombre (si no, un nombre
            // que ocupa justo todo el ancho se partía en dos) y el alto sale de medir
            // ese mismo texto con Pango. Cromo del editor (ver .rename-entry): borde
            // 1 + relleno 4 + margen de texto 2 por lado, y borde 1 + relleno 1 arriba/abajo.
            const CHROME_W: i32 = 14;
            const CHROME_H: i32 = 4;
            // Geometría de la caja. Lista: una sola línea del ancho de la columna Nombre (sin
            // envolver: si el nombre es más largo, se desplaza). Grilla: del ancho de la celda
            // (un poco más) centrada sobre ella, así un nombre largo ocupa pocos renglones
            // en vez de una columnita angosta; el alto sale de medir el texto con Pango y
            // la caja nunca se sale de la vista.
            let is_grid = view_mode == ViewMode::Grid;
            let (ov_w, ov_h) = (overlay.width(), overlay.height());
            let (cell_x, cell_w) = if is_grid {
                let mut w: gtk::Widget = label.clone().upcast();
                while let Some(p) = w.parent() {
                    if p.is::<gtk::GridView>() {
                        break;
                    }
                    w = p;
                }
                if w.parent().is_some_and(|p| p.is::<gtk::GridView>()) {
                    let (cx, _) = w.translate_coordinates(&overlay, 0.0, 0.0).unwrap_or((x, 0.0));
                    (cx as i32, w.width())
                } else {
                    (x as i32, label.width())
                }
            } else {
                (x as i32, label.width())
            };
            let box_w = if is_grid {
                (cell_w + 16).max(label.width() + 4 + CHROME_W).min((ov_w - 8).max(60))
            } else {
                // Lista: si el nombre es más largo que la columna, la caja se estira hacia la
                // derecha (tapa las otras columnas mientras se edita) hasta que entre entero.
                let buf = rename_entry.buffer();
                let text = buf.text(&buf.start_iter(), &buf.end_iter(), false);
                let probe = gtk::pango::Layout::new(&rename_entry.pango_context());
                probe.set_text(&text);
                let want = probe.pixel_size().0 + CHROME_W + 24;
                want.clamp(label.width() + 4 + CHROME_W, ((ov_w as f64 - x) as i32 - 12).max(label.width() + 4 + CHROME_W))
            };
            let wrap_w = box_w - CHROME_W;
            rename_entry.set_wrap_mode(if is_grid { gtk::WrapMode::WordChar } else { gtk::WrapMode::None });
            rename_scroller.set_policy(if is_grid { gtk::PolicyType::Never } else { gtk::PolicyType::External }, gtk::PolicyType::External);
            let fit_height = {
                let rename_entry = rename_entry.clone();
                let rename_scroller = rename_scroller.clone();
                move || {
                    let buf = rename_entry.buffer();
                    let text = buf.text(&buf.start_iter(), &buf.end_iter(), false);
                    let ctx = rename_entry.pango_context();
                    let layout = gtk::pango::Layout::new(&ctx);
                    // 2 px de margen: el TextView envuelve un poco antes que Pango a secas, y
                    // una línea de más cortada es peor que un renglón de aire.
                    layout.set_width(if is_grid { (wrap_w - 2) * gtk::pango::SCALE } else { -1 });
                    layout.set_wrap(gtk::pango::WrapMode::WordChar);
                    layout.set_text(&text);
                    let h = layout.pixel_size().1 + CHROME_H;
                    // Orden: GTK rechaza un mínimo mayor que el máximo vigente.
                    rename_scroller.set_max_content_height(-1);
                    rename_scroller.set_min_content_height(h);
                    rename_scroller.set_max_content_height(h);
                    h
                }
            };
            let box_h = fit_height();
            let text_h = box_h - CHROME_H;
            let center_off = ((label.height() - text_h) / 2).max(0);
            let want_x = if is_grid { (cell_x + cell_w / 2 - box_w / 2).clamp(4, (ov_w - box_w - 4).max(4)) } else { x as i32 - (CHROME_W / 2) };
            let want_y = (y as i32 + center_off - CHROME_H / 2).min(ov_h - box_h - 4).max(0);
            rename_scroller.set_size_request(box_w, -1);
            rename_scroller.set_margin_start(want_x);
            rename_scroller.set_margin_top(want_y);
            rename_entry.buffer().connect_changed({
                let fit_height = fit_height.clone();
                move |_| {
                    fit_height();
                }
            });
            rename_scroller.set_visible(true);
            rename_entry.set_visible(true);
            // Si el cromo real difiere de lo calculado, se corrige en el cuadro siguiente
            // (el margen no es siempre igual a donde cae el widget).
            {
                let (sc, ov, re) = (rename_scroller.clone(), overlay.clone(), rename_entry.clone());
                let once = std::cell::Cell::new(false);
                sc.add_tick_callback(move |w, _| {
                    if once.replace(true) {
                        // Con el ancho ya asignado, el TextView sabe cuántos renglones ocupa de
                        // verdad: si son más que los medidos, se agranda la caja (nunca se corta).
                        if is_grid {
                            let buf = re.buffer();
                            let r = re.iter_location(&buf.end_iter());
                            let actual = r.y() + r.height() + CHROME_H;
                            if actual > w.min_content_height() {
                                w.set_max_content_height(-1);
                                w.set_min_content_height(actual);
                                w.set_max_content_height(actual);
                            }
                        }
                        if let Some((ax, ay)) = w.translate_coordinates(&ov, 0.0, 0.0) {
                            let (dx, dy) = (want_x + 0 - ax as i32, want_y - ay as i32);
                            if dx != 0 || dy != 0 {
                                w.set_margin_start(w.margin_start() + dx);
                                w.set_margin_top(w.margin_top() + dy);
                            }
                        }
                        return gtk::glib::ControlFlow::Break;
                    }
                    gtk::glib::ControlFlow::Continue
                });
            }
            rename_entry.grab_focus();
            // Estado 0 del ciclo F2: solo el nombre (sin extensión) —
            // después de mostrar/enfocar (mismo orden que dialogs::prompt_
            // text); los estados siguientes los avanza el EventControllerKey
            // del Entry (init()).
            // Oculta el Label original mientras el Entry lo reemplaza —
            // en nombres de 2-3 renglones, las líneas debajo de la caja de
            // una línea seguían mostrando el nombre viejo (bug reportado).
            // Se restaura en CancelRename/PerformRenamePopover.
            label.set_visible(false);
            *rename_hidden_label.borrow_mut() = Some(label.upcast());
            rename_select(&rename_entry.buffer(), sel_state.get());
            if std::env::var("WAYPOINT_DEBUG_MENU").is_ok() {
                let re = rename_entry.clone();
                let ov = overlay.clone();
                for (tag, ms) in [("100ms", 100), ("500ms", 500), ("2000ms", 2000)] {
                    let re = re.clone();
                    let ov = ov.clone();
                    gtk::glib::timeout_add_local_once(std::time::Duration::from_millis(ms), move || {
                        let (ex, ey) = re.translate_coordinates(&ov, 0.0, 0.0).unwrap_or((-1.0, -1.0));
                        let buf = re.buffer();
                        let loc = re.iter_location(&buf.start_iter());
                        let (tx, ty) = re.buffer_to_window_coords(gtk::TextWindowType::Widget, loc.x(), loc.y());
                        eprintln!("[rename-debug] entry {tag}: (x={ex},y={ey}) w={} h={} visible={} mapped={} texto_en=({},{}) ptr={:p}", re.width(), re.height(), WidgetExt::is_visible(&re), re.is_mapped(), ex as i32 + tx, ey as i32 + ty, re.as_ptr());
                    });
                }
            }
            gtk::glib::ControlFlow::Break
        });
    }

    pub(crate) fn show_open_with(&mut self, entry: EntryMeta, sender: &ComponentSender<Self>) {
        self.context_popover.popdown();
        let mime = entry.mime.clone();
        let apps = mime.as_deref().map(|m| waypoint_core::apps::list_apps_for_mime(m.to_string())).unwrap_or_default();
        let current_default = mime.as_deref().and_then(|m| waypoint_core::apps::get_default_app_for_mime(m.to_string())).map(|a| a.id);
        let list_box = self.open_with_body(&entry.path, apps, current_default, mime, sender);
        self.open_with_popover.set_child(Some(&list_box));
        self.reparent_popover_to_active_view(&self.open_with_popover.clone());

        let (x, y) = self.context_pos;
        let rect = gtk::gdk::Rectangle::new(x as i32, y as i32, 1, 1);
        self.open_with_popover.set_pointing_to(Some(&rect));
        self.open_with_popover.popup();
    }

    /// Fila de una app en el selector "Abrir con": abre `path` con ella y la anota como reciente.
    fn open_with_button(name: &str, exec: &str, path: &str, sender: &ComponentSender<Self>) -> gtk::Button {
        let btn = gtk::Button::builder().label(name).css_classes(["flat"]).build();
        btn.set_halign(gtk::Align::Fill);
        btn.set_hexpand(true);
        btn.child().unwrap().set_halign(gtk::Align::Start);
        let (s, exec, path, name) = (sender.clone(), exec.to_string(), path.to_string(), name.to_string());
        btn.connect_clicked(move |_| {
            let mut p = crate::preferences::load();
            p.recent_apps.retain(|(_, e)| *e != exec);
            p.recent_apps.insert(0, (name.clone(), exec.clone()));
            p.recent_apps.truncate(8);
            crate::preferences::save(&p);
            s.input(AppMsg::OpenWithApp(exec.clone(), path.clone()));
        });
        btn
    }

    /// Mismo selector con TODAS las apps instaladas (para abrir con una que el sistema no asocia al tipo).
    fn all_apps_view(path: &str, sender: &ComponentSender<Self>) -> gtk::Widget {
        let col = gtk::Box::new(gtk::Orientation::Vertical, 2);
        col.set_margin_all(4);
        let mut apps: Vec<_> = waypoint_core::apps::list_apps().into_iter().filter(|a| !a.no_display).collect();
        apps.sort_by_key(|a| a.name.to_lowercase());
        for a in &apps {
            col.append(&Self::open_with_button(&a.name, &a.exec, path, sender));
        }
        let sc = gtk::ScrolledWindow::new();
        sc.set_min_content_height(320);
        sc.set_min_content_width(260);
        sc.set_child(Some(&col));
        sc.upcast()
    }

    /// Cuerpo común de "Abrir con": apps del tipo, recientes y la puerta a todas las demás.
    fn open_with_body(&self, path: &str, apps: Vec<waypoint_core::apps::AppEntry>, current_default: Option<String>, mime: Option<String>, sender: &ComponentSender<Self>) -> gtk::Box {
        let list_box = gtk::Box::new(gtk::Orientation::Vertical, 2);
        list_box.set_margin_all(4);
        if apps.is_empty() {
            let lbl = gtk::Label::new(Some(crate::i18n::tr("No hay otra app asociada a este tipo de archivo.")));
            lbl.add_css_class("dim-label");
            lbl.set_margin_all(8);
            list_box.append(&lbl);
        }
        let shown: Vec<String> = apps.iter().map(|a| a.exec.clone()).collect();
        for app in apps {
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 2);
            row.append(&Self::open_with_button(&app.name, &app.exec, path, sender));
            // Estrellita: poner la app como predeterminada para este tipo (rellena = ya lo es).
            let is_default = current_default.as_deref() == Some(app.id.as_str());
            let default_btn = gtk::Button::builder().icon_name("object-select-symbolic").css_classes(if is_default { vec!["flat"] } else { vec!["flat", "dim-label"] }).build();
            default_btn.set_tooltip_text(Some(crate::i18n::tr(if is_default { "Ya es la app predeterminada para este tipo" } else { "Poner como predeterminada para este tipo" })));
            default_btn.set_sensitive(!is_default);
            if let Some(m) = mime.clone() {
                let s = sender.clone();
                let app_id = app.id.clone();
                default_btn.connect_clicked(move |_| s.input(AppMsg::SetDefaultAppForMime(m.clone(), app_id.clone())));
            }
            row.append(&default_btn);
            list_box.append(&row);
        }
        let recents: Vec<(String, String)> = crate::preferences::load().recent_apps.into_iter().filter(|(_, e)| !shown.contains(e)).take(4).collect();
        if !recents.is_empty() {
            list_box.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
            let t = gtk::Label::new(Some(crate::i18n::tr("Usadas hace poco")));
            t.set_halign(gtk::Align::Start);
            t.set_margin_start(8);
            t.add_css_class("dim-label");
            t.add_css_class("caption");
            list_box.append(&t);
            for (name, exec) in recents {
                list_box.append(&Self::open_with_button(&name, &exec, path, sender));
            }
        }
        list_box.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        let all = gtk::Button::builder().label(crate::i18n::tr("Todas las aplicaciones…")).css_classes(["flat"]).build();
        all.child().unwrap().set_halign(gtk::Align::Start);
        {
            let (popover, path, sender) = (self.open_with_popover.clone(), path.to_string(), sender.clone());
            all.connect_clicked(move |_| popover.set_child(Some(&Self::all_apps_view(&path, &sender))));
        }
        list_box.append(&all);
        list_box
    }

    /// "Enviar a…": copiar o mover la selección a un lugar conocido (carpetas del usuario, marcadores, unidades).
    pub(crate) fn show_send_to(&mut self, sender: &ComponentSender<Self>) {
        self.context_popover.popdown();
        let targets = self.tag_targets();
        if targets.is_empty() {
            return;
        }
        let mut places: Vec<(String, String)> = Vec::new();
        let home = std::env::var("HOME").unwrap_or_default();
        for (label, sub) in [("Escritorio", "Desktop"), ("Documentos", "Documents"), ("Descargas", "Downloads"), ("Imágenes", "Pictures"), ("Música", "Music"), ("Vídeos", "Videos")] {
            let dir = [format!("{home}/{sub}"), format!("{home}/{label}")].into_iter().find(|d| std::path::Path::new(d).is_dir());
            if let Some(d) = dir {
                places.push((crate::i18n::tr(label).to_string(), d));
            }
        }
        for b in waypoint_core::bookmarks::list_bookmarks() {
            places.push((b.name, b.path));
        }
        if let Ok(drives) = waypoint_core::fs_ops::list_drives() {
            for d in drives {
                if d.mount_point != "/" {
                    places.push((d.label, d.mount_point));
                }
            }
        }
        places.retain(|(_, p)| !targets.iter().any(|t| t == p));
        let col = gtk::Box::new(gtk::Orientation::Vertical, 2);
        col.set_margin_all(4);
        let head = gtk::Label::new(Some(&crate::i18n::tr("Copiar o mover a:").to_string()));
        head.set_halign(gtk::Align::Start);
        head.set_margin_start(8);
        head.add_css_class("dim-label");
        head.add_css_class("caption");
        col.append(&head);
        for (name, dest) in places {
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 2);
            let copy_btn = gtk::Button::builder().label(&name).css_classes(["flat"]).tooltip_text(crate::i18n::tr("Copiar aquí")).build();
            copy_btn.set_hexpand(true);
            copy_btn.child().unwrap().set_halign(gtk::Align::Start);
            let mv = gtk::Button::builder().icon_name("go-next-symbolic").css_classes(["flat", "dim-label"]).tooltip_text(crate::i18n::tr("Mover aquí")).build();
            for (b, copy) in [(&copy_btn, true), (&mv, false)] {
                let (s, popover, dest, targets) = (sender.clone(), self.open_with_popover.clone(), dest.clone(), targets.clone());
                b.connect_clicked(move |_| {
                    popover.popdown();
                    s.input(AppMsg::SendToDest(dest.clone(), targets.clone(), copy));
                });
            }
            row.append(&copy_btn);
            row.append(&mv);
            col.append(&row);
        }
        self.open_with_popover.set_child(Some(&col));
        self.reparent_popover_to_active_view(&self.open_with_popover.clone());
        let (x, y) = self.context_pos;
        self.open_with_popover.set_pointing_to(Some(&gtk::gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
        self.open_with_popover.popup();
    }

    /// Mismo mecanismo que show_open_with, pero para una ruta/mime
    /// sueltos en vez de un EntryMeta completo — usado por "Abrir carpeta
    /// con…" del menú de fondo (BackgroundOpenWith), donde no hay ningún
    /// EntryMeta a mano (la carpeta ACTUAL no es una fila de la lista).
    pub(crate) fn show_open_with_for(&mut self, path: String, mime: String, sender: &ComponentSender<Self>) {
        self.background_popover.popdown();
        let apps = waypoint_core::apps::list_apps_for_mime(mime);
        let list_box = self.open_with_body(&path, apps, None, None, sender);
        self.open_with_popover.set_child(Some(&list_box));
        self.reparent_popover_to_active_view(&self.open_with_popover.clone());

        let (x, y) = self.background_pos;
        let rect = gtk::gdk::Rectangle::new(x as i32, y as i32, 1, 1);
        self.open_with_popover.set_pointing_to(Some(&rect));
        self.open_with_popover.popup();
    }

    /// Mismo Popover reusado que "Abrir con" (nunca están abiertos los
    /// dos a la vez) — lista los dispositivos de KDE Connect visibles
    /// ahora mismo y comparte directo al clickear uno, sin pasar por otro
    /// mensaje (share_via_kdeconnect es una sola llamada, no hace falta
    /// más ida y vuelta).
    pub(crate) fn show_kdeconnect_share(&mut self, path: String) {
        self.context_popover.popdown();
        let devices = waypoint_core::share::list_kdeconnect_devices();
        let list_box = gtk::Box::new(gtk::Orientation::Vertical, 2);
        list_box.set_margin_all(4);
        if devices.is_empty() {
            let lbl = gtk::Label::new(Some(crate::i18n::tr("No se encontró ningún dispositivo de KDE Connect visible.")));
            lbl.add_css_class("dim-label");
            lbl.set_margin_all(8);
            list_box.append(&lbl);
        } else {
            let popover_ref = self.open_with_popover.clone();
            for device in devices {
                let btn = gtk::Button::builder().label(&device.name).css_classes(["flat"]).build();
                btn.set_halign(gtk::Align::Fill);
                btn.child().unwrap().set_halign(gtk::Align::Start);
                let path = path.clone();
                let popover_ref = popover_ref.clone();
                btn.connect_clicked(move |_| {
                    popover_ref.popdown();
                    let _ = waypoint_core::share::share_via_kdeconnect(path.clone(), device.id.clone());
                });
                list_box.append(&btn);
            }
        }
        self.open_with_popover.set_child(Some(&list_box));
        self.reparent_popover_to_active_view(&self.open_with_popover.clone());
        let (x, y) = self.context_pos;
        let rect = gtk::gdk::Rectangle::new(x as i32, y as i32, 1, 1);
        self.open_with_popover.set_pointing_to(Some(&rect));
        self.open_with_popover.popup();
    }

    pub(crate) fn show_properties(&mut self, path: String, sender: &ComponentSender<Self>) {
        match fs_ops::get_properties(path) {
            Ok(props) => {
                let s = sender.clone();
                dialogs::show_properties(&self.window, props, move || s.input(AppMsg::Refresh));
            }
            Err(e) => self.error = Some(format!("No se pudieron leer las propiedades: {e}")),
        }
    }
}
