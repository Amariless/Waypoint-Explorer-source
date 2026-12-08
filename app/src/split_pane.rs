// Panel secundario de pantalla dividida — usa las MISMAS listas virtualizadas
// que el panel principal (vlist.rs — así el arrastre, el ícono real,
// Ctrl/Shift+clic para selección múltiple, todo eso ya viene gratis).
// Pedido real (revisión a fondo): "el panel de pantalla dividida no tiene
// paridad de funciones — no hay renombrar, eliminar, copiar/cortar/pegar,
// selección múltiple, menú contextual". Antes SOLO tenía navegar/atrás/
// subir/activar/soltar-para-mover — ahora suma las operaciones básicas de
// archivo, con alcance más chico a propósito que el panel principal
// (nada de notas/marcadores/plantillas/compartir/extraer — ver el menú
// contextual más abajo) y con su PROPIO portapapeles (no comparte el del
// panel principal — copiar acá y pegar en el otro panel sigue siendo
// cosa de arrastrar y soltar, que ya funciona bien para eso).
use crate::gitmarks;
use waypoint_core::fs_ops;
use gtk::prelude::*;
use relm4::prelude::*;

use crate::dialogs;
use crate::vlist;

#[derive(Clone, Copy, Debug)]
pub enum ClipMode {
    Copy,
    Cut,
}

pub struct SplitPaneModel {
    current_path: String,
    back: Vec<String>,
    error: Option<String>,
    /// Lista (detalles) y grilla virtualizadas; solo una se muestra (`grid`).
    list: vlist::FileList,
    grid: bool,
    grid_list: vlist::FileList,
    /// Lo que se ve, en el mismo orden que las filas (posición de la fila = índice acá).
    rows: Vec<fs_ops::EntryMeta>,
    last_sync: std::time::Instant,
    // Misma carga progresiva + "requestId" que el panel principal (ver
    // main.rs, fn load) — pedido real: "lo mismo para cuando se hace eso
    // [abrir de una con spinner] al abrir una pantalla dividida". Antes
    // este panel leía la carpeta DIRECTO en el hilo de GTK (sin hilo
    // aparte ni progresivo) — carpeta lenta acá sí trababa la ventana de
    // verdad.
    load_gen: u64,
    load_gen_cleared: u64,
    git: gitmarks::Tracker,
    loading: bool,
    pending_history_push: Option<String>,
    // Debounce del auto-refresh — mismo criterio que watch_gen en
    // main.rs (una ráfaga de cambios, ej. una copia grande en curso, no
    // dispara un Refresh por cada evento suelto, solo el último de la
    // ráfaga).
    watch_gen: std::rc::Rc<std::cell::Cell<u64>>,
    // Portapapeles PROPIO de este panel — ver el comentario grande al
    // inicio del archivo sobre por qué no comparte el del panel principal.
    clipboard: Option<(ClipMode, Vec<String>)>,
    // Espejo de la vista simple del panel principal — aplica el mismo
    // filtro de "ruido" (NOISE_EXTENSIONS en main.rs) que él. Antes este
    // panel ignoraba la vista simple: con ella prendida, el principal
    // escondía los .part/.crdownload y acá seguían viéndose.
    simple_mode: bool,
    context_popover: gtk::Popover,
    context_idx: Option<i32>,
    // Botones del menú contextual que solo tienen sentido con un ítem
    // puntual seleccionado — se deshabilitan a mano cuando el menú se
    // abre sobre fondo vacío (ver ContextMenuAtBackground). "Pegar" NO
    // está acá porque tiene sentido en los dos casos (pega en
    // self.current_path, no en el ítem clickeado).
    context_item_only_btns: std::rc::Rc<Vec<gtk::Button>>,
}

/// Lo que este panel le pide a la ventana principal.
#[derive(Debug)]
pub enum SplitPaneOutput {
    /// Abrir esta ruta (la raíz de un comprimido: este panel no navega adentro de ellos).
    Open(String),
    NewTab(String),
    /// Copiar (true) o mover estas rutas a la carpeta del panel principal.
    Transfer(Vec<String>, bool),
}

