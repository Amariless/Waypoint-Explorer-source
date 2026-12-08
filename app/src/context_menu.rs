//! Menú de clic derecho sobre un archivo o carpeta: se arma una sola vez y en cada clic se
//! adapta a lo clicado (qué es, cuántos hay seleccionados, dónde está). Lo secundario vive en
//! submenús para que el menú entre en pantalla sin desplazarse.
use super::*;
use crate::helpers::submenu_item;
use waypoint_core::share;

/// Lo que se puede hacer en el lugar que se está viendo.
#[derive(Default, Clone, Copy)]
pub(crate) struct Place {
    /// Una carpeta de verdad (no el interior de un comprimido, una etiqueta ni la papelera).
    pub real: bool,
    pub can_create: bool,
    pub can_paste: bool,
    /// Cortar, renombrar y eliminar lo que se ve.
    pub can_change: bool,
}

impl Place {
    pub(crate) fn of(path: &str) -> Self {
        if waypoint_core::archive::parse_virtual_path(path).is_some() {
            return Place { real: false, can_create: false, can_paste: true, can_change: true };
        }
        if !std::path::Path::new(path).is_dir() {
            // Vistas virtuales: sus archivos son reales, pero ahí no se crea ni se pega.
            return Place { real: false, can_create: false, can_paste: false, can_change: true };
        }
        let writable = fs_ops::dir_writable(path);
        Place { real: true, can_create: writable, can_paste: writable, can_change: writable }
    }
}

/// Lo que se sabe de lo clicado, para decidir qué opciones mostrar.
#[derive(Default)]
pub(crate) struct Target {
    pub is_dir: bool,
    pub is_archive: bool,
    /// Imagen que Plasma puede poner de fondo.
    pub is_wallpaper: bool,
    pub inside_archive: bool,
    /// Todo lo seleccionado son comprimidos que se pueden extraer donde están.
    pub can_extract: bool,
    /// Todo lo seleccionado ya va comprimido.
    pub precompressed: bool,
    /// Dos elementos del mismo tipo (dos archivos o dos carpetas).
    pub comparable: bool,
    pub is_link: bool,
    /// Enlace simbólico cuyo original ya no existe.
    pub broken_link: bool,
    /// Un lanzador `.desktop` (ya es un acceso directo).
    pub is_launcher: bool,
    /// Hay permiso para cortar, renombrar y eliminar lo seleccionado.
    pub can_change: bool,
    /// Hay permiso para crear en la carpeta que se está viendo.
    pub here_writable: bool,
    /// Hay permiso para pegar dentro de la carpeta clicada.
    pub target_writable: bool,
    /// Todo lo seleccionado son carpetas.
    pub all_dirs: bool,
    /// Color elegido para la carpeta clicada.
    pub folder_color: Option<String>,
    /// Cuántos elementos abarca la acción (la selección, o 1).
    pub count: usize,
    /// Ninguno de los seleccionados es carpeta.
    pub all_files: bool,
    pub favorite: bool,
    /// Resultado de una búsqueda que vive en otra carpeta.
    pub elsewhere: bool,
    pub invalid_name: bool,
    /// La fila agrupa otros archivos (texturas, copias de seguridad...).
    pub grouped: bool,
    pub can_paste: bool,
    /// Hay otro panel abierto en una carpeta distinta.
    pub other_pane: bool,
    /// Se puede juntar la selección en una carpeta nueva.
    pub gather: bool,
}

struct Sub {
    trigger: gtk::Button,
    items: gtk::Box,
}

