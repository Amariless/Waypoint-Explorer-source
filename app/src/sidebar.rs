// Barra lateral — Inicio separado del resto, Escritorio antes que
// Descargas, separador antes de Papelera (mismo orden que le pedimos a la
// versión Tauri). Las filas se arman a mano (no en el `view!`
// declarativo) porque Marcadores y Unidades son de tamaño variable Y
// pueden cambiar en caliente (agregar un marcador desde el menú
// contextual del listado) — `rebuild()` las vuelve a armar de cero cada
// vez, se llama tanto en `init` como cuando llega `SidebarMsg::Refresh`.
//
// Pendiente de una próxima pasada: íconos reales del tema (ahora mismo
// todo usa el genérico "folder" de GTK) y arrastrar-soltar archivos sobre
// una fila para mover/copiar, que en la versión web sí tenemos.
use waypoint_core::user_dirs::UserDirs;
use gtk::prelude::*;
use relm4::prelude::*;

// Prefijo del payload de arrastre cuando lo que se arrastra es un
// marcador (para reordenar), no un archivo — ver add_removable_row/
// add_row::connect_drop.
const BOOKMARK_DRAG_PREFIX: &str = "waypoint-bookmark:";

/// Tamaño fijo de TODOS los íconos del panel lateral — el mismo en cada
/// fila, sin importar el origen (tema de íconos personalizado o ícono
/// nombrado de GTK).
fn sidebar_icon_size() -> i32 {
    crate::uiscale::px(18)
}

/// Ícono de fila del panel lateral, SIEMPRE al mismo tamaño y centrado
/// verticalmente.
///
/// Bug real reportado: "las cajas en el panel lateral no están bien
/// centradas al texto". Causa: las filas cargaban el ícono con
/// `Image::from_file` (que lo dibuja al tamaño NATURAL del archivo del
/// tema — los SVG de carpeta de Breeze declaran tamaños distintos: 16,
/// 22, 48...), mientras la fila de Papelera usaba `from_icon_name`
/// (que sí respeta el estándar). Cada fila terminaba con un alto distinto
/// y el texto quedaba desalineado entre filas. Acá los dos caminos
/// terminan en un área fija de 18x18: los íconos de archivo personalizados
/// van en una `gtk::Picture` con content-fit Contain + can-shrink (la
/// misma técnica que entry_row.rs usa por el mismo problema —
/// `Image::set_pixel_size` NO afecta íconos cargados por archivo), y los
/// nombrados en una `gtk::Image` con pixel_size.
fn sidebar_icon(name: &str) -> gtk::Widget {
    if let Some(path) = waypoint_core::icon_themes::active_folder_icon(name) {
        let pic = gtk::Picture::for_filename(std::path::Path::new(&path));
        pic.set_content_fit(gtk::ContentFit::Contain);
        pic.set_can_shrink(true);
        pic.set_width_request(sidebar_icon_size());
        pic.set_height_request(sidebar_icon_size());
        pic.set_valign(gtk::Align::Center);
        pic.upcast()
    } else {
        let img = gtk::Image::from_icon_name(name);
        img.set_pixel_size(sidebar_icon_size());
        img.set_valign(gtk::Align::Center);
        img.upcast()
    }
}

use crate::format::human_size;

/// Secciones reordenables del panel lateral, en el orden de fábrica.
const SECTIONS: [&str; 7] = ["Favoritos", "Marcadores", "Recientes", "Unidades", "Etiquetas", "Búsquedas", "Red"];

/// Íconos que se pueden elegir para un marcador.
const BOOKMARK_ICONS: [&str; 12] = ["folder", "folder-red", "folder-orange", "folder-yellow", "folder-green", "folder-blue", "folder-violet", "folder-important", "folder-documents", "folder-development", "folder-games", "folder-cloud"];

fn name_hint(icon: &str) -> &'static str {
    match icon {
        "folder-red" => "Rojo",
        "folder-orange" => "Naranja",
        "folder-yellow" => "Amarillo",
        "folder-green" => "Verde",
        "folder-blue" => "Azul",
        "folder-violet" => "Violeta",
        "folder-important" => "Importante",
        "folder-documents" => "Documentos",
        "folder-development" => "Programación",
        "folder-games" => "Juegos",
        "folder-cloud" => "Nube",
        _ => "Carpeta",
    }
}

/// Orden actual: lo elegido por el usuario y, al final, las secciones que no estén en esa lista.
fn section_order() -> Vec<String> {
    let mut order: Vec<String> = Vec::new();
    for n in crate::preferences::load().sidebar_order {
        if SECTIONS.contains(&n.as_str()) && !order.contains(&n) {
            order.push(n);
        }
    }
    for (i, n) in SECTIONS.iter().enumerate() {
        if !order.iter().any(|o| o == n) {
            order.insert(i.min(order.len()), n.to_string());
        }
    }
    order
}

/// Prefijo del "camino" de una fila de unidad todavía sin montar (no es una ruta real).
const VOLUME_PREFIX: &str = "volume:";

fn volume_id(v: &gtk::gio::Volume) -> String {
    v.uuid().map(|u| u.to_string()).filter(|u| !u.is_empty()).unwrap_or_else(|| v.name().to_string())
}

fn find_volume(id: &str) -> Option<gtk::gio::Volume> {
    gtk::gio::VolumeMonitor::get().volumes().into_iter().find(|v| volume_id(v) == id)
}

/// Pendrives/discos USB conectados que todavía no están montados.
fn unmounted_removable_volumes() -> Vec<(String, String)> {
    gtk::gio::VolumeMonitor::get()
        .volumes()
        .into_iter()
        .filter(|v| v.get_mount().is_none() && v.can_mount() && v.drive().is_some_and(|d| d.is_removable()))
        .map(|v| (volume_id(&v), v.name().to_string()))
        .collect()
}

/// Prefijo del "camino" de la fila "Conectar a servidor…" (no es una ruta real).
const CONNECT_PREFIX: &str = "connect:";
const SEARCH_PREFIX: &str = "busqueda:";

/// Lugares de red ya montados (smb, sftp, ftp...): (nombre, carpeta donde GVfs los deja ver).
fn network_mounts() -> Vec<(String, String)> {
    gtk::gio::VolumeMonitor::get()
        .mounts()
        .into_iter()
        .filter(|m| !m.root().uri_scheme().is_some_and(|s| s == "file"))
        .filter_map(|m| m.root().path().map(|p| (m.name().to_string(), p.to_string_lossy().to_string())))
        .collect()
}

/// Agrega un botón de expulsar a la derecha de una fila de unidad.
fn attach_eject_button(row: &gtk::Button, root: String, sender: &ComponentSender<SidebarModel>) {
    let inner = row.child().and_downcast::<gtk::Box>().and_then(|outer| outer.first_child()).and_downcast::<gtk::Box>();
    let Some(inner) = inner else { return };
    let eject = gtk::Button::builder().icon_name("media-eject-symbolic").css_classes(["flat", "circular"]).tooltip_text(crate::i18n::tr("Expulsar de forma segura")).valign(gtk::Align::Center).build();
    let s = sender.clone();
    eject.connect_clicked(move |_| s.input(SidebarMsg::Eject(root.clone())));
    inner.append(&eject);
}