#[derive(Debug, Clone)]
pub enum SplitPaneMsg {
    Navigate(String),
    GoBack,
    GoUp,
    EntryActivated(i32),
    Dropped(String),
    Refresh,
    RefreshGit,
    GitLoaded(String, Option<gitmarks::FolderStatus>),
    /// Clic con la rueda: lo abre el panel principal en una pestaña nueva.
    NewTab(String),
    DirLoadBatch(u64, Vec<fs_ops::EntryMeta>),
    DirLoadDone(u64, String, Result<(), String>),
    // Pedido real (revisión a fondo): el panel principal (main.rs) ya
    // tenía auto-refresh (algo cambia desde AFUERA de la app y la lista
    // se actualiza sola) — este panel nunca lo tuvo, era el único lugar
    // de la app donde hacía falta apretar Actualizar a mano. Ver
    // watch::watch_dir_secondary (core) — watcher SEPARADO del panel
    // principal, para que navegar acá no le robe el watcher a ese panel.
    ExternalChangeDetected(String),
    // Soltar un archivo arrastrado sobre una fila-carpeta ahora corre en
    // un hilo aparte (ver entry_row.rs) — esto recibe el error si falló.
    DropFailed(String),
    // Resultado de mover lo soltado sobre el panel (Dropped) — el move
    // corre en un hilo aparte porque era sincrónico en el hilo de GTK y
    // congelaba la ventana entera con un archivo pesado.
    DropMovedDone(Result<(), String>),
    // Menú contextual + operaciones básicas de archivo — ver el
    // comentario grande al inicio del archivo (paridad de funciones,
    // alcance más chico que el panel principal a propósito).
    ContextMenuAt(i32, f64, f64),
    ContextMenuAtBackground(f64, f64),
    ContextOpen,
    ContextRename,
    PerformRename(String, String),
    RenameDone(Result<String, String>),
    SelectAll,
    ContextDelete,
    PerformDelete(Vec<String>),
    DeleteDone(Result<(), String>),
    ContextCopy,
    ContextCut,
    ContextPaste,
    PasteInternal,
    PasteFromSystem(bool, Vec<String>),
    PasteDone(Result<(), String>, ClipMode),
    ContextProperties,
    /// Copiar (true) o mover lo seleccionado al panel principal.
    ContextToMain(bool),
    // Espejo de la vista simple del panel principal (ver el campo) —
    // main.rs lo manda al inicializar y en cada ToggleSimpleMode.
    SetSimpleMode(bool),
    /// Espejo de la vista (lista/grilla) del panel principal.
    SetViewGrid(bool),
}

#[relm4::component(pub)]
impl SimpleComponent for SplitPaneModel {
    type Init = String;
    type Input = SplitPaneMsg;
    type Output = SplitPaneOutput;

