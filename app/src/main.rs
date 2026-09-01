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

use entry_row::{ColumnWidths, EntryRow};
use grid_entry_row::GridEntryRow;
use split_pane::SplitPaneModel;
use explorador_core::fs_ops::{self, EntryMeta, TrashEntry};
use gtk::prelude::*;
use relm4::factory::FactoryVecDeque;
use relm4::prelude::*;
use sidebar::{SidebarModel, SidebarOutput};
use std::cell::Cell;
use std::rc::Rc;
use trash_row::{TrashRow, TrashRowOutput};

// Restos de descargas a medio bajar — vista simple los esconde en
// CUALQUIER carpeta, no solo en Descargas (mismo criterio que la
// versión web).
const NOISE_EXTENSIONS: &[&str] = &["part", "crdownload", "download"];

/// Índice de la fila más cercana a la coordenada Y dada (dentro de
/// entry_list) — a diferencia de `ListBox::row_at_y`, no devuelve `None`
/// cuando `y` cae ANTES de la primera fila o DESPUÉS de la última (que es
/// justo lo que pasa todo el tiempo arrastrando una selección "por goma
/// elástica" más allá del contenido real) — en esos casos se queda con el
/// borde más cercano en vez de no seleccionar nada.
fn row_index_near(list: &gtk::ListBox, y: i32) -> Option<i32> {
    if let Some(row) = list.row_at_y(y) {
        return Some(row.index());
    }
    let mut last = None;
    let mut idx = 0;
    while let Some(row) = list.row_at_index(idx) {
        last = Some(row.index());
        idx += 1;
    }
    if last.is_none() {
        return None; // lista vacía
    }
    if y <= 0 { Some(0) } else { last }
}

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

/// Campo por el que ordena la vista de lista — clic en la cabecera de
/// columna correspondiente (ver rebuild de la cabecera en el view!).
#[derive(PartialEq, Eq, Clone, Copy, Debug)]
enum SortField {
    Name,
    Modified,
    Kind,
    Size,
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
    // Mismo motivo que list_widget — hace falta como referencia para
    // reparentar los popovers de clic derecho (contextual y de fondo)
    // contra el widget que esté REALMENTE visible ahora (ver
    // reparent_popovers_for_view), así su posición sale bien tanto en
    // lista como en grilla.
    grid_widget: gtk::FlowBox,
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
    // Referencia al Paned de verdad — hace falta para centrar la manija a
    // la mitad exacta al prender la pantalla dividida (ver ToggleSplitView
    // en update()); pedido real: "debería ocupar la mitad exacto".
    content_paned: gtk::Paned,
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
    // true mientras hay una lectura en curso (ver el Spinner al lado de
    // la barra de dirección) — desde que se pide hasta DirLoadDone.
    loading: bool,
    // Qué generación ya tuvo su primera tanda (y por lo tanto ya limpió
    // el listado VIEJO) — evita limpiar de nuevo en cada tanda siguiente,
    // y evita limpiar antes de que llegue la primera (así el listado
    // anterior se ve hasta último momento en vez de un parpadeo a vacío).
    load_gen_cleared: u64,
    // Última vez que se repobló la factory de verdad durante una carga
    // progresiva — ver el comentario grande en handle_dir_load_batch.
    last_batch_render: std::time::Instant,
    // Qué carpeta empujar al historial cuando termine la carga que se
    // acaba de pedir — None para una recarga común (mismo path, no es
    // "navegar" a nada nuevo). navigate() lo deja seteado, load() por su
    // cuenta (refrescos internos) lo deja en None.
    pending_history_push: Option<String>,
    // Orden de la vista de lista — clic en una cabecera de columna
    // cambia esto y reordena self.groups sin releer la carpeta.
    sort_field: SortField,
    sort_ascending: bool,
    // Ancho de las columnas Modificado/Tipo/Tamaño — Rc compartido de
    // verdad con cada EntryRow (ver entry_row::ColumnWidths) y con las
    // manijas de arrastre de la cabecera (en el view!, más abajo).
    column_widths: ColumnWidths,
    // Tamaño de ícono "continuo" — Ctrl+rueda lo mueve de a pasos; a
    // partir de cierto umbral cambia solo entre lista/grilla (pedido
    // real: "entrar/salir del modo lista si llego al tamaño mínimo").
    icon_size: i32,
    // Popover de renombrar in-line — un solo widget reusado, reposicionado
    // contra la fila/ítem que corresponda cada vez (mismo criterio que
    // context_popover) en vez de un diálogo aparte (pedido real: "el
    // renombrar no debe abrirse como una caja nueva").
    rename_popover: gtk::Popover,
    rename_entry: gtk::Entry,
    renaming_path: Option<String>,
    // Para no pedir confirmación de "cambiar extensión" al renombrar una
    // CARPETA (Path::extension() igual detecta un punto en su nombre,
    // pero ahí no significa nada — la confirmación es solo para archivos).
    renaming_is_dir: bool,
    // Ruta a la que hay que entrar en renombrado in-line apenas termine de
    // cargar la carpeta — usado por Nueva carpeta/Nuevo archivo/plantilla,
    // que ahora crean con un nombre ya único y dejan que el usuario lo
    // termine de poner ahí mismo (ver handle_dir_load_done). None el
    // resto del tiempo.
    pending_rename_after_load: Option<String>,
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
    ContextDelete,
    Refresh,
    DeleteSelected,
    RestoreTrashItem(TrashEntry),
    PerformDelete(Vec<String>),
    ContextRename,
    ContextCopy,
    ContextCut,
    ContextNote,
    PerformNote(String, String),
    ContextOpenWith,
    OpenWithApp(String, String),
    ContextProperties,
    RenameSelected,
    NewFolder,
    NewFile,
    NewFromTemplate,
    PerformNewFromTemplate(String, String),
    ContextAddAsTemplate,
    ContextCreateShortcut,
    ToggleHidden,
    ToggleSimpleMode,
    SetViewMode(ViewMode),
    ToggleSplitView,
    DroppedFromSplit(String),
    DroppedOnTab(usize, String),
    CopySelected,
    CutSelected,
    Paste,
    SearchChanged(String),
    ContextAddBookmark,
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
    OpenDevUpdater,
    NewTab,
    SwitchTab(usize),
    CloseTab(usize),
    TearOutTab(usize, String),
    // Carga progresiva (ver fs_ops::list_dir_progressive): tandas chicas
    // a medida que se van resolviendo, en vez de un solo mensaje gigante
    // al final — pedido real: "cárgalos de manera progresiva y en orden".
    DirLoadBatch(u64, Vec<EntryMeta>),
    DirLoadDone(u64, String, Result<(), String>),
    SetSort(SortField),
    ResizeColumnEnd,
    Noop,
    DeselectAll,
    SelectRowRange(i32, i32),
    ZoomStep(f64),
    PerformRenamePopover(String),
    ConfirmedRename(String, String),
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

