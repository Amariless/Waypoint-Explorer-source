// Sonda de layout: replica EXACTA de la celda de grilla de la app
// (FlowBox homogéneo + Box celda + label con width_chars/max_width_chars/
// wrap/lines) y mide los anchos ASIGNADOS de cada label en tres tamaños de
// ventana, para diagnosticar "los nombres cambian renglones al redimensionar
// (uno por fila)". Correr: cargo run -p waypoint-explorer --example grid_probe
use gtk::prelude::*;

const GRID_SPACING: i32 = 6;
const GRID_MARGIN: i32 = 24;

fn main() {
    let app = gtk::Application::builder().application_id("com.waypoint.explorer.probe").build();
    app.connect_activate(build_ui);
    app.run();
}

fn build_ui(app: &gtk::Application) {
    let win = gtk::ApplicationWindow::builder()
        .application(app)
        .default_width(2500)
        .default_height(600)
        .build();

    let sc = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vexpand(true)
        .build();
    win.set_child(Some(&sc));

    let flow = gtk::FlowBox::builder()
        .homogeneous(true)
        .min_children_per_line(1)
        .max_children_per_line(64)
        .halign(gtk::Align::Fill)
        .valign(gtk::Align::Start)
        .row_spacing(GRID_SPACING as u32)
        .column_spacing(GRID_SPACING as u32)
        .margin_start(GRID_MARGIN)
        .margin_end(GRID_MARGIN)
        .margin_top(12)
        .margin_bottom(16)
        .build();
    sc.set_child(Some(&flow));

    let names = [
        "AR",
        "Semillero",
        "terminados",
        "2_Instrucciones de Entrega_PA - montaje_Espacios larguisimo.txt",
        "in rainbows.png",
        "Resolveume Alley.desktop",
        "documento_con_un_nombre_largo_estelo.docx",
        "Carpeta de cosas varias sin fin",
        "x",
    ];
    let labels: Vec<gtk::Label> = names
        .iter()
        .map(|name| {
            let cell = gtk::Box::builder()
                .orientation(gtk::Orientation::Vertical)
                .spacing(4)
                .width_request(128)
                .halign(gtk::Align::Fill)
                .valign(gtk::Align::Fill)
                .build();
            let img = gtk::Box::builder().width_request(64).height_request(64).build();
            cell.append(&img);
            let lbl = gtk::Label::builder()
                .label(*name)
                .wrap(true)
                .wrap_mode(gtk::pango::WrapMode::WordChar)
                .lines(3)
                .width_chars(14)
                .max_width_chars(14)
                .ellipsize(gtk::pango::EllipsizeMode::End)
                .halign(gtk::Align::Center)
                .valign(gtk::Align::Start)
                .justify(gtk::Justification::Center)
                .build();
            cell.append(&lbl);
            flow.append(&cell);
            lbl
        })
        .collect();

    let last_cols = std::rc::Rc::new(std::cell::Cell::new(0u32));
    {
        let last_cols = last_cols.clone();
        flow.add_tick_callback(move |flow, _clock| {
            let avail = flow.width();
            if avail <= 0 {
                return gtk::glib::ControlFlow::Continue;
            }
            let Some(first) = flow.first_child() else {
                return gtk::glib::ControlFlow::Continue;
            };
            let (_, nat, _, _) = first.measure(gtk::Orientation::Horizontal, -1);
            if nat <= 0 {
                return gtk::glib::ControlFlow::Continue;
            }
            let cols = ((avail - 2 * GRID_MARGIN + GRID_SPACING) / (nat + GRID_SPACING)).max(1) as u32;
            if cols != last_cols.get() {
                last_cols.set(cols);
                println!("  [tick] avail={avail} nat={nat} cols={cols}");
                flow.set_max_children_per_line(cols);
            }
            gtk::glib::ControlFlow::Continue
        });
    }

    let report = {
        let labels = labels.clone();
        let flow = flow.clone();
        move |tag: &str| {
            let widths: Vec<i32> = labels.iter().map(|l| l.width()).collect();
            println!("[{tag}] flow={} labels={:?}", flow.width(), widths);
        }
    };

    let width: i32 = std::env::var("PROBE_W").ok().and_then(|a| a.parse().ok()).unwrap_or(2500);
    win.set_default_size(width, 600);
    let report2 = report;
    gtk::glib::timeout_add_local_once(std::time::Duration::from_millis(700), move || {
        report2(&format!("{width}px"));
    });
    gtk::glib::timeout_add_local_once(std::time::Duration::from_millis(1300), || {
        std::process::exit(0);
    });

    win.present();
}
