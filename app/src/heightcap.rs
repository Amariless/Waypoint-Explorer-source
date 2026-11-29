//! Tope de alto para las casillas de la cuadrícula. Se vio una vez (carpeta de música, sin forma
//! de repetirlo) que las casillas salían muchísimo más altas que el ícono y el nombre; con este
//! tope no pueden pasarse de eso, y el caso queda anotado para encontrar la causa.
use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;

type Cap = Box<dyn Fn() -> i32>;
type Report = Box<dyn Fn(&gtk::Widget, i32)>;

mod imp {
    use super::*;
    use std::cell::RefCell;

    #[derive(Default)]
    pub struct CapLayout {
        pub cap: RefCell<Option<Cap>>,
        pub report: RefCell<Option<Report>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for CapLayout {
        const NAME: &'static str = "WaypointCapLayout";
        type Type = super::CapLayout;
        type ParentType = gtk::LayoutManager;
    }

    impl ObjectImpl for CapLayout {}

    impl LayoutManagerImpl for CapLayout {
        fn request_mode(&self, widget: &gtk::Widget) -> gtk::SizeRequestMode {
            widget.first_child().map(|c| c.request_mode()).unwrap_or(gtk::SizeRequestMode::ConstantSize)
        }

        fn measure(&self, widget: &gtk::Widget, orientation: gtk::Orientation, for_size: i32) -> (i32, i32, i32, i32) {
            let Some(child) = widget.first_child().filter(|c| c.should_layout()) else { return (0, 0, -1, -1) };
            let (mut min, mut nat, _, _) = child.measure(orientation, for_size);
            if orientation == gtk::Orientation::Vertical {
                let cap = self.cap.borrow().as_ref().map(|f| f()).unwrap_or(i32::MAX);
                if nat > cap {
                    if let Some(report) = self.report.borrow().as_ref() {
                        report(&child, for_size);
                    }
                    min = min.min(cap);
                    nat = cap;
                }
            }
            (min, nat, -1, -1)
        }

        fn allocate(&self, widget: &gtk::Widget, width: i32, height: i32, baseline: i32) {
            if let Some(child) = widget.first_child().filter(|c| c.should_layout()) {
                child.allocate(width, height, baseline, None);
            }
        }
    }
}

glib::wrapper! {
    pub struct CapLayout(ObjectSubclass<imp::CapLayout>)
        @extends gtk::LayoutManager;
}

/// Envuelve `child` en una caja que nunca pide más alto que `cap()`. Cuando el tope actúa se
/// llama a `report` con el hijo y el ancho para el que se midió.
pub fn capped(child: &impl IsA<gtk::Widget>, cap: impl Fn() -> i32 + 'static, report: impl Fn(&gtk::Widget, i32) + 'static) -> gtk::Box {
    let layout: CapLayout = glib::Object::new();
    layout.imp().cap.replace(Some(Box::new(cap)));
    layout.imp().report.replace(Some(Box::new(report)));
    let outer = gtk::Box::new(gtk::Orientation::Vertical, 0);
    outer.append(child);
    outer.set_layout_manager(Some(layout));
    outer.set_overflow(gtk::Overflow::Hidden);
    outer
}

/// Anota (una sola vez por ejecución) las medidas de la casilla que quiso salir demasiado alta.
pub fn log_tall_cell(cell: &gtk::Widget, for_width: i32, name: &str, icon_size: i32) {
    use std::sync::atomic::{AtomicBool, Ordering};
    static DONE: AtomicBool = AtomicBool::new(false);
    if DONE.swap(true, Ordering::Relaxed) {
        return;
    }
    let mut lines = vec![format!("casilla demasiado alta: «{name}», ícono {icon_size} px, ancho medido {for_width}")];
    fn walk(w: &gtk::Widget, depth: usize, lines: &mut Vec<String>) {
        let (min, nat, _, _) = w.measure(gtk::Orientation::Vertical, -1);
        let (wmin, wnat, _, _) = w.measure(gtk::Orientation::Horizontal, -1);
        lines.push(format!("{}{} alto {min}/{nat} ancho {wmin}/{wnat} {:?}", "  ".repeat(depth), w.type_().name(), w.css_classes()));
        let mut c = w.first_child();
        while let Some(child) = c {
            walk(&child, depth + 1, lines);
            c = child.next_sibling();
        }
    }
    let (cell, lines_path) = (cell.clone(), waypoint_core::sidecar::data_dir().join("tall-cell.log"));
    // Fuera de la medición en curso: medir de nuevo desde adentro no está permitido.
    glib::idle_add_local_once(move || {
        walk(&cell, 0, &mut lines);
        let _ = std::fs::write(lines_path, lines.join("\n"));
    });
}
