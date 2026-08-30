// Ventana real (no el piso de prueba anterior): barra lateral navegable a
// la izquierda + listado de archivos a la derecha, con un `Gtk::Paned` de
// verdad en el medio (arrastrable, a diferencia del ancho fijo que tiene
// hoy la barra lateral de la versión web — ver la conversación sobre la
// migración). Papelera todavía no tiene vista propia: por ahora muestra un
// aviso en vez de inventar contenido.
mod app_icon;
mod dialogs;
mod entry_row;
mod grid_entry_row;
mod icon_theme_dialog;
mod installed_apps;
mod preferences;
mod rules_dialog;
mod sidebar;
mod split_pane;
mod trash_row;
mod utility_dialogs;

use entry_row::EntryRow;
use grid_entry_row::GridEntryRow;
use split_pane::SplitPaneModel;
use explorador_core::fs_ops::{self, EntryMeta, TrashEntry};
use gtk::prelude::*;
use relm4::factory::FactoryVecDeque;
use relm4::prelude::*;
use sidebar::{SidebarModel, SidebarOutput};
use trash_row::{TrashRow, TrashRowOutput};

// Restos de descargas a medio bajar — vista simple los esconde en
// CUALQUIER carpeta, no solo en Descargas (mismo criterio que la
// versión web).
const NOISE_EXTENSIONS: &[&str] = &["part", "crdownload", "download"];

#[derive(PartialEq, Eq, Clone, Copy, Debug)]
enum Mode {
    Folder,
    Trash,
}

#[derive(PartialEq, Eq, Clone, Copy, Debug)]
enum ViewMode {
    List,
    Grid,
}

#[derive(Clone, Copy, Debug)]
enum ClipMode {
    Copy,
    Cut,
}

/// Estado propio de UNA pestaña — se guarda/restaura entero al cambiar de
/// pestaña. La UI (listado, popover, atajos...) es UNA sola compartida por
/// todas las pestañas, que se repinta con el estado de la que esté activa
/// — no hay N copias de todo el árbol de widgets, solo N registros de
/// "dónde estaba parada cada una". Pantalla dividida (dos pestañas visibles
/// A LA VEZ, lado a lado) queda pendiente — esto es "pestañas" en el
/// sentido de Windows Explorer/Dolphin, cambiables de a una.
#[derive(Clone, Debug)]
struct TabState {
    path: String,
    back: Vec<String>,
    forward: Vec<String>,
}

struct AppModel {
    sidebar: Controller<SidebarModel>,
    entries: FactoryVecDeque<EntryRow>,
    current_path: String,
    error: Option<String>,
    // Historial de verdad (no solo sidebar): atrás/adelante como cualquier
    // explorador. `back` guarda las carpetas anteriores, `forward` las que
    // se "deshacen" al ir para atrás — navegar a algo nuevo (no por
    // atrás/adelante) vacía `forward`, como en cualquier navegador.
    back: Vec<String>,
    forward: Vec<String>,
    tabs: Vec<TabState>,
    active_tab: usize,
    tab_bar_host: gtk::Box,
    // Menú de clic derecho: se arma UNA vez (no uno por fila) y se
    // reposiciona/rellena cada vez — `context_idx` es sobre qué fila del
    // listado actual se hizo clic derecho la última vez.
    context_popover: gtk::Popover,
    context_idx: Option<i32>,
    secondary_menu_host: gtk::Box,
    // Se reconstruye cada vez ("Abrir con…" depende del mimetype de CADA
    // entrada) pero el Popover en sí es el mismo de siempre — evita ir
    // creando y desechando Popovers reales cada clic.
    open_with_popover: gtk::Popover,
    // Menú de clic derecho en el FONDO (ningún archivo puntual) — Nueva
    // carpeta/archivo/plantilla, Pegar, Actualizar. Separado del de arriba
    // porque las opciones no tienen nada que ver con un ítem concreto.
    background_popover: gtk::Popover,
    context_pos: (f64, f64),
    // Clon del mismo widget que ya tiene `entries` (GObject: clonarlo es
    // barato, es una referencia con conteo, no una copia de verdad) — así
    // `update()` puede preguntar "¿qué fila está seleccionada ahora?" para
    // Supr sin tener que ir arrastrando el índice a mano por mensajes.
    list_widget: gtk::ListBox,
    grid_entries: FactoryVecDeque<GridEntryRow>,
    view_mode: ViewMode,
    // En el mismo orden que `entries`/`grid_entries` — el grupo de la fila
    // `i` es `groups[i]` (mismo índice que ya usan EntryActivatedIndex/
    // ContextMenuAt). Filas SIN nada agrupado igual tienen su FileGroup
    // acá (con `secondary` vacío), no solo las agrupadas.
    groups: Vec<explorador_core::relations::FileGroup>,
    // Pantalla dividida: panel navegable propio (no comparte estado con
    // el principal). Se crea UNA sola vez al arrancar (no cada vez que se
    // prende el toggle) — así su navegación no se pierde al apagar y
    // volver a prender el split.
    split_pane: Controller<SplitPaneModel>,
    split_view: bool,
    mode: Mode,
    trash_entries: FactoryVecDeque<TrashRow>,
    // Ventana raíz — hace falta como "padre" de los diálogos modales
    // (renombrar, nueva carpeta, propiedades, confirmar borrado).
    window: gtk::Window,
    show_hidden: bool,
    simple_mode: bool,
    downloads_dir: Option<String>,
    installed_apps_host: gtk::Box,
    installed_apps_host_grid: gtk::Box,
    // Portapapeles PROPIO de la app (no el del sistema) — mismo criterio
    // que la versión web: cortar/copiar archivos es un estado interno,
    // "copiar ruta" (texto) sí usa el portapapeles real del sistema.
    clipboard: Option<(ClipMode, Vec<String>)>,
    // Vacío = sin buscar. Sin campo de widget guardado en el modelo (no
    // hace falta arrastrarlo a mano como `list_widget`/`context_popover` —
    // este SÍ se puede declarar 100% dentro del view!, no necesita que
    // `update()` le pregunte nada al widget en sí).
    search_query: String,
    // Optimización: leer una carpeta (list_dir/search_dir — I/O real,
    // sniffing de mimetype, resolución de íconos por archivo) corre en un
    // hilo aparte para no trabar la ventana mientras tanto. `load_gen` es
    // el mismo truco "requestId" que ya usaba la versión web: si el
    // usuario navegó a otro lado antes de que termine una lectura vieja,
    // esa respuesta llega igual pero se descarta (compara contra el
    // generation que tenía en el momento de pedirse).
    load_gen: u64,
    // Qué carpeta empujar al historial cuando termine la carga que se
    // acaba de pedir — None para una recarga común (mismo path, no es
    // "navegar" a nada nuevo). navigate() lo deja seteado, load() por su
    // cuenta (refrescos internos) lo deja en None.
    pending_history_push: Option<String>,
}

#[derive(Debug, Clone)]
enum AppMsg {
    Navigate(String),
    OpenTrash,
    EntryActivatedIndex(i32),
    GoBack,
    GoForward,
    GoUp,
    ContextMenuAt(i32, f64, f64),
    BackgroundMenuAt(f64, f64),
    OpenSecondary(String),
    ContextOpen,
    ContextCopyPath,
    ContextDelete,
    Refresh,
    DeleteSelected,
    RestoreTrashItem(TrashEntry),
    PerformDelete(Vec<String>),
    ContextRename,
    ContextCopy,
    ContextCut,
    ContextDuplicate,
    ContextRunInTerminal,
    ContextNote,
    PerformNote(String, String),
    ContextOpenWith,
    OpenWithApp(String, String),
    ContextProperties,
    RenameSelected,
    PerformRename(String, String),
    NewFolder,
    NewFile,
    NewFromTemplate,
    PerformNewFolder(String),
    PerformNewFile(String),
    PerformNewFromTemplate(String, String),
    ContextAddAsTemplate,
    ContextCreateShortcut,
    ToggleHidden,
    ToggleSimpleMode,
    ToggleViewMode,
    ToggleSplitView,
    DroppedFromSplit(String),
    CopySelected,
    CutSelected,
    Paste,
    SearchChanged(String),
    ContextAddBookmark,
    ContextCustomIcon,
    ContextExtract,
    ContextShareEmail,
    ContextShareBluetooth,
    ContextShareKdeConnect,
    OpenIconThemes,
    OpenDiskUsage,
    OpenDuplicates,
    OpenAppearance,
    OpenDefaultAppSettings,
    OpenRulesManager,
    NewTab,
    SwitchTab(usize),
    CloseTab(usize),
    TearOutTab(usize, String),
    DirLoaded(u64, String, Result<Vec<EntryMeta>, String>),
}

#[relm4::component]
impl SimpleComponent for AppModel {
    /// Carpeta donde arrancar (None = Inicio) — viene del primer
    /// argumento de línea de comandos (ver main(), abajo del todo), lo
    /// que deja tanto abrir esta app apuntando a una carpeta puntual
    /// (asociación de mimetype "inode/directory") como "arrancar" una
    /// pestaña en una ventana nueva de verdad (ver ContextTearOutTab).
    type Init = Option<String>;
    type Input = AppMsg;
    type Output = ();

