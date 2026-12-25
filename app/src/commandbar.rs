// Barra de comandos (segunda fila bajo la barra de dirección): "+ Nuevo",
// cortar/copiar/pegar/renombrar/enviar/eliminar/extraer, Ordenar, Ver y un "…"
// con el resto de opciones y ajustes de la app. Se arma a mano (no en el
// view!) porque sus interruptores tienen que sincronizarse con el modelo
// después de cada actualización (ver `sync`) sin disparar sus propios
// handlers (bandera `syncing`).

use crate::{AppMsg, AppModel, SortField};
use gtk::prelude::*;
use relm4::{ComponentSender, RelmWidgetExt};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// Lo que la barra necesita saber del modelo para mostrarse bien.
/// (código, nombre) de lo que puede mostrar la columna extra de la lista.
pub const EXTRA_COLUMNS: [(&str, &str); 6] = [("", "Ninguna"), ("created", "Creado"), ("permissions", "Permisos"), ("owner", "Propietario"), ("path", "Ruta"), ("dimensions", "Dimensiones")];

#[derive(Default, Clone, PartialEq)]
pub struct BarState {
    pub sel_count: usize,
    pub sel_extractable: bool,
    /// Todo lo seleccionado ya viene comprimido: no se ofrece comprimirlo otra vez.
    pub sel_precompressed: bool,
    pub sel_single_dir: bool,
    pub loading: bool,
    /// Se pueden crear cosas en lo que se está viendo / pegar ahí / cambiar lo que ya está.
    pub can_create: bool,
    pub can_paste: bool,
    pub can_change: bool,
    pub show_hidden: bool,
    pub simple_mode: bool,
    pub installed_apps: bool,
    pub search_recursive: bool,
    pub search_content: bool,
    pub search_global: bool,
    pub search_case: bool,
    pub search_regex: bool,
    pub cols: (bool, bool, bool),
    pub sort_field: Option<SortField>,
    pub sort_ascending: bool,
    pub grid: bool,
    pub compact: bool,
    pub extra_col: String,
    pub group_by: String,
    pub icon_size: i32,
    pub split: bool,
    pub info: bool,
    pub tree: bool,
    pub hidden_items: Vec<String>,
}

/// Elementos de la barra que se pueden esconder desde Preferencias > Apariencia.
pub const ITEMS: &[(&str, &str)] = &[
    ("new", "Nuevo"),
    ("cut", "Cortar"),
    ("copy", "Copiar"),
    ("paste", "Pegar"),
    ("rename", "Renombrar"),
    ("send", "Enviar"),
    ("delete", "Eliminar"),
    ("extract", "Extraer"),
    ("sort", "Ordenar"),
    ("view", "Ver"),
];

/// Qué botones que dependen de la selección están encendidos.
#[derive(Default, Clone, Copy, PartialEq)]
struct SelButtons {
    copy: bool,
    change: bool,
    extract: bool,
}

