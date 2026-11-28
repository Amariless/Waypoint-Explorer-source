use super::*;

impl AppModel {
    /// Reparenta un popover de clic derecho contra la Box envoltorio de la
    /// vista activa — sin esto, abrir cualquiera de los dos desde la vista
    /// de grilla lo dejaba pegado a entry_list (oculto en ese momento, sin
    /// asignación de tamaño válida), lo que rompía por completo dónde
    /// terminaba apareciendo. Reparentar de nuevo aunque ya esté en el
    /// widget correcto es barato — no vale la pena chequear antes.
    ///
    /// IMPORTANTE: el padre es la Box ENVOLTORIO (list_wrap_box/
    /// grid_wrap_box), NUNCA entry_list/grid_widget: un widget que no es un
    /// FlowBoxChild/ListBoxRow parentado dentro del FlowBox/ListBox cuelga
    /// los recorridos `while first_child { remove }` que GTK hace en
    /// bind_model/remove_all/dispose — remove() rechaza al no-hijo con el
    /// warning "Tried to remove non-child" SIN sacarlo, y el while vuelve a
    /// preguntar por el mismo widget: bucle infinito (bug real: llenó 32 GB
    /// de /tmp con ese warning en minutos). Las coordenadas que usan los
    /// rects de set_pointing_to se traducen a espacio de la envoltorio en
    /// ContextMenuAt/BackgroundMenuAt.
    pub(crate) fn reparent_popover_to_active_view(&self, popover: &gtk::Popover) {
        popover.unparent();
        match self.view_mode {
            ViewMode::List => popover.set_parent(&self.list_wrap_box),
            ViewMode::Grid => popover.set_parent(&self.grid_wrap_box),
        }
    }

    /// Mismo motivo que reparent_popover_to_active_view, versión para
    /// rename_entry (que no es un Popover — ver el comentario grande en
    /// start_rename/init()). add_overlay/remove_overlay (no set_parent)
    /// es la API real de gtk::Overlay para sus hijos superpuestos.
    pub(crate) fn reparent_rename_entry_to_active_view(&self) {
        if let Some(parent) = self.rename_scroller.parent() {
            if let Some(overlay) = parent.downcast_ref::<gtk::Overlay>() {
                overlay.remove_overlay(&self.rename_scroller);
            }
        }
        match self.view_mode {
            ViewMode::List => self.list_overlay.add_overlay(&self.rename_scroller),
            ViewMode::Grid => self.grid_overlay.add_overlay(&self.rename_scroller),
        }
    }

    /// Reconstruye la sección de "apps y juegos instalados" que vista
    /// simple cuelga debajo del listado — solo cuando corresponde (vista
    /// simple prendida, parado en la carpeta de Descargas de verdad,
    /// mirando una carpeta real y no la Papelera).
    /// Reconstruye la fila de pestañas de arriba — un botón por pestaña
    /// (nombre corto de la carpeta + "x" para cerrar, la activa resaltada)
    /// más el "+" que ya vive fijo en el view!. Se llama al final de
    /// cualquier `load()` (para que el nombre se actualice solo al
    /// navegar) y al crear/cerrar/cambiar de pestaña.
    /// Cada pastilla vive dentro de un Revealer (anima la apertura/cierre): este devuelve
    /// la pastilla de verdad.
    pub(crate) fn pill_of(w: &gtk::Widget) -> gtk::Widget {
        w.downcast_ref::<gtk::Revealer>().and_then(|r| r.child()).unwrap_or_else(|| w.clone())
    }

    /// Abre otra ventana de este mismo proceso en `path`; con `at_cursor`, bajo el puntero.
    pub(crate) fn spawn_window(&self, path: &str, at_cursor: bool) {
        let Some(app) = self.window.application().and_then(|a| a.downcast::<gtk::Application>().ok()) else { return };
        let path = if path == "Papelera" { "trash:/".to_string() } else { path.to_string() };
        let path = waypoint_core::fs_ops::normalize_location(&path);
        gtk::glib::idle_add_local_once(move || open_new_window(&app, Some(path), None, at_cursor));
    }

    /// Destino para pestañas arrastradas. De esta misma ventana: sobre una pastilla (`at`) la
    /// reordena y en cualquier otro punto no hace nada (así no cuenta como "soltada afuera"). De
    /// otra ventana: la agrega acá y le avisa a la de origen que puede cerrarla.
    pub(crate) fn tab_drop_target(sender: &ComponentSender<Self>, window_id: u64, at: Option<usize>) -> gtk::DropTargetAsync {
        let target = gtk::DropTargetAsync::new(Some(gtk::gdk::ContentFormats::new(&[dnd::TAB_MIME])), gtk::gdk::DragAction::MOVE);
        target.connect_accept(|_, _| true);
        target.connect_drag_enter(|_, _, _, _| gtk::gdk::DragAction::MOVE);
        target.connect_drag_motion(|_, _, _, _| gtk::gdk::DragAction::MOVE);
        let sender = sender.clone();
        target.connect_drop(move |_, drop, _, _| {
            let drop = drop.clone();
            let sender = sender.clone();
            gtk::glib::spawn_future_local(async move {
                let Ok((stream, _)) = drop.read_future(&[dnd::TAB_MIME], gtk::glib::Priority::DEFAULT).await else {
                    drop.finish(gtk::gdk::DragAction::empty());
                    return;
                };
                let Ok(bytes) = stream.read_bytes_future(8192, gtk::glib::Priority::DEFAULT).await else {
                    drop.finish(gtk::gdk::DragAction::empty());
                    return;
                };
                let Some((from_window, from, nonce, path)) = dnd::parse_tab(&String::from_utf8_lossy(&bytes)) else {
                    drop.finish(gtk::gdk::DragAction::empty());
                    return;
                };
                if from_window == window_id {
                    sender.input(match at {
                        Some(to) => AppMsg::ReorderTab(from, to),
                        None => AppMsg::TabDroppedOnOwnWindow,
                    });
                } else {
                    // Aviso para la ventana de origen: ya la tengo, podés cerrarla.
                    let _ = std::fs::write(dnd::tab_accept_marker(&nonce), b"ok");
                    sender.input(AppMsg::AcceptTab(path, at));
                }
                drop.finish(gtk::gdk::DragAction::MOVE);
            });
            true
        });
        target
    }

    /// Ícono de la pestaña: el mismo (con color) que se ve en la lista, no el simbólico gris.
    pub(crate) fn set_tab_icon(img: &gtk::Image, path: &str, home: &str) {
        let name = if path == home {
            "user-home"
        } else if path.starts_with("trash:") || path.trim_start_matches('/') == "Papelera" {
            "user-trash"
        } else {
            "folder"
        };
        match waypoint_core::icon_resolve::resolve(name, 32) {
            Some(file) => img.set_from_file(Some(file)),
            None => img.set_icon_name(Some(name)),
        }
        img.set_pixel_size(16);
    }

