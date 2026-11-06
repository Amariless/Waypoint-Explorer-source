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
#[derive(Default, Clone, PartialEq)]
pub struct BarState {
    pub sel_count: usize,
    pub sel_extractable: bool,
    pub show_hidden: bool,
    pub simple_mode: bool,
    pub installed_apps: bool,
    pub search_recursive: bool,
    pub search_content: bool,
    pub cols: (bool, bool, bool),
    pub sort_field: Option<SortField>,
    pub sort_ascending: bool,
    pub grid: bool,
    pub icon_size: i32,
    pub split: bool,
    pub hidden_items: Vec<String>,
}

/// Elementos que se pueden esconder desde "Personalizar barra".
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

pub struct CommandBar {
    pub root: gtk::Box,
    syncing: Rc<Cell<bool>>,
    widgets: Vec<(&'static str, gtk::Widget)>,
    cut: gtk::Button,
    copy: gtk::Button,
    rename: gtk::Button,
    send: gtk::MenuButton,
    delete: gtk::Button,
    extract: gtk::Button,
    hidden: gtk::CheckButton,
    simple: gtk::CheckButton,
    installed: gtk::CheckButton,
    recursive: gtk::CheckButton,
    content: gtk::CheckButton,
    cols: [gtk::CheckButton; 3],
    split: gtk::CheckButton,
    sort_radios: Vec<(SortField, gtk::CheckButton)>,
    asc: gtk::CheckButton,
    desc: gtk::CheckButton,
    view_radios: Vec<(i32, gtk::CheckButton)>,
    customize: Vec<(String, gtk::CheckButton)>,
    last: RefCell<Option<BarState>>,
}

fn menu_item(label: &str, icon: &str) -> gtk::Button {
    let content = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    content.append(&gtk::Image::from_icon_name(icon));
    let lbl = gtk::Label::new(Some(label));
    lbl.set_halign(gtk::Align::Start);
    content.append(&lbl);
    let b = gtk::Button::new();
    b.set_child(Some(&content));
    b.add_css_class("flat");
    b
}

/// Fila de la página principal que abre un submenú (con una flechita a la derecha).
fn submenu_row(stack: &gtk::Stack, title: &str, icon: &str, page: &'static str) -> gtk::Button {
    let content = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    content.append(&gtk::Image::from_icon_name(icon));
    let lbl = gtk::Label::new(Some(title));
    lbl.set_halign(gtk::Align::Start);
    lbl.set_hexpand(true);
    content.append(&lbl);
    content.append(&gtk::Image::from_icon_name("pan-end-symbolic"));
    let b = gtk::Button::new();
    b.set_child(Some(&content));
    b.add_css_class("flat");
    let stack = stack.clone();
    b.connect_clicked(move |_| stack.set_visible_child_name(page));
    b
}

/// Página de un submenú: arranca con un botón "‹ Título" que vuelve a la principal.
fn submenu_page(stack: &gtk::Stack, title: &str) -> gtk::Box {
    let page = popover_box();
    page.set_width_request(250);
    let back = gtk::Button::new();
    let content = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    content.append(&gtk::Image::from_icon_name("pan-start-symbolic"));
    let lbl = gtk::Label::new(Some(title));
    lbl.add_css_class("heading");
    content.append(&lbl);
    back.set_child(Some(&content));
    back.add_css_class("flat");
    let stack = stack.clone();
    back.connect_clicked(move |_| stack.set_visible_child_name("main"));
    page.append(&back);
    page.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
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

fn check(into: &gtk::Box, syncing: &Rc<Cell<bool>>, sender: &ComponentSender<AppModel>, label: &str, msg: impl Fn() -> AppMsg + 'static) -> gtk::CheckButton {
    let c = gtk::CheckButton::with_label(label);
    let (s, sy) = (sender.clone(), syncing.clone());
    c.connect_toggled(move |_| {
        if !sy.get() {
            s.input(msg());
        }
    });
    into.append(&c);
    c
}

fn radio(into: &gtk::Box, group: Option<&gtk::CheckButton>, syncing: &Rc<Cell<bool>>, sender: &ComponentSender<AppModel>, label: &str, msg: impl Fn() -> AppMsg + 'static) -> gtk::CheckButton {
    let c = gtk::CheckButton::with_label(label);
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
    mb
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
        action(&pop, &b, sender, crate::i18n::tr("Carpeta"), "folder-new-symbolic", || AppMsg::NewFolder);
        b.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        action(&pop, &b, sender, crate::i18n::tr("Documento de texto"), "text-x-generic-symbolic", || AppMsg::NewFile);
        action(&pop, &b, sender, crate::i18n::tr("Markdown"), "text-x-generic-symbolic", || AppMsg::NewFileWithName("Documento nuevo.md"));
        action(&pop, &b, sender, crate::i18n::tr("Página HTML"), "text-html-symbolic", || AppMsg::NewFileWithName("Página nueva.html"));
        action(&pop, &b, sender, crate::i18n::tr("Datos JSON"), "text-x-generic-symbolic", || AppMsg::NewFileWithName("Datos nuevos.json"));
        action(&pop, &b, sender, crate::i18n::tr("Script de shell"), "utilities-terminal-symbolic", || AppMsg::NewFileWithName("Script nuevo.sh"));
        action(&pop, &b, sender, crate::i18n::tr("Script de Python"), "utilities-terminal-symbolic", || AppMsg::NewFileWithName("Script nuevo.py"));
        pop.set_child(Some(&b));
        new_btn.set_popover(Some(&pop));
        root.append(&new_btn);
        widgets.push(("new", new_btn.clone().upcast()));
        let sep1 = gtk::Separator::new(gtk::Orientation::Vertical);
        sep1.add_css_class("cmd-sep");
        root.append(&sep1);

        // ---- portapapeles / archivo
        let cut = icon_button("edit-cut-symbolic", "Cortar  Ctrl+X", || AppMsg::CutSelected, sender);
        let copy = icon_button("edit-copy-symbolic", "Copiar  Ctrl+C", || AppMsg::CopySelected, sender);
        let paste = icon_button("edit-paste-symbolic", "Pegar  Ctrl+V", || AppMsg::Paste, sender);
        let rename = icon_button("document-edit-symbolic", "Renombrar  F2", || AppMsg::RenameSelected, sender);
        for (id, w) in [("cut", &cut), ("copy", &copy), ("paste", &paste), ("rename", &rename)] {
            root.append(w);
            widgets.push((id, w.clone().upcast()));
        }

        let send = gtk::MenuButton::new();
        send.set_icon_name("mail-send-symbolic");
        send.set_tooltip_text(Some(crate::i18n::tr("Enviar")));
        send.add_css_class("flat");
        send.add_css_class("cmd-btn");
        let pop = gtk::Popover::new();
        let b = popover_box();
        action(&pop, &b, sender, crate::i18n::tr("Comprimir en ZIP"), "package-x-generic-symbolic", || AppMsg::CompressSelected);
        b.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        action(&pop, &b, sender, crate::i18n::tr("Por correo"), "mail-send-symbolic", || AppMsg::ShareSelected(0));
        action(&pop, &b, sender, crate::i18n::tr("Por Bluetooth"), "bluetooth-symbolic", || AppMsg::ShareSelected(1));
        action(&pop, &b, sender, crate::i18n::tr("Con KDE Connect"), "phone-symbolic", || AppMsg::ShareSelected(2));
        pop.set_child(Some(&b));
        send.set_popover(Some(&pop));
        root.append(&send);
        widgets.push(("send", send.clone().upcast()));

        let delete = icon_button("user-trash-symbolic", "Eliminar  Supr", || AppMsg::DeleteSelected, sender);
        root.append(&delete);
        widgets.push(("delete", delete.clone().upcast()));

        let extract = gtk::Button::new();
        let ec = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        ec.append(&gtk::Image::from_icon_name("archive-extract-symbolic"));
        ec.append(&gtk::Label::new(Some(crate::i18n::tr("Extraer"))));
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
        for (field, label) in [(SortField::Name, "Nombre"), (SortField::Modified, "Fecha de modificación"), (SortField::Kind, "Tipo"), (SortField::Size, "Tamaño")] {
            let r = radio(&b, first.as_ref(), &syncing, sender, label, move || AppMsg::SetSort(field));
            if first.is_none() {
                first = Some(r.clone());
            }
            sort_radios.push((field, r));
        }
        b.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        let asc = radio(&b, None, &syncing, sender, "Ascendente", || AppMsg::SetSortAscending(true));
        let desc = radio(&b, Some(&asc), &syncing, sender, "Descendente", || AppMsg::SetSortAscending(false));
        for (_, r) in &sort_radios {
            close_on_pick(r, &pop, &syncing);
        }
        close_on_pick(&asc, &pop, &syncing);
        close_on_pick(&desc, &pop, &syncing);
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
        for (size, label) in [(20, "Lista (detalles)"), (48, "Íconos pequeños"), (64, "Íconos medianos"), (96, "Íconos grandes"), (128, "Íconos extra grandes")] {
            let r = radio(&b, first.as_ref(), &syncing, sender, label, move || AppMsg::SetIconSize(size));
            if first.is_none() {
                first = Some(r.clone());
            }
            view_radios.push((size, r));
        }
        for (_, r) in &view_radios {
            close_on_pick(r, &pop, &syncing);
        }
        pop.set_child(Some(&b));
        view_btn.set_popover(Some(&pop));
        root.append(&view_btn);
        widgets.push(("view", view_btn.clone().upcast()));

        // ---- "…" (pegado a Ver, separado con una raya)
        let sep3 = gtk::Separator::new(gtk::Orientation::Vertical);
        sep3.add_css_class("cmd-sep");
        root.append(&sep3);
        let more = gtk::MenuButton::new();
        more.set_icon_name("view-more-symbolic");
        more.set_tooltip_text(Some(crate::i18n::tr("Más opciones y ajustes")));
        more.add_css_class("flat");
        more.add_css_class("cmd-btn");
        let pop = gtk::Popover::new();
        let stack = gtk::Stack::new();
        stack.set_transition_type(gtk::StackTransitionType::SlideLeftRight);
        stack.set_transition_duration(150);
        stack.set_hhomogeneous(false);
        stack.set_vhomogeneous(false);
        stack.set_interpolate_size(true);
        {
            let stack = stack.clone();
            pop.connect_closed(move |_| {
                stack.set_transition_type(gtk::StackTransitionType::None);
                stack.set_visible_child_name("main");
                stack.set_transition_type(gtk::StackTransitionType::SlideLeftRight);
            });
        }

        // Página principal: lo más usado y las entradas a los submenús.
        let b = popover_box();
        b.set_width_request(250);
        let hidden = check(&b, &syncing, sender, "Mostrar ocultos", || AppMsg::ToggleHidden);
        let split = check(&b, &syncing, sender, "Pantalla dividida", || AppMsg::ToggleSplitView);
        action(&pop, &b, sender, crate::i18n::tr("Vista previa"), "view-reveal-symbolic", || AppMsg::TogglePreview);
        action(&pop, &b, sender, crate::i18n::tr("Abrir terminal aquí"), "utilities-terminal-symbolic", || AppMsg::BackgroundOpenTerminal);
        action(&pop, &b, sender, crate::i18n::tr("Propiedades"), "document-properties-symbolic", || AppMsg::PropertiesSelected);
        b.append(&gtk::Separator::new(gtk::Orientation::Horizontal));

        let sub = |title: &str, icon: &str, page: &'static str, b: &gtk::Box| -> gtk::Box {
            let content = submenu_page(&stack, title);
            stack.add_named(&content, Some(page));
            b.append(&submenu_row(&stack, title, icon, page));
            content
        };

        let p_sel = sub(crate::i18n::tr("Selección"), "edit-select-all-symbolic", "sel", &b);
        action(&pop, &p_sel, sender, crate::i18n::tr("Seleccionar por patrón…"), "edit-select-all-symbolic", || AppMsg::SelectByPatternPrompt);
        action(&pop, &p_sel, sender, crate::i18n::tr("Invertir selección"), "edit-select-all-symbolic", || AppMsg::InvertSelection);

        let p_search = sub(crate::i18n::tr("Buscar"), "system-search-symbolic", "search", &b);
        let recursive = check(&p_search, &syncing, sender, "En subcarpetas", || AppMsg::ToggleSearchRecursive);
        let content = check(&p_search, &syncing, sender, "También en el contenido", || AppMsg::ToggleSearchContent);

        let p_cols = sub(crate::i18n::tr("Columnas (vista de lista)"), "view-list-symbolic", "cols", &b);
        let c0 = check(&p_cols, &syncing, sender, "Modificado", || AppMsg::ToggleColModified);
        let c1 = check(&p_cols, &syncing, sender, "Tipo", || AppMsg::ToggleColKind);
        let c2 = check(&p_cols, &syncing, sender, "Tamaño", || AppMsg::ToggleColSize);

        let p_apps = sub(crate::i18n::tr("Descargas y aplicaciones"), "folder-download-symbolic", "apps", &b);
        let simple = check(&p_apps, &syncing, sender, "Vista simple", || AppMsg::ToggleSimpleMode);
        simple.set_tooltip_text(Some(crate::i18n::tr("Esconde ruido en Descargas")));
        let installed = check(&p_apps, &syncing, sender, "Apps y juegos instalados", || AppMsg::ToggleInstalledApps);
        installed.set_tooltip_text(Some(crate::i18n::tr("Muestra las apps y juegos instalados debajo de Descargas")));

        let p_tools = sub(crate::i18n::tr("Herramientas"), "applications-utilities-symbolic", "tools", &b);
        action(&pop, &p_tools, sender, crate::i18n::tr("Uso de disco…"), "drive-harddisk-symbolic", || AppMsg::OpenDiskUsage);
        action(&pop, &p_tools, sender, crate::i18n::tr("Archivos duplicados…"), "edit-copy-symbolic", || AppMsg::OpenDuplicates);
        action(&pop, &p_tools, sender, crate::i18n::tr("Reglas de agrupamiento…"), "view-list-symbolic", || AppMsg::OpenRulesManager);
        action(&pop, &p_tools, sender, crate::i18n::tr("Temas de íconos…"), "applications-graphics-symbolic", || AppMsg::OpenIconThemes);

        let p_bar = sub(crate::i18n::tr("Personalizar esta barra"), "preferences-other-symbolic", "bar", &b);
        let mut customize = Vec::new();
        for (id, label) in ITEMS {
            let id = id.to_string();
            let c = gtk::CheckButton::with_label(crate::i18n::tr(label));
            let (s, sy, idc) = (sender.clone(), syncing.clone(), id.clone());
            c.connect_toggled(move |_| {
                if !sy.get() {
                    s.input(AppMsg::ToggleCommandBarItem(idc.clone()));
                }
            });
            p_bar.append(&c);
            customize.push((id, c));
        }
        action(&pop, &p_bar, sender, crate::i18n::tr("Volver a una sola barra"), "view-restore-symbolic", || AppMsg::ToggleTwoRowLayout);

        b.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        action(&pop, &b, sender, crate::i18n::tr("Atajos de teclado…"), "help-about-symbolic", || AppMsg::OpenShortcuts);
        action(&pop, &b, sender, crate::i18n::tr("Preferencias…"), "preferences-system-symbolic", || AppMsg::OpenPreferencesWindow);
        stack.add_named(&b, Some("main"));
        stack.set_visible_child_name("main");
        pop.set_child(Some(&stack));
        more.set_popover(Some(&pop));
        root.append(&more);

        root.add_css_class("command-bar");
        CommandBar {
            root,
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
            cols: [c0, c1, c2],
            split,
            sort_radios,
            asc,
            desc,
            view_radios,
            customize,
            last: RefCell::new(None),
        }
    }

    /// Deja la barra según el estado del modelo. No hace nada si no cambió.
    pub fn sync(&self, st: BarState) {
        if self.last.borrow().as_ref() == Some(&st) {
            return;
        }
        self.syncing.set(true);
        let any = st.sel_count > 0;
        for w in [&self.cut, &self.copy, &self.delete] {
            w.set_sensitive(any);
        }
        self.rename.set_sensitive(any);
        self.send.set_sensitive(any);
        self.extract.set_sensitive(st.sel_extractable);
        self.hidden.set_active(st.show_hidden);
        self.simple.set_active(st.simple_mode);
        self.installed.set_active(st.installed_apps);
        self.recursive.set_active(st.search_recursive);
        self.content.set_active(st.search_content);
        self.cols[0].set_active(st.cols.0);
        self.cols[1].set_active(st.cols.1);
        self.cols[2].set_active(st.cols.2);
        self.split.set_active(st.split);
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
        for (id, c) in &self.customize {
            c.set_active(!st.hidden_items.contains(id));
        }
        for (id, w) in &self.widgets {
            w.set_visible(!st.hidden_items.iter().any(|h| h == id));
        }
        self.syncing.set(false);
        *self.last.borrow_mut() = Some(st);
    }
}
