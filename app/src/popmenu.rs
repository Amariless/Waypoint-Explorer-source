//! Una sola fila marcada en cualquier menú o lista emergente.
//!
//! GTK le da el foco del teclado a la primera entrada al abrir una ventanita y el tema lo pinta
//! igual que el ratón: se veían dos filas marcadas. Aquí cada ventanita tiene un modo:
//! - con el ratón solo se marca lo que está debajo (el foco no se dibuja, pero sigue al puntero
//!   para que las flechas partan de ahí);
//! - con el teclado (clase `kbd-menu`) solo se marca la entrada en la que está el foco.
//!
//! Se engancha a la señal `show` de GTK, así vale para todas, también las que se agreguen después.
//! El dibujo de cada modo está en css.rs.

use gtk::prelude::*;
use relm4::gtk;
use std::cell::Cell;
use std::rc::Rc;

const CLASS: &str = "kbd-menu";

/// Llamar una vez, con GTK ya iniciado.
pub(crate) fn install() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| unsafe {
        use gtk::glib::{gobject_ffi, translate::IntoGlib};
        // La clase tiene que existir para que la señal se pueda buscar.
        let widget = gtk::Widget::static_type();
        let _class = gobject_ffi::g_type_class_ref(widget.into_glib());
        let signal = gobject_ffi::g_signal_lookup(c"show".as_ptr(), widget.into_glib());
        gobject_ffi::g_signal_add_emission_hook(signal, 0, Some(on_show), std::ptr::null_mut(), None);
    });
}

unsafe extern "C" fn on_show(
    _hint: *mut gtk::glib::gobject_ffi::GSignalInvocationHint,
    _n: std::ffi::c_uint,
    values: *const gtk::glib::gobject_ffi::GValue,
    _data: gtk::glib::ffi::gpointer,
) -> gtk::glib::ffi::gboolean {
    use gtk::glib::translate::from_glib_none;
    let object = gtk::glib::gobject_ffi::g_value_get_object(values) as *mut gtk::ffi::GtkWidget;
    if !object.is_null() {
        let widget: gtk::Widget = from_glib_none(object);
        if let Ok(popover) = widget.downcast::<gtk::Popover>() {
            opened(&popover);
        }
    }
    // Seguir enganchado.
    1
}

/// Lo que se recuerda de cada ventanita mientras está abierta.
#[derive(Default)]
struct State {
    /// Última posición conocida del puntero (para distinguir moverlo de que la ventana aparezca
    /// debajo de él).
    pointer: Cell<Option<(f64, f64)>>,
    /// El puntero ya dejó el foco en alguna entrada.
    hovered: Cell<bool>,
    /// Cuándo se abrió: un puntero que «entra» enseguida es que la ventanita apareció debajo de él.
    since: Cell<Option<std::time::Instant>>,
}

fn states() -> &'static std::thread::LocalKey<std::cell::RefCell<Vec<(gtk::glib::WeakRef<gtk::Popover>, Rc<State>)>>> {
    thread_local! {
        static STATES: std::cell::RefCell<Vec<(gtk::glib::WeakRef<gtk::Popover>, Rc<State>)>> = const { std::cell::RefCell::new(Vec::new()) };
    }
    &STATES
}

fn window_of(popover: &gtk::Popover) -> Option<gtk::Window> {
    popover.root().and_then(|r| r.downcast::<gtk::Window>().ok())
}

fn opened(popover: &gtk::Popover) {
    let known = states().with(|l| l.borrow().iter().find(|(p, _)| p.upgrade().as_ref() == Some(popover)).map(|(_, s)| s.clone()));
    let state = known.unwrap_or_else(|| {
        let state = Rc::new(State::default());
        wire(popover, &state);
        states().with(|l| {
            let mut l = l.borrow_mut();
            l.retain(|(p, _)| p.upgrade().is_some());
            l.push((popover.downgrade(), state.clone()));
        });
        state
    });
    state.pointer.set(None);
    state.hovered.set(false);
    state.since.set(Some(std::time::Instant::now()));
    // Abierto con el teclado: la marca sigue al teclado desde el principio.
    set_keyboard(popover, window_of(popover).is_some_and(|w| w.has_css_class("kbd-nav")));
}

pub(crate) fn set_keyboard(popover: &gtk::Popover, on: bool) {
    if on {
        popover.add_css_class(CLASS);
    } else {
        popover.remove_css_class(CLASS);
    }
    // Con el ratón, darle el foco a una fila cortada por el borde no tiene que correr la lista.
    let mut inner = popover.child();
    while let Some(w) = inner {
        if let Some(viewport) = w.downcast_ref::<gtk::Viewport>() {
            viewport.set_scroll_to_focus(on);
            break;
        }
        inner = w.first_child();
    }
}

