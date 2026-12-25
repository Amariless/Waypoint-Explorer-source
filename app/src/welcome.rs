// Bienvenida: cuatro pasos con elecciones reales (idioma, claro/oscuro, lista o cuadrícula, explorador
// predeterminado). Cada elección se aplica al momento, así que la propia ventana ya se ve con lo
// elegido. Sale sola la primera vez (pref `welcome_seen`) y se puede abrir de nuevo desde el menú
// «…» o la paleta de comandos. Omitir o cerrar deja lo que ya se haya elegido.
use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk::prelude::*;
use relm4::gtk;

use crate::i18n::tr;
use crate::preferences;

/// Lo que la ventana le pide a la ventana principal (que es quien guarda y aplica el estado).
#[derive(Clone)]
pub struct Callbacks {
    pub on_theme: Rc<dyn Fn(String)>,
    pub on_grid: Rc<dyn Fn(bool)>,
    pub on_simple: Rc<dyn Fn(bool)>,
    /// Al cerrar la bienvenida. `true` si se cambió el idioma (hay que reabrir para verlo).
    pub on_icons: Rc<dyn Fn()>,
    pub on_close: Rc<dyn Fn(bool)>,
}

const STEPS: usize = 5;

thread_local! {
    static CHECKED: Cell<bool> = const { Cell::new(false) };
}

/// Primer arranque: abre la bienvenida una sola vez por proceso, con la ventana ya a la vista.
pub fn open_on_first_run(sender: &relm4::ComponentSender<crate::AppModel>) {
    if CHECKED.with(|c| c.replace(true)) || preferences::load().welcome_seen != Some(false) {
        return;
    }
    let sender = sender.clone();
    gtk::glib::timeout_add_local_once(std::time::Duration::from_millis(700), move || {
        sender.input(crate::AppMsg::OpenWelcome);
    });
}

/// Al terminar, el panel lateral tiene que verse abierto: es lo primero que se mira para ubicarse.
pub fn show_sidebar(content_paned: &gtk::Paned) {
    let mut node = content_paned.parent();
    while let Some(w) = node {
        if let Some(paned) = w.downcast_ref::<gtk::Paned>() {
            if paned.has_css_class("sidebar-paned") {
                if paned.position() < 150 {
                    paned.set_position(220);
                }
                return;
            }
        }
        node = w.parent();
    }
}

struct State {
    step: Cell<usize>,
    language: RefCell<String>,
    language_changed: Cell<bool>,
    theme: RefCell<String>,
    grid: Cell<bool>,
    simple: Cell<bool>,
    make_default: Cell<bool>,
    meta_e: Cell<bool>,
    error: RefCell<String>,
    previews: RefCell<Vec<gtk::DrawingArea>>,
    done: Cell<bool>,
}

pub fn show(host: &gtk::Box, cb: Callbacks) {
    let p = preferences::load();
    let state = Rc::new(State {
        // WAYPOINT_WELCOME_STEP: solo para pruebas (abrir en un paso concreto).
        step: Cell::new(std::env::var("WAYPOINT_WELCOME_STEP").ok().and_then(|v| v.parse().ok()).unwrap_or(0)),
        language: RefCell::new(if p.language.is_empty() { "auto".to_string() } else { p.language.clone() }),
        language_changed: Cell::new(false),
        theme: RefCell::new(if p.theme.is_empty() { "system".to_string() } else { p.theme.clone() }),
        grid: Cell::new(p.view_mode == "grid"),
        simple: Cell::new(p.simple_mode),
        make_default: Cell::new(waypoint_core::default_app::is_waypoint_default()),
        meta_e: Cell::new(false),
        error: RefCell::new(String::new()),
        previews: RefCell::new(Vec::new()),
        done: Cell::new(false),
    });

    // La bienvenida vive DENTRO de la ventana principal (sobre el contenido, bajo la barra de titulo):
    // la ventana se puede mover, minimizar y cerrar en todos los pasos.
    while let Some(child) = host.first_child() {
        host.remove(&child);
    }
    host.add_css_class("welcome-window");
    let root = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    root.set_hexpand(true);
    root.set_vexpand(true);
    host.append(&root);
    host.set_visible(true);
    let close: Rc<dyn Fn()> = {
        let (host, state, cb) = (host.clone(), state.clone(), cb.clone());
        Rc::new(move || {
            if !state.done.replace(true) {
                let mut p = preferences::load();
                p.welcome_seen = Some(true);
                preferences::save(&p);
                host.set_visible(false);
                (cb.on_close)(state.language_changed.get());
            }
        })
    };

    let build: Rc<RefCell<Option<Rc<dyn Fn()>>>> = Rc::new(RefCell::new(None));
    let rebuild: Rc<dyn Fn()> = {
        let (root, state, cb, close, build) = (root.clone(), state.clone(), cb.clone(), close.clone(), build.clone());
        Rc::new(move || {
            while let Some(child) = root.first_child() {
                root.remove(&child);
            }
            state.previews.borrow_mut().clear();
            let again = build.borrow().clone().expect("rebuild listo");
            root.append(&scrolls_if_short(&brand_panel(&state)));
            root.append(&content_panel(&close, &state, &cb, again));
            crate::a11y::label_icon_buttons(&root);
        })
    };
    *build.borrow_mut() = Some(rebuild.clone());
    rebuild();

}