    view! {
        #[root]
        gtk::Box {
            set_orientation: gtk::Orientation::Vertical,
            // Pedido real: "no permitas tanta libertad a la hora de
            // mover el panel derecho, ahora se puede cerrar del todo,
            // empujándolo afuera de la pantalla" — content_paned (ver
            // main.rs) tiene shrink_end_child en true a propósito (para
            // poder achicar el panel de pantalla dividida más de lo que
            // dejaba antes, pedido real de una vuelta anterior), pero
            // sin ningún piso eso también dejaba arrastrarlo hasta 0.
            // Un width_request acá alcanza como piso — ver el gotcha ya
            // documentado (shrink_*_child y width_request son dos topes
            // INDEPENDIENTES: sacar uno no alcanza si el otro sigue sin
            // ninguno puesto).
            set_width_request: 220,

            // Atajos básicos — mismas teclas que el panel principal,
            // alcance más chico (ver el comentario grande al inicio del
            // archivo).
            add_controller = gtk::EventControllerKey {
                connect_key_pressed[sender] => move |_, key, _, state| {
                    let msg = match crate::shortcuts::action_for(key, state) {
                        Some("delete" | "delete_forever") => Some(SplitPaneMsg::ContextDelete),
                        Some("rename") => Some(SplitPaneMsg::ContextRename),
                        Some("select_all") => Some(SplitPaneMsg::SelectAll),
                        Some("copy") => Some(SplitPaneMsg::ContextCopy),
                        Some("cut") => Some(SplitPaneMsg::ContextCut),
                        Some("paste") => Some(SplitPaneMsg::ContextPaste),
                        Some("copy_other") => Some(SplitPaneMsg::ContextToMain(true)),
                        Some("move_other") => Some(SplitPaneMsg::ContextToMain(false)),
                        _ => None,
                    };
                    match msg {
                        Some(m) => { sender.input(m); gtk::glib::Propagation::Stop }
                        None => gtk::glib::Propagation::Proceed,
                    }
                }
            },

            gtk::Box {
                set_orientation: gtk::Orientation::Horizontal,
                set_spacing: 4,
                set_margin_all: 4,

                gtk::Button {
                    set_icon_name: "go-previous",
                    #[watch]
                    set_sensitive: !model.back.is_empty(),
                    connect_clicked[sender] => move |_| sender.input(SplitPaneMsg::GoBack),
                },
                gtk::Button {
                    set_icon_name: "go-up",
                    connect_clicked[sender] => move |_| sender.input(SplitPaneMsg::GoUp),
                },
                gtk::Label {
                    #[watch]
                    set_label: model.error.as_deref().unwrap_or(&model.current_path),
                    set_ellipsize: gtk::pango::EllipsizeMode::Middle,
                    set_hexpand: true,
                    set_halign: gtk::Align::Start,
                    set_margin_start: 6,
                },
                gtk::Spinner {
                    #[watch]
                    set_visible: model.loading,
                    #[watch]
                    set_spinning: model.loading,
                },
            },

            #[name(view_stack)]
            gtk::Stack {
                set_vexpand: true,

                add_named[Some("list")] = &gtk::ScrolledWindow {
                set_vexpand: true,

                #[local_ref]
                entry_list -> gtk::Widget {
                    add_controller = gtk::EventControllerFocus {
                        connect_enter => move |ctrl| {
                            if let Some(w) = ctrl.widget() { w.add_css_class("pane-active"); }
                        },
                        connect_leave => move |ctrl| {
                            if let Some(w) = ctrl.widget() { w.remove_css_class("pane-active"); }
                        },
                    },
                },
                // Clic derecho en el espacio vacío y soltar en cualquier punto del panel.
                add_controller = gtk::GestureClick {
                    set_button: 3,
                    connect_pressed[sender] => move |gesture, _, x, y| {
                        gesture.set_state(gtk::EventSequenceState::Claimed);
                        sender.input(SplitPaneMsg::ContextMenuAtBackground(x, y));
                    }
                },
                add_controller = gtk::DropTarget {
                    set_actions: gtk::gdk::DragAction::MOVE | gtk::gdk::DragAction::COPY,
                    set_types: crate::dnd::drop_types(),
                    connect_enter => move |target, _, _| {
                        if let Some(w) = target.widget() {
                            w.add_css_class("drop-ok");
                        }
                        gtk::gdk::DragAction::MOVE
                    },
                    connect_motion => move |_, _, _| gtk::gdk::DragAction::MOVE,
                    connect_leave => move |target| {
                        if let Some(w) = target.widget() {
                            w.remove_css_class("drop-ok");
                        }
                    },
                    connect_drop[sender] => move |target, value, _, _| {
                        if let Some(w) = target.widget() {
                            w.remove_css_class("drop-ok");
                        }
                        let external = crate::dnd::is_external(value);
                        let Some(path) = crate::dnd::payload_from_value(value) else { return false };
                        if crate::dnd::is_tab_payload(&path) {
                            return false;
                        }
                        let s = sender.clone();
                        crate::dnd::with_choice(target.widget(), external, path, "este panel", move |p| s.input(SplitPaneMsg::Dropped(p)));
                        true
                    }
                },
                },

                add_named[Some("grid")] = &gtk::ScrolledWindow {
                    set_vexpand: true,

                    #[local_ref]
                    grid_list -> gtk::Widget {
                        add_controller = gtk::EventControllerFocus {
                            connect_enter => move |ctrl| {
                                if let Some(w) = ctrl.widget() { w.add_css_class("pane-active"); }
                            },
                            connect_leave => move |ctrl| {
                                if let Some(w) = ctrl.widget() { w.remove_css_class("pane-active"); }
                            },
                        },
                    },
                    add_controller = gtk::GestureClick {
                        set_button: 3,
                        connect_pressed[sender] => move |gesture, _, x, y| {
                            gesture.set_state(gtk::EventSequenceState::Claimed);
                            sender.input(SplitPaneMsg::ContextMenuAtBackground(x, y));
                        }
                    },
                    add_controller = gtk::DropTarget {
                        set_actions: gtk::gdk::DragAction::MOVE | gtk::gdk::DragAction::COPY,
                        set_types: crate::dnd::drop_types(),
                        connect_enter => move |target, _, _| {
                            if let Some(w) = target.widget() {
                                w.add_css_class("drop-ok");
                            }
                            gtk::gdk::DragAction::MOVE
                        },
                        connect_motion => move |_, _, _| gtk::gdk::DragAction::MOVE,
                        connect_leave => move |target| {
                            if let Some(w) = target.widget() {
                                w.remove_css_class("drop-ok");
                            }
                        },
                        connect_drop[sender] => move |target, value, _, _| {
                            if let Some(w) = target.widget() {
                                w.remove_css_class("drop-ok");
                            }
                            let external = crate::dnd::is_external(value);
                            let Some(path) = crate::dnd::payload_from_value(value) else { return false };
                            if crate::dnd::is_tab_payload(&path) {
                                return false;
                            }
                            let s = sender.clone();
                            crate::dnd::with_choice(target.widget(), external, path, "este panel", move |p| s.input(SplitPaneMsg::Dropped(p)));
                            true
                        }
                    },
                },

                // Va DESPUÉS de los hijos: si se aplica antes de que existan
                // "list" y "grid", GTK avisa "Child name 'list' not found".
                #[watch]
                set_visible_child_name: if model.grid { "grid" } else { "list" },
            }
        }
    }