pub struct SidebarModel {
    /// Secciones ocultas con las que se armó el panel la última vez.
    shown_hidden: Vec<String>,
    dirs: UserDirs,
    rows_box: gtk::Box,
    // Qué fila resaltar como "activa" — la carpeta que se está viendo
    // ahora mismo en el panel principal. Pedido real: que la barra
    // lateral marque dónde estás parado, con una transición suave al
    // cambiar (ver la clase .sidebar-row en el CSS de main.rs, que
    // declara `transition` para que activar/desactivar no sea un salto
    // seco). main.rs manda SetCurrentPath cada vez que navega de verdad.
    current_path: String,
    // Conteo de la papelera + unidades — se leen en un HILO DE FONDO: una
    // papelera con miles de ítems son miles de lecturas de .trashinfo, y
    // list_drives lee /proc/mounts + statvfs por unidad; síncrono en el
    // hilo de GTK congelaba la ventana un instante en CADA rebuild (bug
    // real de rendimiento). rebuild() pinta con la última copia conocida;
    // DataReady la actualiza y repinta si cambió algo.
    trash_count: usize,
    /// Vigila la papelera personal para que el contador no quede viejo (ver `watch_trash`).
    _trash_monitor: Option<gtk::gio::FileMonitor>,
    drives: Vec<waypoint_core::fs_ops::DriveInfo>,
    /// Barra, texto y fila de cada unidad: el espacio libre cambia solo y se repinta ahí mismo,
    /// sin rearmar el panel (rearmarlo cerraría un menú abierto).
    usage_widgets: Vec<UsageWidgets>,
    /// Lecturas de discos en curso: un montaje de red colgado no debe acumular hilos.
    scanning: std::sync::Arc<std::sync::atomic::AtomicUsize>,
    data_gen: std::rc::Rc<std::cell::Cell<u64>>,
    // Mapa "ruta de la fila → botón" para el resaltado de fila activa
    // INCREMENTAL: cambiar de carpeta solo prende/apaga la clase CSS en
    // la fila vieja y la nueva, sin reconstruir el panel entero (que
    // además relee marcadores de disco). Se repuebla en cada rebuild().
    // La fila de Papelera queda registrada con la clave literal
    // "Papelera" (el valor que current_path toma en ese modo).
    row_buttons: Vec<(String, gtk::Button)>,
    /// Carpetas que muestra hoy la sección Recientes (para repintar solo si cambian).
    shown_recents: Vec<String>,
    /// Secciones plegadas por el usuario ("Marcadores", "Recientes", "Unidades");
    /// se recuerda entre sesiones (preferences::AppPrefs::collapsed_sections).
    collapsed: std::collections::HashSet<String>,
    indicator: gtk::Box,
    /// Número del último pedido de mover la barrita (ver update_indicator).
    ind_request: std::rc::Rc<std::cell::Cell<u32>>,
    /// Posición vertical actual de la barrita (NAN = todavía no se posicionó).
    ind_top: std::rc::Rc<std::cell::Cell<f64>>,
    ind_gen: std::rc::Rc<std::cell::Cell<u32>>,
}

/// (punto de montaje, barra de uso, texto "libres de", fila).
type UsageWidgets = (String, gtk::LevelBar, gtk::Label, gtk::Button);

fn usage_text(free: u64, total: u64) -> String {
    crate::i18n::tr_dyn(&format!("{} libres de {}", human_size(free), human_size(total)))
}

fn used_fraction(free: u64, total: u64) -> f64 {
    if total > 0 { 1.0 - (free as f64 / total as f64) } else { 0.0 }
}

#[derive(Debug, Clone)]
pub enum SidebarOutput {
    Navigate(String),
    OpenTrash,
    /// Se soltó algo sobre una carpeta del panel: (carga del arrastre, carpeta).
    Drop(String, String),
    /// Se soltó algo sobre la Papelera.
    Trash(Vec<String>),
    /// Un error para mostrar tal cual (montar/expulsar una unidad).
    Error(String),
    /// "Conectar a servidor…" (la fila de la sección Red).
    ConnectServer,
    /// Clic con la rueda o "Abrir en pestaña nueva" del menú de un lugar.
    NewTab(String),
    NewWindow(String),
    OpenTerminal(String),
    CopyPath(String),
    Properties(String),
    EmptyTrash,
}

#[derive(Debug)]
pub enum SidebarMsg {
    /// Montar una unidad que está conectada pero sin montar (id de GIO).
    MountVolume(String),
    /// Desmontar/expulsar la unidad montada en esa ruta.
    Eject(String),
    Clicked(String),
    ClickedTrash,
    Refresh,
    /// Vuelve a mirar discos y papelera sin rearmar el panel si no cambió nada más.
    RefreshData,
    RemoveBookmark(String),
    RenameBookmark(String, String),
    /// Quitar un favorito (su ruta).
    RemoveFavorite(String),
    /// (id del marcador, nombre del ícono).
    SetBookmarkIcon(String, String),
    /// Subir (-1) o bajar (+1) una sección del panel.
    MoveSection(String, i32),
    /// Quitar una búsqueda guardada (su id).
    RemoveSavedSearch(String),
    /// (id arrastrado, id del marcador sobre el que se soltó) — ver
    /// add_removable_row/BOOKMARK_DRAG_PREFIX.
    ReorderBookmark(String, String),
    Dropped(String, String),
    DroppedOnTrash(Vec<String>),
    /// La carpeta que se está viendo ahora cambió — recalcula cuál fila
    /// marcar como activa. No confundir con Refresh (que relee marcadores/
    /// unidades de disco; esto no necesita releer nada de eso, pero
    /// reconstruye igual porque el resaltado depende de cada fila).
    SetCurrentPath(String),
    /// Cambió la preferencia de mostrar Recientes.
    RecentsPrefChanged,
    /// Plegar/desplegar una sección (clic en su título).
    ToggleSection(String),
    /// Resultado del escaneo en fondo de papelera+unidades (ver
    /// refresh_data) — el u64 es la generación que lo pidió, para
    /// descartar respuestas viejas si entremedio se pidió otra.
    DataReady(u64, usize, Vec<waypoint_core::fs_ops::DriveInfo>),
}

fn menu_item(label: &str, icon: &str) -> gtk::Button {
    let btn = gtk::Button::builder().css_classes(["flat"]).build();
    let inner = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    inner.append(&gtk::Image::from_icon_name(icon));
    inner.append(&gtk::Label::new(Some(crate::i18n::tr_dyn(label).as_str())));
    btn.set_child(Some(&inner));
    btn
}

fn close_menu(widget: &impl IsA<gtk::Widget>) {
    if let Some(p) = widget.ancestor(gtk::Popover::static_type()).and_downcast::<gtk::Popover>() {
        p.popdown();
    }
}

/// Entrada de menú que solo avisa a la ventana principal.
fn output_item(label: &str, icon: &str, out: SidebarOutput, sender: &ComponentSender<SidebarModel>) -> gtk::Button {
    let btn = menu_item(label, icon);
    let s = sender.clone();
    btn.connect_clicked(move |b| {
        close_menu(b);
        let _ = s.output(out.clone());
    });
    btn
}

/// Clic derecho sobre la fila muestra `content`.
fn attach_popover(row: &gtk::Button, content: &gtk::Box) {
    let popover = gtk::Popover::new();
    popover.set_has_arrow(false);
    popover.set_position(gtk::PositionType::Right);
    content.add_css_class("context-menu");
    popover.set_child(Some(content));
    crate::helpers::pin_popover(&popover, row);
    let gesture = gtk::GestureClick::new();
    gesture.set_button(3);
    gesture.connect_pressed(move |g, _, _, _| {
        g.set_state(gtk::EventSequenceState::Claimed);
        popover.popup();
    });
    row.add_controller(gesture);
    row.add_css_class("has-menu");
}

/// Menú de un lugar del panel: abrirlo de otras formas, copiar su ruta, propiedades y, debajo,
/// lo propio de la fila (`extra`).
fn place_menu(row: &gtk::Button, path: &str, extra: Option<gtk::Widget>, sender: &ComponentSender<SidebarModel>) {
    let col = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let is_dir = std::path::Path::new(path).is_dir();
    col.append(&output_item("Abrir en pestaña nueva", "tab-new-symbolic", SidebarOutput::NewTab(path.to_string()), sender));
    if is_dir {
        col.append(&output_item("Abrir en ventana nueva", "window-new-symbolic", SidebarOutput::NewWindow(path.to_string()), sender));
        col.append(&output_item("Abrir en una terminal", "utilities-terminal-symbolic", SidebarOutput::OpenTerminal(path.to_string()), sender));
    }
    col.append(&output_item("Copiar ruta", "edit-copy-symbolic", SidebarOutput::CopyPath(path.to_string()), sender));
    col.append(&output_item("Propiedades", "document-properties-symbolic", SidebarOutput::Properties(path.to_string()), sender));
    if let Some(extra) = extra {
        col.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        col.append(&extra);
    }
    attach_popover(row, &col);
}