/// En una pantalla chica (o con la escala al 150 %) los pasos no entran: se desplazan y la barra de
/// «Siguiente» queda siempre a la vista.
fn scrolls_if_short(child: &impl IsA<gtk::Widget>) -> gtk::ScrolledWindow {
    let scroll = gtk::ScrolledWindow::new();
    scroll.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
    scroll.set_vexpand(true);
    scroll.set_child(Some(child));
    scroll
}

// ---------------------------------------------------------------- panel de marca

fn brand_panel(state: &Rc<State>) -> gtk::Box {
    let panel = gtk::Box::new(gtk::Orientation::Vertical, 0);
    panel.add_css_class("wp-brand");
    panel.set_width_request(232);

    if let Some(logo) = crate::app_icon::logo_texture() {
        let pic = gtk::Image::from_paintable(Some(&logo));
        pic.set_pixel_size(88);
        pic.set_halign(gtk::Align::Start);
        panel.append(&pic);
    }
    let name = gtk::Label::new(Some("Waypoint Explorer"));
    name.add_css_class("wp-name");
    name.set_xalign(0.0);
    name.set_margin_top(16);
    panel.append(&name);
    let tag = gtk::Label::new(Some(tr("Tus archivos, en orden.")));
    tag.add_css_class("dim-label");
    tag.set_xalign(0.0);
    tag.set_wrap(true);
    tag.set_margin_top(4);
    panel.append(&tag);

    let spacer = gtk::Box::new(gtk::Orientation::Vertical, 0);
    spacer.set_vexpand(true);
    panel.append(&spacer);

    for (i, label) in ["Idioma", "Aspecto", "Vista", "Íconos", "Predeterminado"].iter().enumerate() {
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        row.add_css_class("wp-step");
        if i == state.step.get() {
            row.add_css_class("current");
        } else if i < state.step.get() {
            row.add_css_class("done");
        }
        let dot = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        dot.add_css_class("wp-dot");
        dot.set_valign(gtk::Align::Center);
        row.append(&dot);
        let text = gtk::Label::new(Some(tr(label)));
        text.set_xalign(0.0);
        row.append(&text);
        panel.append(&row);
    }
    panel
}

// ---------------------------------------------------------------- panel de contenido

