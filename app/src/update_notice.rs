// Aviso de versión nueva. Al abrir la app (y cada pocas horas mientras siga abierta) se consulta la
// última release pública y, si es más nueva que esta build, cada ventana muestra una tarjeta abajo
// con "Instalar y reiniciar" y "Más tarde". La descarga y el reemplazo viven en updater.rs.
//
// El estado es del proceso (una sola instancia, varias ventanas): una consulta, un aviso y una
// instalación, reflejados en todas las ventanas.
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::{Rc, Weak};
use std::time::Duration;

use gtk::glib;
use gtk::prelude::*;
use relm4::gtk;

use crate::i18n::{tr, trf};
use crate::updater::{self, ReleaseInfo};

/// Cuánto se espera tras abrir para no competir con la carga de la primera carpeta.
const FIRST_CHECK: Duration = Duration::from_secs(2);
const RECHECK: Duration = Duration::from_secs(6 * 60 * 60);

#[derive(Clone)]
enum Notice {
    Hidden,
    Offer(ReleaseInfo),
    Installing(ReleaseInfo),
    Failed(ReleaseInfo, String),
    /// Ya reemplazada en disco; falta reiniciar (había una operación en curso).
    Installed(PathBuf),
    /// Primer arranque tras actualizar: ofrece ver qué cambió.
    News,
}

thread_local! {
    static NOTICE: RefCell<Notice> = const { RefCell::new(Notice::Hidden) };
    /// Versión que el usuario dejó para "Más tarde": no se vuelve a ofrecer hasta reiniciar la app.
    static DISMISSED: RefCell<String> = const { RefCell::new(String::new()) };
    static STARTED: Cell<bool> = const { Cell::new(false) };
    /// Repintar cada tarjeta; devuelve false cuando su ventana ya no existe.
    static CARDS: RefCell<Vec<Box<dyn Fn(&Notice) -> bool>>> = const { RefCell::new(Vec::new()) };
    /// El indicador "hay una copia en curso" de cada ventana.
    static BUSY: RefCell<Vec<Weak<Cell<bool>>>> = const { RefCell::new(Vec::new()) };
}

fn any_busy() -> bool {
    BUSY.with(|list| {
        let mut list = list.borrow_mut();
        list.retain(|w| w.strong_count() > 0);
        list.iter().filter_map(Weak::upgrade).any(|b| b.get())
    })
}

fn set(notice: Notice) {
    NOTICE.with(|n| *n.borrow_mut() = notice.clone());
    CARDS.with(|cards| cards.borrow_mut().retain(|render| render(&notice)));
}

fn current() -> Notice {
    NOTICE.with(|n| n.borrow().clone())
}

/// Muestra el aviso de una versión encontrada (por la consulta automática o la manual).
fn offer(info: ReleaseInfo) {
    if DISMISSED.with(|d| *d.borrow() == info.tag) {
        return;
    }
    if matches!(current(), Notice::Hidden | Notice::Offer(_) | Notice::Failed(..) | Notice::News) {
        set(Notice::Offer(info));
    }
}

/// Corre `work` en un hilo y entrega el resultado en el hilo de GTK.
fn in_background<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static, done: impl FnOnce(T) + 'static) {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(work());
    });
    let mut done = Some(done);
    glib::timeout_add_local(Duration::from_millis(250), move || match rx.try_recv() {
        Ok(value) => {
            if let Some(done) = done.take() {
                done(value);
            }
            glib::ControlFlow::Break
        }
        Err(std::sync::mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
        Err(_) => glib::ControlFlow::Break,
    });
}

/// Consulta silenciosa: sin internet o con GitHub caído no se molesta a nadie.
fn check_quietly() {
    if !crate::preferences::load().update_notices {
        return;
    }
    in_background(updater::check_latest, |result| {
        if let Ok(Some(info)) = result {
            offer(info);
        }
    });
}