/// Clic con la rueda: pestaña nueva, sin salir de donde estás.
fn on_middle_click(row: &gtk::Button, out: SidebarOutput, sender: &ComponentSender<SidebarModel>) {
    let gesture = gtk::GestureClick::new();
    gesture.set_button(2);
    let s = sender.clone();
    gesture.connect_released(move |_, _, _, _| {
        let _ = s.output(out.clone());
    });
    row.add_controller(gesture);
}

/// Refresca el panel cuando otro programa (o esta app) mete o saca cosas de la papelera. Los
/// cambios llegan en ráfagas: se agrupan en un solo refresco.
fn watch_trash(sender: &ComponentSender<SidebarModel>) -> Option<gtk::gio::FileMonitor> {
    use gtk::prelude::{FileExt, FileMonitorExt};
    let info = gtk::glib::user_data_dir().join("Trash/info");
    let monitor = gtk::gio::File::for_path(info).monitor_directory(gtk::gio::FileMonitorFlags::NONE, gtk::gio::Cancellable::NONE).ok()?;
    let pending = std::rc::Rc::new(std::cell::Cell::new(false));
    let sender = sender.clone();
    monitor.connect_changed(move |_, _, _, _| {
        if pending.replace(true) {
            return;
        }
        let (pending, sender) = (pending.clone(), sender.clone());
        gtk::glib::timeout_add_local_once(std::time::Duration::from_millis(600), move || {
            pending.set(false);
            sender.input(SidebarMsg::Refresh);
        });
    });
    Some(monitor)
}

#[relm4::component(pub)]
impl SimpleComponent for SidebarModel {
    type Init = UserDirs;
    type Input = SidebarMsg;
    type Output = SidebarOutput;

    view! {
        #[root]
        gtk::ScrolledWindow {
            // Pedido real: "permite cerrar más el panel lateral
            // izquierdo" — 220 era el piso real (ver también
            // set_shrink_start_child en main.rs, que antes ni dejaba
            // arrastrar más allá de esto). Más chico, matcheando la
            // maqueta (178px), deja MÁS margen real para achicar antes
            // de tocar este mínimo.
            set_width_request: 160,
            set_hscrollbar_policy: gtk::PolicyType::Never,
            // La política "Never" original (para no ver una scrollbar
            // flotante) tenía un costo real: con suficientes marcadores +
            // unidades, o una ventana chica, el contenido se CORTA y las
            // últimas filas quedan inalcanzables — sin scroll no hay forma
            // de llegar. Automatic deja el mecanismo solo para cuando de
            // verdad sobra contenido, y con las scrollbars overlay de GTK
            // (KDE las trae superpuestas de fábrica) no ocupa ancho ni se
            // ve en reposo — lo mejor de los dos mundos.
            set_vscrollbar_policy: gtk::PolicyType::Automatic,
            // Superficie propia (levemente distinta del panel de
            // archivos) + borde a la derecha — antes la sidebar y el
            // contenido eran el mismo fondo plano sin ninguna separación
            // visual entre "acá vas a otro lado" y "esto es lo que hay".
            add_css_class: "sidebar-panel",

            gtk::Overlay {
                #[wrap(Some)]
                set_child = &gtk::Box {
                    set_orientation: gtk::Orientation::Vertical,
                    set_spacing: 2,
                    set_margin_all: 8,
                },
                // Marca de la carpeta activa: una barrita pegada al borde izquierdo que
                // se DESLIZA hasta la fila que corresponde (ver update_indicator).
                #[name(indicator)]
                add_overlay = &gtk::Box {
                    add_css_class: "sidebar-indicator",
                    set_halign: gtk::Align::Start,
                    set_valign: gtk::Align::Start,
                    set_width_request: 3,
                    set_height_request: 20,
                    set_can_target: false,
                    set_visible: false,
                },
            }
        }
    }

    fn init(dirs: Self::Init, root: Self::Root, sender: ComponentSender<Self>) -> ComponentParts<Self> {
        let widgets = view_output!();
        let rows_box = widgets.indicator.parent().and_then(|o| o.downcast::<gtk::Overlay>().ok()).and_then(|o| o.child()).and_then(|c| c.downcast::<gtk::Box>().ok()).expect("la caja de filas de la barra lateral");
        let mut model = SidebarModel { dirs, rows_box, indicator: widgets.indicator.clone(), ind_top: std::rc::Rc::new(std::cell::Cell::new(f64::NAN)), ind_gen: std::rc::Rc::new(std::cell::Cell::new(0)), ind_request: Default::default(), current_path: String::new(), trash_count: 0, _trash_monitor: watch_trash(&sender), drives: Vec::new(), usage_widgets: Vec::new(), scanning: Default::default(), data_gen: std::rc::Rc::new(std::cell::Cell::new(0)), row_buttons: Vec::new(), shown_recents: Vec::new(), shown_hidden: crate::preferences::load().sidebar_hidden, collapsed: crate::preferences::load().collapsed_sections.into_iter().collect() };
        model.refresh_data(&sender);
        model.rebuild(&sender);
        // Conectar o quitar un pendrive/disco actualiza la lista de Unidades sola.
        {
            let monitor = gtk::gio::VolumeMonitor::get();
            let (s1, s2, s3, s4) = (sender.clone(), sender.clone(), sender.clone(), sender.clone());
            monitor.connect_mount_added(move |_, _| s1.input(SidebarMsg::Refresh));
            monitor.connect_mount_removed(move |_, _| s2.input(SidebarMsg::Refresh));
            monitor.connect_volume_added(move |_, _| s3.input(SidebarMsg::Refresh));
            monitor.connect_volume_removed(move |_, _| s4.input(SidebarMsg::Refresh));
        }
        ComponentParts { model, widgets }
    }