fn content_panel(close: &Rc<dyn Fn()>, state: &Rc<State>, cb: &Callbacks, rebuild: Rc<dyn Fn()>) -> gtk::Box {
    let panel = gtk::Box::new(gtk::Orientation::Vertical, 0);
    panel.set_hexpand(true);
    panel.add_css_class("wp-content");

    let stack = gtk::Stack::new();
    stack.set_vexpand(true);
    stack.set_transition_type(gtk::StackTransitionType::Crossfade);
    stack.set_transition_duration(150);
    stack.add_named(&language_page(state, cb, rebuild.clone()), Some("0"));
    stack.add_named(&theme_page(state, cb), Some("1"));
    stack.add_named(&view_page(state, cb), Some("2"));
    stack.add_named(&icons_page(cb), Some("3"));
    stack.add_named(&default_page(state), Some("4"));
    stack.set_visible_child_name(&state.step.get().to_string());
    panel.append(&scrolls_if_short(&stack));

    // Barra de abajo: Omitir a la izquierda, Atrás y Siguiente a la derecha.
    let bar = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    bar.add_css_class("wp-nav");
    let skip = gtk::Button::with_label(tr("Omitir"));
    skip.add_css_class("flat");
    let spacer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    spacer.set_hexpand(true);
    let back = gtk::Button::with_label(tr("Atrás"));
    back.add_css_class("flat");
    back.set_sensitive(state.step.get() > 0);
    let last = state.step.get() == STEPS - 1;
    let next = gtk::Button::with_label(tr(if last { "Terminar" } else { "Siguiente" }));
    next.add_css_class("suggested-action");
    bar.append(&skip);
    bar.append(&spacer);
    bar.append(&back);
    bar.append(&next);
    panel.append(&bar);
    {
        // Enter avanza; sin esto el foco quedaba en la barra de arriba, detras de la bienvenida.
        let next = next.clone();
        gtk::glib::idle_add_local_once(move || {
            next.grab_focus();
        });
    }

    {
        let close = close.clone();
        skip.connect_clicked(move |_| close());
    }
    {
        let (state, rebuild) = (state.clone(), rebuild.clone());
        back.connect_clicked(move |_| {
            state.step.set(state.step.get().saturating_sub(1));
            rebuild();
        });
    }
    {
        let (state, close, rebuild) = (state.clone(), close.clone(), rebuild);
        next.connect_clicked(move |_| {
            if state.step.get() + 1 < STEPS {
                state.step.set(state.step.get() + 1);
                rebuild();
                return;
            }
            // Último paso: aplicar lo del explorador predeterminado y cerrar.
            match apply_default(&state) {
                Ok(()) => close(),
                Err(e) => {
                    *state.error.borrow_mut() = e;
                    rebuild();
                }
            }
        });
    }
    panel
}

fn apply_default(state: &State) -> Result<(), String> {
    use waypoint_core::default_app;
    if !state.make_default.get() {
        return Ok(());
    }
    if !default_app::is_waypoint_default() {
        default_app::set_as_default_file_manager()?;
    }
    if state.meta_e.get() && !default_app::is_win_e_bound_to_waypoint() {
        default_app::take_over_win_e_shortcut()?;
    }
    Ok(())
}

fn page(title: &str, subtitle: Option<&str>) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
    b.add_css_class("wp-page");
    let t = gtk::Label::new(Some(title));
    t.add_css_class("wp-title");
    t.set_xalign(0.0);
    t.set_wrap(true);
    b.append(&t);
    if let Some(s) = subtitle {
        let l = gtk::Label::new(Some(s));
        l.add_css_class("dim-label");
        l.set_xalign(0.0);
        l.set_wrap(true);
        l.set_margin_top(4);
        b.append(&l);
    }
    let gap = gtk::Box::new(gtk::Orientation::Vertical, 0);
    gap.set_height_request(22);
    b.append(&gap);
    b
}

// ---------------------------------------------------------------- paso 1: idioma

fn language_page(state: &Rc<State>, _cb: &Callbacks, rebuild: Rc<dyn Fn()>) -> gtk::Box {
    let page = page(tr("Elige tu idioma"), None);
    let grid = gtk::Grid::new();
    grid.set_row_spacing(10);
    grid.set_column_spacing(10);
    grid.set_column_homogeneous(true);
    // «Automático (Español)»: el idioma que de verdad se va a usar, no una opción más de la lista.
    let detected = crate::i18n::LANGUAGES.iter().find(|(c, _)| *c == crate::i18n::detect()).map(|(_, n)| *n).unwrap_or("Español");
    let auto_label = format!("{} ({detected})", tr("Automático"));
    let options: Vec<(String, String)> = std::iter::once(("auto".to_string(), auto_label))
        .chain(crate::i18n::LANGUAGES.iter().map(|(c, n)| (c.to_string(), n.to_string())))
        .collect();
    let mut group: Option<gtk::ToggleButton> = None;
    for (i, (code, name)) in options.into_iter().enumerate() {
        let btn = gtk::ToggleButton::new();
        btn.add_css_class("wp-card");
        btn.add_css_class("wp-lang");
        let label = gtk::Label::new(Some(&name));
        label.set_xalign(0.0);
        label.add_css_class("wp-card-title");
        btn.set_child(Some(&label));
        match &group {
            Some(g) => btn.set_group(Some(g)),
            None => group = Some(btn.clone()),
        }
        btn.set_active(*state.language.borrow() == code);
        let (state, rebuild) = (state.clone(), rebuild.clone());
        btn.connect_toggled(move |b| {
            if !b.is_active() || *state.language.borrow() == code {
                return;
            }
            *state.language.borrow_mut() = code.clone();
            state.language_changed.set(true);
            crate::i18n::init(&code);
            let mut p = preferences::load();
            p.language = code.clone();
            preferences::save(&p);
            // La ventana se vuelve a armar en el idioma nuevo, en el mismo paso.
            rebuild_later(rebuild.clone());
        });
        grid.attach(&btn, (i % 2) as i32, (i / 2) as i32, 1, 1);
    }
    page.append(&grid);
    page
}

