// Lista de archivos VIRTUALIZADA (GtkListView): solo existen widgets para
// las filas que se ven en pantalla (más un par de filas de margen), el resto
// de la carpeta vive como datos livianos en un gio::ListStore. Reemplaza a
// la vieja GtkListBox + FactoryVecDeque del panel principal, que creaba un
// widget completo por archivo (2,8 s y la ventana congelada con 20.000
// archivos).
//
// Cosas que se dejaron de hacer a mano porque GtkListView ya las resuelve
// bien (verificado contra gtklistfactorywidget.c / gtklistbase.c):
//  - Ctrl+clic alterna Y Shift+clic selecciona el rango, ambos al SOLTAR el
//    botón, y un clic plano sobre una fila de una multi-selección colapsa
//    a esa fila también al soltar. Un arrastre (DragSource) cancela el clic,
//    así que arrastrar varias filas seleccionadas ya no necesita la "foto"
//    de la selección ni gestos en fase Capture.
//  - Teclado: flechas, Inicio/Fin, Re Pág/Av Pág, Shift+flechas, Enter.
//
// Lo que SÍ sigue siendo propio: la goma elástica (la nativa de ListBase
// arranca a los 8 px y le gana a un arrastre rápido desde una fila), el
// menú contextual, soltar sobre carpetas y las columnas alineadas con la
// cabecera.
use crate::entry_row::{self, ColumnVisible, ColumnWidths};
use waypoint_core::fs_ops::EntryMeta;
use gtk::glib;
use gtk::prelude::*;
use gtk::{gdk, gio};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

/// Todo lo que una fila necesita para dibujarse.
#[derive(Clone)]
pub struct RowData {
    pub entry: EntryMeta,
    pub secondary_count: usize,
    pub cut: bool,
    /// Carpeta del archivo relativa a la que se mira (solo en resultados de búsqueda).
    pub subpath: Option<String>,
    /// Estado de Git, si la carpeta es parte de un proyecto.
    pub git: Option<crate::gitmarks::Mark>,
}

/// Vista compacta de la grilla: el nombre va al lado del ícono (varias columnas de filas bajas).
static COMPACT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn set_compact(on: bool) {
    COMPACT.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// Si la cuenta de elementos de una carpeta incluye los ocultos (sigue a «mostrar ocultos»).
static COUNT_HIDDEN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn set_count_hidden(on: bool) {
    COUNT_HIDDEN.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// A partir de acá no se sigue contando.
const COUNT_CAP: usize = 5000;

fn count_items(path: &str, hidden: bool) -> Option<usize> {
    use std::os::unix::ffi::OsStrExt;
    let entries = std::fs::read_dir(path).ok()?;
    Some(entries.flatten().filter(|e| hidden || !e.file_name().as_bytes().starts_with(b".")).take(COUNT_CAP + 1).count())
}

fn count_text(n: usize) -> String {
    if n > COUNT_CAP {
        crate::i18n::tr("más de 5000 elementos").to_string()
    } else {
        crate::i18n::tr_dyn(&format!("{n} elemento{}", if n == 1 { "" } else { "s" }))
    }
}

thread_local! {
    /// Cuentas ya hechas, por (carpeta, fecha de cambio, con ocultos).
    static COUNTS: RefCell<HashMap<(String, i64, bool), usize>> = RefCell::new(HashMap::new());
}

/// Pone en la columna Tamaño cuántas cosas hay dentro de una carpeta. Se cuenta fuera del hilo
/// de la ventana y solo para las filas que se ven, así abrir una carpeta enorme no se demora.
fn show_folder_count(label: &gtk::Inscription, e: &EntryMeta) {
    let hidden = COUNT_HIDDEN.load(std::sync::atomic::Ordering::Relaxed);
    let key = (e.path.clone(), e.modified, hidden);
    // La fila se recicla: el nombre del widget dice para qué carpeta es la cuenta pendiente.
    label.set_widget_name(&e.path);
    if let Some(n) = COUNTS.with(|c| c.borrow().get(&key).copied()) {
        label.set_text(Some(&count_text(n)));
        return;
    }
    label.set_text(None);
    let weak = label.downgrade();
    glib::spawn_future_local(async move {
        // Si la fila ya pasó a otra carpeta (se desplazó rápido), ni se cuenta.
        if weak.upgrade().is_none_or(|l| l.widget_name() != key.0.as_str()) {
            return;
        }
        let path = key.0.clone();
        let Ok(Some(n)) = gio::spawn_blocking(move || count_items(&path, hidden)).await else { return };
        COUNTS.with(|c| {
            let mut c = c.borrow_mut();
            if c.len() > 20_000 {
                c.clear();
            }
            c.insert(key.clone(), n);
        });
        if let Some(l) = weak.upgrade().filter(|l| l.widget_name() == key.0.as_str()) {
            l.set_text(Some(&count_text(n)));
        }
    });
}

/// Columna extra de la lista: qué muestra ("" = ninguna) y si hay lugar para mostrarla.
static EXTRA_KIND: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());
static EXTRA_SHOWN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub const EXTRA_WIDTH: i32 = 150;

pub fn set_extra(kind: &str, shown: bool) {
    *EXTRA_KIND.lock().unwrap_or_else(|e| e.into_inner()) = kind.to_string();
    EXTRA_SHOWN.store(shown, std::sync::atomic::Ordering::Relaxed);
}

fn extra_now() -> Option<String> {
    let k = EXTRA_KIND.lock().unwrap_or_else(|e| e.into_inner()).clone();
    (!k.is_empty() && EXTRA_SHOWN.load(std::sync::atomic::Ordering::Relaxed)).then_some(k)
}

fn compact() -> bool {
    COMPACT.load(std::sync::atomic::Ordering::Relaxed)
}

impl RowData {
    /// Huella de lo que se ve en la fila: si no cambia, no hace falta tocar
    /// nada. La parte antes del \u{1} es la ruta (identidad de la fila).
    fn key(&self, icon_size: i32) -> String {
        let e = &self.entry;
        // Al mostrar u ocultar los ocultos cambia la cuenta de las carpetas: hay que redibujarlas.
        let counting_hidden = e.is_dir && COUNT_HIDDEN.load(std::sync::atomic::Ordering::Relaxed);
        format!("{}\u{1}{}|{}|{}|{}|{}|{}|{}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{counting_hidden}|{:?}", e.path, e.modified, e.size, self.secondary_count, self.cut, icon_size, compact(), crate::format::date_format_id(), extra_now(), e.icon_path, e.inner_icon_path, e.note, self.subpath, e.tags, self.git)
    }
}

fn path_of_key(k: &str) -> &str {
    k.split('\u{1}').next().unwrap_or("")
}

mod imp {
    use super::*;
    use glib::subclass::prelude::*;

    #[derive(Default)]
    pub struct RowItem {
        /// None = la fila "pie" (sección de apps instaladas).
        pub data: RefCell<Option<Rc<RowData>>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for RowItem {
        const NAME: &'static str = "WaypointRowItem";
        type Type = super::RowItem;
    }

    impl ObjectImpl for RowItem {}
}

glib::wrapper! {
    pub struct RowItem(ObjectSubclass<imp::RowItem>);
}

impl RowItem {
    fn new(data: RowData) -> Self {
        let o: Self = glib::Object::new();
        *glib::subclass::prelude::ObjectSubclassIsExt::imp(&o).data.borrow_mut() = Some(Rc::new(data));
        o
    }
    fn footer() -> Self {
        glib::Object::new()
    }
    fn data(&self) -> Option<Rc<RowData>> {
        glib::subclass::prelude::ObjectSubclassIsExt::imp(self).data.borrow().clone()
    }
    fn set_data(&self, d: RowData) {
        *glib::subclass::prelude::ObjectSubclassIsExt::imp(self).data.borrow_mut() = Some(Rc::new(d));
    }
}

/// Disposición de la lista: filas con columnas, o celdas de grilla.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    List,
    Grid,
}

/// Lo que una fila le avisa al resto de la app (mismo contenido que
/// EntryRowOutput de la lista vieja).
pub enum RowOutput {
    /// Se soltó algo sobre una fila-carpeta: (carga del arrastre, carpeta). Lo mueve la ventana
    /// principal, que es la que sabe deshacerlo.
    Drop(String, String),
    /// Se esperó arrastrando encima de una carpeta: abrirla.
    OpenFolder(String),
    /// Clic con la rueda sobre una carpeta o un comprimido: pestaña nueva.
    NewTab(String),
}

/// Dependencias que la lista toma de la ventana principal.
pub struct ListContext {
    pub column_widths: ColumnWidths,
    pub column_visible: ColumnVisible,
    pub date_group: gtk::SizeGroup,
    pub kind_group: gtk::SizeGroup,
    pub size_group: gtk::SizeGroup,
    /// Clic derecho sobre una fila: (posición, x, y) con x,y en coordenadas
    /// de la lista.
    pub on_context: Rc<dyn Fn(u32, f64, f64)>,
    pub on_output: Arc<dyn Fn(RowOutput) + Send + Sync>,
}

/// Widgets de UNA fila reciclable.
struct RowState {
    item: gtk::ListItem,
    root: gtk::Box,
    entry_row: gtk::Box,
    footer_slot: gtk::Box,
    chip: gtk::Box,
    chip_class: Cell<&'static str>,
    size_box: gtk::Box,
    icon: gtk::Picture,
    play_badge: gtk::Box,
    play_icon: gtk::Image,
    inner_icon: gtk::Picture,
    count_badge: gtk::Label,
    /// Puntos de color de las etiquetas (a la derecha del nombre en lista, sobre el ícono en grilla).
    tag_box: gtk::Box,
    tag_sig: RefCell<String>,
    /// Signo de Git (al final de la columna del nombre en lista, esquina del ícono en grilla).
    git_mark: gtk::Label,
    lock: gtk::Image,
    link: gtk::Image,
    name_label: gtk::Label,
    cut_chip: Option<gtk::Label>,
    date: Option<gtk::Label>,
    kind: Option<gtk::Label>,
    size: Option<gtk::Inscription>,
    extra: Option<gtk::Label>,
    drop: gtk::DropTarget,
    /// Si la fila contenedora ya tiene la clase de "pie" (ver set_footer_class).
    footer_class: Cell<bool>,
    /// Lo que la fila muestra ahora (None = pie o sin enlazar). Lo leen los
    /// controladores (arrastrar, soltar).
    current: Rc<RefCell<Option<Rc<RowData>>>>,
}

struct Inner {
    kind: Kind,
    view: gtk::Widget,
    store: gio::ListStore,
    selection: gtk::MultiSelection,
    sort_model: gtk::SortListModel,
    ctx: ListContext,
    icon_size: Rc<Cell<i32>>,
    keys: RefCell<Vec<String>>,
    footer: RefCell<Option<gtk::Widget>>,
    /// Filas que esperan a que la vista tenga ancho (ver `sync`).
    pending: RefCell<Option<(Vec<RowData>, i32)>>,
    /// Selección y foco pedidos mientras las filas esperaban en `pending` (al arrancar, la vista
    /// aún no tiene ancho): se aplican cuando las filas existen.
    queued_select: RefCell<Vec<u32>>,
    queued_focus: Cell<Option<u32>>,
    states: Rc<RefCell<HashMap<usize, Rc<RowState>>>>,
    /// Hasta cuándo se corrige el desplazamiento de GTK al armar los grupos (ver `guard_first_header`).
    guard_until: Cell<Option<std::time::Instant>>,
    guard_hooked: Cell<bool>,
}

#[derive(Clone)]
pub struct FileList(Rc<Inner>);

thread_local! {
    /// Preferencia "abrir con un clic" (la misma para lista y grilla). GTK trae
    /// `single-click-activate`, pero abre también con Ctrl/Shift+clic, así que se
    /// resuelve a mano en cada fila (ver el gesto de clic simple en `build_row`).
    static SINGLE_CLICK: Cell<bool> = const { Cell::new(false) };
}

thread_local! {
    /// Texturas de íconos/miniaturas ya cargadas (ruta -> paintable): al
    /// desplazarse, las filas se reciclan y vuelven a pedir los mismos
    /// archivos una y otra vez.
    static ICON_CACHE: RefCell<HashMap<String, gdk::Paintable>> = RefCell::new(HashMap::new());
    /// Fecha de cada imagen que se usa como su propio ícono.
    static SEEN_VERSIONS: RefCell<HashMap<String, String>> = RefCell::new(HashMap::new());
}

/// El archivo cambió desde la última vez (se editó la foto, terminó de bajar): lo guardado ya no vale.
fn forget_if_changed(path: &str, version: String) {
    let changed = SEEN_VERSIONS.with(|s| {
        let mut s = s.borrow_mut();
        if s.len() > 4000 {
            s.clear();
        }
        s.insert(path.to_string(), version.clone()).is_some_and(|old| old != version)
    });
    if changed {
        ICON_CACHE.with(|c| c.borrow_mut().remove(path));
    }
}

fn set_picture_file(pic: &gtk::Picture, path: Option<&str>) {
    crate::smallthumbs::forget(pic);
    let Some(path) = path else {
        pic.set_paintable(None::<&gdk::Paintable>);
        return;
    };
    let cached = ICON_CACHE.with(|c| c.borrow().get(path).cloned());
    if let Some(p) = cached {
        pic.set_paintable(Some(&p));
        return;
    }
    // Las fotos grandes se muestran desde una copia chica; si todavía no existe se hace aparte.
    if waypoint_core::icon_resolve::raster_needs_thumbnail(path) {
        match waypoint_core::icon_resolve::cached_cover_thumbnail(path) {
            Some(thumb) => show_file(pic, path, &thumb),
            None => {
                let generic = waypoint_core::icon_resolve::resolve("image-x-generic", 128);
                set_picture_file(pic, generic.as_deref());
                crate::smallthumbs::request(pic, path);
            }
        }
        return;
    }
    show_file(pic, path, path);
}

/// Carga `file` en el widget y lo recuerda bajo la ruta `key`.
pub(crate) fn show_file(pic: &gtk::Picture, key: &str, file: &str) {
    pic.set_filename(Some(file));
    // Con una imagen que no se puede leer GTK no deja nada o, desde 4.22, un dibujo en blanco.
    let svg = file.ends_with(".svg") || file.ends_with(".svgz");
    let blank = pic.paintable().is_none_or(|p| !svg && p.type_().name() == "GtkSvg");
    if blank {
        // Imagen vacía o dañada: el ícono genérico en vez de un hueco.
        if let Some(generic) = waypoint_core::icon_resolve::resolve("image-x-generic", 128) {
            pic.set_filename(Some(&generic));
        }
    }
    if let Some(p) = pic.paintable() {
        remember_paintable(key, p);
    }
}

fn remember_paintable(key: &str, paintable: gdk::Paintable) {
    ICON_CACHE.with(|c| {
        let mut c = c.borrow_mut();
        // Pocas a propósito: cada textura que se conserva también ocupa memoria de la tarjeta gráfica.
        if c.len() > 200 {
            c.clear();
        }
        c.insert(key.to_string(), paintable);
    });
}

/// Ancho del nombre en la grilla, en caracteres (ver entry_row/grid_entry_row).
const GRID_NAME_CHARS: i32 = 14;

/// Ancho de una celda de la grilla: el ícono más un poco de aire, y lo que pide el nombre.
/// Cartelito junto al cursor mientras se arrastra: "Copiar" o "Mover" (cambia al apretar Ctrl).
fn action_tag(drag: &gdk::Drag) -> gtk::Label {
    let tag = gtk::Label::new(None);
    tag.add_css_class("relation-badge");
    let set = |tag: &gtk::Label, a: gdk::DragAction| {
        let text = if a.contains(gdk::DragAction::COPY) {
            crate::i18n::tr("Copiar")
        } else if a.contains(gdk::DragAction::MOVE) {
            crate::i18n::tr("Mover")
        } else {
            ""
        };
        tag.set_label(text);
        tag.set_visible(!text.is_empty());
    };
    let link = drag.device().modifier_state().contains(gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::SHIFT_MASK);
    if link {
        tag.set_label(crate::i18n::tr("Enlace"));
        return tag;
    }
    set(&tag, drag.selected_action());
    let tag2 = tag.clone();
    drag.connect_notify_local(Some("selected-action"), move |d, _| set(&tag2, d.selected_action()));
    tag
}

fn grid_cell_width(icon_size: i32) -> i32 {
    (icon_size + 40).max(112)
}

fn lbl(css: &[&str]) -> gtk::Label {
    let l = gtk::Label::new(None);
    for c in css {
        l.add_css_class(c);
    }
    l
}

fn spacer(w: i32) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    b.set_width_request(w);
    b
}

