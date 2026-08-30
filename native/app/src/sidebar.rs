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
use explorador_core::user_dirs::UserDirs;
use gtk::prelude::*;
use relm4::prelude::*;

pub struct SidebarModel {
    dirs: UserDirs,
    rows_box: gtk::Box,
}

#[derive(Debug)]
pub enum SidebarOutput {
    Navigate(String),
    OpenTrash,
    /// Se soltó un archivo sobre una fila (mover a esa carpeta, o a la
    /// papelera de verdad si `to_trash`) — el propio módulo hace la
    /// operación (es solo un llamado a explorador-core), pero el listado
    /// que se ve en la ventana principal lo tiene que refrescar quien lo
    /// esté mostrando, por eso el aviso.
    FilesMoved,
}

#[derive(Debug)]
pub enum SidebarMsg {
    Clicked(String),
    ClickedTrash,
    Refresh,
    RemoveBookmark(String),
    FilesDropped,
}

#[relm4::component(pub)]
impl SimpleComponent for SidebarModel {
    type Init = UserDirs;
    type Input = SidebarMsg;
    type Output = SidebarOutput;

    view! {
        #[root]
        gtk::ScrolledWindow {
            set_width_request: 220,
            set_hscrollbar_policy: gtk::PolicyType::Never,

            #[name(rows)]
            gtk::Box {
                set_orientation: gtk::Orientation::Vertical,
                set_spacing: 2,
                set_margin_all: 6,
            }
        }
    }

    fn init(dirs: Self::Init, root: Self::Root, sender: ComponentSender<Self>) -> ComponentParts<Self> {
        let widgets = view_output!();
        let mut model = SidebarModel { dirs, rows_box: widgets.rows.clone() };
        model.rebuild(&sender);
        ComponentParts { model, widgets }
    }

    fn update(&mut self, msg: Self::Input, sender: ComponentSender<Self>) {
        match msg {
            SidebarMsg::Clicked(path) => {
                let _ = sender.output(SidebarOutput::Navigate(path));
            }
            SidebarMsg::ClickedTrash => {
                let _ = sender.output(SidebarOutput::OpenTrash);
            }
            SidebarMsg::Refresh => self.rebuild(&sender),
            SidebarMsg::RemoveBookmark(id) => {
                let _ = explorador_core::bookmarks::remove_bookmark(id);
                self.rebuild(&sender);
            }
            SidebarMsg::FilesDropped => {
                let _ = sender.output(SidebarOutput::FilesMoved);
            }
        }
    }
}