/// Rearmar dentro de un aviso de un botón destruiría el botón que lo está avisando.
fn rebuild_later(rebuild: Rc<dyn Fn()>) {
    gtk::glib::idle_add_local_once(move || rebuild());
}

// ---------------------------------------------------------------- paso 2: aspecto

fn theme_page(state: &Rc<State>, cb: &Callbacks) -> gtk::Box {
    let page = page(tr("Elige cómo se ve"), None);
    let row = gtk::Grid::new();
    row.set_column_spacing(12);
    row.set_row_spacing(12);
    row.set_column_homogeneous(true);
    let mut group: Option<gtk::ToggleButton> = None;
    for (n, (code, title, kind)) in [("light", "Claro", Preview::Light), ("dark", "Oscuro", Preview::Dark), ("system", "Como el sistema", Preview::System), ("colors", "Colores del sistema", Preview::Colors)].into_iter().enumerate() {
        let n = n as i32;
        let card = card(state, tr(title), kind);
        match &group {
            Some(g) => card.set_group(Some(g)),
            None => group = Some(card.clone()),
        }
        card.set_active(*state.theme.borrow() == code);
        let (state, cb) = (state.clone(), cb.clone());
        card.connect_toggled(move |b| {
            if !b.is_active() || *state.theme.borrow() == code {
                return;
            }
            *state.theme.borrow_mut() = code.to_string();
            (cb.on_theme)(code.to_string());
            // Las miniaturas de las demás páginas se repintan con la paleta nueva.
            let state = state.clone();
            gtk::glib::idle_add_local_once(move || {
                for area in state.previews.borrow().iter() {
                    area.queue_draw();
                }
            });
        });
        row.attach(&card, n % 2, n / 2, 1, 1);
    }
    page.append(&row);
    page
}

// ---------------------------------------------------------------- paso 3: vista

fn view_page(state: &Rc<State>, cb: &Callbacks) -> gtk::Box {
    let page = page(tr("Elige tu vista"), None);
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    row.set_homogeneous(true);
    let mut group: Option<gtk::ToggleButton> = None;
    for (grid, title, kind) in [(false, "Lista", Preview::List), (true, "Cuadrícula", Preview::Grid)] {
        let card = card(state, tr(title), kind);
        match &group {
            Some(g) => card.set_group(Some(g)),
            None => group = Some(card.clone()),
        }
        card.set_active(state.grid.get() == grid);
        let (state, cb) = (state.clone(), cb.clone());
        card.connect_toggled(move |b| {
            if !b.is_active() || state.grid.get() == grid {
                return;
            }
            state.grid.set(grid);
            (cb.on_grid)(grid);
        });
        row.append(&card);
    }
    page.append(&row);

    // Vista simple: interruptor aparte, con lo único que no se adivina por el nombre.
    let simple = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    simple.add_css_class("wp-option");
    let texts = gtk::Box::new(gtk::Orientation::Vertical, 2);
    texts.set_hexpand(true);
    let t = gtk::Label::new(Some(tr("Vista simple")));
    t.set_xalign(0.0);
    t.add_css_class("wp-card-title");
    let d = gtk::Label::new(Some(tr("Esconde las carpetas del sistema y muestra tus apps y juegos bajo Descargas.")));
    d.set_xalign(0.0);
    d.set_wrap(true);
    d.add_css_class("dim-label");
    texts.append(&t);
    texts.append(&d);
    let sw = gtk::Switch::new();
    sw.set_valign(gtk::Align::Center);
    sw.set_active(state.simple.get());
    {
        let (state, cb) = (state.clone(), cb.clone());
        sw.connect_active_notify(move |s| {
            if s.is_active() != state.simple.get() {
                state.simple.set(s.is_active());
                (cb.on_simple)(s.is_active());
            }
        });
    }
    simple.append(&texts);
    simple.append(&sw);
    simple.set_margin_top(16);
    page.append(&simple);
    page
}