    /// Los hijos reales de la barra de pestañas (sin las pestañas "fantasma" que se están cerrando).
    pub(crate) fn tab_slots(host: &gtk::Box) -> Vec<gtk::Widget> {
        let mut v = Vec::new();
        let mut child = host.first_child();
        while let Some(c) = child {
            child = c.next_sibling();
            if !c.has_css_class("tab-ghost") {
                v.push(c);
            }
        }
        v
    }

    /// Etiqueta con el nombre dentro de una pastilla de pestaña.
    pub(crate) fn tab_label(pill: &gtk::Widget) -> Option<gtk::Label> {
        let pill = &Self::pill_of(pill);
        fn find(w: &gtk::Widget) -> Option<gtk::Label> {
            if let Some(l) = w.downcast_ref::<gtk::Label>() {
                return Some(l.clone());
            }
            let mut child = w.first_child();
            while let Some(c) = child {
                if let Some(l) = find(&c) {
                    return Some(l);
                }
                child = c.next_sibling();
            }
            None
        }
        let mut child = pill.first_child();
        while let Some(c) = child {
            if c.is::<gtk::Overlay>() {
                return find(&c);
            }
            child = c.next_sibling();
        }
        None
    }

    /// Muestra el degradé del final solo en las pestañas cuyo nombre no entra.
    pub(crate) fn update_tab_fades(host: &gtk::Box) {
        for pill in Self::tab_slots(host) {
            let Some(label) = Self::tab_label(&pill) else { continue };
            let Some(overlay) = label.ancestor(gtk::Overlay::static_type()) else { continue };
            let mut fade = None;
            let mut o = overlay.first_child();
            while let Some(w) = o {
                if w.has_css_class("tab-fade") {
                    fade = Some(w.clone());
                }
                o = w.next_sibling();
            }
            let Some(fade) = fade else { continue };
            let text_w = label.layout().pixel_size().0;
            fade.set_visible(overlay.width() > 0 && text_w > overlay.width());
        }
    }