fn start_checking() {
    if STARTED.replace(true) {
        return;
    }
    let mut prefs = crate::preferences::load();
    if crate::news::pending(&prefs.news_seen, prefs.welcome_seen, updater::VERSION) {
        // Se anota al enseñarla: sale una sola vez, se cierre como se cierre.
        prefs.news_seen = updater::VERSION.to_string();
        crate::preferences::save(&prefs);
        set(Notice::News);
    }
    glib::timeout_add_local_once(FIRST_CHECK, check_quietly);
    glib::timeout_add_local(RECHECK, || {
        check_quietly();
        glib::ControlFlow::Continue
    });
}

fn install() {
    let info = match current() {
        Notice::Offer(info) | Notice::Failed(info, _) => info,
        _ => return,
    };
    // Una copia que no puede reemplazarse sola (sistema, Flatpak, AppImage): se abre la página.
    if updater::self_update_blocker().is_some() {
        let _ = gtk::gio::AppInfo::launch_default_for_uri(&info.page_url, None::<&gtk::gio::AppLaunchContext>);
        return;
    }
    set(Notice::Installing(info.clone()));
    let wanted = info.clone();
    in_background(
        move || updater::install(&wanted),
        move |result| match result {
            Ok(binary) => {
                set(Notice::Installed(binary.clone()));
                restart(&binary);
            }
            Err(e) => set(Notice::Failed(info, e)),
        },
    );
}

/// Cierra las ventanas (cada una guarda lo suyo) y abre la versión nueva. Con una copia o una
/// compresión en curso no hace nada y devuelve false: cortarla dejaría archivos a medias.
pub fn restart(binary: &std::path::Path) -> bool {
    if any_busy() || !crate::preferences::relaunch_after_exit(&binary) {
        return false;
    }
    if let Some(app) = gtk::gio::Application::default().and_then(|a| a.downcast::<gtk::Application>().ok()) {
        for window in app.windows() {
            window.close();
        }
        // Si algo quedó vivo sin ninguna ventana, se sale igual. Si queda una ventana (pide
        // confirmar cambios sin guardar), se respeta: la nueva espera a que este proceso termine.
        glib::timeout_add_local_once(Duration::from_secs(3), move || {
            if app.windows().iter().all(|w| !w.is_visible()) {
                std::process::exit(0);
            }
        });
    }
    true
}

/// Las líneas principales de las notas de la release, para que se sepa qué trae.
fn summary(notes: &str) -> String {
    let lines: Vec<String> = notes
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(|l| match l.strip_prefix("- ") {
            Some(item) => format!("• {item}"),
            None => l.to_string(),
        })
        .collect();
    let mut shown = lines.iter().take(4).cloned().collect::<Vec<_>>().join("\n");
    if lines.len() > 4 {
        shown.push_str("\n…");
    }
    shown
}

fn text(class: Option<&str>) -> gtk::Label {
    let label = gtk::Label::new(None);
    label.set_xalign(0.0);
    label.set_wrap(true);
    label.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    label.set_width_chars(44);
    label.set_max_width_chars(44);
    if let Some(class) = class {
        label.add_css_class(class);
    }
    label
}

