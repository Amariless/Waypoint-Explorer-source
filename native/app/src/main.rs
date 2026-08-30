// Ventana real (no el piso de prueba anterior): barra lateral navegable a
// la izquierda + listado de archivos a la derecha, con un `Gtk::Paned` de
// verdad en el medio (arrastrable, a diferencia del ancho fijo que tiene
// hoy la barra lateral de la versión web — ver la conversación sobre la
// migración). Papelera todavía no tiene vista propia: por ahora muestra un
// aviso en vez de inventar contenido.
mod entry_row;
mod sidebar;
mod trash_row;

use entry_row::EntryRow;
use explorador_core::fs_ops::{self, TrashEntry};
use gtk::prelude::*;
use relm4::factory::FactoryVecDeque;
use relm4::prelude::*;
use sidebar::{SidebarModel, SidebarOutput};
use trash_row::{TrashRow, TrashRowOutput};

#[derive(PartialEq, Eq, Clone, Copy, Debug)]
enum Mode {
    Folder,
    Trash,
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
    // Menú de clic derecho: se arma UNA vez (no uno por fila) y se
    // reposiciona/rellena cada vez — `context_idx` es sobre qué fila del
    // listado actual se hizo clic derecho la última vez.
    context_popover: gtk::Popover,
    context_idx: Option<i32>,
    // Clon del mismo widget que ya tiene `entries` (GObject: clonarlo es
    // barato, es una referencia con conteo, no una copia de verdad) — así
    // `update()` puede preguntar "¿qué fila está seleccionada ahora?" para
    // Supr sin tener que ir arrastrando el índice a mano por mensajes.
    list_widget: gtk::ListBox,
    mode: Mode,
    trash_entries: FactoryVecDeque<TrashRow>,
}

#[derive(Debug)]
enum AppMsg {
    Navigate(String),
    OpenTrash,
    EntryActivatedIndex(i32),
    GoBack,
    GoForward,
    GoUp,
    ContextMenuAt(i32, f64, f64),
    ContextOpen,
    ContextCopyPath,
    ContextDelete,
    Refresh,
    DeleteSelected,
    RestoreTrashItem(TrashEntry),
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