thread_local! {
    /// Apagado mientras se renombra (el tooltip tapaba la caja de edición).
    static TOOLTIPS_OFF: Cell<bool> = const { Cell::new(false) };
}

/// Cuánto tiene que quedarse el puntero sobre una fila para que salga su recuadro.
const TOOLTIP_REST: std::time::Duration = std::time::Duration::from_millis(900);

pub fn set_tooltips_enabled(on: bool) {
    TOOLTIPS_OFF.with(|t| t.set(!on));
}

fn build_row(item: &gtk::ListItem, ctx: &ListContext, shared: &Shared) -> Rc<RowState> {
    let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let entry_row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    entry_row.add_css_class("entry-row-cell");
    let current: Rc<RefCell<Option<Rc<RowData>>>> = Rc::new(RefCell::new(None));
    if shared.kind == Kind::Grid {
        // La casilla nunca pide mucho más que el ícono y sus tres renglones (ver heightcap.rs).
        let (cap_shared, log_shared, current) = (shared.clone(), shared.clone(), current.clone());
        root.append(&crate::heightcap::capped(
            &entry_row,
            move || cap_shared.icon_size.get() + crate::uiscale::px(150),
            move |cell, width| {
                let name = current.borrow().as_ref().map(|d| d.entry.name.clone()).unwrap_or_default();
                crate::heightcap::log_tall_cell(cell, width, &name, log_shared.icon_size.get());
            },
        ));
    } else {
        root.append(&entry_row);
    }
    let footer_slot = gtk::Box::new(gtk::Orientation::Vertical, 0);
    footer_slot.set_visible(false);
    root.append(&footer_slot);

    // Ícono con su "chip" de color detrás (ver entry_row.rs: la clase va en
    // un Box normal, GtkOverlay no pinta fondo CSS).
    let chip = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    chip.set_halign(gtk::Align::Center);
    chip.set_valign(gtk::Align::Center);
    let overlay = gtk::Overlay::new();
    overlay.set_halign(gtk::Align::Fill);
    overlay.set_valign(gtk::Align::Fill);
    let size_box = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    overlay.set_child(Some(&size_box));
    let icon = gtk::Picture::new();
    icon.set_halign(gtk::Align::Fill);
    icon.set_valign(gtk::Align::Fill);
    icon.set_content_fit(gtk::ContentFit::Contain);
    icon.set_can_shrink(true);
    overlay.add_overlay(&icon);
    let play_badge = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    play_badge.add_css_class("video-play-badge");
    play_badge.set_halign(gtk::Align::Center);
    play_badge.set_valign(gtk::Align::Center);
    let play_icon = gtk::Image::from_icon_name("media-playback-start-symbolic");
    play_badge.append(&play_icon);
    overlay.add_overlay(&play_badge);
    let inner_icon = gtk::Picture::new();
    inner_icon.set_halign(gtk::Align::Center);
    inner_icon.set_valign(gtk::Align::Center);
    inner_icon.set_content_fit(gtk::ContentFit::Contain);
    inner_icon.set_can_shrink(true);
    overlay.add_overlay(&inner_icon);
    let count_badge = lbl(&["relation-badge"]);
    count_badge.set_halign(gtk::Align::End);
    count_badge.set_valign(gtk::Align::End);
    overlay.add_overlay(&count_badge);
    let tag_box = gtk::Box::new(gtk::Orientation::Horizontal, 2);
    tag_box.set_valign(gtk::Align::Center);
    tag_box.set_visible(false);
    let lock = gtk::Image::from_icon_name("emblem-locked");
    lock.set_halign(gtk::Align::End);
    lock.set_valign(gtk::Align::End);
    overlay.add_overlay(&lock);
    // Flechita de enlace simbólico (abajo a la izquierda; el candado va a la derecha).
    let link = gtk::Image::from_icon_name("emblem-symbolic-link");
    link.set_halign(gtk::Align::Start);
    link.set_valign(gtk::Align::End);
    link.set_visible(false);
    overlay.add_overlay(&link);
    let git_mark = lbl(&["git-mark"]);
    git_mark.set_visible(false);
    chip.append(&overlay);
    let (name_label, cut_chip, date, kind, size);
    let mut extra: Option<gtk::Label> = None;
    match shared.kind {
        Kind::List => {
            entry_row.append(&chip);
            entry_row.append(&spacer(10));
            let nl = lbl(&["row-name-label"]);
            nl.set_hexpand(true);
            nl.set_halign(gtk::Align::Start);
            nl.set_ellipsize(gtk::pango::EllipsizeMode::End);
            entry_row.append(&nl);
            tag_box.set_margin_start(6);
            entry_row.append(&tag_box);
            let cc = lbl(&["cut-chip"]);
            cc.set_label(crate::i18n::tr("cortado"));
            cc.set_margin_start(4);
            entry_row.append(&cc);
            git_mark.set_margin_start(6);
            entry_row.append(&git_mark);

            let make_col = |css: &str, align: gtk::Align| {
                let l = lbl(&["dim-label", "tabular-data", css]);
                l.set_halign(align);
                // La columna es más ancha que el texto: sin esto quedaba centrado.
                l.set_xalign(if align == gtk::Align::End { 1.0 } else { 0.0 });
                l.set_ellipsize(gtk::pango::EllipsizeMode::End);
                l.set_max_width_chars(1);
                l
            };
            let d = make_col("row-col-date", gtk::Align::Start);
            let k = make_col("row-col-kind", gtk::Align::Start);
            // Tamaño no es un Label: la cantidad de cada carpeta llega un instante después, y cambiar
            // el texto de un Label obliga a GTK a recalcular la lista entera (5 veces más CPU al bajar).
            let z = gtk::Inscription::new(None);
            z.set_css_classes(&["dim-label", "tabular-data", "row-col-size"]);
            z.set_halign(gtk::Align::End);
            z.set_xalign(1.0);
            z.set_text_overflow(gtk::InscriptionOverflow::EllipsizeEnd);
            z.set_min_chars(1);
            z.set_nat_chars(1);
            z.set_min_lines(1);
            z.set_nat_lines(1);
            entry_row.append(&spacer(6));
            entry_row.append(&d);
            entry_row.append(&spacer(6));
            entry_row.append(&k);
            entry_row.append(&spacer(6));
            entry_row.append(&z);
            // Alineadas con la cabecera (mismo SizeGroup que sus botones).
            ctx.date_group.add_widget(&d);
            ctx.kind_group.add_widget(&k);
            ctx.size_group.add_widget(&z);
            let x = make_col("row-col-extra", gtk::Align::Start);
            x.set_width_request(EXTRA_WIDTH);
            x.set_margin_start(6);
            x.set_visible(false);
            entry_row.append(&x);
            extra = Some(x);
            name_label = nl;
            cut_chip = Some(cc);
            date = Some(d);
            kind = Some(k);
            size = Some(z);
        }
        Kind::Grid => {
            // Ícono arriba, nombre centrado abajo (hasta 3 renglones).
            entry_row.set_orientation(gtk::Orientation::Vertical);
            entry_row.set_spacing(4);
            entry_row.remove_css_class("entry-row-cell");
            entry_row.add_css_class("grid-entry-cell");
            entry_row.append(&chip);
            tag_box.set_halign(gtk::Align::Start);
            tag_box.set_valign(gtk::Align::End);
            overlay.add_overlay(&tag_box);
            git_mark.add_css_class("git-corner");
            git_mark.set_halign(gtk::Align::End);
            git_mark.set_valign(gtk::Align::Start);
            overlay.add_overlay(&git_mark);
            let nl = lbl(&["grid-name-label"]);
            nl.set_ellipsize(gtk::pango::EllipsizeMode::End);
            nl.set_wrap(true);
            nl.set_wrap_mode(gtk::pango::WrapMode::WordChar);
            nl.set_lines(3);
            // Ancho fijo en caracteres (piso = tope): el bloque de texto no
            // depende de cuánto se estire la celda ni del largo del nombre.
            nl.set_width_chars(GRID_NAME_CHARS);
            nl.set_max_width_chars(GRID_NAME_CHARS);
            nl.set_halign(gtk::Align::Center);
            nl.set_valign(gtk::Align::Start);
            nl.set_justify(gtk::Justification::Center);
            entry_row.append(&nl);
            name_label = nl;
            cut_chip = None;
            date = None;
            kind = None;
            size = None;
        }
    }

    // Tamaño de la celda ya al armarla (apply lo vuelve a poner al rellenar). Si
    // nace diminuta, GTK cree que entran muchísimas en pantalla y arma las de
    // casi todos los archivos de golpe (~1 s con ~1000 archivos) en vez de las
    // visibles.
    {
        let icon_size = shared.icon_size.get();
        chip.set_size_request(icon_size, icon_size);
        size_box.set_size_request(icon_size, icon_size);
        let pic = (icon_size - 10).max(12);
        icon.set_size_request(pic, pic);
        if shared.kind == Kind::Grid {
            entry_row.set_width_request(grid_cell_width(icon_size));
            name_label.set_label(" ");
        }
    }

    // Tooltip con datos del archivo, armado recién al pasar el mouse. Como tapa las filas de al
    // lado, solo sale si el puntero se queda quieto sobre la fila un rato.
    root.set_has_tooltip(true);
    let entered: Rc<Cell<Option<std::time::Instant>>> = Rc::default();
    {
        let motion = gtk::EventControllerMotion::new();
        let since = entered.clone();
        motion.connect_enter(move |_, _, _| since.set(Some(std::time::Instant::now())));
        let since = entered.clone();
        motion.connect_leave(move |_| since.set(None));
        root.add_controller(motion);
    }
    {
        let current = current.clone();
        let waiting: Rc<Cell<bool>> = Rc::default();
        // GTK vuelve a preguntar con cada movimiento: el recuadro se arma una sola vez por archivo.
        let built: RefCell<Option<(Rc<RowData>, gtk::Box)>> = RefCell::new(None);
        root.connect_query_tooltip(move |row, _, _, _, tip| {
            if TOOLTIPS_OFF.with(|t| t.get()) || covered_by_dialog(row.upcast_ref()) {
                return false;
            }
            let Some(d) = current.borrow().clone() else { return false };
            if let Some(left) = entered.get().and_then(|t| TOOLTIP_REST.checked_sub(t.elapsed())) {
                if !waiting.replace(true) {
                    let (row, waiting) = (row.downgrade(), waiting.clone());
                    gtk::glib::timeout_add_local_once(left, move || {
                        waiting.set(false);
                        if let Some(row) = row.upgrade() {
                            row.trigger_tooltip_query();
                        }
                    });
                }
                return false;
            }
            let mut built = built.borrow_mut();
            if !built.as_ref().is_some_and(|(of, _)| Rc::ptr_eq(of, &d)) {
                *built = Some((d.clone(), tooltip_card(&d)));
            }
            tip.set_custom(built.as_ref().map(|(_, card)| card));
            true
        });
    }

    // --- Arrastrar (esta fila, o toda la selección si esta fila es parte de
    // una multi-selección). GTK no toca la selección al apretar (recién al
    // soltar), así que acá todavía está intacta.
    let drag = gtk::DragSource::new();
    drag.set_actions(gdk::DragAction::MOVE | gdk::DragAction::COPY);
    {
        let current = current.clone();
        let item = item.clone();
        let shared = shared.clone();
        drag.connect_prepare(move |src, _, _| {
            let cur = current.borrow().clone()?;
            let paths = shared.paths_for_drag(item.position(), &cur.entry.path);
            let state = src.current_event_state();
            let ctrl = state.contains(gdk::ModifierType::CONTROL_MASK);
            // Ctrl+Mayús: soltar crea enlaces simbólicos.
            let link = ctrl && state.contains(gdk::ModifierType::SHIFT_MASK);
            let payload = if link { crate::dnd::mark_links(&paths).join("\n") } else { paths.join("\n") };
            let internal = gdk::ContentProvider::for_value(&crate::dnd::drag_value(payload, ctrl));
            let files: Vec<gio::File> = paths.iter().map(gio::File::for_path).collect();
            if files.is_empty() {
                return Some(internal);
            }
            let file_list = gdk::FileList::from_array(&files);
            let external = gdk::ContentProvider::for_value(&file_list.to_value());
            Some(gdk::ContentProvider::new_union(&[external, internal]))
        });
    }
    {
        let current = current.clone();
        let item = item.clone();
        let shared = shared.clone();
        let icon_size_ref = shared.icon_size.clone();
        let is_grid = shared.kind == Kind::Grid;
        drag.connect_drag_begin(move |src, drag| {
            let Some(cur) = current.borrow().clone() else { return };
            if is_grid {
                // Copia visual EXACTA de la celda tal cual se ve ahora, con el cartel de la acción encima.
                if let Some(widget) = src.widget() {
                    let paintable = gtk::WidgetPaintable::new(Some(&widget));
                    let (w, h) = (widget.width(), widget.height());
                    let pic = gtk::Picture::for_paintable(&paintable);
                    pic.set_size_request(w, h);
                    let overlay = gtk::Overlay::new();
                    overlay.set_child(Some(&pic));
                    let tag = action_tag(drag);
                    tag.set_halign(gtk::Align::End);
                    tag.set_valign(gtk::Align::Start);
                    overlay.add_overlay(&tag);
                    let icon_widget = gtk::DragIcon::for_drag(drag);
                    icon_widget.set_child(Some(&overlay));
                    drag.set_hotspot(w / 2, h / 2);
                }
                return;
            }
            let icon_size = icon_size_ref.get();
            let mini = gtk::Box::new(gtk::Orientation::Horizontal, 6);
            mini.add_css_class("drag-chip");
            mini.set_margin_start(4);
            mini.set_margin_end(4);
            mini.set_margin_top(4);
            mini.set_margin_bottom(4);
            let img = gtk::Image::new();
            let file = cur.entry.icon_path.clone().or_else(|| entry_row::fallback_icon_file(cur.entry.is_dir));
            match file.as_ref().and_then(|f| ICON_CACHE.with(|c| c.borrow().get(f).cloned())) {
                Some(p) => img.set_paintable(Some(&p)),
                None => match file {
                    Some(f) => img.set_from_file(Some(&f)),
                    None => img.set_icon_name(Some("text-x-generic")),
                },
            }
            img.set_pixel_size(icon_size);
            mini.append(&img);
            let l = gtk::Label::new(Some(&cur.entry.name));
            l.set_ellipsize(gtk::pango::EllipsizeMode::End);
            l.set_max_width_chars(20);
            mini.append(&l);
            let count = shared.paths_for_drag(item.position(), &cur.entry.path).len();
            if count > 1 {
                let badge = gtk::Label::new(Some(&format!("+{}", count - 1)));
                badge.add_css_class("relation-badge");
                mini.append(&badge);
            }
            mini.append(&action_tag(drag));
            let icon_widget = gtk::DragIcon::for_drag(drag);
            icon_widget.set_child(Some(&mini));
        });
    }
    root.add_controller(drag);

    // --- Soltar un archivo arrastrado ENCIMA de una carpeta la mueve (o
    // copia con Ctrl) adentro.
    let drop = gtk::DropTarget::new(glib::Type::INVALID, gdk::DragAction::MOVE | gdk::DragAction::COPY);
    drop.set_types(&[]);
    let hover_gen: Rc<Cell<u32>> = Rc::new(Cell::new(0));
    {
        let (current, on_output, hover_gen) = (current.clone(), ctx.on_output.clone(), hover_gen.clone());
        drop.connect_enter(move |target, _, _| {
            if let Some(row) = target.widget().and_then(|w| w.parent()) {
                row.add_css_class("drop-ok");
            }
            // Esperar encima de una carpeta mientras se arrastra la abre.
            if let Some(cur) = current.borrow().clone().filter(|c| c.entry.is_dir) {
                let my_gen = hover_gen.get().wrapping_add(1);
                hover_gen.set(my_gen);
                let (hover_gen, on_output, path) = (hover_gen.clone(), on_output.clone(), cur.entry.path.clone());
                glib::timeout_add_local_once(std::time::Duration::from_millis(900), move || {
                    if hover_gen.get() == my_gen {
                        on_output(RowOutput::OpenFolder(path));
                    }
                });
            }
            gdk::DragAction::MOVE
        });
    }
    {
        let hover_gen = hover_gen.clone();
        drop.connect_leave(move |target| {
            hover_gen.set(hover_gen.get().wrapping_add(1));
            if let Some(row) = target.widget().and_then(|w| w.parent()) {
                row.remove_css_class("drop-ok");
            }
        });
    }
    {
        let current = current.clone();
        let on_output = ctx.on_output.clone();
        let hover_gen = hover_gen.clone();
        drop.connect_drop(move |target, value, _, _| {
            hover_gen.set(hover_gen.get().wrapping_add(1));
            if let Some(row) = target.widget().and_then(|w| w.parent()) {
                row.remove_css_class("drop-ok");
            }
            let Some(cur) = current.borrow().clone() else { return false };
            if !cur.entry.is_dir {
                return false;
            }
            let external = crate::dnd::is_external(value);
            let Some(dragged) = crate::dnd::payload_from_value(value) else { return false };
            if crate::dnd::is_tab_payload(&dragged) {
                return false;
            }
            let (paths, _) = crate::dnd::parse(&dragged);
            let dest = cur.entry.path.clone();
            // No dejar que una carpeta se mueva adentro de sí misma.
            if paths.iter().any(|p| p == &dest) {
                return false;
            }
            // Si viene de otra app, antes pregunta mover/copiar.
            let out = on_output.clone();
            let dest_name = cur.entry.name.clone();
            crate::dnd::with_choice(target.widget(), external, dragged, &dest_name, move |dragged| out(RowOutput::Drop(dragged, dest.clone())));
            true
        });
    }
    root.add_controller(drop.clone());

    // --- Clic simple (si la preferencia está prendida): un clic SIN Ctrl/Shift abre.
    // Los clics con modificador solo seleccionan, y un arrastre cancela el clic.
    {
        let item = item.clone();
        let view = shared.view.clone();
        let current = current.clone();
        let click = gtk::GestureClick::new();
        click.set_button(1);
        click.connect_released(move |gesture, n_press, _, _| {
            if n_press != 1 || !SINGLE_CLICK.with(|c| c.get()) {
                return;
            }
            let mods = gesture.current_event_state();
            if mods.intersects(gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::SHIFT_MASK | gdk::ModifierType::ALT_MASK) {
                return;
            }
            let pos = item.position();
            // Sin archivo enlazado = fila del pie (apps instaladas): maneja sus propios clics.
            if pos == gtk::INVALID_LIST_POSITION || current.borrow().is_none() {
                return;
            }
            let _ = view.activate_action("list.activate-item", Some(&pos.to_variant()));
        });
        root.add_controller(click);
    }

    // --- Clic con la rueda: la carpeta (o el comprimido) en una pestaña nueva.
    {
        let current = current.clone();
        let out = ctx.on_output.clone();
        let click = gtk::GestureClick::new();
        click.set_button(2);
        click.connect_released(move |gesture, _, _, _| {
            let Some(cur) = current.borrow().clone() else { return };
            let path = cur.entry.path.clone();
            let target = if cur.entry.is_dir {
                Some(path)
            } else if waypoint_core::archive::is_archive_extension(&path) && waypoint_core::archive::parse_virtual_path(&path).is_none() {
                Some(waypoint_core::archive::make_virtual_root(&path))
            } else {
                None
            };
            if let Some(target) = target {
                gesture.set_state(gtk::EventSequenceState::Claimed);
                out(RowOutput::NewTab(target));
            }
        });
        root.add_controller(click);
    }

    // --- Clic derecho: menú contextual de esta fila.
    {
        let on_context = ctx.on_context.clone();
        let item = item.clone();
        let current_for_menu = current.clone();
        let click = gtk::GestureClick::new();
        click.set_button(3);
        let view_weak = shared.view.clone();
        click.connect_pressed(move |gesture, _, x, y| {
            let pos = item.position();
            // Sin archivo enlazado = fila del pie (apps instaladas): su contenido
            // maneja sus propios clics.
            if pos == gtk::INVALID_LIST_POSITION || current_for_menu.borrow().is_none() {
                return;
            }
            // Reclamar: si no, el menú de fondo de la envoltura también se
            // dispararía con este mismo clic.
            gesture.set_state(gtk::EventSequenceState::Claimed);
            let (lx, ly) = gesture
                .widget()
                .and_then(|w| w.translate_coordinates(&view_weak, x, y))
                .unwrap_or((x, y));
            on_context(pos, lx, ly);
        });
        root.add_controller(click);
    }

    item.set_child(Some(&root));
    Rc::new(RowState {
        item: item.clone(),
        root,
        entry_row,
        footer_slot,
        chip,
        chip_class: Cell::new(""),
        size_box,
        icon,
        play_badge,
        play_icon,
        inner_icon,
        count_badge,
        tag_box,
        tag_sig: RefCell::new(String::new()),
        git_mark,
        lock,
        link,
        name_label,
        cut_chip,
        date,
        kind,
        size,
        extra,
        drop,
        footer_class: Cell::new(false),
        current,
    })
}