    view! {
        gtk::Window {
            set_title: Some("Explorador"),
            set_default_width: 1000,
            set_default_height: 640,

            // Barra de título propia: ícono real de la app (que además es
            // el botón de Preferencias — un solo elemento, no dos sueltos)
            // + las pestañas + "+" pegado a la última, todo del lado
            // izquierdo (pack_start, no un title_widget — ese GTK lo
            // centra solo, y acá el original quería todo agrupado a la
            // izquierda) — y minimizar/maximizar/cerrar de fábrica hechos
            // a mano del lado derecho (mismos nombres de ícono simbólico
            // que ya usa la decoración nativa de KWin, se recolorean
            // solos con el tema gracias a que GTK ya sabe tratar un
            // ícono "-symbolic" como una máscara, no hace falta el truco
            // de máscara CSS a mano que hizo falta en el webview). Usar
            // Gtk::HeaderBar (no decorated:false a mano) es justamente
            // para no perder gratis el arrastre/doble-clic-maximiza/
            // esquinas de resize que ya trae resuelto KWin para esto.
            #[wrap(Some)]
            set_titlebar = &gtk::HeaderBar {
                set_show_title_buttons: false,
                add_css_class: "explorador-headerbar",

                pack_start = &gtk::MenuButton {
                    add_css_class: "flat",
                    set_tooltip_text: Some("Preferencias"),
                    #[wrap(Some)]
                    set_child = &gtk::Image {
                        set_pixel_size: 20,
                        set_paintable: Some(&app_icon::texture()),
                    },
                    #[wrap(Some)]
                    set_popover = &gtk::Popover {
                        gtk::Box {
                            set_orientation: gtk::Orientation::Vertical,
                            set_spacing: 2,
                            set_margin_all: 4,

                            gtk::Button {
                                set_label: "Temas de íconos…",
                                add_css_class: "flat",
                                connect_clicked[sender] => move |_| sender.input(AppMsg::OpenIconThemes),
                            },
                            gtk::Button {
                                set_label: "Analizar espacio en disco…",
                                add_css_class: "flat",
                                connect_clicked[sender] => move |_| sender.input(AppMsg::OpenDiskUsage),
                            },
                            gtk::Button {
                                set_label: "Buscar duplicados…",
                                add_css_class: "flat",
                                connect_clicked[sender] => move |_| sender.input(AppMsg::OpenDuplicates),
                            },
                            gtk::Button {
                                set_label: "Apariencia…",
                                add_css_class: "flat",
                                connect_clicked[sender] => move |_| sender.input(AppMsg::OpenAppearance),
                            },
                            gtk::Button {
                                set_label: "Explorador predeterminado / Meta+E…",
                                add_css_class: "flat",
                                connect_clicked[sender] => move |_| sender.input(AppMsg::OpenDefaultAppSettings),
                            },
                            gtk::Button {
                                set_label: "Reglas de relación entre archivos…",
                                add_css_class: "flat",
                                connect_clicked[sender] => move |_| sender.input(AppMsg::OpenRulesManager),
                            },
                        }
                    },
                },

                pack_start = &gtk::Box {
                    set_orientation: gtk::Orientation::Horizontal,
                    set_spacing: 2,
                    set_margin_start: 6,

                    #[name(tab_bar_host)]
                    gtk::Box {
                        set_orientation: gtk::Orientation::Horizontal,
                        set_spacing: 2,
                    },

                    gtk::Button {
                        set_icon_name: "list-add",
                        set_tooltip_text: Some("Nueva pestaña"),
                        add_css_class: "flat",
                        connect_clicked[sender] => move |_| sender.input(AppMsg::NewTab),
                    },
                },

                pack_end = &gtk::Button {
                    add_css_class: "flat",
                    set_icon_name: "window-close-symbolic",
                    set_tooltip_text: Some("Cerrar"),
                    connect_clicked[root] => move |_| root.close(),
                },
                pack_end = &gtk::Button {
                    add_css_class: "flat",
                    set_icon_name: "window-maximize-symbolic",
                    set_tooltip_text: Some("Maximizar/restaurar"),
                    connect_clicked[root] => move |_| {
                        if root.is_maximized() { root.unmaximize(); } else { root.maximize(); }
                    },
                },
                pack_end = &gtk::Button {
                    add_css_class: "flat",
                    set_icon_name: "window-minimize-symbolic",
                    set_tooltip_text: Some("Minimizar"),
                    connect_clicked[root] => move |_| root.minimize(),
                },
            },

            // Atajos globales de la ventana — Backspace/F5/Supr son los
            // mismos tres que ya tiene la versión web (goUp/refresh/
            // delete-a-la-papelera). Alt+flechas para atrás/adelante queda
            // para la próxima pasada.
            add_controller = gtk::EventControllerKey {
                connect_key_pressed[sender] => move |_, key, _, state| {
                    use gtk::gdk::{Key, ModifierType};
                    let ctrl = state.contains(ModifierType::CONTROL_MASK);
                    let shift = state.contains(ModifierType::SHIFT_MASK);
                    let msg = match (key, ctrl, shift) {
                        (Key::BackSpace, false, _) => Some(AppMsg::GoUp),
                        (Key::F5, ..) => Some(AppMsg::Refresh),
                        (Key::Delete, ..) => Some(AppMsg::DeleteSelected),
                        (Key::F2, ..) => Some(AppMsg::RenameSelected),
                        (Key::c, true, false) => Some(AppMsg::CopySelected),
                        (Key::x, true, false) => Some(AppMsg::CutSelected),
                        (Key::v, true, false) => Some(AppMsg::Paste),
                        (Key::h, true, false) => Some(AppMsg::ToggleHidden),
                        (Key::n, true, true) => Some(AppMsg::NewFolder),
                        _ => None,
                    };
                    match msg {
                        Some(m) => { sender.input(m); gtk::glib::Propagation::Stop }
                        None => gtk::glib::Propagation::Proceed,
                    }
                }
            },

            gtk::Paned {
                set_orientation: gtk::Orientation::Horizontal,
                set_position: 220,
                set_shrink_start_child: false,
                set_shrink_end_child: false,
                set_start_child: Some(model.sidebar.widget()),

                #[wrap(Some)]
                set_end_child = &gtk::Box {
                    set_orientation: gtk::Orientation::Vertical,

                    gtk::Box {
                        set_orientation: gtk::Orientation::Horizontal,
                        set_spacing: 6,
                        set_margin_all: 6,

                        // Grupo de navegación — juntos en una sola "pastilla"
                        // en vez de tres botones sueltos por ahí (pedido
                        // real: "recuerda guardar los botones... no
                        // dejarlos todos sueltos que ocupan mucho espacio").
                        gtk::Box {
                            add_css_class: "linked",

                            gtk::Button {
                                set_icon_name: "go-previous-symbolic",
                                set_tooltip_text: Some("Atrás"),
                                #[watch]
                                set_sensitive: !model.back.is_empty(),
                                connect_clicked[sender] => move |_| sender.input(AppMsg::GoBack),
                            },
                            gtk::Button {
                                set_icon_name: "go-next-symbolic",
                                set_tooltip_text: Some("Adelante"),
                                #[watch]
                                set_sensitive: !model.forward.is_empty(),
                                connect_clicked[sender] => move |_| sender.input(AppMsg::GoForward),
                            },
                            gtk::Button {
                                set_icon_name: "go-up-symbolic",
                                set_tooltip_text: Some("Subir un nivel"),
                                connect_clicked[sender] => move |_| sender.input(AppMsg::GoUp),
                            },
                        },

                        gtk::Label {
                            #[watch]
                            set_label: model.error.as_deref().unwrap_or(&model.current_path),
                            set_halign: gtk::Align::Start,
                            set_hexpand: true,
                            set_ellipsize: gtk::pango::EllipsizeMode::Middle,
                            set_margin_start: 8,
                        },

                        #[name(search_entry)]
                        gtk::SearchEntry {
                            set_placeholder_text: Some("Buscar en esta carpeta…"),
                            set_width_request: 180,
                            connect_search_changed[sender] => move |e| {
                                sender.input(AppMsg::SearchChanged(e.text().to_string()));
                            }
                        },

                        // Grupo de vista — mismo criterio, todos juntos.
                        gtk::Box {
                            add_css_class: "linked",

                            gtk::ToggleButton {
                                set_icon_name: "view-conceal-symbolic",
                                set_tooltip_text: Some("Mostrar ocultos (Ctrl+H)"),
                                #[watch]
                                #[block_signal(hidden_toggle_handler)]
                                set_active: model.show_hidden,
                                connect_toggled[sender] => move |_| sender.input(AppMsg::ToggleHidden) @hidden_toggle_handler,
                            },
                            gtk::ToggleButton {
                                set_icon_name: "starred-symbolic",
                                set_tooltip_text: Some("Vista simple (esconde ruido en Descargas, agrega apps/juegos instalados)"),
                                #[watch]
                                #[block_signal(simple_toggle_handler)]
                                set_active: model.simple_mode,
                                connect_toggled[sender] => move |_| sender.input(AppMsg::ToggleSimpleMode) @simple_toggle_handler,
                            },
                            gtk::Button {
                                #[watch]
                                set_icon_name: if model.view_mode == ViewMode::List { "view-grid-symbolic" } else { "view-list-symbolic" },
                                #[watch]
                                set_tooltip_text: Some(if model.view_mode == ViewMode::List { "Vista de grilla" } else { "Vista de lista" }),
                                connect_clicked[sender] => move |_| sender.input(AppMsg::ToggleViewMode),
                            },
                            gtk::ToggleButton {
                                set_icon_name: "view-dual-symbolic",
                                set_tooltip_text: Some("Pantalla dividida"),
                                #[watch]
                                #[block_signal(split_toggle_handler)]
                                set_active: model.split_view,
                                connect_toggled[sender] => move |_| sender.input(AppMsg::ToggleSplitView) @split_toggle_handler,
                            },
                        },

                        gtk::Button {
                            set_icon_name: "edit-paste-symbolic",
                            set_tooltip_text: Some("Pegar (Ctrl+V)"),
                            #[watch]
                            set_sensitive: model.clipboard.is_some(),
                            connect_clicked[sender] => move |_| sender.input(AppMsg::Paste),
                        },
                    },

                    #[name(content_paned)]
                    gtk::Paned {
                        set_orientation: gtk::Orientation::Horizontal,
                        set_vexpand: true,
                        set_shrink_start_child: false,
                        set_shrink_end_child: false,
                        set_resize_start_child: true,

                    #[wrap(Some)]
                    set_start_child = &gtk::Box {
                        set_orientation: gtk::Orientation::Vertical,

                    gtk::ScrolledWindow {
                        set_vexpand: true,
                        #[watch]
                        set_visible: model.mode == Mode::Folder && model.view_mode == ViewMode::List,

                        gtk::Box {
                            set_orientation: gtk::Orientation::Vertical,
                            // Clic derecho en el margen lateral de
                            // entry_list (más abajo) cae ACÁ, no en la
                            // lista — mismo menú de fondo.
                            add_controller = gtk::GestureClick {
                                set_button: 3,
                                connect_pressed[sender] => move |_, _, x, y| {
                                    sender.input(AppMsg::BackgroundMenuAt(x, y));
                                }
                            },

                            #[local_ref]
                            entry_list -> gtk::ListBox {
                                // Márgenes a los costados — pedido real:
                                // "centra los archivos y no hagas que
                                // ocupen todo el espacio a los lados, para
                                // poder dar clic derecho en un sitio sin
                                // darle a los archivos". Ese margen (y el
                                // espacio abajo de la última fila) es
                                // justo donde cae el clic derecho de
                                // "fondo" de más abajo.
                                set_margin_start: 32,
                                set_margin_end: 32,
                                set_margin_top: 8,
                                connect_row_activated[sender] => move |_, row| {
                                    sender.input(AppMsg::EntryActivatedIndex(row.index()));
                                },
                                add_controller = gtk::GestureClick {
                                    set_button: 3,
                                    connect_pressed[sender] => move |gesture, _, x, y| {
                                        let Some(list) = gesture.widget().and_then(|w| w.downcast::<gtk::ListBox>().ok()) else { return };
                                        match list.row_at_y(y as i32) {
                                            Some(row) => sender.input(AppMsg::ContextMenuAt(row.index(), x, y)),
                                            // Clic en el fondo (abajo de la
                                            // última fila) — menú de
                                            // "Nueva carpeta/archivo/..."
                                            // en vez del de un ítem puntual.
                                            None => sender.input(AppMsg::BackgroundMenuAt(x, y)),
                                        }
                                    }
                                },
                                // Soltar acá (arrastrado desde el panel de
                                // pantalla dividida) mueve el archivo a
                                // ESTA carpeta — misma idea que el
                                // DropTarget que ya tiene split_pane.rs.
                                add_controller = gtk::DropTarget {
                                    set_actions: gtk::gdk::DragAction::MOVE,
                                    set_types: &[gtk::glib::types::Type::STRING],
                                    connect_drop[sender] => move |_, value, _, _| {
                                        let Ok(path) = value.get::<String>() else { return false };
                                        sender.input(AppMsg::DroppedFromSplit(path));
                                        true
                                    }
                                }
                            },

                            // Vista simple: acá se cuelga la sección de
                            // "apps y juegos instalados" cuando corresponde
                            // (armada a mano en refresh_installed_apps, ver
                            // installed_apps.rs) — vacío el resto del
                            // tiempo, no ocupa nada. Pendiente: en vista de
                            // grilla esta sección no aparece todavía (vive
                            // solo acá, colgada de la vista de lista).
                            #[name(installed_apps_host)]
                            gtk::Box {
                                set_orientation: gtk::Orientation::Vertical,
                            }
                        }
                    },

                    gtk::ScrolledWindow {
                        set_vexpand: true,
                        #[watch]
                        set_visible: model.mode == Mode::Folder && model.view_mode == ViewMode::Grid,

                        gtk::Box {
                            set_orientation: gtk::Orientation::Vertical,
                            add_controller = gtk::GestureClick {
                                set_button: 3,
                                connect_pressed[sender] => move |_, _, x, y| {
                                    sender.input(AppMsg::BackgroundMenuAt(x, y));
                                }
                            },

                            #[local_ref]
                            grid_widget -> gtk::FlowBox {
                                set_valign: gtk::Align::Start,
                                set_halign: gtk::Align::Center,
                                set_selection_mode: gtk::SelectionMode::None,
                                set_activate_on_single_click: false,
                                set_homogeneous: true,
                                set_margin_start: 32,
                                set_margin_end: 32,
                                set_margin_top: 8,
                                connect_child_activated[sender] => move |_, child| {
                                    sender.input(AppMsg::EntryActivatedIndex(child.index()));
                                },
                                add_controller = gtk::GestureClick {
                                    set_button: 3,
                                    connect_pressed[sender] => move |gesture, _, x, y| {
                                        let Some(flow) = gesture.widget().and_then(|w| w.downcast::<gtk::FlowBox>().ok()) else { return };
                                        match flow.child_at_pos(x as i32, y as i32) {
                                            Some(child) => sender.input(AppMsg::ContextMenuAt(child.index(), x, y)),
                                            None => sender.input(AppMsg::BackgroundMenuAt(x, y)),
                                        }
                                    }
                                }
                            },

                            // Mismo host de vista simple que ya cuelga
                            // debajo de la lista (ver installed_apps_host)
                            // pero para cuando la vista activa es la
                            // grilla — refresh_installed_apps llena los
                            // dos a la vez, nunca los dos con contenido al
                            // mismo tiempo (uno de los dos Box entero
                            // queda oculto por el #[watch] de más arriba).
                            #[name(installed_apps_host_grid)]
                            gtk::Box {
                                set_orientation: gtk::Orientation::Vertical,
                            }
                        }
                    },

                    gtk::ScrolledWindow {
                        set_vexpand: true,
                        #[watch]
                        set_visible: model.mode == Mode::Trash,

                        #[local_ref]
                        trash_list -> gtk::ListBox {}
                    }
                    }, // cierra el Box de start_child

                    // Sin end_child (None) cuando split_view está apagado
                    // — así el Paned queda sin partir nada, ancho completo
                    // para el panel principal (nada de una manija de
                    // resize fantasma ocupando espacio de más).
                    #[watch]
                    set_end_child: if model.split_view { Some(model.split_pane.widget()) } else { None },
                    } // cierra content_paned
                }
            }
        }
    }