pub struct CommandBar {
    /// Lo que va en la ventana: la barra envuelta para que pueda achicarse.
    pub host: gtk::ScrolledWindow,
    sel_wanted: Cell<SelButtons>,
    sel_shown: Rc<Cell<SelButtons>>,
    sel_generation: Rc<Cell<u64>>,
    new_btn: gtk::MenuButton,
    paste: gtk::Button,
    send_compress: gtk::Button,
    syncing: Rc<Cell<bool>>,
    widgets: Vec<(&'static str, gtk::Widget)>,
    cut: gtk::Button,
    copy: gtk::Button,
    rename: gtk::Button,
    send: gtk::MenuButton,
    delete: gtk::Button,
    extract: gtk::Button,
    hidden: gtk::Switch,
    simple: gtk::Switch,
    installed: gtk::Switch,
    recursive: gtk::Switch,
    content: gtk::Switch,
    global: gtk::Switch,
    compact_sw: gtk::Switch,
    extra_dd: gtk::DropDown,
    group_dd: gtk::DropDown,
    case_sw: gtk::Switch,
    regex_sw: gtk::Switch,
    cols: [gtk::Switch; 3],
    split: gtk::Switch,
    info: gtk::Switch,
    tree: gtk::Switch,
    sort_radios: Vec<(SortField, gtk::CheckButton)>,
    asc: gtk::CheckButton,
    desc: gtk::CheckButton,
    view_radios: Vec<(i32, gtk::CheckButton)>,
    last: RefCell<Option<BarState>>,
}

/// Icono de menu con repuesto: varios de estos nombres son de Breeze y otros temas no los traen.
fn menu_icon(name: &str) -> gtk::Image {
    let fallback = match name {
        "view-calendar-symbolic" => "x-office-calendar-symbolic",
        "view-visible-symbolic" => "view-reveal-symbolic",
        "view-preview-symbolic" => "view-reveal-symbolic",
        "view-list-details-symbolic" | "view-list-tree-symbolic" => "view-list-symbolic",
        "view-split-left-right-symbolic" => "view-dual-symbolic",
        "view-group-symbolic" => "view-grid-symbolic",
        "code-context-symbolic" => "text-x-generic-symbolic",
        "format-text-uppercase-symbolic" => "insert-text-symbolic",
        "computer-symbolic" => "drive-harddisk-symbolic",
        "view-filter-symbolic" => "system-search-symbolic",
        _ => "",
    };
    if fallback.is_empty() {
        return gtk::Image::from_icon_name(name);
    }
    gtk::Image::from_gicon(&gtk::gio::ThemedIcon::from_names(&[name, fallback]))
}

fn menu_item(label: &str, icon: &str) -> gtk::Button {
    let content = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    content.append(&menu_icon(icon));
    let lbl = gtk::Label::new(Some(label));
    lbl.set_halign(gtk::Align::Start);
    content.append(&lbl);
    let b = gtk::Button::new();
    b.set_child(Some(&content));
    b.add_css_class("flat");
    b
}

/// Fila del menú que despliega un panel nuevo a su derecha (un botón con flechita y su propio popover).
/// Devuelve la caja donde van las opciones del panel.
fn flyout(into: &gtk::Box, title: &str, icon: &str) -> gtk::Box {
    let content = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    content.append(&menu_icon(icon));
    let lbl = gtk::Label::new(Some(title));
    lbl.set_halign(gtk::Align::Start);
    lbl.set_hexpand(true);
    content.append(&lbl);
    content.append(&gtk::Image::from_icon_name("pan-end-symbolic"));
    let mb = gtk::Button::new();
    mb.set_child(Some(&content));
    mb.add_css_class("flat");
    let page = popover_box();
    page.set_width_request(250);
    let heading = gtk::Label::new(Some(title));
    heading.set_halign(gtk::Align::Start);
    heading.add_css_class("heading");
    heading.set_margin_start(8);
    heading.set_margin_top(4);
    heading.set_margin_bottom(2);
    page.append(&heading);
    let pop = gtk::Popover::new();
    pop.set_child(Some(&page));
    pop.set_position(gtk::PositionType::Right);
    pop.set_parent(&mb);
    {
        let pop = pop.clone();
        mb.connect_clicked(move |b| {
            b.add_css_class("submenu-open");
            pop.popup();
        });
    }
    {
        let mb = mb.downgrade();
        pop.connect_closed(move |_| {
            if let Some(mb) = mb.upgrade() {
                mb.remove_css_class("submenu-open");
            }
        });
    }
    mb.connect_destroy({
        let pop = pop.clone();
        move |_| pop.unparent()
    });
    into.append(&mb);
    page
}

fn popover_box() -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 2);
    b.set_margin_all(4);
    b
}

/// Botón de menú que hace algo y cierra el popover.
fn action(pop: &gtk::Popover, into: &gtk::Box, sender: &ComponentSender<AppModel>, label: &str, icon: &str, msg: impl Fn() -> AppMsg + 'static) -> gtk::Button {
    let b = menu_item(label, icon);
    let (s, p) = (sender.clone(), pop.clone());
    b.connect_clicked(move |_| {
        p.popdown();
        s.input(msg());
    });
    into.append(&b);
    b
}

/// Fila "texto ........ interruptor" (en vez de una casilla cuadrada): se activa tocando
/// cualquier parte de la fila.
fn check(into: &gtk::Box, syncing: &Rc<Cell<bool>>, sender: &ComponentSender<AppModel>, label: &str, icon: &str, msg: impl Fn() -> AppMsg + 'static) -> gtk::Switch {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    row.add_css_class("menu-switch-row");
    row.append(&menu_icon(icon));
    let lbl = gtk::Label::new(Some(&crate::i18n::tr_dyn(label)));
    lbl.set_halign(gtk::Align::Start);
    lbl.set_hexpand(true);
    lbl.set_xalign(0.0);
    row.append(&lbl);
    let sw = gtk::Switch::new();
    sw.set_valign(gtk::Align::Center);
    sw.set_focus_on_click(false);
    sw.set_margin_start(8);
    row.append(&sw);
    let (s, sy) = (sender.clone(), syncing.clone());
    sw.connect_active_notify(move |_| {
        if !sy.get() {
            s.input(msg());
        }
    });
    let click = gtk::GestureClick::new();
    {
        let sw = sw.clone();
        click.connect_released(move |g, _, x, y| {
            // El propio interruptor ya reacciona a su clic.
            let on_switch = sw.compute_bounds(&sw.parent().unwrap()).is_some_and(|b| b.contains_point(&gtk::graphene::Point::new(x as f32, y as f32)));
            if !on_switch {
                sw.set_active(!sw.is_active());
            }
            g.set_state(gtk::EventSequenceState::Claimed);
        });
    }
    row.add_controller(click);
    into.append(&row);
    sw
}