    fn update(&mut self, msg: Self::Input, sender: ComponentSender<Self>) {
        match msg {
            SidebarMsg::Clicked(path) => {
                if let Some(id) = path.strip_prefix(VOLUME_PREFIX) {
                    sender.input(SidebarMsg::MountVolume(id.to_string()));
                } else if path.starts_with(CONNECT_PREFIX) {
                    let _ = sender.output(SidebarOutput::ConnectServer);
                } else {
                    let _ = sender.output(SidebarOutput::Navigate(path));
                }
            }
            SidebarMsg::RemoveSavedSearch(id) => {
                waypoint_core::saved_searches::remove(&id);
                self.rebuild(&sender);
            }
            SidebarMsg::MountVolume(id) => {
                let Some(volume) = find_volume(&id) else { return };
                let (s, v) = (sender.clone(), volume.clone());
                volume.mount(gtk::gio::MountMountFlags::NONE, Some(&gtk::gio::MountOperation::new()), gtk::gio::Cancellable::NONE, move |res| match res {
                    Ok(()) => {
                        s.input(SidebarMsg::Refresh);
                        if let Some(root) = v.get_mount().and_then(|m| m.root().path()) {
                            let _ = s.output(SidebarOutput::Navigate(root.to_string_lossy().to_string()));
                        }
                    }
                    Err(e) => {
                        let _ = s.output(SidebarOutput::Error(format!("No se pudo montar la unidad: {}", e.message())));
                    }
                });
            }
            SidebarMsg::Eject(root) => {
                let Some(mount) = gtk::gio::VolumeMonitor::get().mounts().into_iter().find(|m| m.root().path().is_some_and(|p| p.to_string_lossy() == root.as_str())) else { return };
                let (s, cur, home) = (sender.clone(), self.current_path.clone(), self.dirs.home.clone());
                let done = move |res: Result<(), gtk::glib::Error>| match res {
                    Ok(()) => {
                        // Si estabas parado dentro de la unidad, vuelve a Inicio.
                        if cur == root || cur.starts_with(&format!("{root}/")) {
                            let _ = s.output(SidebarOutput::Navigate(home));
                        }
                        s.input(SidebarMsg::Refresh);
                    }
                    Err(e) => {
                        let _ = s.output(SidebarOutput::Error(format!("No se pudo expulsar la unidad: {}", e.message())));
                    }
                };
                let op = gtk::gio::MountOperation::new();
                if mount.can_eject() {
                    mount.eject_with_operation(gtk::gio::MountUnmountFlags::NONE, Some(&op), gtk::gio::Cancellable::NONE, done);
                } else {
                    mount.unmount_with_operation(gtk::gio::MountUnmountFlags::NONE, Some(&op), gtk::gio::Cancellable::NONE, done);
                }
            }
            SidebarMsg::ClickedTrash => {
                let _ = sender.output(SidebarOutput::OpenTrash);
            }
            SidebarMsg::Refresh => {
                self.refresh_data(&sender);
                self.rebuild_in_place(&sender);
            }
            SidebarMsg::RefreshData => self.refresh_data(&sender),
            SidebarMsg::RemoveBookmark(id) => {
                let _ = waypoint_core::bookmarks::remove_bookmark(id);
                self.rebuild_in_place(&sender);
            }
            SidebarMsg::RenameBookmark(id, name) => {
                let _ = waypoint_core::bookmarks::rename_bookmark(&id, name);
                self.refresh_data(&sender);
                self.rebuild_in_place(&sender);
            }
            SidebarMsg::RemoveFavorite(path) => {
                waypoint_core::favorites::remove(&path);
                self.rebuild_in_place(&sender);
            }
            SidebarMsg::SetBookmarkIcon(id, icon) => {
                let _ = waypoint_core::bookmarks::set_bookmark_icon(&id, if icon == "folder" { "" } else { &icon });
                self.rebuild_in_place(&sender);
            }
            SidebarMsg::MoveSection(name, delta) => {
                let mut order = section_order();
                if let Some(i) = order.iter().position(|n| *n == name) {
                    let j = (i as i32 + delta).clamp(0, order.len() as i32 - 1) as usize;
                    order.swap(i, j);
                    let mut p = crate::preferences::load();
                    p.sidebar_order = order;
                    crate::preferences::save(&p);
                    self.rebuild_in_place(&sender);
                }
            }
            SidebarMsg::ReorderBookmark(dragged_id, target_id) => {
                let _ = waypoint_core::bookmarks::reorder_bookmark_before(&dragged_id, &target_id);
                self.rebuild_in_place(&sender);
            }
            SidebarMsg::Dropped(dragged, dest) => {
                let _ = sender.output(SidebarOutput::Drop(dragged, dest));
            }
            SidebarMsg::DroppedOnTrash(paths) => {
                let _ = sender.output(SidebarOutput::Trash(paths));
            }
            SidebarMsg::SetCurrentPath(path) => {
                if path != self.current_path {
                    // Resaltado incremental — auditoría UI/UX (B2): antes
                    // esto reconstruía el panel ENTERO (destruir y recrear
                    // todas las filas + releer marcadores de disco) solo
                    // para mover el resaltado de fila activa. Ahora solo
                    // se intercambian las clases CSS entre la fila vieja y
                    // la nueva: mismo resultado visual, cero trabajo de
                    // widgets. La transición CSS (200ms en .sidebar-row)
                    // sigue animando el cambio igual.
                    if let Some((_, old_btn)) = self.row_buttons.iter().find(|(p, _)| *p == self.current_path) {
                        old_btn.remove_css_class("sidebar-row-active");
                    }
                    if let Some((_, new_btn)) = self.row_buttons.iter().find(|(p, _)| *p == path) {
                        new_btn.add_css_class("sidebar-row-active");
                    }
                    self.current_path = path;
                    // La visita ya quedó anotada por main.rs: si la lista de
                    // Recientes cambió, se repinta (solo entonces).
                    if self.compute_recents() != self.shown_recents {
                        self.rebuild(&sender);
                    } else {
                        self.update_indicator();
                    }
                }
            }
            SidebarMsg::RecentsPrefChanged => {
                let hidden = crate::preferences::load().sidebar_hidden;
                if self.compute_recents() != self.shown_recents || hidden != self.shown_hidden {
                    self.shown_hidden = hidden;
                    self.rebuild_in_place(&sender);
                }
            }
            SidebarMsg::ToggleSection(title) => {
                if !self.collapsed.remove(&title) {
                    self.collapsed.insert(title);
                }
                let mut p = crate::preferences::load();
                p.collapsed_sections = self.collapsed.iter().cloned().collect();
                crate::preferences::save(&p);
                // Las filas de una sección plegada no existen: la barrita de
                // carpeta activa se oculta sola si su fila quedó adentro.
                self.rebuild_in_place(&sender);
            }
            SidebarMsg::DataReady(gen, trash_count, drives) => {
                if gen != self.data_gen.get() || (trash_count == self.trash_count && drives == self.drives) {
                    return;
                }
                // Mismas unidades y misma papelera: solo cambió el espacio libre.
                let same_rows = trash_count == self.trash_count
                    && drives.len() == self.drives.len()
                    && drives.iter().zip(&self.drives).all(|(a, b)| a.mount_point == b.mount_point && a.label == b.label && (a.total_bytes > 0) == (b.total_bytes > 0));
                if same_rows {
                    self.drives = drives;
                    self.update_usage();
                } else {
                    self.trash_count = trash_count;
                    self.drives = drives;
                    self.rebuild_in_place(&sender);
                }
            }
        }
    }
}

/// (último pedido, el mío): un paso de la animación solo sigue si coinciden.
type Ticket = (std::rc::Rc<std::cell::Cell<u32>>, u32);

impl SidebarModel {
    /// Conteo de papelera + unidades, en un HILO DE FONDO — síncrono en el
    /// hilo de GTK congelaba la ventana un instante en cada rebuild (ver el
    /// comentario en SidebarModel).
    fn refresh_data(&self, sender: &ComponentSender<Self>) {
        use std::sync::atomic::Ordering::SeqCst;
        if self.scanning.load(SeqCst) >= 2 {
            return;
        }
        self.scanning.fetch_add(1, SeqCst);
        self.data_gen.set(self.data_gen.get() + 1);
        let gen = self.data_gen.get();
        let (s, scanning) = (sender.clone(), self.scanning.clone());
        std::thread::spawn(move || {
            let trash_count = waypoint_core::fs_ops::trash_count();
            let drives = waypoint_core::fs_ops::list_drives().unwrap_or_default();
            scanning.fetch_sub(1, SeqCst);
            s.input(SidebarMsg::DataReady(gen, trash_count, drives));
        });
    }

    /// Repinta barra y texto de cada unidad con los datos nuevos.
    fn update_usage(&self) {
        for (mount, bar, label, row) in &self.usage_widgets {
            let Some(d) = self.drives.iter().find(|d| &d.mount_point == mount) else { continue };
            let text = usage_text(d.free_bytes, d.total_bytes);
            bar.set_value(used_fraction(d.free_bytes, d.total_bytes));
            label.set_label(&text);
            row.set_tooltip_text(Some(&format!("{mount}\n\n{text}")));
        }
    }

    /// Desliza la barrita de "carpeta activa" hasta la fila actual. Las filas recién
    /// creadas todavía no tienen tamaño asignado: si hace falta se reintenta unos cuadros.
    fn update_indicator(&self) {
        let button = self.row_buttons.iter().find(|(p, _)| *p == self.current_path).map(|(_, b)| b.clone());
        // Cada pedido anula a los anteriores: cambiando rápido de carpeta quedaban pendientes
        // los reintentos de filas viejas y la barrita iba y venía entre ellas.
        let request = self.ind_request.get().wrapping_add(1);
        self.ind_request.set(request);
        let ticket = (self.ind_request.clone(), request);
        Self::move_indicator(self.indicator.clone(), self.ind_top.clone(), self.ind_gen.clone(), ticket.clone(), button.clone());
        // Al arrancar o tras reconstruir, el primer cálculo puede hacerse con un layout todavía
        // provisional: se vuelve a comprobar cuando ya se asentó (si coincide, no se mueve nada).
        for delay in [150u64, 600] {
            let (ind, top, gen, ticket, btn) = (self.indicator.clone(), self.ind_top.clone(), self.ind_gen.clone(), ticket.clone(), button.clone());
            gtk::glib::timeout_add_local_once(std::time::Duration::from_millis(delay), move || {
                Self::move_indicator(ind, top, gen, ticket, btn);
            });
        }
    }