pub(crate) struct ContextMenu {
    hidden: Vec<String>,
    open: gtk::Button,
    /// Raya bajo las formas de abrir (se esconde si no queda ninguna).
    open_separator: gtk::Separator,
    new_tab: gtk::Button,
    reveal: gtk::Button,
    open_with: gtk::Button,
    more_open: Sub,
    grouped: Sub,
    original: gtk::Button,
    cut: gtk::Button,
    rename: gtk::Button,
    delete: gtk::Button,
    paste_into: gtk::Button,
    copy_other: gtk::Button,
    move_other: gtk::Button,
    gather: gtk::Button,
    extras: gtk::Box,
    fixname: gtk::Button,
    extract: gtk::Button,
    compare: gtk::Button,
    wallpaper: gtk::Button,
    middle: gtk::Box,
    compress_menu: Sub,
    compress: gtk::Button,
    compress_opts: gtk::Button,
    add_menu: Sub,
    favorite: gtk::Button,
    bookmark: gtk::Button,
    shortcut: gtk::Button,
    tags: Sub,
    color_part: gtk::Box,
    color_separator: gtk::Separator,
    tag_part: gtk::Box,
    swatches: gtk::Grid,
    send_to: gtk::Button,
    share_menu: Sub,
    share_send: gtk::Button,
    share_mail: gtk::Button,
    share_bt: gtk::Button,
    share_kde: gtk::Button,
    services_inline: gtk::Box,
    services: Sub,
    has_wallpaper_tool: bool,
    has_mail: bool,
    has_bluetooth: bool,
    has_kdeconnect: bool,
}

fn item(label: &str, icon: &str) -> gtk::Button {
    let btn = gtk::Button::builder().build();
    let inner = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    inner.append(&gtk::Image::from_icon_name(icon));
    let lbl = gtk::Label::new(Some(&crate::i18n::tr_dyn(label)));
    lbl.set_halign(gtk::Align::Start);
    lbl.set_hexpand(true);
    inner.append(&lbl);
    btn.set_child(Some(&inner));
    btn.add_css_class("flat");
    btn.set_halign(gtk::Align::Fill);
    btn
}

fn set_label(btn: &gtk::Button, text: &str) {
    if let Some(lbl) = btn.child().and_downcast::<gtk::Box>().and_then(|b| b.first_child()).and_then(|i| i.next_sibling()).and_downcast::<gtk::Label>() {
        lbl.set_label(&crate::i18n::tr_dyn(text));
    }
}

fn submenu(label: &str, icon: &str) -> Sub {
    let trigger = item(label, icon);
    let (_, items) = submenu_item(&trigger);
    Sub { trigger, items }
}

fn heading(text: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(&crate::i18n::tr_dyn(text)));
    label.set_xalign(0.0);
    label.set_margin_start(8);
    label.set_margin_top(4);
    label.add_css_class("dim-label");
    label.add_css_class("caption");
    label
}

fn separator() -> gtk::Separator {
    gtk::Separator::new(gtk::Orientation::Horizontal)
}

fn column() -> gtk::Box {
    gtk::Box::new(gtk::Orientation::Vertical, 2)
}