    fn init(init_path: Self::Init, root: Self::Root, sender: ComponentSender<Self>) -> ComponentParts<Self> {
        preferences::apply_theme(&preferences::load().theme);
        app_icon::install_taskbar_icon_best_effort();
        root.set_icon_name(Some("explorador-gtk"));
        // CSS propio — la medallita de "archivos agrupados" (ver
        // entry_row.rs/grid_entry_row.rs) más un repaso de estilo real
        // (pedido: "se ve demasiado del sistema, estilizala"): la barra de
        // título propia sin la sombra/degradé por defecto de GtkHeaderBar,
        // y las pestañas como "pastillas" redondeadas de verdad en vez de
        // depender de .linked (que highlighteaba mal el borde izquierdo de
        // la primera pestaña — bug real reportado: "se corta la caja a la
        // izquierda"). Todo con colores con nombre que ya trae GTK4
        // (@accent_bg_color, etc) — se adapta solo a cualquier tema/paleta
        // activa, no son colores fijos a mano.
        let css = gtk::CssProvider::new();
        css.load_from_data(
            "
            .relation-badge {
                background: @accent_bg_color; color: @accent_fg_color;
                border-radius: 999px; min-width: 14px; min-height: 14px;
                font-size: 9px; padding: 0 3px; margin: 2px;
            }
            .explorador-headerbar {
                padding: 2px 6px; box-shadow: none;
            }
            .tab-pill { border-radius: 8px; padding: 0; margin: 0; }
            .tab-pill button { border-radius: 8px; }
            .tab-pill:hover { background-color: alpha(currentColor, 0.08); }
            .tab-pill.active-tab { background-color: @accent_bg_color; }
            .tab-pill.active-tab button, .tab-pill.active-tab label { color: @accent_fg_color; }
            ",
        );
        if let Some(display) = gtk::gdk::Display::default() {
            gtk::style_context_add_provider_for_display(&display, &css, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION);
        }
        let dirs = explorador_core::user_dirs::get_user_dirs();
        let home = dirs.home.clone();
        // Carpeta real donde arranca ESTA ventana — si vino un argumento
        // de línea de comandos válido, esa; si no (o no existe más), Inicio.
        let start_path = init_path.filter(|p| std::path::Path::new(p).is_dir()).unwrap_or_else(|| home.clone());

        let sidebar = SidebarModel::builder()
            .launch(dirs)
            .forward(sender.input_sender(), |out| match out {
                SidebarOutput::Navigate(p) => AppMsg::Navigate(p),
                SidebarOutput::OpenTrash => AppMsg::OpenTrash,
                SidebarOutput::FilesMoved => AppMsg::Refresh,
            });

        let entries: FactoryVecDeque<EntryRow> = FactoryVecDeque::builder().launch(gtk::ListBox::new()).detach();
        let grid_entries: FactoryVecDeque<GridEntryRow> = FactoryVecDeque::builder().launch(gtk::FlowBox::new()).detach();
        let trash_entries: FactoryVecDeque<TrashRow> = FactoryVecDeque::builder()
            .launch(gtk::ListBox::new())
            .forward(sender.input_sender(), |out| match out {
                TrashRowOutput::Restore(entry) => AppMsg::RestoreTrashItem(entry),
            });
        let context_popover = gtk::Popover::new();
        context_popover.set_has_arrow(true);
        let open_with_popover = gtk::Popover::new();
        open_with_popover.set_has_arrow(true);
        let background_popover = gtk::Popover::new();
        let list_widget: gtk::ListBox = entries.widget().clone();
        // Selección múltiple de fábrica — Ctrl+clic/Shift+clic ya andan
        // solos, GtkListBox se encarga (no hay que reinventar nada de eso).
        list_widget.set_selection_mode(gtk::SelectionMode::Multiple);

        let mut model = AppModel {
            sidebar,
            entries,
            current_path: start_path.clone(),
            error: None,
            back: Vec::new(),
            forward: Vec::new(),
            tabs: vec![TabState { path: start_path.clone(), back: Vec::new(), forward: Vec::new() }],
            active_tab: 0,
            tab_bar_host: gtk::Box::new(gtk::Orientation::Horizontal, 2),
            context_popover,
            context_idx: None,
            secondary_menu_host: gtk::Box::new(gtk::Orientation::Vertical, 2),
            open_with_popover,
            background_popover,
            context_pos: (0.0, 0.0),
            list_widget,
            grid_entries,
            view_mode: ViewMode::List,
            groups: Vec::new(),
            split_pane: SplitPaneModel::builder().launch(home.clone()).detach(),
            split_view: false,
            mode: Mode::Folder,
            trash_entries,
            window: root.clone(),
            show_hidden: false,
            simple_mode: false,
            downloads_dir: explorador_core::user_dirs::get_user_dirs().download,
            installed_apps_host: gtk::Box::new(gtk::Orientation::Vertical, 0),
            installed_apps_host_grid: gtk::Box::new(gtk::Orientation::Vertical, 0),
            clipboard: None,
            search_query: String::new(),
            load_gen: 0,
            pending_history_push: None,
        };
        // Antes de tomar prestado `model.entries`/`model.trash_entries`
        // como referencia (entry_list/trash_list, usados más abajo hasta
        // el final de esta función) — load() necesita &mut model, no
        // puede correr después sin chocar con ese préstamo.
        model.load(&start_path, &sender);

        let entry_list = model.entries.widget();
        let trash_list = model.trash_entries.widget();
        let grid_widget = model.grid_entries.widget();
        let widgets = view_output!();
        // Reemplaza el Box vacío del struct literal (placeholder, nunca se
        // llegó a mostrar) por el de verdad que armó el view! — no hace
        // falta recalcular la sección de instalados de nuevo: arranca en
        // Inicio con vista simple apagada, así que no habría nada que
        // mostrar todavía de cualquier forma.
        model.installed_apps_host = widgets.installed_apps_host.clone();
        model.installed_apps_host_grid = widgets.installed_apps_host_grid.clone();
        model.tab_bar_host = widgets.tab_bar_host.clone();
        model.rebuild_tab_bar(&sender);

        // El popover se arma acá (a mano, no en el view! declarativo — no
        // hace falta que se reconstruya en cada render) y queda pegado al
        // propio listado: `set_pointing_to` con la posición del clic lo
        // hace aparecer justo donde se hizo clic derecho, como cualquier
        // menú contextual de verdad.
        model.context_popover.set_parent(entry_list);
        model.open_with_popover.set_parent(entry_list);
        model.background_popover.set_parent(entry_list);
        model.background_popover.set_has_arrow(false);
        {
            let bg_box = gtk::Box::new(gtk::Orientation::Vertical, 2);
            bg_box.set_margin_all(4);
            let mk = |label: &str, icon: &str| {
                let btn = gtk::Button::builder().build();
                let inner = gtk::Box::new(gtk::Orientation::Horizontal, 8);
                inner.append(&gtk::Image::from_icon_name(icon));
                let lbl = gtk::Label::new(Some(label));
                lbl.set_halign(gtk::Align::Start);
                inner.append(&lbl);
                btn.set_child(Some(&inner));
                btn.add_css_class("flat");
                btn.set_halign(gtk::Align::Fill);
                bg_box.append(&btn);
                btn
            };
            let new_folder_btn = mk("Nueva carpeta", "folder-new");
            let new_file_btn = mk("Nuevo archivo", "document-new");
            let new_template_btn = mk("Nuevo desde plantilla…", "text-x-generic-template");
            bg_box.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
            let paste_btn = mk("Pegar", "edit-paste");
            let refresh_btn = mk("Actualizar", "view-refresh");
            for (btn, msg) in [
                (&new_folder_btn, AppMsg::NewFolder),
                (&new_file_btn, AppMsg::NewFile),
                (&new_template_btn, AppMsg::NewFromTemplate),
                (&paste_btn, AppMsg::Paste),
                (&refresh_btn, AppMsg::Refresh),
            ] {
                let popover_ref = model.background_popover.clone();
                let s = sender.clone();
                btn.connect_clicked(move |_| {
                    popover_ref.popdown();
                    s.input(msg.clone());
                });
            }
            model.background_popover.set_child(Some(&bg_box));
        }
        let menu_box = gtk::Box::new(gtk::Orientation::Vertical, 2);
        menu_box.set_margin_top(4);
        menu_box.set_margin_bottom(4);
        menu_box.set_margin_start(4);
        menu_box.set_margin_end(4);
        model.context_popover.set_child(Some(&menu_box));
        // Se llena/vacía en cada ContextMenuAt con "Abrir también: X" por
        // cada archivo agrupado con el que se clickeó (ver
        // self.groups) — vacío (no ocupa nada) cuando no hay nada
        // agrupado con esa fila.
        menu_box.append(&model.secondary_menu_host);
        menu_box.append(&gtk::Separator::new(gtk::Orientation::Horizontal));

        let mk_item = |label: &str, css: &[&str]| {
            let btn = gtk::Button::builder().label(label).build();
            btn.add_css_class("flat");
            for c in css {
                btn.add_css_class(c);
            }
            btn.set_halign(gtk::Align::Fill);
            btn.child().unwrap().set_halign(gtk::Align::Start);
            btn
        };
        let open_btn = mk_item("Abrir", &[]);
        let open_with_btn = mk_item("Abrir con…", &[]);
        let copy_btn = mk_item("Copiar", &[]);
        let cut_btn = mk_item("Cortar", &[]);
        let copy_path_btn = mk_item("Copiar ruta", &[]);
        let dup_btn = mk_item("Duplicar aquí", &[]);
        let rename_btn = mk_item("Renombrar", &[]);
        let terminal_btn = mk_item("Ejecutar en la consola", &[]);
        let note_btn = mk_item("Nota…", &[]);
        let bookmark_btn = mk_item("Agregar a marcadores", &[]);
        let custom_icon_btn = mk_item("Cambiar ícono…", &[]);
        let template_btn = mk_item("Agregar como plantilla", &[]);
        let shortcut_btn = mk_item("Crear acceso directo aquí", &[]);
        let extract_btn = mk_item("Extraer aquí", &[]);
        let share_mail_btn = mk_item("Compartir por correo", &[]);
        let share_bt_btn = mk_item("Compartir por Bluetooth", &[]);
        let share_kde_btn = mk_item("Compartir con KDE Connect…", &[]);
        let props_btn = mk_item("Propiedades", &[]);
        let delete_btn = mk_item("Eliminar (a la papelera)", &["destructive-action"]);
        for b in [
            &open_btn, &open_with_btn, &copy_btn, &cut_btn, &copy_path_btn, &dup_btn, &rename_btn,
            &terminal_btn, &note_btn, &bookmark_btn, &custom_icon_btn, &template_btn, &shortcut_btn, &extract_btn, &share_mail_btn, &share_bt_btn,
            &share_kde_btn, &props_btn, &delete_btn,
        ] {
            menu_box.append(b);
        }

        // Cada botón: cerrar el popover y mandar el mensaje que le toca —
        // se repite el mismo par de líneas a propósito (clonar popover+
        // sender por botón), es más claro que armar un helper genérico acá.
        for (btn, msg) in [
            (&open_btn, AppMsg::ContextOpen),
            (&open_with_btn, AppMsg::ContextOpenWith),
            (&copy_btn, AppMsg::ContextCopy),
            (&cut_btn, AppMsg::ContextCut),
            (&copy_path_btn, AppMsg::ContextCopyPath),
            (&dup_btn, AppMsg::ContextDuplicate),
            (&rename_btn, AppMsg::ContextRename),
            (&terminal_btn, AppMsg::ContextRunInTerminal),
            (&note_btn, AppMsg::ContextNote),
            (&bookmark_btn, AppMsg::ContextAddBookmark),
            (&custom_icon_btn, AppMsg::ContextCustomIcon),
            (&template_btn, AppMsg::ContextAddAsTemplate),
            (&shortcut_btn, AppMsg::ContextCreateShortcut),
            (&extract_btn, AppMsg::ContextExtract),
            (&share_mail_btn, AppMsg::ContextShareEmail),
            (&share_bt_btn, AppMsg::ContextShareBluetooth),
            (&share_kde_btn, AppMsg::ContextShareKdeConnect),
            (&props_btn, AppMsg::ContextProperties),
            (&delete_btn, AppMsg::ContextDelete),
        ] {
            let popover_ref = model.context_popover.clone();
            let s = sender.clone();
            btn.connect_clicked(move |_| {
                popover_ref.popdown();
                s.input(msg.clone());
            });
        }

        ComponentParts { model, widgets }
    }