fn radio(into: &gtk::Box, group: Option<&gtk::CheckButton>, syncing: &Rc<Cell<bool>>, sender: &ComponentSender<AppModel>, label: &str, icon: &str, msg: impl Fn() -> AppMsg + 'static) -> gtk::CheckButton {
    let c = gtk::CheckButton::new();
    let content = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    content.append(&menu_icon(icon));
    content.append(&gtk::Label::new(Some(&crate::i18n::tr_dyn(label))));
    content.set_margin_start(4);
    c.set_child(Some(&content));
    c.add_css_class("menu-radio");
    if let Some(g) = group {
        c.set_group(Some(g));
    }
    let (s, sy) = (sender.clone(), syncing.clone());
    c.connect_toggled(move |btn| {
        if btn.is_active() && !sy.get() {
            s.input(msg());
        }
    });
    into.append(&c);
    c
}

/// Cierra el menú al elegir una opción (solo cuando la elige el usuario, no al sincronizar).
fn close_on_pick(r: &gtk::CheckButton, pop: &gtk::Popover, syncing: &Rc<Cell<bool>>) {
    let (pop, sy) = (pop.clone(), syncing.clone());
    r.connect_toggled(move |btn| {
        if btn.is_active() && !sy.get() {
            pop.popdown();
        }
    });
}

fn icon_button(icon: &str, tip: &str, msg: impl Fn() -> AppMsg + 'static, sender: &ComponentSender<AppModel>) -> gtk::Button {
    let b = gtk::Button::from_icon_name(icon);
    b.set_tooltip_text(Some(tip));
    b.add_css_class("flat");
    b.add_css_class("cmd-btn");
    let s = sender.clone();
    b.connect_clicked(move |_| s.input(msg()));
    b
}

fn labeled_menu_button(icon: &str, label: &str, tip: &str) -> gtk::MenuButton {
    let content = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    content.append(&gtk::Image::from_icon_name(icon));
    content.append(&gtk::Label::new(Some(label)));
    content.append(&gtk::Image::from_icon_name("pan-down-symbolic"));
    let mb = gtk::MenuButton::new();
    mb.set_child(Some(&content));
    mb.set_tooltip_text(Some(tip));
    mb.add_css_class("flat");
    mb.add_css_class("cmd-btn");
    crate::helpers::quiet_while_open(&mb);
    mb
}

/// Lo prescindible de un botón de menú armado con `labeled_menu_button` (ícono, texto, flecha):
/// el texto y la flecha.
fn menu_button_extras(mb: &gtk::MenuButton) -> Vec<gtk::Widget> {
    let text = mb.child().and_then(|c| c.first_child()).and_then(|icon| icon.next_sibling());
    let arrow = text.as_ref().and_then(|t| t.next_sibling());
    text.into_iter().chain(arrow).collect()
}

/// La barra no le exige su ancho a la ventana: cuando no entra, Extraer, Ordenar y Ver quedan
/// solo con el ícono (el globito dice qué son) y vuelven a mostrar el texto al haber lugar.
/// `texts`: lo que se esconde cuando falta ancho.
fn shrinkable_bar(bar: &gtk::Box, texts: Vec<gtk::Widget>) -> gtk::ScrolledWindow {
    let scroll = gtk::ScrolledWindow::new();
    scroll.set_policy(gtk::PolicyType::Automatic, gtk::PolicyType::Never);
    scroll.set_hexpand(true);
    scroll.add_css_class("command-scroll");
    scroll.set_child(Some(bar));
    // Piso: lo que ocupa la barra ya sin textos, para que el menú de tres puntos nunca quede fuera.
    scroll.set_min_content_width(crate::uiscale::px(620));
    // Ancho que pide la barra con todos los textos: se anota en el momento de quitarlos.
    let (full, compact) = (Cell::new(0.0), Cell::new(false));
    scroll.hadjustment().connect_changed(move |adj| {
        let (upper, page) = (adj.upper(), adj.page_size());
        if page <= 0.0 {
            return;
        }
        let want = if compact.get() { page < full.get() } else { upper > page + 1.0 };
        if want == compact.get() {
            return;
        }
        if want {
            full.set(upper);
        }
        compact.set(want);
        let texts = texts.clone();
        gtk::glib::idle_add_local_once(move || texts.iter().for_each(|t| t.set_visible(!want)));
    });
    scroll
}