    pub(crate) fn rebuild_tab_bar(&self, sender: &ComponentSender<Self>) {
        let window_id = self.window_id;
        let home = waypoint_core::user_dirs::get_user_dirs().home;
        *self.tab_paths.borrow_mut() = (0..self.tabs.len()).map(|i| if i == self.active_tab { self.current_path.clone() } else { self.tabs[i].path.clone() }).collect();
        let force_rebuild = self.force_tab_rebuild.replace(false);
        let closed_hint = self.tab_close_hint.take();
        // Actualización en el lugar cuando la CANTIDAD de pestañas no
        // cambió (el caso de lejos más común: cada navegación normal
        // dispara esto para refrescar el nombre de la pestaña activa) —
        // sin destruir/recrear los botones, solo texto + clase activa.
        // Destruir y recrear TODO acá (como antes) tenía una carrera
        // real: si una carga terminaba justo entre el press y el
        // release de un clic en la "x" de OTRA pestaña, esa "x" quedaba
        // reemplazada por un botón nuevo a mitad del clic y GTK exige
        // que press y release caigan en el MISMO widget — el clic se
        // perdía en silencio (bug real reportado: "a veces ni con la X").
        let existing: Vec<gtk::Widget> = Self::tab_slots(&self.tab_bar_host);
        if existing.len() == self.tabs.len() && !force_rebuild {
            for (i, slot) in existing.iter().enumerate() {
                let pill = Self::pill_of(slot);
                let path = if i == self.active_tab { &self.current_path } else { &self.tabs[i].path };
                let label_text = if path == &home {
                    crate::i18n::tr("Inicio").to_string()
                } else {
                    match path.strip_prefix("etiqueta:") { Some(t) => format!("{}: {}", crate::i18n::tr("Etiqueta"), crate::i18n::tr_dyn(t)), None => crate::helpers::path_title(path) }
                };
                if let Some(select_lbl) = Self::tab_label(&pill) {
                    select_lbl.set_label(&label_text);
                }
                if let Some(img) = pill.first_child().and_then(|c| c.downcast::<gtk::Image>().ok()) {
                    Self::set_tab_icon(&img, path, &home);
                }
                if i == self.active_tab {
                    pill.add_css_class("active-tab");
                } else {
                    pill.remove_css_class("active-tab");
                }
            }
            self.update_tab_indicator();
            self.schedule_tab_fades();
            return;
        }
        // Animación al abrir/cerrar: la pestaña nueva se despliega y la cerrada queda como
        // "fantasma" que se encoge (las demás se reparten el ancho solas).
        let old_n = existing.len();
        let opened = if old_n > 0 && self.tabs.len() == old_n + 1 { Some(self.active_tab) } else { None };
        let ghost = if old_n > 1 && self.tabs.len() + 1 == old_n { closed_hint.filter(|k| *k < old_n).map(|k| {
            let slot = &existing[k];
            let text = Self::tab_label(slot).map(|l| l.label().to_string()).unwrap_or_default();
            (k, slot.width(), text)
        }) } else { None };
        while let Some(c) = self.tab_bar_host.first_child() {
            self.tab_bar_host.remove(&c);
        }
        for (i, tab) in self.tabs.iter().enumerate() {
            let path = if i == self.active_tab { &self.current_path } else { &tab.path };
            let label_text = if path == &home {
                crate::i18n::tr("Inicio").to_string()
            } else {
                match path.strip_prefix("etiqueta:") { Some(t) => format!("{}: {}", crate::i18n::tr("Etiqueta"), crate::i18n::tr_dyn(t)), None => crate::helpers::path_title(path) }
            };

            // "Pastilla" propia (ver el CSS .tab-pill en init()) en vez de
            // .linked — bug real reportado: con .linked el borde
            // izquierdo de la primera pestaña se veía "cortado" contra el
            // botón de al lado (pensado para fundir botones DENTRO de un
            // mismo grupo, no para pestañas independientes una al lado de
            // la otra).
            let btn = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            btn.add_css_class("tab-pill");
            btn.set_hexpand(false);
            if i == self.active_tab {
                btn.add_css_class("active-tab");
            }
            btn.set_cursor_from_name(Some("pointer"));
            // Antes esto era un gtk::Button — bug real reportado: "los
            // botones de la pestaña solo funcionan en el texto, no en el
            // botón en sí, además se sigue resaltando el texto" (el foco
            // que GTK le deja a un botón "flat" después de clickearlo se
            // veía como un resaltado pegado al texto que no se iba). Una
            // Label no toma foco ni dibuja ese resaltado, y el clic real
            // se maneja acá abajo sobre TODA la pastilla (btn), no solo
            // sobre un botón interno que podía terminar con un área de
            // clic más chica que lo que se ve pintado.
            let select_lbl = gtk::Label::new(Some(&label_text));
            select_lbl.set_xalign(0.0);
            select_lbl.set_margin_top(1);
            select_lbl.set_margin_bottom(1);
            select_lbl.set_single_line_mode(true);
            // El nombre vive en un ScrolledWindow sin barras: pide siempre 160 px
            // (natural, sin importar el nombre; el mínimo es 50 px) y recorta lo
            // que no entra. El final recortado se difumina con .tab-fade.
            let label_clip = gtk::ScrolledWindow::new();
            label_clip.set_hscrollbar_policy(gtk::PolicyType::External);
            label_clip.set_vscrollbar_policy(gtk::PolicyType::Never);
            label_clip.set_propagate_natural_width(true);
            label_clip.set_max_content_width(230);
            label_clip.set_min_content_width(50);
            label_clip.set_hexpand(true);
            label_clip.set_can_target(false);
            select_lbl.set_width_chars(48);
            label_clip.set_child(Some(&select_lbl));
            let folder_icon = gtk::Image::new();
            Self::set_tab_icon(&folder_icon, path, &home);
            folder_icon.set_margin_start(8);
            folder_icon.set_margin_end(5);
            btn.append(&folder_icon);
            let fade = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            fade.add_css_class("tab-fade");
            fade.set_halign(gtk::Align::End);
            fade.set_width_request(26);
            fade.set_can_target(false);
            fade.set_visible(false);
            let label_overlay = gtk::Overlay::new();
            label_overlay.set_hexpand(true);
            label_overlay.set_child(Some(&label_clip));
            label_overlay.add_overlay(&fade);
            btn.append(&label_overlay);

            // Un solo gesto por pastilla para clic Y arrastre (button 1). Reclama la
            // secuencia al PRESIONAR: así la barra de título (GtkWindowHandle, que está
            // arriba en el árbol) no mueve la ventana ni maximiza con doble clic. Como
            // reclamar le niega la secuencia a un DragSource hermano, el arrastre de
            // pestaña se arranca a mano (gdk::Drag::begin) al pasar el umbral.
            let tab_gesture = gtk::GestureDrag::new();
            tab_gesture.set_button(1);
            let ignore_press = Rc::new(Cell::new(false));
            let drag_started = Rc::new(Cell::new(false));
            {
                let s = sender.clone();
                let btn_for_pick = btn.clone();
                let ignore_press = ignore_press.clone();
                let drag_started = drag_started.clone();
                tab_gesture.connect_drag_begin(move |g, x, y| {
                    drag_started.set(false);
                    // Clic sobre el botón 'Cerrar pestaña' (hijo de la pastilla): se deja
                    // pasar sin reclamar para que ese botón reciba su propio clic.
                    if let Some(picked) = btn_for_pick.pick(x, y, gtk::PickFlags::DEFAULT) {
                        if picked.ancestor(gtk::Button::static_type()).is_some() {
                            ignore_press.set(true);
                            return;
                        }
                    }
                    ignore_press.set(false);
                    g.set_state(gtk::EventSequenceState::Claimed);
                    s.input(AppMsg::SwitchTab(i));
                });
            }
            {
                let ignore_press = ignore_press.clone();
                let drag_started = drag_started.clone();
                let btn_drag = btn.clone();
                let tab_paths = self.tab_paths.clone();
                let s = sender.clone();
                tab_gesture.connect_drag_update(move |g, dx, dy| {
                    if ignore_press.get() || drag_started.get() || (dx * dx + dy * dy).sqrt() < 8.0 {
                        return;
                    }
                    drag_started.set(true);
                    let Some(path) = tab_paths.borrow().get(i).cloned() else { return };
                    let Some(device) = g.device() else { return };
                    let Some(surface) = btn_drag.native().and_then(|n| n.surface()) else { return };
                    let nonce = dnd::new_nonce();
                    let payload = dnd::tab_payload(window_id, i, &nonce, &path);
                    // Tipo propio (no texto): así el escritorio u otras apps no lo aceptan
                    // como una nota o un texto suelto.
                    let content = gtk::gdk::ContentProvider::for_bytes(dnd::TAB_MIME, &gtk::glib::Bytes::from(payload.as_bytes()));
                    let Some(drag) = gtk::gdk::Drag::begin(&surface, &device, &content, gtk::gdk::DragAction::MOVE, 0.0, 0.0) else { return };
                    let paintable = gtk::WidgetPaintable::new(Some(&btn_drag));
                    gtk::DragIcon::set_from_paintable(&drag, &paintable, 0, 0);
                    // Fin del arrastre (aceptado o no): si se soltó afuera de esta ventana se
                    // espera el aviso de otra ventana de Explorador (archivo marcador); si no
                    // llega, la pestaña se abre en una ventana nueva. Esc no hace nada.
                    {
                        let s = s.clone();
                        let nonce = nonce.clone();
                        drag.connect_dnd_finished(move |_| {
                            s.input(AppMsg::TabDragEnded(i, nonce.clone()));
                        });
                    }
                    {
                        let s = s.clone();
                        let nonce = nonce.clone();
                        drag.connect_cancel(move |_, reason| {
                            if reason != gtk::gdk::DragCancelReason::UserCancelled {
                                s.input(AppMsg::TabDragEnded(i, nonce.clone()));
                            }
                        });
                    }
                });
            }
            btn.add_controller(tab_gesture);

            // Soltar un archivo arrastrado ENCIMA de una pestaña lo mueve
            // a la carpeta de ESA pestaña — pedido real: "sigo sin poder
            // poner nada en ninguna carpeta o pestaña" (antes las
            // pestañas no aceptaban ningún drop, ninguna). El destino NO
            // se resuelve acá (capturar `path` tal cual es lo que
            // causaba el bug real reportado: "solté una carpeta en la
            // pestaña que tenía Descargas abierto y desapareció, no está
            // en ningún lado" — esta rama del rebuild_tab_bar de más
            // arriba solo actualiza texto/clase cuando la CANTIDAD de
            // pestañas no cambia, así que un closure creado hace rato
            // podía tener capturado un `path` VIEJO de esa pestaña si
            // navegó a otro lado desde entonces — el archivo terminaba
            // moviéndose a esa carpeta vieja en vez de a la actual). Acá
            // solo se manda el ÍNDICE de la pestaña — AppMsg::DroppedOnTab
            // resuelve la carpeta ACTUAL de esa pestaña recién al
            // procesar el mensaje, siempre al día.
            // Solo MOVE — se intentó sumar COPY con Ctrl (revisión de
            // comodidad) pero GDK terminaba eligiendo COPY por defecto sin
            // Ctrl (reportado: "arrastrar un archivo a otra carpeta lo
            // copia, cuando debería mover") — revertido hasta rastrear el
            // modificador en vivo con un mecanismo aparte.
            let drop = gtk::DropTarget::new(gtk::glib::types::Type::STRING, gtk::gdk::DragAction::MOVE | gtk::gdk::DragAction::COPY);
            drop.set_types(crate::dnd::drop_types());
            let s2 = sender.clone();
            drop.connect_drop(move |_, value, _, _| {
                let Some(dragged) = crate::dnd::payload_from_value(value) else { return false };
                if dnd::is_tab_payload(&dragged) {
                    return false; // las pestañas viajan con su tipo propio (ver DropTargetAsync)
                }
                s2.input(AppMsg::DroppedOnTab(i, dragged));
                true
            });
            // Pasar el mouse (arrastrando algo) por encima de una pestaña
            // la abre sola después de un instante — pedido real: "al
            // estar arrastrando y poner el mouse encima de una pestaña,
            // no se abre esa pestaña". `hover_gen` invalida el timer
            // pendiente si el mouse se va antes de que llegue a disparar
            // (así pasar de largo por varias pestañas no las va abriendo
            // todas a mitad de camino).
            let hover_gen: Rc<Cell<u32>> = Rc::new(Cell::new(0));
            {
                let hover_gen = hover_gen.clone();
                let s3 = sender.clone();
                drop.connect_enter(move |_, _, _| {
                    let my_gen = hover_gen.get().wrapping_add(1);
                    hover_gen.set(my_gen);
                    let hover_gen = hover_gen.clone();
                    let s3 = s3.clone();
                    gtk::glib::timeout_add_local_once(std::time::Duration::from_millis(500), move || {
                        if hover_gen.get() == my_gen {
                            s3.input(AppMsg::SwitchTab(i));
                        }
                    });
                    gtk::gdk::DragAction::MOVE
                });
            }
            {
                let hover_gen = hover_gen.clone();
                drop.connect_leave(move |_| {
                    hover_gen.set(hover_gen.get().wrapping_add(1));
                });
            }
            btn.add_controller(drop);

            // Pestañas arrastradas (tipo propio, ver dnd::TAB_MIME): reordenar o traerla de otra ventana.
            btn.add_controller(Self::tab_drop_target(sender, window_id, Some(i)));

            // Clic derecho: "arrancar" esta pestaña como ventana nueva de
            // verdad (relanza el binario apuntando a esa carpeta) — no es
            // arrastre interactivo como en la versión web (eso necesitaba
            // toda una lógica de releaseToken para no dejar el drag
            // pegado, ver tab-bar.ts), pero logra el mismo resultado
            // visible con muchísimo menos riesgo.
            //
            // Popover armado UNA sola vez acá (no adentro del gesture) —
            // mismo criterio que ya usa el resto de la app (context_popover,
            // rename_popover...) y que add_removable_row en sidebar.rs:
            // crear uno nuevo en cada clic derecho los iba dejando
            // colgados del árbol de widgets sin nunca liberarse (bug real
            // — un botón de pestaña clickeado muchas veces en una sesión
            // larga acumulaba Popovers huérfanos).
            let tear_popover = gtk::Popover::new();
            crate::helpers::pin_popover(&tear_popover, &btn);
            let tear_btn = gtk::Button::builder().label(crate::i18n::tr("Abrir en ventana nueva")).css_classes(["flat"]).build();
            let dup_btn = gtk::Button::builder().label(crate::i18n::tr("Duplicar pestaña  Ctrl+D")).css_classes(["flat"]).build();
            let close_btn_menu = gtk::Button::builder().label(crate::i18n::tr("Cerrar pestaña  Ctrl+W")).css_classes(["flat"]).build();
            let close_others_btn = gtk::Button::builder().label(crate::i18n::tr("Cerrar las demás")).css_classes(["flat"]).build();
            let close_right_btn = gtk::Button::builder().label(crate::i18n::tr("Cerrar las de la derecha")).css_classes(["flat"]).build();
            close_others_btn.set_sensitive(self.tabs.len() > 1);
            close_right_btn.set_sensitive(i + 1 < self.tabs.len());
            close_btn_menu.set_sensitive(self.tabs.len() > 1);
            let tear_box = gtk::Box::new(gtk::Orientation::Vertical, 2);
            tear_box.set_margin_all(4);
            tear_box.append(&dup_btn);
            tear_box.append(&tear_btn);
            tear_box.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
            tear_box.append(&close_btn_menu);
            tear_box.append(&close_others_btn);
            tear_box.append(&close_right_btn);
            for (b, make) in [
                (&close_btn_menu, (|i| AppMsg::CloseTab(i)) as fn(usize) -> AppMsg),
                (&close_others_btn, |i| AppMsg::CloseOtherTabs(i)),
                (&close_right_btn, |i| AppMsg::CloseTabsRight(i)),
            ] {
                let s3 = sender.clone();
                let popover_ref = tear_popover.clone();
                let idx = i;
                b.connect_clicked(move |_| {
                    popover_ref.popdown();
                    s3.input(make(idx));
                });
            }
            tear_popover.set_child(Some(&tear_box));
            {
                let s3 = sender.clone();
                let popover_ref = tear_popover.clone();
                let idx = i;
                dup_btn.connect_clicked(move |_| {
                    popover_ref.popdown();
                    s3.input(AppMsg::DuplicateTab(idx));
                });
            }
            {
                let s3 = sender.clone();
                // SIN capturar la ruta acá: la pastilla (cuando la cantidad
                // de pestañas no cambia) solo actualiza texto/clase, así que
                // un closure armado hace rato tenía una ruta VIEJA si esa
                // pestaña navegó después — "abrir en ventana nueva" abría la
                // carpeta vieja. El destino lo resuelve AppMsg::TearOutTab
                // recién al procesar el mensaje, siempre al día (mismo
                // criterio que DroppedOnTab, que solo manda el índice).
                let popover_ref = tear_popover.clone();
                let idx = i;
                tear_btn.connect_clicked(move |_| {
                    popover_ref.popdown();
                    s3.input(AppMsg::TearOutTab(idx, false));
                });
            }
            let gesture = gtk::GestureClick::new();
            gesture.set_button(3);
            gesture.connect_pressed(move |g, _, _, _| {
                g.set_state(gtk::EventSequenceState::Claimed);
                tear_popover.popup();
            });
            btn.add_controller(gesture);
            // Clic con la rueda del mouse: cerrar directo — pedido real,
            // no existía ninguna forma de hacerlo así todavía (solo la
            // "x"). Sin gating por self.tabs.len() > 1 acá: si es la
            // única pestaña, CloseTab ya no hace nada por su cuenta (ver
            // el chequeo en update()), así que no hace falta duplicarlo.
            let middle_gesture = gtk::GestureClick::new();
            middle_gesture.set_button(2);
            let s4 = sender.clone();
            middle_gesture.connect_pressed(move |g, _, _, _| {
                g.set_state(gtk::EventSequenceState::Claimed);
                s4.input(AppMsg::CloseTab(i));
            });
            btn.add_controller(middle_gesture);


            // El botón de cerrar existe siempre (con una sola pestaña queda invisible) para que el
            // ancho y el alto de la pastilla no cambien al abrir la segunda.
            let close_btn = gtk::Button::from_icon_name("window-close-symbolic");
            close_btn.add_css_class("flat");
            close_btn.add_css_class("tab-close");
            close_btn.set_valign(gtk::Align::Center);
            close_btn.set_margin_end(5);
            close_btn.set_focus_on_click(false);
            close_btn.set_tooltip_text(Some(crate::i18n::tr("Cerrar pestaña")));
            let s = sender.clone();
            close_btn.connect_clicked(move |_| s.input(AppMsg::CloseTab(i)));
            if self.tabs.len() <= 1 {
                close_btn.set_opacity(0.0);
                close_btn.set_can_target(false);
                close_btn.set_can_focus(false);
            }
            btn.append(&close_btn);

            let slot = gtk::Revealer::new();
            slot.set_transition_type(gtk::RevealerTransitionType::SlideRight);
            slot.set_transition_duration(0);
            slot.set_child(Some(&btn));
            if opened == Some(i) {
                // Entra deslizándose y apareciendo a la vez (el contenido no se ve cortado a medias).
                slot.set_reveal_child(false);
                btn.add_css_class("tab-entering");
                self.tab_bar_host.append(&slot);
                let (slot2, btn2) = (slot.clone(), btn.clone());
                gtk::glib::idle_add_local_once(move || {
                    slot2.set_transition_duration(170);
                    slot2.set_reveal_child(true);
                    btn2.remove_css_class("tab-entering");
                });
            } else {
                slot.set_reveal_child(true);
                slot.set_transition_duration(190);
                self.tab_bar_host.append(&slot);
            }
        }
        if let Some((k, width, text)) = ghost {
            let pill = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            pill.add_css_class("tab-pill");
            pill.set_width_request(width);
            pill.set_overflow(gtk::Overflow::Hidden);
            let icon = gtk::Image::new();
            Self::set_tab_icon(&icon, "/", "");
            icon.set_margin_start(8);
            icon.set_margin_end(5);
            pill.append(&icon);
            let lbl = gtk::Label::new(Some(&text));
            lbl.set_xalign(0.0);
            pill.append(&lbl);
            let slot = gtk::Revealer::new();
            slot.add_css_class("tab-ghost");
            slot.set_can_target(false);
            slot.set_transition_type(gtk::RevealerTransitionType::SlideRight);
            slot.set_transition_duration(0);
            slot.set_child(Some(&pill));
            slot.set_reveal_child(true);
            let prev = if k == 0 { None } else { Self::tab_slots(&self.tab_bar_host).get(k - 1).cloned() };
            self.tab_bar_host.insert_child_after(&slot, prev.as_ref());
            let slot2 = slot.clone();
            let host = self.tab_bar_host.clone();
            let pill2 = pill.clone();
            gtk::glib::idle_add_local_once(move || {
                slot2.set_transition_duration(150);
                slot2.set_reveal_child(false);
                pill2.add_css_class("tab-entering");
                gtk::glib::timeout_add_local_once(std::time::Duration::from_millis(260), move || {
                    if slot2.parent().is_some_and(|p| p == host.clone().upcast::<gtk::Widget>()) {
                        host.remove(&slot2);
                    }
                });
            });
        }
        self.update_tab_indicator();
        self.schedule_tab_fades();
    }