impl ContextMenu {
    pub(crate) fn new(popover: &gtk::Popover, sender: &ComponentSender<AppModel>) -> Self {
        let root = column();
        root.set_margin_all(4);
        root.add_css_class("context-menu");

        // Cada botón cierra el menú entero y manda su mensaje.
        let wire = |btn: &gtk::Button, msg: AppMsg| {
            let (popover, s) = (popover.clone(), sender.clone());
            btn.connect_clicked(move |_| {
                popdown_tree(&popover);
                s.input(msg.clone());
            });
        };
        let act = |label: &str, icon: &str, msg: AppMsg| {
            let b = item(label, icon);
            wire(&b, msg);
            b
        };

        let open = act("Abrir", "document-open-symbolic", AppMsg::ContextOpen);
        let new_tab = act("Abrir en pestaña nueva", "tab-new-symbolic", AppMsg::ContextOpenInNewTab);
        let more_open = submenu("Más formas de abrir", "window-new-symbolic");
        for (label, icon, msg) in [
            ("En ventana nueva", "window-new-symbolic", AppMsg::ContextOpenInWindow),
            ("En el panel dividido", "view-split-left-right-symbolic", AppMsg::ContextOpenInSplit),
            ("En una terminal", "utilities-terminal-symbolic", AppMsg::ContextOpenTerminal),
        ] {
            more_open.items.append(&act(label, icon, msg));
        }
        let reveal = act("Mostrar en su carpeta", "folder-open-symbolic", AppMsg::ContextRevealInFolder);
        let open_with = act("Abrir con…", "system-run-symbolic", AppMsg::ContextOpenWith);
        let original = act("Mostrar el original", "go-jump-symbolic", AppMsg::ContextShowOriginal);
        // Se llena en cada clic (ver fill_secondary_menu).
        let grouped = submenu("Archivos agrupados", "view-list-symbolic");

        let cut = act("Cortar", "edit-cut-symbolic", AppMsg::ContextCut);
        let copy = act("Copiar", "edit-copy-symbolic", AppMsg::ContextCopy);
        let paste_into = act("Pegar dentro", "edit-paste-symbolic", AppMsg::ContextPasteInto);
        let rename = act("Renombrar", "document-edit-symbolic", AppMsg::ContextRename);
        let copy_other = act("Copiar al otro panel", "view-split-left-right-symbolic", AppMsg::ToOtherPane(true));
        let move_other = act("Mover al otro panel", "go-jump-symbolic", AppMsg::ToOtherPane(false));
        let gather = act("Nueva carpeta con lo seleccionado", "folder-new-symbolic", AppMsg::NewFolderFromSelection);

        // Solo para nombres con bytes que no son UTF-8 (ver fs_ops::fix_invalid_name).
        let fixname = act("Corregir nombre", "dialog-warning-symbolic", AppMsg::ContextFixName);
        let extract = act("Extraer aquí", "archive-extract-symbolic", AppMsg::ContextExtract);
        let compare = act("Comparar", "view-split-left-right-symbolic", AppMsg::CompareSelected);
        let wallpaper = act("Usar como fondo de pantalla", "preferences-desktop-wallpaper-symbolic", AppMsg::ContextSetWallpaper);

        let compress_menu = submenu("Comprimir", "package-x-generic-symbolic");
        let compress = act("En un .zip", "package-x-generic-symbolic", AppMsg::ContextCompress);
        let compress_opts = act("Comprimir con opciones…", "configure-symbolic", AppMsg::ContextCompressOptions);
        compress_menu.items.append(&compress);
        compress_menu.items.append(&compress_opts);

        let add_menu = submenu("Agregar a", "list-add-symbolic");
        let favorite = act("Favoritos", "starred-symbolic", AppMsg::ContextToggleFavorite);
        let bookmark = act("Marcadores", "bookmark-new-symbolic", AppMsg::ContextAddBookmark);
        let shortcut = act("Crear acceso directo", "insert-link-symbolic", AppMsg::ContextCreateShortcut);
        for b in [&favorite, &bookmark, &shortcut] {
            add_menu.items.append(b);
        }

        // Color de carpeta y etiquetas comparten entrada: las muestras arriba, las etiquetas abajo.
        let tags = submenu("Etiquetas", "tag-symbolic");
        let color_part = column();
        let tag_part = column();
        let swatches = {
            let (popover, s) = (popover.clone(), sender.clone());
            helpers::folder_swatches(6, std::rc::Rc::new(move |id| {
                popdown_tree(&popover);
                s.input(AppMsg::ContextFolderColor(id));
            }))
        };
        swatches.set_margin_all(8);
        // Las dos listas son de colores: cada una dice qué es.
        color_part.append(&heading("Color de la carpeta"));
        color_part.append(&swatches);
        let color_separator = separator();
        color_part.append(&color_separator);
        tags.items.append(&color_part);
        tags.items.append(&tag_part);
        tag_part.append(&heading("Etiquetas"));
        for (name, _) in waypoint_core::tags::TAGS {
            let b = gtk::Button::new();
            b.add_css_class("flat");
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
            let dot = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            dot.add_css_class("tag-dot");
            dot.add_css_class(&format!("tag-{name}"));
            dot.set_valign(gtk::Align::Center);
            row.append(&dot);
            let l = gtk::Label::new(Some(crate::i18n::tr_dyn(name).as_str()));
            l.set_halign(gtk::Align::Start);
            row.append(&l);
            b.set_child(Some(&row));
            wire(&b, AppMsg::ContextToggleTag(name));
            tag_part.append(&b);
        }
        tag_part.append(&separator());
        tag_part.append(&act("Quitar etiquetas", "edit-clear-symbolic", AppMsg::ContextClearTags));

        let send_to = act("Enviar a…", "document-send-symbolic", AppMsg::ContextSendTo);
        let share_menu = submenu("Enviar y compartir", "send-to-symbolic");
        let share_send = act("A otro lugar…", "document-send-symbolic", AppMsg::ContextSendTo);
        let share_mail = act("Compartir por correo", "mail-send-symbolic", AppMsg::ContextShareEmail);
        let share_bt = act("Compartir por Bluetooth", "bluetooth-symbolic", AppMsg::ContextShareBluetooth);
        let share_kde = act("Compartir con KDE Connect…", "smartphone-symbolic", AppMsg::ContextShareKdeConnect);
        for b in [&share_send, &share_mail, &share_bt, &share_kde] {
            share_menu.items.append(b);
        }

        let services_inline = column();
        let services = submenu("Más acciones", "view-more-symbolic");

        let props = act("Propiedades", "document-properties-symbolic", AppMsg::ContextProperties);
        let delete = act("Eliminar", "user-trash-symbolic", AppMsg::ContextDelete);
        delete.add_css_class("destructive-action");

        // Abrir | portapapeles | el resto | Propiedades | Eliminar (aparte, es destructiva).
        for w in [&open, &new_tab, &more_open.trigger, &reveal, &original, &open_with, &grouped.trigger] {
            root.append(w);
        }
        let open_separator = separator();
        root.append(&open_separator);
        for w in [&cut, &copy, &paste_into, &rename, &copy_other, &move_other, &gather] {
            root.append(w);
        }
        let extras = column();
        extras.append(&separator());
        for w in [&fixname, &extract, &compare, &wallpaper] {
            extras.append(w);
        }
        // Estas se pueden reordenar desde Preferencias (ver set_prefs).
        let middle = column();
        for w in [&compress_menu.trigger, &add_menu.trigger, &tags.trigger, &send_to, &share_menu.trigger] {
            middle.append(w);
        }
        extras.append(&middle);
        extras.append(&services_inline);
        extras.append(&services.trigger);
        root.append(&extras);
        root.append(&separator());
        root.append(&props);
        root.append(&separator());
        root.append(&delete);
        helpers::set_scrollable_menu(popover, &root);

        Self {
            hidden: Vec::new(),
            open,
            open_separator,
            new_tab,
            reveal,
            open_with,
            more_open,
            grouped,
            original,
            cut,
            rename,
            delete,
            paste_into,
            copy_other,
            move_other,
            gather,
            extras,
            fixname,
            extract,
            compare,
            wallpaper,
            middle,
            compress_menu,
            compress,
            compress_opts,
            add_menu,
            favorite,
            bookmark,
            shortcut,
            tags,
            color_part,
            color_separator,
            tag_part,
            swatches,
            send_to,
            share_menu,
            share_send,
            share_mail,
            share_bt,
            share_kde,
            services_inline,
            services,
            has_wallpaper_tool: share::tool_available("plasma-apply-wallpaperimage"),
            has_mail: share::tool_available("xdg-email"),
            has_bluetooth: share::tool_available("bluedevil-sendfile"),
            has_kdeconnect: share::tool_available("kdeconnect-cli"),
        }
    }