/// Datos que los controladores de cada fila necesitan consultar en vivo.
#[derive(Clone)]
struct Shared {
    kind: Kind,
    view: gtk::Widget,
    store: gio::ListStore,
    selection: gtk::MultiSelection,
    icon_size: Rc<Cell<i32>>,
}

impl Shared {
    /// Las rutas que viajan al arrastrar la fila `pos`: todas las
    /// seleccionadas si esta fila es una de ellas, si no solo la suya.
    fn paths_for_drag(&self, pos: u32, own: &str) -> Vec<String> {
        if pos != gtk::INVALID_LIST_POSITION && self.selection.is_selected(pos) {
            let paths = selected_paths(&self.store, &self.selection);
            if paths.len() > 1 {
                return paths;
            }
        }
        vec![own.to_string()]
    }
}

fn bitset_positions(b: &gtk::Bitset) -> Vec<u32> {
    (0..b.size()).map(|i| b.nth(i as u32)).collect()
}

fn selected_paths(store: &gio::ListStore, selection: &gtk::MultiSelection) -> Vec<String> {
    let mut out = Vec::new();
    for pos in bitset_positions(&selection.selection()) {
        if let Some(item) = store.item(pos).and_then(|o| o.downcast::<RowItem>().ok()) {
            if let Some(d) = item.data() {
                out.push(d.entry.path.clone());
            }
        }
    }
    out
}