    pub(crate) fn schedule_tab_fades(&self) {
        for delay in [60u64, 400] {
            let host = self.tab_bar_host.clone();
            gtk::glib::timeout_add_local_once(std::time::Duration::from_millis(delay), move || Self::update_tab_fades(&host));
        }
    }

    /// Desliza (y ajusta el ancho de) la línea de la pestaña activa hasta su pastilla. Las
    /// pastillas nuevas todavía no tienen tamaño: se reintenta y se vuelve a comprobar cuando
    /// el layout ya se asentó (si coincide, no se mueve nada).
    pub(crate) fn update_tab_indicator(&self) {
        let pill = Self::tab_slots(&self.tab_bar_host).get(self.active_tab).cloned();
        Self::move_tab_indicator(self.tab_indicator.clone(), self.tab_ind_pos.clone(), self.tab_ind_gen.clone(), pill.clone(), 0);
        // Con scroll horizontal, la pestaña activa tiene que quedar a la vista.
        if let Some(pill) = pill.clone() {
            let host = self.tab_bar_host.clone();
            gtk::glib::timeout_add_local_once(std::time::Duration::from_millis(60), move || {
                let Some(scroller) = host.ancestor(gtk::ScrolledWindow::static_type()).and_then(|w| w.downcast::<gtk::ScrolledWindow>().ok()) else { return };
                let Some(b) = pill.compute_bounds(&host) else { return };
                let adj = scroller.hadjustment();
                let (x, w) = (b.x() as f64, b.width() as f64);
                if x < adj.value() {
                    adj.set_value(x);
                } else if x + w > adj.value() + adj.page_size() {
                    adj.set_value(x + w - adj.page_size());
                }
            });
        }
        for delay in [150u64, 600] {
            let (ind, pos, gen, pill) = (self.tab_indicator.clone(), self.tab_ind_pos.clone(), self.tab_ind_gen.clone(), pill.clone());
            gtk::glib::timeout_add_local_once(std::time::Duration::from_millis(delay), move || {
                Self::move_tab_indicator(ind, pos, gen, pill, 0);
            });
        }
    }