    fn move_indicator(indicator: gtk::Box, ind_top: std::rc::Rc<std::cell::Cell<f64>>, ind_gen: std::rc::Rc<std::cell::Cell<u32>>, ticket: Ticket, button: Option<gtk::Button>) {
        Self::move_indicator_from(indicator, ind_top, ind_gen, ticket, button, 0, None);
    }

    /// `last`: la posición medida en el intento anterior. Después de reconstruir las filas, el
    /// primer layout es provisional (la barra saltaba hasta ahí y volvía): solo se mueve cuando
    /// dos mediciones seguidas coinciden.
    fn move_indicator_from(indicator: gtk::Box, ind_top: std::rc::Rc<std::cell::Cell<f64>>, ind_gen: std::rc::Rc<std::cell::Cell<u32>>, ticket: Ticket, button: Option<gtk::Button>, attempt: u32, last: Option<f64>) {
        const BAR_H: f64 = 20.0;
        if ticket.0.get() != ticket.1 {
            return;
        }
        let Some(button) = button else {
            indicator.set_visible(false);
            ind_top.set(f64::NAN);
            return;
        };
        let Some(overlay) = indicator.parent() else { return };
        let target = button.compute_bounds(&overlay).filter(|b| b.height() > 1.0).map(|b| (b.y() as f64 + (b.height() as f64 - BAR_H) / 2.0).round());
        let Some(target) = target else {
            // Sin tamaño todavía: reintentar en unos instantes.
            if attempt < 20 {
                gtk::glib::timeout_add_local_once(std::time::Duration::from_millis(16), move || {
                    Self::move_indicator_from(indicator, ind_top, ind_gen, ticket, Some(button), attempt + 1, None);
                });
            }
            return;
        };
        if last != Some(target) && attempt < 20 {
            gtk::glib::timeout_add_local_once(std::time::Duration::from_millis(16), move || {
                Self::move_indicator_from(indicator, ind_top, ind_gen, ticket, Some(button), attempt + 1, Some(target));
            });
            return;
        }
        indicator.set_visible(true);
        let from = ind_top.get();
        if from.is_nan() || !crate::helpers::animations_on() || (from - target).abs() < 0.5 {
            indicator.set_margin_top(target as i32);
            ind_top.set(target);
            return;
        }
        // Animación de ~220 ms con desaceleración (ease-out cúbico).
        let gen = ind_gen.get().wrapping_add(1);
        ind_gen.set(gen);
        let start = std::cell::Cell::new(None::<i64>);
        let (ind2, top2, gen2) = (indicator.clone(), ind_top.clone(), ind_gen.clone());
        indicator.add_tick_callback(move |w, clock| {
            if gen2.get() != gen {
                return gtk::glib::ControlFlow::Break; // otra animación más nueva tomó el control
            }
            let now = clock.frame_time();
            let t0 = start.get().unwrap_or_else(|| {
                start.set(Some(now));
                now
            });
            let p = (((now - t0) as f64) / 150_000.0).clamp(0.0, 1.0);
            let eased = 1.0 - (1.0 - p).powi(3);
            let y = from + (target - from) * eased;
            w.set_margin_top(y.round() as i32);
            top2.set(y);
            if p >= 1.0 {
                top2.set(target);
                let _ = &ind2;
                gtk::glib::ControlFlow::Break
            } else {
                gtk::glib::ControlFlow::Continue
            }
        });
    }

    /// Hasta 5 carpetas recientes que no tienen ya fila propia (accesos
    /// fijos, marcadores, unidades).
    fn compute_recents(&self) -> Vec<String> {
        if !crate::preferences::load().show_recents {
            return Vec::new();
        }
        let mut fixed: Vec<String> = vec![self.dirs.home.clone()];
        for p in [&self.dirs.desktop, &self.dirs.download, &self.dirs.documents, &self.dirs.pictures, &self.dirs.music, &self.dirs.videos].into_iter().flatten() {
            fixed.push(p.clone());
        }
        fixed.extend(waypoint_core::bookmarks::list_bookmarks().into_iter().map(|b| b.path));
        fixed.extend(self.drives.iter().map(|d| d.mount_point.clone()));
        waypoint_core::recents::recent_folders(5, &fixed)
    }

    /// Reconstruye por un cambio que NO es navegar (plegar una sección, marcadores, unidades):
    /// la barra no debe deslizarse desde la posición vieja, solo acomodarse donde cayó la fila.
    fn rebuild_in_place(&mut self, sender: &ComponentSender<Self>) {
        self.ind_top.set(f64::NAN);
        self.rebuild(sender);
    }