/// Marca (o desmarca) la fila contenedora como "pie" para el CSS. Se hace
/// DESPUÉS del enlazado (idle): tocar clases CSS de la fila mientras GTK está
/// actualizando el item hacía caer la app (SIGSEGV en gtk_widget_set_state_flags).
fn set_footer_class(root: &gtk::Box, on: bool) {
    let weak = root.downgrade();
    glib::idle_add_local_once(move || {
        let Some(root) = weak.upgrade() else { return };
        let Some(row) = root.parent() else { return };
        if on {
            row.add_css_class("vlist-footer");
        } else {
            row.remove_css_class("vlist-footer");
        }
    });
}

/// Hay una ventanita abierta encima de la ventana de `widget`: sin esto el recuadro del archivo
/// que quedó bajo el puntero salía por arriba de ella.
fn covered_by_dialog(widget: &gtk::Widget) -> bool {
    let Some(window) = widget.root().and_downcast::<gtk::Window>() else { return false };
    let all = gtk::Window::toplevels();
    (0..all.n_items()).filter_map(|i| all.item(i).and_downcast::<gtk::Window>()).any(|w| w.is_visible() && w.is_modal() && w.transient_for().as_ref() == Some(&window))
}

/// Recuadro que aparece al pasar el mouse por un archivo: nombre destacado, datos en dos
/// columnas (tipo, tamaño o cantidad de elementos, fechas y algún dato propio del tipo) y, aparte
/// y resaltada, la nota.
fn tooltip_card(d: &RowData) -> gtk::Box {
    let e = &d.entry;
    let card = gtk::Box::new(gtk::Orientation::Vertical, 6);
    card.add_css_class("file-tip");

    let wrapped = |text: &str, chars: i32, lines: i32| {
        let l = gtk::Label::new(Some(text));
        l.set_xalign(0.0);
        l.set_halign(gtk::Align::Start);
        // Una etiqueta que envuelve reserva alto de más dentro del recuadro (quedaba un hueco al
        // pie): solo se envuelve lo que de verdad no entra en un renglón.
        if text.chars().count() as i32 > chars {
            l.set_wrap(true);
            l.set_wrap_mode(gtk::pango::WrapMode::WordChar);
            l.set_width_chars(chars);
            l.set_max_width_chars(chars);
            l.set_lines(lines);
            l.set_ellipsize(gtk::pango::EllipsizeMode::End);
        }
        l
    };
    let name = wrapped(&e.name.replace(['\n', '\r'], " "), 44, 3);
    name.add_css_class("file-tip-name");
    card.append(&name);
    if d.subpath.is_some() {
        let path = wrapped(&e.path, 44, 3);
        path.add_css_class("dim-label");
        card.append(&path);
    }

    let meta = std::fs::symlink_metadata(&e.path).ok();
    let mut rows: Vec<(&str, String)> = vec![("Tipo", entry_row::kind_description(e))];
    if e.is_dir {
        if e.accessible {
            let n = count_items(&e.path, COUNT_HIDDEN.load(std::sync::atomic::Ordering::Relaxed)).unwrap_or(0);
            rows.push(("Contenido", if n > 5000 { "más de 5000 elementos".to_string() } else { format!("{n} elemento{}", if n == 1 { "" } else { "s" }) }));
        }
    } else {
        rows.push(("Tamaño", crate::format::human_size(e.size)));
    }
    if e.modified > 0 {
        rows.push(("Modificado", crate::format::format_modified(e.modified)));
    }
    if let Some(created) = meta.as_ref().and_then(|m| m.created().ok()).and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()) {
        rows.push(("Creado", crate::format::format_modified(created.as_millis() as i64)));
    }
    if !e.is_dir && e.mime.as_deref().is_some_and(|m| m.starts_with("image/")) {
        if let Some((_, w, h)) = gtk::gdk_pixbuf::Pixbuf::file_info(&e.path) {
            let (w, h) = waypoint_core::icon_resolve::upright_size(&e.path, w, h);
            rows.push(("Dimensiones", format!("{w} × {h} px")));
        }
    }
    if let Some(t) = &e.symlink_target {
        rows.push(("Enlace a", t.clone()));
    }
    if e.extension.as_deref() == Some("desktop") {
        if let Ok(text) = std::fs::read_to_string(&e.path) {
            for (key, label) in [("Comment=", "Descripción"), ("Version=", "Versión"), ("Categories=", "Categorías")] {
                if let Some(v) = text.lines().find_map(|l| l.strip_prefix(key)) {
                    rows.push((label, v.trim().to_string()));
                }
            }
        }
    }
    if let Some(mark) = d.git {
        rows.push(("Git", crate::gitmarks::describe(mark, e.is_dir).to_string()));
    }
    let grid = gtk::Grid::new();
    grid.set_column_spacing(12);
    grid.set_row_spacing(2);
    for (i, (label, value)) in rows.iter().enumerate() {
        let key = gtk::Label::new(Some(&crate::i18n::tr_dyn(label)));
        key.add_css_class("dim-label");
        key.set_xalign(0.0);
        key.set_yalign(0.0);
        grid.attach(&key, 0, i as i32, 1, 1);
        grid.attach(&wrapped(&crate::i18n::tr_dyn(value), 36, 2), 1, i as i32, 1, 1);
    }
    card.append(&grid);

    if let Some(note) = e.note.as_deref().filter(|n| !n.trim().is_empty()) {
        let boxed = gtk::Box::new(gtk::Orientation::Vertical, 2);
        boxed.add_css_class("note-box");
        let title = gtk::Label::new(Some(crate::i18n::tr("Nota")));
        title.add_css_class("note-title");
        title.set_halign(gtk::Align::Start);
        boxed.append(&title);
        boxed.append(&wrapped(note.trim_end(), 44, 6));
        card.append(&boxed);
    }
    card
}