    fn init(home: Self::Init, root: Self::Root, sender: ComponentSender<Self>) -> ComponentParts<Self> {
        // Mismo contexto para las dos listas: sin cabecera de columnas propia (panel angosto: solo el nombre).
        let column_widths: crate::entry_row::ColumnWidths = std::rc::Rc::new(std::cell::Cell::new((crate::uiscale::px(140), crate::uiscale::px(110), crate::uiscale::px(80))));
        let column_visible: crate::entry_row::ColumnVisible = std::rc::Rc::new(std::cell::Cell::new((false, false, false)));
        let make_ctx = || {
            let s_ctx = sender.clone();
            let s_out = sender.input_sender().clone();
            vlist::ListContext {
                column_widths: column_widths.clone(),
                column_visible: column_visible.clone(),
                date_group: gtk::SizeGroup::new(gtk::SizeGroupMode::Horizontal),
                kind_group: gtk::SizeGroup::new(gtk::SizeGroupMode::Horizontal),
                size_group: gtk::SizeGroup::new(gtk::SizeGroupMode::Horizontal),
                on_context: std::rc::Rc::new(move |pos, x, y| s_ctx.input(SplitPaneMsg::ContextMenuAt(pos as i32, x, y))),
                on_output: std::sync::Arc::new(move |out| {
                    let _ = s_out.send(match out {
                        vlist::RowOutput::Refresh => SplitPaneMsg::Refresh,
                        vlist::RowOutput::OpenFolder(p) => SplitPaneMsg::Navigate(p),
                        vlist::RowOutput::NewTab(p) => SplitPaneMsg::NewTab(p),
                        vlist::RowOutput::Error(e) => SplitPaneMsg::DropFailed(e),
                    });
                }),
            }
        };
        let list = vlist::FileList::new(make_ctx(), 20, vlist::Kind::List);
        let grid_list = vlist::FileList::new(make_ctx(), 48, vlist::Kind::Grid);
        list.set_single_click(false);
        grid_list.set_single_click(false);
        {
            let s = sender.clone();
            list.list_view().connect_activate(move |_, pos| s.input(SplitPaneMsg::EntryActivated(pos as i32)));
            let s = sender.clone();
            grid_list.grid_view().connect_activate(move |_, pos| s.input(SplitPaneMsg::EntryActivated(pos as i32)));
        }
        let mut model = SplitPaneModel {
            current_path: home.clone(),
            back: Vec::new(),
            error: None,
            list,
            grid: crate::preferences::load().view_mode == "grid",
            grid_list,
            rows: Vec::new(),
            last_sync: std::time::Instant::now(),
            load_gen: 0,
            load_gen_cleared: 0,
            git: Default::default(),
            loading: false,
            pending_history_push: None,
            watch_gen: std::rc::Rc::new(std::cell::Cell::new(0)),
            clipboard: None,
            context_popover: gtk::Popover::new(),
            context_idx: None,
            simple_mode: crate::preferences::load().simple_mode,
            context_item_only_btns: std::rc::Rc::new(Vec::new()), // placeholder — reemplazado abajo, una vez armados los botones del popover
        };
        model.load(&home, &sender);

        let entry_list = model.list.widget().clone();
        let grid_list = model.grid_list.widget().clone();

        // Menú contextual — alcance más chico que el del panel principal
        // a propósito (ver el comentario grande al inicio del archivo):
        // Abrir/Copiar/Cortar/Pegar/Renombrar/Eliminar/Propiedades, sin
        // notas/marcadores/plantillas/compartir/extraer.
        // Sin padre hasta el primer popup_context_menu (que lo cuelga del Stack): colgado de la
        // lista, destruir el panel antes del primer clic derecho cuelga el bucle de remove de GTK.
        model.context_popover.set_has_arrow(true);
        {
            let menu = gtk::Box::new(gtk::Orientation::Vertical, 2);
            menu.set_margin_all(4);
            let mk = |label: &str, icon: &str, css: &[&str]| {
                let btn = gtk::Button::builder().build();
                let inner = gtk::Box::new(gtk::Orientation::Horizontal, 8);
                inner.append(&gtk::Image::from_icon_name(icon));
                let lbl = gtk::Label::new(Some(label));
                lbl.set_halign(gtk::Align::Start);
                inner.append(&lbl);
                btn.set_child(Some(&inner));
                btn.add_css_class("flat");
                for c in css {
                    btn.add_css_class(c);
                }
                btn.set_halign(gtk::Align::Fill);
                btn
            };
            let open_btn = mk(crate::i18n::tr("Abrir"), "document-open-symbolic", &[]);
            let copy_btn = mk(crate::i18n::tr("Copiar"), "edit-copy-symbolic", &[]);
            let cut_btn = mk(crate::i18n::tr("Cortar"), "edit-cut-symbolic", &[]);
            let paste_btn = mk(crate::i18n::tr("Pegar"), "edit-paste-symbolic", &[]);
            let rename_btn = mk(crate::i18n::tr("Renombrar"), "document-edit-symbolic", &[]);
            let props_btn = mk(crate::i18n::tr("Propiedades"), "document-properties-symbolic", &[]);
            let copy_main_btn = mk(crate::i18n::tr("Copiar al otro panel"), "view-split-left-right-symbolic", &[]);
            let move_main_btn = mk(crate::i18n::tr("Mover al otro panel"), "go-jump-symbolic", &[]);
            let delete_btn = mk(crate::i18n::tr("Eliminar"), "user-trash-symbolic", &["destructive-action"]);
            menu.append(&open_btn);
            menu.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
            menu.append(&copy_btn);
            menu.append(&cut_btn);
            menu.append(&paste_btn);
            menu.append(&rename_btn);
            menu.append(&copy_main_btn);
            menu.append(&move_main_btn);
            menu.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
            menu.append(&props_btn);
            menu.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
            menu.append(&delete_btn);
            model.context_popover.set_child(Some(&menu));
            // Pedido real (revisión de comodidad): "el menú contextual
            // del panel dividido solo aparece sobre un ítem, no se puede
            // pegar en una carpeta vacía" — estos son los botones que NO
            // tienen sentido sin un ítem puntual (Pegar sí, pega en
            // self.current_path); se deshabilitan a mano cuando el menú
            // se abre sobre fondo vacío (ver ContextMenuAtBackground).
            model.context_item_only_btns = std::rc::Rc::new(vec![open_btn.clone(), copy_btn.clone(), cut_btn.clone(), rename_btn.clone(), props_btn.clone(), delete_btn.clone(), copy_main_btn.clone(), move_main_btn.clone()]);

            for (btn, msg) in [
                (&open_btn, SplitPaneMsg::ContextOpen),
                (&copy_btn, SplitPaneMsg::ContextCopy),
                (&cut_btn, SplitPaneMsg::ContextCut),
                (&paste_btn, SplitPaneMsg::ContextPaste),
                (&rename_btn, SplitPaneMsg::ContextRename),
                (&props_btn, SplitPaneMsg::ContextProperties),
                (&copy_main_btn, SplitPaneMsg::ContextToMain(true)),
                (&move_main_btn, SplitPaneMsg::ContextToMain(false)),
                (&delete_btn, SplitPaneMsg::ContextDelete),
            ] {
                let popover_ref = model.context_popover.clone();
                let s = sender.clone();
                btn.connect_clicked(move |_| {
                    popover_ref.popdown();
                    s.input(msg.clone());
                });
            }
        }

        let widgets = view_output!();
        ComponentParts { model, widgets }
    }