    fn update(&mut self, msg: Self::Input, sender: ComponentSender<Self>) {
        match msg {
            AppMsg::Navigate(path) => self.navigate(path, &sender),
            AppMsg::OpenTrash => {
                self.mode = Mode::Trash;
                self.current_path = "Papelera".to_string();
                self.reload_trash();
            }
            AppMsg::EntryActivatedIndex(idx) => {
                if let Some(entry) = self.groups.get(idx as usize).map(|g| g.primary.clone()) {
                    if entry.is_dir {
                        self.navigate(entry.path, &sender);
                    } else {
                        let _ = fs_ops::open_path(entry.path);
                    }
                }
            }
            AppMsg::GoBack => {
                if let Some(prev) = self.back.pop() {
                    self.forward.push(self.current_path.clone());
                    self.load(&prev, &sender);
                }
            }
            AppMsg::GoForward => {
                if let Some(next) = self.forward.pop() {
                    self.back.push(self.current_path.clone());
                    self.load(&next, &sender);
                }
            }
            AppMsg::GoUp => {
                if let Some(parent) = std::path::Path::new(&self.current_path).parent() {
                    let parent = parent.to_string_lossy().to_string();
                    if !parent.is_empty() {
                        self.navigate(parent, &sender);
                    }
                }
            }
            AppMsg::ContextMenuAt(idx, x, y) => {
                self.context_idx = Some(idx);
                self.context_pos = (x, y);
                self.fill_secondary_menu(idx, &sender);
                let rect = gtk::gdk::Rectangle::new(x as i32, y as i32, 1, 1);
                self.context_popover.set_pointing_to(Some(&rect));
                self.context_popover.popup();
            }
            AppMsg::OpenSecondary(path) => {
                let _ = fs_ops::open_path(path);
            }
            AppMsg::BackgroundMenuAt(..) => {
                // Sin set_pointing_to con la posición exacta del clic a
                // propósito: el clic pudo venir de CUALQUIERA de cuatro
                // widgets distintos (lista/grilla o sus márgenes), cada
                // uno con su propio sistema de coordenadas — traducirlas
                // todas contra el mismo Popover sería frágil para algo
                // que no lo necesita tanto (es un menú de "fondo", no uno
                // sobre un ítem puntual). Se ancla solo, centrado contra
                // el propio listado.
                self.background_popover.popup();
            }
            AppMsg::ContextOpen => {
                if let Some(entry) = self.context_entry() {
                    if entry.is_dir {
                        self.navigate(entry.path, &sender);
                    } else {
                        let _ = fs_ops::open_path(entry.path);
                    }
                }
            }
            AppMsg::ContextCopyPath => {
                if let Some(entry) = self.context_entry() {
                    if let Some(display) = gtk::gdk::Display::default() {
                        display.clipboard().set_text(&entry.path);
                    }
                }
            }
            AppMsg::ContextDelete => {
                if let Some(entry) = self.context_entry() {
                    self.confirm_delete(vec![entry.path], &sender);
                }
            }
            AppMsg::Refresh => {
                let path = self.current_path.clone();
                self.load(&path, &sender);
            }
            AppMsg::DeleteSelected => {
                let paths = self.selected_entries().into_iter().map(|e| e.path).collect::<Vec<_>>();
                if !paths.is_empty() {
                    self.confirm_delete(paths, &sender);
                }
            }
            AppMsg::PerformDelete(paths) => self.delete_paths(paths, &sender),
            AppMsg::RestoreTrashItem(entry) => {
                if let Err(e) = fs_ops::restore_trash_item(entry.name, entry.original_path) {
                    self.error = Some(format!("No se pudo restaurar: {e}"));
                }
                self.reload_trash();
            }
            AppMsg::ContextRename => {
                if let Some(entry) = self.context_entry() {
                    self.start_rename(entry, &sender);
                }
            }
            AppMsg::RenameSelected => {
                if let Some(entry) = self.selected_entries().into_iter().next() {
                    self.start_rename(entry, &sender);
                }
            }
            AppMsg::PerformRename(path, new_name) => {
                if let Err(e) = fs_ops::rename_path(path, new_name) {
                    self.error = Some(format!("No se pudo renombrar: {e}"));
                }
                let cur = self.current_path.clone();
                self.load(&cur, &sender);
            }
            AppMsg::ContextProperties => {
                if let Some(entry) = self.context_entry() {
                    self.show_properties(entry.path, &sender);
                }
            }
            AppMsg::NewFolder => {
                // La ventana es modal — mientras está abierta no se puede
                // navegar a otro lado, así que `PerformNewFolder` puede
                // leer `self.current_path` tranquilo cuando llegue.
                let s = sender.clone();
                dialogs::prompt_text(&self.window, "Nueva carpeta", "Nombre:", "Carpeta nueva", move |name| {
                    s.input(AppMsg::PerformNewFolder(name));
                });
            }
            AppMsg::PerformNewFolder(name) => {
                let parent = self.current_path.clone();
                if let Err(e) = fs_ops::create_dir(parent, name) {
                    self.error = Some(format!("No se pudo crear la carpeta: {e}"));
                }
                let cur = self.current_path.clone();
                self.load(&cur, &sender);
            }
            AppMsg::NewFile => {
                let s = sender.clone();
                dialogs::prompt_text(&self.window, "Nuevo archivo", "Nombre:", "Archivo nuevo.txt", move |name| {
                    s.input(AppMsg::PerformNewFile(name));
                });
            }
            AppMsg::PerformNewFile(name) => {
                let parent = self.current_path.clone();
                if let Err(e) = fs_ops::create_file(parent, name) {
                    self.error = Some(format!("No se pudo crear el archivo: {e}"));
                }
                let cur = self.current_path.clone();
                self.load(&cur, &sender);
            }
            AppMsg::NewFromTemplate => {
                self.show_template_picker(&sender);
            }
            AppMsg::PerformNewFromTemplate(template_path, name) => {
                let parent = self.current_path.clone();
                if let Err(e) = fs_ops::new_from_template(template_path, parent, name) {
                    self.error = Some(format!("No se pudo crear desde la plantilla: {e}"));
                }
                let cur = self.current_path.clone();
                self.load(&cur, &sender);
            }
            AppMsg::ContextAddAsTemplate => {
                if let Some(entry) = self.context_entry() {
                    let s = sender.clone();
                    dialogs::prompt_text(&self.window, "Agregar como plantilla", "Nombre de la plantilla:", &entry.name, move |name| {
                        let _ = explorador_core::user_dirs::add_template(entry.path.clone(), name);
                        s.input(AppMsg::Refresh);
                    });
                }
            }
            AppMsg::ContextCreateShortcut => {
                if let Some(entry) = self.context_entry() {
                    let s = sender.clone();
                    let dest_dir = self.current_path.clone();
                    dialogs::prompt_text(&self.window, "Crear acceso directo", "Nombre:", &entry.name, move |name| {
                        let _ = explorador_core::apps::create_shortcut(entry.path.clone(), name, dest_dir.clone());
                        s.input(AppMsg::Refresh);
                    });
                }
            }
            AppMsg::ToggleHidden => {
                self.show_hidden = !self.show_hidden;
                let cur = self.current_path.clone();
                self.load(&cur, &sender);
            }
            AppMsg::ToggleSimpleMode => {
                self.simple_mode = !self.simple_mode;
                let cur = self.current_path.clone();
                self.load(&cur, &sender);
            }
            AppMsg::ToggleViewMode => {
                self.view_mode = if self.view_mode == ViewMode::List { ViewMode::Grid } else { ViewMode::List };
                // Sin releer la carpeta — self.groups ya tiene todo,
                // populate_active_factory arma la vista que corresponda
                // sola a partir de ahí.
                self.populate_active_factory();
            }
            AppMsg::ToggleSplitView => {
                self.split_view = !self.split_view;
                // Que el panel de split arranque en la MISMA carpeta que
                // el principal, no siempre en Inicio (pedido real) — solo
                // al prenderlo, no cada vez que se apaga/prende de nuevo
                // sin querer perder por dónde había navegado el usuario ahí.
                if self.split_view {
                    self.split_pane.emit(split_pane::SplitPaneMsg::Navigate(self.current_path.clone()));
                }
            }
            AppMsg::DirLoaded(gen, path, result) => {
                self.handle_dir_loaded(gen, path, result, &sender);
            }
            AppMsg::DroppedFromSplit(path) => {
                let dest = self.current_path.clone();
                let paths: Vec<String> = path.split('\n').map(str::to_string).collect();
                if fs_ops::move_paths(paths, dest).is_ok() {
                    let cur = self.current_path.clone();
                    self.load(&cur, &sender);
                }
            }
            AppMsg::CopySelected => {
                let paths = self.selected_entries().into_iter().map(|e| e.path).collect::<Vec<_>>();
                if !paths.is_empty() {
                    self.clipboard = Some((ClipMode::Copy, paths));
                }
            }
            AppMsg::CutSelected => {
                let paths = self.selected_entries().into_iter().map(|e| e.path).collect::<Vec<_>>();
                if !paths.is_empty() {
                    self.clipboard = Some((ClipMode::Cut, paths));
                }
            }
            AppMsg::ContextCopy => {
                if let Some(entry) = self.context_entry() {
                    self.clipboard = Some((ClipMode::Copy, vec![entry.path]));
                }
            }
            AppMsg::ContextCut => {
                if let Some(entry) = self.context_entry() {
                    self.clipboard = Some((ClipMode::Cut, vec![entry.path]));
                }
            }
            AppMsg::ContextDuplicate => {
                if let Some(entry) = self.context_entry() {
                    let dest = self.current_path.clone();
                    if let Err(e) = fs_ops::copy_paths(vec![entry.path], dest) {
                        self.error = Some(format!("No se pudo duplicar: {e}"));
                    }
                    let cur = self.current_path.clone();
                    self.load(&cur, &sender);
                }
            }
            AppMsg::ContextRunInTerminal => {
                if let Some(entry) = self.context_entry() {
                    if let Err(e) = explorador_core::terminal::run_in_terminal(entry.path) {
                        self.error = Some(format!("No se pudo ejecutar en la consola: {e}"));
                    }
                }
            }
            AppMsg::ContextNote => {
                if let Some(entry) = self.context_entry() {
                    let current_note = explorador_core::notes::get_note(entry.path.clone()).unwrap_or_default();
                    let s = sender.clone();
                    let path = entry.path.clone();
                    dialogs::prompt_text(&self.window, "Nota", "Texto (vacío = borrar la nota):", &current_note, move |text| {
                        s.input(AppMsg::PerformNote(path.clone(), text));
                    });
                }
            }
            AppMsg::PerformNote(path, text) => {
                let result = if text.trim().is_empty() {
                    explorador_core::notes::delete_note(path)
                } else {
                    explorador_core::notes::set_note(path, text)
                };
                if let Err(e) = result {
                    self.error = Some(format!("No se pudo guardar la nota: {e}"));
                }
                let cur = self.current_path.clone();
                self.load(&cur, &sender);
            }
            AppMsg::ContextOpenWith => {
                if let Some(entry) = self.context_entry() {
                    self.show_open_with(entry, &sender);
                }
            }
            AppMsg::OpenWithApp(exec, path) => {
                self.open_with_popover.popdown();
                if let Err(e) = explorador_core::apps::open_with(exec, path) {
                    self.error = Some(format!("No se pudo abrir con esa app: {e}"));
                }
            }
            AppMsg::ContextAddBookmark => {
                if let Some(entry) = self.context_entry() {
                    if entry.is_dir {
                        let _ = explorador_core::bookmarks::add_bookmark(entry.name, entry.path);
                        self.sidebar.emit(sidebar::SidebarMsg::Refresh);
                    }
                }
            }
            AppMsg::ContextCustomIcon => {
                if let Some(entry) = self.context_entry() {
                    let s = sender.clone();
                    let path = entry.path.clone();
                    let is_dir = entry.is_dir;
                    icon_theme_dialog::choose_icon_dialog(&self.window, entry.custom_icon.clone(), move |chosen| {
                        let result = match (is_dir, chosen) {
                            (true, Some(p)) => explorador_core::apps::set_folder_icon(path.clone(), p),
                            (true, None) => explorador_core::apps::clear_folder_icon(path.clone()),
                            (false, Some(p)) => explorador_core::file_icons::set_file_icon(path.clone(), p),
                            (false, None) => explorador_core::file_icons::clear_file_icon(path.clone()),
                        };
                        let _ = result;
                        s.input(AppMsg::Refresh);
                    });
                }
            }
            AppMsg::ContextExtract => {
                if let Some(entry) = self.context_entry() {
                    if let Err(e) = explorador_core::archive::extract_archive_here(entry.path) {
                        self.error = Some(format!("No se pudo extraer: {e}"));
                    }
                    let cur = self.current_path.clone();
                    self.load(&cur, &sender);
                }
            }
            AppMsg::ContextShareEmail => {
                if let Some(entry) = self.context_entry() {
                    if let Err(e) = explorador_core::share::share_via_email(entry.path) {
                        self.error = Some(format!("No se pudo compartir por correo: {e}"));
                    }
                }
            }
            AppMsg::ContextShareBluetooth => {
                if let Some(entry) = self.context_entry() {
                    if let Err(e) = explorador_core::share::share_via_bluetooth(entry.path) {
                        self.error = Some(format!("No se pudo compartir por Bluetooth: {e}"));
                    }
                }
            }
            AppMsg::ContextShareKdeConnect => {
                if let Some(entry) = self.context_entry() {
                    self.show_kdeconnect_share(entry.path);
                }
            }
            AppMsg::OpenIconThemes => {
                let s = sender.clone();
                let sidebar_sender = self.sidebar.sender().clone();
                icon_theme_dialog::show_icon_theme_manager(&self.window, move || {
                    s.input(AppMsg::Refresh);
                    sidebar_sender.emit(sidebar::SidebarMsg::Refresh);
                });
            }
            AppMsg::OpenDiskUsage => {
                utility_dialogs::show_disk_usage(&self.window, self.current_path.clone());
            }
            AppMsg::OpenDuplicates => {
                let s = sender.clone();
                utility_dialogs::show_duplicates(&self.window, self.current_path.clone(), move || {
                    s.input(AppMsg::Refresh);
                });
            }
            AppMsg::NewTab => {
                self.tabs[self.active_tab] = TabState { path: self.current_path.clone(), back: self.back.clone(), forward: self.forward.clone() };
                let home = explorador_core::user_dirs::get_user_dirs().home;
                self.tabs.push(TabState { path: home.clone(), back: Vec::new(), forward: Vec::new() });
                self.active_tab = self.tabs.len() - 1;
                self.back.clear();
                self.forward.clear();
                self.load(&home, &sender);
            }
            AppMsg::SwitchTab(idx) => {
                if idx != self.active_tab && idx < self.tabs.len() {
                    self.tabs[self.active_tab] = TabState { path: self.current_path.clone(), back: self.back.clone(), forward: self.forward.clone() };
                    self.active_tab = idx;
                    let t = self.tabs[idx].clone();
                    self.back = t.back;
                    self.forward = t.forward;
                    self.load(&t.path, &sender);
                }
            }
            AppMsg::CloseTab(idx) => {
                if self.tabs.len() > 1 && idx < self.tabs.len() {
                    self.tabs[self.active_tab] = TabState { path: self.current_path.clone(), back: self.back.clone(), forward: self.forward.clone() };
                    self.tabs.remove(idx);
                    if idx == self.active_tab {
                        self.active_tab = idx.min(self.tabs.len() - 1);
                        let t = self.tabs[self.active_tab].clone();
                        self.back = t.back;
                        self.forward = t.forward;
                        self.load(&t.path, &sender);
                    } else if idx < self.active_tab {
                        self.active_tab -= 1;
                        self.rebuild_tab_bar(&sender);
                    }
                }
            }
            AppMsg::TearOutTab(idx, path) => {
                if let Ok(exe) = std::env::current_exe() {
                    let _ = std::process::Command::new(exe).arg(&path).spawn();
                }
                // Si era la única pestaña no hay de dónde "sacarla" — la
                // ventana nueva queda igual, esta se queda como estaba.
                if self.tabs.len() > 1 && idx < self.tabs.len() {
                    self.tabs[self.active_tab] = TabState { path: self.current_path.clone(), back: self.back.clone(), forward: self.forward.clone() };
                    self.tabs.remove(idx);
                    if idx == self.active_tab {
                        self.active_tab = idx.min(self.tabs.len() - 1);
                        let t = self.tabs[self.active_tab].clone();
                        self.back = t.back;
                        self.forward = t.forward;
                        self.load(&t.path, &sender);
                    } else if idx < self.active_tab {
                        self.active_tab -= 1;
                        self.rebuild_tab_bar(&sender);
                    }
                }
            }
            AppMsg::OpenAppearance => {
                preferences::show_picker(&self.window);
            }
            AppMsg::OpenDefaultAppSettings => {
                preferences::show_default_app_settings(&self.window);
            }
            AppMsg::OpenRulesManager => {
                let s = sender.clone();
                rules_dialog::show_rules_manager(&self.window, move || s.input(AppMsg::Refresh));
            }
            AppMsg::SearchChanged(q) => {
                self.search_query = q;
                let cur = self.current_path.clone();
                self.load(&cur, &sender);
            }
            AppMsg::Paste => {
                if let Some((mode, paths)) = self.clipboard.clone() {
                    let dest = self.current_path.clone();
                    let result = match mode {
                        ClipMode::Copy => fs_ops::copy_paths(paths, dest),
                        ClipMode::Cut => fs_ops::move_paths(paths, dest),
                    };
                    if let Err(e) = result {
                        self.error = Some(format!("No se pudo pegar: {e}"));
                    } else if matches!(mode, ClipMode::Cut) {
                        self.clipboard = None;
                    }
                    let cur = self.current_path.clone();
                    self.load(&cur, &sender);
                }
            }
        }
    }
}