/// Pinta `data` en la fila (o la prepara como pie si `data` es None y hay
/// un widget de pie).
fn apply(state: &RowState, data: Option<&Rc<RowData>>, inner: &Inner) {
    *state.current.borrow_mut() = data.cloned();
    let Some(d) = data else {
        // Fila del pie (apps instaladas).
        if !state.footer_class.replace(true) {
            set_footer_class(&state.root, true);
        }
        state.entry_row.set_visible(false);
        state.footer_slot.set_visible(true);
        state.item.set_selectable(false);
        state.item.set_activatable(false);
        state.drop.set_types(&[]);
        if let Some(footer) = inner.footer.borrow().as_ref() {
            if footer.parent().as_ref() != Some(state.footer_slot.upcast_ref::<gtk::Widget>()) {
                footer.unparent();
                state.footer_slot.append(footer);
            }
        }
        return;
    };
    if state.footer_class.replace(false) {
        set_footer_class(&state.root, false);
    }
    state.entry_row.set_visible(true);
    state.footer_slot.set_visible(false);
    state.item.set_selectable(true);
    state.item.set_activatable(true);

    let e = &d.entry;
    let icon_size = inner.icon_size.get();
    // En la vista compacta los íconos son chicos (las filas quedan bajas).
    let icon_size = if inner.kind == Kind::Grid && compact() { icon_size.min(32) } else { icon_size };
    let grid = inner.kind == Kind::Grid;

    state.entry_row.set_opacity(if d.cut {
        0.45
    } else if e.dotfile_hidden || e.app_hidden {
        0.55
    } else {
        1.0
    });
    state.drop.set_types(if e.is_dir { crate::dnd::drop_types() } else { &[] });

    // Chip de color + tamaños dependientes del zoom.
    let class = entry_row::icon_chip_class(e);
    if state.chip_class.get() != class {
        if !state.chip_class.get().is_empty() {
            state.chip.remove_css_class(state.chip_class.get());
        }
        state.chip.add_css_class(class);
        state.chip_class.set(class);
    }
    state.chip.set_size_request(icon_size, icon_size);
    state.size_box.set_size_request(icon_size, icon_size);
    let pic = (icon_size - 10).max(12);
    state.icon.set_size_request(pic, pic);
    let icon_file = e.icon_path.clone().or_else(|| fallback_icon(e.is_dir, grid));
    if let Some(own) = icon_file.as_deref().filter(|f| *f == e.path || f.contains("/thumbnails/")) {
        forget_if_changed(own, format!("{}|{}", e.modified, e.size));
    }
    set_picture_file(&state.icon, icon_file.as_deref());

    let is_video_thumb = e.mime.as_deref().is_some_and(|m| m.starts_with("video/")) && icon_file.as_deref().is_some_and(|p| p.contains("/thumbnails/"));
    state.play_badge.set_visible(is_video_thumb);
    state.play_icon.set_pixel_size(if grid { (icon_size / 3).max(12) } else { (icon_size / 2).max(10) });

    let show_inner = e.is_dir && e.inner_icon_path.is_some();
    state.inner_icon.set_visible(show_inner);
    if show_inner {
        // Chica y apoyada sobre el cuerpo de la carpeta (la mitad de abajo),
        // para que no tape casi todo el ícono.
        let half = (icon_size * 2 / 5).max(8);
        state.inner_icon.set_size_request(half, half);
        state.inner_icon.set_margin_top(icon_size / 8);
        set_picture_file(&state.inner_icon, e.inner_icon_path.as_deref());
    }
    state.count_badge.set_visible(d.secondary_count > 0);
    if d.secondary_count > 0 {
        state.count_badge.set_label(&d.secondary_count.to_string());
        let b = if grid { (icon_size / 3).max(10) } else { (icon_size * 2 / 3).max(10) };
        state.count_badge.set_size_request(b, b);
    }
    {
        let note = e.note.as_deref().filter(|n| !n.trim().is_empty());
        let sig = format!("{}|{}", e.tags.join(","), note.unwrap_or(""));
        if *state.tag_sig.borrow() != sig {
            while let Some(c) = state.tag_box.first_child() {
                state.tag_box.remove(&c);
            }
            for t in &e.tags {
                let dot = gtk::Box::new(gtk::Orientation::Horizontal, 0);
                dot.add_css_class("tag-dot");
                dot.add_css_class(&format!("tag-{t}"));
                dot.set_tooltip_text(Some(crate::i18n::tr_dyn(t).as_str()));
                state.tag_box.append(&dot);
            }
            if let Some(n) = note {
                // Marca de que el archivo tiene una nota (el texto sale al pasar el mouse).
                let mark = gtk::Image::from_icon_name("document-edit-symbolic");
                mark.set_pixel_size(12);
                mark.set_opacity(0.7);
                mark.set_tooltip_text(Some(n));
                state.tag_box.append(&mark);
            }
            state.tag_box.set_visible(!e.tags.is_empty() || note.is_some());
            *state.tag_sig.borrow_mut() = sig;
        }
    }
    for class in ["git-modified", "git-new", "git-staged", "git-conflict"] {
        state.git_mark.remove_css_class(class);
    }
    let badge = d.git.and_then(crate::gitmarks::badge);
    state.git_mark.set_visible(badge.is_some());
    if let Some((sign, class)) = badge {
        state.git_mark.set_label(sign);
        state.git_mark.add_css_class(class);
    }
    if d.git == Some(crate::gitmarks::Mark::Ignored) {
        state.name_label.add_css_class("git-ignored");
    } else {
        state.name_label.remove_css_class("git-ignored");
    }
    let locked = e.is_dir && !e.accessible;
    state.lock.set_visible(locked);
    if locked {
        state.lock.set_pixel_size((icon_size / 2).clamp(10, 32));
    }

    state.link.set_visible(e.is_symlink);
    if e.is_symlink {
        state.link.set_pixel_size((icon_size / 2).clamp(10, 32));
    }

    // Un salto de línea o tabulación dentro del nombre rompería la fila: se muestra como espacio.
    let shown_owned;
    let shown_name = {
        let n = e.name.strip_suffix(".desktop").unwrap_or(&e.name);
        if n.contains(['\n', '\r', '\t']) {
            shown_owned = n.replace(['\n', '\r', '\t'], " ");
            shown_owned.as_str()
        } else {
            n
        }
    };
    match (&d.subpath, grid) {
        (Some(sub), false) => {
            state.name_label.set_markup(&format!("{}  <span alpha='55%' size='small'>{}</span>", gtk::glib::markup_escape_text(shown_name), gtk::glib::markup_escape_text(sub)));
        }
        _ => {
            state.name_label.set_use_markup(false);
            state.name_label.set_label(shown_name);
        }
    }
    if e.is_dir {
        state.name_label.add_css_class("row-name-dir");
    } else {
        state.name_label.remove_css_class("row-name-dir");
    }
    if grid {
        // Celda de ancho fijo según el zoom.
        if compact() {
            state.entry_row.set_orientation(gtk::Orientation::Horizontal);
            state.entry_row.set_spacing(8);
            state.entry_row.set_width_request(icon_size + 8 + 190);
            state.name_label.set_wrap(false);
            state.name_label.set_lines(1);
            state.name_label.set_halign(gtk::Align::Start);
            state.name_label.set_valign(gtk::Align::Center);
            state.name_label.set_justify(gtk::Justification::Left);
            state.name_label.set_xalign(0.0);
            state.name_label.set_width_chars(22);
            state.name_label.set_max_width_chars(22);
        } else {
            state.entry_row.set_orientation(gtk::Orientation::Vertical);
            state.entry_row.set_spacing(4);
            state.entry_row.set_width_request(grid_cell_width(icon_size));
            state.name_label.set_wrap(true);
            state.name_label.set_lines(3);
            state.name_label.set_halign(gtk::Align::Center);
            state.name_label.set_valign(gtk::Align::Start);
            state.name_label.set_justify(gtk::Justification::Center);
            state.name_label.set_xalign(0.5);
            state.name_label.set_width_chars(GRID_NAME_CHARS);
            state.name_label.set_max_width_chars(GRID_NAME_CHARS);
        }
    } else {
        let (wd, wk, ws) = inner.ctx.column_widths.get();
        let (vd, vk, vs) = inner.ctx.column_visible.get();
        if let Some(c) = &state.cut_chip {
            c.set_visible(d.cut);
        }
        if let (Some(date), Some(kind), Some(size)) = (&state.date, &state.kind, &state.size) {
            date.set_label(&entry_row::format_modified(e.modified));
            kind.set_label(&entry_row::kind_label(e));
            if e.is_dir && e.accessible && vs {
                show_folder_count(size, e);
            } else {
                size.set_widget_name("");
                size.set_text(Some(&entry_row::human_size(e)));
            }
            date.set_width_request(wd);
            kind.set_width_request(wk);
            size.set_width_request(ws);
            date.set_visible(vd);
            kind.set_visible(vk);
            size.set_visible(vs);
        }
        if let Some(x) = &state.extra {
            match extra_now() {
                Some(k) => {
                    x.set_label(&waypoint_core::fs_ops::column_extra(&k, &e.path));
                    x.set_visible(true);
                }
                None => x.set_visible(false),
            }
        }
    }
}

/// Ícono genérico del tema para cuando el archivo no trae uno resuelto. La
/// grilla lo pide a 128 px (llega a ese zoom), la lista a 22.
fn fallback_icon(is_dir: bool, grid: bool) -> Option<String> {
    if !grid {
        return entry_row::fallback_icon_file(is_dir);
    }
    let display = gdk::Display::default()?;
    let theme = gtk::IconTheme::for_display(&display);
    let name = if is_dir { "folder" } else { "text-x-generic" };
    let paintable = theme.lookup_icon(name, &[], 128, 1, gtk::TextDirection::None, gtk::IconLookupFlags::empty());
    paintable.file()?.path().map(|p| p.to_string_lossy().to_string())
}