            // Atajos globales de la ventana — Backspace/F5/Supr son los
            // mismos tres que ya tiene la versión web (goUp/refresh/
            // delete-a-la-papelera). Alt+flechas para atrás/adelante queda
            // para la próxima pasada.
            add_controller = gtk::EventControllerKey {
                connect_key_pressed[sender] => move |_, key, _, _| {
                    use gtk::gdk::Key;
                    match key {
                        Key::BackSpace => { sender.input(AppMsg::GoUp); gtk::glib::Propagation::Stop }
                        Key::F5 => { sender.input(AppMsg::Refresh); gtk::glib::Propagation::Stop }
                        Key::Delete => { sender.input(AppMsg::DeleteSelected); gtk::glib::Propagation::Stop }
                        _ => gtk::glib::Propagation::Proceed,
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
                        #[watch]
                        set_visible: model.mode == Mode::Folder,

                        #[local_ref]
                        entry_list -> gtk::ListBox {
                            connect_row_activated[sender] => move |_, row| {
                                sender.input(AppMsg::EntryActivatedIndex(row.index()));
                            },
                            add_controller = gtk::GestureClick {
                                set_button: 3,
                                connect_pressed[sender] => move |gesture, _, x, y| {
                                    let Some(list) = gesture.widget().and_then(|w| w.downcast::<gtk::ListBox>().ok()) else { return };
                                    let Some(row) = list.row_at_y(y as i32) else { return };
                                    sender.input(AppMsg::ContextMenuAt(row.index(), x, y));
                                }
                            }
                        }
                    },

                    gtk::ScrolledWindow {
                        set_vexpand: true,
                        #[watch]
                        set_visible: model.mode == Mode::Trash,

                        #[local_ref]
                        trash_list -> gtk::ListBox {}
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

        let entries: FactoryVecDeque<EntryRow> = FactoryVecDeque::builder().launch(gtk::ListBox::new()).detach();
        let trash_entries: FactoryVecDeque<TrashRow> = FactoryVecDeque::builder()
            .launch(gtk::ListBox::new())
            .forward(sender.input_sender(), |out| match out {
                TrashRowOutput::Restore(entry) => AppMsg::RestoreTrashItem(entry),
            });
        let context_popover = gtk::Popover::new();
        context_popover.set_has_arrow(true);
        let list_widget: gtk::ListBox = entries.widget().clone();

        let mut model = AppModel {
            sidebar,
            entries,
            current_path: home.clone(),
            error: None,
            back: Vec::new(),
            forward: Vec::new(),
            context_popover,
            context_idx: None,
            list_widget,
            mode: Mode::Folder,
            trash_entries,
        };
        model.load(&home);

        let entry_list = model.entries.widget();
        let trash_list = model.trash_entries.widget();
        let widgets = view_output!();

        // El popover se arma acá (a mano, no en el view! declarativo — no
        // hace falta que se reconstruya en cada render) y queda pegado al
        // propio listado: `set_pointing_to` con la posición del clic lo
        // hace aparecer justo donde se hizo clic derecho, como cualquier
        // menú contextual de verdad.
        model.context_popover.set_parent(entry_list);
        let menu_box = gtk::Box::new(gtk::Orientation::Vertical, 2);
        menu_box.set_margin_top(4);
        menu_box.set_margin_bottom(4);
        menu_box.set_margin_start(4);
        menu_box.set_margin_end(4);
        model.context_popover.set_child(Some(&menu_box));

        let mk_item = |label: &str, css: &[&str]| {
            let btn = gtk::Button::builder().label(label).build();
            btn.add_css_class("flat");
            for c in css {
                btn.add_css_class(c);
            }
            btn.set_halign(gtk::Align::Fill);
            btn.child().unwrap().set_halign(gtk::Align::Start);
            btn
        };
        let open_btn = mk_item("Abrir", &[]);
        let copy_btn = mk_item("Copiar ruta", &[]);
        let delete_btn = mk_item("Eliminar (a la papelera)", &["destructive-action"]);
        menu_box.append(&open_btn);
        menu_box.append(&copy_btn);
        menu_box.append(&delete_btn);

        let popover_ref = model.context_popover.clone();
        let s = sender.clone();
        open_btn.connect_clicked(move |_| {
            popover_ref.popdown();
            s.input(AppMsg::ContextOpen);
        });
        let popover_ref = model.context_popover.clone();
        let s = sender.clone();
        copy_btn.connect_clicked(move |_| {
            popover_ref.popdown();
            s.input(AppMsg::ContextCopyPath);
        });
        let popover_ref = model.context_popover.clone();
        let s = sender.clone();
        delete_btn.connect_clicked(move |_| {
            popover_ref.popdown();
            s.input(AppMsg::ContextDelete);
        });

        ComponentParts { model, widgets }
    }

    fn update(&mut self, msg: Self::Input, _sender: ComponentSender<Self>) {
        match msg {
            AppMsg::Navigate(path) => self.navigate(path),
            AppMsg::OpenTrash => {
                self.mode = Mode::Trash;
                self.current_path = "Papelera".to_string();
                self.reload_trash();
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
            AppMsg::ContextMenuAt(idx, x, y) => {
                self.context_idx = Some(idx);
                let rect = gtk::gdk::Rectangle::new(x as i32, y as i32, 1, 1);
                self.context_popover.set_pointing_to(Some(&rect));
                self.context_popover.popup();
            }
            AppMsg::ContextOpen => {
                if let Some(entry) = self.context_entry() {
                    if entry.is_dir {
                        self.navigate(entry.path);
                    } else {
                        let _ = fs_ops::open_path(entry.path);
                    }
                }
            }
            AppMsg::ContextCopyPath => {
                if let Some(entry) = self.context_entry() {
                    if let Some(display) = gtk::gdk::Display::default() {
                        display.clipboard().set_text(&entry.path);
                    }
                }
            }
            AppMsg::ContextDelete => {
                if let Some(entry) = self.context_entry() {
                    self.delete_paths(vec![entry.path]);
                }
            }
            AppMsg::Refresh => {
                let path = self.current_path.clone();
                self.load(&path);
            }
            AppMsg::DeleteSelected => {
                if let Some(row) = self.list_widget.selected_row() {
                    if let Some(entry) = self.entries.get(row.index() as usize).map(|r| r.entry.path.clone()) {
                        self.delete_paths(vec![entry]);
                    }
                }
            }
            AppMsg::RestoreTrashItem(entry) => {
                if let Err(e) = fs_ops::restore_trash_item(entry.name, entry.original_path) {
                    self.error = Some(format!("No se pudo restaurar: {e}"));
                }
                self.reload_trash();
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

    fn delete_paths(&mut self, paths: Vec<String>) {
        if let Err(e) = fs_ops::delete_to_trash(paths) {
            self.error = Some(format!("No se pudo eliminar: {e}"));
        } else {
            let path = self.current_path.clone();
            self.load(&path);
        }
    }

    fn context_entry(&self) -> Option<fs_ops::EntryMeta> {
        let idx = self.context_idx?;
        self.entries.get(idx as usize).map(|row| row.entry.clone())
    }

    fn load(&mut self, path: &str) {
        self.mode = Mode::Folder;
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

fn main() {
    let app = RelmApp::new("com.explorador.gtk");
    app.run::<AppModel>(());
}