    fn rebuild(&mut self, sender: &ComponentSender<Self>) {
        while let Some(child) = self.rows_box.first_child() {
            self.rows_box.remove(&child);
        }

        // `usage`: Some((bytes_libres, bytes_totales)) para unidades — pedido
        // real (revisión de comodidad): "las unidades no muestran espacio
        // libre", relevante justo para decidir dónde copiar algo. El dato
        // ya lo calculaba fs_ops::list_drives (vía statvfs) desde antes,
        // solo nunca se mostraba acá. None para el resto de las filas
        // (Inicio/marcadores/etc. — no tiene sentido ahí).
        // `bookmark_id`: Some(id) para filas de marcador — habilita
        // recibir un drop de OTRO marcador arrastrado encima para
        // reordenar (ver connect_drop más abajo). None para el resto.
        let row_buttons: std::rc::Rc<std::cell::RefCell<Vec<(String, gtk::Button)>>> = Default::default();
        let usage_widgets: std::rc::Rc<std::cell::RefCell<Vec<UsageWidgets>>> = Default::default();
        let add_row = |label: &str, icon: &str, path: String, usage: Option<(u64, u64)>, bookmark_id: Option<String>| {
            let btn = gtk::Button::builder().css_classes(["flat"]).build();
            btn.add_css_class("sidebar-row");
            if path == self.current_path {
                btn.add_css_class("sidebar-row-active");
            }
            // Pedido real (revisión de comodidad): "no se puede ver la
            // ruta completa de un marcador/unidad sin hacer clic" —
            // nombres cortos como "Proyecto X" o "Datos" no dicen a dónde
            // apuntan de verdad.
            let tooltip = match usage {
                Some((free, total)) => format!("{path}\n\n{}", usage_text(free, total)),
                None => path.clone(),
            };
            btn.set_tooltip_text(Some(&tooltip));
            let outer = gtk::Box::new(gtk::Orientation::Vertical, 2);
            let inner = gtk::Box::new(gtk::Orientation::Horizontal, 8);
            // Centrado explícito en todo el camino — auditoría 2ª vuelta:
            // el tema puede darle al botón más alto de lo que pide su
            // contenido, y sin valign Center en cada nivel el bloque
            // ícono+texto se pega arriba del botón. Junto con el
            // min-height: 0 de .sidebar-row en el CSS (el botón abraza a
            // su contenido en vez de estirarse), no queda espacio extra
            // ninguno donde descentrarse.
            inner.set_valign(gtk::Align::Center);
            inner.set_halign(gtk::Align::Fill);
            // El tema de íconos activo manda si define algo para este slot
            // ("user-home", "folder-download"...) — si no, el genérico de
            // siempre (ícono del tema GTK instalado por nombre). En ambos
            // casos a tamaño fijo y centrado (ver sidebar_icon).
            inner.append(&sidebar_icon(icon));
            let lbl = gtk::Label::new(Some(label));
            lbl.set_halign(gtk::Align::Start);
            lbl.set_valign(gtk::Align::Center);
            lbl.set_hexpand(true);
            inner.append(&lbl);
            outer.append(&inner);
            if let Some((free, total)) = usage {
                let bar = gtk::LevelBar::new();
                bar.set_min_value(0.0);
                bar.set_max_value(1.0);
                // Colores por ocupación: normal, casi lleno (naranja) y lleno (rojo).
                bar.set_mode(gtk::LevelBarMode::Continuous);
                for name in [gtk::LEVEL_BAR_OFFSET_LOW, gtk::LEVEL_BAR_OFFSET_HIGH, gtk::LEVEL_BAR_OFFSET_FULL] {
                    bar.remove_offset_value(Some(name));
                }
                bar.add_offset_value("drive-ok", 0.85);
                bar.add_offset_value("drive-warn", 0.95);
                bar.add_offset_value("drive-full", 1.0);
                bar.set_value(used_fraction(free, total));
                bar.add_css_class("drive-usage-bar");
                outer.append(&bar);
                let sub = gtk::Label::new(Some(&usage_text(free, total)));
                sub.set_halign(gtk::Align::Start);
                sub.add_css_class("dim-label");
                sub.add_css_class("caption");
                outer.append(&sub);
                usage_widgets.borrow_mut().push((path.clone(), bar, sub, btn.clone()));
            }
            btn.set_child(Some(&outer));
            outer.set_valign(gtk::Align::Center);
            outer.set_halign(gtk::Align::Fill);
            btn.set_halign(gtk::Align::Fill);
            // Resaltado incremental (B2): registrar la fila por ruta.
            // Antes del DropTarget porque ese closure `move` se lleva
            // `path` consigo.
            row_buttons.borrow_mut().push((path.clone(), btn.clone()));
            let s = sender.clone();
            let click_path = path.clone();
            btn.connect_clicked(move |_| s.input(SidebarMsg::Clicked(click_path.clone())));
            if path.starts_with('/') || path.starts_with("etiqueta:") {
                on_middle_click(&btn, SidebarOutput::NewTab(path.clone()), sender);
            }
            // Soltar un archivo arrastrado desde el listado principal
            // encima de esta fila lo mueve a esta carpeta — mismo criterio
            // que ya tiene la versión web para la barra lateral.
            // Solo MOVE — se intentó sumar COPY con Ctrl (revisión de
            // comodidad) pero GDK terminaba eligiendo COPY por defecto sin
            // Ctrl (reportado: "arrastrar un archivo a otra carpeta lo
            // copia, cuando debería mover") — revertido hasta rastrear el
            // modificador en vivo con un mecanismo aparte.
            let drop = gtk::DropTarget::new(gtk::glib::types::Type::STRING, gtk::gdk::DragAction::MOVE | gtk::gdk::DragAction::COPY);
            drop.set_types(crate::dnd::drop_types_with_text());
            // Pedido real (revisión de comodidad): "arrastrar hacia la
            // barra lateral no muestra ningún indicio visual de que ahí
            // se puede soltar" — el resaltado nativo de GTK quedó apagado
            // globalmente (ver el CSS `*:drop(active)` y el comentario
            // grande en entry_row.rs), y acá nunca se puso el reemplazo
            // propio (.drop-ok) que las filas del listado SÍ tienen.
            drop.connect_enter(|target, _, _| {
                if let Some(w) = target.widget() {
                    w.add_css_class("drop-ok");
                }
                gtk::gdk::DragAction::MOVE
            });
            drop.connect_leave(|target| {
                if let Some(w) = target.widget() {
                    w.remove_css_class("drop-ok");
                }
            });
            let s = sender.clone();
            let own_bookmark_id = bookmark_id.clone();
            drop.connect_drop(move |target, value, _, _| {
                if let Some(w) = target.widget() {
                    w.remove_css_class("drop-ok");
                }
                let external = crate::dnd::is_external(value);
                let Some(dragged) = crate::dnd::payload_from_value(value) else { return false };
                // Pedido real (revisión de comodidad): "los marcadores no
                // se pueden reordenar" — un marcador arrastrado sobre
                // otro lleva este prefijo propio (ver el DragSource en
                // add_removable_row) en vez de una ruta de archivo, para
                // poder distinguir "reordenar" de "mover un archivo acá"
                // sobre el MISMO DropTarget (los dos son GType::STRING,
                // no hay forma de declarar tipos distintos para lo
                // mismo). Solo tiene efecto si ESTA fila es un marcador
                // (own_bookmark_id) — soltar un marcador arrastrado sobre
                // Inicio/una unidad/etc. no hace nada, mismo criterio
                // "sin destino válido, no pasa nada" del resto del drag.
                if let Some(dragged_id) = dragged.strip_prefix(BOOKMARK_DRAG_PREFIX) {
                    if let Some(target_id) = &own_bookmark_id {
                        s.input(SidebarMsg::ReorderBookmark(dragged_id.to_string(), target_id.clone()));
                    }
                    return true;
                }
                // Payload separado por saltos de línea si se arrastró una
                // selección múltiple (ver selected_paths_if_multi en
                // entry_row.rs) — una sola ruta si no.
                if crate::dnd::is_tab_payload(&dragged) {
                    return false;
                }
                // Si viene de otra app, antes pregunta mover/copiar.
                let s = s.clone();
                let path = path.clone();
                let dest_name = std::path::Path::new(&path).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| path.clone());
                crate::dnd::with_choice(target.widget(), external, dragged, &dest_name, move |dragged| s.input(SidebarMsg::Dropped(dragged, path.clone())));
                true
            });
            btn.add_controller(drop);
            self.rows_box.append(&btn);
            btn
        };
        // Los marcadores además se pueden quitar con clic derecho — mismo
        // patrón que ya usa el menú del listado principal (Popover propio,
        // no un menú de sistema).
        let add_removable_row = |label: &str, icon: &str, path: String, bookmark_id: String| {
            let btn = add_row(label, icon, path.clone(), None, Some(bookmark_id.clone()));
            let remove_btn = gtk::Button::builder().label(crate::i18n::tr("Quitar marcador")).css_classes(["flat"]).build();
            let pop_box = gtk::Box::new(gtk::Orientation::Vertical, 4);
            let name_entry = gtk::Entry::new();
            name_entry.set_text(label);
            name_entry.set_tooltip_text(Some(crate::i18n::tr("Nombre del marcador")));
            name_entry.set_width_chars(18);
            {
                let (s, id) = (sender.clone(), bookmark_id.clone());
                name_entry.connect_activate(move |e| {
                    close_menu(e);
                    s.input(SidebarMsg::RenameBookmark(id.clone(), e.text().to_string()));
                });
            }
            pop_box.append(&name_entry);
            // Ícono del marcador: una tira de carpetas con distinto dibujo/color.
            let icons = gtk::FlowBox::new();
            icons.set_selection_mode(gtk::SelectionMode::None);
            icons.set_max_children_per_line(6);
            icons.set_min_children_per_line(6);
            for name in BOOKMARK_ICONS {
                let b = gtk::Button::builder().css_classes(["flat"]).tooltip_text(crate::i18n::tr_dyn(name_hint(name)).as_str()).build();
                b.set_child(Some(&gtk::Image::from_icon_name(name)));
                let (s, id, icon) = (sender.clone(), bookmark_id.clone(), name.to_string());
                b.connect_clicked(move |b| {
                    close_menu(b);
                    s.input(SidebarMsg::SetBookmarkIcon(id.clone(), icon.clone()));
                });
                icons.insert(&b, -1);
            }
            pop_box.append(&icons);
            pop_box.append(&remove_btn);
            let s = sender.clone();
            {
                let bookmark_id = bookmark_id.clone();
                remove_btn.connect_clicked(move |b| {
                    close_menu(b);
                    s.input(SidebarMsg::RemoveBookmark(bookmark_id.clone()));
                });
            }
            place_menu(&btn, &path, Some(pop_box.upcast()), sender);

            // Pedido real (revisión de comodidad): "los marcadores no se
            // pueden reordenar" — arrastrar un marcador sobre otro lo
            // mueve a esa posición (ver el connect_drop de add_row, que
            // reconoce este prefijo propio). MOVE nada más — "copiar" un
            // marcador no significa nada.
            let drag = gtk::DragSource::new();
            drag.set_actions(gtk::gdk::DragAction::MOVE);
            drag.connect_prepare(move |_, _, _| {
                let payload = format!("{BOOKMARK_DRAG_PREFIX}{bookmark_id}");
                Some(gtk::gdk::ContentProvider::for_value(&payload.to_value()))
            });
            btn.add_controller(drag);
        };
        let add_sep = || {
            let sep = gtk::Separator::new(gtk::Orientation::Horizontal);
            sep.set_margin_top(4);
            sep.set_margin_bottom(4);
            self.rows_box.append(&sep);
        };
        let collapsed_set = self.collapsed.clone();
        // Devuelve si la sección está plegada (entonces no se agregan sus filas).
        // Secciones que el usuario apagó en Preferencias > Panel lateral.
        let hidden_sections = crate::preferences::load().sidebar_hidden;
        let section_hidden = |label: &str| hidden_sections.iter().any(|h| h == label);
        let add_section_title = |label: &str| -> bool {
            let is_collapsed = collapsed_set.contains(label);
            let lbl = gtk::Label::new(Some(&crate::i18n::tr_dyn(label)));
            lbl.set_halign(gtk::Align::Start);
            lbl.set_hexpand(true);
            lbl.add_css_class("dim-label");
            lbl.add_css_class("caption");
            lbl.add_css_class("sidebar-section-title");
            let arrow = gtk::Image::from_icon_name(if is_collapsed { "pan-end-symbolic" } else { "pan-down-symbolic" });
            arrow.set_pixel_size(12);
            arrow.add_css_class("dim-label");
            let header = gtk::Box::new(gtk::Orientation::Horizontal, 4);
            header.set_margin_top(6);
            header.set_margin_start(6);
            header.set_margin_end(8);
            header.append(&lbl);
            header.append(&arrow);
            header.set_cursor_from_name(Some("pointer"));
            header.set_tooltip_text(Some(crate::i18n::tr(if is_collapsed { "Mostrar" } else { "Ocultar" })));
            let click = gtk::GestureClick::new();
            let (s, title) = (sender.clone(), label.to_string());
            click.connect_released(move |_, _, _, _| s.input(SidebarMsg::ToggleSection(title.clone())));
            header.add_controller(click);
            // Clic derecho en el título: subir o bajar la sección.
            if SECTIONS.contains(&label) {
                let pop = gtk::Popover::new();
                crate::helpers::pin_popover(&pop, &header);
                let col = gtk::Box::new(gtk::Orientation::Vertical, 2);
                for (text, delta) in [(crate::i18n::tr("Subir sección"), -1), (crate::i18n::tr("Bajar sección"), 1)] {
                    let b = gtk::Button::builder().label(text).css_classes(["flat"]).build();
                    let (s, pop, title) = (sender.clone(), pop.clone(), label.to_string());
                    b.connect_clicked(move |_| {
                        pop.popdown();
                        s.input(SidebarMsg::MoveSection(title.clone(), delta));
                    });
                    col.append(&b);
                }
                pop.set_child(Some(&col));
                let menu = gtk::GestureClick::new();
                menu.set_button(3);
                menu.connect_pressed(move |_, _, _, _| pop.popup());
                header.add_controller(menu);
            }
            self.rows_box.append(&header);
            is_collapsed
        };