    /// Caja del submenú "Archivos agrupados" (la llena quien conoce el grupo).
    pub(crate) fn grouped_box(&self) -> &gtk::Box {
        &self.grouped.items
    }

    /// Pone las acciones de los menús de servicio de KDE: hasta dos a la vista, más van a un submenú.
    pub(crate) fn set_services(&self, buttons: Vec<gtk::Button>) {
        for host in [&self.services_inline, &self.services.items] {
            while let Some(c) = host.first_child() {
                host.remove(&c);
            }
        }
        let inline = buttons.len() <= 2;
        self.services.trigger.set_visible(!inline);
        for b in buttons {
            if inline {
                self.services_inline.append(&b);
            } else {
                self.services.items.append(&b);
            }
        }
    }

    /// Opciones escondidas y orden elegidos en Preferencias.
    pub(crate) fn set_prefs(&mut self, hidden: &[String], order: &[String]) {
        self.hidden = hidden.to_vec();
        let mut last_top: Option<gtk::Widget> = None;
        let mut last_add: Option<gtk::Widget> = None;
        let mut last_compress: Option<gtk::Widget> = None;
        let mut placed: Vec<gtk::Widget> = Vec::new();
        for id in preferences::context_order(order) {
            // Orden dentro de su submenú.
            let (btn, top) = match id {
                "compress" => (Some(&self.compress), vec![self.compress_menu.trigger.clone()]),
                "compressopts" => (Some(&self.compress_opts), vec![self.compress_menu.trigger.clone()]),
                "favorite" => (Some(&self.favorite), vec![self.add_menu.trigger.clone()]),
                "bookmark" => (Some(&self.bookmark), vec![self.add_menu.trigger.clone()]),
                "shortcut" => (Some(&self.shortcut), vec![self.add_menu.trigger.clone()]),
                "tags" => (None, vec![self.tags.trigger.clone()]),
                "sendto" => (None, vec![self.send_to.clone(), self.share_menu.trigger.clone()]),
                _ => (None, vec![self.share_menu.trigger.clone()]),
            };
            if let Some(btn) = btn {
                let (parent, last) = match id {
                    "compress" | "compressopts" => (&self.compress_menu.items, &mut last_compress),
                    _ => (&self.add_menu.items, &mut last_add),
                };
                parent.reorder_child_after(btn, last.as_ref());
                *last = Some(btn.clone().upcast());
            }
            // El lugar de cada entrada del menú lo decide la primera de sus opciones.
            for t in top {
                let t: gtk::Widget = t.upcast();
                if !placed.contains(&t) {
                    self.middle.reorder_child_after(&t, last_top.as_ref());
                    last_top = Some(t.clone());
                    placed.push(t);
                }
            }
        }
    }