    fn update(&mut self, msg: Self::Input, sender: ComponentSender<Self>) {
        match msg {
            SplitPaneMsg::Navigate(path) => {
                self.pending_history_push = Some(self.current_path.clone());
                self.load(&path, &sender);
            }
            SplitPaneMsg::GoBack => {
                if let Some(p) = self.back.pop() {
                    self.load(&p, &sender);
                }
            }
            SplitPaneMsg::GoUp => {
                if let Some(parent) = std::path::Path::new(&self.current_path).parent() {
                    let parent = parent.to_string_lossy().to_string();
                    if !parent.is_empty() {
                        self.pending_history_push = Some(self.current_path.clone());
                        self.load(&parent, &sender);
                    }
                }
            }
            SplitPaneMsg::EntryActivated(idx) => self.activate_entry(idx, &sender),
            SplitPaneMsg::Dropped(path) => {
                let dest = self.current_path.clone();
                let (paths, copy) = crate::dnd::parse(&path);
                // Corre en un hilo aparte — esto era move_paths SINCRÓNICO en
                // el handler: soltar un archivo/carpeta pesado congelaba la
                // ventana entera (mismo criterio que el panel principal, que
                // ya hace esto en hilo desde una revisión anterior).
                let s = sender.clone();
                std::thread::spawn(move || {
                    let result = crate::dnd::transfer(paths, dest, copy);
                    s.input(SplitPaneMsg::DropMovedDone(result));
                });
            }
            SplitPaneMsg::DropMovedDone(result) => {
                match result {
                    Ok(()) => {
                        let cur = self.current_path.clone();
                        self.load(&cur, &sender);
                    }
                    Err(e) => {
                        self.error = Some(format!("No se pudo mover: {e}"));
                    }
                }
            }
            SplitPaneMsg::NewTab(path) => {
                let _ = sender.output(SplitPaneOutput::NewTab(path));
            }
            SplitPaneMsg::Refresh => {
                let cur = self.current_path.clone();
                self.load(&cur, &sender);
            }
            SplitPaneMsg::DirLoadBatch(gen, batch) => {
                if gen != self.load_gen {
                    return; // tanda vieja
                }
                let first_batch = self.load_gen_cleared != gen;
                if first_batch {
                    self.rows.clear();
                    self.list.clear();
                    self.grid_list.clear();
                    self.load_gen_cleared = gen;
                }
                for entry in batch {
                    if !entry.dotfile_hidden && !entry.app_hidden {
                        // Mismo filtro de "ruido" que filter_entries en
                        // main.rs — el panel dividido respeta la vista simple igual que el principal.
                        if self.simple_mode {
                            if let Some(ext) = &entry.extension {
                                if crate::NOISE_EXTENSIONS.contains(&ext.to_lowercase().as_str()) {
                                    continue;
                                }
                            }
                        }
                        self.rows.push(entry);
                    }
                }
                // Repintar a lo sumo cada ~120 ms mientras llegan tandas (el cierre lo hace DirLoadDone).
                if first_batch || self.last_sync.elapsed() > std::time::Duration::from_millis(120) {
                    self.sync_view();
                }
            }
            SplitPaneMsg::SetViewGrid(grid) => {
                if self.grid != grid {
                    self.grid = grid;
                    // Se vacían las dos listas y se relee la carpeta para llenar la que corresponde.
                    self.rows.clear();
                    self.list.clear();
                    self.grid_list.clear();
                    let cur = self.current_path.clone();
                    self.load(&cur, &sender);
                }
            }
            SplitPaneMsg::DropFailed(e) => {
                self.error = Some(format!("No se pudo mover: {e}"));
            }
            SplitPaneMsg::SetSimpleMode(on) => {
                self.simple_mode = on;
                // Repoblar con el filtro nuevo sin releer la carpeta —
                // las tandas ya acumuladas en la factory incluyen lo que
                // ahora hay que esconder (y viceversa), así que hace
                // falta una recarga real.
                let cur = self.current_path.clone();
                self.load(&cur, &sender);
            }
            SplitPaneMsg::ContextMenuAt(idx, x, y) => {
                self.context_idx = Some(idx);
                for btn in self.context_item_only_btns.iter() {
                    btn.set_sensitive(true);
                }
                if !self.active().is_selected(idx) {
                    self.active().select_only(&[idx]);
                }
                self.popup_context_menu(x, y);
            }
            SplitPaneMsg::ContextMenuAtBackground(x, y) => {
                self.context_idx = None;
                for btn in self.context_item_only_btns.iter() {
                    btn.set_sensitive(false);
                }
                self.list.unselect_all();
                self.grid_list.unselect_all();
                self.popup_context_menu(x, y);
            }
            SplitPaneMsg::ContextOpen => {
                if let Some(idx) = self.target_idx() {
                    self.activate_entry(idx, &sender);
                }
            }
            SplitPaneMsg::SelectAll => {
                self.active().select_all();
            }
            SplitPaneMsg::ContextRename => {
                if let Some(idx) = self.target_idx() {
                    if let Some(entry) = self.entry_at(idx) {
                        if let Some(window) = self.window() {
                            let old_path = entry.path.clone();
                            let s = sender.clone();
                            dialogs::prompt_file_name(&window, "Renombrar", "Nombre:", &entry.name, entry.is_dir, move |new_name| {
                                s.input(SplitPaneMsg::PerformRename(old_path.clone(), new_name));
                            });
                        }
                    }
                }
            }
            SplitPaneMsg::PerformRename(old_path, new_name) => {
                let s = sender.clone();
                std::thread::spawn(move || {
                    s.input(SplitPaneMsg::RenameDone(fs_ops::rename_path(old_path, new_name)));
                });
            }
            SplitPaneMsg::RenameDone(result) => {
                if let Err(e) = result {
                    self.error = Some(format!("No se pudo renombrar: {e}"));
                }
                let cur = self.current_path.clone();
                self.load(&cur, &sender);
            }
            SplitPaneMsg::ContextDelete => {
                let paths = self.selected_paths();
                if paths.is_empty() {
                    return;
                }
                let Some(window) = self.window() else { return };
                let n = paths.len();
                let name = std::path::Path::new(&paths[0]).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                let msg = if n == 1 { format!("'{name}' va a la papelera. ¿Continuar?") } else { format!("{n} ítems van a la papelera. ¿Continuar?") };
                let s = sender.clone();
                dialogs::confirm(&window, "Eliminar", &msg, "Eliminar", true, move || {
                    s.input(SplitPaneMsg::PerformDelete(paths.clone()));
                });
            }
            SplitPaneMsg::PerformDelete(paths) => {
                let s = sender.clone();
                std::thread::spawn(move || {
                    s.input(SplitPaneMsg::DeleteDone(fs_ops::delete_to_trash(paths)));
                });
            }
            SplitPaneMsg::DeleteDone(result) => {
                if let Err(e) = result {
                    self.error = Some(format!("No se pudo eliminar: {e}"));
                }
                let cur = self.current_path.clone();
                self.load(&cur, &sender);
            }
            SplitPaneMsg::ContextToMain(copy) => {
                let paths = self.selected_paths();
                if !paths.is_empty() {
                    let _ = sender.output(SplitPaneOutput::Transfer(paths, copy));
                }
            }
            SplitPaneMsg::ContextCopy => {
                let paths = self.selected_paths();
                if !paths.is_empty() {
                    crate::sysclip::publish(&paths, false);
                    self.clipboard = Some((ClipMode::Copy, paths));
                }
            }
            SplitPaneMsg::ContextCut => {
                let paths = self.selected_paths();
                if !paths.is_empty() {
                    crate::sysclip::publish(&paths, true);
                    self.clipboard = Some((ClipMode::Cut, paths));
                }
            }
            SplitPaneMsg::ContextPaste => {
                // El portapapeles del sistema manda (Escritorio, Dolphin,
                // el panel principal); si no hay archivos ahí, el interno.
                let s = sender.clone();
                crate::sysclip::read(move |found| match found {
                    Some((cut, paths)) => s.input(SplitPaneMsg::PasteFromSystem(cut, paths)),
                    None => s.input(SplitPaneMsg::PasteInternal),
                });
            }
            SplitPaneMsg::PasteFromSystem(cut, paths) => {
                self.clipboard = Some((if cut { ClipMode::Cut } else { ClipMode::Copy }, paths));
                sender.input(SplitPaneMsg::PasteInternal);
            }
            SplitPaneMsg::PasteInternal => {
                if let Some((mode, paths)) = self.clipboard.clone() {
                    let dest = self.current_path.clone();
                    let s = sender.clone();
                    std::thread::spawn(move || {
                        let result = match mode {
                            ClipMode::Copy => fs_ops::copy_paths(paths, dest, fs_ops::ConflictMode::AutoRename),
                            ClipMode::Cut => fs_ops::move_paths(paths, dest, fs_ops::ConflictMode::AutoRename).map(|_pairs| ()),
                        };
                        s.input(SplitPaneMsg::PasteDone(result, mode));
                    });
                } else {
                    // Pedido real (revisión de comodidad): "el
                    // portapapeles del panel dividido falla en silencio
                    // si está vacío" — este panel tiene su propio
                    // portapapeles, separado del principal (ver el
                    // comentario grande de ClipMode más arriba); pegar
                    // sin haber copiado/cortado ACÁ antes antes no
                    // avisaba nada.
                    self.error = Some("No hay nada copiado/cortado en este panel para pegar".to_string());
                }
            }
            SplitPaneMsg::PasteDone(result, mode) => {
                if let Err(e) = result {
                    self.error = Some(format!("No se pudo pegar: {e}"));
                } else {
                    if matches!(mode, ClipMode::Cut) {
                        self.clipboard = None;
                        crate::sysclip::clear();
                    }
                    let cur = self.current_path.clone();
                    self.load(&cur, &sender);
                }
            }
            SplitPaneMsg::ContextProperties => {
                if let Some(idx) = self.target_idx() {
                    if let Some(entry) = self.entry_at(idx) {
                        if let Some(window) = self.window() {
                            match fs_ops::get_properties(entry.path.clone()) {
                                Ok(props) => {
                                    let s = sender.clone();
                                    crate::properties::show(&window, props, move || s.input(SplitPaneMsg::Refresh));
                                }
                                Err(e) => self.error = Some(format!("No se pudieron leer las propiedades: {e}")),
                            }
                        }
                    }
                }
            }
            SplitPaneMsg::ExternalChangeDetected(path) => {
                if path == self.current_path {
                    self.watch_gen.set(self.watch_gen.get() + 1);
                    let gen = self.watch_gen.get();
                    let watch_gen = self.watch_gen.clone();
                    let s = sender.clone();
                    gtk::glib::source::timeout_add_local_once(std::time::Duration::from_millis(400), move || {
                        if watch_gen.get() == gen {
                            s.input(SplitPaneMsg::Refresh);
                        }
                    });
                }
            }
            SplitPaneMsg::RefreshGit => self.refresh_git(&sender),
            SplitPaneMsg::GitLoaded(dir, status) => {
                let (changed, again) = self.git.finished(dir, status, &self.current_path);
                if changed && !self.loading {
                    self.sync_view();
                }
                if again {
                    self.refresh_git(&sender);
                }
            }
            SplitPaneMsg::DirLoadDone(gen, path, result) => {
                if gen != self.load_gen {
                    return; // resultado viejo
                }
                self.loading = false;
                self.refresh_git(&sender);
                // Una carpeta vacía (o que no se pudo leer) no manda ninguna tanda: sin esto
                // quedaban a la vista los archivos de la carpeta anterior.
                if self.load_gen_cleared != gen {
                    self.rows.clear();
                    self.list.clear();
                    self.grid_list.clear();
                    self.load_gen_cleared = gen;
                }
                self.sync_view();
                match result {
                    Ok(()) => {
                        if let Some(prev) = self.pending_history_push.take() {
                            self.back.push(prev);
                        }
                    }
                    Err(e) => {
                        self.error = Some(format!("No se pudo abrir '{path}': {e}"));
                        self.pending_history_push = None;
                    }
                }
            }
        }
    }
}