        add_row(crate::i18n::tr("Inicio"), "user-home", self.dirs.home.clone(), None, None);
        add_sep();
        if let Some(p) = &self.dirs.desktop {
            add_row(crate::i18n::tr("Escritorio"), "user-desktop", p.clone(), None, None);
        }
        if let Some(p) = &self.dirs.download {
            add_row(crate::i18n::tr("Descargas"), "folder-download", p.clone(), None, None);
        }
        if let Some(p) = &self.dirs.documents {
            add_row(crate::i18n::tr("Documentos"), "folder-documents", p.clone(), None, None);
        }
        if let Some(p) = &self.dirs.pictures {
            add_row(crate::i18n::tr("Imágenes"), "folder-pictures", p.clone(), None, None);
        }
        if let Some(p) = &self.dirs.music {
            add_row(crate::i18n::tr("Música"), "folder-music", p.clone(), None, None);
        }
        if let Some(p) = &self.dirs.videos {
            add_row(crate::i18n::tr("Vídeos"), "folder-videos", p.clone(), None, None);
        }
        // Sin ninguna de esas carpetas quedaban dos líneas seguidas.
        let d = &self.dirs;
        if [&d.desktop, &d.download, &d.documents, &d.pictures, &d.music, &d.videos].iter().any(|p| p.is_some()) {
            add_sep();
        }
        {
            let btn = gtk::Button::builder().css_classes(["flat"]).build();
            btn.add_css_class("sidebar-row");
            // Bug real reportado: "la carpeta activa... no se muestra en
            // el panel izquierdo" al entrar a la papelera — esta fila
            // nunca pasaba por el mismo camino que add_row() (arriba),
            // que es el único lugar que agrega "sidebar-row-active".
            if self.current_path == "Papelera" {
                btn.add_css_class("sidebar-row-active");
            }
            let inner = gtk::Box::new(gtk::Orientation::Horizontal, 8);
            inner.set_valign(gtk::Align::Center);
            inner.set_halign(gtk::Align::Fill);
            inner.append(&sidebar_icon("user-trash"));
            let lbl = gtk::Label::new(Some(crate::i18n::tr("Papelera")));
            lbl.set_halign(gtk::Align::Start);
            lbl.set_valign(gtk::Align::Center);
            lbl.set_hexpand(true);
            inner.append(&lbl);
            // Pedido real (revisión de comodidad): "no hay forma de saber
            // si la papelera tiene algo sin abrirla" — cantidad de ítems
            // como "badge", mismo criterio visual que la medalla de
            // "archivos agrupados" de entry_row.rs (número chico atenuado
            // al costado, no un ícono nuevo).
            // Cantidad cacheada por refresh_data (hilo de fondo) — leer la
            // papelera entera ACÁ era síncrono en el hilo de GTK en cada
            // rebuild.
            let trash_count = self.trash_count;
            if trash_count > 0 {
                let count_lbl = gtk::Label::new(Some(&trash_count.to_string()));
                count_lbl.add_css_class("dim-label");
                count_lbl.add_css_class("caption");
                count_lbl.set_valign(gtk::Align::Center);
                inner.append(&count_lbl);
            }
            btn.set_child(Some(&inner));
            btn.set_tooltip_text(Some(if trash_count == 0 {
                crate::i18n::tr("Papelera vacía").to_string()
            } else if trash_count == 1 {
                crate::i18n::tr("1 elemento en la papelera").to_string()
            } else {
                crate::i18n::tr_dyn(&format!("{trash_count} elementos en la papelera"))
            }.as_str()));
            let s = sender.clone();
            btn.connect_clicked(move |_| s.input(SidebarMsg::ClickedTrash));
            on_middle_click(&btn, SidebarOutput::NewTab("Papelera".to_string()), sender);
            {
                let col = gtk::Box::new(gtk::Orientation::Vertical, 0);
                for (label, icon, out) in [
                    ("Abrir en pestaña nueva", "tab-new-symbolic", SidebarOutput::NewTab("Papelera".to_string())),
                    ("Vaciar papelera", "user-trash-symbolic", SidebarOutput::EmptyTrash),
                ] {
                    let empties = matches!(out, SidebarOutput::EmptyTrash);
                    let item = output_item(label, icon, out, sender);
                    item.set_sensitive(!empties || trash_count > 0);
                    col.append(&item);
                }
                attach_popover(&btn, &col);
            }
            let drop = gtk::DropTarget::new(gtk::glib::types::Type::STRING, gtk::gdk::DragAction::MOVE | gtk::gdk::DragAction::COPY);
            drop.set_types(crate::dnd::drop_types());
            drop.connect_enter(|target, _, _| {
                if let Some(w) = target.widget() {
                    w.add_css_class("drop-ok");
                }
                gtk::gdk::DragAction::MOVE
            });
            drop.connect_leave(|target| {
                if let Some(w) = target.widget() {
                    w.remove_css_class("drop-ok");
                }
            });
            let s = sender.clone();
            drop.connect_drop(move |target, value, _, _| {
                if let Some(w) = target.widget() {
                    w.remove_css_class("drop-ok");
                }
                let Some(dragged) = crate::dnd::payload_from_value(value) else { return false };
                if crate::dnd::is_tab_payload(&dragged) {
                    return false;
                }
                let (paths, _copy) = crate::dnd::parse(&dragged);
                s.input(SidebarMsg::DroppedOnTrash(paths));
                true
            });
            btn.add_controller(drop);
            // Resaltado incremental (B2) — Papelera usa la clave literal
            // "Papelera", que es lo que vale current_path en ese modo.
            row_buttons.borrow_mut().push(("Papelera".to_string(), btn.clone()));
            self.rows_box.append(&btn);
        }