// ---------------------------------------------------------------- paso 4: íconos

fn icons_page(cb: &Callbacks) -> gtk::Box {
    let page = page(tr("Elige tus íconos"), None);
    let scroll = gtk::ScrolledWindow::new();
    scroll.set_vexpand(true);
    scroll.set_hscrollbar_policy(gtk::PolicyType::Never);
    scroll.set_child(Some(&crate::icon_choice::build(cb.on_icons.clone())));
    page.append(&scroll);
    page
}

// ---------------------------------------------------------------- paso 5: explorador predeterminado

fn default_page(state: &Rc<State>) -> gtk::Box {
    let page = page(tr("¿Waypoint como tu explorador?"), Some(tr("Se aplica al terminar. Puedes cambiarlo después en Preferencias > Sistema.")));
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    row.set_homogeneous(true);
    let mut group: Option<gtk::ToggleButton> = None;
    for (yes, title, sub, kind) in [
        (true, "Sí, usar Waypoint", "Abre las carpetas desde otras apps.", Preview::Open),
        (false, "Ahora no", "Todo sigue como está.", Preview::Keep),
    ] {
        let card = card_with_sub(state, tr(title), Some(tr(sub)), kind);
        match &group {
            Some(g) => card.set_group(Some(g)),
            None => group = Some(card.clone()),
        }
        card.set_active(state.make_default.get() == yes);
        let state = state.clone();
        card.connect_toggled(move |b| {
            if b.is_active() {
                state.make_default.set(yes);
            }
        });
        row.append(&card);
    }
    page.append(&row);

    // Meta+E solo existe bajo KDE (lo asigna kglobalaccel).
    let kde = std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|d| d.to_uppercase().contains("KDE"));
    if kde {
        let line = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        line.add_css_class("wp-option");
        let t = gtk::Label::new(Some(tr("También con Meta+E")));
        t.set_xalign(0.0);
        t.set_hexpand(true);
        t.add_css_class("wp-card-title");
        let sw = gtk::Switch::new();
        sw.set_valign(gtk::Align::Center);
        sw.set_active(state.meta_e.get());
        let state2 = state.clone();
        sw.connect_active_notify(move |s| state2.meta_e.set(s.is_active()));
        line.append(&t);
        line.append(&sw);
        line.set_margin_top(16);
        page.append(&line);
    }
    let error = state.error.borrow().clone();
    if !error.is_empty() {
        let e = gtk::Label::new(Some(&crate::i18n::tr_dyn(&error)));
        e.add_css_class("wp-error");
        e.set_xalign(0.0);
        e.set_wrap(true);
        e.set_margin_top(12);
        page.append(&e);
    }
    page
}

// ---------------------------------------------------------------- tarjetas y miniaturas

#[derive(Clone, Copy)]
enum Preview {
    Light,
    Dark,
    System,
    Colors,
    List,
    Grid,
    Open,
    Keep,
}

fn card(state: &Rc<State>, title: &str, kind: Preview) -> gtk::ToggleButton {
    card_with_sub(state, title, None, kind)
}

fn card_with_sub(state: &Rc<State>, title: &str, sub: Option<&str>, kind: Preview) -> gtk::ToggleButton {
    let btn = gtk::ToggleButton::new();
    btn.add_css_class("wp-card");
    let inner = gtk::Box::new(gtk::Orientation::Vertical, 8);
    let area = gtk::DrawingArea::new();
    area.set_content_width(150);
    area.set_content_height(98);
    area.set_halign(gtk::Align::Center);
    area.set_draw_func(move |_, cr, w, h| draw_preview(cr, w as f64, h as f64, kind));
    state.previews.borrow_mut().push(area.clone());
    inner.append(&area);
    let t = gtk::Label::new(Some(title));
    t.add_css_class("wp-card-title");
    inner.append(&t);
    if let Some(sub) = sub {
        let s = gtk::Label::new(Some(sub));
        s.add_css_class("dim-label");
        s.set_wrap(true);
        s.set_justify(gtk::Justification::Center);
        s.set_max_width_chars(24);
        inner.append(&s);
    }
    btn.set_child(Some(&inner));
    btn
}