impl SplitPaneModel {
    /// La carpeta que muestra este panel.
    pub fn current_path(&self) -> &str {
        &self.current_path
    }

    /// Rutas de TODO lo seleccionado ahora mismo — usado por Copiar/
    /// Cortar/Eliminar (mismo criterio que selected_entries() en
    /// main.rs, ahora que este panel tiene selección múltiple de verdad).
    /// Fila sobre la que actúa una acción: la del último clic derecho si sigue seleccionada;
    /// si no (atajo de teclado), la primera seleccionada.
    fn target_idx(&self) -> Option<i32> {
        let sel = self.active().selected_indices();
        match self.context_idx {
            Some(i) if sel.contains(&(i as usize)) => Some(i),
            _ => sel.first().map(|&i| i as i32),
        }
    }

    fn selected_paths(&self) -> Vec<String> {
        self.active().selected_indices().into_iter().filter_map(|i| self.rows.get(i).map(|e| e.path.clone())).collect()
    }

    fn refresh_git(&mut self, sender: &ComponentSender<Self>) {
        if crate::preferences::load().git_off {
            if self.git.clear() {
                self.sync_view();
            }
            return;
        }
        let s = sender.clone();
        self.git.request(&self.current_path, move |dir, status| s.input(SplitPaneMsg::GitLoaded(dir, status)));
    }