#[allow(dead_code)]
impl FileList {
    pub fn new(ctx: ListContext, icon_size: i32, kind: Kind) -> Self {
        let store = gio::ListStore::new::<RowItem>();
        // Sin ordenar nada: solo sirve para que la lista pueda dibujar encabezados por grupo
        // (ver `set_grouping`). Las posiciones son las mismas que las del almacén.
        let sort_model = gtk::SortListModel::new(Some(store.clone()), None::<gtk::Sorter>);
        let selection = gtk::MultiSelection::new(Some(sort_model.clone()));
        let factory = gtk::SignalListItemFactory::new();
        // La goma nativa arranca a los 8 px y le gana a un arrastre rápido
        // desde una fila; se usa la propia (en espacio vacío), ver main.rs.
        let view: gtk::Widget = match kind {
            Kind::List => {
                let v = gtk::ListView::new(Some(selection.clone()), Some(factory.clone()));
                v.set_single_click_activate(false);
                v.set_enable_rubberband(false);
                v.set_show_separators(false);
                v.upcast()
            }
            Kind::Grid => {
                let v = gtk::GridView::new(Some(selection.clone()), Some(factory.clone()));
                v.set_single_click_activate(false);
                v.set_enable_rubberband(false);
                v.set_min_columns(1);
                // El máximo de columnas se ajusta al ancho real (ver fit_columns): un
                // máximo grande de entrada hace que GTK arme las celdas de casi todos
                // los archivos de golpe al llenar la carpeta (~1 s con ~1000 archivos).
                v.upcast()
            }
        };

        view.add_css_class("file-view");
        let icon_size_cell = Rc::new(Cell::new(icon_size));
        let shared = Shared { kind, view: view.clone(), store: store.clone(), selection: selection.clone(), icon_size: icon_size_cell.clone() };
        let states: Rc<RefCell<HashMap<usize, Rc<RowState>>>> = Rc::new(RefCell::new(HashMap::new()));
        let inner = Rc::new(Inner {
            kind,
            view: view.clone(),
            store,
            selection,
            sort_model,
            ctx,
            icon_size: icon_size_cell,
            keys: RefCell::new(Vec::new()),
            footer: RefCell::new(None),
            pending: RefCell::new(None),
            queued_select: RefCell::new(Vec::new()),
            queued_focus: Cell::new(None),
            states: states.clone(),
            guard_until: Cell::new(None),
            guard_hooked: Cell::new(false),
        });
        let list = FileList(inner.clone());
        if let Some(adj) = view.downcast_ref::<gtk::GridView>().and_then(|v| v.hadjustment()) {
            let l = list.clone();
            adj.connect_notify_local(Some("page-size"), move |_, _| l.fit_columns());
        }
        // El ancho de la grilla cambia al maximizar o mover el divisor del panel lateral sin que el
        // ajuste horizontal avise: se compara el ancho después de cada cuadro dibujado.
        if view.is::<gtk::GridView>() {
            let l = list.clone();
            let last = Cell::new(0);
            let l2 = list.clone();
            crate::helpers::after_each_frame(&view, move |_| {
                let w = l2.avail_width();
                if w != last.get() {
                    last.set(w);
                    l.fit_columns();
                }
            });
        }

        {
            let inner = inner.clone();
            let shared = shared.clone();
            let states = states.clone();
            factory.connect_setup(move |_, obj| {
                let Some(item) = obj.downcast_ref::<gtk::ListItem>() else { return };
                let state = build_row(item, &inner.ctx, &shared);
                states.borrow_mut().insert(item.as_ptr() as usize, state);
            });
        }
        {
            let inner = inner.clone();
            let states = states.clone();
            factory.connect_bind(move |_, obj| {
                let Some(item) = obj.downcast_ref::<gtk::ListItem>() else { return };
                let Some(state) = states.borrow().get(&(item.as_ptr() as usize)).cloned() else { return };
                let data = item.item().and_downcast::<RowItem>().and_then(|r| r.data());
                apply(&state, data.as_ref(), &inner);
            });
        }
        {
            let states = states.clone();
            factory.connect_unbind(move |_, obj| {
                let Some(item) = obj.downcast_ref::<gtk::ListItem>() else { return };
                if let Some(state) = states.borrow().get(&(item.as_ptr() as usize)) {
                    *state.current.borrow_mut() = None;
                }
            });
        }
        {
            let states = states.clone();
            factory.connect_teardown(move |_, obj| {
                let Some(item) = obj.downcast_ref::<gtk::ListItem>() else { return };
                states.borrow_mut().remove(&(item.as_ptr() as usize));
            });
        }
        list
    }

    pub fn widget(&self) -> &gtk::Widget {
        &self.0.view
    }

    /// Abrir con un solo clic (como el valor por defecto de KDE) o con doble clic.
    /// Ctrl/Shift+clic siguen seleccionando en los dos modos.
    pub fn set_single_click(&self, on: bool) {
        SINGLE_CLICK.with(|c| c.set(on));
    }

    /// El ListView (solo si se creó con Kind::List).
    pub fn list_view(&self) -> gtk::ListView {
        self.0.view.clone().downcast().expect("FileList no es una lista")
    }

    /// El GridView (solo si se creó con Kind::Grid).
    pub fn grid_view(&self) -> gtk::GridView {
        self.0.view.clone().downcast().expect("FileList no es una grilla")
    }

    /// Posiciones de las celdas MOSTRADAS cuyo rectángulo toca el área dada
    /// (coordenadas de la vista) — para la goma elástica de la grilla.
    pub fn indices_in_rect(&self, x: f64, y: f64, w: f64, h: f64) -> Vec<i32> {
        let n = self.len();
        let rect = gtk::graphene::Rect::new(x as f32, y as f32, w as f32, h as f32);
        let mut out = Vec::new();
        for (pos, s) in self.realized_positions() {
            if pos >= n {
                continue;
            }
            let Some(parent) = s.root.parent() else { continue };
            if parent.height() <= 0 {
                continue;
            }
            if parent.compute_bounds(&self.0.view).is_some_and(|b| rect.intersection(&b).is_some()) {
                out.push(pos as i32);
            }
        }
        out
    }

    /// Ajuste de scroll vertical de la vista.
    pub fn vadjustment(&self) -> Option<gtk::Adjustment> {
        if let Some(v) = self.0.view.downcast_ref::<gtk::ListView>() {
            v.vadjustment()
        } else {
            self.0.view.downcast_ref::<gtk::GridView>().and_then(|v| v.vadjustment())
        }
    }

    /// Geometría de las filas/celdas armadas ahora: (posición, izquierda, arriba, ancho, alto)
    /// en coordenadas de la vista.
    fn realized_geometry(&self) -> Vec<(u32, f64, f64, f64, f64)> {
        let n = self.len();
        let mut out = Vec::new();
        for (pos, s) in self.realized_positions() {
            if pos >= n {
                continue;
            }
            let Some(parent) = s.root.parent() else { continue };
            if parent.height() <= 0 {
                continue;
            }
            if let Some((l, t)) = parent.translate_coordinates(&self.0.view, 0.0, 0.0) {
                out.push((pos, l, t, parent.width() as f64, parent.height() as f64));
            }
        }
        out.sort_by_key(|r| r.0);
        out
    }

    /// Disposición del contenido completo (también lo que está fuera de pantalla), deducida
    /// de las celdas armadas: (columnas, ancho de celda, paso vertical, Y del borde superior del
    /// contenido en coordenadas de contenido, o sea sumando el scroll).
    fn content_layout(&self) -> Option<(u32, f64, f64, f64)> {
        let geo = self.realized_geometry();
        let first = *geo.first()?;
        let last = *geo.last()?;
        let scroll = self.vadjustment().map(|a| a.value()).unwrap_or(0.0);
        let is_grid = self.0.view.is::<gtk::GridView>();
        let cell_w = first.3.max(1.0);
        let cols = if is_grid { ((self.0.view.width() as f64 / cell_w).round() as u32).max(1) } else { 1 };
        let (r1, r2) = (first.0 / cols, last.0 / cols);
        let pitch = if r2 > r1 { (last.2 - first.2) / (r2 - r1) as f64 } else { first.4 };
        let origin = first.2 + scroll - r1 as f64 * pitch;
        Some((cols, cell_w, pitch.max(1.0), origin))
    }

    /// Posición de la fila (lista) cuya franja contiene la coordenada Y de CONTENIDO (vista + scroll),
    /// aunque esa fila no esté armada. Se queda en los extremos fuera de rango.
    pub fn index_at_content_y(&self, yc: f64) -> Option<usize> {
        let n = self.len();
        if n == 0 {
            return None;
        }
        let (_, _, pitch, origin) = self.content_layout()?;
        let i = ((yc - origin) / pitch).floor();
        Some(i.clamp(0.0, (n - 1) as f64) as usize)
    }

    /// Lo que se VE de una celda de la grilla (ícono + nombre) respecto de la celda entera:
    /// (margen izquierdo, arriba, derecho, abajo), tomando el nombre más ancho de las celdas
    /// armadas. La goma elástica solo selecciona lo que toca este recuadro, no el aire de la celda.
    fn grid_content_insets(&self) -> Option<(f64, f64, f64, f64)> {
        let mut acc: Option<(f64, f64, f64, f64)> = None;
        for (_, s) in self.realized_positions() {
            let Some(parent) = s.root.parent() else { continue };
            if parent.height() <= 0 {
                continue;
            }
            let (pw, ph) = (parent.width() as f64, parent.height() as f64);
            let (Some(ib), Some(lb)) = (s.icon.compute_bounds(&parent), s.name_label.compute_bounds(&parent)) else { continue };
            let (tw, th) = s.name_label.layout().pixel_size();
            let (tw, th) = (tw as f64, th as f64);
            let tx0 = lb.x() as f64 + (lb.width() as f64 - tw) / 2.0;
            let x0 = (ib.x() as f64).min(tx0);
            let x1 = ((ib.x() + ib.width()) as f64).max(tx0 + tw);
            let y0 = ib.y() as f64;
            let y1 = (lb.y() as f64 + th).max((ib.y() + ib.height()) as f64);
            let cur = (x0.max(0.0), y0.max(0.0), (pw - x1).max(0.0), (ph - y1).max(0.0));
            acc = Some(match acc {
                None => cur,
                Some(a) => (a.0.min(cur.0), a.1.min(cur.1), a.2.min(cur.2), a.3.min(cur.3)),
            });
        }
        acc
    }

