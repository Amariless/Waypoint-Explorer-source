// Barra lateral — Inicio separado del resto, Escritorio antes que
// Descargas, separador antes de Papelera (mismo orden que le pedimos a la
// versión Tauri). Las filas se arman a mano en `init` en vez de en el
// `view!` declarativo porque Marcadores y Unidades son de tamaño variable
// — más directo así que forzándolo dentro de la macro.
//
// Pendiente de una próxima pasada: íconos reales del tema (ahora mismo
// todo usa el genérico "folder" de GTK) y arrastrar-soltar archivos sobre
// una fila para mover/copiar, que en la versión web sí tenemos.
use explorador_core::{bookmarks::Bookmark, fs_ops::DriveInfo, user_dirs::UserDirs};
use gtk::prelude::*;
use relm4::prelude::*;

pub struct SidebarModel {
    dirs: UserDirs,
    bookmarks: Vec<Bookmark>,
    drives: Vec<DriveInfo>,
}

#[derive(Debug)]
pub enum SidebarOutput {
    Navigate(String),
    OpenTrash,
}

#[derive(Debug)]
pub enum SidebarMsg {
    Clicked(String),
    ClickedTrash,
}

#[relm4::component(pub)]
impl SimpleComponent for SidebarModel {
    type Init = (UserDirs, Vec<Bookmark>, Vec<DriveInfo>);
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

    fn init(init: Self::Init, root: Self::Root, sender: ComponentSender<Self>) -> ComponentParts<Self> {
        let (dirs, bookmarks, drives) = init;
        let model = SidebarModel { dirs, bookmarks, drives };
        let widgets = view_output!();

        let add_row = |label: &str, icon: &str, path: String| {
            let btn = gtk::Button::builder().css_classes(["flat"]).build();
            let inner = gtk::Box::new(gtk::Orientation::Horizontal, 8);
            inner.append(&gtk::Image::from_icon_name(icon));
            let lbl = gtk::Label::new(Some(label));
            lbl.set_halign(gtk::Align::Start);
            lbl.set_hexpand(true);
            inner.append(&lbl);
            btn.set_child(Some(&inner));
            btn.set_halign(gtk::Align::Fill);
            let s = sender.clone();
            btn.connect_clicked(move |_| s.input(SidebarMsg::Clicked(path.clone())));
            widgets.rows.append(&btn);
        };
        let add_sep = || {
            let sep = gtk::Separator::new(gtk::Orientation::Horizontal);
            sep.set_margin_top(4);
            sep.set_margin_bottom(4);
            widgets.rows.append(&sep);
        };
        let add_section_title = |label: &str| {
            let lbl = gtk::Label::new(Some(label));
            lbl.set_halign(gtk::Align::Start);
            lbl.add_css_class("dim-label");
            lbl.add_css_class("caption");
            lbl.set_margin_top(6);
            lbl.set_margin_start(6);
            widgets.rows.append(&lbl);
        };

        add_row("Inicio", "user-home", model.dirs.home.clone());
        add_sep();
        if let Some(p) = &model.dirs.desktop {
            add_row("Escritorio", "user-desktop", p.clone());
        }
        if let Some(p) = &model.dirs.download {
            add_row("Descargas", "folder-download", p.clone());
        }
        if let Some(p) = &model.dirs.documents {
            add_row("Documentos", "folder-documents", p.clone());
        }
        if let Some(p) = &model.dirs.pictures {
            add_row("Imágenes", "folder-pictures", p.clone());
        }
        if let Some(p) = &model.dirs.music {
            add_row("Música", "folder-music", p.clone());
        }
        if let Some(p) = &model.dirs.videos {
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
            widgets.rows.append(&btn);
        }

        if !model.bookmarks.is_empty() {
            add_section_title("Marcadores");
            for bm in &model.bookmarks {
                add_row(&bm.name, "folder", bm.path.clone());
            }
        }
        if !model.drives.is_empty() {
            add_section_title("Unidades");
            for d in &model.drives {
                add_row(&d.label, "drive-harddisk", d.mount_point.clone());
            }
        }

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
        }
    }
}
