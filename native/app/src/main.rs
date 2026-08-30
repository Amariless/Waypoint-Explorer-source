// Ventana real (no el piso de prueba anterior): barra lateral navegable a
// la izquierda + listado de archivos a la derecha, con un `Gtk::Paned` de
// verdad en el medio (arrastrable, a diferencia del ancho fijo que tiene
// hoy la barra lateral de la versión web — ver la conversación sobre la
// migración). Papelera todavía no tiene vista propia: por ahora muestra un
// aviso en vez de inventar contenido.
mod entry_row;
mod sidebar;

use entry_row::EntryRow;
use explorador_core::fs_ops;
use gtk::prelude::*;
use relm4::factory::FactoryVecDeque;
use relm4::prelude::*;
use sidebar::{SidebarModel, SidebarOutput};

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
}

#[derive(Debug)]
enum AppMsg {
    Navigate(String),
    OpenTrash,
    EntryActivatedIndex(i32),
    GoBack,
    GoForward,
    GoUp,
}

#[relm4::component]
impl SimpleComponent for AppModel {
    type Init = ();
    type Input = AppMsg;
    type Output = ();

    view! {
        gtk::Window {
            set_title: Some("Explorador (GTK4)"),
            set_default_width: 960,
            set_default_height: 620,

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
                        set_spacing: 4,
                        set_margin_all: 6,

                        gtk::Button {
                            set_icon_name: "go-previous",
                            set_tooltip_text: Some("Atrás"),
                            #[watch]
                            set_sensitive: !model.back.is_empty(),
                            connect_clicked[sender] => move |_| sender.input(AppMsg::GoBack),
                        },
                        gtk::Button {
                            set_icon_name: "go-next",
                            set_tooltip_text: Some("Adelante"),
                            #[watch]
                            set_sensitive: !model.forward.is_empty(),
                            connect_clicked[sender] => move |_| sender.input(AppMsg::GoForward),
                        },
                        gtk::Button {
                            set_icon_name: "go-up",
                            set_tooltip_text: Some("Subir un nivel"),
                            connect_clicked[sender] => move |_| sender.input(AppMsg::GoUp),
                        },

                        gtk::Label {
                            #[watch]
                            set_label: model.error.as_deref().unwrap_or(&model.current_path),
                            set_halign: gtk::Align::Start,
                            set_hexpand: true,
                            set_ellipsize: gtk::pango::EllipsizeMode::Middle,
                            set_margin_start: 8,
                        },
                    },

                    gtk::ScrolledWindow {
                        set_vexpand: true,

                        #[local_ref]
                        entry_list -> gtk::ListBox {
                            connect_row_activated[sender] => move |_, row| {
                                sender.input(AppMsg::EntryActivatedIndex(row.index()));
                            }
                        }
                    }
                }
            }
        }
    }

    fn init(_init: Self::Init, root: Self::Root, sender: ComponentSender<Self>) -> ComponentParts<Self> {
        let dirs = explorador_core::user_dirs::get_user_dirs();
        let bookmarks = explorador_core::bookmarks::list_bookmarks();
        let drives = explorador_core::fs_ops::list_drives().unwrap_or_default();
        let home = dirs.home.clone();

        let sidebar = SidebarModel::builder()
            .launch((dirs, bookmarks, drives))
            .forward(sender.input_sender(), |out| match out {
                SidebarOutput::Navigate(p) => AppMsg::Navigate(p),
                SidebarOutput::OpenTrash => AppMsg::OpenTrash,
            });

        let entries = FactoryVecDeque::builder().launch(gtk::ListBox::new()).detach();

        let mut model = AppModel { sidebar, entries, current_path: home.clone(), error: None, back: Vec::new(), forward: Vec::new() };
        model.load(&home);

        let entry_list = model.entries.widget();
        let widgets = view_output!();
        ComponentParts { model, widgets }
    }

    fn update(&mut self, msg: Self::Input, _sender: ComponentSender<Self>) {
        match msg {
            AppMsg::Navigate(path) => self.navigate(path),
            AppMsg::OpenTrash => {
                self.current_path = "Papelera".to_string();
                self.error = Some("La vista de Papelera todavía no está portada a GTK — usá la versión Tauri por ahora.".to_string());
                self.entries.guard().clear();
            }
            AppMsg::EntryActivatedIndex(idx) => {
                if let Some(row) = self.entries.get(idx as usize) {
                    if row.entry.is_dir {
                        let path = row.entry.path.clone();
                        self.navigate(path);
                    } else {
                        let _ = fs_ops::open_path(row.entry.path.clone());
                    }
                }
            }
            AppMsg::GoBack => {
                if let Some(prev) = self.back.pop() {
                    self.forward.push(self.current_path.clone());
                    self.load(&prev);
                }
            }
            AppMsg::GoForward => {
                if let Some(next) = self.forward.pop() {
                    self.back.push(self.current_path.clone());
                    self.load(&next);
                }
            }
            AppMsg::GoUp => {
                if let Some(parent) = std::path::Path::new(&self.current_path).parent() {
                    let parent = parent.to_string_lossy().to_string();
                    if !parent.is_empty() {
                        self.navigate(parent);
                    }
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
    fn navigate(&mut self, path: String) {
        if path == self.current_path {
            return;
        }
        let previous = self.current_path.clone();
        self.load(&path);
        if self.error.is_none() {
            self.back.push(previous);
            self.forward.clear();
        }
    }

    fn load(&mut self, path: &str) {
        match fs_ops::list_dir(path.to_string()) {
            Ok(list) => {
                self.current_path = path.to_string();
                self.error = None;
                let mut guard = self.entries.guard();
                guard.clear();
                for entry in list {
                    guard.push_back(entry);
                }
            }
            Err(e) => {
                self.error = Some(format!("No se pudo abrir '{path}': {e}"));
            }
        }
    }
}

fn main() {
    let app = RelmApp::new("com.explorador.gtk");
    app.run::<AppModel>(());
}