    pub(crate) fn move_tab_indicator(indicator: gtk::Box, pos: Rc<Cell<(f64, f64)>>, gen_cell: Rc<Cell<u32>>, pill: Option<gtk::Widget>, attempt: u32) {
        let Some(pill) = pill else {
            indicator.set_visible(false);
            pos.set((f64::NAN, 0.0));
            return;
        };
        let Some(overlay) = indicator.parent() else { return };
        let bounds = pill.compute_bounds(&overlay).filter(|b| b.width() > 1.0);
        let Some(b) = bounds else {
            if attempt < 20 {
                gtk::glib::timeout_add_local_once(std::time::Duration::from_millis(30), move || {
                    Self::move_tab_indicator(indicator, pos, gen_cell, Some(pill), attempt + 1);
                });
            }
            return;
        };
        let (tx, tw) = (b.x() as f64, b.width() as f64);
        indicator.set_visible(true);
        let (fx, fw) = pos.get();
        if fx.is_nan() || ((fx - tx).abs() < 0.5 && (fw - tw).abs() < 0.5) {
            indicator.set_margin_start(tx.round() as i32);
            indicator.set_width_request(tw.round() as i32);
            pos.set((tx, tw));
            return;
        }
        let gen = gen_cell.get().wrapping_add(1);
        gen_cell.set(gen);
        let start = std::cell::Cell::new(None::<i64>);
        let gen_ref = gen_cell.clone();
        indicator.add_tick_callback(move |w, clock| {
            if gen_ref.get() != gen {
                return gtk::glib::ControlFlow::Break;
            }
            let now = clock.frame_time();
            let t0 = start.get().unwrap_or_else(|| {
                start.set(Some(now));
                now
            });
            let p = (((now - t0) as f64) / 220_000.0).clamp(0.0, 1.0);
            let eased = 1.0 - (1.0 - p).powi(3);
            let x = fx + (tx - fx) * eased;
            let wd = fw + (tw - fw) * eased;
            w.set_margin_start(x.round() as i32);
            w.set_width_request(wd.round() as i32);
            pos.set((x, wd));
            if p >= 1.0 {
                pos.set((tx, tw));
                gtk::glib::ControlFlow::Break
            } else {
                gtk::glib::ControlFlow::Continue
            }
        });
    }