/// Colores de la paleta de DESIGN.md, en claro y en oscuro.
struct Pal {
    desk: (f64, f64, f64),
    paper: (f64, f64, f64),
    surface: (f64, f64, f64),
    hair: (f64, f64, f64),
    ink: (f64, f64, f64),
}

const ACCENT: (f64, f64, f64) = (0.153, 0.682, 0.925);

fn hex(h: u32) -> (f64, f64, f64) {
    (((h >> 16) & 255) as f64 / 255.0, ((h >> 8) & 255) as f64 / 255.0, (h & 255) as f64 / 255.0)
}

fn pal(dark: bool) -> Pal {
    if dark {
        Pal { desk: hex(0x25272a), paper: hex(0x2a2c31), surface: hex(0x303237), hair: hex(0x3d4046), ink: hex(0xb8bec7) }
    } else {
        Pal { desk: hex(0xedf0f3), paper: hex(0xffffff), surface: hex(0xf6f7f9), hair: hex(0xdce1e7), ink: hex(0x6b727c) }
    }
}

fn rrect(cr: &gtk::cairo::Context, x: f64, y: f64, w: f64, h: f64, r: f64) {
    let r = r.min(w / 2.0).min(h / 2.0);
    cr.new_sub_path();
    cr.arc(x + w - r, y + r, r, -std::f64::consts::FRAC_PI_2, 0.0);
    cr.arc(x + w - r, y + h - r, r, 0.0, std::f64::consts::FRAC_PI_2);
    cr.arc(x + r, y + h - r, r, std::f64::consts::FRAC_PI_2, std::f64::consts::PI);
    cr.arc(x + r, y + r, r, std::f64::consts::PI, 3.0 * std::f64::consts::FRAC_PI_2);
    cr.close_path();
}

fn fill(cr: &gtk::cairo::Context, c: (f64, f64, f64), alpha: f64) {
    cr.set_source_rgba(c.0, c.1, c.2, alpha);
    let _ = cr.fill();
}

fn draw_preview(cr: &gtk::cairo::Context, w: f64, h: f64, kind: Preview) {
    match kind {
        Preview::Light => window(cr, 0.0, 0.0, w, h, &pal(false), false),
        Preview::Dark => window(cr, 0.0, 0.0, w, h, &pal(true), false),
        Preview::Colors => {
            let dark = crate::preferences::theme_is_dark();
            let sys = crate::syscolors::read();
            let base = pal(dark);
            let c = |v: Option<crate::syscolors::Rgb>, d: (f64, f64, f64)| v.map(|(r, g, b)| (r as f64 / 255.0, g as f64 / 255.0, b as f64 / 255.0)).unwrap_or(d);
            let p = Pal { desk: c(sys.window.map(|w| crate::syscolors::mix(w, if dark { (0, 0, 0) } else { (128, 128, 128) }, 0.1)), base.desk), paper: c(sys.window, base.paper), surface: c(sys.window_alt, base.surface), hair: base.hair, ink: base.ink };
            window(cr, 0.0, 0.0, w, h, &p, false);
        }
        Preview::System => {
            // Mitad oscura, mitad clara.
            for (dark, x0, x1) in [(true, 0.0, w / 2.0), (false, w / 2.0, w)] {
                let _ = cr.save();
                cr.rectangle(x0, 0.0, x1 - x0, h);
                cr.clip();
                window(cr, 0.0, 0.0, w, h, &pal(dark), false);
                let _ = cr.restore();
            }
        }
        Preview::List => window(cr, 0.0, 0.0, w, h, &pal(crate::preferences::theme_is_dark()), false),
        Preview::Grid => window(cr, 0.0, 0.0, w, h, &pal(crate::preferences::theme_is_dark()), true),
        Preview::Open => {
            let dark = crate::preferences::theme_is_dark();
            window(cr, 0.0, 0.0, w, h, &pal(dark), false);
            // Sello de visto en la esquina: Waypoint queda como el explorador del sistema.
            let (cx, cy) = (w - 22.0, h - 20.0);
            cr.arc(cx, cy, 15.0, 0.0, std::f64::consts::TAU);
            fill(cr, ACCENT, 1.0);
            cr.set_source_rgb(0.04, 0.13, 0.19);
            cr.set_line_width(3.0);
            cr.set_line_cap(gtk::cairo::LineCap::Round);
            cr.set_line_join(gtk::cairo::LineJoin::Round);
            cr.move_to(cx - 6.5, cy + 0.5);
            cr.line_to(cx - 1.5, cy + 5.5);
            cr.line_to(cx + 7.0, cy - 5.0);
            let _ = cr.stroke();
        }
        Preview::Keep => {
            let dark = crate::preferences::theme_is_dark();
            let p = pal(dark);
            window(cr, 0.0, 0.0, w, h, &p, false);
            // Velo del color del escritorio: la ventana se ve apagada, nada cambia.
            rrect(cr, 0.5, 0.5, w - 1.0, h - 1.0, 8.0);
            fill(cr, p.desk, 0.62);
        }
    }
}