    /// Posiciones de las celdas (grilla) que toca el área X en coordenadas de la vista, Y en
    /// coordenadas de CONTENIDO (de `yc0` a `yc1`), incluidas las que no están armadas.
    pub fn indices_in_content_rect(&self, x0: f64, x1: f64, yc0: f64, yc1: f64) -> Vec<i32> {
        let n = self.len();
        let Some((cols, cell_w, pitch, origin)) = self.content_layout() else { return Vec::new() };
        let (ya, yb) = (yc0.min(yc1), yc0.max(yc1));
        let first_row = (((ya - origin) / pitch).floor().max(0.0)) as u32;
        let last_row_f = ((yb - origin) / pitch).floor();
        if last_row_f < 0.0 {
            return Vec::new();
        }
        let last_row = last_row_f as u32;
        let (xa, xb) = (x0.min(x1), x0.max(x1));
        let first_col = ((xa / cell_w).floor().max(0.0) as u32).min(cols - 1);
        let last_col = ((xb / cell_w).floor().max(0.0) as u32).min(cols - 1);
        let insets = self.grid_content_insets();
        let mut out = Vec::new();
        for r in first_row..=last_row {
            for c in first_col..=last_col {
                let i = r * cols + c;
                if i >= n {
                    continue;
                }
                if let Some((il, it, ir, ib)) = insets {
                    // Recuadro visible de la celda (ícono + nombre), no la celda entera.
                    let cx0 = c as f64 * cell_w + il;
                    let cx1 = (c + 1) as f64 * cell_w - ir;
                    let cy0 = origin + r as f64 * pitch + it;
                    let cy1 = origin + (r + 1) as f64 * pitch - ib;
                    if xb < cx0 || xa > cx1 || yb < cy0 || ya > cy1 {
                        continue;
                    }
                }
                out.push(i as i32);
            }
        }
        out
    }

    /// Cantidad de archivos (sin contar el pie).
    pub fn len(&self) -> u32 {
        let n = self.0.store.n_items();
        if self.0.footer.borrow().is_some() { n.saturating_sub(1) } else { n }
    }

    // ---------------------------------------------------------- selección

    pub fn connect_selection_changed(&self, f: impl Fn() + 'static) {
        let f = Rc::new(f);
        let removed_rows = f.clone();
        self.0.selection.connect_selection_changed(move |_, _, _| f());
        // Quitar filas (cambiar de carpeta, borrar) también deja menos cosas seleccionadas, y GTK
        // no lo avisa por la señal de arriba: los botones de la barra quedaban encendidos.
        self.0.selection.connect_items_changed(move |_, _, removed, _| {
            if removed > 0 {
                removed_rows();
            }
        });
    }

    pub fn is_selected(&self, i: i32) -> bool {
        i >= 0 && (i as u32) < self.len() && self.0.selection.is_selected(i as u32)
    }

    pub fn selected_indices(&self) -> Vec<usize> {
        let n = self.len();
        bitset_positions(&self.0.selection.selection()).into_iter().filter(|&p| p < n).map(|p| p as usize).collect()
    }

    pub fn unselect_all(&self) {
        self.0.queued_select.borrow_mut().clear();
        self.0.selection.unselect_all();
    }

    pub fn select_all(&self) {
        let n = self.len();
        if n > 0 {
            self.0.selection.select_range(0, n, false);
        }
    }

    /// Suma esta fila a la selección actual.
    pub fn select_index(&self, i: i32) {
        if self.0.pending.borrow().is_some() {
            if i >= 0 {
                self.0.queued_select.borrow_mut().push(i as u32);
            }
        } else if i >= 0 && (i as u32) < self.len() {
            self.0.selection.select_item(i as u32, false);
        }
    }

    pub fn unselect_index(&self, i: i32) {
        if i >= 0 && (i as u32) < self.len() {
            self.0.selection.unselect_item(i as u32);
        }
    }

    /// Deja seleccionadas SOLO estas filas.
    pub fn select_only(&self, indices: &[i32]) {
        self.0.selection.unselect_all();
        for &i in indices {
            self.select_index(i);
        }
    }

    /// Deja seleccionado el rango lo..=hi (reemplaza la selección).
    pub fn select_range(&self, lo: i32, hi: i32) {
        let n = self.len() as i32;
        if n == 0 {
            return;
        }
        let lo = lo.clamp(0, n - 1);
        let hi = hi.clamp(lo, n - 1);
        self.0.selection.select_range(lo as u32, (hi - lo + 1) as u32, true);
    }

    pub fn invert_selection(&self) {
        let n = self.len();
        for i in 0..n {
            if self.0.selection.is_selected(i) {
                self.0.selection.unselect_item(i);
            } else {
                self.0.selection.select_item(i, false);
            }
        }
    }

    fn scroll(&self, pos: u32, flags: gtk::ListScrollFlags) {
        if let Some(v) = self.0.view.downcast_ref::<gtk::ListView>() {
            v.scroll_to(pos, flags, None);
        } else if let Some(v) = self.0.view.downcast_ref::<gtk::GridView>() {
            v.scroll_to(pos, flags, None);
        }
    }

    /// Trae la fila a la vista y le pasa el foco (reemplaza a
    /// `row.grab_focus()` de la lista vieja, que hacía scroll como efecto).
    pub fn focus_index(&self, i: i32) {
        if self.0.pending.borrow().is_some() {
            if i >= 0 {
                self.0.queued_focus.set(Some(i as u32));
            }
        } else if i >= 0 && (i as u32) < self.len() {
            self.scroll(i as u32, gtk::ListScrollFlags::FOCUS);
            // scroll_to deja la fila pegada al borde; se centra cuando ya está colocada.
            self.center_when_laid_out(i as u32);
        }
    }

    /// Centra la fila `pos` después de que GTK haya colocado las filas nuevas: en un cuadro
    /// todavía sin colocar la fila figura arriba del todo y la lista saltaba a otro lado.
    fn center_when_laid_out(&self, pos: u32) {
        let list = self.clone();
        let frames = Cell::new(0);
        self.0.view.add_tick_callback(move |_, _| {
            frames.set(frames.get() + 1);
            // El aviso llega ANTES de colocar lo de este cuadro: en el segundo ya está el anterior.
            if frames.get() < 3 {
                return glib::ControlFlow::Continue;
            }
            list.center_on(pos);
            glib::ControlFlow::Break
        });
    }

    /// Centra verticalmente la fila `pos` si ya está armada (si no, no hace nada).
    fn center_on(&self, pos: u32) {
        let adj = if let Some(v) = self.0.view.downcast_ref::<gtk::ListView>() {
            v.vadjustment()
        } else {
            self.0.view.downcast_ref::<gtk::GridView>().and_then(|v| v.vadjustment())
        };
        let Some(adj) = adj else { return };
        let Some((_, s)) = self.realized_positions().into_iter().find(|(p, _)| *p == pos) else { return };
        let Some(parent) = s.root.parent() else { return };
        let Some((_, top)) = parent.translate_coordinates(&self.0.view, 0.0, 0.0) else { return };
        let h = parent.height() as f64;
        let target = (self.0.view.height() as f64 - h) / 2.0;
        let max = (adj.upper() - adj.page_size()).max(0.0);
        adj.set_value((adj.value() + top - target).clamp(0.0, max));
    }

    /// Pasa el foco del teclado a la fila sin seleccionarla ni centrarla.
    pub fn keep_focus_at(&self, i: i32) {
        if i >= 0 && (i as u32) < self.len() {
            self.scroll(i as u32, gtk::ListScrollFlags::FOCUS);
        }
    }

    /// Solo trae la fila a la vista (sin tocar el foco).
    pub fn scroll_to_index(&self, i: i32) {
        if i >= 0 && (i as u32) < self.len() {
            self.scroll(i as u32, gtk::ListScrollFlags::NONE);
        }
    }

    // ------------------------------------------------------------ filas vivas

    fn realized(&self) -> Vec<Rc<RowState>> {
        self.0.states.borrow().values().cloned().collect()
    }

    /// Filas que se están MOSTRANDO ahora: (posición, estado). GtkListView deja
    /// una reserva de filas recicladas que conservan su último archivo y su
    /// última posición pero NO están mapeadas (no se dibujan): se descartan.
    fn realized_positions(&self) -> Vec<(u32, Rc<RowState>)> {
        self.realized()
            .into_iter()
            .filter(|s| s.item.position() != gtk::INVALID_LIST_POSITION && s.item.item().is_some() && s.root.parent().is_some_and(|p| p.is_mapped()))
            .map(|s| (s.item.position(), s))
            .collect()
    }

    /// Etiqueta del nombre de la fila `i`, si está armada ahora mismo.
    pub fn name_label_at(&self, i: i32) -> Option<gtk::Widget> {
        if i < 0 {
            return None;
        }
        self.realized_positions().into_iter().find(|(p, _)| *p == i as u32).map(|(_, s)| s.name_label.clone().upcast())
    }

    /// Dónde apuntar el menú abierto con el teclado: debajo del nombre, en coordenadas de la
    /// vista. None si esa fila no está en pantalla.
    pub fn item_anchor(&self, i: i32) -> Option<(f64, f64)> {
        let label = self.name_label_at(i)?;
        label.translate_coordinates(&self.0.view, label.width() as f64 / 2.0, label.height() as f64)
    }

    /// Recorre las filas armadas con una columna de datos (0 = fecha,
    /// 1 = tipo, 2 = tamaño) para ajustar su ancho/visibilidad en vivo.
    pub fn for_each_column_label(&self, col: usize, mut f: impl FnMut(&gtk::Widget)) {
        for s in self.realized() {
            let l: Option<&gtk::Widget> = match col {
                0 => s.date.as_ref().map(|l| l.upcast_ref()),
                1 => s.kind.as_ref().map(|l| l.upcast_ref()),
                _ => s.size.as_ref().map(|l| l.upcast_ref()),
            };
            if let Some(l) = l {
                f(l);
            }
        }
    }

    /// Índice de la fila más cercana a una coordenada Y de la lista (sin
    /// devolver None más allá de los bordes: se queda con la primera/última
    /// fila armada, para la goma elástica).
    pub fn index_near_y(&self, y: f64) -> Option<usize> {
        let n = self.len();
        let mut rows: Vec<(u32, f64, f64)> = Vec::new();
        for (pos, s) in self.realized_positions() {
            if pos >= n {
                continue;
            }
            let Some(parent) = s.root.parent() else { continue };
            // Las filas reciclables sin asignar (alto 0) no cuentan.
            if parent.height() <= 0 {
                continue;
            }
            if let Some((_, top)) = parent.translate_coordinates(&self.0.view, 0.0, 0.0) {
                rows.push((pos, top, parent.height() as f64));
            }
        }
        if rows.is_empty() {
            return None;
        }
        rows.sort_by_key(|r| r.0);
        for (pos, top, h) in &rows {
            // 2 px de tolerancia: el margen CSS de 1 px entre filas.
            if y >= top - 2.0 && y <= top + h + 2.0 {
                return Some(*pos as usize);
            }
        }
        if y < rows[0].1 { Some(rows[0].0 as usize) } else { Some(rows[rows.len() - 1].0 as usize) }
    }

    // --------------------------------------------------------------- datos