/// La entrada de menú que contiene a `w`: un botón, una opción o una fila con interruptor.
fn entry_of(popover: &gtk::Popover, w: gtk::Widget) -> Option<gtk::Widget> {
    let mut current = Some(w);
    while let Some(w) = current {
        if &w == popover.upcast_ref::<gtk::Widget>() {
            return None;
        }
        if w.is::<gtk::Button>() || w.is::<gtk::CheckButton>() {
            return Some(w);
        }
        if w.has_css_class("menu-switch-row") {
            let mut child = w.last_child();
            while let Some(c) = child {
                if c.is::<gtk::Switch>() {
                    return Some(c);
                }
                child = c.prev_sibling();
            }
        }
        current = w.parent();
    }
    None
}

/// ¿Es una lista (desplegables)? Esas llevan su propia selección con las flechas.
fn has_list(w: &gtk::Widget) -> bool {
    if w.is::<gtk::ListView>() || w.is::<gtk::ListBox>() {
        return true;
    }
    let mut child = w.first_child();
    while let Some(c) = child {
        if has_list(&c) {
            return true;
        }
        child = c.next_sibling();
    }
    false
}

/// Los campos de texto conservan su foco y sus flechas.
fn typing(focus: Option<&gtk::Widget>) -> bool {
    focus.is_some_and(|f| f.is::<gtk::Text>() || f.is::<gtk::TextView>() || f.is::<gtk::Editable>())
}

fn wire(popover: &gtk::Popover, state: &Rc<State>) {
    use gtk::gdk::Key;

    let motion = gtk::EventControllerMotion::new();
    motion.set_propagation_phase(gtk::PropagationPhase::Capture);
    // Entrar y moverse cuentan igual: según el momento GTK avisa con uno u otro.
    let moved = {
        let (weak, state) = (popover.downgrade(), state.clone());
        Rc::new(move |x: f64, y: f64| {
            // Al aparecer, GTK avisa una entrada ficticia fuera de la ventanita.
            let Some(popover) = weak.upgrade().filter(|_| x >= 0.0 && y >= 0.0) else { return };
            let before = state.pointer.replace(Some((x, y)));
            let still = match before {
                Some((bx, by)) => (x - bx).abs() < 1.0 && (y - by).abs() < 1.0,
                None => state.since.get().is_none_or(|t| t.elapsed() < std::time::Duration::from_millis(150)),
            };
            if still {
                return;
            }
            if popover.has_css_class(CLASS) {
                set_keyboard(&popover, false);
            }
            let window = window_of(&popover);
            if let Some(w) = &window {
                w.remove_css_class("kbd-nav");
            }
            let focus = window.as_ref().and_then(gtk::prelude::GtkWindowExt::focus);
            if typing(focus.as_ref()) {
                return;
            }
            let under = popover.pick(x, y, gtk::PickFlags::DEFAULT).and_then(|w| entry_of(&popover, w));
            if let Some(entry) = under.filter(|e| e.is_sensitive()) {
                state.hovered.set(true);
                if focus.as_ref() != Some(&entry) {
                    entry.grab_focus();
                }
            }
        })
    };
    {
        let moved = moved.clone();
        motion.connect_enter(move |_, x, y| moved(x, y));
    }
    motion.connect_motion(move |_, x, y| moved(x, y));
    popover.add_controller(motion);

    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    {
        let (weak, state) = (popover.downgrade(), state.clone());
        keys.connect_key_pressed(move |_, key, _, _| {
            let proceed = gtk::glib::Propagation::Proceed;
            let forward = match key {
                Key::Down | Key::KP_Down | Key::Tab | Key::Home => true,
                Key::Up | Key::KP_Up | Key::ISO_Left_Tab | Key::End => false,
                Key::Left | Key::Right => true,
                _ => return proceed,
            };
            let Some(popover) = weak.upgrade() else { return proceed };
            if popover.has_css_class(CLASS) {
                return proceed;
            }
            let window = window_of(&popover);
            let focus = window.as_ref().and_then(gtk::prelude::GtkWindowExt::focus);
            // Solo en menús de entradas; los campos de texto y las listas de los desplegables se
            // manejan solos.
            let in_menu = focus.as_ref().is_none_or(|f| f.is::<gtk::Button>() || f.is::<gtk::CheckButton>() || f.is::<gtk::Switch>() || f.is::<gtk::ScrolledWindow>());
            if typing(focus.as_ref()) || !in_menu || popover.child().is_some_and(|c| has_list(&c)) {
                return proceed;
            }
            set_keyboard(&popover, true);
            // Si el puntero no pasó por ninguna, la primera flecha marca la primera (o la última).
            if !state.hovered.get() && !matches!(key, Key::Left | Key::Right) {
                if let (Some(window), Some(child)) = (&window, popover.child()) {
                    gtk::prelude::GtkWindowExt::set_focus(window, gtk::Widget::NONE);
                    child.child_focus(if forward { gtk::DirectionType::TabForward } else { gtk::DirectionType::TabBackward });
                    gtk::prelude::GtkWindowExt::set_focus_visible(window, true);
                    return gtk::glib::Propagation::Stop;
                }
            }
            proceed
        });
    }
    popover.add_controller(keys);
}