    pub(crate) fn adapt(&self, t: &Target) {
        let shown = |id: &str| !self.hidden.iter().any(|h| h == id);
        let single = t.count <= 1;
        let real = !t.inside_archive;
        // Con el original borrado solo queda mover, renombrar o eliminar el enlace.
        let alive = !t.broken_link;
        let browsable = t.is_dir || (t.is_archive && real);
        self.open.set_visible(alive);
        self.new_tab.set_visible(alive && single && browsable);
        self.more_open.trigger.set_visible(single && t.is_dir && real);
        self.reveal.set_visible(single && t.elsewhere);
        self.original.set_visible(alive && single && t.is_link && real);
        self.open_with.set_visible(alive && shown("openwith") && real && (single || t.all_files));
        self.grouped.trigger.set_visible(single && t.grouped);
        self.open_separator.set_visible([&self.open, &self.new_tab, &self.reveal, &self.original, &self.open_with, &self.more_open.trigger, &self.grouped.trigger].iter().any(|b| b.get_visible()));
        self.paste_into.set_visible(single && t.is_dir && t.can_paste && t.target_writable);

        self.copy_other.set_visible(t.other_pane && real && alive);
        self.move_other.set_visible(t.other_pane && real && t.can_change);
        // Con un solo elemento no hace falta: el menú ya es largo.
        self.gather.set_visible(t.gather && t.count > 1);

        for b in [&self.cut, &self.rename, &self.delete] {
            b.set_sensitive(t.can_change);
            b.set_tooltip_text((!t.can_change).then(|| crate::i18n::tr("No hay permiso para cambiar esta carpeta")));
        }

        self.fixname.set_visible(t.invalid_name && t.can_change);
        self.extract.set_visible(t.can_extract);
        self.compare.set_visible(t.comparable);
        self.wallpaper.set_visible(alive && single && t.is_wallpaper && real && self.has_wallpaper_tool);

        let can_pack = alive && real && t.here_writable && !t.precompressed;
        let compress = shown("compress") && can_pack;
        let compress_opts = shown("compressopts") && can_pack;
        self.compress.set_visible(compress);
        self.compress_opts.set_visible(compress_opts);
        self.compress_menu.trigger.set_visible(compress || compress_opts);

        let favorite = shown("favorite") && alive && single && real;
        let bookmark = shown("bookmark") && alive && single && t.is_dir && real;
        // Un enlace o un lanzador ya son accesos directos.
        let shortcut = shown("shortcut") && alive && single && real && t.here_writable && !t.is_link && !t.is_launcher;
        set_label(&self.favorite, if t.favorite { "Quitar de favoritos" } else { "Favoritos" });
        self.favorite.set_visible(favorite);
        self.bookmark.set_visible(bookmark);
        self.shortcut.set_visible(shortcut);
        self.add_menu.trigger.set_visible(favorite || bookmark || shortcut);

        let tagging = shown("tags") && alive && real;
        let coloring = alive && real && t.all_dirs;
        self.tag_part.set_visible(tagging);
        self.color_part.set_visible(coloring);
        self.color_separator.set_visible(tagging);
        self.tags.trigger.set_visible(tagging || coloring);
        set_label(&self.tags.trigger, match (coloring, tagging) {
            (true, true) => "Color y etiquetas",
            (true, false) => "Color de carpeta",
            _ => "Etiquetas",
        });
        helpers::set_chosen_swatch(&self.swatches, t.folder_color.as_deref());

        // Compartir (correo, Bluetooth, KDE Connect) solo vale para un archivo suelto; en ese
        // caso "Enviar a" se muda adentro del mismo submenú.
        let any_tool = self.has_mail || self.has_bluetooth || self.has_kdeconnect;
        let share = shown("share") && any_tool && alive && real && single && !t.is_dir;
        self.share_menu.trigger.set_visible(share);
        self.share_send.set_visible(shown("sendto"));
        self.share_mail.set_visible(share && self.has_mail);
        self.share_bt.set_visible(share && self.has_bluetooth);
        self.share_kde.set_visible(share && self.has_kdeconnect);
        self.send_to.set_visible(shown("sendto") && alive && real && !share);

        self.services_inline.set_visible(alive);
        if !alive {
            self.services.trigger.set_visible(false);
        }

        let any = [&self.fixname, &self.extract, &self.compare, &self.wallpaper].iter().any(|b| b.get_visible())
            || [&self.compress_menu.trigger, &self.add_menu.trigger, &self.tags.trigger, &self.send_to, &self.share_menu.trigger].iter().any(|b| b.get_visible())
            || self.services.trigger.get_visible()
            || (alive && self.services_inline.first_child().is_some());
        self.extras.set_visible(any);
    }
}

/// Las partes del clic derecho en vacío que dependen del lugar que se está viendo.
pub(crate) struct BackgroundMenu {
    pub new_btn: gtk::Button,
    /// Abrir carpeta con, terminal, administrador, comprimir y menús de servicio.
    pub folder_tools: gtk::Box,
    pub admin: gtk::Button,
    pub compress: gtk::Button,
    pub paste: gtk::Button,
    pub properties: gtk::Box,
}

impl BackgroundMenu {
    pub(crate) fn adapt(&self, place: Place, parent_writable: bool, paste_label: Option<&str>) {
        self.new_btn.set_visible(place.can_create);
        self.folder_tools.set_visible(place.real);
        // Abrir como administrador solo hace falta donde no se puede escribir.
        self.admin.set_visible(!place.can_create);
        // El .zip de la carpeta se crea al lado de ella.
        self.compress.set_visible(parent_writable);
        self.paste.set_visible(place.can_paste);
        self.paste.set_sensitive(paste_label.is_some());
        set_label(&self.paste, paste_label.unwrap_or("Pegar"));
        self.properties.set_visible(place.real);
    }
}