impl SidebarModel {
    fn rebuild(&mut self, sender: &ComponentSender<Self>) {
        while let Some(child) = self.rows_box.first_child() {
            self.rows_box.remove(&child);
        }

        let add_row = |label: &str, icon: &str, path: String| {
            let btn = gtk::Button::builder().css_classes(["flat"]).build();
            let inner = gtk::Box::new(gtk::Orientation::Horizontal, 8);
            // El tema de íconos activo manda si define algo para este slot
            // ("user-home", "folder-download"...) — si no, el genérico de
            // siempre (ícono del tema GTK instalado por nombre).
            match explorador_core::icon_themes::active_folder_icon(icon) {
                Some(path) => inner.append(&gtk::Image::from_file(path)),
                None => inner.append(&gtk::Image::from_icon_name(icon)),
            }
            let lbl = gtk::Label::new(Some(label));
            lbl.set_halign(gtk::Align::Start);
            lbl.set_hexpand(true);
            inner.append(&lbl);
            btn.set_child(Some(&inner));
            btn.set_halign(gtk::Align::Fill);
            let s = sender.clone();
            let click_path = path.clone();
            btn.connect_clicked(move |_| s.input(SidebarMsg::Clicked(click_path.clone())));
            // Soltar un archivo arrastrado desde el listado principal
            // encima de esta fila lo mueve a esta carpeta — mismo criterio
            // que ya tiene la versión web para la barra lateral.
            let drop = gtk::DropTarget::new(gtk::glib::types::Type::STRING, gtk::gdk::DragAction::MOVE);
            let s = sender.clone();
            drop.connect_drop(move |_, value, _, _| {
                let Ok(dragged) = value.get::<String>() else { return false };
                // Payload separado por saltos de línea si se arrastró una
                // selección múltiple (ver selected_paths_if_multi en
                // entry_row.rs) — una sola ruta si no.
                let paths: Vec<String> = dragged.split('\n').map(str::to_string).collect();
                if explorador_core::fs_ops::move_paths(paths, path.clone()).is_ok() {
                    s.input(SidebarMsg::FilesDropped);
                    true
                } else {
                    false
                }
            });
            btn.add_controller(drop);
            self.rows_box.append(&btn);
            btn
        };
        // Los marcadores además se pueden quitar con clic derecho — mismo
        // patrón que ya usa el menú del listado principal (Popover propio,
        // no un menú de sistema).
        let add_removable_row = |label: &str, icon: &str, path: String, bookmark_id: String| {
            let btn = add_row(label, icon, path);
            let popover = gtk::Popover::new();
            popover.set_parent(&btn);
            let remove_btn = gtk::Button::builder().label("Quitar marcador").css_classes(["flat"]).build();
            popover.set_child(Some(&remove_btn));
            let s = sender.clone();
            let popover_ref = popover.clone();
            remove_btn.connect_clicked(move |_| {
                popover_ref.popdown();
                s.input(SidebarMsg::RemoveBookmark(bookmark_id.clone()));
            });
            let gesture = gtk::GestureClick::new();
            gesture.set_button(3);
            let popover_for_gesture = popover.clone();
            gesture.connect_pressed(move |_, _, _, _| popover_for_gesture.popup());
            btn.add_controller(gesture);
        };
        let add_sep = || {
            let sep = gtk::Separator::new(gtk::Orientation::Horizontal);
            sep.set_margin_top(4);
            sep.set_margin_bottom(4);
            self.rows_box.append(&sep);
        };
        let add_section_title = |label: &str| {
            let lbl = gtk::Label::new(Some(label));
            lbl.set_halign(gtk::Align::Start);
            lbl.add_css_class("dim-label");
            lbl.add_css_class("caption");
            lbl.set_margin_top(6);
            lbl.set_margin_start(6);
            self.rows_box.append(&lbl);
        };

        add_row("Inicio", "user-home", self.dirs.home.clone());
        add_sep();
        if let Some(p) = &self.dirs.desktop {
            add_row("Escritorio", "user-desktop", p.clone());
        }
        if let Some(p) = &self.dirs.download {
            add_row("Descargas", "folder-download", p.clone());
        }
        if let Some(p) = &self.dirs.documents {
            add_row("Documentos", "folder-documents", p.clone());
        }
        if let Some(p) = &self.dirs.pictures {
            add_row("Imágenes", "folder-pictures", p.clone());
        }
        if let Some(p) = &self.dirs.music {
            add_row("Música", "folder-music", p.clone());
        }
        if let Some(p) = &self.dirs.videos {
            add_row("Vídeos", "folder-videos", p.clone());
        }
        add_sep();
        {
            let btn = gtk::Button::builder().css_classes(["flat"]).build();
            let inner = gtk::Box::new(gtk::Orientation::Horizontal, 8);
            inner.append(&gtk::Image::from_icon_name("user-trash"));
            let lbl = gtk::Label::new(Some("Papelera"));
            lbl.set_halign(gtk::Align::Start);
            lbl.set_hexpand(true);
            inner.append(&lbl);
            btn.set_child(Some(&inner));
            let s = sender.clone();
            btn.connect_clicked(move |_| s.input(SidebarMsg::ClickedTrash));
            let drop = gtk::DropTarget::new(gtk::glib::types::Type::STRING, gtk::gdk::DragAction::MOVE);
            let s = sender.clone();
            drop.connect_drop(move |_, value, _, _| {
                let Ok(dragged) = value.get::<String>() else { return false };
                let paths: Vec<String> = dragged.split('\n').map(str::to_string).collect();
                if explorador_core::fs_ops::delete_to_trash(paths).is_ok() {
                    s.input(SidebarMsg::FilesDropped);
                    true
                } else {
                    false
                }
            });
            btn.add_controller(drop);
            self.rows_box.append(&btn);
        }

        // Se releen de disco cada vez (no hace falta cachearlos en el
        // modelo) — son listas chicas, y así "Refresh" siempre muestra lo
        // último de verdad sin arrastrar estado viejo.
        let bookmarks = explorador_core::bookmarks::list_bookmarks();
        if !bookmarks.is_empty() {
            add_section_title("Marcadores");
            for bm in &bookmarks {
                add_removable_row(&bm.name, "folder", bm.path.clone(), bm.id.clone());
            }
        }
        let drives = explorador_core::fs_ops::list_drives().unwrap_or_default();
        if !drives.is_empty() {
            add_section_title("Unidades");
            for d in &drives {
                add_row(&d.label, "drive-harddisk", d.mount_point.clone());
            }
        }
    }
}
