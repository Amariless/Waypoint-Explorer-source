#![allow(deprecated)]
// Los cierres de GTK con estado compartido (Rc<RefCell<Option<Rc<dyn Fn()>>>>) son idiomaticos en toda la
// interfaz: darles un alias a cada uno no los vuelve mas claros.
#![allow(clippy::type_complexity)]
// Ventana real (no el piso de prueba anterior): barra lateral navegable a
// la izquierda + listado de archivos a la derecha, con un `Gtk::Paned` de
// verdad en el medio (arrastrable, a diferencia del ancho fijo que tiene
// hoy la barra lateral de la versión web — ver la conversación sobre la
// migración). Papelera todavía no tiene vista propia: por ahora muestra un
// aviso en vez de inventar contenido.
mod a11y;
mod band;
mod helpers;
mod css;
mod model_load;
mod model_ops;
mod model_status;
mod model_tabs;
mod app_icon;
mod commandbar;
mod context_menu;
mod dbus_filemanager;
mod dnd;
mod dialogs;
mod entry_row;
mod fields;
mod gate;
mod gitmarks;
mod icon_chooser;
mod icon_choice;
mod fonts;
mod symbolic_fallback;
mod appimage_menu;
mod format;
mod grouping;
mod heightcap;
mod i18n;
mod icon_theme_dialog;
mod info_panel;
mod kwin;
mod installed_apps;
mod pathbar;
#[cfg(feature = "perfil")]
mod perfil;
mod news;
mod palette;
mod popmenu;
mod taskbar;
mod preferences;
mod preferences_window;
mod preview_dialog;
mod properties;
mod rich_view;
mod rules_dialog;
mod screenfit;
mod shortcuts;
mod sidebar;
mod smallthumbs;
mod split_pane;
mod syscolors;
mod sysclip;
mod trash_row;
mod tree_panel;
mod uiscale;
mod update_notice;
mod welcome;
mod updater;
mod utility_dialogs;
mod vlist;

use band::Band;
use helpers::*;
use css::full_css;
use entry_row::ColumnWidths;
use split_pane::SplitPaneModel;
use waypoint_core::fs_ops::{self, EntryMeta, TrashEntry};
use gtk::prelude::*;
use relm4::factory::FactoryVecDeque;
use relm4::prelude::*;
use sidebar::{SidebarModel, SidebarOutput};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use trash_row::{TrashRow, TrashRowOutput};

// Restos de descargas a medio bajar — vista simple los esconde en
// CUALQUIER carpeta, no solo en Descargas (mismo criterio que la
// versión web). pub(crate): split_pane.rs aplica el mismo filtro (el
// panel dividido comparte la vista simple).
pub(crate) const NOISE_EXTENSIONS: &[&str] = &["part", "crdownload", "download"];
// Espacio real (no CSS) entre celdas de la grilla — pedido real: "pon
// algo de espacio vacío entre archivos... permite crear el espacio de
// selección en esos espacios también". El tick callback que recalcula
// columnas (ver "model.grid_widget = ...") tiene que conocer este mismo
// número para no pasarse de columnas.
/// Margen lateral izquierdo+derecho del FlowBox de la grilla (el mismo
/// valor va en set_margin_start/set_margin_end del view!) — el cálculo de
/// columnas del callback de resize lo descuenta de `flow.width()`.
const GRID_MARGIN_SIDES: i32 = 24;
// Umbral compartido entre handle_dir_load_batch (deja de repoblar en
// cada tanda arriba de esto) y handle_dir_load_done (suaviza con
// opacidad la repoblación FINAL arriba de esto) — ver los comentarios
// grandes en cada uno.
const PROGRESSIVE_RENDER_LIMIT: usize = 300;



/// Abre `submenu` al pasar el mouse por `trigger` y quedarse un ratito
/// (no al instante) — pedido real: "los desplegables que requieren poner
/// el mouse encima son demasiado sensibles, deberían de esperar a que el
/// mouse esté por encima de ellos por un momento antes de abrirse solos".
/// Un generación (hover_gen) evita que un temporizador VIEJO (de un paso
/// del mouse anterior que ya se fue) abra el submenú de todos modos —
/// connect_leave lo invalida apenas el mouse se va, sea cual sea el
/// motivo (se fue del todo, entró al submenú, lo que sea).
/// Una columna de datos de la vista de lista (Modificado/Tipo/Tamaño) —
/// promovido a nivel de módulo (antes vivía adentro de `init()`) para
/// poder guardar `Rc<Vec<ColumnHandle>>` como campo de AppModel
/// (`column_handles`) y así reusarlo tanto para el resize en vivo (ya
/// existía) como para esconder/mostrar la columna entera (pedido real:
/// "no se pueden ocultar columnas en vista de lista").
struct ColumnHandle {
    widget: gtk::Box,
    header_btn: gtk::Button,
    // Clase CSS que marca el Label de esta columna en CADA fila (ver
    // entry_row.rs: row-col-date/row-col-kind/row-col-size) — hace falta
    // para actualizarlas TODAS directo, sin pasar por relm4/mensajes (ver
    // el comentario grande en connect_drag_update, mismo motivo).
    get: fn((i32, i32, i32)) -> i32,
    set: fn(&mut (i32, i32, i32), i32),
    min: i32,
    max: i32,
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

/// Pedido real (revisión a fondo): "no hay ningún mecanismo de undo" —
/// Ctrl+Z de UN SOLO nivel (deshace la última acción, no hay historial
/// ni rehacer) sobre las acciones más comunes y de verdad reversibles:
/// renombrar (una o en lote), mover (Cortar+Pegar, con ConflictMode::
/// AutoRename — Overwrite mandó algo a la papelera de por medio, no se
/// puede revertir limpio con este diseño así que esas no se graban),
/// eliminar (restaura de la papelera) y crear (manda lo creado a la
/// papelera). A propósito AFUERA de este alcance: Copiar (no hay nada
/// que "deshacer" de verdad salvo borrar la copia, no tan claramente
/// esperado), arrastrar y soltar, cualquier operación adentro de un
/// comprimido, y el panel de pantalla dividida (tiene sus propias
/// operaciones, con su propio historial de deshacer si algún día hace
/// falta). ACTUALIZADO: es una pila (hasta MAX_UNDO acciones, Ctrl+Z deshace
/// la última primero) y también cubre Copiar (las copias van a la papelera)
/// y arrastrar y soltar sobre el panel o una pestaña. Todavía sin rehacer.
#[derive(Clone, Debug)]
enum UndoAction {
    Rename { old_path: String, new_path: String },
    BatchRename(Vec<(String, String)>),
    // (ruta original, a dónde terminó moviéndose) — el destino real
    // puede diferir del ingenuo "carpeta + mismo nombre" si hubo que
    // auto-renombrar por un choque, por eso hace falta que move_paths
    // devuelva esto en vez de reconstruirlo a mano acá.
    Move(Vec<(String, String)>),
    // (nombre, carpeta padre ORIGINAL) de cada ítem — alcanza para
    // pedirle a restore_trash_item que lo traiga de vuelta.
    Delete(Vec<(String, String)>),
    Create { path: String },
    // Copias creadas (se mandan a la papelera al deshacer).
    Copy(Vec<String>),
    /// «Nueva carpeta con lo seleccionado»: la carpeta y (de dónde, a dónde) de cada cosa.
    Gather { dir: String, pairs: Vec<(String, String)> },
    /// La inversa: volver a crear la carpeta y meter esto.
    Regather { dir: String, sources: Vec<String> },
    /// Pegar reemplazando: deshacer lo pegado y devolver de la papelera lo reemplazado (sus fichas).
    Replace { made: Box<UndoAction>, replaced: Vec<String> },
    /// Lo que queda tras deshacer algo que no se puede rehacer.
    Nothing,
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
    current_path: String,
    error: Option<String>,
    // Aviso positivo/neutral de corta duración ("Extraído con éxito" y
    // similares) — pedido real: "no hay nada de feedback de que un
    // archivo comprimido se ha extraído con éxito". A diferencia de
    // `error` (se queda hasta que el usuario lo cierra a mano), esto se
    // borra solo después de unos segundos — notice_gen evita que un
    // temporizador VIEJO borre un aviso más NUEVO que ya lo reemplazó
    // (mismo patrón que hover_gen en otros lados de este archivo).
    notice: Option<String>,
    // Pedido real (revisión de comodidad): "copiar/mover/pegar no da
    // ninguna señal mientras corre en segundo plano" — a diferencia de
    // `notice` (que se auto-cierra a los 3 segundos, pensado para avisos
    // cortos de "ya terminó"), esto se queda prendido mientras la
    // operación siga corriendo de verdad — lo apaga el propio handler de
    // *Done cuando el hilo termina, nunca un timer.
    busy_label: Option<String>,
    // Mismo estado que busy_label, pero en un Rc<Cell<>> compartido con
    // el closure de connect_close_request (armado en init(), sin acceso
    // a &self) — pedido real: "cerrar la ventana a mitad de una copia la
    // mata en silencio, dejando una copia a medias". Se pisa junto con
    // busy_label en cada sitio que lo toca.
    busy_flag: Rc<Cell<bool>>,
    // Mismo motivo que busy_flag: connect_close_request (armado en
    // init(), sin acceso a &self) necesita leer "cuáles son las pestañas
    // abiertas ahora mismo" para guardarlas al cerrar — pedido real: "las
    // pestañas abiertas no se restauran entre sesiones". Se actualiza al
    // final de load() (que ya corre en CADA navegación), no hace falta
    // tocarlo en cada handler que muta self.tabs por separado.
    open_tabs_snapshot: Rc<RefCell<(Vec<String>, usize)>>,
    notice_gen: std::rc::Rc<std::cell::Cell<u32>>,
    // Reflejan preferences::AppPrefs — se leen una vez al arrancar y se
    // actualizan en vivo al tocar los segmentados del popover de
    // Preferencias (ver AppMsg::SetTheme/SetWindowButtonStyle). Guardados
    // acá (no re-leídos de disco en cada render) para que el popover
    // pinte cuál opción está activa sin abrir el sidecar cada vez.
    theme_pref: String,
    winbtn_pref: String,
    // Historial de verdad (no solo sidebar): atrás/adelante como cualquier
    // explorador. `back` guarda las carpetas anteriores, `forward` las que
    // se "deshacen" al ir para atrás — navegar a algo nuevo (no por
    // atrás/adelante) vacía `forward`, como en cualquier navegador.
    back: Vec<String>,
    forward: Vec<String>,
    tabs: Vec<TabState>,
    /// Rutas de las pestañas cerradas en esta ventana (la última al final):
    /// Ctrl+Shift+T reabre la más reciente.
    closed_tabs: Vec<String>,
    active_tab: usize,
    tab_bar_host: gtk::Box,
    /// Índice de la pestaña que se está cerrando (para animar su salida).
    tab_close_hint: Cell<Option<usize>>,
    tab_indicator: gtk::Box,
    /// (x, ancho) actuales de la línea de pestaña activa; NAN = sin posicionar.
    tab_ind_pos: Rc<Cell<(f64, f64)>>,
    tab_ind_gen: Rc<Cell<u32>>,
    // Migas de pan clicables (ver rebuild_breadcrumb) — se ven por
    // default; path_entry (la barra de dirección de siempre, editable)
    // se esconde detrás y solo se muestra en modo edición.
    breadcrumb_host: gtk::Box,
    path_entry_widget: gtk::Entry,
    path_edit_mode: bool,
    // Ver el mismo criterio que path_entry_widget — guardado para poder
    // enfocarlo desde código (Ctrl+F, ver el atajo global más abajo).
    search_entry_widget: gtk::SearchEntry,
    // Menú de clic derecho: se arma UNA vez (no uno por fila) y se
    // reposiciona/rellena cada vez — `context_idx` es sobre qué fila del
    // listado actual se hizo clic derecho la última vez.
    context_popover: gtk::Popover,
    /// Menús del historial (clic derecho en Atrás / Adelante).
    back_menu: gtk::Popover,
    fwd_menu: gtk::Popover,
    context_idx: Option<i32>,
    /// Opciones del menú de clic derecho sobre archivos (se adaptan a lo clicado).
    context_menu: context_menu::ContextMenu,
    /// Destino de un «Pegar dentro» en curso (None = la carpeta actual).
    paste_dest: Option<String>,
    // Acciones de los menús de servicio de KDE (ver core/service_menus.rs) del menú de
    // fondo; se rellenan en cada clic derecho según la carpeta actual.
    bg_service_host: gtk::Box,
    // Se reconstruye cada vez ("Abrir con…" depende del mimetype de CADA
    // entrada) pero el Popover en sí es el mismo de siempre — evita ir
    // creando y desechando Popovers reales cada clic.
    open_with_popover: gtk::Popover,
    open_with_host: gtk::Box,
    // Menú de clic derecho en el FONDO (ningún archivo puntual) — Nueva
    // carpeta/archivo/plantilla, Pegar, Actualizar. Separado del de arriba
    // porque las opciones no tienen nada que ver con un ítem concreto.
    background_popover: gtk::Popover,
    context_pos: (f64, f64),
    // Última posición de clic derecho en FONDO (no en un archivo) — usada
    // para posicionar open_with_popover cuando se abre desde "Abrir
    // carpeta con…" del menú de fondo (ver BackgroundOpenWith).
    background_pos: (f64, f64),
    // Clon del mismo widget que ya tiene `entries` (GObject: clonarlo es
    // barato, es una referencia con conteo, no una copia de verdad) — así
    // `update()` puede preguntar "¿qué fila está seleccionada ahora?" para
    // Supr sin tener que ir arrastrando el índice a mano por mensajes.
    list_widget: vlist::FileList,
    // Mismo motivo que list_widget — hace falta como referencia para
    // reparentar los popovers de clic derecho (contextual y de fondo)
    // contra el widget que esté REALMENTE visible ahora (ver
    // reparent_popovers_for_view), así su posición sale bien tanto en
    // lista como en grilla.
    grid_list: vlist::FileList,
    view_mode: ViewMode,
    // En el mismo orden que `entries`/`grid_entries` — el grupo de la fila
    // `i` es `groups[i]` (mismo índice que ya usan EntryActivatedIndex/
    // ContextMenuAt). Filas SIN nada agrupado igual tienen su FileGroup
    // acá (con `secondary` vacío), no solo las agrupadas.
    groups: Vec<waypoint_core::relations::FileGroup>,
    // Lista PLANA (sin agrupar) de todo lo que llegó de la carpeta actual
    // hasta ahora, durante la carga progresiva — pedido real: "que las
    // relaciones se apliquen antes de verlo en la interfaz, especialmente
    // para los elementos que se ven en la primera vista (una canción +
    // lyrics, que las junte automáticamente antes de mostrar las 2
    // separadas)". Antes, compute_groups (relations::compute_groups) solo
    // corría UNA vez al final de toda la carga (handle_dir_load_done) —
    // durante la carga progresiva cada archivo se empujaba a self.groups
    // como su propio FileGroup suelto, así que un par que debía agruparse
    // se veía SEPARADO durante toda la carga y recién se unía al final.
    // Esta lista paralela guarda los EntryMeta crudos (no agrupados) que
    // sí acumulan bien tanda a tanda — self.groups en cambio se
    // RECALCULA de acá con compute_groups en cada repoblado (ver
    // handle_dir_load_batch), así que puede tener MENOS elementos que
    // esta lista (un grupo por cada archivo "principal", los agrupados
    // viven adentro de su `secondary`).
    load_flat_entries: Vec<EntryMeta>,
    // Tamaño recursivo real de la carpeta actual (suma TODO lo que hay
    // adentro, subcarpetas incluidas) — pedido real: "la info del peso
    // dentro de una carpeta debería contar también el peso de las
    // carpetas hijas, no solo los archivos directos". None mientras se
    // calcula en background (ver load()) — la barra de estado muestra
    // "calculando…" hasta que llega el resultado, nunca bloquea la UI
    // esperándolo (una carpeta grande puede tardar segundos en recorrerse
    // entera).
    recursive_total_size: Option<u64>,
    /// Por qué no se pudo leer la carpeta que se ve (para no decir que está vacía).
    load_failed: Option<String>,
    /// Al terminar la carga, el teclado pasa a la lista de archivos (arranque y pestañas).
    focus_view_after_load: bool,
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
    // Donde se dibuja la bienvenida (sobre el contenido, bajo la barra de título).
    welcome_host: gtk::Box,
    mode: Mode,
    trash_entries: FactoryVecDeque<TrashRow>,
    // Ventana raíz — hace falta como "padre" de los diálogos modales
    // (renombrar, nueva carpeta, propiedades, confirmar borrado).
    window: gtk::Window,
    // Barra de título real — hace falta para prender/apagar en vivo el
    // estilo "Personalizado" de los botones de ventana (ver
    // preferences::apply_window_buttons) sin cerrar y reabrir la app.
    headerbar: gtk::Box,
    show_hidden: bool,
    simple_mode: bool,
    /// Lista de apps/juegos instalados visible en Descargas sin vista
    /// simple — ver preferences::AppPrefs::show_installed_apps.
    show_installed_apps: bool,
    /// Diseño de dos filas: barra de dirección + barra de comandos debajo.
    two_rows: bool,
    command_bar: commandbar::CommandBar,
    command_bar_hidden: Vec<String>,
    sel_count: usize,
    sel_extractable: bool,
    sel_precompressed: bool,
    sel_single_dir: bool,
    /// Qué se puede hacer en lo que se está viendo (se calcula al terminar cada carga).
    here: context_menu::Place,
    background_menu: Option<context_menu::BackgroundMenu>,
    downloads_dir: Option<String>,
    installed_apps_host: gtk::Box,
    installed_apps_host_grid: gtk::Box,
    // Pedido real: "se demora un momento al abrir la carpeta de
    // descargas con la vista simple activa, haz que también carguen las
    // cosas de manera progresiva". get_simple_view() (Steam/Heroic/
    // Flatpak/apps del sistema) shellea a `flatpak list` y reparsea
    // TODOS los .desktop del sistema — nada de eso es instantáneo.
    // Contador de generación, mismo patrón que load_gen — descarta un
    // resultado que termina de escanear DESPUÉS de que el usuario ya
    // navegó a otro lado (o dejó vista simple), para no mostrar apps de
    // la carpeta vieja.
    installed_apps_gen: u64,
    /// Carpeta para la que la sección de apps está armada (o armándose); None = sin sección.
    /// Si no cambia, recargar la carpeta (un archivo nuevo, el watcher) no toca la sección.
    installed_apps_for: Option<String>,
    /// Tras borrar: fila que recibe el foco del teclado (sin quedar seleccionada).
    focus_index_after_load: Option<i32>,
    /// Lo encontrado en la última búsqueda de apps y juegos.
    installed_apps_cache: Option<waypoint_core::downloads_view::SimpleView>,
    // Ver el comentario grande en smooth_repopulate — token compartido
    // para que un repoblado NUEVO (que oculta la lista de nuevo) no se
    // pise con la revelación programada de uno VIEJO que ya quedó
    // obsoleto.
    // Portapapeles PROPIO de la app (no el del sistema) — mismo criterio
    // que la versión web: cortar/copiar archivos es un estado interno,
    // "copiar ruta" (texto) sí usa el portapapeles real del sistema.
    clipboard: Option<(ClipMode, Vec<String>)>,
    // Pila de Ctrl+Z (la última acción al final) — ver el comentario grande en UndoAction.
    undo_stack: Vec<UndoAction>,
    info_panel: Rc<info_panel::InfoPanel>,
    tree_panel: Rc<tree_panel::TreePanel>,
    tree_visible: bool,
    info_visible: bool,
    redo_stack: Vec<UndoAction>,
    // Vacío = sin buscar. Sin campo de widget guardado en el modelo (no
    // hace falta arrastrarlo a mano como `list_widget`/`context_popover` —
    // este SÍ se puede declarar 100% dentro del view!, no necesita que
    // `update()` le pregunte nada al widget en sí).
    search_query: String,
    // Debounce de la búsqueda (ver AppMsg::SearchSettled) — Rc<Cell> porque
    // hace falta leerlo desde adentro del timer de glib.
    search_gen: std::rc::Rc<std::cell::Cell<u64>>,
    // Pedido real (revisión de comodidad): "no hay autocompletado por
    // letra en la lista" — buffer de las últimas teclas escritas con el
    // foco en la lista/grilla, para saltar al primer archivo que empiece
    // así (como Dolphin/Nautilus/Finder). Se reinicia solo si pasó más
    // de TYPE_AHEAD_TIMEOUT desde la última tecla (ver AppMsg::TypeAhead)
    // — no hace falta un timer de verdad, alcanza con comparar contra la
    // hora de la tecla actual cada vez que llega una nueva.
    type_ahead_buffer: String,
    type_ahead_last: Option<std::time::Instant>,
    // Anti-doble-apertura: (momento, ruta) de la ÚLTIMA activación — si
    // llega otra de la MISMA ruta dentro de la ventana, se ignora. Es la
    // red de seguridad para clics de 3+ presiones (cada press con
    // n_press>=2 dispara el Activated de la fila) y para cualquier otro
    // camino que pudiera emitir dos activaciones seguidas del mismo
    // ítem: "abrir una imagen la abre 3 veces" / "cierro el juego y se
    // abre solo" eran dos/three lanzamientos en fila por este camino.
    last_activation: Option<(std::time::Instant, String)>,
    /// Contador de cambios de selección de la papelera — ver
    /// AppMsg::TrashSelectionChanged.
    trash_sel_gen: u64,
    /// Archivos sueltos (sin ficha) que hay en la papelera.
    trash_orphans: usize,
    /// Columnas de la papelera que entran en el ancho actual (fecha, tipo).
    trash_columns: trash_row::TrashColumns,
    // Pedido real (revisión a fondo de UX): "buscar siempre es recursivo
    // y la búsqueda por contenido ya existe en el motor pero no está
    // conectada a ningún checkbox" — antes fs_ops::search_dir se llamaba
    // siempre con recursive=true, search_content=false fijos en load().
    // Default true/false = mismo comportamiento de siempre, para no
    // sorprender a nadie que ya se acostumbró — son dos checkboxes nuevos
    // en "⋮" (ver ToggleSearchRecursive/ToggleSearchContent).
    search_recursive: bool,
    /// La carga cuyos resultados son nombres parecidos (ver AppMsg::SearchSimilar).
    similar_gen: u64,
    /// Estado de Git de la carpeta que se ve.
    git: gitmarks::Tracker,
    // Filtros de resultados de búsqueda (índices de los desplegables de la barra de filtros).
    filter_type: u32,
    filter_size: u32,
    filter_date: u32,
    search_content: bool,
    /// Buscar en todo el equipo con el índice de plocate (en vez de solo en la carpeta actual).
    search_global: bool,
    /// Opciones de la búsqueda por nombre: distinguir mayúsculas y expresión regular.
    search_case: bool,
    search_regex: bool,
    compact_grid: bool,
    /// Columna extra de la lista elegida por el usuario y si cabe en el ancho actual.
    extra_kind: String,
    extra_shown: bool,
    group_by: grouping::GroupBy,
    // Optimización: leer una carpeta (list_dir/search_dir — I/O real,
    // sniffing de mimetype, resolución de íconos por archivo) corre en un
    // hilo aparte para no trabar la ventana mientras tanto. `load_gen` es
    // el mismo truco "requestId" que ya usaba la versión web: si el
    // usuario navegó a otro lado antes de que termine una lectura vieja,
    // esa respuesta llega igual pero se descarta (compara contra el
    // generation que tenía en el momento de pedirse).
    load_gen: u64,
    // Debounce de Ctrl+rueda (ver AppMsg::ZoomStep) — bug real reportado:
    // "hacer zoom in/out con ctrl + Scroll lagea bastante". Reconstruir
    // TODA la factory (populate_active_factory) en CADA muesca de la
    // rueda era carísimo — un solo gesto de zoom dispara muchas muescas
    // seguidas en poco tiempo. Rc<Cell<...>> (no un campo simple) porque
    // hace falta leerlo desde ADENTRO de un timeout de glib, sin pedir
    // prestado el modelo entero ahí.
    zoom_gen: Rc<Cell<u64>>,
    // Debounce de los avisos del filesystem watcher (ver
    // AppMsg::ExternalChangeDetected/load()) — mismo criterio que
    // zoom_gen: un solo evento externo (una descarga terminando, por
    // ejemplo) puede disparar varios avisos seguidos del watcher en muy
    // poco tiempo, esto colapsa esa ráfaga en UNA sola recarga real.
    watch_gen: Rc<Cell<u64>>,
    /// Vigilancia de la carpeta que se ve en ESTA ventana.
    dir_watch: Option<waypoint_core::watch::DirWatch>,
    free_space: std::cell::RefCell<model_status::FreeSpace>,
    /// Ya hay una comprobación de «¿sigue ahí la carpeta?» en marcha.
    checking_folder: std::sync::Arc<std::sync::atomic::AtomicBool>,
    /// Para lo que pide algo a la propia ventana desde fuera de `update`.
    input: relm4::Sender<AppMsg>,
    /// Lo que se acaba de pegar en la carpeta actual: queda seleccionado al recargar.
    paste_select: Vec<String>,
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
    /// Carpeta en la que se estaba ANTES de la carga en curso: si entrar a la nueva falla
    /// (permisos, no existe), se vuelve acá en vez de dejar la dirección y la lista desfasadas.
    load_prev_path: Option<String>,
    /// Claves de las filas que hoy están en la factory activa, para repoblar por diferencias
    /// (borrar un archivo quita su fila sin reconstruir todas: sin parpadeo).
    rendered_view: Option<ViewMode>,
    /// load() sobre la MISMA carpeta ya mostrada (borrar/pegar/F5): no se pinta ninguna tanda
    /// parcial, la lista visible se queda tal cual hasta tener el resultado completo.
    reloading_same_path: bool,
    /// Rutas actuales de cada pestaña (las pastillas las leen al empezar a arrastrar).
    tab_paths: Rc<RefCell<Vec<String>>>,
    /// Hay que reconstruir las pastillas aunque la cantidad no cambie (después de reordenar).
    force_tab_rebuild: Rc<Cell<bool>>,
    /// Un arrastre de pestaña terminó reordenando acá mismo (no hay que cerrarla al soltar).
    tab_reordered: bool,
    /// La pestaña arrastrada se soltó sobre esta misma ventana (sin reordenar).
    tab_dropped_here: bool,
    /// Identificador de esta ventana (para saber de dónde viene una pestaña arrastrada).
    window_id: u64,
    /// Con qué (carpeta, ocultos, es carpeta) se armaron las migas que se ven.
    crumb_key: std::cell::RefCell<Option<(String, bool, bool)>>,
    /// Solo para medir (WAYPOINT_DEBUG_TIMING=1): cuándo arrancó la carga en curso.
    load_started: std::time::Instant,
    /// Archivos secundarios que el usuario puso temporalmente como principal de su grupo
    /// (se olvida al cambiar de carpeta).
    swapped_primaries: std::collections::HashSet<String>,
    folders_first: bool,
    /// Copia/movida larga en curso: la barra de progreso lee de acá.
    op_progress: Option<std::sync::Arc<fs_ops::OpProgress>>,
    /// Operaciones largas (copiar, mover, comprimir, extraer) que esperan su turno: se hacen de a
    /// una, en el orden en que se pidieron.
    op_queue: std::collections::VecDeque<(u64, String, Box<dyn FnOnce(&mut AppModel, &ComponentSender<AppModel>)>)>,
    /// Lista visible de operaciones en espera (cada una con su botón para sacarla de la cola).
    queue_box: gtk::Box,
    queue_seq: u64,
    /// (miniaturas apagadas, límite en MB) vigentes, para saber cuándo recargar.
    thumb_policy: (bool, u32),
    op_sender: ComponentSender<AppModel>,
    thumb_flush_pending: Rc<Cell<bool>>,
    /// Generación de carga vigente, visible desde los hilos de búsqueda para cancelarse solos.
    search_cancel_gen: std::sync::Arc<std::sync::atomic::AtomicU64>,
    // Orden de la vista de lista — clic en una cabecera de columna
    // cambia esto y reordena self.groups sin releer la carpeta.
    sort_field: SortField,
    sort_ascending: bool,
    // Ancho de las columnas Modificado/Tipo/Tamaño — Rc compartido de
    // verdad con cada EntryRow (ver entry_row::ColumnWidths) y con las
    // manijas de arrastre de la cabecera (en el view!, más abajo).
    column_widths: ColumnWidths,
    // Pedido real (revisión a fondo de UX): "no se pueden ocultar
    // columnas en vista de lista" — Modificado/Tipo/Tamaño, en ese orden.
    // Mismo patrón "tomado una sola vez, sin #[watch]" que column_widths
    // (ver el comentario grande ahí) para el valor INICIAL de cada fila
    // nueva; togglear un checkbox existente actualiza las filas YA
    // creadas a mano, vía column_handles, igual que el resize en vivo.
    column_visible: std::rc::Rc<std::cell::Cell<(bool, bool, bool)>>,
    /// Lo que el usuario eligió mostrar; `column_visible` es lo que de verdad entra en el ancho disponible.
    column_pref: Cell<(bool, bool, bool)>,
    // Cabecera + manija de resize + clase CSS de cada columna — mismos 3
    // handles que arma init() para el resize en vivo, guardados acá para
    // poder reusarlos también al esconder/mostrar (ver
    // AppMsg::ToggleColModified/Kind/Size). Vacío hasta que init() los
    // arma de verdad (después de que existan los widgets de la cabecera).
    column_handles: std::rc::Rc<Vec<ColumnHandle>>,
    // Ancla de Shift+clic para selección de rango — ver el comentario
    // grande en entry_row::EntryInit::selection_anchor. Un solo Rc
    // compartido entre TODAS las filas de lista Y de grilla (solo una de
    // las dos está visible/interactiva a la vez, así que no hace falta
    // uno por vista).
    selection_anchor: Rc<Cell<Option<i32>>>,
    // Mantienen a la cabecera y a las filas de la columna Fecha/Tipo/
    // Tamaño con el MISMO ancho, en vivo, sin código propio — bug real
    // reportado (dos veces seguidas, con dos enfoques distintos a
    // mensajes de relm4 que no lo arreglaron del todo): "la info se
    // queda atrás" al arrastrar una manija. Causa real: avisarle a cada
    // fila que actualice su ancho pasa por su PROPIO canal async interno
    // de relm4 (uno por archivo) — con muchos archivos, esa cola se
    // atrasa. GtkSizeGroup no tiene ESE problema: es el motor de layout
    // de GTK mismo el que fuerza a todos los miembros al mismo ancho,
    // sincrónico, en la misma pasada donde se recalcula la cabecera — ni
    // un mensaje de relm4 de por medio. La cabecera (el botón) es el
    // único miembro con un ancho pedido explícito (`set_width_request`);
    // las filas se suman sin pedir nada (ver entry_row.rs), así que el
    // grupo entero sigue lo que diga la cabecera.
    date_size_group: gtk::SizeGroup,
    kind_size_group: gtk::SizeGroup,
    size_size_group: gtk::SizeGroup,
    // Tamaño de ícono "continuo" — Ctrl+rueda lo mueve de a pasos; a
    // partir de cierto umbral cambia solo entre lista/grilla (pedido
    // real: "entrar/salir del modo lista si llego al tamaño mínimo").
    icon_size: i32,
    // Puente del desarme de la goma nativa de la grilla (ver el
    // EventControllerLegacy `mode_defuser` en init y el comentario en
    // EntryInit): rutas seleccionadas al momento del press, re-seleccionadas
    // por la celda/el arrastre propio después del pase a SINGLE.
    /// Estado del ciclo de selección de F2 dentro del renombrado:
    /// 0 = solo el nombre (sin extensión), 1 = solo la extensión,
    /// 2 = todo. F2 avanza el ciclo (ver el EventControllerKey del
    /// rename_entry en init()); start_rename lo resetea a 0.
    rename_sel_state: std::rc::Rc<std::cell::Cell<u8>>,
    /// Label del nombre que quedó OCULTO mientras el Entry de renombrado
    /// lo reemplaza — se restaura (visible de nuevo) al cancelar o al
    /// confirmar. En nombres que envuelven a 2-3 renglones, las líneas
    /// debajo de la caja de una línea seguían mostrando el nombre viejo.
    rename_hidden_label: std::rc::Rc<std::cell::RefCell<Option<gtk::Widget>>>,
    // Box envoltorio de la vista de lista y de la grilla — los popovers de
    // clic derecho se parentan ACÁ (nunca a entry_list/grid_widget: ver el
    // comentario en el view!).
    list_wrap_box: gtk::Box,
    grid_wrap_box: gtk::Box,
    // Renombrado/creación in-line — pedido real (varias veces, con
    // captura): "no quiero que se cree una nueva caja para poner el
    // nombre, quiero editar en el mismo nombre que ya estaba ahí, no
    // abajo de él". Un gtk::Popover NUNCA iba a lograr esto — por diseño
    // SIEMPRE se posiciona ADYACENTE a su "pointing_to" (típicamente
    // debajo), nunca ENCIMA — es justamente el "sale una caja nueva
    // abajo" que se seguía reportando pese a aplanarle el CSS. rename_
    // entry ahora es un hijo de OVERLAY de verdad (ver list_overlay/
    // grid_overlay), reposicionado a mano con margin_start/margin_top +
    // size_request pixel a pixel sobre el Label real (ver start_rename)
    // — mismo mecanismo que ya usa el rectángulo de la goma elástica.
    /// Editor de renombrado in-line — ahora un TextView MULTI-LÍNEA
    /// (pedido real: "quiero que sea idéntico a como se está mostrando el
    /// nombre normal; si está en varias líneas, que así sea"): un Entry es
    /// siempre de una línea y la caja "saltaba" respecto del nombre.
    rename_entry: gtk::TextView,
    /// Marco de tamaño EXACTO del editor (el overlay lo hospeda a él, no al TextView): el
    /// alto natural del TextView quedaba pegado al del nombre anterior y la caja salía
    /// demasiado alta (ver start_rename).
    rename_scroller: gtk::ScrolledWindow,
    /// Rectángulo EXACTO donde debe ir el editor (calculado sobre el Label
    /// real en el tick de start_rename) — lo aplica el signal
    /// get-child-position de los overlays (única forma de forzarle a un
    /// hijo de Overlay un tamaño exacto: su default es el natural, y el
    /// natural de un editor de texto es el texto completo sin cortar).

    // Overlay que envuelve la lista/grilla — hace falta guardarlos para
    // poder mover rename_entry entre los dos según la vista activa (ver
    // reparent_rename_entry_to_active_view).
    list_overlay: gtk::Overlay,
    grid_overlay: gtk::Overlay,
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
    // Mismo patrón que pending_rename_after_load, para seleccionar (no
    // renombrar) un archivo apenas termine de cargar la carpeta —
    // pedido real: escribir la ruta de un archivo en la barra de
    // dirección navega a su carpeta contenedora y lo deja seleccionado
    // ahí (ver AppMsg::Navigate).
    pending_select_after_load: Option<String>,
    // Mismo patrón, por ÍNDICE en vez de ruta — el archivo eliminado ya
    // no existe en la carpeta recargada, así que no hay ninguna ruta que
    // reseleccionar; lo que sí tiene sentido es dejar seleccionado
    // cualquiera que haya quedado en el MISMO lugar de la lista (mismo
    // criterio que Windows Explorer/Nautilus: borrar no debería dejarte
    // sin ningún punto de referencia). Pedido real: "la app pierde muy
    // fácil el foco de qué carpeta/archivo estaba seleccionada... al
    // eliminar archivos".
    pending_select_index_after_load: Option<i32>,
}

#[derive(Debug, Clone)]
enum AppMsg {
    // Pedido real: "no hay un protocolo para cuando una dirección no es
    // válida" — hasta ahora self.error SÍ se llenaba en varios lugares
    // (navegar a una ruta inválida, borrar/mover/renombrar que falla,
    // etc.) pero el único lugar que lo mostraba era el texto de la barra
    // de dirección, que se ESCONDE apenas se confirma con Enter (ver
    // ExitPathEditMode, mandado justo después de Navigate) — el mensaje
    // de error quedaba guardado en el modelo pero invisible en la
    // práctica. Ahora hay un banner de verdad (ver error_revealer en la
    // vista) que lee model.error directo, sin importar el modo — este
    // mensaje solo lo cierra a mano con la X.
    // No hace nada por sí solo — bug real reportado: "la barra de estado
    // con archivos seleccionados... siempre dice ningún elemento
    // seleccionado, no importa qué". Causa real: el label de abajo lee
    // `model.selection_status_text()` bajo `#[watch]`, pero `#[watch]`
    // en relm4 solo reevalúa la vista cuando `update()` corre — un clic
    // nativo de GTK sobre una fila (ListBox/FlowBox) cambia la selección
    // SIN pasar por ningún AppMsg, así que el label nunca se refrescaba
    // por sí solo. Este mensaje se manda desde
    // `connect_selected_rows_changed`/`connect_selected_children_changed`
    // (ver cerca de "model.grid_widget = grid_widget.clone()") solo para
    // forzar esa reevaluación.
    SelectionChanged,
    DismissError,
    // Aviso positivo de corta duración (ver el campo `notice`) — el u32
    // es la generación que armó el temporizador de auto-cierre, para que
    // un timer viejo no se lleve puesto un aviso más nuevo.
    ShowNotice(String),
    /// Borra lo escrito en el cuadro de búsqueda y devuelve el foco a los archivos.
    ClearSearch,
    ClearNoticeGen(u32),
    DismissNotice,
    Navigate(String),
    OpenTrash,
    // "Vaciar papelera" — ConfirmEmptyTrash pide confirmación (es
    // irreversible de verdad, a diferencia de mandar algo a la papelera)
    // antes de mandar PerformEmptyTrash.
    ConfirmEmptyTrash,
    PerformEmptyTrash,
    // Resultado del vaciado — corre en un hilo aparte porque purgar una
    // papelera de varios GB puede tardar mucho y esto corría en el hilo de
    // GTK con la ventana entera congelada.
    EmptyTrashDone(Result<(), String>),
    // Pedido real (revisión de comodidad): "la papelera no tiene selección
    // múltiple ni borrado permanente por ítem". RestoreSelectedTrash no
    // pide confirmación (restaurar nunca es destructivo); el borrado
    // definitivo sí, vía Confirm.../Perform... mismo criterio que
    // ConfirmEmptyTrash/PerformEmptyTrash de arriba.
    RestoreSelectedTrash,
    // Resultado del lote de restauraciones (corre en un hilo aparte:
    // restaurar muchos ítems de la papelera era sincrónico en el handler) —
    // (cantidad restaurada en total, si alguna falló).
    RestoreSelectedTrashDone(bool),
    ConfirmDeleteSelectedTrashForever,
    PerformDeleteSelectedTrashForever(Vec<(String, String)>),
    TrashForeverDone(Result<(), String>),
    EntryActivatedIndex(i32),
    // Doble clic desde una celda de la grilla — la activación nativa
    // (child_activated) está bloqueada junto con todo el manejo nativo de
    // botón 1 del FlowBox (ver el EventControllerLegacy en init), así que
    // la celda detecta el doble clic y manda su ruta.
    /// La selección de la papelera cambió a mano (clic en una fila o en el
    /// fondo) — solo empuja un update del modelo para que el #[watch] de
    /// la barra de estado re-evalúe lo que hay seleccionado AHORA.
    TrashSelectionChanged,
    /// Cambió el ancho de la vista de papelera.
    TrashResized(i32),
    GoBack,
    GoForward,
    GoUp,
    ContextMenuAt(i32, f64, f64),
    BackgroundMenuAt(f64, f64),
    OpenSecondary(String),
    /// Poner un archivo relacionado como el principal de su grupo (temporal), o volver al original.
    SwapPrimary(String),
    ContextOpen,
    ContextOpenInNewTab,
    ContextOpenInWindow,
    ContextOpenInSplit,
    NavigateSplit(String),
    ContextOpenTerminal,
    ContextPasteInto,
    ContextSetWallpaper,
    ContextRevealInFolder,
    ContextDelete,
    Refresh,
    /// Volver a leer el espacio libre de los discos (cambia sin que la app haga nada).
    RefreshSpace,
    /// La carpeta que se ve ya no existe: (la que era, la más cercana que sigue).
    FolderGone(String, String),
    FreeSpace(String, u64),
    CreateInOtherPane(String, String, bool),
    /// Repoblado puntual sin recargar la carpeta — a diferencia de
    /// Refresh (relee del disco), esto solo rearma las filas de la
    /// factory con self.groups tal cual está. Usado al agarrar una
    /// manija de resize de columna (ver connect_resize en init()), para
    /// que el ancho "de arranque" de cada fila no quede desactualizado
    /// entre un arrastre y el siguiente.
    PopulateActiveFactory,
    DeleteSelected,
    /// Shift+Supr: borrar de verdad (sin pasar por la papelera), siempre con confirmación.
    DeleteSelectedPermanent,
    ServiceFailed(String),
    GoHome,
    PropertiesSelected,
    ReopenClosedTab,
    CloseOtherTabs(usize),
    CloseTabsRight(usize),
    RestoreTrashItem(TrashEntry),
    PerformDelete(Vec<String>),
    /// Borrar algo que no está seleccionado en la lista principal (panel derecho, panel lateral).
    DeleteFromOutside(Vec<String>),
    RenameInOtherPane(String, String),
    ClipFromOtherPane(Vec<String>, bool),
    PasteInOtherPane(String),
    /// El lugar no tiene papelera: pide confirmar el borrado definitivo.
    DeleteNoTrash(Vec<String>),
    /// Borrar carpetas vacías sin preguntar (no se pierde nada).
    RemoveEmptyDirs(Vec<String>),
    DeleteNoTrashAsk(Vec<String>),
    PerformDeletePermanent(Vec<String>),
    ContextRename,
    ContextCopy,
    ContextCut,
    ContextOpenWith,
    /// "Enviar a…" del menú contextual.
    ContextSendTo,
    /// Agregar o quitar el archivo de los favoritos.
    ContextToggleFavorite,
    /// (destino, archivos, ¿copiar?).
    SendToDest(String, Vec<String>, bool),
    OpenWithApp(String, String),
    SetDefaultAppForMime(String, String),
    ContextProperties,
    TogglePreview,
    TypeAhead(char),
    RenameSelected,
    PerformBatchRename(Vec<String>, fs_ops::BatchRule),
    NewFolder,
    NewFile,
    // Pedido real: "faltan las opciones de crear nuevo... cosas como
    // archivos de texto, word, html, etc." — mismo mecanismo que NewFile
    // (nombre único + entra directo en renombrado in-line) pero con un
    // nombre base/extensión elegidos, para los tipos comunes que
    // cualquier explorador de archivos ofrece de una sin que el usuario
    // tenga que armar su propia plantilla primero.
    NewFileWithName(&'static str),
    // Ítems nuevos del menú de fondo (ver el pedido real grande en
    // init(), junto a bg_box) — actúan sobre la carpeta ACTUAL, no sobre
    // un archivo puntual (a diferencia de ContextOpenWith/ContextProperties).
    BackgroundOpenWith,
    BackgroundOpenTerminal,
    BackgroundCompress,
    ContextCompress,
    ContextCompressOptions,
    CompareSelected,
    CompareDone(String, Result<(String, bool), String>),
    CompressWith(Vec<String>, String, waypoint_core::archive::CompressOptions),
    // Pedido real (revisión a fondo): comprimir/extraer corrían
    // SINCRÓNICO en el hilo de GTK — en un archivo/carpeta grande la
    // ventana entera se quedaba trabada un rato largo, sin ningún
    // indicio de qué estaba pasando (el spinner de carga es de OTRA
    // cosa, la lista de archivos). Ahora corren en un hilo aparte, mismo
    // criterio que load()/list_dir_progressive — estos dos mensajes
    // llegan con el resultado ya listo.
    CompressDone(Result<String, String>),
    ShortcutDone(Result<String, String>),
    /// Borrado a la papelera desde «Espacio en disco» o «Duplicados».
    TrashedInDialog(Vec<String>),
    ExtractDone(Result<String, String>),
    // Pegar de verdad (real→real, ya sin ambigüedad de si hay conflicto
    // o no) — separado de AppMsg::Paste porque primero hay que preguntar
    // (ver find_paste_conflicts) y recién con la respuesta se sabe qué
    // ConflictMode usar. Corre en un hilo aparte (revisión a fondo:
    // pegar algo grande trababa la ventana entera).
    /// El último dato: si viene del portapapeles (un «mover» entonces lo vacía).
    PerformPasteReal(ClipMode, Vec<(String, fs_ops::ConflictMode)>, String, bool),
    /// El último dato: si algún archivo se REEMPLAZÓ (entonces no se ofrece deshacer).
    /// (resultado, modo, cuántos se reemplazaban, sus fichas en la papelera, venía del portapapeles)
    /// (lo hecho y el error que lo cortó), modo, cuántos reemplazó, sus fichas, vino del portapapeles, orígenes.
    PasteRealDone(fs_ops::PlanOutcome, ClipMode, usize, Vec<String>, bool, Vec<String>),
    /// Ctrl+Shift+P.
    OpenPalette,
    /// Copiar (true) o mover lo seleccionado a la carpeta del otro panel.
    ToOtherPane(bool),
    /// Lo mismo, pedido desde el otro panel: (rutas, ¿copiar?).
    FromOtherPane(Vec<String>, bool),
    NewFolderFromSelection,
    /// (carpeta creada, lo que se movió adentro, el error si algo no se pudo).
    GatherDone(String, Vec<(String, String)>, Option<String>),
    /// Imagen o texto del portapapeles: (nombre propuesto, contenido).
    PasteContent(String, Vec<u8>),
    VerifyDone(Result<u64, String>),
    // Mismo criterio que PasteRealDone, para los 3 casos de Pegar que
    // involucran un comprimido (real<->archivo, archivo<->archivo) — acá
    // el bool ya viene resuelto (si había que limpiar el portapapeles),
    // cada caso lo calcula distinto (ver AppMsg::Paste).
    PasteArchiveDone(Result<(), String>, bool),
    DeleteDone(Result<(), String>, Option<i32>, Vec<(String, String)>),
    // Soltar un archivo arrastrado desde el panel de pantalla dividida o
    // sobre una pestaña — antes se tragaba el error en silencio
    // (.is_ok() sin más) además de correr sincrónico.
    DropMoveDone((dnd::Done, Option<String>)),
    BackgroundProperties,
    PerformNewFromTemplate(String, String),
    ContextCreateShortcut,
    ToggleHidden,
    ToggleSimpleMode,
    /// Interruptor de Preferencias: mostrar la sección de apps/juegos
    /// instalados en Descargas sin necesidad de la vista simple.
    SetShowInstalledApps(bool),
    ToggleSearchRecursive,
    SetSearchFilter(u8, u32),
    ToggleSearchContent,
    ToggleSearchGlobal,
    ToggleCompact,
    SetExtraColumn(String),
    SetGroupBy(String),
    ToggleSearchCase,
    ToggleSearchRegex,
    SaveSearchPrompt,
    RunSavedSearch(String),
    ToggleColModified,
    ToggleColKind,
    ToggleColSize,
    Undo,
    Redo,
    ToggleInfoPanel,
    ToggleTreePanel,
    /// Diálogo "Conectar a servidor".
    ConnectServer,
    ContextToggleTag(&'static str),
    ContextClearTags,
    /// Pinta las carpetas elegidas (`None` = color predeterminado).
    ContextFolderColor(Option<&'static str>),
    /// Abre la carpeta actual con permisos de administrador (GVfs `admin://`, pide la contraseña con polkit).
    OpenAsAdmin,
    /// Montar un lugar (smb://, sftp://, admin:///...) y abrirlo.
    MountAndOpen(String),
    /// El área de archivos cambió de ancho (ventana, panel de información...).
    ContentResized,
    /// Resultado de deshacer/rehacer: la acción inversa y si fue un rehacer.
    UndoDone(UndoReport, bool),
    SetViewMode(ViewMode),
    ToggleSplitView,
    DroppedFromSplit(String),
    DroppedOnTab(usize, String),
    /// Clic derecho en Atrás (false) o Adelante (true): muestra el historial.
    HistoryMenu(bool),
    /// Saltar N pasos hacia atrás (false) o adelante (true) de una vez.
    GoHistory(bool, usize),
    /// Archivos soltados sobre una miga de la barra de dirección (carpeta destino, carga).
    DroppedOnPath(String, String),
    CopySelected,
    CutSelected,
    Paste,
    /// Pega lo que haya en `self.clipboard` (ver AppMsg::Paste, que primero
    /// revisa el portapapeles del sistema).
    PasteInternal,
    /// Archivos que vinieron del portapapeles del sistema (Escritorio,
    /// Dolphin, otra ventana): (¿es Cortar?, rutas).
    PasteFromSystem(bool, Vec<String>),
    SearchChanged(String),
    // Recién cuando el usuario deja de tipear (debounce de 300 ms, mismo
    // criterio "generación" que zoom_gen) se lanza la búsqueda de verdad —
    // antes CADA tecla lanzaba un search_dir recursivo completo (con "también
    // en el contenido" eso era una búsqueda de archivos entera por letra).
    SearchSettled,
    /// TEMPORAL (WAYPOINT_DEBUG_MENU): dispara el renombrado del índice
    /// dado programáticamente para medir el posicionamiento de la caja
    /// (un índice profundo fuerza el caso "archivo con scroll").
    DebugTriggerRename(usize),
    ContextAddBookmark,
    ContextExtract,
    /// Ir a donde vive aquello a lo que apunta un enlace simbólico.
    ContextShowOriginal,
    ContextFixName,
    ExtractSelected,
    CompressSelected,
    /// 0 correo, 1 Bluetooth, 2 KDE Connect — sobre lo seleccionado.
    ShareSelected(u8),
    SetIconSize(i32),
    ToggleViewMode,
    SetSortAscending(bool),
    ToggleInstalledApps,
    ToggleCommandBarItem(String),
    SetTwoRowLayout(bool),
    ContextShareEmail,
    ContextShareBluetooth,
    ContextShareKdeConnect,
    OpenIconThemes,
    OpenDiskUsage,
    OpenDuplicates,
    // El botón ⚙ de la barra de título abre esto directo (ver
    // preferences_window.rs) — Apariencia/Botones de ventana/
    // Explorador predeterminado/herramientas, todo organizado en
    // pestañas, en vez del Popover chico de antes.
    OpenPreferencesWindow,
    SetTheme(String),
    // Carpeta donde arranca la app SIN argumento — vacío = Inicio. Ver
    // preferences_window.rs y AppModel::init (start_path).
    SetStartupFolder(String),
    /// Se cambió un ajuste en la ventana de Preferencias: releer lo que la app cachea.
    PrefsChanged,
    SetWindowButtonStyle(String),
    OpenDefaultAppSettings,
    OpenShortcuts,
    /// Preferencias abierta en la página de atajos.
    OpenShortcutEditor,
    OpenAbout,
    OpenNews,
    OpenWelcome,
    /// El teclado vuelve a la lista de archivos (al cerrar la bienvenida).
    FocusFiles,
    /// Cambió el portapapeles: «Pegar» de la barra se enciende o se apaga.
    ClipboardChanged,
    SetSimpleMode(bool),
    NewWindow,
    CopyPath,
    QuickGo,
    OpenRulesManager,
    OpenDevUpdater,
    NewTab,
    /// Clona la pestaña `idx` (a su derecha) y se pasa a ella.
    DuplicateTab(usize),
    NewTabAt(String),
    /// Repinta la barra de progreso mientras corre una copia/movida.
    ProgressTick,
    CancelOperation,
    PauseOperation,
    CancelQueued(u64),
    /// "Abrir ubicación del archivo": pestaña nueva en la carpeta contenedora,
    /// con el archivo seleccionado.
    NavigateInNewTab(String),
    /// Pestaña nueva sin salir de donde estás (clic con la rueda).
    NewTabBackground(String),
    /// Tecla de menú o Shift+F10: el menú contextual de lo seleccionado.
    KeyboardMenu,
    /// Tras abrir el menú con el teclado: el foco va a la primera entrada y se ve.
    FocusFirstMenuEntry,
    OpenWindowAt(String),
    OpenTerminalAt(String),
    /// Copia ese texto (una ruta) al portapapeles.
    CopyText(String),
    PropertiesOf(String),
    /// Arrastre de pestañas: mover la pestaña `from` a la posición `to`.
    ReorderTab(usize, usize),
    /// Terminó un arrastre de la pestaña `idx`; `moved` = otro destino la aceptó (hay que cerrarla acá).
    TabDragEnded(usize, String),
    /// Se soltó una pestaña sobre esta ventana, fuera de una pastilla: no se hace nada.
    TabDroppedOnOwnWindow,
    /// Una pestaña arrastrada desde otra ventana (ruta, pastilla sobre la que cayó).
    AcceptTab(String, Option<usize>),
    /// Pasó el tiempo de espera del aviso de la otra ventana (nonce): cerrar acá o sacar a ventana nueva.
    TabHandshake(usize, String),
    /// Otra app pidió mostrar rutas (D-Bus FileManager1): pestaña nueva por cada una.
    ExternalShow(Vec<String>, bool, String),
    SwitchTab(usize),
    NextTab,
    PrevTab,
    CloseTab(usize),
    // Ctrl+W — resuelve la pestaña ACTIVA recién en update() (self.active_tab
    // no está a mano en el closure del atajo de teclado, ver arriba).
    CloseActiveTab,
    /// Saca la pestaña a una ventana propia; true = soltada con el mouse (la ventana va al cursor).
    TearOutTab(usize, bool),
    // Carga progresiva (ver fs_ops::list_dir_progressive): tandas chicas
    // a medida que se van resolviendo, en vez de un solo mensaje gigante
    // al final — pedido real: "cárgalos de manera progresiva y en orden".
    DirLoadBatch(u64, Vec<EntryMeta>),
    /// Lo que viene en esa carga no coincide exactamente: son nombres parecidos a lo buscado.
    SearchSimilar(u64),
    /// Volver a consultar el estado de Git (ej. al volver a la ventana).
    RefreshGit,
    GitLoaded(String, Option<gitmarks::FolderStatus>),
    // El Ok trae opcionalmente un aviso NO fatal para mostrar (ej.
    // "búsqueda cortada" — ver fs_ops::search_dir) — reusa el mismo lugar
    // que ya muestra errores (self.error, la barra de dirección) en vez
    // de sumar un campo de estado aparte para un caso tan puntual.
    DirLoadDone(u64, String, Result<Option<String>, String>),
    /// Resultado del tamaño recursivo real de la carpeta actual, calculado
    /// en un hilo aparte (ver load()) — el u64 de más adelante es el
    /// mismo load_gen de siempre, para descartarlo si para cuando termina
    /// ya se navegó a otro lado.
    RecursiveSizeComputed(u64, u64),
    SetSort(SortField),
    DeselectAll,
    ZoomStep(f64),
    /// Tamaño de ícono exacto (Ctrl+0 vuelve al de fábrica de la vista actual).
    ZoomReset,
    /// Recién cuando Ctrl+rueda se queda quieto un rato (ver ZoomStep) —
    /// el u64 es el mismo criterio "generación" que ya usa load_gen: si
    /// para cuando este mensaje llega ya hubo OTRA muesca de rueda más
    /// nueva, se descarta, la más nueva ya tiene su propio timer en
    /// camino.
    ZoomSettled(u64),
    /// Algo cambió en la carpeta que se está mostrando, avisado desde
    /// AFUERA de esta app (una descarga que termina, git clonando algo,
    /// otra ventana de Explorador moviendo un archivo acá...) — ver
    /// core/src/watch.rs, conectado en load(). Pedido real: "la app
    /// parece no estar encontrando a veces archivos nuevos" — antes NO
    /// había ningún watcher conectado, State: watch.rs existía pero no
    /// se llamaba desde ningún lado. Sin esto, un archivo agregado desde
    /// afuera solo aparecía al navegar de nuevo o apretar F5 a mano.
    ExternalChangeDetected(String),
    /// Una miniatura (de video con `ffmpegthumbnailer`, o de .blend
    /// leyendo su bloque TEST embebido — ver
    /// core/icon_resolve::generate_video_thumbnail/generate_blend_thumbnail
    /// y handle_dir_load_done, que arranca esto en background después de
    /// cargar una carpeta) recién generada de verdad — pedido real: "los
    /// mp4/archivos de video no tienen preview" → "generalo con
    /// ffmpegthumbnailer", y "hay algunos archivos como el de blender que
    /// tienen un tipo de preview especial... esta app no lo muestra". gen
    /// para descartar si ya se navegó a otro lado; path identifica CUÁL
    /// archivo (puede terminar en varios por carpeta, uno por uno según
    /// van terminando, no todos juntos al final) y thumb_path es la
    /// miniatura ya lista para usar.
    ThumbnailReady(u64, String, String),
    // Resultado del escaneo en background de "apps y juegos instalados"
    // (vista simple) — ver refresh_installed_apps/installed_apps_gen.
    InstalledAppsReady(u64, waypoint_core::downloads_view::SimpleView),
    /// Se renombró o quitó una app: volver a buscar.
    InstalledAppsChanged,
    PerformRenamePopover(String),
    // Escape o clic afuera mientras se edita el nombre in-line — antes
    // esto lo resolvía gratis el autohide del Popover.
    CancelRename,
    ConfirmedRename(String, String),
    // Migas de pan (ver rebuild_breadcrumb) vs. barra de dirección
    // editable — clickear el fondo de las migas entra en modo edición;
    // Enter (ya navega solo, ver connect_activate) o Escape/perder el
    // foco sin confirmar vuelven a mostrar las migas.
    EnterPathEditMode,
    ExitPathEditMode,
    // Atajos que faltaban (revisión a fondo de UX) — Ctrl+A y Ctrl+F son
    // atajos casi universales en cualquier explorador/app con lista de
    // archivos; no tenerlos es la clase de cosa que un usuario nota recién
    // cuando los prueba por costumbre y no pasa nada.
    SelectAll,
    InvertSelection,
    SelectByPatternPrompt,
    PerformSelectByPattern(String),
    FocusSearch,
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
            // El nombre de la carpeta en el título: en la barra de tareas se
            // distingue cuál ventana es cuál (como Dolphin y Nautilus).
            #[watch]
            set_title: Some(&model.window_title()),
            // El tamaño se pone en init (el guardado): fijarlo acá lo pisaba en view_output!.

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
            //
            // El HeaderBar va envuelto en un Overlay con una FRANJA de
            // Gtk::WindowHandle arriba (14px, el mismo alto del padding
            // superior del headerbar): bug real — el arrastre CSD de GTK
            // NO vive en el headerbar entero sino en un GtkWindowHandle
            // INTERNO del headerbar (gtkheaderbar.c: bar->handle solo
            // envuelve el center_box), y el padding CSS queda FUERA de ese
            // handle (el padding es espacio del propio headerbar, donde no
            // llega ningún hijo) — así que la franja superior era espacio
            // visual pero JAMÁS zona de arrastre. La franja de acá es un
            // WindowHandle de verdad: clic-arrastre mueve la ventana y
            // doble clic maximiza (gtkwindowhandle.c). Cubre EXACTAMENTE
            // el padding (14px) para no tapar ningún botón: el contenido
            // del headerbar empieza recién después de su padding superior.
            // La barra de título es una caja propia (no un GtkHeaderBar):
            // así se controla el alto exacto y las pestañas pueden repartirse
            // el ancho disponible. Va envuelta en un GtkWindowHandle: clic-
            // arrastre en cualquier hueco libre mueve la ventana y doble clic
            // maximiza (las pestañas y botones reclaman su propio clic).
            #[wrap(Some)]
            set_titlebar = &gtk::WindowHandle {
                #[wrap(Some)]
                #[name(headerbar)]
                set_child = &gtk::Box {
                    set_orientation: gtk::Orientation::Horizontal,
                    set_spacing: 2,
                    add_css_class: "waypoint-headerbar",

                    // Botones de ventana del lado izquierdo, si el sistema los pone ahí (ver
                    // preferences::window_button_layout). Vacío y oculto casi siempre.
                    #[name(win_left)]
                    gtk::Box {
                        set_spacing: 2,
                        set_valign: gtk::Align::Center,
                        set_visible: false,
                    },

                    // Flechas para desplazar las pestañas cuando no caben.
                    #[name(tab_left)]
                    gtk::Button {
                        add_css_class: "flat",
                        add_css_class: "tab-scroll-btn",
                        set_valign: gtk::Align::Center,
                        set_visible: false,
                        #[wrap(Some)]
                        set_child = &gtk::Box {
                            set_spacing: 2,
                            gtk::Image { set_icon_name: Some("pan-start-symbolic") },
                            // Cuántas pestañas quedan ocultas hacia este lado.
                            #[name(tab_left_lbl)]
                            gtk::Label { add_css_class: "tab-hidden-count", set_visible: false },
                        },
                    },

                    // Las pestañas miden todas lo mismo (homogéneas): anchas al
                    // principio, se achican al llenarse y, al llegar al mínimo,
                    // aparece el desplazamiento horizontal.
                    #[name(tab_scroller)]
                    gtk::ScrolledWindow {
                        set_hscrollbar_policy: gtk::PolicyType::External,
                        set_vscrollbar_policy: gtk::PolicyType::Never,
                        set_propagate_natural_width: true,
                        set_propagate_natural_height: true,
                        set_min_content_width: 120,
                        set_hexpand: false,
                        set_valign: gtk::Align::End,

                        gtk::Overlay {
                            #[wrap(Some)]
                            #[name(tab_bar_host)]
                            set_child = &gtk::Box {
                                set_orientation: gtk::Orientation::Horizontal,
                                set_spacing: 2,
                            },
                            // Línea de la pestaña activa: una sola barra que se desliza y
                            // cambia de ancho hasta la pestaña nueva (ver update_tab_indicator).
                            #[name(tab_indicator)]
                            add_overlay = &gtk::Box {
                                add_css_class: "tab-indicator",
                                set_halign: gtk::Align::Start,
                                set_valign: gtk::Align::End,
                                set_height_request: 2,
                                set_can_target: false,
                                set_visible: false,
                            },
                        },
                    },

                    #[name(tab_right)]
                    gtk::Button {
                        add_css_class: "flat",
                        add_css_class: "tab-scroll-btn",
                        set_valign: gtk::Align::Center,
                        set_visible: false,
                        #[wrap(Some)]
                        set_child = &gtk::Box {
                            set_spacing: 2,
                            #[name(tab_right_lbl)]
                            gtk::Label { add_css_class: "tab-hidden-count", set_visible: false },
                            gtk::Image { set_icon_name: Some("pan-end-symbolic") },
                        },
                    },

                    gtk::Button {
                        set_icon_name: "waypoint-plus-symbolic",
                        set_tooltip_text: Some(crate::i18n::tr("Nueva pestaña")),
                        add_css_class: "flat",
                        add_css_class: "tab-add-btn",
                        set_valign: gtk::Align::Center,
                        connect_clicked[sender] => move |_| sender.input(AppMsg::NewTab),
                    },

                    // Hueco para agarrar la ventana: ocupa lo que sobra y nunca
                    // baja de 56 px, aunque las pestañas llenen el resto.
                    gtk::Box {
                        set_hexpand: true,
                        set_width_request: 56,
                    },

                    // winbtn-*: clases FIJAS que solo hacen algo con
                    // "custom-winbtns" en la barra (ver el CSS en init()).
                    // El ícono es un hijo explícito para poder esconderlo de
                    // verdad en el modo personalizado (punto de color).
                    #[name(win_right)]
                    gtk::Box {
                        set_spacing: 2,
                        set_valign: gtk::Align::Center,
                    #[name(btn_min)]
                    gtk::Button {
                        add_css_class: "flat",
                        add_css_class: "winbtn-minimize",
                        set_valign: gtk::Align::Center,
                        #[watch]
                        set_width_request: if model.winbtn_pref == "custom" { 14 } else { -1 },
                        #[watch]
                        set_height_request: if model.winbtn_pref == "custom" { 14 } else { -1 },
                        set_tooltip_text: Some(crate::i18n::tr("Minimizar")),
                        #[wrap(Some)]
                        set_child = &gtk::Image {
                            set_icon_name: Some("window-minimize-symbolic"),
                            #[watch]
                            set_visible: model.winbtn_pref != "custom",
                        },
                        connect_clicked[root] => move |_| root.minimize(),
                    },
                    #[name(btn_max)]
                    gtk::Button {
                        add_css_class: "flat",
                        add_css_class: "winbtn-maximize",
                        set_valign: gtk::Align::Center,
                        #[watch]
                        set_width_request: if model.winbtn_pref == "custom" { 14 } else { -1 },
                        #[watch]
                        set_height_request: if model.winbtn_pref == "custom" { 14 } else { -1 },
                        set_tooltip_text: Some(crate::i18n::tr("Maximizar/restaurar")),
                        #[wrap(Some)]
                        set_child = &gtk::Image {
                            set_icon_name: Some("window-maximize-symbolic"),
                            #[watch]
                            set_visible: model.winbtn_pref != "custom",
                        },
                        connect_clicked[root] => move |_| {
                            if root.is_maximized() { root.unmaximize(); } else { root.maximize(); }
                        },
                    },
                    #[name(btn_close)]
                    gtk::Button {
                        add_css_class: "flat",
                        add_css_class: "winbtn-close",
                        set_valign: gtk::Align::Center,
                        #[watch]
                        set_width_request: if model.winbtn_pref == "custom" { 14 } else { -1 },
                        #[watch]
                        set_height_request: if model.winbtn_pref == "custom" { 14 } else { -1 },
                        set_tooltip_text: Some(crate::i18n::tr("Cerrar")),
                        #[wrap(Some)]
                        set_child = &gtk::Image {
                            set_icon_name: Some("window-close-symbolic"),
                            #[watch]
                            set_visible: model.winbtn_pref != "custom",
                        },
                        connect_clicked[root] => move |_| root.close(),
                    },
                    },
                },
            },

            // Atajos globales de la ventana — Backspace/F5/Supr son los
            // mismos tres que ya tiene la versión web (goUp/refresh/
            // delete-a-la-papelera). Alt+flechas (atrás/adelante),
            // Ctrl+A/Ctrl+F/Ctrl+L/Ctrl+T/Ctrl+W sumados en una revisión a
            // fondo de UX — atajos casi universales en cualquier
            // explorador/app con lista de archivos, que antes no hacían
            // nada acá (Alt+flechas de hecho estaba anotado como "para la
            // próxima pasada" en este mismo comentario).
            add_controller = gtk::EventControllerKey {
                connect_key_pressed[sender] => move |_, key, _, state| {
                    use gtk::gdk::{Key, ModifierType};
                    // Ctrl+1..9 (ir a la pestaña N) es fijo; el resto sale de la tabla de atajos,
                    // que el usuario puede cambiar (ver shortcuts.rs).
                    let only_ctrl = state.contains(ModifierType::CONTROL_MASK) && !state.intersects(ModifierType::SHIFT_MASK | ModifierType::ALT_MASK);
                    let tab = [Key::_1, Key::_2, Key::_3, Key::_4, Key::_5, Key::_6, Key::_7, Key::_8, Key::_9].iter().position(|k| *k == key);
                    let msg = match tab {
                        Some(n) if only_ctrl => Some(AppMsg::SwitchTab(n)),
                        _ => shortcuts::action_for(key, state).and_then(shortcuts::message),
                    };
                    match msg {
                        Some(m) => { sender.input(m); gtk::glib::Propagation::Stop }
                        None => gtk::glib::Propagation::Proceed,
                    }
                }
            },
            // F6 y F8 se atienden antes que nadie: los separadores (GtkPaned) se quedan con ellas y un
            // atajo puesto ahí no hacía nada con el foco en los archivos. El resto sigue su camino
            // normal (F2 en el panel derecho la atiende ese panel).
            add_controller = gtk::EventControllerKey {
                set_propagation_phase: gtk::PropagationPhase::Capture,
                connect_key_pressed[sender] => move |_, key, _, state| {
                    let msg = matches!(key, gtk::gdk::Key::F6 | gtk::gdk::Key::F8)
                        .then(|| shortcuts::action_for(key, state).and_then(shortcuts::message))
                        .flatten();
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
            // Pedido real, con captura: 'cuando estoy editando eso [la
            // barra de dirección], permite hacer clic en cualquier otro
            // lado para dejar de hacerlo' — antes solo Escape o
            // EventControllerFocus::leave (que no siempre dispara: un
            // clic sobre una zona sin foco propio, como el fondo vacío
            // del panel, no le saca el foco al Entry). Acá se chequea la
            // geometría real en vez de depender de a quién le haya
            // quedado el foco: si el Entry está visible (o sea, en modo
            // edición — reusa el mismo #[watch] de más arriba) Y el
            // clic cayó FUERA de su rectángulo, sale del modo edición.
            // Fase Capture para que esto corra ANTES que cualquier otro
            // widget de más adentro reclame el clic para sí.
            add_controller = gtk::GestureClick {
                set_propagation_phase: gtk::PropagationPhase::Capture,
                connect_pressed[sender, path_entry, root] => move |_, _, x, y| {
                    if !gtk::prelude::WidgetExt::is_visible(&path_entry) {
                        return;
                    }
                    let inside = path_entry
                        .compute_bounds(&root)
                        .is_some_and(|b| b.contains_point(&gtk::graphene::Point::new(x as f32, y as f32)));
                    if !inside {
                        sender.input(AppMsg::ExitPathEditMode);
                    }
                },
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

            // Reestructurado — pedido real, con captura: "el panel
            // superior... ocupa todo su espacio horizontal, ahí está
            // cortado por el panel lateral izquierdo". Antes la barra de
            // herramientas y la de estado vivían ADENTRO del panel de
            // contenido del Paned (a la derecha de la barra lateral), así
            // que nunca llegaban a cubrir la ventana completa — como en la
            // maqueta (mw-toolbar/mw-statusbar de punta a punta, con
            // mw-body — sidebar + contenido — SOLO en el medio). Ahora el
            // Box vertical de más afuera es directamente el hijo de la
            // ventana: barra de herramientas arriba, DESPUÉS el Paned
            // sidebar/contenido, DESPUÉS la barra de estado — las tres
            // filas ocupan el ancho completo, el Paned parte solo la del
            // medio.
            gtk::Box {
                set_orientation: gtk::Orientation::Vertical,

                gtk::Box {
                    set_orientation: gtk::Orientation::Horizontal,
                    set_spacing: 8,
                    add_css_class: "toolbar-bar",

                        // Grupo de navegación — juntos en una sola "pastilla"
                        // en vez de tres botones sueltos por ahí (pedido
                        // real: "recuerda guardar los botones... no
                        // dejarlos todos sueltos que ocupan mucho espacio").
                        // Antes con la clase "linked" nativa de GTK, que
                        // fusiona los tres botones en una tira con las
                        // esquinas de ADENTRO perfectamente cuadradas por
                        // diseño — pedido real, comparando contra la
                        // maqueta: "hay varias cajas muy cuadradas". La
                        // maqueta (mw-navgroup) no fusiona nada: es un
                        // contenedor redondeado con margen propio, cada
                        // botón suelto adentro — mismo criterio que
                        // .view-seg ahí abajo.
                        gtk::Box {
                            add_css_class: "nav-group",

                            #[name(back_btn)]
                            gtk::Button {
                                set_icon_name: "go-previous-symbolic",
                                set_tooltip_text: Some(crate::i18n::tr("Atrás")),
                                #[watch]
                                set_sensitive: !model.back.is_empty(),
                                connect_clicked[sender] => move |_| sender.input(AppMsg::GoBack),
                            },
                            #[name(fwd_btn)]
                            gtk::Button {
                                set_icon_name: "go-next-symbolic",
                                set_tooltip_text: Some(crate::i18n::tr("Adelante")),
                                #[watch]
                                set_sensitive: !model.forward.is_empty(),
                                connect_clicked[sender] => move |_| sender.input(AppMsg::GoForward),
                            },
                            gtk::Button {
                                set_icon_name: "go-up-symbolic",
                                set_tooltip_text: Some(crate::i18n::tr("Subir un nivel")),
                                connect_clicked[sender] => move |_| sender.input(AppMsg::GoUp),
                            },
                        },

                        #[name(refresh_button)]
                        gtk::Button {
                            set_icon_name: "view-refresh-symbolic",
                            add_css_class: "flat",
                            set_valign: gtk::Align::Center,
                            connect_clicked[sender] => move |_| sender.input(AppMsg::Refresh),
                        },

                        // Migas de pan (Inicio / Proyectos / Carpeta) por
                        // default — pedido real, comparando la maqueta
                        // contra la app: "son 2 UIs completamente
                        // diferentes", una barra de dirección de texto
                        // plano no se parece en nada a eso. Clickear el
                        // FONDO (no una miga puntual — cada botón de miga
                        // reclama su propio clic, GTK no deja que
                        // burbujee) entra en modo edición, que muestra la
                        // Entry de siempre en su lugar — sigue existiendo
                        // la barra de dirección editable de toda la vida
                        // (pedido real de otra vuelta: "quiero poder
                        // escribir, copiar o pegar"), solo que ahora
                        // escondida detrás de las migas hasta que hace
                        // falta.
                        gtk::Box {
                            set_hexpand: true,
                            set_margin_start: 8,
                            add_css_class: "crumb-bar",

                            #[name(breadcrumb_host)]
                            gtk::Box {
                                set_orientation: gtk::Orientation::Horizontal,
                                set_spacing: 2,
                                set_hexpand: true,
                                #[watch]
                                set_visible: !model.path_edit_mode,

                                // Pedido real, con captura: 'permite hacer
                                // clic en una carpeta atrás dentro de la
                                // cosa esa que me muestra la ubicación...
                                // para ir a esa carpeta, no que se ponga a
                                // editarlo' — antes CUALQUIER clic acá
                                // adentro (SIN mirar en qué parte) entraba
                                // en modo edición, incluso justo encima de
                                // una miga real. Como esto pasaba en
                                // 'pressed' (antes de que termine el clic),
                                // la migas quedaba oculta para cuando
                                // soltabas el botón — su propio
                                // 'connect_clicked' (que necesita presión Y
                                // suelte sobre el MISMO widget) nunca
                                // llegaba a disparar. pick() mira qué
                                // widget hay de verdad bajo el cursor: si
                                // es (o está adentro de) un botón de miga,
                                // se deja que ESE botón resuelva el clic
                                // solo — recién si el clic cayó en el
                                // fondo vacío entra en modo edición.
                                add_controller = gtk::GestureClick {
                                    set_button: 1,
                                    connect_pressed[sender] => move |gesture, _, x, y| {
                                        let Some(widget) = gesture.widget() else { return };
                                        let on_crumb = widget
                                            .pick(x, y, gtk::PickFlags::DEFAULT)
                                            .is_some_and(|picked| picked.ancestor(gtk::Button::static_type()).is_some());
                                        if !on_crumb {
                                            sender.input(AppMsg::EnterPathEditMode);
                                        }
                                    },
                                },
                            },

                            // Antes era una Label sin interactuar (pedido
                            // real: "quiero poder hacer clic en ella y
                            // poder escribir, copiar o pegar cosas").
                            // Enter navega a lo que esté escrito y vuelve
                            // a mostrar las migas; Escape o sacar el foco
                            // sin confirmar también vuelve a las migas,
                            // sin navegar a ningún lado. El texto se pone
                            // al entrar (EnterPathEditMode) y nunca desde la
                            // vista: cualquier refresco (cada 10 s se relee el
                            // espacio libre) borraba lo que se estaba escribiendo.
                            #[name(path_entry)]
                            gtk::Entry {
                                set_hexpand: true,
                                add_css_class: "path-entry-mono",
                                #[watch]
                                set_visible: model.path_edit_mode,
                                connect_activate[sender] => move |e| {
                                    sender.input(AppMsg::Navigate(pathbar::expand_tilde(&e.text())));
                                    sender.input(AppMsg::ExitPathEditMode);
                                },
                                add_controller = gtk::EventControllerKey {
                                    connect_key_pressed[sender] => move |_, key, _, _| {
                                        if key == gtk::gdk::Key::Escape {
                                            sender.input(AppMsg::ExitPathEditMode);
                                            gtk::glib::Propagation::Stop
                                        } else {
                                            gtk::glib::Propagation::Proceed
                                        }
                                    },
                                },
                                add_controller = gtk::EventControllerFocus {
                                    connect_leave[sender] => move |_| {
                                        sender.input(AppMsg::ExitPathEditMode);
                                    },
                                },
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
                            // Pedido real (dos veces): "sigue sin haber
                            // barra de búsqueda en la papelera" — antes
                            // se escondía del todo acá (bug real
                            // reportado: buscar en Papelera tiraba "esa
                            // carpeta no existe", porque intentaba leerla
                            // como carpeta de verdad). Ahora filtra por
                            // nombre sobre lo que ya está cargado (ver
                            // AppMsg::SearchChanged/reload_trash), así
                            // que puede quedarse visible siempre.
                            #[watch]
                            set_placeholder_text: Some(&i18n::tr_dyn(&model.search_placeholder())),
                            set_width_request: 180,
                            connect_search_changed[sender] => move |e| {
                                sender.input(AppMsg::SearchChanged(e.text().to_string()));
                            },
                            // Esc dentro del cuadro: borrar la búsqueda y volver a los archivos.
                            connect_stop_search[sender] => move |_| sender.input(AppMsg::ClearSearch),
                        },

                        // Pedido real: "no hace falta que salga el botón
                        // de deshacer en la UI, con tener Ctrl+Z basta" —
                        // el botón (con tooltip dinámico, y su
                        // UndoAction::describe) se había sumado en una
                        // revisión de comodidad anterior pensando que no
                        // todos iban a descubrir el atajo solos, pero el
                        // usuario prefiere la barra de herramientas más
                        // limpia. El atajo Ctrl+Z sigue andando igual.

                        // Alternador Lista/Grilla como "pastilla" visible en
                        // la barra — antes esto SOLO vivía escondido dentro
                        // de los radios del "⋮" (pedido real, con captura:
                        // "los botones están ordenados de manera distinta",
                        // comparando contra la maqueta, que sí lo tiene
                        // como control de primer nivel — mw-viewseg). El
                        // "⋮" ya no repite esto (ver más abajo).
                        // Un solo botón con dos estados: muestra a qué vista se pasa al tocarlo.
                        gtk::Button {
                            #[watch]
                            set_icon_name: if model.view_mode == ViewMode::List { "view-grid-symbolic" } else { "view-list-symbolic" },
                            #[watch]
                            set_tooltip_text: Some(if model.view_mode == ViewMode::List { "Cambiar a vista de grilla" } else { "Cambiar a vista de lista" }),
                            #[watch]
                            set_visible: !model.two_rows,
                            add_css_class: "flat",
                            connect_clicked[sender] => move |_| sender.input(AppMsg::ToggleViewMode),
                        },

                        gtk::ToggleButton {
                            set_icon_name: "view-dual-symbolic",
                            set_tooltip_text: Some(crate::i18n::tr("Pantalla dividida")),
                            #[watch]
                            set_visible: !model.two_rows,
                            #[watch]
                            #[block_signal(split_toggle_handler)]
                            set_active: model.split_view,
                            connect_toggled[sender] => move |_| sender.input(AppMsg::ToggleSplitView) @split_toggle_handler,
                        },

                        // "⋮" — ocultos/vista simple + orden (esto último
                        // no existía antes acá: el único modo de cambiar el
                        // orden era clickeando una cabecera de columna, que
                        // en vista de grilla ni siquiera está visible —
                        // mismo criterio que el "Ordenar por" de la
                        // maqueta). Lista/grilla salió de acá, ver arriba.
                        #[name(view_more_btn)]
                        gtk::MenuButton {
                            set_icon_name: "view-more-symbolic",
                            set_tooltip_text: Some(crate::i18n::tr("Más opciones de vista")),
                            #[watch]
                            set_visible: !model.two_rows,
                            #[wrap(Some)]
                            set_popover = &gtk::Popover {
                                gtk::Box {
                                    set_orientation: gtk::Orientation::Vertical,
                                    set_spacing: 2,
                                    set_margin_all: 4,

                                    gtk::CheckButton {
                                        set_label: Some(crate::i18n::tr("Mostrar ocultos")),
                                        #[watch]
                                        #[block_signal(hidden_check_handler)]
                                        set_active: model.show_hidden,
                                        connect_toggled[sender] => move |_| sender.input(AppMsg::ToggleHidden) @hidden_check_handler,
                                    },
                                    gtk::CheckButton {
                                        set_label: Some(crate::i18n::tr("Vista simple")),
                                        set_tooltip_text: Some(crate::i18n::tr("Esconde ruido en Descargas, agrega apps/juegos instalados")),
                                        #[watch]
                                        #[block_signal(simple_check_handler)]
                                        set_active: model.simple_mode,
                                        connect_toggled[sender] => move |_| sender.input(AppMsg::ToggleSimpleMode) @simple_check_handler,
                                    },
                                    gtk::Separator { set_orientation: gtk::Orientation::Horizontal },
                                    gtk::Button {
                                        #[watch]
                                        set_label: &shortcuts::with_hint("Seleccionar por patrón…", "pattern"),
                                        add_css_class: "flat",
                                        connect_clicked[sender] => move |_| sender.input(AppMsg::SelectByPatternPrompt),
                                    },
                                    gtk::Button {
                                        #[watch]
                                        set_label: &shortcuts::with_hint("Invertir selección", "invert"),
                                        add_css_class: "flat",
                                        connect_clicked[sender] => move |_| sender.input(AppMsg::InvertSelection),
                                    },
                                    gtk::Separator { set_orientation: gtk::Orientation::Horizontal },
                                    gtk::Label {
                                        set_label: crate::i18n::tr("Ordenar por"),
                                        set_halign: gtk::Align::Start,
                                        add_css_class: "dim-label",
                                        add_css_class: "caption",
                                        set_margin_top: 2,
                                    },
                                    #[name(sort_name_radio)]
                                    gtk::CheckButton {
                                        set_label: Some(crate::i18n::tr("Nombre")),
                                        #[watch]
                                        #[block_signal(sort_name_handler)]
                                        set_active: model.sort_field == SortField::Name,
                                        connect_toggled[sender] => move |btn| {
                                            if btn.is_active() { sender.input(AppMsg::SetSort(SortField::Name)); }
                                        } @sort_name_handler,
                                    },
                                    gtk::CheckButton {
                                        set_label: Some(crate::i18n::tr("Modificado")),
                                        set_group: Some(&sort_name_radio),
                                        #[watch]
                                        #[block_signal(sort_mod_handler)]
                                        set_active: model.sort_field == SortField::Modified,
                                        connect_toggled[sender] => move |btn| {
                                            if btn.is_active() { sender.input(AppMsg::SetSort(SortField::Modified)); }
                                        } @sort_mod_handler,
                                    },
                                    gtk::CheckButton {
                                        set_label: Some(crate::i18n::tr("Tipo")),
                                        set_group: Some(&sort_name_radio),
                                        #[watch]
                                        #[block_signal(sort_kind_handler)]
                                        set_active: model.sort_field == SortField::Kind,
                                        connect_toggled[sender] => move |btn| {
                                            if btn.is_active() { sender.input(AppMsg::SetSort(SortField::Kind)); }
                                        } @sort_kind_handler,
                                    },
                                    gtk::CheckButton {
                                        set_label: Some(crate::i18n::tr("Tamaño")),
                                        set_group: Some(&sort_name_radio),
                                        #[watch]
                                        #[block_signal(sort_size_handler)]
                                        set_active: model.sort_field == SortField::Size,
                                        connect_toggled[sender] => move |btn| {
                                            if btn.is_active() { sender.input(AppMsg::SetSort(SortField::Size)); }
                                        } @sort_size_handler,
                                    },
                                    gtk::Separator { set_orientation: gtk::Orientation::Horizontal },
                                    // Pedido real (revisión a fondo de UX):
                                    // "buscar siempre es recursivo... y la
                                    // búsqueda por contenido ya existe en
                                    // el motor pero no está conectada a
                                    // ningún checkbox" — escribir en el
                                    // buscador estando en una carpeta
                                    // grande disparaba SIEMPRE un
                                    // recorrido recursivo completo, sin
                                    // forma de pedir solo un filtro de lo
                                    // que ya se ve. Los dos quedan
                                    // prendidos por default (mismo
                                    // comportamiento de siempre) para no
                                    // sorprender a nadie ya acostumbrado.
                                    gtk::Label {
                                        set_label: crate::i18n::tr("Buscar"),
                                        set_halign: gtk::Align::Start,
                                        add_css_class: "dim-label",
                                        add_css_class: "caption",
                                        set_margin_top: 2,
                                    },
                                    gtk::CheckButton {
                                        set_label: Some(crate::i18n::tr("En subcarpetas")),
                                        set_tooltip_text: Some(crate::i18n::tr("Si se apaga, solo busca entre lo que se ve en esta carpeta")),
                                        #[watch]
                                        #[block_signal(search_recursive_handler)]
                                        set_active: model.search_recursive,
                                        connect_toggled[sender] => move |_| sender.input(AppMsg::ToggleSearchRecursive) @search_recursive_handler,
                                    },
                                    gtk::CheckButton {
                                        set_label: Some(crate::i18n::tr("También en el contenido")),
                                        set_tooltip_text: Some(crate::i18n::tr("Busca el texto también DENTRO de cada archivo, no solo en el nombre")),
                                        #[watch]
                                        #[block_signal(search_content_handler)]
                                        set_active: model.search_content,
                                        connect_toggled[sender] => move |_| sender.input(AppMsg::ToggleSearchContent) @search_content_handler,
                                    },
                                    gtk::Separator { set_orientation: gtk::Orientation::Horizontal },
                                    // Pedido real (revisión a fondo de
                                    // UX): "no se pueden ocultar columnas
                                    // en vista de lista" — solo tiene
                                    // efecto ahí (la grilla no tiene estas
                                    // columnas), pero queda siempre visible
                                    // acá, mismo criterio que "Ordenar
                                    // por" arriba.
                                    gtk::Label {
                                        set_label: crate::i18n::tr("Columnas (vista de lista)"),
                                        set_halign: gtk::Align::Start,
                                        add_css_class: "dim-label",
                                        add_css_class: "caption",
                                        set_margin_top: 2,
                                    },
                                    gtk::CheckButton {
                                        set_label: Some(crate::i18n::tr("Modificado")),
                                        #[watch]
                                        #[block_signal(col_modified_handler)]
                                        set_active: model.column_pref.get().0,
                                        connect_toggled[sender] => move |_| sender.input(AppMsg::ToggleColModified) @col_modified_handler,
                                    },
                                    gtk::CheckButton {
                                        set_label: Some(crate::i18n::tr("Tipo")),
                                        #[watch]
                                        #[block_signal(col_kind_handler)]
                                        set_active: model.column_pref.get().1,
                                        connect_toggled[sender] => move |_| sender.input(AppMsg::ToggleColKind) @col_kind_handler,
                                    },
                                    gtk::CheckButton {
                                        set_label: Some(crate::i18n::tr("Tamaño")),
                                        #[watch]
                                        #[block_signal(col_size_handler)]
                                        set_active: model.column_pref.get().2,
                                        connect_toggled[sender] => move |_| sender.input(AppMsg::ToggleColSize) @col_size_handler,
                                    },
                                    gtk::Separator { set_orientation: gtk::Orientation::Horizontal },
                                    // Pedido real (revisión de comodidad):
                                    // "el zoom de íconos solo se puede
                                    // encontrar con Ctrl+rueda" — mismo
                                    // AppMsg::ZoomStep que ya usa esa rueda,
                                    // solo que con un paso fijo por clic en
                                    // vez de un delta de scroll.
                                    gtk::Box {
                                        set_orientation: gtk::Orientation::Horizontal,
                                        set_spacing: 6,
                                        gtk::Label {
                                            set_label: crate::i18n::tr("Tamaño de íconos"),
                                            set_hexpand: true,
                                            set_halign: gtk::Align::Start,
                                            add_css_class: "dim-label",
                                            add_css_class: "caption",
                                        },
                                        // Bug real reportado: "el ícono de
                                        // 'íconos más chicos' es una X en
                                        // vez de un -" — "list-remove-
                                        // symbolic" resolvía mal en el
                                        // tema instalado. zoom-out/zoom-in
                                        // son además más correctos para lo
                                        // que hacen estos botones (achicar/
                                        // agrandar, no quitar/agregar de
                                        // una lista) y son íconos mucho
                                        // más universales.
                                        gtk::Button {
                                            set_icon_name: "zoom-out-symbolic",
                                            add_css_class: "flat",
                                            set_tooltip_text: Some(crate::i18n::tr("Íconos más chicos")),
                                            connect_clicked[sender] => move |_| sender.input(AppMsg::ZoomStep(-1.0)),
                                        },
                                        gtk::Button {
                                            set_icon_name: "zoom-in-symbolic",
                                            add_css_class: "flat",
                                            set_tooltip_text: Some(crate::i18n::tr("Íconos más grandes")),
                                            connect_clicked[sender] => move |_| sender.input(AppMsg::ZoomStep(1.0)),
                                        },
                                    },
                                    gtk::Separator { set_orientation: gtk::Orientation::Horizontal },
                                    // Pedido real (revisión de comodidad):
                                    // "no hay ninguna lista de atajos en
                                    // ningún lado" — F1 ya lo abre
                                    // directo, esto es la versión
                                    // descubrible sin saber eso de
                                    // antemano.
                                    gtk::Button {
                                        add_css_class: "flat",
                                        set_halign: gtk::Align::Fill,
                                        #[wrap(Some)]
                                        set_child = &gtk::Box {
                                            set_orientation: gtk::Orientation::Horizontal,
                                            set_spacing: 8,
                                            gtk::Image { set_icon_name: Some("help-about-symbolic") },
                                            gtk::Label { set_label: crate::i18n::tr("Atajos de teclado…"), set_halign: gtk::Align::Start },
                                        },
                                        connect_clicked[sender] => move |_| sender.input(AppMsg::OpenShortcuts),
                                    },
                                },
                            },
                        },
                    },

                #[name(command_bar_host)]
                gtk::Box {
                    add_css_class: "command-bar-host",
                    #[watch]
                    set_visible: model.two_rows && model.mode != Mode::Trash,
                },

                // Los avisos (éxito y error) flotan sobre el contenido, abajo al centro.
                gtk::Overlay {
                    set_vexpand: true,

                    #[wrap(Some)]
                    set_child = &gtk::Paned {
                    set_orientation: gtk::Orientation::Horizontal,
                    set_position: 220,
                    // Auditoría: la zona de arrastre de la manija de un
                    // GtkPaned es el rectángulo del handle INFLADO 6px por
                    // lado (HANDLE_EXTRA_SIZE, gtkpaned.c get_handle_area),
                    // pero el cursor de resize solo se muestra sobre el
                    // handle real — de ahí "se puede arrastrar un poco más
                    // a la derecha de donde el mouse ya no lo indica".
                    // wide_handle=true hace que GTK NO infle el área
                    // (get_handle_area: extra = 0 si wide) y nuestro CSS ya
                    // fija el separador en 4px: zona de arrastre y cursor
                    // pasan a coincidir exacto.
                    add_css_class: "sidebar-paned",
                    set_wide_handle: true,
                    // Pedido real: "permite cerrar más el panel lateral
                    // izquierdo" — CON shrink en true, comprobado con la
                    // app de verdad: la manija dejaba encoger la barra
                    // lateral hasta CERO, sacándola de la vista del todo
                    // (pedido real, segunda vuelta: "todavía lo puedo
                    // sacar de la vista completamente"). shrink en false
                    // hace que width_request (ver sidebar.rs, bajado de
                    // 220 a 160 en la vuelta anterior) vuelva a ser un
                    // piso DE VERDAD — se puede achicar más que antes
                    // (160 en vez de 220) pero no desaparecer.
                    set_shrink_start_child: false,
                    set_shrink_end_child: false,
                    // Pedido real: "la barra lateral, al aumentar el tamaño
                    // de la ventana, se escala también, especialmente al
                    // maximizar". Los DOS resize-* vienen en TRUE por
                    // default — con ambos, cuando el Paned crece el ancho
                    // se reparte ENTRE LOS DOS LADOS y la sidebar se
                    // estira proporcionalmente. resize_start_child=false:
                    // todo el crecimiento lo absorbe el panel de archivos,
                    // la sidebar queda con el ancho que le dio el usuario.
                    set_resize_start_child: false,
                    set_resize_end_child: true,
                    set_vexpand: true,
                    set_start_child: Some(model.sidebar.widget()),

                    #[wrap(Some)]
                    set_end_child = &gtk::Box {
                    set_orientation: gtk::Orientation::Horizontal,
                    gtk::Revealer {
                        set_transition_type: gtk::RevealerTransitionType::SlideRight,
                        set_transition_duration: 110,
                        #[watch]
                        set_reveal_child: model.tree_visible,
                        #[wrap(Some)]
                        set_child = &gtk::Box {
                            add_css_class: "tree-panel-host",
                            append: &model.tree_panel.root,
                        },
                    },
                    #[name(content_paned)]
                    gtk::Paned {
                        set_orientation: gtk::Orientation::Horizontal,
                        set_vexpand: true,
                        set_hexpand: true,
                        // Misma razón que el Paned de afuera: sin wide
                        // handle, la zona de arrastre invisible es 16px
                        // pero el cursor solo aparece en 4px.
                        set_wide_handle: true,
                        // shrink_end/start en true (antes en false — eso
                        // le ponía un piso duro a la manija: no la dejaba
                        // pasar del ancho MÍNIMO del panel, que quedaba
                        // fijado por las columnas de ancho fijo del header).
                        // Pedido real: "la pantalla dividida... no se puede
                        // ampliar mucho, esto parece ser porque solo
                        // aplasta el apartado de nombre, por lo que cuando
                        // este llega a su límite, no se puede aplastar
                        // más". Con true, el Paned puede encoger cualquiera
                        // de los dos lados más allá de su tamaño natural —
                        // cada lado ya tiene su propio ScrolledWindow, así
                        // que lo que no entre se scrollea en vez de quedar
                        // como piso.
                        set_shrink_start_child: true,
                        set_shrink_end_child: true,
                        set_resize_start_child: true,
                        set_resize_end_child: true,

                    #[wrap(Some)]
                    set_start_child = &gtk::Box {
                        set_orientation: gtk::Orientation::Vertical,
                        add_css_class: "content-surface",

                    // Filtros de los resultados de búsqueda (tipo, tamaño, fecha).
                    gtk::Revealer {
                        set_transition_type: gtk::RevealerTransitionType::SlideDown,
                        set_transition_duration: 110,
                        // Un Revealer cerrado sigue pidiendo el ancho mínimo de su contenido
                        // (558 px acá), lo que aplastaba la lista con la pantalla dividida.
                        #[watch]
                        set_visible: model.mode == Mode::Folder && !model.search_query.trim().is_empty(),
                        #[watch]
                        set_reveal_child: model.mode == Mode::Folder && !model.search_query.trim().is_empty(),
                        // FlowBox y no Box: cuando no entran en un renglón pasan al siguiente.
                        gtk::FlowBox {
                            add_css_class: "filter-flow",
                            set_selection_mode: gtk::SelectionMode::None,
                            set_max_children_per_line: 8,
                            set_column_spacing: 6,
                            set_halign: gtk::Align::Start,
                            set_min_children_per_line: 1,
                            set_row_spacing: 4,
                            set_margin_start: 32,
                            set_margin_end: 32,
                            set_margin_top: 4,
                            set_margin_bottom: 4,
                            append = &gtk::DropDown {
                                set_model: Some(&gtk::StringList::new(&["Cualquier tipo", "Carpetas", "Imágenes", "Documentos", "Audio", "Vídeos", "Comprimidos"])),
                                #[watch]
                                set_selected: model.filter_type,
                                connect_selected_notify[sender] => move |d| sender.input(AppMsg::SetSearchFilter(0, d.selected())),
                            },
                            append = &gtk::DropDown {
                                set_model: Some(&gtk::StringList::new(&["Cualquier tamaño", "Más de 1 MB", "Más de 100 MB", "Más de 1 GB"])),
                                #[watch]
                                set_selected: model.filter_size,
                                connect_selected_notify[sender] => move |d| sender.input(AppMsg::SetSearchFilter(1, d.selected())),
                            },
                            append = &gtk::DropDown {
                                set_model: Some(&gtk::StringList::new(&["Cualquier fecha", "Últimas 24 horas", "Últimos 7 días", "Últimos 30 días", "Último año"])),
                                #[watch]
                                set_selected: model.filter_date,
                                connect_selected_notify[sender] => move |d| sender.input(AppMsg::SetSearchFilter(2, d.selected())),
                            },
                            append = &gtk::Button {
                                #[wrap(Some)]
                                set_child = &gtk::Box {
                                    set_orientation: gtk::Orientation::Horizontal,
                                    set_spacing: 6,
                                    gtk::Image { set_icon_name: Some("bookmark-new-symbolic") },
                                    gtk::Label { set_label: crate::i18n::tr("Guardar búsqueda") },
                                },
                                set_tooltip_text: Some(crate::i18n::tr("Guardar esta búsqueda en la barra lateral")),
                                add_css_class: "flat",
                                #[watch]
                                set_visible: model.in_real_folder(),
                                connect_clicked[sender] => move |_| sender.input(AppMsg::SaveSearchPrompt),
                            },
                        },
                    },

                    // Aviso cuando lo que se ve no coincide exactamente con lo buscado.
                    gtk::Label {
                        add_css_class: "similar-note",
                        set_xalign: 0.0,
                        set_wrap: true,
                        set_margin_start: 32,
                        set_margin_end: 32,
                        set_margin_bottom: 6,
                        #[watch]
                        set_visible: model.searching() && model.similar_gen == model.load_gen && !model.groups.is_empty(),
                        #[watch]
                        set_label: &i18n::trf("Nada coincide con «{}». Estos nombres se parecen:", &[model.search_query.trim()]),
                    },

                    // Cabecera de columnas "a la Windows" — clic ordena
                    // (flecha arriba/abajo marca cómo), las manijas finitas
                    // entre columnas se arrastran para achicar/agrandar
                    // (ver connect_resize más abajo). Fuera
                    // del ScrolledWindow a propósito: si estuviera adentro
                    // se iría scrolleando junto con las filas.
                    #[name(column_header_row)]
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

                        // Pedido real: "el apartado de nombre empieza
                        // desde muy a la derecha, haz que esté alineado
                        // con el inicio de la lista (el ícono)". Antes
                        // había acá un spacer VACÍO (icon_size+10) para
                        // que el botón NOMBRE arrancara recién después
                        // del ícono, alineado con el TEXTO del nombre de
                        // cada fila (no con el ícono) — eso es lo que el
                        // usuario ahora pide cambiar. Sacar el spacer NO
                        // reabre el bug viejo que ese spacer arreglaba
                        // ("modificado aparece vacío, tipo tiene la info
                        // de modificado..."): NOMBRE sigue siendo la
                        // ÚNICA columna hexpand, así que el botón de acá
                        // simplemente absorbe ese mismo ancho él mismo
                        // (empieza en 0 en vez de en icon_size+10) — el
                        // BORDE DERECHO (donde arranca MODIFICADO) no se
                        // mueve ni un píxel, porque sigue estando
                        // anclado por el mismo ancho fijo de las
                        // columnas de la derecha, no por dónde arranca
                        // NOMBRE. Confirmado con medidas reales antes/
                        // después: MODIFICADO/TIPO/TAMAÑO quedaron
                        // exactamente en el mismo lugar.

                        gtk::Button {
                            add_css_class: "flat",
                            add_css_class: "column-header-btn",
                            set_hexpand: true,
                            #[wrap(Some)]
                            set_child = &gtk::Box {
                                set_spacing: 4,
                                // set_ellipsize acá — bug real reportado
                                // ("modificado/tipo se quedan atrás,
                                // tamaño pegada a la derecha"),
                                // confirmado con números reales: cuando
                                // las tres columnas fijas (Fecha/Tipo/
                                // Tamaño) ocupan tanto que no queda
                                // espacio de sobra, "Nombre" (la única
                                // columna hexpand, tanto acá como en cada
                                // fila) tiene que achicarse para que todo
                                // entre. El nombre REAL de cada fila SÍ
                                // tiene ellipsize (ver entry_row.rs), así
                                // que puede achicarse hasta casi nada.
                                // Este Label ("NOMBRE", el título fijo)
                                // NO lo tenía — sin ellipsize, el ANCHO
                                // MÍNIMO de un Label es el de su texto
                                // COMPLETO sin recortar, un piso mucho más
                                // alto que el de la fila. Cuando hacía
                                // falta apretar, la cabecera pegaba ese
                                // piso mucho antes que las filas, y todo
                                // lo de la derecha (Modificado/Tipo/
                                // Tamaño) quedaba corrido — la cabecera
                                // "se resistía" a achicarse tanto como
                                // las filas sí podían.
                                //
                                // SIN set_max_width_chars acá (a
                                // propósito, a diferencia de MODIFICADO/
                                // TIPO/TAMAÑO más abajo) — bug real
                                // reportado (con captura): "las columnas
                                // siguen diciendo ...", en CUALQUIER
                                // carpeta. Medido de nuevo: max_width_
                                // chars no solo topa el ancho NATURAL (lo
                                // que dice la doc de GTK) — en la
                                // práctica esta Label quedaba con 9px de
                                // ancho asignado SIEMPRE pase lo que
                                // pase, hexpand no alcanzaba para
                                // ganarle ese tope. Achicar esto de
                                // verdad para la manija de resize ya lo
                                // resuelve el ellipsize solo (la palabra
                                // "NOMBRE" es corta, no hace falta
                                // ponerle un piso más chico todavía).
                                gtk::Label { set_label: crate::i18n::tr("Nombre"), set_halign: gtk::Align::Start, set_xalign: 0.0, set_ellipsize: gtk::pango::EllipsizeMode::End, add_css_class: "dim-label", add_css_class: "col-head-label" },
                                gtk::Image {
                                    #[watch]
                                    set_visible: model.sort_field == SortField::Name,
                                    #[watch]
                                    set_icon_name: Some(if model.sort_ascending { "view-sort-descending-symbolic" } else { "view-sort-ascending-symbolic" }), // pedido real: el ícono estaba al revés en el tema instalado
                                },
                                // La flecha de orden va pegada a la palabra, no al final de la columna.
                                gtk::Box { set_hexpand: true },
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
                        #[name(date_header_btn)]
                        gtk::Button {
                            add_css_class: "flat",
                            add_css_class: "column-header-btn",
                            // Bug real reportado ("la info sigue demasiado
                            // a la derecha", confirmado con números reales
                            // vía WAYPOINT_DEBUG_COLUMNS): este botón
                            // medía natural=140 (justo lo pedido) pero
                            // terminaba ASIGNADO a 200px. Causa real: el
                            // Label de adentro tiene hexpand:true (lo
                            // necesita, para que el texto se pegue al
                            // borde con halign Start/End) y GTK PROPAGA
                            // ese hexpand hacia AFUERA por default (un
                            // widget sin hexpand propio explícito hereda
                            // "¿algún hijo lo pide?") — el botón terminaba
                            // compitiendo por espacio extra del Box como
                            // si fuera hexpand él mismo, a pesar de que
                            // set_width_request ya le pedía un ancho
                            // fijo. set_hexpand: false CORTA esa
                            // propagación acá (el Label de adentro puede
                            // seguir pidiendo hexpand sin que se filtre
                            // hacia el padre).
                            set_hexpand: false,
                            #[watch]
                            set_width_request: model.column_widths.get().0,
                            #[wrap(Some)]
                            set_child = &gtk::Box {
                                set_spacing: 4,
                                // ellipsize + max_width_chars — mismo
                                // motivo que en el Label "NOMBRE" (ver
                                // ese comentario grande): sin esto, este
                                // Label no puede achicarse por debajo de
                                // su texto COMPLETO sin recortar, así que
                                // si el ancho pedido (width_request del
                                // botón, o el ícono de orden cuando esta
                                // columna es la activa) alguna vez pide
                                // menos que eso, el botón termina más
                                // ANCHO de lo pedido — desalineando esta
                                // columna (y arrastrando el problema a
                                // las de la derecha) respecto de la fila.
                                gtk::Label {
                                    set_label: crate::i18n::tr("Modificado"), set_halign: gtk::Align::Start, set_hexpand: true, set_xalign: 0.0,
                                    set_ellipsize: gtk::pango::EllipsizeMode::End, set_max_width_chars: 1,
                                    // Bug real reportado (con captura):
                                    // "las columnas siguen diciendo ...",
                                    // reproducido en CUALQUIER carpeta —
                                    // confirmado con medidas reales que
                                    // esta Label quedaba con 9px de
                                    // ancho asignado SIEMPRE, sin
                                    // importar cuánto espacio le diera
                                    // el botón/columna real: max_width_
                                    // chars acá arriba no solo topa el
                                    // ancho NATURAL (lo que dice la doc
                                    // de GTK) — en la práctica también
                                    // termina topando el ancho asignado
                                    // de VERDAD si nada más le pone un
                                    // piso más alto, hexpand no alcanza
                                    // para ganarle. Mismo arreglo que ya
                                    // usan las filas de verdad (ver
                                    // entry_row.rs, "row-col-date"): un
                                    // width_request explícito que siga
                                    // el ancho real de la columna gana
                                    // por encima de ese tope.
                                    #[watch]
                                    set_width_request: model.column_widths.get().0,
                                    add_css_class: "dim-label", add_css_class: "col-head-label"
                                },
                                gtk::Image {
                                    #[watch]
                                    set_visible: model.sort_field == SortField::Modified,
                                    #[watch]
                                    set_icon_name: Some(if model.sort_ascending { "view-sort-descending-symbolic" } else { "view-sort-ascending-symbolic" }), // pedido real: el ícono estaba al revés en el tema instalado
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
                        #[name(kind_header_btn)]
                        gtk::Button {
                            add_css_class: "flat",
                            add_css_class: "column-header-btn",
                            // Ver el comentario grande en date_header_btn.
                            set_hexpand: false,
                            #[watch]
                            set_width_request: model.column_widths.get().1,
                            #[wrap(Some)]
                            set_child = &gtk::Box {
                                set_spacing: 4,
                                gtk::Label {
                                    set_label: crate::i18n::tr("Tipo"), set_halign: gtk::Align::Start, set_hexpand: true, set_xalign: 0.0,
                                    set_ellipsize: gtk::pango::EllipsizeMode::End, set_max_width_chars: 1,
                                    // Ver el comentario grande en el
                                    // Label "MODIFICADO" de acá arriba.
                                    #[watch]
                                    set_width_request: model.column_widths.get().1,
                                    add_css_class: "dim-label", add_css_class: "col-head-label"
                                },
                                gtk::Image {
                                    #[watch]
                                    set_visible: model.sort_field == SortField::Kind,
                                    #[watch]
                                    set_icon_name: Some(if model.sort_ascending { "view-sort-descending-symbolic" } else { "view-sort-ascending-symbolic" }), // pedido real: el ícono estaba al revés en el tema instalado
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
                        #[name(size_header_btn)]
                        gtk::Button {
                            add_css_class: "flat",
                            add_css_class: "column-header-btn",
                            // Ver el comentario grande en date_header_btn.
                            set_hexpand: false,
                            #[watch]
                            set_width_request: model.column_widths.get().2,
                            #[wrap(Some)]
                            set_child = &gtk::Box {
                                set_spacing: 4,
                                gtk::Label {
                                    set_label: crate::i18n::tr("Tamaño"), set_halign: gtk::Align::End, set_hexpand: true, set_xalign: 1.0,
                                    set_ellipsize: gtk::pango::EllipsizeMode::End, set_max_width_chars: 1,
                                    // Ver el comentario grande en el
                                    // Label "MODIFICADO" de acá arriba.
                                    #[watch]
                                    set_width_request: model.column_widths.get().2,
                                    add_css_class: "dim-label", add_css_class: "col-head-label"
                                },
                                gtk::Image {
                                    #[watch]
                                    set_visible: model.sort_field == SortField::Size,
                                    #[watch]
                                    set_icon_name: Some(if model.sort_ascending { "view-sort-descending-symbolic" } else { "view-sort-ascending-symbolic" }), // pedido real: el ícono estaba al revés en el tema instalado
                                },
                            },
                            connect_clicked[sender] => move |_| sender.input(AppMsg::SetSort(SortField::Size)),
                        },
                        // Columna extra elegida en el menú Columnas (sin orden ni cambio de ancho).
                        gtk::Label {
                            set_halign: gtk::Align::Start,
                            set_margin_start: 6,
                            set_ellipsize: gtk::pango::EllipsizeMode::End,
                            set_max_width_chars: 1,
                            set_width_request: vlist::EXTRA_WIDTH,
                            add_css_class: "dim-label",
                            add_css_class: "col-head-label",
                            #[watch]
                            set_visible: model.extra_shown && !model.extra_kind.is_empty(),
                            #[watch]
                            set_label: &i18n::tr_dyn(match model.extra_kind.as_str() {
                                "created" => "Creado",
                                "permissions" => "Permisos",
                                "owner" => "Propietario",
                                "path" => "Ruta",
                                "dimensions" => "Dimensiones",
                                _ => "",
                            }),
                        },
                    },

                    // Lista VIRTUALIZADA (vlist.rs): el ListView se desplaza solo
                    // dentro de su ScrolledWindow y solo arma widgets para las filas
                    // visibles. La envoltura (Box) conserva los gestos del espacio
                    // vacío: deseleccionar, goma elástica, menú de fondo y soltar.
                    #[name(list_overlay)]
                    gtk::Overlay {
                        set_vexpand: true,
                        #[watch]
                        set_visible: model.mode == Mode::Folder && model.view_mode == ViewMode::List,

                        #[wrap(Some)]
                        #[name(list_wrap_box)]
                        // VER `reparent_popover_to_active_view`: los popovers de la
                        // vista de lista se parentan a ESTA Box, nunca al ListView.
                        set_child = &gtk::Box {
                            set_orientation: gtk::Orientation::Vertical,
                            // Clic derecho en el margen lateral o debajo de la última
                            // fila: menú de fondo, con coordenadas en espacio de la lista.
                            add_controller = gtk::GestureClick {
                                set_button: 3,
                                connect_pressed[sender, entry_list = entry_list.clone()] => move |gesture, _, x, y| {
                                    let widget = gesture.widget();
                                    // Dentro de la sección de apps instaladas NO va el
                                    // menú de fondo del listado.
                                    if widget.as_ref().is_some_and(in_installed_apps_section) {
                                        return;
                                    }
                                    let (tx, ty) = widget
                                        .and_then(|w| w.translate_coordinates(&entry_list, x, y))
                                        .unwrap_or((x, y));
                                    sender.input(AppMsg::BackgroundMenuAt(tx, ty));
                                }
                            },
                            // Clic izquierdo en vacío: deseleccionar todo; arrastrar desde
                            // vacío: goma elástica (UN solo GestureDrag para las dos cosas,
                            // dos controladores separados se pisaban). Si el press cae
                            // sobre una fila, una barra de scroll o un botón de la sección
                            // de apps, se deniega para no robarle nada.
                            add_controller = gtk::GestureDrag {
                                set_button: 1,
                                connect_drag_begin[press_on_entry = list_press_on_entry.clone(), band = list_band.clone()] => move |gesture, x, y| {
                                    let Some(widget) = gesture.widget() else { return };
                                    // pick() le pregunta a GTK qué widget hay de verdad bajo el punto.
                                    let picked = widget.pick(x, y, gtk::PickFlags::DEFAULT);
                                    let on_row = picked.as_ref().is_some_and(within_file_row);
                                    let on_control = picked.as_ref().is_some_and(|w| w.ancestor(gtk::Button::static_type()).is_some() || w.ancestor(gtk::Scrollbar::static_type()).is_some() || in_installed_apps_section(w));
                                    press_on_entry.set(on_row || on_control);
                                    if press_on_entry.get() {
                                        gesture.set_state(gtk::EventSequenceState::Denied);
                                    } else {
                                        // Espacio vacío de verdad: reclamar la secuencia.
                                        gesture.set_state(gtk::EventSequenceState::Claimed);
                                        band.begin(x, y);
                                    }
                                },
                                connect_drag_update[band = list_band.clone()] => move |_, offset_x, offset_y| {
                                    band.update(offset_x, offset_y);
                                },
                                connect_drag_end[sender, band = list_band.clone(), press_on_entry = list_press_on_entry.clone()] => move |_, offset_x, offset_y| {
                                    band.end();
                                    // SOLO deseleccionar si el press arrancó en espacio vacío:
                                    // GTK emite drag-end(0,0) también cuando la secuencia se corta.
                                    if !press_on_entry.get() && offset_x.abs() < 4.0 && offset_y.abs() < 4.0 {
                                        sender.input(AppMsg::DeselectAll);
                                    }
                                },
                            },

                            // Soltar un archivo en cualquier punto del panel lo mueve a la
                            // carpeta actual (la envoltura cubre el espacio vacío de abajo).
                            add_controller = gtk::DropTarget {
                                set_actions: gtk::gdk::DragAction::MOVE | gtk::gdk::DragAction::COPY,
                                connect_enter => move |_, _, _| gtk::gdk::DragAction::MOVE,
                                connect_motion => move |_, _, _| gtk::gdk::DragAction::MOVE,
                                set_types: crate::dnd::drop_types(),
                                connect_drop[sender] => move |target, value, _, _| {
                                    let external = crate::dnd::is_external(value);
                                    let Some(path) = crate::dnd::payload_from_value(value) else { return false };
                                    if dnd::is_tab_payload(&path) {
                                        return false;
                                    }
                                    let s = sender.clone();
                                    crate::dnd::with_choice(target.widget(), external, path, "esta carpeta", move |p| s.input(AppMsg::DroppedFromSplit(p)));
                                    true
                                }
                            },

                            gtk::ScrolledWindow {
                                set_vexpand: true,
                                // Nunca scroll horizontal: la lista cabe siempre en el ancho
                                // disponible, igual que la cabecera.
                                set_hscrollbar_policy: gtk::PolicyType::Never,

                                #[local_ref]
                                entry_list -> gtk::ListView {
                                    // Márgenes a los costados: ahí cae el clic derecho de fondo.
                                    set_margin_start: 32,
                                    set_margin_end: 32,
                                    set_margin_top: 8,
                                    // Doble clic o Enter abren (un clic solo selecciona).
                                    set_single_click_activate: false,
                                    connect_activate[sender] => move |_, pos| {
                                        sender.input(AppMsg::EntryActivatedIndex(pos as i32));
                                    },
                                    // Qué panel está activo en pantalla dividida: "contains-focus"
                                    // es true con el foco en la lista o en cualquier fila.
                                    add_controller = gtk::EventControllerFocus {
                                        connect_enter => move |ctrl| {
                                            if let Some(w) = ctrl.widget() { w.add_css_class("pane-active"); }
                                        },
                                        connect_leave => move |ctrl| {
                                            if let Some(w) = ctrl.widget() { w.remove_css_class("pane-active"); }
                                        },
                                    },
                                    // Autocompletado por letra (GtkListView no lo trae). Solo
                                    // letras/dígitos sin Ctrl/Alt; el Espacio queda para la vista previa.
                                    add_controller = gtk::EventControllerKey {
                                        connect_key_pressed[sender] => move |_, key, _, state| {
                                            use gtk::gdk::ModifierType;
                                            if state.intersects(ModifierType::CONTROL_MASK | ModifierType::ALT_MASK) {
                                                return gtk::glib::Propagation::Proceed;
                                            }
                                            match key.to_unicode() {
                                                Some(' ') => gtk::glib::Propagation::Proceed,
                                                Some(ch) if !ch.is_control() => {
                                                    sender.input(AppMsg::TypeAhead(ch));
                                                    gtk::glib::Propagation::Stop
                                                }
                                                _ => gtk::glib::Propagation::Proceed,
                                            }
                                        }
                                    },
                                },
                            },
                        },
                        // Rectángulo de la goma elástica — posicionado a mano desde el
                        // GestureDrag de arriba, invisible el resto del tiempo.
                        #[name(rubber_band)]
                        add_overlay = &gtk::Box {
                            add_css_class: "rubber-band",
                            set_halign: gtk::Align::Start,
                            set_valign: gtk::Align::Start,
                            set_visible: false,
                            set_can_target: false,
                        },
                        // Estado vacío con ícono. set_can_target: false para que el clic
                        // le siga llegando al fondo (deseleccionar/menú de fondo).
                        add_overlay = &gtk::Box {
                            set_orientation: gtk::Orientation::Vertical,
                            set_spacing: 12,
                            set_halign: gtk::Align::Center,
                            set_valign: gtk::Align::Center,
                            // Sin botones (carpeta vacía) los clics pasan al fondo.
                            #[watch]
                            set_can_target: model.searching(),
                            #[watch]
                            set_visible: model.mode == Mode::Folder && model.view_mode == ViewMode::List && model.groups.is_empty(),

                            gtk::Image {
                                #[watch]
                                set_icon_name: Some(model.empty_icon()),
                                set_pixel_size: 64,
                                add_css_class: "dim-label",
                            },
                            gtk::Label {
                                #[watch]
                                set_label: &model.empty_title(),
                                set_wrap: true,
                                set_max_width_chars: 44,
                                set_justify: gtk::Justification::Center,
                                add_css_class: "dim-label",
                            },
                            gtk::Box {
                                set_spacing: 8,
                                set_halign: gtk::Align::Center,
                                #[watch]
                                set_visible: model.searching() && !model.loading,
                                gtk::Button {
                                    set_label: crate::i18n::tr("Borrar búsqueda"),
                                    connect_clicked[sender] => move |_| sender.input(AppMsg::ClearSearch),
                                },
                                gtk::Button {
                                    set_label: crate::i18n::tr("Buscar en todo el equipo"),
                                    #[watch]
                                    set_visible: model.can_search_global(),
                                    connect_clicked[sender] => move |_| sender.input(AppMsg::ToggleSearchGlobal),
                                },
                            },
                        },
                    },

                    // Grilla VIRTUALIZADA (vlist.rs, GtkGridView): mismo esquema que la
                    // lista (ver el comentario de arriba). La sección de apps instaladas
                    // no puede ser una celda más de la grilla, así que va en un panel
                    // propio debajo (con tope de alto y scroll propio).
                    #[name(grid_overlay)]
                    gtk::Overlay {
                        set_vexpand: true,
                        #[watch]
                        set_visible: model.mode == Mode::Folder && model.view_mode == ViewMode::Grid,

                        #[wrap(Some)]
                        #[name(grid_wrap_box)]
                        // VER `reparent_popover_to_active_view`: los popovers de la vista
                        // de grilla se parentan a ESTA Box, nunca al GridView.
                        set_child = &gtk::Box {
                            set_orientation: gtk::Orientation::Vertical,
                            add_controller = gtk::GestureClick {
                                set_button: 3,
                                connect_pressed[sender, grid_widget = grid_widget.clone()] => move |gesture, _, x, y| {
                                    let widget = gesture.widget();
                                    // La sección de apps instaladas no abre el menú de fondo.
                                    if widget.as_ref().is_some_and(in_installed_apps_section) {
                                        return;
                                    }
                                    let (tx, ty) = widget
                                        .and_then(|w| w.translate_coordinates(&grid_widget, x, y))
                                        .unwrap_or((x, y));
                                    sender.input(AppMsg::BackgroundMenuAt(tx, ty));
                                }
                            },
                            // Clic en vacío: deseleccionar; arrastrar desde vacío: goma
                            // elástica (misma lógica que la lista; acá se eligen las celdas
                            // cuyo rectángulo toca el área). La goma NATIVA del GridView está
                            // apagada: arranca a los 8 px y le gana a un arrastre rápido.
                            add_controller = gtk::GestureDrag {
                                set_button: 1,
                                connect_drag_begin[press_on_entry = grid_press_on_entry.clone(), band = grid_band.clone()] => move |gesture, x, y| {
                                    let Some(widget) = gesture.widget() else { return };
                                    let picked = widget.pick(x, y, gtk::PickFlags::DEFAULT);
                                    let on_cell = picked.as_ref().is_some_and(within_grid_cell);
                                    let on_control = picked.as_ref().is_some_and(|w| w.ancestor(gtk::Button::static_type()).is_some() || w.ancestor(gtk::Scrollbar::static_type()).is_some() || in_installed_apps_section(w));
                                    press_on_entry.set(on_cell || on_control);
                                    if press_on_entry.get() {
                                        gesture.set_state(gtk::EventSequenceState::Denied);
                                    } else {
                                        gesture.set_state(gtk::EventSequenceState::Claimed);
                                        band.begin(x, y);
                                    }
                                },
                                connect_drag_update[band = grid_band.clone()] => move |_, offset_x, offset_y| {
                                    band.update(offset_x, offset_y);
                                },
                                connect_drag_end[sender, band = grid_band.clone(), press_on_entry = grid_press_on_entry.clone()] => move |_, offset_x, offset_y| {
                                    band.end();
                                    // SOLO deseleccionar si el press arrancó en espacio vacío
                                    // (GTK emite drag-end(0,0) también al cortarse la secuencia).
                                    if !press_on_entry.get() && offset_x.abs() < 4.0 && offset_y.abs() < 4.0 {
                                        sender.input(AppMsg::DeselectAll);
                                    }
                                },
                            },

                            // Soltar un archivo en cualquier punto del panel lo mueve a la
                            // carpeta actual.
                            add_controller = gtk::DropTarget {
                                set_actions: gtk::gdk::DragAction::MOVE | gtk::gdk::DragAction::COPY,
                                connect_enter => move |_, _, _| gtk::gdk::DragAction::MOVE,
                                connect_motion => move |_, _, _| gtk::gdk::DragAction::MOVE,
                                set_types: crate::dnd::drop_types(),
                                connect_drop[sender] => move |target, value, _, _| {
                                    let external = crate::dnd::is_external(value);
                                    let Some(path) = crate::dnd::payload_from_value(value) else { return false };
                                    if dnd::is_tab_payload(&path) {
                                        return false;
                                    }
                                    let s = sender.clone();
                                    crate::dnd::with_choice(target.widget(), external, path, "esta carpeta", move |p| s.input(AppMsg::DroppedFromSplit(p)));
                                    true
                                }
                            },

                            // Dos formas de mostrar la grilla (ver show_grid_apps_panel): normal,
                            // virtualizada dentro de su propio ScrolledWindow; o, cuando hay
                            // "Apps y juegos instalados" (vista simple en Descargas), la grilla
                            // se muda a un ScrolledWindow que la comparte con las apps de abajo
                            // y todo se desplaza junto (sin virtualizar, como antes).
                            gtk::Box {
                                set_orientation: gtk::Orientation::Vertical,
                                set_vexpand: true,
                                    #[name(grid_scroller_plain)]
                                    gtk::ScrolledWindow {
                                        set_vexpand: true,
                                        set_hscrollbar_policy: gtk::PolicyType::Never,

                                        #[local_ref]
                                        grid_widget -> gtk::GridView {
                                            set_margin_start: GRID_MARGIN_SIDES,
                                            set_margin_end: GRID_MARGIN_SIDES,
                                            set_margin_top: 12,
                                            set_margin_bottom: 16,
                                            // Doble clic o Enter abren.
                                            set_single_click_activate: false,
                                            connect_activate[sender] => move |_, pos| {
                                                sender.input(AppMsg::EntryActivatedIndex(pos as i32));
                                            },
                                            // Indicador de panel activo (ver el de la lista).
                                            add_controller = gtk::EventControllerFocus {
                                                connect_enter => move |ctrl| {
                                                    if let Some(w) = ctrl.widget() { w.add_css_class("pane-active"); }
                                                },
                                                connect_leave => move |ctrl| {
                                                    if let Some(w) = ctrl.widget() { w.remove_css_class("pane-active"); }
                                                },
                                            },
                                            // Autocompletado por letra (ver el de la lista).
                                            add_controller = gtk::EventControllerKey {
                                                connect_key_pressed[sender] => move |_, key, _, state| {
                                                    use gtk::gdk::ModifierType;
                                                    if state.intersects(ModifierType::CONTROL_MASK | ModifierType::ALT_MASK) {
                                                        return gtk::glib::Propagation::Proceed;
                                                    }
                                                    match key.to_unicode() {
                                                        Some(' ') => gtk::glib::Propagation::Proceed,
                                                        Some(ch) if !ch.is_control() => {
                                                            sender.input(AppMsg::TypeAhead(ch));
                                                            gtk::glib::Propagation::Stop
                                                        }
                                                        _ => gtk::glib::Propagation::Proceed,
                                                    }
                                                }
                                            },
                                        },
                                    },

                                #[name(grid_scroller_apps)]
                                gtk::ScrolledWindow {
                                    set_vexpand: true,
                                    set_hscrollbar_policy: gtk::PolicyType::External,
                                    set_visible: false,

                                    #[name(grid_apps_box)]
                                    gtk::Box {
                                        set_orientation: gtk::Orientation::Vertical,

                                        #[name(installed_apps_host_grid)]
                                        gtk::Box {
                                            set_orientation: gtk::Orientation::Vertical,
                                        }
                                    }
                                },
                            },
                        },
                        #[name(rubber_band_grid)]
                        add_overlay = &gtk::Box {
                            add_css_class: "rubber-band",
                            set_halign: gtk::Align::Start,
                            set_valign: gtk::Align::Start,
                            set_visible: false,
                            set_can_target: false,
                        },
                        // Mismo estado vacío que la vista de lista (A7).
                        add_overlay = &gtk::Box {
                            set_orientation: gtk::Orientation::Vertical,
                            set_spacing: 12,
                            set_halign: gtk::Align::Center,
                            set_valign: gtk::Align::Center,
                            // Sin botones (carpeta vacía) los clics pasan al fondo.
                            #[watch]
                            set_can_target: model.searching(),
                            #[watch]
                            set_visible: model.mode == Mode::Folder && model.view_mode == ViewMode::Grid && model.groups.is_empty(),

                            gtk::Image {
                                #[watch]
                                set_icon_name: Some(model.empty_icon()),
                                set_pixel_size: 64,
                                add_css_class: "dim-label",
                            },
                            gtk::Label {
                                #[watch]
                                set_label: &model.empty_title(),
                                set_wrap: true,
                                set_max_width_chars: 44,
                                set_justify: gtk::Justification::Center,
                                add_css_class: "dim-label",
                            },
                            gtk::Box {
                                set_spacing: 8,
                                set_halign: gtk::Align::Center,
                                #[watch]
                                set_visible: model.searching() && !model.loading,
                                gtk::Button {
                                    set_label: crate::i18n::tr("Borrar búsqueda"),
                                    connect_clicked[sender] => move |_| sender.input(AppMsg::ClearSearch),
                                },
                                gtk::Button {
                                    set_label: crate::i18n::tr("Buscar en todo el equipo"),
                                    #[watch]
                                    set_visible: model.can_search_global(),
                                    connect_clicked[sender] => move |_| sender.input(AppMsg::ToggleSearchGlobal),
                                },
                            },
                        },
                    },

                    // Papelera: barra de acciones propia (Vaciar apartado de Borrar), las mismas
                    // columnas que la lista y un aviso cuando no hay nada.
                    #[name(trash_box)]
                    gtk::Box {
                        set_orientation: gtk::Orientation::Vertical,
                        #[watch]
                        set_visible: model.mode == Mode::Trash,

                        gtk::Box {
                            set_orientation: gtk::Orientation::Horizontal,
                            set_spacing: 8,
                            add_css_class: "trash-actions",

                            gtk::Button {
                                #[wrap(Some)]
                                set_child = &gtk::Box {
                                    set_orientation: gtk::Orientation::Horizontal,
                                    set_spacing: 8,
                                    gtk::Image { set_icon_name: Some("edit-undo-symbolic") },
                                    gtk::Label { set_label: crate::i18n::tr("Restaurar"), set_ellipsize: gtk::pango::EllipsizeMode::End },
                                },
                                set_tooltip_text: Some(crate::i18n::tr("Restaurar seleccionados")),
                                #[watch]
                                set_sensitive: !model.trash_entries.widget().selected_rows().is_empty(),
                                connect_clicked[sender] => move |_| sender.input(AppMsg::RestoreSelectedTrash),
                            },
                            gtk::Button {
                                #[wrap(Some)]
                                set_child = &gtk::Box {
                                    set_orientation: gtk::Orientation::Horizontal,
                                    set_spacing: 8,
                                    gtk::Image { set_icon_name: Some("edit-delete-symbolic") },
                                    gtk::Label { set_label: crate::i18n::tr("Borrar"), set_ellipsize: gtk::pango::EllipsizeMode::End },
                                },
                                set_tooltip_text: Some(crate::i18n::tr("Eliminar para siempre")),
                                #[watch]
                                set_sensitive: !model.trash_entries.widget().selected_rows().is_empty(),
                                connect_clicked[sender] => move |_| sender.input(AppMsg::ConfirmDeleteSelectedTrashForever),
                            },
                            gtk::Box { set_hexpand: true, set_width_request: 24 },
                            gtk::Button {
                                #[wrap(Some)]
                                set_child = &gtk::Box {
                                    set_orientation: gtk::Orientation::Horizontal,
                                    set_spacing: 8,
                                    gtk::Image { set_icon_name: Some("user-trash-symbolic") },
                                    gtk::Label { set_label: crate::i18n::tr("Vaciar papelera"), set_ellipsize: gtk::pango::EllipsizeMode::End },
                                },
                                add_css_class: "destructive-action",
                                #[watch]
                                set_sensitive: !model.trash_entries.is_empty() || model.trash_orphans > 0 || !model.search_query.trim().is_empty(),
                                connect_clicked[sender] => move |_| sender.input(AppMsg::ConfirmEmptyTrash),
                            },
                            // La barra de comandos no está en la Papelera: lo general queda acá.
                            #[name(trash_more_btn)]
                            gtk::MenuButton {
                                set_icon_name: "view-more-symbolic",
                                set_tooltip_text: Some(crate::i18n::tr("Más opciones")),
                                add_css_class: "flat",
                            },
                        },

                        gtk::Label {
                            add_css_class: "trash-note",
                            set_wrap: true,
                            set_xalign: 0.0,
                            #[watch]
                            set_visible: model.trash_orphans > 0,
                            #[watch]
                            set_label: &i18n::tr_dyn(&format!("Hay {} archivos sueltos sin información de origen. Vaciar la papelera también los borra.", model.trash_orphans)),
                        },

                        gtk::Box {
                            set_orientation: gtk::Orientation::Horizontal,
                            add_css_class: "entry-row-cell",
                            add_css_class: "trash-head",
                            #[watch]
                            set_visible: !model.trash_entries.is_empty(),

                            gtk::Label { set_label: crate::i18n::tr("Nombre"), set_xalign: 0.0, set_hexpand: true, add_css_class: "dim-label", add_css_class: "col-head-label" },
                            gtk::Label {
                                set_label: crate::i18n::tr("Eliminado"), set_xalign: 0.0, set_margin_start: 6, set_ellipsize: gtk::pango::EllipsizeMode::End, set_max_width_chars: 1,
                                #[watch]
                                set_width_request: model.column_widths.get().0,
                                #[watch]
                                set_visible: model.trash_columns.get().0,
                                add_css_class: "dim-label", add_css_class: "col-head-label",
                            },
                            gtk::Label {
                                set_label: crate::i18n::tr("Tipo"), set_xalign: 0.0, set_margin_start: 6, set_ellipsize: gtk::pango::EllipsizeMode::End, set_max_width_chars: 1,
                                #[watch]
                                set_width_request: model.column_widths.get().1,
                                #[watch]
                                set_visible: model.trash_columns.get().1,
                                add_css_class: "dim-label", add_css_class: "col-head-label",
                            },
                            gtk::Label {
                                set_label: crate::i18n::tr("Tamaño"), set_xalign: 1.0, set_margin_start: 6, set_ellipsize: gtk::pango::EllipsizeMode::End, set_max_width_chars: 1,
                                #[watch]
                                set_width_request: model.column_widths.get().2,
                                add_css_class: "dim-label", add_css_class: "col-head-label",
                            },
                            gtk::Box { set_width_request: trash_row::RESTORE_WIDTH + 6 },
                        },

                        gtk::Overlay {
                            set_vexpand: true,

                            #[wrap(Some)]
                            set_child = &gtk::ScrolledWindow {
                                set_vexpand: true,
                                set_hscrollbar_policy: gtk::PolicyType::Never,

                                #[local_ref]
                                trash_list -> gtk::ListBox {
                                    set_selection_mode: gtk::SelectionMode::Multiple,
                                    // Aire a los costados — "clic a los lados
                                    // para deseleccionar" (pedido real). El
                                    // clic en el fondo lo resuelve el
                                    // GestureClick de más abajo.
                                    set_margin_start: 16,
                                    set_margin_end: 16,
                                    set_margin_top: 4,
                                    set_margin_bottom: 8,

                                    add_controller = gtk::GestureClick {
                                        set_button: 1,
                                        connect_pressed[sender] => move |gesture, _, _x, y| {
                                            // Solo si el clic cayó en el FONDO
                                            // (ninguna fila debajo del punto).
                                            let Some(list) = gesture.widget().and_then(|w| w.downcast::<gtk::ListBox>().ok()) else { return };
                                            if list.row_at_y(y as i32).is_none() {
                                                list.unselect_all();
                                                sender.input(AppMsg::TrashSelectionChanged);
                                            }
                                        },
                                    },
                                }
                            },

                            add_overlay = &gtk::Box {
                                set_orientation: gtk::Orientation::Vertical,
                                set_spacing: 10,
                                set_halign: gtk::Align::Center,
                                set_valign: gtk::Align::Center,
                                set_margin_all: 24,
                                set_can_target: false,
                                #[watch]
                                set_visible: model.trash_entries.is_empty(),

                                gtk::Image {
                                    set_icon_name: Some("user-trash-symbolic"),
                                    set_pixel_size: 64,
                                    add_css_class: "dim-label",
                                },
                                gtk::Label {
                                    set_wrap: true,
                                    set_justify: gtk::Justification::Center,
                                    add_css_class: "trash-empty-title",
                                    #[watch]
                                    set_label: crate::i18n::tr(if model.search_query.trim().is_empty() { "La papelera está vacía" } else { "Nada en la papelera coincide con la búsqueda" }),
                                },
                            },
                        },
                    }
                    }, // cierra el Box de start_child

                    // Sin end_child (None) cuando split_view está apagado
                    // — así el Paned queda sin partir nada, ancho completo
                    // para el panel principal (nada de una manija de
                    // resize fantasma ocupando espacio de más).
                    #[watch]
                    set_end_child: if model.split_view { Some(model.split_pane.widget()) } else { None },
                    // Habilita el CSS de arriba (.split-active
                    // .pane-active) SOLO durante pantalla dividida — ver
                    // el comentario grande junto a esa regla.
                    #[watch]
                    set_css_classes: if model.split_view { &["split-active"] } else { &[] },
                    }, // cierra content_paned
                    gtk::Revealer {
                        set_transition_type: gtk::RevealerTransitionType::SlideLeft,
                        set_transition_duration: 110,
                        #[watch]
                        set_reveal_child: model.info_visible,
                        #[wrap(Some)]
                        set_child = &gtk::Box {
                            add_css_class: "info-panel-host",
                            append: &model.info_panel.root,
                        },
                    },
                    }, // cierra el Box del contenido + panel de información
                }, // cierra el Paned sidebar/contenido (ver comentario grande más arriba)

                    #[name(welcome_host)]
                    add_overlay = &gtk::Box {
                        set_visible: false,
                        set_hexpand: true,
                        set_vexpand: true,
                    },

                    #[name(toast_stack)]
                    add_overlay = &gtk::Box {
                        set_orientation: gtk::Orientation::Vertical,
                        set_halign: gtk::Align::Center,
                        set_valign: gtk::Align::End,

                        // Aviso de error: lee model.error en cualquier vista y se cierra a mano.
                        #[name(error_revealer)]
                        gtk::Revealer {
                            // Sin esto una tarjeta toma el ancho de otra (aun oculta) y su X queda lejos del borde.
                            set_halign: gtk::Align::Center,
                            set_transition_type: gtk::RevealerTransitionType::SlideUp,
                            set_transition_duration: 140,
                            #[watch]
                            set_reveal_child: model.error.is_some(),
                            gtk::Box {
                                add_css_class: "toast",
                                add_css_class: "toast-error",
                                set_orientation: gtk::Orientation::Horizontal,
                                set_spacing: 14,

                                gtk::Image {
                                    set_icon_name: Some("dialog-warning-symbolic"),
                                    set_valign: gtk::Align::Center,
                                    add_css_class: "toast-icon",
                                },
                                gtk::Label {
                                    #[watch]
                                    set_label: &helpers::friendly_error(&i18n::tr_dyn(model.error.as_deref().unwrap_or(""))),
                                    set_wrap: true,
                                    set_wrap_mode: gtk::pango::WrapMode::WordChar,
                                    set_max_width_chars: 64,
                                    set_xalign: 0.0,
                                    set_hexpand: true,
                                    set_selectable: true,
                                },
                                gtk::Button {
                                    add_css_class: "flat",
                                    add_css_class: "toast-close",
                                    set_icon_name: "window-close-symbolic",
                                    set_valign: gtk::Align::Center,
                                    set_tooltip_text: Some(crate::i18n::tr("Cerrar")),
                                    connect_clicked[sender] => move |_| sender.input(AppMsg::DismissError),
                                },
                            },
                        },

                        // Aviso positivo: se cierra solo (ver AppMsg::ShowNotice).
                        #[name(notice_revealer)]
                        gtk::Revealer {
                            set_halign: gtk::Align::Center,
                            set_transition_type: gtk::RevealerTransitionType::SlideUp,
                            set_transition_duration: 140,
                            #[watch]
                            set_reveal_child: model.notice.is_some(),
                            gtk::Box {
                                add_css_class: "toast",
                                add_css_class: "toast-ok",
                                set_orientation: gtk::Orientation::Horizontal,
                                set_spacing: 14,

                                gtk::Image {
                                    set_icon_name: Some("object-select-symbolic"),
                                    set_valign: gtk::Align::Center,
                                    add_css_class: "toast-icon",
                                },
                                gtk::Label {
                                    #[watch]
                                    set_label: &i18n::tr_dyn(model.notice.as_deref().unwrap_or("")),
                                    set_hexpand: true,
                                    set_wrap: true,
                                    set_wrap_mode: gtk::pango::WrapMode::WordChar,
                                    set_max_width_chars: 64,
                                    set_xalign: 0.0,
                                },
                                gtk::Button {
                                    add_css_class: "flat",
                                    add_css_class: "toast-close",
                                    set_icon_name: "window-close-symbolic",
                                    set_valign: gtk::Align::Center,
                                    set_tooltip_text: Some(crate::i18n::tr("Cerrar")),
                                    connect_clicked[sender] => move |_| sender.input(AppMsg::DismissNotice),
                                },
                            },
                        },
                    },
                },

                    // Barra de estado — pedido real: "abajo donde dice
                    // 'N elementos', di la cantidad de archivos, de
                    // carpetas y el tamaño completo de la carpeta". Ancho
                    // completo (afuera de content_paned, no adentro del
                    // panel principal) para que se vea igual con o sin
                    // pantalla dividida prendida. El tamaño suma solo los
                    // ARCHIVOS visibles en esta carpeta, sin bajar
                    // recursivo a lo que haya adentro de cada subcarpeta
                    // (eso es trabajo del analizador de espacio en disco
                    // aparte — una barra de estado tiene que responder al
                    // toque, no quedarse calculando).
                    // Barra propia (papel + línea divisoria arriba, de
                    // punta a punta) en vez de solo texto flotando sobre
                    // el fondo — pedido real, con captura, comparando
                    // contra la maqueta (mw-statusbar: dos mitades,
                    // conteo general a la izquierda y selección actual a
                    // la derecha — esto último no existía antes acá).
                    // Entra/sale deslizándose, no de golpe.
                    gtk::Revealer {
                        set_transition_type: gtk::RevealerTransitionType::SlideUp,
                        set_transition_duration: 110,
                        #[watch]
                        set_reveal_child: model.op_progress.is_some(),
                        #[wrap(Some)]
                        set_child = &gtk::Box {
                            set_orientation: gtk::Orientation::Vertical,
                            set_spacing: 0,

                            gtk::Box {
                            set_orientation: gtk::Orientation::Horizontal,
                            set_spacing: 10,
                            add_css_class: "statusbar",

                            gtk::Label {
                                #[watch]
                                set_label: &i18n::tr_dyn(&model.progress_text()),
                                add_css_class: "tabular-data",
                                set_halign: gtk::Align::Start,
                                set_ellipsize: gtk::pango::EllipsizeMode::Middle,
                                set_width_chars: 28,
                                set_max_width_chars: 90,
                            },
                            gtk::ProgressBar {
                                set_hexpand: true,
                                set_valign: gtk::Align::Center,
                                #[watch]
                                set_fraction: model.op_progress.as_ref().map(|p| p.fraction()).unwrap_or(0.0),
                            },
                            gtk::Button {
                                add_css_class: "flat",
                                // 7z no se puede pausar a mitad de archivo: ahí el botón no aparece.
                                #[watch]
                                set_visible: model.op_progress.as_ref().is_some_and(|p| !p.percent_mode.load(std::sync::atomic::Ordering::Relaxed)),
                                #[watch]
                                set_label: if model.op_progress.as_ref().is_some_and(|p| p.is_paused()) { crate::i18n::tr("Reanudar") } else { crate::i18n::tr("Pausar") },
                                connect_clicked[sender] => move |_| sender.input(AppMsg::PauseOperation),
                            },
                            gtk::Button {
                                set_label: crate::i18n::tr("Cancelar"),
                                add_css_class: "flat",
                                connect_clicked[sender] => move |_| sender.input(AppMsg::CancelOperation),
                            },
                            },

                            #[local_ref]
                            queue_box_ref -> gtk::Box {
                                add_css_class: "statusbar",
                                #[watch]
                                set_visible: !model.op_queue.is_empty(),
                            },
                        },
                    },
                    gtk::Box {
                        set_orientation: gtk::Orientation::Horizontal,
                        add_css_class: "statusbar",
                        // Pedido real (2ª vuelta): "en la papelera, deja la
                        // barra inferior que da info" — antes se escondía
                        // entera en modo Papelera; status_text()/
                        // selection_status_text() ya saben responder para
                        // ese modo, así que la barra queda SIEMPRE visible.
                        set_visible: true,

                        gtk::Label {
                            #[watch]
                            set_label: &model.status_label_text(),
                            add_css_class: "tabular-data",
                            set_halign: gtk::Align::Start,
                            set_hexpand: true,
                            set_ellipsize: gtk::pango::EllipsizeMode::End,
                        },
                        gtk::Label {
                            #[watch]
                            set_label: &i18n::tr_dyn(&model.selection_status_text()),
                            add_css_class: "tabular-data",
                            set_halign: gtk::Align::End,
                            set_ellipsize: gtk::pango::EllipsizeMode::Start,
                        },
                    },
                } // cierra el Box vertical de más afuera (barra de herramientas / Paned sidebar+contenido / barra de estado)
        }
    }

    fn init(init_path: Self::Init, root: Self::Root, sender: ComponentSender<Self>) -> ComponentParts<Self> {
        startup_mark("init: inicio");
        preferences::apply_theme(&preferences::load().theme);
        startup_mark("init: tema aplicado");
        app_icon::install_taskbar_icon_best_effort();
        root.set_icon_name(Some("waypoint-explorer"));
        helpers::track_keyboard_focus(root.upcast_ref());
        popmenu::install();
        // CSS propio — la medallita de "archivos agrupados" (ver
        // entry_row.rs/grid_entry_row.rs) más un repaso de estilo real
        // (pedido: "se ve demasiado del sistema, estilizala"): la barra de
        // título propia sin la sombra/degradé por defecto de GtkHeaderBar,
        // y las pestañas como "pastillas" redondeadas de verdad en vez de
        // depender de .linked (que highlighteaba mal el borde izquierdo de
        // la primera pestaña — bug real reportado: "se corta la caja a la
        // izquierda"). Todo con colores con nombre que ya trae GTK4
        // (@waypoint_accent, etc) — se adapta solo a cualquier tema/paleta
        // activa, no son colores fijos a mano.
        // El CSS es de toda la app: con varias ventanas en el proceso se instala una sola vez.
        thread_local! { static CSS_INSTALLED: Cell<bool> = const { Cell::new(false) }; }
        let css_first = !CSS_INSTALLED.with(|c| c.replace(true));
        let css = gtk::CssProvider::new();
        let is_dark_now = preferences::theme_is_dark();
        if css_first {
            kwin::keep_dialogs_off_taskbar();
            css.load_from_data(&full_css(is_dark_now));
            if let Some(display) = gtk::gdk::Display::default() {
                gtk::style_context_add_provider_for_display(&display, &css, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION);
            }
        }
        preferences::apply_highlight_style(&preferences::load().highlight_style);
        {
            let p = preferences::load();
            preferences::apply_reduce_motion(p.reduce_motion);
            preferences::apply_high_contrast(p.high_contrast);
        }
        // Recargar la paleta propia (@waypoint_bg/paper/hair, ver
        // theme_prefix) cada vez que cambia claro/oscuro EN VIVO — tanto
        // por el selector de Apariencia de la app (preferences::apply_theme
        // toca esta misma propiedad de GtkSettings) como por KDE cambiando
        // el esquema de color del sistema mientras la app ya está abierta
        // (con "Sistema" elegido en Apariencia). Sin esto, la primera carga
        // quedaba bien pero un cambio de tema en caliente dejaba las
        // superficies propias (headerbar/sidebar/toolbar) con la paleta
        // vieja, mientras el resto de la ventana (chrome nativo, texto) sí
        // saltaba al nuevo esquema — dos paletas mezcladas a la vez.
        if css_first {
            preferences::follow_theme_changes(&css);
        }
        let dirs = waypoint_core::user_dirs::get_user_dirs();
        let home = dirs.home.clone();
        let startup_prefs = preferences::load();
        format::set_date_format(&startup_prefs.date_format);
        waypoint_core::icon_resolve::set_thumbnail_policy(!startup_prefs.thumbnails_off, startup_prefs.thumb_max_mb as u64);
        vlist::set_compact(startup_prefs.compact_grid);
        vlist::set_count_hidden(startup_prefs.show_hidden);
        shortcuts::reload(&startup_prefs.shortcuts);
        vlist::set_extra(&startup_prefs.extra_column, !startup_prefs.extra_column.is_empty());
        grouping::set(grouping::GroupBy::from_code(&startup_prefs.group_by));
        // Limpia el cache de tamaños de la papelera (queda con carpetas que ya no están).
        std::thread::spawn(|| {
            let n = fs_ops::prune_trash_directorysizes();
            if n > 0 {
                eprintln!("waypoint: papelera: {n} líneas viejas quitadas de directorysizes");
            }
        });
        // Vaciado automático de la papelera por antigüedad (en segundo plano).
        if startup_prefs.trash_auto_empty_days > 0 {
            let days = startup_prefs.trash_auto_empty_days;
            std::thread::spawn(move || {
                if let Ok(n) = fs_ops::purge_trash_older_than(days) {
                    if n > 0 {
                        eprintln!("waypoint: papelera: {n} ítems con más de {days} días eliminados");
                    }
                }
            });
        }
        // Pedido real (revisión de comodidad): "el tamaño de la ventana
        // no se recuerda al reiniciar" — set_default_width/height en el
        // view! de abajo son solo el valor de la PRIMERA vez que se
        // arranca sin ningún prefs.json todavía; achicando/agrandando
        // acá antes de mostrar la ventana no se nota ningún salto
        // visual. Maximizado se aplica recién al final de init() (ver
        // root.maximize() más abajo) — se necesita que la ventana ya
        // tenga su tamaño puesto primero.
        let (win_w, win_h) = screenfit::size(None, startup_prefs.window_width.max(400), startup_prefs.window_height.max(300));
        root.set_default_size(win_w, win_h);
        screenfit::watch(root.upcast_ref());
        let startup_maximized = startup_prefs.window_maximized;
        let busy_flag: Rc<Cell<bool>> = Rc::new(Cell::new(false));
        // Carpeta real donde arranca ESTA ventana — si vino un argumento
        // de línea de comandos válido, esa; si no, la carpeta elegida en
        // Preferencias (pedido real: "permite en config elegir en qué
        // carpeta uno quiere que se abra el explorador de
        // predeterminado") si existe todavía; si tampoco, Inicio.
        let preferred_startup = Some(startup_prefs.startup_folder.clone())
            .filter(|p| !p.is_empty() && std::path::Path::new(p).is_dir());
        // Pedido real (revisión de comodidad): "las pestañas abiertas no
        // se restauran entre sesiones" — antes solo volvía startup_folder
        // (una sola carpeta fija), perdiendo el set real de pestañas que
        // el usuario tenía. Si vino un argumento de línea de comandos
        // puntual (init_path — abrir ESTA carpeta desde "Abrir con..." o
        // Meta+E), eso manda solo: abrir una carpeta puntual no debería
        // arrastrar de vuelta un set de pestañas viejo. Las rutas
        // guardadas que ya no existen se descartan en silencio (mismo
        // criterio "mejor esfuerzo" del resto de la app) — si eso deja
        // la lista vacía, cae al mismo fallback preferred_startup/Inicio
        // de siempre.
        // Un archivo como argumento: un comprimido se abre por dentro; cualquier otro, su carpeta
        // con él seleccionado (antes se abría Inicio sin decir nada).
        let (init_path, init_select) = helpers::location_for_argument(init_path);
        let remote_start = init_path.clone().filter(|p| fs_ops::is_remote_uri(p));
        let restored_tabs: Vec<String> = if init_path.is_none() && startup_prefs.restore_tabs {
            startup_prefs.open_tabs.iter().filter(|p| helpers::restorable_tab(p)).cloned().collect()
        } else {
            Vec::new()
        };
        let initial_tabs: Vec<TabState> = if restored_tabs.is_empty() {
            let single = init_path
                .filter(|p| p == "Papelera" || std::path::Path::new(p).is_dir() || waypoint_core::archive::parse_virtual_path(p).is_some())
                .or(preferred_startup)
                .unwrap_or_else(|| home.clone());
            vec![TabState { path: single, back: Vec::new(), forward: Vec::new() }]
        } else {
            restored_tabs.iter().map(|p| TabState { path: p.clone(), back: Vec::new(), forward: Vec::new() }).collect()
        };
        let initial_active_tab = startup_prefs.active_tab_index.min(initial_tabs.len() - 1);
        let start_path = initial_tabs[initial_active_tab].path.clone();

        let open_tabs_snapshot: Rc<RefCell<(Vec<String>, usize)>> = Rc::new(RefCell::new((initial_tabs.iter().map(|t| t.path.clone()).collect(), initial_active_tab)));

        // Guarda tamaño/maximizado y las pestañas abiertas al cerrar — no
        // en cada resize/navegación (no hace falta persistir a mitad de
        // un arrastre de esquina, y open_tabs_snapshot ya se mantiene al
        // día solo — ver el final de load()). El resto de las
        // preferencias (orden, columnas, zoom, vista) ya se guardan solas
        // apenas cambian (ver ToggleColModified/SetSort/ZoomSettled/
        // SetViewMode más abajo), así que leer de nuevo acá y solo pisar
        // estos campos no pierde nada de lo que se haya tocado durante la
        // sesión.
        {
            let root_for_close = root.clone();
            let busy_flag = busy_flag.clone();
            let open_tabs_snapshot = open_tabs_snapshot.clone();
            // force_close: se prende justo antes de pedir el cierre de
            // vuelta desde el botón "Salir igual" del diálogo de abajo —
            // sin esto, ese segundo close() volvería a entrar acá con
            // busy_flag todavía en true y mostraría el mismo diálogo de
            // nuevo en bucle.
            let force_close: Rc<Cell<bool>> = Rc::new(Cell::new(false));
            root.connect_close_request(move |_| {
                // Pedido real (revisión de comodidad): "cerrar la
                // ventana a mitad de una copia la mata en silencio,
                // dejando una copia a medias" — sin este chequeo, la
                // única señal de que algo seguía corriendo era la barra
                // de estado (ver busy_label/status_text), que nadie mira
                // al apretar la X.
                if busy_flag.get() && !force_close.get() {
                    let root2 = root_for_close.clone();
                    let force_close2 = force_close.clone();
                    dialogs::confirm(
                        &root_for_close,
                        "Operación en curso",
                        "Hay una copia o un movimiento en curso. ¿Salir igual?",
                        "Salir igual",
                        true,
                        move || {
                            force_close2.set(true);
                            root2.close();
                        },
                    );
                    return gtk::glib::Propagation::Stop;
                }
                let mut p = preferences::load();
                let (w, h) = (root_for_close.default_width(), root_for_close.default_height());
                p.window_maximized = root_for_close.is_maximized();
                if !p.window_maximized && w > 0 && h > 0 {
                    p.window_width = w;
                    p.window_height = h;
                }
                let (tabs, active) = open_tabs_snapshot.borrow().clone();
                p.open_tabs = tabs;
                p.active_tab_index = active;
                preferences::save(&p);
                gtk::glib::Propagation::Proceed
            });
        }

        let sidebar = SidebarModel::builder()
            .launch(dirs)
            .forward(sender.input_sender(), |out| match out {
                SidebarOutput::Navigate(p) => AppMsg::Navigate(p),
                SidebarOutput::OpenTrash => AppMsg::OpenTrash,
                SidebarOutput::Drop(payload, dest) => AppMsg::DroppedOnPath(dest, payload),
                SidebarOutput::Trash(paths) => AppMsg::DeleteFromOutside(paths),
                SidebarOutput::Error(e) => AppMsg::ServiceFailed(e),
                SidebarOutput::ConnectServer => AppMsg::ConnectServer,
                SidebarOutput::NewTab(p) => AppMsg::NewTabBackground(p),
                SidebarOutput::NewWindow(p) => AppMsg::OpenWindowAt(p),
                SidebarOutput::OpenTerminal(p) => AppMsg::OpenTerminalAt(p),
                SidebarOutput::CopyPath(p) => AppMsg::CopyText(p),
                SidebarOutput::Properties(p) => AppMsg::PropertiesOf(p),
                SidebarOutput::EmptyTrash => AppMsg::ConfirmEmptyTrash,
            });

        // .forward (no .detach) en las dos — necesario para que soltar un
        // archivo arrastrado ENCIMA de una fila-carpeta (ver el
        // DropTarget nuevo en entry_row.rs/grid_entry_row.rs) refresque
        // el listado después de moverlo de verdad.
        // Lista principal virtualizada (vlist.rs).
        let column_widths: ColumnWidths = Rc::new(Cell::new((uiscale::px(140), uiscale::px(128), uiscale::px(104))));
        let column_visible: std::rc::Rc<std::cell::Cell<(bool, bool, bool)>> = Rc::new(Cell::new((startup_prefs.col_modified_visible, startup_prefs.col_kind_visible, startup_prefs.col_size_visible)));
        let date_size_group = gtk::SizeGroup::new(gtk::SizeGroupMode::Horizontal);
        let kind_size_group = gtk::SizeGroup::new(gtk::SizeGroupMode::Horizontal);
        let size_size_group = gtk::SizeGroup::new(gtk::SizeGroupMode::Horizontal);
        let grid_list = {
            let s_ctx = sender.clone();
            let s_out = sender.input_sender().clone();
            vlist::FileList::new(
                vlist::ListContext {
                    column_widths: column_widths.clone(),
                    column_visible: column_visible.clone(),
                    date_group: gtk::SizeGroup::new(gtk::SizeGroupMode::Horizontal),
                    kind_group: gtk::SizeGroup::new(gtk::SizeGroupMode::Horizontal),
                    size_group: gtk::SizeGroup::new(gtk::SizeGroupMode::Horizontal),
                    on_context: Rc::new(move |pos, x, y| s_ctx.input(AppMsg::ContextMenuAt(pos as i32, x, y))),
                    on_output: std::sync::Arc::new(move |out| {
                        let _ = s_out.send(match out {
                            vlist::RowOutput::OpenFolder(p) => AppMsg::Navigate(p),
                            vlist::RowOutput::NewTab(p) => AppMsg::NewTabBackground(p),
                            vlist::RowOutput::Drop(payload, dest) => AppMsg::DroppedOnPath(dest, payload),
                        });
                    }),
                },
                48,
                vlist::Kind::Grid,
            )
        };
        let list_widget = {
            let s_ctx = sender.clone();
            let s_out = sender.input_sender().clone();
            vlist::FileList::new(
                vlist::ListContext {
                    column_widths: column_widths.clone(),
                    column_visible: column_visible.clone(),
                    date_group: date_size_group.clone(),
                    kind_group: kind_size_group.clone(),
                    size_group: size_size_group.clone(),
                    on_context: Rc::new(move |pos, x, y| s_ctx.input(AppMsg::ContextMenuAt(pos as i32, x, y))),
                    on_output: std::sync::Arc::new(move |out| {
                        let _ = s_out.send(match out {
                            vlist::RowOutput::OpenFolder(p) => AppMsg::Navigate(p),
                            vlist::RowOutput::NewTab(p) => AppMsg::NewTabBackground(p),
                            vlist::RowOutput::Drop(payload, dest) => AppMsg::DroppedOnPath(dest, payload),
                        });
                    }),
                },
                20,
                vlist::Kind::List,
            )
        };
        list_widget.set_grouping(grouping::GroupBy::from_code(&startup_prefs.group_by));
        let trash_entries: FactoryVecDeque<TrashRow> = FactoryVecDeque::builder()
            .launch(gtk::ListBox::new())
            .forward(sender.input_sender(), |out| match out {
                TrashRowOutput::Restore(entry) => AppMsg::RestoreTrashItem(entry),
                TrashRowOutput::SelectionChanged => AppMsg::TrashSelectionChanged,
            });
        let context_popover = gtk::Popover::new();
        context_popover.set_has_arrow(true);
        let open_with_popover = gtk::Popover::new();
        open_with_popover.set_has_arrow(true);
        // Con muchas apps la lista se salía de la pantalla: entra con desplazamiento, como los menús.
        let open_with_host = gtk::Box::new(gtk::Orientation::Vertical, 0);
        helpers::set_scrollable_menu(&open_with_popover, &open_with_host);
        let background_popover = gtk::Popover::new();

        // Vista simple compartida — el panel dividido aplica el mismo
        // filtro de ruido que el principal (ver split_pane.rs).
        let split_pane_controller = SplitPaneModel::builder().launch(home.clone()).forward(sender.input_sender(), |out| match out {
                split_pane::SplitPaneOutput::Open(p) => AppMsg::Navigate(p),
                split_pane::SplitPaneOutput::NewTab(p) => AppMsg::NewTabBackground(p),
                split_pane::SplitPaneOutput::Transfer(paths, copy) => AppMsg::FromOtherPane(paths, copy),
                split_pane::SplitPaneOutput::Delete(paths) => AppMsg::DeleteFromOutside(paths),
                split_pane::SplitPaneOutput::DeleteForever(paths) => AppMsg::DeleteNoTrashAsk(paths),
                split_pane::SplitPaneOutput::Create(dir, name, is_dir) => AppMsg::CreateInOtherPane(dir, name, is_dir),
                split_pane::SplitPaneOutput::CopyText(text) => AppMsg::CopyText(text),
                split_pane::SplitPaneOutput::Error(e) => AppMsg::ServiceFailed(e),
                split_pane::SplitPaneOutput::Rename(path, name) => AppMsg::RenameInOtherPane(path, name),
                split_pane::SplitPaneOutput::Clip(paths, cut) => AppMsg::ClipFromOtherPane(paths, cut),
                split_pane::SplitPaneOutput::Paste(dest) => AppMsg::PasteInOtherPane(dest),
                split_pane::SplitPaneOutput::Drop(payload, dest) => AppMsg::DroppedOnPath(dest, payload),
            });
        split_pane_controller.emit(split_pane::SplitPaneMsg::SetSimpleMode(startup_prefs.simple_mode));
        split_pane_controller.emit(split_pane::SplitPaneMsg::SetViewGrid(startup_prefs.view_mode == "grid"));
        // Puente del desarme de la goma nativa de la grilla (ver el
        // EventControllerLegacy `mode_defuser` más abajo): rutas
        // seleccionadas al momento del press, re-seleccionadas por la
        // celda/el arrastre propio después del pase a SINGLE.
        // Estado del ciclo F2 del renombrado — Rc compartido entre el
        // controlador de teclado del Entry (init) y start_rename.
        let rename_sel_state: std::rc::Rc<std::cell::Cell<u8>> = std::rc::Rc::new(std::cell::Cell::new(0));
        let rename_hidden_label: std::rc::Rc<std::cell::RefCell<Option<gtk::Widget>>> = std::rc::Rc::new(std::cell::RefCell::new(None));

        let mut model = AppModel {
            sidebar,
            current_path: start_path.clone(),
            error: None,
            theme_pref: startup_prefs.theme,
            winbtn_pref: startup_prefs.window_buttons,
            back: Vec::new(),
            forward: Vec::new(),
            tabs: initial_tabs,
            closed_tabs: Vec::new(),
            active_tab: initial_active_tab,
            tab_bar_host: gtk::Box::new(gtk::Orientation::Horizontal, 2),
            tab_close_hint: Cell::new(None),
            tab_indicator: gtk::Box::new(gtk::Orientation::Horizontal, 0), // placeholder, se reemplaza tras view_output!()
            tab_ind_pos: Rc::new(Cell::new((f64::NAN, 0.0))),
            tab_ind_gen: Rc::new(Cell::new(0)),
            breadcrumb_host: gtk::Box::new(gtk::Orientation::Horizontal, 2), // placeholder — reemplazado abajo, ver comentario cerca de view_output!()
            path_entry_widget: gtk::Entry::new(), // placeholder — reemplazado abajo, ver comentario cerca de view_output!()
            search_entry_widget: gtk::SearchEntry::new(), // ídem
            path_edit_mode: false,
            context_menu: context_menu::ContextMenu::new(&context_popover, &sender),
            paste_dest: None,
            context_popover,
            back_menu: gtk::Popover::new(),
            fwd_menu: gtk::Popover::new(),
            context_idx: None,
            bg_service_host: gtk::Box::new(gtk::Orientation::Vertical, 2),
            open_with_popover,
            open_with_host,
            background_popover,
            context_pos: (0.0, 0.0),
            background_pos: (0.0, 0.0),
            list_widget,
            grid_list,
            // Pedido real: recordar vista simple/ocultos/lista-o-grilla
            // entre sesiones — antes siempre arrancaba en los defaults
            // (ViewMode::List, false, false) sin importar qué había
            // dejado el usuario la vez anterior.
            // WAYPOINT_DEBUG_GRID fuerza la grilla para medir columnas.
            view_mode: if std::env::var("WAYPOINT_DEBUG_GRID").is_ok() || startup_prefs.view_mode == "grid" { ViewMode::Grid } else { ViewMode::List },
            groups: Vec::new(),
            load_flat_entries: Vec::new(),
            notice: None,
            busy_label: None,
            busy_flag,
            open_tabs_snapshot,
            notice_gen: std::rc::Rc::new(std::cell::Cell::new(0)),
            recursive_total_size: None,
            load_failed: None,
            focus_view_after_load: true,
            split_pane: split_pane_controller,
            split_view: false,
            mode: Mode::Folder,
            trash_entries,
            window: root.clone(),
            headerbar: gtk::Box::new(gtk::Orientation::Horizontal, 0), // placeholder — reemplazado abajo, ver comentario cerca de view_output!()
            show_hidden: startup_prefs.show_hidden,
            simple_mode: startup_prefs.simple_mode,
            show_installed_apps: startup_prefs.show_installed_apps,
            two_rows: startup_prefs.two_row_layout,
            command_bar: commandbar::CommandBar::new(&sender),
            command_bar_hidden: startup_prefs.command_bar_hidden.clone(),
            sel_count: 0,
            sel_extractable: false,
            sel_precompressed: false,
            sel_single_dir: false,
            here: context_menu::Place::default(),
            background_menu: None,
            downloads_dir: waypoint_core::user_dirs::get_user_dirs().download,
            installed_apps_host: gtk::Box::new(gtk::Orientation::Vertical, 0),
            installed_apps_host_grid: gtk::Box::new(gtk::Orientation::Vertical, 0),
            installed_apps_gen: 0,
            installed_apps_for: None,
            focus_index_after_load: None,
            installed_apps_cache: None,
            clipboard: None,
            undo_stack: Vec::new(),
            info_panel: {
                let s = sender.clone();
                Rc::new(info_panel::InfoPanel::new(move || s.input(AppMsg::TogglePreview)))
            },
            info_visible: startup_prefs.info_panel,
            tree_panel: {
                let s = sender.clone();
                Rc::new(tree_panel::TreePanel::new(move |p| s.input(AppMsg::Navigate(p))))
            },
            tree_visible: startup_prefs.tree_panel,
            redo_stack: Vec::new(),
            search_query: String::new(),
            search_gen: Rc::new(Cell::new(0)),
            type_ahead_buffer: String::new(),
            type_ahead_last: None,
            last_activation: None,
            trash_sel_gen: 0,
            trash_orphans: 0,
            trash_columns: Default::default(),
            search_recursive: startup_prefs.search_recursive_default,
            similar_gen: u64::MAX,
            git: Default::default(),
            filter_type: 0,
            filter_size: 0,
            filter_date: 0,
            search_content: startup_prefs.search_content_default,
            search_global: false,
            search_case: false,
            search_regex: false,
            compact_grid: startup_prefs.compact_grid,
            group_by: grouping::GroupBy::from_code(&startup_prefs.group_by),
            extra_kind: startup_prefs.extra_column.clone(),
            extra_shown: !startup_prefs.extra_column.is_empty(),
            load_gen: 0,
            zoom_gen: Rc::new(Cell::new(0)),
            watch_gen: Rc::new(Cell::new(0)),
            dir_watch: None,
            free_space: Default::default(),
            checking_folder: Default::default(),
            input: sender.input_sender().clone(),
            paste_select: Vec::new(),
            loading: false,
            load_gen_cleared: 0,
            last_batch_render: std::time::Instant::now(),
            pending_history_push: None,
            load_prev_path: None,
            rendered_view: None,
            reloading_same_path: false,
            tab_paths: Rc::new(RefCell::new(Vec::new())),
            force_tab_rebuild: Rc::new(Cell::new(false)),
            tab_reordered: false,
            tab_dropped_here: false,
            window_id: dnd::new_window_id(),
            crumb_key: Default::default(),
            load_started: std::time::Instant::now(),
            swapped_primaries: std::collections::HashSet::new(),
            folders_first: startup_prefs.folders_first,
            op_progress: None,
            op_queue: std::collections::VecDeque::new(),
            queue_box: gtk::Box::new(gtk::Orientation::Vertical, 2),
            queue_seq: 0,
            thumb_policy: (startup_prefs.thumbnails_off, startup_prefs.thumb_max_mb),
            op_sender: sender.clone(),
            thumb_flush_pending: Rc::new(Cell::new(false)),
            search_cancel_gen: std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0)),
            // Pedido real (revisión de comodidad): "el orden no se
            // recuerda al reiniciar" — antes siempre arrancaba en
            // Nombre/ascendente sin importar qué había dejado el
            // usuario la vez anterior, a diferencia de view_mode (que
            // sí se guardaba).
            sort_field: sort_field_from_name(&startup_prefs.sort_field),
            sort_ascending: startup_prefs.sort_ascending,
            column_widths,
            column_visible,
            column_pref: Cell::new((startup_prefs.col_modified_visible, startup_prefs.col_kind_visible, startup_prefs.col_size_visible)),
            column_handles: Rc::new(Vec::new()), // placeholder — reemplazado abajo, ver comentario cerca de "let handles"
            selection_anchor: Rc::new(Cell::new(None)),
            date_size_group,
            kind_size_group,
            size_size_group,
            // De vuelta a 20 — el intento de subirlo a 24 para que se
            // notara el chip de color detrás del ícono terminó siendo
            // "gigante" (pedido real, con captura). El chip de color ya
            // se resuelve con más alpha (ver .chip-* en el CSS), no hacía
            // falta agrandar la fila entera para eso. Si la vista guardada
            // era grilla, arranca en su tamaño (48) — antes siempre
            // arrancaba en 20 sin importar qué vista se haya recordado.
            // Si además se guardó un zoom a mano (Ctrl+rueda, > 0), ese
            // manda por sobre el tamaño prolijo del modo — pedido real:
            // "el zoom no se recuerda al reiniciar".
            icon_size: {
                // Bug real reportado dos veces: "los íconos siguen
                // diminutos". El zoom guardado (Ctrl+rueda) manda sobre el
                // default, y en este prefs había un icon_size=16 (zoom
                // accidental, casi seguro): en grilla el ícono se dibujaba
                // a ~12px dentro de celdas de 130px. Piso para grilla: 64 —
                // hacia arriba el zoom libre; en LISTA el guardado se
                // respeta tal cual (ahí el default es 20 y un valor chico
                // es razonable).
                let is_grid = std::env::var("WAYPOINT_DEBUG_GRID").is_ok()
                    || startup_prefs.view_mode == "grid";
                let saved = startup_prefs.icon_size;
                if saved <= 0 {
                    if is_grid { uiscale::px(64) } else { uiscale::px(20) }
                } else if is_grid {
                    saved.max(64)
                } else {
                    saved
                }
            },
            rename_entry: gtk::TextView::new(),
            rename_scroller: gtk::ScrolledWindow::new(),

            rename_sel_state: rename_sel_state.clone(),
            rename_hidden_label: rename_hidden_label.clone(),
            list_wrap_box: gtk::Box::new(gtk::Orientation::Vertical, 0), // placeholder — reemplazado abajo, ver comentario cerca de view_output!()
            grid_wrap_box: gtk::Box::new(gtk::Orientation::Vertical, 0), // placeholder — reemplazado abajo, ver comentario cerca de view_output!()
            list_overlay: gtk::Overlay::new(), // placeholder — reemplazado abajo, ver comentario cerca de view_output!()
            grid_overlay: gtk::Overlay::new(), // placeholder — reemplazado abajo, ver comentario cerca de view_output!()
            renaming_path: None,
            renaming_is_dir: false,
            pending_rename_after_load: None,
            pending_select_after_load: None,
            pending_select_index_after_load: None,
            welcome_host: gtk::Box::new(gtk::Orientation::Vertical, 0),
            content_paned: gtk::Paned::new(gtk::Orientation::Horizontal), // placeholder — reemplazado abajo, ver comentario cerca de view_output!()
        };
        // Antes de tomar prestado `model.entries`/`model.trash_entries`
        // como referencia (entry_list/trash_list, usados más abajo hasta
        // el final de esta función) — load() necesita &mut model, no
        // puede correr después sin chocar con ese préstamo.
        startup_mark("init: modelo armado");
        model.load(&start_path, &sender);
        model.pending_select_after_load = init_select;
        {
            let sender = sender.clone();
            model.window.clipboard().connect_changed(move |_| sender.input(AppMsg::ClipboardChanged));
        }
        if let Some(uri) = remote_start {
            sender.input(AppMsg::MountAndOpen(uri));
        }
        startup_mark("init: load() sincrono listo");

        let entry_list_widget = model.list_widget.list_view();
        let entry_list = &entry_list_widget;
        let trash_list = model.trash_entries.widget();
        let queue_box_ref = &model.queue_box;
        let grid_view_widget = model.grid_list.grid_view();
        let grid_widget = &grid_view_widget;
        // Ver connect_drag_begin/drag_end de los dos GestureDrag de la envoltura: true
        // cuando el press de la secuencia cayó sobre una fila/celda (o un botón de apps
        // instaladas) — en ese caso el drag se auto-niega, y GTK emite drag-end(0,0) al
        // cortar una secuencia reconocida (gtkgesture.c: negar emite ::end). El handler
        // de drag_end NO debe interpretar eso como "clic en vacío → deseleccionar": era
        // exactamente lo que borraba la selección que Ctrl/Shift acababa de hacer en el
        // press (bug real reportado: shift/ctrl+clic "no hacía nada").
        let list_press_on_entry: std::rc::Rc<std::cell::Cell<bool>> = std::rc::Rc::new(std::cell::Cell::new(false));
        let grid_press_on_entry: std::rc::Rc<std::cell::Cell<bool>> = std::rc::Rc::new(std::cell::Cell::new(false));
        let list_band = Band::new(false);
        let grid_band = Band::new(true);
        startup_mark("init: antes de view_output");
        let widgets = view_output!();
        list_band.attach(&widgets.list_wrap_box, &widgets.rubber_band, &model.list_widget);
        grid_band.attach(&widgets.grid_wrap_box, &widgets.rubber_band_grid, &model.grid_list);
        startup_mark("init: view_output listo");
        // Al volver a la ventana: los cambios hechos desde una terminal o un editor.
        root.connect_is_active_notify({
            let sender = sender.clone();
            move |w| {
                if w.is_active() {
                    sender.input(AppMsg::RefreshGit);
                    sender.input(AppMsg::RefreshSpace);
                }
            }
        });
        // Y mientras se mira: una descarga u otro programa llenan o liberan el disco.
        gtk::glib::timeout_add_seconds_local(10, {
            let (window, sender) = (root.downgrade(), sender.clone());
            move || {
                let Some(window) = window.upgrade() else { return gtk::glib::ControlFlow::Break };
                if window.is_active() {
                    sender.input(AppMsg::RefreshSpace);
                }
                gtk::glib::ControlFlow::Continue
            }
        });
        for w in [entry_list.clone().upcast::<gtk::Widget>(), grid_widget.clone().upcast::<gtk::Widget>()] {
            if let Some(sw) = w.ancestor(gtk::ScrolledWindow::static_type()).and_then(|a| a.downcast::<gtk::ScrolledWindow>().ok()) {
                dnd::install_autoscroll(&sw);
            }
        }
        dnd::install_autoscroll(&widgets.grid_scroller_apps);
        pathbar::install_completion(&widgets.path_entry);
        model.list_widget.set_single_click(startup_prefs.single_click_open);
        model.grid_list.set_single_click(startup_prefs.single_click_open);
        // Pestañas soltadas fuera de las pastillas: de otra ventana se agregan acá; de esta no
        // hacen nada. Se engancha al CONTENIDO y a la barra de título, no a la ventana: el CSS
        // global `*:drop(active)` deja el fondo transparente y, aplicado a la ventana, hacía
        // desaparecer el fondo detrás de los archivos mientras se arrastra.
        for area in [root.child(), root.titlebar()].into_iter().flatten() {
            area.add_controller(Self::tab_drop_target(&sender, model.window_id, None));
        }
        // Reemplaza el Box vacío del struct literal (placeholder) por el de verdad que armó el
        // view!. Si la app arrancó directamente en Descargas, la sección de apps se armó sobre
        // el placeholder: hay que armarla de nuevo sobre los widgets reales.
        model.installed_apps_host_grid = widgets.installed_apps_host_grid.clone();
        if model.installed_apps_for.is_some() {
            model.populate_installed_apps_sections(&sender);
        }
        model.tab_bar_host = widgets.tab_bar_host.clone();
        model.tab_indicator = widgets.tab_indicator.clone();
        // Ancho máximo de las pestañas: casi hasta los botones de la ventana, dejando un
        // hueco para arrastrar la ventana. Si no caben, aparecen flechas a los lados.
        {
            let scroller = widgets.tab_scroller.clone();
            let (left, right) = (widgets.tab_left.clone(), widgets.tab_right.clone());
            let adj = scroller.hadjustment();
            let update_arrows = {
                let (left, right, adj) = (left.clone(), right.clone(), adj.clone());
                let (left_lbl, right_lbl) = (widgets.tab_left_lbl.clone(), widgets.tab_right_lbl.clone());
                let host = widgets.tab_bar_host.clone();
                move || {
                    let overflow = adj.upper() > adj.page_size() + 1.0;
                    left.set_visible(overflow);
                    right.set_visible(overflow);
                    left.set_sensitive(adj.value() > 1.0);
                    right.set_sensitive(adj.value() + adj.page_size() < adj.upper() - 1.0);
                    // Pestañas que quedan por completo fuera de la vista, a cada lado.
                    let (mut hidden_l, mut hidden_r) = (0, 0);
                    if overflow {
                        let (lo, hi) = (adj.value(), adj.value() + adj.page_size());
                        let mut child = host.first_child();
                        while let Some(c) = child {
                            let a = c.allocation();
                            let (x0, x1) = (a.x() as f64, (a.x() + a.width()) as f64);
                            if x1 <= lo + 1.0 {
                                hidden_l += 1;
                            } else if x0 >= hi - 1.0 {
                                hidden_r += 1;
                            }
                            child = c.next_sibling();
                        }
                    }
                    for (btn, lbl, n, word) in [(&left, &left_lbl, hidden_l, "a la izquierda"), (&right, &right_lbl, hidden_r, "a la derecha")] {
                        lbl.set_visible(n > 0);
                        lbl.set_label(&n.to_string());
                        let tip = match n {
                            0 => crate::i18n::tr("Desplazar pestañas").to_string(),
                            1 => crate::i18n::tr_dyn(&format!("1 pestaña oculta {word}")),
                            _ => crate::i18n::tr_dyn(&format!("{n} pestañas ocultas {word}")),
                        };
                        btn.set_tooltip_text(Some(&tip));
                    }
                }
            };
            {
                let u = update_arrows.clone();
                let host = widgets.tab_bar_host.clone();
                adj.connect_changed(move |_| {
                    u();
                    let host = host.clone();
                    gtk::glib::timeout_add_local_once(std::time::Duration::from_millis(40), move || Self::update_tab_fades(&host));
                });
                let u = update_arrows.clone();
                adj.connect_value_changed(move |_| u());
            }
            // Desplazamiento suave (~150 ms) en vez de un salto.
            let scroll_by = |adj: gtk::Adjustment, delta: f64| {
                let from = adj.value();
                let to = (from + delta).clamp(0.0, (adj.upper() - adj.page_size()).max(0.0));
                let steps = 10;
                let mut i = 0;
                gtk::glib::timeout_add_local(std::time::Duration::from_millis(15), move || {
                    i += 1;
                    let t = i as f64 / steps as f64;
                    adj.set_value(from + (to - from) * (1.0 - (1.0 - t).powi(3)));
                    if i >= steps { gtk::glib::ControlFlow::Break } else { gtk::glib::ControlFlow::Continue }
                });
            };
            {
                let adj = adj.clone();
                left.connect_clicked(move |_| scroll_by(adj.clone(), -180.0));
            }
            {
                let adj = adj.clone();
                right.connect_clicked(move |_| scroll_by(adj.clone(), 180.0));
            }
            // Rueda del mouse sobre las pestañas: desplaza de lado (la rueda es vertical).
            {
                let wheel = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::BOTH_AXES);
                wheel.set_propagation_phase(gtk::PropagationPhase::Capture);
                let adj = adj.clone();
                wheel.connect_scroll(move |_, dx, dy| {
                    let d = if dx.abs() > dy.abs() { dx } else { dy };
                    adj.set_value((adj.value() + d * 70.0).clamp(0.0, (adj.upper() - adj.page_size()).max(0.0)));
                    gtk::glib::Propagation::Stop
                });
                scroller.add_controller(wheel);
            }
            let last = Cell::new((0, false));
            let left_vis = left.clone();
            helpers::after_each_frame(&root, move |win| {
                let w = win.width();
                let overflow = left_vis.is_visible();
                if (w, overflow) != last.get() && w > 0 {
                    last.set((w, overflow));
                    // Reserva: ícono, "+", botones de ventana y ~50 px libres para arrastrar
                    // (y las dos flechas cuando aparecen).
                    scroller.set_max_content_width((w - 235 - if overflow { 56 } else { 0 }).max(200));
                }
            });
        }
        // La línea de la pestaña activa sigue a su pastilla cuando cambia el ancho (ventana
        // redimensionada, pestañas que se abren/cierran): los cambios chicos se copian al
        // instante, los saltos grandes (cambiar de pestaña) se deslizan.
        {
            let (ind, pos, gen) = (model.tab_indicator.clone(), model.tab_ind_pos.clone(), model.tab_ind_gen.clone());
            let last_target = Cell::new((f64::NAN, 0.0));
            helpers::after_each_frame(&widgets.tab_bar_host, move |w_| {
                let Some(host) = w_.downcast_ref::<gtk::Box>() else { return };
                let Some(overlay) = ind.parent() else { return };
                let active = Self::tab_slots(host).into_iter().find(|w| Self::pill_of(w).has_css_class("active-tab"));
                let Some(b) = active.and_then(|w| w.compute_bounds(&overlay)).filter(|b| b.width() > 1.0) else { return };
                let (tx, tw) = (b.x() as f64, b.width() as f64);
                let (lx, lw) = last_target.get();
                if lx.is_nan() || (lx - tx).abs() > 0.5 || (lw - tw).abs() > 0.5 {
                    last_target.set((tx, tw));
                    let (fx, fw) = pos.get();
                    if !fx.is_nan() && (fx - tx).abs() + (fw - tw).abs() < 40.0 {
                        gen.set(gen.get().wrapping_add(1));
                        ind.set_visible(true);
                        ind.set_margin_start(tx.round() as i32);
                        ind.set_width_request(tw.round() as i32);
                        pos.set((tx, tw));
                    }
                }
            });
        }
        {
            let r = root.clone();
            gtk::glib::idle_add_local_once(move || a11y::label_icon_buttons(&r));
        }
        Self::apply_density(&root.clone().upcast(), &startup_prefs.density);
        // Barra espaciadora = vista previa. Va en fase Capture: si no, la lista se la queda
        // (Espacio alterna la selección del archivo con foco y lo deselecciona). No se toma
        // cuando se está escribiendo en un cuadro de texto.
        {
            let s = sender.clone();
            let root_ref = root.clone();
            let space = gtk::EventControllerKey::new();
            space.set_propagation_phase(gtk::PropagationPhase::Capture);
            space.connect_key_pressed(move |_, key, _, state| {
                if shortcuts::action_for(key, state) != Some("preview") {
                    return gtk::glib::Propagation::Proceed;
                }
                // Solo cuando el foco está en la lista/grilla de archivos (o en ningún lado).
                let in_files = match gtk::prelude::GtkWindowExt::focus(&root_ref) {
                    None => true,
                    Some(w) => {
                        let is_view = |x: &gtk::Widget| x.is::<gtk::ListView>() || x.is::<gtk::GridView>();
                        let in_pane = std::iter::successors(Some(w.clone()), |x| x.parent()).any(|x| x.has_css_class("split-pane"));
                        !in_pane && (is_view(&w) || w.ancestor(gtk::ListView::static_type()).is_some() || w.ancestor(gtk::GridView::static_type()).is_some())
                    }
                };
                if !in_files {
                    return gtk::glib::Propagation::Proceed;
                }
                s.input(AppMsg::TogglePreview);
                gtk::glib::Propagation::Stop
            });
            root.add_controller(space);
        }
        shortcuts::tooltip(&widgets.refresh_button, "Actualizar", "refresh");
        model.list_overlay = widgets.list_overlay.clone();
        model.grid_overlay = widgets.grid_overlay.clone();


        model.list_wrap_box = widgets.list_wrap_box.clone();
        {
            // Avisa cuando cambia el ancho del área de archivos (el modelo decide qué columnas caben).
            let (s, last) = (sender.clone(), Cell::new(0));
            helpers::after_each_frame(&widgets.list_wrap_box, move |w| {
                let width = w.width();
                if width != last.get() {
                    last.set(width);
                    s.input(AppMsg::ContentResized);
                }
            });
        }
        model.grid_wrap_box = widgets.grid_wrap_box.clone();

        {
            // La papelera avisa de cualquier cambio de selección (clic, teclado) y de su ancho.
            let s = sender.clone();
            model.trash_entries.widget().connect_selected_rows_changed(move |_| s.input(AppMsg::TrashSelectionChanged));
            helpers::trash_context_menu(model.trash_entries.widget(), &widgets.trash_box, &sender);
            let (s, last) = (sender.clone(), Cell::new(0));
            helpers::after_each_frame(&widgets.trash_box, move |w| {
                let width = w.width();
                if width > 0 && width != last.get() {
                    last.set(width);
                    s.input(AppMsg::TrashResized(width));
                }
            });
        }

        // La barra de estado ("N elementos seleccionados") se entera de los
        // cambios de selección de las dos vistas.
        {
            let s = sender.clone();
            model.list_widget.connect_selection_changed(move || {
                s.input(AppMsg::SelectionChanged);
            });
        }
        {
            let s = sender.clone();
            model.grid_list.connect_selection_changed(move || {
                s.input(AppMsg::SelectionChanged);
            });
        }

        // Servicio D-Bus FileManager1 ("Mostrar en la carpeta" de otras apps).
        {
            // Con una sola instancia puede haber varias ventanas: el servicio D-Bus se pide una
            // vez y reparte el pedido a la ventana activa (o a la última abierta).
            let win = model.window.clone();
            WINDOW_SENDERS.with(|w| w.borrow_mut().push((win.clone(), sender.clone())));
            win.connect_destroy(|w| {
                WINDOW_SENDERS.with(|list| list.borrow_mut().retain(|(win, _)| win != w));
            });
            static DBUS_STARTED: std::sync::Once = std::sync::Once::new();
            DBUS_STARTED.call_once(|| {
                dbus_filemanager::set_handler(move |paths, select, startup| {
                    WINDOW_SENDERS.with(|list| {
                        let list = list.borrow();
                        let target = list.iter().find(|(w, _)| w.is_active()).or_else(|| list.last());
                        if let Some((_, s)) = target {
                            s.input(AppMsg::ExternalShow(paths, select, startup));
                        }
                    });
                });
            });
        }

        // Solo para capturas de prueba: WAYPOINT_DEBUG_SPLIT=1 abre la pantalla
        // dividida al segundo de arrancar (no hay otra forma de armarla sin clics).
        if std::env::var("WAYPOINT_DEBUG_SPLIT").is_ok() {
            let s = sender.clone();
            gtk::glib::timeout_add_local_once(std::time::Duration::from_millis(1000), move || {
                s.input(AppMsg::ToggleSplitView);
            });
        }

        // DIAGNÓSTICO renombrado (WAYPOINT_DEBUG_MENU=1): a los 4s
        // dispara el renombrado del índice 80 (fuera de pantalla) y a los
        // 7s termina el proceso.
        if std::env::var("WAYPOINT_DEBUG_MENU").is_ok() {
            let s = sender.clone();
            // WAYPOINT_DEBUG_RENAME_SEQ="3,7": renombra el índice 3, cancela, y luego el 7.
            let seq: Vec<usize> = std::env::var("WAYPOINT_DEBUG_RENAME_SEQ").ok().map(|v| v.split(',').filter_map(|x| x.trim().parse().ok()).collect()).unwrap_or_else(|| vec![80]);
            for (n, idx) in seq.into_iter().enumerate() {
                let (s1, s2) = (s.clone(), s.clone());
                gtk::glib::timeout_add_local_once(std::time::Duration::from_millis(3000 + 3000 * n as u64), move || {
                    s1.input(AppMsg::DebugTriggerRename(idx));
                });
                gtk::glib::timeout_add_local_once(std::time::Duration::from_millis(5500 + 3000 * n as u64), move || {
                    s2.input(AppMsg::CancelRename);
                });
            }
            gtk::glib::timeout_add_local_once(std::time::Duration::from_millis(14000), move || {
                std::process::exit(0);
            });
        }

        welcome::open_on_first_run(&sender);
        widgets.command_bar_host.append(&model.command_bar.host);
        widgets.toast_stack.prepend(&update_notice::card(&model.busy_flag));
        widgets.toast_stack.prepend(&appimage_menu::offer_card());
        crate::helpers::quiet_while_open(&widgets.view_more_btn);
        crate::helpers::quiet_while_open(&widgets.trash_more_btn);
        widgets.trash_more_btn.set_popover(Some(&commandbar::general_menu(&sender)));
        // En Descargas las apps van debajo de los archivos: al llegar a ellas las cabeceras de
        // columnas ya no describen nada. Se vuelven transparentes (sin mover la lista).
        if let Some(sw) = model.list_widget.widget().ancestor(gtk::ScrolledWindow::static_type()).and_then(|a| a.downcast::<gtk::ScrolledWindow>().ok()) {
            let (header, apps, scroller) = (widgets.column_header_row.downgrade(), model.installed_apps_host.downgrade(), sw.downgrade());
            let pending: Rc<Cell<bool>> = Rc::default();
            let refresh = move |_: &gtk::Adjustment| {
                let Some(list) = scroller.upgrade() else { return };
                if pending.replace(true) {
                    return;
                }
                // Al avisar el desplazamiento las filas todavía no se movieron: se mira dos
                // cuadros después.
                let (header, apps, pending, frames) = (header.clone(), apps.clone(), pending.clone(), Cell::new(0u32));
                list.add_tick_callback(move |scroller, _| {
                    frames.set(frames.get() + 1);
                    if frames.get() < 2 {
                        return gtk::glib::ControlFlow::Continue;
                    }
                    pending.set(false);
                    if let (Some(header), Some(apps)) = (header.upgrade(), apps.upgrade()) {
                        let past = apps.is_mapped() && apps.compute_bounds(scroller).is_some_and(|b| b.y() < 8.0);
                        header.set_opacity(if past { 0.0 } else { 1.0 });
                        header.set_can_target(!past);
                    }
                    gtk::glib::ControlFlow::Break
                });
            };
            sw.vadjustment().connect_value_changed(refresh.clone());
            sw.vadjustment().connect_changed(refresh);
        }
        model.content_paned = widgets.content_paned.clone();
        model.welcome_host = widgets.welcome_host.clone();
        {
            let s = sender.clone();
            widgets.content_paned.connect_notify_local(Some("position"), move |_, _| s.input(AppMsg::ContentResized));
        }
        model.headerbar = widgets.headerbar.clone();
        model.breadcrumb_host = widgets.breadcrumb_host.clone();
        pathbar::install_crumb_fit(&widgets.breadcrumb_host);
        model.path_entry_widget = widgets.path_entry.clone();
        model.search_entry_widget = widgets.search_entry.clone();
        preferences::apply_window_buttons(&model.headerbar, &preferences::load().window_buttons);
        preferences::apply_window_layout(
            &widgets.win_left,
            &widgets.win_right,
            [
                (&widgets.btn_min, preferences::WinBtn::Minimize),
                (&widgets.btn_max, preferences::WinBtn::Maximize),
                (&widgets.btn_close, preferences::WinBtn::Close),
            ],
        );
        model.rebuild_tab_bar(&sender);
        model.rebuild_breadcrumb(&sender);

        // Los tres SizeGroup (ver el campo en AppModel) se arman con la
        // cabecera como único miembro que PIDE un ancho — las filas se
        // suman después, en populate_active_factory, sin pedir nada, así
        // que siguen a la cabecera automáticamente.
        model.date_size_group.add_widget(&widgets.date_header_btn);
        model.kind_size_group.add_widget(&widgets.kind_header_btn);
        model.size_size_group.add_widget(&widgets.size_header_btn);

        // Manijas de resize de columnas — UN SOLO GestureDrag, pegado a
        // la FILA ENTERA de la cabecera (column_header_row), no a cada
        // manija de 6px suelta como antes. Bug real reportado con la
        // versión anterior (un GestureDrag por manija, pegado a la
        // manija misma): "la columna tiembla" — la manija en sí se MUEVE
        // en pantalla mientras se arrastra (achicar una columna corre a
        // las columnas/manijas siguientes), y GTK traduce la posición
        // del mouse a coordenadas LOCALES del widget que tiene el gesto
        // encima — si ESE widget se mueve a mitad de arrastre, la
        // traducción se corrompe y el cálculo rebota. La FILA de la
        // cabecera (el Box entero) no se mueve ni cambia de tamaño
        // durante el arrastre — solo lo de ADENTRO se reacomoda — así
        // que pegar el gesto acá le da a GTK un marco de referencia fijo
        // de verdad. Como ahora es un solo gesto para las tres manijas,
        // el hit-test de drag-begin (¿la posición del clic cae en el
        // rango de qué manija?) decide cuál columna se está
        // arrastrando — medido de nuevo en cada arrastre, no una sola
        // vez al arrancar, porque la posición de cada manija cambia con
        // cada resize anterior.
        //
        // Ancho del botón de cabecera puesto DIRECTO acá (set_width_
        // request), sin pasar por un mensaje de relm4 — bug real
        // reportado (dos veces seguidas, con dos enfoques a mensajes
        // que no lo arreglaron del todo): "la info se queda atrás".
        // Mandarle un mensaje a CADA fila (broadcast) para que se
        // actualice pasa por su propio canal async interno de relm4 —
        // con muchos archivos esa cola se atrasa respecto de la
        // cabecera. Ahora las filas ni se enteran de esto: están en el
        // mismo GtkSizeGroup que este botón (ver más arriba), así que
        // en cuanto ESTA línea cambia el ancho del botón, GTK las
        // reacomoda solo, en la misma pasada de layout — sin mensajes,
        // sin async, sin forma de que se atrasen.
        {
            // Siempre "invert" (restar el offset, no sumarlo): Nombre es
            // la ÚNICA columna flexible (hexpand), así que agrandar
            // CUALQUIER otra columna la ACHICA a ella, lo que corre la
            // manija hacia la IZQUIERDA aunque el mouse se mueva a la
            // derecha. Para que la manija siga al cursor de verdad,
            // arrastrar a la derecha tiene que ACHICAR la columna que le
            // toca a esa manija (así Nombre crece y la manija avanza con
            // el mouse).
            let handles: Rc<Vec<ColumnHandle>> = Rc::new(vec![
                ColumnHandle { widget: widgets.resize_date.clone(), header_btn: widgets.date_header_btn.clone(), get: |w| w.0, set: |w, v| w.0 = v, min: 60, max: 400 },
                ColumnHandle { widget: widgets.resize_kind.clone(), header_btn: widgets.kind_header_btn.clone(), get: |w| w.1, set: |w, v| w.1 = v, min: 60, max: 300 },
                ColumnHandle { widget: widgets.resize_size.clone(), header_btn: widgets.size_header_btn.clone(), get: |w| w.2, set: |w, v| w.2 = v, min: 50, max: 200 },
            ]);
            model.column_handles = handles.clone();
            // Lo guardado al cerrar manda desde el arranque: la cabecera de una columna oculta no se muestra.
            let startup_cols = model.column_visible.get();
            for (h, v) in handles.iter().zip([startup_cols.0, startup_cols.1, startup_cols.2]) {
                h.header_btn.set_visible(v);
                h.widget.set_visible(v);
            }
            let header_row = widgets.column_header_row.clone();
            let drag = gtk::GestureDrag::new();
            let active: Rc<Cell<Option<usize>>> = Rc::new(Cell::new(None));
            let start = Rc::new(Cell::new(0i32));
            {
                let cw = model.column_widths.clone();
                let start = start.clone();
                let active = active.clone();
                let handles = handles.clone();
                let header_row = header_row.clone();
                let sender = sender.clone();
                drag.connect_drag_begin(move |gesture, x, _y| {
                    let hit = handles.iter().position(|h| {
                        h.widget
                            .translate_coordinates(&header_row, 0.0, 0.0)
                            .map(|(hx, _)| x >= hx && x < hx + h.widget.width() as f64)
                            .unwrap_or(false)
                    });
                    active.set(hit);
                    if let Some(i) = hit {
                        start.set((handles[i].get)(cw.get()));
                        // Sin esto, el mismo arrastre del mouse también
                        // lo recogían otros GestureDrag más arriba en el
                        // árbol de widgets (goma elástica de selección
                        // del panel, la manija del Paned del split-view)
                        // — bug real reportado: "mueve otros paneles con
                        // el [arrastre de columna]".
                        gesture.set_state(gtk::EventSequenceState::Claimed);
                        // Repuebla las filas UNA vez, al agarrar la
                        // manija (no en cada píxel) — así el ancho "de
                        // arranque" de cada fila (ver populate_active_
                        // factory) nunca tiene más de UN arrastre de
                        // antigüedad, y el bug de "SizeGroup atrapado en
                        // un ancho viejo al achicar" (ver el comentario
                        // grande ahí) no puede volver a aparecer.
                        sender.input(AppMsg::PopulateActiveFactory);
                    }
                    // Si NO cayó en ninguna manija (ej. el usuario clic-
                    // arrastra sobre uno de los botones NOMBRE/
                    // MODIFICADO/TIPO/TAMAÑO), active queda en None y
                    // esta secuencia no se reclama — el botón de abajo
                    // sigue recibiendo su propio clic normal para
                    // ordenar, sin interferencia.
                });
            }
            {
                let cw = model.column_widths.clone();
                let start = start.clone();
                let active = active.clone();
                let handles = handles.clone();
                let list_widget_for_drag = model.list_widget.clone();
                drag.connect_drag_update(move |_, offset_x, _| {
                    let Some(i) = active.get() else { return };
                    let h = &handles[i];
                    let raw = (start.get() as f64 - offset_x).round() as i32;
                    let clamped_val = raw.clamp(h.min, h.max);
                    let mut v = cw.get();
                    (h.set)(&mut v, clamped_val);
                    cw.set(v);
                    h.header_btn.set_width_request(clamped_val);
                    // Bug real reportado, MUCHAS veces seguidas ("la
                    // info de las columnas sigue moviéndose más lento
                    // que la columna en sí"): confiar en que GtkSizeGroup
                    // (date_size_group/kind_size_group/size_size_group)
                    // propague este cambio a las filas YA REGISTRADAS
                    // deja un desfasaje real de painting — el botón de
                    // la cabecera se repinta en el mismo instante en que
                    // cambia su propio width_request, pero las FILAS
                    // (potencialmente cientos) recién se re-miden/
                    // repintan en el ciclo de layout siguiente, un frame
                    // completo atrás — con un arrastre rápido y continuo
                    // (drag-update dispara en cada micro-movimiento del
                    // mouse) ese desfasaje de un frame se nota TODO el
                    // tiempo, no como un salto puntual. Acá se le pone
                    // el mismo ancho DIRECTO a cada Label de cada fila
                    // visible, en la MISMA llamada que ya actualiza la
                    // cabecera — mismo frame, sin depender de que
                    // SizeGroup decida propagarlo a tiempo. SizeGroup
                    // (ver populate_active_factory) sigue existiendo
                    // para cuando una fila NUEVA se crea a mitad de un
                    // arrastre (carga progresiva) — acá solo se refuerza
                    // la sincronía en vivo de las que YA existen.
                    list_widget_for_drag.for_each_column_label(i, |l| l.set_width_request(clamped_val));
                });
            }
            {
                let active = active.clone();
                drag.connect_drag_end(move |_, _, _| active.set(None));
            }
            header_row.add_controller(drag);
        }

        // El popover se arma acá (a mano, no en el view! declarativo — no
        // hace falta que se reconstruya en cada render) y queda pegado a la
        // Box envoltorio de la vista de lista: `set_pointing_to` con la
        // posición del clic (traducida a ese espacio, ver
        // ContextMenuAt/BackgroundMenuAt) lo hace aparecer justo donde se
        // hizo clic derecho, como cualquier menú contextual de verdad.
        // NUNCA entry_list directo: un widget no-ListBoxRow dentro del
        // ListBox puede colgar los recorridos while-first_child-remove de
        // GTK (bind_model/dispose) en un bucle infinito — ver el comentario
        // en reparent_popover_to_active_view.
        // Historial: clic derecho en Atrás/Adelante lista las carpetas anteriores/siguientes.
        for (btn, menu, forward) in [(&widgets.back_btn, &model.back_menu, false), (&widgets.fwd_btn, &model.fwd_menu, true)] {
            menu.set_parent(btn);
            menu.set_has_arrow(true);
            let gesture = gtk::GestureClick::new();
            gesture.set_button(3);
            let s = sender.clone();
            gesture.connect_pressed(move |g, _, _, _| {
                g.set_state(gtk::EventSequenceState::Claimed);
                s.input(AppMsg::HistoryMenu(forward));
            });
            btn.add_controller(gesture);
        }
        // Con un menú abierto no salen los recuadros de las filas: lo tapaban.
        for menu in [&model.context_popover, &model.background_popover, &model.open_with_popover] {
            menu.connect_show(|_| vlist::set_tooltips_enabled(false));
            menu.connect_closed(|_| vlist::set_tooltips_enabled(true));
        }
        model.context_popover.set_parent(&widgets.list_wrap_box);
        model.open_with_popover.set_parent(&widgets.list_wrap_box);
        model.background_popover.set_parent(&widgets.list_wrap_box);
        model.background_popover.set_has_arrow(false);

        // Renombrar/crear in-line — pedido real (repetido, con captura):
        // "no quiero que se cree una nueva caja para poner el nombre,
        // quiero editar en el mismo nombre que ya estaba ahí, no abajo
        // de él". Un gtk::Popover NUNCA iba a lograr esto por más CSS
        // que se le aplane — por DISEÑO se posiciona ADYACENTE a su
        // "pointing_to" (normalmente debajo), nunca ENCIMA/reemplazando
        // el contenido — de ahí que siguiera apareciendo "una caja nueva
        // abajo" pese a sacarle el fondo/sombra. rename_entry ahora es
        // un hijo de OVERLAY de verdad (ver list_overlay/grid_overlay,
        // #[name] en el view!) reposicionado a mano con margin_start/
        // margin_top + size_request PIXEL A PIXEL sobre el Label real de
        // cada fila/ítem (ver start_rename, que ubica ese Label exacto
        // por su clase CSS 'row-name-label'/'grid-name-label' y usa sus
        // coordenadas/tamaño reales) — mismo mecanismo que ya usa el
        // rectángulo de la goma elástica para dibujarse encima de la
        // lista. Con esto el Entry cae EXACTAMENTE donde estaba el
        // texto, ni un píxel más abajo.
        model.rename_entry.add_css_class("rename-entry");
        model.rename_entry.set_visible(false);
        model.rename_entry.set_halign(gtk::Align::Fill);
        model.rename_entry.set_valign(gtk::Align::Fill);
        model.rename_scroller.set_visible(false);
        model.rename_scroller.set_halign(gtk::Align::Start);
        model.rename_scroller.set_valign(gtk::Align::Start);
        model.rename_scroller.set_has_frame(false);
        model.rename_scroller.set_policy(gtk::PolicyType::Never, gtk::PolicyType::External);
        model.rename_scroller.set_propagate_natural_height(true);
        model.rename_scroller.set_child(Some(&model.rename_entry));
        model.rename_entry.set_wrap_mode(gtk::WrapMode::WordChar);
        model.rename_entry.set_left_margin(2);
        model.rename_entry.set_right_margin(2);
        model.rename_entry.set_top_margin(0);
        model.rename_entry.set_bottom_margin(0);
        model.list_overlay.add_overlay(&model.rename_scroller);
        // El editor de nombre no se desplaza mientras el texto entra entero: así no puede
        // quedar corrido mostrando un espacio en blanco debajo. Tampoco rebota ni pinta las
        // sombras de "hay más abajo".
        model.rename_scroller.add_css_class("rename-scroller");
        model.rename_scroller.set_kinetic_scrolling(false);
        {
            let (editor, scroller) = (model.rename_entry.clone(), model.rename_scroller.clone());
            {
                // Igual en horizontal (vista de lista).
                let editor = editor.clone();
                scroller.hadjustment().connect_value_changed(move |adj| {
                    if adj.value() > 0.0 {
                        let end = editor.iter_location(&editor.buffer().end_iter());
                        if f64::from(end.x() + end.width()) + 8.0 <= adj.page_size() {
                            adj.set_value(0.0);
                        }
                    }
                });
            }
            let wheel = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::BOTH_AXES);
            wheel.set_propagation_phase(gtk::PropagationPhase::Capture);
            wheel.connect_scroll(move |_, _, _| {
                let end = editor.iter_location(&editor.buffer().end_iter());
                if f64::from(end.y() + end.height()) <= scroller.vadjustment().page_size() + 1.0 {
                    gtk::glib::Propagation::Stop
                } else {
                    gtk::glib::Propagation::Proceed
                }
            });
            model.rename_scroller.add_controller(wheel);
        }
        {
            let editor = model.rename_entry.clone();
            model.rename_scroller.vadjustment().connect_value_changed(move |adj| {
                if adj.value() > 0.0 {
                    let end = editor.iter_location(&editor.buffer().end_iter());
                    if f64::from(end.y() + end.height()) <= adj.page_size() + 1.0 {
                        adj.set_value(0.0);
                    }
                }
            });
        }

        // Confirmar con Enter (TextView no tiene "activate" como el Entry
        // viejo) — Enter confirmaba antes, sigue confirmando ahora.
        {
            let s = sender.clone();
            let tv = model.rename_entry.clone();
            let enter = gtk::EventControllerKey::new();
            enter.set_propagation_phase(gtk::PropagationPhase::Capture);
            enter.connect_key_pressed(move |_, keyval, _, state| {
                if (keyval == gtk::gdk::Key::Return || keyval == gtk::gdk::Key::KP_Enter)
                    && !state.intersects(gtk::gdk::ModifierType::SHIFT_MASK)
                {
                    let buf = tv.buffer();
                    let text = buf
                        .text(&buf.start_iter(), &buf.end_iter(), false)
                        .trim_end_matches('\n')
                        .trim_end_matches('\r')
                        .to_string();
                    s.input(AppMsg::PerformRenamePopover(text));
                    return gtk::glib::Propagation::Stop;
                }
                gtk::glib::Propagation::Proceed
            });
            model.rename_entry.add_controller(enter);
        }
        // Escape cancela — antes lo daba gratis el autohide del Popover,
        // ahora hay que cablearlo a mano. F2 DENTRO del Entry avanza el
        // ciclo de selección (nombre → extensión → todo → nombre, pedido
        // real) — va acá, no en el atajo global de la ventana (ese
        // re-dispararía start_rename y reiniciaría el renombrado entero):
        // el controller del Entry corre antes que el de la ventana y con
        // Stop se queda con la tecla.
        {
            let s = sender.clone();
            let entry_state = model.rename_entry.clone();
            let sel_state = model.rename_sel_state.clone();
            let key = gtk::EventControllerKey::new();
            key.connect_key_pressed(move |_, keyval, _, state| {
                use gtk::gdk::ModifierType;
                if keyval == gtk::gdk::Key::Escape {
                    s.input(AppMsg::CancelRename);
                    return gtk::glib::Propagation::Stop;
                }
                if shortcuts::action_for(keyval, state) == Some("rename")
                    || (keyval == gtk::gdk::Key::F2 && !state.intersects(ModifierType::CONTROL_MASK | ModifierType::ALT_MASK | ModifierType::SHIFT_MASK))
                {
                    // Ciclo: 0 nombre → 1 extensión → 2 todo → 0...
                    let next = (sel_state.get() + 1) % 3;
                    sel_state.set(next);
                    rename_select(&entry_state.buffer(), next, entry_state.has_css_class("renaming-folder"));
                    return gtk::glib::Propagation::Stop;
                }
                gtk::glib::Propagation::Proceed
            });
            model.rename_entry.add_controller(key);
        }






        // Clic afuera cancela — mismo criterio/mecanismo que ya usa
        // path_entry más arriba en el view! (chequea geometría real, no
        // el foco: un clic sobre el fondo vacío del panel no le saca el
        // foco al Entry por sí solo). Va acá, imperativo, porque rename_
        // entry no es un widget del view! declarativo (ver el comentario
        // grande de arriba).
        {
            let s = sender.clone();
            let rename_entry_ref = model.rename_entry.clone();
            let root_ref = root.clone();
            let gesture = gtk::GestureClick::new();
            gesture.set_propagation_phase(gtk::PropagationPhase::Capture);
            gesture.connect_pressed(move |_, _, x, y| {
                if !gtk::prelude::WidgetExt::is_visible(&rename_entry_ref) {
                    return;
                }
                let inside = rename_entry_ref
                    .compute_bounds(&root_ref)
                    .is_some_and(|b| b.contains_point(&gtk::graphene::Point::new(x as f32, y as f32)));
                if !inside {
                    s.input(AppMsg::CancelRename);
                }
            });
            root.add_controller(gesture);
        }
        // Pedido real: "al seleccionar 'buscar en esta carpeta' y luego
        // hago clic en cualquier otro lado, el cursor sigue ahí, solo se
        // quita al hacer clic afuera de la ventana" — clickear un botón/
        // el panel vacío no siempre le saca el foco a un Entry por su
        // cuenta (mismo motivo exacto que ya empujó el mecanismo de
        // path_entry/rename_entry: GTK solo mueve el foco cuando el
        // clic cae sobre OTRO widget que en particular lo pida, no por
        // default). Mismo criterio acá: cualquier clic que no caiga dentro
        // de la barra de búsqueda le saca el foco A MANO, sin cancelar ni
        // borrar nada (a diferencia de path_entry/rename_entry, buscar
        // no tiene "modo" que cerrar — el texto se queda, solo se apaga
        // el cursor parpadeante).
        {
            let search_entry_ref = widgets.search_entry.clone();
            let root_ref = root.clone();
            let gesture = gtk::GestureClick::new();
            gesture.set_propagation_phase(gtk::PropagationPhase::Capture);
            gesture.connect_pressed(move |_, _, x, y| {
                if !search_entry_ref.has_focus() {
                    return;
                }
                let inside = search_entry_ref
                    .compute_bounds(&root_ref)
                    .is_some_and(|b| b.contains_point(&gtk::graphene::Point::new(x as f32, y as f32)));
                if !inside {
                    gtk::prelude::RootExt::set_focus(&root_ref, None::<&gtk::Widget>);
                }
            });
            root.add_controller(gesture);
        }
        {
            let bg_box = gtk::Box::new(gtk::Orientation::Vertical, 2);
            bg_box.set_margin_all(4);
            let mk_into = |target: &gtk::Box, label: &str, icon: &str| {
                let btn = gtk::Button::builder().build();
                let inner = gtk::Box::new(gtk::Orientation::Horizontal, 8);
                inner.append(&gtk::Image::from_icon_name(icon));
                let lbl = gtk::Label::new(Some(label));
                lbl.set_halign(gtk::Align::Start);
                lbl.set_hexpand(true);
                inner.append(&lbl);
                btn.set_child(Some(&inner));
                btn.add_css_class("flat");
                btn.set_halign(gtk::Align::Fill);
                target.append(&btn);
                btn
            };
            let mk = |label: &str, icon: &str| mk_into(&bg_box, label, icon);

            // "Nuevo ▸" — pedido real: "todo lo de 'crear X archivo'
            // debería de estar en un desplegable, y aprovechar ese
            // espacio extra para funciones como: abrir carpeta con,
            // ordenar por, abrir terminal aquí, comprimir, propiedades".
            // Antes los 6 ítems de creación estaban SUELTOS acá arriba,
            // ocupando casi todo el menú. Mismo patrón de submenú con
            // hover retrasado que "Compartir" en el menú de archivo (ver
            // wire_hover_open_submenu).
            let new_btn = mk(crate::i18n::tr("Nuevo"), "waypoint-plus-symbolic");
            let (new_submenu, new_box) = submenu_item(&new_btn);
            // Mismo contenido que el "+ Nuevo" de la barra de herramientas (helpers::new_items_menu).
            {
                let bg_pop = model.background_popover.clone();
                helpers::new_items_menu(&new_box, &sender, Rc::new(move || popdown_tree(&bg_pop)));
            }

            // "Ordenar por ▸" — la barra de herramientas YA tiene su
            // propio desplegable de ordenamiento (con marcas de cuál está
            // activo); este es solo un atajo más a mano, clic derecho en
            // vacío sin tener que ir hasta la barra.
            let sort_btn = mk(crate::i18n::tr("Ordenar por"), "view-sort-ascending-symbolic");
            let (sort_submenu, sort_box) = submenu_item(&sort_btn);
            let sort_name_btn = mk_into(&sort_box, crate::i18n::tr("Nombre"), "sort-name-symbolic");
            let sort_mod_btn = mk_into(&sort_box, crate::i18n::tr("Modificado"), "document-open-recent-symbolic");
            let sort_kind_btn = mk_into(&sort_box, crate::i18n::tr("Tipo"), "text-x-generic-symbolic");
            let sort_size_btn = mk_into(&sort_box, crate::i18n::tr("Tamaño"), "drive-harddisk-symbolic");

            // Cada sección que puede desaparecer lleva su separador adentro (ver BackgroundMenu).
            let section = || {
                let b = gtk::Box::new(gtk::Orientation::Vertical, 2);
                b.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
                bg_box.append(&b);
                b
            };
            // Espacio que liberó el submenú "Nuevo" de arriba — pedido
            // real: "aprovecha ese espacio extra para funciones como:
            // abrir carpeta con, abrir terminal aquí, comprimir".
            let folder_tools = section();
            let open_with_btn = mk_into(&folder_tools, crate::i18n::tr("Abrir carpeta con…"), "system-run-symbolic");
            let terminal_btn = mk_into(&folder_tools, crate::i18n::tr("Abrir terminal aquí"), "utilities-terminal-symbolic");
            let admin_btn = mk_into(&folder_tools, crate::i18n::tr("Abrir como administrador"), "security-high-symbolic");
            let compress_btn = mk_into(&folder_tools, crate::i18n::tr("Comprimir carpeta"), "package-x-generic-symbolic");
            bg_box.add_css_class("context-menu");
            folder_tools.append(&model.bg_service_host);
            let clipboard_section = section();
            let paste_btn = mk_into(&clipboard_section, crate::i18n::tr("Pegar"), "edit-paste");
            let refresh_btn = mk_into(&clipboard_section, crate::i18n::tr("Actualizar"), "view-refresh");
            let properties = section();
            let props_btn = mk_into(&properties, crate::i18n::tr("Propiedades"), "document-properties-symbolic");
            model.background_menu = Some(context_menu::BackgroundMenu {
                new_btn: new_btn.clone(),
                folder_tools,
                admin: admin_btn.clone(),
                compress: compress_btn.clone(),
                paste: paste_btn.clone(),
                properties,
            });
            for (btn, msg) in [
                (&sort_name_btn, AppMsg::SetSort(SortField::Name)),
                (&sort_mod_btn, AppMsg::SetSort(SortField::Modified)),
                (&sort_kind_btn, AppMsg::SetSort(SortField::Kind)),
                (&sort_size_btn, AppMsg::SetSort(SortField::Size)),
                (&open_with_btn, AppMsg::BackgroundOpenWith),
                (&terminal_btn, AppMsg::BackgroundOpenTerminal),
                (&admin_btn, AppMsg::OpenAsAdmin),
                (&compress_btn, AppMsg::BackgroundCompress),
                (&paste_btn, AppMsg::Paste),
                (&refresh_btn, AppMsg::Refresh),
                (&props_btn, AppMsg::BackgroundProperties),
            ] {
                let popover_ref = model.background_popover.clone();
                let new_submenu_ref = new_submenu.clone();
                let sort_submenu_ref = sort_submenu.clone();
                let s = sender.clone();
                btn.connect_clicked(move |_| {
                    new_submenu_ref.popdown();
                    sort_submenu_ref.popdown();
                    popdown_tree(&popover_ref);
                    s.input(msg.clone());
                });
            }
            helpers::set_scrollable_menu(&model.background_popover, &bg_box);
        }
        model.context_menu.set_prefs(&startup_prefs.context_hidden, &startup_prefs.context_order);

        if startup_maximized {
            root.maximize();
        }

        startup_mark("init: fin");
        // Solo para medir: WAYPOINT_DEBUG_NAV="/ruta" navega ahí 2,5 s después de abrir.
        if let Some(target) = std::env::var_os("WAYPOINT_DEBUG_NAV") {
            let s = sender.clone();
            gtk::glib::timeout_add_local_once(std::time::Duration::from_millis(2500), move || {
                s.input(AppMsg::Navigate(target.to_string_lossy().to_string()));
            });
        }
        root.add_tick_callback({
            move |_, _| {
                startup_mark("primer cuadro dibujado");
                gtk::glib::ControlFlow::Break
            }
        });
        ComponentParts { model, widgets }
    }

    fn post_view() {
        model.command_bar.sync(model.command_bar_state());
    }

    fn update(&mut self, msg: Self::Input, sender: ComponentSender<Self>) {
        if !self.passes_gate(&msg, &sender) {
            return;
        }
        match msg {
            AppMsg::SelectionChanged => {
                let idx = match self.view_mode {
                    ViewMode::List => self.list_widget.selected_indices(),
                    ViewMode::Grid => self.grid_list.selected_indices(),
                };
                self.sel_count = idx.len();
                self.refresh_info_panel();
                let chosen: Vec<&EntryMeta> = idx.iter().filter_map(|i| self.groups.get(*i)).map(|g| &g.primary).collect();
                self.sel_extractable = !chosen.is_empty() && chosen.iter().all(|e| helpers::is_extractable(e));
                self.sel_precompressed = !chosen.is_empty() && chosen.iter().all(|e| !e.is_dir && waypoint_core::archive::is_already_compressed(&e.path));
                self.sel_single_dir = chosen.len() == 1 && chosen[0].is_dir;
            }
            AppMsg::ShareSelected(kind) => {
                if let Some(i) = match self.view_mode {
                    ViewMode::List => self.list_widget.selected_indices(),
                    ViewMode::Grid => self.grid_list.selected_indices(),
                }
                .first()
                {
                    self.context_idx = Some(*i as i32);
                    sender.input(match kind {
                        0 => AppMsg::ContextShareEmail,
                        1 => AppMsg::ContextShareBluetooth,
                        _ => AppMsg::ContextShareKdeConnect,
                    });
                }
            }
            AppMsg::SetIconSize(size) => {
                self.icon_size = size;
                self.view_mode = if size <= 34 { ViewMode::List } else { ViewMode::Grid };
                self.split_pane.emit(split_pane::SplitPaneMsg::SetViewGrid(self.view_mode == ViewMode::Grid));
                self.zoom_gen.set(self.zoom_gen.get() + 1);
                sender.input(AppMsg::ZoomSettled(self.zoom_gen.get()));
            }
            AppMsg::ToggleViewMode => {
                let next = if self.view_mode == ViewMode::List { ViewMode::Grid } else { ViewMode::List };
                sender.input(AppMsg::SetViewMode(next));
            }
            AppMsg::SetSortAscending(asc) => {
                if self.sort_ascending != asc {
                    let field = self.sort_field;
                    // SetSort sobre el mismo campo invierte el sentido.
                    sender.input(AppMsg::SetSort(field));
                }
            }
            AppMsg::ToggleInstalledApps => {
                sender.input(AppMsg::SetShowInstalledApps(!self.show_installed_apps));
            }
            AppMsg::ToggleCommandBarItem(id) => {
                if let Some(pos) = self.command_bar_hidden.iter().position(|h| *h == id) {
                    self.command_bar_hidden.remove(pos);
                } else {
                    self.command_bar_hidden.push(id);
                }
                let mut p = preferences::load();
                p.command_bar_hidden = self.command_bar_hidden.clone();
                preferences::save(&p);
            }
            AppMsg::SetTwoRowLayout(v) => {
                self.two_rows = v;
                let mut p = preferences::load();
                p.two_row_layout = self.two_rows;
                preferences::save(&p);
            }
            AppMsg::DismissError => {
                self.error = None;
            }
            AppMsg::ClearSearch => {
                self.search_entry_widget.set_text("");
                match self.view_mode {
                    ViewMode::List => self.list_widget.widget().grab_focus(),
                    ViewMode::Grid => self.grid_list.widget().grab_focus(),
                };
            }
            AppMsg::ShowNotice(msg) => {
                self.notice = Some(msg);
                let my_gen = self.notice_gen.get().wrapping_add(1);
                self.notice_gen.set(my_gen);
                let s = sender.clone();
                gtk::glib::timeout_add_local_once(std::time::Duration::from_secs(3), move || {
                    s.input(AppMsg::ClearNoticeGen(my_gen));
                });
            }
            AppMsg::DismissNotice => {
                self.notice = None;
            }
            AppMsg::ClearNoticeGen(g) => {
                if self.notice_gen.get() == g {
                    self.notice = None;
                }
            }
            AppMsg::Navigate(path) if path.starts_with("busqueda:") => {
                sender.input(AppMsg::RunSavedSearch(path["busqueda:".len()..].to_string()));
            }
            AppMsg::Navigate(path) if waypoint_core::fs_ops::is_remote_uri(&path) => {
                sender.input(AppMsg::MountAndOpen(path));
            }
            AppMsg::Navigate(path) => {
                // Pedido real: "al poner una dirección de un archivo (no
                // una carpeta) pon la opción de abrir el archivo o
                // simplemente ir a esa carpeta y seleccionar el
                // archivo" — antes, escribir la ruta de un ARCHIVO en la
                // barra de dirección y darle Enter intentaba LISTARLA
                // como si fuera una carpeta, y fallaba. Mismo criterio
                // que Windows Explorer/Nautilus: si lo que se escribió
                // es un archivo de verdad, navega a la carpeta que lo
                // contiene y lo deja seleccionado ahí — abrir el archivo
                // en sí sigue siendo un solo doble clic de distancia una
                // vez que se ve, sin arriesgarse a lanzar algo por typo.
                let p = std::path::Path::new(&path);
                if p.is_file() {
                    if let Some(parent) = p.parent() {
                        self.pending_select_after_load = Some(path.clone());
                        self.navigate(parent.to_string_lossy().to_string(), &sender);
                        return;
                    }
                }
                self.navigate(path, &sender);
            }
            AppMsg::OpenTrash => {
                self.mode = Mode::Trash;
                self.current_path = "Papelera".to_string();
                self.here = context_menu::Place::default();
                // Salir del modo carpeta libera el watcher del panel — sin
                // esto quedaba vivo observando la última carpeta visitada
                // mientras se mira la papelera (inofensivo, pero es un
                // inotify al viento).
                self.dir_watch = None;
                // Mismo motivo que navegar a una carpeta distinta (ver
                // load()) — un filtro que quedó escrito en una carpeta
                // no debería seguir aplicándose acá, ahora que la
                // búsqueda también filtra la papelera (ver
                // AppMsg::SearchChanged).
                self.search_query.clear();
                self.search_entry_widget.set_text("");
                self.reload_trash();
                // Bug real reportado: "la barra de dirección se queda en
                // la carpeta donde estaba" al entrar a la papelera —
                // rebuild_breadcrumb() solo se llamaba desde load()
                // (navegación normal de carpeta), reload_trash() no pasa
                // por ahí.
                self.rebuild_breadcrumb(&sender);
                // Bug real reportado: "la carpeta activa no se muestra en
                // el panel izquierdo" al entrar a la papelera — mismo
                // motivo, load() es el único lugar que mandaba esto.
                self.sidebar.emit(sidebar::SidebarMsg::SetCurrentPath("Papelera".to_string()));
                // Bug real reportado: "se queda la caja seleccionada
                // vieja" al entrar a la papelera — la selección real de
                // la vista de carpeta (list_widget/grid_widget) no se
                // limpiaba al cambiar a modo Papelera, así que quedaba
                // "seleccionado" un archivo de la carpeta anterior que ni
                // siquiera se ve ahora.
                self.list_widget.unselect_all();
                self.grid_list.unselect_all();
                // Bug real reportado: "el nombre de la papelera no se
                // actualiza en la pestaña" — mismo motivo que los tres
                // de arriba, rebuild_tab_bar() también solo se llamaba
                // desde load().
                self.rebuild_tab_bar(&sender);
            }
            AppMsg::ConfirmEmptyTrash => {
                let s = sender.clone();
                dialogs::confirm(
                    &self.window,
                    "Vaciar papelera",
                    &if self.trash_orphans > 0 {
                        i18n::tr_dyn(&format!("¿Vaciar la papelera? Incluye {} archivos sueltos que no aparecen en la lista.", self.trash_orphans))
                    } else {
                        i18n::tr("¿Vaciar la papelera?").to_string()
                    },
                    "Vaciar papelera",
                    true,
                    move || s.input(AppMsg::PerformEmptyTrash),
                );
            }
            AppMsg::PerformEmptyTrash => {
                // Corre en un hilo aparte (revisión a fondo) — vaciar una
                // papelera de 20 GB era un borrado sincrónico en el hilo de
                // GTK con la ventana entera congelada y sin ningún indicio de
                // qué pasaba. busy_label/busy_flag dan el feedback y el freno
                // de "¿salir igual?" al cerrar la ventana a mitad de vaciado.
                self.busy_label = Some("Vaciando papelera…".to_string());
                self.busy_flag.set(true);
                let s = sender.clone();
                std::thread::spawn(move || {
                    s.input(AppMsg::EmptyTrashDone(fs_ops::empty_trash()));
                });
            }
            AppMsg::EmptyTrashDone(result) => {
                self.busy_label = None;
                self.busy_flag.set(false);
                if let Err(e) = result {
                    self.error = Some(format!("No se pudo vaciar la papelera: {e}"));
                }
                self.reload_trash();
                self.sidebar.emit(sidebar::SidebarMsg::Refresh);
            }
            AppMsg::RestoreSelectedTrash => {
                let entries: Vec<TrashEntry> = self.trash_entries.widget().selected_rows().into_iter().filter_map(|r| self.trash_entries.get(r.index() as usize).map(|row| row.entry.clone())).collect();
                if entries.is_empty() {
                    return;
                }
                // Corre en un hilo aparte — restaurar cientos de ítems era
                // un loop sincrónico en el handler (un .trashinfo por ítem).
                let s = sender.clone();
                std::thread::spawn(move || {
                    let mut had_error = false;
                    for entry in entries {
                        if fs_ops::restore_trash_entry(&entry.id).is_err() {
                            had_error = true;
                        }
                    }
                    s.input(AppMsg::RestoreSelectedTrashDone(had_error));
                });
            }
            AppMsg::RestoreSelectedTrashDone(had_error) => {
                if had_error {
                    self.error = Some("No se pudieron restaurar algunos ítems".to_string());
                }
                self.reload_trash();
                self.sidebar.emit(sidebar::SidebarMsg::Refresh);
            }
            AppMsg::ConfirmDeleteSelectedTrashForever => {
                let selected: Vec<TrashEntry> = self.trash_entries.widget().selected_rows().into_iter().filter_map(|r| self.trash_entries.get(r.index() as usize).map(|row| row.entry.clone())).collect();
                if selected.is_empty() {
                    return;
                }
                let pairs: Vec<(String, String)> = selected.iter().map(|e| (e.name.clone(), e.id.clone())).collect();
                // Carpetas vacías: no hay nada que perder. (`size` de una carpeta es cuántos elementos tiene.)
                if selected.iter().all(|e| e.is_dir && e.size == 0) {
                    sender.input(AppMsg::PerformDeleteSelectedTrashForever(pairs));
                    return;
                }
                let n = pairs.len();
                let msg = if n == 1 {
                    format!("¿Eliminar «{}» para siempre?", pairs[0].0)
                } else {
                    format!("¿Eliminar {n} elementos para siempre?")
                };
                let s = sender.clone();
                dialogs::confirm(&self.window, "Eliminar para siempre", &msg, "Eliminar para siempre", true, move || {
                    s.input(AppMsg::PerformDeleteSelectedTrashForever(pairs.clone()));
                });
            }
            AppMsg::PerformDeleteSelectedTrashForever(pairs) => {
                // En un hilo aparte: borrar una carpeta grande congelaba la ventana.
                self.busy_label = Some("Eliminando…".to_string());
                self.busy_flag.set(true);
                let s = sender.clone();
                std::thread::spawn(move || {
                    let ids = pairs.into_iter().map(|(_, id)| id).collect();
                    s.input(AppMsg::TrashForeverDone(fs_ops::delete_trash_items_forever(ids)));
                });
            }
            AppMsg::TrashForeverDone(result) => {
                self.busy_label = None;
                self.busy_flag.set(false);
                if let Err(e) = result {
                    self.error = Some(format!("No se pudo eliminar: {e}"));
                }
                self.refresh_space();
                if self.mode == Mode::Trash {
                    self.reload_trash();
                }
                self.sidebar.emit(sidebar::SidebarMsg::Refresh);
            }
            AppMsg::EntryActivatedIndex(idx) => {
                if let Some(entry) = self.groups.get(idx as usize).map(|g| g.primary.clone()) {
                    self.activate_entry(entry, &sender);
                }
            }
            AppMsg::TrashResized(width) => {
                if self.fit_trash_columns(width) && self.mode == Mode::Trash {
                    self.reload_trash();
                }
            }
            AppMsg::TrashSelectionChanged => {
                // Nada que calcular acá: el único propósito del mensaje es
                // generar un update del modelo para que los #[watch] de la
                // barra de estado re-evalúen (el contador de abajo es lo
                // que fuerza que el update "cambie" algo).
                self.trash_sel_gen = self.trash_sel_gen.wrapping_add(1);
            }
            AppMsg::GoBack => {
                if let Some(prev) = self.back.pop() {
                    // Pedido real: "la app pierde muy fácil el foco de
                    // qué carpeta/archivo estaba seleccionada a la hora
                    // de avanzar/retroceder entre carpetas". Mismo
                    // mecanismo que ya existe para "escribir la ruta de
                    // un archivo en la barra de dirección" (pending_
                    // select_after_load, ver handle_dir_load_done): si
                    // la carpeta de la que nos vamos resulta ser hija
                    // DIRECTA de a dónde volvemos, queda seleccionada de
                    // una — si no lo es (atrás/adelante saltó a algo sin
                    // relación de parentesco), reselect_by_paths
                    // simplemente no encuentra nada que resaltar, sin
                    // ningún efecto raro.
                    self.pending_select_after_load = Some(self.current_path.clone());
                    self.forward.push(self.current_path.clone());
                    self.load(&prev, &sender);
                }
            }
            AppMsg::HistoryMenu(forward) => {
                let (menu, list) = if forward { (&self.fwd_menu, &self.forward) } else { (&self.back_menu, &self.back) };
                let list: Vec<String> = list.iter().rev().take(12).cloned().collect();
                if list.is_empty() {
                    return;
                }
                let home = waypoint_core::user_dirs::get_user_dirs().home;
                let b = gtk::Box::new(gtk::Orientation::Vertical, 2);
                b.set_margin_all(4);
                b.set_width_request(170);
                for (i, path) in list.iter().enumerate() {
                    let name = if path == &home {
                        crate::i18n::tr("Inicio").to_string()
                    } else if path.trim_start_matches('/') == "Papelera" {
                        crate::i18n::tr("Papelera").to_string()
                    } else {
                        match path.strip_prefix("etiqueta:") { Some(t) => format!("{}: {}", crate::i18n::tr("Etiqueta"), crate::i18n::tr_dyn(t)), None => crate::helpers::path_title(path) }
                    };
                    let btn = gtk::Button::with_label(&name);
                    btn.add_css_class("flat");
                    btn.set_tooltip_text(Some(path));
                    if let Some(l) = btn.child().and_then(|c| c.downcast::<gtk::Label>().ok()) {
                        l.set_xalign(0.0);
                        l.set_margin_start(6);
                        l.set_margin_end(6);
                        l.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
                        l.set_max_width_chars(32);
                    }
                    let (s, menu) = (sender.clone(), menu.clone());
                    btn.connect_clicked(move |_| {
                        menu.popdown();
                        s.input(AppMsg::GoHistory(forward, i + 1));
                    });
                    b.append(&btn);
                }
                menu.set_child(Some(&b));
                menu.popup();
            }
            AppMsg::GoHistory(forward, n) => {
                // Los pasos intermedios se apilan en el historial opuesto, como si se hubieran
                // recorrido de a uno; el último lo hace GoBack/GoForward.
                for _ in 1..n {
                    if forward {
                        if let Some(p) = self.forward.pop() {
                            self.back.push(self.current_path.clone());
                            self.current_path = p;
                        }
                    } else if let Some(p) = self.back.pop() {
                        self.forward.push(self.current_path.clone());
                        self.current_path = p;
                    }
                }
                sender.input(if forward { AppMsg::GoForward } else { AppMsg::GoBack });
            }
            AppMsg::GoForward => {
                if let Some(next) = self.forward.pop() {
                    self.pending_select_after_load = Some(self.current_path.clone());
                    self.back.push(self.current_path.clone());
                    self.load(&next, &sender);
                }
            }
            AppMsg::GoUp if self.current_path.starts_with("etiqueta:") => {
                let home = waypoint_core::user_dirs::get_user_dirs().home;
                self.navigate(home, &sender);
            }
            AppMsg::GoUp => {
                // Adentro de un comprimido, "subir" tiene DOS casos —
                // std::path::Path no entiende nuestro separador "!/", así
                // que esto necesita su propia lógica en vez de la de
                // siempre.
                // Mismo mecanismo que GoBack/GoForward (ver ese
                // comentario grande) — "subir" es el caso MÁS común de
                // perder el rastro de dónde estabas, así que acá importa
                // todavía más: la carpeta de la que subimos SIEMPRE es
                // hija directa de a dónde vamos, así que esto va a
                // encontrar algo para resaltar prácticamente siempre.
                let leaving = self.current_path.clone();
                if let Some((archive_path, internal)) = waypoint_core::archive::parse_virtual_path(&self.current_path) {
                    if internal.is_empty() {
                        // Ya en la raíz del comprimido — "subir" sale del
                        // todo, a la carpeta real que lo contiene.
                        if let Some(parent) = std::path::Path::new(&archive_path).parent() {
                            self.pending_select_after_load = Some(leaving);
                            self.navigate(parent.to_string_lossy().to_string(), &sender);
                        }
                    } else {
                        // Un nivel más arriba ADENTRO del comprimido.
                        let trimmed = internal.trim_end_matches('/');
                        let up_internal = trimmed.rsplit_once('/').map(|(head, _)| head).unwrap_or("");
                        let target = if up_internal.is_empty() {
                            waypoint_core::archive::make_virtual_root(&archive_path)
                        } else {
                            format!("{archive_path}{}{up_internal}", waypoint_core::archive::VIRTUAL_SEP)
                        };
                        self.pending_select_after_load = Some(leaving);
                        self.navigate(target, &sender);
                    }
                } else if let Some(parent) = std::path::Path::new(&self.current_path).parent() {
                    let parent = parent.to_string_lossy().to_string();
                    if !parent.is_empty() {
                        self.pending_select_after_load = Some(leaving);
                        self.navigate(parent, &sender);
                    }
                }
            }
            AppMsg::ContextMenuAt(idx, x, y) => {
                self.context_idx = Some(idx);
                // Coordenadas en espacio de la Box ENVOLTORIO (el nuevo padre
                // del popover, ver reparent_popover_to_active_view) — las que
                // llegan vienen en espacio de entry_list/grid_widget.
                let (wx, wy) = match self.view_mode {
                    ViewMode::List => self.list_widget.widget().translate_coordinates(&self.list_wrap_box, x, y).unwrap_or((x, y)),
                    ViewMode::Grid => self.grid_list.widget().translate_coordinates(&self.grid_wrap_box, x, y).unwrap_or((x, y)),
                };
                self.context_pos = (wx, wy);
                // Clic derecho también selecciona — pedido real: "que los
                // archivos se seleccionen con clic izquierdo O derecho".
                // Si el ítem ya era parte de la selección actual, se deja
                // la selección como estaba (clic derecho sobre una
                // multi-selección para operar sobre todas a la vez, mismo
                // criterio que cualquier explorador de archivos).
                match self.view_mode {
                    ViewMode::List => {
                        if !self.list_widget.is_selected(idx) {
                            self.list_widget.select_only(&[idx]);
                        }
                    }
                    ViewMode::Grid => {
                        if !self.grid_list.is_selected(idx) {
                            self.grid_list.select_only(&[idx]);
                        }
                    }
                }
                self.fill_secondary_menu(idx, &sender);
                let targets: Vec<waypoint_core::service_menus::Target> = self
                    .selected_entries()
                    .iter()
                    .map(|e| waypoint_core::service_menus::Target { path: e.path.clone(), is_dir: e.is_dir, mime: e.mime.clone() })
                    .collect();
                let actions = self.service_buttons(&self.context_popover, targets, &sender);
                self.context_menu.set_services(actions);
                if let Some(target) = self.menu_target(idx) {
                    self.context_menu.adapt(&target);
                }
                self.reparent_popover_to_active_view(&self.context_popover.clone());
                // wx/wy ya están en espacio de la envoltorio (padre del popover).
                let rect = gtk::gdk::Rectangle::new(wx as i32, wy as i32, 1, 1);
                self.context_popover.set_pointing_to(Some(&rect));
                self.context_popover.popup();
            }
            AppMsg::FocusFirstMenuEntry => {
                if let Some(first) = self.context_popover.child().and_then(|c| helpers::first_button(&c)) {
                    popmenu::set_keyboard(&self.context_popover, true);
                    first.grab_focus();
                    gtk::prelude::GtkWindowExt::set_focus_visible(&self.window, true);
                }
            }
            AppMsg::SwapPrimary(path) => {
                // Si el archivo ya es el principal "intercambiado", se deshace; si no, se
                // intercambia con el principal actual de su grupo.
                if !self.swapped_primaries.remove(&path) {
                    // El principal actual de ese grupo deja de estar intercambiado.
                    if let Some(g) = self.groups.iter().find(|g| g.secondary.iter().any(|e| e.path == path)) {
                        self.swapped_primaries.remove(&g.primary.path);
                    }
                    self.swapped_primaries.insert(path);
                }
                let cur = self.current_path.clone();
                self.load(&cur, &sender);
            }
            AppMsg::OpenSecondary(path) => {
                if let Some(entry) = self.groups.iter().flat_map(|g| g.secondary.iter()).find(|e| e.path == path).cloned() {
                    self.activate_entry(entry, &sender);
                } else {
                    let _ = fs_ops::open_path(path);
                }
            }
            AppMsg::BackgroundMenuAt(x, y) => {
                // Coordenadas en espacio de la Box ENVOLTORIO (el nuevo padre
                // del popover) — las que llegan vienen traducidas a espacio
                // de entry_list/grid_widget por los gestos del view!.
                let (wx, wy) = match self.view_mode {
                    ViewMode::List => self.list_widget.widget().translate_coordinates(&self.list_wrap_box, x, y).unwrap_or((x, y)),
                    ViewMode::Grid => self.grid_list.widget().translate_coordinates(&self.grid_wrap_box, x, y).unwrap_or((x, y)),
                };
                self.background_pos = (wx, wy);
                let here = waypoint_core::service_menus::Target { path: self.current_path.clone(), is_dir: true, mime: None };
                let targets = if self.mode == Mode::Folder && std::path::Path::new(&self.current_path).is_dir() { vec![here] } else { Vec::new() };
                self.fill_background_services(targets, &sender);
                if let Some(menu) = &self.background_menu {
                    let parent_writable = std::path::Path::new(&self.current_path).parent().is_some_and(|p| fs_ops::dir_writable(&p.to_string_lossy()));
                    let paste_label = if self.clipboard.is_some() || sysclip::has_files() {
                        sysclip::new_file_label().or(Some("Pegar"))
                    } else {
                        sysclip::new_file_label()
                    };
                    menu.adapt(context_menu::Place::of(&self.current_path), parent_writable, paste_label);
                }
                self.reparent_popover_to_active_view(&self.background_popover.clone());
                let rect = gtk::gdk::Rectangle::new(wx as i32, wy as i32, 1, 1);
                self.background_popover.set_pointing_to(Some(&rect));
                self.background_popover.popup();
            }
            AppMsg::ContextOpen => self.open_context(&sender),
            AppMsg::ContextRevealInFolder => {
                if let Some(entry) = self.context_entry() {
                    // Navigate con la ruta de un archivo entra a su carpeta y lo deja seleccionado.
                    sender.input(AppMsg::Navigate(entry.path));
                }
            }
            AppMsg::ContextOpenInNewTab => {
                if let Some(path) = self.context_browsable() {
                    sender.input(AppMsg::NewTabAt(path));
                }
            }
            AppMsg::ContextOpenInWindow => {
                if let Some(path) = self.context_browsable() {
                    self.spawn_window(&path, false);
                }
            }
            AppMsg::ContextOpenInSplit => {
                if let Some(path) = self.context_browsable() {
                    if !self.split_view {
                        sender.input(AppMsg::ToggleSplitView);
                        // Después de abrir el panel (que arranca en la carpeta actual).
                        let s = sender.clone();
                        gtk::glib::idle_add_local_once(move || s.input(AppMsg::NavigateSplit(path)));
                    } else {
                        self.split_pane.emit(split_pane::SplitPaneMsg::Navigate(path));
                    }
                }
            }
            AppMsg::NavigateSplit(path) => self.split_pane.emit(split_pane::SplitPaneMsg::Navigate(path)),
            AppMsg::ContextOpenTerminal => {
                if let Some(entry) = self.context_entry() {
                    if let Err(e) = waypoint_core::terminal::open_terminal(entry.path) {
                        self.error = Some(format!("No se pudo abrir una terminal: {e}"));
                    }
                }
            }
            AppMsg::ContextPasteInto => {
                if let Some(entry) = self.context_entry() {
                    self.paste_dest = Some(entry.path);
                    self.start_paste(&sender);
                }
            }
            AppMsg::ContextSetWallpaper => {
                if let Some(entry) = self.context_entry() {
                    self.set_wallpaper(entry.path, &sender);
                }
            }
            AppMsg::ContextDelete => {
                let paths = self.context_paths_cascaded(|g| g.cascade_delete);
                if !paths.is_empty() {
                    if needs_delete_confirmation(&paths) {
                        self.confirm_delete(paths, &sender);
                    } else {
                        sender.input(AppMsg::PerformDelete(paths));
                    }
                }
            }
            AppMsg::RefreshSpace => {
                self.refresh_space();
                // La carpeta que se ve pudo desaparecer sin avisar (se renombró una de más arriba).
                self.check_folder_gone(&sender);
            }
            AppMsg::FolderGone(was, up) => {
                // Borrada o movida desde fuera: se pasa a la carpeta más cercana que sigue ahí.
                if self.mode == Mode::Folder && was == self.current_path {
                    self.load(&up, &sender);
                }
            }
            AppMsg::FreeSpace(path, free) => self.free_space.borrow_mut().arrived(path, free),
            AppMsg::CreateInOtherPane(dir, name, is_dir) => {
                let name = fs_ops::unique_create_name(&dir, &name);
                let made = if is_dir { fs_ops::create_dir(dir, name) } else { fs_ops::create_file(dir, name) };
                match made {
                    Ok(path) => self.push_undo(UndoAction::Create { path }),
                    Err(e) => self.error = Some(format!("No se pudo crear: {e}")),
                }
                self.refresh_split();
            }
            AppMsg::Refresh => {
                self.check_folder_gone(&sender);
                self.refresh_space();
                let path = self.current_path.clone();
                self.error = None;
                self.load(&path, &sender);
            }
            AppMsg::PopulateActiveFactory => {
                self.populate_active_factory(true);
            }
            AppMsg::DeleteSelected => {
                let paths = self.selected_paths_cascaded(|g| g.cascade_delete);
                if paths.is_empty() {
                    // nada seleccionado, no hay nada que hacer
                } else if needs_delete_confirmation(&paths) {
                    // Pedido real: "no hace falta que pida confirmación
                    // para eliminar todos los archivos, solo carpetas con
                    // archivos adentro" — antes SIEMPRE pedía confirmación,
                    // hasta para un solo archivo suelto. Ahora solo si hay
                    // alguna carpeta CON CONTENIDO en la selección (perder
                    // eso de un clic de más sí duele) — un archivo suelto,
                    // o una carpeta vacía, van directo a la papelera (no
                    // se borran de verdad, no hace falta frenar el flujo).
                    // Adentro de un comprimido esto SIEMPRE confirma (ver
                    // needs_delete_confirmation) — ahí no hay papelera.
                    self.confirm_delete(paths, &sender);
                } else {
                    sender.input(AppMsg::PerformDelete(paths));
                }
            }
            AppMsg::DeleteSelectedPermanent => {
                // Dentro de un comprimido ya se borra "para siempre" con el Supr común.
                let paths = self.selected_paths_cascaded(|g| g.cascade_delete);
                if paths.iter().any(|p| waypoint_core::archive::parse_virtual_path(p).is_some()) {
                    sender.input(AppMsg::DeleteSelected);
                } else if !paths.is_empty() {
                    sender.input(AppMsg::DeleteNoTrashAsk(paths));
                }
            }
            AppMsg::ServiceFailed(e) => self.error = Some(e),
            AppMsg::GoHome => {
                if let Some(home) = std::env::var_os("HOME") {
                    self.navigate(home.to_string_lossy().to_string(), &sender);
                }
            }
            AppMsg::PropertiesSelected => {
                // Varios elementos: propiedades de la selección entera.
                let sel = self.selected_entries();
                if sel.len() > 1 {
                    {
                    let s = sender.clone();
                    properties::show_multi(&self.window, sel, move || s.input(AppMsg::Refresh));
                }
                    return;
                }
                // Con selección: sus propiedades; sin nada seleccionado: las de la carpeta actual.
                let path = self.selected_entries().first().map(|e| e.path.clone()).unwrap_or_else(|| self.current_path.clone());
                if path.starts_with('/') {
                    self.show_properties(path, &sender);
                }
            }
            AppMsg::ReopenClosedTab => {
                if let Some(path) = self.closed_tabs.pop() {
                    sender.input(AppMsg::NewTabAt(path));
                }
            }
            AppMsg::CloseOtherTabs(keep) => {
                if keep < self.tabs.len() && self.tabs.len() > 1 {
                    self.tabs[self.active_tab] = TabState { path: self.current_path.clone(), back: self.back.clone(), forward: self.forward.clone() };
                    for (i, t) in self.tabs.iter().enumerate() {
                        if i != keep {
                            self.closed_tabs.push(t.path.clone());
                        }
                    }
                    let kept = self.tabs[keep].clone();
                    let was_active = keep == self.active_tab;
                    self.tabs = vec![kept.clone()];
                    self.active_tab = 0;
                    self.back = kept.back;
                    self.forward = kept.forward;
                    if was_active {
                        self.rebuild_tab_bar(&sender);
                    } else {
                        self.load(&kept.path, &sender);
                    }
                }
            }
            AppMsg::CloseTabsRight(from) => {
                if from + 1 < self.tabs.len() {
                    self.tabs[self.active_tab] = TabState { path: self.current_path.clone(), back: self.back.clone(), forward: self.forward.clone() };
                    for t in self.tabs.iter().skip(from + 1) {
                        self.closed_tabs.push(t.path.clone());
                    }
                    self.tabs.truncate(from + 1);
                    if self.active_tab > from {
                        self.active_tab = from;
                        let t = self.tabs[from].clone();
                        self.back = t.back;
                        self.forward = t.forward;
                        self.load(&t.path, &sender);
                    } else {
                        self.rebuild_tab_bar(&sender);
                    }
                }
            }
            AppMsg::PerformDelete(paths) => self.delete_paths(paths, &sender),
            AppMsg::DeleteFromOutside(paths) => {
                if needs_delete_confirmation(&paths) {
                    self.confirm_delete(paths, &sender);
                } else {
                    self.delete_paths(paths, &sender);
                }
            }
            AppMsg::DeleteNoTrashAsk(paths) => {
                if fs_ops::only_empty_dirs(&paths) {
                    sender.input(AppMsg::RemoveEmptyDirs(paths));
                    return;
                }
                let s = sender.clone();
                let n = paths.len();
                let msg = if n == 1 {
                    let name = std::path::Path::new(&paths[0]).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                    // Una carpeta que se ve vacía puede tener ocultos: se dice, para que se entienda la pregunta.
                    if !self.show_hidden && fs_ops::only_hidden_inside(&paths[0]) {
                        format!("«{name}» tiene archivos ocultos. ¿Eliminarla para siempre?")
                    } else {
                        format!("¿Eliminar «{name}» para siempre?")
                    }
                } else {
                    format!("¿Eliminar {n} elementos para siempre?")
                };
                dialogs::confirm(&self.window, "Eliminar para siempre", &msg, "Eliminar para siempre", true, move || {
                    s.input(AppMsg::PerformDeletePermanent(paths.clone()));
                });
            }
            AppMsg::DeleteNoTrash(paths) => {
                if fs_ops::only_empty_dirs(&paths) {
                    sender.input(AppMsg::RemoveEmptyDirs(paths));
                    return;
                }
                let s = sender.clone();
                let n = paths.len();
                let msg = if n == 1 {
                    let name = std::path::Path::new(&paths[0]).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                    format!("Aquí no hay papelera. ¿Eliminar «{name}» para siempre?")
                } else {
                    format!("Aquí no hay papelera. ¿Eliminar {n} elementos para siempre?")
                };
                dialogs::confirm(&self.window, "Eliminar para siempre", &msg, "Eliminar para siempre", true, move || {
                    s.input(AppMsg::PerformDeletePermanent(paths.clone()));
                });
            }
            AppMsg::RemoveEmptyDirs(paths) => {
                let s = sender.clone();
                std::thread::spawn(move || s.input(AppMsg::DeleteDone(fs_ops::remove_empty_dirs(paths), None, Vec::new())));
            }
            AppMsg::PerformDeletePermanent(paths) => {
                let s = sender.clone();
                std::thread::spawn(move || s.input(AppMsg::DeleteDone(fs_ops::delete_permanently(paths), None, Vec::new())));
            }
            AppMsg::DeleteDone(result, min_index, mut undo_items) => {
                // Con un error a medias, lo que sí salió tiene que poder deshacerse.
                undo_items.retain(|(name, parent)| std::fs::symlink_metadata(std::path::Path::new(parent).join(name)).is_err());
                if let Err(e) = result {
                    self.error = Some(format!("No se pudo eliminar: {e}"));
                } else {
                    // Pedido real: "al eliminar se selecciona solo otro archivo". Ya no se
                    // selecciona nada; el scroll se conserva porque el repoblado quita solo
                    // las filas borradas (ver populate_active_factory).
                    self.pending_select_index_after_load = None;
                    // El teclado sigue donde estaba (sin seleccionar nada); sin esto el foco
                    // saltaba a la cabecera de las columnas.
                    self.focus_index_after_load = min_index;
                }
                if !undo_items.is_empty() {
                    self.push_undo(UndoAction::Delete(undo_items));
                }
                self.refresh_split();
                let path = self.current_path.clone();
                self.load(&path, &sender);
            }
            AppMsg::RestoreTrashItem(entry) => {
                if let Err(e) = fs_ops::restore_trash_entry(&entry.id) {
                    self.error = Some(format!("No se pudo restaurar: {e}"));
                }
                self.reload_trash();
                self.sidebar.emit(sidebar::SidebarMsg::Refresh);
            }
            AppMsg::ContextRename => self.start_rename_or_batch(&sender),
            AppMsg::RenameSelected => self.start_rename_or_batch(&sender),
            AppMsg::PerformBatchRename(paths, rule) => {
                // Para deshacer — batch_rename es determinístico dado
                // (paths, base_name), así que se puede reconstruir el par
                // (ruta vieja, ruta nueva) de acá mismo sin que fs_ops
                // tenga que devolver nada extra.
                let dir = paths.first().and_then(|p| std::path::Path::new(p).parent()).map(|p| p.to_path_buf());
                let new_names = fs_ops::batch_names(&paths, &rule);
                match fs_ops::batch_rename_rule(paths.clone(), &rule) {
                    Err(e) => self.error = Some(format!("No se pudo renombrar en lote: {e}")),
                    Ok(()) => {
                        if let Some(dir) = dir {
                            let pairs: Vec<(String, String)> = paths.into_iter().zip(new_names).map(|(old, name)| (old, dir.join(name).to_string_lossy().to_string())).collect();
                            self.push_undo(UndoAction::BatchRename(pairs));
                        }
                    }
                }
                let cur = self.current_path.clone();
                self.load(&cur, &sender);
            }
            AppMsg::CancelRename => {
                vlist::set_tooltips_enabled(true);
                self.rename_entry.set_visible(false);
                self.rename_scroller.set_visible(false);
                if let Some(lbl) = self.rename_hidden_label.borrow_mut().take() {
                    lbl.set_opacity(1.0);
                }
                self.renaming_path = None;
            }
            AppMsg::PerformRenamePopover(new_name) => {
                vlist::set_tooltips_enabled(true);
                self.rename_entry.set_visible(false);
                self.rename_scroller.set_visible(false);
                if let Some(lbl) = self.rename_hidden_label.borrow_mut().take() {
                    lbl.set_opacity(1.0);
                }
                let Some(path) = self.renaming_path.take() else { return };
                let unchanged = std::path::Path::new(&path).file_name().is_some_and(|n| n.to_string_lossy() == new_name.as_str());
                if new_name.trim().is_empty() || unchanged {
                    return;
                }
                // Cambiar la extensión de un archivo se pregunta (las carpetas no tienen).
                if !self.renaming_is_dir && dialogs::changes_extension(&path, &new_name) {
                    let s = sender.clone();
                    let (path2, new_name2) = (path.clone(), new_name.clone());
                    dialogs::ask_extension_change(&self.window, &path, &new_name, move || s.input(AppMsg::ConfirmedRename(path2.clone(), new_name2.clone())));
                } else {
                    self.perform_rename_and_record_undo(path, new_name);
                    let cur = self.current_path.clone();
                    self.load(&cur, &sender);
                }
            }
            AppMsg::ConfirmedRename(path, new_name) => {
                self.perform_rename_and_record_undo(path, new_name);
                let cur = self.current_path.clone();
                self.load(&cur, &sender);
            }
            AppMsg::EnterPathEditMode => {
                self.path_edit_mode = true;
                // grab_focus acá mismo no serviría — la Entry todavía
                // está con set_visible:false en este instante (el
                // #[watch] recién se aplica después de que update()
                // termine) y GTK no deja enfocar un widget escondido.
                // idle_add_local_once difiere un tick, mismo truco que ya
                // usa icon_theme_dialog.rs para "dejar que la ventana se
                // muestre primero".
                let entry = self.path_entry_widget.clone();
                let path = self.current_path.clone();
                gtk::glib::idle_add_local_once(move || {
                    entry.grab_focus();
                    // Recién ahora se ve: poner el texto aquí trae las subcarpetas y las
                    // muestra (mientras está escondida el autocompletado no lee nada).
                    entry.set_text(&path);
                    // El autocompletado en línea agrega la "/" final en el siguiente ciclo: la
                    // selección va después para que abarque toda la ruta.
                    gtk::glib::idle_add_local_once(move || entry.select_region(0, -1));
                });
            }
            AppMsg::ExitPathEditMode => {
                // Si la barra de dirección sigue con el foco al esconderse, GTK se lo
                // pasa al siguiente widget enfocable: el cuadro de búsqueda (en la
                // papelera nada más lo reclama, y quedaba escribiendo ahí). Se suelta
                // el foco ANTES; un clic sobre una fila lo vuelve a tomar después.
                // (El foco real lo tiene el GtkText interno del Entry, no el Entry.)
                let focused_in_path = gtk::prelude::GtkWindowExt::focus(&self.window).is_some_and(|w| w == *self.path_entry_widget.upcast_ref::<gtk::Widget>() || w.is_ancestor(&self.path_entry_widget));
                if self.path_edit_mode && focused_in_path {
                    gtk::prelude::GtkWindowExt::set_focus(&self.window, None::<&gtk::Widget>);
                }
                self.path_edit_mode = false;
            }
            AppMsg::DebugTriggerRename(i) => {
                if let Some(g) = self.groups.get(i) {
                    let entry = g.primary.clone();
                    self.reselect_by_paths(std::slice::from_ref(&entry.path));
                    self.start_rename(entry);
                }
            }
            AppMsg::SelectAll => {
                match self.view_mode {
                    ViewMode::List => self.list_widget.select_all(),
                    ViewMode::Grid => self.grid_list.select_all(),
                }
            }
            AppMsg::InvertSelection => {
                match self.view_mode {
                    ViewMode::List => self.list_widget.invert_selection(),
                    ViewMode::Grid => self.grid_list.invert_selection(),
                }
            }
            AppMsg::SelectByPatternPrompt => {
                let s = sender.clone();
                dialogs::prompt_text(&self.window, "Seleccionar por patrón", "Nombre o patrón (ej. *.png, foto?):", "", move |p| {
                    s.input(AppMsg::PerformSelectByPattern(p));
                });
            }
            AppMsg::PerformSelectByPattern(pattern) => {
                let matching: Vec<i32> = self.groups.iter().enumerate().filter(|(_, g)| fs_ops::matches_pattern(&pattern, &g.primary.name)).map(|(i, _)| i as i32).collect();
                match self.view_mode {
                    ViewMode::List => self.list_widget.select_only(&matching),
                    ViewMode::Grid => self.grid_list.select_only(&matching),
                }
            }
            AppMsg::FocusSearch => {
                let entry = self.search_entry_widget.clone();
                entry.grab_focus();
                entry.select_region(0, -1);
            }
            AppMsg::ContextProperties => {
                if let Some(entry) = self.context_entry() {
                    let sel = self.selected_entries();
                    if sel.len() > 1 && sel.iter().any(|e| e.path == entry.path) {
                        {
                    let s = sender.clone();
                    properties::show_multi(&self.window, sel, move || s.input(AppMsg::Refresh));
                }
                        return;
                    }
                    self.show_properties(entry.path, &sender);
                }
            }
            // Vista previa rápida (barra espaciadora) — solo con un único
            // archivo seleccionado (sin ambigüedad de cuál mostrar) y que
            // no sea una carpeta (para eso ya está navegar adentro).
            AppMsg::TogglePreview => {
                let selected = self.selected_entries();
                if selected.len() == 1 && !selected[0].is_dir {
                    // Pedido real (revisión de comodidad): "la vista
                    // previa no tiene siguiente/anterior" — se le pasa la
                    // carpeta entera (en el mismo orden que ya se ve,
                    // filtrando carpetas) para que Izquierda/Derecha
                    // puedan recorrerla sin cerrar la ventana.
                    let previewable: Vec<EntryMeta> = self.groups.iter().map(|g| g.primary.clone()).filter(|e| !e.is_dir).collect();
                    let idx = previewable.iter().position(|e| e.path == selected[0].path).unwrap_or(0);
                    preview_dialog::show(&self.window, previewable, idx);
                }
            }
            AppMsg::TypeAhead(ch) => {
                // Pedido real (revisión de comodidad): "no hay
                // autocompletado por letra en la lista" — GtkListBox/
                // GtkFlowBox no traen esto de fábrica (a diferencia de
                // GtkTreeView/ColumnView, que sí tienen interactive-search
                // incorporado). Reinicia el buffer si pasó más de medio
                // segundo desde la última tecla — mismo umbral que usa
                // GTK internamente para su propio interactive-search.
                const TYPE_AHEAD_TIMEOUT: std::time::Duration = std::time::Duration::from_millis(500);
                let now = std::time::Instant::now();
                let fresh = self.type_ahead_last.is_none_or(|last| now.duration_since(last) > TYPE_AHEAD_TIMEOUT);
                if fresh {
                    self.type_ahead_buffer.clear();
                }
                self.type_ahead_buffer.push(ch.to_lowercase().next().unwrap_or(ch));
                self.type_ahead_last = Some(now);
                let buffer = self.type_ahead_buffer.clone();
                if let Some(path) = self.groups.iter().find(|g| g.primary.name.to_lowercase().starts_with(&buffer)).map(|g| g.primary.path.clone()) {
                    self.reselect_by_paths(&[path]);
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
                    Ok(path) => {
                        self.push_undo(UndoAction::Create { path: path.clone() });
                        self.pending_rename_after_load = Some(path);
                    }
                    Err(e) => self.error = Some(format!("No se pudo crear la carpeta: {e}")),
                }
                self.load(&parent, &sender);
            }
            AppMsg::NewFile => {
                // Mismo criterio que Nueva carpeta.
                let parent = self.current_path.clone();
                let name = fs_ops::unique_create_name(&parent, "Documento nuevo.txt");
                match fs_ops::create_file(parent.clone(), name) {
                    Ok(path) => {
                        self.push_undo(UndoAction::Create { path: path.clone() });
                        self.pending_rename_after_load = Some(path);
                    }
                    Err(e) => self.error = Some(format!("No se pudo crear el archivo: {e}")),
                }
                self.load(&parent, &sender);
            }
            AppMsg::NewFileWithName(base_name) => {
                let parent = self.current_path.clone();
                let name = fs_ops::unique_create_name(&parent, base_name);
                match fs_ops::create_file(parent.clone(), name) {
                    Ok(path) => {
                        self.push_undo(UndoAction::Create { path: path.clone() });
                        self.pending_rename_after_load = Some(path);
                    }
                    Err(e) => self.error = Some(format!("No se pudo crear el archivo: {e}")),
                }
                self.load(&parent, &sender);
            }
            AppMsg::BackgroundOpenWith => {
                let path = self.current_path.clone();
                self.show_open_with_for(path, "inode/directory".to_string(), &sender);
            }
            AppMsg::BackgroundOpenTerminal => {
                if let Err(e) = waypoint_core::terminal::open_terminal(self.current_path.clone()) {
                    self.error = Some(format!("No se pudo abrir una terminal: {e}"));
                }
            }
            AppMsg::BackgroundCompress => {
                // Comprimido AL LADO de la carpeta actual (no adentro),
                // mismo criterio espejado que "Extraer aquí" — pedido
                // real: "aprovecha el espacio extra [del menú de fondo]
                // para funciones como... comprimir". Corre en un hilo
                // aparte (ver CompressDone) — comprimir una carpeta
                // grande de verdad tarda, y esto antes trababa la
                // ventana entera mientras tanto.
                let source = self.current_path.clone();
                let src_path = std::path::Path::new(&source);
                match src_path.parent() {
                    None => self.error = Some("No se puede comprimir esta carpeta".to_string()),
                    Some(parent) => {
                        let folder_name = src_path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "Comprimido".to_string());
                        let mut dest = parent.join(format!("{folder_name}.zip"));
                        let mut i = 2;
                        while dest.exists() {
                            dest = parent.join(format!("{folder_name} ({i}).zip"));
                            i += 1;
                        }
                let qlabel = format!("Comprimir: {}", std::path::Path::new(&dest).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default());
                self.run_or_queue(&sender, qlabel, move |me, sender| {
                    let dest = fs_ops::fresh_path(&dest);
                    let s = sender.clone();
                    let progress = me.start_op_progress(sender, "Comprimiendo…", &dest.to_string_lossy());
                std::thread::spawn(move || {
                    let result = waypoint_core::archive::compress_dir_contents(&source, &dest.to_string_lossy(), Some(&progress))
                        ;
                    s.input(AppMsg::CompressDone(result));
                });
                });
            }
        }
    }
            // Pedido real (revisión de comodidad): "no se puede comprimir
            // una selección de archivos, solo la carpeta entera desde el
            // menú de fondo". El .zip resultante queda en la carpeta
            // actual, nombrado según el primer elemento seleccionado (o
            // "Comprimido.zip" si hay varios) — mismo criterio de nombre
            // único que unique_create_name, mismo hilo aparte que
            // BackgroundCompress.
            AppMsg::ContextCompress => {
                let paths = self.context_paths_cascaded(|g| g.cascade_move);
                if paths.is_empty() {
                    return;
                }
                let base_name = compress_base_name(&paths);
                let dir = self.output_dir(&paths);
                let unique_name = fs_ops::unique_create_name(&dir, &format!("{base_name}.zip"));
                let dest = std::path::Path::new(&dir).join(unique_name);
                let qlabel = format!("Comprimir: {}", std::path::Path::new(&dest).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default());
                self.run_or_queue(&sender, qlabel, move |me, sender| {
                    let dest = fs_ops::fresh_path(&dest);
                    let s = sender.clone();
                    let progress = me.start_op_progress(sender, "Comprimiendo…", &dest.to_string_lossy());
                std::thread::spawn(move || {
                    let result = waypoint_core::archive::compress_paths(&paths, &dest.to_string_lossy(), Some(&progress));
                    s.input(AppMsg::CompressDone(result));
                });
                });
            }
            AppMsg::CompareSelected => {
                let sel = self.selected_entries();
                if sel.len() != 2 {
                    return;
                }
                let (a, b) = (sel[0].path.clone(), sel[1].path.clone());
                let title = format!("{} ↔ {}", sel[0].name, sel[1].name);
                let s = sender.clone();
                std::thread::spawn(move || {
                    let res = fs_ops::compare_paths(&a, &b);
                    s.input(AppMsg::CompareDone(title, res));
                });
            }
            AppMsg::CompareDone(title, res) => match res {
                Err(e) => self.error = Some(e),
                Ok((_, true)) => sender.input(AppMsg::ShowNotice("Son idénticos".to_string())),
                Ok((text, false)) => preview_dialog::show_diff(&self.window, &title, &text),
            },
            AppMsg::ContextCompressOptions => {
                let paths = self.context_paths_cascaded(|g| g.cascade_move);
                if paths.is_empty() {
                    return;
                }
                let base_name = compress_base_name(&paths);
                let s = sender.clone();
                dialogs::compress_options(&self.window, &base_name, move |name, opts| s.input(AppMsg::CompressWith(paths.clone(), name, opts)));
            }
            AppMsg::CompressWith(paths, name, opts) => {
                let file = format!("{name}.{}", opts.format.extension());
                let dir = self.output_dir(&paths);
                let dest = std::path::Path::new(&dir).join(fs_ops::unique_create_name(&dir, &file));
                let qlabel = format!("Comprimir: {}", std::path::Path::new(&dest).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default());
                self.run_or_queue(&sender, qlabel, move |me, sender| {
                    let dest = fs_ops::fresh_path(&dest);
                    let s = sender.clone();
                    let progress = me.start_op_progress(sender, "Comprimiendo…", &dest.to_string_lossy());
                    std::thread::spawn(move || {
                        let result = waypoint_core::archive::compress_paths_with(&paths, &dest.to_string_lossy(), &opts, Some(&progress));
                        s.input(AppMsg::CompressDone(result));
                    });
                });
            }
            AppMsg::CompressDone(result) => {
                // Apaga el indicador de "Comprimiendo…" que prendió
                // BackgroundCompress/ContextCompress.
                self.finish_op_progress();
                self.next_queued();
                match result {
                    Ok(path) => self.push_undo(UndoAction::Create { path }),
                    Err(e) if e != "Cancelado" => self.error = Some(format!("No se pudo comprimir: {e}")),
                    _ => {}
                }
            }
            AppMsg::ExtractDone(result) => {
                // Apaga el indicador de "Extrayendo…".
                self.finish_op_progress();
                self.next_queued();
                match result {
                    Ok(path) => self.push_undo(UndoAction::Create { path }),
                    Err(e) if !e.ends_with("Cancelado") => self.error = Some(format!("No se pudo extraer: {e}")),
                    _ => {}
                }
                self.refresh_split();
                let cur = self.current_path.clone();
                self.load(&cur, &sender);
            }
            AppMsg::BackgroundProperties => {
                let path = self.current_path.clone();
                self.show_properties(path, &sender);
            }
            AppMsg::PerformNewFromTemplate(template_path, name) => {
                let parent = self.current_path.clone();
                let unique_name = fs_ops::unique_create_name(&parent, &name);
                match fs_ops::new_from_template(template_path, parent.clone(), unique_name) {
                    Ok(path) => {
                        self.push_undo(UndoAction::Create { path: path.clone() });
                        self.pending_rename_after_load = Some(path);
                    }
                    Err(e) => self.error = Some(format!("No se pudo crear desde la plantilla: {e}")),
                }
                self.load(&parent, &sender);
            }
            AppMsg::ContextCreateShortcut => {
                if let Some(entry) = self.context_entry() {
                    let s = sender.clone();
                    let dest_dir = self.output_dir(std::slice::from_ref(&entry.path));
                    dialogs::prompt_file_name(&self.window, "Crear acceso directo", "Nombre:", &entry.name, entry.is_dir, move |name| {
                        s.input(AppMsg::ShortcutDone(waypoint_core::apps::create_shortcut(entry.path.clone(), name, dest_dir.clone())));
                    });
                }
            }
            AppMsg::ShortcutDone(result) => {
                match result {
                    Ok(path) => self.push_undo(UndoAction::Create { path }),
                    Err(e) => self.error = Some(format!("No se pudo crear el acceso directo: {e}")),
                }
                let cur = self.current_path.clone();
                self.load(&cur, &sender);
            }
            AppMsg::TrashedInDialog(paths) => {
                let items: Vec<(String, String)> = paths.iter().filter_map(|p| name_and_parent(p).ok()).collect();
                if !items.is_empty() {
                    self.push_undo(UndoAction::Delete(items));
                }
                self.refresh_split();
                let cur = self.current_path.clone();
                self.load(&cur, &sender);
            }
            AppMsg::ToggleHidden => {
                self.show_hidden = !self.show_hidden;
                vlist::set_count_hidden(self.show_hidden);
                // Pedido real: "la app debería poder recordar si tengo la
                // vista simple activa o no, además de otras configs" —
                // antes esto vivía solo en memoria, se perdía al reabrir.
                let mut p = preferences::load();
                p.show_hidden = self.show_hidden;
                preferences::save(&p);
                self.split_pane.emit(split_pane::SplitPaneMsg::SetShowHidden(self.show_hidden));
                let cur = self.current_path.clone();
                self.load(&cur, &sender);
            }
            AppMsg::SetShowInstalledApps(v) => {
                self.show_installed_apps = v;
                let mut p = preferences::load();
                p.show_installed_apps = v;
                preferences::save(&p);
                // refresh_installed_apps limpia los dos hosts y repuebla
                // solo si corresponde — apagarlo vacía la sección al toque.
                self.refresh_installed_apps(&sender);
            }
            AppMsg::ToggleSimpleMode => {
                self.simple_mode = !self.simple_mode;
                let mut p = preferences::load();
                p.simple_mode = self.simple_mode;
                preferences::save(&p);
                // El panel dividido aplica el mismo filtro (ver split_pane.rs).
                self.split_pane.emit(split_pane::SplitPaneMsg::SetSimpleMode(self.simple_mode));
                let cur = self.current_path.clone();
                self.load(&cur, &sender);
            }
            AppMsg::SetSearchFilter(which, idx) => {
                let slot = match which {
                    0 => &mut self.filter_type,
                    1 => &mut self.filter_size,
                    _ => &mut self.filter_date,
                };
                if *slot != idx {
                    *slot = idx;
                    let cur = self.current_path.clone();
                    self.load(&cur, &sender);
                }
            }
            AppMsg::ToggleSearchRecursive => {
                self.search_recursive = !self.search_recursive;
                let cur = self.current_path.clone();
                self.load(&cur, &sender);
            }
            AppMsg::SaveSearchPrompt => {
                let q = self.search_query.trim().to_string();
                if q.is_empty() || self.mode != Mode::Folder {
                    return;
                }
                let me = waypoint_core::saved_searches::SavedSearch {
                    id: String::new(),
                    name: q.clone(),
                    query: q.clone(),
                    folder: self.current_path.clone(),
                    recursive: self.search_recursive,
                    content: self.search_content,
                    global: self.search_global,
                    case_sensitive: self.search_case,
                    regex: self.search_regex,
                    ftype: self.filter_type,
                    fsize: self.filter_size,
                    fdate: self.filter_date,
                };
                let sidebar = self.sidebar.sender().clone();
                let s = sender.clone();
                dialogs::prompt_text(&self.window, crate::i18n::tr("Guardar búsqueda"), crate::i18n::tr("Nombre de la búsqueda"), &q, move |name| {
                    let mut item = me.clone();
                    if !name.trim().is_empty() {
                        item.name = name.trim().to_string();
                    }
                    match waypoint_core::saved_searches::add(item) {
                        Ok(_) => {
                            let _ = sidebar.send(sidebar::SidebarMsg::Refresh);
                        }
                        Err(e) => s.input(AppMsg::ServiceFailed(format!("No se pudo guardar la búsqueda: {e}"))),
                    }
                });
            }
            AppMsg::RunSavedSearch(id) => {
                let Some(ss) = waypoint_core::saved_searches::get(&id) else { return };
                if !std::path::Path::new(&ss.folder).is_dir() {
                    sender.input(AppMsg::ServiceFailed("La carpeta de esa búsqueda ya no existe".to_string()));
                    return;
                }
                self.search_recursive = ss.recursive;
                self.search_content = ss.content;
                self.search_global = ss.global;
                self.search_case = ss.case_sensitive;
                self.search_regex = ss.regex;
                self.filter_type = ss.ftype;
                self.filter_size = ss.fsize;
                self.filter_date = ss.fdate;
                if self.mode != Mode::Folder || self.current_path != ss.folder {
                    self.navigate(ss.folder.clone(), &sender);
                }
                self.search_query = ss.query.clone();
                self.search_entry_widget.set_text(&ss.query);
                let folder = ss.folder.clone();
                self.load(&folder, &sender);
            }
            AppMsg::SetGroupBy(code) => {
                let by = grouping::GroupBy::from_code(&code);
                let mut p = preferences::load();
                p.group_by = by.code().to_string();
                preferences::save(&p);
                self.group_by = by;
                grouping::set(by);
                self.list_widget.set_grouping(by);
                self.sort_groups();
                self.populate_active_factory(true);
            }
            AppMsg::SetExtraColumn(kind) => {
                let mut p = preferences::load();
                p.extra_column = kind.clone();
                preferences::save(&p);
                self.extra_kind = kind;
                self.extra_shown = !self.extra_kind.is_empty();
                vlist::set_extra(&self.extra_kind, self.extra_shown);
                self.apply_responsive_columns();
                self.populate_active_factory(true);
            }
            AppMsg::ToggleCompact => {
                let mut p = preferences::load();
                p.compact_grid = !p.compact_grid;
                preferences::save(&p);
                vlist::set_compact(p.compact_grid);
                self.compact_grid = p.compact_grid;
                self.populate_active_factory(true);
            }
            AppMsg::ToggleSearchCase => {
                self.search_case = !self.search_case;
                let cur = self.current_path.clone();
                self.load(&cur, &sender);
            }
            AppMsg::ToggleSearchRegex => {
                self.search_regex = !self.search_regex;
                let cur = self.current_path.clone();
                self.load(&cur, &sender);
            }
            AppMsg::ToggleSearchGlobal => {
                self.search_global = !self.search_global;
                let cur = self.current_path.clone();
                self.load(&cur, &sender);
            }
            AppMsg::ToggleSearchContent => {
                self.search_content = !self.search_content;
                let cur = self.current_path.clone();
                self.load(&cur, &sender);
            }
            AppMsg::ToggleColModified => self.toggle_column_visible(0),
            AppMsg::ToggleColKind => self.toggle_column_visible(1),
            AppMsg::ToggleColSize => self.toggle_column_visible(2),
            AppMsg::ContentResized => {
                self.fit_side_panels();
                self.apply_responsive_columns();
            }
            AppMsg::OpenAsAdmin => {
                if self.current_path.starts_with('/') {
                    sender.input(AppMsg::MountAndOpen(format!("admin://{}", self.current_path)));
                }
            }
            AppMsg::ContextToggleTag(tag) => {
                let paths = self.tag_targets();
                if !paths.is_empty() {
                    waypoint_core::tags::toggle_tag(&paths, tag);
                    sender.input(AppMsg::Refresh);
                    self.sidebar.emit(sidebar::SidebarMsg::Refresh);
                }
            }
            AppMsg::ContextFolderColor(color) => {
                let dirs: Vec<String> = self.tag_targets().into_iter().filter(|p| std::path::Path::new(p).is_dir()).collect();
                if !dirs.is_empty() {
                    helpers::paint_folders(&dirs, color);
                    sender.input(AppMsg::Refresh);
                }
            }
            AppMsg::ContextClearTags => {
                let paths = self.tag_targets();
                if !paths.is_empty() {
                    waypoint_core::tags::clear_tags(&paths);
                    sender.input(AppMsg::Refresh);
                    self.sidebar.emit(sidebar::SidebarMsg::Refresh);
                }
            }
            AppMsg::ConnectServer => {
                let s = sender.clone();
                dialogs::connect_to_server(&self.window, move |uri| s.input(AppMsg::MountAndOpen(uri)));
            }
            AppMsg::MountAndOpen(uri) => {
                use gtk::gio;
                let file = gio::File::for_uri(&uri);
                let op = gtk::MountOperation::new(Some(&self.window));
                let (s, f2) = (sender.clone(), file.clone());
                sender.input(AppMsg::ShowNotice(format!("Conectando a {uri}…")));
                file.mount_enclosing_volume(gio::MountMountFlags::NONE, Some(&op), gio::Cancellable::NONE, move |res| {
                    let ok = match &res {
                        Ok(()) => true,
                        Err(e) => e.matches(gio::IOErrorEnum::AlreadyMounted),
                    };
                    if ok {
                        match f2.path() {
                            Some(p) => s.input(AppMsg::Navigate(p.to_string_lossy().to_string())),
                            None => s.input(AppMsg::ServiceFailed("Se conectó, pero el sistema no lo expone como carpeta (¿falta gvfs-fuse?)".to_string())),
                        }
                    } else if let Err(e) = res {
                        let hint = if e.matches(gio::IOErrorEnum::NotSupported) { " (¿falta instalar el soporte de ese tipo de servidor? en Arch: gvfs-smb, gvfs-mtp...)" } else { "" };
                        s.input(AppMsg::ServiceFailed(format!("No se pudo conectar: {}{hint}", e.message())));
                    }
                });
            }
            AppMsg::ToggleTreePanel => {
                self.tree_visible = !self.tree_visible;
                let mut p = preferences::load();
                p.tree_panel = self.tree_visible;
                preferences::save(&p);
                if self.tree_visible {
                    self.tree_panel.reveal(&self.current_path);
                }
            }
            AppMsg::ToggleInfoPanel => {
                self.info_visible = !self.info_visible;
                let mut p = preferences::load();
                p.info_panel = self.info_visible;
                preferences::save(&p);
                self.refresh_info_panel();
            }
            AppMsg::Undo | AppMsg::Redo => {
                let is_redo = matches!(msg, AppMsg::Redo);
                let stack = if is_redo { &mut self.redo_stack } else { &mut self.undo_stack };
                let Some(action) = stack.pop() else { return };
                let s = sender.clone();
                std::thread::spawn(move || {
                    s.input(AppMsg::UndoDone(perform_undo(action), is_redo));
                });
            }
            AppMsg::UndoDone(report, was_redo) => {
                // La inversa va a la pila contraria; lo que no se pudo, se queda en la suya.
                if let Some(left) = report.left {
                    if was_redo { &mut self.redo_stack } else { &mut self.undo_stack }.push(left);
                }
                if !matches!(report.done, UndoAction::Nothing) {
                    if was_redo { &mut self.undo_stack } else { &mut self.redo_stack }.push(report.done);
                }
                if let Some(e) = report.error {
                    self.error = Some(format!("No se pudo {}: {e}", if was_redo { "rehacer" } else { "deshacer" }));
                }
                self.refresh_split();
                let cur = self.current_path.clone();
                self.load(&cur, &sender);
            }
            AppMsg::SetViewMode(mode) => {
                self.view_mode = mode;
                self.split_pane.emit(split_pane::SplitPaneMsg::SetViewGrid(mode == ViewMode::Grid));
                // Tamaño de ícono a un valor prolijo de cada modo —
                // sin esto, cambiar acá después de haber hecho zoom con
                // Ctrl+rueda (ver AppMsg::ZoomStep) dejaba un tamaño raro
                // a medio camino entre lista y grilla.
                self.icon_size = if mode == ViewMode::List { 20 } else { 48 };
                let mut p = preferences::load();
                p.view_mode = if mode == ViewMode::List { "list".to_string() } else { "grid".to_string() };
                p.icon_size = self.icon_size;
                preferences::save(&p);
                self.remember_current_folder_view();
                // Sin releer la carpeta — self.groups ya tiene todo,
                // populate_active_factory arma la vista que corresponda
                // sola a partir de ahí.
                self.smooth_repopulate(true);
                // Mismo motivo que handle_dir_load_done — cambiar de
                // vista repuebla la factory entera, y GTK deja una
                // selección espontánea en la primera fila si no se
                // limpia (diferido, ver deselect_all_deferred).
                self.deselect_all_deferred();
            }
            AppMsg::SetSort(field) => {
                if self.sort_field == field {
                    self.sort_ascending = !self.sort_ascending;
                } else {
                    self.sort_field = field;
                    self.sort_ascending = true;
                }
                // Pedido real (revisión de comodidad): "el orden no se
                // recuerda al reiniciar" — mismo mecanismo que view_mode.
                let mut p = preferences::load();
                p.sort_field = sort_field_name(self.sort_field).to_string();
                p.sort_ascending = self.sort_ascending;
                preferences::save(&p);
                self.remember_current_folder_view();
                self.sort_groups();
                self.smooth_repopulate(true);
                // Mismo motivo que SetViewMode/handle_dir_load_done.
                self.deselect_all_deferred();
            }
            AppMsg::DeselectAll => {
                // Los dos a la vez y sin mirar view_mode — barato, y así
                // no queda selección "fantasma" en la vista oculta si el
                // usuario cambia de lista a grilla (o viceversa) sin
                // deseleccionar antes.
                self.list_widget.unselect_all();
                self.grid_list.unselect_all();
            }
            AppMsg::ZoomStep(delta) => {
                // Paso fijo por "muesca" de rueda — pedido real: Ctrl+
                // rueda agranda/achica los íconos, y cruzar el umbral
                // mínimo/máximo entra o sale del modo lista sola, de
                // forma continua (mismo self.icon_size maneja las dos
                // vistas, populate_active_factory arma la que
                // corresponda).
                const STEP: i32 = 6;
                let step = if delta > 0.0 { STEP } else { -STEP };
                self.apply_zoom(&sender, (self.icon_size + step).clamp(16, 128));
            }
            AppMsg::ZoomReset => {
                self.apply_zoom(&sender, if self.view_mode == ViewMode::List { 20 } else { 48 });
            }
            AppMsg::ZoomSettled(gen) => {
                if gen == self.zoom_gen.get() {
                    // Pedido real (revisión de comodidad): "el zoom no se
                    // recuerda al reiniciar" — se guarda recién acá
                    // (asentado, ver el debounce de ZoomStep) y no en
                    // cada muesca de rueda, mismo criterio que evita
                    // reconstruir la factory en cada una.
                    let mut p = preferences::load();
                    p.icon_size = self.icon_size;
                    p.view_mode = if self.view_mode == ViewMode::List { "list" } else { "grid" }.to_string();
                    preferences::save(&p);
                    self.remember_current_folder_view();
                    // Acordarse de la selección de ANTES de repoblar —
                    // a diferencia de navegar/ordenar/cambiar de vista,
                    // acercar/alejar con la rueda es la MISMA carpeta, no
                    // tiene sentido perder lo seleccionado por el solo
                    // hecho de haber hecho zoom (mismo motivo que
                    // reselect_by_paths ya usa para Ctrl+X).
                    let selected: Vec<String> = self.selected_entries().into_iter().map(|e| e.path).collect();
                    self.smooth_repopulate(true);
                    if selected.is_empty() {
                        self.deselect_all_deferred();
                    } else {
                        self.reselect_by_paths(&selected);
                    }
                }
            }
            AppMsg::ExternalChangeDetected(path) => {
                // Si para cuando llega esto ya se navegó a otro lado, o
                // no estamos mostrando una carpeta (Papelera/Apps...),
                // no hace nada — la próxima carpeta que se abra arranca
                // su propio watch_dir de cero (ver load()).
                if self.mode == Mode::Folder && path == self.current_path {
                    self.watch_gen.set(self.watch_gen.get() + 1);
                    let gen = self.watch_gen.get();
                    let watch_gen = self.watch_gen.clone();
                    let s = sender.clone();
                    gtk::glib::source::timeout_add_local_once(std::time::Duration::from_millis(400), move || {
                        if watch_gen.get() == gen {
                            s.input(AppMsg::Refresh);
                        }
                    });
                }
            }
            AppMsg::ThumbnailReady(gen, path, thumb_path) => {
                // Si ya se navegó a otro lado, esta miniatura es de una
                // carpeta que ya no se está mostrando — se descarta (el
                // archivo en disco queda igual, sirve la próxima vez que
                // se entre a esa carpeta, ver cached_thumbnail).
                if gen == self.load_gen {
                    let mut changed = false;
                    for g in &mut self.groups {
                        if g.primary.path == path {
                            g.primary.icon_path = Some(thumb_path.clone());
                            changed = true;
                        }
                        for s in &mut g.secondary {
                            if s.path == path {
                                s.icon_path = Some(thumb_path.clone());
                                changed = true;
                            }
                        }
                    }
                    // Varias miniaturas suelen llegar juntas: se junta todo en
                    // un solo repoblado (por diferencias, solo las filas que
                    // cambiaron) en vez de uno por miniatura.
                    if changed && !self.thumb_flush_pending.replace(true) {
                        let flag = self.thumb_flush_pending.clone();
                        let s = sender.clone();
                        gtk::glib::timeout_add_local_once(std::time::Duration::from_millis(150), move || {
                            flag.set(false);
                            s.input(AppMsg::PopulateActiveFactory);
                        });
                    }
                }
            }
            AppMsg::InstalledAppsReady(gen, view) => {
                if gen == self.installed_apps_gen && self.installed_apps_cache.as_ref() != Some(&view) {
                    self.installed_apps_cache = Some(view);
                    self.populate_installed_apps_sections(&sender);
                }
            }
            AppMsg::InstalledAppsChanged => {
                if self.installed_apps_for.is_some() {
                    self.scan_installed_apps(&sender);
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
            AppMsg::SearchSimilar(gen) => self.similar_gen = gen,
            AppMsg::RefreshGit => {
                self.refresh_git(&sender);
                self.split_pane.emit(split_pane::SplitPaneMsg::RefreshGit);
            }
            AppMsg::GitLoaded(dir, status) => {
                let (changed, again) = self.git.finished(dir, status, &self.current_path);
                if changed && !self.loading && self.mode == Mode::Folder {
                    self.populate_active_factory(false);
                }
                if again {
                    self.refresh_git(&sender);
                }
            }
            AppMsg::DirLoadBatch(gen, batch) => {
                self.handle_dir_load_batch(gen, batch);
            }
            AppMsg::DirLoadDone(gen, path, result) => {
                self.handle_dir_load_done(gen, path, result, &sender);
            }
            AppMsg::RecursiveSizeComputed(gen, total) => {
                if gen == self.load_gen {
                    self.recursive_total_size = Some(total);
                }
                // Si no coincide, se navegó a otro lado mientras se
                // calculaba — se descarta en silencio, la carpeta nueva
                // ya tiene su propio cálculo en camino (ver load()).
            }
            AppMsg::DroppedFromSplit(payload) => sender.input(AppMsg::DroppedOnPath(self.current_path.clone(), payload)),
            AppMsg::DroppedOnTab(idx, dragged) => {
                // Resuelve la carpeta ACTUAL de esa pestaña recién ACÁ
                // (no en el closure de rebuild_tab_bar) — ver el
                // comentario grande ahí, esto es lo que evita usar una
                // ruta vieja si esa pestaña navegó a otro lado desde que
                // se armó el botón.
                let dest = if idx == self.active_tab { self.current_path.clone() } else { self.tabs.get(idx).map(|t| t.path.clone()).unwrap_or_default() };
                sender.input(AppMsg::DroppedOnPath(dest, dragged));
            }
            AppMsg::DroppedOnPath(dest, dragged) => {
                let (paths, copy) = dnd::parse(&dragged);
                if dest == "Papelera" {
                    sender.input(AppMsg::DeleteFromOutside(paths));
                    return;
                }
                // Una etiqueta no es una carpeta: ahí no se suelta nada.
                if !dest.starts_with('/') {
                    return;
                }
                if paths.iter().any(|p| p == &dest) {
                    return; // soltar en la carpeta que ya es ESTA — no-op
                }
                // Mismo motivo que DroppedFromSplit — soltar sobre la
                // pestaña de la carpeta donde YA está el archivo no
                // debería recargar nada.
                if paths.iter().all(|p| std::path::Path::new(p).parent() == Some(std::path::Path::new(&dest))) {
                    return;
                }
                let s = sender.clone();
                std::thread::spawn(move || {
                    s.input(AppMsg::DropMoveDone(dnd::transfer_undoable(paths, dest, copy)));
                });
            }
            AppMsg::DropMoveDone((done, error)) => {
                if let Some(e) = error {
                    self.error = Some(format!("No se pudo mover: {e}"));
                }
                match done {
                    dnd::Done::Moved(pairs) if !pairs.is_empty() => self.push_undo(UndoAction::Move(pairs)),
                    dnd::Done::Copied(pairs) if !pairs.is_empty() => self.push_undo(UndoAction::Copy(pairs.into_iter().map(|(_, copy)| copy).collect())),
                    _ => {}
                }
                self.refresh_split();
                let cur = self.current_path.clone();
                self.load(&cur, &sender);
            }
            AppMsg::CopySelected => {
                // cascade_move (no cascade_delete) — copiar es, en el
                // fondo, "esto va a terminar viviendo en otro lado", el
                // mismo criterio de "no separar" que mover/cortar.
                let paths = self.selected_paths_cascaded(|g| g.cascade_move);
                if !paths.is_empty() {
                    sysclip::publish(&paths, false);
                    self.clipboard = Some((ClipMode::Copy, paths));
                }
            }
            AppMsg::CutSelected => {
                let paths = self.selected_paths_cascaded(|g| g.cascade_move);
                if !paths.is_empty() {
                    sysclip::publish(&paths, true);
                    self.clipboard = Some((ClipMode::Cut, paths.clone()));
                    // Pedido real: "no está implementado lo de al darle
                    // cortar a un archivo, este se pone gris para
                    // indicar eso" — repuebla ya mismo para que el
                    // atenuado se note al toque, no recién en la
                    // siguiente carga de la carpeta.
                    self.smooth_repopulate(true);
                    self.reselect_by_paths(&paths);
                }
            }
            AppMsg::ContextCopy => {
                let paths = self.context_paths_cascaded(|g| g.cascade_move);
                if !paths.is_empty() {
                    sysclip::publish(&paths, false);
                    self.clipboard = Some((ClipMode::Copy, paths));
                }
            }
            AppMsg::ContextCut => {
                let paths = self.context_paths_cascaded(|g| g.cascade_move);
                if !paths.is_empty() {
                    sysclip::publish(&paths, true);
                    self.clipboard = Some((ClipMode::Cut, paths.clone()));
                    self.smooth_repopulate(true);
                    self.reselect_by_paths(&paths);
                }
            }
            AppMsg::ContextOpenWith => {
                if let Some(entry) = self.context_entry() {
                    self.show_open_with(entry, &sender);
                }
            }
            AppMsg::ContextSendTo => self.show_send_to(&sender),
            AppMsg::ContextToggleFavorite => {
                if let Some(entry) = self.context_entry() {
                    waypoint_core::favorites::toggle(&entry.path);
                    self.sidebar.emit(sidebar::SidebarMsg::Refresh);
                }
            }
            AppMsg::SendToDest(dest, paths, copy) => {
                let s = sender.clone();
                std::thread::spawn(move || {
                    s.input(AppMsg::DropMoveDone(dnd::transfer_undoable(paths, dest, copy)));
                });
            }
            AppMsg::OpenWithApp(exec, path) => {
                self.open_with_popover.popdown();
                // Con varios archivos seleccionados (y el clicado entre ellos) se abren todos.
                let selected: Vec<String> = self.selected_entries().into_iter().map(|e| e.path).collect();
                let result = if selected.len() > 1 && selected.contains(&path) {
                    waypoint_core::apps::open_with_many(exec, &selected)
                } else {
                    waypoint_core::apps::open_with(exec, path)
                };
                if let Err(e) = result {
                    self.error = Some(format!("No se pudo abrir con esa app: {e}"));
                }
            }
            AppMsg::SetDefaultAppForMime(mime, desktop_id) => {
                self.open_with_popover.popdown();
                if let Err(e) = waypoint_core::apps::set_default_app_for_mime(mime, desktop_id) {
                    self.error = Some(format!("No se pudo cambiar la app predeterminada: {e}"));
                }
            }
            AppMsg::ContextAddBookmark => {
                if let Some(entry) = self.context_entry() {
                    if entry.is_dir {
                        let _ = waypoint_core::bookmarks::add_bookmark(entry.name, entry.path);
                        self.sidebar.emit(sidebar::SidebarMsg::Refresh);
                    }
                }
            }
            AppMsg::ContextFixName => {
                if let Some(entry) = self.context_entry() {
                    match fs_ops::fix_invalid_name(&entry.path) {
                        Ok(_) => sender.input(AppMsg::Refresh),
                        Err(e) => self.error = Some(e),
                    }
                }
            }
            AppMsg::ContextExtract => {
                if let Some(entry) = self.context_entry() {
                    // Con varios seleccionados (y el clicado entre ellos) se extraen todos.
                    let selected = self.selected_entries();
                    if selected.len() > 1 && selected.iter().any(|e| e.path == entry.path) {
                        sender.input(AppMsg::ExtractSelected);
                    } else {
                        self.start_extract(entry.path, &sender);
                    }
                }
            }
            AppMsg::ExtractSelected => {
                // Cada comprimido va a su propia carpeta; si son varios, quedan en cola.
                for entry in self.selected_entries().into_iter().filter(helpers::is_extractable) {
                    self.start_extract(entry.path, &sender);
                }
            }
            AppMsg::ContextShowOriginal => {
                if let Some(entry) = self.context_entry() {
                    let original = std::fs::canonicalize(&entry.path).ok().and_then(|t| Some((t.parent()?.to_string_lossy().to_string(), t.to_string_lossy().to_string())));
                    match original {
                        Some((parent, target)) if parent == self.current_path => self.reselect_by_paths(&[target]),
                        Some((parent, target)) => {
                            self.pending_select_after_load = Some(target);
                            self.navigate(parent, &sender);
                        }
                        None => self.error = Some(crate::i18n::tr("El original ya no existe").to_string()),
                    }
                }
            }
            AppMsg::CompressSelected => {
                self.context_idx = None;
                let paths: Vec<String> = self.selected_entries().into_iter().map(|e| e.path).collect();
                if paths.is_empty() {
                    return;
                }
                let base_name = compress_base_name(&paths);
                let dir = self.output_dir(&paths);
                let unique_name = fs_ops::unique_create_name(&dir, &format!("{base_name}.zip"));
                let dest = std::path::Path::new(&dir).join(unique_name);
                let qlabel = format!("Comprimir: {}", std::path::Path::new(&dest).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default());
                self.run_or_queue(&sender, qlabel, move |me, sender| {
                    let dest = fs_ops::fresh_path(&dest);
                    let s = sender.clone();
                    let progress = me.start_op_progress(sender, "Comprimiendo…", &dest.to_string_lossy());
                std::thread::spawn(move || {
                    let result = waypoint_core::archive::compress_paths(&paths, &dest.to_string_lossy(), Some(&progress));
                    s.input(AppMsg::CompressDone(result));
                });
                });
            }
            AppMsg::ContextShareEmail => {
                if let Some(entry) = self.context_entry() {
                    if let Err(e) = waypoint_core::share::share_via_email(entry.path) {
                        self.error = Some(format!("No se pudo compartir por correo: {e}"));
                    }
                }
            }
            AppMsg::ContextShareBluetooth => {
                if let Some(entry) = self.context_entry() {
                    if let Err(e) = waypoint_core::share::share_via_bluetooth(entry.path) {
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
                let s = sender.clone();
                utility_dialogs::show_disk_usage(&self.window, self.folder_or_home(), move |paths| {
                    s.input(AppMsg::TrashedInDialog(paths));
                });
            }
            AppMsg::OpenPreferencesWindow | AppMsg::OpenShortcutEditor => {
                let start_page = matches!(msg, AppMsg::OpenShortcutEditor).then_some("shortcuts");
                let s1 = sender.clone();
                let s2 = sender.clone();
                let s3 = sender.clone();
                let s4 = sender.clone();
                let s5 = sender.clone();
                let s6 = sender.clone();
                let s7 = sender.clone();
                let s8 = sender.clone();
                let s9 = sender.clone();
                let s10 = sender.clone();
                let startup_folder = preferences::load().startup_folder;
                let two_rows = self.two_rows;
                let s11 = sender.clone();
                preferences_window::show(
                    &self.window,
                    &self.theme_pref,
                    &self.winbtn_pref,
                    &startup_folder,
                    two_rows,
                    start_page,
                    preferences_window::PrefsCallbacks {
                        on_set_theme: Rc::new(move |t| s1.input(AppMsg::SetTheme(t))),
                        on_set_winbtn: Rc::new(move |w| s2.input(AppMsg::SetWindowButtonStyle(w))),
                        on_set_startup_folder: Rc::new(move |f| s9.input(AppMsg::SetStartupFolder(f))),
                        on_set_two_rows: Rc::new(move |v| s10.input(AppMsg::SetTwoRowLayout(v))),
                        on_toggle_bar_item: {
                            let s = sender.clone();
                            Rc::new(move |id| s.input(AppMsg::ToggleCommandBarItem(id)))
                        },
                        on_prefs_changed: Rc::new(move || s11.input(AppMsg::PrefsChanged)),
                        on_open_default_app: Rc::new(move || s3.input(AppMsg::OpenDefaultAppSettings)),
                        on_open_icon_themes: Rc::new(move || s4.input(AppMsg::OpenIconThemes)),
                        on_icons_changed: {
                            let s = sender.clone();
                            let sb = self.sidebar.sender().clone();
                            Rc::new(move || {
                                s.input(AppMsg::Refresh);
                                sb.emit(sidebar::SidebarMsg::Refresh);
                            })
                        },
                        on_open_disk_usage: Rc::new(move || s5.input(AppMsg::OpenDiskUsage)),
                        on_open_duplicates: Rc::new(move || s6.input(AppMsg::OpenDuplicates)),
                        on_open_rules: Rc::new(move || s7.input(AppMsg::OpenRulesManager)),
                        on_open_updater: Rc::new(move || s8.input(AppMsg::OpenDevUpdater)),
                    },
                );
            }
            AppMsg::OpenDuplicates => {
                let s = sender.clone();
                utility_dialogs::show_duplicates(&self.window, self.folder_or_home(), move |paths| {
                    s.input(AppMsg::TrashedInDialog(paths));
                });
            }
            AppMsg::NewTab => {
                // Pedido real (revisión de comodidad): "'Nueva pestaña'
                // siempre abre Inicio en vez de la carpeta actual" — antes
                // el botón '+'/Ctrl+T siempre iba a Inicio sin importar
                // dónde estuviera parado el usuario, a diferencia de
                // Dolphin/GNOME Files (una pestaña nueva duplica la
                // ubicación actual). "Abrir en pestaña nueva" del menú
                // contextual (NewTabAt) ya hacía esto bien para una
                // carpeta puntual — ahora el '+'/Ctrl+T genérico usa el
                // mismo mecanismo con la carpeta donde ya se está parado.
                // Pedido real (nuevo): una pestaña nueva abre la carpeta predeterminada
                // de inicio (Preferencias, General), no la carpeta donde se está parado.
                // Para clonar la pestaña actual está "Duplicar pestaña" (Ctrl+D).
                let prefs = preferences::load();
                let start = if !prefs.startup_folder.is_empty() && std::path::Path::new(&prefs.startup_folder).is_dir() {
                    prefs.startup_folder
                } else {
                    waypoint_core::user_dirs::get_user_dirs().home
                };
                sender.input(AppMsg::NewTabAt(start));
            }
            AppMsg::DuplicateTab(idx) => {
                let idx = if idx == usize::MAX { self.active_tab } else { idx };
                let Some(path) = self.tab_paths.borrow().get(idx).cloned() else { return };
                self.tabs[self.active_tab] = TabState { path: self.current_path.clone(), back: self.back.clone(), forward: self.forward.clone() };
                let at = (idx + 1).min(self.tabs.len());
                self.tabs.insert(at, TabState { path: path.clone(), back: Vec::new(), forward: Vec::new() });
                self.active_tab = at;
                self.back.clear();
                self.forward.clear();
                self.force_tab_rebuild.set(true);
                self.focus_view_after_load = true;
                self.load(&path, &sender);
            }
            AppMsg::ExternalShow(paths, select, startup) => {
                bring_to_front(&self.window, Some(startup.as_str()), false);
                for p in paths {
                    if select {
                        sender.input(AppMsg::NavigateInNewTab(p));
                    } else {
                        sender.input(AppMsg::NewTabAt(p));
                    }
                }
            }
            AppMsg::ReorderTab(from, to) => {
                self.tab_reordered = true;
                if from == to || from >= self.tabs.len() || to >= self.tabs.len() {
                    return;
                }
                self.tabs[self.active_tab] = TabState { path: self.current_path.clone(), back: self.back.clone(), forward: self.forward.clone() };
                let moved = self.tabs.remove(from);
                self.tabs.insert(to, moved);
                // La pestaña activa se queda siendo la misma, en su nueva posición.
                self.active_tab = if self.active_tab == from {
                    to
                } else if from < self.active_tab && to >= self.active_tab {
                    self.active_tab - 1
                } else if from > self.active_tab && to <= self.active_tab {
                    self.active_tab + 1
                } else {
                    self.active_tab
                };
                // Las pastillas guardan su índice: hay que recrearlas.
                self.force_tab_rebuild.set(true);
                self.rebuild_tab_bar(&sender);
            }
            AppMsg::TabDragEnded(idx, nonce) => {
                if self.tab_reordered {
                    self.tab_reordered = false;
                    return;
                }
                if self.tab_dropped_here {
                    self.tab_dropped_here = false;
                    return;
                }
                // Se soltó afuera de esta ventana: se espera un instante el aviso de otra
                // ventana de Explorador que la haya aceptado; si no llega, se abre en una nueva.
                let s = sender.clone();
                gtk::glib::timeout_add_local_once(std::time::Duration::from_millis(350), move || {
                    s.input(AppMsg::TabHandshake(idx, nonce));
                });
            }
            AppMsg::TabDroppedOnOwnWindow => {
                self.tab_dropped_here = true;
            }
            AppMsg::TabHandshake(idx, nonce) => {
                let marker = dnd::tab_accept_marker(&nonce);
                if marker.exists() {
                    let _ = std::fs::remove_file(&marker);
                    // Otra ventana la aceptó: acá se cierra (o la ventana entera si era la única).
                    if self.tabs.len() > 1 {
                        sender.input(AppMsg::CloseTab(idx));
                    } else {
                        self.window.close();
                    }
                } else {
                    sender.input(AppMsg::TearOutTab(idx, true));
                }
            }
            AppMsg::AcceptTab(path, at) => {
                self.tabs[self.active_tab] = TabState { path: self.current_path.clone(), back: self.back.clone(), forward: self.forward.clone() };
                let at = at.map_or(self.tabs.len(), |i| (i + 1).min(self.tabs.len()));
                self.tabs.insert(at, TabState { path: path.clone(), back: Vec::new(), forward: Vec::new() });
                self.active_tab = at;
                self.back.clear();
                self.forward.clear();
                self.force_tab_rebuild.set(true);
                self.load(&path, &sender);
                kwin::bring_forward(&self.window, false);
            }
            AppMsg::NavigateInNewTab(path) => {
                let p = std::path::Path::new(&path);
                if p.is_file() {
                    if let Some(parent) = p.parent() {
                        self.pending_select_after_load = Some(path.clone());
                        sender.input(AppMsg::NewTabAt(parent.to_string_lossy().to_string()));
                        return;
                    }
                }
                sender.input(AppMsg::NewTabAt(path));
            }
            AppMsg::KeyboardMenu => {
                if self.current_path != "Papelera" {
                    let list = match self.view_mode {
                        ViewMode::List => &self.list_widget,
                        ViewMode::Grid => &self.grid_list,
                    };
                    match list.selected_indices().first().map(|&i| i as i32) {
                        Some(i) => {
                            let at = list.item_anchor(i);
                            if at.is_none() {
                                list.scroll_to_index(i);
                            }
                            let (x, y) = at.unwrap_or((40.0, 40.0));
                            sender.input(AppMsg::ContextMenuAt(i, x, y));
                            sender.input(AppMsg::FocusFirstMenuEntry);
                        }
                        None => sender.input(AppMsg::BackgroundMenuAt(list.widget().width() as f64 / 2.0, 40.0)),
                    }
                }
            }
            AppMsg::NewTabBackground(path) => {
                self.tabs.push(TabState { path, back: Vec::new(), forward: Vec::new() });
                let mut paths: Vec<String> = self.tabs.iter().map(|t| t.path.clone()).collect();
                paths[self.active_tab] = self.current_path.clone();
                *self.open_tabs_snapshot.borrow_mut() = (paths, self.active_tab);
                self.rebuild_tab_bar(&sender);
            }
            AppMsg::OpenWindowAt(path) => self.spawn_window(&path, false),
            AppMsg::OpenTerminalAt(path) => {
                if let Err(e) = waypoint_core::terminal::open_terminal(path) {
                    self.error = Some(format!("No se pudo abrir una terminal: {e}"));
                }
            }
            AppMsg::CopyText(text) => {
                gtk::prelude::WidgetExt::display(&self.window).clipboard().set_text(&text);
            }
            AppMsg::PropertiesOf(path) => self.show_properties(path, &sender),
            AppMsg::NewTabAt(path) => {
                self.focus_view_after_load = true;
                self.tabs[self.active_tab] = TabState { path: self.current_path.clone(), back: self.back.clone(), forward: self.forward.clone() };
                self.tabs.push(TabState { path: path.clone(), back: Vec::new(), forward: Vec::new() });
                self.active_tab = self.tabs.len() - 1;
                self.back.clear();
                self.forward.clear();
                self.load(&path, &sender);
            }
            AppMsg::SwitchTab(idx) => {
                if idx != self.active_tab && idx < self.tabs.len() {
                    self.focus_view_after_load = true;
                    self.tabs[self.active_tab] = TabState { path: self.current_path.clone(), back: self.back.clone(), forward: self.forward.clone() };
                    self.active_tab = idx;
                    let t = self.tabs[idx].clone();
                    self.back = t.back;
                    self.forward = t.forward;
                    self.load(&t.path, &sender);
                }
            }
            AppMsg::NextTab => {
                let next = (self.active_tab + 1) % self.tabs.len();
                sender.input(AppMsg::SwitchTab(next));
            }
            AppMsg::PrevTab => {
                let prev = if self.active_tab == 0 { self.tabs.len() - 1 } else { self.active_tab - 1 };
                sender.input(AppMsg::SwitchTab(prev));
            }
            AppMsg::CloseActiveTab => {
                // Con una sola pestaña, Ctrl+W cierra la ventana (y la app si era la última).
                if self.tabs.len() <= 1 {
                    self.window.close();
                } else {
                    sender.input(AppMsg::CloseTab(self.active_tab));
                }
            }
            AppMsg::CloseTab(idx) => {
                if self.tabs.len() > 1 && idx < self.tabs.len() {
                    self.tabs[self.active_tab] = TabState { path: self.current_path.clone(), back: self.back.clone(), forward: self.forward.clone() };
                    self.closed_tabs.push(self.tabs[idx].path.clone());
                    self.tab_close_hint.set(Some(idx));
                    self.tabs.remove(idx);
                    if idx == self.active_tab {
                        self.focus_view_after_load = true;
                        self.active_tab = idx.min(self.tabs.len() - 1);
                        let t = self.tabs[self.active_tab].clone();
                        self.back = t.back;
                        self.forward = t.forward;
                        self.load(&t.path, &sender);
                    } else {
                        // Bug real: acá faltaba el caso "se cerró una
                        // pestaña DESPUÉS de la activa" (idx > active_tab)
                        // — ni se corría load() (la activa no cambió) ni
                        // se llamaba rebuild_tab_bar(), así que la barra
                        // se quedaba con una pastilla vieja/de más, con el
                        // índice capturado en sus closures ahora apuntando
                        // a la pestaña vecina equivocada.
                        if idx < self.active_tab {
                            self.active_tab -= 1;
                        }
                        self.rebuild_tab_bar(&sender);
                    }
                }
            }
            AppMsg::TearOutTab(idx, at_cursor) => {
                // La carpeta se resuelve ACÁ, no en el closure del botón —
                // ver el comentario en rebuild_tab_bar: una ruta capturada al
                // armar la pastilla quedaba vieja si la pestaña navegó
                // después (bug real: "abrir en ventana nueva" abría otra
                // carpeta).
                let path = if idx == self.active_tab {
                    self.current_path.clone()
                } else {
                    self.tabs.get(idx).map(|t| t.path.clone()).unwrap_or_default()
                };
                if path.is_empty() {
                    return;
                }
                // La única pestaña arrastrada afuera: no se duplica, se lleva la ventana ahí.
                if at_cursor && self.tabs.len() <= 1 {
                    kwin::move_to_cursor(&self.window);
                    return;
                }
                self.spawn_window(&path, at_cursor);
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
                    } else {
                        // Mismo bug/arreglo que CloseTab — ver el comentario ahí.
                        if idx < self.active_tab {
                            self.active_tab -= 1;
                        }
                        self.rebuild_tab_bar(&sender);
                    }
                }
            }
            AppMsg::SetTheme(theme) => {
                preferences::apply_theme(&theme);
                let mut p = preferences::load();
                p.theme = theme.clone();
                preferences::save(&p);
                self.theme_pref = theme;
                gtk::glib::idle_add_local_once(preferences::reload_css);
            }
            AppMsg::SetStartupFolder(folder) => {
                let mut p = preferences::load();
                p.startup_folder = folder;
                preferences::save(&p);
            }
            AppMsg::SetWindowButtonStyle(style) => {
                preferences::apply_window_buttons(&self.headerbar, &style);
                let mut p = preferences::load();
                p.window_buttons = style.clone();
                preferences::save(&p);
                self.winbtn_pref = style;
            }
            AppMsg::OpenDefaultAppSettings => {
                preferences::show_default_app_settings(&self.window);
            }
            AppMsg::OpenAbout => dialogs::show_about(&self.window),
            AppMsg::OpenNews => news::show(&self.window),
            AppMsg::ClipboardChanged => {}
            AppMsg::FocusFiles => {
                self.focus_view_after_load = true;
                self.focus_view_if_lost();
            }
            AppMsg::OpenWelcome => {
                let (s1, s2, s3, s4) = (sender.clone(), sender.clone(), sender.clone(), sender.clone());
                let paned = self.content_paned.clone();
                welcome::show(
                    &self.welcome_host,
                    welcome::Callbacks {
                        on_theme: Rc::new(move |t| s1.input(AppMsg::SetTheme(t))),
                        on_grid: Rc::new(move |g| s2.input(AppMsg::SetViewMode(if g { ViewMode::Grid } else { ViewMode::List }))),
                        on_simple: Rc::new(move |v| s3.input(AppMsg::SetSimpleMode(v))),
                        on_icons: {
                            let s = sender.clone();
                            let sb = self.sidebar.sender().clone();
                            Rc::new(move || {
                                s.input(AppMsg::Refresh);
                                sb.emit(sidebar::SidebarMsg::Refresh);
                            })
                        },
                        on_close: Rc::new(move |language_changed| {
                            welcome::show_sidebar(&paned);
                            s4.input(AppMsg::FocusFiles);
                            if language_changed {
                                if let Ok(exe) = std::env::current_exe() {
                                    update_notice::restart(&exe);
                                }
                            }
                        }),
                    },
                );
            }
            AppMsg::SetSimpleMode(v) => {
                if v != self.simple_mode {
                    sender.input(AppMsg::ToggleSimpleMode);
                }
            }
            AppMsg::NewWindow => {
                let path = self.current_path.clone();
                self.spawn_window(&path, false);
            }
            AppMsg::CopyPath => {
                // La ruta de lo seleccionado (una por línea) o, sin selección, la de la carpeta actual.
                let sel = self.selected_entries();
                if sel.is_empty() && !self.current_path.starts_with('/') {
                    return;
                }
                let text = if sel.is_empty() { self.current_path.clone() } else { sel.iter().map(|e| e.path.clone()).collect::<Vec<_>>().join("\n") };
                gtk::prelude::WidgetExt::display(&self.window).clipboard().set_text(&text);
            }
            AppMsg::OpenShortcuts => {
                let s = sender.clone();
                dialogs::show_shortcuts(&self.window, move || s.input(AppMsg::OpenShortcutEditor));
            }
            AppMsg::OpenPalette => {
                let ctx = palette::Context {
                    folder: matches!(self.mode, Mode::Folder),
                    here: self.here,
                    selected: self.selected_entries().len(),
                    other_pane: self.other_pane_dir().is_some(),
                    searching: !self.search_query.is_empty(),
                };
                palette::show(&self.window, &sender, &ctx);
            }
            AppMsg::ToOtherPane(copy) => {
                if let Some(dest) = self.other_pane_dir() {
                    let paths = self.selected_paths_cascaded(|g| g.cascade_move);
                    if !paths.is_empty() {
                        let mode = if copy { ClipMode::Copy } else { ClipMode::Cut };
                        self.transfer_real(mode, paths, dest, false, &sender);
                    }
                }
            }
            AppMsg::FromOtherPane(paths, copy) => {
                let dest = self.current_path.clone();
                let here = context_menu::Place::of(&dest);
                if !matches!(self.mode, Mode::Folder) || !here.real || !here.can_paste {
                    self.error = Some("En esta carpeta no se puede pegar".to_string());
                } else if !paths.is_empty() {
                    let mode = if copy { ClipMode::Copy } else { ClipMode::Cut };
                    self.transfer_real(mode, paths, dest, false, &sender);
                }
            }
            AppMsg::RenameInOtherPane(path, new_name) => {
                // Solo ese archivo: el panel derecho no agrupa los relacionados.
                match fs_ops::rename_path(path.clone(), new_name) {
                    Ok(new_path) if new_path != path => self.push_undo(UndoAction::Rename { old_path: path, new_path }),
                    Ok(_) => {}
                    Err(e) => self.error = Some(format!("No se pudo renombrar: {e}")),
                }
                self.refresh_split();
                let cur = self.current_path.clone();
                self.load(&cur, &sender);
            }
            AppMsg::ClipFromOtherPane(paths, cut) => {
                sysclip::publish(&paths, cut);
                self.clipboard = Some((if cut { ClipMode::Cut } else { ClipMode::Copy }, paths));
            }
            AppMsg::PasteInOtherPane(dest) => {
                self.paste_dest = Some(dest);
                self.start_paste(&sender);
            }
            AppMsg::NewFolderFromSelection => self.gather_selection(&sender),
            AppMsg::GatherDone(dir, pairs, error) => {
                if let Some(e) = error {
                    self.error = Some(format!("No se pudo mover todo a la carpeta nueva: {e}"));
                }
                if !pairs.is_empty() {
                    self.push_undo(UndoAction::Gather { dir: dir.clone(), pairs });
                }
                self.pending_rename_after_load = Some(dir);
                let cur = self.current_path.clone();
                self.load(&cur, &sender);
            }
            AppMsg::PasteContent(name, bytes) => self.create_from_clipboard(name, bytes, &sender),
            AppMsg::QuickGo => {
                // Candidatas: las más usadas, marcadores, y las carpetas de tu usuario hasta 2 niveles.
                let mut seen = std::collections::HashSet::new();
                let mut cands: Vec<String> = Vec::new();
                let mut add = |p: String| {
                    if seen.insert(p.clone()) {
                        cands.push(p);
                    }
                };
                for p in waypoint_core::recents::frequent_folders(40) {
                    if p != self.current_path {
                        add(p);
                    }
                }
                for b in waypoint_core::bookmarks::list_bookmarks() {
                    add(b.path);
                }
                let home = waypoint_core::user_dirs::get_user_dirs().home;
                add(home.clone());
                let mut level = vec![home];
                for _ in 0..2 {
                    let mut next = Vec::new();
                    for dir in &level {
                        let Ok(rd) = std::fs::read_dir(dir) else { continue };
                        for e in rd.flatten() {
                            let name = e.file_name().to_string_lossy().to_string();
                            if name.starts_with('.') || !e.file_type().is_ok_and(|t| t.is_dir()) {
                                continue;
                            }
                            let p = e.path().to_string_lossy().to_string();
                            add(p.clone());
                            next.push(p);
                            if next.len() > 4000 {
                                break;
                            }
                        }
                    }
                    level = next;
                }
                let s = sender.clone();
                dialogs::quick_go(&self.window, cands, move |p| s.input(AppMsg::Navigate(p)));
            }
            AppMsg::OpenRulesManager => {
                let s = sender.clone();
                rules_dialog::show_rules_manager(&self.window, move || s.input(AppMsg::Refresh));
            }
            AppMsg::OpenDevUpdater => {
                preferences::show_dev_updater(&self.window);
            }
            AppMsg::SearchChanged(q) => {
                // Limpiar el cuadro por código al cambiar de carpeta también avisa acá: sin
                // este corte se recargaba la carpeta recién abierta y se perdía la selección.
                if q == self.search_query {
                    return;
                }
                self.search_query = q;
                // Debounce: el texto queda aplicado al toque, pero la carga
                // real de la búsqueda se difiere 300 ms desde la última
                // tecla. En modo Papelera sería barato sin debounce (filtra
                // en memoria), pero unificar el camino evita que el filtro
                // de la papelera "corra por tecla" y repinte a cada letra.
                self.search_gen.set(self.search_gen.get() + 1);
                let gen = self.search_gen.get();
                let search_gen = self.search_gen.clone();
                let s = sender.clone();
                gtk::glib::source::timeout_add_local_once(std::time::Duration::from_millis(300), move || {
                    if search_gen.get() == gen {
                        s.input(AppMsg::SearchSettled);
                    }
                });
            }
            AppMsg::SearchSettled => {
                match self.mode {
                    Mode::Folder => {
                        let cur = self.current_path.clone();
                        self.load(&cur, &sender);
                    }
                    // Pedido real (dos veces): "sigue sin haber barra de
                    // búsqueda en la papelera". Antes esto no hacía nada
                    // en modo Papelera — self.current_path ahí es el
                    // string literal "Papelera" (ver AppMsg::OpenTrash),
                    // no una ruta real, y load() la intentaba leer como
                    // carpeta igual, tirando "esa carpeta no existe". La
                    // papelera no es una carpeta navegable, pero SÍ se
                    // puede filtrar por nombre sobre lo que ya se cargó
                    // (ver reload_trash) — no hace falta ninguna carpeta
                    // real de por medio para eso.
                    Mode::Trash => self.reload_trash(),
                }
            }
            AppMsg::Paste => {
                self.paste_dest = None;
                self.start_paste(&sender);
            }
            AppMsg::PasteFromSystem(cut, paths) => {
                self.clipboard = Some((if cut { ClipMode::Cut } else { ClipMode::Copy }, paths));
                sender.input(AppMsg::PasteInternal);
            }
            AppMsg::PasteInternal => {
                if let Some((mode, paths)) = self.clipboard.clone() {
                    let dest = self.paste_dest.take().unwrap_or_else(|| self.current_path.clone());
                    let dest_virtual = waypoint_core::archive::parse_virtual_path(&dest);
                    let src_virtual = paths.first().and_then(|p| waypoint_core::archive::parse_virtual_path(p));

                    match (src_virtual, dest_virtual) {
                        // Origen y destino los DOS adentro de un
                        // comprimido (mismo comprimido o distinto) —
                        // extraer a una carpeta temporal y de ahí
                        // agregar al destino, sin pasar por la carpeta
                        // actual del usuario para nada. Si es Cortar,
                        // recién se borra del ORIGEN una vez que agregar
                        // al destino salió bien — nunca antes, así una
                        // falla a mitad de camino no pierde nada.
                        (Some((src_archive, _)), Some((dest_archive, dest_internal))) => {
                            // Corre en un hilo aparte (revisión a fondo:
                            // esto podía trabar la ventana entera con
                            // comprimidos grandes) — PasteArchiveDone
                            // aplica el resultado ya en el hilo de GTK.
                            let internals: Vec<String> = paths.iter().filter_map(|p| waypoint_core::archive::parse_virtual_path(p)).map(|(_, i)| i).collect();
                            self.busy_label = Some(if matches!(mode, ClipMode::Cut) { "Moviendo…".to_string() } else { "Copiando…".to_string() });
                            self.busy_flag.set(true);
                            let s = sender.clone();
                            std::thread::spawn(move || {
                                let cut = matches!(mode, ClipMode::Cut);
                                let outcome = waypoint_core::archive::transfer_between_archives(&src_archive, &internals, &dest_archive, &dest_internal, cut)
                                    .map_err(|e| format!("No se pudo mover/copiar entre comprimidos: {e}"));
                                let clear_clipboard = cut && outcome.is_ok();
                                s.input(AppMsg::PasteArchiveDone(outcome, clear_clipboard));
                            });
                        }
                        // Origen real, destino ADENTRO de un comprimido —
                        // pedido real: "poder cortar/pegar directamente,
                        // sin estar abriendo ventanas extras de otras
                        // apps". `add_entries` sigue los archivos reales
                        // (no hace falta pasar por una carpeta temporal
                        // acá, eso ya lo maneja archive.rs con symlinks).
                        // Si es Cortar, recién se borra el original real
                        // una vez que agregar al comprimido salió bien —
                        // a la papelera, no un borrado permanente (mismo
                        // criterio "red de seguridad" que Eliminar).
                        (None, Some((dest_archive, dest_internal))) => {
                            self.busy_label = Some(if matches!(mode, ClipMode::Cut) { "Moviendo…".to_string() } else { "Copiando…".to_string() });
                            self.busy_flag.set(true);
                            let s = sender.clone();
                            std::thread::spawn(move || {
                                let mut clear_clipboard = false;
                                let outcome: Result<(), String> = match waypoint_core::archive::add_entries(&dest_archive, &paths, &dest_internal) {
                                    Err(e) => Err(format!("No se pudo agregar al comprimido: {e}")),
                                    Ok(()) => {
                                        if matches!(mode, ClipMode::Cut) {
                                            clear_clipboard = true;
                                            match fs_ops::delete_to_trash(paths) {
                                                Err(e) => Err(format!("Se agregó al comprimido, pero no se pudo borrar el original: {e}")),
                                                Ok(()) => Ok(()),
                                            }
                                        } else {
                                            Ok(())
                                        }
                                    }
                                };
                                s.input(AppMsg::PasteArchiveDone(outcome, clear_clipboard));
                            });
                        }
                        // Origen ADENTRO de un comprimido, destino real —
                        // copiar hacia afuera (ya soportado desde antes).
                        // Si es Cortar Y el comprimido de origen soporta
                        // escritura, también se borra de ahí adentro una
                        // vez que la copia hacia afuera salió bien — así
                        // Cortar se comporta como cortar de verdad, no
                        // como una copia disfrazada.
                        (Some((archive_path, _)), None) => {
                            let internals: Vec<String> = paths.iter().filter_map(|p| waypoint_core::archive::parse_virtual_path(p)).map(|(_, internal)| internal).collect();
                            self.busy_label = Some(if matches!(mode, ClipMode::Cut) { "Moviendo…".to_string() } else { "Copiando…".to_string() });
                            self.busy_flag.set(true);
                            let s = sender.clone();
                            let dest = dest.clone();
                            std::thread::spawn(move || {
                                let mut clear_clipboard = false;
                                let outcome: Result<(), String> = match waypoint_core::archive::extract_entries_keeping_existing(&archive_path, &internals, &dest) {
                                    Err(e) => Err(format!("No se pudo copiar desde el comprimido: {e}")),
                                    Ok(()) => {
                                        if matches!(mode, ClipMode::Cut) {
                                            clear_clipboard = true;
                                            if waypoint_core::archive::supports_write(&archive_path) {
                                                match waypoint_core::archive::delete_entries(&archive_path, &internals) {
                                                    Err(e) => Err(format!("Se copió afuera, pero no se pudo borrar del comprimido: {e}")),
                                                    Ok(()) => Ok(()),
                                                }
                                            } else {
                                                Ok(())
                                            }
                                        } else {
                                            Ok(())
                                        }
                                    }
                                };
                                s.input(AppMsg::PasteArchiveDone(outcome, clear_clipboard));
                            });
                        }
                        // Origen y destino los DOS reales — el caso de
                        // siempre. Pedido real (revisión a fondo de UX):
                        // "copiar/mover nunca pregunta si reemplazar" —
                        // antes esto auto-renombraba en silencio ante
                        // CUALQUIER choque de nombre, sin ninguna forma
                        // de decir "no, reemplazalo de verdad". Ahora se
                        // pregunta primero si hace falta.
                        (None, None) => self.transfer_real(mode, paths, dest, true, &sender),
                    }
                }
            }
            AppMsg::ProgressTick => {
                if let Some(p) = &self.op_progress {
                    taskbar::set_progress(Some(p.fraction()));
                }
            }
            AppMsg::PrefsChanged => {
                let p = preferences::load();
                // Mostrar/ocultar Recientes en el panel lateral (rebuild solo si cambió).
                self.sidebar.emit(sidebar::SidebarMsg::RecentsPrefChanged);
                self.list_widget.set_single_click(p.single_click_open);
                self.grid_list.set_single_click(p.single_click_open);
                Self::apply_density(self.window.upcast_ref(), &p.density);
                self.context_menu.set_prefs(&p.context_hidden, &p.context_order);
                let thumbs_changed = self.thumb_policy != (p.thumbnails_off, p.thumb_max_mb);
                if thumbs_changed {
                    self.thumb_policy = (p.thumbnails_off, p.thumb_max_mb);
                    waypoint_core::icon_resolve::set_thumbnail_policy(!p.thumbnails_off, p.thumb_max_mb as u64);
                    sender.input(AppMsg::Refresh);
                }
                sender.input(AppMsg::RefreshGit);
                let old_date = format::date_format_id();
                format::set_date_format(&p.date_format);
                if format::date_format_id() != old_date {
                    self.populate_active_factory(true);
                }
                if self.folders_first != p.folders_first {
                    self.folders_first = p.folders_first;
                    self.sort_groups();
                    self.populate_active_factory(true);
                }
            }
            AppMsg::CancelOperation => {
                if let Some(p) = &self.op_progress {
                    p.cancel();
                    p.set_paused(false);
                }
            }
            AppMsg::PauseOperation => {
                if let Some(p) = &self.op_progress {
                    p.set_paused(!p.is_paused());
                }
            }
            AppMsg::CancelQueued(id) => {
                self.op_queue.retain(|(qid, _, _)| *qid != id);
                self.rebuild_queue_ui(&sender);
            }
            AppMsg::PerformPasteReal(mode, plan, dest, from_clipboard) => {
                let qlabel = format!("{} {} → {}", if matches!(mode, ClipMode::Cut) { "Mover" } else { "Copiar" }, plan.len(), std::path::Path::new(&dest).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| dest.to_string()));
                self.run_or_queue(&sender, qlabel, move |me, sender| {
                let replaced: Vec<String> = plan
                    .iter()
                    .filter(|(_, m)| *m == fs_ops::ConflictMode::Overwrite)
                    .filter_map(|(p, _)| Some(std::path::Path::new(&dest).join(std::path::Path::new(p).file_name()?)))
                    .filter(|target| std::fs::symlink_metadata(target).is_ok())
                    .map(|target| target.to_string_lossy().to_string())
                    .collect();
                me.busy_label = Some(if matches!(mode, ClipMode::Cut) { "Moviendo…".to_string() } else { "Copiando…".to_string() });
                me.busy_flag.set(true);
                let progress = std::sync::Arc::new(fs_ops::OpProgress::default());
                me.op_progress = Some(progress.clone());
                // Repinta la barra ~7 veces por segundo mientras dure.
                {
                    let s = sender.clone();
                    let watch = progress.clone();
                    gtk::glib::timeout_add_local(std::time::Duration::from_millis(150), move || {
                        if std::sync::Arc::strong_count(&watch) <= 2 {
                            return gtk::glib::ControlFlow::Break; // terminó: solo quedan este y el modelo (o ninguno)
                        }
                        s.input(AppMsg::ProgressTick);
                        gtk::glib::ControlFlow::Continue
                    });
                }
                let s = sender.clone();
                std::thread::spawn(move || {
                    let sources: Vec<String> = plan.iter().map(|(p, _)| p.clone()).collect();
                    let (done, error) = match mode {
                        ClipMode::Copy => fs_ops::copy_paths_partial(plan, dest, Some(&progress)),
                        ClipMode::Cut => fs_ops::move_paths_partial(plan, dest, Some(&progress)),
                    };
                    // Solo lo reemplazado por algo que sí llegó (lo demás el núcleo ya lo devolvió).
                    let replaced: Vec<String> = replaced.into_iter().filter(|r| done.iter().any(|(_, to)| to == r)).collect();
                    let ids = if replaced.is_empty() { Vec::new() } else { fs_ops::trashed_ids(&replaced) };
                    s.input(AppMsg::PasteRealDone((done, error), mode, replaced.len(), ids, from_clipboard, sources));
                });
                });
            }
            AppMsg::PasteRealDone((pairs, error), mode, replaced, replaced_ids, from_clipboard, sources) => {
                self.op_progress = None;
                taskbar::set_progress(None);
                if error.is_none() && !self.window.is_active() {
                    let what = if matches!(mode, ClipMode::Cut) { "Se terminó de mover" } else { "Se terminó de copiar" };
                    taskbar::notify("Waypoint Explorer", what);
                }
                self.busy_label = None;
                self.busy_flag.set(false);
                self.next_queued();
                if matches!(mode, ClipMode::Cut) && from_clipboard && !(pairs.is_empty() && error.is_some()) {
                    // Lo que no se llegó a mover sigue cortado, para volver a pegarlo.
                    let rest: Vec<String> = if error.is_some() { sources.into_iter().filter(|p| !pairs.iter().any(|(from, _)| from == p)).collect() } else { Vec::new() };
                    if rest.is_empty() {
                        self.clipboard = None;
                        sysclip::clear();
                    } else {
                        sysclip::publish(&rest, true);
                        self.clipboard = Some((ClipMode::Cut, rest));
                    }
                }
                if let Some(e) = error.as_ref().filter(|e| *e != "Cancelado") {
                    self.error = Some(format!("No se pudo pegar: {e}"));
                }
                if error.is_none() && matches!(mode, ClipMode::Copy) && !pairs.is_empty() && preferences::load().verify_copies {
                    sender.input(AppMsg::ShowNotice("Verificando la copia…".to_string()));
                    let (s, pairs) = (sender.clone(), pairs.clone());
                    std::thread::spawn(move || s.input(AppMsg::VerifyDone(fs_ops::verify_copies(&pairs))));
                }
                let here = std::path::Path::new(&self.current_path);
                self.paste_select = pairs.iter().map(|(_, to)| to.clone()).filter(|to| std::path::Path::new(to).parent() == Some(here)).collect();
                // Lo que sí se hizo se puede deshacer, aunque el resto fallara o se cancelara.
                let made = if pairs.is_empty() {
                    None
                } else if matches!(mode, ClipMode::Cut) {
                    Some(UndoAction::Move(pairs))
                } else {
                    Some(UndoAction::Copy(pairs.into_iter().map(|(_, copy)| copy).collect()))
                };
                // Si de algo reemplazado no se encontró la ficha, mejor no ofrecer un
                // deshacer que deje las cosas a medias.
                match made {
                    Some(made) if replaced == 0 => self.push_undo(made),
                    Some(made) if replaced_ids.len() == replaced => self.push_undo(UndoAction::Replace { made: Box::new(made), replaced: replaced_ids }),
                    _ => {}
                }
                self.refresh_split();
                let cur = self.current_path.clone();
                self.load(&cur, &sender);
            }
            AppMsg::VerifyDone(result) => match result {
                Ok(1) => sender.input(AppMsg::ShowNotice("Copia verificada: 1 archivo idéntico al original".to_string())),
                Ok(n) => sender.input(AppMsg::ShowNotice(format!("Copia verificada: {n} archivos idénticos al original"))),
                Err(e) => self.error = Some(e),
            },
            AppMsg::PasteArchiveDone(result, clear_clipboard) => {
                self.busy_label = None;
                self.busy_flag.set(false);
                if let Err(e) = result {
                    self.error = Some(e);
                }
                if clear_clipboard {
                    self.clipboard = None;
                    sysclip::clear();
                }
                self.refresh_split();
                let cur = self.current_path.clone();
                self.load(&cur, &sender);
            }
        }
    }
}


/// Solo con WAYPOINT_DEBUG_TIMING=1: milisegundos desde que arrancó el proceso.
fn startup_mark(label: &str) {
    static T0: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    let t0 = T0.get_or_init(std::time::Instant::now);
    if std::env::var_os("WAYPOINT_DEBUG_TIMING").is_some() {
        eprintln!("[arranque] {label}: {:?}", t0.elapsed());
    }
}

thread_local! {
    /// Las ventanas abiertas de este proceso (una sola instancia, varias ventanas).
    static WINDOW_SENDERS: RefCell<Vec<(gtk::Window, ComponentSender<AppModel>)>> = const { RefCell::new(Vec::new()) };
}

/// ¿Hay otra Waypoint Explorer corriendo (dueña del nombre en el bus de sesión)?
fn app_already_running() -> bool {
    use gtk::gio;
    let Ok(conn) = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE) else { return false };
    conn.call_sync(
        Some("org.freedesktop.DBus"),
        "/org/freedesktop/DBus",
        "org.freedesktop.DBus",
        "NameHasOwner",
        Some(&("com.waypoint.explorer",).to_variant()),
        None,
        gio::DBusCallFlags::NONE,
        1500,
        gio::Cancellable::NONE,
    )
    .ok()
    .and_then(|r| r.child_value(0).get::<bool>())
    .unwrap_or(false)
}

/// Ficha de activación que deja quien lanza la app (el menú, Meta+E, otra aplicación). Sin ella
/// el compositor no deja que una ventana salga al frente.
///
/// GTK borra esas variables al cargarse (antes de `main`), asi que se leen del entorno original
/// del proceso.
fn activation_token_from_env() -> Option<String> {
    let raw = std::fs::read("/proc/self/environ").ok()?;
    ["XDG_ACTIVATION_TOKEN=", "DESKTOP_STARTUP_ID="].iter().find_map(|key| {
        let value = raw.split(|&b| b == 0).find_map(|entry| entry.strip_prefix(key.as_bytes()))?;
        (!value.is_empty()).then(|| String::from_utf8_lossy(value).into_owned())
    })
}

/// Argumento con el que un segundo lanzamiento le pasa su ficha de activación a la instancia abierta.
const STARTUP_ARG: &str = "--startup-id=";

/// Muestra la ventana y la deja al frente. Con una ficha de activación valida alcanza con GTK; si
/// quien pidió abrir no mandó ninguna (o ya vencio), la ventana quedaría detrás y se le pide a KWin
/// que la active.
fn bring_to_front(window: &gtk::Window, startup_id: Option<&str>, at_cursor: bool) {
    window.present();
    // Despues de present(): GTK solo manda la ficha al compositor si la ventana ya existe.
    if let Some(id) = startup_id.filter(|s| !s.is_empty()) {
        window.set_startup_id(id);
    }
    kwin::bring_forward(window, at_cursor);
}

/// Abre otra ventana en este mismo proceso (lo que pide un segundo lanzamiento de la app).
fn open_new_window(app: &gtk::Application, start_path: Option<String>, startup_id: Option<&str>, at_cursor: bool) {
    let connector = relm4::ComponentBuilder::<AppModel>::default().launch(start_path);
    let mut controller = connector.detach();
    let window: gtk::Window = controller.widget().clone().upcast();
    app.add_window(&window);
    controller.detach_runtime();
    bring_to_front(&window, startup_id, at_cursor);
}

fn main() {
    startup_mark("main");
    #[cfg(feature = "perfil")]
    perfil::install();
    i18n::init(&preferences::load().language);
    // Usado por release.sh para etiquetar la release con la versión real.
    if std::env::args().any(|a| a == "--build-number") {
        println!("{}", updater::current_build());
        return;
    }
    // Lo corre install.sh después de instalar: pasa todo lo que dejó la app
    // cuando se llamaba "Explorador" (datos, cachés, predeterminado, Meta+E).
    // `--version`: sin abrir nada. El actualizador lo usa para comprobar que el binario nuevo
    // arranca en este equipo (bibliotecas, glibc) antes de reemplazar el que funciona.
    if std::env::args().any(|a| a == "--version") {
        println!("waypoint-explorer {} (build {})", updater::VERSION, updater::current_build());
        return;
    }
    // `--update`: actualiza desde la terminal, sin abrir ventanas.
    if std::env::args().any(|a| a == "--update") {
        std::process::exit(updater::run_cli());
    }
    if std::env::args().any(|a| a == "--migrate-legacy") {
        let _ = waypoint_core::sidecar::data_dir();
        waypoint_core::icon_resolve::migrate_legacy_cache_dirs();
        waypoint_core::default_app::migrate_legacy_default();
        println!("Migración de nombres lista.");
        return;
    }
    // Si ya hay una instancia corriendo, esta solo le pasa los argumentos y termina enseguida.
    // (No se puede "registrar" la aplicación antes de tiempo: eso ya dispara el arranque de la
    // ventana, y relm4 todavía no escucha.)
    if app_already_running() {
        let launcher = gtk::gio::Application::builder()
            .application_id("com.waypoint.explorer")
            .flags(gtk::gio::ApplicationFlags::IS_LAUNCHER | gtk::gio::ApplicationFlags::HANDLES_COMMAND_LINE)
            .build();
        let mut args: Vec<String> = std::env::args().collect();
        if let Some(token) = activation_token_from_env() {
            args.push(format!("{STARTUP_ARG}{token}"));
        }
        std::process::exit(launcher.run_with_args(&args).value());
    }
    helpers::choose_renderer();
    fonts::register_bundled();
    preferences::apply_icon_choices();
    // Atender FileManager1 antes de tocar GTK (ver dbus_filemanager::start_early).
    dbus_filemanager::start_early();
    // El CSS de usuario de GTK (temas, shells de escritorio) no debe tocar el aspecto de la app.
    let config_home_before = helpers::isolate_gtk_user_css();
    // Sin pantalla (ssh sin -X, TTY, servicio) GTK no arranca: decirlo claro en vez de un panic.
    // Va despues de start_early (si no, el portal y la app se esperan 25 s al abrir) y despues de
    // aislar el CSS de usuario (el primer gtk::init es el que lo lee).
    if gtk::init().is_err() {
        helpers::restore_config_home(config_home_before);
        eprintln!("Waypoint Explorer necesita una sesion grafica (Wayland o X11): no se encontro pantalla (DISPLAY/WAYLAND_DISPLAY).");
        std::process::exit(1);
    }
    symbolic_fallback::register();
    if config_home_before.is_some() {
        let _ = gtk::Settings::default(); // GTK lee sus ajustes (y el CSS de usuario) al crearlos
        if std::env::var_os("WAYPOINT_DEBUG_USERCSS").is_some() {
            eprintln!("user_config_dir = {:?}", gtk::glib::user_config_dir());
        }
        helpers::restore_config_home(config_home_before);
    }
    // Una sola instancia: el primer lanzamiento es el dueño; los siguientes (Meta+E, el ícono, una
    // carpeta pasada por argumento) le mandan su línea de comandos y el dueño abre otra ventana.
    let gtk_app = gtk::Application::builder().application_id("com.waypoint.explorer").flags(gtk::gio::ApplicationFlags::HANDLES_COMMAND_LINE).build();
    {
        let first = std::cell::Cell::new(true);
        gtk_app.connect_command_line(move |app, cmd| {
            if first.replace(false) {
                // El primer lanzamiento ya armó su ventana al arrancar (relm4); solo hay que mostrarla.
                app.activate();
                return 0;
            }
            let cwd = cmd.cwd();
            let args: Vec<String> = cmd.arguments().iter().skip(1).map(|a| a.to_string_lossy().to_string()).collect();
            let token = args.iter().find_map(|a| a.strip_prefix(STARTUP_ARG)).map(str::to_string);
            let path = args.into_iter().find(|a| !a.starts_with(STARTUP_ARG)).map(|a| {
                let p = std::path::Path::new(&a);
                match (&cwd, p.is_relative() && !a.contains("://")) {
                    (Some(c), true) => c.join(p).to_string_lossy().to_string(),
                    _ => a,
                }
            });
            open_new_window(app, path.map(|a| fs_ops::normalize_location(&a)), token.as_deref(), false);
            0
        });
    }
    // Primer argumento (si vino uno) = carpeta donde arrancar la primera ventana.
    let start_path = std::env::args().nth(1).map(|a| fs_ops::normalize_location(&a));
    let args: Vec<String> = std::env::args().collect();
    let app = RelmApp::from_app(gtk_app).with_args(args);
    app.run::<AppModel>(start_path);
}
