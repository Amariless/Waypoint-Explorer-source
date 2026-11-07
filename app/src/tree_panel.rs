// Panel "Carpetas" (F7): árbol de carpetas expandible a la izquierda de la lista, como el de Dolphin.
// GtkListView sobre un GtkTreeListModel: los hijos de cada carpeta se leen recién cuando se abre.
use gtk::glib;
use gtk::prelude::*;
use std::cell::Cell;
use std::rc::Rc;

mod imp {
    use super::*;
    use glib::subclass::prelude::*;
    use std::cell::RefCell;

    #[derive(Default)]
    pub struct TreeNode {
        pub path: RefCell<String>,
        pub name: RefCell<String>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for TreeNode {
        const NAME: &'static str = "WaypointTreeNode";
        type Type = super::TreeNode;
    }

    impl ObjectImpl for TreeNode {}
}

glib::wrapper! {
    pub struct TreeNode(ObjectSubclass<imp::TreeNode>);
}

impl TreeNode {
    fn new(path: &str, name: &str) -> Self {
        let o: Self = glib::Object::new();
        let i = glib::subclass::prelude::ObjectSubclassIsExt::imp(&o);
        *i.path.borrow_mut() = path.to_string();
        *i.name.borrow_mut() = name.to_string();
        o
    }
    fn path(&self) -> String {
        glib::subclass::prelude::ObjectSubclassIsExt::imp(self).path.borrow().clone()
    }
    fn name(&self) -> String {
        glib::subclass::prelude::ObjectSubclassIsExt::imp(self).name.borrow().clone()
    }
}

fn children_of(path: &str) -> Option<gtk::gio::ListStore> {
    let rd = std::fs::read_dir(path).ok()?;
    let mut dirs: Vec<(String, String)> = rd
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            (!name.starts_with('.')).then(|| (name, e.path().to_string_lossy().to_string()))
        })
        .collect();
    if dirs.is_empty() {
        return None;
    }
    dirs.sort_by(|a, b| waypoint_core::fs_ops::natural_cmp(&a.0, &b.0));
    let store = gtk::gio::ListStore::new::<TreeNode>();
    for (name, p) in dirs {
        store.append(&TreeNode::new(&p, &name));
    }
    Some(store)
}

pub struct TreePanel {
    pub root: gtk::Box,
    model: gtk::TreeListModel,
    selection: gtk::SingleSelection,
    list: gtk::ListView,
    /// Mientras se sincroniza la selección por código, no se navega.
    syncing: Rc<Cell<bool>>,
}

impl TreePanel {
    pub fn new(on_open: impl Fn(String) + 'static) -> Self {
        let home = std::env::var("HOME").unwrap_or_else(|_| "/".to_string());
        let roots = gtk::gio::ListStore::new::<TreeNode>();
        roots.append(&TreeNode::new(&home, crate::i18n::tr("Inicio")));
        roots.append(&TreeNode::new("/", crate::i18n::tr("Sistema de archivos")));
        let model = gtk::TreeListModel::new(roots, false, false, |obj| {
            let node = obj.downcast_ref::<TreeNode>()?;
            children_of(&node.path()).map(|s| s.upcast())
        });
        let selection = gtk::SingleSelection::new(Some(model.clone()));
        selection.set_autoselect(false);
        selection.set_can_unselect(true);
        selection.set_selected(gtk::INVALID_LIST_POSITION);

        let factory = gtk::SignalListItemFactory::new();
        factory.connect_setup(|_, item| {
            let item = item.downcast_ref::<gtk::ListItem>().unwrap();
            let expander = gtk::TreeExpander::new();
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
            row.append(&gtk::Image::from_icon_name("folder-symbolic"));
            let label = gtk::Label::new(None);
            label.set_xalign(0.0);
            label.set_ellipsize(gtk::pango::EllipsizeMode::End);
            row.append(&label);
            expander.set_child(Some(&row));
            item.set_child(Some(&expander));
        });
        factory.connect_bind(|_, item| {
            let item = item.downcast_ref::<gtk::ListItem>().unwrap();
            let Some(tree_row) = item.item().and_downcast::<gtk::TreeListRow>() else { return };
            let Some(expander) = item.child().and_downcast::<gtk::TreeExpander>() else { return };
            expander.set_list_row(Some(&tree_row));
            if let (Some(node), Some(row)) = (tree_row.item().and_downcast::<TreeNode>(), expander.child().and_downcast::<gtk::Box>()) {
                if let Some(label) = row.last_child().and_downcast::<gtk::Label>() {
                    label.set_label(&node.name());
                }
                row.set_tooltip_text(Some(&node.path()));
            }
        });
        let list = gtk::ListView::new(Some(selection.clone()), Some(factory));
        list.set_single_click_activate(true);
        list.add_css_class("navigation-sidebar");
        let on_open = Rc::new(on_open);
        {
            let model = model.clone();
            list.connect_activate(move |_, pos| {
                if let Some(node) = model.row(pos).and_then(|r| r.item()).and_downcast::<TreeNode>() {
                    on_open(node.path());
                }
            });
        }
        let scroll = gtk::ScrolledWindow::new();
        scroll.set_vexpand(true);
        scroll.set_hscrollbar_policy(gtk::PolicyType::Automatic);
        scroll.set_child(Some(&list));
        let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
        root.set_width_request(230);
        let title = gtk::Label::new(Some(crate::i18n::tr("Carpetas")));
        title.add_css_class("heading");
        title.set_xalign(0.0);
        title.set_margin_start(12);
        title.set_margin_top(10);
        title.set_margin_bottom(6);
        root.append(&title);
        root.append(&scroll);
        Self { root, model, selection, list, syncing: Rc::new(Cell::new(false)) }
    }

    /// Abre los niveles que hagan falta hasta `path` y lo deja marcado.
    pub fn reveal(&self, path: &str) {
        if !path.starts_with('/') {
            self.selection.set_selected(gtk::INVALID_LIST_POSITION);
            return;
        }
        self.syncing.set(true);
        let mut guard = 0;
        'outer: while guard < 200 {
            guard += 1;
            for i in 0..self.model.n_items() {
                let Some(row) = self.model.row(i) else { continue };
                let Some(node) = row.item().and_downcast::<TreeNode>() else { continue };
                let np = node.path();
                if np == path {
                    self.selection.set_selected(i);
                    self.list.scroll_to(i, gtk::ListScrollFlags::NONE, None);
                    break 'outer;
                }
                let prefix = if np == "/" { "/".to_string() } else { format!("{np}/") };
                if path.starts_with(&prefix) && !row.is_expanded() && row.is_expandable() {
                    row.set_expanded(true);
                    continue 'outer;
                }
            }
            break;
        }
        self.syncing.set(false);
    }
}