/// La tarjeta de una ventana. `busy` es su indicador de operación en curso.
pub fn card(busy: &Rc<Cell<bool>>) -> gtk::Revealer {
    BUSY.with(|list| list.borrow_mut().push(Rc::downgrade(busy)));

    let icon = gtk::Image::from_icon_name("system-software-update-symbolic");
    icon.add_css_class("toast-icon");
    icon.set_valign(gtk::Align::Start);
    let title = text(Some("update-title"));
    let detail = text(Some("dim-label"));
    let texts = gtk::Box::new(gtk::Orientation::Vertical, 4);
    texts.append(&title);
    texts.append(&detail);
    let head = gtk::Box::new(gtk::Orientation::Horizontal, 14);
    head.append(&icon);
    head.append(&texts);

    let spinner = gtk::Spinner::new();
    let later = gtk::Button::with_label(tr("Más tarde"));
    later.add_css_class("flat");
    let action = gtk::Button::new();
    action.add_css_class("suggested-action");
    let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    buttons.set_halign(gtk::Align::End);
    buttons.append(&spinner);
    buttons.append(&later);
    buttons.append(&action);

    let body = gtk::Box::new(gtk::Orientation::Vertical, 12);
    body.add_css_class("toast");
    body.add_css_class("toast-update");
    body.append(&head);
    body.append(&buttons);

    let revealer = gtk::Revealer::new();
    revealer.set_halign(gtk::Align::Center);
    revealer.set_transition_type(gtk::RevealerTransitionType::SlideUp);
    revealer.set_transition_duration(140);
    revealer.set_child(Some(&body));

    later.connect_clicked(|_| {
        if let Notice::Offer(info) | Notice::Failed(info, _) = current() {
            DISMISSED.with(|d| *d.borrow_mut() = info.tag.clone());
        }
        set(Notice::Hidden);
    });
    action.connect_clicked(|button| match current() {
        Notice::News => {
            if let Some(window) = button.root().and_downcast::<gtk::Window>() {
                crate::news::show(&window);
            }
            set(Notice::Hidden);
        }
        Notice::Installed(binary) => {
            if !restart(&binary) {
                // Se repinta para explicar por qué todavía no.
                set(Notice::Installed(binary));
            }
        }
        _ => install(),
    });

    let weak = revealer.downgrade();
    let render = move |notice: &Notice| -> bool {
        let Some(revealer) = weak.upgrade() else { return false };
        revealer.set_reveal_child(!matches!(notice, Notice::Hidden));
        revealer.set_can_target(!matches!(notice, Notice::Hidden));
        let installing = matches!(notice, Notice::Installing(_));
        spinner.set_spinning(installing);
        spinner.set_visible(installing);
        action.set_sensitive(!installing);
        later.set_visible(!installing);
        later.set_label(if matches!(notice, Notice::News) { tr("Cerrar") } else { tr("Más tarde") });
        match notice {
            Notice::Hidden => {}
            Notice::News => {
                title.set_label(&trf("Waypoint Explorer se actualizó a la versión {}", &[updater::VERSION]));
                detail.set_label(tr("Cuida mejor tus archivos y corrige muchos fallos."));
                action.set_label(tr("Ver novedades"));
            }
            Notice::Offer(info) => {
                title.set_label(tr("Hay una versión nueva de Waypoint Explorer"));
                let notes = summary(&info.notes);
                let shown = if notes.is_empty() { crate::updater::tag_label(&info.tag) } else { notes };
                match updater::self_update_blocker() {
                    Some(reason) => {
                        detail.set_label(&format!("{shown}\n{}", crate::i18n::tr_dyn(&reason)));
                        action.set_label(tr("Abrir la página de la versión"));
                    }
                    None => {
                        detail.set_label(&shown);
                        action.set_label(tr("Instalar y reiniciar"));
                    }
                }
            }
            Notice::Installing(info) => {
                title.set_label(tr("Descargando la versión nueva…"));
                detail.set_label(&crate::updater::tag_label(&info.tag));
                action.set_label(tr("Instalar y reiniciar"));
            }
            Notice::Failed(_, error) => {
                title.set_label(tr("No se pudo actualizar"));
                detail.set_label(&crate::i18n::tr_dyn(error));
                action.set_label(tr("Reintentar"));
            }
            Notice::Installed(_) => {
                title.set_label(tr("Versión nueva instalada"));
                detail.set_label(&if any_busy() {
                    trf("Hay una operación en curso. Cuando termine, pulsa {}.", &[tr("Reiniciar")])
                } else {
                    tr("Se aplica al reiniciar.").to_string()
                });
                action.set_label(tr("Reiniciar"));
                later.set_visible(true);
            }
        }
        true
    };
    render(&current());
    CARDS.with(|cards| cards.borrow_mut().push(Box::new(render)));
    start_checking();
    revealer
}
