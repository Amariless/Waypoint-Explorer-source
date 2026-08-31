// Panel secundario de pantalla dividida — navegación básica e
// independiente del panel principal (path/atrás/subir, doble clic para
// entrar/abrir), reusando la MISMA fila de factory que el panel principal
// (entry_row.rs — así el arrastre y el ícono real ya vienen gratis). A
// propósito NO tiene el menú contextual completo del panel principal
// (renombrar, notas, compartir...) — es un panel para navegar y
// arrastrar/soltar entre las dos carpetas, no una segunda copia 1:1 de
// toda la barra de herramientas.
use entry_row::EntryRow;
use explorador_core::fs_ops;
use gtk::prelude::*;
use relm4::factory::FactoryVecDeque;
use relm4::prelude::*;

use crate::entry_row;

pub struct SplitPaneModel {
    current_path: String,
    back: Vec<String>,
    error: Option<String>,
    entries: FactoryVecDeque<EntryRow>,
    // Fijo, sin cabecera/resize propios acá (este panel es chico y no
    // tiene la fila de columnas del principal) — solo hace falta para
    // que EntryRow tenga algo que leer al construirse.
    column_widths: entry_row::ColumnWidths,
}

#[derive(Debug)]
pub enum SplitPaneMsg {
    Navigate(String),
    GoBack,
    GoUp,
    EntryActivated(i32),
    Dropped(String),
    Refresh,
}

#[relm4::component(pub)]
impl SimpleComponent for SplitPaneModel {
    type Init = String;
    type Input = SplitPaneMsg;
    type Output = ();

    view! {
        #[root]
        gtk::Box {
            set_orientation: gtk::Orientation::Vertical,

            gtk::Box {
                set_orientation: gtk::Orientation::Horizontal,
                set_spacing: 4,
                set_margin_all: 4,

                gtk::Button {
                    set_icon_name: "go-previous",
                    #[watch]
                    set_sensitive: !model.back.is_empty(),
                    connect_clicked[sender] => move |_| sender.input(SplitPaneMsg::GoBack),
                },
                gtk::Button {
                    set_icon_name: "go-up",
                    connect_clicked[sender] => move |_| sender.input(SplitPaneMsg::GoUp),
                },
                gtk::Label {
                    #[watch]
                    set_label: model.error.as_deref().unwrap_or(&model.current_path),
                    set_ellipsize: gtk::pango::EllipsizeMode::Middle,
                    set_hexpand: true,
                    set_halign: gtk::Align::Start,
                    set_margin_start: 6,
                },
            },

            gtk::ScrolledWindow {
                set_vexpand: true,

                #[local_ref]
                entry_list -> gtk::ListBox {
                    connect_row_activated[sender] => move |_, row| {
                        sender.input(SplitPaneMsg::EntryActivated(row.index()));
                    },
                    // Soltar acá (desde el panel principal, o desde este
                    // mismo panel arrastrando entre dos subcarpetas) mueve
                    // el archivo a la carpeta que este panel esté mostrando
                    // ahora — mismo criterio que ya usa la barra lateral.
                    add_controller = gtk::DropTarget {
                        set_actions: gtk::gdk::DragAction::MOVE,
                        set_types: &[gtk::glib::types::Type::STRING],
                        connect_drop[sender] => move |_, value, _, _| {
                            let Ok(path) = value.get::<String>() else { return false };
                            sender.input(SplitPaneMsg::Dropped(path));
                            true
                        }
                    }
                }
            }
        }
    }

    fn init(home: Self::Init, root: Self::Root, sender: ComponentSender<Self>) -> ComponentParts<Self> {
        let entries: FactoryVecDeque<EntryRow> = FactoryVecDeque::builder().launch(gtk::ListBox::new()).detach();
        let column_widths: entry_row::ColumnWidths = std::rc::Rc::new(std::cell::Cell::new((140, 110, 80)));
        let mut model = SplitPaneModel { current_path: home.clone(), back: Vec::new(), error: None, entries, column_widths };
        model.load(&home);

        let entry_list = model.entries.widget();
        let widgets = view_output!();
        ComponentParts { model, widgets }
    }

    fn update(&mut self, msg: Self::Input, _sender: ComponentSender<Self>) {
        match msg {
            SplitPaneMsg::Navigate(path) => {
                let prev = self.current_path.clone();
                self.load(&path);
                if self.error.is_none() {
                    self.back.push(prev);
                }
            }
            SplitPaneMsg::GoBack => {
                if let Some(p) = self.back.pop() {
                    self.load(&p);
                }
            }
            SplitPaneMsg::GoUp => {
                if let Some(parent) = std::path::Path::new(&self.current_path).parent() {
                    let parent = parent.to_string_lossy().to_string();
                    if !parent.is_empty() {
                        let prev = self.current_path.clone();
                        self.load(&parent);
                        if self.error.is_none() {
                            self.back.push(prev);
                        }
                    }
                }
            }
            SplitPaneMsg::EntryActivated(idx) => {
                if let Some(row) = self.entries.get(idx as usize) {
                    if row.entry.is_dir {
                        let path = row.entry.path.clone();
                        let prev = self.current_path.clone();
                        self.load(&path);
                        if self.error.is_none() {
                            self.back.push(prev);
                        }
                    } else {
                        let _ = fs_ops::open_path(row.entry.path.clone());
                    }
                }
            }
            SplitPaneMsg::Dropped(path) => {
                let dest = self.current_path.clone();
                let paths: Vec<String> = path.split('\n').map(str::to_string).collect();
                if fs_ops::move_paths(paths, dest).is_ok() {
                    let cur = self.current_path.clone();
                    self.load(&cur);
                }
            }
            SplitPaneMsg::Refresh => {
                let cur = self.current_path.clone();
                self.load(&cur);
            }
        }
    }
}

impl SplitPaneModel {
    fn load(&mut self, path: &str) {
        match fs_ops::list_dir(path.to_string()) {
            Ok(list) => {
                self.current_path = path.to_string();
                self.error = None;
                let mut guard = self.entries.guard();
                guard.clear();
                for entry in list {
                    if !entry.dotfile_hidden && !entry.app_hidden {
                        guard.push_back(entry_row::EntryInit { entry, secondary_count: 0, column_widths: self.column_widths.clone(), icon_size: 20 });
                    }
                }
            }
            Err(e) => {
                self.error = Some(format!("No se pudo abrir '{path}': {e}"));
            }
        }
    }
}