        // Se releen de disco cada vez (no hace falta cachearlos en el modelo).
        let bookmarks = waypoint_core::bookmarks::list_bookmarks();
        let recents = self.compute_recents();
        let drives = self.drives.clone();
        let unmounted = unmounted_removable_volumes();
        let used_tags: Vec<_> = waypoint_core::tags::counts().into_iter().filter(|(_, _, n)| *n > 0).collect();
        let saved = waypoint_core::saved_searches::list();
        for section in section_order() {
            match section.as_str() {
                "Favoritos" => {
                    let favs = waypoint_core::favorites::list();
                    if !favs.is_empty() && !add_section_title("Favoritos") {
                        for path in favs {
                            let name = std::path::Path::new(&path).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| path.clone());
                            let icon = if std::path::Path::new(&path).is_dir() { "folder-favorites" } else { "starred-symbolic" };
                            let row = add_row(&name, icon, path.clone(), None, None);
                            row.set_tooltip_text(Some(&format!("{path}\n\n{}", crate::i18n::tr("Clic derecho para quitar de favoritos"))));
                            let rm = menu_item("Quitar de favoritos", "starred-symbolic");
                            {
                                let (s, path) = (sender.clone(), path.clone());
                                rm.connect_clicked(move |b| {
                                    close_menu(b);
                                    s.input(SidebarMsg::RemoveFavorite(path.clone()));
                                });
                            }
                            place_menu(&row, &path, Some(rm.upcast()), sender);
                        }
                    }
                }
                "Marcadores" => {
                if !bookmarks.is_empty()
                    && !add_section_title("Marcadores") {
                        for bm in &bookmarks {
                            add_removable_row(&bm.name, if bm.icon.is_empty() { "folder" } else { bm.icon.as_str() }, bm.path.clone(), bm.id.clone());
                        }
                    }
                }
                "Recientes" => {
                // Carpetas visitadas hace poco que no tienen fila propia.
                        if !recents.is_empty()
                    && !add_section_title("Recientes") {
                        for (p, name) in recents.iter().zip(crate::helpers::distinct_names(&recents)) {
                            add_row(&name, "folder", p.clone(), None, None);
                        }
                    }
                }
                "Unidades" => {
                // Unidades cacheadas por refresh_data (hilo de fondo) — ver el
                // comentario en SidebarModel.
                if (!drives.is_empty() || !unmounted.is_empty())
                    && !section_hidden("Unidades") && !add_section_title("Unidades") {
                        let mounts = gtk::gio::VolumeMonitor::get().mounts();
                        for d in &drives {
                            let row = add_row(&d.label, "drive-harddisk", d.mount_point.clone(), (d.total_bytes > 0).then_some((d.free_bytes, d.total_bytes)), None);
                            // Solo las extraíbles (USB, tarjetas) llevan botón de expulsar; los discos
                            // internos no, para no desmontar el disco del sistema por un clic de más.
                            let removable = mounts.iter().any(|m| {
                                m.root().path().is_some_and(|p| p.to_string_lossy() == d.mount_point.as_str())
                                    && (m.can_eject() || m.can_unmount())
                                    && m.drive().is_some_and(|dr| dr.is_removable() || dr.can_eject())
                            });
                            if removable {
                                attach_eject_button(&row, d.mount_point.clone(), sender);
                            }
                        }
                        for (id, name) in &unmounted {
                            add_row(&crate::i18n::tr_dyn(&format!("{name} (sin montar)")), "drive-removable-media", format!("{VOLUME_PREFIX}{id}"), None, None);
                        }
                    }
                }
                "Etiquetas" => {
                // Etiquetas de color que ya se usaron: clic = todos los archivos con esa etiqueta.
                if !used_tags.is_empty() && !section_hidden("Etiquetas") && !add_section_title("Etiquetas") {
                    for (name, color, n) in used_tags.clone() {
                        let row = add_row(crate::i18n::tr_dyn(name).as_str(), "emblem-default-symbolic", format!("etiqueta:{name}"), None, None);
                        let _ = (color, n);
                        // El ícono de la fila es un punto del color de la etiqueta.
                        if let Some(inner) = row.child().and_downcast::<gtk::Box>().and_then(|outer| outer.first_child()).and_downcast::<gtk::Box>() {
                            if let Some(icon) = inner.first_child() {
                                inner.remove(&icon);
                            }
                            let dot = gtk::Box::new(gtk::Orientation::Horizontal, 0);
                            dot.add_css_class("tag-dot");
                            dot.add_css_class(&format!("tag-{name}"));
                            dot.set_valign(gtk::Align::Center);
                            dot.set_margin_start(4);
                            dot.set_margin_end(4);
                            inner.prepend(&dot);
                        }
                    }
                }
                }
                "Búsquedas" => {
                // Búsquedas guardadas: clic = repetir esa búsqueda; la cruz la quita.
                if !saved.is_empty() && !section_hidden("Búsquedas") && !add_section_title("Búsquedas") {
                    for s in saved.clone() {
                        let row = add_row(&s.name, "system-search-symbolic", format!("{SEARCH_PREFIX}{}", s.id), None, None);
                        if let Some(inner) = row.child().and_downcast::<gtk::Box>().and_then(|outer| outer.first_child()).and_downcast::<gtk::Box>() {
                            let del = gtk::Button::builder().icon_name("window-close-symbolic").css_classes(["flat", "circular"]).tooltip_text(crate::i18n::tr("Quitar esta búsqueda")).valign(gtk::Align::Center).build();
                            let (sd, id) = (sender.clone(), s.id.clone());
                            del.connect_clicked(move |_| sd.input(SidebarMsg::RemoveSavedSearch(id.clone())));
                            inner.append(&del);
                        }
                    }
                }
                }
                "Red"
                // Red: servidores ya conectados y la entrada para conectar a uno nuevo.
                if !section_hidden("Red") && !add_section_title("Red") => {
                    for (name, path) in network_mounts() {
                        let row = add_row(&name, "folder-remote", path.clone(), None, None);
                        attach_eject_button(&row, path, sender);
                    }
                    add_row(crate::i18n::tr("Conectar a servidor…"), "network-server", format!("{CONNECT_PREFIX}server"), None, None);
                }
                _ => {}
            }
        }
        self.shown_recents = recents;
        // Todas las filas que son una carpeta reciben el menú común (las que ya traen cosas
        // propias lo armaron arriba).
        for (path, btn) in row_buttons.borrow().iter() {
            if path.starts_with('/') && !btn.has_css_class("has-menu") {
                place_menu(btn, path, None, sender);
            }
        }
        // Guarda el mapa ruta→fila para el resaltado incremental de
        // SetCurrentPath (B2). El closure `add_row` ya terminó de usarse,
        // por eso el movimiento es válido acá al final.
        self.row_buttons = row_buttons.borrow().clone();
        self.usage_widgets = usage_widgets.borrow().clone();
        self.update_indicator();
    }
}