    /// Cambia el tamaño de los íconos y repinta las filas armadas.
    /// Máximo de columnas de la grilla según el ancho actual: lo justo para que
    /// quepan (más un par de sobra), nunca el tope de 64 fijo.
    /// Ancho que de verdad hay para la grilla: el de la ventana con scroll que la contiene (no el de la
    /// grilla, que con un mínimo grande se ensancha sola y dejaba archivos fuera de la ventana al achicarla).
    fn avail_width(&self) -> i32 {
        let Some(v) = self.0.view.downcast_ref::<gtk::GridView>() else { return 0 };
        let Some(sw) = v.ancestor(gtk::ScrolledWindow::static_type()).and_downcast::<gtk::ScrolledWindow>() else { return v.width() };
        let bar = if sw.vscrollbar().is_visible() { sw.vscrollbar().width() } else { 0 };
        sw.width() - v.margin_start() - v.margin_end() - bar
    }

    fn fit_columns(&self) {
        let Some(v) = self.0.view.downcast_ref::<gtk::GridView>() else { return };
        let w = self.avail_width();
        if w <= 0 {
            return;
        }
        // Cada celda ocupa siempre lo mismo (ícono + aire); al agrandar la ventana lo que crece es la
        // cantidad de columnas, no el ancho de cada una. GTK ya arma tantas columnas como entran según el
        // ancho pedido por la celda; el máximo solo evita que arme celdas de más. NO se toca el mínimo de
        // columnas: un mínimo mayor al que cabe ensancha la grilla y deja archivos fuera de la ventana.
        let cell = grid_cell_width(self.0.icon_size.get()) + 4;
        let cols = (w / cell).clamp(1, 64) as u32;
        if v.max_columns() != cols {
            v.set_max_columns(cols);
        }

    }

    pub fn set_icon_size(&self, size: i32) {
        self.0.icon_size.set(size);
        self.fit_columns();
        self.rebind_visible();
    }

    /// Vuelve a pintar todas las filas armadas (sin tocar la selección ni el scroll).
    pub fn rebind_visible(&self) {
        for (_, s) in self.realized_positions() {
            if let Some(item) = s.item.item().and_downcast::<RowItem>() {
                apply(&s, item.data().as_ref(), &self.0);
            }
        }
    }

    fn rebind_positions(&self, positions: &[usize]) {
        let set: std::collections::HashSet<u32> = positions.iter().map(|&p| p as u32).collect();
        for (pos, s) in self.realized_positions() {
            if set.contains(&pos) {
                if let Some(item) = s.item.item().and_downcast::<RowItem>() {
                    apply(&s, item.data().as_ref(), &self.0);
                }
            }
        }
    }

    pub fn clear(&self) {
        self.0.pending.borrow_mut().take();
        self.0.keys.borrow_mut().clear();
        self.0.store.remove_all();
        // remove_all también se llevó el pie.
        if self.0.footer.borrow().is_some() {
            self.0.store.append(&RowItem::footer());
        }
    }

    /// Pone la lista al día con `rows` tocando lo mínimo: filas iguales no se
    /// tocan (se conserva scroll y selección); si cambió el medio, se
    /// reemplaza solo ese tramo; si cambiaron solo detalles de las mismas
    /// rutas (llegó una miniatura, "cortar"...) se repintan en el lugar.
    /// Agrupar por tipo/fecha/tamaño: en la lista se dibuja un encabezado por grupo (la grilla de
    /// GTK no tiene encabezados; ahí solo se ordena por grupo, ver `AppModel::sort_groups`).
    pub fn set_grouping(&self, by: crate::grouping::GroupBy) {
        use crate::grouping::{self, GroupBy};
        grouping::set(by);
        let Some(list_view) = self.0.view.downcast_ref::<gtk::ListView>() else { return };
        if by == GroupBy::None {
            list_view.set_header_factory(None::<&gtk::ListItemFactory>);
            self.0.sort_model.set_section_sorter(None::<&gtk::Sorter>);
            return;
        }
        let sorter = gtk::CustomSorter::new(|a, b| {
            let by = grouping::current();
            let rank = |o: &glib::Object| -> u8 { o.downcast_ref::<RowItem>().and_then(|r| r.data()).map(|d| grouping::rank(&d.entry, by)).unwrap_or(255) };
            rank(a).cmp(&rank(b)).into()
        });
        self.0.sort_model.set_section_sorter(Some(&sorter));
        let headers = gtk::SignalListItemFactory::new();
        fn refresh_header(h: &gtk::ListHeader) {
            let Some(l) = h.child().and_downcast::<gtk::Label>() else { return };
            let by = grouping::current();
            let text = h.item().and_downcast::<RowItem>().and_then(|r| r.data()).map(|d| grouping::label(by, grouping::rank(&d.entry, by))).unwrap_or_default();
            l.set_label(&text);
            l.set_visible(!text.is_empty());
        }
        headers.connect_setup(|_, obj| {
            let Some(h) = obj.downcast_ref::<gtk::ListHeader>() else { return };
            let l = gtk::Label::new(None);
            l.set_xalign(0.0);
            l.add_css_class("group-header");
            h.set_child(Some(&l));
            h.connect_item_notify(refresh_header);
        });
        headers.connect_bind(|_, obj| {
            if let Some(h) = obj.downcast_ref::<gtk::ListHeader>() {
                refresh_header(h);
            }
        });
        list_view.set_header_factory(Some(&headers));
        sorter.changed(gtk::SorterChange::Different);
        self.guard_first_header();
        if let Some(adj) = self.vadjustment() {
            adj.set_value(adj.lower());
        }
    }

    pub fn sync(&self, rows: Vec<RowData>, icon_size: i32) {
        // Una vista que todavía no tiene ancho (recién creada, ventana arrancando,
        // vista que recién se muestra) arma las celdas de TODAS las filas en vez de
        // las visibles: ~1 s de congelamiento con ~1000 archivos. Se espera al
        // primer cuadro con tamaño real y se aplica entonces.
        if self.0.view.width() == 0 {
            let waiting = self.0.pending.borrow_mut().replace((rows, icon_size)).is_some();
            if !waiting {
                let list = self.clone();
                self.0.view.add_tick_callback(move |w, _| {
                    if list.0.pending.borrow().is_none() {
                        return glib::ControlFlow::Break;
                    }
                    if w.width() == 0 {
                        return glib::ControlFlow::Continue;
                    }
                    let pending = list.0.pending.borrow_mut().take();
                    if let Some((rows, icon_size)) = pending {
                        list.sync_now(rows, icon_size);
                        list.apply_queued();
                    }
                    glib::ControlFlow::Break
                });
            }
            return;
        }
        self.0.pending.borrow_mut().take();
        self.sync_now(rows, icon_size);
        self.apply_queued();
    }

    fn apply_queued(&self) {
        let selected = std::mem::take(&mut *self.0.queued_select.borrow_mut());
        for i in selected {
            self.select_index(i as i32);
        }
        if let Some(i) = self.0.queued_focus.take() {
            self.focus_index(i as i32);
        }
    }

    /// GTK ancla la lista en la primera FILA y deja el encabezado del primer grupo justo arriba,
    /// fuera de la vista (queda "desplazada" 30 px al abrir la carpeta). Durante unos segundos
    /// después de cargar una carpeta se vuelve al tope si quedó apenas desplazada.
    fn guard_first_header(&self) {
        if self.0.kind != Kind::List || crate::grouping::current() == crate::grouping::GroupBy::None {
            return;
        }
        self.0.guard_until.set(Some(std::time::Instant::now() + std::time::Duration::from_secs(6)));
        if self.0.guard_hooked.get() {
            return;
        }
        let Some(adj) = self.vadjustment() else { return };
        self.0.guard_hooked.set(true);
        let inner = Rc::downgrade(&self.0);
        adj.connect_value_notify(move |a| {
            let Some(inner) = inner.upgrade() else { return };
            let active = inner.guard_until.get().is_some_and(|t| std::time::Instant::now() < t);
            if active && a.value() > 0.0 && a.value() <= 60.0 && crate::grouping::current() != crate::grouping::GroupBy::None {
                a.set_value(a.lower());
            }
        });
    }

    fn sync_now(&self, rows: Vec<RowData>, icon_size: i32) {
        self.0.icon_size.set(icon_size);
        self.fit_columns();
        let new_keys: Vec<String> = rows.iter().map(|r| r.key(icon_size)).collect();
        let old_keys = self.0.keys.borrow().clone();
        if old_keys.is_empty() && !new_keys.is_empty() {
            self.guard_first_header();
        }
        // Mismas rutas en el mismo orden: solo repintar lo que cambió.
        if new_keys.len() == old_keys.len() && new_keys.iter().zip(&old_keys).all(|(a, b)| path_of_key(a) == path_of_key(b)) {
            let mut changed = Vec::new();
            for (i, row) in rows.into_iter().enumerate() {
                if new_keys[i] != old_keys[i] {
                    if let Some(item) = self.0.store.item(i as u32).and_downcast::<RowItem>() {
                        item.set_data(row);
                    }
                    changed.push(i);
                }
            }
            *self.0.keys.borrow_mut() = new_keys;
            self.rebind_positions(&changed);
            return;
        }

        // Prefijo y sufijo en común: solo se reemplaza el tramo del medio.
        let max_common = old_keys.len().min(new_keys.len());
        let mut prefix = 0;
        while prefix < max_common && old_keys[prefix] == new_keys[prefix] {
            prefix += 1;
        }
        let mut suffix = 0;
        while suffix < max_common - prefix && old_keys[old_keys.len() - 1 - suffix] == new_keys[new_keys.len() - 1 - suffix] {
            suffix += 1;
        }
        let removed = old_keys.len() - prefix - suffix;
        let new_mid: Vec<RowItem> = rows.into_iter().skip(prefix).take(new_keys.len() - prefix - suffix).map(RowItem::new).collect();
        let t_sp = std::time::Instant::now();
        self.0.store.splice(prefix as u32, removed as u32, &new_mid);
        if std::env::var_os("WAYPOINT_DEBUG_TIMING").is_some() {
            let v = &self.0.view;
            eprintln!("[timing] vlist.sync: splice de {} filas (quita {}) {:?}; vista {}x{} celdas armadas={}", new_mid.len(), removed, t_sp.elapsed(), v.width(), v.height(), self.0.states.borrow().len());
        }
        *self.0.keys.borrow_mut() = new_keys;
    }

    /// Pie de la lista (la sección de apps instaladas). None lo quita.
    pub fn set_footer(&self, widget: Option<gtk::Widget>) {
        let had = self.0.footer.borrow().is_some();
        let has = widget.is_some();
        *self.0.footer.borrow_mut() = widget;
        match (had, has) {
            (false, true) => self.0.store.append(&RowItem::footer()),
            (true, false) => {
                let n = self.0.store.n_items();
                if n > 0 {
                    self.0.store.remove(n - 1);
                }
            }
            _ => {}
        }
    }

    pub fn has_footer(&self) -> bool {
        self.0.footer.borrow().is_some()
    }
}