    // Migas de pan clicables (Inicio / Proyectos / Proyecto Nébula) en vez
    // de un texto plano con la ruta completa — pedido real, comparando la
    // maqueta contra la app de verdad: "son 2 UIs completamente
    // diferentes". Convive con la barra de dirección de siempre
    // (path_entry, que sigue permitiendo escribir/pegar una ruta a mano —
    // pedido real de otra vuelta, "quiero poder escribir, copiar o
    // pegar") en vez de reemplazarla: por default se ven las migas,
    // clickear en el fondo (no en una miga puntual) entra en modo edición
    // (ver EnterPathEditMode/ExitPathEditMode en update()), que muestra
    // path_entry en su lugar. Enter navega y vuelve a migas; Escape o
    // sacar el foco sin tocar Enter vuelve a migas sin navegar.
    pub(crate) fn rebuild_breadcrumb(&self, sender: &ComponentSender<Self>) {
        // Recargar la misma carpeta (cambió algo adentro) no rearma las migas: se cerraría el
        // menú que estuviera abierto.
        let key = (self.current_path.clone(), self.show_hidden, self.mode == Mode::Folder);
        if self.crumb_key.replace(Some(key.clone())) == Some(key) && self.breadcrumb_host.first_child().is_some() {
            return;
        }
        while let Some(c) = self.breadcrumb_host.first_child() {
            self.breadcrumb_host.remove(&c);
        }
        // Adentro de un comprimido — el resto de esta función arma
        // segmentos partiendo self.current_path por "/", que para una
        // ruta virtual ("archivo.zip!/carpeta") reconstruiría rutas
        // rotas al volver a unir con "/" (se perdería el separador "!/"
        // que hace falta para reconocerla de nuevo como virtual). Rama
        // aparte: segmentos reales hasta el comprimido (reusando
        // rebuild_breadcrumb sobre la carpeta que lo contiene no sirve
        // por la recursión, así que se arma la parte real acá mismo),
        // el propio comprimido como una miga más, y recién después los
        // segmentos de ADENTRO, con la ruta virtual reconstruida bien en
        // cada una.
        if let Some((archive_path, internal)) = waypoint_core::archive::parse_virtual_path(&self.current_path) {
            let home = waypoint_core::user_dirs::get_user_dirs().home;
            let real_parent = std::path::Path::new(&archive_path).parent().map(|p| p.to_string_lossy().to_string()).unwrap_or_default();
            let archive_name = std::path::Path::new(&archive_path).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();

            let mut all: Vec<(String, String)> = Vec::new();
            if real_parent == home {
                all.push((crate::i18n::tr("Inicio").to_string(), home.clone()));
            } else if let Some(relative) = real_parent.strip_prefix(&format!("{home}/")) {
                all.push((crate::i18n::tr("Inicio").to_string(), home.clone()));
                let mut acc = home.clone();
                for part in relative.split('/').filter(|s| !s.is_empty()) {
                    acc = format!("{acc}/{part}");
                    all.push((part.to_string(), acc.clone()));
                }
            } else {
                let mut acc = String::new();
                for part in real_parent.split('/').filter(|s| !s.is_empty()) {
                    acc = format!("{acc}/{part}");
                    all.push((part.to_string(), acc.clone()));
                }
            }
            all.push((archive_name, waypoint_core::archive::make_virtual_root(&archive_path)));
            let mut acc_internal = String::new();
            for part in internal.split('/').filter(|s| !s.is_empty()) {
                acc_internal = if acc_internal.is_empty() { part.to_string() } else { format!("{acc_internal}/{part}") };
                all.push((part.to_string(), format!("{archive_path}{}{acc_internal}", waypoint_core::archive::VIRTUAL_SEP)));
            }

            let last_idx = all.len().saturating_sub(1);
            let nav: Rc<dyn Fn(String)> = {
                let s = sender.clone();
                Rc::new(move |p| s.input(AppMsg::Navigate(p)))
            };
            self.breadcrumb_host.append(&pathbar::crumb_ellipsis(&all[..last_idx], nav));
            for (i, (label, path)) in all.into_iter().enumerate() {
                let sep: Option<gtk::Widget> = (i > 0).then(|| {
                    let sep = gtk::Label::new(Some("/"));
                    sep.add_css_class("crumb-sep");
                    sep.upcast()
                });
                let btn = gtk::Button::builder().css_classes(["flat", "crumb-btn"]).build();
            // Ellipsize — auditoría UI/UX: un nombre de carpeta largo
            // inflaba SU miga y con ella toda la barra de herramientas
            // (los botones creados con .label() no cortan nunca). Con
            // Label propia, el nombre largo corta con "…" y el nombre
            // completo queda en el tooltip.
            let crumb_lbl = gtk::Label::new(Some(&label));
            crumb_lbl.set_ellipsize(gtk::pango::EllipsizeMode::End);
            crumb_lbl.set_max_width_chars(24);
            crumb_lbl.set_tooltip_text(Some(&label));
            btn.set_child(Some(&crumb_lbl));
                if i == last_idx {
                    btn.add_css_class("crumb-btn-last");
                }
                let s = sender.clone();
                btn.connect_clicked(move |_| s.input(AppMsg::Navigate(path.clone())));
                self.breadcrumb_host.append(&pathbar::crumb_unit(sep, &btn));
            }
            return;
        }
        let home = waypoint_core::user_dirs::get_user_dirs().home;
        // Si la carpeta actual está adentro de Inicio, el primer segmento
        // es "Inicio" (mismo criterio que ya usan las pestañas) y el
        // resto son subcarpetas relativas a esa — si no (ej. una unidad
        // externa montada en /mnt/...), se arman los segmentos desde la
        // raíz tal cual, sin ningún "Inicio" artificial.
        let (first_label, first_path, rest): (String, String, Vec<(String, String)>) = if self.current_path == home {
            (crate::i18n::tr("Inicio").to_string(), home.clone(), Vec::new())
        } else if let Some(relative) = self.current_path.strip_prefix(&format!("{home}/")) {
            let mut acc = home.clone();
            let mut segs = Vec::new();
            for part in relative.split('/').filter(|s| !s.is_empty()) {
                acc = format!("{acc}/{part}");
                segs.push((part.to_string(), acc.clone()));
            }
            (crate::i18n::tr("Inicio").to_string(), home.clone(), segs)
        } else {
            let mut acc = String::new();
            let mut segs = Vec::new();
            for part in self.current_path.split('/').filter(|s| !s.is_empty()) {
                acc = format!("{acc}/{part}");
                segs.push((part.to_string(), acc.clone()));
            }
            if let Some((first_label, first_path)) = segs.first().cloned() {
                (first_label, first_path, segs.into_iter().skip(1).collect())
            } else {
                // Ruta "/" pelada — el único segmento es la raíz misma.
                ("/".to_string(), "/".to_string(), Vec::new())
            }
        };

        let mut all = Vec::with_capacity(rest.len() + 1);
        all.push((first_label, first_path));
        all.extend(rest);
        if let Some(tag) = self.current_path.strip_prefix("etiqueta:") {
            all.clear();
            all.push((format!("{}: {}", crate::i18n::tr("Etiqueta"), crate::i18n::tr_dyn(tag)), self.current_path.clone()));
        }

        let last_idx = all.len().saturating_sub(1);
        // Al clic en un "/" entre migas se listan las subcarpetas de la miga anterior.
        let nav: Rc<dyn Fn(String)> = {
            let s = sender.clone();
            Rc::new(move |p| s.input(AppMsg::Navigate(p)))
        };
        let mut prev: Option<String> = None;
        let mut last_path = String::new();
        self.breadcrumb_host.append(&pathbar::crumb_ellipsis(&all[..last_idx], nav.clone()));
        for (i, (label, path)) in all.into_iter().enumerate() {
            let sep: Option<gtk::Widget> = prev
                .take()
                .map(|parent| pathbar::crumb_separator(parent, Some(label.clone()), self.show_hidden, nav.clone()).upcast());
            prev = Some(path.clone());
            last_path = path.clone();
            let btn = gtk::Button::builder().css_classes(["flat", "crumb-btn"]).build();
            // Ellipsize — auditoría UI/UX: un nombre de carpeta largo
            // inflaba SU miga y con ella toda la barra de herramientas
            // (los botones creados con .label() no cortan nunca). Con
            // Label propia, el nombre largo corta con "…" y el nombre
            // completo queda en el tooltip.
            let crumb_lbl = gtk::Label::new(Some(&label));
            crumb_lbl.set_ellipsize(gtk::pango::EllipsizeMode::End);
            crumb_lbl.set_max_width_chars(24);
            crumb_lbl.set_tooltip_text(Some(&label));
            btn.set_child(Some(&crumb_lbl));
            if i == last_idx {
                btn.add_css_class("crumb-btn-last");
            }
            let s = sender.clone();
            let nav_path = path.clone();
            btn.connect_clicked(move |_| s.input(AppMsg::Navigate(nav_path.clone())));
            Self::attach_path_drop(&btn, path.clone(), sender);
            self.breadcrumb_host.append(&pathbar::crumb_unit(sep, &btn));
        }
        // Un "/" final: las subcarpetas de la carpeta donde estás (para entrar sin soltar el teclado/ratón).
        if self.mode == Mode::Folder && std::path::Path::new(&last_path).is_dir() {
            self.breadcrumb_host.append(&pathbar::crumb_tail(&pathbar::crumb_separator(last_path, None, self.show_hidden, nav)));
        }
    }