    /// La lista que se está viendo (detalles o grilla).
    fn active(&self) -> &vlist::FileList {
        if self.grid { &self.grid_list } else { &self.list }
    }

    /// Pasa `rows` a la lista activa (solo toca lo que cambió).
    fn sync_view(&mut self) {
        self.last_sync = std::time::Instant::now();
        let icon_size = if self.grid { 48 } else { 20 };
        let rows: Vec<vlist::RowData> = self.rows.iter().map(|e| vlist::RowData { entry: e.clone(), secondary_count: 0, cut: false, subpath: None, git: self.git.mark(&self.current_path, &e.path, &e.name) }).collect();
        self.active().sync(rows, icon_size);
    }

    /// La entrada en la posición `idx` de la vista activa.
    fn entry_at(&self, idx: i32) -> Option<fs_ops::EntryMeta> {
        self.rows.get(idx as usize).cloned()
    }

    /// Abre el menú contextual en (x, y), coordenadas de la vista activa. El
    /// popover se cuelga del Stack que contiene las dos vistas (nunca de la
    /// lista/grilla: ver el gotcha de popovers en las notas de desarrollo).
    fn popup_context_menu(&self, x: f64, y: f64) {
        let active: gtk::Widget = self.active().widget().clone();
        let Some(stack) = active.ancestor(gtk::Stack::static_type()) else { return };
        let (tx, ty) = active.translate_coordinates(&stack, x, y).unwrap_or((x, y));
        self.context_popover.unparent();
        self.context_popover.set_parent(&stack);
        let rect = gtk::gdk::Rectangle::new(tx as i32, ty as i32, 1, 1);
        self.context_popover.set_pointing_to(Some(&rect));
        self.context_popover.popup();
    }