/// Una ventana en miniatura: pestañas, panel lateral y archivos (lista o cuadrícula).
fn window(cr: &gtk::cairo::Context, x: f64, y: f64, w: f64, h: f64, pal: &Pal, grid: bool) {
    let _ = cr.save();
    rrect(cr, x + 0.5, y + 0.5, w - 1.0, h - 1.0, 8.0);
    cr.clip_preserve();
    fill(cr, pal.desk, 1.0);
    // Barra de pestañas.
    cr.rectangle(x, y, w, 16.0);
    fill(cr, pal.paper, 1.0);
    rrect(cr, x + 8.0, y + 4.0, 38.0, 10.0, 3.0);
    fill(cr, pal.surface, 1.0);
    cr.rectangle(x + 8.0, y + 13.0, 38.0, 1.5);
    fill(cr, ACCENT, 1.0);
    // Panel lateral.
    cr.rectangle(x, y + 16.0, 40.0, h - 16.0);
    fill(cr, pal.paper, 1.0);
    for i in 0..4 {
        let ry = y + 24.0 + i as f64 * 13.0;
        if i == 0 {
            rrect(cr, x + 4.0, ry - 3.5, 32.0, 12.0, 3.0);
            fill(cr, ACCENT, 0.30);
        }
        rrect(cr, x + 9.0, ry, 22.0, 5.0, 2.5);
        fill(cr, pal.ink, 0.45);
    }
    // Archivos.
    let cx = x + 48.0;
    if grid {
        for i in 0..6 {
            let (col, row) = (i % 3, i / 3);
            let tx = cx + 4.0 + col as f64 * 32.0;
            let ty = y + 24.0 + row as f64 * 36.0;
            if i == 1 {
                rrect(cr, tx - 3.0, ty - 3.0, 30.0, 32.0, 4.0);
                fill(cr, ACCENT, 0.25);
            }
            rrect(cr, tx + 3.0, ty, 18.0, 14.0, 3.0);
            fill(cr, if i % 3 == 0 { ACCENT } else { pal.ink }, if i % 3 == 0 { 0.9 } else { 0.45 });
            rrect(cr, tx + 2.0, ty + 19.0, 20.0, 3.5, 1.75);
            fill(cr, pal.ink, 0.4);
        }
    } else {
        for i in 0..5 {
            let ry = y + 24.0 + i as f64 * 13.0;
            if i == 1 {
                rrect(cr, cx - 3.0, ry - 3.5, w - cx - 2.0, 12.0, 3.0);
                fill(cr, ACCENT, 0.25);
            }
            rrect(cr, cx, ry - 0.5, 7.0, 6.0, 1.5);
            fill(cr, if i < 2 { ACCENT } else { pal.ink }, if i < 2 { 0.9 } else { 0.45 });
            rrect(cr, cx + 12.0, ry, 54.0 - i as f64 * 5.0, 5.0, 2.5);
            fill(cr, pal.ink, 0.45);
            rrect(cr, w - 34.0, ry, 20.0, 5.0, 2.5);
            fill(cr, pal.ink, 0.25);
        }
    }
    let _ = cr.restore();
    rrect(cr, x + 0.5, y + 0.5, w - 1.0, h - 1.0, 8.0);
    cr.set_line_width(1.0);
    cr.set_source_rgba(pal.hair.0, pal.hair.1, pal.hair.2, 1.0);
    let _ = cr.stroke();
}