    /// Una miga acepta archivos soltados encima (los mueve a esa carpeta; con Ctrl los copia) y
    /// se abre sola si se espera encima un instante mientras se arrastra.
    pub(crate) fn attach_path_drop(btn: &gtk::Button, path: String, sender: &ComponentSender<Self>) {
        let drop = gtk::DropTarget::new(gtk::glib::types::Type::STRING, gtk::gdk::DragAction::MOVE | gtk::gdk::DragAction::COPY);
        drop.set_types(crate::dnd::drop_types());
        let hover_gen: Rc<Cell<u32>> = Rc::new(Cell::new(0));
        {
            let (s, path) = (sender.clone(), path.clone());
            let btn = btn.clone();
            drop.connect_drop(move |_, value, _, _| {
                btn.remove_css_class("drop-ok");
                let Some(dragged) = crate::dnd::payload_from_value(value) else { return false };
                if dnd::is_tab_payload(&dragged) {
                    return false;
                }
                s.input(AppMsg::DroppedOnPath(path.clone(), dragged));
                true
            });
        }
        {
            let (hover_gen, s, path, btn) = (hover_gen.clone(), sender.clone(), path, btn.clone());
            drop.connect_enter(move |_, _, _| {
                btn.add_css_class("drop-ok");
                let my_gen = hover_gen.get().wrapping_add(1);
                hover_gen.set(my_gen);
                let (hover_gen, s, path) = (hover_gen.clone(), s.clone(), path.clone());
                gtk::glib::timeout_add_local_once(std::time::Duration::from_millis(700), move || {
                    if hover_gen.get() == my_gen {
                        s.input(AppMsg::Navigate(path));
                    }
                });
                gtk::gdk::DragAction::MOVE
            });
        }
        {
            let btn = btn.clone();
            drop.connect_leave(move |_| {
                hover_gen.set(hover_gen.get().wrapping_add(1));
                btn.remove_css_class("drop-ok");
            });
        }
        btn.add_controller(drop);
    }