impl AppModel {
    /// Navegación "de verdad" — a diferencia de `load` (que solo relee y
    /// pinta), esta además mete la carpeta actual en el historial y vacía
    /// "adelante" (como cualquier navegador: ir a algo nuevo invalida el
    /// "adelante" que hubiera quedado de una vuelta atrás anterior).
    fn navigate(&mut self, path: String, sender: &ComponentSender<Self>) {
        if path == self.current_path {
            return;
        }
        // A diferencia de antes, load() ya no termina en el momento de
        // volver de esta función (corre en otro hilo) — así que no
        // podemos chequear self.error acá para decidir si empujar al
        // historial. Se deja anotado qué empujar, y DirLoaded lo aplica
        // recién cuando (y si) la carga de VERDAD termina bien.
        self.pending_history_push = Some(self.current_path.clone());
        self.load(&path, sender);
    }

    fn confirm_delete(&self, paths: Vec<String>, sender: &ComponentSender<Self>) {
        let s = sender.clone();
        let n = paths.len();
        let msg = if n == 1 {
            format!("'{}' va a la papelera. ¿Continuar?", std::path::Path::new(&paths[0]).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default())
        } else {
            format!("{n} ítems van a la papelera. ¿Continuar?")
        };
        dialogs::confirm(&self.window, "Eliminar", &msg, "Eliminar", true, move || {
            s.input(AppMsg::PerformDelete(paths.clone()));
        });
    }