                // GtkHeaderBar arma solo, por defecto, una etiqueta
                // centrada con el título de la ventana ("Explorador") si
                // no se le da un title_widget propio — reemplazarla por
                // una caja vacía la saca del medio. Sin esto competía por
                // espacio con las pestañas (pedido real: "no hace falta
                // el título, si se abren muchas pestañas este termina
                // corriéndose y saliendo de la vista").
                #[wrap(Some)]
                set_title_widget = &gtk::Box {},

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
                            gtk::Separator { set_orientation: gtk::Orientation::Horizontal },
                            gtk::Button {
                                set_label: "Actualizar desde build…",
                                add_css_class: "flat",
                                connect_clicked[sender] => move |_| sender.input(AppMsg::OpenDevUpdater),
                            },
                        }
                    },
                },

                pack_start = &gtk::Box {
                    set_orientation: gtk::Orientation::Horizontal,
                    set_spacing: 2,
                    set_margin_start: 6,

                    // Con muchas pestañas abiertas, esta franja crecía
                    // sin límite y terminaba empujando los botones de
                    // minimizar/maximizar/cerrar afuera de la ventana
                    // (pedido real, ver comentario de set_title_widget
                    // arriba) — con esto, a partir de cierto ancho
                    // aparece un scroll horizontal en vez de seguir
                    // creciendo.
                    gtk::ScrolledWindow {
                        set_hscrollbar_policy: gtk::PolicyType::Automatic,
                        set_vscrollbar_policy: gtk::PolicyType::Never,
                        set_propagate_natural_width: true,
                        // Sin esto, el ScrolledWindow no le pedía a la caja
                        // de pestañas su alto NATURAL completo y le recortaba
                        // el borde inferior de 2px que marca cuál pestaña
                        // está activa — bug real reportado: "ahora no se ve
                        // qué pestaña está seleccionada" (regresión de
                        // cuando esto se envolvió en un ScrolledWindow).
                        set_propagate_natural_height: true,
                        set_max_content_width: 480,

                        #[name(tab_bar_host)]
                        gtk::Box {
                            set_orientation: gtk::Orientation::Horizontal,
                            set_spacing: 2,
                        },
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
            // Botones de los costados del mouse (atrás/adelante) —
            // pedido real, no hacían nada todavía. GDK los reporta como
            // botones 8 y 9 (BUTTON_BACK/BUTTON_FORWARD) — a nivel
            // ventana, para que funcionen tenga el foco quien lo tenga.
            add_controller = gtk::GestureClick {
                set_button: 8,
                connect_pressed[sender] => move |_, _, _, _| sender.input(AppMsg::GoBack),
            },
            add_controller = gtk::GestureClick {
                set_button: 9,
                connect_pressed[sender] => move |_, _, _, _| sender.input(AppMsg::GoForward),
            },
            // Ctrl+rueda del mouse: acercar/alejar íconos (ver
            // AppMsg::ZoomStep) — en fase Capture para ganarle a
            // cualquier ScrolledWindow de más adentro y que Ctrl+rueda no
            // termine ADEMÁS haciendo scroll normal.
            add_controller = gtk::EventControllerScroll {
                set_flags: gtk::EventControllerScrollFlags::VERTICAL,
                set_propagation_phase: gtk::PropagationPhase::Capture,
                connect_scroll[sender] => move |controller, _, dy| {
                    if controller.current_event_state().contains(gtk::gdk::ModifierType::CONTROL_MASK) {
                        sender.input(AppMsg::ZoomStep(-dy));
                        gtk::glib::Propagation::Stop
                    } else {
                        gtk::glib::Propagation::Proceed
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

                        // Barra de dirección de verdad — antes era una
                        // Label sin interactuar (pedido real: "quiero
                        // poder hacer clic en ella y poder escribir,
                        // copiar o pegar cosas"). Enter navega a lo que
                        // esté escrito; si no es una carpeta válida, el
                        // error de siempre aparece acá mismo. No se
                        // actualiza el texto mientras el usuario escribe
                        // (nada de #[watch] sobre cada tecla) — solo al
                        // navegar de verdad, así no le pisa lo que está
                        // tipeando.
                        #[name(path_entry)]
                        gtk::Entry {
                            #[watch]
                            set_text: model.error.as_deref().unwrap_or(&model.current_path),
                            set_hexpand: true,
                            set_margin_start: 8,
                            connect_activate[sender] => move |e| {
                                sender.input(AppMsg::Navigate(e.text().to_string()));
                            },
                        },

                        // Pedido real: "al abrir una carpeta que se
                        // demora, el programa actúa como si no hubiera
                        // pasado nada hasta que carga". Ahora la carpeta
                        // (barra de dirección + pestaña) cambia YA al
                        // navegar — esto es lo único que marca que sigue
                        // trabajando mientras tanto.
                        gtk::Spinner {
                            set_margin_start: 4,
                            set_margin_end: 4,
                            #[watch]
                            set_visible: model.loading,
                            #[watch]
                            set_spinning: model.loading,
                        },

                        #[name(search_entry)]
                        gtk::SearchEntry {
                            set_placeholder_text: Some("Buscar en esta carpeta…"),
                            set_width_request: 180,
                            connect_search_changed[sender] => move |e| {
                                sender.input(AppMsg::SearchChanged(e.text().to_string()));
                            }
                        },

                        gtk::ToggleButton {
                            set_icon_name: "view-dual-symbolic",
                            set_tooltip_text: Some("Pantalla dividida"),
                            #[watch]
                            #[block_signal(split_toggle_handler)]
                            set_active: model.split_view,
                            connect_toggled[sender] => move |_| sender.input(AppMsg::ToggleSplitView) @split_toggle_handler,
                        },

                        // "⋮" — pedido real: "todavía no has guardado los
                        // botones de ocultos, vista simple y vista de
                        // grilla en el ... verticales los botones". Ocultos
                        // y vista simple como checkbox de verdad
                        // (gtk::CheckButton), lista/grilla como un par de
                        // radios (mismo grupo, mutuamente excluyentes).
                        gtk::MenuButton {
                            set_icon_name: "view-more-symbolic",
                            set_tooltip_text: Some("Más opciones de vista"),
                            #[wrap(Some)]
                            set_popover = &gtk::Popover {
                                gtk::Box {
                                    set_orientation: gtk::Orientation::Vertical,
                                    set_spacing: 2,
                                    set_margin_all: 4,

                                    gtk::CheckButton {
                                        set_label: Some("Mostrar ocultos"),
                                        #[watch]
                                        #[block_signal(hidden_check_handler)]
                                        set_active: model.show_hidden,
                                        connect_toggled[sender] => move |_| sender.input(AppMsg::ToggleHidden) @hidden_check_handler,
                                    },
                                    gtk::CheckButton {
                                        set_label: Some("Vista simple"),
                                        set_tooltip_text: Some("Esconde ruido en Descargas, agrega apps/juegos instalados"),
                                        #[watch]
                                        #[block_signal(simple_check_handler)]
                                        set_active: model.simple_mode,
                                        connect_toggled[sender] => move |_| sender.input(AppMsg::ToggleSimpleMode) @simple_check_handler,
                                    },
                                    gtk::Separator { set_orientation: gtk::Orientation::Horizontal },
                                    #[name(list_view_check)]
                                    gtk::CheckButton {
                                        set_label: Some("Vista de lista"),
                                        #[watch]
                                        #[block_signal(list_check_handler)]
                                        set_active: model.view_mode == ViewMode::List,
                                        connect_toggled[sender] => move |btn| {
                                            if btn.is_active() { sender.input(AppMsg::SetViewMode(ViewMode::List)); }
                                        } @list_check_handler,
                                    },
                                    gtk::CheckButton {
                                        set_label: Some("Vista de grilla"),
                                        set_group: Some(&list_view_check),
                                        #[watch]
                                        #[block_signal(grid_check_handler)]
                                        set_active: model.view_mode == ViewMode::Grid,
                                        connect_toggled[sender] => move |btn| {
                                            if btn.is_active() { sender.input(AppMsg::SetViewMode(ViewMode::Grid)); }
                                        } @grid_check_handler,
                                    },
                                },
                            },
                        },
                    },

                    #[name(content_paned)]
                    gtk::Paned {
                        set_orientation: gtk::Orientation::Horizontal,
                        set_vexpand: true,
                        // Antes en false — eso le ponía un piso duro a la
                        // manija (no la dejaba pasar del ancho MÍNIMO del
                        // panel, que quedaba fijado por las columnas de
                        // ancho fijo del header). Pedido real: "la
                        // pantalla dividida... no se puede ampliar mucho,
                        // esto parece ser porque solo aplasta el apartado
                        // de nombre, por lo que cuando este llega a su
                        // límite, no se puede aplastar más". Con true, el
                        // Paned puede encoger cualquiera de los dos lados
                        // más allá de su tamaño natural — cada lado ya
                        // tiene su propio ScrolledWindow, así que lo que
                        // no entre se scrollea en vez de quedar como piso.
                        set_shrink_start_child: true,
                        set_shrink_end_child: true,
                        set_resize_start_child: true,
                        set_resize_end_child: true,

                    #[wrap(Some)]
                    set_start_child = &gtk::Box {
                        set_orientation: gtk::Orientation::Vertical,

                    // Cabecera de columnas "a la Windows" — clic ordena
                    // (flecha arriba/abajo marca cómo), las manijas finitas
                    // entre columnas se arrastran para achicar/agrandar
                    // (ver ResizeColumn/ResizeColumnEnd más abajo). Fuera
                    // del ScrolledWindow a propósito: si estuviera adentro
                    // se iría scrolleando junto con las filas.
                    gtk::Box {
                        set_orientation: gtk::Orientation::Horizontal,
                        set_spacing: 0,
                        // 32 (mismo margen que entry_list) + 8 (margen
                        // propio de cada fila, ver entry_row.rs) — sin
                        // sumar ese segundo 8 acá, el título de cada
                        // columna quedaba corrido a la izquierda respecto
                        // de su contenido real (pedido real: "los títulos
                        // de las columnas no están arriba de su
                        // respectiva columna").
                        set_margin_start: 40,
                        set_margin_end: 40,
                        set_margin_top: 4,
                        #[watch]
                        set_visible: model.mode == Mode::Folder && model.view_mode == ViewMode::List,

                        // Reserva EXACTAMENTE el mismo ancho que ocupan el
                        // ícono + su separador en cada fila de verdad (ver
                        // entry_row.rs: ícono de self.icon_size + spacer
                        // de 10px antes del nombre) — sin esto, el botón
                        // "Nombre" de acá arranca 40px más a la izquierda
                        // de donde arranca el nombre real de cada fila, y
                        // como "Nombre" es la ÚNICA columna hexpand, esa
                        // diferencia se arrastra (y se nota cada vez más)
                        // en TODAS las columnas de la derecha — bug real
                        // reportado: "modificado aparece vacío, en tipo
                        // está la info de modificado, antes de tamaño
                        // está la info de tipo". Con Ctrl+rueda cambiando
                        // el tamaño del ícono en vivo, tiene que seguirlo
                        // en vivo también acá (#[watch]), no un número fijo.
                        gtk::Box {
                            #[watch]
                            set_width_request: model.icon_size + 10,
                        },

                        gtk::Button {
                            add_css_class: "flat",
                            add_css_class: "column-header-btn",
                            set_hexpand: true,
                            #[wrap(Some)]
                            set_child = &gtk::Box {
                                set_spacing: 4,
                                gtk::Label { set_label: "Nombre", set_halign: gtk::Align::Start, set_hexpand: true, add_css_class: "dim-label" },
                                gtk::Image {
                                    #[watch]
                                    set_visible: model.sort_field == SortField::Name,
                                    #[watch]
                                    set_icon_name: Some(if model.sort_ascending { "view-sort-ascending-symbolic" } else { "view-sort-descending-symbolic" }),
                                },
                            },
                            connect_clicked[sender] => move |_| sender.input(AppMsg::SetSort(SortField::Name)),
                        },

                        // Las tres manijas de acá (fecha/tipo/tamaño) no
                        // llevan GestureDrag adentro del view! — necesitan
                        // compartir el MISMO Rc<Cell<i32>> "punto de
                        // arranque" entre drag-begin y drag-update, y la
                        // sintaxis de captura de connect_xxx[...] del
                        // macro no deja declarar una variable una vez y
                        // reusarla en dos conexiones distintas del mismo
                        // widget (cada [captura = expr] se evalúa aparte).
                        // Se conectan a mano en init(), después de
                        // view_output!() — ver "Manijas de resize de
                        // columnas" ahí. Sin resaltado al pasar el mouse
                        // (pedido real) — solo el cursor cambia.
                        #[name(resize_date)]
                        gtk::Box {
                            add_css_class: "col-resize-handle",
                            set_width_request: 6,
                            set_cursor_from_name: Some("col-resize"),
                        },
                        gtk::Button {
                            add_css_class: "flat",
                            add_css_class: "column-header-btn",
                            #[watch]
                            set_width_request: model.column_widths.get().0,
                            #[wrap(Some)]
                            set_child = &gtk::Box {
                                set_spacing: 4,
                                gtk::Label { set_label: "Modificado", set_halign: gtk::Align::Start, set_hexpand: true, add_css_class: "dim-label" },
                                gtk::Image {
                                    #[watch]
                                    set_visible: model.sort_field == SortField::Modified,
                                    #[watch]
                                    set_icon_name: Some(if model.sort_ascending { "view-sort-ascending-symbolic" } else { "view-sort-descending-symbolic" }),
                                },
                            },
                            connect_clicked[sender] => move |_| sender.input(AppMsg::SetSort(SortField::Modified)),
                        },

                        #[name(resize_kind)]
                        gtk::Box {
                            add_css_class: "col-resize-handle",
                            set_width_request: 6,
                            set_cursor_from_name: Some("col-resize"),
                        },
                        gtk::Button {
                            add_css_class: "flat",
                            add_css_class: "column-header-btn",
                            #[watch]
                            set_width_request: model.column_widths.get().1,
                            #[wrap(Some)]
                            set_child = &gtk::Box {
                                set_spacing: 4,
                                gtk::Label { set_label: "Tipo", set_halign: gtk::Align::Start, set_hexpand: true, add_css_class: "dim-label" },
                                gtk::Image {
                                    #[watch]
                                    set_visible: model.sort_field == SortField::Kind,
                                    #[watch]
                                    set_icon_name: Some(if model.sort_ascending { "view-sort-ascending-symbolic" } else { "view-sort-descending-symbolic" }),
                                },
                            },
                            connect_clicked[sender] => move |_| sender.input(AppMsg::SetSort(SortField::Kind)),
                        },

                        #[name(resize_size)]
                        gtk::Box {
                            add_css_class: "col-resize-handle",
                            set_width_request: 6,
                            set_cursor_from_name: Some("col-resize"),
                        },
                        gtk::Button {
                            add_css_class: "flat",
                            add_css_class: "column-header-btn",
                            #[watch]
                            set_width_request: model.column_widths.get().2,
                            #[wrap(Some)]
                            set_child = &gtk::Box {
                                set_spacing: 4,
                                gtk::Label { set_label: "Tamaño", set_halign: gtk::Align::End, set_hexpand: true, add_css_class: "dim-label" },
                                gtk::Image {
                                    #[watch]
                                    set_visible: model.sort_field == SortField::Size,
                                    #[watch]
                                    set_icon_name: Some(if model.sort_ascending { "view-sort-ascending-symbolic" } else { "view-sort-descending-symbolic" }),
                                },
                            },
                            connect_clicked[sender] => move |_| sender.input(AppMsg::SetSort(SortField::Size)),
                        },
                    },

                    gtk::ScrolledWindow {
                        set_vexpand: true,
                        #[watch]
                        set_visible: model.mode == Mode::Folder && model.view_mode == ViewMode::List,

                        gtk::Overlay {
                        #[wrap(Some)]
                        set_child = &gtk::Box {
                            set_orientation: gtk::Orientation::Vertical,
                            // Clic derecho en el margen lateral de
                            // entry_list (más abajo) cae ACÁ, no en la
                            // lista — mismo menú de fondo. Coordenadas
                            // traducidas al sistema de entry_list (donde
                            // vive background_popover) — pedido real: "el
                            // menú de fondo aparece abajo del todo de la
                            // ventana, no en la posición del mouse".
                            add_controller = gtk::GestureClick {
                                set_button: 3,
                                connect_pressed[sender, entry_list = entry_list.clone()] => move |gesture, _, x, y| {
                                    let widget = gesture.widget();
                                    let (tx, ty) = widget
                                        .and_then(|w| w.translate_coordinates(&entry_list, x, y))
                                        .unwrap_or((x, y));
                                    sender.input(AppMsg::BackgroundMenuAt(tx, ty));
                                }
                            },
                            // Clic izquierdo en el margen — deseleccionar
                            // todo (pedido real: "no puedo hacer clic en
                            // un espacio vacío para quitar el
                            // seleccionado") Y selección "por goma
                            // elástica" (arrastrar desde una zona vacía —
                            // el margen, o entry_list debajo de la última
                            // fila — dibuja un rectángulo y selecciona las
                            // filas que toca), los dos en UN solo
                            // GestureDrag. Antes eran DOS controladores
                            // separados (un GestureClick + este
                            // GestureDrag) compitiendo por el mismo botón
                            // en el mismo widget — bug real reportado:
                            // "desapareció el cuadrado para seleccionar
                            // múltiples archivos". Ahora drag-end decide:
                            // si casi no hubo movimiento fue un clic
                            // simple (deselecciona), si no fue un
                            // arrastre de verdad (ya seleccionado en vivo
                            // por drag-update). Si el press cae sobre una
                            // fila de verdad, se deniega (Denied) para que
                            // la fila conserve su propio clic/arrastre
                            // (selección simple, DragSource) sin pelearse
                            // con esto.
                            add_controller = gtk::GestureDrag {
                                set_button: 1,
                                connect_drag_begin[entry_list = entry_list.clone()] => move |gesture, x, y| {
                                    let Some(widget) = gesture.widget() else { return };
                                    if let Some((_, ty)) = widget.translate_coordinates(&entry_list, x, y) {
                                        if entry_list.row_at_y(ty as i32).is_some() {
                                            gesture.set_state(gtk::EventSequenceState::Denied);
                                        }
                                    }
                                },
                                connect_drag_update[sender, entry_list = entry_list.clone(), rubber_band] => move |gesture, offset_x, offset_y| {
                                    let Some(widget) = gesture.widget() else { return };
                                    let Some((sx, sy)) = gesture.start_point() else { return };
                                    // Recorta el mouse a los bordes de ESTE
                                    // widget — pedido real: "no permitas
                                    // que dicho cuadro se pueda salir del
                                    // cuadro donde está... que se limite
                                    // hasta los bordes sin salirse".
                                    let (bw, bh) = (widget.width() as f64, widget.height() as f64);
                                    let cx = (sx + offset_x).clamp(0.0, bw);
                                    let cy = (sy + offset_y).clamp(0.0, bh);
                                    let (left, top) = (sx.min(cx), sy.min(cy));
                                    let (w, h) = ((cx - sx).abs(), (cy - sy).abs());
                                    rubber_band.set_margin_start(left as i32);
                                    rubber_band.set_margin_top(top as i32);
                                    rubber_band.set_size_request(w as i32, h as i32);
                                    rubber_band.set_visible(true);

                                    let top_row = widget.translate_coordinates(&entry_list, left, top).and_then(|(_, ty)| row_index_near(&entry_list, ty as i32));
                                    let bottom_row = widget.translate_coordinates(&entry_list, left, top + h).and_then(|(_, ty)| row_index_near(&entry_list, ty as i32));
                                    if let (Some(a), Some(b)) = (top_row, bottom_row) {
                                        sender.input(AppMsg::SelectRowRange(a.min(b), a.max(b)));
                                    }
                                },
                                connect_drag_end[sender, rubber_band] => move |_, offset_x, offset_y| {
                                    rubber_band.set_visible(false);
                                    if offset_x.abs() < 4.0 && offset_y.abs() < 4.0 {
                                        sender.input(AppMsg::DeselectAll);
                                    }
                                },
                            },

                            // Pedido real (con captura): "todavía sigue
                            // solo permitiéndome arrastrar archivos en la
                            // zona verde" — el DropTarget de más abajo,
                            // puesto en entry_list (el ListBox), NO
                            // alcanzaba el espacio blanco de abajo del
                            // todo: GtkListBox implementa GtkScrollable
                            // directo, así que adentro de un
                            // ScrolledWindow se queda con su alto NATURAL
                            // (el de sus filas) en vez de estirarse a
                            // ocupar todo el panel — el "espacio en
                            // blanco" de más abajo ni siquiera es parte
                            // de entry_list, es el fondo de ESTA Box, que
                            // sí ocupa el panel entero. Puesto ACÁ (en la
                            // Box, no en entry_list) cubre de verdad todo
                            // el panel visible.
                            add_controller = gtk::DropTarget {
                                set_actions: gtk::gdk::DragAction::MOVE,
                                set_types: &[gtk::glib::types::Type::STRING],
                                connect_drop[sender] => move |_, value, _, _| {
                                    let Ok(path) = value.get::<String>() else { return false };
                                    sender.input(AppMsg::DroppedFromSplit(path));
                                    true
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
                                // Vuelta atrás a doble clic para abrir —
                                // pedido real: "las cosas se siguen
                                // abriendo con un solo clic, arregla eso"
                                // (un clic ahora selecciona nada más, como
                                // cualquier explorador de archivos común;
                                // GtkListBox selecciona en clic simple
                                // solo, no hace falta nada especial acá).
                                set_activate_on_single_click: false,
                                connect_row_activated[sender] => move |_, row| {
                                    sender.input(AppMsg::EntryActivatedIndex(row.index()));
                                },
                                add_controller = gtk::GestureClick {
                                    set_button: 3,
                                    connect_pressed[sender] => move |gesture, _, x, y| {
                                        let Some(list) = gesture.widget().and_then(|w| w.downcast::<gtk::ListBox>().ok()) else { return };
                                        // Reclamar la secuencia — sin esto,
                                        // el clic derecho TAMBIÉN le
                                        // llegaba al GestureClick(botón 3)
                                        // de la Box que envuelve a
                                        // entry_list (más arriba), porque
                                        // GTK deja que varios controladores
                                        // en la misma cadena de ancestros
                                        // reaccionen al mismo evento salvo
                                        // que uno lo reclame — así que CADA
                                        // clic derecho sobre una fila
                                        // disparaba DE MÁS el menú de fondo
                                        // justo al lado del de la fila (bug
                                        // real reportado: "el programa
                                        // parece congelarse a veces al
                                        // abrir el menú de un archivo").
                                        gesture.set_state(gtk::EventSequenceState::Claimed);
                                        match list.row_at_y(y as i32) {
                                            Some(row) => sender.input(AppMsg::ContextMenuAt(row.index(), x, y)),
                                            // Clic en el fondo (abajo de la
                                            // última fila) — menú de
                                            // "Nueva carpeta/archivo/..."
                                            // en vez del de un ítem puntual.
                                            // x,y ya están en el sistema de
                                            // entry_list (el gesto está
                                            // puesto directo sobre él).
                                            None => sender.input(AppMsg::BackgroundMenuAt(x, y)),
                                        }
                                    }
                                },
                                // Sin DropTarget acá (en entry_list) a
                                // propósito — el de la Box que envuelve
                                // todo esto (más arriba) ya cubre este
                                // mismo espacio Y el resto del panel.
                                // Tenerlo duplicado en los dos hacía que
                                // GTK marcara CADA widget con su propio
                                // resaltado ":drop(active)" mientras se
                                // arrastra algo encima — pedido real:
                                // "todavía existe la caja verde alrededor
                                // de la lista, esa no hace falta, solo la
                                // general".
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
                        },
                        // Rectángulo de la selección "por goma elástica" —
                        // posicionado a mano (margin_start/margin_top +
                        // size_request) desde el GestureDrag de arriba,
                        // invisible el resto del tiempo.
                        #[name(rubber_band)]
                        add_overlay = &gtk::Box {
                            add_css_class: "rubber-band",
                            set_halign: gtk::Align::Start,
                            set_valign: gtk::Align::Start,
                            set_visible: false,
                            set_can_target: false,
                        },
                        }
                    },

                    gtk::ScrolledWindow {
                        set_vexpand: true,
                        #[watch]
                        set_visible: model.mode == Mode::Folder && model.view_mode == ViewMode::Grid,

                        gtk::Overlay {
                        #[wrap(Some)]
                        set_child = &gtk::Box {
                            set_orientation: gtk::Orientation::Vertical,
                            add_controller = gtk::GestureClick {
                                set_button: 3,
                                connect_pressed[sender, grid_widget = grid_widget.clone()] => move |gesture, _, x, y| {
                                    let widget = gesture.widget();
                                    let (tx, ty) = widget
                                        .and_then(|w| w.translate_coordinates(&grid_widget, x, y))
                                        .unwrap_or((x, y));
                                    sender.input(AppMsg::BackgroundMenuAt(tx, ty));
                                }
                            },
                            // Mismo criterio que en la lista (ver el
                            // comentario grande ahí): deselección de
                            // click simple Y goma elástica en UN solo
                            // GestureDrag, no dos controladores separados
                            // peleando por el mismo botón — bug real
                            // reportado: "desapareció el cuadrado para
                            // seleccionar múltiples archivos". A
                            // diferencia de la lista (un solo eje, por
                            // índice), acá hace falta chequear
                            // intersección 2D de verdad porque varios
                            // íconos comparten la misma fila. Se
                            // selecciona/deselecciona directo sobre
                            // grid_widget en cada tick del arrastre
                            // (barato: son unos pocos íconos por pantalla,
                            // no toda una carpeta grande).
                            add_controller = gtk::GestureDrag {
                                set_button: 1,
                                connect_drag_begin[grid_widget = grid_widget.clone()] => move |gesture, x, y| {
                                    let Some(widget) = gesture.widget() else { return };
                                    if let Some((gx, gy)) = widget.translate_coordinates(&grid_widget, x, y) {
                                        if grid_widget.child_at_pos(gx as i32, gy as i32).is_some() {
                                            gesture.set_state(gtk::EventSequenceState::Denied);
                                        }
                                    }
                                },
                                connect_drag_update[grid_widget = grid_widget.clone(), rubber_band_grid] => move |gesture, offset_x, offset_y| {
                                    let Some(widget) = gesture.widget() else { return };
                                    let Some((sx, sy)) = gesture.start_point() else { return };
                                    // Recorta el mouse a los bordes de ESTE
                                    // widget — pedido real: "que se limite
                                    // hasta los bordes sin salirse".
                                    let (bw, bh) = (widget.width() as f64, widget.height() as f64);
                                    let cx = (sx + offset_x).clamp(0.0, bw);
                                    let cy = (sy + offset_y).clamp(0.0, bh);
                                    let (left, top) = (sx.min(cx), sy.min(cy));
                                    let (w, h) = ((cx - sx).abs(), (cy - sy).abs());
                                    rubber_band_grid.set_margin_start(left as i32);
                                    rubber_band_grid.set_margin_top(top as i32);
                                    rubber_band_grid.set_size_request(w as i32, h as i32);
                                    rubber_band_grid.set_visible(true);

                                    let Some((gleft, gtop)) = widget.translate_coordinates(&grid_widget, left, top) else { return };
                                    let rect = gtk::graphene::Rect::new(gleft as f32, gtop as f32, w as f32, h as f32);
                                    let mut next = grid_widget.first_child();
                                    while let Some(c) = next {
                                        next = c.next_sibling();
                                        let Some(fb_child) = c.downcast_ref::<gtk::FlowBoxChild>() else { continue };
                                        let hit = c.compute_bounds(&grid_widget).map(|b| rect.intersection(&b).is_some()).unwrap_or(false);
                                        if hit {
                                            grid_widget.select_child(fb_child);
                                        } else {
                                            grid_widget.unselect_child(fb_child);
                                        }
                                    }
                                },
                                connect_drag_end[sender, rubber_band_grid] => move |_, offset_x, offset_y| {
                                    rubber_band_grid.set_visible(false);
                                    if offset_x.abs() < 4.0 && offset_y.abs() < 4.0 {
                                        sender.input(AppMsg::DeselectAll);
                                    }
                                },
                            },

                            // Mismo criterio que en la lista: soltar
                            // ACÁ (arrastrado desde la barra lateral,
                            // pantalla dividida, u otra carpeta) mueve el
                            // archivo a ESTA carpeta — en cualquier punto
                            // del panel, no hacía falta esto en la
                            // grilla porque no existía en absoluto.
                            add_controller = gtk::DropTarget {
                                set_actions: gtk::gdk::DragAction::MOVE,
                                set_types: &[gtk::glib::types::Type::STRING],
                                connect_drop[sender] => move |_, value, _, _| {
                                    let Ok(path) = value.get::<String>() else { return false };
                                    sender.input(AppMsg::DroppedFromSplit(path));
                                    true
                                }
                            },

                            #[local_ref]
                            grid_widget -> gtk::FlowBox {
                                set_valign: gtk::Align::Start,
                                set_halign: gtk::Align::Center,
                                // Multiple (no None): pedido real, "todavía
                                // no puedo dejar hundido el mouse para
                                // seleccionar varios archivos" — sin esto
                                // la grilla no trackeaba ninguna selección
                                // en absoluto, ni con Ctrl/Shift+clic ni
                                // con la goma elástica de arriba.
                                set_selection_mode: gtk::SelectionMode::Multiple,
                                // Doble clic para abrir, igual que la lista
                                // (ver el mismo comentario ahí).
                                set_activate_on_single_click: false,
                                set_homogeneous: true,
                                // Sin esto, GtkFlowBox usa su default (7)
                                // como techo de columnas por fila SIN
                                // importar cuánto ancho sobre — con la
                                // ventana grande, de sobra entraban más de
                                // 7. Con un techo bien alto, el que manda
                                // de verdad es el ancho disponible, como
                                // debería ser.
                                set_max_children_per_line: 64,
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
                                        // Mismo motivo que en entry_list —
                                        // sin esto el clic también le
                                        // llegaba a la Box que envuelve a
                                        // grid_widget (más arriba).
                                        gesture.set_state(gtk::EventSequenceState::Claimed);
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
                        },
                        #[name(rubber_band_grid)]
                        add_overlay = &gtk::Box {
                            add_css_class: "rubber-band",
                            set_halign: gtk::Align::Start,
                            set_valign: gtk::Align::Start,
                            set_visible: false,
                            set_can_target: false,
                        },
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
            .tab-pill { border-radius: 8px; padding: 0; margin: 0; border-bottom: 2px solid transparent; }
            .tab-pill button { border-radius: 8px; }
            .tab-pill:hover { background-color: alpha(currentColor, 0.08); }
            /* Antes era un fondo azul sólido, igual al resaltado de
            selección de archivos — pedido real: 'las pestañas no deberían
            seleccionarse con ese highlight azul como tienen los archivos'.
            Ahora es solo una línea abajo + negrita, se nota cuál es la
            pestaña activa sin parecerse a 'archivo seleccionado'. */
            .tab-pill.active-tab { border-bottom-color: @accent_bg_color; }
            .tab-pill.active-tab label { font-weight: bold; }
            /* Rectángulo de selección 'por goma elástica' (arrastrar
            desde una zona vacía) — semitransparente, con el color de
            acento, para que se note pero sin tapar lo que hay debajo. */
            .rubber-band {
                background-color: alpha(@accent_bg_color, 0.25);
                border: 1px solid @accent_bg_color;
            }
            /* Manijas de resize de columna: sin resaltado al pasar el
            mouse (pedido real) — el único indicio es que el cursor
            cambia a una flecha de resize (ver set_cursor_from_name). */
            .col-resize-handle, .col-resize-handle:hover { background: transparent; }
            /* Botones de cabecera de columna: mismo padding que una
            Label suelta (0), para que el texto quede arriba de su
            columna de verdad y no corrido por el padding que trae un
            botón normal (pedido real: 'los títulos de las columnas no
            están arriba de su respectiva columna'). */
            .column-header-btn { padding: 2px 0; }
            /* Pedido real: 'todavía está la caja negra donde están los
            archivos'. GtkListBox/GtkFlowBox traen su propio nodo CSS
            'view'/'background' que en algunos temas se pinta con un
            color fijo (a veces negro) en vez de heredar el fondo real de
            la ventana — forzarlo a transparente hace que se vea la MISMA
            superficie que el resto de la app detrás. */
            list, flowbox { background-color: transparent; }
            /* Pedido real: 'que se muestre un mini fondo gris donde sería
            la caja del archivo al pasar el mouse por encima'. Se pone a
            mano en vez de confiar en el hover que ya trae el tema (Breeze
            lo dejaba demasiado sutil como para notarse). :not(:selected)
            es clave acá — bug real reportado: 'el azul de seleccionado se
            sobreescribe por el gris de hover, parece que el primer clic
            no hace nada'. Sin eso, esta regla (cargada a prioridad
            APPLICATION, más alta que la del tema) le ganaba SIEMPRE al
            azul de :selected del tema en cualquier fila que estuviera
            seleccionada Y con el mouse encima — que es prácticamente
            cualquier fila que acabás de clickear. */
            row:hover:not(:selected), flowboxchild:hover:not(:selected) { background-color: alpha(currentColor, 0.07); border-radius: 6px; }
            /* Pedido real: 'al arrastrar un archivo sobre otro al que no
            lo puedo meter, que no consiga una caja verde también'. La
            fila/celda de cada EntryRow/GridEntryRow directamente NO
            declara ningún tipo aceptado en su DropTarget si no es
            carpeta (ver set_types ahí) — sin tipos, GTK ni la considera
            candidata para SOLTAR ahí. Pero el resaltado VISUAL nativo de
            GTK (':drop(active)') es otra cosa aparte: se prende igual en
            cualquier fila-carpeta válida, pintado con el color de acento
            del tema — en un tema con acento verde, eso ES la 'caja
            verde' (pedido real, con captura: 'así se ve ahora mismo' —
            un recuadro verde alrededor de SOLO la carpeta, nada en el
            archivo de al lado). Van dos intentos previos de apagar esto
            por CSS que no funcionaron por apuntar al nodo equivocado
            ('row', después 'box') — acá se prueba con el comodín '*' para
            no tener que adivinar el nombre exacto del nodo, y con
            propiedades explícitas (no los atajos 'background'/'border',
            que puede que este motor de CSS no soporte igual que un
            navegador) por si el resaltado se pinta con alguna de éstas
            en vez de otra. */
            *:drop(active) {
                background-color: transparent;
                background-image: none;
                border-color: transparent;
                border-width: 0;
                box-shadow: none;
                outline-width: 0;
            }
            /* Pedido real: 'ahora ya no muestra nada, ahora pon que se
            marque la CAJA (no el texto) con el blanco de antes'. Con el
            nativo apagado del todo (arriba) no queda NINGÚN indicio de
            que una carpeta acepta el archivo — se prende esto a mano en
            vez, en blanco fijo (no @accent_bg_color — así no vuelve a
            depender de qué color de acento tenga el tema de turno). Se
            aplica sobre el row/flowboxchild — el 'botón seleccionable'
            entero, la CAJA — no sobre el Label del nombre solo. Ver
            connect_enter/leave en entry_row.rs/grid_entry_row.rs. */
            /* outline, no border — pedido real: 'eso cambia el tamaño de
            la caja, haciendo que salten las cajas alrededor'. Un border
            de verdad ocupa espacio y empuja el layout; un outline se
            pinta ENCIMA sin reservar espacio propio, así que prenderlo/
            apagarlo no mueve nada alrededor. outline-offset negativo lo
            mete un poco para adentro para que no se salga del borde de
            la fila. */
            .drop-ok { background-color: alpha(#ffffff, 0.18); outline: 2px solid #ffffff; outline-offset: -2px; border-radius: 6px; }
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

        // .forward (no .detach) en las dos — necesario para que soltar un
        // archivo arrastrado ENCIMA de una fila-carpeta (ver el
        // DropTarget nuevo en entry_row.rs/grid_entry_row.rs) refresque
        // el listado después de moverlo de verdad.
        let entries: FactoryVecDeque<EntryRow> = FactoryVecDeque::builder().launch(gtk::ListBox::new()).forward(sender.input_sender(), |out| match out {
            entry_row::EntryRowOutput::Refresh => AppMsg::Refresh,
        });
        let grid_entries: FactoryVecDeque<GridEntryRow> = FactoryVecDeque::builder().launch(gtk::FlowBox::new()).forward(sender.input_sender(), |out| match out {
            grid_entry_row::GridEntryRowOutput::Refresh => AppMsg::Refresh,
        });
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
            grid_widget: gtk::FlowBox::new(), // placeholder — reemplazado abajo, ver comentario cerca de view_output!()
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
            loading: false,
            load_gen_cleared: 0,
            last_batch_render: std::time::Instant::now(),
            pending_history_push: None,
            sort_field: SortField::Name,
            sort_ascending: true,
            column_widths: Rc::new(Cell::new((140, 110, 80))),
            icon_size: 20,
            rename_popover: gtk::Popover::new(),
            rename_entry: gtk::Entry::new(),
            renaming_path: None,
            renaming_is_dir: false,
            pending_rename_after_load: None,
            content_paned: gtk::Paned::new(gtk::Orientation::Horizontal), // placeholder — reemplazado abajo, ver comentario cerca de view_output!()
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
        model.grid_widget = grid_widget.clone();
        model.content_paned = widgets.content_paned.clone();
        model.rebuild_tab_bar(&sender);

        // Manijas de resize de columnas — conectadas a mano (ver el
        // comentario grande en el view!, cerca de #[name(resize_date)]):
        // cada manija necesita compartir un Rc<Cell<i32>> "ancho al
        // arrancar el arrastre" entre su propio drag-begin y drag-update,
        // algo que la sintaxis connect_xxx[...] del macro no permite
        // declarar una sola vez y reusar en dos conexiones del mismo
        // widget.
        {
            let connect_resize = |handle: &gtk::Box, get: fn((i32, i32, i32)) -> i32, set: fn(&mut (i32, i32, i32), i32), min: i32, max: i32, invert: bool| {
                let drag = gtk::GestureDrag::new();
                let start = Rc::new(Cell::new(0i32));
                {
                    let cw = model.column_widths.clone();
                    let start = start.clone();
                    drag.connect_drag_begin(move |_, _, _| start.set(get(cw.get())));
                }
                {
                    let cw = model.column_widths.clone();
                    let start = start.clone();
                    let sender = sender.clone();
                    drag.connect_drag_update(move |_, offset_x, _| {
                        let offset = if invert { -offset_x } else { offset_x };
                        let raw = (start.get() as f64 + offset).round() as i32;
                        let clamped_val = raw.clamp(min, max);
                        let mut v = cw.get();
                        set(&mut v, clamped_val);
                        cw.set(v);
                        sender.input(AppMsg::Noop);
                    });
                }
                {
                    let sender = sender.clone();
                    drag.connect_drag_end(move |_, _, _| sender.input(AppMsg::ResizeColumnEnd));
                }
                handle.add_controller(drag);
            };
            // invert:true en las tres — bug real reportado ("arrastra al
            // lado contrario al que se mueve"): Nombre es la ÚNICA
            // columna flexible (hexpand), así que agrandar CUALQUIER otra
            // columna la ACHICA a ella, lo que corre la manija hacia la
            // IZQUIERDA aunque el mouse se mueva a la derecha. Para que
            // la manija seguí al cursor de verdad, arrastrar a la derecha
            // tiene que ACHICAR la columna que le toca a esa manija (así
            // Nombre crece y la manija avanza con el mouse).
            connect_resize(&widgets.resize_date, |w| w.0, |w, v| w.0 = v, 60, 400, true);
            connect_resize(&widgets.resize_kind, |w| w.1, |w, v| w.1 = v, 60, 300, true);
            connect_resize(&widgets.resize_size, |w| w.2, |w, v| w.2 = v, 50, 200, true);
        }

        // El popover se arma acá (a mano, no en el view! declarativo — no
        // hace falta que se reconstruya en cada render) y queda pegado al
        // propio listado: `set_pointing_to` con la posición del clic lo
        // hace aparecer justo donde se hizo clic derecho, como cualquier
        // menú contextual de verdad.
        model.context_popover.set_parent(entry_list);
        model.open_with_popover.set_parent(entry_list);
        model.background_popover.set_parent(entry_list);
        model.background_popover.set_has_arrow(false);

        // Renombrar in-line — pedido real: "no debe abrirse como una caja
        // nueva, sino dentro del mismo nombre que ahí está". Un Popover
        // SIN flecha, pegado justo sobre la fila/ítem (set_pointing_to
        // con su rectángulo, ver start_rename), con nada más que un
        // Entry adentro — visualmente queda mucho más "encima del
        // nombre" que un diálogo modal aparte en otro lado de la
        // pantalla. Enter confirma; Escape/clic afuera cancela solo
        // (autohide de fábrica del Popover, no hace falta cablearlo).
        model.rename_popover.set_parent(entry_list);
        model.rename_popover.set_has_arrow(false);
        model.rename_popover.set_autohide(true);
        model.rename_entry.set_width_chars(20);
        model.rename_popover.set_child(Some(&model.rename_entry));
        {
            let s = sender.clone();
            model.rename_entry.connect_activate(move |e| {
                s.input(AppMsg::PerformRenamePopover(e.text().to_string()));
            });
        }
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
        // Sin separador fijo acá — pedido real: "al darle clic derecho a
        // un archivo, parece haber un separador arriba del primer
        // elemento, lo cual no tiene sentido". secondary_menu_host está
        // vacío la gran mayoría de las veces (nada agrupado con esta
        // fila), así que un separador fijo justo debajo quedaba "arriba
        // de todo", sin nada real por encima. Ahora fill_secondary_menu
        // agrega su PROPIO separador de cierre, solo cuando de verdad
        // puso algo ahí.

        // Ícono + texto para cada ítem — pedido real: antes ninguno tenía
        // ícono. Nombres de ícono estándar de freedesktop/Breeze; si
        // alguno no existiera en un tema puntual, GTK deja el espacio
        // vacío al lado del texto en vez de romper nada.
        let mk_item = |label: &str, icon: &str, css: &[&str]| {
            let btn = gtk::Button::builder().build();
            let inner = gtk::Box::new(gtk::Orientation::Horizontal, 8);
            inner.append(&gtk::Image::from_icon_name(icon));
            let lbl = gtk::Label::new(Some(label));
            lbl.set_halign(gtk::Align::Start);
            lbl.set_hexpand(true);
            inner.append(&lbl);
            btn.set_child(Some(&inner));
            btn.add_css_class("flat");
            for c in css {
                btn.add_css_class(c);
            }
            btn.set_halign(gtk::Align::Fill);
            btn
        };
        // Recortado — pedido real: "sobran las opciones de: Copiar ruta,
        // Duplicar aquí, ejecutar en la consola, cambiar ícono (ese
        // ponlo en propiedades)". Cambiar ícono vive ahora en el diálogo
        // de Propiedades (ver dialogs::show_properties). "aquí" fuera de
        // los nombres que ya eran la única opción de su tipo (acceso
        // directo, extraer) — no hace falta aclarar dónde si no hay otra
        // alternativa en el menú.
        let open_btn = mk_item("Abrir", "document-open-symbolic", &[]);
        let open_with_btn = mk_item("Abrir con…", "system-run-symbolic", &[]);
        let copy_btn = mk_item("Copiar", "edit-copy-symbolic", &[]);
        let cut_btn = mk_item("Cortar", "edit-cut-symbolic", &[]);
        let rename_btn = mk_item("Renombrar", "document-edit-symbolic", &[]);
        let note_btn = mk_item("Nota…", "text-editor-symbolic", &[]);
        let bookmark_btn = mk_item("Agregar a marcadores", "bookmark-new-symbolic", &[]);
        let template_btn = mk_item("Agregar como plantilla", "text-x-generic-template-symbolic", &[]);
        let shortcut_btn = mk_item("Crear acceso directo", "insert-link-symbolic", &[]);
        let extract_btn = mk_item("Extraer", "archive-extract-symbolic", &[]);
        let share_btn = mk_item("Compartir", "send-to-symbolic", &[]);
        // Flecha de "esto abre un submenú" — mismo ícono que usan los
        // expansores de GTK.
        share_btn.child().unwrap().downcast::<gtk::Box>().unwrap().append(&gtk::Image::from_icon_name("pan-end-symbolic"));
        let props_btn = mk_item("Propiedades", "document-properties-symbolic", &[]);
        let delete_btn = mk_item("Eliminar", "user-trash-symbolic", &["destructive-action"]);
        // Agrupado con separadores — pedido real: "usa separadores para
        // ordenar mejor eso". Abrir | Cortar/Copiar/Renombrar | el resto
        // de acciones secundarias | Propiedades | Eliminar (aparte, es
        // destructiva).
        menu_box.append(&open_btn);
        menu_box.append(&open_with_btn);
        menu_box.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        menu_box.append(&cut_btn);
        menu_box.append(&copy_btn);
        menu_box.append(&rename_btn);
        menu_box.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        for b in [&note_btn, &bookmark_btn, &template_btn, &shortcut_btn, &extract_btn, &share_btn] {
            menu_box.append(b);
        }
        menu_box.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        menu_box.append(&props_btn);
        menu_box.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        menu_box.append(&delete_btn);

        // "Compartir" ya no son tres ítems sueltos — un solo botón que al
        // pasar el mouse por encima abre un submenú de verdad al costado
        // (pedido real: "pon todas las opciones de compartir dentro de
        // uno solo llamado 'compartir' y que poner el mouse encima saque
        // una pestaña extra"). Popover anidado dentro de context_popover
        // — mismo patrón que cualquier menú con submenús.
        let share_submenu = gtk::Popover::new();
        share_submenu.set_parent(&share_btn);
        share_submenu.set_position(gtk::PositionType::Right);
        let share_box = gtk::Box::new(gtk::Orientation::Vertical, 2);
        share_box.set_margin_all(4);
        let share_mail_btn = mk_item("Compartir por correo", "mail-send-symbolic", &[]);
        let share_bt_btn = mk_item("Compartir por Bluetooth", "bluetooth-symbolic", &[]);
        let share_kde_btn = mk_item("Compartir con KDE Connect…", "smartphone-symbolic", &[]);
        for b in [&share_mail_btn, &share_bt_btn, &share_kde_btn] {
            share_box.append(b);
        }
        share_submenu.set_child(Some(&share_box));
        {
            let hover = gtk::EventControllerMotion::new();
            let submenu = share_submenu.clone();
            hover.connect_enter(move |_, _, _| submenu.popup());
            share_btn.add_controller(hover);
        }

        // Cada botón: cerrar el popover y mandar el mensaje que le toca —
        // se repite el mismo par de líneas a propósito (clonar popover+
        // sender por botón), es más claro que armar un helper genérico acá.
        for (btn, msg) in [
            (&open_btn, AppMsg::ContextOpen),
            (&open_with_btn, AppMsg::ContextOpenWith),
            (&copy_btn, AppMsg::ContextCopy),
            (&cut_btn, AppMsg::ContextCut),
            (&rename_btn, AppMsg::ContextRename),
            (&note_btn, AppMsg::ContextNote),
            (&bookmark_btn, AppMsg::ContextAddBookmark),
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
        // Los tres de "Compartir" viven en share_submenu, no directo en
        // context_popover — cerrar SOLO el de afuera (el bucle de arriba)
        // dejaba el submenú abierto, flotando solo, al elegir una opción.
        for btn in [&share_mail_btn, &share_bt_btn, &share_kde_btn] {
            let submenu = share_submenu.clone();
            btn.connect_clicked(move |_| submenu.popdown());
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
                // Clic derecho también selecciona — pedido real: "que los
                // archivos se seleccionen con clic izquierdo O derecho".
                // Si el ítem ya era parte de la selección actual, se deja
                // la selección como estaba (clic derecho sobre una
                // multi-selección para operar sobre todas a la vez, mismo
                // criterio que cualquier explorador de archivos).
                match self.view_mode {
                    ViewMode::List => {
                        let already = self.list_widget.row_at_index(idx).map(|r| r.is_selected()).unwrap_or(false);
                        if !already {
                            self.list_widget.unselect_all();
                            if let Some(row) = self.list_widget.row_at_index(idx) {
                                self.list_widget.select_row(Some(&row));
                            }
                        }
                    }
                    ViewMode::Grid => {
                        let already = self.grid_widget.child_at_index(idx).map(|c| c.is_selected()).unwrap_or(false);
                        if !already {
                            self.grid_widget.unselect_all();
                            if let Some(child) = self.grid_widget.child_at_index(idx) {
                                self.grid_widget.select_child(&child);
                            }
                        }
                    }
                }
                self.fill_secondary_menu(idx, &sender);
                self.reparent_popover_to_active_view(&self.context_popover.clone());
                let rect = gtk::gdk::Rectangle::new(x as i32, y as i32, 1, 1);
                self.context_popover.set_pointing_to(Some(&rect));
                self.context_popover.popup();
            }
            AppMsg::OpenSecondary(path) => {
                let _ = fs_ops::open_path(path);
            }
            AppMsg::BackgroundMenuAt(x, y) => {
                // Reparentado contra lo que esté REALMENTE visible ahora
                // (lista o grilla) antes de posicionar — pedido real: "el
                // menú de fondo aparece abajo del todo de la ventana, no
                // en la posición del mouse". Antes quedaba siempre pegado
                // a entry_list, que en vista de grilla está oculto (sin
                // asignación de tamaño válida) — de ahí la posición
                // rota. x,y ya vienen traducidos al sistema del widget
                // que corresponda (ver los GestureClick del view!).
                self.reparent_popover_to_active_view(&self.background_popover.clone());
                let rect = gtk::gdk::Rectangle::new(x as i32, y as i32, 1, 1);
                self.background_popover.set_pointing_to(Some(&rect));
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
                    self.start_rename(entry);
                }
            }
            AppMsg::RenameSelected => {
                if let Some(entry) = self.selected_entries().into_iter().next() {
                    self.start_rename(entry);
                }
            }
            AppMsg::PerformRenamePopover(new_name) => {
                self.rename_popover.popdown();
                let Some(path) = self.renaming_path.take() else { return };
                if new_name.trim().is_empty() {
                    return;
                }
                // Pedido real: "pida confirmación al cambiarle la
                // extensión al archivo" — comparado sin mayúsculas/
                // minúsculas (".JPG" -> ".jpg" no es un cambio de
                // verdad), y solo para archivos (ver renaming_is_dir).
                let old_ext = std::path::Path::new(&path).extension().map(|e| e.to_string_lossy().to_lowercase());
                let new_ext = std::path::Path::new(&new_name).extension().map(|e| e.to_string_lossy().to_lowercase());
                if !self.renaming_is_dir && old_ext != new_ext {
                    let s = sender.clone();
                    let path2 = path.clone();
                    let new_name2 = new_name.clone();
                    let old_name = std::path::Path::new(&path).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                    dialogs::confirm(
                        &self.window,
                        "Cambiar extensión",
                        &format!("¿Cambiar la extensión de '{old_name}' a '{new_name}'? El archivo puede dejar de abrirse con el programa que lo abre ahora."),
                        "Cambiar de todas formas",
                        true,
                        move || s.input(AppMsg::ConfirmedRename(path2.clone(), new_name2.clone())),
                    );
                } else {
                    if let Err(e) = fs_ops::rename_path(path, new_name) {
                        self.error = Some(format!("No se pudo renombrar: {e}"));
                    }
                    let cur = self.current_path.clone();
                    self.load(&cur, &sender);
                }
            }
            AppMsg::ConfirmedRename(path, new_name) => {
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
                // Pedido real: "al crear una carpeta... todavía sale una
                // caja externa en vez de modificar el nombre ahí mismo" —
                // ya no se pregunta el nombre antes: se crea de una con
                // un nombre único ("Carpeta nueva", "Carpeta nueva 2"...)
                // y se entra en el renombrado in-line de siempre apenas
                // termine de cargar (ver pending_rename_after_load).
                let parent = self.current_path.clone();
                let name = fs_ops::unique_create_name(&parent, "Carpeta nueva");
                match fs_ops::create_dir(parent.clone(), name) {
                    Ok(path) => self.pending_rename_after_load = Some(path),
                    Err(e) => self.error = Some(format!("No se pudo crear la carpeta: {e}")),
                }
                self.load(&parent, &sender);
            }
            AppMsg::NewFile => {
                // Mismo criterio que Nueva carpeta.
                let parent = self.current_path.clone();
                let name = fs_ops::unique_create_name(&parent, "Archivo nuevo.txt");
                match fs_ops::create_file(parent.clone(), name) {
                    Ok(path) => self.pending_rename_after_load = Some(path),
                    Err(e) => self.error = Some(format!("No se pudo crear el archivo: {e}")),
                }
                self.load(&parent, &sender);
            }
            AppMsg::NewFromTemplate => {
                self.show_template_picker(&sender);
            }
            AppMsg::PerformNewFromTemplate(template_path, name) => {
                let parent = self.current_path.clone();
                let unique_name = fs_ops::unique_create_name(&parent, &name);
                match fs_ops::new_from_template(template_path, parent.clone(), unique_name) {
                    Ok(path) => self.pending_rename_after_load = Some(path),
                    Err(e) => self.error = Some(format!("No se pudo crear desde la plantilla: {e}")),
                }
                self.load(&parent, &sender);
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
            AppMsg::SetViewMode(mode) => {
                self.view_mode = mode;
                // Tamaño de ícono a un valor prolijo de cada modo —
                // sin esto, cambiar acá después de haber hecho zoom con
                // Ctrl+rueda (ver AppMsg::ZoomStep) dejaba un tamaño raro
                // a medio camino entre lista y grilla.
                self.icon_size = if mode == ViewMode::List { 20 } else { 48 };
                // Sin releer la carpeta — self.groups ya tiene todo,
                // populate_active_factory arma la vista que corresponda
                // sola a partir de ahí.
                self.populate_active_factory();
            }
            AppMsg::SetSort(field) => {
                if self.sort_field == field {
                    self.sort_ascending = !self.sort_ascending;
                } else {
                    self.sort_field = field;
                    self.sort_ascending = true;
                }
                self.sort_groups();
                self.populate_active_factory();
            }
            AppMsg::ResizeColumnEnd => {
                // El ancho en sí ya se actualizó en vivo (Rc<Cell<...>>
                // compartido, ver connect_resize en init()) — acá solo
                // hace falta reconstruir las filas para que tomen el
                // ancho final. Reconstruir en cada pixel de arrastre
                // (drag-update) sería carísimo en una carpeta grande, por
                // eso se pospone hasta soltar el botón.
                self.populate_active_factory();
            }
            AppMsg::Noop => {}
            AppMsg::DeselectAll => {
                // Los dos a la vez y sin mirar view_mode — barato, y así
                // no queda selección "fantasma" en la vista oculta si el
                // usuario cambia de lista a grilla (o viceversa) sin
                // deseleccionar antes.
                self.list_widget.unselect_all();
                self.grid_widget.unselect_all();
            }
            AppMsg::SelectRowRange(lo, hi) => {
                self.list_widget.unselect_all();
                for i in lo..=hi {
                    if let Some(row) = self.list_widget.row_at_index(i) {
                        self.list_widget.select_row(Some(&row));
                    }
                }
            }
            AppMsg::ZoomStep(delta) => {
                // Paso fijo por "muesca" de rueda — pedido real: Ctrl+
                // rueda agranda/achica los íconos, y cruzar el umbral
                // mínimo/máximo entra o sale del modo lista sola, de
                // forma continua (mismo self.icon_size maneja las dos
                // vistas, populate_active_factory arma la que
                // corresponda). Reconstruye la factory entera en cada
                // paso — barato para carpetas de tamaño normal, se
                // podría volver un mensaje en vivo por fila si algún día
                // hace falta más fluidez en carpetas enormes.
                const STEP: i32 = 6;
                const THRESHOLD: i32 = 34; // <= esto es lista, > esto es grilla
                let step = if delta > 0.0 { STEP } else { -STEP };
                let new_size = (self.icon_size + step).clamp(16, 128);
                if new_size != self.icon_size {
                    self.icon_size = new_size;
                    self.view_mode = if self.icon_size <= THRESHOLD { ViewMode::List } else { ViewMode::Grid };
                    self.populate_active_factory();
                }
            }
            AppMsg::ToggleSplitView => {
                self.split_view = !self.split_view;
                // Que el panel de split arranque en la MISMA carpeta que
                // el principal, no siempre en Inicio (pedido real) — solo
                // al prenderlo, no cada vez que se apaga/prende de nuevo
                // sin querer perder por dónde había navegado el usuario ahí.
                if self.split_view {
                    self.split_pane.emit(split_pane::SplitPaneMsg::Navigate(self.current_path.clone()));
                    // Arranca partido justo a la mitad — pedido real:
                    // "debería ocupar la mitad exacto" (antes quedaba
                    // clavado en la posición mínima que GTK le calculaba
                    // solo, bien chica). width() ya es el ancho total del
                    // Paned, tenga o no end_child todavía en este momento.
                    let total = self.content_paned.width();
                    if total > 0 {
                        self.content_paned.set_position(total / 2);
                    }
                }
            }
            AppMsg::DirLoadBatch(gen, batch) => {
                self.handle_dir_load_batch(gen, batch);
            }
            AppMsg::DirLoadDone(gen, path, result) => {
                self.handle_dir_load_done(gen, path, result, &sender);
            }
            AppMsg::DroppedFromSplit(path) => {
                let dest = self.current_path.clone();
                let paths: Vec<String> = path.split('\n').map(str::to_string).collect();
                if fs_ops::move_paths(paths, dest).is_ok() {
                    let cur = self.current_path.clone();
                    self.load(&cur, &sender);
                }
            }
            AppMsg::DroppedOnTab(idx, dragged) => {
                // Resuelve la carpeta ACTUAL de esa pestaña recién ACÁ
                // (no en el closure de rebuild_tab_bar) — ver el
                // comentario grande ahí, esto es lo que evita usar una
                // ruta vieja si esa pestaña navegó a otro lado desde que
                // se armó el botón.
                let dest = if idx == self.active_tab { self.current_path.clone() } else { self.tabs.get(idx).map(|t| t.path.clone()).unwrap_or_default() };
                if dest.is_empty() {
                    return;
                }
                let paths: Vec<String> = dragged.split('\n').map(str::to_string).collect();
                if paths.iter().any(|p| p == &dest) {
                    return; // soltar en la pestaña que ya tiene ESTA carpeta — no-op
                }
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
                    self.clipboard = Some((ClipMode::Cut, paths.clone()));
                    // Pedido real: "no está implementado lo de al darle
                    // cortar a un archivo, este se pone gris para
                    // indicar eso" — repuebla ya mismo para que el
                    // atenuado se note al toque, no recién en la
                    // siguiente carga de la carpeta.
                    self.populate_active_factory();
                    self.reselect_by_paths(&paths);
                }
            }
            AppMsg::ContextCopy => {
                if let Some(entry) = self.context_entry() {
                    self.clipboard = Some((ClipMode::Copy, vec![entry.path]));
                }
            }
            AppMsg::ContextCut => {
                if let Some(entry) = self.context_entry() {
                    let path = entry.path.clone();
                    self.clipboard = Some((ClipMode::Cut, vec![path.clone()]));
                    self.populate_active_factory();
                    self.reselect_by_paths(&[path]);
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
            AppMsg::OpenDevUpdater => {
                preferences::show_dev_updater(&self.window);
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
        if !group.secondary.is_empty() {
            self.secondary_menu_host.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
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
        // Antes solo miraba list_widget — Eliminar/Renombrar/Copiar/Cortar
        // por atajo de teclado no encontraban nada seleccionado estando en
        // vista de GRILLA (bug real, encontrado de paso arreglando el
        // reselect de más abajo).
        match self.view_mode {
            ViewMode::List => self.list_widget.selected_rows().into_iter().filter_map(|row| self.groups.get(row.index() as usize).map(|g| g.primary.clone())).collect(),
            ViewMode::Grid => self.grid_widget.selected_children().into_iter().filter_map(|child| self.groups.get(child.index() as usize).map(|g| g.primary.clone())).collect(),
        }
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
    fn reselect_by_paths(&mut self, paths: &[String]) {
        self.list_widget.unselect_all();
        self.grid_widget.unselect_all();
        for (i, group) in self.groups.iter().enumerate() {
            if !paths.iter().any(|p| p == &group.primary.path) {
                continue;
            }
            match self.view_mode {
                ViewMode::List => {
                    if let Some(row) = self.list_widget.row_at_index(i as i32) {
                        self.list_widget.select_row(Some(&row));
                    }
                }
                ViewMode::Grid => {
                    if let Some(child) = self.grid_widget.child_at_index(i as i32) {
                        self.grid_widget.select_child(&child);
                    }
                }
            }
        }
    }

    /// In-line, sobre la fila/ítem de verdad — pedido real: "el renombrar
    /// no debe abrirse como una caja nueva, sino dentro del mismo nombre
    /// que ahí está". Reusa rename_popover (armado una vez en init())
    /// reposicionándolo contra la fila que corresponda, mismo criterio
    /// que context_popover.
    fn start_rename(&mut self, entry: EntryMeta) {
        self.renaming_path = Some(entry.path.clone());
        self.renaming_is_dir = entry.is_dir;
        self.rename_entry.set_text(&entry.name);
        match entry.name.rfind('.').filter(|&dot| dot > 0) {
            Some(dot) => self.rename_entry.select_region(0, dot as i32),
            None => self.rename_entry.select_region(0, -1),
        }

        self.reparent_popover_to_active_view(&self.rename_popover.clone());
        let idx = self.groups.iter().position(|g| g.primary.path == entry.path);
        let rect = idx.and_then(|i| match self.view_mode {
            // Apuntado a la FILA ENTERA (ícono+fecha+tipo+tamaño y todo)
            // hacía que el popover apareciera centrado en medio de toda
            // esa franja ancha, lejos del nombre de verdad — bug real
            // reportado: "esta otra vez el sistema viejo... haz que sea
            // en el mismo texto". Acá se recorta el rectángulo a
            // exactamente donde cae el nombre: mismo cálculo que ya usa
            // la cabecera de columnas para alinearse con esta misma fila
            // (margen propio de la fila + ícono + separador, restando lo
            // que ocupan fecha/tipo/tamaño del otro lado).
            ViewMode::List => self.list_widget.row_at_index(i as i32).map(|row| {
                let (x, y) = row.translate_coordinates(&self.list_widget, 0.0, 0.0).unwrap_or((0.0, 0.0));
                let (cw0, cw1, cw2) = self.column_widths.get();
                let leading = 8 + self.icon_size + 10; // margen propio de la fila + ícono + spacer
                let trailing = 6 + cw0 + 6 + cw1 + 6 + cw2; // 3 spacers + Modificado/Tipo/Tamaño
                let name_w = (row.allocated_width() - leading - trailing).max(80);
                gtk::gdk::Rectangle::new(x as i32 + leading, y as i32, name_w, row.allocated_height())
            }),
            ViewMode::Grid => self.grid_widget.child_at_index(i as i32).map(|child| {
                let (x, y) = child.translate_coordinates(&self.grid_widget, 0.0, 0.0).unwrap_or((0.0, 0.0));
                gtk::gdk::Rectangle::new(x as i32, y as i32, child.allocated_width(), child.allocated_height())
            }),
        });
        self.rename_popover.set_pointing_to(rect.as_ref());
        self.rename_popover.popup();
        self.rename_entry.grab_focus();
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
        self.reparent_popover_to_active_view(&self.open_with_popover.clone());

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
        self.reparent_popover_to_active_view(&self.open_with_popover.clone());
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
    fn load(&mut self, path: &str, sender: &ComponentSender<Self>) {
        self.mode = Mode::Folder;
        self.load_gen += 1;
        let gen = self.load_gen;
        self.loading = true;
        self.current_path = path.to_string();
        self.error = None;
        self.rebuild_tab_bar(sender);

        let path_owned = path.to_string();
        let search_query = self.search_query.clone();
        let s = sender.clone();
        std::thread::spawn(move || {
            if search_query.trim().is_empty() {
                let batch_sender = s.clone();
                let result = fs_ops::list_dir_progressive(path_owned.clone(), |batch| {
                    batch_sender.input(AppMsg::DirLoadBatch(gen, batch));
                });
                s.input(AppMsg::DirLoadDone(gen, path_owned, result));
            } else {
                match fs_ops::search_dir(path_owned.clone(), search_query, true, false) {
                    Ok(list) => {
                        s.input(AppMsg::DirLoadBatch(gen, list));
                        s.input(AppMsg::DirLoadDone(gen, path_owned, Ok(())));
                    }
                    Err(e) => s.input(AppMsg::DirLoadDone(gen, path_owned, Err(e))),
                }
            }
        });
    }

    /// Filtro común (ocultos + ruido de vista simple) — compartido entre
    /// cada tanda progresiva y la que ya viene de search_dir.
    fn filter_entries(&self, list: Vec<EntryMeta>) -> Vec<EntryMeta> {
        let show_hidden = self.show_hidden;
        let simple_mode = self.simple_mode;
        list.into_iter()
            .filter(|entry| {
                if !(show_hidden || (!entry.dotfile_hidden && !entry.app_hidden)) {
                    return false;
                }
                // Vista simple: resto de descargas a medio bajar, en
                // CUALQUIER carpeta (mismo criterio que la versión web) —
                // no solo en Descargas.
                if simple_mode {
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
    fn handle_dir_load_batch(&mut self, gen: u64, batch: Vec<EntryMeta>) {
        if gen != self.load_gen {
            return; // tanda vieja — se navegó a otro lado mientras tanto
        }
        let first_batch = self.load_gen_cleared != gen;
        if first_batch {
            // Primera tanda de esta carga: recién ACÁ se descarta el
            // listado de la carpeta anterior (no antes, para no parpadear
            // a vacío en una recarga rápida — ver el comentario en load()).
            self.groups.clear();
            self.load_gen_cleared = gen;
        }
        for entry in self.filter_entries(batch) {
            self.groups.push(explorador_core::relations::FileGroup {
                primary: entry,
                secondary: Vec::new(),
                rule_id: None,
                cascade_delete: false,
                cascade_move: false,
            });
        }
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
        const RENDER_THROTTLE: std::time::Duration = std::time::Duration::from_millis(120);
        if first_batch || self.last_batch_render.elapsed() >= RENDER_THROTTLE {
            self.sort_groups();
            self.populate_active_factory();
            self.last_batch_render = std::time::Instant::now();
        }
    }

    fn handle_dir_load_done(&mut self, gen: u64, path: String, result: Result<(), String>, sender: &ComponentSender<Self>) {
        if gen != self.load_gen {
            return; // resultado viejo — se navegó a otro lado mientras tanto
        }
        self.loading = false;
        match result {
            Ok(()) => {
                // Recién acá, con la lista COMPLETA ya acumulada por las
                // tandas, se calcula el agrupamiento de relaciones de
                // verdad (blend+backups, texturas PBR...) — durante la
                // carga progresiva cada archivo se mostró suelto. Los
                // "fantasmas" que agrupe esto quedan colgados en
                // self.groups (accesibles desde "Abrir también") en vez
                // de ocupar su propia fila.
                let rules = explorador_core::relations::list_relation_rules();
                let flat: Vec<EntryMeta> = self.groups.iter().map(|g| g.primary.clone()).collect();
                self.groups = explorador_core::relations::compute_groups(&flat, &rules);
                self.sort_groups();
                self.populate_active_factory();
                // Repoblar la factory le deja a GTK una selección
                // espontánea en la primera fila (mismo motivo que el
                // Ctrl+X de la vuelta pasada) — CUALQUIER recarga normal
                // de carpeta pasa por acá (Pegar, Eliminar, crear
                // archivo/carpeta...), así que se limpia acá una sola
                // vez para todos esos casos en vez de en cada mensaje
                // por separado. Pedido real: "al pegar un archivo
                // también se selecciona el primer archivo".
                self.list_widget.unselect_all();
                self.grid_widget.unselect_all();

                // Recién ahora, con self.groups ya poblado de verdad, se
                // puede entrar en el renombrado in-line de lo que se
                // acaba de crear (Nueva carpeta/Nuevo archivo/plantilla —
                // ver esos mensajes). Antes de esto, la fila todavía no
                // existía como para apuntarle el popover.
                if let Some(new_path) = self.pending_rename_after_load.take() {
                    if let Some(entry) = self.groups.iter().find(|g| g.primary.path == new_path).map(|g| g.primary.clone()) {
                        self.start_rename(entry);
                    }
                }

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
    /// alterne a esa vista (ver SetViewMode). Reduce a la mitad el
    /// trabajo de construir widgets de verdad en carpetas grandes: antes
    /// se armaban las DOS listas siempre, se viera una sola a la vez.
    /// ¿Está `path` marcado para "Cortar" ahora mismo? (Copiar no atenúa
    /// nada — el archivo original sigue intacto ahí, solo Cortar lo dejaría
    /// en otro lado.) Pedido real: "al darle cortar a un archivo, este se
    /// pone gris para indicar eso" — mismo criterio que Windows/Nautilus.
    fn is_cut_path(&self, path: &str) -> bool {
        matches!(&self.clipboard, Some((ClipMode::Cut, paths)) if paths.iter().any(|p| p == path))
    }

    fn populate_active_factory(&mut self) {
        // Calculado ANTES de pedir guard() — self.entries.guard() pide
        // prestado self.entries en modo mutable, y is_cut_path(&self)
        // necesita todo &self (no es un campo disjunto) para el
        // borrow-checker, así que no se pueden mezclar dentro del loop.
        let icon_size = self.icon_size;
        let column_widths = self.column_widths.clone();
        let is_cut = |path: &str| self.is_cut_path(path);
        let cuts: Vec<bool> = self.groups.iter().map(|g| is_cut(&g.primary.path)).collect();
        match self.view_mode {
            ViewMode::List => {
                let mut guard = self.entries.guard();
                guard.clear();
                for (group, cut) in self.groups.iter().zip(cuts.iter()) {
                    guard.push_back(entry_row::EntryInit {
                        cut: *cut,
                        entry: group.primary.clone(),
                        secondary_count: group.secondary.len(),
                        column_widths: column_widths.clone(),
                        icon_size,
                    });
                }
                self.grid_entries.guard().clear();
            }
            ViewMode::Grid => {
                let mut grid_guard = self.grid_entries.guard();
                grid_guard.clear();
                for (group, cut) in self.groups.iter().zip(cuts.iter()) {
                    grid_guard.push_back(entry_row::EntryInit {
                        cut: *cut,
                        entry: group.primary.clone(),
                        secondary_count: group.secondary.len(),
                        column_widths: column_widths.clone(),
                        icon_size,
                    });
                }
                self.entries.guard().clear();
            }
        }
    }

    /// Reordena self.groups según sort_field/sort_ascending — carpetas
    /// siempre primero (como el explorador de Windows), el campo elegido
    /// decide el orden DENTRO de cada uno de esos dos grupos.
    fn sort_groups(&mut self) {
        let field = self.sort_field;
        let ascending = self.sort_ascending;
        self.groups.sort_by(|a, b| {
            let dir_order = b.primary.is_dir.cmp(&a.primary.is_dir);
            if dir_order != std::cmp::Ordering::Equal {
                return dir_order;
            }
            let ord = match field {
                SortField::Name => a.primary.name.to_lowercase().cmp(&b.primary.name.to_lowercase()),
                SortField::Modified => a.primary.modified.cmp(&b.primary.modified),
                SortField::Kind => entry_row::kind_label(&a.primary).cmp(&entry_row::kind_label(&b.primary)),
                SortField::Size => a.primary.size.cmp(&b.primary.size),
            };
            if ascending { ord } else { ord.reverse() }
        });
    }

    /// Reparenta un popover de clic derecho (contextual o de fondo)
    /// contra el widget que esté REALMENTE visible ahora — sin esto,
    /// abrir cualquiera de los dos desde la vista de grilla lo dejaba
    /// pegado a entry_list (oculto en ese momento, sin asignación de
    /// tamaño válida), lo que rompía por completo dónde terminaba
    /// apareciendo. Reparentar de nuevo aunque ya esté en el widget
    /// correcto es barato — no vale la pena chequear antes.
    fn reparent_popover_to_active_view(&self, popover: &gtk::Popover) {
        popover.unparent();
        match self.view_mode {
            ViewMode::List => popover.set_parent(&self.list_widget),
            ViewMode::Grid => popover.set_parent(&self.grid_widget),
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
        let home = explorador_core::user_dirs::get_user_dirs().home;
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
        let existing: Vec<gtk::Widget> = {
            let mut v = Vec::new();
            let mut child = self.tab_bar_host.first_child();
            while let Some(c) = child {
                child = c.next_sibling();
                v.push(c);
            }
            v
        };
        if existing.len() == self.tabs.len() {
            for (i, pill) in existing.iter().enumerate() {
                let path = if i == self.active_tab { &self.current_path } else { &self.tabs[i].path };
                let label_text = if path == &home {
                    "Inicio".to_string()
                } else {
                    std::path::Path::new(path).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| path.clone())
                };
                if let Some(select_lbl) = pill.first_child().and_then(|w| w.downcast::<gtk::Label>().ok()) {
                    select_lbl.set_label(&label_text);
                }
                if i == self.active_tab {
                    pill.add_css_class("active-tab");
                } else {
                    pill.remove_css_class("active-tab");
                }
            }
            return;
        }
        while let Some(c) = self.tab_bar_host.first_child() {
            self.tab_bar_host.remove(&c);
        }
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
            select_lbl.set_margin_start(10);
            select_lbl.set_margin_end(10);
            select_lbl.set_margin_top(4);
            select_lbl.set_margin_bottom(4);
            btn.append(&select_lbl);

            let click = gtk::GestureClick::new();
            click.set_button(1);
            let s = sender.clone();
            click.connect_pressed(move |g, _, _, _| {
                g.set_state(gtk::EventSequenceState::Claimed);
                s.input(AppMsg::SwitchTab(i));
            });
            btn.add_controller(click);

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
            let drop = gtk::DropTarget::new(gtk::glib::types::Type::STRING, gtk::gdk::DragAction::MOVE);
            let s2 = sender.clone();
            drop.connect_drop(move |_, value, _, _| {
                let Ok(dragged) = value.get::<String>() else { return false };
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
                g.set_state(gtk::EventSequenceState::Claimed);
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

            if self.tabs.len() > 1 {
                let close_btn = gtk::Button::from_icon_name("window-close-symbolic");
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