    pub(crate) fn refresh_installed_apps(&mut self, sender: &ComponentSender<Self>) {
        let is_downloads = self.downloads_dir.as_deref() == Some(self.current_path.as_str());
        let wanted = (self.simple_mode || self.show_installed_apps) && is_downloads && self.mode == Mode::Folder;
        // Recargar la misma carpeta (un archivo nuevo, el watcher...) no debe
        // rearmar la sección de apps: parpadeaba entera por cualquier cambio.
        let target = wanted.then(|| self.current_path.clone());
        if self.installed_apps_for == target {
            return;
        }
        self.installed_apps_for = target;
        for host in [&self.installed_apps_host, &self.installed_apps_host_grid] {
            while let Some(c) = host.first_child() {
                host.remove(&c);
            }
        }
        self.list_widget.set_footer(None);
        self.show_grid_apps_panel(false);
        self.installed_apps_gen += 1;
        let gen = self.installed_apps_gen;
        // Pedido real: "haz que la lista de apps esté de predeterminado
        // (configurable en configs)" — la sección aparece si la vista
        // simple está prendida O si el nuevo interruptor de Preferencias
        // lo pide (show_installed_apps, ON por default). La vista simple
        // ADEMÁS filtra el ruido del listado — eso sigue atado a
        // simple_mode, no al interruptor.
        if wanted {
            // Pedido real: "se demora un momento al abrir la carpeta de
            // descargas con la vista simple activa, haz que también
            // carguen las cosas de manera progresiva para que sea más
            // rápido" — get_simple_view() shellea a `flatpak list` y
            // reparsea TODOS los .desktop del sistema instalados, nada
            // de eso es instantáneo, y esto corría SINCRÓNICO en el
            // hilo de GTK, bloqueando la ventana entera hasta terminar.
            // Un hilo aparte (mismo patrón que las miniaturas de video/
            // .blend) — el listado real de la carpeta (que YA es
            // progresivo) no espera a esto para nada; la sección de
            // apps aparece sola un instante después, sin trabar nada
            // mientras tanto. `gen` descarta el resultado si para
            // cuando termina el usuario ya navegó a otro lado o apagó
            // vista simple.
            let s = sender.clone();
            std::thread::spawn(move || {
                let view = waypoint_core::downloads_view::get_simple_view();
                s.input(AppMsg::InstalledAppsReady(gen, view));
            });
        }
    }

    pub(crate) fn populate_installed_apps_sections(&mut self, view: &waypoint_core::downloads_view::SimpleView, sender: &ComponentSender<Self>) {
        for host in [&self.installed_apps_host, &self.installed_apps_host_grid] {
            while let Some(c) = host.first_child() {
                host.remove(&c);
            }
            let host2 = host.clone();
            let window2 = self.window.clone();
            // Pedido real: "ahora abre bien la ubicación del archivo,
            // pero quiero que también lo abra seleccionado" — en vez
            // de que "Abrir ubicación" lance un proceso NUEVO con
            // open::that (que ni sabe qué archivo resaltar), le pasa
            // la ruta de vuelta a ESTA ventana con el mismo mensaje
            // Navigate que ya usa la barra de dirección para "ir a
            // este archivo" (detecta que es un archivo, navega a la
            // carpeta contenedora Y lo deja seleccionado — ver
            // AppMsg::Navigate).
            let s = sender.clone();
            let on_navigate = move |path: String| s.input(AppMsg::NavigateInNewTab(path));
            let s2 = sender.clone();
            let section = installed_apps::build_section(
                &self.window,
                &view.installed,
                move || {
                    let s3 = s2.clone();
                    rebuild_installed_section(&host2, &window2, move |path: String| s3.input(AppMsg::NavigateInNewTab(path)));
                },
                on_navigate,
            );
            host.append(&section);
        }
        // La sección cuelga al final de la lista virtualizada como una fila más.
        self.list_widget.set_footer(Some(self.installed_apps_host.clone().upcast()));
        self.show_grid_apps_panel(true);
    }

    /// Apps instaladas en la vista de grilla: con apps, la grilla se muda al
    /// mismo ScrolledWindow que las apps (grilla arriba, apps abajo, todo se
    /// desplaza junto, como antes; sin virtualizar mientras tanto, es la carpeta
    /// Descargas). Sin apps, vuelve a su propio ScrolledWindow virtualizado.
    pub(crate) fn show_grid_apps_panel(&self, show: bool) {
        let Some(apps_box) = self.installed_apps_host_grid.parent().and_then(|p| p.downcast::<gtk::Box>().ok()) else { return };
        let Some(apps_scroller) = apps_box.ancestor(gtk::ScrolledWindow::static_type()).and_then(|w| w.downcast::<gtk::ScrolledWindow>().ok()) else { return };
        let Some(plain_scroller) = apps_scroller.prev_sibling().and_then(|w| w.downcast::<gtk::ScrolledWindow>().ok()) else { return };
        if apps_scroller.is_visible() == show {
            return;
        }
        let grid = self.grid_list.widget().clone();
        if show {
            plain_scroller.set_child(None::<&gtk::Widget>);
            apps_box.prepend(&grid);
            plain_scroller.set_visible(false);
            apps_scroller.set_visible(true);
        } else {
            apps_box.remove(&grid);
            plain_scroller.set_child(Some(&grid));
            apps_scroller.set_visible(false);
            plain_scroller.set_visible(true);
        }
    }

    /// Qué columnas de la papelera entran en `width` sin aplastar el nombre. True si cambió algo.
    pub(crate) fn fit_trash_columns(&mut self, width: i32) -> bool {
        let (date, kind, size) = self.column_widths.get();
        // 120 = márgenes, ícono y botón de restaurar; 240 = lo que se le deja al nombre.
        let fixed = 120 + 240 + size;
        let show_date = fixed + date <= width;
        let show_kind = show_date && fixed + date + kind <= width;
        let old = self.trash_columns.get();
        self.trash_columns.set((show_date, show_kind));
        old != (show_date, show_kind)
    }

    pub(crate) fn reload_trash(&mut self) {
        self.trash_orphans = fs_ops::trash_orphan_count();
        // El contador del panel lateral tiene que coincidir con lo que se ve acá.
        self.sidebar.emit(sidebar::SidebarMsg::Refresh);
        let mut guard = self.trash_entries.guard();
        guard.clear();
        match fs_ops::list_trash() {
            Ok(items) => {
                self.error = None;
                // Pedido real: "sigue sin haber barra de búsqueda en la
                // papelera" — antes se escondía del todo (ver
                // AppMsg::SearchChanged, bug real reportado: buscar en
                // Papelera tiraba "esa carpeta no existe" porque
                // current_path ahí es el string literal "Papelera", no
                // una ruta real que load() pueda leer). En vez de volver
                // a intentar leerla como carpeta, esto filtra la lista
                // YA CARGADA por nombre — no hace falta ninguna carpeta
                // real de por medio, la papelera no es jerárquica.
                let q = self.search_query.trim().to_lowercase();
                let column_widths = self.column_widths.clone();
                let columns = self.trash_columns.get();
                for item in items {
                    if q.is_empty() || item.name.to_lowercase().contains(&q) {
                        guard.push_back(trash_row::TrashRowInit { entry: item, column_widths: column_widths.clone(), columns });
                    }
                }
            }
            Err(e) => {
                self.error = Some(format!("No se pudo leer la papelera: {e}"));
            }
        }
    }
}