    fn delete_paths(&mut self, paths: Vec<String>, sender: &ComponentSender<Self>) {
        if let Err(e) = fs_ops::delete_to_trash(paths) {
            self.error = Some(format!("No se pudo eliminar: {e}"));
        } else {
            let path = self.current_path.clone();
            self.load(&path, sender);
        }
    }

    /// "Abrir también: X" por cada archivo agrupado con la fila `idx`
    /// (ver relations.rs/compute_groups) — vacío si esa fila no tiene
    /// nada agrupado, tope de 5 para no reventar el menú si algún día
    /// hay una regla rara que agrupe 30 archivos.
    fn fill_secondary_menu(&self, idx: i32, sender: &ComponentSender<Self>) {
        while let Some(c) = self.secondary_menu_host.first_child() {
            self.secondary_menu_host.remove(&c);
        }
        let Some(group) = self.groups.get(idx as usize) else { return };
        for sec in group.secondary.iter().take(5) {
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
    }

    fn context_entry(&self) -> Option<EntryMeta> {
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
    fn selected_entries(&self) -> Vec<EntryMeta> {
        self.list_widget
            .selected_rows()
            .into_iter()
            .filter_map(|row| self.groups.get(row.index() as usize).map(|g| g.primary.clone()))
            .collect()
    }

    fn start_rename(&self, entry: EntryMeta, sender: &ComponentSender<Self>) {
        let s = sender.clone();
        let path = entry.path.clone();
        dialogs::prompt_text(&self.window, "Renombrar", "Nuevo nombre:", &entry.name, move |new_name| {
            s.input(AppMsg::PerformRename(path.clone(), new_name));
        });
    }

    fn show_open_with(&mut self, entry: EntryMeta, sender: &ComponentSender<Self>) {
        self.context_popover.popdown();
        let apps = entry.mime.as_deref().map(|m| explorador_core::apps::list_apps_for_mime(m.to_string())).unwrap_or_default();

        let list_box = gtk::Box::new(gtk::Orientation::Vertical, 2);
        list_box.set_margin_all(4);
        if apps.is_empty() {
            let lbl = gtk::Label::new(Some("No hay otra app asociada a este tipo de archivo."));
            lbl.add_css_class("dim-label");
            lbl.set_margin_all(8);
            list_box.append(&lbl);
        } else {
            for app in apps {
                let btn = gtk::Button::builder().label(&app.name).css_classes(["flat"]).build();
                btn.set_halign(gtk::Align::Fill);
                btn.child().unwrap().set_halign(gtk::Align::Start);
                let s = sender.clone();
                let exec = app.exec.clone();
                let path = entry.path.clone();
                btn.connect_clicked(move |_| s.input(AppMsg::OpenWithApp(exec.clone(), path.clone())));
                list_box.append(&btn);
            }
        }
        self.open_with_popover.set_child(Some(&list_box));

        let (x, y) = self.context_pos;
        let rect = gtk::gdk::Rectangle::new(x as i32, y as i32, 1, 1);
        self.open_with_popover.set_pointing_to(Some(&rect));
        self.open_with_popover.popup();
    }

    /// Mismo Popover reusado una vez más — lista lo que haya en
    /// ~/Plantillas (spec Nautilus: cualquier archivo ahí sirve de
    /// molde). Sin posición de clic (esto sale de un botón de la barra de
    /// herramientas, no del menú contextual de un ítem) — se centra solo
    /// contra el listado.
    fn show_template_picker(&mut self, sender: &ComponentSender<Self>) {
        let templates_dir = explorador_core::user_dirs::get_or_create_templates_dir();
        let list_box = gtk::Box::new(gtk::Orientation::Vertical, 2);
        list_box.set_margin_all(4);
        match fs_ops::list_dir(templates_dir) {
            Ok(items) if items.is_empty() => {
                let lbl = gtk::Label::new(Some("No hay nada en ~/Plantillas todavía — clic derecho en un archivo > \"Agregar como plantilla\"."));
                lbl.add_css_class("dim-label");
                lbl.set_wrap(true);
                lbl.set_margin_all(8);
                list_box.append(&lbl);
            }
            Ok(items) => {
                for item in items.into_iter().filter(|e| !e.is_dir) {
                    let btn = gtk::Button::builder().label(format!("Nuevo: {}", item.name)).css_classes(["flat"]).build();
                    btn.set_halign(gtk::Align::Fill);
                    btn.child().unwrap().set_halign(gtk::Align::Start);
                    let s = sender.clone();
                    let popover_ref = self.open_with_popover.clone();
                    let window = self.window.clone();
                    let template_path = item.path.clone();
                    let name = item.name.clone();
                    btn.connect_clicked(move |_| {
                        popover_ref.popdown();
                        let s = s.clone();
                        let template_path = template_path.clone();
                        dialogs::prompt_text(&window, "Nuevo desde plantilla", "Nombre:", &name, move |new_name| {
                            s.input(AppMsg::PerformNewFromTemplate(template_path.clone(), new_name));
                        });
                    });
                    list_box.append(&btn);
                }
            }
            Err(e) => {
                let lbl = gtk::Label::new(Some(&format!("No se pudo leer ~/Plantillas: {e}")));
                list_box.append(&lbl);
            }
        }
        self.open_with_popover.set_child(Some(&list_box));
        self.open_with_popover.set_pointing_to(None);
        self.open_with_popover.popup();
    }

    /// Mismo Popover reusado que "Abrir con" (nunca están abiertos los
    /// dos a la vez) — lista los dispositivos de KDE Connect visibles
    /// ahora mismo y comparte directo al clickear uno, sin pasar por otro
    /// mensaje (share_via_kdeconnect es una sola llamada, no hace falta
    /// más ida y vuelta).
    fn show_kdeconnect_share(&mut self, path: String) {
        self.context_popover.popdown();
        let devices = explorador_core::share::list_kdeconnect_devices();
        let list_box = gtk::Box::new(gtk::Orientation::Vertical, 2);
        list_box.set_margin_all(4);
        if devices.is_empty() {
            let lbl = gtk::Label::new(Some("No se encontró ningún dispositivo de KDE Connect visible."));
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
                    let _ = explorador_core::share::share_via_kdeconnect(path.clone(), device.id.clone());
                });
                list_box.append(&btn);
            }
        }
        self.open_with_popover.set_child(Some(&list_box));
        let (x, y) = self.context_pos;
        let rect = gtk::gdk::Rectangle::new(x as i32, y as i32, 1, 1);
        self.open_with_popover.set_pointing_to(Some(&rect));
        self.open_with_popover.popup();
    }

    fn show_properties(&mut self, path: String, sender: &ComponentSender<Self>) {
        match fs_ops::get_properties(path) {
            Ok(props) => {
                let s = sender.clone();
                dialogs::show_properties(&self.window, props, move || s.input(AppMsg::Refresh));
            }
            Err(e) => self.error = Some(format!("No se pudieron leer las propiedades: {e}")),
        }
    }

    /// Pide la carpeta en OTRO hilo (list_dir/search_dir hacen I/O real —
    /// stat de cada archivo, sniffing de mimetype, resolución de ícono —
    /// nada de eso puede correr en el hilo de GTK sin trabar toda la
    /// ventana mientras dura, bug real reportado: "se laguea demasiado al
    /// abrir carpetas muy grandes"). `sender.input(...)` es seguro de
    /// llamar desde cualquier hilo. `load_gen` descarta la respuesta si
    /// para cuando llega ya se navegó a otro lado (mismo patrón
    /// "requestId" que ya usaba la versión web).
    fn load(&mut self, path: &str, sender: &ComponentSender<Self>) {
        self.mode = Mode::Folder;
        self.load_gen += 1;
        let gen = self.load_gen;
        let path_owned = path.to_string();
        let search_query = self.search_query.clone();
        let s = sender.clone();
        std::thread::spawn(move || {
            let result = if search_query.trim().is_empty() {
                fs_ops::list_dir(path_owned.clone())
            } else {
                fs_ops::search_dir(path_owned.clone(), search_query, true, false)
            };
            s.input(AppMsg::DirLoaded(gen, path_owned, result));
        });
    }

    fn handle_dir_loaded(&mut self, gen: u64, path: String, result: Result<Vec<EntryMeta>, String>, sender: &ComponentSender<Self>) {
        if gen != self.load_gen {
            return; // resultado viejo — se navegó a otro lado mientras tanto
        }
        match result {
            Ok(list) => {
                self.current_path = path;
                self.error = None;
                let show_hidden = self.show_hidden;
                let simple_mode = self.simple_mode;
                let filtered: Vec<EntryMeta> = list
                    .into_iter()
                    .filter(|entry| {
                        if !(show_hidden || (!entry.dotfile_hidden && !entry.app_hidden)) {
                            return false;
                        }
                        // Vista simple: resto de descargas a medio bajar, en
                        // CUALQUIER carpeta (mismo criterio que la versión
                        // web) — no solo en Descargas.
                        if simple_mode {
                            if let Some(ext) = &entry.extension {
                                if NOISE_EXTENSIONS.contains(&ext.to_lowercase().as_str()) {
                                    return false;
                                }
                            }
                        }
                        true
                    })
                    .collect();

                // Agrupamiento (blend+backups, texturas PBR...): solo se
                // muestra el "principal" de cada grupo, los "fantasmas"
                // quedan colgados en self.groups (accesibles desde el
                // menú contextual como "Abrir también") en vez de ocupar
                // su propia fila — no se buscó/portó nada en la Papelera
                // ni en búsquedas raras, solo el listado normal de carpeta.
                let rules = explorador_core::relations::list_relation_rules();
                self.groups = explorador_core::relations::compute_groups(&filtered, &rules);
                self.populate_active_factory();

                if let Some(prev) = self.pending_history_push.take() {
                    self.back.push(prev);
                    self.forward.clear();
                }
            }
            Err(e) => {
                self.error = Some(format!("No se pudo abrir '{path}': {e}"));
                self.pending_history_push = None;
            }
        }
        self.refresh_installed_apps();
        self.rebuild_tab_bar(sender);
    }

    /// Llena SOLO la factory de la vista activa (lista o grilla) a partir
    /// de `self.groups`, ya calculado — la otra queda vacía hasta que se
    /// alterne a esa vista (ver ToggleViewMode). Reduce a la mitad el
    /// trabajo de construir widgets de verdad en carpetas grandes: antes
    /// se armaban las DOS listas siempre, se viera una sola a la vez.
    fn populate_active_factory(&mut self) {
        match self.view_mode {
            ViewMode::List => {
                let mut guard = self.entries.guard();
                guard.clear();
                for group in &self.groups {
                    guard.push_back(entry_row::EntryInit { entry: group.primary.clone(), secondary_count: group.secondary.len() });
                }
                self.grid_entries.guard().clear();
            }
            ViewMode::Grid => {
                let mut grid_guard = self.grid_entries.guard();
                grid_guard.clear();
                for group in &self.groups {
                    grid_guard.push_back(entry_row::EntryInit { entry: group.primary.clone(), secondary_count: group.secondary.len() });
                }
                self.entries.guard().clear();
            }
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
    fn rebuild_tab_bar(&self, sender: &ComponentSender<Self>) {
        while let Some(c) = self.tab_bar_host.first_child() {
            self.tab_bar_host.remove(&c);
        }
        let home = explorador_core::user_dirs::get_user_dirs().home;
        for (i, tab) in self.tabs.iter().enumerate() {
            let path = if i == self.active_tab { &self.current_path } else { &tab.path };
            let label_text = if path == &home {
                "Inicio".to_string()
            } else {
                std::path::Path::new(path).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| path.clone())
            };

            // "Pastilla" propia (ver el CSS .tab-pill en init()) en vez de
            // .linked — bug real reportado: con .linked el borde
            // izquierdo de la primera pestaña se veía "cortado" contra el
            // botón de al lado (pensado para fundir botones DENTRO de un
            // mismo grupo, no para pestañas independientes una al lado de
            // la otra).
            let btn = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            btn.add_css_class("tab-pill");
            if i == self.active_tab {
                btn.add_css_class("active-tab");
            }
            let select_btn = gtk::Button::with_label(&label_text);
            select_btn.add_css_class("flat");
            let s = sender.clone();
            select_btn.connect_clicked(move |_| s.input(AppMsg::SwitchTab(i)));
            // Clic derecho: "arrancar" esta pestaña como ventana nueva de
            // verdad (relanza el binario apuntando a esa carpeta) — no es
            // arrastre interactivo como en la versión web (eso necesitaba
            // toda una lógica de releaseToken para no dejar el drag
            // pegado, ver tab-bar.ts), pero logra el mismo resultado
            // visible con muchísimo menos riesgo.
            let gesture = gtk::GestureClick::new();
            gesture.set_button(3);
            let s2 = sender.clone();
            let tab_path = tab.path.clone();
            gesture.connect_pressed(move |g, _, _, _| {
                let popover = gtk::Popover::new();
                let tear_btn = gtk::Button::builder().label("Abrir en ventana nueva").css_classes(["flat"]).build();
                popover.set_child(Some(&tear_btn));
                let s3 = s2.clone();
                let path = tab_path.clone();
                let popover_ref = popover.clone();
                let idx = i;
                tear_btn.connect_clicked(move |_| {
                    popover_ref.popdown();
                    s3.input(AppMsg::TearOutTab(idx, path.clone()));
                });
                if let Some(w) = g.widget() {
                    popover.set_parent(&w);
                    popover.popup();
                }
            });
            select_btn.add_controller(gesture);
            btn.append(&select_btn);

            if self.tabs.len() > 1 {
                let close_btn = gtk::Button::from_icon_name("window-close");
                close_btn.add_css_class("flat");
                let s = sender.clone();
                close_btn.connect_clicked(move |_| s.input(AppMsg::CloseTab(i)));
                btn.append(&close_btn);
            }

            self.tab_bar_host.append(&btn);
        }
    }

    fn refresh_installed_apps(&mut self) {
        for host in [&self.installed_apps_host, &self.installed_apps_host_grid] {
            while let Some(c) = host.first_child() {
                host.remove(&c);
            }
        }
        let is_downloads = self.downloads_dir.as_deref() == Some(self.current_path.as_str());
        if self.simple_mode && is_downloads && self.mode == Mode::Folder {
            // Vale para las dos vistas (lista/grilla) a la vez — el
            // #[watch] de arriba se encarga de que solo una de las dos
            // esté visible en cada momento, no hace falta elegir cuál
            // llenar acá.
            rebuild_installed_section(&self.installed_apps_host, &self.window);
            rebuild_installed_section(&self.installed_apps_host_grid, &self.window);
        }
    }

    fn reload_trash(&mut self) {
        let mut guard = self.trash_entries.guard();
        guard.clear();
        match fs_ops::list_trash() {
            Ok(items) => {
                self.error = None;
                for item in items {
                    guard.push_back(item);
                }
            }
            Err(e) => {
                self.error = Some(format!("No se pudo leer la papelera: {e}"));
            }
        }
    }
}