impl CommandBar {
    pub fn new(sender: &ComponentSender<AppModel>) -> Self {
        let syncing = Rc::new(Cell::new(false));
        let root = gtk::Box::new(gtk::Orientation::Horizontal, 2);
        let mut widgets: Vec<(&'static str, gtk::Widget)> = Vec::new();

        // ---- + Nuevo
        let new_btn = labeled_menu_button("list-add-symbolic", crate::i18n::tr("Nuevo"), crate::i18n::tr("Crear carpeta o archivo"));
        new_btn.add_css_class("cmd-primary");
        let pop = gtk::Popover::new();
        let b = popover_box();
        {
            let pop_close = pop.clone();
            crate::helpers::new_items_menu(&b, sender, Rc::new(move || crate::helpers::popdown_tree(&pop_close)));
        }
        // Alineado al borde izquierdo del botón: centrado se salía de la ventana por la izquierda
        // y se cortaban los íconos del menú.
        pop.set_halign(gtk::Align::Start);
        pop.set_child(Some(&b));
        new_btn.set_popover(Some(&pop));
        root.append(&new_btn);
        widgets.push(("new", new_btn.clone().upcast()));
        let sep1 = gtk::Separator::new(gtk::Orientation::Vertical);
        sep1.add_css_class("cmd-sep");
        root.append(&sep1);

        // ---- portapapeles / archivo
        let cut = icon_button("edit-cut-symbolic", "", || AppMsg::CutSelected, sender);
        let copy = icon_button("edit-copy-symbolic", "", || AppMsg::CopySelected, sender);
        let paste = icon_button("edit-paste-symbolic", "", || AppMsg::Paste, sender);
        let rename = icon_button("document-edit-symbolic", "", || AppMsg::RenameSelected, sender);
        for (button, label, id) in [(&cut, "Cortar", "cut"), (&copy, "Copiar", "copy"), (&paste, "Pegar", "paste"), (&rename, "Renombrar", "rename")] {
            crate::shortcuts::tooltip(button, label, id);
        }
        for (id, w) in [("cut", &cut), ("copy", &copy), ("paste", &paste), ("rename", &rename)] {
            root.append(w);
            widgets.push((id, w.clone().upcast()));
        }

        let send = gtk::MenuButton::new();

        crate::helpers::quiet_while_open(&send);
        send.set_icon_name("mail-send-symbolic");
        send.set_tooltip_text(Some(crate::i18n::tr("Enviar")));
        send.add_css_class("flat");
        send.add_css_class("cmd-btn");
        let pop = gtk::Popover::new();
        let b = popover_box();
        let send_compress = action(&pop, &b, sender, crate::i18n::tr("Comprimir en ZIP"), "package-x-generic-symbolic", || AppMsg::CompressSelected);
        b.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        action(&pop, &b, sender, crate::i18n::tr("Por correo"), "mail-send-symbolic", || AppMsg::ShareSelected(0));
        action(&pop, &b, sender, crate::i18n::tr("Por Bluetooth"), "bluetooth-symbolic", || AppMsg::ShareSelected(1));
        action(&pop, &b, sender, crate::i18n::tr("Con KDE Connect"), "phone-symbolic", || AppMsg::ShareSelected(2));
        pop.set_child(Some(&b));
        send.set_popover(Some(&pop));
        root.append(&send);
        widgets.push(("send", send.clone().upcast()));

        let delete = icon_button("user-trash-symbolic", "", || AppMsg::DeleteSelected, sender);
        crate::shortcuts::tooltip(&delete, "Eliminar", "delete");
        root.append(&delete);
        widgets.push(("delete", delete.clone().upcast()));

        let extract = gtk::Button::new();
        let ec = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        ec.append(&gtk::Image::from_icon_name("archive-extract-symbolic"));
        let extract_text = gtk::Label::new(Some(crate::i18n::tr("Extraer")));
        ec.append(&extract_text);
        extract.set_child(Some(&ec));
        extract.set_tooltip_text(Some(crate::i18n::tr("Extraer el archivo comprimido seleccionado")));
        extract.add_css_class("flat");
        extract.add_css_class("cmd-btn");
        {
            let s = sender.clone();
            extract.connect_clicked(move |_| s.input(AppMsg::ExtractSelected));
        }
        root.append(&extract);
        widgets.push(("extract", extract.clone().upcast()));

        let sep2 = gtk::Separator::new(gtk::Orientation::Vertical);
        sep2.add_css_class("cmd-sep");
        root.append(&sep2);

        // ---- Ordenar
        let sort_btn = labeled_menu_button("view-sort-ascending-symbolic", crate::i18n::tr("Ordenar"), crate::i18n::tr("Ordenar los archivos"));
        let pop = gtk::Popover::new();
        let b = popover_box();
        let mut sort_radios = Vec::new();
        let mut first: Option<gtk::CheckButton> = None;
        for (field, label, icon) in [
            (SortField::Name, "Nombre", "insert-text-symbolic"),
            (SortField::Modified, "Fecha de modificación", "view-calendar-symbolic"),
            (SortField::Kind, "Tipo", "folder-documents-symbolic"),
            (SortField::Size, "Tamaño", "drive-harddisk-symbolic"),
        ] {
            let r = radio(&b, first.as_ref(), &syncing, sender, label, icon, move || AppMsg::SetSort(field));
            if first.is_none() {
                first = Some(r.clone());
            }
            sort_radios.push((field, r));
        }
        b.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        let asc = radio(&b, None, &syncing, sender, "Ascendente", "view-sort-ascending-symbolic", || AppMsg::SetSortAscending(true));
        let desc = radio(&b, Some(&asc), &syncing, sender, "Descendente", "view-sort-descending-symbolic", || AppMsg::SetSortAscending(false));
        for (_, r) in &sort_radios {
            close_on_pick(r, &pop, &syncing);
        }
        close_on_pick(&asc, &pop, &syncing);
        close_on_pick(&desc, &pop, &syncing);
        b.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        {
            let head = gtk::Box::new(gtk::Orientation::Horizontal, 8);
            head.set_margin_top(4);
            head.set_margin_bottom(2);
            head.append(&menu_icon("view-group-symbolic"));
            head.append(&gtk::Label::new(Some(crate::i18n::tr("Agrupar por"))));
            b.append(&head);
        }
        let group_labels: Vec<String> = crate::grouping::OPTIONS.iter().map(|(_, n)| crate::i18n::tr_dyn(n)).collect();
        let group_refs: Vec<&str> = group_labels.iter().map(|s| s.as_str()).collect();
        let group_dd = gtk::DropDown::new(Some(gtk::StringList::new(&group_refs)), gtk::Expression::NONE);
        group_dd.set_tooltip_text(Some(crate::i18n::tr("Los encabezados de cada grupo se ven en la vista de lista")));
        {
            let (s, sy) = (sender.clone(), syncing.clone());
            group_dd.connect_selected_notify(move |d| {
                if !sy.get() {
                    if let Some((code, _)) = crate::grouping::OPTIONS.get(d.selected() as usize) {
                        s.input(AppMsg::SetGroupBy(code.to_string()));
                    }
                }
            });
        }
        b.append(&group_dd);
        pop.set_child(Some(&b));
        sort_btn.set_popover(Some(&pop));
        root.append(&sort_btn);
        widgets.push(("sort", sort_btn.clone().upcast()));

        // ---- Ver
        let view_btn = labeled_menu_button("view-grid-symbolic", crate::i18n::tr("Ver"), crate::i18n::tr("Cómo se ven los archivos"));
        let pop = gtk::Popover::new();
        let b = popover_box();
        let mut view_radios = Vec::new();
        let mut first: Option<gtk::CheckButton> = None;
        for (size, label, icon) in [
            (20, "Lista (detalles)", "view-list-symbolic"),
            (48, "Íconos pequeños", "zoom-out-symbolic"),
            (64, "Íconos medianos", "view-list-icons-symbolic"),
            (96, "Íconos grandes", "zoom-in-symbolic"),
            (128, "Íconos extra grandes", "view-fullscreen-symbolic"),
        ] {
            let r = radio(&b, first.as_ref(), &syncing, sender, label, icon, move || AppMsg::SetIconSize(size));
            if first.is_none() {
                first = Some(r.clone());
            }
            view_radios.push((size, r));
        }
        for (_, r) in &view_radios {
            close_on_pick(r, &pop, &syncing);
        }
        b.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        let hidden = check(&b, &syncing, sender, "Mostrar ocultos", "view-visible-symbolic", || AppMsg::ToggleHidden);
        let compact_sw = check(&b, &syncing, sender, "Compacta (nombre al lado)", "view-list-details-symbolic", || AppMsg::ToggleCompact);
        compact_sw.set_tooltip_text(Some(crate::i18n::tr("En las vistas de íconos, pone el nombre al lado del ícono y entran más archivos")));

        let p_panels = flyout(&b, crate::i18n::tr("Paneles"), "view-split-left-right-symbolic");
        let split = check(&p_panels, &syncing, sender, "Pantalla dividida", "view-split-left-right-symbolic", || AppMsg::ToggleSplitView);
        let tree = check(&p_panels, &syncing, sender, "Panel de carpetas", "view-list-tree-symbolic", || AppMsg::ToggleTreePanel);
        let info = check(&p_panels, &syncing, sender, "Panel de información", "dialog-information-symbolic", || AppMsg::ToggleInfoPanel);

        let p_cols = flyout(&b, crate::i18n::tr("Columnas (vista de lista)"), "view-list-details-symbolic");
        let c0 = check(&p_cols, &syncing, sender, "Modificado", "view-calendar-symbolic", || AppMsg::ToggleColModified);
        let c1 = check(&p_cols, &syncing, sender, "Tipo", "folder-documents-symbolic", || AppMsg::ToggleColKind);
        let c2 = check(&p_cols, &syncing, sender, "Tamaño", "drive-harddisk-symbolic", || AppMsg::ToggleColSize);
        {
            let l = gtk::Label::new(Some(crate::i18n::tr("Columna extra")));
            l.set_halign(gtk::Align::Start);
            l.add_css_class("dim-label");
            l.add_css_class("caption");
            l.set_margin_top(4);
            p_cols.append(&l);
        }
        let labels: Vec<String> = EXTRA_COLUMNS.iter().map(|(_, n)| crate::i18n::tr_dyn(n)).collect();
        let label_refs: Vec<&str> = labels.iter().map(|s| s.as_str()).collect();
        let extra_dd = gtk::DropDown::new(Some(gtk::StringList::new(&label_refs)), gtk::Expression::NONE);
        {
            let (s, sy) = (sender.clone(), syncing.clone());
            extra_dd.connect_selected_notify(move |d| {
                if !sy.get() {
                    if let Some((code, _)) = EXTRA_COLUMNS.get(d.selected() as usize) {
                        s.input(AppMsg::SetExtraColumn(code.to_string()));
                    }
                }
            });
        }
        p_cols.append(&extra_dd);

        let p_apps = flyout(&b, crate::i18n::tr("Descargas y aplicaciones"), "folder-download-symbolic");
        let simple = check(&p_apps, &syncing, sender, "Vista simple", "view-filter-symbolic", || AppMsg::ToggleSimpleMode);
        simple.set_tooltip_text(Some(crate::i18n::tr("Esconde ruido en Descargas")));
        let installed = check(&p_apps, &syncing, sender, "Apps y juegos instalados", "applications-games-symbolic", || AppMsg::ToggleInstalledApps);
        installed.set_tooltip_text(Some(crate::i18n::tr("Muestra las apps y juegos instalados debajo de Descargas")));
        pop.set_child(Some(&b));
        view_btn.set_popover(Some(&pop));
        root.append(&view_btn);
        widgets.push(("view", view_btn.clone().upcast()));

        // ---- "…" (pegado a Ver, separado con una raya)
        let sep3 = gtk::Separator::new(gtk::Orientation::Vertical);
        sep3.add_css_class("cmd-sep");
        root.append(&sep3);
        let more = gtk::MenuButton::new();
        crate::helpers::quiet_while_open(&more);
        more.set_icon_name("view-more-symbolic");
        more.set_tooltip_text(Some(crate::i18n::tr("Más opciones y ajustes")));
        more.add_css_class("flat");
        more.add_css_class("cmd-btn");
        let pop = gtk::Popover::new();
        // Solo lo que no es de la vista ni está ya en el clic derecho: así entra sin desplazamiento.
        let b = popover_box();
        b.set_width_request(230);

        let p_search = flyout(&b, crate::i18n::tr("Opciones de búsqueda"), "system-search-symbolic");
        let recursive = check(&p_search, &syncing, sender, "En subcarpetas", "folder-symbolic", || AppMsg::ToggleSearchRecursive);
        let content = check(&p_search, &syncing, sender, "También en el contenido", "text-x-generic-symbolic", || AppMsg::ToggleSearchContent);
        let case_sw = check(&p_search, &syncing, sender, "Distinguir mayúsculas y acentos", "format-text-uppercase-symbolic", || AppMsg::ToggleSearchCase);
        let regex_sw = check(&p_search, &syncing, sender, "Expresión regular", "code-context-symbolic", || AppMsg::ToggleSearchRegex);
        regex_sw.set_tooltip_text(Some(crate::i18n::tr("El texto de búsqueda es una expresión regular aplicada al nombre (apaga la búsqueda en contenido)")));
        let global = check(&p_search, &syncing, sender, "En todo el equipo", "computer-symbolic", || AppMsg::ToggleSearchGlobal);
        global.set_tooltip_text(Some(crate::i18n::tr("Busca por nombre en todo el equipo con el índice de plocate (instantáneo, pero no ve lo creado hace poco)")));
        if let Some(row) = global.parent() {
            row.set_visible(waypoint_core::fs_ops::plocate_available());
        }

        let p_tools = flyout(&b, crate::i18n::tr("Herramientas"), "applications-utilities-symbolic");
        action(&pop, &p_tools, sender, crate::i18n::tr("Vista previa"), "view-preview-symbolic", || AppMsg::TogglePreview);
        action(&pop, &p_tools, sender, crate::i18n::tr("Seleccionar por patrón…"), "edit-select-all-symbolic", || AppMsg::SelectByPatternPrompt);
        action(&pop, &p_tools, sender, crate::i18n::tr("Invertir selección"), "object-select-symbolic", || AppMsg::InvertSelection);
        p_tools.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        action(&pop, &p_tools, sender, crate::i18n::tr("Analizar espacio en disco…"), "drive-harddisk-symbolic", || AppMsg::OpenDiskUsage);
        action(&pop, &p_tools, sender, crate::i18n::tr("Archivos duplicados…"), "edit-copy-symbolic", || AppMsg::OpenDuplicates);
        action(&pop, &p_tools, sender, crate::i18n::tr("Reglas de agrupamiento…"), "view-list-symbolic", || AppMsg::OpenRulesManager);
        action(&pop, &p_tools, sender, crate::i18n::tr("Temas de íconos…"), "applications-graphics-symbolic", || AppMsg::OpenIconThemes);

        b.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        action(&pop, &b, sender, crate::i18n::tr("Paleta de comandos…"), "system-run-symbolic", || AppMsg::OpenPalette);
        action(&pop, &b, sender, crate::i18n::tr("Atajos de teclado…"), "input-keyboard-symbolic", || AppMsg::OpenShortcuts);
        action(&pop, &b, sender, crate::i18n::tr("Preferencias…"), "preferences-system-symbolic", || AppMsg::OpenPreferencesWindow);
        action(&pop, &b, sender, crate::i18n::tr("Bienvenida"), "emblem-favorite-symbolic", || AppMsg::OpenWelcome);
        action(&pop, &b, sender, crate::i18n::tr("Novedades"), "system-software-update-symbolic", || AppMsg::OpenNews);
        action(&pop, &b, sender, crate::i18n::tr("Acerca de Waypoint Explorer"), "help-about-symbolic", || AppMsg::OpenAbout);
        pop.set_child(Some(&b));
        more.set_popover(Some(&pop));
        root.append(&more);

        root.add_css_class("command-bar");
        // Arrancan apagados: sin selección no hay nada que cortar, copiar ni eliminar.
        for w in [cut.upcast_ref::<gtk::Widget>(), copy.upcast_ref(), rename.upcast_ref(), send.upcast_ref(), delete.upcast_ref(), extract.upcast_ref()] {
            w.set_sensitive(false);
        }
        let mut texts: Vec<gtk::Widget> = vec![extract_text.upcast()];
        texts.extend([&sort_btn, &view_btn].into_iter().flat_map(menu_button_extras));
        let host = shrinkable_bar(&root, texts);

        CommandBar {
            host,
            sel_wanted: Cell::default(),
            sel_shown: Rc::default(),
            sel_generation: Rc::default(),
            new_btn,
            paste,
            send_compress,
            syncing,
            widgets,
            cut,
            copy,
            rename,
            send,
            delete,
            extract,
            hidden,
            simple,
            installed,
            recursive,
            content,
            global,
            compact_sw,
            extra_dd,
            group_dd,
            case_sw,
            regex_sw,
            cols: [c0, c1, c2],
            split,
            info,
            tree,
            sort_radios,
            asc,
            desc,
            view_radios,
            last: RefCell::new(None),
        }
    }

    /// Deja la barra según el estado del modelo. No hace nada si no cambió.
    pub fn sync(&self, st: BarState) {
        if self.last.borrow().as_ref() == Some(&st) {
            return;
        }
        self.syncing.set(true);
        self.sync_selection(&st);
        self.new_btn.set_sensitive(st.can_create);
        self.paste.set_sensitive(st.can_paste);
        self.send_compress.set_visible(!st.sel_precompressed && st.can_create);
        self.hidden.set_active(st.show_hidden);
        self.simple.set_active(st.simple_mode);
        self.installed.set_active(st.installed_apps);
        self.recursive.set_active(st.search_recursive);
        self.global.set_active(st.search_global);
        self.compact_sw.set_active(st.compact);
        self.group_dd.set_selected(crate::grouping::OPTIONS.iter().position(|(c, _)| *c == st.group_by || (st.group_by.is_empty() && *c == "none")).unwrap_or(0) as u32);
        self.extra_dd.set_selected(EXTRA_COLUMNS.iter().position(|(c, _)| *c == st.extra_col).unwrap_or(0) as u32);
        self.case_sw.set_active(st.search_case);
        self.regex_sw.set_active(st.search_regex);
        self.content.set_active(st.search_content);
        self.cols[0].set_active(st.cols.0);
        self.cols[1].set_active(st.cols.1);
        self.cols[2].set_active(st.cols.2);
        self.split.set_active(st.split);
        self.info.set_active(st.info);
        self.tree.set_active(st.tree);
        for (field, r) in &self.sort_radios {
            r.set_active(Some(*field) == st.sort_field);
        }
        self.asc.set_active(st.sort_ascending);
        self.desc.set_active(!st.sort_ascending);
        // La opción de "Ver" más cercana al tamaño actual (lista = la primera).
        let current = if !st.grid { 20 } else { [48, 64, 96, 128].into_iter().min_by_key(|s| (s - st.icon_size).abs()).unwrap_or(48) };
        for (size, r) in &self.view_radios {
            r.set_active(*size == current);
        }
        for (id, w) in &self.widgets {
            w.set_visible(!st.hidden_items.iter().any(|h| h == id));
        }
        self.syncing.set(false);
        *self.last.borrow_mut() = Some(st);
    }

    /// Los botones que dependen de la selección esperan a que se asiente antes de cambiar: al
    /// entrar a una carpeta o volver atrás la selección cambia varias veces en milisegundos
    /// (y el primer clic de un doble clic selecciona la carpeta), y los botones parpadeaban.
    fn sync_selection(&self, st: &BarState) {
        let any = st.sel_count > 0;
        let wanted = SelButtons { copy: any, change: any && st.can_change, extract: st.sel_extractable && st.can_change };
        if self.sel_wanted.replace(wanted) == wanted {
            return; // la espera en curso (o lo ya aplicado) sigue valiendo
        }
        let generation = self.sel_generation.get() + 1;
        self.sel_generation.set(generation);
        let shown = self.sel_shown.get();
        if wanted == shown {
            return;
        }
        let wait = if st.loading {
            400
        } else if wanted.copy && !shown.copy && st.sel_single_dir {
            350 // seguramente es el primer clic de un doble clic
        } else {
            60
        };
        let (current, applied) = (self.sel_generation.clone(), self.sel_shown.clone());
        let buttons = [self.copy.clone().upcast::<gtk::Widget>()];
        let change = [self.cut.clone().upcast::<gtk::Widget>(), self.rename.clone().upcast(), self.delete.clone().upcast()];
        let (send, extract) = (self.send.clone(), self.extract.clone());
        gtk::glib::timeout_add_local_once(std::time::Duration::from_millis(wait), move || {
            if current.get() != generation {
                return; // ya cambió otra vez
            }
            for w in &buttons {
                w.set_sensitive(wanted.copy);
            }
            send.set_sensitive(wanted.copy);
            for w in &change {
                w.set_sensitive(wanted.change);
            }
            extract.set_sensitive(wanted.extract);
            applied.set(wanted);
        });
    }
}

/// Lo general de la app (atajos, preferencias, acerca de), para las vistas sin barra de comandos.
pub(crate) fn general_menu(sender: &ComponentSender<AppModel>) -> gtk::Popover {
    let pop = gtk::Popover::new();
    // Su botón está contra el borde derecho: el menú se alinea hacia adentro.
    pop.set_halign(gtk::Align::End);
    let b = gtk::Box::new(gtk::Orientation::Vertical, 2);
    b.set_margin_all(4);
    b.add_css_class("context-menu");
    action(&pop, &b, sender, crate::i18n::tr("Atajos de teclado…"), "input-keyboard-symbolic", || AppMsg::OpenShortcuts);
    action(&pop, &b, sender, crate::i18n::tr("Preferencias…"), "preferences-system-symbolic", || AppMsg::OpenPreferencesWindow);
    action(&pop, &b, sender, crate::i18n::tr("Bienvenida"), "emblem-favorite-symbolic", || AppMsg::OpenWelcome);
    action(&pop, &b, sender, crate::i18n::tr("Novedades"), "system-software-update-symbolic", || AppMsg::OpenNews);
    action(&pop, &b, sender, crate::i18n::tr("Acerca de Waypoint Explorer"), "help-about-symbolic", || AppMsg::OpenAbout);
    pop.set_child(Some(&b));
    pop
}