    /// La ventana real de verdad — este panel no la recibe en Init (solo
    /// la ruta de arranque), así que se resuelve on-demand subiendo por
    /// el árbol de widgets (root()) recién cuando hace falta (Renombrar/
    /// Eliminar/Propiedades) — para entonces el panel ya está anclado a
    /// la ventana real, root() no puede dar None salvo un bug de verdad.
    fn window(&self) -> Option<gtk::Window> {
        self.list.widget().root().and_then(|r| r.downcast::<gtk::Window>().ok())
    }

    fn activate_entry(&mut self, idx: i32, sender: &ComponentSender<Self>) {
        if let Some(entry) = self.entry_at(idx) {
            if entry.is_dir {
                self.pending_history_push = Some(self.current_path.clone());
                self.load(&entry.path, sender);
            } else if waypoint_core::archive::is_archive_extension(&entry.path) {
                let _ = sender.output(SplitPaneOutput::Open(waypoint_core::archive::make_virtual_root(&entry.path)));
            } else {
                let _ = fs_ops::open_path(entry.path);
            }
        }
    }

    /// Ver el comentario grande junto a `load_gen` arriba — carga en otro
    /// hilo, en tandas, y "entra" a la carpeta (current_path) de una,
    /// antes de que termine de leer nada.
    fn load(&mut self, path: &str, sender: &ComponentSender<Self>) {
        self.load_gen += 1;
        let gen = self.load_gen;
        self.loading = true;
        self.current_path = path.to_string();
        self.error = None;

        {
            let s = sender.clone();
            let _ = waypoint_core::watch::watch_dir_secondary(path.to_string(), move |changed_path| {
                s.input(SplitPaneMsg::ExternalChangeDetected(changed_path));
            });
        }

        let path_owned = path.to_string();
        let s = sender.clone();
        std::thread::spawn(move || {
            let batch_sender = s.clone();
            let result = fs_ops::list_dir_progressive(path_owned.clone(), |batch| {
                batch_sender.input(SplitPaneMsg::DirLoadBatch(gen, batch));
            });
            s.input(SplitPaneMsg::DirLoadDone(gen, path_owned, result));
        });
    }
}