// Función libre (no método) A PROPÓSITO — así se puede volver a llamar a
// sí misma después de lanzar/eliminar una app instalada sin pelear con el
// límite de Rust de que un closure no puede capturarse a sí mismo sin
// vueltas (Rc<RefCell<Option<Rc<dyn Fn()>>>>, ver el comentario grande en
// icon_theme_dialog.rs para el mismo problema resuelto distinto). Una
// función común y corriente sí puede llamarse a sí misma por nombre.
fn rebuild_installed_section(host: &gtk::Box, window: &gtk::Window) {
    while let Some(c) = host.first_child() {
        host.remove(&c);
    }
    let view = explorador_core::downloads_view::get_simple_view();
    let host2 = host.clone();
    let window2 = window.clone();
    let section = installed_apps::build_section(window, &view.installed, move || {
        rebuild_installed_section(&host2, &window2);
    });
    host.append(&section);
}

fn main() {
    // Primer argumento (si vino uno) = carpeta donde arrancar esta
    // ventana — usado tanto para "abrir con Explorador" desde afuera
    // (asociación de mimetype) como para "arrancar" una pestaña en una
    // ventana nueva de verdad (ver ContextTearOutTab, que relanza este
    // mismo binario con la ruta de esa pestaña).
    let start_path = std::env::args().nth(1);
    // `with_args(vec![])`: sin esto, GLib intenta interpretar nuestro
    // argumento de ruta como un archivo para "abrir" con su propio
    // mecanismo (GApplication no declara HANDLES_OPEN) y tira
    // "This application can not open files." — bug real, no cosmético:
    // el proceso se caía antes de llegar a levantar la ventana siquiera.
    // Como el argumento ya lo leemos a mano arriba, GTK no necesita verlo.
    let app = RelmApp::new("com.explorador.gtk").with_args(vec![]);
    app.run::<AppModel>(start_path);
}
